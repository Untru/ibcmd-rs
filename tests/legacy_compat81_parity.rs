//! Clean-room regression witnesses for historical 8.1/8.2-compatibility
//! configurations (`Version8_1`, mixed-case `1Cv8.1CD` system tables, 2-tuple
//! `root`, non-first `""` in `versions`, MOXCEL rev 1, MXL Absolute `<font>`
//! without `scale`, `Configuration/Content`, `DataLockControlMode=Automatic`,
//! `ObjectAutonumerationMode=AutoFree`, `ChartOfAccounts` `Predefined.xml`,
//! and `Subsystem` first-apply).
//!
//! Every fixture exercised here is 100% synthetic (`CovLegacy*`) and natively
//! proven on installed 1C:Enterprise 8.3.27.2214 and 8.5.1.1529. As each gap
//! is fixed toward 100% parity with native `ibcmd` / 1C:EDT, replace the
//! corresponding known-gap assertion with a byte-for-byte parity assertion.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;

use crate::common;

fn fixtures_root() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures");
    assert!(
        root.join("corpus-index.json").is_file(),
        "1c-fixtures is missing; run git submodule update --init --recursive"
    );
    root
}

fn file_ib_fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase")
}

fn decode_base64(source: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0_u32, 0_u8);
    for &byte in source {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => panic!("invalid Base64 byte 0x{byte:02x}"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
            buffer &= (1_u32 << bits) - 1;
        }
    }
    output
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path);
        } else {
            fs::copy(&src_path, &dst_path).unwrap();
        }
    }
}

fn ibcmd_rs() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
}

#[test]
fn legacy_compat81_file_infobase_mixed_case_config_table_parity() {
    let scratch = common::temp_dir("legacy-compat81-1cd");
    let gz_path = file_ib_fixtures_root().join("compat81-mixed-case.1CD.gz");
    assert!(gz_path.is_file(), "missing {}", gz_path.display());

    let ib_dir = scratch.join("ib");
    fs::create_dir_all(&ib_dir).unwrap();
    let mut decoder = GzDecoder::new(fs::File::open(&gz_path).unwrap());
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).unwrap();
    fs::write(ib_dir.join("1Cv8.1CD"), &raw).unwrap();

    // Verify the fixture itself contains mixed-case `Config` / `ConfigSave` tables.
    let catalog = ibcmd_filedb::catalog_from_image(raw).unwrap();
    assert!(
        catalog.iter().any(|t| t.name == "Config"),
        "fixture must contain mixed-case Config table"
    );
    assert!(
        catalog.iter().any(|t| t.name == "ConfigSave"),
        "fixture must contain mixed-case ConfigSave table"
    );

    // #929 fixed: FileDb resolves mixed-case single-part Config/ConfigSave/Params/Files
    // and `infobase config save` produces a complete .cf from the mixed-case 1Cv8.1CD.
    let mut db = ibcmd_filedb::FileDb::open(&ib_dir).unwrap();
    for table in ["CONFIG", "CONFIGSAVE", "PARAMS", "FILES"] {
        let rows = db.config_rows(table).unwrap();
        assert_eq!(db.verify_index(table).unwrap(), rows.len(), "{table}");
    }
    drop(db);

    let saved_cf = scratch.join("saved.cf");
    let save = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "save",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&saved_cf)
        .output()
        .unwrap();
    assert!(
        save.status.success(),
        "config save on mixed-case 1CD failed: stdout={} stderr={}",
        String::from_utf8_lossy(&save.stdout),
        String::from_utf8_lossy(&save.stderr)
    );
    assert!(saved_cf.is_file() && fs::metadata(&saved_cf).unwrap().len() > 0);

    // #929/#930/#931 fixed: `config export` now reads mixed-case single-part `Config`,
    // exports `CovLegacyMxl/Ext/Template.xml` byte-for-byte identical to native 8.3.27,
    // and no longer fails on table lookup or layout. (Configuration itself still hits #932.)
    let out_xml = scratch.join("out-xml");
    let out = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "export",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&out_xml)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("В базе нет таблицы CONFIG")
            && !stderr.contains("устроена не как таблицы конфигурации"),
        "mixed-case single-part Config table regression: {stderr}"
    );
    let exported_mxl = out_xml.join("CommonTemplates/CovLegacyMxl/Ext/Template.xml");
    assert!(
        exported_mxl.is_file(),
        "expected exported CovLegacyMxl/Ext/Template.xml from mixed-case 1CD, stderr:\n{stderr}"
    );
    let native_mxl = file_ib_fixtures_root()
        .join("compat81-mixed-case-xml/CommonTemplates/CovLegacyMxl/Ext/Template.xml");
    assert_eq!(
        fs::read(&exported_mxl).unwrap(),
        fs::read(&native_mxl).unwrap(),
        "CovLegacyMxl/Ext/Template.xml must match native 8.3.27 byte-for-byte"
    );
}

