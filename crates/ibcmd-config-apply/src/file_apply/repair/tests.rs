//! Physical File recovery controls with independently applied small donors.
use super::*;
use crate::{mssql_config_apply::first_route_tests::enum_stage_profile, test_scratch::TestScratch};
use ibcmd_filedb::{Cell, ConfigRow, Row, TableDefinition, backup_file};
use std::fs;

fn mutate_rows(path: &Path, table: &str, rows: &[Row]) {
    open_for_write(path)
        .unwrap()
        .mutate(&[Mutation::Rows { table, rows }])
        .unwrap();
}

#[test]
fn enum_recovery_key_multiset_rejects_duplicate_and_unclassified_cells() {
    let row = vec![Cell::Binary(vec![1; 16]), Cell::Number("0".into())];
    let other = vec![Cell::Binary(vec![2; 16]), Cell::Number("1".into())];
    assert_eq!(
        enum_seed_keys(&[row.clone(), other.clone()]).unwrap(),
        enum_seed_keys(&[other, row.clone()]).unwrap()
    );
    assert!(enum_seed_keys(&[row.clone(), row]).is_err());
    for invalid in [
        vec![Cell::Binary(vec![0; 16]), Cell::Number("0".into())],
        vec![Cell::Binary(vec![1; 15]), Cell::Number("0".into())],
        vec![Cell::Binary(vec![1; 16]), Cell::Number("00".into())],
        vec![Cell::Binary(vec![1; 16]), Cell::Number("-1".into())],
        vec![Cell::Binary(vec![1; 16]), Cell::Bool(false)],
    ] {
        assert!(enum_seed_keys(&[invalid]).is_err());
    }
}

