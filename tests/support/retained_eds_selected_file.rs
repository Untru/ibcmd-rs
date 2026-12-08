use super::{db_path, ok, run_without_platform, scratch};
use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, StoredRow};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_native_database_versions_plain},
    service_cache::{EDS_FILE_OWNER_PREFIX, EDS_FILE_OWNER_VECTOR, SI_SUFFIX, SI_VERSIONS, rows},
};
use ibcmd_restructure_engine::{restructure::bootstrap::decode_eds_owner_vector, si};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, ffi::OsString, fs, path::Path};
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
    for (build, family, image_hash, stage_hash, applied_hash) in [
        (
            "8.3.27.2214",
            "8.3.27",
            "ee86a37625af103271df804bc89b12490ccd337b7983dd04916443cedec440ed",
            "080dd82fdbe5c9260c662aaef9328b70d70165474ea936adb60109b69aa86be8",
            "bfb154d8a9dab5fb11bfd82f14236fefd310ce6fba17434afab86b698d6f9731",
        ),
        (
            "8.5.1.1529",
            "8.5.1",
            "bdb0334462655db4d16c47cc63cdfd94e914ce2b67d8dfb27a8491a61a25c1bd",
            "19bee63ce28f1443689d0a5a3814e1639df92536c643ff33c86b986d614a2f25",
            "22d22caad85673f00937c768d480b964c6b2381b842b4986f5483c3a943b4f8c",
        ),
    ] {
        let lab = root.join(build).join("extra-field");
        let before = fs::read(lab.join("own/1Cv8.1CD")).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&before)), image_hash);
        let independent_stage = oracle(&lab.join("native-staged.json"), stage_hash);
        let independent_apply = oracle(&lab.join("native-applied.json"), applied_hash);
        let db = scratch("retained-eds-selected");
        let image = db.join("1Cv8.1CD");
        fs::write(&image, &before).unwrap();
        let original = snapshot(&db);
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
        let apply = |profile: &str| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&db),
                format!("--platform={profile}").into(),
            ])
        };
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
        assert_eq!(fs::read(lab.join("own/1Cv8.1CD")).unwrap(), before);
        println!(
            "{build}: held sparse stage, atomic apply, exact caches, export, backups, repeat and refusals verified"
        );
    }
}
