//! Only the envelope varies by owner. The shared BasicForm record, including
//! typed use purposes and interface mode, is decoded by ibcmd-ir.

use anyhow::{Context, Result, bail};
use ibcmd_format_schema::basic_form::{
    BASE_FORM_TAG, CommonFormWrapper, FORM_DESCRIPTOR_BASE, LEGACY_FORM_TAG, common_form_wrapper,
};
use ibcmd_format_schema::{ObjectKind, SlotAccounting};
use ibcmd_ir::brace_codec::decode_form_descriptor_row;
use ibcmd_schema::metadata_kind::{COMMON_FORM_KIND, FORM_KIND};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{bool_text, header, localized_element};
use crate::metadata_model::export::{ExportContext, ObjectNames, leaf};
use crate::metadata_model::xml::Element;
use crate::metadata_model::{ir_codec, profile_for_version};

fn payload<'a>(kind: &str, row: &'a Brace) -> Result<&'a Brace> {
    // Owned forms project the body. Bootstrap checks the entire row against
    // the recompiled descriptor, including any unrepresented tail.
    match row.as_list() {
        Some([one, body, tail])
            if one.as_atom() == Some("1") && (kind == FORM_KIND || tail.as_atom() == Some("0")) =>
        {
            Ok(body)
        }
        _ => bail!("{kind}: not a descriptor row"),
    }
}

pub(super) fn common_form_fields(row: &Brace) -> Result<CommonFormWrapper<'_, Brace>> {
    payload(COMMON_FORM_KIND, row)?
        .as_list()
        .and_then(|fields| common_form_wrapper(fields, Brace::as_atom))
        .filter(|fields| fields.tail.is_empty())
        .context("not a CommonForm record")
}

fn wrapper_fields(node: &Brace) -> Result<&[Brace]> {
    node.as_list().context("expected a list in form wrapper")
}

pub(crate) fn decode(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    if let Some(codec) = ir_codec::for_kind(kind) {
        return ir_codec::export_element(codec, row, context);
    }

    let mut extra = Vec::new();
    let record = match kind {
        COMMON_FORM_KIND => {
            let fields = common_form_fields(row)?;
            extra.push(leaf("UseStandardCommands", bool_text(fields.commands)?));
            extra.push(localized_element(
                "ExtendedPresentation",
                fields.presentation,
            )?);
            extra.push(localized_element("Explanation", fields.explanation)?);
            fields.record
        }
        FORM_KIND => {
            let body = payload(kind, row)?;
            match wrapper_fields(body)? {
                [zero, record] if zero.as_atom() == Some("0") => record,
                [one, inner] if one.as_atom() == Some("1") => {
                    let [zero, record, presentation] = wrapper_fields(inner)? else {
                        bail!("bad form wrapper");
                    };
                    if zero.as_atom() != Some("0") {
                        bail!("bad form wrapper");
                    }
                    extra.push(localized_element("ExtendedPresentation", presentation)?);
                    record
                }
                // The older processor wrapper stores the empty presentation
                // one level higher. The observed 12 -> 13 rewrite retains it.
                [one, inner, presentation] if one.as_atom() == Some("1") => {
                    let ([zero, record], [empty]) =
                        (wrapper_fields(inner)?, wrapper_fields(presentation)?)
                    else {
                        bail!("bad form wrapper");
                    };
                    if zero.as_atom() != Some("0")
                        || empty.as_atom() != Some("0")
                        || !matches!(
                            wrapper_fields(record)?.first().and_then(Brace::as_atom),
                            Some(LEGACY_FORM_TAG | BASE_FORM_TAG)
                        )
                    {
                        bail!("bad form wrapper");
                    }
                    extra.push(localized_element("ExtendedPresentation", presentation)?);
                    record
                }
                _ => body,
            }
        }
        other => bail!("{other} is not a form kind"),
    };

    let profile = profile_for_version(&context.version)?;
    let form = decode_form_descriptor_row(record, ObjectKind::FormDescriptor, profile)?;
    let xml = ibcmd_ir::xml_codec::encode_metadata_xml(&form, profile)?;
    let mut element = ir_codec::parse_export_element(&xml)?;
    element.name = kind.to_owned();
    element
        .child_mut("Properties")
        .context("encoded form missing Properties")?
        .children
        .extend(extra);
    Ok(element)
}