#[test]
fn populated_ordinary_enum_repair_preserves_stage_and_recreates_exact_donor_rows() {
    let root = TestScratch::adopt(
        std::env::temp_dir().join(format!("ibcmd-file-enum-repair-{}", Uuid::new_v4())),
    );
    fs::create_dir(root.as_ref()).unwrap();
    for (profile, modern) in [
        (BootstrapProfile::Platform83, false),
        (BootstrapProfile::Platform85, true),
    ] {
        let dir = root.join(if modern { "85" } else { "27" });
        fs::create_dir(&dir).unwrap();
        let base = dir.join("base.1CD");
        let donor = dir.join("donor.1CD");
        let mut seed = flate2::read::GzDecoder::new(
            &include_bytes!("../../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
        );
        std::io::copy(&mut seed, &mut fs::File::create(&base).unwrap()).unwrap();
        let clock = Timestamp::new(2026, 12, 7, 12, 0, 0).unwrap();
        let stage = enum_stage_profile(modern)
            .staged
            .into_iter()
            .map(|r| ConfigRow {
                file_name: r.name,
                part_no: r.part,
                creation: clock,
                modified: clock,
                attributes: r.attributes,
                data_size: r.data_size,
                binary: r.bytes,
            })
            .collect::<Vec<_>>();
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stage,
            }])
            .unwrap();
        let mut session = open_for_write(&base).unwrap();
        let preimage = file::read_physical(&mut session).unwrap().configuration;
        let old_schema = DbSchema::parse_strict(&preimage.published_schema).unwrap();
        let old_schema_rows = session.rows("DBSCHEMA").unwrap();
        let mut files = session.config_rows("FILES").unwrap();
        let params = session.config_rows("PARAMS").unwrap();
        let stage = session.config_rows("CONFIGSAVE").unwrap();
        drop(session);

        fs::copy(&base, &donor).unwrap();
        super::super::apply(&donor, Some(profile)).unwrap();
        let mut donor_session = open_for_write(&donor).unwrap();
        let donor_snapshot = file::read_physical(&mut donor_session)
            .unwrap()
            .configuration;
        let final_schema = DbSchema::parse_strict(&donor_snapshot.published_schema).unwrap();
        let pending = DbSchema::from_tables(
            (0..final_schema.len())
                .filter(|&i| {
                    old_schema
                        .position(final_schema.view(i).unwrap().name())
                        .is_none()
                })
                .map(|i| final_schema.tables()[i].clone())
                .collect(),
        );
        let mut definitions = Vec::<(TableDefinition, Vec<Row>)>::new();
        for position in 0..pending.len() {
            for physical in physical_tables(&pending.view(position).unwrap()).unwrap() {
                let actual = donor_session
                    .tables()
                    .find(|table| table.name.eq_ignore_ascii_case(&physical.name))
                    .unwrap_or_else(|| panic!("missing donor relation {}", physical.name));
                let name = actual.name.clone();
                let definition = TableDefinition {
                    name: format!("{}{}", name.to_uppercase(), storage::NEW_GENERATION_SUFFIX),
                    fields: actual.fields.clone(),
                    indexes: actual.indexes.clone(),
                };
                definitions.push((definition, donor_session.rows(&name).unwrap()));
            }
        }
        assert_eq!(definitions.len(), 2);
        let (seed_definition, seed_rows) = definitions
            .iter()
            .find(|(_, rows)| !rows.is_empty())
            .unwrap();
        // The descriptor values are deliberately not UUID-sort order; bind
        // the actual donor rows to the independently measured storage order.
        let expected = [3, 1, 2]
            .into_iter()
            .enumerate()
            .map(|(ordinal, tail)| {
                vec![
                    Cell::Binary(vec![0, 0, 0, 0, 0, 0, 0xc0, tail, 0, 0, 0, 0, 0, 0, 0, 0]),
                    Cell::Number(ordinal.to_string()),
                ]
            })
            .collect::<Vec<_>>();
        assert_eq!(seed_rows.len(), expected.len());
        assert!(seed_rows.iter().all(|row| expected.contains(row)));
        let mut mobile = donor_session
            .config_rows("FILES")
            .unwrap()
            .into_iter()
            .find(|row| row.file_name == MOBILE_VERSIONS)
            .unwrap();
        mobile.file_name.push_str(PROSPECTIVE_SERVICE_SUFFIX);
        files.push(mobile);
        drop(donor_session);

        let clones = stage
            .iter()
            .cloned()
            .map(|mut row| {
                row.file_name.push_str(".new");
                row
            })
            .collect::<Vec<_>>();
        let mut session = open_for_write(&base).unwrap();
        let table = session.table("SCHEMASTORAGE").unwrap();
        let status = table
            .fields
            .iter()
            .position(|field| field.name == "STATUS")
            .unwrap();
        let created = table
            .fields
            .iter()
            .position(|field| field.name == "NEWGENCREATED")
            .unwrap();
        let idle = session.rows("SCHEMASTORAGE").unwrap();
        let mut schema_rows = idle.clone();
        schema_rows[0][status] = Cell::Number(storage::STATUS_CREATED.to_string());
        schema_rows[0][created] = Cell::Binary(pending.to_text());
        let mut mutations = vec![
            Mutation::Config {
                table: "CONFIG",
                rows: &clones,
            },
            Mutation::Config {
                table: "FILES",
                rows: &files,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &schema_rows,
            },
        ];
        mutations.extend(
            definitions
                .iter()
                .map(|(definition, rows)| Mutation::Define { definition, rows }),
        );
        session.mutate(&mutations).unwrap();

        // Each altered populated generation must refuse without changing
        // either the database or its prior backup. The physical unique key
        // rejects duplicate reference IDs itself; missing and extra rows
        // remain meaningful independent controls here.
        let mut wrong_value = seed_rows.clone();
        let Cell::Binary(value) = &mut wrong_value[0][0] else {
            unreachable!()
        };
        value[0] ^= 1;
        let mut wrong_order = seed_rows.clone();
        wrong_order[0][1] = Cell::Number("99".into());
        let mut missing = seed_rows.clone();
        missing.pop();
        let mut extra = seed_rows.clone();
        extra.push(vec![Cell::Binary(vec![0x42; 16]), Cell::Number("3".into())]);
        for invalid in [wrong_value, wrong_order, missing, extra] {
            mutate_rows(&base, &seed_definition.name, &invalid);
            let before = fs::read(&base).unwrap();
            let backup = fs::read(backup_file(&base)).unwrap();
            assert!(repair(&base, Some(profile)).is_err());
            assert_eq!(fs::read(&base).unwrap(), before);
            assert_eq!(fs::read(backup_file(&base)).unwrap(), backup);
        }
        let empty_definition = &definitions
            .iter()
            .find(|(_, rows)| rows.is_empty())
            .unwrap()
            .0;
        mutate_rows(&base, &empty_definition.name, &[expected[0].clone()]);
        let before = fs::read(&base).unwrap();
        let backup = fs::read(backup_file(&base)).unwrap();
        assert!(repair(&base, Some(profile)).is_err());
        assert_eq!(fs::read(&base).unwrap(), before);
        assert_eq!(fs::read(backup_file(&base)).unwrap(), backup);
        mutate_rows(&base, &empty_definition.name, &[]);
        let mut reordered = seed_rows.clone();
        reordered.reverse();
        mutate_rows(&base, &seed_definition.name, &reordered);
        let mut held = open_for_write(&base).unwrap();
        assert!(seed_definition.indexes.len() > 1);
        assert_eq!(
            held.verify_table_indexes(&seed_definition.name).unwrap(),
            seed_rows
                .len()
                .checked_mul(seed_definition.indexes.len())
                .unwrap()
        );
        drop(held);
        let before_repair = fs::read(&base).unwrap();
        let result = repair(&base, Some(profile)).unwrap();
        assert!(!result.nothing_to_repair);
        assert_eq!(result.rolled_back_tables, definitions.len());
        assert_eq!(fs::read(backup_file(&base)).unwrap(), before_repair);

        let mut session = open_for_write(&base).unwrap();
        assert_eq!(session.rows("SCHEMASTORAGE").unwrap(), idle);
        assert_eq!(session.rows("DBSCHEMA").unwrap(), old_schema_rows);
        assert_eq!(session.config_rows("CONFIG").unwrap(), clones);
        assert_eq!(session.config_rows("CONFIGSAVE").unwrap(), stage);
        assert_eq!(session.config_rows("FILES").unwrap(), files);
        assert_eq!(session.config_rows("PARAMS").unwrap(), params);
        for (definition, _) in &definitions {
            assert!(session.table(&definition.name).is_none());
        }
        drop(session);
        let repaired = fs::read(&base).unwrap();
        assert!(repair(&base, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&base).unwrap(), repaired);
        assert_eq!(fs::read(backup_file(&base)).unwrap(), before_repair);

        super::super::apply(&base, Some(profile)).unwrap();
        let mut session = open_for_write(&base).unwrap();
        let published = file::read_physical(&mut session).unwrap().configuration;
        assert!(published.staged.is_empty());
        assert_eq!(published.published_schema, donor_snapshot.published_schema);
        for (definition, expected_rows) in &definitions {
            let name = definition
                .name
                .strip_suffix(storage::NEW_GENERATION_SUFFIX)
                .unwrap();
            let actual_name = session
                .tables()
                .find(|table| table.name.eq_ignore_ascii_case(name))
                .unwrap()
                .name
                .clone();
            let actual = session.rows(&actual_name).unwrap();
            assert_eq!(actual.len(), expected_rows.len());
            assert!(actual.iter().all(|row| expected_rows.contains(row)));
            assert_eq!(
                session.verify_table_indexes(&actual_name).unwrap(),
                actual.len().checked_mul(definition.indexes.len()).unwrap()
            );
        }
        drop(session);
        let settled = fs::read(&base).unwrap();
        let backup = fs::read(backup_file(&base)).unwrap();
        assert!(
            super::super::apply(&base, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        assert!(repair(&base, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&base).unwrap(), settled);
        assert_eq!(fs::read(backup_file(&base)).unwrap(), backup);
    }
}

