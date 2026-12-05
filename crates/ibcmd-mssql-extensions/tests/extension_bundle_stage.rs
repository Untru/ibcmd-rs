//! The pure atomic proposal is never a database write authorization.
use flate2::{Compression, write::DeflateEncoder};
use ibcmd_mssql_extensions::{
    cas::{CasHash, CasManifest, CasStorageRow},
    extension_bundle_stage::{
        BundleBackend, BundleCapture, BundleChild, BundleMemberCapture, BundlePreflight,
        RegistryClock, RegistryEpoch, validate_bundle_name,
    },
    mssql_extension_stage::{ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest},
};
use ibcmd_schema::extension_registry::{ExtensionCreationProfile, ExtensionRegistryLayout as L};
use std::io::Write;
use uuid::Uuid;

fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn test_envelope(root: CasHash) -> Vec<u8> {
    // This is a clean-room test envelope, not an encoder used for writes.
    let mut bytes = L::MAGIC.to_vec();
    bytes.extend_from_slice(root.as_bytes());
    let mut body = vec![0; L::MIN_BODY_HEADER_BYTES];
    body[..L::UNSAFE_ENABLED_HEADER.len()].copy_from_slice(&L::UNSAFE_ENABLED_HEADER);
    body[L::SAFE_MODE] = 0x82;
    body[L::SECURITY_PROFILE] = L::EMPTY_STRING_MARKER;
    let metadata_start = L::SECURITY_PROFILE + 1;
    body[metadata_start] = L::UTF8_MARKER;
    body[metadata_start + 1] = 1;
    bytes.extend(body);
    bytes.extend(b"x");
    bytes.extend([L::UTF8_MARKER, 3]);
    bytes.extend(b"1.0");
    bytes.extend([0x81, 0x81, 0x20]); // inactive use flag is not an absent active graph
    bytes
}

fn member(
    ordinal: u8,
    name: &str,
    backend: BundleBackend,
    profile: ExtensionCreationProfile,
) -> (BundleMemberCapture, BundleChild) {
    let root_id = Uuid::from_u128(u128::from(ordinal));
    let content_rows = vec![
        ExtensionStageRow::new(root_id.to_string(), pack(&[ordinal])),
        ExtensionStageRow::new(format!("{root_id}.0"), pack(b"one shared body")),
    ];
    let identity = ConfigInfoIdentity {
        storage_format: match profile {
            ExtensionCreationProfile::V8327 => 80_327,
            ExtensionCreationProfile::V851529 => 80_501,
        },
        configuration_id: root_id,
        descriptor: vec![ordinal; 64],
    };
    let packed_manifest = pack(&generate_configinfo_manifest(&identity, &content_rows).unwrap());
    let root = CasHash::for_packed_bytes(&packed_manifest);
    let mut active_rows = vec![CasStorageRow::new(root, packed_manifest)];
    active_rows.extend(content_rows.iter().map(|row| {
        CasStorageRow::new(
            CasHash::for_packed_bytes(&row.binary_data),
            row.binary_data.clone(),
        )
    }));
    let epoch = match backend {
        BundleBackend::File => {
            let mut row_version = [0; 16];
            row_version[..4].copy_from_slice(&1u32.to_le_bytes());
            row_version[8..12].copy_from_slice(&2u32.to_le_bytes());
            RegistryEpoch::File {
                row_version,
                record_counter: 2,
            }
        }
        BundleBackend::Postgres => RegistryEpoch::Postgres(2),
        BundleBackend::Mssql => RegistryEpoch::Mssql(2u64.to_be_bytes()),
    };
    let update_time = match backend {
        BundleBackend::File => RegistryClock::File([0; 7]),
        BundleBackend::Postgres => RegistryClock::Postgres("0001-01-01T00:00:00".into()),
        BundleBackend::Mssql => RegistryClock::Mssql("2001-01-01T00:00:00".into()),
    };
    (
        BundleMemberCapture {
            physical_id: [ordinal; 16],
            name: name.to_owned(),
            order: i64::from(ordinal),
            purpose: 0,
            scope: 1,
            distributed: false,
            epoch,
            update_time,
            master_node: L::EMPTY_FILE_MASTER_NODE.into(),
            zipped_info: test_envelope(root),
            active_rows,
        },
        BundleChild {
            name: name.to_owned(),
            content_rows,
        },
    )
}

