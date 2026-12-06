//! Integration tests for direct EDT project import (`#555`):
//! `infobase config import --source-format edt --source-profile <profile>`
//! and `infobase create --import <dir> --source-format edt --source-profile <profile>`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use ibcmd_xml::{
    XmlReader,
    metadata::{PackageIntent, inspect_package_intent},
};

#[path = "common/coverage_paths.rs"]
mod coverage_paths;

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

fn isolated_edt_command(temp: &TempDir) -> Command {
    let mut command = Command::new(ibcmd_rs_bin());
    command
        .current_dir(temp.path())
        .env("PATH", "")
        .env("JAVA_HOME", "")
        .env("APPDATA", temp.path().join("appdata"))
        .env_remove("IBCMD_RS_CONFIG");
    command
}

// Use the same typed, bound-language extension as the crate's public
// memory/directory parity fixture. First prove that the real CLI conversion
// produces an Extension: these tests must not pass merely because the input
// is malformed or the converter itself rejects it.
fn bound_extension_project(temp: &TempDir) -> PathBuf {
    let project = temp.path().join("project");
    let source = project.join("src/Configuration");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir(project.join("DT-INF")).unwrap();
    fs::write(
        source.join("Configuration.mdo"),
        include_bytes!("../crates/ibcmd-edt/tests/fixtures/bound-language/Configuration.mdo"),
    )
    .unwrap();
    fs::write(
        project.join("DT-INF/PROJECT.PMF"),
        b"Base-Project: ExtensionBase\nRuntime-Version: 8.5.1\nManifest-Version: 1.0\n",
    )
    .unwrap();
    fs::write(
        project.join(".project"),
        "<projectDescription><name>TranslationProbe</name><buildSpec><buildCommand><name>org.eclipse.xtext.ui.shared.xtextBuilder</name></buildCommand></buildSpec><natures><nature>com._1c.g5.v8.dt.core.V8ExtensionNature</nature><nature>org.eclipse.xtext.ui.shared.xtextNature</nature></natures></projectDescription>",
    )
    .unwrap();
    let xml = temp.path().join("xml");
    let converted = isolated_edt_command(temp)
        .arg("convert")
        .arg(&project)
        .arg(&xml)
        .args([
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--target-format=xml",
            "--target-profile=xml-2.21",
        ])
        .output()
        .unwrap();
    assert!(
        converted.status.success(),
        "convert bound extension: {}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let document = XmlReader::from_slice(&fs::read(xml.join("Configuration.xml")).unwrap())
        .expect("parse converted configuration descriptor");
    assert_eq!(
        inspect_package_intent(&document).unwrap(),
        Some(PackageIntent::Extension)
    );
    project
}

type TreeSnapshot = BTreeMap<PathBuf, (SystemTime, Option<Vec<u8>>)>;

fn snapshot_tree(root: &Path) -> TreeSnapshot {
    fn visit(root: &Path, path: &Path, entries: &mut TreeSnapshot) {
        let metadata = fs::symlink_metadata(path).unwrap();
        let relative = path.strip_prefix(root).unwrap().to_path_buf();
        let modified = metadata.modified().unwrap();
        if metadata.is_dir() {
            entries.insert(relative, (modified, None));
            for child in fs::read_dir(path).unwrap() {
                visit(root, &child.unwrap().path(), entries);
            }
        } else {
            assert!(metadata.is_file(), "unexpected entry: {path:?}");
            entries.insert(relative, (modified, Some(fs::read(path).unwrap())));
        }
    }

    let mut entries = BTreeMap::new();
    visit(root, root, &mut entries);
    entries
}

#[test]
fn bound_edt_extension_refuses_main_create_before_creating_target() {
    let temp = TempDir::new("edt-extension-main-create");
    let project = bound_extension_project(&temp);
    let source_before = snapshot_tree(&project);
    let database = temp.path().join("database");
    assert!(!database.exists());
    let created = isolated_edt_command(&temp)
        .args([
            "infobase",
            "create",
            "--create-database",
            "--platform=8.5.1.1150",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ])
        .arg(format!("--db-path={}", database.display()))
        .arg(format!("--import={}", project.display()))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&created.stderr);
    assert!(
        source_before == snapshot_tree(&project),
        "source EDT project changed: {stderr}"
    );
    assert!(
        !created.status.success(),
        "extension must not create main DB"
    );
    assert!(!database.exists(), "target directory was created: {stderr}");
    assert!(
        stderr.contains("EDT extension project cannot be imported as a main configuration"),
        "expected explicit wrong-package diagnostic, got: {stderr}"
    );
}

