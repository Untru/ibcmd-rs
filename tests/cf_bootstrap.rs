use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> Self {
        // The wall clock alone can collide when parallel tests hit the same
        // timer tick; a per-process sequence keeps the names unique.
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = format!(
            "{}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(format!(
            "ibcmd-rs-cf-bootstrap-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/bootstrap/8.3.27.1989/xcf-2.20/minimal")
}

fn fixture_manifest() -> Value {
    serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/bootstrap/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn relative_files(root: &Path) -> Vec<String> {
    fn visit(root: &Path, current: &Path, files: &mut Vec<String>) {
        for entry in fs::read_dir(current).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, files);
            } else {
                files.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }

    let mut files = Vec::new();
    visit(root, root, &mut files);
    files.sort();
    files
}

#[test]
fn configuration_source_budgets_are_checked_before_publication() {
    let dir = TempDirectory::new();
    let output = dir.path().join("budget.cf");
    let source = fixture_root();
    let files = relative_files(&source);
    let len = |path: &str| fs::metadata(source.join(path)).unwrap().len();
    let total: u64 = files.iter().map(|path| len(path)).sum();
    let largest = files.iter().max_by_key(|path| len(path)).unwrap();
    let size = len(largest);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "bootstrap"])
            .arg(&source)
            .arg(&output)
            .args(["--platform", "8.3.27"])
            .args(args)
            .output()
            .unwrap()
    };
    for (flag, actual) in [
        ("--source-total-bytes", total),
        ("--source-file-bytes", size),
    ] {
        let limit = (actual - 1).to_string();
        let result = run(&[flag, &limit]);
        let error = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(2), "{error}");
        assert!(!output.exists());
        assert!(
            error.contains("source_tree_invalid")
                && error.contains(&limit)
                && error.contains(&actual.to_string())
                && files.iter().any(|path| error.contains(path)),
            "{error}"
        );
    }
    for args in [
        &["--source-files", "1"][..],
        &["--source-directories", "3"],
        &["--source-total-bytes", "0"],
        &["--source-file-bytes", "34359738369"],
        &["--source-files", "524289"],
        &["--base-free", "--source-files", "10"],
    ] {
        let result = run(args);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        assert!(!output.exists());
    }
    let result = run(&[
        "--source-total-bytes",
        &total.to_string(),
        "--source-file-bytes",
        &size.to_string(),
        "--source-files",
        &files.len().to_string(),
        // Root, CommonModules, Portable and Ext.
        "--source-directories",
        "4",
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.is_file());
}

fn bootstrap_with_binary_budget(
    source: &Path,
    output: &Path,
    total: Option<usize>,
) -> Result<ibcmd_rs::commands::cf::CfCommandReport, ibcmd_rs::commands::cf::CfCommandError> {
    use ibcmd_rs::cli::{BootstrapSourceLimits, CfArgs, CfBootstrapArgs, CfCommands};
    use ibcmd_rs::legacy_version::InfobaseConfigSourceVersion;

    ibcmd_rs::commands::cf::run(CfArgs {
        command: CfCommands::Bootstrap(CfBootstrapArgs {
            source_limits: BootstrapSourceLimits {
                source_file_bytes: Some(256 * 1024 * 1024 + 1),
                source_total_bytes: total,
                ..Default::default()
            },
            source_dir: source.to_owned(),
            output: output.to_owned(),
            platform: None,
            source_version: InfobaseConfigSourceVersion::V2_20,
            base_source: None,
            extension_source: None,
            source_cfe: None,
            target_profile: "platform-8.3.27.1989".to_owned(),
            profile_dir: None,
            revision: None,
            storage_version: 5,
            page_size: None,
            reserved: 0,
            base_free: false,
        }),
    })
}

#[test]
fn larger_binary_budget_keeps_the_xml_and_bsl_ceiling() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    let cf = temp.path().join("result.cf");
    bootstrap_with_binary_budget(&source, &temp.path().join("control.cf"), None).unwrap();
    let oversized = source.join("CommonModules/Portable/Ext/Module.bsl");
    fs::OpenOptions::new()
        .write(true)
        .open(&oversized)
        .unwrap()
        .set_len(268435457)
        .unwrap();
    for path in ["CommonModules/Portable/Ext/Module.bsl", "Extra.xml"] {
        if path == "Extra.xml" {
            fs::rename(&oversized, source.join(path)).unwrap();
        }
        let error = bootstrap_with_binary_budget(&source, &cf, None)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(path) && error.contains("268435457") && error.contains("268435456"),
            "{error}"
        );
        assert!(!cf.exists());
    }
}

