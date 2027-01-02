//! Compare retained edits with the ordinary 8.3.27 compiler on the same XML.

use super::{base_free_cf, offline_compile, override_stage};
use crate::module_blob::{deflate_raw, inflate_raw};
use crate::sql::SqlExec;
use crate::test_scratch::TestScratch;
use anyhow::Result;
use ibcmd_metadata_model::metadata_model::RecordLayout;
use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[path = "../../tests/common/descriptor_source.rs"]
mod descriptor_source;
use descriptor_source::{ENUM, REPORT, status};

const ENUM_XML: &str = "Enums/Status.xml";
const REPORT_XML: &str = "Reports/FilterProbeReport.xml";

fn tree() -> Result<TestScratch> {
    let root = TestScratch::new("descriptor-rebuild");
    let seed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/seed");
    let configuration = fs::read_to_string(seed.join("Configuration.xml"))?
        .replace("<Catalog>CorpusList</Catalog>", "<Enum>Status</Enum>")
        .replace("<Catalog>FilterProbe</Catalog>", "");
    let report = fs::read_to_string(seed.join(REPORT_XML))?
        .replace("Report.FilterProbeReport.Template.MainSchema", "")
        .replace("<Template>MainSchema</Template>", "");
    for (path, xml) in [
        ("Configuration.xml", configuration),
        (
            "Languages/Русский.xml",
            fs::read_to_string(seed.join("Languages/Русский.xml"))?,
        ),
        (ENUM_XML, status("2.20", "")),
        (REPORT_XML, report),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, xml)?;
    }
    Ok(root)
}

fn check_rebuilds(root: &Path, id: &str, xml: &str, old: &Brace, expected: &[u8]) -> Result<()> {
    let blob = deflate_raw(&serialize_row(old))?;
    let base = HashMap::from([
        ("root".into(), deflate_raw(b"{2}")?),
        (id.into(), blob.clone()),
    ]);
    let selected = [xml.to_string()];
    let offline = offline_compile::compile_source_rows_offline(root, base, &selected, &selected)?;
    let (_, actual) = offline.rows.iter().find(|(key, _)| key == id).unwrap();
    assert_eq!(inflate_raw(actual)?, expected);

    let mut plan = override_stage::Plan::default();
    plan.changed.push((id.into(), xml.into()));
    let built = override_stage::build(
        &override_stage::Tree {
            root,
            platform: None,
            version: Some("2.20"),
            database: "",
        },
        &SqlExec::detached("no database"),
        &plan,
        &[],
        &|key| (key == id).then(|| blob.clone()),
    )?;
    assert_eq!(inflate_raw(&built.descriptors[id].blob)?, expected);

    let rebuilt = base_free_cf::file_import_entries(
        root,
        crate::legacy_version::InfobaseConfigSourceVersion::V2_20,
        Some("2.20"),
        &BTreeMap::from([(id.to_owned(), blob)]),
        &mut Vec::new(),
    )?;
    assert_eq!(inflate_raw(&rebuilt[id])?, expected);
    Ok(())
}

#[test]
fn historical_owners_and_headers_use_the_ordinary_rebuild() -> Result<()> {
    let root = tree()?;
    let version = crate::legacy_version::InfobaseConfigSourceVersion::V2_20;
    let current = base_free_cf::base_free_entries(&root, version)?;
    let expected = inflate_raw(&current[ENUM])?;
    // The two prefixes in ibcmd-dump's upgrade fixtures omit the final
    // ChoiceHistoryOnInput and, for revision 18, Characteristics.
    for (tag, width) in [(19, 20), (18, 19)] {
        let mut old = parse_row_strict(&expected)?;
        let owner = old.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        owner.truncate(width);
        owner[0] = Brace::num(tag);
        owner[5].as_list_mut().unwrap()[1].as_list_mut().unwrap()[4] = Brace::str("before");
        check_rebuilds(&root, ENUM, ENUM_XML, &old, &expected)?;
        old.as_list_mut().unwrap()[1].as_list_mut().unwrap().pop();
        assert!(RecordLayout::stored("Enum", &old).is_err());
    }
    for (id, xml, slot) in [(ENUM, ENUM_XML, 5), (REPORT, REPORT_XML, 3)] {
        let expected = inflate_raw(&current[id])?;
        // Native V0/V1/V2 envelopes from ibcmd-ir/tests/md_object_revisions.
        for (tag, width) in [(0, 5), (1, 7), (2, 8)] {
            let mut old = parse_row_strict(&expected)?;
            let mut header = &mut old;
            for index in [1, slot, 1] {
                header = &mut header.as_list_mut().unwrap()[index];
            }
            let fields = header.as_list_mut().unwrap();
            fields.truncate(width);
            fields[0] = Brace::num(tag);
            fields[4] = Brace::str("before");
            if tag == 0 {
                fields[1].as_list_mut().unwrap()[0] = Brace::num(0);
            }
            check_rebuilds(&root, id, xml, &old, &expected)?;
        }
    }
    Ok(())
}

#[test]
fn a_full_rebuild_does_not_read_the_previous_descriptor() -> Result<()> {
    let root = tree()?;
    let version = crate::legacy_version::InfobaseConfigSourceVersion::V2_20;
    let stored = BTreeMap::from([(ENUM.to_string(), b"must not be inflated".to_vec())]);
    let rebuilt =
        base_free_cf::file_import_entries(&root, version, None, &stored, &mut Vec::new())?;
    let expected = base_free_cf::base_free_entries(&root, version)?;
    assert_eq!(rebuilt[ENUM], expected[ENUM]);
    Ok(())
}

