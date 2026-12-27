//! `cf load`: edits of an exported tree overlaid onto the file it came from.
//! The loaded file must export back to exactly the edited tree.

mod common;

use std::{
    fs,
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

#[test]
fn edited_modules_and_form_round_trip_through_export() {
    let (base, tree) = exported("test_processor", "input.epf", "load-edit");
    let module = tree.join("ТестОбработка/Ext/ObjectModule.bsl");
    let text = fs::read_to_string(&module).unwrap();
    assert!(text.contains("Сумма = 0;"));
    fs::write(&module, text.replace("Сумма = 0;", "Сумма = 1;")).unwrap();
    let form_module = tree.join("ТестОбработка/Forms/Форма/Ext/Form/Module.bsl");
    fs::write(
        &form_module,
        "\u{feff}&НаКлиенте\r\nПроцедура Тест()\r\n\tСообщить(\"загружено\");\r\nКонецПроцедуры\r\n",
    )
    .unwrap();

    let out = fresh_output("load-edit-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let back = common::temp_dir("load-edit-back");
    assert!(common::export(&out, &back).status.success());
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn report_module_edit_round_trips() {
    let (base, tree) = exported("test_report", "input.erf", "load-report");
    let module = tree.join("ТестОтчет/Ext/ObjectModule.bsl");
    let mut text = fs::read_to_string(&module).unwrap();
    text.push_str("\r\n// правка\r\n");
    fs::write(&module, text).unwrap();
    let out = fresh_output("load-report-out", "erf");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let back = common::temp_dir("load-report-back");
    assert!(common::export(&out, &back).status.success());
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn load_without_changes_is_refused() {
    let (base, tree) = exported("test_processor", "input.epf", "load-same");
    let out = fresh_output("load-same-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("no_changes"));
    assert!(!out.exists());
}

#[test]
fn adopted_form_event_edit_preserves_base_form_events() {
    let (base, tree) = exported(
        "adopted/form_events_shared",
        "input.cfe",
        "load-adopted-events",
    );
    let form = tree.join("Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml");
    let original = fs::read_to_string(&form).unwrap();
    let edited = original.replacen(
        "<Event name=\"BeforeClose\" callType=\"After\">",
        "<Event name=\"BeforeClose\" callType=\"Before\">",
        1,
    );
    assert_ne!(original, edited);
    fs::write(&form, &edited).unwrap();

    let output = fresh_output("load-adopted-events-out", "cfe");
    let result = load(&tree, &output, &base);
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let back = common::temp_dir("load-adopted-events-back");
    let result = common::export(&output, &back);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let round_trip =
        fs::read_to_string(back.join("Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml"))
            .unwrap();
    let base_form = |xml: &str| {
        let (_, rest) = xml.split_once("<BaseForm").unwrap();
        rest.split_once("</BaseForm>").unwrap().0.to_owned()
    };
    assert_eq!(base_form(&original), base_form(&round_trip));
    assert!(round_trip.contains(
        "<Event name=\"OnCreateAtServer\" callType=\"Before\">ПриСозданииНаСервере</Event>"
    ));
    assert!(
        round_trip.contains("<Event name=\"BeforeClose\" callType=\"Before\">Расш_Общий</Event>")
    );
}

#[test]
fn adopted_base_form_event_edit_is_refused_without_writing() {
    let (base, tree) = exported(
        "adopted/form_events_shared",
        "input.cfe",
        "load-adopted-base-event",
    );
    let form = tree.join("Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml");
    let original = fs::read_to_string(&form).unwrap();
    let edited = original.replacen(
        "<Event name=\"OnCreateAtServer\" callType=\"Before\">ПриСозданииНаСервере</Event>",
        "<Event name=\"OnCreateAtServer\" callType=\"Before\">ПриСозданииИзменено</Event>",
        1,
    );
    assert_ne!(original, edited);
    fs::write(&form, edited).unwrap();

    let output = fresh_output("load-adopted-base-event-out", "cfe");
    let result = load(&tree, &output, &base);
    assert!(!result.status.success());
    let report = format!(
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(report.contains("does not export back"), "{report}");
    assert!(!output.exists(), "unsupported edit published a file");
}

#[test]
fn extension_module_edit_round_trips() {
    // A .cfe container has no `versions` entry; the edit must still load.
    let (base, tree) = exported("test_extension", "input.cfe", "load-cfe");
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let out = fresh_output("load-cfe-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let back = common::temp_dir("load-cfe-back");
    assert!(common::export(&out, &back).status.success());
    // Native file-CFE export has no ConfigDumpInfo.xml. Compare the entire
    // edited export rather than dropping a generated file from either tree.
    assert!(!tree.join("ConfigDumpInfo.xml").exists());
    assert!(!back.join("ConfigDumpInfo.xml").exists());
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn contextual_extension_load_keeps_external_reference_values_exact() {
    let set = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage/8.5.1.1150/extensions/combined-real-world");
    let main = set.join("input/base");
    let source = fs::read_to_string(set.join("variants/CovCombined.cfe.b64")).unwrap();
    let base = fresh_output("load-context-base", "cfe");
    fs::write(&*base, ibcmd_1c_text::decode_base64_mime(&source).unwrap()).unwrap();
    let export = |cfe: &Path, tree: &Path| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(cfe)
            .arg(tree)
            .args([
                "--platform",
                "8.5.1.1150",
                "--fail-on-opaque",
                "--base-source",
            ])
            .arg(&main)
            .output()
            .unwrap()
    };
    let load = |tree: &Path, output: &Path, previous: &Path, contextual: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .args(["cf", "load"])
            .arg(tree)
            .arg(output)
            .arg("--base")
            .arg(previous)
            .args(["--platform", "8.5.1.1150"]);
        if contextual {
            command.arg("--base-source").arg(&main);
        }
        command.output().unwrap()
    };
    let check = |result: Output| {
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    };
    let tree = common::temp_dir("load-context-tree");
    check(export(&base, &tree));
    assert_eq!(common::files(&tree).len(), 55);
    let catalog = tree.join("Catalogs/Cov_ExternalRefs.xml");
    let original = fs::read_to_string(&catalog).unwrap();
    assert!(original.contains("Catalog.CovExternalCatalog.EmptyRef"));
    assert!(original.contains("Enum.CovExternalEnum.EmptyRef"));
    let same = fresh_output("load-context-same", "cfe");
    let unedited = load(&tree, &same, &base, true);
    assert!(!unedited.status.success());
    assert!(String::from_utf8_lossy(&unedited.stderr).contains("no_changes"));
    assert!(!same.exists());

    let edited = original.replacen("<Comment/>", "<Comment>Contextual edit</Comment>", 1);
    assert_ne!(edited, original);
    fs::write(&catalog, &edited).unwrap();
    let without = fresh_output("load-context-missing", "cfe");
    assert!(!load(&tree, &without, &base, false).status.success());
    assert!(!without.exists());

    let output = fresh_output("load-context-compiled", "cfe");
    check(load(&tree, &output, &base, true));
    let back = common::temp_dir("load-context-back");
    check(export(&output, &back));
    common::assert_tree_eq(&tree, &back);
}

fn packed_archive(path: &Path) -> ibcmd_cf::archive::PackedCfArchive {
    ibcmd_cf::archive::decode_packed_archive(
        fs::File::open(path).unwrap(),
        ibcmd_core::limits::ResourceLimits::for_input_bytes(fs::metadata(path).unwrap().len()),
        ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap()
}

/// Every entry of the container at `path` by name, packed as stored.
fn packed_entries(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    ibcmd_rs::external::export::entries_of(&packed_archive(path))
        .into_iter()
        .collect()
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

/// `"<entry>",<digest>` of the container's configinfo.
fn configinfo_digest(entries: &std::collections::BTreeMap<String, Vec<u8>>, entry: &str) -> String {
    use std::io::Read;
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(entries["configinfo"].as_slice())
        .read_to_string(&mut text)
        .unwrap();
    let marker = format!("\"{entry}\",");
    let at = text.find(&marker).unwrap() + marker.len();
    text[at..]
        .split([',', '}'])
        .next()
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn extension_load_refreshes_the_configinfo_digest_of_the_edited_entry() {
    // configinfo keeps the SHA-1 of each entry's packed bytes. 8.3.27.2214
    // updating an extension already installed keeps every entry whose digest
    // did not change: with the old digest the edit never reached the infobase
    // (platform probe; with the digest refreshed it does).
    use sha1::Digest;
    let (base, tree) = exported("test_extension", "input.cfe", "load-cfe-digest");
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let out = fresh_output("load-cfe-digest-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let (before, after) = (packed_entries(&base), packed_entries(&out));
    let edited = "554f39c6-e029-4ee0-8535-8c15291a6a3f.0";
    assert_ne!(
        before[edited], after[edited],
        "the module entry was rewritten"
    );
    for (name, packed) in &after {
        if name != "configinfo" {
            assert_eq!(
                configinfo_digest(&after, name),
                base64(&sha1::Sha1::digest(packed)),
                "{name}"
            );
        }
    }
    let untouched = "554f39c6-e029-4ee0-8535-8c15291a6a3f";
    assert_eq!(before[untouched], after[untouched]);
}

#[test]
fn a_loaded_file_takes_the_next_edit_of_the_same_tree() {
    // ConfigDumpInfo.xml is derived from versions/configinfo, which a load
    // refreshes; the tree still carries the old one, and that is no edit.
    let (base, tree) = exported("test_extension", "input.cfe", "load-cfe-chain");
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let first = fresh_output("load-cfe-chain-1", "cfe");
    let run = load(&tree, &first, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    fs::write(&module, text.replace("\"1.0\"", "\"3.0\"")).unwrap();
    let second = fresh_output("load-cfe-chain-2", "cfe");
    let run = load(&tree, &second, &first);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let back = common::temp_dir("load-cfe-chain-back");
    assert!(common::export(&second, &back).status.success());
    let module_back =
        fs::read_to_string(back.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"))
            .unwrap();
    assert!(module_back.contains("\"3.0\""), "{module_back}");
}

#[test]
fn module_text_that_is_not_utf8_is_refused_with_the_path() {
    let (base, tree) = exported("test_processor", "input.epf", "load-cp1251");
    // "Сумма = 1;" in windows-1251
    let cp1251 = [
        0xd1, 0xf3, 0xec, 0xec, 0xe0, b' ', b'=', b' ', b'1', b';', b'\r', b'\n',
    ];
    fs::write(tree.join("ТестОбработка/Ext/ObjectModule.bsl"), cp1251).unwrap();
    let out = fresh_output("load-cp1251-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("ObjectModule.bsl"), "{stderr}");
    assert!(stderr.contains("UTF-8"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn dot_directories_of_the_tree_are_ignored() {
    let (base, tree) = exported("test_processor", "input.epf", "load-dot");
    fs::create_dir_all(tree.join(".git")).unwrap();
    fs::write(tree.join(".git/config"), "[core]\n").unwrap();
    fs::create_dir_all(tree.join(".vscode")).unwrap();
    fs::write(tree.join(".vscode/settings.json"), "{}\n").unwrap();
    let module = tree.join("ТестОбработка/Ext/ObjectModule.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("Сумма = 0;", "Сумма = 2;")).unwrap();
    let out = fresh_output("load-dot-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    fs::remove_dir_all(tree.join(".git")).unwrap();
    fs::remove_dir_all(tree.join(".vscode")).unwrap();
    let back = common::temp_dir("load-dot-back");
    assert!(common::export(&out, &back).status.success());
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn a_tree_of_another_dialect_is_refused_with_a_hint() {
    // A tree exported for 8.5 (XML 2.21) and loaded with the default 2.20
    // listed every XML file as changed, with no hint why.
    let base = common::fixture("test_processor").join("input.epf");
    let tree = common::temp_dir("load-dialect");
    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(&base)
        .arg(&tree)
        .args(["--platform", "8.5.1", "--overwrite"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = fresh_output("load-dialect-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("--platform 8.5.1"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn the_report_names_the_applied_files() {
    let (base, tree) = exported("test_extension", "input.cfe", "load-applied");
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let out = fresh_output("load-applied-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(
        report["applied"],
        serde_json::json!(["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"])
    );
    assert_eq!(report["warnings"], serde_json::json!([]));
}

#[test]
fn a_base_changed_since_the_export_is_named_in_a_warning() {
    // The tree was exported from `base`; the load goes onto `changed`, whose
    // module differs from the one the tree was exported with. The tree's text
    // replaces it -- the report says so for that module.
    let (base, tree) = exported("test_extension", "input.cfe", "load-drift");
    // CFE has no ConfigDumpInfo.xml; its export index records provenance.
    export_with_index(&base, &tree);
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    let other = common::temp_dir("load-drift-other");
    assert!(common::export(&base, &other).status.success());
    let other_module = other.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    fs::write(&other_module, text.replace("\"1.0\"", "\"1.5\"")).unwrap();
    let changed = fresh_output("load-drift-base", "cfe");
    assert!(load(&other, &changed, &base).status.success());

    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let out = fresh_output("load-drift-out", "cfe");
    let run = load(&tree, &out, &changed);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    let warnings = report["warnings"].to_string();
    assert!(
        warnings.contains("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"),
        "{warnings}"
    );
}

#[test]
fn a_module_added_to_a_form_that_had_none_is_loaded() {
    // choice_list_dates' common form has no module: its Form/Module.bsl is an
    // added file, which used to be refused (4 of 253 corpus forms).
    let (base, tree) = exported("choice_list_dates", "input.cf", "load-new-form-module");
    let module = tree.join("CommonForms/ФормаДаты/Ext/Form/Module.bsl");
    assert!(!module.exists());
    fs::create_dir_all(module.parent().unwrap()).unwrap();
    fs::write(
        &module,
        "\u{feff}&НаКлиенте\r\nПроцедура Проверка()\r\n\tСообщить(\"модуль добавлен\");\r\nКонецПроцедуры\r\n",
    )
    .unwrap();
    let out = fresh_output("load-new-form-module-out", "cf");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let back = common::temp_dir("load-new-form-module-back");
    assert!(common::export(&out, &back).status.success());
    for tree in [&tree, &back] {
        let _ = fs::remove_file(tree.join("ConfigDumpInfo.xml"));
    }
    common::assert_tree_eq(&tree, &back);
}

fn export_with_index(base: &Path, tree: &Path) {
    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(base)
        .arg(tree)
        .args(["--source-version", "2.20", "--overwrite", "--index"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn module_edit_keeps_supplier_stream_and_rejects_corruption() {
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use sha2::{Digest, Sha256};
    const MODULE: &str = "CommonModules/CovTemplate/Ext/Module.bsl";
    const PARENT: &str = "Ext/ParentConfigurations/Supplier.cf";
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage/8.3.27.2342/commonmodules");
    let source = common::temp_dir("load-parent-source");
    for (name, bytes) in common::files(&corpus.join("native")) {
        let path = source.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::create_dir_all(source.join(MODULE).parent().unwrap()).unwrap();
    fs::write(
        source.join(MODULE),
        "\u{feff}Procedure Hello() Export\r\nEndProcedure\r\n",
    )
    .unwrap();
    fs::create_dir_all(source.join(PARENT).parent().unwrap()).unwrap();
    let supplier = ibcmd_1c_text::decode_base64_mime(
        &fs::read_to_string(corpus.join("configuration.cf.b64")).unwrap(),
    )
    .unwrap();
    fs::write(source.join(PARENT), &supplier).unwrap();
    let id = "11111111-2222-4333-8444-555555555555";
    fs::write(
        source.join("Ext/ParentConfigurations.bin"),
        format!(
            r#"{{6,0,1,{id},0,11111111-2222-4333-8444-666666666666,"1.0","Vendor","Supplier"}}"#
        ),
    )
    .unwrap();
    let base = fresh_output("load-parent-base", "cf");
    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap", "--base-free", "--platform", "8.3.27"])
        .arg(&*source)
        .arg(&*base)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let tree = common::temp_dir("load-parent-index");
    export_with_index(&base, &tree);
    let mut text = fs::read(tree.join(MODULE)).unwrap();
    text.extend_from_slice(b"\r\n\r\n");
    fs::write(tree.join(MODULE), &text).unwrap();
    let index = tree.join(".ibcmd/index.tsv");
    let original = fs::read_to_string(&index).unwrap();
    let module_key = original
        .lines()
        .find(|line| line.ends_with(MODULE))
        .unwrap()
        .split('\t')
        .nth(1)
        .unwrap();
    let absent = "11111111-2222-4333-8444-777777777777.0";
    fs::write(&index, original.replace(module_key, absent)).unwrap();
    let refused = fresh_output("load-missing-target", "cf");
    let run = load(&tree, &refused, &base);
    let error = String::from_utf8_lossy(&run.stderr);
    assert!(
        !run.status.success()
            && !refused.exists()
            && error.contains(absent)
            && error.contains("absent from the base"),
        "{error}"
    );
    fs::write(index, original).unwrap();

    let edited = fresh_output("load-parent-result", "cf");
    let run = load(&tree, &edited, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["base_export"], "index");
    assert_eq!(report["applied"], serde_json::json!([MODULE]));
    let hashes = |path: &Path| {
        let file = fs::File::open(path).unwrap();
        let archive = ibcmd_cf::archive::decode_packed_archive(
            file,
            ResourceLimits::default(),
            StorageProfileId::parse("storage:cf-load-test").unwrap(),
        )
        .unwrap();
        archive
            .entries()
            .iter()
            .map(|e| (e.name().to_owned(), Sha256::digest(e.payload())))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = hashes(&base);
    let after = hashes(&edited);
    assert!(before.keys().eq(after.keys()));
    let parent = before.keys().find(|k| k.ends_with(id)).unwrap();
    assert_eq!(before[parent], after[parent]);
    let changed = before
        .keys()
        .filter(|k| before[*k] != after[*k])
        .collect::<Vec<_>>();
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert!(changed.iter().any(|key| key.as_str() == "versions"));
    let back = common::temp_dir("load-parent-back");
    assert!(common::export(&edited, &back).status.success());
    assert_eq!(fs::read(back.join(MODULE)).unwrap(), text);
    assert!(fs::read(back.join(PARENT)).unwrap() == supplier);
    let visible = |dir: &Path| {
        let mut files = common::files(dir);
        files.remove(".ibcmd/index.tsv");
        files.remove("ConfigDumpInfo.xml");
        files
    };
    assert!(visible(&tree) == visible(&back));

    // An unchanged chain is still subject to DEFLATE verification. Bind
    // the test index to the damaged base so a full export cannot mask it.
    let mut damaged = fs::read(&*base).unwrap();
    let reader =
        ibcmd_v8::reader::StreamingReader::open_default(std::io::Cursor::new(&damaged)).unwrap();
    let offset = reader
        .index()
        .entry(parent)
        .unwrap()
        .1
        .data
        .as_ref()
        .unwrap()
        .pages[0]
        .payload_offset;
    damaged[offset as usize] |= 0x06; // reserved DEFLATE block type
    let bad = fresh_output("load-parent-corrupt", "cf");
    fs::write(&*bad, &damaged).unwrap();
    let bad_tree = common::temp_dir("load-parent-bad-tree");
    export_with_index(&base, &bad_tree);
    fs::write(bad_tree.join(MODULE), text).unwrap();
    let index = bad_tree.join(".ibcmd/index.tsv");
    let original = fs::read_to_string(&index).unwrap();
    fs::write(
        index,
        original.replace(
            &format!("{:x}", Sha256::digest(fs::read(&*base).unwrap())),
            &format!("{:x}", Sha256::digest(&damaged)),
        ),
    )
    .unwrap();
    let refused = fresh_output("load-parent-refused", "cf");
    let run = load(&bad_tree, &refused, &bad);
    let error = String::from_utf8_lossy(&run.stderr);
    assert!(
        !run.status.success()
            && !refused.exists()
            && error.contains(&format!("invalid CF entry {parent}"))
            && error.contains("DEFLATE"),
        "{error}"
    );
}

#[test]
fn an_indexed_tree_loads_without_exporting_the_base_again() {
    // `cf export --index` records the base and every file's digest; a load
    // onto that same base diffs against the index instead of exporting the
    // base again (minutes on a large configuration), and the result is the
    // one the full path writes. After the load the index follows the new
    // file, so the next edit of the same tree loads onto it the same way.
    let base = common::fixture("test_extension").join("input.cfe");
    let tree = common::temp_dir("load-index");
    export_with_index(&base, &tree);
    assert!(tree.join(".ibcmd/index.tsv").exists());
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();

    let fast = fresh_output("load-index-fast", "cfe");
    let run = load(&tree, &fast, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["base_export"], "index", "{report}");

    // The same edit through the full path: byte-identical output.
    let plain = common::temp_dir("load-index-plain");
    assert!(common::export(&base, &plain).status.success());
    let plain_module = plain.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    fs::write(&plain_module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let full = fresh_output("load-index-full", "cfe");
    let run = load(&plain, &full, &base);
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["base_export"], "full", "{report}");
    assert_eq!(fs::read(&fast).unwrap(), fs::read(&full).unwrap());

    // Next edit of the indexed tree, onto the file just written.
    fs::write(&module, text.replace("\"1.0\"", "\"3.0\"")).unwrap();
    let next = fresh_output("load-index-next", "cfe");
    let run = load(&tree, &next, &fast);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["base_export"], "index", "{report}");
    assert_eq!(
        report["applied"],
        serde_json::json!(["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"])
    );
    let back = common::temp_dir("load-index-back");
    assert!(common::export(&next, &back).status.success());
    let module_back =
        fs::read_to_string(back.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"))
            .unwrap();
    assert!(module_back.contains("\"3.0\""));
}

#[test]
fn an_index_of_another_base_falls_back_to_the_full_path() {
    let base = common::fixture("test_extension").join("input.cfe");
    let other = common::fixture("closed_module").join("input.cfe");
    let tree = common::temp_dir("load-index-other");
    export_with_index(&other, &tree);
    // The tree came from `other`; loaded onto `base`, the index says nothing.
    let module = tree.join("CommonModules/ТестРасширение_Модуль.xml");
    assert!(module.exists());
    let out = fresh_output("load-index-other-out", "cfe");
    let run = load(&tree, &out, &base);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(!text.contains("\"base_export\": \"index\""), "{text}");
}

#[test]
fn an_edit_carrying_an_older_modification_time_still_loads() {
    // Explorer, robocopy, `cp -p` and unpacked archives keep a file's old
    // date: an edited file older than the index is still an edit.
    let base = common::fixture("test_extension").join("input.cfe");
    let tree = common::temp_dir("load-old-mtime");
    export_with_index(&base, &tree);
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let exported = fs::metadata(&module).unwrap().modified().unwrap();
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    fs::File::options()
        .write(true)
        .open(&module)
        .unwrap()
        .set_modified(exported - std::time::Duration::from_secs(3600))
        .unwrap();

    let out = fresh_output("load-old-mtime-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(
        report["applied"],
        serde_json::json!(["CommonModules/ТестРасширение_Модуль/Ext/Module.bsl"])
    );
}

#[test]
fn a_tree_left_by_an_interrupted_update_is_refused() {
    // `cf export --update` marks the tree while it rewrites it; a tree that
    // still carries the mark mixes two files and its index names neither.
    let base = common::fixture("test_extension").join("input.cfe");
    let tree = common::temp_dir("load-interrupted");
    export_with_index(&base, &tree);
    fs::write(tree.join(".ibcmd/update-in-progress"), "").unwrap();
    let module = tree.join("CommonModules/ТестРасширение_Модуль/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    fs::write(&module, text.replace("\"1.0\"", "\"2.0\"")).unwrap();
    let out = fresh_output("load-interrupted-out", "cfe");
    let run = load(&tree, &out, &base);
    assert!(!run.status.success());
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(text.contains("interrupted"), "{text}");
    assert!(!out.exists());
}

#[test]
fn a_form_saved_with_lf_line_breaks_loads() {
    // Editors and git on Linux and macOS save the exported CRLF tree with LF
    // (#471); structural indentation can use either line ending.
    let (base, tree) = exported("test_processor", "input.epf", "load-lf");
    let form = tree.join("ТестОбработка/Forms/Форма/Ext/Form.xml");
    let text = fs::read_to_string(&form).unwrap();
    assert!(text.contains("\r\n"));
    fs::write(&form, text.replace("\r\n", "\n")).unwrap();

    let out = fresh_output("load-lf-out", "epf");
    let run = load(&tree, &out, &base);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let back = common::temp_dir("load-lf-back");
    assert!(common::export(&out, &back).status.success());
    fs::write(&form, text).unwrap();
    common::assert_tree_eq(&tree, &back);
}

fn run_8_5(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .args(["--platform", "8.5.1"])
        .output()
        .expect("run ibcmd-rs")
}

/// The content of a subsystem, top-level or nested, is loaded (#417): the
/// patch of a subsystem's base row kept its old content, and a nested one
/// had no entry at all.
#[test]
fn an_edited_subsystem_content_loads_at_any_depth() {
    let base = common::fixture("nested_subsystems").join("input.cf");
    let module = "\t\t\t<Content>\r\n\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">CommonModule.ФайловаяБазаПроверка</xr:Item>\r\n\t\t\t</Content>\r\n";
    let empty = "\t\t\t<Content/>\r\n";
    for (tag, file, from, to) in [
        (
            "nested",
            "Subsystems/Верх/Subsystems/Низ.xml",
            module,
            empty,
        ),
        ("top", "Subsystems/Верх.xml", empty, module),
    ] {
        let tree = common::temp_dir(&format!("load-subsystem-{tag}"));
        let run = run_8_5(&[
            "cf".as_ref(),
            "export".as_ref(),
            base.as_os_str(),
            tree.as_os_str(),
        ]);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let path = tree.join(file);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{tag}: {text}");
        fs::write(&path, text.replace(from, to)).unwrap();

        let out = fresh_output(&format!("load-subsystem-{tag}-out"), "cf");
        let run = run_8_5(&[
            "cf".as_ref(),
            "load".as_ref(),
            tree.as_os_str(),
            out.as_os_str(),
            "--base".as_ref(),
            base.as_os_str(),
        ]);
        assert!(
            run.status.success(),
            "{tag}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let back = common::temp_dir(&format!("load-subsystem-{tag}-back"));
        let run = run_8_5(&[
            "cf".as_ref(),
            "export".as_ref(),
            out.as_os_str(),
            back.as_os_str(),
        ]);
        assert!(run.status.success());
        let edited = fs::read(tree.join(file)).unwrap();
        assert_eq!(fs::read(back.join(file)).unwrap(), edited, "{tag}");
    }
}

fn plain_row(packed: &[u8]) -> String {
    use std::io::Read;
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(packed)
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn row_generation(packed: &[u8], name: &str) -> String {
    let text = plain_row(packed);
    let marker = format!("\"{name}\",");
    let start = text.find(&marker).unwrap() + marker.len();
    let generation = text[start..].trim_start().get(..36).unwrap();
    uuid::Uuid::parse_str(generation).unwrap();
    generation.to_owned()
}

#[test]
fn a_recompiled_subsystem_updates_its_versions_entry() {
    let base = common::fixture("nested_subsystems").join("input.cf");
    let tree = common::temp_dir("load-subsystem-versions");
    let output = run_8_5(&[
        "cf".as_ref(),
        "export".as_ref(),
        base.as_os_str(),
        tree.as_os_str(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let relative = "Subsystems/Верх/Subsystems/Низ.xml";
    let file = tree.join(relative);
    let xml = fs::read(&file).unwrap();
    let subsystem = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&xml)
        .unwrap()
        .uuid;
    let module = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(
        &fs::read(tree.join("CommonModules/ФайловаяБазаПроверка.xml")).unwrap(),
    )
    .unwrap()
    .uuid;
    let text = String::from_utf8(xml).unwrap();
    let start = text.find("\t\t\t<Content>").unwrap();
    let end = text[start..].find("</Content>").unwrap() + start + "</Content>".len();
    let edited = format!("{}<Content/>{}", &text[..start + 3], &text[end..]);
    fs::write(file, edited).unwrap();
    let stored = packed_entries(&base);
    let compiled = ibcmd_rs::mssql::compile_source_rows_offline(
        &tree,
        stored.clone().into_iter().collect(),
        &[relative.to_owned()],
        &[],
    )
    .unwrap();
    assert_ne!(
        compiled
            .rows
            .iter()
            .find(|(id, _)| id == &subsystem)
            .unwrap()
            .1,
        stored[&subsystem]
    );
    let updated = compiled.versions.unwrap();
    assert_ne!(
        row_generation(&updated, &subsystem),
        row_generation(&stored["versions"], &subsystem)
    );
    assert_eq!(
        row_generation(&updated, &module),
        row_generation(&stored["versions"], &module)
    );
}

#[test]
fn an_adopted_subsystem_retains_its_stored_control_state() {
    use ibcmd_rs::extension::adoption::{header_of, parse};
    for fixture in ["props_b0", "props_b1", "props_b2", "props_all"] {
        let (base, tree) = exported(
            &format!("adopted/{fixture}"),
            "input.cfe",
            &format!("load-subsystem-adoption-{fixture}"),
        );
        let path = tree.join("Subsystems/Подсистема.xml");
        let bytes = fs::read(&path).unwrap();
        let uuid = ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&bytes)
            .unwrap()
            .uuid;
        let original = plain_row(&packed_entries(&base)[&uuid]);
        let adoption = parse(header_of(&original, &uuid).unwrap()).unwrap();
        assert!(adoption.adopted);
        let text = String::from_utf8(bytes).unwrap();
        let edited = text.replace("<Comment/>", "<Comment>edited subsystem comment</Comment>");
        assert_ne!(text, edited);
        fs::write(&path, edited).unwrap();
        let out = fresh_output(&format!("load-subsystem-adoption-{fixture}-out"), "cfe");
        let output = load(&tree, &out, &base);
        assert!(
            output.status.success(),
            "{fixture}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let loaded = plain_row(&packed_entries(&out)[&uuid]);
        assert_eq!(
            parse(header_of(&loaded, &uuid).unwrap()).unwrap(),
            adoption,
            "{fixture}"
        );
        let back = common::temp_dir(&format!("load-subsystem-adoption-{fixture}-back"));
        assert!(common::export(&out, &back).status.success());
        common::assert_tree_eq(&tree, &back);
    }
}

fn export_with_platform(input: &Path, output_dir: &Path, platform: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export", "--platform", platform, "--fail-on-opaque"])
        .arg(input)
        .arg(output_dir)
        .output()
        .expect("run ibcmd-rs cf export")
}

fn load_with_platform(tree: &Path, output: &Path, base: &Path, platform: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "load", "--platform", platform, "--base"])
        .arg(base)
        .arg(tree)
        .arg(output)
        .output()
        .expect("run ibcmd-rs cf load")
}

#[test]
fn cfe_common_form_uuid_replacement_round_trips_and_drops_old_entries() {
    let base = common::fixture("v85_form").join("input.cfe");
    let tree = common::temp_dir("load-uuid-replace-src");
    let exp = export_with_platform(&base, &tree, "8.5.1.1529");
    assert!(
        exp.status.success(),
        "{}",
        String::from_utf8_lossy(&exp.stderr)
    );

    let form_xml = tree.join("CommonForms/ТестРасширение_Форма85.xml");
    let old_uuid = "6c1f0b2e-3a4d-4e5f-8a9b-0c1d2e3f4a5b";
    let new_uuid = "89a3bfd1-c04a-4caa-92ec-98fe253fe121";
    let original = fs::read_to_string(&form_xml).unwrap();
    assert!(original.contains(old_uuid));
    fs::write(&form_xml, original.replace(old_uuid, new_uuid)).unwrap();

    let out = fresh_output("load-uuid-replace-out", "cfe");
    let run = load_with_platform(&tree, &out, &base, "8.5.1.1529");
    assert!(
        run.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    let entries = packed_entries(&out);
    assert!(
        !entries.contains_key(old_uuid),
        "old descriptor uuid must be dropped"
    );
    assert!(
        !entries.contains_key(&format!("{old_uuid}.0")),
        "old form body must be dropped"
    );
    assert!(
        entries.contains_key(new_uuid),
        "new descriptor uuid must be present"
    );
    assert!(
        entries.contains_key(&format!("{new_uuid}.0")),
        "new form body must be present"
    );
    let configinfo = plain_row(&entries["configinfo"]);
    assert!(
        !configinfo.contains(old_uuid),
        "configinfo must drop old uuid"
    );
    assert!(
        configinfo.contains(new_uuid),
        "configinfo must record new uuid"
    );
    assert!(
        configinfo.contains(&format!("{new_uuid}.0")),
        "configinfo must record new form body"
    );

    let back = common::temp_dir("load-uuid-replace-back");
    let back_run = export_with_platform(&out, &back, "8.5.1.1529");
    assert!(
        back_run.status.success(),
        "{}",
        String::from_utf8_lossy(&back_run.stderr)
    );
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn cfe_common_form_uuid_replacement_with_module_edit_round_trips() {
    let base = common::fixture("v85_form").join("input.cfe");
    let tree = common::temp_dir("load-uuid-replace-mod-src");
    let exp = export_with_platform(&base, &tree, "8.5.1.1529");
    assert!(
        exp.status.success(),
        "{}",
        String::from_utf8_lossy(&exp.stderr)
    );

    let form_xml = tree.join("CommonForms/ТестРасширение_Форма85.xml");
    let old_uuid = "6c1f0b2e-3a4d-4e5f-8a9b-0c1d2e3f4a5b";
    let new_uuid = "89a3bfd1-c04a-4caa-92ec-98fe253fe121";
    let original = fs::read_to_string(&form_xml).unwrap();
    fs::write(&form_xml, original.replace(old_uuid, new_uuid)).unwrap();

    let module = tree.join("CommonForms/ТестРасширение_Форма85/Ext/Form/Module.bsl");
    let mut text = fs::read_to_string(&module).unwrap();
    text.push_str("\r\n// uuid-replace-edit\r\n");
    fs::write(&module, &text).unwrap();

    let out = fresh_output("load-uuid-replace-mod-out", "cfe");
    let run = load_with_platform(&tree, &out, &base, "8.5.1.1529");
    assert!(
        run.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    let entries = packed_entries(&out);
    assert!(!entries.contains_key(old_uuid));
    assert!(!entries.contains_key(&format!("{old_uuid}.0")));
    assert!(entries.contains_key(new_uuid));
    assert!(entries.contains_key(&format!("{new_uuid}.0")));

    let back = common::temp_dir("load-uuid-replace-mod-back");
    let back_run = export_with_platform(&out, &back, "8.5.1.1529");
    assert!(
        back_run.status.success(),
        "{}",
        String::from_utf8_lossy(&back_run.stderr)
    );
    common::assert_tree_eq(&tree, &back);
}

#[test]
fn cfe_common_form_uuid_replacement_refuses_collision_with_existing_object() {
    let base = common::fixture("v85_form").join("input.cfe");
    let tree = common::temp_dir("load-uuid-collision-src");
    let exp = export_with_platform(&base, &tree, "8.5.1.1529");
    assert!(
        exp.status.success(),
        "{}",
        String::from_utf8_lossy(&exp.stderr)
    );

    let form_xml = tree.join("CommonForms/ТестРасширение_Форма85.xml");
    let old_uuid = "6c1f0b2e-3a4d-4e5f-8a9b-0c1d2e3f4a5b";
    let existing_module_uuid = "554f39c6-e029-4ee0-8535-8c15291a6a3f";
    let original = fs::read_to_string(&form_xml).unwrap();
    fs::write(&form_xml, original.replace(old_uuid, existing_module_uuid)).unwrap();

    let out = fresh_output("load-uuid-collision-out", "cfe");
    let run = load_with_platform(&tree, &out, &base, "8.5.1.1529");
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("already exists in the base container"),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(!out.exists());
}

#[test]
fn explicit_catalog_edit_survives_reload() {
    let source = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage/8.3.27.2214/combined/configuration.cf.b64"),
    )
    .unwrap();
    let base = fresh_output("load-catalog-base", "cf");
    fs::write(&*base, ibcmd_1c_text::decode_base64_mime(&source).unwrap()).unwrap();
    let tree = common::temp_dir("load-catalog-tree");
    let out = fresh_output("load-catalog-output", "cf");
    let export = |from: &Path, to: &Path| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["--telemetry", "cf", "export", "--platform", "8.3.27.2214"])
            .arg(from)
            .arg(to)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    let before = fs::read(&*base).unwrap();
    let load_edit = |target: &Path| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args([
                "--telemetry",
                "cf",
                "load",
                "--platform",
                "8.3.27.2214",
                "--base",
            ])
            .arg(&*base)
            .arg(&*tree)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            fs::read(&*base).unwrap() == before,
            "cf load changed the base for {}",
            target.display()
        );
        result
    };
    export(&base, &tree);
    let path = tree.join("Catalogs/CovTemplate.xml");
    let original = fs::read_to_string(&path).unwrap();
    for (field, value) in [("CodeLength", "9"), ("LevelCount", "2")] {
        let invalid = original.replace(
            &format!("<{field}>{value}</{field}>"),
            &format!("<{field}>4294967296</{field}>"),
        );
        assert_ne!(original, invalid);
        fs::write(&path, invalid).unwrap();
        let rejected = load_edit(&out);
        assert!(!rejected.status.success(), "accepted overflowing {field}");
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains(field)
                || String::from_utf8_lossy(&rejected.stdout).contains(field)
        );
        assert!(!out.exists());
    }
    for (field, value) in [
        ("CodeLength", "9"),
        ("LevelCount", "2"),
        ("CheckUnique", "true"),
        ("Autonumbering", "true"),
    ] {
        let tag = format!("<{field}>{value}</{field}>");
        assert!(original.contains(&tag));
        for replacement in [String::new(), format!("<{field}/>")] {
            fs::write(&path, original.replace(&tag, &replacement)).unwrap();
            let refused = load_edit(&out);
            assert!(!refused.status.success() && !out.exists(), "{field}");
        }
    }
    let edited = original.replace(
        "<CheckUnique>true</CheckUnique>",
        "<CheckUnique>false</CheckUnique>",
    );
    assert_ne!(original, edited);
    fs::write(&path, edited).unwrap();
    // A valid catalog edit must not be published if a sibling module lost a
    // required flag. Restore the module before trying the next invalid input.
    for (module, value) in [
        ("CovServer_true", "true"),
        ("CovClientOrdinaryApplication_false", "false"),
    ] {
        let module_path = tree.join(format!("CommonModules/{module}.xml"));
        let saved = fs::read_to_string(&module_path).unwrap();
        let flag = format!("<ClientOrdinaryApplication>{value}</ClientOrdinaryApplication>");
        let missing = saved.replacen(&flag, "", 1);
        assert_ne!(saved, missing, "{module}");
        fs::write(&module_path, missing).unwrap();
        let refused = load_edit(&out);
        assert_eq!(refused.status.code(), Some(2), "{module}");
        let report: serde_json::Value = serde_json::from_slice(&refused.stderr).unwrap();
        let error = &report["errors"][0];
        assert_eq!(error["code"], "load_failed");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("missing property")
                && message.contains("CommonModule.ClientOrdinaryApplication"),
            "{module}: {message}"
        );
        assert!(!out.exists(), "{module}");
        fs::write(module_path, saved).unwrap();
    }
    let check_reload = |target: &Path| {
        let result = load_edit(target);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let back = common::temp_dir("load-catalog-check");
        export(target, &back);
        // Only ConfigDumpInfo depends on the new generation.
        let content = |dir: &Path| {
            let mut files = common::files(dir);
            files.remove("ConfigDumpInfo.xml").unwrap();
            files
        };
        assert!(content(&tree) == content(&back), "{}", target.display());
    };
    check_reload(&out);

    // Explicit false is a second valid edit alongside the catalog change.
    let server = tree.join("CommonModules/CovServer_true.xml");
    let original = fs::read_to_string(&server).unwrap();
    assert!(original.contains("<Server>true</Server>"));
    let edited = original.replacen(
        "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>",
        "<ClientOrdinaryApplication>false</ClientOrdinaryApplication>",
        1,
    );
    assert_ne!(original, edited);
    fs::write(server, edited).unwrap();
    check_reload(&fresh_output("load-catalog-and-module", "cf"));
}

#[test]
fn stored_scalar_forward_and_reverse_preserve_tree() {
    use ibcmd_format_schema::{
        RevisionSpec, SlotAccounting, common_module, information_register as ir,
    };
    use ibcmd_restructure::brace::{Brace, parse_row};

    let coverage =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures/coverage");
    for profile in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let combined = coverage.join(profile).join("combined");
        let encoded = fs::read_to_string(combined.join("configuration.cf.b64")).unwrap();
        let mut base = fresh_output("scalar-base", "cf");
        fs::write(&*base, ibcmd_1c_text::decode_base64_mime(&encoded).unwrap()).unwrap();
        let run = |verb: &str, input: &Path, output: &Path, source: Option<&Path>| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            command
                .args(["--telemetry", "cf", verb, "--platform", profile])
                .arg(input)
                .arg(output);
            if let Some(source) = source {
                command.arg("--base").arg(source);
            }
            let result = command.output().unwrap();
            assert!(
                result.status.success(),
                "{profile} {verb}: {} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        };
        let tree = common::temp_dir("scalar-input");
        run("export", &base, &tree, None);

        // Pin the original UUIDs and entire rows, including fields masked in XML.
        let native_uuid = |relative: &str| {
            let native = fs::read(combined.join("native").join(relative)).unwrap();
            ibcmd_rs::module_blob::parse_simple_metadata_xml_properties(&native)
                .unwrap()
                .uuid
        };
        let module = native_uuid("CommonModules/CovClientOrdinaryApplication_false.xml");
        let register_path = "InformationRegisters/CovMainFilterOnPeriod_true.xml";
        let register = native_uuid(register_path);
        let stored_rows = |cf: &Path| {
            let archive = packed_archive(cf);
            let row = |uuid: &str| {
                let entry = archive.entries().iter().find(|e| e.name() == uuid).unwrap();
                parse_row(plain_row(entry.payload()).as_bytes()).unwrap()
            };
            (row(&module), row(&register))
        };
        let slot = |revision: &RevisionSpec, id| {
            revision
                .slots
                .iter()
                .position(|s| *s == SlotAccounting::Field(id))
                .unwrap()
        };
        let initial = stored_rows(&base);
        let mut changed = initial.clone();
        let fields = changed.0.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        let module_slot = |id| slot(&common_module::BASE.revision, id);
        let ordinary = module_slot(common_module::F_CLIENT_ORDINARY_APPLICATION);
        assert_eq!(fields[ordinary], Brace::flag(false));
        assert_eq!(
            fields[module_slot(common_module::F_SERVER)],
            Brace::flag(false)
        );
        fields[ordinary] = Brace::flag(true);

        // Nonperiodical hides the stored true bit. Only the period changes on disk.
        let fields = changed.1.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        let revision = ir::owner_revision(fields[0].as_atom().unwrap(), fields.len()).unwrap();
        let period = slot(revision, ir::F_PERIODICITY);
        let period_value =
            |name| Brace::atom(ir::PERIODICITY_VALUES.from_xml(Some(name)).unwrap().brace);
        assert_eq!(fields[period], period_value("Nonperiodical"));
        assert_eq!(
            fields[slot(revision, ir::F_MAIN_FILTER_ON_PERIOD)],
            Brace::flag(true)
        );
        fields[period] = period_value("Day");

        // Give each transition its own owner UUID. This checks every probe
        // in two CF updates per build, without mixing edits on one owner.
        let mut changes = Vec::new();
        for probe in include_str!("../tools/coverage/property_probes.txt").lines() {
            let path = tree.join(probe);
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let (name, _) = stem.strip_prefix("Cov").unwrap().split_once('_').unwrap();
            let original = fs::read_to_string(&path).unwrap();
            let template = fs::read_to_string(path.with_file_name("CovTemplate.xml")).unwrap();
            let value = |document: &str| {
                ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(document.as_bytes())
                    .unwrap()
                    .object()
                    .unwrap()
                    .path(&["Properties", name])
                    .unwrap()
                    .text
                    .clone()
            };
            let tag = |v: String| format!("<{name}>{v}</{name}>");
            let edited = original.replacen(&tag(value(&original)), &tag(value(&template)), 1);
            assert_ne!(edited, original, "{profile}/{probe}");
            changes.push((path, edited, original));
        }
        assert_eq!(changes.len(), 188);
        let relative = "Catalogs/CovTemplate.xml";
        let path = tree.join(relative);
        let original = fs::read_to_string(&path).unwrap();
        let edited = original.replacen(
            "<DescriptionLength>25</DescriptionLength>",
            "<DescriptionLength>10</DescriptionLength>",
            1,
        );
        assert_ne!(edited, original);
        changes.push((path, edited, original));
        // The stored flag becomes visible when this register gains a period.
        // Exercise both projections in the same full-tree comparison.
        let path = tree.join(register_path);
        let original = fs::read_to_string(&path).unwrap();
        assert!(original.contains("<MainFilterOnPeriod>false</MainFilterOnPeriod>"));
        let edited = original
            .replacen(
                ">Nonperiodical</InformationRegisterPeriodicity>",
                ">Day</InformationRegisterPeriodicity>",
                1,
            )
            .replacen("<MainFilterOnPeriod>false", "<MainFilterOnPeriod>true", 1);
        assert!(edited.contains(">Day</InformationRegisterPeriodicity>"));
        assert!(edited.contains("<MainFilterOnPeriod>true</MainFilterOnPeriod>"));
        changes.push((path, edited, original));
        for reverse in [false, true] {
            for (path, edited, original) in &changes {
                fs::write(path, if reverse { original } else { edited }).unwrap();
            }
            let next = fresh_output("scalar-updated", "cf");
            let back = common::temp_dir("scalar-check");
            run("load", &tree, &next, Some(&base));
            let expected = if reverse { &initial } else { &changed };
            assert_eq!(&stored_rows(&next), expected, "{profile} reverse={reverse}");
            run("export", &next, &back, None);
            for dir in [&tree, &back] {
                let index = dir.join("ConfigDumpInfo.xml");
                if index.exists() {
                    fs::remove_file(index).unwrap();
                }
            }
            common::assert_tree_eq(&tree, &back);
            base = next;
        }
    }
}
