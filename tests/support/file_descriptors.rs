//! The target writer, the compatibility mode and the XML input are separate axes.

use super::{
    db_path, export_empty, files, ok, run_without_platform, run_without_platform_with_config,
    scratch,
};
use ibcmd_filedb::{ConfigHead, FileDb};
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    configuration_service::inflate_complete_row,
};
use std::{ffi::OsString, fs, path::Path};

#[path = "../common/descriptor_source.rs"]
mod descriptor_source;
use descriptor_source::{ENUM, REPORT, status};

const ENUM_PATH: &str = "Enums/Status.xml";
const REPORT_PATH: &str = "Reports/FilterProbeReport.xml";

fn source(root: &Path, version: &str, mode: &str, color: &str) {
    let (platform, default) = match version {
        "2.20" => ("8.3.27", "Version8_3_27"),
        "2.21" => ("8.5.1", "Version8_5_1"),
        "2.22" => ("8.5.4", "Version8_5_4"),
        _ => unreachable!(),
    };
    let (_scratch, empty) = export_empty(platform, "ru");
    let write = |name: &str, bytes: &[u8]| {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    for (name, bytes) in files(&empty.join("Languages")) {
        write(&format!("Languages/{name}"), &bytes);
    }
    let configuration = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
    let original = format!("<CompatibilityMode>{default}</CompatibilityMode>");
    assert!(configuration.contains(&original));
    let configuration = configuration
        .replace(
            &original,
            &format!("<CompatibilityMode>{mode}</CompatibilityMode>"),
        )
        .replace(
            "</ChildObjects>",
            "<Enum>Status</Enum><Report>FilterProbeReport</Report></ChildObjects>",
        );
    write("Configuration.xml", configuration.as_bytes());
    write(ENUM_PATH, status(version, color).as_bytes());
    write(REPORT_PATH, descriptor_source::report(version).as_bytes());
}

fn create(db: &Path, platform: &str) {
    ok(&run_without_platform(&[
        "infobase".into(),
        "create".into(),
        db_path(db),
        format!("--platform={platform}").into(),
        "--locale=ru_RU".into(),
        "--create-database".into(),
    ]));
}

fn descriptors(db: &Path, staged: bool) -> [Brace; 2] {
    let mut reader = FileDb::open(db).unwrap();
    let table = if staged { "CONFIGSAVE" } else { "CONFIG" };
    let rows = reader.config_rows(table).unwrap();
    let objects = reader
        .object_configuration(if staged {
            ConfigHead::Main
        } else {
            ConfigHead::Database
        })
        .unwrap();
    [ENUM, REPORT].map(|id| {
        let packed = rows
            .iter()
            .find(|r| r.file_name == id)
            .map(|r| &r.binary)
            .or_else(|| objects.as_ref()?.rows.get(id))
            .unwrap();
        parse_row_strict(&inflate_complete_row(packed).unwrap()).unwrap()
    })
}

fn revisions(rows: &[Brace; 2], value: &str, report: &str) {
    assert_eq!(
        rows[0].at(&[6, 2, 0, 0]).and_then(Brace::as_atom),
        Some(value)
    );
    assert_eq!(rows[1].at(&[1, 0]).and_then(Brace::as_atom), Some(report));
}

#[test]
fn explicit_220_stages_classic_records_with_a_general_854_setting() {
    use ibcmd_restructure::configuration_service::parse_root_plain;
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as Root;

    let dir = scratch("file-explicit-220");
    let db = dir.join("db");
    let tree = dir.join("input");
    create(&db, "8.3.27.2214");
    source(&tree, "2.20", "Version8_3_27", "");
    let settings = dir.join("ibcmd-rs.toml");
    fs::write(&settings, "platform = \"8.5.4.2072\"\n").unwrap();
    ok(&run_without_platform_with_config(
        &[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&db),
            "--source-version=2.20".into(),
            tree.into_os_string(),
        ],
        Some(&settings),
    ));
    revisions(&descriptors(&db, true), "0", "19");
    let rows = FileDb::open(&db)
        .unwrap()
        .config_rows("CONFIGSAVE")
        .unwrap();
    let plain = |name: &str| {
        let row = rows.iter().find(|row| row.file_name == name).unwrap();
        inflate_complete_row(&row.binary).unwrap()
    };
    let id = parse_root_plain(&plain("root")).unwrap().configuration_uuid;
    let configuration = parse_row_strict(&plain(&id)).unwrap();
    let revision = configuration.at(&[
        Root::ROOT_PROPERTIES_SECTION,
        Root::SECTION_PAYLOAD,
        Root::PAYLOAD_PROPERTIES,
        Root::PROPERTIES_TAG,
    ]);
    assert_eq!(revision.and_then(Brace::as_atom), Some("68"));
}

