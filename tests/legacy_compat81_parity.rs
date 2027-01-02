//! Clean-room regression witnesses for historical 8.1/8.2-compatibility
//! configurations (`Version8_1`, mixed-case `1Cv8.1CD` system tables, 2-tuple
//! `root`, non-first `""` in `versions`, MOXCEL rev 1, MXL Absolute `<font>`
//! without `scale`, `Configuration/Content`, `DataLockControlMode=Automatic`,
//! `ObjectAutonumerationMode=AutoFree`, `ChartOfAccounts` `Predefined.xml`,
//! and `Subsystem` first-apply).
//!
//! Every fixture exercised here is 100% synthetic (`CovLegacy*`) and natively
//! proven on 1C:Enterprise 8.3.27.2214, 8.5.1.1529 or 8.5.4.2072. As each gap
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
    let exported_cfg = out_xml.join("Configuration.xml");
    assert!(
        exported_cfg.is_file(),
        "expected exported Configuration.xml from mixed-case 1CD, stderr:\n{stderr}"
    );
    let native_cfg = file_ib_fixtures_root().join("compat81-mixed-case-xml/Configuration.xml");
    assert_eq!(
        fs::read(&exported_cfg).unwrap(),
        fs::read(&native_cfg).unwrap(),
        "Configuration.xml with Automatic/AutoFree/Content must match native 8.3.27 byte-for-byte"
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
fn legacy_compat81_xml_to_cf_and_edt_conversion() {
    let scratch = common::temp_dir("legacy-compat81-xml-edt");
    fs::create_dir_all(&*scratch).unwrap();
    let set_dir = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration");
    let native_xml = set_dir.join("native");

    // The packed 8.1 code must not change the platform edition on readback.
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
    assert!(
        imp1.status.success(),
        "{}",
        String::from_utf8_lossy(&imp1.stderr)
    );
    let restored_81 = scratch.join("restored81");
    let export = crate::common::export(&cf_out1, &restored_81);
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let restored_files = crate::common::files(&restored_81);
    for (name, bytes) in crate::common::files(&native_xml) {
        if name != "ConfigDumpInfo.xml" {
            assert!(restored_files.get(&name) == Some(&bytes), "{name} differs");
        }
    }

    // 2. Raising CompatibilityMode to 8.3.27 makes both modes match the edition.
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
    assert!(
        imp2.status.success(),
        "{}",
        String::from_utf8_lossy(&imp2.stderr)
    );
    let restored = scratch.join("restored8327");
    let export = crate::common::export(&cf_out2, &restored);
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    // Native 8.3.27.2214 writes scale="100" for an Absolute font in
    // Version8_3_27 even when the imported XML omitted the attribute.
    let mut expected = common::files(&patched_xml);
    // Native export keeps the references in storage but emits empty Content
    // when both modes match. Step 1 still compares all three references.
    let config = expected.get_mut("Configuration.xml").unwrap();
    let xml = std::str::from_utf8(config).unwrap();
    let (before, rest) = xml.split_once("<Content>").unwrap();
    let (items, after) = rest.split_once("</Content>").unwrap();
    assert_eq!(items.matches("<xr:Item ").count(), 3);
    *config = format!("{before}<Content/>{after}").into_bytes();
    let template = expected
        .get_mut("CommonTemplates/CovLegacyMxl/Ext/Template.xml")
        .unwrap();
    let xml = std::str::from_utf8(template).unwrap();
    let implicit = r#"kind="Absolute"/>"#;
    assert_eq!(xml.matches(implicit).count(), 1);
    *template = xml
        .replace(implicit, r#"kind="Absolute" scale="100"/>"#)
        .into_bytes();
    let mut actual = common::files(&restored);
    expected.remove("ConfigDumpInfo.xml");
    actual.remove("ConfigDumpInfo.xml");
    assert!(expected.keys().eq(actual.keys()), "file sets differ");
    for (name, bytes) in expected {
        assert!(actual.get(&name) == Some(&bytes), "{name} differs");
    }

    // 3. XML -> EDT convert no longer blocks on `Configuration/Properties/Content/Item`.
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
    let conv_out = format!(
        "{}\n{}",
        String::from_utf8_lossy(&conv.stdout),
        String::from_utf8_lossy(&conv.stderr)
    );
    assert!(
        !conv_out.contains("Configuration/Properties/Content/Item"),
        "Configuration/Properties/Content/Item regression: {conv_out}"
    );
}

#[test]
fn configuration_content_lock_mode_and_autonumeration_round_trip_8327_and_851() {
    let scratch = common::temp_dir("cfg-content-lock-autonum-8327-851");
    fs::create_dir_all(&*scratch).unwrap();
    let tiny_src = file_ib_fixtures_root().join("tiny-source");
    let content_block = "<Content>\r\n\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">CommonModule.ФайловаяБазаПроверка</xr:Item>\r\n\t\t\t</Content>";

    for (tag, platform, compat, xml_ver, edt_profile) in [
        (
            "8327",
            "8.3.27.2214",
            "Version8_3_27",
            "2.20",
            "edt-2025.2.3-xml-2.20",
        ),
        (
            "851",
            "8.5.1.1529",
            "Version8_5_1",
            "2.21",
            "edt-2025.2.3-xml-2.21",
        ),
    ] {
        let src_dir = scratch.join(format!("src-{tag}"));
        copy_dir_all(&tiny_src, &src_dir);
        let cfg_path = src_dir.join("Configuration.xml");
        let mut cfg = fs::read_to_string(&cfg_path)
            .unwrap()
            .replace("version=\"2.21\"", &format!("version=\"{xml_ver}\""))
            .replace(
                "<CompatibilityMode>Version8_5_1</CompatibilityMode>",
                &format!("<CompatibilityMode>{compat}</CompatibilityMode>"),
            )
            .replace(
                "<ConfigurationExtensionCompatibilityMode>Version8_5_1</ConfigurationExtensionCompatibilityMode>",
                &format!("<ConfigurationExtensionCompatibilityMode>{compat}</ConfigurationExtensionCompatibilityMode>"),
            )
            .replace(
                "<DataLockControlMode>Managed</DataLockControlMode>",
                "<DataLockControlMode>Automatic</DataLockControlMode>",
            )
            .replace(
                "<ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode>",
                "<ObjectAutonumerationMode>AutoFree</ObjectAutonumerationMode>",
            )
            .replace("<Content/>", content_block);
        if xml_ver == "2.20" {
            let v221_only = [
                "AuxiliaryReportForm",
                "AuxiliaryReportVariantForm",
                "AuxiliaryReportSettingsForm",
                "AuxiliaryDynamicListSettingsForm",
                "AuxiliaryDataHistoryChangeHistoryForm",
                "AuxiliaryDataHistoryVersionDataForm",
                "AuxiliaryDataHistoryVersionDifferencesForm",
                "AuxiliaryCollaborationSystemUsersChoiceForm",
                "MainClientApplicationWindowInterfaceVariant",
                "ClientApplicationTheme",
                "ClientApplicationWindowsOpenVariant",
                "Caption",
                "ShortCaption",
                "Version85InterfaceMigrationMode",
            ];
            cfg = cfg
                .replace(
                    " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                    "",
                )
                .split_inclusive('\n')
                .filter(|line| {
                    !v221_only
                        .iter()
                        .any(|tag_name| line.contains(&format!("<{tag_name}")))
                })
                .collect();
            for rel in [
                "CommonModules/ФайловаяБазаПроверка.xml",
                "Languages/English.xml",
            ] {
                let p = src_dir.join(rel);
                let text = fs::read_to_string(&p)
                    .unwrap()
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    )
                    .replace("version=\"2.21\"", "version=\"2.20\"");
                fs::write(&p, text).unwrap();
            }
        }
        fs::write(&cfg_path, &cfg).unwrap();

        // 1. XML -> CF -> XML round-trip (Automatic + AutoFree + non-empty Content).
        let cf_path = scratch.join(format!("{tag}.cf"));
        let imp = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "import",
                &format!("--out={}", cf_path.display()),
                &format!("--platform={platform}"),
            ])
            .arg(&src_dir)
            .output()
            .unwrap();
        assert!(
            imp.status.success(),
            "[{tag}] XML->CF failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&imp.stdout),
            String::from_utf8_lossy(&imp.stderr)
        );
        let cf_exp_dir = scratch.join(format!("cf-exp-{tag}"));
        let exp = ibcmd_rs()
            .args(["cf", "export", &format!("--platform={platform}")])
            .arg(&cf_path)
            .arg(&cf_exp_dir)
            .output()
            .unwrap();
        assert!(
            exp.status.success(),
            "[{tag}] CF->XML failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&exp.stdout),
            String::from_utf8_lossy(&exp.stderr)
        );
        let exported_cfg = fs::read_to_string(cf_exp_dir.join("Configuration.xml")).unwrap();
        assert!(
            exported_cfg.contains("<DataLockControlMode>Automatic</DataLockControlMode>"),
            "[{tag}] missing Automatic in CF->XML"
        );
        assert!(
            exported_cfg.contains("<ObjectAutonumerationMode>AutoFree</ObjectAutonumerationMode>"),
            "[{tag}] missing AutoFree in CF->XML"
        );
        assert!(
            exported_cfg.contains("<Content/>") && !exported_cfg.contains("<Content>"),
            "[{tag}] expected empty Content in CF->XML for matching compatibility modes"
        );

        // 2. XML -> CF -> XML with AutomaticAndManaged.
        let src_both = scratch.join(format!("src-{tag}-both"));
        copy_dir_all(&src_dir, &src_both);
        let cfg_both = fs::read_to_string(src_both.join("Configuration.xml"))
            .unwrap()
            .replace(
                "<DataLockControlMode>Automatic</DataLockControlMode>",
                "<DataLockControlMode>AutomaticAndManaged</DataLockControlMode>",
            );
        fs::write(src_both.join("Configuration.xml"), cfg_both).unwrap();
        let cf_both = scratch.join(format!("{tag}-both.cf"));
        let imp_both = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "import",
                &format!("--out={}", cf_both.display()),
                &format!("--platform={platform}"),
            ])
            .arg(&src_both)
            .output()
            .unwrap();
        assert!(
            imp_both.status.success(),
            "[{tag}] AutomaticAndManaged XML->CF failed: {}",
            String::from_utf8_lossy(&imp_both.stderr)
        );
        let cf_both_exp = scratch.join(format!("cf-exp-{tag}-both"));
        let exp_both = ibcmd_rs()
            .args(["cf", "export", &format!("--platform={platform}")])
            .arg(&cf_both)
            .arg(&cf_both_exp)
            .output()
            .unwrap();
        assert!(exp_both.status.success());
        assert!(
            fs::read_to_string(cf_both_exp.join("Configuration.xml"))
                .unwrap()
                .contains("<DataLockControlMode>AutomaticAndManaged</DataLockControlMode>"),
            "[{tag}] missing AutomaticAndManaged in CF->XML"
        );

        // 3. XML -> EDT -> XML round-trip (Content + EDT implicit defaults Automatic/AutoFree).
        let edt_dir = scratch.join(format!("edt-{tag}"));
        let to_edt = ibcmd_rs()
            .args([
                "convert",
                src_dir.to_str().unwrap(),
                edt_dir.to_str().unwrap(),
                "--source-format",
                "xml",
                "--target-format",
                "edt",
                "--source-profile",
                &format!("xml-{xml_ver}"),
                "--target-profile",
                edt_profile,
            ])
            .output()
            .unwrap();
        assert!(
            to_edt.status.success(),
            "[{tag}] XML->EDT failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&to_edt.stdout),
            String::from_utf8_lossy(&to_edt.stderr)
        );
        let mdo = fs::read_to_string(edt_dir.join("src/Configuration/Configuration.mdo")).unwrap();
        assert!(
            mdo.contains("<content>CommonModule.ФайловаяБазаПроверка</content>"),
            "[{tag}] missing <content> in Configuration.mdo:\n{mdo}"
        );
        assert!(
            !mdo.contains("<dataLockControlMode>") && !mdo.contains("<objectAutonumerationMode>"),
            "[{tag}] EDT implicit defaults Automatic/AutoFree should be omitted:\n{mdo}"
        );

        let xml_back = scratch.join(format!("xml-back-{tag}"));
        let to_xml = ibcmd_rs()
            .args([
                "convert",
                edt_dir.to_str().unwrap(),
                xml_back.to_str().unwrap(),
                "--source-format",
                "edt",
                "--target-format",
                "xml",
                "--source-profile",
                edt_profile,
                "--target-profile",
                &format!("xml-{xml_ver}"),
            ])
            .output()
            .unwrap();
        assert!(
            to_xml.status.success(),
            "[{tag}] EDT->XML failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&to_xml.stdout),
            String::from_utf8_lossy(&to_xml.stderr)
        );
        let round_cfg = fs::read_to_string(xml_back.join("Configuration.xml")).unwrap();
        assert!(
            round_cfg.contains("<DataLockControlMode>Automatic</DataLockControlMode>"),
            "[{tag}] EDT->XML did not restore Automatic"
        );
        assert!(
            round_cfg.contains("<ObjectAutonumerationMode>AutoFree</ObjectAutonumerationMode>"),
            "[{tag}] EDT->XML did not restore AutoFree"
        );
        assert!(
            round_cfg.contains(
                "<xr:Item xsi:type=\"xr:MDObjectRef\">CommonModule.ФайловаяБазаПроверка</xr:Item>"
            ),
            "[{tag}] EDT->XML did not restore Content item"
        );
    }
}