#[test]
#[ignore = "writes and verifies a 256 MiB + 1 byte binary template"]
fn oversized_binary_template_is_complete_in_the_published_cf() {
    use flate2::read::DeflateDecoder;
    use ibcmd_core::limits::ResourceLimits;
    use ibcmd_v8::reader::StreamingReader;
    use std::io::{Read, Write};

    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    let root = source.join("Configuration.xml");
    let xml = fs::read_to_string(&root).unwrap();
    fs::write(
        root,
        xml.replace(
            "</ChildObjects>",
            "<CommonTemplate>Blob</CommonTemplate></ChildObjects>",
        ),
    )
    .unwrap();
    fs::create_dir_all(source.join("CommonTemplates/Blob/Ext")).unwrap();
    fs::write(
        source.join("CommonTemplates/Blob.xml"),
        br#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
<CommonTemplate uuid="20000000-0000-4000-8000-000000000002">
<Properties><Name>Blob</Name><TemplateType>BinaryData</TemplateType></Properties>
</CommonTemplate></MetaDataObject>"#,
    )
    .unwrap();

    // Match the issue's mix of noise and zeros, below the 200:1 ratio guard.
    // Each full block ends on a native Base64 line boundary.
    let mut block = vec![0; 48 * 1024];
    let mut state = 0x12345678u32;
    for byte in &mut block[..3072] {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *byte = state as u8;
    }
    let size = 256 * 1024 * 1024 + 1;
    let mut asset = fs::File::create(source.join("CommonTemplates/Blob/Ext/Template.bin")).unwrap();
    for start in (0..size).step_by(block.len()) {
        asset
            .write_all(&block[..block.len().min(size - start)])
            .unwrap();
    }
    drop(asset);
    let total: u64 = relative_files(&source)
        .iter()
        .map(|p| fs::metadata(source.join(p)).unwrap().len())
        .sum();
    let cf = temp.path().join("result.cf");
    let total = usize::try_from(total).unwrap();
    let refused = bootstrap_with_binary_budget(&source, &cf, Some(total - 1)).unwrap_err();
    assert!(
        refused.to_string().contains(&total.to_string()),
        "{refused}"
    );
    assert!(!cf.exists());
    bootstrap_with_binary_budget(&source, &cf, Some(total)).unwrap();

    let mut archive =
        StreamingReader::open(fs::File::open(&cf).unwrap(), ResourceLimits::default()).unwrap();
    let id = "20000000-0000-4000-8000-000000000002.0";
    let versions = archive.read_named_data("versions").unwrap().unwrap();
    let mut names = String::new();
    DeflateDecoder::new(&versions[..])
        .read_to_string(&mut names)
        .unwrap();
    assert!(names.contains(id));
    let packed = archive.read_named_data(id).unwrap().unwrap();
    let mut reader = DeflateDecoder::new(&packed[..]);
    let mut check = |expected: &[u8]| {
        let mut actual = vec![0; expected.len()];
        reader.read_exact(&mut actual).unwrap();
        assert_eq!(actual, expected);
    };
    check(b"\xef\xbb\xbf{1,\r\n{#base64:");
    let full = ibcmd_1c_text::platform_base64(&block);
    for _ in 0..size / block.len() {
        check(full.as_bytes());
    }
    check(ibcmd_1c_text::platform_base64(&block[..size % block.len()]).as_bytes());
    check(b"}\r\n}");
    assert_eq!(reader.read(&mut [0]).unwrap(), 0);
}