fn pair(
    backend: BundleBackend,
    profile: ExtensionCreationProfile,
) -> (BundleCapture, Vec<BundleChild>) {
    let (first, first_child) = member(1, "First", backend, profile);
    let (second, second_child) = member(2, "Second", backend, profile);
    (
        BundleCapture {
            backend,
            profile,
            target_generation: [1; 32],
            base_generation: [2; 32],
            staged_rows: 0,
            members: vec![first, second],
        },
        vec![first_child, second_child],
    )
}

fn replace_active_graph(
    member: &mut BundleMemberCapture,
    identity: &ConfigInfoIdentity,
    rows: &[ExtensionStageRow],
) {
    let packed_manifest = pack(&generate_configinfo_manifest(identity, rows).unwrap());
    let root = CasHash::for_packed_bytes(&packed_manifest);
    assert_eq!(
        CasManifest::decode(&packed_manifest).unwrap().identity(),
        identity
    );
    member.zipped_info = test_envelope(root);
    member.active_rows = vec![CasStorageRow::new(root, packed_manifest)];
    member.active_rows.extend(rows.iter().map(|r| {
        CasStorageRow::new(
            CasHash::for_packed_bytes(&r.binary_data),
            r.binary_data.clone(),
        )
    }));
}

fn prepare(capture: BundleCapture) -> BundlePreflight {
    BundlePreflight::new(capture, ["First".to_owned(), "Second".to_owned()]).unwrap()
}

#[test]
fn complete_two_changed_children_share_one_bound_plan_all_profiles_and_backends() {
    for profile in ExtensionCreationProfile::ALL {
        for backend in [
            BundleBackend::File,
            BundleBackend::Postgres,
            BundleBackend::Mssql,
        ] {
            let (capture, mut children) = pair(backend, profile);
            for child in &mut children {
                child.content_rows[1].binary_data = pack(b"changed body");
            }
            let plan = prepare(capture.clone()).finish(children).unwrap();
            assert_eq!(plan.stages().len(), 2);
            assert!(plan.unchanged().is_empty());
            assert_eq!(plan.physical_rows().len(), 6);
            let names = plan
                .physical_rows()
                .map(|row| row.file_name)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(names.len(), 6);
            for (stage, original) in plan.stages().iter().zip(&capture.members) {
                assert_eq!(stage.name(), original.name.as_str());
                let root = stage
                    .plan()
                    .rows()
                    .iter()
                    .find(|r| r.logical_name == "configinfo")
                    .unwrap();
                let identity = CasManifest::decode(&root.binary_data).unwrap();
                let original_manifest =
                    CasManifest::decode(&original.active_rows[0].packed).unwrap();
                assert_eq!(identity.identity(), original_manifest.identity());
                assert_eq!(stage.plan().rows().len(), 3);
                for row in stage.plan().rows() {
                    let expected =
                        format!("{}__{}", stage.plan().namespace_prefix(), row.logical_name);
                    assert!(names.contains(expected.as_str()));
                }
            }
            assert_ne!(
                plan.stages()[0].plan().namespace_prefix(),
                plan.stages()[1].plan().namespace_prefix()
            );
            let mut reordered = capture.clone();
            reordered.members.reverse();
            for row in &mut reordered.members {
                row.active_rows.reverse();
            }
            plan.verify_preimage(reordered).unwrap();
            for mode in 0..4 {
                let mut drift = capture.clone();
                match mode {
                    0 => drift.base_generation[0] ^= 1,
                    1 => drift.target_generation[0] ^= 1,
                    2 => drift.staged_rows = 1,
                    _ => drift.members[1].order = 3,
                }
                assert!(plan.verify_preimage(drift).is_err());
            }
            let mut drift = capture;
            drift.members[1].zipped_info.push(0);
            assert!(plan.verify_preimage(drift).is_err());
        }
    }
}

