//! Hold the destination in another process through an interrupted publication.
use super::{base_arg, common, dump, fixture, rows_of, run_dump};
use std::{ffi::OsStr, fs, path::PathBuf, process::Command};

#[test]
fn competing_exports_refuse_before_sync_recovery() {
    const CHILD: &str = "IBCMD_TEST_EXPORT_LOCK_CHILD";
    if let Some(path) = std::env::var_os(CHILD) {
        let root = PathBuf::from(path);
        let out = root.join("tree");
        let rows = root.join("rows");
        let before = common::files(&out);
        let _lock = ibcmd_dump::mssql_dump::ExportLock::acquire(&out).unwrap();
        let info = out.join("ConfigDumpInfo.xml");
        for flags in [
            vec![OsStr::new("--sync")],
            vec![OsStr::new("--overwrite")],
            base_arg(&info),
        ] {
            let run = run_dump(&rows, &out.join("."), &flags);
            let error = String::from_utf8_lossy(&run.stderr);
            assert!(!run.status.success(), "{flags:?}");
            assert!(error.contains("another export"), "{error}");
            assert_eq!(common::files(&out), before);
        }
        let cf = fixture("eds-matrix/configuration.cf");
        let run = common::export(&cf, &out);
        assert!(!run.status.success(), "{run:?}");
        assert!(String::from_utf8_lossy(&run.stderr).contains("another export"));
        assert_eq!(common::files(&out), before);
        let update = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(&cf)
            .arg(&out)
            .arg("--update")
            .output()
            .unwrap();
        assert!(!update.status.success(), "{update:?}");
        assert!(String::from_utf8_lossy(&update.stderr).contains("another export"));
        for output in [&run, &update] {
            let report: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
            assert_eq!(report["errors"][0]["code"], "export_failed", "{report}");
        }
        assert_eq!(common::files(&out), before);

        for extension in [None, Some("--extension=Example")] {
            let objects = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["infobase", "config", "export", "objects"])
                .arg(format!("--db-path={}", root.join("missing-db").display()))
                .arg("--platform=8.5.1")
                .arg(format!("--out={}", out.canonicalize().unwrap().display()))
                .args(extension)
                .arg("Configuration")
                .output()
                .unwrap();
            assert!(!objects.status.success(), "{objects:?}");
            let error = String::from_utf8_lossy(&objects.stderr);
            assert!(error.contains("another export"), "{error}");
            assert_eq!(common::files(&out), before);
        }
        // Bypass Drop to exercise process-exit release.
        std::process::exit(73);
    }

    let root = common::Scratch::new("sync-writers");
    let rows = root.join("rows");
    let out = root.join("tree");
    rows_of(&fixture("eds-matrix/configuration.cf"), &rows);
    dump(&rows, &out, &[]);
    let pending = out.join(".ibcmd-sync-pending.json");
    let inventory = fs::read_to_string(out.join("ConfigDumpInfo.xml")).unwrap();
    let backup = serde_json::json!({"inventory": inventory, "variants": {}});
    fs::write(&pending, backup.to_string()).unwrap();
    let before = common::files(&out);
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "export_base_sync::locking::competing_exports_refuse_before_sync_recovery",
            "--nocapture",
        ])
        .env(CHILD, &*root)
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(73), "{child:?}");
    assert_eq!(common::files(&out), before);

    let stage = ibcmd_dump::overwrite::Overwrite::prepare(&out).unwrap();
    let run = run_dump(&rows, &out, &["--sync".as_ref()]);
    assert!(!run.status.success(), "{run:?}");
    assert!(String::from_utf8_lossy(&run.stderr).contains("another export"));
    drop(stage);
    assert_eq!(common::files(&out), before);
    dump(&rows, &out, &["--sync".as_ref()]);
    assert!(!pending.exists());
}

#[cfg(unix)]
#[test]
fn non_strict_collect_all_overwrites_under_a_read_only_parent() {
    use std::os::unix::fs::PermissionsExt;

    let root = common::Scratch::new("collect-parent");
    let rows = root.join("rows");
    rows_of(&fixture("eds-matrix/configuration.cf"), &rows);
    let out = root.join("tree");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("manifest.json"), b"old").unwrap();
    struct RestorePermissions(PathBuf, fs::Permissions);
    impl Drop for RestorePermissions {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, self.1.clone());
        }
    }
    let _restore = RestorePermissions(
        root.to_path_buf(),
        fs::metadata(&*root).unwrap().permissions(),
    );
    fs::set_permissions(&*root, fs::Permissions::from_mode(0o555)).unwrap();
    let run = run_dump(
        &rows,
        &out,
        &[
            OsStr::new("--overwrite"),
            OsStr::new("--collect-all-source-asset-diagnostics"),
        ],
    );
    assert!(run.status.success(), "{run:?}");
    assert!(out.join("Configuration.xml").is_file());
    assert_ne!(fs::read(out.join("manifest.json")).unwrap(), b"old");
}
