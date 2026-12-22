//! Clean-room application descriptors. Container wrappers (EPF/ERF), modules,
//! flowcharts and plan composition are separate assets.
use anyhow::{Context, Result};
use ibcmd_format_schema::{
    ObjectKind as K, ProfileId, ResolvedSchema, basic_db_object::F_STANDARD_TABULAR_SECTIONS,
    md_object::F_NAME,
};
use ibcmd_ir::{
    DbWriteCompat, IrObject, IrValue, MapResolver,
    db_object_codec::{
        db_wire_spec, decode_db_object_names, decode_db_object_row, encode_db_object_row,
    },
    edt_codec::{decode_edt_mdo, encode_edt_mdo},
    xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver},
};
use ibcmd_restructure::brace::Brace;

fn id(index: usize) -> String {
    format!("a0000000-0000-4000-8000-{index:012}")
}

fn references() -> MapResolver {
    let mut map = MapResolver::default();
    for (n, name) in [
        "Task.Review",
        "Catalog.Options",
        "ChartOfCalculationTypes.Rates",
        "InformationRegister.Assignments",
        "InformationRegister.Assignments.Dimension.User",
        "Document.Sale",
        "Document.Sale.Attribute.Amount",
        "SettingsStorage.Variants",
        "SettingsStorage.Settings",
        "ExternalReport.Sample.Form.Variants",
    ]
    .iter()
    .enumerate()
    {
        map.insert(*name, id(100 + n));
    }
    map
}

fn sample(kind: K, profile: ProfileId) -> Result<IrObject> {
    let node = if kind == K::ExchangePlan {
        format!(" thisNode=\"{}\"", id(2))
    } else {
        String::new()
    };
    let fields = match kind {
        K::ExchangePlan => {
            "<distributedInfoBase>true</distributedInfoBase><codeLength>12</codeLength>"
        }
        K::ChartOfCharacteristicTypes => {
            "<characteristicExtValues>Catalog.Options</characteristicExtValues><hierarchical>true</hierarchical>"
        }
        K::ChartOfAccounts => {
            r#"<maxExtDimensionCount>4</maxExtDimensionCount>
            <accountingFlags uuid="a0000000-0000-4000-8000-000000000050"><name>Currency</name><dataHistory>Use</dataHistory></accountingFlags>
            <extDimensionAccountingFlags uuid="a0000000-0000-4000-8000-000000000051"><name>Quantity</name></extDimensionAccountingFlags>"#
        }
        K::ChartOfCalculationTypes => {
            "<baseCalculationTypes>ChartOfCalculationTypes.Rates</baseCalculationTypes><actionPeriodUse>true</actionPeriodUse>"
        }
        K::BusinessProcess => {
            "<task>Task.Review</task><createTaskInPrivilegedMode>true</createTaskInPrivilegedMode>"
        }
        K::Task => {
            r#"<addressing>InformationRegister.Assignments</addressing><addressingAttributes uuid="a0000000-0000-4000-8000-000000000052"><name>Assignee</name><addressingDimension>InformationRegister.Assignments.Dimension.User</addressingDimension></addressingAttributes>"#
        }
        K::Enum => {
            r#"<objectBelonging>Adopted</objectBelonging><extendedConfigurationObject>a0000000-0000-4000-8000-000000000077</extendedConfigurationObject><enumValues uuid="a0000000-0000-4000-8000-000000000053"><name>Pending</name></enumValues>"#
        }
        K::DocumentJournal => {
            r#"<registeredDocuments>Document.Sale</registeredDocuments><columns uuid="a0000000-0000-4000-8000-000000000054"><name>Total</name><indexing>Index</indexing><references>Document.Sale.Attribute.Amount</references></columns>"#
        }
        K::Report => {
            "<variantsStorage>SettingsStorage.Variants</variantsStorage><includeHelpInContents>true</includeHelpInContents>"
        }
        K::ExternalReport => {
            "<variantsStorage>SettingsStorage.Variants</variantsStorage><settingsStorage>SettingsStorage.Settings</settingsStorage><defaultVariantForm>ExternalReport.Sample.Form.Variants</defaultVariantForm>"
        }
        K::DataProcessor | K::ExternalDataProcessor => {
            r#"<attributes uuid="a0000000-0000-4000-8000-000000000055"><name>Input</name></attributes>"#
        }
        _ => unreachable!(),
    };
    let tag = kind.edt_mdo_root().unwrap();
    let xml = format!(
        r#"<{tag} xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="{}"{node}><name>Sample</name>{fields}</{tag}>"#,
        id(1)
    );
    let mut object = decode_edt_mdo(xml.as_bytes(), kind, profile)?;
    for (n, ty) in ResolvedSchema::resolve_cached(kind, profile)
        .produced_types
        .iter()
        .enumerate()
    {
        object.set_generated_type(ty.category, id(10 + 2 * n), id(11 + 2 * n));
    }
    Ok(object)
}

