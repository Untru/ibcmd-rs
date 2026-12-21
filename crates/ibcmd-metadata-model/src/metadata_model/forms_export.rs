//! The export direction for subsystems and forms: Subsystem, an object's Form
//! and Template, CommonForm. A stored row -> the object's XML DOM, and what
//! the row contributes to a name index.
//!
//! Each decoder walks the layout of `common.rs` backwards and reads its code
//! tables (a child module sees the private ones).
//!
//! Names: a top-level subsystem and a common form name themselves
//! (`Subsystem.X`, `CommonForm.X`). A form, a template and a nested subsystem
//! are owned: their full names start with their owner's, which their rows do
//! not hold (the owner's row lists them by uuid), so the name index names
//! them through their owner (`model_export`'s owner pass).

use anyhow::{Result, anyhow, bail};

use super::{
    FORM_TYPES, INTERFACE_COMPATIBILITY_MODES, TEMPLATE_TYPES, USE_PURPOSE_CLASS, USE_PURPOSES,
};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{
    Header, bool_text, code_text, header, header_elements, localized_element,
};
use crate::metadata_model::export::{
    Build, ExportContext, ObjectNames, atom, el, item, leaf, list, number, short, string,
};
use crate::metadata_model::xml::Element;

/// Decodes one stored row of these kinds into the object's element.
pub(crate) fn decode(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::export_element(codec, row, context);
    }
    let root = list(row)?;
    if atom(item(root, 0)?)? != "1" {
        bail!("not a descriptor row: {}", short(row));
    }
    let payload = item(root, 1)?;
    match kind {
        "Form" => form(payload, context),
        "CommonForm" => common_form(payload, context),
        "Template" => template(payload),
        other => bail!("{other} is not a form or template kind"),
    }
}

/// What a row contributes to a name index: a common form. A form's and a
/// template's full name starts with its owner's, which this refuses.
pub(crate) fn names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::names(codec, row);
    }
    let root = list(row)?;
    let payload = item(root, 1)?;
    let head = match kind {
        "CommonForm" => {
            let fields = record(payload, "4", kind)?;
            header(item(list(item(fields, 1)?)?, 1)?)?
        }
        "Form" | "Template" => bail!(
            "an owned {kind}'s full name starts with its owner's, which its row does not hold"
        ),
        other => bail!("{other} is not a form or template kind"),
    };
    Ok(ObjectNames {
        type_definition: None,
        uuid: head.uuid.clone(),
        full_name: format!("{kind}.{}", head.name),
        children: Vec::new(),
        types: Vec::new(),
        string_types: Vec::new(),
    })
}

/// The payload's fields, its version checked.
fn record<'a>(payload: &'a Brace, version: &str, kind: &str) -> Result<&'a [Brace]> {
    let fields = list(payload)?;
    if atom(item(fields, 0)?)? != version {
        bail!("not a {kind} record: {}", short(payload));
    }
    Ok(fields)
}

fn flag(name: &str, node: &Brace) -> Result<Element> {
    Ok(leaf(name, bool_text(node)?))
}