fn empty_eds_stage(profile: BootstrapProfile, clock: Timestamp) -> Vec<ConfigRow> {
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_restructure_engine::restructure::names::deflate;
    use std::{path::PathBuf, sync::Arc};

    let (coordinate, dialect) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2342", "2.20"),
        BootstrapProfile::Platform85 => ("8.5.1.1150", "2.21"),
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{coordinate}/externaldatasources/native"
    ));
    let files = [
        "Configuration.xml",
        "Languages/Русский.xml",
        "ExternalDataSources/CovTemplate.xml",
    ]
    .map(|relative| {
        let path = source.join(relative);
        let bytes = Arc::new(fs::read(&path).unwrap());
        (path, bytes)
    });
    let facts = root::configuration_facts(&files[0].1).unwrap();
    let context = DescriptorContext::with_files(&source, dialect, &files).unwrap();
    let stored = |file_name: String, text: &[u8]| {
        let binary = deflate(text).unwrap();
        ConfigRow {
            file_name,
            part_no: 0,
            creation: clock,
            modified: clock,
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        }
    };
    let mut rows = vec![
        stored("root".into(), &root::root_row(&facts)),
        stored("version".into(), &root::version_row(&facts).unwrap()),
    ];
    for entry in context.index.objects.values() {
        let (_, bytes) = files.iter().find(|(path, _)| *path == entry.path).unwrap();
        let descriptor = compile_descriptor(&entry.kind, &entry.path, bytes, &context).unwrap();
        rows.push(stored(entry.uuid.clone(), &descriptor));
    }
    let names = rows
        .iter()
        .map(|row| row.file_name.clone())
        .collect::<Vec<_>>();
    rows.push(stored(
        "versions".into(),
        &root::versions_row(&names, || Uuid::new_v4().to_string()),
    ));
    rows
}