#[test]
fn bound_edt_extension_refuses_main_import_without_mutating_target() {
    let temp = TempDir::new("edt-extension-main-import");
    let project = bound_extension_project(&temp);
    let source_before = snapshot_tree(&project);
    let database = temp.path().join("database");
    let created = isolated_edt_command(&temp)
        .args([
            "infobase",
            "create",
            "--create-database",
            "--platform=8.5.1.1150",
        ])
        .arg(format!("--db-path={}", database.display()))
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "create disposable File DB: {}",
        String::from_utf8_lossy(&created.stderr)
    );
    assert!(database.join("1Cv8.1CD").is_file());
    let before = snapshot_tree(&database);
    let imported = isolated_edt_command(&temp)
        .args([
            "infobase",
            "config",
            "import",
            "--platform=8.5.1.1150",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--verify",
        ])
        .arg(format!("--db-path={}", database.display()))
        .arg(&project)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&imported.stderr);
    assert!(
        source_before == snapshot_tree(&project),
        "source EDT project changed: {stderr}"
    );
    assert!(
        !imported.status.success(),
        "extension must not import as main"
    );
    assert!(
        before == snapshot_tree(&database),
        "target DB tree (including sidecars) changed: {stderr}"
    );
    assert!(
        stderr.contains("EDT extension project cannot be imported as a main configuration"),
        "expected explicit wrong-package diagnostic, got: {stderr}"
    );
}

