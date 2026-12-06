use super::*;
use crate::restructure::plan::{CacheUpdate, Method};
use crate::snapshot::SchemaState;
use ibcmd_restructure::schema::DbSchema;
use std::io::Write;

fn stamp(day: u32) -> StoredTimestamp {
    StoredTimestamp::File(
        ibcmd_filedb::Timestamp::new(2026, 12, day, 1, 2, 3)
            .unwrap()
            .0,
    )
}
fn row(name: &str, bytes: &[u8]) -> StoredRow {
    StoredRow {
        name: name.into(),
        part: 0,
        creation: stamp(1),
        modified: stamp(1),
        attributes: 0x8001_4321,
        data_size: bytes.len() as u64,
        bytes: bytes.to_vec(),
    }
}
fn source() -> ConfigurationSnapshot {
    let schema = DbSchema::empty().to_text();
    ConfigurationSnapshot {
        active: Vec::new(),
        staged: Vec::new(),
        params: Vec::new(),
        files: Vec::new(),
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema,
            new_generation_created: storage::EMPTY_GENERATION.to_vec(),
            new_generation_dropped: storage::EMPTY_GENERATION.to_vec(),
        }],
    }
}

#[test]
fn typed_conservative_rows_keep_descriptor_and_unknown_blockers() {
    let uuid = "5eab8a1b-070f-4dcf-bdcc-a259c62c3693";
    let old = include_bytes!(
        "../../../../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate"
    );
    let new = include_bytes!(
        "../../../../../tests/fixtures/native-evidence/restructure/catalog-reference20-new.deflate"
    );
    let mut input = source();
    input.active = vec![row(uuid, old)];
    input.staged = vec![row(uuid, new), row("unexplained", b"opaque")];
    let verdict = conservative(&input).unwrap();
    assert!(verdict.restructuring_required);
    assert!(
        verdict
            .blockers
            .iter()
            .any(|b| b.row == uuid
                && b.reason == crate::mssql_config_apply::gate::DESCRIPTOR_DIFFERS)
    );
    assert!(verdict.blockers.iter().any(|b| b.row == "unexplained"));
}

#[test]
fn typed_conservative_rows_admit_identical_descriptor_text_in_another_frame() {
    let uuid = "5eab8a1b-070f-4dcf-bdcc-a259c62c3693";
    let old = include_bytes!(
        "../../../../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate"
    );
    let plain = crate::restructure::names::inflate(old).unwrap();
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
    encoder.write_all(&plain).unwrap();
    let repacked = encoder.finish().unwrap();
    assert_ne!(&repacked[..], &old[..]);
    let mut input = source();
    input.active = vec![row(uuid, old)];
    input.staged = vec![row(uuid, &repacked)];
    let verdict = conservative(&input).unwrap();
    assert!(!verdict.restructuring_required);
    assert_eq!(verdict.stats.descriptors_layout_only, 1);
}

#[test]
fn structural_fact_seals_bind_all_source_headers_and_physical_identity() {
    let mut input = source();
    input.params.push(row("control", b"original"));
    let facts = StructuralFacts::verified(
        &input,
        "physical-one".into(),
        BTreeSet::new(),
        ExtensionInputs::default(),
    )
    .unwrap();
    facts.require_source(&input, "physical-one").unwrap();
    assert!(facts.require_source(&input, "physical-two").is_err());
    input.params[0].attributes ^= 0x10000;
    assert!(facts.require_source(&input, "physical-one").is_err());
}