#[test]
fn unchanged_complete_bundle_and_empty_inventory_do_not_propose_a_mutation() {
    let (capture, mut children) = pair(BundleBackend::Postgres, ExtensionCreationProfile::V8327);
    let plan = prepare(capture.clone()).finish(children.clone()).unwrap();
    assert!(plan.stages().is_empty());
    assert_eq!(plan.physical_rows().len(), 0);
    assert_eq!(plan.unchanged(), &["First".to_owned(), "Second".to_owned()]);
    children[1].content_rows[1].binary_data = pack(b"changed only second");
    let plan = prepare(capture.clone()).finish(children).unwrap();
    assert_eq!(plan.stages()[0].name(), "Second");
    assert_eq!(plan.physical_rows().len(), 3);
    assert_eq!(plan.unchanged(), &["First".to_owned()]);
    let mut empty = capture;
    empty.members.clear();
    let plan = BundlePreflight::new(empty, Vec::<String>::new())
        .unwrap()
        .finish(vec![])
        .unwrap();
    assert!(plan.stages().is_empty() && plan.unchanged().is_empty());
}

#[test]
fn complete_scope_refuses_missing_extra_ambiguous_nonlocal_or_prepared_members() {
    let (capture, children) = pair(BundleBackend::Mssql, ExtensionCreationProfile::V851529);
    for names in [
        vec!["First"],
        vec!["First", "Second", "Extra"],
        vec!["first", "Second"],
        vec!["First", "First"],
        vec!["First", ".."],
    ] {
        assert!(
            BundlePreflight::new(capture.clone(), names.into_iter().map(str::to_owned)).is_err()
        );
    }
    let mut invalid = capture.clone();
    invalid.members[1].distributed = true;
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.members[1].physical_id = invalid.members[0].physical_id;
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.members[1].epoch = RegistryEpoch::Postgres(2);
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.members[1].master_node = "unknown".into();
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.members[1].update_time = RegistryClock::File([0; 7]);
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.profile = ExtensionCreationProfile::V8327;
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    let profile_start = L::PREFIX_BYTES + L::SECURITY_PROFILE;
    drop(invalid.members[1].zipped_info.splice(
        profile_start..profile_start + 1,
        [L::UTF8_MARKER, 4, b't', b'e', b's', b't'],
    ));
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut invalid = capture.clone();
    invalid.staged_rows = 1;
    assert!(BundlePreflight::new(invalid, ["First".into(), "Second".into()]).is_err());
    let mut late = children.clone();
    late.pop();
    assert!(prepare(capture.clone()).finish(late).is_err());
    let mut late = children.clone();
    late[1].name = "first".into();
    assert!(prepare(capture.clone()).finish(late).is_err());
    let mut late = children;
    late[1].content_rows = late[0].content_rows.clone();
    assert!(prepare(capture).finish(late).is_err());
}

#[test]
fn late_graph_corruption_never_returns_a_prefix_plan() {
    let (capture, children) = pair(BundleBackend::File, ExtensionCreationProfile::V8327);
    for mode in 0..4 {
        let mut broken = capture.clone();
        match mode {
            0 => {
                broken.members[1].active_rows.pop();
            }
            1 => broken.members[1].active_rows[1].packed.push(0),
            2 => {
                let extra = broken.members[0].active_rows[0].clone();
                broken.members[1].active_rows.push(extra);
            }
            _ => broken.members[1].zipped_info[L::MAGIC.len()..L::PREFIX_BYTES].fill(0),
        }
        assert!(BundlePreflight::new(broken, ["First".into(), "Second".into()]).is_err());
    }
    for mode in 0..5 {
        let mut broken = children.clone();
        broken[0].content_rows[1].binary_data = pack(b"valid earlier change");
        match mode {
            0 => broken[1].content_rows[1].binary_data.push(0),
            1 => broken[1].content_rows[1].attributes = 1,
            2 => broken[1].content_rows[1].part_no = 1,
            3 => {
                let duplicate = broken[1].content_rows[0].clone();
                broken[1].content_rows.push(duplicate);
            }
            _ => {
                broken[1].content_rows.remove(0);
            }
        }
        assert!(prepare(capture.clone()).finish(broken).is_err());
    }
}