#[test]
fn legacy_cf_v81_envelope_root_2tuple_and_moxcel_rev1_parity() {
    let scratch = common::temp_dir("legacy-cf-v81-envelope");
    fs::create_dir_all(&*scratch).unwrap();
    let set_dir = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-cf-v81-envelope");
    let cf_path = scratch.join("legacy-envelope.cf");
    fs::write(
        &cf_path,
        decode_base64(&fs::read(set_dir.join("configuration.cf.b64")).unwrap()),
    )
    .unwrap();

    // 1. #930 fixed: config load accepts 2-tuple root `{2,<uuid>}` and field 26 = 1 (Version8_1).
    let ib_dir = scratch.join("ib");
    let create = ibcmd_rs()
        .args([
            "infobase",
            "create",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
            "--locale=ru_RU",
        ])
        .output()
        .unwrap();
    assert!(create.status.success(), "create failed: {:?}", create);

    let load = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "load",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&cf_path)
        .output()
        .unwrap();
    assert!(
        load.status.success(),
        "2-tuple root + Version8_1 CF load failed: stdout={} stderr={}",
        String::from_utf8_lossy(&load.stdout),
        String::from_utf8_lossy(&load.stderr)
    );
    let mut db = ibcmd_filedb::FileDb::open(&ib_dir).unwrap();
    let staged = db.config_rows("CONFIGSAVE").unwrap();
    assert!(staged.iter().any(|r| r.file_name == "root"));
    assert!(staged.iter().any(|r| r.file_name == "version"));
    assert!(staged.iter().any(|r| r.file_name == "versions"));
    drop(db);

    // 2. #931 fixed: cf export decodes clean-room MOXCEL rev 1 (`{8,1,1,{"ru","ru",1,2,...}}`)
    //    and writes `CovLegacyMxl/Ext/Template.xml` byte-for-byte identical to native 8.3.27.
    let out_dir = scratch.join("cf-out");
    let exp = ibcmd_rs()
        .args(["cf", "export", "--platform=8.3.27.2214"])
        .arg(&cf_path)
        .arg(&out_dir)
        .output()
        .unwrap();
    let exp_out = format!(
        "{}\n{}",
        String::from_utf8_lossy(&exp.stdout),
        String::from_utf8_lossy(&exp.stderr)
    );
    assert!(
        !exp_out.contains("MOXCEL language descriptor has an unknown layout")
            && !exp_out.contains("configuration root has an unknown shape"),
        "MOXCEL rev 1 / 2-tuple root regression: {exp_out}"
    );
    let exported_mxl = out_dir.join("CommonTemplates/CovLegacyMxl/Ext/Template.xml");
    assert!(
        exported_mxl.is_file(),
        "expected exported MOXCEL rev 1 template at {}, output was:\n{exp_out}",
        exported_mxl.display()
    );
    let native_mxl = set_dir.join("native/CommonTemplates/CovLegacyMxl/Ext/Template.xml");
    assert_eq!(
        fs::read(&exported_mxl).unwrap(),
        fs::read(&native_mxl).unwrap(),
        "MOXCEL rev 1 export must match native 8.3.27 byte-for-byte"
    );
}

