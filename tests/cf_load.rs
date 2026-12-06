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
fn editing_only_an_existing_help_page_loads_the_owning_row() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage/8.5.1.1529/corpus-palette-help-and-interface");
    let work = common::temp_dir("load-existing-help-page");
    fs::create_dir_all(&work).unwrap();
    let encoded = fs::read_to_string(fixture.join("configuration.cf.b64")).unwrap();
    let base = work.join("base.cf");
    let tree = work.join("edited");
    let output = work.join("loaded.cf");
    let back = work.join("back");
    fs::write(&base, ibcmd_1c_text::decode_base64_mime(&encoded).unwrap()).unwrap();
    let invoke = |args: &[&std::ffi::OsStr]| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(args)
            .args(["--platform", "8.5.1.1529"])
            .env("PATH", "")
            .env_remove("IBCMD_RS_LOAD_NO_VERIFY")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    };
    invoke(&[
        "cf".as_ref(),
        "export".as_ref(),
        base.as_os_str(),
        tree.as_os_str(),
    ]);
    let path = "Catalogs/CovHelpTarget/Ext/Help/ru.html";
    let original = fs::read_to_string(tree.join(path)).unwrap();
    assert_eq!(
        fs::read(tree.join(path)).unwrap(),
        fs::read(fixture.join("native").join(path)).unwrap()
    );
    assert_eq!(original.matches("Coverage target").count(), 1);
    fs::write(
        tree.join(path),
        original.replace("Coverage target", "Selected coverage target"),
    )
    .unwrap();
    let before = fs::read(&base).unwrap();
    invoke(&[
        "cf".as_ref(),
        "load".as_ref(),
        tree.as_os_str(),
        output.as_os_str(),
        "--base".as_ref(),
        base.as_os_str(),
    ]);
    invoke(&[
        "cf".as_ref(),
        "export".as_ref(),
        output.as_os_str(),
        back.as_os_str(),
    ]);
    assert_eq!(fs::read(&base).unwrap(), before);
    let mut diff = ibcmd_rs::load::diff_trees(&tree, &back).unwrap();
    diff.changed.retain(|path| path != "ConfigDumpInfo.xml");
    assert!(
        diff.changed.is_empty() && diff.added.is_empty() && diff.removed.is_empty(),
        "{diff:?}"
    );
}

#[test]
fn an_existing_child_type_edit_is_loaded_with_strict_verification() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain");
    let work = common::temp_dir("load-existing-child-type");
    fs::create_dir_all(&work).unwrap();
    let base = work.join("base.cf");
    let tree = work.join("edited");
    let output = work.join("loaded.cf");
    let back = work.join("back");
    let invoke = |args: &[&std::ffi::OsStr]| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(args)
            .args(["--platform", "8.3.27.2214"])
            .env("PATH", "")
            .env_remove("IBCMD_RS_LOAD_NO_VERIFY")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    };
    invoke(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        "--base-free".as_ref(),
        source.as_os_str(),
        base.as_os_str(),
    ]);
    invoke(&[
        "cf".as_ref(),
        "export".as_ref(),
        base.as_os_str(),
        tree.as_os_str(),
    ]);
    let path = "Catalogs/CorpusList.xml";
    let original = fs::read_to_string(tree.join(path)).unwrap();
    let from = "<v8:Length>20</v8:Length>";
    assert_eq!(original.matches(from).count(), 1);
    let edited = original.replace(from, "<v8:Length>40</v8:Length>");
    fs::write(tree.join(path), &edited).unwrap();
    let base_before = fs::read(&base).unwrap();
    invoke(&[
        "cf".as_ref(),
        "load".as_ref(),
        "--base".as_ref(),
        base.as_os_str(),
        tree.as_os_str(),
        output.as_os_str(),
    ]);
    invoke(&[
        "cf".as_ref(),
        "export".as_ref(),
        output.as_os_str(),
        back.as_os_str(),
    ]);
    assert_eq!(fs::read(&base).unwrap(), base_before);
    assert_eq!(fs::read_to_string(back.join(path)).unwrap(), edited);
    let before = common::files(&tree);
    let after = common::files(&back);
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in before {
        if path != "ConfigDumpInfo.xml" {
            assert_eq!(after[&path], bytes, "neighbour changed: {path}");
        }
    }
}

