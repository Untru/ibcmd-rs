use super::{db_path, ok, run_without_platform, scratch};
use ibcmd_config_apply::mssql_config_apply::versions::mobile_versions_prepend;
use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, StoredRow};
use ibcmd_filedb::{FileDb, Row, TableDefinition};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_native_database_versions_plain},
    service_cache::{
        EDS_FILE_OWNER_PREFIX, EDS_FILE_OWNER_VECTOR, MOBILE_VERSIONS, SI_SUFFIX, SI_VERSIONS, rows,
    },
};
use ibcmd_restructure_engine::{restructure::bootstrap::decode_eds_owner_vector, si};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    path::Path,
};
use uuid::Uuid;

const TABLE: &str = "2f441b89-e78b-5f9b-9082-d752312c92bb";
const OWNER: &str = "aec490cd-e283-58f4-817b-202c949beef1";
const FIELD_PATH: &str = "ExternalDataSources/CovNestedEDS_Full/Tables/CovTable.xml";
const OWNER_PATH: &str = "ExternalDataSources/CovNestedEDS_Full.xml";

fn snapshot(db: &Path) -> ConfigurationSnapshot {
    let mut session = ibcmd_filedb::open_for_write(db).unwrap();
    ibcmd_config_apply::snapshot::file::read_for_selected_stage(&mut session)
        .unwrap()
        .configuration
}

fn retained_storage(db: &Path) -> BTreeMap<String, (TableDefinition, Vec<Row>, usize)> {
    let mut reader = FileDb::open(db).unwrap();
    let definitions: Vec<_> = reader
        .tables()
        .filter(|table| {
            !matches!(
                table.name.to_ascii_lowercase().as_str(),
                "config" | "configsave" | "params" | "files"
            )
        })
        .map(|table| TableDefinition {
            name: table.name.clone(),
            fields: table.fields.clone(),
            indexes: table.indexes.clone(),
        })
        .collect();
    definitions
        .into_iter()
        .map(|definition| {
            let name = definition.name.clone();
            let data = reader.rows(&name).unwrap();
            let indexes = reader.verify_table_indexes(&name).unwrap();
            (name, (definition, data, indexes))
        })
        .collect()
}

fn row(rows: &[StoredRow], name: &str) -> Vec<u8> {
    let mut parts = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .collect::<Vec<_>>();
    parts.sort_by_key(|row| row.part);
    assert!(!parts.is_empty(), "missing {name}");
    parts
        .into_iter()
        .flat_map(|row| row.bytes.iter().copied())
        .collect()
}

fn oracle(path: &Path, hash: &str) -> serde_json::Value {
    let bytes = fs::read(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), hash);
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes)).unwrap()
}