#[test]
fn checked_in_source_tree_bootstraps_and_exports_without_missing_or_extra_files() {
    let manifest = fixture_manifest();
    let fixture = &manifest["fixtures"][0];
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(fixture["provenance"], "hand-authored-clean-room");
    assert_eq!(fixture["contains_application_code"], false);
    let expected_sources = fixture["expected_source_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|path| path.as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(relative_files(&fixture_root()), expected_sources);

    let temp = TempDirectory::new();
    let cf = temp.path().join("configuration.cf");
    let exported = temp.path().join("exported");

    let bootstrap = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap"])
        .arg(fixture_root())
        .arg(&cf)
        .args([
            "--source-version",
            "2.20",
            "--target-profile",
            "platform-8.3.27.1989",
            "--revision",
            "format16",
        ])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        bootstrap.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&bootstrap.stdout),
        String::from_utf8_lossy(&bootstrap.stderr)
    );
    let report: Value = serde_json::from_slice(&bootstrap.stdout).unwrap();
    assert_eq!(report["command"], "bootstrap");
    assert_eq!(report["ok"], true);
    assert_eq!(report["source_files"], 3);
    assert_eq!(report["storage_entries"], 6);

    let inspect = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "inspect"])
        .arg(&cf)
        .args(["--profile", "storage:mssql-config-configsave"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        inspect.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&inspect.stdout),
        String::from_utf8_lossy(&inspect.stderr)
    );
    let report: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    let actual_entries = report["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    let expected_entries = fixture["expected_storage_entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(actual_entries, expected_entries);

    let export = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(&cf)
        .arg(&exported)
        .args([
            "--source-version",
            "2.20",
            "--profile",
            "storage:mssql-config-configsave",
        ])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        export.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let report: Value = serde_json::from_slice(&export.stdout).unwrap();
    assert_eq!(report["command"], "export");
    assert_eq!(report["ok"], true);
    assert_eq!(report["export"]["storage"]["failed"], 0);
    // A CF exports to XML with its `ConfigDumpInfo.xml`, as the platform's own
    // dump does: nothing is missing, and the one file beyond the sources is the
    // version inventory of exactly the objects the CF stores.
    let mut expected_exported = expected_sources.clone();
    expected_exported.push("ConfigDumpInfo.xml".to_owned());
    expected_exported.sort();
    assert_eq!(relative_files(&exported), expected_exported);
    let dump_info = fs::read_to_string(exported.join("ConfigDumpInfo.xml")).unwrap();
    let names = dump_info
        .split("<Metadata name=\"")
        .skip(1)
        .map(|entry| entry.split('"').next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "CommonModule.Portable",
            "CommonModule.Portable.Module",
            "Configuration.BootstrapFixture",
        ],
        "{dump_info}"
    );
}

#[test]
fn configuration_asset_keeps_the_ext_prefix_without_admitting_unknown_assets() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    let cf = temp.path().join("interface.cf");
    let exported = temp.path().join("export");
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage/8.3.27.2214");
    copy_tree(
        &base.join("corpus-client-application-interface/native"),
        &source,
    );
    let invoke = |action: &str, input: &Path, output: &Path| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", action, "--platform", "8.3.27.2214"])
            .arg(input)
            .arg(output)
            .env("PATH", "")
            .output()
            .unwrap()
    };
    let built = invoke("bootstrap", &source, &cf);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let read = invoke("export", &cf, &exported);
    assert!(
        read.status.success(),
        "{}",
        String::from_utf8_lossy(&read.stderr)
    );
    let interface = "Ext/ClientApplicationInterface.xml";
    assert_eq!(
        fs::read(source.join(interface)).unwrap(),
        fs::read(exported.join(interface)).unwrap()
    );

    let blocked = temp.path().join("blocked.cf");
    fs::write(source.join("Ext/Unknown.dat"), b"unknown").unwrap();
    let refused = invoke("bootstrap", &source, &blocked);
    assert!(!refused.status.success());
    let report: Value = serde_json::from_slice(&refused.stderr).unwrap();
    assert_eq!(report["errors"][1]["code"], "unconsumed_source");
    assert_eq!(report["errors"][1]["element"], "Ext/Unknown.dat");
    assert!(!blocked.exists());
}

#[test]
fn unsupported_source_prevents_publication() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    fs::write(source.join("unsupported.dat"), b"must not disappear").unwrap();
    let cf = temp.path().join("blocked.cf");

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap"])
        .arg(&source)
        .arg(&cf)
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["errors"][0]["code"], "bootstrap_compile_failed");
    let guidance = report["errors"][0]["message"].as_str().unwrap();
    assert!(
        guidance.contains("source tree cannot be bootstrapped"),
        "{guidance}"
    );
    assert!(guidance.contains("sources newer than v0.4.0"), "{guidance}");
    assert!(guidance.contains("v0.4.0 lacks"), "{guidance}");
    assert!(
        guidance.contains("ibcmd-rs cf bootstrap --base-free --platform <version>"),
        "{guidance}"
    );
    // The umbrella entry alone never says which rule fired or on which file;
    // the typed entry that follows it must.
    let detail = &report["errors"][1];
    assert_eq!(detail["code"], "unconsumed_source");
    assert_eq!(detail["element"], "unsupported.dat");
    assert!(
        detail["message"]
            .as_str()
            .unwrap()
            .contains("unsupported.dat")
    );
    assert_eq!(report["errors"].as_array().unwrap().len(), 2);
    assert!(report["publication"].is_null());
    assert!(!cf.exists());
}

