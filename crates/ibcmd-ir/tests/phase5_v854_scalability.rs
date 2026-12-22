//! Phase 5 end-to-end scalability proof for `ProfileId::V8_5_4` (`XML 2.22`).
//!
//! Demonstrates that adding a new 1C platform profile (`8.5.4+`, Designer XML
//! `2.22`) requires ONLY declarative `ProfileDelta` data in `ibcmd-format-schema`
//! with ZERO duplicated codecs across:
//! - Metadata objects (`Configuration`, `Subsystem`, `Language`, `Role`,
//!   `CommonModule`, `Catalog`)
//! - Designer XML (`2.20` / `2.21` / `2.22`)
//! - EDT `.mdo` & inline `<languages>`
//! - CF/1CD Brace rows & tuples
//! - `.si` service-cache projections
//! - Managed Forms (`FormIr`, `migrate_form_xml`, brace root/item trailers)

use ibcmd_format_schema::form_xml_order::child_order_2_21;
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, configuration as cfg_schema, form as form_schema,
    language as lang_schema, subsystem as sub_schema,
};
use ibcmd_ir::brace_codec::{
    decode_form_item_tail, decode_form_root_trailer, decode_subsystem_row, decode_tuple,
    encode_form_item_tail, encode_form_root_trailer, encode_subsystem_row, encode_tuple,
};
use ibcmd_ir::edt_codec::{
    decode_edt_inline_entity, decode_edt_mdo, encode_edt_inline_entity_with_eol,
    encode_edt_mdo_with_eol,
};
use ibcmd_ir::form_xml_codec::migrate_form_xml;
use ibcmd_ir::ir::{IrObject, IrValue, MapResolver, PictureIr};
use ibcmd_ir::migrate::migrate_object;
use ibcmd_ir::si_project::project_subsystem_si;
use ibcmd_ir::xml_codec::{decode_metadata_xml, encode_metadata_xml};

#[test]
fn all_16_object_kinds_resolve_and_validate_cleanly_for_v8_5_4() {
    assert_eq!(ProfileId::V8_5_4.xml_version(), "2.22");
    assert_eq!(ProfileId::V8_5_4.parent(), Some(ProfileId::V8_5_1));

    for &kind in ObjectKind::ALL {
        let s_220 = ResolvedSchema::resolve(kind, ProfileId::V8_3_27);
        let s_221 = ResolvedSchema::resolve(kind, ProfileId::V8_5_1);
        let s_222 = ResolvedSchema::resolve(kind, ProfileId::V8_5_4);

        s_220.validate_completeness().unwrap_or_else(|e| {
            panic!("V8_3_27 invariant failed for {kind:?}: {e}");
        });
        s_221.validate_completeness().unwrap_or_else(|e| {
            panic!("V8_5_1 invariant failed for {kind:?}: {e}");
        });
        s_222.validate_completeness().unwrap_or_else(|e| {
            panic!("V8_5_4 invariant failed for {kind:?}: {e}");
        });

        // 8.5.4 writes an additional four-member options suffix for the
        // root only. All earlier root coordinates must remain identical.
        if kind == ObjectKind::Configuration {
            assert_eq!(s_221.revision.revision_tag, "76");
            assert_eq!(s_222.revision.revision_tag, "79");
            assert_eq!(s_222.revision.arity, s_221.revision.arity + 4);
            assert!(s_222.revision.slots.starts_with(s_221.revision.slots));
        } else if kind == ObjectKind::CommonTemplate {
            assert_eq!(s_221.revision.revision_tag, "4");
            assert_eq!(s_222.revision.revision_tag, "5");
        } else if s_221
            .field(ibcmd_format_schema::basic_form::F_FORM_TYPE)
            .is_some()
        {
            assert_eq!(s_221.revision.revision_tag, "14");
            assert_eq!(s_222.revision.revision_tag, "15", "{kind:?} form revision");
        } else {
            assert_eq!(
                s_222.revision.revision_tag, s_221.revision.revision_tag,
                "{kind:?} V8_5_4 revision tag diverged unexpectedly"
            );
        }
        assert!(
            s_222.fields.len() >= s_221.fields.len(),
            "{kind:?} V8_5_4 lost inherited fields"
        );
    }
}