fn roundtrip(kind: K, profile: ProfileId, tag: &str, length: usize) -> Result<()> {
    let refs = references();
    let object = sample(kind, profile)?;
    let spec = db_wire_spec(kind).unwrap();
    let encode = |obj: &IrObject| {
        encode_db_object_row(obj, spec, profile, DbWriteCompat::Modern8_3_27, &refs)
    };
    let row = encode(&object)?;
    let owner = row.at(&[1]).unwrap().as_list().unwrap();
    assert_eq!(owner.len(), length, "{kind:?}");
    assert_eq!(owner[0], Brace::atom(tag));
    let names = decode_db_object_names(&row, spec)?;
    assert_eq!(names.name(), "Sample");
    assert_eq!(names.children.len(), object.children.len());
    let decoded = decode_db_object_row(&row, spec, profile, &refs)?;
    let xml = encode_metadata_xml_with_resolver(&decoded, profile, &refs)?;
    if kind == K::Enum && profile == ProfileId::V8_5_1 {
        assert!(xml.contains("<Color>auto</Color>"));
        let omitted = xml.replace("<Color>auto</Color>", "");
        let value =
            decode_metadata_xml_with_resolver(omitted.as_bytes(), kind, profile, true, &refs)?;
        assert_eq!(encode(&value)?, row);
    }
    let restored = decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &refs)?;
    assert_eq!(encode(&restored)?, row, "{kind:?} XML");
    let mdo = encode_edt_mdo(&restored, profile)?;
    let from_edt = decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
    assert_eq!(encode(&from_edt)?, row, "{kind:?} EDT");
    match kind {
        K::ExchangePlan => {
            assert_eq!(owner[11], Brace::uuid(&id(2)));
            assert_eq!(owner[26], Brace::num(1));
            assert!(xml.contains("<CodeLength>12</CodeLength>"));
        }
        K::ChartOfAccounts => {
            assert!(xml.contains("<MaxExtDimensionCount>4</MaxExtDimensionCount>"));
            assert!(
                xml.contains("<AccountingFlag uuid=")
                    && xml.contains("<ExtDimensionAccountingFlag uuid=")
            );
        }
        K::ChartOfCalculationTypes => assert!(
            xml.contains("ChartOfCalculationTypes.Rates") && xml.contains("<ActionPeriodUse>true")
        ),
        K::ChartOfCharacteristicTypes => {
            assert!(xml.contains("<CharacteristicExtValues>Catalog.Options"))
        }
        K::BusinessProcess => assert!(xml.contains("<Task>Task.Review")),
        K::Task => assert!(
            xml.contains("<AddressingDimension>InformationRegister.Assignments.Dimension.User")
        ),
        K::Enum => assert!(
            xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>")
                && xml.contains("<Name>Pending</Name>")
        ),
        K::DocumentJournal => assert!(xml.contains("Document.Sale.Attribute.Amount")),
        K::ExternalDataProcessor => assert_eq!(owner[5], Brace::str("")),
        K::ExternalReport => assert_eq!(
            &owner[7..=10],
            &[
                Brace::uuid(&id(107)),
                Brace::uuid(&id(108)),
                Brace::uuid(&id(109)),
                Brace::str("")
            ]
        ),
        _ => {}
    }
    Ok(())
}

