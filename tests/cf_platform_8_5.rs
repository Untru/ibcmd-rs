//! A configuration of platform 8.5 as a `.cf` (Untru/ibcmd-rs#354): read in
//! XML 2.21 and written back for 8.5.1.1150, offline.
//!
//! The fixture is the one 8.5 configuration on record as a `.cf`:
//! `home_page/one_column_v85/input.cf`, the clean-room base with two common
//! forms on its home page, built from XML 2.20 by 8.5.1.1529 at
//! compatibility 8.3.27 and saved by it (`/DumpCfg`); beside it the
//! platform's own `Ext/HomePageWorkArea.xml`, dumped by 8.3.27.2214 after
//! loading that file (`_onecdec/make_home_page_fixtures.py`). No 2.21 dump of
//! it by 8.5 is on record. See `docs/evidence/cf-platform-8.5.md`.

use crate::common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flate2::read::DeflateDecoder;
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use serde_json::Value;

const CASE: &str = "home_page/one_column_v85";
const CONFIGURATION_ROW: &str = "ba46775a-8ecc-49a2-8dc9-f4173b708a73";

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-rs-cf-platform-8-5-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ibcmd_rs(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        // nothing may be launched and no server reached
        .env("PATH", "")
        .output()
        .expect("run ibcmd-rs")
}

fn ok(run: &Output) -> Value {
    assert!(
        run.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&run.stdout).unwrap()
}

/// `cf export --platform 8.5.1.1150`: XML 2.21.
fn export_v85(input: &Path, output: &Path) -> Value {
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "export".as_ref(),
        input.as_os_str(),
        output.as_os_str(),
        "--platform".as_ref(),
        "8.5.1.1150".as_ref(),
    ]))
}

