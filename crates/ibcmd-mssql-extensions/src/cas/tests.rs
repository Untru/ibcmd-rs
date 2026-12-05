use super::*;
use std::collections::BTreeMap;
use std::io::Write;

fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn graph(root_tail: bool, content_tail: bool) -> (CasHash, Vec<CasStorageRow>) {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000015").unwrap();
    let mut content = packed(b"clean-room payload");
    if content_tail {
        content.extend_from_slice(b"trailing");
    }
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80327,
            configuration_id: id,
            descriptor: vec![],
        },
        &[ExtensionStageRow::new(id.to_string(), content.clone())],
    )
    .unwrap();
    let mut root = packed(&manifest);
    if root_tail {
        root.extend_from_slice(b"trailing");
    }
    let hash = CasHash::for_packed_bytes(&root);
    (
        hash,
        vec![
            CasStorageRow::new(hash, root),
            CasStorageRow::new(CasHash::for_packed_bytes(&content), content),
        ],
    )
}

#[test]
fn complete_cas_images_keep_file_origin_and_exact_payload() {
    let (root, rows) = graph(false, false);
    let image = resolve_file_cas_storage_image(root, rows).unwrap();
    assert_eq!(
        image.source_profile().unwrap().as_str(),
        "storage:file-configcas"
    );
    assert_eq!(image.entries()[0].unpacked_payload(), b"clean-room payload");
}

#[test]
fn normal_owned_materialization_exceeds_the_former_payload_and_image_ceiling() {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::from_u128(21);
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    let block = [b'x'; 8192];
    let blocks = MAX_STORAGE_PAYLOAD_BYTES / block.len() + 1;
    for _ in 0..blocks {
        encoder.write_all(&block).unwrap();
    }
    let body = encoder.finish().unwrap();
    let configuration = packed(b"{0}");
    let name = format!("{id}.0");
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80327,
            configuration_id: id,
            descriptor: Vec::new(),
        },
        &[
            ExtensionStageRow::new(id.to_string(), configuration.clone()),
            ExtensionStageRow::new(name.clone(), body.clone()),
        ],
    )
    .unwrap();
    let root = packed(&manifest);
    let hash = CasHash::for_packed_bytes(&root);
    let image = resolve_cas_storage_image(
        hash,
        vec![
            CasStorageRow::new(hash, root),
            CasStorageRow::new(CasHash::for_packed_bytes(&configuration), configuration),
            CasStorageRow::new(CasHash::for_packed_bytes(&body), body),
        ],
    )
    .unwrap();
    let entry = image
        .entries()
        .iter()
        .find(|entry| entry.logical_name().as_str() == name)
        .unwrap();
    assert_eq!(entry.unpacked_payload().len(), blocks * block.len());
    assert!(entry.unpacked_payload().len() > MAX_STORAGE_PAYLOAD_BYTES);
    assert!(entry.unpacked_payload().iter().all(|&byte| byte == b'x'));
}

#[test]
fn normal_owned_materialization_exceeds_the_former_image_entry_count() {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::from_u128(21);
    let configuration = packed(b"{0}");
    let body = packed(b"body");
    let mut content = vec![ExtensionStageRow::new(
        id.to_string(),
        configuration.clone(),
    )];
    content.extend((1..=MAX_STORAGE_ENTRIES).map(|n| {
        ExtensionStageRow::new(
            format!("{}.0", uuid::Uuid::from_u128(n as u128)),
            body.clone(),
        )
    }));
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80327,
            configuration_id: id,
            descriptor: Vec::new(),
        },
        &content,
    )
    .unwrap();
    drop(content);
    let root = packed(&manifest);
    let hash = CasHash::for_packed_bytes(&root);
    let image = resolve_cas_storage_image(
        hash,
        vec![
            CasStorageRow::new(hash, root),
            CasStorageRow::new(CasHash::for_packed_bytes(&configuration), configuration),
            CasStorageRow::new(CasHash::for_packed_bytes(&body), body),
        ],
    )
    .unwrap();
    assert_eq!(image.entries().len(), MAX_STORAGE_ENTRIES + 1);
    assert_eq!(
        image
            .entries()
            .iter()
            .filter(|entry| entry.unpacked_payload() == b"body")
            .count(),
        MAX_STORAGE_ENTRIES
    );
    assert_eq!(
        image
            .entries()
            .iter()
            .find(|entry| entry.logical_name().as_str() == id.to_string())
            .unwrap()
            .unpacked_payload(),
        b"{0}"
    );
}