#[test]
fn existing_external_table_fields_round_trip_through_the_compiled_edit() {
    let work = common::temp_dir("load-existing-eds-fields");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/eds-matrix");
    let base = fixture.join("configuration.cf");
    let source = work.join("source");
    let first = work.join("added.cf");
    let second = work.join("changed.cf");
    let first_export = work.join("added");
    let second_export = work.join("changed");
    let original_base = fs::read(&base).unwrap();
    let invoke = |args: &[&std::ffi::OsStr]| {
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(args)
            .args(["--platform", "8.3.27.2214"])
            .env("PATH", "")
            .env_remove("IBCMD_RS_LOAD_NO_VERIFY")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    };
    let export = |from: &Path, to: &Path| {
        invoke(&[
            "cf".as_ref(),
            "export".as_ref(),
            from.as_os_str(),
            to.as_os_str(),
        ]);
    };
    let overlay = |src: &Path, from: &Path, to: &Path| {
        invoke(&[
            "cf".as_ref(),
            "load".as_ref(),
            src.as_os_str(),
            to.as_os_str(),
            "--base".as_ref(),
            from.as_os_str(),
        ]);
    };
    let assert_exact = |expected: &Path, actual: &Path| {
        let mut left = common::files(expected);
        let mut right = common::files(actual);
        left.remove("ConfigDumpInfo.xml");
        right.remove("ConfigDumpInfo.xml");
        assert_eq!(
            left.keys().collect::<Vec<_>>(),
            right.keys().collect::<Vec<_>>()
        );
        for (name, bytes) in left {
            assert_eq!(right[&name], bytes, "source changed: {name}");
        }
    };

    export(&base, &source);
    let path = "ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1.xml";
    let native = fs::read_to_string(source.join(path)).unwrap();
    assert_eq!(
        native,
        fs::read_to_string(fixture.join("table.xml")).unwrap()
    );
    let start = native.find("\t\t\t<Field uuid=\"").unwrap();
    let end = start + native[start..].find("</Field>").unwrap() + "</Field>".len();
    let field = &native[start..end];
    let id_start = field.find("uuid=\"").unwrap() + "uuid=\"".len();
    let id = &field[id_start..id_start + 36];
    uuid::Uuid::parse_str(id).unwrap();
    let new_id = "f42ccf00-06be-4d65-8bf5-a88ec7541c14";
    assert!(!native.contains(new_id));
    let added = field
        .replacen(id, new_id, 1)
        .replace("<Name>Поле1</Name>", "<Name>CoverageAddedField</Name>")
        .replace(
            "<NameInDataSource>Test</NameInDataSource>",
            "<NameInDataSource>FixtureData2</NameInDataSource>",
        );
    assert!(added.contains("CoverageAddedField") && added.contains("FixtureData2"));
    let separator = if native.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let modified = format!("{}{separator}{added}{}", &native[..end], &native[end..]);
    fs::write(source.join(path), modified).unwrap();
    overlay(&source, &base, &first);
    export(&first, &first_export);
    assert_exact(&source, &first_export);
    assert_eq!(fs::read(&base).unwrap(), original_base);

    // Membership is now unchanged. A header-only legacy patch is still
    // insufficient: the external field type is part of the typed child row.
    let text = fs::read_to_string(first_export.join(path)).unwrap();
    let start = text.find(new_id).unwrap();
    let changed = format!(
        "{}{}",
        &text[..start],
        text[start..].replacen("<v8:Length>10</v8:Length>", "<v8:Length>23</v8:Length>", 1)
    );
    assert_ne!(text, changed);
    fs::write(first_export.join(path), changed).unwrap();
    let first_before = fs::read(&first).unwrap();
    overlay(&first_export, &first, &second);
    export(&second, &second_export);
    assert_exact(&first_export, &second_export);
    assert_eq!(fs::read(&first).unwrap(), first_before);
}