#[test]
fn validly_packed_nil_root_and_trailing_space_aliases_cannot_enter_a_bundle() {
    let (capture, children) = pair(BundleBackend::Mssql, ExtensionCreationProfile::V8327);
    let mut nil = capture.clone();
    let mut identity = CasManifest::decode(&nil.members[1].active_rows[0].packed)
        .unwrap()
        .identity()
        .clone();
    identity.configuration_id = Uuid::nil();
    let nil_content = [ExtensionStageRow::new(
        Uuid::nil().to_string(),
        pack(b"synthetic nil root"),
    )];
    replace_active_graph(&mut nil.members[1], &identity, &nil_content);
    let error = BundlePreflight::new(nil, ["First".into(), "Second".into()])
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("nil configuration identity"),
        "{error}"
    );

    for (suffix, body) in [
        (" ", b"distinct trailing-space alias".as_slice()),
        ("  ", b"second alias".as_slice()),
    ] {
        let mut bad = capture.clone();
        let identity = CasManifest::decode(&bad.members[1].active_rows[0].packed)
            .unwrap()
            .identity()
            .clone();
        let mut rows = children[1].content_rows.clone();
        rows.push(ExtensionStageRow::new(
            format!("{}{suffix}", rows[1].logical_name),
            pack(body),
        ));
        replace_active_graph(&mut bad.members[1], &identity, &rows);
        let error = BundlePreflight::new(bad, ["First".into(), "Second".into()])
            .err()
            .unwrap();
        assert!(
            error
                .to_string()
                .contains("ambiguous active extension logical names"),
            "{error}"
        );
        let mut candidate = children.clone();
        candidate[0].content_rows[1].binary_data = pack(b"earlier valid edit");
        candidate[1].content_rows = rows;
        assert!(prepare(capture.clone()).finish(candidate).is_err());
    }
    let mut candidate = children;
    candidate[1].content_rows.push(ExtensionStageRow::new(
        "ConfigInfo ",
        pack(b"alias of generated manifest"),
    ));
    assert!(prepare(capture).finish(candidate).is_err());
}

#[test]
fn shared_active_address_is_exact_across_peers_before_graph_validation() {
    let (capture, children) = pair(BundleBackend::Postgres, ExtensionCreationProfile::V851529);
    // The same synthetic body is really shared by both manifest mappings.
    let hash = CasHash::for_packed_bytes(&children[0].content_rows[1].binary_data);
    assert!(
        capture
            .members
            .iter()
            .all(|member| member.active_rows.iter().any(|row| row.hash == hash))
    );
    let mut mismatch = capture.clone();
    let shared = mismatch.members[1]
        .active_rows
        .iter_mut()
        .find(|row| row.hash == hash)
        .unwrap();
    shared.packed.push(0);
    let error = BundlePreflight::new(mismatch, ["First".into(), "Second".into()])
        .err()
        .unwrap();
    // Distinguish the cross-peer consistency gate from the later SHA check:
    // no actual SHA collision or malformed content is needed as evidence.
    assert!(
        error
            .to_string()
            .contains("same CAS address names different packed bytes across bundle peers"),
        "{error}"
    );
    assert!(prepare(capture).finish(children).is_ok());
}

#[test]
fn portable_names_keep_export_rules_without_silent_renaming() {
    for name in [
        "", ".", "..", "a:b", "a/b", "a\\b", "a.", "a ", "CON.txt", "LPT¹", "a\n", "NUL .txt",
        "A*B",
    ] {
        assert!(validate_bundle_name(name).is_err(), "{name:?}");
    }
    for name in ["Альфа", "Ext", "A.B", "COM10"] {
        assert!(validate_bundle_name(name).is_ok(), "{name:?}");
    }
}
