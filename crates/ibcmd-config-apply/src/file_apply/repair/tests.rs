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
