//! Integration tests for direct EDT project import (`#555`):
//! `infobase config import --source-format edt --source-profile <profile>`
//! and `infobase create --import <dir> --source-format edt --source-profile <profile>`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn ibcmd_rs_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ibcmd-rs")
}

fn tiny_source_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny-source")
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-rs-{prefix}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dst");
    for entry in fs::read_dir(src).expect("read src") {
        let entry = entry.expect("dir entry");
        let ty = entry.file_type().expect("file type");
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path);
        } else {
            fs::copy(entry.path(), dst_path).expect("copy file");
        }
    }
}

#[test]
fn direct_edt_import_works_for_provenance_and_typed_edt_and_fails_closed() {
    let tmp = TempDir::new("direct-edt-import");
    let edt_prov = tmp.path().join("edt-with-prov");
    let edt_typed = tmp.path().join("edt-typed");

    // 1. Convert tiny-source (XML 2.21) to EDT.
    let convert = Command::new(ibcmd_rs_bin())
        .args([
            "convert",
            "--source-format",
            "xml",
            "--source-profile",
            "xml-2.21",
            "--target-format",
            "edt",
            "--target-profile",
            "edt-2025.2.3-xml-2.21",
        ])
        .arg(tiny_source_dir())
        .arg(&edt_prov)
        .output()
        .expect("run convert");
    assert!(
        convert.status.success(),
        "convert xml->edt failed: {}",
        String::from_utf8_lossy(&convert.stderr)
    );

    // 2. Make a provenance-stripped pure typed EDT copy.
    copy_dir_recursive(&edt_prov, &edt_typed);
    fs::remove_dir_all(edt_typed.join(".ibcmd-provenance")).expect("strip provenance");

    // 3. `infobase create --import` with pure typed EDT (no .ibcmd-provenance).
    let ib_create = tmp.path().join("ib-create-edt");
    let report_create = tmp.path().join("create-report.json");
    let create = Command::new(ibcmd_rs_bin())
        .args([
            "infobase",
            "create",
            "--create-database",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ])
        .arg(format!("--db-path={}", ib_create.display()))
        .arg(format!("--import={}", edt_typed.display()))
        .arg(format!("--report={}", report_create.display()))
        .output()
        .expect("run infobase create --import edt");
    assert!(
        create.status.success(),
        "infobase create --import edt failed: stdout={} stderr={}",
        String::from_utf8_lossy(&create.stdout),
        String::from_utf8_lossy(&create.stderr)
    );
    assert!(ib_create.join("1Cv8.1CD").is_file());
    let report_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&report_create).expect("read create report"))
            .expect("parse create report");
    assert_eq!(report_json["import"]["format"], "edt");

    // 4. Create an empty file infobase, then run `infobase config import --source-format edt`
    //    with provenance-stripped typed EDT and verify no user-visible XML tree is left beside it.
    let ib_import = tmp.path().join("ib-import-edt");
    let create_empty = Command::new(ibcmd_rs_bin())
        .args(["infobase", "create", "--create-database"])
        .arg(format!("--db-path={}", ib_import.display()))
        .output()
        .expect("create empty ib");
    assert!(create_empty.status.success());

    let report_import = tmp.path().join("import-report.json");
    let import = Command::new(ibcmd_rs_bin())
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ])
        .arg(format!("--db-path={}", ib_import.display()))
        .arg(format!("--report={}", report_import.display()))
        .arg(&edt_typed)
        .output()
        .expect("run infobase config import edt");
    assert!(
        import.status.success(),
        "infobase config import edt failed: stdout={} stderr={}",
        String::from_utf8_lossy(&import.stdout),
        String::from_utf8_lossy(&import.stderr)
    );
    let import_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&report_import).expect("read import report"))
            .expect("parse import report");
    assert_eq!(import_json["format"], "edt");
    assert!(
        !edt_typed.join("Configuration.xml").exists(),
        "direct EDT import must not leave XML files in the EDT project directory"
    );

    // 5. Fail-closed check: break Configuration.mdo and confirm existing 1Cv8.1CD is untouched.
    let edt_broken = tmp.path().join("edt-broken");
    copy_dir_recursive(&edt_typed, &edt_broken);
    let broken_mdo = edt_broken.join("src/Configuration/Configuration.mdo");
    fs::write(&broken_mdo, "<not-valid-xml").expect("corrupt Configuration.mdo");

    let ib_untouched = tmp.path().join("ib-untouched");
    let create_untouched = Command::new(ibcmd_rs_bin())
        .args(["infobase", "create", "--create-database"])
        .arg(format!("--db-path={}", ib_untouched.display()))
        .output()
        .expect("create untouched ib");
    assert!(create_untouched.status.success());
    let before_bytes = fs::read(ib_untouched.join("1Cv8.1CD")).expect("read before");

    let failed = Command::new(ibcmd_rs_bin())
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ])
        .arg(format!("--db-path={}", ib_untouched.display()))
        .arg(&edt_broken)
        .output()
        .expect("run broken edt import");
    assert!(!failed.status.success(), "broken EDT must fail closed");
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("Configuration.mdo"),
        "expected failing path in error output, got: {stderr}"
    );
    let after_bytes = fs::read(ib_untouched.join("1Cv8.1CD")).expect("read after");
    assert_eq!(before_bytes, after_bytes, "1Cv8.1CD must stay untouched");
    assert!(
        !ib_untouched.join("1Cv8.1CD.ibcmd-rs.bak").exists(),
        "no backup file should be created when EDT validation fails before opening DB"
    );

    // 6. Fail-closed on `infobase create --import <broken-edt>`: must not create the DB directory/file.
    let ib_never_created = tmp.path().join("ib-never-created");
    let failed_create = Command::new(ibcmd_rs_bin())
        .args([
            "infobase",
            "create",
            "--create-database",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ])
        .arg(format!("--db-path={}", ib_never_created.display()))
        .arg(format!("--import={}", edt_broken.display()))
        .output()
        .expect("run broken create");
    assert!(!failed_create.status.success());
    assert!(
        !ib_never_created.join("1Cv8.1CD").exists(),
        "failed EDT preflight must prevent creating 1Cv8.1CD"
    );
}