#[test]
fn native_1150_edt_pictures_import_with_verification_on_both_builds() {
    let temp = TempDir::new("edt-1150-picture-profile");
    let source = coverage_paths::root()
        .join("coverage/8.5.1.1150/corpus-nested-composition-contexts/native");
    let project = temp.path().join("project");
    let converted = isolated_edt_command(&temp)
        .arg("convert")
        .arg(&source)
        .arg(&project)
        .args([
            "--source-format=xml",
            "--target-format=edt",
            "--source-profile=xml-2.21",
            "--target-profile=edt-2025.2.3-xml-2.21",
        ])
        .output()
        .unwrap();
    assert!(
        converted.status.success(),
        "EDT conversion: {}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let provenance = project.join(".ibcmd-provenance");
    if provenance.exists() {
        assert!(
            provenance
                .canonicalize()
                .unwrap()
                .starts_with(temp.path().canonicalize().unwrap())
        );
        fs::remove_dir_all(provenance).unwrap();
    }
    let source_before = snapshot_tree(&project);
    let verify_report = |report: &Path| {
        let value: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        let verified = &value["verification"];
        assert!(verified["checked_files"].as_u64().unwrap() > 0);
        assert_eq!(verified["checked_files"], verified["identical_files"]);
    };

    // Compare every DCS body in the compact donor, not merely the presence
    // or spelling of the three normalized empty Picture elements.
    let bodies = |root: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
        snapshot_tree(root)
            .into_iter()
            .filter_map(|(path, (_, bytes))| {
                (path.starts_with("CommonTemplates") && path.ends_with("Ext/Template.xml"))
                    .then(|| (path, bytes.unwrap()))
            })
            .collect()
    };
    let original_bodies = bodies(&source);
    assert_eq!(original_bodies.len(), 17);
    let current_native = coverage_paths::root().join("coverage/8.5.1.1529/combined/native");
    let current_bodies = original_bodies
        .keys()
        .map(|path| (path.clone(), fs::read(current_native.join(path)).unwrap()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        original_bodies
            .iter()
            .filter_map(|(path, bytes)| {
                (current_bodies.get(path) != Some(bytes)).then_some(path.clone())
            })
            .collect::<Vec<_>>(),
        vec![PathBuf::from(
            "CommonTemplates/CovCompositionStandardPictures/Ext/Template.xml"
        )]
    );
    let export_bodies = |database: &Path, platform: &str, output: &str| {
        let output = temp.path().join(output);
        let exported = isolated_edt_command(&temp)
            .args(["infobase", "config", "export"])
            .arg(format!("--platform={platform}"))
            .arg(format!("--db-path={}", database.display()))
            .arg(&output)
            .output()
            .unwrap();
        assert!(
            exported.status.success(),
            "export {platform}: {}",
            String::from_utf8_lossy(&exported.stderr)
        );
        bodies(&output)
    };

    let database = temp.path().join("database");
    let created = isolated_edt_command(&temp)
        .args([
            "infobase",
            "create",
            "--create-database",
            "--platform=8.5.1.1150",
        ])
        .arg(format!("--db-path={}", database.display()))
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "create: {}",
        String::from_utf8_lossy(&created.stderr)
    );
    let report = temp.path().join("verified.json");
    let imported = isolated_edt_command(&temp)
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--platform=8.5.1.1150",
            "--verify",
        ])
        .arg(format!("--db-path={}", database.display()))
        .arg(format!("--report={}", report.display()))
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "verified1150 import: {}",
        String::from_utf8_lossy(&imported.stderr)
    );
    verify_report(&report);
    assert_eq!(
        export_bodies(&database, "8.5.1.1150", "export1150"),
        original_bodies
    );
    assert!(!project.join("Configuration.xml").exists());

    // A build supplied through connection settings has the same authority
    // as --platform; the EDT profile itself only declares an XML dialect.
    let settings = temp.path().join("settings.json");
    fs::write(
        &settings,
        r#"{"ibcmd-rs":{"platform-version":"8.5.1.1150"}}"#,
    )
    .unwrap();
    let settings_database = temp.path().join("settings-database");
    let created = isolated_edt_command(&temp)
        .args(["infobase", "create", "--create-database"])
        .arg(format!("--db-path={}", settings_database.display()))
        .output()
        .unwrap();
    assert!(created.status.success());
    let imported = isolated_edt_command(&temp)
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--verify",
        ])
        .arg(format!("--settings={}", settings.display()))
        .arg(format!("--db-path={}", settings_database.display()))
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "settings1150 import: {}",
        String::from_utf8_lossy(&imported.stderr)
    );
    assert_eq!(
        export_bodies(&settings_database, "8.5.1.1150", "export-settings1150"),
        original_bodies
    );

    // Native 1529 accepts precisely this historical stored-empty value and
    // publishes the readable namespace; it does not require a manually
    // rewritten EDT project. Use a separate exact-profile infobase.
    let database1529 = temp.path().join("database1529");
    let created = isolated_edt_command(&temp)
        .args([
            "infobase",
            "create",
            "--create-database",
            "--platform=8.5.1.1529",
        ])
        .arg(format!("--db-path={}", database1529.display()))
        .output()
        .unwrap();
    assert!(created.status.success());
    let report1529 = temp.path().join("verified1529.json");
    let imported = isolated_edt_command(&temp)
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--platform=8.5.1.1529",
            "--verify",
        ])
        .arg(format!("--db-path={}", database1529.display()))
        .arg(format!("--report={}", report1529.display()))
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "verified1529 import: {}",
        String::from_utf8_lossy(&imported.stderr)
    );
    verify_report(&report1529);
    assert_eq!(
        export_bodies(&database1529, "8.5.1.1529", "export1529"),
        current_bodies
    );
    assert_eq!(snapshot_tree(&project), source_before);

    // The measured equivalence is for empty pictures without attributes or
    // payload beyond xsi:type. An unknown attribute is not normalized away.
    let typed_body =
        project.join("src/CommonTemplates/CovCompositionStandardPictures/Template.dcs");
    let valid = fs::read_to_string(&typed_body).unwrap();
    let malformed = valid.replacen(
        r#"<dcscor:value xsi:type="v8ui:Picture"/>"#,
        r#"<dcscor:value xsi:type="v8ui:Picture" unexpected="unmodeled"/>"#,
        1,
    );
    assert_ne!(valid, malformed);
    fs::write(typed_body, malformed).unwrap();
    let malformed_before = snapshot_tree(&project);
    let data = database1529.join("1Cv8.1CD");
    let before = fs::read(&data).unwrap();
    let incompatible = isolated_edt_command(&temp)
        .args([
            "infobase",
            "config",
            "import",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
            "--platform=8.5.1.1529",
            "--verify",
        ])
        .arg(format!("--db-path={}", database1529.display()))
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        !incompatible.status.success(),
        "1529 must refuse unmodeled picture attributes"
    );
    let diagnostic = String::from_utf8_lossy(&incompatible.stderr);
    assert!(
        diagnostic.contains("picture value has unmodeled attributes")
            && diagnostic.contains("CovCompositionStandardPictures"),
        "unexpected malformed Picture refusal: {diagnostic}"
    );
    assert_eq!(
        fs::read(data).unwrap(),
        before,
        "incompatible verified import must be atomic"
    );
    assert_eq!(snapshot_tree(&project), malformed_before);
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