fn oracle_row(snapshot: &serde_json::Value, table: &str, name: &str) -> Vec<u8> {
    let parts = snapshot["services"][table].as_array().unwrap();
    let one = parts
        .iter()
        .filter(|part| part["name"].as_str().unwrap().eq_ignore_ascii_case(name))
        .collect::<Vec<_>>();
    let [part] = one.as_slice() else {
        panic!("oracle expected one part for {name}");
    };
    assert_eq!(part["part"].as_u64(), Some(0));
    let hex = part["hex"].as_str().unwrap();
    assert!(hex.len().is_multiple_of(2));
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
#[ignore = "requires the two independent SHA-bound retained EDS File snapshots under IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES"]
fn file_selected_eds_field_stages_applies_and_repeats_atomically() {
    let root = std::path::PathBuf::from(
        std::env::var_os("IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES").unwrap(),
    );
    let owner = Uuid::parse_str(OWNER).unwrap();
    let owner_row = format!("{EDS_FILE_OWNER_PREFIX}{owner}_{}", Uuid::nil());
    for (build, family, image_hash, initial_hash, stage_hash, applied_hash, inverse_hash) in [
        (
            "8.3.27.2214",
            "8.3.27",
            "ee86a37625af103271df804bc89b12490ccd337b7983dd04916443cedec440ed",
            "ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e",
            "080dd82fdbe5c9260c662aaef9328b70d70165474ea936adb60109b69aa86be8",
            "bfb154d8a9dab5fb11bfd82f14236fefd310ce6fba17434afab86b698d6f9731",
            "a0b02a2731df2094bf5db14f7935f35099db37cf200b92e6e503a4b1a3965e50",
        ),
        (
            "8.5.1.1529",
            "8.5.1",
            "bdb0334462655db4d16c47cc63cdfd94e914ce2b67d8dfb27a8491a61a25c1bd",
            "2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6",
            "19bee63ce28f1443689d0a5a3814e1639df92536c643ff33c86b986d614a2f25",
            "22d22caad85673f00937c768d480b964c6b2381b842b4986f5483c3a943b4f8c",
            "35a4d807f62ad5de0716e70ffc673b8b7d45578549149a65c33ac0a92e1321e8",
        ),
    ] {
        let lab = root.join(build).join("extra-field");
        let before = fs::read(lab.join("own/1Cv8.1CD")).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&before)), image_hash);
        let independent_initial = oracle(&lab.join("native-before.json"), initial_hash);
        let independent_stage = oracle(&lab.join("native-staged.json"), stage_hash);
        let independent_apply = oracle(&lab.join("native-applied.json"), applied_hash);
        let db = scratch("retained-eds-selected");
        let image = db.join("1Cv8.1CD");
        fs::write(&image, &before).unwrap();
        let original = snapshot(&db);
        let physical = retained_storage(&db);
        let backup = ibcmd_filedb::backup_file(&db);
        let source = lab.join("source");
        let import = |base_dir: &Path, profile: &str, paths: &[&str]| {
            let mut base = OsString::from("--base-dir=");
            base.push(base_dir);
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                "import".into(),
                "files".into(),
                db_path(&db),
                format!("--platform={profile}").into(),
                base,
                "--partial".into(),
            ];
            args.extend(paths.iter().map(|path| OsString::from(*path)));
            run_without_platform(&args)
        };
        let apply_to = |target: &Path, profile: &str| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(target),
                format!("--platform={profile}").into(),
            ])
        };
        let apply = |profile: &str| apply_to(&db, profile);
        assert!(!import(&source, family, &[FIELD_PATH]).status.success());
        assert!(
            !import(&source, build, &[FIELD_PATH, OWNER_PATH])
                .status
                .success()
        );
        let bad = db.join("bad-source");
        let path = bad.join(FIELD_PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let authored = fs::read_to_string(source.join(FIELD_PATH)).unwrap();
        let changed = authored.replacen(
            "<AllowNull>true</AllowNull>",
            "<AllowNull>false</AllowNull>",
            1,
        );
        assert_ne!(authored, changed);
        fs::write(path, changed).unwrap();
        assert!(!import(&bad, build, &[FIELD_PATH]).status.success());
        assert_eq!(fs::read(&image).unwrap(), before);
        assert!(!backup.exists());

        ok(&import(&source, build, &[FIELD_PATH]));
        let stage = snapshot(&db);
        assert_eq!(stage.active, original.active);
        assert_eq!(stage.params, original.params);
        assert_eq!(stage.files, original.files);
        assert_eq!(
            stage
                .staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([TABLE, "root", "version", "versions"])
        );
        assert_eq!(
            inflate_complete_row(&row(&stage.staged, TABLE)).unwrap(),
            inflate_complete_row(&oracle_row(&independent_stage, "CONFIGSAVE", TABLE)).unwrap()
        );
        assert_eq!(fs::read(&backup).unwrap(), before);
        let staged_file = fs::read(&image).unwrap();
        assert!(!apply(family).status.success());
        assert_eq!(fs::read(&image).unwrap(), staged_file);
        assert_eq!(fs::read(&backup).unwrap(), before);

        ok(&apply(build));
        let applied = snapshot(&db);
        assert!(applied.staged.is_empty());
        assert_eq!(applied.published_schema, original.published_schema);
        assert_eq!(applied.schema_storage, original.schema_storage);
        assert_eq!(row(&applied.active, TABLE), row(&stage.staged, TABLE));
        for prior in original
            .active
            .iter()
            .filter(|prior| ![TABLE, "root", "version", "versions"].contains(&prior.name.as_str()))
        {
            assert!(applied.active.contains(prior));
        }
        for prior in original.params.iter().filter(|prior| {
            !prior.name.ends_with(SI_SUFFIX) && !prior.name.eq_ignore_ascii_case(SI_VERSIONS)
        }) {
            assert!(applied.params.contains(prior));
        }
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_eq!(
                inflate_complete_row(&row(&applied.params, name)).unwrap(),
                inflate_complete_row(&oracle_row(&independent_apply, "PARAMS", name)).unwrap()
            );
        }
        assert_eq!(
            inflate_complete_row(&row(&applied.files, &owner_row)).unwrap(),
            inflate_complete_row(&oracle_row(&independent_apply, "FILES", &owner_row)).unwrap()
        );
        for unchanged in original
            .files
            .iter()
            .filter(|row| row.name.starts_with(EDS_FILE_OWNER_PREFIX) && row.name != owner_row)
        {
            assert!(applied.files.contains(unchanged));
        }
        let (owners, generation) =
            decode_eds_owner_vector(&row(&applied.files, EDS_FILE_OWNER_VECTOR)).unwrap();
        assert_eq!(owners, BTreeSet::from([owner]));
        let versions = inflate_complete_row(&row(&applied.active, "versions")).unwrap();
        assert_eq!(
            generation.to_string(),
            parse_native_database_versions_plain(&versions)
                .unwrap()
                .generation
        );
        let epoch = row(&applied.params, SI_VERSIONS);
        si::validate_cache_versions(&epoch).unwrap();
        assert_ne!(epoch, row(&original.params, SI_VERSIONS));
        assert_eq!(fs::read(&backup).unwrap(), staged_file);

        let exported = db.join("exported");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&db),
            format!("--platform={build}").into(),
            exported.as_os_str().to_owned(),
        ]));
        assert_eq!(
            fs::read(exported.join(FIELD_PATH)).unwrap(),
            authored.as_bytes()
        );
        let final_file = fs::read(&image).unwrap();
        ok(&import(&source, build, &[FIELD_PATH]));
        ok(&apply(build));
        assert_eq!(fs::read(&image).unwrap(), final_file);
        assert_eq!(fs::read(&backup).unwrap(), staged_file);

        let inverse_source = root.join(build).join("root-comment/source");
        let original_xml = fs::read(inverse_source.join(FIELD_PATH)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&original_xml)), inverse_hash);
        let drift = db.join("drifted-inverse-source").join(FIELD_PATH);
        fs::create_dir_all(drift.parent().unwrap()).unwrap();
        let original_text = std::str::from_utf8(&original_xml).unwrap();
        let changed = original_text.replacen(
            "<AllowNull>true</AllowNull>",
            "<AllowNull>false</AllowNull>",
            1,
        );
        assert_ne!(changed, original_text);
        fs::write(&drift, changed).unwrap();
        assert!(
            !import(&db.join("drifted-inverse-source"), build, &[FIELD_PATH])
                .status
                .success()
        );
        assert!(
            !import(&inverse_source, family, &[FIELD_PATH])
                .status
                .success()
        );
        assert_eq!(fs::read(&image).unwrap(), final_file);
        assert_eq!(fs::read(&backup).unwrap(), staged_file);

        ok(&import(&inverse_source, build, &[FIELD_PATH]));
        let inverse_stage = snapshot(&db);
        assert_eq!(inverse_stage.active, applied.active);
        assert_eq!(inverse_stage.params, applied.params);
        assert_eq!(inverse_stage.files, applied.files);
        assert_eq!(
            inverse_stage
                .staged
                .iter()
                .map(|row| row.name.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([TABLE, "root", "version", "versions"])
        );
        let inverse_file = fs::read(&image).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), final_file);
        let replay = db.join("replay-from-inverse-backup");
        fs::create_dir(&replay).unwrap();
        let replay_image = replay.join("1Cv8.1CD");
        fs::copy(&backup, &replay_image).unwrap();
        assert_eq!(snapshot(&replay), applied);
        assert!(!apply(family).status.success());
        assert_eq!(fs::read(&image).unwrap(), inverse_file);
        assert_eq!(fs::read(&backup).unwrap(), final_file);

        ok(&apply(build));
        let restored = snapshot(&db);
        assert!(restored.staged.is_empty());
        assert_eq!(restored.published_schema, original.published_schema);
        assert_eq!(restored.schema_storage, original.schema_storage);
        assert!(
            retained_storage(&db) == physical,
            "{build} retained table or index drift"
        );
        assert_eq!(
            inflate_complete_row(&row(&restored.active, TABLE)).unwrap(),
            inflate_complete_row(&oracle_row(&independent_initial, "CONFIG", TABLE)).unwrap()
        );
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_eq!(
                inflate_complete_row(&row(&restored.params, name)).unwrap(),
                inflate_complete_row(&oracle_row(&independent_initial, "PARAMS", name)).unwrap()
            );
        }
        for original_row in original.files.iter().filter(|row| {
            ![EDS_FILE_OWNER_VECTOR, MOBILE_VERSIONS]
                .iter()
                .any(|name| row.name.eq_ignore_ascii_case(name))
        }) {
            if original_row.name.eq_ignore_ascii_case(&owner_row) {
                assert_eq!(
                    inflate_complete_row(&row(&restored.files, &owner_row)).unwrap(),
                    inflate_complete_row(&oracle_row(&independent_initial, "FILES", &owner_row))
                        .unwrap()
                );
            } else {
                assert!(
                    restored.files.contains(original_row),
                    "{build} unrelated Files row {} changed",
                    original_row.name,
                );
            }
        }
        if applied
            .files
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(MOBILE_VERSIONS))
        {
            let prior = row(&applied.files, MOBILE_VERSIONS);
            let updated = row(&restored.files, MOBILE_VERSIONS);
            let newest = std::str::from_utf8(&updated)
                .unwrap()
                .trim_end_matches('}')
                .split(',')
                .nth(1)
                .unwrap();
            let newest = Uuid::parse_str(newest).unwrap();
            assert!(!newest.is_nil());
            assert!(
                !std::str::from_utf8(&prior)
                    .unwrap()
                    .contains(&newest.to_string())
            );
            assert_eq!(mobile_versions_prepend(&prior, newest).unwrap(), updated);
        }
        let (owners, generation) =
            decode_eds_owner_vector(&row(&restored.files, EDS_FILE_OWNER_VECTOR)).unwrap();
        assert_eq!(owners, BTreeSet::from([owner]));
        let versions = inflate_complete_row(&row(&restored.active, "versions")).unwrap();
        assert_eq!(
            generation.to_string(),
            parse_native_database_versions_plain(&versions)
                .unwrap()
                .generation
        );
        let epoch = row(&restored.params, SI_VERSIONS);
        si::validate_cache_versions(&epoch).unwrap();
        assert_ne!(epoch, row(&applied.params, SI_VERSIONS));
        for original_row in original.params.iter().filter(|row| {
            !row.name.ends_with(SI_SUFFIX) && !row.name.eq_ignore_ascii_case(SI_VERSIONS)
        }) {
            assert!(restored.params.contains(original_row));
        }
        for original_row in original
            .active
            .iter()
            .filter(|row| ![TABLE, "root", "version", "versions"].contains(&row.name.as_str()))
        {
            assert!(restored.active.contains(original_row));
        }
        assert_eq!(fs::read(&backup).unwrap(), inverse_file);
        fs::copy(&backup, &replay_image).unwrap();
        assert_eq!(snapshot(&replay), inverse_stage);
        ok(&apply_to(&replay, build));
        let replayed = snapshot(&replay);
        assert_eq!(row(&replayed.active, TABLE), row(&restored.active, TABLE));
        assert!(replayed.staged.is_empty());
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_eq!(row(&replayed.params, name), row(&restored.params, name));
        }
        assert_eq!(
            row(&replayed.files, &owner_row),
            row(&restored.files, &owner_row)
        );
        assert!(retained_storage(&replay) == physical);
        let inverse_export = db.join("inverse-exported");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&db),
            format!("--platform={build}").into(),
            inverse_export.as_os_str().to_owned(),
        ]));
        assert_eq!(
            fs::read(inverse_export.join(FIELD_PATH)).unwrap(),
            original_xml
        );
        let settled = fs::read(&image).unwrap();
        ok(&import(&inverse_source, build, &[FIELD_PATH]));
        ok(&apply(build));
        assert_eq!(fs::read(&image).unwrap(), settled);
        assert_eq!(fs::read(&backup).unwrap(), inverse_file);
        assert_eq!(fs::read(lab.join("own/1Cv8.1CD")).unwrap(), before);
        println!(
            "{build}: closed append and inverse, exact caches and physical storage, backups, replay, export and refusal"
        );
    }
}