#[test]
fn legacy_compat81_cf_load_and_apply_preserves_active_configuration() {
    for build in ["8.3.27.2214", "8.5.1.1529"] {
        let scratch = common::temp_dir("legacy-compat81-load-apply");
        fs::create_dir_all(&*scratch).unwrap();
        let set_dir = fixtures_root()
            .join("coverage")
            .join(build)
            .join("corpus-legacy-compat81-configuration");
        let input = scratch.join("compat81.cf");
        fs::write(
            &input,
            decode_base64(&fs::read(set_dir.join("configuration.cf.b64")).unwrap()),
        )
        .unwrap();

        let db = format!("--db-path={}", scratch.join("ib").display());
        let platform = format!("--platform={build}");
        let run = |command: &mut Command| {
            let result = command.arg(&platform).arg("--no-prompt").output().unwrap();
            assert!(
                result.status.success(),
                "[{build}] {command:?} failed\n{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        };
        run(ibcmd_rs().args(["infobase", "create", &db, "--locale=ru_RU"]));
        run(ibcmd_rs()
            .args(["infobase", "config", "load", &db])
            .arg(&input));
        run(ibcmd_rs().args(["infobase", "config", "apply", &db, "--force"]));

        // Read the active configuration explicitly so an unapplied staged
        // copy cannot stand in for successful publication.
        let active = scratch.join("active.cf");
        run(ibcmd_rs()
            .args(["infobase", "config", "save", "--db", &db])
            .arg(&active));
        let restored = scratch.join("restored");
        run(ibcmd_rs()
            .args(["cf", "export"])
            .arg(&active)
            .arg(&restored));
        let expected = common::files(&set_dir.join("native"));
        let mut actual = common::files(&restored);
        assert!(expected.contains_key("Configuration.xml"));
        if !expected.contains_key("ConfigDumpInfo.xml") {
            actual.remove("ConfigDumpInfo.xml");
        }
        assert_eq!(
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{build}"
        );
        for (path, bytes) in expected {
            assert!(actual[&path] == bytes, "[{build}] changed file {path}");
        }
    }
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

fn file_854_fixture() -> PathBuf {
    fixtures_root().join("coverage-records/platform-854")
}

fn file_854_cf(scratch: &Path) -> PathBuf {
    let path = scratch.join("modern.cf");
    let encoded = fs::read(file_854_fixture().join("modern.cf.b64")).unwrap();
    fs::write(&path, decode_base64(&encoded)).unwrap();
    path
}

#[test]
fn format_only_build_stages_supported_xml_and_cf_in_the_object_store() {
    use ibcmd_filedb::{ConfigHead, FileDb};

    let scratch = common::Scratch::new("file-854-format-only");
    for (op, input) in [
        ("import", file_854_fixture().join("xml")),
        ("load", file_854_cf(&scratch)),
    ] {
        let db = scratch.join(op);
        common::empty_854(&db, "ru");
        let result = ibcmd_rs()
            .args([
                "infobase",
                "config",
                op,
                "--platform=8.5.4.2145",
                "--no-prompt",
            ])
            .arg(format!("--db-path={}", db.display()))
            .arg(input)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let message = String::from_utf8_lossy(&result.stderr);
        assert_eq!(message.matches("штатный ibcmd").count(), 1, "{message}");
        let mut reader = FileDb::open(&db).unwrap();
        let main = reader
            .object_configuration(ConfigHead::Main)
            .unwrap()
            .unwrap();
        assert!(main.pending && !main.rows.is_empty());
        let active = reader
            .object_configuration(ConfigHead::Database)
            .unwrap()
            .unwrap();
        assert!(active.rows.is_empty());
        assert!(reader.config_rows("CONFIG").unwrap().is_empty());
    }
}

#[test]
fn file_854_native_first_publication_and_legacy_refusal() {
    check_file_854_publication(false);
}

#[test]
fn file_854_configured_without_platform_flag() {
    check_file_854_publication(true);
}

fn check_file_854_publication(configured: bool) {
    use ibcmd_filedb::{Cell, FileDb};
    let scratch = common::temp_dir(if configured {
        "file-854-env"
    } else {
        "file-854"
    });
    fs::create_dir_all(&*scratch).unwrap();
    let fixture = file_854_fixture();
    let db_dir = scratch.join("ib");
    let db = format!("--db-path={}", db_dir.display());
    let select = |cmd: &mut Command| {
        if configured {
            cmd.env("IBCMD_RS_PLATFORM", "8.5.4.2072");
        } else {
            cmd.arg("--platform=8.5.4.2072");
        }
        cmd.arg("--no-prompt").output().unwrap()
    };
    let run = |cmd: &mut Command| {
        let o = select(cmd);
        assert!(
            o.status.success(),
            "{cmd:?} failed {}",
            String::from_utf8_lossy(&o.stderr)
        );
    };
    run(ibcmd_rs().args(["infobase", "create", &db, "--locale=ru_RU"]));
    let legacy = scratch.join("old.cf");
    let seed = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration");
    fs::write(
        &legacy,
        decode_base64(&fs::read(seed.join("configuration.cf.b64")).unwrap()),
    )
    .unwrap();
    let file = db_dir.join("1Cv8.1CD");
    let before = fs::read(&file).unwrap();
    let refused = select(
        ibcmd_rs()
            .args(["infobase", "config", "load", &db])
            .arg(&legacy),
    );
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("Несоответствие режима совместимости"),
        "{refused:?}"
    );
    assert!(before == fs::read(file).unwrap());
    run(ibcmd_rs()
        .args(["infobase", "config", "load", &db])
        .arg(file_854_cf(&scratch)));
    {
        let mut reader = FileDb::open(&db_dir).unwrap();
        let main = reader
            .object_configuration(ibcmd_filedb::ConfigHead::Main)
            .unwrap()
            .unwrap();
        assert!(main.pending && main.blob_versions.is_none());
        assert!(reader.config_rows("CONFIG").unwrap().is_empty());
        let marker = reader.config_rows("CONFIGSAVE").unwrap();
        assert_eq!(marker.len(), 1);
        assert_eq!(marker[0].file_name, "version");
        let version =
            ibcmd_restructure::configuration_service::inflate_complete_row(&marker[0].binary)
                .unwrap();
        assert_eq!(
            ibcmd_restructure::configuration_service::parse_version_plain(&version)
                .unwrap()
                .compatibility,
            80504
        );
    }
    let prepared = scratch.join("prepared");
    run(ibcmd_rs()
        .args(["infobase", "config", "export", &db])
        .arg(&prepared));
    assert!(common::files(&prepared) == common::files(&fixture.join("xml")));
    run(ibcmd_rs().args(["infobase", "config", "apply", &db, "--force"]));
    let mut database = FileDb::open(&db_dir).unwrap();
    assert_eq!(database.config_rows("CONFIG").unwrap().len(), 16);
    assert!(database.config_rows("CONFIGSAVE").unwrap().is_empty());
    let schema = Cell::Binary(fs::read(fixture.join("DBSchema.txt")).unwrap());
    assert!(database.rows("DBSCHEMA").unwrap() == vec![vec![schema.clone()]]);
    assert!(database.rows("SCHEMASTORAGE").unwrap()[0][2] == schema);
    for name in ["_Acc59", "_AccSInf61", "_Reference60"] {
        assert!(database.rows(name).unwrap().is_empty(), "{name}");
    }
    let mut count = 0;
    for row in database.config_rows("PARAMS").unwrap() {
        let path = if row.file_name == "DBNames" {
            fixture.join("DBNames.txt")
        } else if row.file_name.ends_with(".si") {
            fixture.join(&row.file_name)
        } else {
            continue;
        };
        let mut bytes = Vec::new();
        flate2::read::DeflateDecoder::new(row.binary.as_slice())
            .read_to_end(&mut bytes)
            .unwrap();
        assert!(fs::read(&path).unwrap() == bytes, "{}", path.display());
        count += 1;
    }
    assert_eq!(count, 17);
    for marker in &database.rows("SCHEMASTORAGE").unwrap()[0][3..] {
        assert_eq!(marker, &Cell::Binary(b"\xef\xbb\xbf{0,\r\n{0},0}".to_vec()));
    }
    drop(database);
    let active = scratch.join("active.cf");
    run(ibcmd_rs()
        .args(["infobase", "config", "save", "--db", &db])
        .arg(&active));
    let tree = scratch.join("xml");
    // Offline cf export has its own XML selector and no database binding.
    let cf = ibcmd_rs()
        .args(["cf", "export", "--platform=8.5.4"])
        .arg(active)
        .arg(&tree)
        .output()
        .unwrap();
    assert!(cf.status.success(), "{cf:?}");
    let expected = common::files(&fixture.join("xml"));
    let from_database = scratch.join("from-database");
    run(ibcmd_rs()
        .args(["infobase", "config", "export", &db])
        .arg(&from_database));
    let exported = common::files(&from_database);
    assert_eq!(exported.len(), expected.len());
    for (name, bytes) in &expected {
        assert!(&exported[name] == bytes, "{name}");
    }
    let actual = common::files(&tree);
    assert_eq!(expected.len(), 14);
    assert_eq!(actual.len(), expected.len());
    for (name, bytes) in expected {
        assert!(actual[&name] == bytes, "{name}");
    }
}

#[test]
fn file_854_stages_legacy_xml_but_only_applies_after_upgrade() {
    let source =
        fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration/native");
    let scratch = common::temp_dir("file-854-xml");
    let input = scratch.join("input");
    copy_dir_all(&source, &input);
    for legacy in [true, false] {
        let path = scratch.join(if legacy { "legacy" } else { "upgraded" });
        if !legacy {
            let root = input.join("Configuration.xml");
            let xml = fs::read_to_string(&root).unwrap();
            fs::write(&root, xml.replace(">Version8_1<", ">Version8_3_27<")).unwrap();
        }
        let create = |extra: &[&str]| {
            ibcmd_rs()
                .args([
                    "infobase",
                    "create",
                    "--locale=ru_RU",
                    "--platform=8.5.4",
                    "--no-prompt",
                ])
                .args(extra)
                .arg(format!("--db-path={}", path.display()))
                .arg(format!("--import={}", input.display()))
                .output()
                .unwrap()
        };
        let output = create(&["--apply", "--force"]);
        assert_eq!(output.status.success(), !legacy, "{output:?}");
        if legacy {
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains("Несоответствие режима совместимости"),
                "{output:?}"
            );
            assert!(!path.exists());
            let staged = create(&[]);
            assert!(staged.status.success(), "{staged:?}");
        }
        let mut database = ibcmd_filedb::FileDb::open(&path).unwrap();
        if legacy {
            assert!(database.config_rows("CONFIG").unwrap().is_empty());
            assert!(!database.config_rows("CONFIGSAVE").unwrap().is_empty());
        } else {
            assert_eq!(database.config_rows("CONFIG").unwrap().len(), 16);
            assert!(database.config_rows("CONFIGSAVE").unwrap().is_empty());
        }
    }
}

#[test]
fn file_854_create_load_honors_xml_selector() {
    check_854_legacy_cf_refusal(true, false);
}

#[test]
fn file_854_config_load_honors_xml_selector() {
    check_854_legacy_cf_refusal(false, false);
}

#[test]
fn file_854_mixed_settings_preserve_the_physical_load_profile() {
    check_854_legacy_cf_refusal(false, true);
}

fn check_854_legacy_cf_refusal(create: bool, mixed: bool) {
    let scratch = common::temp_dir(if create {
        "854-create-load"
    } else {
        "854-load"
    });
    fs::create_dir_all(&*scratch).unwrap();
    let old = scratch.join("old.cf");
    let seed = fixtures_root().join("coverage/8.3.27.2214/corpus-legacy-compat81-configuration");
    fs::write(
        &old,
        decode_base64(&fs::read(seed.join("configuration.cf.b64")).unwrap()),
    )
    .unwrap();
    let path = scratch.join("db");
    let db = format!("--db-path={}", path.display());
    let mut cmd = ibcmd_rs();
    if create {
        cmd.args(["infobase", "create"])
            .arg(format!("--load={}", old.display()));
    } else {
        let created = ibcmd_rs()
            .args(["infobase", "create", &db, "--platform=8.5.4", "--no-prompt"])
            .output()
            .unwrap();
        assert!(created.status.success(), "{created:?}");
        cmd.args(["infobase", "config", "load"]).arg(old);
    }
    if mixed {
        let settings = scratch.join("settings.json");
        fs::write(
            &settings,
            r#"{"ibcmd-rs":{"platform-version":"8.5.4.2072","xml-version":"2.20"}}"#,
        )
        .unwrap();
        cmd.arg(format!("--settings={}", settings.display()));
    } else {
        cmd.arg("--source-version=2.22");
    }
    let result = cmd.args([&db, "--no-prompt"]).output().unwrap();
    assert!(!result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("Несоответствие режима совместимости"),
        "{result:?}"
    );
    if path.join("1Cv8.1CD").exists() {
        let mut file = ibcmd_filedb::FileDb::open(&path).unwrap();
        assert!(file.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert!(file.config_rows("CONFIG").unwrap().is_empty());
    }
}

#[test]
fn file_854_live_source_stage_refuses_xml_selector() {
    let fixture = file_854_fixture();
    let output = ibcmd_rs()
        .args([
            "mssql-stage-source-objects",
            "--server=127.0.0.1,1",
            "--database=ibcmd_lab_1168",
            "--allow-non-lab",
            "--base-free",
            "--replace-config-save",
            "--source-root",
        ])
        .arg(fixture.join("xml"))
        .arg("--sqlcmd")
        .arg(fixture.join("missing-sql-client"))
        .output()
        .unwrap();
    assert!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr)
                .contains("8.5.4 publication requires a file database"),
        "{output:?}"
    );
}