#[test]
fn explicit_221_base_free_sql_stage_accepts_851_mode_with_a_general_8327_setting() {
    let dir = scratch("sql-explicit-221");
    let tree = dir.join("input");
    source(&tree, "2.21", "Version8_5_1", "<Color>auto</Color>");
    let settings = dir.join("ibcmd-rs.toml");
    fs::write(&settings, "platform = \"8.3.27\"\ndb-server = \"sql02\"\n").unwrap();
    ok(&run_without_platform_with_config(
        &[
            "mssql-stage-source-objects".into(),
            "--database=app".into(),
            "--source-root".into(),
            tree.into_os_string(),
            "--source-version=2.21".into(),
            "--base-free".into(),
            "--script-only".into(),
            "--replace-config-save".into(),
            "--allow-non-lab".into(),
            "--script-output".into(),
            dir.join("stage.sql").into_os_string(),
        ],
        Some(&settings),
    ));
    assert!(dir.join("stage_bulk_rows.bcp").is_file());
}

#[test]
fn explicit_source_version_does_not_select_the_file_writer() {
    for (platform, version, value, report) in [
        ("8.3.27.2214", "2.21", "0", "19"),
        ("8.5.1.1529", "2.20", "1", "20"),
    ] {
        let dir = scratch("file-descriptor-target");
        let db = dir.join("db");
        let tree = dir.join("input");
        create(&db, platform);
        source(
            &tree,
            version,
            "Version8_3_27",
            if version == "2.21" {
                "<Color>auto</Color>"
            } else {
                ""
            },
        );
        let settings = dir.join("settings.json");
        fs::write(&settings, format!(r#"{{"platform-version":"{platform}"}}"#)).unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&db),
            "--settings".into(),
            settings.into_os_string(),
            format!("--source-version={version}").into(),
            tree.into_os_string(),
        ]));
        revisions(&descriptors(&db, true), value, report);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&db),
            format!("--platform={platform}").into(),
            "--force".into(),
        ]));
        revisions(&descriptors(&db, false), value, report);
    }
}