#[test]
fn unbounded_sql_materialization_does_not_expand_the_file_profile_cohort() {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::from_u128(21);
    let body = packed(b"{0}");
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80501,
            configuration_id: id,
            descriptor: Vec::new(),
        },
        &[ExtensionStageRow::new(id.to_string(), body.clone())],
    )
    .unwrap();
    let root = packed(&manifest);
    let hash = CasHash::for_packed_bytes(&root);
    let rows = vec![
        CasStorageRow::new(hash, root),
        CasStorageRow::new(CasHash::for_packed_bytes(&body), body),
    ];
    assert!(resolve_cas_storage_image(hash, rows.clone()).is_ok());
    assert!(
        matches!(resolve_file_cas_storage_image(hash, rows), Err(CasGraphError::InvalidManifest(reason)) if reason.contains("80327"))
    );
}

#[test]
fn trailing_compressed_root_or_content_is_not_a_complete_cas_graph() {
    for (root_tail, content_tail) in [(true, false), (false, true)] {
        let (root, rows) = graph(root_tail, content_tail);
        assert!(resolve_file_cas_storage_image(root, rows).is_err());
    }
}

#[test]
fn missing_mismatched_and_duplicate_cas_content_is_refused() {
    let (root, rows) = graph(false, false);
    assert!(resolve_file_cas_storage_image(root, rows[..1].to_vec()).is_err());
    let mut bad = rows.clone();
    bad[1].packed = packed(b"different");
    assert!(resolve_file_cas_storage_image(root, bad).is_err());
    let mut duplicate = rows.clone();
    duplicate.push(rows[0].clone());
    assert!(resolve_file_cas_storage_image(root, duplicate).is_err());
}

#[test]
fn complete_inflate_crosses_output_buffers_and_enforces_its_existing_budget() {
    let plain = vec![b'Z'; 128 * 1024];
    let bytes = packed(&plain);
    assert_eq!(inflate_bounded(&bytes, plain.len()).unwrap(), plain);
    assert!(inflate_bounded(&bytes, plain.len() - 1).is_err());
    for end in [0, 1, bytes.len() - 1] {
        assert!(inflate_bounded(&bytes[..end], plain.len()).is_err());
    }
}

#[test]
fn admission_manifest_does_not_inherit_the_staging_descriptor_ceiling() {
    let id = "00000000-0000-0000-0000-000000000015";
    let descriptor = ibcmd_1c_text::encode_base64(&vec![7; 64 * 1024 + 1]);
    let digest = ibcmd_1c_text::encode_base64(&[3; 20]);
    let text =
        format!("{{0,{{216,0,{{80327,0}}}}}},{{2,{id},{descriptor}}},{{1,\"{id}\",{digest}}}");
    assert!(
        crate::mssql_extension_stage::validate_configinfo_manifest_bounded(text.as_bytes())
            .is_err()
    );
    let read = crate::mssql_extension_stage::validate_configinfo_manifest_for_admission(
        text.as_bytes(),
        &mut || Ok(()),
    )
    .unwrap();
    assert_eq!(read.identity.descriptor.len(), 64 * 1024 + 1);
}

