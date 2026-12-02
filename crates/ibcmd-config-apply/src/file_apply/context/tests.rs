use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};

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

#[test]
fn rehashed_malformed_descriptor_refuses_context_without_changing_source_or_backup() {
    use ibcmd_mssql_extensions::{
        cas::{CasHash, CasManifest},
        mssql_extension_stage::{ExtensionStageRow, generate_configinfo_manifest},
        registry::decode_file_extension_zipped_info,
    };
    use ibcmd_restructure::descriptor::adoption::{
        adopted_object_from_plain, requires_descriptor_ast,
    };

    fn pack(plain: &[u8]) -> Vec<u8> {
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(plain).unwrap();
        encoder.finish().unwrap()
    }

    let scratch = fixture("applied");
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut active = db.config_rows("CONFIGCAS").unwrap();
    let registry = db.extension_registry().unwrap();
    let info = &registry[0].zipped_info;
    let root = CasHash::parse_hex(
        &decode_file_extension_zipped_info(info)
            .unwrap()
            .active_cas_root,
    )
    .unwrap();
    let root_row = active
        .iter()
        .find(|row| row.file_name == root.to_hex())
        .unwrap()
        .clone();
    let manifest = CasManifest::decode(&root_row.binary).unwrap();
    let mut replacement = None;
    for entry in manifest.entries() {
        if !requires_descriptor_ast(&entry.logical_name).unwrap()
            || entry.logical_name == manifest.identity().configuration_id.to_string()
        {
            continue;
        }
        let row = active
            .iter()
            .find(|row| row.file_name == entry.content_hash.to_hex())
            .unwrap();
        assert_eq!(row.part_no, 0);
        let mut plain = Vec::new();
        flate2::read::DeflateDecoder::new(row.binary.as_slice())
            .read_to_end(&mut plain)
            .unwrap();
        if adopted_object_from_plain(&entry.logical_name, &plain, false)
            .unwrap()
            .is_some()
        {
            continue;
        }
        let tree = ibcmd_restructure::brace::parse_row(&plain).unwrap();
        let text = ibcmd_restructure::brace::serialize(&tree);
        let tail = ",0,0,00000000-0000-0000-0000-000000000000,0";
        if !text.contains(tail) {
            continue;
        }
        let malformed = text.replacen(tail, ",0,,0,00000000-0000-0000-0000-000000000000,0", 1);
        let mut changed = row.clone();
        changed.binary = pack(malformed.as_bytes());
        let digest = CasHash::for_packed_bytes(&changed.binary);
        changed.file_name = digest.to_hex();
        changed.data_size = changed.binary.len().try_into().unwrap();
        replacement = Some((entry.logical_name.clone(), digest, changed));
        break;
    }
    let (name, hash, changed) =
        replacement.expect("native ordinary descriptor with an adoption tail");
    active.push(changed);
    let content = manifest
        .entries()
        .iter()
        .map(|entry| {
            let digest = if entry.logical_name == name {
                hash
            } else {
                entry.content_hash
            };
            let row = active
                .iter()
                .find(|row| row.file_name == digest.to_hex())
                .unwrap();
            ExtensionStageRow::new(entry.logical_name.clone(), row.binary.clone())
        })
        .collect::<Vec<_>>();
    let mut new_root = root_row.clone();
    new_root.binary = pack(&generate_configinfo_manifest(manifest.identity(), &content).unwrap());
    let new_hash = CasHash::for_packed_bytes(&new_root.binary);
    new_root.file_name = new_hash.to_hex();
    new_root.data_size = new_root.binary.len().try_into().unwrap();
    active.push(new_root);
    let table = db.table("_EXTENSIONSINFO").unwrap();
    let at = table
        .fields
        .iter()
        .position(|f| f.name == "_EXTENSIONZIPPEDINFO")
        .unwrap();
    let mut records = db.rows("_EXTENSIONSINFO").unwrap();
    let record = records
        .iter_mut()
        .find(|r| r.get(at) == Some(&ibcmd_filedb::Cell::Binary(info.clone())))
        .unwrap();
    let ibcmd_filedb::Cell::Binary(bytes) = &mut record[at] else {
        unreachable!()
    };
    let positions = bytes
        .windows(root.as_bytes().len())
        .enumerate()
        .filter_map(|(at, bytes)| (bytes == root.as_bytes()).then_some(at))
        .collect::<Vec<_>>();
    assert_eq!(
        positions.len(),
        1,
        "the measured envelope contains one active digest"
    );
    let start = positions[0];
    bytes[start..start + new_hash.as_bytes().len()].copy_from_slice(new_hash.as_bytes());
    assert_eq!(
        decode_file_extension_zipped_info(bytes)
            .unwrap()
            .active_cas_root,
        new_hash.to_hex()
    );
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIGCAS",
                rows: &active,
            },
            Mutation::Rows {
                table: "_EXTENSIONSINFO",
                rows: &records,
            },
        ])
        .unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = crate::snapshot::file::read(&mut session).unwrap();
    let error = crate::file_apply::read_change_context(
        &mut session,
        &source,
        crate::restructure::bootstrap::BootstrapProfile::Platform83,
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("empty field"), "{error:#}");
    source.require_current(&session).unwrap();
    drop(session);
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}