#[test]
fn first_file_empty_eds_repair_keeps_prospective_registry_then_resumes() {
    use ibcmd_restructure::schema::external_data_source_layout as eds;

    let scratch = TestScratch::adopt(
        std::env::temp_dir().join(format!("ibcmd-file-empty-eds-repair-{}", Uuid::new_v4())),
    );
    fs::create_dir(scratch.as_ref()).unwrap();
    for (profile, directory) in [
        (BootstrapProfile::Platform83, "27"),
        (BootstrapProfile::Platform85, "85"),
    ] {
        let dir = scratch.join(directory);
        fs::create_dir(&dir).unwrap();
        let file = dir.join("prepared.1CD");
        let donor = dir.join("donor.1CD");
        let mut seed = flate2::read::GzDecoder::new(
            &include_bytes!("../../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
        );
        std::io::copy(&mut seed, &mut fs::File::create(&file).unwrap()).unwrap();
        let stage = empty_eds_stage(profile, Timestamp::new(2026, 12, 8, 12, 0, 0).unwrap());
        open_for_write(&file)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stage,
            }])
            .unwrap();
        let mut session = open_for_write(&file).unwrap();
        let prepared = file::read_physical(&mut session).unwrap().configuration;
        let generation = prepared.validate().unwrap().staged.unwrap().generation;
        let stage = session.config_rows("CONFIGSAVE").unwrap();
        let mut pending_files = session.config_rows("FILES").unwrap();
        let old_params = session.config_rows("PARAMS").unwrap();
        let old_schema = session.rows("DBSCHEMA").unwrap();
        let idle = session.rows("SCHEMASTORAGE").unwrap();
        drop(session);

        fs::copy(&file, &donor).unwrap();
        super::super::apply(&donor, Some(profile)).unwrap();
        let mut donor_session = open_for_write(&donor).unwrap();
        let applied = file::read_physical(&mut donor_session)
            .unwrap()
            .configuration;
        let schema = DbSchema::parse_strict(&applied.published_schema).unwrap();
        let eds_table = schema.position(eds::PARAMETERS_TABLE_KIND).unwrap();
        let pending = DbSchema::from_tables(vec![schema.tables()[eds_table].clone()]);
        let relation = physical_tables(&pending.view(0).unwrap())
            .unwrap()
            .pop()
            .unwrap();
        let actual = donor_session
            .tables()
            .find(|table| table.name.eq_ignore_ascii_case(&relation.name))
            .unwrap()
            .clone();
        assert!(donor_session.rows(&actual.name).unwrap().is_empty());
        let definition = TableDefinition {
            name: format!(
                "{}{}",
                actual.name.to_uppercase(),
                storage::NEW_GENERATION_SUFFIX
            ),
            fields: actual.fields,
            indexes: actual.indexes,
        };
        let mut final_registry = Vec::new();
        for mut row in donor_session.config_rows("FILES").unwrap() {
            if row.file_name == MOBILE_VERSIONS {
                row.file_name.push_str(PROSPECTIVE_SERVICE_SUFFIX);
            } else if row.file_name == EDS_FILE_OWNER_VECTOR {
                final_registry.push((row.file_name.clone(), row.binary.clone()));
            } else if row.file_name.starts_with(EDS_FILE_OWNER_PREFIX) {
                final_registry.push((row.file_name.clone(), row.binary.clone()));
                let owner = row
                    .file_name
                    .strip_suffix(&format!("_{}", Uuid::nil()))
                    .unwrap();
                row.file_name = format!("{owner}_{generation}{PROSPECTIVE_SERVICE_SUFFIX}");
            } else {
                continue;
            }
            pending_files.push(row);
        }
        assert_eq!(final_registry.len(), 2);
        drop(donor_session);

        let clones = stage
            .iter()
            .cloned()
            .map(|mut row| {
                row.file_name.push_str(
                    ibcmd_restructure::service_cache::configuration_rows::STAGE_NEW_SUFFIX,
                );
                row
            })
            .collect::<Vec<_>>();
        let session = open_for_write(&file).unwrap();
        let table = session.table("SCHEMASTORAGE").unwrap();
        let field = |name| {
            table
                .fields
                .iter()
                .position(|field| field.name == name)
                .unwrap()
        };
        let mut interrupted = idle.clone();
        interrupted[0][field("STATUS")] = Cell::Number(storage::STATUS_CREATED.to_string());
        interrupted[0][field("NEWGENCREATED")] = Cell::Binary(pending.to_text());
        session
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &clones,
                },
                Mutation::Config {
                    table: "FILES",
                    rows: &pending_files,
                },
                Mutation::Rows {
                    table: "SCHEMASTORAGE",
                    rows: &interrupted,
                },
                Mutation::Define {
                    definition: &definition,
                    rows: &[],
                },
            ])
            .unwrap();
        let owner_index = pending_files
            .iter()
            .position(|row| row.file_name.starts_with(EDS_FILE_OWNER_PREFIX))
            .unwrap();
        let vector_index = pending_files
            .iter()
            .position(|row| row.file_name == EDS_FILE_OWNER_VECTOR)
            .unwrap();
        let mut wrong_payload = pending_files.clone();
        wrong_payload[owner_index].binary.push(0);
        wrong_payload[owner_index].data_size += 1;
        let mut wrong_vector = pending_files.clone();
        *wrong_vector[vector_index].binary.last_mut().unwrap() ^= 1;
        let mut wrong_generation = pending_files.clone();
        let (owner, _) = wrong_generation[owner_index]
            .file_name
            .rsplit_once('_')
            .unwrap();
        wrong_generation[owner_index].file_name =
            format!("{owner}_{}{PROSPECTIVE_SERVICE_SUFFIX}", Uuid::new_v4());
        let mut foreign_owner = pending_files.clone();
        foreign_owner[owner_index].file_name = format!(
            "{EDS_FILE_OWNER_PREFIX}{}_{generation}{PROSPECTIVE_SERVICE_SUFFIX}",
            Uuid::new_v4()
        );
        let mut extra_owner = pending_files.clone();
        extra_owner.push(foreign_owner[owner_index].clone());
        let mut missing_vector = pending_files.clone();
        missing_vector.remove(vector_index);
        let mut wrong_clock = pending_files.clone();
        wrong_clock[owner_index].creation = Timestamp::new(2000, 1, 1, 0, 0, 0).unwrap();
        let mut alias = pending_files.clone();
        alias[vector_index].file_name = EDS_FILE_OWNER_VECTOR.to_ascii_lowercase();
        let require_refusal = |reason: &str| {
            let before = fs::read(&file).unwrap();
            let backup = fs::read(backup_file(&file)).unwrap();
            let error = repair(&file, Some(profile)).unwrap_err();
            assert!(
                error.to_string().contains(reason),
                "wrong refusal for {profile:?}: {error:#}"
            );
            assert_eq!(fs::read(&file).unwrap(), before);
            assert_eq!(fs::read(backup_file(&file)).unwrap(), backup);
        };
        for (rows, reason) in [
            (&wrong_payload, "registry bytes differ"),
            (&wrong_vector, "registry bytes differ"),
            (&wrong_generation, "staged generation differs"),
            (&foreign_owner, "planned owner census"),
            (&extra_owner, "planned owner census"),
            (&missing_vector, "planned owner census"),
            (&wrong_clock, "external-source Files header"),
            (&alias, "unrepresented pending Files service name"),
        ] {
            open_for_write(&file)
                .unwrap()
                .mutate(&[Mutation::Config {
                    table: "FILES",
                    rows,
                }])
                .unwrap();
            require_refusal(reason);
        }
        open_for_write(&file)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "FILES",
                rows: &pending_files,
            }])
            .unwrap();
        mutate_rows(
            &file,
            &definition.name,
            &[vec![
                Cell::Binary(vec![1; 16]),
                Cell::Binary(vec![2; 16]),
                Cell::Null,
            ]],
        );
        require_refusal("not the proved empty initial definition");
        mutate_rows(&file, &definition.name, &[]);
        let before = fs::read(&file).unwrap();
        let repaired = repair(&file, Some(profile)).unwrap();
        assert_eq!(repaired.rolled_back_tables, 1);
        assert_eq!(fs::read(backup_file(&file)).unwrap(), before);
        let mut session = open_for_write(&file).unwrap();
        assert_eq!(session.rows("SCHEMASTORAGE").unwrap(), idle);
        assert_eq!(session.rows("DBSCHEMA").unwrap(), old_schema);
        assert_eq!(session.config_rows("CONFIG").unwrap(), clones);
        assert_eq!(session.config_rows("CONFIGSAVE").unwrap(), stage);
        assert_eq!(session.config_rows("FILES").unwrap(), pending_files);
        assert_eq!(session.config_rows("PARAMS").unwrap(), old_params);
        assert!(session.table(&definition.name).is_none());
        drop(session);
        let idle_bytes = fs::read(&file).unwrap();
        assert!(repair(&file, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&file).unwrap(), idle_bytes);

        open_for_write(&file)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "FILES",
                rows: &wrong_vector,
            }])
            .unwrap();
        let before = fs::read(&file).unwrap();
        let backup = fs::read(backup_file(&file)).unwrap();
        let error = super::super::apply(&file, Some(profile)).unwrap_err();
        assert!(
            error.to_string().contains("registry bytes differ"),
            "{error:#}"
        );
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read(backup_file(&file)).unwrap(), backup);
        open_for_write(&file)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "FILES",
                rows: &pending_files,
            }])
            .unwrap();

        super::super::apply(&file, Some(profile)).unwrap();
        let mut session = open_for_write(&file).unwrap();
        let current = file::read_physical(&mut session).unwrap().configuration;
        assert_eq!(current.published_schema, applied.published_schema);
        assert!(current.staged.is_empty());
        let actual_registry = session
            .config_rows("FILES")
            .unwrap()
            .into_iter()
            .filter(|row| {
                row.file_name.starts_with(EDS_FILE_OWNER_PREFIX)
                    || row.file_name == EDS_FILE_OWNER_VECTOR
            })
            .map(|row| (row.file_name, row.binary))
            .collect::<Vec<_>>();
        assert_eq!(actual_registry, final_registry);
        let name = session
            .tables()
            .find(|table| table.name.eq_ignore_ascii_case(&relation.name))
            .unwrap()
            .name
            .clone();
        assert!(session.rows(&name).unwrap().is_empty());
        assert_eq!(session.verify_table_indexes(&name).unwrap(), 0);
        drop(session);
        let settled = fs::read(&file).unwrap();
        assert!(
            super::super::apply(&file, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        assert!(repair(&file, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&file).unwrap(), settled);
    }
}