#[test]
fn borrowed_admission_streams_beyond_the_image_payload_ceiling_without_retaining_body() {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000015").unwrap();
    let name = id.to_string();
    let body_name = format!("{name}.0");
    let block = [b'Z'; 8192];
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    let blocks = MAX_STORAGE_PAYLOAD_BYTES / block.len() + 1;
    for _ in 0..blocks {
        encoder.write_all(&block).unwrap();
    }
    let body = encoder.finish().unwrap();
    assert!(body.len() * 100 < blocks * block.len());
    let descriptor = packed(b"selected descriptor");
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80327,
            configuration_id: id,
            descriptor: vec![],
        },
        &[
            ExtensionStageRow::new(name.clone(), descriptor.clone()),
            ExtensionStageRow::new(body_name.clone(), body.clone()),
        ],
    )
    .unwrap();
    let root_bytes = packed(&manifest);
    let root = CasHash::for_packed_bytes(&root_bytes);
    let rows = BTreeMap::from([
        (root, root_bytes),
        (CasHash::for_packed_bytes(&body), body),
        (CasHash::for_packed_bytes(&descriptor), descriptor),
    ]);
    let mut ticks = 0;
    let mut seen = 0;
    visit_file_cas(
        root,
        |hash| rows.get(&hash).map(Vec::as_slice),
        |n| Ok(n == name),
        &mut || {
            ticks += 1;
            Ok(())
        },
        |record| {
            seen += 1;
            if record.name == body_name {
                assert!(record.plain.is_none());
                assert!(!record.configuration_root);
            } else {
                assert_eq!(record.plain, Some(b"selected descriptor".as_slice()));
                assert!(record.configuration_root);
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, 2);
    assert!(ticks >= blocks);
    let mut ticks = 0;
    let error = visit_file_cas(
        root,
        |hash| rows.get(&hash).map(Vec::as_slice),
        |_| Ok(false),
        &mut || {
            ticks += 1;
            if ticks == 100 {
                Err(CasGraphError::Interrupted("controlled cancellation".into()))
            } else {
                Ok(())
            }
        },
        |_| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(error, CasGraphError::Interrupted(_)));
    assert_eq!(ticks, 100);
}

#[test]
fn borrowed_admission_cardinality_is_bound_to_actual_manifest_fields_not_storage_image_count() {
    let id = "00000000-0000-0000-0000-000000000015";
    let content = packed(b"shared body");
    let hash = CasHash::for_packed_bytes(&content);
    let digest = ibcmd_1c_text::encode_base64(hash.as_bytes());
    let count = MAX_STORAGE_ENTRIES + 1;
    let mut text = format!("{{0,{{216,0,{{80327,0}}}}}},{{2,{id},}},{{{count},\"{id}\",{digest}");
    use std::fmt::Write as _;
    for ordinal in 0..count - 1 {
        write!(text, ",\"{id}.{ordinal:06}\",{digest}").unwrap();
    }
    text.push('}');
    assert!(
        crate::mssql_extension_stage::validate_configinfo_manifest_bounded(text.as_bytes())
            .is_err()
    );
    let bytes = packed(text.as_bytes());
    let root = CasHash::for_packed_bytes(&bytes);
    let mut seen = 0;
    visit_file_cas(
        root,
        |h| {
            if h == root {
                Some(bytes.as_slice())
            } else if h == hash {
                Some(content.as_slice())
            } else {
                None
            }
        },
        |_| Ok(false),
        &mut || Ok(()),
        |record| {
            assert!(record.plain.is_none());
            seen += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, count);
    let malformed = text.replacen(&format!("{{{count},"), &format!("{{{},", count + 1), 1);
    assert!(
        crate::mssql_extension_stage::validate_configinfo_manifest_for_admission(
            malformed.as_bytes(),
            &mut || Ok(())
        )
        .is_err()
    );
    assert!(matches!(
        crate::mssql_extension_stage::validate_configinfo_manifest_for_admission(
            text.as_bytes(),
            &mut || Err("stop".into())
        ),
        Err(crate::mssql_extension_stage::ExtensionStageError::Interrupted(_))
    ));
}

#[test]
fn borrowed_admission_manifest_has_no_legacy_plaintext_byte_ceiling() {
    let id = "00000000-0000-0000-0000-000000000015";
    let content = packed(b"body");
    let hash = CasHash::for_packed_bytes(&content);
    let digest = ibcmd_1c_text::encode_base64(hash.as_bytes());
    let mut text = format!("{{0,{{216,0,{{80327,0}}}}}},{{2,{id},}},{{1,\"{id}\",{digest}}}");
    text.extend(std::iter::repeat_n(
        ' ',
        MAX_CAS_MANIFEST_BYTES + 1 - text.len(),
    ));
    assert!(
        crate::mssql_extension_stage::validate_configinfo_manifest_bounded(text.as_bytes())
            .is_err()
    );
    let root_bytes = packed(text.as_bytes());
    let root = CasHash::for_packed_bytes(&root_bytes);
    let mut seen = 0;
    visit_file_cas(
        root,
        |h| {
            if h == root {
                Some(root_bytes.as_slice())
            } else if h == hash {
                Some(content.as_slice())
            } else {
                None
            }
        },
        |_| Ok(false),
        &mut || Ok(()),
        |record| {
            assert!(record.plain.is_none());
            seen += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, 1);
}

#[test]
fn repeated_content_addresses_never_skip_the_current_packed_byte_hash() {
    use crate::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
    };
    let id = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000015").unwrap();
    let body = packed(b"valid");
    let other = packed(b"different");
    let hash = CasHash::for_packed_bytes(&body);
    let manifest = generate_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: 80327,
            configuration_id: id,
            descriptor: vec![],
        },
        &[
            ExtensionStageRow::new(id.to_string(), body.clone()),
            ExtensionStageRow::new(format!("{id}.0"), body.clone()),
        ],
    )
    .unwrap();
    let root_bytes = packed(&manifest);
    let root = CasHash::for_packed_bytes(&root_bytes);
    let count = std::cell::Cell::new(0);
    let error = visit_file_cas(
        root,
        |h| {
            if h == root {
                Some(root_bytes.as_slice())
            } else if h == hash {
                let n = count.get();
                count.set(n + 1);
                Some(if n == 0 {
                    body.as_slice()
                } else {
                    other.as_slice()
                })
            } else {
                None
            }
        },
        |_| Ok(false),
        &mut || Ok(()),
        |_| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(error, CasGraphError::HashMismatch { .. }));
}