#[test]
fn legacy_compat81_xml_to_cf_and_edt_convert_gaps() {
    let scratch = common::temp_dir("legacy-compat81-xml-edt");
    fs::create_dir_all(&*scratch).unwrap();
    let set_dir = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration");
    let native_xml = set_dir.join("native");

    // 1. Direct XML -> CF rejects `<CompatibilityMode>Version8_1</CompatibilityMode>`.
    let cf_out1 = scratch.join("out1.cf");
    let imp1 = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "import",
            &format!("--out={}", cf_out1.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&native_xml)
        .output()
        .unwrap();
    assert!(!imp1.status.success());
    let err1 = String::from_utf8_lossy(&imp1.stderr);
    assert!(
        err1.contains("Version8_1") && err1.contains("VersionX_Y_Z"),
        "unexpected XML->CF stderr: {err1}"
    );

    // 2. With CompatibilityMode bumped to Version8_3_27, remaining gaps surface:
    //    MXL `<font kind="Absolute"/>` without `scale` AND `<Content>` (3 children).
    let patched_xml = scratch.join("xml-compat8327");
    copy_dir_all(&native_xml, &patched_xml);
    let cfg_path = patched_xml.join("Configuration.xml");
    let cfg_text = fs::read_to_string(&cfg_path).unwrap().replace(
        "<CompatibilityMode>Version8_1</CompatibilityMode>",
        "<CompatibilityMode>Version8_3_27</CompatibilityMode>",
    );
    fs::write(&cfg_path, cfg_text).unwrap();

    let cf_out2 = scratch.join("out2.cf");
    let imp2 = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "import",
            &format!("--out={}", cf_out2.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&patched_xml)
        .output()
        .unwrap();
    assert!(!imp2.status.success());
    let err2 = String::from_utf8_lossy(&imp2.stderr);
    // #931 fixed: Absolute <font> without `scale` now compiles cleanly.
    assert!(
        !err2.contains("an Absolute <font> leaves a member unspelled"),
        "Absolute <font> without scale regression: {err2}"
    );
    // #932 remaining gap: Configuration <Content> is still refused.
    assert!(
        err2.contains("Configuration <Content>"),
        "expected Configuration <Content> error, got: {err2}"
    );

    // 3. XML -> EDT convert blocks on `Configuration/Properties/Content/Item`.
    let edt_out = scratch.join("edt-out");
    let conv = ibcmd_rs()
        .args([
            "convert",
            native_xml.to_str().unwrap(),
            edt_out.to_str().unwrap(),
            "--source-format",
            "xml",
            "--target-format",
            "edt",
            "--source-profile",
            "xml-2.20",
            "--target-profile",
            "edt-2025.2.3-xml-2.20",
        ])
        .output()
        .unwrap();
    assert!(!conv.status.success());
    let conv_out = format!(
        "{}\n{}",
        String::from_utf8_lossy(&conv.stdout),
        String::from_utf8_lossy(&conv.stderr)
    );
    assert!(
        conv_out.contains("Configuration/Properties/Content/Item"),
        "expected Configuration/Properties/Content/Item refusal, got: {conv_out}"
    );
}

#[test]
fn legacy_compat81_cf_load_and_apply_subsystem_gap() {
    let scratch = common::temp_dir("legacy-compat81-load-apply");
    fs::create_dir_all(&*scratch).unwrap();
    let set_dir = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration");
    let cf_path = scratch.join("compat81.cf");
    fs::write(
        &cf_path,
        decode_base64(&fs::read(set_dir.join("configuration.cf.b64")).unwrap()),
    )
    .unwrap();

    let ib_dir = scratch.join("ib");
    let create = ibcmd_rs()
        .args([
            "infobase",
            "create",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
            "--locale=ru_RU",
        ])
        .output()
        .unwrap();
    assert!(create.status.success());

    // #930 fixed: config load now accepts CompatibilityMode=Version8_1 (field 26 = 1).
    let load = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "load",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&cf_path)
        .output()
        .unwrap();
    assert!(
        load.status.success(),
        "Version8_1 CF load failed: stdout={} stderr={}",
        String::from_utf8_lossy(&load.stdout),
        String::from_utf8_lossy(&load.stderr)
    );

    // #934 fixed: Subsystem is admitted in first-apply scope; CovLegacyCompat81
    // now advances past Subsystem to the next unimplemented scope gap (nested Form / ChartOfAccounts).
    let apply = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "apply",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
            "--force",
        ])
        .output()
        .unwrap();
    assert!(
        !apply.status.success(),
        "if config apply now succeeds on CovLegacyCompat81, flip to native parity check!"
    );
    let apply_out = format!(
        "{}\n{}",
        String::from_utf8_lossy(&apply.stdout),
        String::from_utf8_lossy(&apply.stderr)
    );
    assert!(
        !apply_out.contains("Subsystem"),
        "Subsystem should no longer be refused in config apply output, got:\n{apply_out}"
    );
    assert!(
        apply_out.contains("nested metadata") || apply_out.contains("ChartOfAccounts"),
        "expected next unimplemented scope refusal in config apply output, got:\n{apply_out}"
    );
}

#[test]
fn legacy_coverage_records_versions_nonfirst_and_5section_exist() {
    let records = fixtures_root().join("coverage-records");
    let versions = fs::read_to_string(records.join("legacy-versions-nonfirst-gen.txt")).unwrap();
    let trimmed = versions.trim_start_matches('\u{feff}');
    assert!(
        !trimmed.starts_with("{1,14,\"\","),
        "legacy-versions-nonfirst-gen.txt must place \"\" after the first pair"
    );
    assert!(
        trimmed.contains(",\"\","),
        "legacy-versions-nonfirst-gen.txt must contain the empty generation key"
    );
    // #930 fixed: non-first `""` generation header parses cleanly.
    let parsed =
        ibcmd_restructure::configuration_service::parse_versions_plain(versions.as_bytes())
            .unwrap();
    assert_eq!(parsed.entries.len(), 13);

    let cfg5 = fs::read_to_string(records.join("legacy-configuration-5section.txt")).unwrap();
    assert!(
        cfg5.trim_start_matches('\u{feff}').starts_with("{2,1,"),
        "legacy-configuration-5section.txt must start with Configuration header"
    );
}
