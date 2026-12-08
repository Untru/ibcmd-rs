//! End-to-end own CLI first-apply parity for `Subsystem` (flat & nested,
//! flags, pictures, content, explanations, CommandInterface `.1`) on both
//! 8.3.27.2214 and 8.5.1.1529.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256};

use crate::common;
#[path = "common/initial_subsystems.rs"]
mod initial_subsystems;

fn ibcmd_rs() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
}

fn inflate(bytes: &[u8]) -> Vec<u8> {
    let mut decoder = DeflateDecoder::new(bytes);
    let mut plain = Vec::new();
    decoder.read_to_end(&mut plain).unwrap();
    plain
}

fn build_source_tree(dst: &Path, modern: bool, with_ci: bool) {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
    let (base, version) = if modern {
        (fixtures.join("tiny-source"), "2.21")
    } else {
        (fixtures.join("empty-xml-8.3.27"), "2.20")
    };
    let mut configuration = fs::read(base.join("Configuration.xml")).unwrap();
    if !modern {
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
            )
            .into_bytes();
    }
    let mut files = vec![(
        dst.join("Configuration.xml"),
        std::sync::Arc::new(configuration.clone()),
    )];
    for entry in fs::read_dir(base.join("Languages")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "xml") {
            let name = path.file_name().unwrap();
            files.push((
                dst.join("Languages").join(name),
                std::sync::Arc::new(fs::read(&path).unwrap()),
            ));
        }
    }
    let mut module_xml =
        fs::read_to_string(fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"))
            .unwrap()
            .replace("version=\"2.21\"", &format!("version=\"{version}\""));
    if !modern {
        module_xml = module_xml.replace(
            " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
            "",
        );
    }
    files.push((
        dst.join("CommonModules/ФайловаяБазаПроверка.xml"),
        std::sync::Arc::new(module_xml.into_bytes()),
    ));

    initial_subsystems::append(
        &fixtures,
        dst,
        modern,
        false,
        &mut configuration,
        &mut files,
    );

    for (path, bytes) in files {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, bytes.as_slice()).unwrap();
    }
    let bsl_dir = dst.join("CommonModules/ФайловаяБазаПроверка/Ext");
    fs::create_dir_all(&bsl_dir).unwrap();
    fs::copy(
        fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
        bsl_dir.join("Module.bsl"),
    )
    .unwrap();

    if with_ci {
        let ci_dir = dst.join("Subsystems/InitialSub_H1_CI1_OC1/Ext");
        fs::create_dir_all(&ci_dir).unwrap();
        let ci_xml = format!(
            concat!(
                "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
                "<CommandInterface xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" ",
                "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
                "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
                "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{version}\">\r\n",
                "\t<SubsystemsOrder>\r\n",
                "\t\t<Subsystem>Subsystem.InitialSub_H1_CI1_OC1.Subsystem.ChildTwo</Subsystem>\r\n",
                "\t\t<Subsystem>Subsystem.InitialSub_H1_CI1_OC1.Subsystem.ChildOne</Subsystem>\r\n",
                "\t</SubsystemsOrder>\r\n",
                "</CommandInterface>"
            ),
            version = version,
        );
        fs::write(ci_dir.join("CommandInterface.xml"), ci_xml).unwrap();
    }
}