/// The records of a `.cf`, inflated, by name.
fn records(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let file = fs::File::open(path).unwrap();
    let limits = ResourceLimits::for_input_bytes(file.metadata().unwrap().len());
    let archive = decode_packed_archive(
        file,
        limits,
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    entries
        .into_iter()
        .map(|entry| {
            let (name, packed) = entry.into_parts();
            let mut plain = Vec::new();
            DeflateDecoder::new(packed.as_slice())
                .read_to_end(&mut plain)
                .unwrap();
            (name, plain)
        })
        .collect()
}

/// `ConfigDumpInfo.xml` without its `configVersion` values, which name the
/// generation of each row (`versions`), new on every save.
fn without_config_versions(bytes: &[u8]) -> String {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("configVersion=\"") {
        let value = at + "configVersion=\"".len();
        out.push_str(&rest[..value]);
        let end = rest[value..].find('"').unwrap();
        rest = &rest[value + end..];
    }
    out.push_str(rest);
    out
}

/// The two trees file for file, `ConfigDumpInfo.xml` without generations.
fn assert_same_tree(expected: &Path, actual: &Path) {
    let (expected, actual) = (common::files(expected), common::files(actual));
    assert_eq!(
        expected.keys().collect::<Vec<_>>(),
        actual.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &expected {
        if path == "ConfigDumpInfo.xml" {
            assert_eq!(
                without_config_versions(bytes),
                without_config_versions(&actual[path]),
                "{path}"
            );
        } else {
            assert!(
                bytes == &actual[path],
                "{path}\n--- exported\n{}\n--- rebuilt\n{}",
                String::from_utf8_lossy(bytes),
                String::from_utf8_lossy(&actual[path])
            );
        }
    }
}

#[test]
fn cf_saved_by_8_5_exports_in_xml_2_21() {
    let scratch = Scratch::new("export");
    let tree = scratch.join("tree");
    let report = export_v85(&common::fixture(CASE).join("input.cf"), &tree);
    assert_eq!(report["source_version"], "2.21");
    // Every record but the three service rows is written as XML; the
    // Configuration row of an 8.5 save at compatibility 8.3.27 among them.
    let entries = report["export"]["storage"]["entries"].as_array().unwrap();
    let opaque = entries
        .iter()
        .filter(|entry| entry["disposition"] != "supported")
        .map(|entry| entry["logical_name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(opaque, ["root", "version", "versions"]);
    let files = common::files(&tree);
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "CommonForms/ФормаСлева.xml",
            "CommonForms/ФормаСлева/Ext/Form.xml",
            "CommonForms/ФормаСлева/Ext/Form/Module.bsl",
            "CommonForms/ФормаСправа.xml",
            "CommonForms/ФормаСправа/Ext/Form.xml",
            "CommonForms/ФормаСправа/Ext/Form/Module.bsl",
            "ConfigDumpInfo.xml",
            "Configuration.xml",
            "Ext/ClientApplicationInterface.xml",
            "Ext/HomePageWorkArea.xml",
            "Languages/Русский.xml",
        ]
    );
    // The platform's file, dumped by 8.3.27 (2.20); 2.21 differs in the
    // version attribute alone.
    let native = fs::read_to_string(common::fixture(CASE).join("HomePageWorkArea.xml")).unwrap();
    assert_eq!(
        String::from_utf8(files["Ext/HomePageWorkArea.xml"].clone()).unwrap(),
        native.replace("version=\"2.20\"", "version=\"2.21\"")
    );
    // The 8.5 tuple's own members, at the values 8.5.1.1529 stored for a tree
    // that names none of them.
    let configuration = String::from_utf8(files["Configuration.xml"].clone()).unwrap();
    for element in [
        "<CompatibilityMode>Version8_3_27</CompatibilityMode>",
        "<InterfaceCompatibilityMode>TaxiEnableVersion8_2</InterfaceCompatibilityMode>",
        "<ClientApplicationWindowsOpenVariant>OpenDataInDialogs</ClientApplicationWindowsOpenVariant>",
        "<Version85InterfaceMigrationMode>DontUse</Version85InterfaceMigrationMode>",
    ] {
        assert!(configuration.contains(element), "{element}");
    }
}

#[test]
fn xml_2_21_bootstraps_into_the_cf_8_5_saved() {
    use ibcmd_format_schema::configuration as cfg;
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};

    let scratch = Scratch::new("bootstrap");
    let original = common::fixture(CASE).join("input.cf");
    let tree = scratch.join("tree");
    export_v85(&original, &tree);

    let bootstrap = |platform: &str, archive: &Path| {
        let report = ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "bootstrap".as_ref(),
            "--base-free".as_ref(),
            "--platform".as_ref(),
            platform.as_ref(),
            tree.as_os_str(),
            archive.as_os_str(),
        ]));
        assert_eq!(report["source_version"], "2.21");
        assert_eq!(report["target_profile"], "platform-8.5.1.1150");
        assert_eq!(report["revision"], "format15");
    };

    let projected = scratch.join("projected.cf");
    let newer = scratch.join("1621.cf");
    for (platform, archive) in [("8.5.1.1150", &projected), ("8.5.1.1621", &newer)] {
        bootstrap(platform, archive);
        let rebuilt = scratch.join(&format!("rebuilt-{platform}"));
        ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            archive.as_os_str(),
            rebuilt.as_os_str(),
            "--platform".as_ref(),
            platform.as_ref(),
        ]));
        assert_same_tree(&tree, &rebuilt);
    }

    // The fixture generator loaded cfe_base XML 2.20 with an explicit
    // Version8_3_27 extension mode. The 2.21 export prints the reader
    // edition instead. Reproduce the original input for the byte check.
    let path = tree.join("Configuration.xml");
    let xml = fs::read_to_string(&path).unwrap();
    let reader_mode = "<ConfigurationExtensionCompatibilityMode>Version8_5_1</ConfigurationExtensionCompatibilityMode>";
    let source_mode = "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>";
    assert_eq!(xml.matches(reader_mode).count(), 1);
    fs::write(path, xml.replace(reader_mode, source_mode)).unwrap();
    let built = scratch.join("built.cf");
    bootstrap("8.5.1.1150", &built);

    let (theirs, ours) = (records(&original), records(&built));
    // Changing that declaration alone must change exactly its stored field.
    let mut row = parse_row_strict(&ours[CONFIGURATION_ROW]).unwrap();
    let fields = row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
        .as_list_mut()
        .unwrap()[1]
        .as_list_mut()
        .unwrap();
    let slot = cfg::property_slot(cfg::F_CONFIG_EXT_COMPAT_MODE).unwrap();
    assert_eq!(fields[slot], Brace::num(80327));
    fields[slot] = Brace::num(80501);
    assert_eq!(
        theirs.keys().collect::<Vec<_>>(),
        ours.keys().collect::<Vec<_>>()
    );
    // `version` lists the features as the platform's file does: none, at
    // compatibility 8.3.27, in the 8.3 format.
    assert_eq!(
        ours["version"],
        "\u{feff}{\r\n{216,0,\r\n{80327,0}\r\n}\r\n}".as_bytes()
    );
    assert_eq!(ours["version"], theirs["version"]);
    let differing = theirs
        .iter()
        .filter(|(name, bytes)| ours[*name] != **bytes)
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    // `versions`: one fresh generation uuid per row, by design; the same rows.
    // The Configuration row: the footer the platform writes on save and a
    // load from XML does not (see the evidence note).
    assert_eq!(differing, [CONFIGURATION_ROW, "versions"]);
    let names = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&ours["versions"]), names(&theirs["versions"]));
    let mut expected = ours.clone();
    expected.insert(CONFIGURATION_ROW.to_owned(), serialize_row(&row));
    for archive in [&projected, &newer] {
        let actual = records(archive);
        assert!(actual.keys().eq(expected.keys()));
        for (name, bytes) in &expected {
            if name == "versions" {
                assert_eq!(names(&actual[name]), names(bytes));
            } else {
                assert_eq!(&actual[name], bytes, "{name}");
            }
        }
    }
    let (ours_root, theirs_root) = (
        String::from_utf8_lossy(&ours[CONFIGURATION_ROW]).into_owned(),
        String::from_utf8_lossy(&theirs[CONFIGURATION_ROW]).into_owned(),
    );
    assert_eq!(
        ours_root.replace(
            "{0,\"\",\"\"}\r\n}\r\n}",
            "{1,\"\",\"\"},\r\n{-809843968}\r\n}\r\n}"
        ),
        theirs_root
    );
}

