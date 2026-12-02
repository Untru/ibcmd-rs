use std::{fs, io::Read, path::PathBuf};

use ibcmd_filedb::{FileDb, Mutation, TableDefinition, open_for_write};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(case: &str) -> Scratch {
    let path = std::env::temp_dir().join(format!(
        "ibcmd-file-extension-context-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/extensions-8327")
        .join(format!("{case}.1CD.gz"));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

#[test]
fn native_registry_and_active_images_supply_real_adoption_facts_under_the_write_descriptor() {
    let scratch = fixture("applied");
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = crate::snapshot::file::read(&mut session).unwrap();
    let inputs = super::extensions(&mut session, &source.configuration).unwrap();
    assert_eq!(inputs.registered, 2);
    assert!(inputs.schema_busy.is_none(), "{:?}", inputs.schema_busy);
    assert!(
        inputs.adoptions_read,
        "registered native images must be read rather than represented as unknown"
    );
    assert!(
        inputs
            .adoptions
            .iter()
            .any(|a| a.image == "active" && a.object.name == "ОбщийМодуль"),
        "the native clean-room extension adopts the base common module"
    );
    assert_eq!(
        inputs
            .adoptions
            .iter()
            .map(|a| &a.extension)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
    let independent = crate::restructure::extensions::ChangedObject {
        kind: "Catalog",
        name: "IndependentCleanRoomCatalog",
        uuid: "31313131-3131-4313-8313-313131313131",
        table: "ReferenceIndependent",
    };
    crate::restructure::extensions::check(&inputs, &[independent]).unwrap();
    let adopted = inputs
        .adoptions
        .iter()
        .find(|a| a.object.name == "ОбщийМодуль")
        .unwrap();
    let changed = crate::restructure::extensions::ChangedObject {
        kind: "CommonModule",
        name: &adopted.object.name,
        uuid: &adopted.object.uuid,
        table: "",
    };
    assert!(matches!(
        crate::restructure::extensions::check(&inputs, &[changed]),
        Err(crate::restructure::extensions::Refusal::Adopted { .. })
    ));
    crate::file_apply::read_change_context(
        &mut session,
        &source,
        crate::restructure::bootstrap::BootstrapProfile::Platform83,
    )
    .unwrap();
    source.require_current(&session).unwrap();
    drop(session);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert!(!ibcmd_filedb::backup_file(&scratch.0).exists());
}

#[test]
fn genuine_native_pending_images_remain_a_structural_refusal() {
    let scratch = fixture("mixed");
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = crate::snapshot::file::read(&mut session).unwrap();
    let inputs = super::extensions(&mut session, &source.configuration).unwrap();
    assert_eq!(inputs.registered, 2);
    assert!(inputs.adoptions.iter().any(|a| a.image == "active"));
    assert!(inputs.adoptions.iter().any(|a| a.image == "staged"));
    let refusal = crate::restructure::extensions::check(&inputs, &[]).unwrap_err();
    assert!(
        matches!(
            refusal,
            crate::restructure::extensions::Refusal::SchemaBusy { .. }
        ),
        "{refusal}"
    );
    source.require_current(&session).unwrap();
    drop(session);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert!(!ibcmd_filedb::backup_file(&scratch.0).exists());
}

#[test]
fn service_index_profiles_refuse_every_unmeasured_change_and_mixed_pair() {
    for change in [
        "rename", "unique", "bounds", "extra", "order", "mixed", "field",
    ] {
        let scratch = fixture("applied");
        let mut db = FileDb::open(&scratch.0).unwrap();
        let table = db.table("_EXTENSIONSRESTRUCT").unwrap().clone();
        let rows = db.rows(&table.name).unwrap();
        drop(db);
        let mut definition = TableDefinition {
            name: table.name.clone(),
            fields: table.fields,
            indexes: table.indexes,
        };
        match change {
            "rename" => definition.indexes[0].name.push_str("_UNKNOWN"),
            "unique" => definition.indexes[0].unique = true,
            "bounds" => definition.indexes[0].fields[0].length = 15,
            "extra" => {
                let mut index = definition.indexes[0].clone();
                index.name = "EXTRA".into();
                definition.indexes.push(index);
            }
            "order" => definition.indexes[0].fields.reverse(),
            "mixed" => {
                let role = ibcmd_mssql_extensions::registry::ExtensionServiceIndexProfile::Split
                    .roles()
                    .iter()
                    .find(|r| r.physical == definition.name)
                    .unwrap();
                definition.indexes = role
                    .indexes
                    .iter()
                    .map(|i| ibcmd_filedb::IndexDefinition {
                        name: i.name.into(),
                        unique: i.unique,
                        fields: i
                            .fields
                            .iter()
                            .map(|(n, l)| ibcmd_filedb::IndexField {
                                name: (*n).into(),
                                length: *l,
                            })
                            .collect(),
                    })
                    .collect();
            }
            "field" => definition.fields.swap(0, 1),
            _ => unreachable!(),
        }
        if change == "bounds" {
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
            let error = open_for_write(&scratch.0)
                .unwrap()
                .mutate(&[Mutation::Define {
                    definition: &definition,
                    rows: &rows,
                }])
                .unwrap_err();
            assert!(
                error.to_string().contains("index component length"),
                "{error}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                b"previous recovery"
            );
            continue;
        }
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &rows,
            }])
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let source = crate::snapshot::file::read(&mut session).unwrap();
        let error = super::extensions(&mut session, &source.configuration).unwrap_err();
        assert!(
            format!("{error:#}").contains("measured index profiles"),
            "{change}: {error:#}"
        );
        source.require_current(&session).unwrap();
        drop(session);
        assert_eq!(
            fs::read(scratch.0.join("1Cv8.1CD")).unwrap(),
            before,
            "{change}"
        );
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            b"previous recovery",
            "{change}"
        );
    }
}

#[test]
fn missing_or_corrupt_native_images_never_become_empty_adoption_facts() {
    for change in ["missing-root", "bad-hash", "orphan-namespace"] {
        let scratch = fixture(if change == "orphan-namespace" {
            "mixed"
        } else {
            "applied"
        });
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut active = db.config_rows("CONFIGCAS").unwrap();
        let mut staged = db.config_rows("CONFIGCASSAVE").unwrap();
        let registry = db.extension_registry().unwrap();
        let root = ibcmd_mssql_extensions::registry::decode_file_extension_zipped_info(
            &registry[0].zipped_info,
        )
        .unwrap()
        .active_cas_root;
        drop(db);
        match change {
            "missing-root" => active.retain(|r| r.file_name != root),
            "bad-hash" => {
                let row = active.iter_mut().find(|r| r.file_name == root).unwrap();
                row.binary[0] ^= 1;
            }
            "orphan-namespace" => staged[0].file_name = "unknown-extension__configinfo".into(),
            _ => unreachable!(),
        }
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[
                Mutation::Config {
                    table: "CONFIGCAS",
                    rows: &active,
                },
                Mutation::Config {
                    table: "CONFIGCASSAVE",
                    rows: &staged,
                },
            ])
            .unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let mut session = open_for_write(&scratch.0).unwrap();
        let source = crate::snapshot::file::read(&mut session).unwrap();
        let error = super::extensions(&mut session, &source.configuration).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("CAS root") || text.contains("SHA-1") || text.contains("orphan"),
            "{change}: {text}"
        );
        source.require_current(&session).unwrap();
        drop(session);
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            b"previous recovery"
        );
    }
}