#[test]
fn export_inventory_manifest_is_excluded_from_construction() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    // A native `config export` tree always carries this file; it is an
    // inventory manifest of the dump, has no CF storage record of its own, and
    // must therefore be excluded from construction rather than parsed as
    // metadata or routed as a source asset.
    fs::write(
        source.join("ConfigDumpInfo.xml"),
        br#"<?xml version="1.0" encoding="UTF-8"?>
<ConfigDumpInfo xmlns="http://v8.1c.ru/8.3/xcf/dumpinfo" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" format="Hierarchical" version="2.20">
  <ConfigVersions>
    <Metadata name="Configuration.BootstrapFixture" id="10000000-0000-4000-8000-000000000001" configVersion="00"/>
  </ConfigVersions>
</ConfigDumpInfo>"#,
    )
    .unwrap();
    let cf = temp.path().join("configuration.cf");

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap"])
        .arg(&source)
        .arg(&cf)
        .args([
            "--source-version",
            "2.20",
            "--target-profile",
            "platform-8.3.27.1989",
        ])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["source_files"], 4);
    assert_eq!(report["metadata_files"], 2);
    assert_eq!(report["asset_files"], 1);
    assert_eq!(report["non_source_files"], 1);
    // Same entry inventory as the manifest-free tree: the excluded file adds
    // nothing to the container.
    assert_eq!(report["storage_entries"], 6);
}

#[test]
fn reserved_manifest_path_holding_metadata_is_rejected_not_skipped() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    fs::write(
        source.join("ConfigDumpInfo.xml"),
        br#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"/>"#,
    )
    .unwrap();
    let cf = temp.path().join("blocked.cf");

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap"])
        .arg(&source)
        .arg(&cf)
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["errors"][1]["code"], "non_source_document_mismatch");
    assert_eq!(report["errors"][1]["element"], "ConfigDumpInfo.xml");
    assert!(!cf.exists());
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        if source_path.is_dir() {
            copy_tree(&source_path, &target_path);
        } else {
            fs::copy(source_path, target_path).unwrap();
        }
    }
}

#[test]
fn bootstrap_ignores_only_root_index_directory_on_both_routes() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    let build = |route: &str, variant: &str| {
        let cf = temp.path().join(format!("{route}-{variant}.cf"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .args(["cf", "bootstrap"])
            .arg(&source)
            .arg(&cf)
            .args(["--platform", "8.3.27"]);
        if route == "free" {
            command.arg("--base-free");
        }
        let result = command.env("PATH", "").output().unwrap();
        assert!(
            result.status.success(),
            "{route} {variant}: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        let exported = cf.with_extension("xml");
        let export = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(&cf)
            .arg(&exported)
            .args(["--platform", "8.3.27"])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            export.status.success(),
            "{}",
            String::from_utf8_lossy(&export.stderr)
        );
        // versions are fresh on each compilation; compare every source payload.
        let files = relative_files(&exported)
            .into_iter()
            .filter(|p| p != "ConfigDumpInfo.xml")
            .map(|p| (fs::read(exported.join(&p)).unwrap(), p))
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 3);
        (
            [
                "source_files",
                "metadata_files",
                "asset_files",
                "non_source_files",
                "storage_entries",
            ]
            .map(|key| report[key].as_u64().unwrap()),
            files,
        )
    };
    let controls = ["regular", "free"].map(|route| build(route, "control"));
    let operational = source.join(".ibcmd");
    fs::create_dir(&operational).unwrap();
    let index = operational.join("index.tsv");
    let mut file = fs::File::create(&index).unwrap();
    use std::io::Write;
    file.write_all(b"index-marker").unwrap();
    file.set_len(42_212_702).unwrap();
    drop(file);
    // The base-free descriptor walk must also prune the directory.
    fs::write(operational.join("state.xml"), b"not metadata").unwrap();
    for (route, control) in ["regular", "free"].into_iter().zip(controls) {
        assert_eq!(build(route, "indexed"), control);
        assert_eq!(fs::metadata(&index).unwrap().len(), 42_212_702);
        let mut head = [0; 12];
        std::io::Read::read_exact(&mut fs::File::open(&index).unwrap(), &mut head).unwrap();
        assert_eq!(&head, b"index-marker");
        assert_eq!(
            fs::read(operational.join("state.xml")).unwrap(),
            b"not metadata"
        );
    }
}