#[test]
fn retained_color_uses_the_mode_or_named_platform_and_reports_loss() -> Result<()> {
    use crate::legacy_version::InfobaseConfigSourceVersion::{V2_20, V2_21};

    let root = tree()?;
    let old = base_free_cf::base_free_entries(&root, V2_20)?;
    let configuration = root.join("Configuration.xml");
    let xml = fs::read_to_string(&configuration)?.replace("2.20", "2.21");
    for path in ["Languages/Русский.xml", REPORT_XML] {
        let path = root.join(path);
        fs::write(&path, fs::read_to_string(&path)?.replace("2.20", "2.21"))?;
    }
    fs::write(
        root.join(ENUM_XML),
        status("2.21", "<Color>#123456</Color>"),
    )?;
    let mut plan = override_stage::Plan::default();
    plan.changed.push((ENUM.into(), ENUM_XML.into()));
    let build = |platform| {
        override_stage::build(
            &override_stage::Tree {
                root: &root,
                platform,
                version: Some("2.21"),
                database: "",
            },
            &SqlExec::detached("no database"),
            &plan,
            &[],
            &|id| old.get(id).cloned(),
        )
    };
    fs::write(&configuration, &xml)?;
    let Err(error) = build(Some(crate::platform::parse("8.3.27.2214")?)) else {
        panic!("a retained 8.3.27 value cannot store a color");
    };
    assert!(format!("{error:#}").contains("EnumValue.Color"));
    let platform = Some(crate::platform::parse("8.5.1.1529")?);
    let named = build(platform)?;
    // A prefix may also select an unchanged owner whose stored layout
    // cannot be decoded. Only the edited descriptor needs a revision.
    let selected = [ENUM_XML.to_owned()];
    let offline = offline_compile::compile_source_rows_offline_with_base(
        &root,
        HashMap::from([
            ("root".into(), old["root"].clone()),
            (ENUM.into(), old[ENUM].clone()),
            (REPORT.into(), deflate_raw(b"{1,0}")?),
        ]),
        &[ENUM_XML.into(), REPORT_XML.into()],
        &selected,
        Some(crate::load::CompileContext::Main {
            changed: &selected,
            platform,
        }),
        None,
    )?;

    fs::write(&configuration, xml.replace("Version8_3_27", "Version8_5_1"))?;
    let expected = base_free_cf::base_free_entries(&root, V2_21)?;
    let (_, actual) = offline.rows.iter().find(|(key, _)| key == ENUM).unwrap();
    assert_eq!(actual, &expected[ENUM]);
    for result in [named, build(None)?] {
        assert_eq!(result.descriptors[ENUM].blob, expected[ENUM]);
    }
    Ok(())
}

#[test]
fn retained_standard_attributes_follow_version_8324() -> Result<()> {
    let root = tree()?;
    let configuration = root.join("Configuration.xml");
    fs::write(
        &configuration,
        fs::read_to_string(&configuration)?.replace("Version8_3_27", "Version8_3_24"),
    )?;
    let catalog = include_str!(
        "../../tests/fixtures/native-export-commands/owned/shallow/Catalogs/CorpusList.xml"
    );
    let start = catalog
        .find(r#"<xr:StandardAttribute name="Ref">"#)
        .unwrap();
    let end = catalog[start..].find("</xr:StandardAttribute>").unwrap();
    let attributes = format!(
        r#"<StandardAttributes xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{}</xr:StandardAttribute></StandardAttributes>"#,
        &catalog[start..start + end]
    );
    let enumeration = status("2.20", "").replace(
        "<Characteristics/>",
        &format!("{attributes}<Characteristics/>"),
    );
    let section = format!(
        r#"<TabularSection uuid="10000000-0000-4000-8000-000000000201">
        <InternalInfo>
        <xr:GeneratedType name="ReportTabularSection.FilterProbeReport.Rows" category="TabularSection">
        <xr:TypeId>10000000-0000-4000-8000-000000000211</xr:TypeId>
        <xr:ValueId>10000000-0000-4000-8000-000000000212</xr:ValueId></xr:GeneratedType>
        <xr:GeneratedType name="ReportTabularSectionRow.FilterProbeReport.Rows" category="TabularSectionRow">
        <xr:TypeId>10000000-0000-4000-8000-000000000213</xr:TypeId>
        <xr:ValueId>10000000-0000-4000-8000-000000000214</xr:ValueId></xr:GeneratedType>
        </InternalInfo><Properties><Name>Rows</Name><Synonym/><Comment/><ToolTip/>
        <FillChecking>DontCheck</FillChecking>{}</Properties><ChildObjects/></TabularSection>"#,
        attributes.replace("\"Ref\"", "\"LineNumber\"")
    );
    let report = fs::read_to_string(root.join(REPORT_XML))?
        .replace("</ChildObjects>", &format!("{section}</ChildObjects>"));
    let files = [(
        configuration.clone(),
        std::sync::Arc::new(fs::read(configuration)?),
    )];
    let cx = crate::metadata_model::DescriptorContext::with_closed_files(
        &root,
        "2.20",
        &files,
        crate::metadata_model::root::ConfigurationShape::V68,
    )?;
    for (kind, path, source) in [
        ("Enum", ENUM_XML, enumeration),
        ("Report", REPORT_XML, report),
    ] {
        let path = root.join(path);
        let compile =
            |xml: &str| crate::metadata_model::compile_descriptor(kind, &path, xml.as_bytes(), &cx);
        let old = parse_row_strict(&compile(&source)?)?;
        let edited = source.replacen("<Comment/>", "<Comment>changed</Comment>", 1);
        let expected = compile(&edited)?;
        assert!(String::from_utf8_lossy(&expected).contains("{13,24,"));
        let layout = RecordLayout::stored(kind, &old)?.unwrap();
        assert_eq!(layout.compile(&path, edited.as_bytes(), &cx)?, expected);
    }
    Ok(())
}