pub(crate) fn names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if let Some(codec) = ir_codec::for_kind(kind) {
        return ir_codec::names(codec, row);
    }
    match kind {
        COMMON_FORM_KIND => {
            let record = common_form_fields(row)?.record;
            // The root needs only the stable BasicForm header. Keep body
            // revision checks in decode(), where the form itself is written.
            let slot = FORM_DESCRIPTOR_BASE
                .revision
                .slots
                .iter()
                .position(|field| *field == SlotAccounting::Header)
                .context("BasicForm has no header slot")?;
            let form = header(
                wrapper_fields(record)?
                    .get(slot)
                    .context("missing CommonForm header")?,
            )?;
            Ok(ObjectNames {
                full_name: format!("{kind}.{}", form.name),
                uuid: form.uuid,
                ..ObjectNames::default()
            })
        }
        FORM_KIND => {
            bail!("an owned Form's full name starts with its owner's, which its row does not hold")
        }
        other => bail!("{other} is not a form kind"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use ibcmd_format_schema::ProfileId;

    use super::*;
    use crate::metadata_model::ObjectXml;
    use crate::metadata_model::export::{NameIndex, write_document};
    use crate::metadata_model::index::{ConfigIndex, ObjectEntry};
    use crate::metadata_model::objects::parts::Compat;
    use crate::metadata_model::types::tests::{context, element};

    fn picture(node: &Brace, names: &NameIndex) -> Result<Element> {
        use ibcmd_ir::{picture_codec, xml_codec::XmlNode};
        fn element_from_node(node: XmlNode) -> Element {
            Element {
                name: node.local,
                prefix: node.prefix,
                attrs: node.attrs,
                children: node.children.into_iter().map(element_from_node).collect(),
                text: node.text,
                namespaces: node.namespaces,
                type_name_namespace: node.type_name_namespace,
            }
        }
        let resolver = crate::metadata_model::ExportResolver(names);
        let picture = picture_codec::decode_brace(node, &resolver, "picture")?;
        Ok(element_from_node(picture_codec::encode_designer_xml(
            &picture,
        )))
    }

    const SUBSYSTEM: &str = "5f0bd9b1-0000-4000-8000-000000000001";
    const NESTED: &str = "5f0bd9b1-0000-4000-8000-000000000002";
    const CATALOG: &str = "5f0bd9b1-0000-4000-8000-000000000003";
    const GONE: &str = "5f0bd9b1-0000-4000-8000-0000000000ff";

    fn add_object(index: &mut ConfigIndex, full_name: &str, uuid: &str) {
        let (kind, name) = full_name.rsplit_once('.').unwrap();
        let kind = kind.rsplit('.').next().unwrap();
        index.objects.insert(
            full_name.to_string(),
            ObjectEntry {
                kind: kind.to_string(),
                name: name.to_string(),
                uuid: uuid.to_string(),
                full_name: full_name.to_string(),
                path: PathBuf::new(),
            },
        );
        index
            .objects_by_uuid
            .insert(uuid.to_string(), full_name.to_string());
    }

    /// XML -> row (the load direction) -> model -> XML: the same text.
    fn round_trip(kind: &str, path: &str, version: &str, xml: &str) -> Brace {
        let mut context = context();
        context.version = version.to_string();
        add_object(&mut context.index, "Subsystem.Продажи", SUBSYSTEM);
        add_object(
            &mut context.index,
            "Subsystem.Продажи.Subsystem.Опт",
            NESTED,
        );
        add_object(&mut context.index, "Catalog.Валюты", CATALOG);
        let original = element(xml);
        let object = ObjectXml {
            element: &original,
            kind,
            uuid: Element::attr(&original, "uuid")
                .unwrap_or_default()
                .to_string(),
            name: original
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: Path::new(path),
        };
        let row = crate::metadata_model::descriptor_for_dialect(
            super::super::compile(&object, &context).unwrap(),
            version,
        );
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: version.to_string(),
            compat: Compat(8, 3, 27),
        };
        let decoded = decode(kind, &row, &export).unwrap();
        assert_eq!(
            write_document(&decoded, version),
            write_document(&original, version)
        );
        if matches!(kind, "Form" | "CommonForm" | "Template") {
            let restored = ObjectXml {
                element: &decoded,
                ..object
            };
            let recompiled = super::super::compile(&restored, &context).unwrap();
            assert_eq!(
                crate::metadata_model::descriptor_for_dialect(recompiled, version),
                row
            );
        }
        row
    }

    #[test]
    fn subsystem_picture_distinguishes_absence_from_a_zero_reference() {
        use crate::metadata_model::brace::parse_row;
        use crate::metadata_model::projection;

        let context = context();
        let empty = element("<Picture/>");
        let zero = element(
            "<Picture><xr:Ref>0</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>",
        );
        // Matched 2.21 subsystem XML and stored rows distinguish <Picture/>
        // from an explicit zero reference. The writer also accepts omission.
        for (xml, raw) in [
            (None, r#"{4,0,{0},"",-1,-1,1,0,""}"#),
            (Some(&empty), r#"{4,0,{0},"",-1,-1,1,0,""}"#),
            (Some(&zero), r#"{4,1,{0},"",-1,-1,0,0,""}"#),
        ] {
            let stored = projection::picture_brace_for_context(
                &projection::picture_from_xml(xml).unwrap(),
                &context,
            )
            .unwrap();
            assert_eq!(stored, parse_row(raw.as_bytes()).unwrap());
            let decoded = picture(&stored, &NameIndex::default()).unwrap();
            assert_eq!(
                write_document(&decoded, &context.version),
                write_document(xml.unwrap_or(&empty), &context.version)
            );
        }
    }

    #[test]
    fn subsystem_picture_rejects_unknown_codes() {
        for (raw, expected) in [
            (r#"{4,1,{98765},"",-1,-1,0,0,""}"#, "unknown picture code"),
            (r#"{4,2,{0},"",-1,-1,0,0,""}"#, "present flag"),
        ] {
            let row = crate::metadata_model::brace::parse_row(raw.as_bytes()).unwrap();
            let err = picture(&row, &NameIndex::default()).unwrap_err();
            assert!(err.to_string().contains(expected), "{raw}: {err}");
        }
    }

    #[test]
    fn a_subsystem_round_trips_with_content_picture_and_nested_subsystems() {
        let xml = format!(
            r##"<Subsystem uuid="{SUBSYSTEM}"><Properties><Name>Продажи</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Продажи</v8:content></v8:item></Synonym><Comment/><IncludeHelpInContents>true</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface><UseOneCommand>false</UseOneCommand><Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Две
строки</v8:content></v8:item></Explanation><Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture><Content><xr:Item xsi:type="xr:MDObjectRef">Catalog.Валюты</xr:Item><xr:Item xsi:type="xr:MDObjectRef">{GONE}</xr:Item></Content></Properties><ChildObjects><Subsystem>Опт</Subsystem></ChildObjects></Subsystem>"##
        );
        let row = round_trip("Subsystem", "Subsystems/Продажи.xml", "2.20", &xml);
        let found = names("Subsystem", &row).unwrap();
        assert_eq!(found.full_name, "Subsystem.Продажи");
        assert_eq!(found.uuid, SUBSYSTEM);
        let nested = format!(
            r##"<Subsystem uuid="{NESTED}"><Properties><Name>Опт</Name><Synonym/><Comment/><IncludeHelpInContents>false</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface><UseOneCommand>false</UseOneCommand><Explanation/><Picture/><Content/></Properties><ChildObjects/></Subsystem>"##
        );
        round_trip(
            "Subsystem",
            "Subsystems/Продажи/Subsystems/Опт.xml",
            "2.20",
            &nested,
        );
    }

    #[test]
    fn forms_round_trip_in_every_wrapper_and_dialect() {
        for (folder, extended) in [
            ("BusinessProcesses", ""),
            ("Catalogs", ""),
            (
                "DataProcessors",
                "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Форма</v8:content></v8:item></ExtendedPresentation>",
            ),
        ] {
            for (version, value) in [
                ("2.20", ""),
                ("2.21", "Any"),
                ("2.21", "Taxi"),
                ("2.21", "Version85"),
                ("2.22", "Taxi"),
            ] {
                let mode = if version == "2.20" {
                    String::new()
                } else {
                    format!(
                        "<UseInInterfaceCompatibilityMode>{value}</UseInInterfaceCompatibilityMode>"
                    )
                };
                let xml = format!(
                    r##"<Form uuid="5f0bd9b1-0000-4000-8000-000000000010"><Properties><Name>ФормаЭлемента</Name><Synonym/><Comment>Комментарий</Comment><FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents><UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value><v8:Value xsi:type="app:ApplicationUsePurpose">MobilePlatformApplication</v8:Value></UsePurposes>{mode}{extended}</Properties></Form>"##
                );
                let row = round_trip(
                    "Form",
                    &format!("{folder}/X/Forms/ФормаЭлемента.xml"),
                    version,
                    &xml,
                );
                assert!(names("Form", &row).is_err());
            }
        }
        // An ordinary form without use purposes.
        round_trip(
            "Form",
            "Documents/X/Forms/Старая.xml",
            "2.20",
            r##"<Form uuid="5f0bd9b1-0000-4000-8000-000000000011"><Properties><Name>Старая</Name><Synonym/><Comment/><FormType>Ordinary</FormType><IncludeHelpInContents>true</IncludeHelpInContents><UsePurposes/></Properties></Form>"##,
        );
    }

    #[test]
    fn common_form_index_requires_a_valid_header_but_not_a_known_body() {
        use crate::metadata_model::brace::parse_row;

        // The root still references a common form when only the form's
        // descriptor revision is unknown (export_notes/wrong_kind.cf).
        let id = "5f0bd9b1-0000-4000-8000-000000000020";
        let record = |name: &str| {
            let header = format!(
                r#"{{3,{{1,0,{id}}},{name},{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
            );
            let raw = format!("{{1,{{4,{{99,{header},1,0,{{0}}}},{{0}},{{0}},1}},0}}");
            parse_row(raw.as_bytes()).unwrap()
        };
        let row = record(r#""Sample""#);
        let index = names(COMMON_FORM_KIND, &row).unwrap();
        assert_eq!(index.full_name, "CommonForm.Sample");
        assert_eq!(index.uuid, id);
        let export = ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_string(),
            compat: Compat(8, 3, 27),
        };
        assert!(decode(COMMON_FORM_KIND, &row, &export).is_err());
        assert!(names(COMMON_FORM_KIND, &record("Sample")).is_err());
        // The command index can use the prefix. A full descriptor requires
        // the exact wrapper, including the absence of any extra field.
        let extra = parse_row(b"{1,{4,{13},{0},{0},0,0},0}").unwrap();
        assert!(common_form_fields(&extra).is_err());
    }

    #[test]
    fn common_forms_round_trip_in_all_dialects() {
        for (version, mode) in [
            ("2.20", ""),
            (
                "2.21",
                "<UseInInterfaceCompatibilityMode>Any</UseInInterfaceCompatibilityMode>",
            ),
            (
                "2.22",
                "<UseInInterfaceCompatibilityMode>Version85</UseInInterfaceCompatibilityMode>",
            ),
        ] {
            let xml = format!(
                r##"<CommonForm uuid="5f0bd9b1-0000-4000-8000-000000000020"><Properties><Name>Настройки</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Мои настройки</v8:content></v8:item></Synonym><Comment/><FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents><UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value></UsePurposes>{mode}<UseStandardCommands>true</UseStandardCommands><ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Общие настройки</v8:content></v8:item></ExtendedPresentation><Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Пояснение</v8:content></v8:item></Explanation></Properties></CommonForm>"##
            );
            let row = round_trip("CommonForm", "CommonForms/Настройки.xml", version, &xml);
            assert_eq!(
                names("CommonForm", &row).unwrap().full_name,
                "CommonForm.Настройки"
            );
        }
    }

    #[test]
    fn a_template_round_trips() {
        let row = round_trip(
            "Template",
            "Catalogs/X/Templates/Макет.xml",
            "2.20",
            r##"<Template uuid="5f0bd9b1-0000-4000-8000-000000000030"><Properties><Name>Макет</Name><Synonym/><Comment/><TemplateType>DataCompositionSchema</TemplateType></Properties></Template>"##,
        );
        assert!(names("Template", &row).is_err());

        let template = super::super::Template::from_owned_brace(&row).unwrap();
        assert_eq!(template.header.name, "Макет");
        assert_eq!(template.template_type, 6);
        let mut extra = row.clone();
        extra.as_list_mut().unwrap().push(Brace::num(1));
        assert!(super::super::Template::from_owned_brace(&extra).is_err());

        let mut adopted =
            ibcmd_ir::brace_codec::decode_template_descriptor_row(&row, ProfileId::V8_3_27)
                .unwrap();
        let header = adopted.header.as_mut().unwrap();
        header.belonging = ibcmd_ir::ObjectBelonging::Adopted;
        header.extended_configuration_object = Some(CATALOG.to_owned());
        let adopted =
            ibcmd_ir::brace_codec::encode_template_descriptor_row(&adopted, ProfileId::V8_3_27)
                .unwrap();
        assert!(super::super::Template::from_owned_brace(&adopted).is_err());
    }

    #[test]
    fn nested_form_with_external_empty_presentation_keeps_the_record() {
        use crate::metadata_model::brace::parse_row;
        use ibcmd_format_schema::basic_form::USE_PURPOSE_CLASS;

        let id = "10000000-0000-4000-8000-000000000745";
        let header = format!(r#"{{1,{{0,0,{id}}},"Edit",{{0}},"",0,0}}"#);
        let purposes = format!(r##"{{1,{{"#",{USE_PURPOSE_CLASS},2}}}}"##);
        let export = ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_owned(),
            compat: Compat(8, 3, 27),
        };
        let read = |body: &str| {
            let raw = format!("{{1,{body},0}}");
            decode("Form", &parse_row(raw.as_bytes())?, &export)
        };
        for tag in ["12", "13"] {
            let record = format!("{{{tag},{header},1,1,{purposes}}}");
            let nested = read(&format!("{{1,{{0,{record}}},{{0}}}}")).unwrap();
            let current = read(&format!("{{1,{{0,{record},{{0}}}}}}")).unwrap();
            let xml = write_document(&nested, "2.20");
            assert_eq!(xml, write_document(&current, "2.20"));
            assert!(xml.contains("MobilePlatformApplication"));
            assert!(xml.contains("<FormType>Managed</FormType>"));
            assert!(xml.contains("<ExtendedPresentation/>"));
            assert!(xml.contains(id));
            for invalid in [
                format!("{{1,{{0,{record}}},{{1}}}}"),
                format!("{{1,{{0,{record}}},{{0,1}}}}"),
                format!("{{1,{{0,{record},{{0}}}},{{0}}}}"),
                format!("{{1,{{4,{record}}},{{0}}}}"),
            ] {
                assert!(read(&invalid).is_err(), "{invalid}");
            }
        }
    }

    #[test]
    fn bare_forms_export_all_schema_revisions_without_losing_interface_mode() {
        let header = r#"{3,{1,0,5f0bd9b1-0000-4000-8000-000000000040},"F",{0},"",0,0,00000000-0000-0000-0000-000000000000,0}"#;
        for (rev, tail, version, mode) in [
            (12, "", "2.20", None),
            (13, "", "2.21", Some("Any")),
            (14, ",1", "2.21", Some("Taxi")),
            (15, ",2,1", "2.22", Some("Version85")),
        ] {
            let raw = format!("{{1,{{{rev},{header},1,0,{{0}}{tail}}},0}}");
            let row = crate::metadata_model::brace::parse_row(raw.as_bytes()).unwrap();
            let export = ExportContext {
                names: NameIndex::default(),
                version: version.to_string(),
                compat: Compat(8, 3, 27),
            };
            let decoded = decode("Form", &row, &export).unwrap();
            let p = Element::child(&decoded, "Properties").unwrap();
            assert_eq!(p.child_text("FormType"), Some("Ordinary"));
            assert_eq!(p.child_text("IncludeHelpInContents"), Some("true"));
            assert_eq!(p.child_text("UseInInterfaceCompatibilityMode"), mode);
        }
    }

    #[test]
    fn an_8_3_form_record_exports_to_2_21_with_the_default_mode() {
        // ERP УХ 8.5 (compatibility 8.3.27) keeps record 13 under a 2.21 file.
        let row = crate::metadata_model::brace::parse_row(
            "{1,{0,{13,{3,{1,0,5f0bd9b1-0000-4000-8000-000000000040},\"Ф\",{0},\"\",0,0,00000000-0000-0000-0000-000000000000,0},0,1,{0}}},0}"
                .as_bytes(),
        )
        .unwrap();
        let export = ExportContext {
            names: NameIndex::default(),
            version: "2.21".to_string(),
            compat: Compat(8, 3, 27),
        };
        let decoded = decode("Form", &row, &export).unwrap();
        let properties = Element::child(&decoded, "Properties").unwrap();
        assert_eq!(
            properties.child_text("UseInInterfaceCompatibilityMode"),
            Some("Any")
        );
        assert!(properties.child("ExtendedPresentation").is_none());
    }

    #[test]
    fn subsystem_rejects_negative_content_and_nested_counts() {
        let export = ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_string(),
            compat: Compat(8, 3, 27),
        };
        let header = "{3,{1,0,5f0bd9b1-0000-4000-8000-000000000050},\"S\",{0},\"\",0,0,00000000-0000-0000-0000-000000000000,0}";
        let empty_pic = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";

        let subsystem_children = ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;
        for (reserved, content, nested) in [
            ("{0,1}", "{0,0}", "0"),
            ("{0,0}", "{0,0,42}", "0"),
            ("{0,0}", "{0,0}", "0,42"),
        ] {
            let raw = format!(
                "{{1,{{22,{header},1,{reserved},1,{empty_pic},{{0}},{content},1}},1,{{{subsystem_children},{nested}}}}}"
            );
            let row = crate::metadata_model::brace::parse_row(raw.as_bytes()).unwrap();
            assert!(decode("Subsystem", &row, &export).is_err(), "{raw}");
        }

        let neg_content = crate::metadata_model::brace::parse_row(
            format!(
                "{{1,{{22,{header},1,{{0,0}},1,{empty_pic},{{0}},{{0,-1}},0}},1,{{{subsystem_children},0}}}}"
            )
            .as_bytes(),
        )
        .unwrap();
        let err = decode("Subsystem", &neg_content, &export).unwrap_err();
        assert!(err.to_string().contains("negative"), "{err:#}");

        let neg_nested = crate::metadata_model::brace::parse_row(
            format!(
                "{{1,{{22,{header},1,{{0,0}},1,{empty_pic},{{0}},{{0,0}},0}},1,{{{subsystem_children},-1}}}}"
            )
            .as_bytes(),
        )
        .unwrap();
        let err = decode("Subsystem", &neg_nested, &export).unwrap_err();
        assert!(
            err.to_string().contains("negative nested subsystem count"),
            "{err:#}"
        );
    }
}
