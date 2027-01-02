//! Native imports into empty file bases. Equal XML exports can hide different
//! record revisions, so compare the complete inflated descriptor bytes.

use super::{Command, Path, TempDirectory, fs, sha256_hex};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};

const ENUM: &str = "10000000-0000-4000-8000-000000000001";
const REPORT: &str = "bbccef6f-f4ca-49fd-b3ba-e5f7b7bc26a3";

fn status(version: &str, color: &str) -> String {
    let types = ["Ref", "Manager", "List"]
        .iter()
        .enumerate()
        .map(|(i, category)| {
            format!(
                r#"<xr:GeneratedType name="Enum{category}.Status" category="{category}">
                <xr:TypeId>10000000-0000-4000-8000-{:012}</xr:TypeId>
                <xr:ValueId>10000000-0000-4000-8000-{:012}</xr:ValueId>
                </xr:GeneratedType>"#,
                2 * i + 2,
                2 * i + 3
            )
        })
        .collect::<String>();
    format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"
        xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{version}">
        <Enum uuid="{ENUM}"><InternalInfo>{types}</InternalInfo>
        <Properties><Name>Status</Name><Synonym/><Comment/>
        <UseStandardCommands>false</UseStandardCommands><Characteristics/>
        <QuickChoice>true</QuickChoice><ChoiceMode>BothWays</ChoiceMode>
        <DefaultListForm/><DefaultChoiceForm/><AuxiliaryListForm/><AuxiliaryChoiceForm/>
        <ListPresentation/><ExtendedListPresentation/><Explanation/>
        <ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput></Properties>
        <ChildObjects><EnumValue uuid="10000000-0000-4000-8000-000000000010">
        <Properties><Name>V0</Name><Synonym/><Comment/>{color}</Properties>
        </EnumValue></ChildObjects></Enum></MetaDataObject>"#
    )
}

fn bootstrap(build: &str, version: &str, extra: &[&str]) -> ibcmd_cf::archive::PackedCfArchive {
    let temp = TempDirectory::new();
    let input = temp.0.join("input");
    let seed = Path::new("tests/fixtures/native-evidence/8.3.27.2214")
        .join("dcs-form-dynamic-list-server-state/seed");
    let read = |name: &str| {
        fs::read_to_string(seed.join(name))
            .unwrap()
            .replace("version=\"2.20\"", &format!("version=\"{version}\""))
    };
    let configuration = read("Configuration.xml")
        .replace("<Catalog>CorpusList</Catalog>", "<Enum>Status</Enum>")
        .replace("<Catalog>FilterProbe</Catalog>", "");
    let report = read("Reports/FilterProbeReport.xml")
        .replace("Report.FilterProbeReport.Template.MainSchema", "")
        .replace("<Template>MainSchema</Template>", "");
    let language = "Languages/Русский.xml";
    for (path, xml) in [
        ("Configuration.xml", configuration),
        (language, read(language)),
        ("Reports/FilterProbeReport.xml", report),
        ("Enums/Status.xml", status(version, "")),
    ] {
        let path = input.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, xml).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(&temp.0)
        .args(["cf", "bootstrap", "--base-free", "input", "new.cf"])
        .args(["--platform", build, "--no-prompt"])
        .args(extra)
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0")
        .output()
        .unwrap();
    assert!(output.status.success(), "{build}: {output:?}");
    ibcmd_cf::archive::decode_packed_archive(
        fs::File::open(temp.0.join("new.cf")).unwrap(),
        ResourceLimits::default(),
        StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap()
}

fn row(archive: &ibcmd_cf::archive::PackedCfArchive, id: &str) -> Vec<u8> {
    let entry = archive.entries().iter().find(|e| e.name() == id).unwrap();
    ibcmd_module_blob::inflate_raw(entry.payload()).unwrap()
}

#[test]
fn fresh_report_and_enum_use_the_writer_in_version_8_3_27_mode() {
    // ibcmd infobase create --import, then infobase config save. Every
    // input has the same objects, with no Color or optional report links.
    for (build, version, report, enumeration) in [
        (
            "8.3.27.2214",
            "2.20",
            "156c4b0ddb994c512d3fab8e6f3bd441abe83afb4258503b28bdddd7dac45d8e",
            "180721124fc0e0785ee9f9525a46fb79a926d9d92b2ee12f654d2256642c5376",
        ),
        (
            "8.5.1.1621",
            "2.21",
            "5813cd10989927a7a9e5b231ac8226fcf008ab292145b29c424de2299766f0dc",
            "121e9895c32f3d30766d0f3250dc7b2b76a9791bb8e6e1825677e19b6f1ba860",
        ),
        (
            "8.5.4.2145",
            "2.22",
            "cdbc5452d1ed758f83bd207ae8d912d7bca1ab27a27c32520d9443ba8909f387",
            "d9cd9b0e195e2c97b03537dcc60222d74b8088aa49823d4009acfa837b09b61d",
        ),
    ] {
        let archive = bootstrap(build, version, &[]);
        assert_eq!(sha256_hex(&row(&archive, REPORT)), report, "{build} Report");
        assert_eq!(
            sha256_hex(&row(&archive, ENUM)),
            enumeration,
            "{build} Enum"
        );
        if version != "2.20" {
            let older_tree = bootstrap(build, "2.20", &[]);
            for id in [REPORT, ENUM] {
                assert_eq!(row(&older_tree, id), row(&archive, id), "{build} {id}");
            }
        }
    }
}

#[test]
fn explicit_8327_target_keeps_the_previous_profiles_for_85_xml() {
    let target = ["--target-profile=platform-8.3.27.1989"];
    let reference = bootstrap("8.3.27.2214", "2.20", &[]);
    let older = bootstrap("8.5.1.1621", "2.21", &target);
    for id in [REPORT, ENUM] {
        assert_eq!(row(&older, id), row(&reference, id));
    }
    // XML 2.22 already upgrades the common header in both older records.
    let upgraded = bootstrap("8.5.4.2145", "2.22", &target);
    assert_eq!(
        sha256_hex(&row(&upgraded, REPORT)),
        "fe702fb4de8fa3dd46929628c41da5f4cc9ea37296845951fae126d2e63789e6"
    );
    assert_eq!(
        sha256_hex(&row(&upgraded, ENUM)),
        "a049662ef7ddfc664df39a7fb51019524102daeb041ce5d18594ff2e229ceccd"
    );
}

#[test]
fn fresh_color_survives_while_a_patch_keeps_the_older_layout() -> anyhow::Result<()> {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_changed_descriptor, compile_descriptor,
        compile_fresh_descriptor, compile_patch_descriptor,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::Compat,
        root::ConfigurationShape,
    };
    use std::sync::Arc;

    let root = Path::new("virtual-color-import");
    let path = root.join("Enums/Status.xml");
    let config = br#"<MetaDataObject version="2.21">
        <Configuration uuid="10000000-0000-4000-8000-000000000099">
        <Properties><Name>Test</Name><CompatibilityMode>Version8_3_27</CompatibilityMode>
        </Properties></Configuration></MetaDataObject>"#;
    let files = [(root.join("Configuration.xml"), Arc::new(config.to_vec()))];
    let mut context =
        DescriptorContext::with_closed_files(root, "2.21", &files, ConfigurationShape::V68)?;
    let color = "<Color>#123456</Color>";
    let source = status("2.21", color);
    let xml = source.as_bytes();
    let fresh = compile_fresh_descriptor("Enum", &path, xml, &context)?;
    let retained = compile_descriptor("Enum", &path, xml, &context)?;
    assert_ne!(fresh, retained);
    assert_eq!(
        compile_patch_descriptor("Enum", &path, xml, &context)?,
        retained
    );
    assert_eq!(
        compile_changed_descriptor("Enum", &path, xml, &context)?,
        retained
    );
    let export = ExportContext {
        names: NameIndex::default(),
        version: "2.21".into(),
        compat: Compat(8, 3, 27),
    };
    assert!(export_descriptor("Enum", &fresh, &export)?.contains(color));
    assert!(export_descriptor("Enum", &retained, &export)?.contains("<Color>auto</Color>"));

    context.index.compatibility_mode = Some("Version8_3_28".into());
    assert_eq!(
        compile_fresh_descriptor("Enum", &path, xml, &context)?,
        compile_descriptor("Enum", &path, xml, &context)?
    );
    Ok(())
}

