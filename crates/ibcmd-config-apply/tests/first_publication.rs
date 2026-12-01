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