#[test]
fn populated_predefined_scheduled_job_repair_preserves_stage_and_refuses_text_or_binary_drift() {
    use crate::mssql_config_apply::first_route_tests::scheduled_job_stage_profile;

    let root = TestScratch::adopt(
        std::env::temp_dir().join(format!("ibcmd-file-job-repair-{}", Uuid::new_v4())),
    );
    fs::create_dir(root.as_ref()).unwrap();
    for (profile, modern) in [
        (BootstrapProfile::Platform83, false),
        (BootstrapProfile::Platform85, true),
    ] {
        let dir = root.join(if modern { "85" } else { "27" });
        fs::create_dir(&dir).unwrap();
        let base = dir.join("base.1CD");
        let donor = dir.join("donor.1CD");
        let mut seed = flate2::read::GzDecoder::new(
            &include_bytes!("../../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
        );
        std::io::copy(&mut seed, &mut fs::File::create(&base).unwrap()).unwrap();
        let clock = Timestamp::new(2026, 12, 11, 10, 0, 0).unwrap();
        let job_stage = |predefined| {
            scheduled_job_stage_profile(modern, predefined)
                .staged
                .into_iter()
                .map(|r| ConfigRow {
                    file_name: r.name,
                    part_no: r.part,
                    creation: clock,
                    modified: clock,
                    attributes: r.attributes,
                    data_size: r.data_size,
                    binary: r.bytes,
                })
                .collect::<Vec<_>>()
        };
        let stage = job_stage(true);
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stage,
            }])
            .unwrap();
        let mut session = open_for_write(&base).unwrap();
        let preimage = file::read_physical(&mut session).unwrap().configuration;
        let old_schema = DbSchema::parse_strict(&preimage.published_schema).unwrap();
        let old_schema_rows = session.rows("DBSCHEMA").unwrap();
        let mut files = session.config_rows("FILES").unwrap();
        let params = session.config_rows("PARAMS").unwrap();
        let stage = session.config_rows("CONFIGSAVE").unwrap();
        drop(session);

        fs::copy(&base, &donor).unwrap();
        super::super::apply(&donor, Some(profile)).unwrap();
        let mut donor_session = open_for_write(&donor).unwrap();
        let donor_snapshot = file::read_physical(&mut donor_session)
            .unwrap()
            .configuration;
        let final_schema = DbSchema::parse_strict(&donor_snapshot.published_schema).unwrap();
        let pending = DbSchema::from_tables(
            (0..final_schema.len())
                .filter(|&i| {
                    old_schema
                        .position(final_schema.view(i).unwrap().name())
                        .is_none()
                })
                .map(|i| final_schema.tables()[i].clone())
                .collect(),
        );
        assert_eq!(pending.len(), 1);
        let physical = physical_tables(&pending.view(0).unwrap()).unwrap();
        let [physical] = physical.as_slice() else {
            panic!("expected single scheduled-job physical table");
        };
        let actual = donor_session
            .tables()
            .find(|table| table.name.eq_ignore_ascii_case(&physical.name))
            .unwrap();
        let live_table_name = actual.name.clone();
        let definition = TableDefinition {
            name: format!(
                "{}{}",
                live_table_name.to_uppercase(),
                storage::NEW_GENERATION_SUFFIX
            ),
            fields: actual.fields.clone(),
            indexes: actual.indexes.clone(),
        };
        let seed_rows = donor_session.rows(&live_table_name).unwrap();
        assert_eq!(seed_rows.len(), 1);
        assert_eq!(seed_rows[0].len(), 16);
        let mut mobile = donor_session
            .config_rows("FILES")
            .unwrap()
            .into_iter()
            .find(|row| row.file_name == MOBILE_VERSIONS)
            .unwrap();
        mobile.file_name.push_str(PROSPECTIVE_SERVICE_SUFFIX);
        files.push(mobile);
        drop(donor_session);

        let copies = |rows: &[ConfigRow]| {
            rows.iter()
                .cloned()
                .map(|mut row| {
                    row.file_name.push_str(".new");
                    row
                })
                .collect::<Vec<_>>()
        };
        let clones = copies(&stage);
        let mut session = open_for_write(&base).unwrap();
        let table = session.table("SCHEMASTORAGE").unwrap();
        let status = table
            .fields
            .iter()
            .position(|f| f.name == "STATUS")
            .unwrap();
        let created = table
            .fields
            .iter()
            .position(|f| f.name == "NEWGENCREATED")
            .unwrap();
        let mut schema_rows = session.rows("SCHEMASTORAGE").unwrap();
        schema_rows[0][status] = Cell::Number(storage::STATUS_CREATED.to_string());
        schema_rows[0][created] = Cell::Binary(pending.to_text());
        session
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &clones,
                },
                Mutation::Config {
                    table: "FILES",
                    rows: &files,
                },
                Mutation::Define {
                    definition: &definition,
                    rows: &seed_rows,
                },
                Mutation::Rows {
                    table: "SCHEMASTORAGE",
                    rows: &schema_rows,
                },
            ])
            .unwrap();

        let assert_refused = |path: &Path, label: &str, diagnostic: &str| {
            let before = fs::read(path).unwrap();
            let prior_backup = fs::read(backup_file(path)).unwrap();
            let err = repair(path, Some(profile)).unwrap_err();
            assert!(format!("{err:#}").contains(diagnostic), "{label}: {err:#}");
            assert_eq!(fs::read(path).unwrap(), before, "{label} mutated image");
            assert_eq!(
                fs::read(backup_file(path)).unwrap(),
                prior_backup,
                "{label} modified backup"
            );
        };

        // Each edit keeps the donor's physical type and changes exactly one cell.
        let drifted = dir.join("drifted.1CD");
        fs::copy(&base, &drifted).unwrap();
        let mismatch = "ScheduledJob generated records differ";
        for (index, field) in definition.fields.iter().enumerate() {
            let mut row = seed_rows[0].clone();
            match &mut row[index] {
                Cell::Binary(bytes) => *bytes.last_mut().unwrap() ^= 1,
                Cell::String(text) => text.push('X'),
                Cell::Bool(flag) => *flag = !*flag,
                Cell::Number(value) => *value = (value.parse::<u32>().unwrap() + 1).to_string(),
                Cell::DateTime(value) => *value = clock,
                other => panic!("unexpected scheduled-job cell {}: {other:?}", field.name),
            }
            assert_ne!(row, seed_rows[0], "unchanged field {}", field.name);
            mutate_rows(&drifted, &definition.name, &[row]);
            assert_refused(&drifted, &field.name, mismatch);
        }
        let mut second = seed_rows[0].clone();
        let Cell::Binary(id) = &mut second[0] else {
            panic!("expected a binary scheduled-job ID");
        };
        id[15] ^= 1;
        mutate_rows(&drifted, &definition.name, &[seed_rows[0].clone(), second]);
        assert_refused(&drifted, "extra row", mismatch);

        // The same physical table for an ordinary job must have no initial row.
        let ordinary = dir.join("ordinary.1CD");
        fs::copy(&base, &ordinary).unwrap();
        let ordinary_stage = job_stage(false);
        open_for_write(&ordinary)
            .unwrap()
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &copies(&ordinary_stage),
                },
                Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &ordinary_stage,
                },
            ])
            .unwrap();
        assert_refused(
            &ordinary,
            "ordinary job with a predefined row",
            "contains unrepresented initial/application rows",
        );
        mutate_rows(&ordinary, &definition.name, &[]);
        assert_eq!(
            repair(&ordinary, Some(profile)).unwrap().rolled_back_tables,
            1
        );
        super::super::apply(&ordinary, Some(profile)).unwrap();
        assert!(
            open_for_write(&ordinary)
                .unwrap()
                .rows(&live_table_name)
                .unwrap()
                .is_empty()
        );

        let before_repair = fs::read(&base).unwrap();
        let report = repair(&base, Some(profile)).unwrap();
        assert!(!report.nothing_to_repair);
        assert_eq!(report.rolled_back_tables, 1);
        let backup = report.backup.unwrap();
        assert_eq!(fs::read(&backup).unwrap(), before_repair);
        let mut session = open_for_write(&base).unwrap();
        assert!(session.table(&definition.name).is_none());
        assert_eq!(session.rows("DBSCHEMA").unwrap(), old_schema_rows);
        assert_eq!(session.config_rows("CONFIG").unwrap(), clones);
        assert_eq!(session.config_rows("CONFIGSAVE").unwrap(), stage);
        assert_eq!(session.config_rows("FILES").unwrap(), files);
        assert_eq!(session.config_rows("PARAMS").unwrap(), params);
        drop(session);

        let after_repair = fs::read(&base).unwrap();
        assert!(repair(&base, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&base).unwrap(), after_repair);
        assert_eq!(fs::read(&backup).unwrap(), before_repair);

        super::super::apply(&base, Some(profile)).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), after_repair);
        let mut resumed = open_for_write(&base).unwrap();
        let resumed_snapshot = file::read_physical(&mut resumed).unwrap().configuration;
        assert!(resumed_snapshot.staged.is_empty());
        assert_eq!(
            resumed_snapshot.published_schema,
            donor_snapshot.published_schema
        );
        assert_eq!(resumed.rows(&live_table_name).unwrap(), seed_rows);
        assert_eq!(resumed.verify_table_indexes(&live_table_name).unwrap(), 1);
        drop(resumed);

        let settled = fs::read(&base).unwrap();
        assert!(
            super::super::apply(&base, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        assert!(repair(&base, Some(profile)).unwrap().nothing_to_repair);
        assert_eq!(fs::read(&base).unwrap(), settled);
        assert_eq!(fs::read(&backup).unwrap(), after_repair);
    }
}