#[cfg(not(feature = "platform-oracle"))]
#[test]
fn base_free_bootstrap_ignores_research_entry_overrides() {
    let scratch = Scratch::new("research-overrides");
    let tree = scratch.join("tree");
    export_v85(&common::fixture(CASE).join("input.cf"), &tree);
    let built = scratch.join("built.cf");
    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap", "--base-free", "--platform", "8.5.1.1150"])
        .arg(&tree)
        .arg(&built)
        .env("PATH", "")
        .env(
            "IBCMD_RS_BASE_FREE_ENTRIES_FROM",
            scratch.join("missing.cf"),
        )
        .env(
            "IBCMD_RS_BASE_FREE_ENTRIES_ONLY",
            scratch.join("missing.txt"),
        )
        .env("IBCMD_RS_BASE_FREE_KEEP_OURS", "root")
        .output()
        .unwrap();
    ok(&run);
    let rebuilt = scratch.join("rebuilt");
    export_v85(&built, &rebuilt);
    assert_same_tree(&tree, &rebuilt);
}

#[test]
fn form_child_items_title_location_and_table_mark_required_complete_round_trip_8_5_1_1529() {
    let scratch = Scratch::new("issue-905");
    let tree = scratch.join("base-tree");
    export_v85(&common::fixture(CASE).join("input.cf"), &tree);

    // Keep the compatibility setting of the original issue #905 case.
    let cfg_path = tree.join("Configuration.xml");
    let cfg = fs::read_to_string(&cfg_path)
        .unwrap()
        .replace(
            "<CompatibilityMode>Version8_3_27</CompatibilityMode>",
            "<CompatibilityMode>Version8_5_1</CompatibilityMode>",
        )
        .replace(
            "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>",
            "<ConfigurationExtensionCompatibilityMode>Version8_5_1</ConfigurationExtensionCompatibilityMode>",
        );
    fs::write(&cfg_path, cfg).unwrap();

    let form_rel = "CommonForms/ФормаСлева/Ext/Form.xml";
    let form_path = tree.join(form_rel);
    let table_additions = |table: &str, base_id: u32| {
        format!(
            "\t\t\t<SearchStringAddition name=\"{table}СтрокаПоиска\" id=\"{id0}\">\r\n\
\t\t\t\t<AdditionSource>\r\n\
\t\t\t\t\t<Item>{table}</Item>\r\n\
\t\t\t\t\t<Type>SearchStringRepresentation</Type>\r\n\
\t\t\t\t</AdditionSource>\r\n\
\t\t\t\t<ContextMenu name=\"{table}СтрокаПоискаКонтекстноеМеню\" id=\"{id1}\"/>\r\n\
\t\t\t\t<ExtendedTooltip name=\"{table}СтрокаПоискаРасширеннаяПодсказка\" id=\"{id2}\"/>\r\n\
\t\t\t</SearchStringAddition>\r\n\
\t\t\t<ViewStatusAddition name=\"{table}СостояниеПросмотра\" id=\"{id3}\">\r\n\
\t\t\t\t<AdditionSource>\r\n\
\t\t\t\t\t<Item>{table}</Item>\r\n\
\t\t\t\t\t<Type>ViewStatusRepresentation</Type>\r\n\
\t\t\t\t</AdditionSource>\r\n\
\t\t\t\t<ContextMenu name=\"{table}СостояниеПросмотраКонтекстноеМеню\" id=\"{id4}\"/>\r\n\
\t\t\t\t<ExtendedTooltip name=\"{table}СостояниеПросмотраРасширеннаяПодсказка\" id=\"{id5}\"/>\r\n\
\t\t\t</ViewStatusAddition>\r\n\
\t\t\t<SearchControlAddition name=\"{table}УправлениеПоиском\" id=\"{id6}\">\r\n\
\t\t\t\t<AdditionSource>\r\n\
\t\t\t\t\t<Item>{table}</Item>\r\n\
\t\t\t\t\t<Type>SearchControl</Type>\r\n\
\t\t\t\t</AdditionSource>\r\n\
\t\t\t\t<ContextMenu name=\"{table}УправлениеПоискомКонтекстноеМеню\" id=\"{id7}\"/>\r\n\
\t\t\t\t<ExtendedTooltip name=\"{table}УправлениеПоискомРасширеннаяПодсказка\" id=\"{id8}\"/>\r\n\
\t\t\t</SearchControlAddition>\r\n",
            id0 = base_id,
            id1 = base_id + 1,
            id2 = base_id + 2,
            id3 = base_id + 3,
            id4 = base_id + 4,
            id5 = base_id + 5,
            id6 = base_id + 6,
            id7 = base_id + 7,
            id8 = base_id + 8,
        )
    };
    let make_form = |root_title_loc: &str, table1_mrc: &str, table2_mrc: &str, input_mrc: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcssch=\"http://v8.1c.ru/8.1/data-composition-system/schema\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.21\">\r\n\
{root_title_loc}\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\
\t<ChildItems>\r\n\
\t\t<Table name=\"OptionRows\" id=\"1\">\r\n\
\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n\
{table1_mrc}\t\t\t<DataPath>OptionRows</DataPath>\r\n\
\t\t\t<ContextMenu name=\"OptionRowsКонтекстноеМеню\" id=\"2\"/>\r\n\
\t\t\t<AutoCommandBar name=\"OptionRowsКоманднаяПанель\" id=\"3\"/>\r\n\
\t\t\t<ExtendedTooltip name=\"OptionRowsРасширеннаяПодсказка\" id=\"4\"/>\r\n\
{t1_additions}\t\t</Table>\r\n\
\t\t<Table name=\"RequiredRows\" id=\"14\">\r\n\
{table2_mrc}\t\t\t<DataPath>RequiredRows</DataPath>\r\n\
\t\t\t<ContextMenu name=\"RequiredRowsКонтекстноеМеню\" id=\"15\"/>\r\n\
\t\t\t<AutoCommandBar name=\"RequiredRowsКоманднаяПанель\" id=\"16\"/>\r\n\
\t\t\t<ExtendedTooltip name=\"RequiredRowsРасширеннаяПодсказка\" id=\"17\"/>\r\n\
{t2_additions}\t\t</Table>\r\n\
\t\t<InputField name=\"SampleInput\" id=\"27\">\r\n\
\t\t\t<DataPath>SampleValue</DataPath>\r\n\
{input_mrc}\t\t\t<ContextMenu name=\"SampleInputКонтекстноеМеню\" id=\"28\"/>\r\n\
\t\t\t<ExtendedTooltip name=\"SampleInputРасширеннаяПодсказка\" id=\"29\"/>\r\n\
\t\t</InputField>\r\n\
\t</ChildItems>\r\n\
\t<Attributes>\r\n\
\t\t<Attribute name=\"OptionRows\" id=\"1\">\r\n\
\t\t\t<Type>\r\n\
\t\t\t\t<v8:Type>v8:ValueTable</v8:Type>\r\n\
\t\t\t</Type>\r\n\
\t\t</Attribute>\r\n\
\t\t<Attribute name=\"RequiredRows\" id=\"2\">\r\n\
\t\t\t<Type>\r\n\
\t\t\t\t<v8:Type>v8:ValueTable</v8:Type>\r\n\
\t\t\t</Type>\r\n\
\t\t</Attribute>\r\n\
\t\t<Attribute name=\"SampleValue\" id=\"3\">\r\n\
\t\t\t<Type>\r\n\
\t\t\t\t<v8:Type>xs:string</v8:Type>\r\n\
\t\t\t\t<v8:StringQualifiers>\r\n\
\t\t\t\t\t<v8:Length>10</v8:Length>\r\n\
\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\r\n\
\t\t\t\t</v8:StringQualifiers>\r\n\
\t\t\t</Type>\r\n\
\t\t</Attribute>\r\n\
\t</Attributes>\r\n\
</Form>",
            t1_additions = table_additions("OptionRows", 5),
            t2_additions = table_additions("RequiredRows", 18),
        )
    };

    // 1. Control build without the new properties.
    fs::write(&form_path, make_form("", "", "", "")).unwrap();
    let control_cf = scratch.join("control.cf");
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        "--base-free".as_ref(),
        "--platform".as_ref(),
        "8.5.1.1529".as_ref(),
        tree.as_os_str(),
        control_cf.as_os_str(),
    ]));

    // 2. Direct `cf bootstrap --base-free --platform 8.5.1.1529` + `cf export --platform 8.5.1.1529`
    //    across Left / LeftIfPossible / Top and Table/InputField MarkRequiredComplete.
    for (title_loc, t1_mrc, t2_mrc, inp_mrc) in [
        ("Top", "false", "true", "true"),
        ("LeftIfPossible", "true", "false", "false"),
        ("Left", "false", "true", "false"),
    ] {
        let src_dir = scratch.join(&format!("src-{title_loc}"));
        let export_control = ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            control_cf.as_os_str(),
            src_dir.as_os_str(),
            "--platform".as_ref(),
            "8.5.1.1529".as_ref(),
        ]));
        assert_eq!(export_control["source_version"], "2.21");
        fs::write(
            src_dir.join(form_rel),
            make_form(
                &format!("\t<ChildItemsTitleLocation>{title_loc}</ChildItemsTitleLocation>\r\n"),
                &format!("\t\t\t<MarkRequiredComplete>{t1_mrc}</MarkRequiredComplete>\r\n"),
                &format!("\t\t\t<MarkRequiredComplete>{t2_mrc}</MarkRequiredComplete>\r\n"),
                &format!("\t\t\t<MarkRequiredComplete>{inp_mrc}</MarkRequiredComplete>\r\n"),
            ),
        )
        .unwrap();

        let compiled_cf = scratch.join(&format!("compiled-{title_loc}.cf"));
        ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "bootstrap".as_ref(),
            "--base-free".as_ref(),
            "--platform".as_ref(),
            "8.5.1.1529".as_ref(),
            src_dir.as_os_str(),
            compiled_cf.as_os_str(),
        ]));

        // Compiled .0 blob must differ from control .cf (properties were actually written).
        let (ctrl_recs, comp_recs) = (records(&control_cf), records(&compiled_cf));
        let form_blob_name = comp_recs
            .keys()
            .find(|name| name.ends_with(".0") && comp_recs[*name] != ctrl_recs[*name])
            .expect("compiled form .0 blob must differ from control");
        assert!(form_blob_name.ends_with(".0"));

        let exported_dir = scratch.join(&format!("exported-{title_loc}"));
        ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            compiled_cf.as_os_str(),
            exported_dir.as_os_str(),
            "--platform".as_ref(),
            "8.5.1.1529".as_ref(),
        ]));
        let exported_form = fs::read_to_string(exported_dir.join(form_rel)).unwrap();
        assert!(
            exported_form.contains(&format!(
                "<ChildItemsTitleLocation>{title_loc}</ChildItemsTitleLocation>"
            )),
            "{exported_form}"
        );
        let t1_start = exported_form.find("<Table name=\"OptionRows\"").unwrap();
        let t1_end = t1_start + exported_form[t1_start..].find("</Table>").unwrap();
        let t1_slice = &exported_form[t1_start..t1_end];
        assert!(
            t1_slice.contains(&format!(
                "<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n\t\t\t<MarkRequiredComplete>{t1_mrc}</MarkRequiredComplete>"
            )),
            "{t1_slice}"
        );
        let t2_start = exported_form.find("<Table name=\"RequiredRows\"").unwrap();
        let t2_end = t2_start + exported_form[t2_start..].find("</Table>").unwrap();
        let t2_slice = &exported_form[t2_start..t2_end];
        assert!(
            t2_slice.contains(&format!(
                "<MarkRequiredComplete>{t2_mrc}</MarkRequiredComplete>"
            )),
            "{t2_slice}"
        );
        let inp_start = exported_form
            .find("<InputField name=\"SampleInput\"")
            .unwrap();
        let inp_end = inp_start + exported_form[inp_start..].find("</InputField>").unwrap();
        let inp_slice = &exported_form[inp_start..inp_end];
        assert!(
            inp_slice.contains(&format!(
                "<MarkRequiredComplete>{inp_mrc}</MarkRequiredComplete>"
            )),
            "{inp_slice}"
        );
    }

    // 3. Indexed `cf export --index --platform 8.5.1.1529` -> edit Form.xml -> `cf load --base`.
    let indexed_dir = scratch.join("indexed");
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "export".as_ref(),
        control_cf.as_os_str(),
        indexed_dir.as_os_str(),
        "--platform".as_ref(),
        "8.5.1.1529".as_ref(),
        "--index".as_ref(),
    ]));
    let indexed_form_path = indexed_dir.join(form_rel);
    let indexed_form = fs::read_to_string(&indexed_form_path).unwrap();
    let edited_form = indexed_form
        .replace(
            "\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n",
            "\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n",
        )
        .replace(
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n\t\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n",
        );
    assert_ne!(indexed_form, edited_form);
    fs::write(&indexed_form_path, &edited_form).unwrap();

    let loaded_cf = scratch.join("loaded.cf");
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "load".as_ref(),
        indexed_dir.as_os_str(),
        loaded_cf.as_os_str(),
        "--base".as_ref(),
        control_cf.as_os_str(),
        "--platform".as_ref(),
        "8.5.1.1529".as_ref(),
    ]));
    assert!(loaded_cf.exists());

    let loaded_export = scratch.join("loaded-export");
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "export".as_ref(),
        loaded_cf.as_os_str(),
        loaded_export.as_os_str(),
        "--platform".as_ref(),
        "8.5.1.1529".as_ref(),
    ]));
    assert_eq!(
        fs::read_to_string(loaded_export.join(form_rel)).unwrap(),
        edited_form
    );
}