#[test]
fn convert_keeps_its_complete_xml_inventory() {
    let temp = TempDirectory::new();
    let source = temp.path().join("source");
    copy_tree(&fixture_root(), &source);
    fs::create_dir(source.join(".ibcmd")).unwrap();
    fs::write(source.join(".ibcmd/state.xml"), "<state/>").unwrap();
    let cf = temp.path().join("converted.cf");
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .arg("convert")
        .arg(source)
        .arg(&cf)
        .args([
            "--source-format",
            "xml",
            "--target-format",
            "cf",
            "--source-profile",
            "xml-2.20",
            "--target-profile",
            "platform-8.3.27.1989",
        ])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(report["output_published"], false);
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.cf-base-free-compile-failed"
    );
    assert!(
        report["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("state.xml")
    );
    assert!(!cf.exists());
}

#[path = "common/catalog_source.rs"]
mod catalog_source;

#[test]
fn catalog_zero_with_description_is_not_missing() {
    const BUILD: &str = "8.3.27.2214";
    const CATALOG: &str = "CovCodeLength_0__InputByStringDescription";
    let temp = TempDirectory::new();
    let source = temp.path().join("input");
    let out = temp.path().join("out.cf");
    let after = temp.path().join("after");
    let file = format!("Catalogs/{CATALOG}.xml");
    let original = catalog_source::write(&source, BUILD, CATALOG);
    assert!(original.contains("StandardAttribute.Description</xr:Field>"));
    assert!(!original.contains("StandardAttribute.Code</xr:Field>"));
    let create = || {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args([
                "--telemetry",
                "cf",
                "bootstrap",
                "--base-free",
                "--platform",
                BUILD,
            ])
            .arg(&source)
            .arg(&out)
            .output()
            .unwrap()
    };
    for (field, value) in [
        ("CodeLength", "0"),
        ("LevelCount", "2"),
        ("CheckUnique", "true"),
        ("Autonumbering", "true"),
    ] {
        let tag = format!("<{field}>{value}</{field}>");
        assert!(original.contains(&tag));
        for replacement in [String::new(), format!("<{field}/>")] {
            fs::write(source.join(&file), original.replace(&tag, &replacement)).unwrap();
            let refused = create();
            assert!(!refused.status.success() && !out.exists(), "{field}");
        }
    }
    fs::write(source.join(&file), original).unwrap();
    let created = create();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let exported = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["--telemetry", "cf", "export", "--platform", BUILD])
        .arg(&out)
        .arg(&after)
        .output()
        .unwrap();
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    fs::remove_file(after.join("ConfigDumpInfo.xml")).unwrap();
    assert_eq!(relative_files(&source), relative_files(&after));
    for path in relative_files(&source) {
        assert!(
            fs::read(source.join(&path)).unwrap() == fs::read(after.join(&path)).unwrap(),
            "{path}"
        );
    }
}

#[test]
fn unstamped_empty_help_is_audited_but_native_base_free_import_omits_it() {
    use ibcmd_rs::mssql::{EmptyStageAuditOptions, audit_empty_stage};

    let temp = TempDirectory::new();
    let source = temp.path().join("input");
    let catalog = "CovCodeLength_0__InputByStringDescription";
    let xml = catalog_source::write(&source, "8.3.27.2214", catalog);
    let owner = xml
        .split_once("<Catalog uuid=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let id = format!("{owner}.1");
    fs::write(
        source.join("ConfigDumpInfo.xml"),
        format!(
            r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
<Metadata name="Catalog.{catalog}.Help" id="{id}"/>
</ConfigVersions></ConfigDumpInfo>"#
        ),
    )
    .unwrap();
    let stored = temp.path().join("rows");
    fs::create_dir(&stored).unwrap();
    fs::write(stored.join(format!("{id}__part0.txt")), "\u{feff}{5,0,0}").unwrap();
    let audit = audit_empty_stage(
        &source,
        &stored,
        Some("2.20"),
        &EmptyStageAuditOptions {
            max_samples: 0,
            diff_dir: None,
            manifest: None,
            rows_out: None,
        },
    )
    .unwrap();
    assert_eq!(audit.by_family["stub"].identical, 1);

    let cf = temp.path().join("out.cf");
    let after = temp.path().join("after");
    for (command, input, output) in [("bootstrap", &source, &cf), ("export", &cf, &after)] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["cf", command, "--platform", "8.3.27.2214"]);
        if command == "bootstrap" {
            cmd.arg("--base-free");
        }
        let result = cmd.arg(input).arg(output).output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    let info = fs::read_to_string(after.join("ConfigDumpInfo.xml")).unwrap();
    assert!(info.contains(owner) && !info.contains(&id));
}
