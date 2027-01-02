//! Native imports into empty file bases. Equal XML exports can hide different
//! record revisions, so compare the complete inflated descriptor bytes.

use super::{Command, Path, TempDirectory, fs, sha256_hex};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};

#[path = "descriptor_source.rs"]
mod descriptor_source;
use descriptor_source::{ENUM, REPORT, status};

fn bootstrap(build: &str, version: &str, extra: &[&str]) -> ibcmd_cf::archive::PackedCfArchive {
    let mut args = vec!["--platform", build];
    args.extend_from_slice(extra);
    bootstrap_with_mode(version, "Version8_3_27", &args)
}

fn bootstrap_with_mode(
    version: &str,
    mode: &str,
    args: &[&str],
) -> ibcmd_cf::archive::PackedCfArchive {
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
        .replace("Version8_3_27", mode)
        .replace("<Catalog>CorpusList</Catalog>", "<Enum>Status</Enum>")
        .replace("<Catalog>FilterProbe</Catalog>", "");
    let language = "Languages/Русский.xml";
    for (path, xml) in [
        ("Configuration.xml", configuration),
        (language, read(language)),
        (
            "Reports/FilterProbeReport.xml",
            descriptor_source::report(version),
        ),
        ("Enums/Status.xml", status(version, "")),
    ] {
        let path = input.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, xml).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(&temp.0)
        .args(["cf", "bootstrap", "--base-free", "input", "new.cf"])
        .arg("--no-prompt")
        .args(args)
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0")
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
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
    let newer = bootstrap("8.5.4.2145", "2.22", &target);
    for id in [REPORT, ENUM] {
        assert_eq!(row(&newer, id), row(&reference, id));
    }
}

#[test]
fn source_only_221_bootstrap_accepts_version_851_mode() {
    let actual = bootstrap_with_mode("2.21", "Version8_5_1", &["--source-version", "2.21"]);
    let expected = bootstrap_with_mode("2.21", "Version8_5_1", &["--platform", "8.5.1"]);
    for id in [REPORT, ENUM] {
        assert_eq!(row(&actual, id), row(&expected, id));
    }
}

