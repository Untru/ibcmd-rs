//! `cf load` of edits a module overlay cannot carry -- `Form.xml`, metadata
//! XML, templates, added and removed objects: the edited objects are compiled
//! from the tree against the base's own rows (the staging compiler, offline).
//! The loaded file exports the edited tree with native BSL source-file framing.

use crate::common;

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn load(tree: &Path, output: &Path, base: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "load"])
        .arg(tree)
        .arg(output)
        .arg("--base")
        .arg(base)
        .output()
        .expect("run ibcmd-rs")
}

fn exported(fixture: &str, input: &str, tag: &str) -> (PathBuf, common::Scratch) {
    let base = common::fixture(fixture).join(input);
    let tree = common::temp_dir(tag);
    let run = common::export(&base, &tree);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    (base, tree)
}

fn fresh_output(tag: &str, ext: &str) -> common::Scratch {
    common::temp_file(tag, ext)
}

/// Loads `tree` onto `base` and checks the result exports back to `tree`.
fn assert_loads_back(tree: &Path, base: &Path, tag: &str, ext: &str) -> serde_json::Value {
    load_back(tree, base, tag, ext, false).0
}

/// [`assert_loads_back`] for a tree whose objects came or went: its
/// ConfigDumpInfo.xml is stale, so it is left out; the exported one is
/// returned for the caller to check.
fn assert_loads_back_objects(
    tree: &Path,
    base: &Path,
    tag: &str,
    ext: &str,
) -> (serde_json::Value, String) {
    let (report, dump_info, _) = load_back(tree, base, tag, ext, true);
    (report, dump_info)
}

