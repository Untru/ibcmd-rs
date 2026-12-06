use std::{path::PathBuf, sync::Arc};

use ibcmd_config_apply::{
    portable::plan_first,
    restructure::bootstrap::{BootstrapOptions, BootstrapProfile},
    snapshot::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp},
};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure_engine::restructure::{names::deflate, storage};
use uuid::Uuid;

fn row(name: &str, bytes: Vec<u8>, clock: &StoredTimestamp) -> StoredRow {
    StoredRow {
        name: name.into(),
        part: 0,
        creation: clock.clone(),
        modified: clock.clone(),
        attributes: 9,
        data_size: bytes.len() as u64,
        bytes,
    }
}

fn first_stage(profile: BootstrapProfile, clock: &StoredTimestamp) -> ConfigurationSnapshot {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let (source, version) = match profile {
        BootstrapProfile::Platform83 => (fixtures.join("empty-xml-8.3.27"), "2.20"),
        BootstrapProfile::Platform85 => (fixtures.join("tiny-source"), "2.21"),
    };
    let config = std::fs::read(source.join("Configuration.xml")).unwrap();
    let mut files = vec![(source.join("Configuration.xml"), Arc::new(config.clone()))];
    for collection in ["Languages", "CommonModules"] {
        let directory = source.join(collection);
        if directory.exists() {
            for item in std::fs::read_dir(directory).unwrap() {
                let path = item.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "xml") {
                    let bytes = std::fs::read(&path).unwrap();
                    files.push((path, Arc::new(bytes)));
                }
            }
        }
    }
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(&config).unwrap();
    let mut staged = vec![
        row("root", deflate(&root::root_row(&facts)).unwrap(), clock),
        row(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
            clock,
        ),
    ];
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        let plain = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        staged.push(row(&entry.uuid, deflate(&plain).unwrap(), clock));
    }
    let names = staged.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    staged.push(row(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        clock,
    ));
    let schema = storage::EMPTY_GENERATION.to_vec();
    let params = vec![
        row("DBNames", deflate(b"{52,{0}}").unwrap(), clock),
        row("unrelated-params", vec![7, 8, 9], clock),
    ];
    ConfigurationSnapshot {
        active: vec![],
        staged,
        params,
        files: vec![row("unrelated-file", vec![1, 2, 3], clock)],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema.clone(),
            new_generation_created: schema.clone(),
            new_generation_dropped: schema,
        }],
    }
}

#[test]
fn first_publication_binds_complete_stage_and_preserves_unrelated_bytes() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for clock in [
            StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
            StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
            StoredTimestamp::SqlServer("2026-12-01T22:30:00".into()),
        ] {
            let source = first_stage(profile, &clock);
            let preimage = source.clone();
            let options = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let plan = plan_first(&source, &options, &clock).unwrap();
            plan.require_source(&source).unwrap();
            assert_eq!(source, preimage);
            assert!(plan.output().staged.is_empty());
            assert_eq!(plan.output().active, preimage.staged);
            assert!(plan.created_tables().is_empty());
            assert_eq!(plan.output().params.iter().filter(|r| r.name.ends_with(".si")).count(), 16);
            assert_eq!(plan.output().params.iter().find(|r| r.name == "unrelated-params"), preimage.params.last());
            assert_eq!(plan.output().files.iter().find(|r| r.name == "unrelated-file"), preimage.files.first());
            assert!(plan.output().files.iter().any(|r| r.name == "MobileVersions.dat"));
            assert!(!plan.preserved_platform_state().is_empty());
            assert!(plan_first(plan.output(), &options, &clock).is_err());
            let mut drift = source;
            drift.staged[0].attributes += 1;
            assert!(plan.require_source(&drift).is_err());
        }
    }
}

#[test]
fn first_publication_refuses_nonempty_deletion_stage_and_wrong_backend_clock() {
    let clock = StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]);
    let source = first_stage(BootstrapProfile::Platform85, &clock);
    let options = BootstrapOptions::default();
    assert!(plan_first(&source, &options, &StoredTimestamp::SqlServer("clock".into())).is_err());
    let mut malformed = source.clone();
    malformed.staged.push(row("deleted", deflate(b"{1,unexpected}").unwrap(), &clock));
    assert!(plan_first(&malformed, &options, &clock).is_err());
    let mut empty_marker = source;
    empty_marker.staged.push(row("deleted", deflate(b"0").unwrap(), &clock));
    let plan = plan_first(&empty_marker, &options, &clock).unwrap();
    assert!(!plan.output().active.iter().any(|r| r.name == "deleted"));
}