#[test]
fn explicit_851_target_selects_new_records_for_220_input() {
    let target = ["--target-profile=platform-8.5.1.1529"];
    let actual = bootstrap("8.3.27.2214", "2.20", &target);
    let expected = bootstrap("8.5.1.1529", "2.21", &[]);
    for id in [REPORT, ENUM] {
        assert_eq!(row(&actual, id), row(&expected, id));
    }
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
    let plain = status("2.21", "");
    assert_eq!(
        ibcmd_metadata_model::metadata_model::compile_target_descriptor(
            "Enum",
            &path,
            plain.as_bytes(),
            &context,
            ibcmd_format_schema::ProfileId::V8_3_27,
        )?,
        compile_descriptor("Enum", &path, plain.as_bytes(), &context)?
    );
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
        ("2.21", "Version8_5_4", "80327"),
        ("2.22", "Version8_3_24", "80327"),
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
        let warning = ibcmd_metadata_model::metadata_model::root::fresh_extension_mode_warning(
            xml.as_bytes(),
            &context,
        )?;
        assert_eq!(
            warning.is_some(),
            expected == "80327" && mode != "Version8_3_27"
        );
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

#[test]
fn retained_enum_uses_its_value_records_and_rejects_mixed_or_lossy_edits() -> anyhow::Result<()> {
    use ibcmd_format_schema::ProfileId::{V8_3_27, V8_5_1, V8_5_4};
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, RecordLayout, compile_target_descriptor,
    };
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict},
        descriptor::layout,
    };
    let path = Path::new("Enums/Status.xml");
    let mut cx = DescriptorContext::standalone("2.21");
    cx.index.compatibility_mode = Some("Version8_3_27".into());
    let auto = status("2.21", "<Color>auto</Color>");
    let rgb = status("2.21", "<Color>#123456</Color>");
    let old = parse_row_strict(&compile_target_descriptor(
        "Enum",
        path,
        auto.as_bytes(),
        &cx,
        V8_3_27,
    )?)?;
    assert!(compile_target_descriptor("Enum", path, rgb.as_bytes(), &cx, V8_3_27).is_err());
    let rules = layout("Enum").unwrap();
    let saved = RecordLayout::stored("Enum", &old)?.unwrap();
    assert!(saved.compile(path, rgb.as_bytes(), &cx).is_err());
    let upgraded = compile_target_descriptor("Enum", path, rgb.as_bytes(), &cx, V8_5_1)?;
    assert_eq!(
        saved.compile_for_target(path, rgb.as_bytes(), &cx, Some(V8_5_1))?,
        upgraded
    );
    cx.index.compatibility_mode = Some("Version8_5_1".into());
    assert_eq!(
        parse_row_strict(&saved.compile(path, auto.as_bytes(), &cx)?)?,
        old
    );
    rules.initial_enumeration_values(&old, V8_5_1)?;
    assert_eq!(saved.compile(path, rgb.as_bytes(), &cx)?, upgraded);
    assert!(
        saved
            .compile_for_target(path, rgb.as_bytes(), &cx, Some(V8_3_27))
            .is_err()
    );

    for target in [V8_5_1, V8_5_4] {
        cx.index.compatibility_mode = Some("DontUse".into());
        let row = parse_row_strict(&compile_target_descriptor(
            "Enum",
            path,
            rgb.as_bytes(),
            &cx,
            target,
        )?)?;
        rules.initial_enumeration_values(&row, target)?;
        assert!(rules.initial_enumeration_values(&row, V8_3_27).is_err());
        cx.index.compatibility_mode = Some("Version8_3_8".into());
        let saved = RecordLayout::stored("Enum", &row)?.unwrap();
        assert_eq!(
            parse_row_strict(&saved.compile(path, rgb.as_bytes(), &cx)?)?,
            row
        );

        let extra = r#"<EnumValue uuid="10000000-0000-4000-8000-000000000011">
            <Properties><Name>V1</Name><Synonym/><Comment/><Color>web:AliceBlue</Color></Properties>
            </EnumValue>"#;
        let edited = rgb.replace("</ChildObjects>", &format!("{extra}</ChildObjects>"));
        let staged = parse_row_strict(&saved.compile(path, edited.as_bytes(), &cx)?)?;
        let original =
            uuid::Uuid::parse_str(rules.initial_enumeration_values(&row, target)?.values[0].uuid)?;
        let mut projected = row.clone();
        let added = rules.insert_existing_enumeration_value(&mut projected, &staged, target)?;
        assert_eq!(projected, staged);
        rules.permute_existing_enumeration_values(&mut projected, &[added, original])?;
        assert_eq!(projected.at(&[6, 3]), row.at(&[6, 2]));
        assert_eq!(
            rules.remove_existing_enumeration_value(&mut projected, &[original], target)?,
            added
        );
        assert_eq!(projected, row);

        let mut mixed = row.clone();
        let values = mixed.as_list_mut().unwrap()[6].as_list_mut().unwrap();
        values[1] = Brace::num(2);
        values.push(old.at(&[6, 2]).unwrap().clone());
        assert!(rules.initial_enumeration_values(&mixed, target).is_err());
        assert!(RecordLayout::stored("Enum", &mixed).is_err());
        let mut invalid = row.clone();
        let mut field = &mut invalid;
        for i in [6, 2, 0, 2, 2, 0] {
            field = &mut field.as_list_mut().unwrap()[i];
        }
        *field = Brace::num(1 << 24);
        assert!(rules.initial_enumeration_values(&invalid, target).is_err());
        if target == V8_5_4 {
            let mut invalid = row;
            let mut header = &mut invalid;
            for i in [6, 2, 0, 1] {
                header = &mut header.as_list_mut().unwrap()[i];
            }
            *header.as_list_mut().unwrap().last_mut().unwrap() = Brace::num(99);
            assert!(rules.initial_enumeration_values(&invalid, target).is_err());
        }
    }
    Ok(())
}