#[test]
fn configuration_v8_5_4_enforces_compatibility_delta_across_migration_and_xml() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let cfg_bytes =
        std::fs::read(repo_root.join(
            "tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/Configuration.xml",
        ))
        .expect("read real 8.5.1 Configuration.xml fixture");
    let mut cfg = decode_metadata_xml(
        &cfg_bytes,
        ObjectKind::Configuration,
        ProfileId::V8_5_1,
        false,
    )
    .expect("decode real 8.5.1 Configuration.xml");

    cfg.set(
        cfg_schema::F_COMPATIBILITY_MODE,
        IrValue::Enum(Some("Version8_1".to_owned())),
    );

    // Version8_1 is permitted on 8.3.27 and 8.5.1.
    migrate_object(&mut cfg, ProfileId::V8_3_27, ProfileId::V8_5_1)
        .expect("Version8_1 is valid in V8_5_1");
    let xml_221 = encode_metadata_xml(&cfg, ProfileId::V8_5_1).unwrap();
    assert!(xml_221.contains("version=\"2.21\""));
    assert!(xml_221.contains("<CompatibilityMode>Version8_1</CompatibilityMode>"));

    // The storage writer may stage legacy rows for upgrade. Ordinary
    // profile conversion and publication must still refuse Version8_1.
    let mig_err = migrate_object(&mut cfg, ProfileId::V8_5_1, ProfileId::V8_5_4)
        .expect_err("V8_5_4 must refuse CompatibilityMode=Version8_1");
    assert!(mig_err.to_string().contains("Version8_1"));

    let xml_err = encode_metadata_xml(&cfg, ProfileId::V8_5_4)
        .expect_err("XML 2.22 encoder must refuse CompatibilityMode=Version8_1");
    assert!(xml_err.to_string().contains("Version8_1"));

    let schema = ResolvedSchema::resolve_cached(ObjectKind::Configuration, ProfileId::V8_5_4);
    let brace_err = encode_tuple(&cfg, schema, &MapResolver::default())
        .expect_err("profile conversion must refuse CompatibilityMode=Version8_1");
    assert!(brace_err.to_string().contains("Version8_1"));

    // Updating CompatibilityMode to Version8_5_1 unlocks V8_5_4 (XML 2.22) cleanly.
    cfg.set(
        cfg_schema::F_COMPATIBILITY_MODE,
        IrValue::Enum(Some("Version8_5_1".to_owned())),
    );
    migrate_object(&mut cfg, ProfileId::V8_5_1, ProfileId::V8_5_4).unwrap();
    let xml_222 = encode_metadata_xml(&cfg, ProfileId::V8_5_4).unwrap();
    assert!(xml_222.contains("version=\"2.22\""));
    assert!(xml_222.contains("<CompatibilityMode>Version8_5_1</CompatibilityMode>"));

    let decoded_222 = decode_metadata_xml(
        xml_222.as_bytes(),
        ObjectKind::Configuration,
        ProfileId::V8_5_4,
        true,
    )
    .unwrap();
    assert_eq!(
        decoded_222.get(cfg_schema::F_COMPATIBILITY_MODE),
        Some(&IrValue::Enum(Some("Version8_5_1".to_owned())))
    );
}

