use std::{fs, io::Read, path::PathBuf};

use ibcmd_config_apply::{
    portable::plan_first,
    restructure::bootstrap::BootstrapOptions,
    snapshot::{ActiveConfiguration, ConfigurationSnapshot, StoredTimestamp, file},
};
use ibcmd_filedb::{Timestamp, open_for_write};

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
    use ibcmd_config_apply::{
        restructure::{bootstrap::BootstrapProfile, names::deflate},
        snapshot::StoredRow,
    };
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use std::{collections::BTreeMap, sync::Arc};
    let (runtime, dialect, empty) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    };
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let scaffold = repo.join("file-infobase").join(empty);
    let public = repo.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
    let anchor = PathBuf::from("role-existing-activation");
    let configuration = fs::read_to_string(scaffold.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Catalog>CovTemplate</Catalog><Role>CovObjectRights</Role></ChildObjects>",
        );
    let files = vec![
        (
            anchor.join("Configuration.xml"),
            Arc::new(configuration.as_bytes().to_vec()),
        ),
        (
            anchor.join("Languages/Русский.xml"),
            Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
        ),
        (
            anchor.join("Catalogs/CovTemplate.xml"),
            Arc::new(fs::read(public.join("Catalogs/CovTemplate.xml")).unwrap()),
        ),
        (
            anchor.join("Roles/CovObjectRights.xml"),
            Arc::new(fs::read(public.join("Roles/CovObjectRights.xml")).unwrap()),
        ),
    ];
    let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let catalog = compiler
        .index
        .uuid_of("Catalog.CovTemplate")
        .unwrap()
        .to_owned();
    let role = compiler
        .index
        .uuid_of("Role.CovObjectRights")
        .unwrap()
        .to_owned();
    let row = format!("{role}.0");
    let mut packed = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ]);
    for entry in compiler.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        packed.insert(
            entry.uuid.clone(),
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                .unwrap(),
        );
    }
    // The ordinary native Role body: Read and View on the actual Catalog.
    let rights = |read| {
        format!(
            "{{10,{{1,{{{{1,{catalog},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,{read},aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}}},{{0}},4294967295,1,0,4294967295}}"
        )
    };
    packed.insert(row.clone(), deflate(rights(1).as_bytes()).unwrap());
    let names = packed.keys().cloned().collect::<Vec<_>>();
    packed.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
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
    let changed = deflate(rights(0).as_bytes()).unwrap();
    let body = active.staged.iter_mut().find(|r| r.name == row).unwrap();
    body.bytes = changed.clone();
    body.data_size = changed.len() as u64;
    let version = active
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    version.bytes =
        ibcmd_module_blob::patch_versions_blob_bytes(&version.bytes, &[row.clone()], false)
            .unwrap()
            .blob;
    version.data_size = version.bytes.len() as u64;
    (active, row, catalog, changed)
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