#[test]
fn fresh_root_keeps_the_declared_extension_mode_separate() -> anyhow::Result<()> {
    use ibcmd_format_schema::configuration as cfg;
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_fresh_descriptor, compile_patch_descriptor,
        root::ConfigurationShape,
    };
    use ibcmd_restructure::brace::{Brace, parse_row_strict};
    use std::sync::Arc;

    let root = Path::new("virtual-split-compatibility");
    let path = root.join("Configuration.xml");
    let main = cfg::property_slot(cfg::F_COMPATIBILITY_MODE).unwrap();
    let extension = cfg::property_slot(cfg::F_CONFIG_EXT_COMPAT_MODE).unwrap();
    for (version, mode, expected) in [
        ("2.21", "Version8_5_1", "80501"),
        ("2.22", "Version8_5_1", "80501"),
        ("2.22", "Version8_5_4", "80504"),
        ("2.22", "Version8_3_27", "80327"),
    ] {
        let xml = format!(
            r#"<MetaDataObject version="{version}">
            <Configuration uuid="10000000-0000-4000-8000-000000000099">
            <Properties><Name>Test</Name>
            <ConfigurationExtensionCompatibilityMode>{mode}</ConfigurationExtensionCompatibilityMode>
            <CompatibilityMode>Version8_3_27</CompatibilityMode>
            </Properties><ChildObjects/></Configuration></MetaDataObject>"#
        );
        let files = [(path.clone(), Arc::new(xml.as_bytes().to_vec()))];
        let context =
            DescriptorContext::with_closed_files(root, version, &files, ConfigurationShape::V76)?;
        let fresh = compile_fresh_descriptor("Configuration", &path, xml.as_bytes(), &context)?;
        let patch = compile_patch_descriptor("Configuration", &path, xml.as_bytes(), &context)?;
        for (bytes, value) in [(fresh, expected), (patch, "80327")] {
            let row = parse_row_strict(&bytes)?;
            let field = |slot| row.at(&[3, 1, 1, slot]).and_then(Brace::as_atom);
            assert_eq!(field(main), Some("80327"));
            assert_eq!(field(extension), Some(value), "{version} {mode}");
        }
    }
    Ok(())
}