#[test]
fn nested_external_source_member_type_edits_use_the_typed_compilers_on_both_builds() {
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures/coverage");
    for profile in ["8.3.27.2214", "8.5.1.1529"] {
        let fixture = fixtures
            .join(profile)
            .join("corpus-nested-external-data-source");
        let work = common::temp_dir("load-existing-eds-all-descriptors");
        fs::create_dir_all(&work).unwrap();
        let base = work.join("base.cf");
        let tree = work.join("source");
        let output = work.join("loaded.cf");
        let exported = work.join("exported");
        let stored = ibcmd_1c_text::decode_base64_mime(
            &fs::read_to_string(fixture.join("configuration.cf.b64")).unwrap(),
        )
        .unwrap();
        fs::write(&base, &stored).unwrap();
        let invoke = |args: &[&std::ffi::OsStr]| {
            let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(args)
                .args(["--platform", profile])
                .env("PATH", "")
                .env_remove("IBCMD_RS_LOAD_NO_VERIFY")
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{profile} {args:?}: {}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        };
        invoke(&[
            "cf".as_ref(),
            "export".as_ref(),
            base.as_os_str(),
            tree.as_os_str(),
        ]);
        let mut initial = common::files(&tree);
        initial.remove("ConfigDumpInfo.xml");
        assert_eq!(initial, common::files(&fixture.join("native")));
        // Each change keeps exactly the same descriptor and member identities;
        // a header-only patch must not silently retain the old inline types.
        for (path, new_length) in [
            ("ExternalDataSources/CovNestedEDS_Full.xml", 11),
            (
                "ExternalDataSources/CovNestedEDS_Full/Tables/CovTable.xml",
                12,
            ),
            (
                "ExternalDataSources/CovNestedEDS_Full/Cubes/CovCube.xml",
                13,
            ),
            (
                "ExternalDataSources/CovNestedEDS_Full/Cubes/CovCube/DimensionTables/CovDimensionTable.xml",
                14,
            ),
        ] {
            let text = fs::read_to_string(tree.join(path)).unwrap();
            let marker = "<v8:Length>10</v8:Length>";
            assert_eq!(text.matches(marker).count(), 1, "{profile} {path}");
            fs::write(
                tree.join(path),
                text.replace(marker, &format!("<v8:Length>{new_length}</v8:Length>")),
            )
            .unwrap();
        }
        invoke(&[
            "cf".as_ref(),
            "load".as_ref(),
            tree.as_os_str(),
            output.as_os_str(),
            "--base".as_ref(),
            base.as_os_str(),
        ]);
        invoke(&[
            "cf".as_ref(),
            "export".as_ref(),
            output.as_os_str(),
            exported.as_os_str(),
        ]);
        let mut expected = common::files(&tree);
        expected.remove("ConfigDumpInfo.xml");
        let mut actual = common::files(&exported);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(
            expected.keys().collect::<Vec<_>>(),
            actual.keys().collect::<Vec<_>>()
        );
        for (path, bytes) in expected {
            assert_eq!(actual[&path], bytes, "{profile} {path}");
        }
        assert_eq!(fs::read(&base).unwrap(), stored);
    }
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

#[test]
fn contextual_source_cfe_module_and_form_overlay_preserves_exact_graph() {
    use ibcmd_mssql_extensions::cas::CasManifest;
    use sha1::{Digest, Sha1};

    for platform in ["8.3.27.2214", "8.5.1.1529"] {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{platform}/extensions/combined-real-world"
        ));
        let context = fixture.join("input/base");
        let work = common::temp_dir("source-cfe-overlay");
        fs::create_dir_all(&work).unwrap();
        let base = work.join("base.cfe");
        let tree = work.join("edited");
        let output = work.join("loaded.cfe");
        let back = work.join("back");
        let encoded = fs::read_to_string(fixture.join("variants/CovCombined.cfe.b64")).unwrap();
        fs::write(&base, ibcmd_1c_text::decode_base64_mime(&encoded).unwrap()).unwrap();
        let invoke = |verb: &str, input: &Path, target: &Path, load_base: Option<&Path>| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            command
                .args(["cf", verb])
                .arg(input)
                .arg(target)
                .args(["--platform", platform, "--base-source"])
                .arg(&context)
                .env("PATH", "")
                .env_remove("IBCMD_RS_LOAD_NO_VERIFY");
            if let Some(load_base) = load_base {
                command.arg("--base").arg(load_base);
            } else {
                command.arg("--fail-on-opaque");
            }
            let result = command.output().unwrap();
            assert!(
                result.status.success(),
                "{} {}: {}{}",
                platform,
                verb,
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            result
        };
        invoke("export", &base, &tree, None);
        let before = packed_entries(&base);
        for path in [
            "CommonModules/Cov_Companions/Ext/Module.bsl",
            "DataProcessors/Cov_ImportTools/Forms/Main/Ext/Form/Module.bsl",
        ] {
            let mut text = fs::read(tree.join(path)).unwrap();
            text.extend_from_slice(b"\r\n// Edited only for Source CFE overlay.\r\n");
            fs::write(tree.join(path), text).unwrap();
        }
        let report = invoke("load", &tree, &output, Some(&base));
        let fields: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
        assert_eq!(fields["modules"], 1);
        assert_eq!(fields["forms"], 1);
        assert_eq!(fields["compiled_objects"], serde_json::json!([]));
        invoke("export", &output, &back, None);
        common::assert_tree_eq(&tree, &back);
        let after = packed_entries(&output);
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>()
        );
        let changed = before
            .iter()
            .filter(|(key, payload)| after[*key] != **payload)
            .count();
        assert_eq!(
            changed, 3,
            "only two edited storage rows and configinfo change"
        );
        let prior = CasManifest::decode(&before["configinfo"]).unwrap();
        let current = CasManifest::decode(&after["configinfo"]).unwrap();
        assert_eq!(prior.identity(), current.identity());
        for row in current.entries() {
            let digest: [u8; 20] = Sha1::digest(&after[&row.logical_name]).into();
            assert_eq!(&digest, row.content_hash.as_bytes());
        }
    }
}

/// Every entry of the container at `path` by name, packed as stored.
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