#[test]
fn structural_cache_policy_preserves_creation_except_explicit_recreation() {
    let mut output = source();
    for name in [
        "DBNames",
        "DBNamesVersion-DBNames",
        "recreated.si",
        "siVersions",
        "unrelated",
    ] {
        output.params.push(row(name, b"old"));
    }
    let original = output.params.clone();
    let now = stamp(2);
    let plan = Plan {
        objects: Vec::new(),
        new_schema: DbSchema::empty().to_text(),
        new_names_text: Vec::new(),
        new_names_row: b"names".to_vec(),
        names_version_row: b"version".to_vec(),
        old_schema_sha256: String::new(),
        old_names_size: 3,
        old_names_sha256: String::new(),
        method: Method::Rebuild,
        name_allocation: Default::default(),
        vacant_field_numbers: Default::default(),
        retiring_field_owners: Default::default(),
        caches: vec![
            CacheUpdate {
                row_name: "recreated.si".into(),
                row: b"new-cache".to_vec(),
                what: String::new(),
                set_creation: true,
            },
            CacheUpdate {
                row_name: "siVersions".into(),
                row: b"new-version".to_vec(),
                what: String::new(),
                set_creation: false,
            },
        ],
    };
    publish(&mut output, &plan, &now).unwrap();
    for old in &original {
        let actual = output.params.iter().find(|r| r.name == old.name).unwrap();
        assert_eq!(actual.attributes, old.attributes);
        if old.name == "unrelated" {
            assert_eq!(actual, old);
        } else {
            assert_eq!(actual.modified, now);
            assert_eq!(
                actual.creation,
                if old.name == "recreated.si" {
                    now.clone()
                } else {
                    old.creation.clone()
                }
            );
        }
    }
    assert_eq!(output.published_schema, plan.new_schema);
    assert_eq!(output.schema_storage[0].current_schema, plan.new_schema);
    assert_eq!(output.schema_storage[0].status, storage::STATUS_IDLE);
    assert_eq!(
        output.schema_storage[0].new_generation_created,
        storage::EMPTY_GENERATION
    );
    assert_eq!(
        output.schema_storage[0].new_generation_dropped,
        storage::EMPTY_GENERATION
    );
}

#[test]
fn service_growth_keeps_full_attribute_bits_and_each_original_part_header() {
    let mut parts = vec![row("DBNames", b"ab"), row("DBNames", b"cd")];
    parts[0].data_size = 4;
    parts[1].data_size = 4;
    parts[1].part = 1;
    parts[1].attributes = 0xffff_1234;
    parts[1].creation = stamp(2);
    let before = parts.clone();
    let now = stamp(3);
    let bytes = vec![17; CONFIG_ROW_PART_BYTES + 1];
    replace(&mut parts, "DBNames", &bytes, false, &now).unwrap();
    assert_eq!(parts.len(), 2);
    for (index, part) in parts.iter().enumerate() {
        assert_eq!(part.creation, before[index].creation);
        assert_eq!(part.attributes, before[index].attributes);
        assert_eq!(part.modified, now);
        assert_eq!(part.data_size, bytes.len() as u64);
    }
    assert_eq!(
        parts.iter().map(|r| r.bytes.len()).sum::<usize>(),
        bytes.len()
    );
}

#[test]
fn cache_projection_accepts_uppercase_suffix_and_retains_original_header_name() {
    let mut source = source();
    let generation = "11111111-1111-4111-8111-111111111111";
    let root = "22222222-2222-4222-8222-222222222222";
    let packed = |text: &str| crate::restructure::names::deflate(text.as_bytes()).unwrap();
    source.active = vec![
        row("root", &packed(&format!("{{2,{root},}}"))),
        row("versions", &packed(&format!("{{1,1,\"\",{generation}}}"))),
    ];
    source.params = vec![row("DBNames", b"names"), row("UPPER.SI", b"original-cache")];
    let original = source.params[1].clone();
    let facts = StructuralFacts::verified(
        &source,
        "physical".into(),
        BTreeSet::new(),
        ExtensionInputs::default(),
    )
    .unwrap();
    let projected = inputs(&source, &facts).unwrap();
    assert!(
        projected
            .cache_rows
            .iter()
            .any(|(name, bytes)| name == "UPPER.SI" && bytes == b"original-cache")
    );
    assert_eq!(
        projected.cache_sizes.get("UPPER.SI"),
        Some(&i64::try_from(original.data_size).unwrap())
    );
    replace(
        &mut source.params,
        "upper.si",
        b"rewritten",
        false,
        &stamp(2),
    )
    .unwrap();
    let actual = source
        .params
        .iter()
        .find(|row| row.name == "UPPER.SI")
        .unwrap();
    assert_eq!(actual.creation, original.creation);
    assert_eq!(actual.attributes, original.attributes);
    assert_eq!(actual.modified, stamp(2));
}
