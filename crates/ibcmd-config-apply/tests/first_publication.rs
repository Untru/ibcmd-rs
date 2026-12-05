use std::{fs, io::Read, path::PathBuf};

use ibcmd_config_apply::{
    portable::plan_first,
    restructure::bootstrap::BootstrapOptions,
    snapshot::{ActiveConfiguration, ConfigurationSnapshot, StoredTimestamp, file},
};
use ibcmd_filedb::{Timestamp, open_for_write};

#[path = "support/role_rights.rs"]
mod role_rights;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn first_stage() -> ConfigurationSnapshot {
    let path = std::env::temp_dir().join(format!(
        "ibcmd-first-publication-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let mut input = file::read(&mut session).unwrap().configuration;
    drop(session);
    input.staged = std::mem::take(&mut input.active);
    input
        .params
        .retain(|r| !r.name.ends_with(".si") && !r.name.eq_ignore_ascii_case("siVersions"));
    input
        .files
        .retain(|r| !r.name.eq_ignore_ascii_case("MobileVersions.dat"));
    assert!(input.validate().unwrap().is_first_application());
    input
}

fn existing_role_stage(
    profile: ibcmd_config_apply::restructure::bootstrap::BootstrapProfile,
) -> (ConfigurationSnapshot, String, String, Vec<u8>) {
    use ibcmd_config_apply::snapshot::StoredRow;
    let role_rights::RoleStage {
        packed,
        row,
        catalog,
        changed,
    } = role_rights::role_stage(profile);
    let mut initial = first_stage();
    let stamp = initial.staged[0].modified.clone();
    initial.staged = packed
        .into_iter()
        .map(|(name, bytes)| StoredRow {
            name,
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        })
        .collect();
    let first = plan_first(
        &initial,
        &BootstrapOptions {
            profile,
            ..BootstrapOptions::default()
        },
        &stamp,
    )
    .unwrap();
    let mut active = first.output().clone();
    active.staged = active.active.clone();
    let body = active.staged.iter_mut().find(|r| r.name == row).unwrap();
    body.bytes = changed.clone();
    body.data_size = changed.len() as u64;
    let version = active
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    version.bytes = ibcmd_module_blob::patch_versions_blob_bytes(
        &version.bytes,
        std::slice::from_ref(&row),
        false,
    )
    .unwrap()
    .blob;
    version.data_size = version.bytes.len() as u64;
    (active, row, catalog, changed)
}

#[test]
fn retained_empty_role_body_requires_absent_active_version() {
    use ibcmd_apply_check::apply_check::RuleId;
    use ibcmd_config_apply::{
        portable::{check_change, project_root_registry_stage},
        restructure::bootstrap::BootstrapProfile,
        snapshot::StoredRow,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let empty = role_rights::role_without_body_stage(profile);
        let full = role_rights::role_stage(profile);
        assert_eq!(empty.row, full.row);
        let owner = full.row.strip_suffix(".0").unwrap();
        assert_eq!(empty.packed[owner], full.packed[owner]);
        assert!(!empty.packed.contains_key(&full.row));
        let mut initial = first_stage();
        let stamp = initial.staged[0].modified.clone();
        let row = |name: String, bytes: Vec<u8>| StoredRow {
            name,
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        initial.staged = empty
            .packed
            .iter()
            .map(|(name, bytes)| row(name.clone(), bytes.clone()))
            .collect();
        let first = plan_first(
            &initial,
            &BootstrapOptions {
                profile,
                ..BootstrapOptions::default()
            },
            &stamp,
        )
        .unwrap();
        let mut input = first.output().clone();
        input
            .staged
            .push(row(full.row.clone(), full.packed[&full.row].clone()));
        let old_versions = input
            .active
            .iter()
            .find(|part| part.name == "versions")
            .unwrap();
        let next = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
            &old_versions.bytes,
            std::slice::from_ref(&full.row),
            false,
        )
        .unwrap()
        .blob;
        input.staged.push(row("versions".into(), next.clone()));
        let fingerprint = input.fingerprint().unwrap();
        let projection = project_root_registry_stage(&input, profile)
            .expect("a retained empty Role acquiring Rights is a source-bound lifecycle");
        assert!(projection.registry.added.is_empty() && projection.registry.removed.is_empty());
        assert_eq!(
            projection.added_rows,
            [full.row.clone()].into_iter().collect()
        );
        assert!(projection.removed_rows.is_empty());
        assert_eq!(projection.source_fingerprint(), fingerprint);
        use ibcmd_config_apply::restructure::bootstrap::RootLeafService;
        assert_eq!(projection.registry.modified.len(), 1);
        let modification = &projection.registry.modified[0];
        assert_eq!(modification.before.uuid, owner);
        assert_eq!(
            modification.before.service,
            RootLeafService::RoleSecurity { has_body: false }
        );
        assert_eq!(
            modification.after.service,
            RootLeafService::RoleSecurity { has_body: true }
        );
        assert!(
            !modification.descriptor_changed
                && modification.body_changed
                && !modification.registry_header_changed
        );
        assert!(
            !projection.registry.root_nonmembership_changed
                && projection.registry.default_roles.is_none()
        );
        let verdict = check_change(&input, profile).unwrap();
        assert!(
            verdict.is_conclusive() && !verdict.needs_restructuring,
            "valid previously absent optional Role body: {:#?}",
            verdict.reasons
        );
        assert_eq!(verdict.stats.body_rows_by_role.get("Rights"), Some(&1));
        assert!(
            !verdict
                .reasons
                .iter()
                .any(|reason| reason.rule == RuleId::BodyRowUnreadable)
        );
        assert_eq!(input.fingerprint().unwrap(), fingerprint);

        // A version entry claims the old body, but the physical row is still
        // absent. This is a damaged preimage, not an empty Role.
        let mut damaged = input.clone();
        let old = damaged
            .active
            .iter_mut()
            .find(|part| part.name == "versions")
            .unwrap();
        old.bytes = next;
        old.data_size = old.bytes.len() as u64;
        assert!(
            !check_change(&damaged, profile)
                .is_ok_and(|verdict| verdict.is_conclusive() && !verdict.needs_restructuring)
        );
        assert!(project_root_registry_stage(&damaged, profile).is_err());
    }
}

#[test]
fn retained_role_rights_removal_and_rename_preserve_identity_and_registry_neighbours() {
    use ibcmd_config_apply::{
        portable::project_root_registry_stage,
        restructure::{
            bootstrap::{BootstrapProfile, RootLeafService},
            names::{deflate, inflate},
        },
        snapshot::StoredRow,
    };
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let full = role_rights::role_stage(profile);
        let owner = full.row.strip_suffix(".0").unwrap();
        let mut initial = first_stage();
        let stamp = initial.staged[0].modified.clone();
        let row = |name: String, bytes: Vec<u8>| StoredRow {
            name,
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        initial.staged = full
            .packed
            .iter()
            .map(|(name, bytes)| row(name.clone(), bytes.clone()))
            .collect();
        let first = plan_first(
            &initial,
            &BootstrapOptions {
                profile,
                ..BootstrapOptions::default()
            },
            &stamp,
        )
        .unwrap();
        let baseline = first.output().clone();
        let registry = baseline
            .params
            .iter()
            .find(|part| part.name == REGISTRY)
            .unwrap()
            .bytes
            .clone();
        let versions = &baseline
            .active
            .iter()
            .find(|part| part.name == "versions")
            .unwrap()
            .bytes;
        let mut removed = baseline.clone();
        let mut map = parse_versions_plain(&inflate_complete_row(versions).unwrap()).unwrap();
        assert!(map.entries.remove(&full.row).is_some());
        let names = map.entries.keys().cloned().collect::<Vec<_>>();
        let mut generations =
            std::iter::once(uuid::Uuid::new_v4().to_string()).chain(map.entries.values().cloned());
        let version_blob = deflate(&ibcmd_metadata_model::metadata_model::root::versions_row(
            &names,
            || generations.next().unwrap(),
        ))
        .unwrap();
        assert!(generations.next().is_none());
        removed.staged.push(row("versions".into(), version_blob));
        removed.staged.push(row(
            "deleted".into(),
            ibcmd_module_blob::deleted_row(std::slice::from_ref(&full.row)).unwrap(),
        ));
        let preimage = removed.fingerprint().unwrap();
        let projection = project_root_registry_stage(&removed, profile).unwrap();
        assert_eq!(projection.source_fingerprint(), preimage);
        assert_eq!(
            projection.removed_rows,
            [full.row.clone()].into_iter().collect()
        );
        assert!(
            projection.added_rows.is_empty()
                && projection.registry.added.is_empty()
                && projection.registry.removed.is_empty()
        );
        let modification = &projection.registry.modified[0];
        assert_eq!(modification.before.uuid, owner);
        assert_eq!(
            modification.before.service,
            RootLeafService::RoleSecurity { has_body: true }
        );
        assert_eq!(
            modification.after.service,
            RootLeafService::RoleSecurity { has_body: false }
        );
        assert!(
            modification.body_changed
                && !modification.descriptor_changed
                && !modification.registry_header_changed
        );
        assert_eq!(projection.registry.registry.bytes, registry);
        let mut bad = removed.clone();
        let deleted = bad
            .staged
            .iter_mut()
            .find(|part| part.name == "deleted")
            .unwrap();
        deleted.bytes = deflate(format!("\u{feff}1,\"{}\",1", full.row).as_bytes()).unwrap();
        deleted.data_size = deleted.bytes.len() as u64;
        assert!(project_root_registry_stage(&bad, profile).is_err());
        let mut missing = removed.clone();
        missing.staged.retain(|part| part.name != "deleted");
        assert!(project_root_registry_stage(&missing, profile).is_err());
        assert_eq!(removed.fingerprint().unwrap(), preimage);

        let mut renamed = baseline.clone();
        let text = String::from_utf8(inflate(&full.packed[owner]).unwrap()).unwrap();
        assert_eq!(text.matches("\"CovObjectRights\"").count(), 1);
        renamed.staged.push(row(
            owner.to_owned(),
            deflate(
                text.replace("\"CovObjectRights\"", "\"RoleIdentityRenamed\"")
                    .as_bytes(),
            )
            .unwrap(),
        ));
        renamed.staged.push(row(
            "versions".into(),
            ibcmd_module_blob::patch_versions_blob_bytes(versions, &[owner.to_owned()], false)
                .unwrap()
                .blob,
        ));
        let preimage = renamed.fingerprint().unwrap();
        let projection = project_root_registry_stage(&renamed, profile).unwrap();
        assert_eq!(projection.source_fingerprint(), preimage);
        assert!(projection.added_rows.is_empty() && projection.removed_rows.is_empty());
        let modification = &projection.registry.modified[0];
        assert!(
            modification.descriptor_changed
                && !modification.body_changed
                && modification.registry_header_changed
        );
        assert_eq!(modification.before_name, "CovObjectRights");
        assert_eq!(modification.after_name, "RoleIdentityRenamed");
        let before = inflate(&registry).unwrap();
        let after = inflate(&projection.registry.registry.bytes).unwrap();
        let before_main = ibcmd_restructure_engine::si::parse(&before).unwrap();
        let after_main = ibcmd_restructure_engine::si::parse(&after).unwrap();
        assert_eq!(before_main.classes, after_main.classes);
        for old in &before_main.records {
            let new = &after_main.records[after_main.index_of(&old.uuid).unwrap()];
            assert_eq!(old.parent, new.parent);
            assert_eq!(old.kind, new.kind);
            if old.uuid == owner {
                assert_eq!(new.name, "RoleIdentityRenamed");
            } else {
                assert_eq!(&before[old.start..old.end], &after[new.start..new.end]);
            }
        }
        assert_eq!(renamed.fingerprint().unwrap(), preimage);
    }
}

#[test]
fn adding_role_has_no_active_body_but_validates_its_complete_effective_graph() {
    use ibcmd_apply_check::apply_check::{ObjectOp, RuleId};
    use ibcmd_config_apply::{
        portable::{check_change, project_root_registry_stage},
        restructure::{
            bootstrap::{BootstrapProfile, RootLeafService},
            names::{deflate, inflate},
        },
        snapshot::StoredRow,
    };
    use ibcmd_restructure::configuration_service::parse_root_plain;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let without = role_rights::role_free_stage(profile);
        let with = role_rights::role_stage(profile);
        let configuration = parse_root_plain(&inflate(&with.packed["root"]).unwrap())
            .unwrap()
            .configuration_uuid;
        let owner = with.row.strip_suffix(".0").unwrap();
        assert!(!without.packed.contains_key(owner) && !without.packed.contains_key(&with.row));
        assert_eq!(without.catalog, with.catalog);
        let mut initial = first_stage();
        let stamp = initial.staged[0].modified.clone();
        let row = |name: String, bytes: Vec<u8>| StoredRow {
            name,
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        initial.staged = without
            .packed
            .iter()
            .map(|(name, bytes)| row(name.clone(), bytes.clone()))
            .collect();
        let first = plan_first(
            &initial,
            &BootstrapOptions {
                profile,
                ..BootstrapOptions::default()
            },
            &stamp,
        )
        .unwrap();
        let mut active = first.output().clone();
        assert!(active.staged.is_empty());
        let names = [configuration.clone(), owner.to_owned(), with.row.clone()];
        for name in &names {
            active
                .staged
                .push(row(name.clone(), with.packed[name].clone()));
        }
        let versions = active.active.iter().find(|r| r.name == "versions").unwrap();
        let changed = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
            &versions.bytes,
            &names,
            false,
        )
        .unwrap();
        active.staged.push(row("versions".into(), changed.blob));
        let before = active.fingerprint().unwrap();
        let projection = project_root_registry_stage(&active, profile).unwrap();
        assert_eq!(projection.source_fingerprint(), before);
        assert_eq!(
            projection.added_rows,
            [owner.to_owned(), with.row.clone()].into_iter().collect()
        );
        assert!(projection.removed_rows.is_empty() && projection.deleted_entries.is_empty());
        assert_eq!(projection.registry.added.len(), 1);
        assert_eq!(
            projection.registry.added[0].service,
            RootLeafService::RoleSecurity { has_body: true }
        );
        assert!(!projection.registry.root_nonmembership_changed);
        let mut omitted = active.clone();
        omitted.staged.retain(|part| part.name != with.row);
        assert!(project_root_registry_stage(&omitted, profile).is_err());
        let verdict = check_change(&active, profile).unwrap();
        assert!(
            verdict.objects.iter().any(|object| object.id == owner
                && object.kind == "Role"
                && object.op == ObjectOp::Added),
            "new Role descriptor not recognized: {:#?}",
            verdict.objects
        );
        assert!(
            !verdict
                .reasons
                .iter()
                .any(|reason| reason.rule == RuleId::BodyRowUnreadable),
            "new declared Role must not require an active Rights body: {:#?}",
            verdict.reasons
        );
        assert_eq!(verdict.stats.body_rows_by_role.get("Rights"), Some(&1));
        assert_eq!(active.fingerprint().unwrap(), before);
        let mut bad = active.clone();
        let body = bad.staged.iter_mut().find(|r| r.name == with.row).unwrap();
        let text = String::from_utf8(inflate(&body.bytes).unwrap())
            .unwrap()
            .replace(&with.catalog, "deed0000-0000-4000-8000-000000000009");
        body.bytes = deflate(text.as_bytes()).unwrap();
        body.data_size = body.bytes.len() as u64;
        assert!(project_root_registry_stage(&bad, profile).is_err());
        let verdict = check_change(&bad, profile).unwrap();
        assert!(
            verdict
                .reasons
                .iter()
                .any(|reason| reason.rule == RuleId::BodyRowUnreadable),
            "new role with unbound target was accepted"
        );
    }
}

#[test]
fn existing_role_rights_body_admission_is_bound_to_effective_metadata() {
    use ibcmd_config_apply::{
        portable::check_change,
        restructure::{
            bootstrap::BootstrapProfile,
            names::{deflate, inflate},
        },
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (source, row, catalog, changed) = existing_role_stage(profile);
        let before = source.fingerprint().unwrap();
        let verdict = check_change(&source, profile).unwrap();
        assert!(
            verdict.is_conclusive() && !verdict.needs_restructuring,
            "{profile:?}: {:#?}",
            verdict.reasons
        );
        assert_eq!(verdict.stats.body_rows_by_role.get("Rights"), Some(&1));
        assert_eq!(source.fingerprint().unwrap(), before);
        let mut partial = source.clone();
        partial
            .staged
            .retain(|part| part.name == row || part.name == "versions");
        let before_partial = partial.fingerprint().unwrap();
        let verdict = check_change(&partial, profile).unwrap();
        assert!(
            verdict.is_conclusive() && !verdict.needs_restructuring,
            "partial stage: {:#?}",
            verdict.reasons
        );
        assert_eq!(partial.fingerprint().unwrap(), before_partial);
        // A valid brace frame containing a target absent from this generation
        // must not be admitted as an opaque copy body.
        let mut malformed = source.clone();
        let text = String::from_utf8(inflate(&changed).unwrap())
            .unwrap()
            .replace(&catalog, "deed0000-0000-4000-8000-000000000009");
        let wrong = deflate(text.as_bytes()).unwrap();
        let body = malformed.staged.iter_mut().find(|r| r.name == row).unwrap();
        body.data_size = wrong.len() as u64;
        body.bytes = wrong;
        let original = malformed.fingerprint().unwrap();
        let verdict = check_change(&malformed, profile).unwrap();
        assert!(
            verdict.needs_restructuring || !verdict.is_conclusive(),
            "unbound role admitted"
        );
        assert_eq!(malformed.fingerprint().unwrap(), original);

        let mut damaged_old = source.clone();
        let body = damaged_old
            .active
            .iter_mut()
            .find(|part| part.name == row)
            .unwrap();
        body.bytes = deflate(b"{0}").unwrap();
        body.data_size = body.bytes.len() as u64;
        assert!(
            check_change(&damaged_old, profile)
                .unwrap()
                .needs_restructuring,
            "malformed active Role body was not bound"
        );

        let mut missing_old = source.clone();
        missing_old.active.retain(|part| part.name != row);
        assert!(
            !check_change(&missing_old, profile)
                .is_ok_and(|verdict| !verdict.needs_restructuring && verdict.is_conclusive()),
            "changed existing Role without active body was admitted"
        );

        let mut damaged_frame = source.clone();
        let body = damaged_frame
            .staged
            .iter_mut()
            .find(|part| part.name == row)
            .unwrap();
        body.bytes.extend_from_slice(b"trailing");
        body.data_size = body.bytes.len() as u64;
        assert!(
            check_change(&damaged_frame, profile)
                .unwrap()
                .needs_restructuring,
            "noncomplete Role compression frame admitted"
        );
    }
}

#[test]
fn first_publication_contains_service_bootstrap_and_consumes_the_stage() {
    let source = first_stage();
    let before = source.fingerprint().unwrap();
    let clock = StoredTimestamp::File(Timestamp::new(2026, 12, 1, 22, 30, 0).unwrap().0);
    let plan = plan_first(&source, &BootstrapOptions::default(), &clock).unwrap();
    assert_eq!(source.fingerprint().unwrap(), before);
    assert_eq!(plan.source_fingerprint(), before);
    plan.require_source(&source).unwrap();
    let output = plan.output();
    assert!(output.staged.is_empty());
    assert!(matches!(
        output.validate().unwrap().active,
        ActiveConfiguration::Applied(_)
    ));
    assert_eq!(output.active.len(), source.staged.len());
    for (old, new) in source.staged.iter().zip(&output.active) {
        assert_eq!(
            (
                &old.name,
                old.part,
                old.attributes,
                old.data_size,
                &old.bytes
            ),
            (
                &new.name,
                new.part,
                new.attributes,
                new.data_size,
                &new.bytes
            )
        );
        assert_eq!((&new.creation, &new.modified), (&clock, &clock));
    }
    assert_eq!(
        output
            .params
            .iter()
            .filter(|r| r.name.ends_with(".si"))
            .count(),
        16
    );
    assert!(output.params.iter().any(|r| r.name == "siVersions"));
    assert!(output.files.iter().any(|r| r.name == "MobileVersions.dat"));
    for row in &source.params {
        assert!(
            output.params.contains(row),
            "changed an unrelated preimage: {}",
            row.name
        );
    }
    assert!(plan.created_tables().is_empty());
    assert!(!plan.preserved_platform_state().is_empty());
}

#[test]
fn first_publication_does_not_accept_an_existing_or_reused_state() {
    let source = first_stage();
    let clock = source.staged[0].modified.clone();
    let plan = plan_first(&source, &BootstrapOptions::default(), &clock).unwrap();
    let mut current = plan.output().clone();
    current.staged = source.staged.clone();
    assert!(plan_first(&current, &BootstrapOptions::default(), &clock).is_err());
    current = source.clone();
    current.params[0].attributes ^= 1;
    assert!(plan.require_source(&current).is_err());
    assert!(
        plan_first(
            &source,
            &BootstrapOptions::default(),
            &StoredTimestamp::PostgreSql("2026-12-01 AD".into())
        )
        .is_err()
    );
}

#[test]
fn first_publication_consumes_the_importers_empty_deleted_marker() {
    let mut source = first_stage();
    let clock = source.staged[0].modified.clone();
    let bytes =
        ibcmd_config_apply::mssql_config_apply::versions::deflate_row(b"\xef\xbb\xbf0").unwrap();
    let mut deleted = source.staged[0].clone();
    deleted.name = "deleted".into();
    deleted.part = 0;
    deleted.data_size = bytes.len() as u64;
    deleted.bytes = bytes;
    source.staged.push(deleted);
    let plan = plan_first(&source, &BootstrapOptions::default(), &clock).unwrap();
    assert!(plan.output().staged.is_empty());
    assert!(
        !plan
            .output()
            .active
            .iter()
            .any(|row| row.name.eq_ignore_ascii_case("deleted"))
    );
    assert_eq!(plan.output().active.len() + 1, source.staged.len());
    let mut missing_marker = source.clone();
    missing_marker.staged.pop();
    assert!(plan.require_source(&missing_marker).is_err());
    for plain in [
        b"\xef\xbb\xbf1,\"22222222-2222-4222-8222-222222222222\",1".as_slice(),
        b"*".as_slice(),
    ] {
        let bytes = ibcmd_config_apply::mssql_config_apply::versions::deflate_row(plain).unwrap();
        let deleted = source.staged.last_mut().unwrap();
        deleted.data_size = bytes.len() as u64;
        deleted.bytes = bytes;
        assert!(plan_first(&source, &BootstrapOptions::default(), &clock).is_err());
    }
}

/// Replay only public/generated immutable native stage witnesses selected by
/// the operator. Copy each file before opening a WriteSession: this proof
/// never modifies the native reference. No platform executable is invoked.
#[test]
#[ignore = "requires an explicit manifest of disposable synthetic native File stages and applied references"]
fn native_first_dbnames_and_schema_witnesses() -> anyhow::Result<()> {
    use ibcmd_config_apply::restructure::bootstrap::BootstrapProfile;
    use ibcmd_restructure::{configuration_service::inflate_complete_row, names::DbNames};
    use serde::Deserialize;
    use sha2::{Digest, Sha256};

    #[derive(Deserialize)]
    struct Witness {
        label: String,
        profile: String,
        stage: PathBuf,
        stage_sha256: String,
        applied: PathBuf,
        applied_sha256: String,
    }
    let manifest = std::env::var_os("IBCMD_TEST_NATIVE_FIRST_NAMES_WITNESSES")
        .expect("explicit immutable witness manifest");
    let witnesses: Vec<Witness> = serde_json::from_reader(fs::File::open(manifest)?)?;
    anyhow::ensure!(!witnesses.is_empty(), "no witness cases");
    let path =
        std::env::temp_dir().join(format!("ibcmd-first-names-proof-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&path)?;
    let scratch = Scratch(path);
    let read_copy =
        |path: &std::path::Path, expected: &str| -> anyhow::Result<ConfigurationSnapshot> {
            let bytes = fs::read(path)?;
            anyhow::ensure!(
                format!("{:x}", Sha256::digest(&bytes)) == expected,
                "immutable witness digest differs"
            );
            let copy = scratch.0.join(uuid::Uuid::new_v4().to_string());
            fs::create_dir(&copy)?;
            fs::write(copy.join("1Cv8.1CD"), bytes)?;
            let mut session = open_for_write(&copy)?;
            Ok(file::read(&mut session)?.configuration)
        };
    let names = |snapshot: &ConfigurationSnapshot| -> anyhow::Result<Vec<u8>> {
        let mut rows = snapshot
            .params
            .iter()
            .filter(|row| row.name.eq_ignore_ascii_case("DBNames"))
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.part);
        anyhow::ensure!(!rows.is_empty(), "DBNames is absent");
        inflate_complete_row(
            &rows
                .iter()
                .flat_map(|row| row.bytes.iter().copied())
                .collect::<Vec<_>>(),
        )
    };
    let mut failures = Vec::new();
    for witness in witnesses {
        let result = (|| -> anyhow::Result<()> {
            let profile = match witness.profile.as_str() {
                "8.3.27.2214" => BootstrapProfile::Platform83,
                "8.5.1.1529" => BootstrapProfile::Platform85,
                _ => anyhow::bail!("unmeasured first witness profile"),
            };
            let source = read_copy(&witness.stage, &witness.stage_sha256)?;
            let reference = read_copy(&witness.applied, &witness.applied_sha256)?;
            anyhow::ensure!(
                source.validate()?.is_first_application() && reference.validate()?.staged.is_none(),
                "witness is not first publication"
            );
            let before = source.fingerprint()?;
            let plan = plan_first(
                &source,
                &BootstrapOptions {
                    profile,
                    ..Default::default()
                },
                &source.staged[0].creation,
            )?;
            let expected = names(&reference)?;
            let candidate = names(plan.output())?;
            let expected_model = DbNames::parse(&expected)?;
            let candidate_model = DbNames::parse(&candidate)?;
            let schema_equal = plan.output().published_schema == reference.published_schema;
            println!(
                "{} {} native={}/{} candidate={}/{} names_sha256={:x}/{:x} schema_equal={schema_equal}",
                witness.profile,
                witness.label,
                expected_model.max,
                expected_model.entries.len(),
                candidate_model.max,
                candidate_model.entries.len(),
                Sha256::digest(&expected),
                Sha256::digest(&candidate)
            );
            anyhow::ensure!(
                source.fingerprint()? == before && plan.output().staged.is_empty(),
                "first witness plan mutated source or left a stage"
            );
            anyhow::ensure!(
                schema_equal && expected == candidate,
                "native DBNames or DBSchema differs"
            );
            Ok(())
        })();
        if let Err(error) = result {
            failures.push(format!("{} {}: {error:#}", witness.profile, witness.label));
        }
    }
    anyhow::ensure!(
        failures.is_empty(),
        "native first DBNames witnesses differ: {failures:?}"
    );
    Ok(())
}
