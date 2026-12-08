use super::{assert_same_tree, db_path, files, ok, run_without_platform, scratch};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, ffi::OsString, fs, path::Path};

const REPORT_PATHS: [&str; 3] = [
    "Reports/CovTemplate.xml",
    "Reports/CovTemplate/Templates/MainSchema.xml",
    "Reports/CovTemplate/Templates/MainSchema/Ext/Template.xml",
];

struct Control {
    directory: &'static str,
    state: &'static str,
    sha256: &'static str,
}

const CONTROLS: [(&str, Control, Control); 2] = [
    (
        "8.3.27.2214",
        Control {
            directory: "initial-nonpersistent-plain-8b5ab8d921",
            state: "plain",
            sha256: "4c09698ee8097a88bdf6e972ab2966eeaeff5d0a9dc59d154e6f419a6e293464",
        },
        Control {
            directory: "initial-nonpersistent-composition-schema-b03ecbcf12",
            state: "composition-schema",
            sha256: "092eb9e1fe768f08d87a7ceca6d63f952ca87788ff6b351febb2e7ec871e114e",
        },
    ),
    (
        "8.5.1.1529",
        Control {
            directory: "initial-nonpersistent-plain-95d1003404",
            state: "plain",
            sha256: "3d9cdd854591e8862ebe1c9e2993e7380835399888a8f0f7f9496007b65eee8e",
        },
        Control {
            directory: "initial-nonpersistent-composition-schema-db6dfcd12d",
            state: "composition-schema",
            sha256: "f683426b0f8f9e941b719424c39e5b4a66560a7871f8e3ef67385a3607c35d26",
        },
    ),
];

fn copy_control(archive: &Path, platform: &str, control: &Control, database: &Path) {
    let input = archive
        .join(control.directory)
        .join(platform)
        .join(control.state)
        .join("applied.1CD");
    let bytes = fs::read(input).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), control.sha256);
    fs::create_dir(database).unwrap();
    fs::write(database.join("1Cv8.1CD"), bytes).unwrap();
}

fn replay(removal: bool) {
    let archive = std::path::PathBuf::from(
        std::env::var_os("IBCMD_TEST_RETAINED_REPORT_SCHEMA_ORACLES")
            .expect("missing Report schema oracle archive"),
    );
    let mut refusals = Vec::new();
    for (platform, plain, composed) in CONTROLS {
        let (initial, expected) = if removal {
            (&composed, &plain)
        } else {
            (&plain, &composed)
        };
        let lab = scratch("retained-report-main-schema");
        let target = lab.join("target");
        let donor = lab.join("donor");
        copy_control(&archive, platform, initial, &target);
        copy_control(&archive, platform, expected, &donor);

        let mut data = OsString::from("--data=");
        data.push(lab.join("data"));
        let config = |database: &Path, command: &str, extra: &[OsString]| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(database),
                format!("--platform={platform}").into(),
                data.clone(),
            ];
            args.extend_from_slice(extra);
            run_without_platform(&args)
        };

        let source = lab.join("source");
        let donor_source = lab.join("donor-source");
        ok(&config(&target, "export", &[source.clone().into()]));
        ok(&config(&donor, "export", &[donor_source.clone().into()]));
        let before = files(&source);
        for relative in REPORT_PATHS {
            let from = donor_source.join(relative);
            let to = source.join(relative);
            if from.is_file() {
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(from, to).unwrap();
            } else {
                fs::remove_file(to).unwrap();
            }
        }
        let after = files(&source);
        let changed = before
            .keys()
            .chain(after.keys())
            .filter(|path| before.get(*path) != after.get(*path))
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        assert_eq!(changed, BTreeSet::from(REPORT_PATHS));

        let image = target.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&target);
        let initial_bytes = fs::read(&image).unwrap();
        let imported = config(&target, "import", &[source.clone().into()]);
        if !imported.status.success() {
            assert!(fs::read(&image).unwrap() == initial_bytes);
            assert!(!backup.exists());
            refusals.push(format!(
                "{platform} {} import: {}",
                expected.state,
                String::from_utf8_lossy(&imported.stderr)
            ));
            continue;
        }
        let staged = fs::read(&image).unwrap();
        let backed_up = fs::read(&backup).unwrap();
        let applied = config(
            &target,
            "apply",
            &["--force".into(), "--dynamic=disable".into()],
        );
        if !applied.status.success() {
            assert!(
                fs::read(&image).unwrap() == staged,
                "refusal rewrote File stage"
            );
            assert!(
                fs::read(&backup).unwrap() == backed_up,
                "refusal rewrote File backup"
            );
            refusals.push(format!(
                "{platform} {} apply: {}",
                expected.state,
                String::from_utf8_lossy(&applied.stderr)
            ));
            continue;
        }

        let published = lab.join("published");
        ok(&config(&target, "export", &[published.clone().into()]));
        assert_same_tree(&source, &published, &["ConfigDumpInfo.xml"]);
        let stage = ibcmd_filedb::FileDb::open(&target)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap();
        assert!(
            stage.is_empty(),
            "{platform} retained a staged Report change"
        );
    }
    assert!(refusals.is_empty(), "{}", refusals.join("\n"));
}

#[test]
#[ignore = "requires the retained SHA-bound File controls under IBCMD_TEST_RETAINED_REPORT_SCHEMA_ORACLES"]
fn file_retained_report_accepts_primary_schema_addition() {
    replay(false);
}

#[test]
#[ignore = "requires the retained SHA-bound File controls under IBCMD_TEST_RETAINED_REPORT_SCHEMA_ORACLES"]
fn file_retained_report_accepts_primary_schema_removal() {
    replay(true);
}