#[test]
fn own_cli_subsystem_import_apply_export_and_noop_parity_on_8_3_27_and_8_5_1() {
    let cases = [
        (
            "8.3.27.2214",
            false,
            "09ac1f37e916f9bc67a7a24cb434100fbecbb8d9d763dc08e470c37bf95e2778",
        ),
        (
            "8.5.1.1529",
            true,
            "4a98ba6722a7649d9ec9c5550ec1024fd213eaf2132b663108038f73ff869b2f",
        ),
    ];

    for (platform, modern, expected_registry_sha256) in cases {
        let scratch = common::temp_dir(&format!("subsystem-apply-parity-{platform}"));
        let src_dir = scratch.join("src");
        let ib_dir = scratch.join("ib");
        let export_dir = scratch.join("export");
        build_source_tree(&src_dir, modern, true);

        let create = ibcmd_rs()
            .args([
                "infobase",
                "create",
                &format!("--db-path={}", ib_dir.display()),
                &format!("--platform={platform}"),
                "--locale=ru_RU",
            ])
            .output()
            .unwrap();
        assert!(
            create.status.success(),
            "create ({platform}) failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&create.stdout),
            String::from_utf8_lossy(&create.stderr)
        );

        let import = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "import",
                &format!("--db-path={}", ib_dir.display()),
                &format!("--platform={platform}"),
            ])
            .arg(&src_dir)
            .output()
            .unwrap();
        assert!(
            import.status.success(),
            "import ({platform}) failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&import.stdout),
            String::from_utf8_lossy(&import.stderr)
        );

        let apply = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "apply",
                &format!("--db-path={}", ib_dir.display()),
                &format!("--platform={platform}"),
                "--force",
            ])
            .output()
            .unwrap();
        assert!(
            apply.status.success(),
            "apply ({platform}) failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&apply.stdout),
            String::from_utf8_lossy(&apply.stderr)
        );

        // Verify exact native SHA-256 digests of the 4 Subsystem-affected .si caches in PARAMS.
        let mut db = ibcmd_filedb::FileDb::open(&ib_dir).unwrap();
        let mut params: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for row in db.config_rows("PARAMS").unwrap() {
            params
                .entry(row.file_name)
                .or_default()
                .extend_from_slice(&row.binary);
        }
        drop(db);
        for (cache, expected) in [
            (
                "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                expected_registry_sha256,
            ),
            (
                "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                "3f8cde5524176fe059b58cbdffa22d01a560890a48699b2fde13b90b854b8c84",
            ),
            (
                "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                "110c575692a5c778477817ec24de9281b8278ddae8b4dc2b83120f1e9f7607d8",
            ),
            (
                "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                "5190610f80afe7a4f75143843fbe5a1ae6139b639bdf9b66135beddcbd2c905a",
            ),
        ] {
            let plain = inflate(&params[cache]);
            let actual = format!("{:x}", Sha256::digest(&plain));
            assert_eq!(actual, expected, "{platform} {cache}");
        }

        // Export back to XML and check top-level, nested, and CommandInterface files exist and match.
        let export = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "export",
                &format!("--db-path={}", ib_dir.display()),
                &format!("--platform={platform}"),
            ])
            .arg(&export_dir)
            .output()
            .unwrap();
        assert!(
            export.status.success(),
            "export ({platform}) failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&export.stdout),
            String::from_utf8_lossy(&export.stderr)
        );
        for rel in [
            "Subsystems/InitialSub_H0_CI0_OC0.xml",
            "Subsystems/InitialSub_H1_CI1_OC1.xml",
            "Subsystems/InitialSub_H1_CI1_OC1/Ext/CommandInterface.xml",
            "Subsystems/InitialSub_H1_CI1_OC1/Subsystems/ChildOne.xml",
            "Subsystems/InitialSub_H1_CI1_OC1/Subsystems/ChildOne/Subsystems/GrandChild.xml",
            "Subsystems/InitialSub_H1_CI1_OC1/Subsystems/ChildOne/Subsystems/SharedLeaf.xml",
            "Subsystems/InitialSub_H1_CI1_OC0/Subsystems/SharedLeaf.xml",
            "Subsystems/InitialSubRehash.xml",
        ] {
            assert!(
                export_dir.join(rel).is_file(),
                "{platform}: missing exported {rel}"
            );
        }
        let exported_ci = fs::read_to_string(
            export_dir.join("Subsystems/InitialSub_H1_CI1_OC1/Ext/CommandInterface.xml"),
        )
        .unwrap();
        assert!(exported_ci.contains("Subsystem.InitialSub_H1_CI1_OC1.Subsystem.ChildTwo"));
        assert!(exported_ci.contains("Subsystem.InitialSub_H1_CI1_OC1.Subsystem.ChildOne"));

        // Repeat apply must succeed as a clean no-op.
        let repeat = ibcmd_rs()
            .args([
                "infobase",
                "config",
                "apply",
                &format!("--db-path={}", ib_dir.display()),
                &format!("--platform={platform}"),
                "--force",
            ])
            .output()
            .unwrap();
        assert!(
            repeat.status.success(),
            "repeat apply ({platform}) failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&repeat.stdout),
            String::from_utf8_lossy(&repeat.stderr)
        );
    }
}