fn coded(name: &str, node: &Brace, table: &[(&'static str, i64)]) -> Result<Element> {
    Ok(leaf(name, code_text(node, table)?))
}

/// `<Properties>` starting with the header's `Name`, `Synonym`, `Comment`.
fn header_properties(head: &Header) -> Result<Element> {
    let [name, synonym, comment] = header_elements(head)?;
    Ok(el("Properties").child(name).child(synonym).child(comment))
}

// ---------------------------------------------------------------------------
// Forms

/// The record every form descriptor holds,
/// `{13,<header>,help,type,{N,{"#",<class>,purpose}...}}` or on 8.5
/// `{14,...,compatibility mode}` -> the header and `<Properties>` up to
/// `UseInInterfaceCompatibilityMode`.
///
/// A 2.21 file always writes `UseInInterfaceCompatibilityMode`; a row of a
/// configuration in an 8.3 compatibility mode keeps record 13, which holds
/// none: `Any`, the only value.
fn form_record(node: &Brace, context: &ExportContext) -> Result<(Header, Element)> {
    let fields = list(node)?;
    let version = atom(item(fields, 0)?)?;
    use ibcmd_schema::metadata_record_upgrades::FormDescriptorRecordLayout as Layout;
    let version = if version == Layout::REVISION_854
        && fields.len() == ibcmd_schema::metadata_record_upgrades::file_854::FORM.0 + 1
        && fields.last()
            == Some(&Brace::num(
                ibcmd_schema::metadata_record_upgrades::file_854::WRAPPER_SUFFIX,
            )) {
        Layout::EXTENDED_REVISION
    } else {
        version
    };
    if version != "13" && version != "14" {
        bail!("not a form record: {}", short(node));
    }
    let head = header(item(fields, 1)?)?;
    let stored = list(item(fields, 4)?)?;
    let (count, values) = stored
        .split_first()
        .ok_or_else(|| anyhow!("missing use purposes count"))?;
    let count =
        usize::try_from(number(count)?).map_err(|_| anyhow!("invalid use purposes count"))?;
    let mut purposes = el("UsePurposes");
    for purpose in values
        .get(..count)
        .ok_or_else(|| anyhow!("short use purposes"))?
    {
        let parts = list(purpose)?;
        if string(item(parts, 0)?)? != "#" || atom(item(parts, 1)?)? != USE_PURPOSE_CLASS {
            bail!("not a use purpose: {}", short(purpose));
        }
        purposes.children.push(
            leaf("v8:Value", code_text(item(parts, 2)?, USE_PURPOSES)?)
                .attr("type", "app:ApplicationUsePurpose"),
        );
    }
    let mut properties = header_properties(&head)?
        .child(coded("FormType", item(fields, 3)?, FORM_TYPES)?)
        .child(flag("IncludeHelpInContents", item(fields, 2)?)?)
        .child(purposes);
    if context.is_xml_2_21() {
        let mode = match (version, fields.get(5)) {
            ("14", Some(mode)) => code_text(mode, INTERFACE_COMPATIBILITY_MODES)?,
            _ => "Any",
        };
        properties
            .children
            .push(leaf("UseInInterfaceCompatibilityMode", mode));
    }
    Ok((head, properties))
}

/// An object's form. Its owner's kind decides the wrapper, which the row
/// shows: `{13|14,...}` bare (business processes, tasks, charts of accounts
/// and characteristic types, accounting registers), `{0,<record>}` (catalogs,
/// documents, registers, ...), `{1,{0,<record>,<extended presentation>}}`
/// (data processors and reports, the only ones with `ExtendedPresentation`).
fn form(payload: &Brace, context: &ExportContext) -> Result<Element> {
    let fields = list(payload)?;
    let (stored_record, presentation) = match atom(item(fields, 0)?)? {
        "13" | "14" => (payload, None),
        "0" => (item(fields, 1)?, None),
        "1" => {
            let inner = list(item(fields, 1)?)?;
            if atom(item(inner, 0)?)? != "0" {
                bail!("bad form wrapper {}", short(payload));
            }
            (item(inner, 1)?, Some(item(inner, 2)?))
        }
        _ => bail!("bad form wrapper {}", short(payload)),
    };
    let (head, mut properties) = form_record(stored_record, context)?;
    if let Some(presentation) = presentation {
        properties
            .children
            .push(localized_element("ExtendedPresentation", presentation)?);
    }
    Ok(el("Form").attr("uuid", head.uuid).child(properties))
}

/// `{4,<record>,<extended presentation>,<explanation>,standard commands}`
fn common_form(payload: &Brace, context: &ExportContext) -> Result<Element> {
    let fields = record(payload, "4", "CommonForm")?;
    let (head, properties) = form_record(item(fields, 1)?, context)?;
    let properties = properties
        .child(flag("UseStandardCommands", item(fields, 4)?)?)
        .child(localized_element("ExtendedPresentation", item(fields, 2)?)?)
        .child(localized_element("Explanation", item(fields, 3)?)?);
    Ok(el("CommonForm").attr("uuid", head.uuid).child(properties))
}

/// An object's template: `{2,type,<header>}`.
pub(super) fn template(payload: &Brace) -> Result<Element> {
    let fields = record(payload, "2", "Template")?;
    let head = header(item(fields, 2)?)?;
    let properties =
        header_properties(&head)?.child(coded("TemplateType", item(fields, 1)?, TEMPLATE_TYPES)?);
    Ok(el("Template").attr("uuid", head.uuid).child(properties))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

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
        let row = super::super::compile(&object, &context).unwrap();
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
    fn forms_round_trip_in_every_wrapper_and_both_dialects() {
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
    fn common_forms_round_trip_in_both_dialects() {
        for (version, mode) in [
            ("2.20", ""),
            (
                "2.21",
                "<UseInInterfaceCompatibilityMode>Any</UseInInterfaceCompatibilityMode>",
            ),
        ] {
            let xml = format!(
                r##"<CommonForm uuid="5f0bd9b1-0000-4000-8000-000000000020"><Properties><Name>Настройки</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Мои настройки</v8:content></v8:item></Synonym><Comment/><FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents><UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value></UsePurposes>{mode}<UseStandardCommands>true</UseStandardCommands><ExtendedPresentation/><Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Пояснение</v8:content></v8:item></Explanation></Properties></CommonForm>"##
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