#[test]
fn file_854_auto_create_keeps_explicit_json_xml_settings() {
    check_file_854_json_dialect(false);
    check_file_854_json_dialect(true);
}

fn check_file_854_json_dialect(apply: bool) {
    let scratch = common::temp_dir("854-json-dialect");
    fs::create_dir_all(&*scratch).unwrap();
    let settings = scratch.join("settings.json");
    let input = file_854_fixture().join("xml");
    for dialect in ["2.20", "2.99", "2.22"] {
        let mut json = serde_json::json!({"ibcmd-rs": {"xml-version": dialect}});
        if apply {
            json["ibcmd-rs"]["platform-version"] = serde_json::json!("8.5.4.2072");
        }
        fs::write(&settings, json.to_string()).unwrap();
        let db = scratch.join(dialect);
        let mut command = ibcmd_rs();
        command
            .env_remove("IBCMD_RS_PLATFORM")
            .args(["infobase", "create", "--no-prompt"]);
        if apply {
            command.args(["--apply", "--force"]);
        }
        let output = command
            .arg(format!("--import={}", input.display()))
            .arg(format!("--db-path={}", db.display()))
            .arg(format!("--settings={}", settings.display()))
            .output()
            .unwrap();
        let compatible = dialect == "2.22";
        assert_eq!(output.status.success(), compatible, "{output:?}");
        assert_eq!(db.join("1Cv8.1CD").exists(), compatible, "{output:?}");
        if !compatible {
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains(&format!("--settings selects XML {dialect}")),
                "{output:?}"
            );
        }
    }
}

