use super::tests::{EXTENSION_ID, content_rows, identity};
use super::*;

fn packed_rows() -> Vec<ExtensionStageRow> {
    let mut rows = content_rows();
    for row in &mut rows {
        row.binary_data = deflate_raw(b"{0}").unwrap();
    }
    rows
}

#[test]
fn actual_sql_filename_width_is_128_utf16_units_including_namespace() {
    let prefix = extension_namespace_prefix(EXTENSION_ID);
    assert_eq!(prefix.encode_utf16().count() + 2, 38);
    for name in ["a".repeat(90), format!("{}aa", "😀".repeat(44))] {
        assert!(
            validate_namespaced_lengths(&prefix, &[ExtensionStageRow::new(name, Vec::new())])
                .is_ok()
        );
    }
    for name in ["a".repeat(91), format!("{}aaa", "😀".repeat(44))] {
        assert!(
            validate_namespaced_lengths(&prefix, &[ExtensionStageRow::new(name, Vec::new())])
                .is_err()
        );
    }
}

#[test]
fn normal_manifest_generation_retains_identity_beyond_the_former_64k_ceiling() {
    let mut identity = identity();
    identity.descriptor = vec![7; 64 * 1024 + 1];
    let plain = generate_configinfo_manifest(&identity, &packed_rows()).unwrap();
    let read = validate_configinfo_manifest(&plain).unwrap();
    assert_eq!(read.identity, identity);
}

#[test]
fn normal_manifest_read_accepts_complete_input_beyond_the_former_64m_ceiling() {
    let mut plain = generate_configinfo_manifest(&identity(), &packed_rows()).unwrap();
    plain.resize(64 * 1024 * 1024 + 1, b' ');
    let read = validate_configinfo_manifest(&plain).unwrap();
    assert_eq!(read.entries.len(), 2);
    assert_eq!(read.identity, identity());
}

#[test]
fn normal_staging_accepts_more_than_the_former_262144_entries() {
    let mut rows = packed_rows();
    let packed = deflate_raw(b"body").unwrap();
    rows.extend(
        (1..262_144)
            .map(|n| ExtensionStageRow::new(Uuid::from_u128(n).to_string(), packed.clone())),
    );
    assert_eq!(rows.len(), 262_145);
    let plan = prepare_extension_stage(EXTENSION_ID, &identity(), rows).unwrap();
    assert_eq!(plan.rows().len(), 262_146);
}

#[test]
fn normal_staging_accepts_aggregate_names_beyond_the_former_16m_ceiling() {
    let mut rows = packed_rows();
    let packed = deflate_raw(b"body").unwrap();
    let suffix = "a".repeat(44);
    rows.extend((1..210_000_u128).map(|n| {
        ExtensionStageRow::new(format!("{}.{}", Uuid::from_u128(n), suffix), packed.clone())
    }));
    assert!(rows.len() < 262_144);
    assert!(
        rows.iter()
            .map(|r| r.logical_name.encode_utf16().count())
            .sum::<usize>()
            > 16 * 1024 * 1024
    );
    let plan = prepare_extension_stage(EXTENSION_ID, &identity(), rows).unwrap();
    assert!(plan.rows().iter().all(|r| {
        plan.namespace_prefix().encode_utf16().count() + 2 + r.logical_name.encode_utf16().count()
            <= 128
    }));
}

#[test]
fn normal_stage_sql_exceeds_the_former_32m_ceiling_without_losing_postconditions() {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::none());
    for _ in 0..2049 {
        encoder.write_all(&[b'x'; 8192]).unwrap();
    }
    let mut rows = packed_rows();
    rows.push(ExtensionStageRow::new(
        "6a5f6dac-3040-4142-b853-482f745e1e4b.0",
        encoder.finish().unwrap(),
    ));
    let plan = prepare_extension_stage(EXTENSION_ID, &identity(), rows).unwrap();
    let snapshot = ExtensionRegistrySnapshot {
        extension_id: EXTENSION_ID,
        version: [0; 8],
        zipped_info: Vec::new(),
    };
    let script = build_configcassave_stage_sql("lab", &snapshot, &plan, false, true).unwrap();
    assert!(script.sql().len() > 32 * 1024 * 1024);
    assert_eq!(script.expected_rows, 4);
    assert!(
        script
            .sql()
            .contains("Unexpected ConfigCASSave prefix byte count after staging")
    );
    assert!(script.sql().ends_with("COMMIT TRANSACTION;\n"));
}

#[test]
fn complete_stage_validation_rejects_trailing_compressed_manifest_input() {
    let mut plan = prepare_extension_stage(EXTENSION_ID, &identity(), packed_rows()).unwrap();
    plan.rows
        .iter_mut()
        .find(|row| row.logical_name == "configinfo")
        .unwrap()
        .binary_data
        .extend_from_slice(b"trailing");
    let snapshot = ExtensionRegistrySnapshot {
        extension_id: EXTENSION_ID,
        version: [0; 8],
        zipped_info: Vec::new(),
    };
    assert!(
        matches!(build_configcassave_stage_sql("lab", &snapshot, &plan, false, true),
        Err(ExtensionStageError::InvalidConfigInfo(reason)) if reason.contains("trailing"))
    );
}

#[test]
fn oversized_declarations_are_refused_by_actual_fields_and_checked_arithmetic() {
    let plain = generate_configinfo_manifest(&identity(), &packed_rows()).unwrap();
    let text = String::from_utf8(plain).unwrap();
    let huge = text.replacen("\r\n{2,\"", "\r\n{18446744073709551615,\"", 1);
    assert_ne!(huge, text);
    assert!(validate_configinfo_manifest(huge.as_bytes()).is_err());
}