#[test]
fn application_descriptors_follow_designer_and_edt_profiles() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let newer = profile == ProfileId::V8_5_1;
        for (kind, tag, arity) in [
            (K::ExchangePlan, "37", 51),
            (K::ChartOfCharacteristicTypes, "34", 59),
            (K::ChartOfAccounts, "32", 57),
            (K::ChartOfCalculationTypes, "35", 63),
            (K::BusinessProcess, "30", 49),
            (K::Task, "33", 52),
            (K::Enum, "20", 21),
            (K::DocumentJournal, "26", 17),
            (K::DataProcessor, "17", 12),
            (K::ExternalDataProcessor, "4", 7),
            if newer {
                (K::Report, "20", 19)
            } else {
                (K::Report, "19", 18)
            },
            if newer {
                (K::ExternalReport, "5", 14)
            } else {
                (K::ExternalReport, "4", 13)
            },
        ] {
            roundtrip(kind, profile, tag, arity)
                .with_context(|| format!("{kind:?} {profile:?}"))?;
        }
    }
    Ok(())
}

#[test]
fn enum_palette_color_uses_edt_color_ref() -> Result<()> {
    let profile = ProfileId::V8_5_1;
    let source = format!(
        r#"<mdclass:Enum xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore" uuid="{}"><name>Sample</name>
        <enumValues uuid="{}"><name>Pending</name><color xsi:type="core:ColorRef"><color>Palette.Blue</color></color></enumValues>
        </mdclass:Enum>"#,
        id(1),
        id(2)
    );
    let read = |s: &str| decode_edt_mdo(s.as_bytes(), K::Enum, profile);
    let object = read(&source)?;
    let xml = encode_metadata_xml_with_resolver(&object, profile, &references())?;
    assert!(xml.contains("<Color>pal:Blue</Color>"));
    let edt = encode_edt_mdo(&object, profile)?;
    assert!(edt.contains(r#"<color xsi:type="core:ColorRef">"#));
    assert!(edt.contains("<color>Palette.Blue</color>"));
    assert_eq!(read(&edt)?, object);
    let restored =
        decode_metadata_xml_with_resolver(xml.as_bytes(), K::Enum, profile, true, &references())?;
    assert!(encode_edt_mdo(&restored, profile)?.contains("<color>Palette.Blue</color>"));
    for invalid in [
        source.replace("http://g5.1c.ru/v8/dt/mcore", "urn:wrong"),
        source.replace(
            r#" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#,
            "",
        ),
        source.replace("Palette.Blue", "Palette.Unknown"),
        source.replace("<enumValues ", "<enumValues xmlns:core=\"urn:wrong\" "),
        source.replace("<color>Palette.Blue</color>", "pal:Blue"),
    ] {
        assert!(read(&invalid).is_err());
    }
    Ok(())
}

#[test]
fn exchange_plan_content_preserves_order_and_explicit_allow_only_in_edt() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let plan = sample(K::ExchangePlan, profile)?;
    let blank = encode_edt_mdo(&plan, profile)?;
    let content = concat!(
        "<content><mdObject>Document.Order</mdObject></content>",
        "<content><mdObject>Catalog.Sample</mdObject><autoRecord>Allow</autoRecord></content>",
        "<content><mdObject>Catalog.Other</mdObject><autoRecord>Deny</autoRecord></content>",
    );
    let source = blank.replace(
        "</mdclass:ExchangePlan>",
        &format!("{content}</mdclass:ExchangePlan>"),
    );
    let read = |s: &str| decode_edt_mdo(s.as_bytes(), K::ExchangePlan, profile);
    let decoded = read(&source)?;
    assert_eq!(decoded.exchange_plan_content[0].auto_record, None);
    assert_eq!(
        decoded.exchange_plan_content[1].auto_record.as_deref(),
        Some("Allow")
    );
    let edt = encode_edt_mdo(&decoded, profile)?;
    assert!(edt.split_whitespace().collect::<String>().contains(content));
    assert_eq!(read(&edt)?, decoded);
    let row = |object: &IrObject| {
        encode_db_object_row(
            object,
            db_wire_spec(K::ExchangePlan).unwrap(),
            profile,
            DbWriteCompat::Modern8_3_27,
            &references(),
        )
    };
    assert_eq!(row(&plan)?, row(&decoded)?);
    for invalid in [
        source.replace("mdObject", "autoRecord"),
        source.replace("</content>", "<extra/></content>"),
        source.replace("<mdObject>", "<mdObject flag=\"1\">"),
        source.replace("mdObject", "mdclass:mdObject"),
    ] {
        assert!(read(&invalid).is_err());
    }
    Ok(())
}

#[test]
fn report_writer_revision_is_decoded_before_projecting_to_220() -> Result<()> {
    use ibcmd_format_schema::report::F_AUXILIARY_VARIANT_FORM;
    let mut refs = references();
    for (kind, form) in [
        (K::Report, "Report.Sample.Form.Variants"),
        (K::ExternalReport, "ExternalReport.Sample.Form.Variants"),
    ] {
        if kind == K::Report {
            refs.insert(form, id(110));
        }
        let spec = db_wire_spec(kind).unwrap();
        let mut report = sample(kind, ProfileId::V8_5_1)?;
        for name in ["", form] {
            report.set(F_AUXILIARY_VARIANT_FORM, IrValue::Ref(name.into()));
            let row = encode_db_object_row(
                &report,
                spec,
                ProfileId::V8_5_1,
                DbWriteCompat::Modern8_3_27,
                &refs,
            )?;
            let decoded = decode_db_object_row(&row, spec, ProfileId::V8_3_27, &refs)?;
            assert_eq!(
                decoded.get(F_AUXILIARY_VARIANT_FORM),
                report.get(F_AUXILIARY_VARIANT_FORM)
            );
            let xml = encode_metadata_xml_with_resolver(&decoded, ProfileId::V8_3_27, &refs);
            if name.is_empty() {
                let xml = xml?;
                assert!(!xml.contains("AuxiliaryVariantForm"));
                assert!(
                    xml.contains("<VariantsStorage>SettingsStorage.Variants</VariantsStorage>")
                );
            } else {
                assert!(
                    xml.unwrap_err()
                        .to_string()
                        .contains("AuxiliaryVariantForm")
                );
            }
        }
    }
    Ok(())
}

#[test]
fn enum_value_automatic_color_is_implicit_in_220() -> Result<()> {
    use ibcmd_format_schema::enum_object::F_ENUM_VALUE_COLOR;
    let refs = references();
    let spec = db_wire_spec(K::Enum).unwrap();
    let row = encode_db_object_row(
        &sample(K::Enum, ProfileId::V8_5_1)?,
        spec,
        ProfileId::V8_5_1,
        DbWriteCompat::Modern8_3_27,
        &refs,
    )?;
    let mut decoded = decode_db_object_row(&row, spec, ProfileId::V8_3_27, &refs)?;
    let xml = encode_metadata_xml_with_resolver(&decoded, ProfileId::V8_3_27, &refs)?;
    assert!(xml.contains("<Name>Pending</Name>"));
    assert!(!xml.contains("<Color>"));
    let modern = encode_metadata_xml_with_resolver(&decoded, ProfileId::V8_5_1, &refs)?;
    assert!(modern.contains("<Color>auto</Color>"));

    decoded.children[0].set(F_ENUM_VALUE_COLOR, IrValue::Str("pal:Red".into()));
    let err = encode_metadata_xml_with_resolver(&decoded, ProfileId::V8_3_27, &refs).unwrap_err();
    assert!(err.to_string().contains("EnumValue.Color"));
    Ok(())
}

#[test]
fn legacy_layouts_are_read_without_rewriting_the_stored_rows() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let refs = references();
    for (kind, tag, len) in [
        (K::ExchangePlan, 32, 45),
        (K::ExchangePlan, 33, 46),
        (K::ExchangePlan, 34, 47),
        (K::ExchangePlan, 35, 49),
        (K::ExchangePlan, 36, 50),
        (K::ChartOfAccounts, 30, 54),
        (K::ChartOfCharacteristicTypes, 32, 56),
        (K::ChartOfCharacteristicTypes, 33, 57),
        (K::BusinessProcess, 28, 46),
        (K::BusinessProcess, 29, 47),
        (K::Task, 31, 49),
        (K::Enum, 18, 19),
        (K::Enum, 19, 20),
        (K::DocumentJournal, 25, 17),
        (K::DataProcessor, 16, 12),
    ] {
        let spec = db_wire_spec(kind).unwrap();
        let current = encode_db_object_row(
            &sample(kind, profile)?,
            spec,
            profile,
            DbWriteCompat::Modern8_3_27,
            &refs,
        )?;
        let mut old = current.clone();
        let owner = old.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        owner.truncate(len);
        owner[0] = Brace::num(tag);
        let decoded = decode_db_object_row(&old, spec, profile, &refs)
            .with_context(|| format!("{kind:?} {tag}"))?;
        assert_eq!(
            decoded.get(F_NAME).and_then(IrValue::as_str),
            Some("Sample")
        );
        assert_eq!(
            encode_db_object_row(&decoded, spec, profile, DbWriteCompat::Modern8_3_27, &refs)?,
            current
        );
        old.as_list_mut().unwrap()[1].as_list_mut().unwrap().pop();
        assert!(decode_db_object_row(&old, spec, profile, &refs).is_err());
    }
    Ok(())
}