#[test]
fn file_854_sparse_module_refuses_sql_before_connecting() {
    let scratch = common::temp_dir("854-sparse-sql");
    let root = scratch.join("sources");
    let module = "CommonModules/CovLegacyModule/Ext/Module.bsl";
    let input = file_854_fixture().join("xml");
    for relative in ["CommonModules/CovLegacyModule.xml", module] {
        let dest = root.join(relative);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(input.join(relative), dest).unwrap();
    }
    let refused = |cmd: &mut Command| {
        let output = cmd.output().unwrap();
        assert!(
            !output.status.success()
                && String::from_utf8_lossy(&output.stderr)
                    .contains("8.5.4 publication requires a file database"),
            "{cmd:?} {output:?}"
        );
    };
    for dbms in ["MSSQLServer", "PostgreSQL"] {
        refused(
            ibcmd_rs()
                .args([
                    "infobase",
                    "config",
                    "import",
                    "files",
                    "--partial",
                    "--db-server=127.0.0.1:1",
                    "--db-name=ibcmd_lab_1168",
                    "--no-prompt",
                ])
                .arg(format!("--dbms={dbms}"))
                .arg(format!("--base-dir={}", root.display()))
                .arg(module),
        );
    }
    refused(
        ibcmd_rs()
            .args([
                "mssql-stage-source-objects",
                "--server=127.0.0.1,1",
                "--database=ibcmd_lab_1168",
                "--allow-non-lab",
                "--replace-config-save",
                "--source-root",
            ])
            .arg(&root)
            .arg(format!("--file={module}"))
            .arg("--sqlcmd")
            .arg(scratch.join("missing-sql-client")),
    );
}

