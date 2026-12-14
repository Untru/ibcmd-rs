//! Read-only reference from an already tracked native file fixture; no platform process.
use flate2::read::GzDecoder;
use ibcmd_filedb::{ConfigRow, FileDb};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{COMMON_FORM_KIND, rows},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapInput, BootstrapOptions, plan},
    names::deflate,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use uuid::Uuid;

struct Scratch {
    path: PathBuf,
}
impl Scratch {
    fn new() -> Self {
        let root = std::env::var_os("IBCMD_TEST_TEMP_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = root.join(format!("ibcmd-rs-bootstrap-common-form-{}", Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self { path }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if std::env::var("IBCMD_TEST_KEEP_FIXTURES").as_deref() != Ok("1") {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
fn logical(rows: Vec<ConfigRow>) -> BTreeMap<String, Vec<u8>> {
    let mut parts = BTreeMap::<String, Vec<ConfigRow>>::new();
    for row in rows {
        parts
            .entry(row.file_name.to_ascii_lowercase())
            .or_default()
            .push(row);
    }
    parts
        .into_iter()
        .map(|(name, mut parts)| {
            parts.sort_by_key(|row| row.part_no);
            let total = parts.first().unwrap().data_size;
            let mut bytes = Vec::new();
            for (part, row) in parts.into_iter().enumerate() {
                assert_eq!(row.part_no as usize, part);
                bytes.extend(row.binary);
            }
            assert_eq!(bytes.len() as u64, total);
            (name, bytes)
        })
        .collect()
}
struct Reference {
    _scratch: Scratch,
    input: BootstrapInput,
    native_params: BTreeMap<String, Vec<u8>>,
    body: String,
}
fn reference() -> Reference {
    let scratch = Scratch::new();
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let mut plain = Vec::new();
    GzDecoder::new(std::fs::File::open(fixtures.join("default-button.1CD.gz")).unwrap())
        .read_to_end(&mut plain)
        .unwrap();
    let data_file = scratch.path.join("1Cv8.1CD");
    std::fs::File::create(&data_file)
        .unwrap()
        .write_all(&plain)
        .unwrap();
    let mut db = FileDb::open(&data_file).unwrap();
    let staged_rows = logical(db.config_rows("CONFIG").unwrap());
    let native_params = logical(db.config_rows("PARAMS").unwrap());
    let mut params = BTreeMap::new();
    params.insert("DBNames".into(), native_params["dbnames"].clone());
    let identity =
        ibcmd_restructure_engine::restructure::plan::configuration_uuid(&staged_rows["root"])
            .unwrap();
    let root = ibcmd_metadata_model::metadata_model::brace::parse_row(
        &inflate_complete_row(&staged_rows[&identity]).unwrap(),
    )
    .unwrap();
    let facts =
        ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts(&root)
            .unwrap();
    let form = &facts
        .children
        .iter()
        .find(|(kind, _)| kind == COMMON_FORM_KIND)
        .unwrap()
        .1[0];
    let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route(
            COMMON_FORM_KIND,
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::FormModule,
        )
        .unwrap();
    let body = format!("{form}{}", route.suffix());
    let input = BootstrapInput {
        active_rows: BTreeMap::new(),
        staged_rows,
        params,
        files: BTreeMap::new(),
        schema: b"{0,{0}}".to_vec(),
    };
    Reference {
        _scratch: scratch,
        input,
        native_params,
        body,
    }
}
#[test]
fn native_common_form_service_caches_are_reproducible() {
    let reference = reference();
    let result = plan(&reference.input, &BootstrapOptions::default()).unwrap();
    assert!(result.created_tables.is_empty());
    let mut compared = 0;
    for row in &result.params {
        if row.name.ends_with(".si") {
            assert_eq!(
                inflate_complete_row(&row.bytes).unwrap(),
                inflate_complete_row(&reference.native_params[&row.name]).unwrap(),
                "{}",
                row.name
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 16);
    // Same-OS Windows File evidence: CommonForm adds no generated types.
    let index = ibcmd_restructure_engine::restructure::caches::type_index::TypeIndex::parse(
        &inflate_complete_row(&reference.native_params[rows::TYPE_INDEX]).unwrap(),
    )
    .unwrap();
    assert!(
        index
            .sections
            .iter()
            .all(|section| section.entries.is_empty())
    );
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(
                inflate_complete_row(&reference.native_params[rows::TYPE_SETS]).unwrap()
            )
        ),
        "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755"
    );
}
#[test]
fn a_common_form_bundle_must_match_its_declared_versions_inventory() {
    let mut reference = reference();
    reference.input.staged_rows.remove(&reference.body);
    // A listed but missing body is still an inconsistent stage.
    let error = plan(&reference.input, &BootstrapOptions::default()).unwrap_err();
    assert!(
        format!("{error:#}").contains("initial versions inventory differs"),
        "{error:#}"
    );
    // Native combined Coverage contains real bodyless managed and ordinary
    // CommonForms on both profiles. When the inventory itself has no body,
    // the native service state still contains the form's descriptor entry.
    // See initial-bodyless-common-forms-20261203.md.
    let names = reference
        .input
        .staged_rows
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    reference.input.staged_rows.insert(
        "versions".into(),
        deflate(&ibcmd_metadata_model::metadata_model::root::versions_row(
            &names,
            || Uuid::new_v4().to_string(),
        ))
        .unwrap(),
    );
    let result = plan(&reference.input, &BootstrapOptions::default()).unwrap();
    assert!(!result.asset_rows.contains(&reference.body));
    assert!(result.created_tables.is_empty());
    let mut compared = 0;
    for row in &result.params {
        if row.name.ends_with(".si") {
            assert_eq!(
                inflate_complete_row(&row.bytes).unwrap(),
                inflate_complete_row(&reference.native_params[&row.name]).unwrap(),
                "{}",
                row.name
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 16);
}
#[test]
fn malformed_managed_form_bundles_are_refused_before_output() {
    let mut reference = reference();
    for bytes in [
        vec![42],
        deflate(b"not a form").unwrap(),
        deflate(br#"{999,{0},""}"#).unwrap(),
        deflate(br#"{4,{999},""}"#).unwrap(),
    ] {
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), bytes);
        assert!(plan(&reference.input, &BootstrapOptions::default()).is_err());
    }
}

#[test]
fn the_source_writer_form_envelope_is_admitted_unchanged() {
    let mut reference = reference();
    let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/></Form>"#;
    let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
        xml,
        Some(b"// own module"),
        None,
    )
    .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    assert_eq!(
        ibcmd_1c_text::split_1c_braced_fields(text, 0)
            .unwrap()
            .len(),
        7
    );
    reference
        .input
        .staged_rows
        .insert(reference.body.clone(), packed.blob);
    let result = plan(&reference.input, &BootstrapOptions::default()).unwrap();
    assert!(result.asset_rows.contains(&reference.body));
    for replacement in [
        r#""FormCommandBar",{999},{1,0}"#,
        r#""FormCommandBar",{1,0},{1,1}"#,
    ] {
        let broken = text.replacen(r#""FormCommandBar",{1,0},{1,0}"#, replacement, 1);
        assert_ne!(broken, text);
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        assert!(
            plan(&reference.input, &BootstrapOptions::default()).is_err(),
            "{replacement}"
        );
    }
}

#[test]
fn native_envelope_counts_and_footer_are_checked_before_output() {
    use ibcmd_form_schema::{FormBodyEnvelopeSchema, FormBodyFieldRole};
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let fields = ibcmd_1c_text::split_1c_braced_fields(text, 0)
        .unwrap()
        .iter()
        .map(|field| field.to_string())
        .collect::<Vec<_>>();
    let schema = FormBodyEnvelopeSchema::from_raw("4", fields.len()).unwrap();
    // Counted columns move both settings records; neither can satisfy the count.
    let attribute = r#"{4,1,{9,{1},0,"A",{1,0},{"Pattern",{"S"}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,1,{5,13,0,"Col",{1,0},{"Pattern",{"S"}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0},{0,0},{0,0}}}"#;
    let attr_slot = schema
        .roles()
        .iter()
        .position(|r| *r == FormBodyFieldRole::Attributes)
        .unwrap();
    for broken in [
        "{4,0,0,0,{#base64:!}}",
        "{4,0,0,0,{999}}",
        "{4,0,0,0,{#base64x:!}}",
    ] {
        let mut invalid = fields.clone();
        invalid[attr_slot] = broken.into();
        reference.input.staged_rows.insert(
            reference.body.clone(),
            deflate(format!("{{{}}}", invalid.join(",")).as_bytes()).unwrap(),
        );
        assert!(
            plan(&reference.input, &BootstrapOptions::default()).is_err(),
            "{broken}"
        );
    }
    let mut complete = fields.clone();
    for (role, value) in [
        (FormBodyFieldRole::Attributes, attribute),
        (
            FormBodyFieldRole::Parameters,
            r#"{0,1,{0,"P",{"Pattern"},0}}"#,
        ),
    ] {
        let slot = schema.roles().iter().position(|r| *r == role).unwrap();
        complete[slot] = value.to_owned();
    }
    let complete = format!("{{{}}}", complete.join(","));
    for (value, expected) in [
        (complete.clone(), true),
        (complete.replacen(r#""Col""#, "{999}", 1), false),
        (complete.replacen(r#""Col""#, r#""Col" "extra""#, 1), false),
        (
            complete.replacen(r#""Col",{1,0}"#, r#""Col",{1,1}"#, 1),
            false,
        ),
        (
            complete.replacen(
                "{0,0},{0,0},0,0,0,1,{5,13,",
                "{0,0},{0,1},0,0,0,1,{5,13,",
                1,
            ),
            false,
        ),
        (
            complete.replacen(
                "{0,0},{0,0},0,0,0,1,{5,13,",
                "{0,0},{0,1,{0}},0,0,0,1,{5,13,",
                1,
            ),
            true,
        ),
        (
            complete.replacen(
                "{0,0},{0,0},0,0,0,1,{5,13,",
                "{0,1},{0,0},0,0,0,1,{5,13,",
                1,
            ),
            false,
        ),
        (
            complete.replacen(
                "{0,0},{0,0},0,0,0,1,{5,13,",
                "{0,0},{0,1,{18446744073709551615}},0,0,0,1,{5,13,",
                1,
            ),
            false,
        ),
        (
            complete.replacen(
                "{0,0},{0,0},0,0,0,1,{5,13,",
                "{0,0},{0,18446744073709551615},0,0,0,1,{5,13,",
                1,
            ),
            false,
        ),
        (
            complete.replacen("{0,0},0},{0,0},{0,0}}}", "{0,1},0},{0,0},{0,0}}}", 1),
            false,
        ),
        (
            complete.replacen("{0,0},0},{0,0},{0,0}}}", "{0,0},0},{0,1},{0,0}}}", 1),
            false,
        ),
        (
            complete.replacen("{0,0},0},{0,0},{0,0}}}", "{0,0},0},{0,0},{0,1}}}", 1),
            false,
        ),
        (complete.replacen(",1,{5,13,", ",2,{5,13,", 1), false),
        (complete.replacen(",1,{5,13,", ",0,{5,13,", 1), false),
        (complete.replacen(",1,{5,13,", ",1,{99,13,", 1), false),
        (
            complete.replacen(",1,{5,13,", ",18446744073709551615,{5,13,", 1),
            false,
        ),
    ] {
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(value.as_bytes()).unwrap());
        assert_eq!(
            plan(&reference.input, &BootstrapOptions::default()).is_ok(),
            expected
        );
    }
    for (role, value) in [
        (FormBodyFieldRole::Parameters, "{0,1}"),
        (
            FormBodyFieldRole::Parameters,
            r#"{0,1,{999,"P",{"Pattern"},0,{999}}}"#,
        ),
        (
            FormBodyFieldRole::Parameters,
            r#"{0,1,{999,"P",{"Pattern"},0}}"#,
        ),
        (
            FormBodyFieldRole::Parameters,
            r#"{0,1,{0,"P",{"Pattern"}}}"#,
        ),
        (
            FormBodyFieldRole::Parameters,
            r#"{0,1,{0,"P",{"Pattern"},0,{999}}}"#,
        ),
        (
            FormBodyFieldRole::Attributes,
            r#"{4,1,{9,{1},0,"A",{1,0},{"Pattern"}}}"#,
        ),
        (FormBodyFieldRole::Commands, "{0,0,{0}}"),
        (FormBodyFieldRole::Attributes, "{4,999}"),
        (FormBodyFieldRole::AdoptionFlag, "99"),
        (FormBodyFieldRole::BaseForm, "{99}"),
    ] {
        let mut broken = fields.clone();
        let index = schema
            .roles()
            .iter()
            .position(|candidate| *candidate == role)
            .unwrap();
        broken[index] = value.into();
        reference.input.staged_rows.insert(
            reference.body.clone(),
            deflate(format!("{{{}}}", broken.join(",")).as_bytes()).unwrap(),
        );
        assert!(
            plan(&reference.input, &BootstrapOptions::default()).is_err(),
            "{role:?}"
        );
    }
    for broken in [
        format!("{text}{{0}}"),
        format!("{{{},0}}", fields.join(",")),
        format!("{{{}}}", fields[..fields.len() - 1].join(",")),
    ] {
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        assert!(plan(&reference.input, &BootstrapOptions::default()).is_err());
    }
}

#[test]
fn a_valid_root_trailer_cannot_replace_the_required_form_prefix() {
    let mut reference = reference();
    let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/></Form>"#, None, None).unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    let plain = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let fields = ibcmd_1c_text::split_1c_braced_fields(plain, 0).unwrap();
    let root = ibcmd_1c_text::split_1c_braced_fields(fields[1], 0).unwrap();
    assert_eq!(root.len(), 48);
    for tail in [23, 24, 25] {
        let mut broken = fields
            .iter()
            .map(|field| field.to_string())
            .collect::<Vec<_>>();
        broken[1] = format!("{{{},0,{}}}", root[0], root[root.len() - tail..].join(","));
        let broken = format!("{{{}}}", broken.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        let body_admitted =
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_ok();
        let plan_admitted = plan(&reference.input, &BootstrapOptions::default()).is_ok();
        assert!(
            !body_admitted && !plan_admitted,
            "tail={tail}; truncated root admitted by reader={body_admitted}, planner={plan_admitted}"
        );
    }
}

#[test]
fn required_prefix_counts_and_member_types_cannot_be_replaced_by_footer_values() {
    let mut reference = reference();
    let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/><ChildItems><UsualGroup name="Group" id="1"/></ChildItems></Form>"#;
    let packed =
        ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(xml, None, None)
            .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let env = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let original = ibcmd_1c_text::split_1c_braced_fields(env[1], 0).unwrap();
    let schema = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&original, |slot| {
        let value = original[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    assert_eq!(schema.child_pairs().len(), 2);
    assert!(ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new()).is_ok());
    let replacements = [
        (0, "999"),
        (8, "invalid-storage-UUID"),
        (10, "0"),
        (
            ibcmd_form_schema::FormRootPropertyBagSchema::COUNT_SLOT,
            "18446744073709551615",
        ),
        (schema.events_slot(), "0"),
        (schema.command_set_slot(), "0"),
        (schema.command_bars().start, "0"),
        (schema.child_count_slot(), "18446744073709551615"),
        (
            schema.child_pairs().start,
            "00000000-0000-0000-0000-000000000000",
        ),
        (schema.child_pairs().start + 1, "0"),
    ];
    for (slot, value) in replacements {
        let mut root = original
            .iter()
            .map(|field| field.to_string())
            .collect::<Vec<_>>();
        root[slot] = value.to_owned();
        let mut broken = env
            .iter()
            .map(|field| field.to_string())
            .collect::<Vec<_>>();
        broken[1] = format!("{{{}}}", root.join(","));
        let broken = format!("{{{}}}", broken.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        let body_admitted =
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_ok();
        let plan_admitted = plan(&reference.input, &BootstrapOptions::default()).is_ok();
        assert!(
            !body_admitted && !plan_admitted,
            "slot={slot}; reader={body_admitted}, planner={plan_admitted}"
        );
    }
}

#[test]
fn the_source_writer_root_without_an_auto_command_bar_remains_admissible() {
    let mut reference = reference();
    let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"/>"#;
    let packed =
        ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(xml, None, None)
            .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    assert!(
        ibcmd_form_body::FormBodyContainer::parse_complete(
            std::str::from_utf8(&plain).unwrap(),
            &BTreeMap::new()
        )
        .is_ok()
    );
    reference
        .input
        .staged_rows
        .insert(reference.body.clone(), packed.blob);
    assert!(plan(&reference.input, &BootstrapOptions::default()).is_ok());
    let raw = std::str::from_utf8(&plain).unwrap();
    for head in ["{3,{42,", "{4,{42,"] {
        let legacy = raw.replacen("{4,{50,", head, 1);
        assert_ne!(legacy, raw);
        assert!(ibcmd_form_body::parse_form_body_plain(&legacy).is_ok());
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(legacy.as_bytes()).unwrap());
        assert!(
            plan(&reference.input, &BootstrapOptions::default()).is_err(),
            "{head}"
        );
    }
}

#[test]
fn a_native_59_root_footer_cannot_replace_its_required_prefix() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let native = ibcmd_1c_text::split_1c_braced_fields(envelope[1], 0).unwrap();
    assert_eq!(native[0], "59");
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let fields = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&fields, |slot| {
        let value = fields[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let native_footer = native.len() - prefix.trailer_start();
    for width in [native_footer, native_footer + 1] {
        let mut broken = envelope
            .iter()
            .map(|field| field.to_string())
            .collect::<Vec<_>>();
        broken[1] = format!("{{59,0,{}}}", native[native.len() - width..].join(","));
        let broken = format!("{{{}}}", broken.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        assert!(
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_err()
        );
        assert!(plan(&reference.input, &BootstrapOptions::default()).is_err());
    }
}

#[test]
fn a_child_class_uuid_does_not_make_an_unknown_payload_valid() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let native = ibcmd_1c_text::split_1c_braced_fields(envelope[1], 0).unwrap();
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let fields = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&fields, |slot| {
        let value = fields[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    assert!(!prefix.child_pairs().is_empty());
    for pair in prefix.child_pairs().step_by(2) {
        let mut root = native.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        root[pair + 1] = "{999}".to_owned();
        let mut broken = envelope.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        broken[1] = format!("{{{}}}", root.join(","));
        let broken = format!("{{{}}}", broken.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        let reader =
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_ok();
        let planner = plan(&reference.input, &BootstrapOptions::default()).is_ok();
        assert!(
            !reader && !planner,
            "child pair={pair}: reader={reader}, planner={planner}"
        );
    }
}

#[test]
fn source_writer_compact_controls_keep_their_typed_frames() {
    for tag in [
        "UsualGroup",
        "Button",
        "InputField",
        "LabelField",
        "CheckBoxField",
        "TextDocumentField",
        "PictureDecoration",
        "SearchStringAddition",
        "ViewStatusAddition",
        "SearchControlAddition",
        "Table",
    ] {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><{tag} name="Item" id="1"/></ChildItems></Form>"#
        );
        let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
            xml.as_bytes(),
            None,
            None,
        )
        .unwrap();
        let plain = inflate_complete_row(&packed.blob).unwrap();
        let result = ibcmd_form_body::FormBodyContainer::parse_complete(
            std::str::from_utf8(&plain).unwrap(),
            &BTreeMap::new(),
        );
        assert!(result.is_ok(), "{tag}: {:#?}", result.err());
    }
}

#[test]
fn source_writer_extended_controls_keep_their_typed_frames() {
    for child in [
        r#"<UsualGroup name="Item" id="1"><Behavior>Collapsible</Behavior></UsualGroup>"#,
        r#"<Button name="Item" id="1"><DefaultButton>true</DefaultButton></Button>"#,
        r#"<InputField name="Item" id="1"><Width>20</Width></InputField>"#,
        r#"<InputField name="Item" id="1"><ReadOnly>true</ReadOnly></InputField>"#,
        r#"<LabelField name="Item" id="1"><ShowInHeader>false</ShowInHeader></LabelField>"#,
        r#"<CheckBoxField name="Item" id="1"><ShowInHeader>false</ShowInHeader></CheckBoxField>"#,
        r#"<Table name="Item" id="1"><DataPath>Value</DataPath></Table>"#,
        r#"<Page name="Item" id="1"><ScrollOnCompress>true</ScrollOnCompress></Page>"#,
    ] {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems>{child}</ChildItems></Form>"#
        );
        let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
            xml.as_bytes(),
            None,
            None,
        )
        .unwrap();
        let plain = inflate_complete_row(&packed.blob).unwrap();
        let result = ibcmd_form_body::FormBodyContainer::parse_complete(
            std::str::from_utf8(&plain).unwrap(),
            &BTreeMap::new(),
        );
        assert!(result.is_ok(), "{child}: {:#?}", result.err());
    }
}

fn control_member_kind(value: &str) -> ibcmd_form_schema::FormControlMemberKind {
    use ibcmd_form_schema::FormControlMemberKind::*;
    if value.starts_with('{') {
        Record
    } else if value.starts_with('"') {
        Quoted
    } else if value.parse::<f64>().is_ok() {
        Number
    } else {
        Other
    }
}

#[test]
fn known_control_headers_options_and_embedded_payloads_are_checked() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let root = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&root, |slot| {
        let value = root[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let pair = prefix.child_pairs().start;
    let control = ibcmd_1c_text::split_1c_braced_fields(root[pair + 1], 0).unwrap();
    let schema = ibcmd_form_schema::FormControlFramingSchema::from_raw_layout(&control, |slot| {
        control
            .get(slot)
            .map_or(ibcmd_form_schema::FormControlMemberKind::Other, |v| {
                control_member_kind(v)
            })
    })
    .unwrap();
    let mut mutations = vec![
        (schema.name_slot(), "0"),
        (schema.discriminator_slot(), "999"),
        (
            ibcmd_form_schema::FormControlFramingSchema::IDENTITY_SLOT,
            "{42}",
        ),
    ];
    if let Some(slot) = schema.options_slot() {
        mutations.push((slot, "{999}"));
    }
    mutations.extend(
        schema
            .embedded_controls()
            .iter()
            .map(|(slot, _)| (*slot, "{999}")),
    );
    assert!(mutations.len() >= 5);
    for (slot, value) in mutations {
        let mut changed = control.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed[slot] = value.to_owned();
        let mut changed_root = root.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed_root[pair + 1] = format!("{{{}}}", changed.join(","));
        let mut env = envelope.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        env[1] = format!("{{{}}}", changed_root.join(","));
        let broken = format!("{{{}}}", env.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        assert!(
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_err(),
            "control slot {slot}"
        );
        assert!(
            plan(&reference.input, &BootstrapOptions::default()).is_err(),
            "control slot {slot}"
        );
    }
}

#[test]
fn compact_source_children_are_checked_recursively_and_bound_to_their_identity() {
    let xml=br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><UsualGroup name="Group" id="1"><ChildItems><Button name="Child" id="2"/></ChildItems></UsualGroup></ChildItems></Form>"#;
    let packed =
        ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(xml, None, None)
            .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    assert!(ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new()).is_ok());
    let env = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let root = ibcmd_1c_text::split_1c_braced_fields(env[1], 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&root, |slot| {
        let value = root[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let pair = prefix.child_pairs().start;
    let group = ibcmd_1c_text::split_1c_braced_fields(root[pair + 1], 0).unwrap();
    let frame = ibcmd_form_schema::FormControlFramingSchema::from_source_layout(&group, |slot| {
        group
            .get(slot)
            .map_or(ibcmd_form_schema::FormControlMemberKind::Other, |v| {
                control_member_kind(v)
            })
    })
    .unwrap();
    assert_eq!(frame.child_pairs().len(), 2);
    for (slot, value) in [
        (frame.child_pairs().start + 1, "{999}".to_owned()),
        (frame.child_pairs().start, Uuid::new_v4().to_string()),
        (frame.child_pairs().start - 1, usize::MAX.to_string()),
    ] {
        let mut g = group.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        g[slot] = value;
        let mut r = root.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        r[pair + 1] = format!("{{{}}}", g.join(","));
        let mut e = env.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        e[1] = format!("{{{}}}", r.join(","));
        let broken = format!("{{{}}}", e.join(","));
        assert!(
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_err()
        );
    }
}

#[test]
fn control_traversal_does_not_introduce_the_tolerant_readers_item_limit() {
    let mut children = String::new();
    for id in 2..=202 {
        children.push_str(&format!(r#"<Button name="Child{id}" id="{id}"/>"#));
    }
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><UsualGroup name="Group" id="1"><ChildItems>{children}</ChildItems></UsualGroup></ChildItems></Form>"#
    );
    let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
        xml.as_bytes(),
        None,
        None,
    )
    .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    ibcmd_form_body::FormBodyContainer::parse_complete(
        std::str::from_utf8(&plain).unwrap(),
        &BTreeMap::new(),
    )
    .unwrap();
}

#[test]
fn a_native_envelope_cannot_fall_back_to_compact_source_controls() {
    let xml=br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><UsualGroup name="Group" id="1"/></ChildItems></Form>"#;
    let packed =
        ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(xml, None, None)
            .unwrap();
    let plain = inflate_complete_row(&packed.blob).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new()).unwrap();
    fn child(root: &[&str]) -> usize {
        ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(root, |slot| {
            let value = root[slot].trim();
            if value.starts_with('{') {
                ibcmd_form_schema::FormRootMemberKind::Record
            } else if Uuid::parse_str(value).is_ok() {
                ibcmd_form_schema::FormRootMemberKind::Uuid
            } else {
                ibcmd_form_schema::FormRootMemberKind::Integer
            }
        })
        .unwrap()
        .child_pairs()
        .start
    }
    let env = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let source = ibcmd_1c_text::split_1c_braced_fields(env[1], 0).unwrap();
    let source_start = child(&source);
    let reference = reference();
    let (envelope, mut root) = classic_root_parts(&reference);
    let start = child(&root.iter().map(String::as_str).collect::<Vec<_>>());
    ibcmd_form_body::FormBodyContainer::parse_complete(
        &root_candidate(&envelope, &root),
        &BTreeMap::new(),
    )
    .unwrap();
    root[start] = source[source_start].into();
    root[start + 1] = source[source_start + 1].into();
    let error = ibcmd_form_body::FormBodyContainer::parse_complete(
        &root_candidate(&envelope, &root),
        &BTreeMap::new(),
    )
    .err()
    .unwrap();
    assert!(format!("{error:#}").contains("control"), "{error:#}");
}

#[test]
fn conditional_tooltip_prefix_is_typed_without_changing_the_payload() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let root = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&root, |slot| {
        let value = root[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let pair = prefix.child_pairs().start;
    let control = ibcmd_1c_text::split_1c_braced_fields(root[pair + 1], 0).unwrap();
    let frame = ibcmd_form_schema::FormControlFramingSchema::from_raw_layout(&control, |slot| {
        control
            .get(slot)
            .map_or(ibcmd_form_schema::FormControlMemberKind::Other, |v| {
                control_member_kind(v)
            })
    })
    .unwrap();
    let tip_slot = frame
        .embedded_controls()
        .iter()
        .find(|(_, role)| *role == ibcmd_form_schema::FormEmbeddedControlKind::ExtendedTooltip)
        .unwrap()
        .0;
    let tip = ibcmd_1c_text::split_1c_braced_fields(control[tip_slot], 0).unwrap();
    let tip_frame = ibcmd_form_schema::FormControlFramingSchema::from_raw_layout(&tip, |slot| {
        tip.get(slot)
            .map_or(ibcmd_form_schema::FormControlMemberKind::Other, |v| {
                control_member_kind(v)
            })
    })
    .unwrap();
    assert_eq!(tip_frame.offset(), 0);
    let flag = tip_frame.functional_options_presence_slot();
    for (rights, valid) in [(r#"{0,{0,{"B",0},0}}"#, true), ("{999}", false)] {
        let mut changed_tip = tip.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed_tip[flag] = "1".to_owned();
        changed_tip.insert(flag + 1, rights.to_owned());
        let mut changed = control.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed[tip_slot] = format!("{{{}}}", changed_tip.join(","));
        let mut r = root.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        r[pair + 1] = format!("{{{}}}", changed.join(","));
        let mut e = envelope.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        e[1] = format!("{{{}}}", r.join(","));
        let candidate = format!("{{{}}}", e.join(","));
        reference.input.staged_rows.insert(
            reference.body.clone(),
            deflate(candidate.as_bytes()).unwrap(),
        );
        assert_eq!(
            ibcmd_form_body::FormBodyContainer::parse_complete(&candidate, &BTreeMap::new())
                .is_ok(),
            valid
        );
        assert_eq!(
            plan(&reference.input, &BootstrapOptions::default()).is_ok(),
            valid
        );
    }
}

#[test]
fn required_root_records_cannot_be_replaced_by_unknown_braced_values() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let native = ibcmd_1c_text::split_1c_braced_fields(envelope[1], 0).unwrap();
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let root = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0).unwrap();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&root, |slot| {
        let value = root[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    for (role, slot) in [
        ("events", prefix.events_slot()),
        ("command set", prefix.command_set_slot()),
        ("title", ibcmd_form_schema::FormRootPrefixSchema::TITLE_SLOT),
    ] {
        let mut changed = native.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed[slot] = "{999}".to_owned();
        let mut env = envelope.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        env[1] = format!("{{{}}}", changed.join(","));
        let broken = format!("{{{}}}", env.join(","));
        reference
            .input
            .staged_rows
            .insert(reference.body.clone(), deflate(broken.as_bytes()).unwrap());
        let reader =
            ibcmd_form_body::FormBodyContainer::parse_complete(&broken, &BTreeMap::new()).is_ok();
        let planner = plan(&reference.input, &BootstrapOptions::default()).is_ok();
        assert!(
            !reader && !planner,
            "required {role} accepted: reader={reader}, planner={planner}"
        );
    }
}

fn classic_root_parts(reference: &Reference) -> (Vec<String>, Vec<String>) {
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0)
        .unwrap()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let body = ibcmd_form_body::parse_form_body_plain(text).unwrap();
    let classic = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
        .unwrap()
        .0;
    let root = ibcmd_1c_text::split_1c_braced_fields(&classic.layout, 0)
        .unwrap()
        .iter()
        .map(|s| s.to_string())
        .collect();
    (envelope, root)
}
fn root_candidate(envelope: &[String], root: &[String]) -> String {
    let mut envelope = envelope.to_vec();
    envelope[1] = format!("{{{}}}", root.join(","));
    format!("{{{}}}", envelope.join(","))
}
fn assert_root_admission(reference: &mut Reference, text: &str, valid: bool) {
    reference
        .input
        .staged_rows
        .insert(reference.body.clone(), deflate(text.as_bytes()).unwrap());
    assert_eq!(
        ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new()).is_ok(),
        valid,
        "reader"
    );
    assert_eq!(
        plan(&reference.input, &BootstrapOptions::default()).is_ok(),
        valid,
        "planner"
    );
}
#[test]
fn root_property_keys_and_variant_types_are_checked_before_publication() {
    let mut reference = reference();
    let (envelope, root) = classic_root_parts(&reference);
    let baseline = [
        ("0", r##"{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,0}"##),
        ("1", r##"{"N",0}"##),
        ("2", r##"{"#",adeb08a0-415c-11d6-b9d1-0050bae0a95d,3}"##),
        ("3", r##"{"#",20d89b09-bd04-4304-a8c7-4d07fac6338a,3}"##),
        ("4", r##"{"B",1}"##),
        (
            "5",
            r##"{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{0,""}}"##,
        ),
        (
            "6",
            r##"{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{1,{9},""}}"##,
        ),
        ("7", r##"{"#",acbc2eeb-2efb-48e4-b78a-661fd09fcf80,0}"##),
        ("8", r##"{"S",""}"##),
        ("9", r##"{"S",""}"##),
        ("10", r##"{"S",""}"##),
        ("11", r##"{"S",""}"##),
        ("12", r##"{"S",""}"##),
        ("13", r##"{"S",""}"##),
        ("14", r##"{"B",0}"##),
        ("15", r##"{"U"}"##),
        ("16", r##"{"B",0}"##),
        (
            "17",
            r##"{"#",4772b3b4-f4a3-49c0-a1a5-8cb5961511a3,{6,1e512aab-1b41-4ef6-9375-f0137be9dd91,0,0,{0},{"Pattern"},0,0}}"##,
        ),
        ("18", r##"{"S",""}"##),
        ("19", r##"{"S",""}"##),
        (
            "20",
            r##"{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{0,""}}"##,
        ),
        ("21", r##"{"#",f26c3706-a6ca-45cb-869a-e6ad38cd5f78,0}"##),
        ("22", r##"{"S",""}"##),
        ("23", r##"{"N",1}"##),
        ("24", r##"{"B",0}"##),
        ("25", r##"{"U"}"##),
        ("26", r##"{"B",1}"##),
        ("27", r##"{"#",b9311bea-b26b-4ae0-8b5d-7b64048fd2df,0}"##),
        ("28", r##"{"B",0}"##),
        ("29", r##"{"#",874260df-7e23-4f02-9e10-5794914b5adf,0}"##),
    ];
    let with_bag = |entries: &[(&str, &str)]| {
        let mut changed = root.clone();
        assert_eq!(
            changed[ibcmd_form_schema::FormRootPropertyBagSchema::COUNT_SLOT],
            "0"
        );
        changed[ibcmd_form_schema::FormRootPropertyBagSchema::COUNT_SLOT] =
            entries.len().to_string();
        let values = entries
            .iter()
            .flat_map(|(key, value)| [key.to_string(), value.to_string()])
            .collect::<Vec<_>>();
        changed.splice(
            ibcmd_form_schema::FormRootPropertyBagSchema::FIRST_ENTRY_SLOT
                ..ibcmd_form_schema::FormRootPropertyBagSchema::FIRST_ENTRY_SLOT,
            values,
        );
        root_candidate(&envelope, &changed)
    };
    assert_root_admission(&mut reference, &with_bag(&baseline), true);
    let mut composer = [baseline[12], baseline[16], baseline[23], baseline[28]];
    assert_root_admission(&mut reference, &with_bag(&composer), true);
    for (at, bad) in [
        (3, r#"{"B",1}"#),
        (1, r#"{"B",1}"#),
        (0, r#"{"S","wrong"}"#),
    ] {
        let before = composer[at].1;
        composer[at].1 = bad;
        assert_root_admission(&mut reference, &with_bag(&composer), false);
        composer[at].1 = before;
    }
    for entry in baseline {
        assert_root_admission(&mut reference, &with_bag(&[(entry.0, "{999}")]), false);
    }
    for invalid in [
        vec![("999", r##"{"B",1}"##)],
        vec![("4", r##"{"S","wrong"}"##)],
        vec![("4", r##"{"B",1}"##), ("4", r##"{"B",0}"##)],
        vec![(
            "6",
            r##"{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{1,{9}}}"##,
        )],
        vec![(
            "17",
            r##"{"#",4772b3b4-f4a3-49c0-a1a5-8cb5961511a3,{999}}"##,
        )],
    ] {
        assert_root_admission(&mut reference, &with_bag(&invalid), false);
    }
}
#[test]
fn source_root_events_and_localized_titles_keep_their_complete_grammars() {
    for events in [
        r#"<Event name="OnOpen">Open</Event><Event name="BeforeClose">Close</Event>"#,
        r#"<Event name="OnOpen">Open</Event><Event name="BeforeClose">Close</Event><Event name="OnClose">Closed</Event>"#,
    ] {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Events>{events}</Events><ChildItems><UsualGroup name="Group" id="1"/></ChildItems></Form>"#
        );
        let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
            xml.as_bytes(),
            None,
            None,
        )
        .unwrap();
        let plain = inflate_complete_row(&packed.blob).unwrap();
        let text = std::str::from_utf8(&plain).unwrap();
        ibcmd_form_body::FormBodyContainer::parse_complete(text, &BTreeMap::new()).unwrap();
    }
}

#[test]
fn appended_root_records_cannot_be_replaced_by_unknown_braced_values() {
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let root = ibcmd_1c_text::split_1c_braced_fields(envelope[1], 0).unwrap();
    let schema = ibcmd_form_schema::FormRootV85TrailerSchema::from_raw_layout(
        root.first().copied(),
        root.len(),
        |slot| {
            let raw = root[slot].trim();
            if raw.starts_with('{') {
                ibcmd_form_schema::FormRootV85TrailerMember::record(
                    &ibcmd_1c_text::split_1c_braced_fields(raw, 0).unwrap(),
                )
            } else {
                ibcmd_form_schema::FormRootV85TrailerMember::scalar(raw)
            }
        },
    )
    .unwrap();
    let location = schema.appended_start()
        + schema.logical_members()
            [ibcmd_form_schema::FormRootChildItemsTitleLocationSchema::tail_slot()];
    for (value, accepted) in [("3", true), ("999", false)] {
        let mut changed = root.to_vec();
        changed[location] = value;
        let mut candidate = envelope.clone();
        let layout = format!("{{{}}}", changed.join(","));
        candidate[1] = &layout;
        let text = format!("{{{}}}", candidate.join(","));
        assert_root_admission(&mut reference, &text, accepted);
    }
    for logical in schema.logical_members() {
        let slot = schema.appended_start() + logical;
        let mut changed = root.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        changed[slot] = "{999}".to_owned();
        let mut candidate = envelope.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        candidate[1] = format!("{{{}}}", changed.join(","));
        assert_root_admission(
            &mut reference,
            &format!("{{{}}}", candidate.join(",")),
            false,
        );
    }
}

#[test]
fn required_root_trailer_members_cannot_hide_unknown_records() {
    let mut reference = reference();
    let (envelope, root) = classic_root_parts(&reference);
    let borrowed = root.iter().map(String::as_str).collect::<Vec<_>>();
    let prefix = ibcmd_form_schema::FormRootPrefixSchema::from_raw_layout(&borrowed, |slot| {
        let value = borrowed[slot].trim();
        if value.starts_with('{') {
            ibcmd_form_schema::FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            ibcmd_form_schema::FormRootMemberKind::Uuid
        } else {
            ibcmd_form_schema::FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let trailer = &borrowed[prefix.trailer_start()..];
    let schema = ibcmd_form_schema::FormRootTrailerRecords::from_raw_layout(
        borrowed.first().copied(),
        trailer,
    )
    .unwrap();
    for (slot, _) in schema.members() {
        let mut broken = root.clone();
        broken[prefix.trailer_start() + slot] = "{999}".to_owned();
        assert_root_admission(&mut reference, &root_candidate(&envelope, &broken), false);
    }
}

#[test]
fn modern_root_picture_references_do_not_require_an_export_name_lookup() {
    use ibcmd_form_schema::{
        FormRootV85AppendedRole, FormRootV85TrailerMember, FormRootV85TrailerSchema,
    };
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let text = std::str::from_utf8(&plain)
        .unwrap()
        .trim_start_matches('\u{feff}');
    let envelope = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    let root = ibcmd_1c_text::split_1c_braced_fields(envelope[1], 0).unwrap();
    let schema =
        FormRootV85TrailerSchema::from_raw_layout(root.first().copied(), root.len(), |slot| {
            let raw = root[slot].trim();
            if raw.starts_with('{') {
                FormRootV85TrailerMember::record(
                    &ibcmd_1c_text::split_1c_braced_fields(raw, 0).unwrap(),
                )
            } else {
                FormRootV85TrailerMember::scalar(raw)
            }
        })
        .unwrap();
    let slot = schema
        .appended_members()
        .find(|(_, role)| *role == FormRootV85AppendedRole::Picture)
        .unwrap()
        .0;
    let uuid = Uuid::from_u128(100);
    for (identity, valid) in [
        (format!("{{0,{uuid}}}"), true),
        ("{0}".to_owned(), true),
        (format!("{{0,{uuid},0}}"), false),
        ("{0,not-a-uuid}".to_owned(), false),
    ] {
        let mut changed = root.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        changed[slot] = format!(r#"{{4,1,{identity},"",-1,-1,1,0,""}}"#);
        let mut env = envelope.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        env[1] = format!("{{{}}}", changed.join(","));
        assert_root_admission(&mut reference, &format!("{{{}}}", env.join(",")), valid);
    }
}

#[test]
fn navigator_localized_records_are_complete_in_native_and_source_envelopes() {
    use ibcmd_form_schema::{
        FormBodyEnvelopeSchema, FormControlFramingSchema, FormRootMemberKind, FormRootPrefixSchema,
        FormRootTrailerRecords,
    };
    let mut reference = reference();
    let (envelope, root) = classic_root_parts(&reference);
    let borrowed = root.iter().map(String::as_str).collect::<Vec<_>>();
    let prefix = FormRootPrefixSchema::from_raw_layout(&borrowed, |slot| {
        let value = borrowed[slot].trim();
        if value.starts_with('{') {
            FormRootMemberKind::Record
        } else if Uuid::parse_str(value).is_ok() {
            FormRootMemberKind::Uuid
        } else {
            FormRootMemberKind::Integer
        }
    })
    .unwrap();
    let trailer = FormRootTrailerRecords::from_raw_layout(
        borrowed.first().copied(),
        &borrowed[prefix.trailer_start()..],
    )
    .unwrap();
    assert!(trailer.navigators().is_empty());
    let position = prefix.trailer_start() + trailer.navigators().start;
    // Clean native group framing with the root-only navigation discriminator,
    // absent options and no optional tooltip. No configuration payload is used.
    let navigator = r#"{22,{0},0,0,0,7,"Navigator",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},0,0,1,0,0,0,3,3,0}"#;
    for restricted in [false, true] {
        let mut nav = ibcmd_1c_text::split_1c_braced_fields(navigator, 0)
            .unwrap()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if restricted {
            let before = FormControlFramingSchema::from_raw_layout(
                &nav.iter().map(String::as_str).collect::<Vec<_>>(),
                |slot| control_member_kind(&nav[slot]),
            )
            .unwrap();
            let flag = before.functional_options_presence_slot();
            nav[flag] = "1".to_owned();
            nav.insert(flag + 1, r#"{0,{0,{"B",0},0}}"#.to_owned());
        }
        let view = nav.iter().map(String::as_str).collect::<Vec<_>>();
        let frame = FormControlFramingSchema::from_raw_layout(&view, |slot| {
            control_member_kind(view[slot])
        })
        .unwrap();
        assert_eq!(frame.offset(), usize::from(restricted));
        for source in [false, true] {
            let mut env = envelope.clone();
            if source {
                env.truncate(
                    FormBodyEnvelopeSchema::from_raw("4", 7)
                        .unwrap()
                        .roles()
                        .len(),
                );
            }
            let candidate = |nav: &[String]| {
                let mut changed = root.clone();
                changed[position - 1] = "1".to_owned();
                changed.insert(position, format!("{{{}}}", nav.join(",")));
                root_candidate(&env, &changed)
            };
            assert_root_admission(&mut reference, &candidate(&nav), true);
            for (slot, role) in frame.group_localized_members().unwrap() {
                for valid in [
                    r#"{1,0}"#,
                    r#"{1,1,{"ru","Title"}}"#,
                    r#"{1,2,{"ru","Title ""quoted"""},{"en","Title"}}"#,
                ] {
                    let mut changed = nav.clone();
                    changed[slot] = valid.to_owned();
                    assert_root_admission(&mut reference, &candidate(&changed), true);
                }
                for broken in [
                    "{999}",
                    "{0}",
                    "{1,1}",
                    "{1,18446744073709551615}",
                    r#"{1,1,{"ru",{999}}}"#,
                    r#"{1,1,{"ru","Title"JUNK}}"#,
                ] {
                    let mut changed = nav.clone();
                    changed[slot] = broken.to_owned();
                    let text = candidate(&changed);
                    reference
                        .input
                        .staged_rows
                        .insert(reference.body.clone(), deflate(text.as_bytes()).unwrap());
                    let reader =
                        ibcmd_form_body::FormBodyContainer::parse_complete(&text, &BTreeMap::new())
                            .is_ok();
                    let native = ibcmd_form_body::parse_form_body_plain(&text)
                        .unwrap()
                        .validate_native_layout()
                        .is_ok();
                    let planner = plan(&reference.input, &BootstrapOptions::default()).is_ok();
                    assert!(
                        !reader && !native && !planner,
                        "{role:?} source={source} prefix={restricted} accepted: reader={reader}, native={native}, planner={planner}"
                    );
                }
            }
        }
    }
}

#[test]
fn layout_only_reader_ignores_unrelated_trailing_sections() {
    let sample = reference();
    let plain = inflate_complete_row(&sample.input.staged_rows[&sample.body]).unwrap();
    let mut parsed =
        ibcmd_form_body::parse_form_body_plain(std::str::from_utf8(&plain).unwrap()).unwrap();
    parsed.validate_native_layout().unwrap();
    parsed.trailing[0] = "{} extra".to_owned();
    parsed.validate_native_layout().unwrap();
}

#[test]
fn modern_button_importance_is_checked_before_conversion() {
    use ibcmd_form_body::layout_8_5_1::{Node, parse_raw_node};
    fn edit(node: &mut Node, proposed: &str) -> usize {
        let Node::List(parts) = node else { return 0 };
        if parts.len() > 20
            && parts[0].as_leaf() == Some("34")
            && matches!(parts.get(1), Some(Node::List(identity)) if identity.len()==2)
        {
            let importance = parts.len() - 2;
            parts[importance] =
                parse_raw_node(proposed).unwrap_or_else(|_| Node::Leaf(proposed.into()));
            return 1;
        }
        parts.iter_mut().map(|n| edit(n, proposed)).sum()
    }
    let mut reference = reference();
    let plain = inflate_complete_row(&reference.input.staged_rows[&reference.body]).unwrap();
    let original = parse_raw_node(std::str::from_utf8(&plain).unwrap()).unwrap();
    for (value, valid) in [("1", true), ("2", true), ("{999}", false), ("99", false)] {
        let mut changed = original.clone();
        assert!(edit(&mut changed, value) > 0);
        assert_root_admission(&mut reference, &changed.to_text(), valid);
    }
}