#[test]
fn subsystem_four_way_convergence_xml_edt_brace_si_on_v8_5_4() {
    let mut resolver = MapResolver::default();
    resolver.insert("Catalog.Items", "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    resolver.insert("Catalog.Partners", "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
    resolver.insert(
        "Subsystem.Sales.Subsystem.Orders",
        "cccccccc-cccc-cccc-cccc-cccccccccccc",
    );

    let mut sub = IrObject::new(
        ObjectKind::Subsystem,
        "dddddddd-dddd-dddd-dddd-dddddddddddd",
    );
    sub.set(sub_schema::F_NAME, IrValue::Str("Sales".to_owned()));
    sub.set(
        sub_schema::F_SYNONYM,
        IrValue::Localized(vec![("ru".to_owned(), "Продажи".to_owned())]),
    );
    sub.set(sub_schema::F_COMMENT, IrValue::Str(String::new()));
    sub.set(sub_schema::F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(true));
    sub.set(
        sub_schema::F_INCLUDE_IN_COMMAND_INTERFACE,
        IrValue::Bool(true),
    );
    sub.set(sub_schema::F_USE_ONE_COMMAND, IrValue::Bool(false));
    sub.set(
        sub_schema::F_EXPLANATION,
        IrValue::Localized(vec![("ru".to_owned(), "Раздел продаж".to_owned())]),
    );
    sub.set(sub_schema::F_PICTURE, IrValue::Picture(PictureIr::Empty));
    sub.set(
        sub_schema::F_CONTENT,
        IrValue::RefList(vec![
            "Catalog.Items".to_owned(),
            "Catalog.Partners".to_owned(),
        ]),
    );
    sub.child_names.push("Orders".to_owned());
    sub.child_uuids
        .push("cccccccc-cccc-cccc-cccc-cccccccccccc".to_owned());

    // 1. Designer XML 2.22 <-> IR
    let xml_222 = encode_metadata_xml(&sub, ProfileId::V8_5_4).unwrap();
    assert!(xml_222.contains("version=\"2.22\""));
    let from_xml = decode_metadata_xml(
        xml_222.as_bytes(),
        ObjectKind::Subsystem,
        ProfileId::V8_5_4,
        true,
    )
    .unwrap();
    assert_eq!(from_xml.uuid, sub.uuid);
    assert_eq!(from_xml.fields, sub.fields);
    assert_eq!(from_xml.child_names, vec!["Orders".to_owned()]);

    // 2. EDT .mdo <-> IR
    let mdo = encode_edt_mdo_with_eol(&sub, ProfileId::V8_5_4, "\r\n").unwrap();
    assert!(mdo.contains("<mdclass:Subsystem"));
    let from_mdo =
        decode_edt_mdo(mdo.as_bytes(), ObjectKind::Subsystem, ProfileId::V8_5_4).unwrap();
    assert_eq!(from_mdo.uuid, sub.uuid);
    let mut mdo_fields = from_mdo.fields.clone();
    assert_eq!(
        mdo_fields.remove(&ibcmd_format_schema::md_object::F_OBJECT_BELONGING),
        Some(IrValue::Str("Native".to_owned()))
    );
    assert_eq!(mdo_fields, sub.fields);
    assert_eq!(from_mdo.child_names, vec!["Orders".to_owned()]);

    // 3. Brace Config row <-> IR
    let brace_row = encode_subsystem_row(&sub, ProfileId::V8_5_4, &resolver).unwrap();
    let from_brace = decode_subsystem_row(&brace_row, ProfileId::V8_5_4, &resolver).unwrap();
    assert_eq!(from_brace.uuid, sub.uuid);
    assert_eq!(from_brace.fields, sub.fields);
    assert_eq!(from_brace.child_uuids, sub.child_uuids);

    // 4. `.si` service-cache projection is identical across 2.20, 2.21, and 2.22.
    let si_220 = project_subsystem_si(&from_brace, ProfileId::V8_3_27, &resolver).unwrap();
    let si_221 = project_subsystem_si(&from_brace, ProfileId::V8_5_1, &resolver).unwrap();
    let si_222 = project_subsystem_si(&from_brace, ProfileId::V8_5_4, &resolver).unwrap();
    assert_eq!(si_220, si_221);
    assert_eq!(si_221, si_222);
    assert_eq!(
        si_222.content_uuids_reversed,
        vec![
            "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_owned(),
            "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".to_owned(),
        ]
    );
    assert_eq!(
        si_222.explanation,
        vec![("ru".to_owned(), "Раздел продаж".to_owned())]
    );
}

#[test]
fn language_inline_edt_and_brace_round_trip_on_v8_5_4() {
    let mut lang = IrObject::new(ObjectKind::Language, "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee");
    lang.set(lang_schema::F_NAME, IrValue::Str("English".to_owned()));
    lang.set(
        lang_schema::F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "English".to_owned())]),
    );
    lang.set(lang_schema::F_COMMENT, IrValue::Str(String::new()));
    lang.set(lang_schema::F_LANGUAGE_CODE, IrValue::Str("en".to_owned()));

    let xml_222 = encode_metadata_xml(&lang, ProfileId::V8_5_4).unwrap();
    assert!(xml_222.contains("version=\"2.22\""));

    let edt_inline =
        encode_edt_inline_entity_with_eol(&lang, ProfileId::V8_5_4, "languages", "  ", "\r\n")
            .unwrap();
    let from_edt = decode_edt_inline_entity(
        edt_inline.as_bytes(),
        ObjectKind::Language,
        ProfileId::V8_5_4,
    )
    .unwrap();
    let mut edt_fields = from_edt.fields.clone();
    assert_eq!(
        edt_fields.remove(&lang_schema::F_OBJECT_BELONGING),
        Some(IrValue::Str("Native".to_owned()))
    );
    assert_eq!(edt_fields, lang.fields);

    let resolver = MapResolver::default();
    let schema = ResolvedSchema::resolve(ObjectKind::Language, ProfileId::V8_5_4);
    let brace = encode_tuple(&lang, &schema, &resolver).unwrap();
    let from_brace = decode_tuple(&brace, &schema, &resolver).unwrap();
    assert_eq!(from_brace.uuid, lang.uuid);
    assert_eq!(from_brace.fields, lang.fields);
}