#[test]
fn chart_standard_section_survives_a_designer_round_trip() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let refs = references();
    let kind = K::ChartOfAccounts;
    let spec = db_wire_spec(kind).unwrap();
    let mut object = sample(kind, profile)?;
    object.set(
        F_STANDARD_TABULAR_SECTIONS,
        IrValue::StandardTabularSections(vec![ibcmd_ir::ir::StandardSectionIr {
            name: "ExtDimensionTypes".to_owned(),
            synonym: vec![("en".into(), "Dimensions".into())],
            comment: "A & B".to_owned(),
            tool_tip: vec![],
            fill_checking: "ShowError".to_owned(),
            attributes: vec![],
        }]),
    );
    let mdo = encode_edt_mdo(&object, profile)?;
    let edt = decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
    assert_eq!(
        edt.get(F_STANDARD_TABULAR_SECTIONS),
        object.get(F_STANDARD_TABULAR_SECTIONS)
    );
    let row = encode_db_object_row(&object, spec, profile, DbWriteCompat::Modern8_3_27, &refs)?;
    let decoded = decode_db_object_row(&row, spec, profile, &refs)?;
    let xml = encode_metadata_xml_with_resolver(&decoded, profile, &refs)?;
    assert!(xml.contains("A &amp; B"));
    let restored = decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &refs)?;
    assert_eq!(
        restored.get(F_STANDARD_TABULAR_SECTIONS),
        object.get(F_STANDARD_TABULAR_SECTIONS)
    );
    let quoted = xml.replace(
        r#"name="ExtDimensionTypes""#,
        r#"name="Dimension&quot;Types""#,
    );
    let parsed = decode_metadata_xml_with_resolver(quoted.as_bytes(), kind, profile, true, &refs)?;
    let encoded = encode_metadata_xml_with_resolver(&parsed, profile, &refs)?;
    assert!(encoded.contains(r#"name="Dimension&quot;Types""#));
    let restored =
        decode_metadata_xml_with_resolver(encoded.as_bytes(), kind, profile, true, &refs)?;
    assert_eq!(
        restored.get(F_STANDARD_TABULAR_SECTIONS),
        parsed.get(F_STANDARD_TABULAR_SECTIONS)
    );
    Ok(())
}
