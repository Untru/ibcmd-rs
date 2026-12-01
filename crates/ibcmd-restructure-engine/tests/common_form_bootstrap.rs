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
fn a_common_form_needs_its_declared_bundle() {
    let mut reference = reference();
    reference.input.staged_rows.remove(&reference.body);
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
    let error = plan(&reference.input, &BootstrapOptions::default()).unwrap_err();
    assert!(
        error.to_string().contains("no declared form bundle"),
        "{error:#}"
    );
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
    let stored = packed.blob.clone();
    reference
        .input
        .staged_rows
        .insert(reference.body.clone(), packed.blob);
    let result = plan(&reference.input, &BootstrapOptions::default()).unwrap();
    assert!(result.asset_rows.contains(&reference.body));
    assert_eq!(reference.input.staged_rows[&reference.body], stored);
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
    for (role, value) in [
        (FormBodyFieldRole::Parameters, "{0,1}"),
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
    let mut env = ibcmd_1c_text::split_1c_braced_fields(text, 0).unwrap();
    env.extend(["{0,0}", "0", "0"]);
    let native = format!("{{{}}}", env.join(","));
    assert!(ibcmd_form_body::FormBodyContainer::parse_complete(&native, &BTreeMap::new()).is_err());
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