#[test]
fn managed_forms_upgrade_to_v8_5_4_and_round_trip_brace_trailers_fail_closed() {
    let input_220 = concat!(
        "<Form>\r\n",
        "\t<WindowOpeningMode>LockOwnerWindow</WindowOpeningMode>\r\n",
        "\t<CommandBarLocation>Top</CommandBarLocation>\r\n",
        "\t<ChildItems>\r\n",
        "\t\t<Table name=\"Rows\" id=\"1\">\r\n",
        "\t\t\t<HorizontalLines>false</HorizontalLines>\r\n",
        "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
        "\t\t</Table>\r\n",
        "\t\t<Button name=\"Ok\" id=\"2\">\r\n",
        "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
        "\t\t\t<BackColor>auto</BackColor>\r\n",
        "\t\t</Button>\r\n",
        "\t\t<InputField name=\"Code\" id=\"3\">\r\n",
        "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
        "\t\t</InputField>\r\n",
        "\t</ChildItems>\r\n",
        "</Form>\r\n",
    );

    // 1. Direct single-pass V8_3_27 -> V8_5_4 form XML upgrade.
    let upgraded_222 = migrate_form_xml(
        input_220,
        ProfileId::V8_3_27,
        ProfileId::V8_5_4,
        child_order_2_21,
    )
    .unwrap();
    assert!(upgraded_222.contains("<Group>Vertical</Group>"));
    assert!(upgraded_222.contains("<WindowOpeningMode>LockOwner</WindowOpeningMode>"));
    assert!(upgraded_222.contains("<ShowCommandBar>true</ShowCommandBar>"));
    assert!(upgraded_222.contains("<HorizontalLinesBWA>false</HorizontalLinesBWA>"));
    assert!(upgraded_222.contains("<ButtonImportance>Main</ButtonImportance>"));
    assert!(upgraded_222.contains("<MarkRequiredComplete>true</MarkRequiredComplete>"));
    assert!(!upgraded_222.contains("<BackColor>auto</BackColor>"));

    // 2. Idempotent V8_5_1 -> V8_5_4 pass preserves all 8.5.1+ properties.
    let preserved_222 = migrate_form_xml(
        &upgraded_222,
        ProfileId::V8_5_1,
        ProfileId::V8_5_4,
        child_order_2_21,
    )
    .unwrap();
    assert_eq!(preserved_222, upgraded_222);

    // 3. Fail-closed refusal of lossy downgrade V8_5_4 -> V8_3_27.
    let downgrade_err = migrate_form_xml(
        &upgraded_222,
        ProfileId::V8_5_4,
        ProfileId::V8_3_27,
        child_order_2_21,
    )
    .expect_err("lossy V8_5_4 -> V8_3_27 downgrade must fail closed");
    assert!(
        downgrade_err.to_string().contains("cannot be represented"),
        "unexpected error: {downgrade_err}"
    );

    // 4. Direct Brace trailer/tail round-trip for Form root & FormTable on V8_5_4.
    let resolver = MapResolver::default();
    let mut form_root = IrObject::new(ObjectKind::Form, "");
    form_root.set(
        form_schema::F_FORM_CHILD_ITEMS_TITLE_LOCATION,
        IrValue::Enum(Some("Top".to_owned())),
    );
    let base_trailer: Vec<ibcmd_restructure::brace::Brace> = (0..12)
        .map(|_| ibcmd_restructure::brace::Brace::atom("0"))
        .collect();
    let root_trailer =
        encode_form_root_trailer(&form_root, &base_trailer, ProfileId::V8_5_4, &resolver).unwrap();
    let root_decoded =
        decode_form_root_trailer(&root_trailer, ProfileId::V8_5_4, &resolver).unwrap();
    assert_eq!(
        root_decoded.get(form_schema::F_FORM_CHILD_ITEMS_TITLE_LOCATION),
        Some(&IrValue::Enum(Some("Top".to_owned())))
    );

    let mut table = IrObject::new(ObjectKind::FormTable, "");
    table.set(
        form_schema::F_TABLE_HIERARCHY_PANEL_LOCATION,
        IrValue::Enum(Some("None".to_owned())),
    );
    table.set(
        form_schema::F_TABLE_MARK_REQUIRED_COMPLETE,
        IrValue::Enum(Some("false".to_owned())),
    );
    table.set(
        form_schema::F_TABLE_CELL_HYPERLINKS_REPRESENTATION,
        IrValue::Enum(Some("DontShow".to_owned())),
    );
    let table_tail = encode_form_item_tail(&table, &[], ProfileId::V8_5_4, &resolver).unwrap();
    let table_decoded = decode_form_item_tail(
        ObjectKind::FormTable,
        "73",
        &table_tail,
        ProfileId::V8_5_4,
        &resolver,
    )
    .unwrap();
    assert_eq!(
        table_decoded.get(form_schema::F_TABLE_HIERARCHY_PANEL_LOCATION),
        Some(&IrValue::Enum(Some("None".to_owned())))
    );
    assert_eq!(
        table_decoded.get(form_schema::F_TABLE_MARK_REQUIRED_COMPLETE),
        Some(&IrValue::Enum(Some("false".to_owned())))
    );
    assert_eq!(
        table_decoded.get(form_schema::F_TABLE_CELL_HYPERLINKS_REPRESENTATION),
        Some(&IrValue::Enum(Some("DontShow".to_owned())))
    );
}