#[test]
fn file_writer_revisions_survive_first_apply_and_retained_edits() {
    for (platform, version, mode, report) in [
        ("8.5.1.1529", "2.21", "Version8_3_27", "20"),
        ("8.5.1.1529", "2.21", "Version8_5_1", "20"),
        ("8.5.1.1529", "2.21", "DontUse", "20"),
        ("8.5.4.2072", "2.22", "Version8_3_27", "21"),
        ("8.5.4.2072", "2.22", "Version8_5_1", "21"),
        ("8.5.4.2072", "2.22", "DontUse", "21"),
        ("8.5.4.2072", "2.22", "Version8_5_4", "21"),
    ] {
        let dir = scratch("file-descriptor-edit");
        let db = dir.join("db");
        let tree = dir.join("input");
        create(&db, platform);
        source(&tree, version, mode, "<Color>#123456</Color>");
        let run = |action: &str, args: &[OsString]| {
            let mut command = vec![
                "infobase".into(),
                "config".into(),
                action.into(),
                db_path(&db),
                format!("--platform={platform}").into(),
            ];
            command.extend_from_slice(args);
            run_without_platform(&command)
        };
        let import = run("import", &[tree.into_os_string()]);
        if version == "2.21" && mode == "DontUse" {
            // The platform's packed root value has not been established.
            assert!(!import.status.success());
            assert!(String::from_utf8_lossy(&import.stderr).contains("DontUse"));
            continue;
        }
        ok(&import);
        let first = descriptors(&db, true);
        revisions(&first, "1", report);
        let apply = || run("apply", &["--force".into(), "--dynamic=disable".into()]);
        if matches!(mode, "DontUse" | "Version8_5_4") {
            // Only 80327 and 80501 have measured classic 8.5.4 publication.
            let refused = apply();
            assert!(!refused.status.success());
            assert!(String::from_utf8_lossy(&refused.stderr).contains("штатный ibcmd"));
            assert_eq!(descriptors(&db, true), first);
        } else {
            ok(&apply());
            assert_eq!(descriptors(&db, false), first);
        }
        let baseline = dir.join("baseline");
        ok(&run("export", &[baseline.as_os_str().into()]));
        let edit = dir.join("edit");
        for (name, bytes) in files(&baseline) {
            if name != "ConfigDumpInfo.xml" {
                let path = edit.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        }
        let path = edit.join(ENUM_PATH);
        let xml = fs::read_to_string(&path).unwrap();
        assert!(xml.contains("<Color>#123456</Color>"));
        let start = xml.find("<EnumValue ").unwrap();
        let end = xml.find("</EnumValue>").unwrap() + "</EnumValue>".len();
        let added = xml[start..end]
            .replace("000000000010", "000000000011")
            .replace(">V0<", ">V1<")
            .replace("#123456", "web:AliceBlue");
        let mut edited = xml.clone();
        let gap = &xml[xml[..start]
            .rfind('\r')
            .or_else(|| xml[..start].rfind('\n'))
            .unwrap()..start];
        edited.insert_str(end, &format!("{gap}{added}"));
        fs::write(&path, edited).unwrap();
        ok(&run("import", &[edit.as_os_str().into()]));
        let after = descriptors(&db, true);
        revisions(&after, "1", report);
        assert_eq!(first[0].at(&[6, 2]), after[0].at(&[6, 2]));
        assert_eq!(
            after[0].at(&[6, 3, 0, 0]).and_then(Brace::as_atom),
            Some("1")
        );
        assert_eq!(first[1], after[1]);
        let mut retained = after[0].clone();
        if version == "2.21" {
            ok(&apply());
            assert_eq!(descriptors(&db, false), after);
            let reordered = format!(
                "{}{added}{gap}{}{}",
                &xml[..start],
                &xml[start..end],
                &xml[end..]
            );
            fs::write(&path, reordered).unwrap();
            ok(&run("import", &[edit.as_os_str().into()]));
            ok(&apply());
            let reordered = descriptors(&db, false);
            assert_eq!(reordered[0].at(&[6, 2]), after[0].at(&[6, 3]));
            assert_eq!(reordered[0].at(&[6, 3]), after[0].at(&[6, 2]));
            retained = reordered[0].clone();
        }
        let path = edit.join(REPORT_PATH);
        let xml = fs::read_to_string(&path).unwrap();
        fs::write(path, xml.replace("<Comment/>", "<Comment>edited</Comment>")).unwrap();
        ok(&run("import", &[edit.into_os_string()]));
        let last = descriptors(&db, true);
        revisions(&last, "1", report);
        assert_eq!(last[0], retained);
        assert_ne!(last[1], first[1]);
        let out = dir.join("result");
        ok(&run("export", &[out.as_os_str().into()]));
        let enumeration = fs::read_to_string(out.join(ENUM_PATH)).unwrap();
        assert!(enumeration.contains("<Color>#123456</Color>"));
        assert!(enumeration.contains("<Color>web:AliceBlue</Color>"));
        assert!(
            fs::read_to_string(out.join(REPORT_PATH))
                .unwrap()
                .contains("<Comment>edited</Comment>")
        );
    }
}