fn load_back(
    tree: &Path,
    base: &Path,
    tag: &str,
    ext: &str,
    objects_changed: bool,
) -> (serde_json::Value, String, common::Scratch) {
    let out = fresh_output(&format!("{tag}-out"), ext);
    let run = load(tree, &out, base);
    assert!(
        run.status.success(),
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let back = common::temp_dir(&format!("{tag}-back"));
    let exported = common::export(&out, &back);
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    if objects_changed {
        let _ = fs::remove_file(tree.join("ConfigDumpInfo.xml"));
    }
    let dump_info = fs::read_to_string(back.join("ConfigDumpInfo.xml")).unwrap_or_default();
    if ext == "cfe" {
        // Native file-CFE export has no database dump-info document. The
        // extension test below validates every new configinfo SHA-1 instead.
        assert!(!back.join("ConfigDumpInfo.xml").exists());
    } else if objects_changed {
        fs::remove_file(back.join("ConfigDumpInfo.xml")).unwrap();
    }
    assert_same_but_versions(tree, &back);
    (serde_json::from_slice(&run.stdout).unwrap(), dump_info, out)
}

/// The trees are equal but for the configVersion values of
/// ConfigDumpInfo.xml: a compiled entry gets a new generation. The tree's
/// ConfigDumpInfo.xml is derived and goes stale when objects come or go;
/// `assert_loads_back_objects` checks those against the file.
fn assert_same_but_versions(expected: &Path, actual: &Path) {
    let strip = |files: std::collections::BTreeMap<String, Vec<u8>>| {
        files
            .into_iter()
            .filter(|(path, _)| !path.starts_with(".ibcmd/"))
            .map(|(path, bytes)| {
                if path != "ConfigDumpInfo.xml" {
                    return (path, bytes);
                }
                let text = String::from_utf8(bytes).unwrap();
                let mut out = String::new();
                let mut rest = text.as_str();
                while let Some(at) = rest.find("configVersion=\"") {
                    out.push_str(&rest[..at]);
                    let tail = &rest[at + 15..];
                    rest = &tail[tail.find('"').unwrap() + 1..];
                }
                out.push_str(rest);
                (path, out.into_bytes())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let (left, right) = (strip(common::files(expected)), strip(common::files(actual)));
    let differ = left
        .keys()
        .chain(right.keys())
        .filter(|path| left.get(*path) != right.get(*path))
        .collect::<std::collections::BTreeSet<_>>();
    assert!(differ.is_empty(), "differ: {differ:?}");
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{} lacks {from}", path.display());
    fs::write(path, text.replacen(from, to, 1)).unwrap();
}

#[test]
fn a_form_xml_edit_of_a_configuration_loads() {
    let (base, tree) = exported("choice_list_dates", "input.cf", "compiled-form");
    edit(
        &tree.join("CommonForms/ФормаДаты/Ext/Form.xml"),
        "2024-01-01T00:00:00",
        "2025-02-03T04:05:06",
    );
    let report = assert_loads_back(&tree, &base, "compiled-form", "cf");
    assert_eq!(
        report["compiled_objects"],
        serde_json::json!(["CommonForms/ФормаДаты"])
    );
}

#[test]
fn a_metadata_property_edit_of_a_configuration_loads() {
    let (base, tree) = exported("choice_list_dates", "input.cf", "compiled-synonym");
    edit(
        &tree.join("CommonForms/ФормаДаты.xml"),
        "<Synonym/>",
        "<Synonym>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Даты</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</Synonym>",
    );
    assert_loads_back(&tree, &base, "compiled-synonym", "cf");
}

fn packed_entries(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let archive = ibcmd_cf::archive::decode_packed_archive(
        fs::File::open(path).unwrap(),
        ibcmd_core::limits::ResourceLimits::for_input_bytes(fs::metadata(path).unwrap().len()),
        ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap();
    ibcmd_rs::external::export::entries_of(&archive)
        .into_iter()
        .collect()
}

type NumberingFixture = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const ADOPTED_NUMBERING_FIXTURES: [NumberingFixture; 3] = [
    (
        "adopted/document_children",
        "Documents/Документ.xml",
        &[
            ("NumberType", "1"),
            ("NumberLength", "9"),
            ("NumberAllowedLength", "1"),
            ("CheckUnique", "1"),
        ],
    ),
    (
        "adopted/catalog_object_module",
        "Catalogs/Справочник.xml",
        &[
            ("CodeType", "1"),
            ("CodeLength", "9"),
            ("DescriptionLength", "25"),
            ("CodeAllowedLength", "1"),
        ],
    ),
    (
        "adopted/exchange_plan",
        "ExchangePlans/План.xml",
        &[
            ("CodeLength", "9"),
            ("DescriptionLength", "25"),
            ("CodeAllowedLength", "1"),
        ],
    ),
];

fn assert_numbering_snapshot(
    cfe: &Path,
    descriptor: &[u8],
    fields: &[(&str, &str)],
) -> ibcmd_rs::extension::adoption::Adoption {
    use ibcmd_restructure_engine::restructure::catalog::record_positions;
    use ibcmd_rs::{
        extension::adoption,
        metadata_model::brace::{self, Brace},
    };

    let source = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(descriptor).unwrap();
    let packed = packed_entries(cfe);
    let mut plain = Vec::new();
    flate2::read::DeflateDecoder::new(packed[&source.uuid].as_slice())
        .read_to_end(&mut plain)
        .unwrap();
    let plain_text = std::str::from_utf8(&plain).unwrap();
    let state = adoption::parse(adoption::header_of(plain_text, &source.uuid).unwrap()).unwrap();
    assert!(state.adopted);
    let row = brace::parse_row(&plain).unwrap();
    let values = row.as_list().unwrap()[1].as_list().unwrap();
    let tag = values[0].as_atom().unwrap().parse().unwrap();
    let (positions, _) = record_positions(&source.kind, tag).unwrap();
    for &(name, expected) in fields {
        assert_eq!(
            values.get(positions[name]).and_then(Brace::as_atom),
            Some(expected),
            "{}.{name}",
            source.kind
        );
        if let Some(guid) =
            ibcmd_dump::mssql_dump::extension::properties::guid_for(&source.kind, name)
        {
            assert_eq!(state.state(guid), None, "{}.{name}", source.kind);
        }
    }
    state
}

#[test]
fn adopted_numbering_snapshots_survive_xml_bootstrap() {
    for (fixture, path, fields) in ADOPTED_NUMBERING_FIXTURES {
        let (native, tree) = exported(fixture, "input.cfe", "adopted-numbering");
        let mut descriptor = fs::read_to_string(tree.join(path)).unwrap();
        let state = assert_numbering_snapshot(&native, descriptor.as_bytes(), fields);
        for (property, _) in fields {
            assert!(!descriptor.contains(&format!("<{property}>")), "{path}");
        }
        if fixture == "adopted/exchange_plan" {
            // Exercise the numbering independently of an extended content list.
            fs::remove_file(tree.join("ExchangePlans/План/Ext/Content.xml")).unwrap();
            let start = descriptor.find("\t\t\t<xr:PropertyState>").unwrap();
            let tail = "\t\t\t</xr:PropertyState>\r\n";
            let end = start + descriptor[start..].find(tail).unwrap() + tail.len();
            assert!(descriptor[start..end].contains("<xr:Property>Content</xr:Property>"));
            descriptor.replace_range(start..end, "");
            fs::write(tree.join(path), &descriptor).unwrap();
        }
        let output = fresh_output("adopted-numbering-bootstrap", "cfe");
        let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "bootstrap"])
            .arg(&*tree)
            .arg(&*output)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{path}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let rebuilt = assert_numbering_snapshot(&output, descriptor.as_bytes(), fields);
        assert_eq!(rebuilt.extended_object, state.extended_object);
        if fixture != "adopted/exchange_plan" {
            assert_eq!(rebuilt, state, "{path}");
        }
        let back = common::temp_dir("adopted-numbering-readback");
        let run = common::export(&output, &back);
        assert!(
            run.status.success(),
            "{path}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            fs::read(back.join(path)).unwrap(),
            descriptor.as_bytes(),
            "{path}"
        );
    }
}

#[test]
fn adopted_numbering_snapshots_survive_localized_load() {
    for (fixture, path, fields) in ADOPTED_NUMBERING_FIXTURES {
        let (base, tree) = exported(fixture, "input.cfe", "adopted-numbering-load");
        let descriptor = fs::read(tree.join(path)).unwrap();
        let id = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&descriptor)
            .unwrap()
            .uuid;
        let base_rows = packed_entries(&base);
        let state = assert_numbering_snapshot(&base, &descriptor, fields);

        edit(
            &tree.join("Configuration.xml"),
            "<Comment/>",
            "<Comment>Localized extension</Comment>",
        );
        let (_, _, output) = load_back(&tree, &base, "adopted-untouched-numbering", "cfe", false);
        assert_eq!(packed_entries(&output)[&id], base_rows[&id], "{path}");

        edit(
            &tree.join(path),
            "<Comment/>",
            "<Comment>Localized object</Comment>",
        );
        let (_, _, output) = load_back(&tree, &base, "adopted-edited-numbering", "cfe", false);
        assert_eq!(
            assert_numbering_snapshot(&output, &descriptor, fields),
            state,
            "{path}"
        );
        let updated = packed_entries(&output);
        assert_ne!(updated[&id], base_rows[&id], "{path}");
        let root = fs::read(tree.join("Configuration.xml")).unwrap();
        let conf = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&root).unwrap();
        for (name, bytes) in &base_rows {
            if name != "configinfo" && name != &id && name != &conf.uuid {
                assert_eq!(&updated[name], bytes, "{path}: {name}");
            }
        }
    }
}

#[test]
fn adopted_numbering_snapshot_refuses_to_recompile_an_existing_owner() {
    let (base, tree) = exported(
        "adopted/form_events",
        "input.cfe",
        "adopted-numbering-owner",
    );
    let owner = "Catalogs/Справочник";
    for suffix in [".xml", "/Ext/Form.xml", "/Ext/Form/Module.bsl"] {
        fs::remove_file(tree.join(format!("{owner}/Forms/ФормаЭлемента{suffix}"))).unwrap();
    }
    edit(
        &tree.join(format!("{owner}.xml")),
        "<Form>ФормаЭлемента</Form>",
        "",
    );
    let output = fresh_output("adopted-numbering-owner-out", "cfe");
    let run = load(&tree, &output, &base);
    assert!(!run.status.success());
    let diagnostic = String::from_utf8_lossy(&run.stderr);
    assert!(
        diagnostic.contains("preserving the native adopted snapshot"),
        "{diagnostic}"
    );
    assert!(!output.exists());
}

#[test]
fn an_object_s_unchanged_bodies_stay_byte_for_byte() {
    // Only the form's metadata changes: its body entry is the base's, not a
    // recompiled one (a recompile may lose what the compiler cannot read).
    let (base, tree) = exported("choice_list_dates", "input.cf", "compiled-kept");
    edit(
        &tree.join("CommonForms/ФормаДаты.xml"),
        "<Comment/>",
        "<Comment>x</Comment>",
    );
    let (_, _, out) = load_back(&tree, &base, "compiled-kept", "cf", false);
    let (before, after) = (packed_entries(&base), packed_entries(&out));
    let body = "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21.0";
    assert_eq!(before[body], after[body]);
    assert_ne!(
        before["5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21"],
        after["5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21"]
    );
}

#[test]
fn an_added_common_module_of_a_configuration_loads() {
    let (base, tree) = exported("choice_list_dates", "input.cf", "compiled-added");
    let template = fs::read_to_string(
        common::fixture("test_extension").join("expected/CommonModules/ТестРасширение_Модуль.xml"),
    )
    .unwrap();
    let module = template
        .replace(
            "554f39c6-e029-4ee0-8535-8c15291a6a3f",
            "0a1b2c3d-4e5f-4a6b-8c7d-8e9f0a1b2c3d",
        )
        .replace("ТестРасширение_Модуль", "НовыйМодуль");
    fs::create_dir_all(tree.join("CommonModules/НовыйМодуль/Ext")).unwrap();
    fs::write(tree.join("CommonModules/НовыйМодуль.xml"), module).unwrap();
    fs::write(
        tree.join("CommonModules/НовыйМодуль/Ext/Module.bsl"),
        "\u{feff}Процедура Новая() Экспорт\r\nКонецПроцедуры\r\n",
    )
    .unwrap();
    edit(
        &tree.join("Configuration.xml"),
        "\t\t\t<CommonForm>ФормаДаты</CommonForm>",
        "\t\t\t<CommonModule>НовыйМодуль</CommonModule>\r\n\t\t\t<CommonForm>ФормаДаты</CommonForm>",
    );
    let (report, dump_info) = assert_loads_back_objects(&tree, &base, "compiled-added", "cf");
    assert!(
        dump_info.contains("id=\"0a1b2c3d-4e5f-4a6b-8c7d-8e9f0a1b2c3d.0\""),
        "{dump_info}"
    );
    assert_eq!(
        report["compiled_objects"],
        serde_json::json!(["CommonModules/НовыйМодуль", "Configuration.xml"])
    );
}

#[test]
fn a_removed_common_form_of_a_configuration_loads() {
    let (base, tree) = exported("choice_list_dates", "input.cf", "compiled-removed");
    fs::remove_file(tree.join("CommonForms/ФормаДаты.xml")).unwrap();
    fs::remove_dir_all(tree.join("CommonForms")).unwrap();
    edit(
        &tree.join("Configuration.xml"),
        "\r\n\t\t\t<CommonForm>ФормаДаты</CommonForm>",
        "",
    );
    let (report, dump_info, out) = load_back(&tree, &base, "compiled-removed", "cf", true);
    assert!(!dump_info.contains("5b6f3a52"), "{dump_info}");
    assert_eq!(
        report["removed_objects"],
        serde_json::json!(["CommonForms/ФормаДаты"])
    );
    assert!(
        !packed_entries(&out)
            .keys()
            .any(|key| key.starts_with("5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21"))
    );
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The configinfo's `"<entry>",<digest>` pairs.
fn configinfo_digests(
    entries: &std::collections::BTreeMap<String, Vec<u8>>,
) -> std::collections::BTreeMap<String, String> {
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(entries["configinfo"].as_slice())
        .read_to_string(&mut text)
        .unwrap();
    let block = &text[text.rfind("\n{").unwrap() + 2..];
    let fields = block
        .trim_end()
        .trim_end_matches('}')
        .split(',')
        .skip(1)
        .collect::<Vec<_>>();
    fields
        .chunks(2)
        .map(|pair| {
            (
                pair[0].trim().trim_matches('"').to_owned(),
                pair[1].trim().to_owned(),
            )
        })
        .collect()
}

fn sha1_base64(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    base64(&Sha1::digest(bytes))
}

#[test]
fn an_extension_metadata_edit_loads_with_its_configinfo_digest() {
    let (base, tree) = exported("test_extension", "input.cfe", "compiled-ext");
    edit(
        &tree.join("CommonModules/ТестРасширение_Модуль.xml"),
        "<Comment/>",
        "<Comment>правка</Comment>",
    );
    let (_, _, out) = load_back(&tree, &base, "compiled-ext", "cfe", false);
    let entries = packed_entries(&out);
    let digests = configinfo_digests(&entries);
    let key = "554f39c6-e029-4ee0-8535-8c15291a6a3f";
    assert_eq!(digests[key], sha1_base64(&entries[key]));
    assert_ne!(packed_entries(&base)[key], entries[key]);
}

#[test]
fn an_added_common_module_of_an_extension_is_listed_in_configinfo() {
    let (base, tree) = exported("test_extension", "input.cfe", "compiled-ext-added");
    let module = fs::read_to_string(tree.join("CommonModules/ТестРасширение_Модуль.xml"))
        .unwrap()
        .replace(
            "554f39c6-e029-4ee0-8535-8c15291a6a3f",
            "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
        )
        .replace("ТестРасширение_Модуль", "ТестРасширение_Второй");
    fs::create_dir_all(tree.join("CommonModules/ТестРасширение_Второй/Ext")).unwrap();
    fs::write(tree.join("CommonModules/ТестРасширение_Второй.xml"), module).unwrap();
    fs::write(
        tree.join("CommonModules/ТестРасширение_Второй/Ext/Module.bsl"),
        "\u{feff}Процедура Вторая() Экспорт\r\nКонецПроцедуры\r\n",
    )
    .unwrap();
    edit(
        &tree.join("Configuration.xml"),
        "<CommonModule>ТестРасширение_Модуль</CommonModule>",
        "<CommonModule>ТестРасширение_Модуль</CommonModule>\r\n\t\t\t<CommonModule>ТестРасширение_Второй</CommonModule>",
    );
    let (_, _, out) = load_back(&tree, &base, "compiled-ext-added", "cfe", true);
    let entries = packed_entries(&out);
    let digests = configinfo_digests(&entries);
    for key in [
        "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
        "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d.0",
    ] {
        assert_eq!(digests.get(key), Some(&sha1_base64(&entries[key])), "{key}");
    }
    assert_eq!(digests.len(), entries.len() - 1);
}

/// A copy of the platform's dump of an edited tree
/// (`_onecdec/make_edit_fixtures.py`).
fn platform_edited_tree(case: &str, tag: &str) -> common::Scratch {
    let tree = common::temp_dir(tag);
    let source = common::fixture("edits").join(case).join("tree");
    for (path, bytes) in common::files(&source) {
        let target = tree.join(&path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    tree
}

#[test]
fn an_own_attribute_added_to_an_adopted_document_loads() {
    let base = common::fixture("adopted/document_children").join("input.cfe");
    let tree = platform_edited_tree("ext_own_attribute", "compiled-own-attr");
    let (report, _, result) = load_back(&tree, &base, "compiled-own-attr", "cfe", true);
    assert_eq!(
        report["compiled_objects"],
        serde_json::json!(["Documents/Документ"])
    );

    use ibcmd_rs::metadata_model::{
        brace::{self, Brace},
        export::names::own_header,
    };
    use std::io::Read;
    let owner = "e1000000-0000-4000-8000-000000000001";
    let read_owner = |path: &Path| {
        let entries = packed_entries(path);
        let mut bytes = Vec::new();
        flate2::read::DeflateDecoder::new(entries[owner].as_slice())
            .read_to_end(&mut bytes)
            .unwrap();
        brace::parse_row(&bytes).unwrap()
    };
    let original = read_owner(&base);
    let mut updated = read_owner(&result);
    let class =
        ibcmd_restructure_engine::restructure::object::ObjectKind::Document.attribute_class();
    let collection = updated
        .as_list_mut()
        .unwrap()
        .iter_mut()
        .filter_map(Brace::as_list_mut)
        .find(|items| items.first().and_then(Brace::as_atom) == Some(class))
        .unwrap();
    let added = collection.pop().unwrap();
    assert_eq!(
        own_header(&added).unwrap().0,
        "e1000000-0000-4000-8000-000000000009"
    );
    collection[1] = Brace::atom(collection.len() - 2);
    assert_eq!(updated, original);
}

#[test]
fn an_adopted_tabular_section_added_to_an_adopted_catalog_loads() {
    let tag = "compiled-adopted-section";
    let (base, tree) = exported("adopted/catalog_object_module", "input.cfe", tag);
    let donor = common::fixture("adopted/document_children").join("Documents/Документ.xml");
    let donor = fs::read_to_string(donor).unwrap();
    let start = donor.find("\t\t\t<TabularSection ").unwrap();
    let close = "\t\t\t</TabularSection>";
    let end = start + donor[start..].find(close).unwrap() + close.len();
    let section = donor[start..end]
        .replace("DocumentTabularSection", "CatalogTabularSection")
        .replace(".Документ.", ".Справочник.");
    let path = "Catalogs/Справочник.xml";
    let original_xml = fs::read(tree.join(path)).unwrap();
    edit(
        &tree.join(path),
        "<ChildObjects/>",
        &format!("<ChildObjects>\r\n{section}\r\n\t\t</ChildObjects>"),
    );
    let (report, _, output) = load_back(&tree, &base, tag, "cfe", true);
    assert_eq!(
        report["compiled_objects"],
        serde_json::json!(["Catalogs/Справочник"])
    );

    use ibcmd_restructure_engine::restructure::caches::facts::TABULAR_SECTIONS;
    use ibcmd_rs::metadata_model::brace::{self, Brace};
    let owner = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&original_xml)
        .unwrap()
        .uuid;
    let read_owner = |path: &Path| {
        let entries = packed_entries(path);
        let mut decoded = Vec::new();
        flate2::read::DeflateDecoder::new(entries[&owner].as_slice())
            .read_to_end(&mut decoded)
            .unwrap();
        brace::parse_row(&decoded).unwrap()
    };
    let base_row = read_owner(&base);
    let mut new_row = read_owner(&output);
    let is_section_collection = |item: &Brace| {
        item.as_list()
            .and_then(|items| items.first())
            .and_then(Brace::as_atom)
            == Some(TABULAR_SECTIONS)
    };
    let items = new_row.as_list_mut().unwrap();
    let at = items.iter().position(is_section_collection).unwrap();
    if let Some(old) = base_row
        .as_list()
        .unwrap()
        .iter()
        .find(|item| is_section_collection(item))
    {
        items[at] = old.clone();
    } else {
        items.remove(at);
        items[2] = Brace::atom(items[2].as_atom().unwrap().parse::<usize>().unwrap() - 1);
    }
    assert_eq!(new_row, base_row, "changed the existing adopted snapshot");
}

#[test]
fn a_mixed_adopted_edit_is_verified_before_the_destination_is_touched() {
    let base = common::fixture("adopted/document_children").join("input.cfe");
    let tree = platform_edited_tree("ext_own_attribute", "compiled-mixed-adoption");
    edit(
        &tree.join("Documents/Документ.xml"),
        "<v8:Digits>10</v8:Digits>",
        "<v8:Digits>11</v8:Digits>",
    );
    let out = fresh_output("compiled-mixed-adoption-out", "cfe");
    let sentinel = b"existing output";
    fs::write(&out, sentinel).unwrap();

    let error = ibcmd_rs::load::load_onto_base(
        &tree,
        &base,
        &out,
        ibcmd_rs::cli::InfobaseConfigSourceVersion::V2_20,
    )
    .unwrap_err();
    let stderr = error.to_string();
    assert!(stderr.contains("does not export back"), "{stderr}");
    assert!(stderr.contains("Documents/Документ.xml"), "{stderr}");
    assert_eq!(fs::read(&out).unwrap(), sentinel);

    fs::remove_file(&out).unwrap();
    assert!(!load(&tree, &out, &base).status.success());
    assert!(!out.exists());
}

#[test]
fn removing_an_existing_attribute_from_an_adopted_document_verifies_the_edited_tree() {
    let (base, tree) = exported(
        "adopted/document_children",
        "input.cfe",
        "compiled-removed-adoption",
    );
    let xml = tree.join("Documents/Документ.xml");
    let mut source = fs::read_to_string(&xml).unwrap();
    let start = source.find("\t\t\t<Attribute ").unwrap();
    let end_tag = "\t\t\t</Attribute>";
    let end = start + source[start..].find(end_tag).unwrap() + end_tag.len();
    // Leaving a blank line is a separate byte-level change. Verification
    // must still reject it and leave the destination unpublished.
    let mut extra_line = source.clone();
    extra_line.replace_range(start..end, "");
    fs::write(&xml, extra_line).unwrap();
    let out = fresh_output("compiled-removed-adoption-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("Documents/Документ.xml"), "{stderr}");
    assert!(
        stderr.contains("does not export back to the edited tree"),
        "{stderr}"
    );
    assert!(!out.exists());

    let next_line = end + source[end..].find('\n').unwrap() + 1;
    source.replace_range(start..next_line, "");
    fs::write(&xml, source).unwrap();
    assert_loads_back_objects(&tree, &base, "compiled-remove-attribute", "cfe");
}

#[test]
fn a_root_property_edit_of_an_external_data_processor_loads() {
    let (base, tree) = exported("test_processor", "input.epf", "compiled-epf-root");
    edit(
        &tree.join("ТестОбработка.xml"),
        "<Comment/>",
        "<Comment>правка</Comment>",
    );
    let report = assert_loads_back(&tree, &base, "compiled-epf-root", "epf");
    assert_eq!(report["applied"], serde_json::json!(["ТестОбработка.xml"]));
}

#[test]
fn a_help_caption_edit_of_an_external_data_processor_loads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage-records/epf-help-links");
    let temp = common::Scratch::new("compiled-epf-help");
    let base = temp.join("input.epf");
    let tree = temp.join("edited");
    fs::write(
        &base,
        crate::coverage_corpus::decode_base64(&fs::read(root.join("input.epf.b64")).unwrap()),
    )
    .unwrap();
    let run = common::export(&base, &tree);
    assert!(run.status.success(), "{run:?}");
    common::assert_tree_eq(&root.join("expected"), &tree);

    let page = "ТестСправка/Ext/Help/ru.html";
    edit(&tree.join(page), "своя страница", "обновлённая страница");
    let report = assert_loads_back(&tree, &base, "compiled-epf-help", "epf");
    assert_eq!(report["applied"], serde_json::json!([page]));

    edit(
        &tree.join(page),
        "DataProcessor.ТестСправка/Help",
        "ExternalDataProcessor.ТестСправка/Help",
    );
    assert_loads_back(&tree, &base, "compiled-epf-external-link", "epf");
}

#[test]
fn a_form_xml_edit_of_an_external_data_processor_loads() {
    let (base, tree) = exported("test_processor", "input.epf", "compiled-epf-form");
    edit(
        &tree.join("ТестОбработка/Forms/Форма/Ext/Form.xml"),
        "\t<Attributes>",
        "\t<Events>\r\n\t\t<Event name=\"OnOpen\">ПриОткрытии</Event>\r\n\t</Events>\r\n\t<Attributes>",
    );
    assert_loads_back(&tree, &base, "compiled-epf-form", "epf");
}

#[test]
fn a_root_property_edit_of_an_external_report_loads() {
    let (base, tree) = exported("test_report", "input.erf", "compiled-erf-root");
    edit(
        &tree.join("ТестОтчет.xml"),
        "<Comment/>",
        "<Comment>правка</Comment>",
    );
    assert_loads_back(&tree, &base, "compiled-erf-root", "erf");
}

#[test]
fn an_adopted_form_s_interceptor_edit_loads() {
    let (base, tree) = exported("adopted/form_events", "input.cfe", "compiled-adopted-form");
    edit(
        &tree.join("Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml"),
        "<Event name=\"OnOpen\" callType=\"Before\">Расш_ПриОткрытииПеред</Event>",
        "<Event name=\"OnOpen\" callType=\"Override\">Расш_ПриОткрытииПеред</Event>",
    );
    assert_loads_back(&tree, &base, "compiled-adopted-form", "cfe");
}

/// Both module-only overlay and descriptor compilation must reopen a closed
/// module with fresh metadata, rather than carrying its binary-only frame.
#[test]
fn closed_module_replacement_is_fresh_on_both_load_routes() {
    for compiled in [false, true] {
        let tag = format!("closed-replacement-{compiled}");
        let (base, tree) = exported("closed_module", "input.cfe", &tag);
        let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bin");
        if std::env::var_os("IBCMD_TEST_KEEP_FIXTURES").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            let retained = common::temp_dir(&format!("{tag}-closed-input")).with_extension("bin");
            fs::rename(&module, retained).unwrap();
        } else {
            fs::remove_file(&module).unwrap();
        }
        let text = b"Procedure Reopened()\r\nEndProcedure\r\n";
        fs::write(module.with_extension("bsl"), text).unwrap();
        if compiled {
            edit(
                &tree.join("Configuration.xml"),
                "<Version/>",
                "<Version>1.0.0.1</Version>",
            );
        }
        let out = fresh_output(&format!("{tag}-out"), "cfe");
        let run = load(&tree, &out, &base);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(
            report["compiled_objects"]
                .as_array()
                .is_some_and(|v| !v.is_empty()),
            compiled
        );
        let archive = ibcmd_v8::format15::parse(&fs::read(&out).unwrap()).unwrap();
        let packed = archive
            .elements
            .into_iter()
            .find(|e| e.name == "554f39c6-e029-4ee0-8535-8c15291a6a3f.0")
            .unwrap()
            .data
            .unwrap();
        let fresh = ibcmd_rs::module_blob::pack_module_blob_bytes(text, None, None).unwrap();
        assert_eq!(
            packed, fresh.blob,
            "closed info/header survived route {compiled}"
        );
        let back = common::temp_dir(&format!("{tag}-back"));
        assert!(common::export(&out, &back).status.success());
        assert_eq!(
            fs::read(back.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl")).unwrap(),
            b"\xef\xbb\xbfProcedure Reopened()\r\nEndProcedure\r\n"
        );
    }
}

#[test]
fn replacing_owned_form_uuid_updates_unchanged_parent_descriptor() {
    let source = common::temp_dir("owned-form-uuid-src");
    fs::create_dir_all(source.join("InformationRegisters/Prb_Reg/Forms/RecordForm/Ext/Form"))
        .unwrap();
    fs::write(
        source.join("Configuration.xml"),
        concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
            "\t<Configuration uuid=\"71000000-0000-4000-8000-000000000001\">\r\n",
            "\t\t<InternalInfo>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>9cd510cd-abfc-11d4-9434-004095e12fc7</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000002</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>9fcd25a0-4822-11d4-9414-008048da11f9</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000003</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>e3687481-0a87-462c-a166-9f34594f9bba</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000004</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>9de14907-ec23-4a07-96f0-85521cb6b53b</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000005</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>51f2d5d8-ea4d-4064-8892-82951750031e</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000006</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>e68182ea-4237-4383-967f-90c1e3370bc7</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000007</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t\t<xr:ContainedObject>\r\n\t\t\t\t<xr:ClassId>fb282519-d103-4dd3-bc12-cb271d631dfc</xr:ClassId>\r\n\t\t\t\t<xr:ObjectId>71000000-0000-4000-8000-000000000008</xr:ObjectId>\r\n\t\t\t</xr:ContainedObject>\r\n",
            "\t\t</InternalInfo>\r\n",
            "\t\t<Properties>\r\n",
            "\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n",
            "\t\t\t<Name>PrbExt</Name>\r\n",
            "\t\t\t<Synonym/>\r\n",
            "\t\t\t<Comment/>\r\n",
            "\t\t\t<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>\r\n",
            "\t\t\t<KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>\r\n",
            "\t\t\t<NamePrefix>Prb_</NamePrefix>\r\n",
            "\t\t\t<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>\r\n",
            "\t\t\t<ScriptVariant>Russian</ScriptVariant>\r\n",
            "\t\t\t<Vendor/>\r\n",
            "\t\t\t<Version/>\r\n",
            "\t\t\t<BriefInformation/>\r\n",
            "\t\t\t<DetailedInformation/>\r\n",
            "\t\t\t<Copyright/>\r\n",
            "\t\t\t<VendorInformationAddress/>\r\n",
            "\t\t\t<ConfigurationInformationAddress/>\r\n",
            "\t\t</Properties>\r\n",
            "\t\t<ChildObjects>\r\n",
            "\t\t\t<InformationRegister>Prb_Reg</InformationRegister>\r\n",
            "\t\t</ChildObjects>\r\n",
            "\t</Configuration>\r\n",
            "</MetaDataObject>",
        ),
    )
    .unwrap();
    fs::write(
        source.join("InformationRegisters/Prb_Reg.xml"),
        concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
            "\t<InformationRegister uuid=\"71000000-0000-4000-8000-000000000010\">\r\n",
            "\t\t<InternalInfo>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterRecord.Prb_Reg\" category=\"Record\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-000000000011</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-000000000012</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterManager.Prb_Reg\" category=\"Manager\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-000000000013</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-000000000014</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterSelection.Prb_Reg\" category=\"Selection\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-000000000015</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-000000000016</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterList.Prb_Reg\" category=\"List\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-000000000017</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-000000000018</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterRecordSet.Prb_Reg\" category=\"RecordSet\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-000000000019</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-00000000001a</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterRecordKey.Prb_Reg\" category=\"RecordKey\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-00000000001b</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-00000000001c</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t\t<xr:GeneratedType name=\"InformationRegisterRecordManager.Prb_Reg\" category=\"RecordManager\">\r\n\t\t\t\t<xr:TypeId>71000000-0000-4000-8000-00000000001d</xr:TypeId>\r\n\t\t\t\t<xr:ValueId>71000000-0000-4000-8000-00000000001e</xr:ValueId>\r\n\t\t\t</xr:GeneratedType>\r\n",
            "\t\t</InternalInfo>\r\n",
            "\t\t<Properties>\r\n",
            "\t\t\t<Name>Prb_Reg</Name>\r\n",
            "\t\t\t<Synonym/>\r\n",
            "\t\t\t<Comment/>\r\n",
            "\t\t\t<UseStandardCommands>true</UseStandardCommands>\r\n",
            "\t\t\t<EditType>InDialog</EditType>\r\n",
            "\t\t\t<DefaultRecordForm/>\r\n",
            "\t\t\t<DefaultListForm/>\r\n",
            "\t\t\t<AuxiliaryRecordForm/>\r\n",
            "\t\t\t<AuxiliaryListForm/>\r\n",
            "\t\t\t<InformationRegisterPeriodicity>Nonperiodical</InformationRegisterPeriodicity>\r\n",
            "\t\t\t<WriteMode>Independent</WriteMode>\r\n",
            "\t\t\t<MainFilterOnPeriod>false</MainFilterOnPeriod>\r\n",
            "\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n",
            "\t\t\t<DataLockControlMode>Managed</DataLockControlMode>\r\n",
            "\t\t\t<FullTextSearch>DontUse</FullTextSearch>\r\n",
            "\t\t\t<EnableTotalsSliceFirst>false</EnableTotalsSliceFirst>\r\n",
            "\t\t\t<EnableTotalsSliceLast>false</EnableTotalsSliceLast>\r\n",
            "\t\t\t<RecordPresentation/>\r\n",
            "\t\t\t<ExtendedRecordPresentation/>\r\n",
            "\t\t\t<ListPresentation/>\r\n",
            "\t\t\t<ExtendedListPresentation/>\r\n",
            "\t\t\t<Explanation/>\r\n",
            "\t\t\t<DataHistory>DontUse</DataHistory>\r\n",
            "\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\r\n",
            "\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\r\n",
            "\t\t</Properties>\r\n",
            "\t\t<ChildObjects>\r\n",
            "\t\t\t<Form>RecordForm</Form>\r\n",
            "\t\t</ChildObjects>\r\n",
            "\t</InformationRegister>\r\n",
            "</MetaDataObject>",
        ),
    )
    .unwrap();
    fs::write(
        source.join("InformationRegisters/Prb_Reg/Forms/RecordForm.xml"),
        concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
            "\t<Form uuid=\"71000000-0000-4000-8000-000000000020\">\r\n",
            "\t\t<Properties>\r\n",
            "\t\t\t<Name>RecordForm</Name>\r\n",
            "\t\t\t<Synonym/>\r\n",
            "\t\t\t<Comment/>\r\n",
            "\t\t\t<FormType>Managed</FormType>\r\n",
            "\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n",
            "\t\t\t<UsePurposes>\r\n",
            "\t\t\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value>\r\n",
            "\t\t\t</UsePurposes>\r\n",
            "\t\t</Properties>\r\n",
            "\t</Form>\r\n",
            "</MetaDataObject>",
        ),
    )
    .unwrap();
    fs::write(
        source.join("InformationRegisters/Prb_Reg/Forms/RecordForm/Ext/Form.xml"),
        concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcssch=\"http://v8.1c.ru/8.1/data-composition-system/schema\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
            "\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n",
            "\t<Attributes/>\r\n",
            "</Form>",
        ),
    )
    .unwrap();
    fs::write(
        source.join("InformationRegisters/Prb_Reg/Forms/RecordForm/Ext/Form/Module.bsl"),
        "\u{feff}// initial\r\n",
    )
    .unwrap();

    let base = fresh_output("owned-form-uuid-base", "cfe");
    let boot = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap"])
        .arg(&source)
        .arg(&base)
        .args(["--platform", "8.3.27.2214"])
        .output()
        .expect("bootstrap base cfe");
    assert!(
        boot.status.success(),
        "{}{}",
        String::from_utf8_lossy(&boot.stdout),
        String::from_utf8_lossy(&boot.stderr)
    );

    let edited = common::temp_dir("owned-form-uuid-edited");
    let exp = common::export(&base, &edited);
    assert!(
        exp.status.success(),
        "{}",
        String::from_utf8_lossy(&exp.stderr)
    );
    // Replace only the owned form's UUID; the parent InformationRegister XML
    // stays byte-for-byte identical because `<Form>RecordForm</Form>` names it.
    edit(
        &edited.join("InformationRegisters/Prb_Reg/Forms/RecordForm.xml"),
        "71000000-0000-4000-8000-000000000020",
        "71000000-0000-4000-8000-000000000099",
    );
    let (_, _, loaded) = load_back(&edited, &base, "owned-form-uuid", "cfe", true);
    let entries = packed_entries(&loaded);
    assert!(entries.contains_key("71000000-0000-4000-8000-000000000099"));
    assert!(entries.contains_key("71000000-0000-4000-8000-000000000099.0"));
    assert!(!entries.contains_key("71000000-0000-4000-8000-000000000020"));
}