#[test]
fn file_854_create_selects_the_seed_from_xml_before_import() {
    let scratch = common::temp_dir("file-854-auto");
    let db = scratch.join("ib");
    let fixture = file_854_fixture();
    let created = ibcmd_rs()
        .env_remove("IBCMD_RS_PLATFORM")
        .args(["infobase", "create", "--no-prompt", "--apply", "--force"])
        .arg(format!("--db-path={}", db.display()))
        .arg(format!("--import={}", fixture.join("xml").display()))
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    assert!(
        !String::from_utf8_lossy(&created.stderr).contains("ibcmd-rs infobase config apply"),
        "{created:?}"
    );
    let mut database = ibcmd_filedb::FileDb::open(&db).unwrap();
    let schema = ibcmd_filedb::Cell::Binary(fs::read(fixture.join("DBSchema.txt")).unwrap());
    assert!(database.rows("DBSCHEMA").unwrap() == vec![vec![schema]]);
    assert!(database.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert_eq!(database.config_rows("CONFIG").unwrap().len(), 16);
}

#[test]
fn format_only_builds_refuse_apply_before_database_io() {
    let scratch = common::temp_dir("format-only-apply");
    fs::create_dir_all(&*scratch).unwrap();
    let settings = scratch.join("settings.json");
    let existing = scratch.join("existing");
    fs::create_dir(&existing).unwrap();
    let data = existing.join("1Cv8.1CD");
    fs::write(&data, b"must not be opened for apply").unwrap();
    let new = scratch.join("new");
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        fs::write(&settings, format!(r#"{{"platform-version":"{build}"}}"#)).unwrap();
        fs::write(
            scratch.join("ibcmd-rs.toml"),
            format!("platform = \"{build}\""),
        )
        .unwrap();
        for dbms in ["File", "MSSQLServer", "PostgreSQL"] {
            for create in [false, true] {
                let mut command = ibcmd_rs();
                command.env_remove("IBCMD_RS_PLATFORM").arg("infobase");
                if create {
                    command.args(["create", "--apply", "--import=unused"]);
                } else {
                    command.args(["config", "apply"]);
                }
                command.arg("--no-prompt");
                match dbms {
                    "File" => {
                        let path = if create { &new } else { &existing };
                        command
                            .arg(format!("--db-path={}", path.display()))
                            .env("IBCMD_RS_PLATFORM", build);
                    }
                    "MSSQLServer" => {
                        command.arg(format!("--settings={}", settings.display()));
                    }
                    _ => {
                        command.current_dir(&*scratch);
                    }
                }
                if dbms != "File" {
                    if create {
                        command.arg("--create-database");
                    }
                    command
                        .arg(format!("--dbms={dbms}"))
                        .args(["--db-server=127.0.0.1:1", "--db-name=test1645"]);
                }
                let output = command.output().unwrap();
                let message = String::from_utf8_lossy(&output.stderr);
                assert!(!output.status.success(), "{command:?}");
                for expected in [build, "XML", ".cf"] {
                    assert!(message.contains(expected), "{command:?} {output:?}");
                }
                if build == "8.5.4.2145" {
                    for expected in ["используйте штатный config apply", "не увидит"]
                    {
                        assert!(message.contains(expected), "{command:?} {output:?}");
                    }
                }
                assert!(!new.exists());
                assert_eq!(fs::read(&data).unwrap(), b"must not be opened for apply");
            }
        }
    }
}

#[test]
fn file_854_refuses_server_publication_before_connecting() {
    let scratch = common::temp_dir("file-854-server");
    fs::create_dir_all(&*scratch).unwrap();
    let settings = scratch.join("settings.json");
    fs::write(
        &settings,
        r#"{"ibcmd-rs":{"platform-version":"8.5.4.2072"}}"#,
    )
    .unwrap();
    let fixture = file_854_fixture();
    let modern_cf = file_854_cf(&scratch);
    let mixed = scratch.join("mixed-settings.json");
    fs::write(
        &mixed,
        r#"{"ibcmd-rs":{"platform-version":"8.5.4.2072","xml-version":"2.20"}}"#,
    )
    .unwrap();
    fs::write(scratch.join("ibcmd-rs.toml"), r#"platform = "8.5.4.2072""#).unwrap();
    let older = scratch.join("older.json");
    for dbms in ["PostgreSQL", "MSSQLServer"] {
        let refused = |command: &mut Command| {
            let output = command
                .arg(format!("--dbms={dbms}"))
                .args([
                    "--db-server=127.0.0.1:1",
                    "--db-name=test934",
                    "--no-prompt",
                ])
                .output()
                .unwrap();
            assert!(!output.status.success(), "{command:?}");
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains("8.5.4 publication requires a file database"),
                "{command:?} {output:?}"
            );
        };
        refused(
            ibcmd_rs()
                .current_dir(&*scratch)
                .args(["infobase", "create"]),
        );
        for build in ["8.3.27.2214", "8.5.1.1529"] {
            fs::write(&older, format!(r#"{{"platform-version":"{build}"}}"#)).unwrap();
            refused(
                ibcmd_rs()
                    .env_remove("IBCMD_RS_PLATFORM")
                    .args(["infobase", "config", "import", "--source-version=2.22"])
                    .arg(format!("--settings={}", older.display()))
                    .arg(fixture.join("xml")),
            );
        }
        for selector in [
            "--platform=8.5.4".to_owned(),
            "--source-version=2.22".to_owned(),
            format!("--settings={}", settings.display()),
            format!("--import={}", fixture.join("xml").display()),
        ] {
            refused(ibcmd_rs().args(["infobase", "create", &selector]));
        }
        for selector in [
            "--source-version=2.22".to_owned(),
            format!("--settings={}", settings.display()),
            format!("--settings={}", mixed.display()),
        ] {
            refused(ibcmd_rs().args(["infobase", "config", "apply", &selector]));
            refused(
                ibcmd_rs()
                    .args(["infobase", "config", "load", &selector])
                    .arg(&modern_cf),
            );
        }
        refused(
            ibcmd_rs()
                .args(["infobase", "config", "load", "--platform=8.5.4.2072"])
                .arg(&modern_cf),
        );
        refused(
            ibcmd_rs()
                .env_remove("IBCMD_RS_PLATFORM")
                .args(["infobase", "config", "import"])
                .arg(fixture.join("xml")),
        );
    }
}

#[test]
fn file_854_rejects_a_previous_initial_schema_without_generation() {
    let scratch = common::temp_dir("file-854-old-schema");
    let db = format!("--db-path={}", scratch.join("ib").display());
    fs::create_dir_all(&*scratch).unwrap();
    let fixture = file_854_cf(&scratch);
    let create = ibcmd_rs()
        .args([
            "infobase",
            "create",
            &db,
            "--locale=ru_RU",
            "--platform=8.5.1.1529",
            "--no-prompt",
        ])
        .output()
        .unwrap();
    assert!(create.status.success(), "{create:?}");
    let load = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "load",
            &db,
            "--platform=8.5.4",
            "--no-prompt",
        ])
        .arg(fixture)
        .output()
        .unwrap();
    assert!(load.status.success(), "{load:?}");
    let path = scratch.join("ib/1Cv8.1CD");
    let before = fs::read(&path).unwrap();
    let apply = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "apply",
            &db,
            "--platform=8.5.4",
            "--no-prompt",
        ])
        .output()
        .unwrap();
    assert!(!apply.status.success());
    assert!(
        String::from_utf8_lossy(&apply.stderr)
            .contains("verified initial file schema with generation"),
        "{apply:?}"
    );
    assert!(fs::read(path).unwrap() == before);
}