#[test]
fn form_222_bootstrap_exports_the_stored_group_in_each_dialect() {
    let scratch = Scratch::new("form-222");
    let tree = scratch.join("source");
    let archive = scratch.join("built.cf");
    let export = |input: &Path, output: &Path, platform: &str| {
        ok(&ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            input.as_os_str(),
            output.as_os_str(),
            "--platform".as_ref(),
            platform.as_ref(),
        ]))
    };
    export(&common::fixture(CASE).join("input.cf"), &tree, "8.5.4");
    // The 8.3.27 reader projects a V76 root at compatibility 8.3.27
    // with Taxi (3, 3). The home-page fixture uses (2, 2).
    let configuration = tree.join("Configuration.xml");
    let xml = fs::read_to_string(&configuration).unwrap();
    let original = "<InterfaceCompatibilityMode>TaxiEnableVersion8_2</InterfaceCompatibilityMode>";
    let taxi = "<InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>";
    assert!(xml.contains(original));
    fs::write(configuration, xml.replace(original, taxi)).unwrap();

    let relative = "CommonForms/ФормаСлева/Ext/Form.xml";
    let group = "<Group>AutoScreenTypeSensitive</Group>";
    fs::write(
        tree.join(relative),
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22">
            {group}<AutoCommandBar name="Bar" id="-1"/>
            <ChildItems><UsualGroup name="Section" id="1">
            <Group>HorizontalIfPossible</Group>
            <ControlRepresentation>Button</ControlRepresentation>
            <Representation>WeakSeparation</Representation>
            <ExtendedTooltip name="Tip" id="2"/>
            </UsualGroup></ChildItems><Attributes/></Form>"#
        ),
    )
    .unwrap();
    ok(&ibcmd_rs(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        "--base-free".as_ref(),
        "--platform=8.5.4".as_ref(),
        tree.as_os_str(),
        archive.as_os_str(),
    ]));
    for (platform, version, extension) in [
        ("8.5.4", "2.22", "Version8_5_4"),
        ("8.5.1.1150", "2.21", "Version8_5_1"),
        ("8.3.27.2214", "2.20", "Version8_3_27"),
    ] {
        let output = scratch.join(version);
        assert_eq!(
            export(&archive, &output, platform)["source_version"],
            version
        );
        let configuration = fs::read_to_string(output.join("Configuration.xml")).unwrap();
        assert!(configuration.contains(taxi), "{version}");
        assert!(configuration.contains("<CompatibilityMode>Version8_3_27</CompatibilityMode>"));
        assert!(configuration.contains(&format!(
            "<ConfigurationExtensionCompatibilityMode>{extension}</ConfigurationExtensionCompatibilityMode>"
        )));
        let xml = fs::read_to_string(output.join(relative)).unwrap();
        assert!(xml.contains(&format!(r#"version="{version}""#)), "{xml}");
        for property in [
            group,
            "<Group>HorizontalIfPossible</Group>",
            "<ControlRepresentation>Button</ControlRepresentation>",
            "<Representation>WeakSeparation</Representation>",
        ] {
            assert_eq!(xml.contains(property), version != "2.20", "{xml}");
        }
        assert_eq!(
            xml.contains("<ControlRepresentation>Picture</ControlRepresentation>"),
            version == "2.20",
            "{xml}"
        );
    }
}

#[test]
fn file_854_cf_profile_selects_native_loadable_container() {
    let scratch = common::temp_dir("file-854-cf-profile");
    fs::create_dir_all(&*scratch).unwrap();
    let xml = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage-records/platform-854/xml");
    for (tag, platform, extra, revision, target) in [
        (
            "release",
            "8.5.4",
            &[][..],
            "format15",
            "platform-8.5.4.2072",
        ),
        (
            "build",
            "8.5.4.2072",
            &[][..],
            "format15",
            "platform-8.5.4.2072",
        ),
        (
            "release-profile",
            "8.5.4.2145",
            &[][..],
            "format15",
            "platform-8.5.4.2072",
        ),
        (
            "explicit",
            "8.5.4",
            &[
                "--revision=format16",
                "--target-profile=platform-8.3.27.1989",
            ][..],
            "format16",
            "platform-8.3.27.1989",
        ),
    ] {
        let archive = scratch.join(format!("{tag}.cf"));
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "bootstrap", "--platform", platform])
            .args(extra)
            .arg(&xml)
            .arg(&archive)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["source_version"], "2.22");
        assert_eq!(report["revision"], revision);
        assert_eq!(report["target_profile"], target);
        let reader =
            ibcmd_v8::reader::StreamingReader::open_default(fs::File::open(&archive).unwrap())
                .unwrap();
        let physical = match revision {
            "format15" => ibcmd_v8::format::Revision::Format15,
            "format16" => ibcmd_v8::format::Revision::Format16,
            _ => unreachable!(),
        };
        assert_eq!(reader.index().revision, physical);
        let converted = scratch.join(tag);
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .arg("convert")
            .arg(&archive)
            .arg(&converted)
            .args([
                "--source-format=cf",
                "--target-format=xml",
                "--source-profile=platform-8.5.4.2072",
                "--target-profile=xml-2.22",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_same_tree(&xml, &converted);
    }
}
