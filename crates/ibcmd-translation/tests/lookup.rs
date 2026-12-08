use ibcmd_translation::{
    DictionaryProject, Domain, KeyCase, Lookup, Outcome, Storage, StoragePreferences, resolve,
};
use std::fs;
use std::path::Path;

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn interface_lookup() -> Lookup<'static> {
    Lookup {
        domain: Domain::Interface,
        language: "ro",
        owners: &["Main"],
        storages: &[Storage::Context, Storage::Common],
        key_case: KeyCase::Exact,
        context: Some((
            "CommonModules/OrderLabels/Module",
            "Method.Heading.NStr.Order %1.Lines",
        )),
        source: "Order %1",
    }
}

#[test]
fn resource_for_the_call_site_wins_over_identical_source_text() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\r\nParent-Project: Main\r\n",
    );
    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.lstr",
        "#Translations for: interface\r\n\r\nMethod.Heading.NStr.Order\\ %1.Lines=Comanda %1\r\n",
    );
    write(
        root,
        "src/CommonModules/ShipmentLabels/Module_ro.lstr",
        "#Translations for: interface\nMethod.Heading.NStr.Order\\ %1.Lines=Expediere %1\n",
    );
    write(
        root,
        "src/common_ro.lsdict",
        "#Translations for: common-interface\nOrder\\ %1=Rezerva %1\n",
    );
    let projects = [DictionaryProject::read(root, "Unused").unwrap()];
    assert_eq!(projects[0].owner(), "Main");

    let mut lookup = interface_lookup();
    let Outcome::Translated(order) = resolve(&projects, &lookup) else {
        panic!("order not translated")
    };
    assert_eq!(order.value, "Comanda %1");
    assert_eq!(order.line, 3);
    assert!(order.file.ends_with("OrderLabels/Module_ro.lstr"));

    lookup.context = Some((
        "CommonModules/ShipmentLabels/Module",
        "Method.Heading.NStr.Order %1.Lines",
    ));
    let Outcome::Translated(shipment) = resolve(&projects, &lookup) else {
        panic!("shipment not translated")
    };
    assert_eq!(shipment.value, "Expediere %1");

    lookup.storages = &[Storage::Common, Storage::Context];
    let Outcome::Translated(common) = resolve(&projects, &lookup) else {
        panic!("common not translated")
    };
    assert_eq!(common.value, "Rezerva %1");
}

#[test]
fn extension_lookup_can_fall_back_to_the_base_and_distinguishes_empty() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let extension = temp.path().join("extension");
    write(&base, "src/common_ro.lsdict", "Order\\ %1=Rezerva %1\n");
    write(
        &extension,
        "src/CommonModules/OrderLabels/Module_ro.lstr",
        "Method.Heading.NStr.Order\\ %1.Lines=\n",
    );
    let projects = [
        DictionaryProject::read(&base, "Main").unwrap(),
        DictionaryProject::read(&extension, "Extension").unwrap(),
    ];
    let mut lookup = interface_lookup();
    lookup.owners = &["Extension", "Main"];
    let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
        panic!("base not consulted")
    };
    assert_eq!(entry.value, "Rezerva %1");

    lookup.storages = &[Storage::Context];
    let Outcome::Empty(entries) = resolve(&projects, &lookup) else {
        panic!("empty not reported")
    };
    assert_eq!(entries.len(), 1);
    assert!(entries[0].value.is_empty());

    lookup.context = Some(("CommonModules/OrderLabels/Module", "Other"));
    assert!(matches!(resolve(&projects, &lookup), Outcome::Missing));
}

#[test]
fn model_context_reads_declared_locale_and_unicode_without_changing_interface_lookup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/Languages/Portuguese/Portuguese.tlx",
        "<!-- before -->\n<v8lang:V8TranslateLanguage xmlns:v8lang=\"http://1c.ru/langtool/v8/dt/lang/model\"><languageCode>p&#116;&#x5F;BR</languageCode></v8lang:V8TranslateLanguage>\n<!-- after -->",
    );
    write(
        root,
        "src/CommonModules/OrderLabels/Module_pt_BR.trans",
        "\u{feff}#Translations for: model\nMethod.Заголовок.Name=Nome\\u0020\\uD83D\\uDCE6\\\n   \\ttexto\n",
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    lookup.language = "pt-br";
    lookup.context = Some(("CommonModules/OrderLabels/Module", "Method.Заголовок.Name"));
    assert!(matches!(resolve(&projects, &lookup), Outcome::Missing));

    lookup.language = "pt_BR";
    assert!(matches!(resolve(&projects, &lookup), Outcome::Missing));
    lookup.domain = Domain::Model;
    let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
        panic!("model translation missing")
    };
    assert_eq!(entry.value, "Nome 📦\ttexto");
}

#[test]
fn tlx_language_code_rejects_nested_markup_and_unknown_references() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "src/Languages/Romanian/Romanian.tlx";
    for (content, expected) in [
        (
            "r<nested/>o",
            "languageCode in TLX must contain only text and XML references",
        ),
        ("r&unlisted;o", "unrecognized XML reference &unlisted;"),
        ("&fjlig;", "unrecognized XML reference &fjlig;"),
        ("r&amp;o", "invalid or repeated languageCode in TLX"),
        ("r &#111;", "invalid or repeated languageCode in TLX"),
    ] {
        write(
            root,
            path,
            &format!(
                "<V8TranslateLanguage><languageCode>{content}</languageCode></V8TranslateLanguage>"
            ),
        );
        let error = DictionaryProject::read(root, "Main").err().unwrap();
        assert_eq!(error.path, root.join(path));
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn tlx_rejects_character_data_outside_the_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "src/Languages/Romanian/Romanian.tlx";
    let element = "<V8TranslateLanguage><languageCode>ro</languageCode></V8TranslateLanguage>";
    for invalid in [
        "outside",
        "<![CDATA[extra]]>",
        "<![CDATA[]]>",
        "&amp;",
        "&#32;",
    ] {
        for content in [format!("{invalid}{element}"), format!("{element}{invalid}")] {
            write(root, path, &content);
            let error = DictionaryProject::read(root, "Main").err().unwrap();
            assert_eq!(error.path, root.join(path));
            assert!(
                error.to_string().contains("text outside the TLX root"),
                "{error}"
            );
        }
    }
}

#[test]
fn tlx_rejects_a_self_closing_language_code_before_or_after_a_valid_one() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "src/Languages/Romanian/Romanian.tlx";
    for declaration in [
        "<languageCode/>",
        "<languageCode/><languageCode>ro</languageCode>",
        "<languageCode>ro</languageCode><languageCode/>",
    ] {
        write(
            root,
            path,
            &format!("<V8TranslateLanguage>{declaration}</V8TranslateLanguage>"),
        );
        let error = DictionaryProject::read(root, "Main").err().unwrap();
        assert_eq!(error.path, root.join(path));
        assert!(
            error
                .to_string()
                .contains("invalid or repeated languageCode in TLX"),
            "{error}"
        );
    }
}

#[test]
fn folded_keys_keep_conflicting_alternatives() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/common_ro.lsdict",
        "Order\\ %1=Primul\nORDER\\ %1=Al doilea\n",
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
        panic!("exact key missing")
    };
    assert_eq!(entry.value, "Primul");

    lookup.key_case = KeyCase::Folded;
    let Outcome::Conflict(entries) = resolve(&projects, &lookup) else {
        panic!("case conflict missing")
    };
    assert_eq!(
        entries.iter().map(|entry| entry.line).collect::<Vec<_>>(),
        [1, 2]
    );
}

#[test]
fn edt_interface_context_uses_its_case_setting_and_last_entry() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = ".settings/translation_storages.yml";
    write(root, settings, "read: [context:interface]\n");
    let preferences = StoragePreferences::read(root).unwrap().unwrap();
    assert!(!preferences.interface_context_case_sensitive());
    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.lstr",
        "Method.Heading.NStr.Order\\ %1.Lines=Primul\nMethod.Heading.NStr.ORDER\\ %1.Lines=Al doilea\n",
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    lookup.key_case = KeyCase::LanguageToolContext {
        case_sensitive: false,
    };
    let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
        panic!("case-insensitive context entry missing")
    };
    assert_eq!((entry.line, entry.value.as_str()), (2, "Al doilea"));

    write(
        root,
        settings,
        "read: [context:interface]\ncontext:\n  interface:\n    settings:\n      key_case_sensitve: 'true'\n",
    );
    let preferences = StoragePreferences::read(root).unwrap().unwrap();
    assert!(preferences.interface_context_case_sensitive());
    lookup.key_case = KeyCase::LanguageToolContext {
        case_sensitive: true,
    };
    let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
        panic!("case-sensitive context entry missing")
    };
    assert_eq!((entry.line, entry.value.as_str()), (1, "Primul"));
}

#[test]
fn edt_context_does_not_treat_distinct_segment_boundaries_as_duplicates() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.lstr",
        r"Method.Heading.NStr.A\.B.Lines=First
Method.Heading.NStr.A.B.Lines=Second
",
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    lookup.key_case = KeyCase::LanguageToolContext {
        case_sensitive: false,
    };
    lookup.context = Some((
        "CommonModules/OrderLabels/Module",
        "Method.Heading.NStr.A.B.Lines",
    ));
    let Outcome::Conflict(entries) = resolve(&projects, &lookup) else {
        panic!("distinct keys with the same flattened spelling must remain ambiguous")
    };
    assert_eq!(
        entries.iter().map(|entry| entry.line).collect::<Vec<_>>(),
        [1, 2]
    );
}

#[test]
fn lstr_escapes_match_language_tool() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/CommonForms/Example/Form_ro.lstr",
        include_str!("fixtures/langtool_escapes_ro.lstr"),
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    for (key, expected) in [
        ("Item.Hint.Title", "aplicațieunde"),
        ("Item.LineBreak.Title", "aplicație\nunde"),
        ("Item.LiteralBackslash.Title", r"aplicație\unde"),
        ("Item.UnicodeLike.Title", "aplicațieu021B"),
    ] {
        lookup.context = Some(("CommonForms/Example/Form", key));
        let Outcome::Translated(entry) = resolve(&projects, &lookup) else {
            panic!("missing fixture translation for {key}");
        };
        assert_eq!(entry.value, expected, "{key}");
    }
    lookup.context = Some(("CommonForms/Example/Form", "Item.Empty.Title"));
    let Outcome::Empty(entries) = resolve(&projects, &lookup) else {
        panic!("a final continuation is an empty value in a Language Tool .lstr file");
    };
    assert_eq!(entries.len(), 1);
    assert!(entries[0].value.is_empty());
}

#[test]
fn malformed_and_unsupported_dictionaries_return_a_location() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.properties",
        "#Translations for: interface\nBad=\\u012X\n",
    );
    let error = DictionaryProject::read(root, "Main").err().unwrap();
    assert_eq!(error.line, Some(2));
    assert!(error.to_string().contains("invalid Unicode escape"));

    let other = tempfile::tempdir().unwrap();
    write(
        other.path(),
        "src/CommonModules/OrderLabels/Module_ro.nstr",
        "Key=Value\n",
    );
    let error = DictionaryProject::read(other.path(), "Main").err().unwrap();
    assert!(
        error
            .to_string()
            .contains("unsupported dictionary format .nstr")
    );
}

#[test]
fn invalid_dictionary_suffix_reports_the_collected_file_path() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "src/CommonModules/OrderLabels/Module_123.lstr";
    write(root, path, "#Translations for: interface\nKey=Value\n");
    let error = DictionaryProject::read(root, "Main").err().unwrap();
    assert_eq!(error.path, root.join(path));
    assert!(error.path.is_absolute());
    assert!(
        error
            .to_string()
            .contains("missing or invalid dictionary language suffix")
    );
}

#[test]
fn physical_continuations_preserve_paired_backslashes_and_explicit_empty_lines() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "src/CommonModules/OrderLabels/Module_ro.lstr";
    let repetitions = 4096;
    let continuation = format!("  {}\r\n", "\\".repeat(3));
    let source = format!(
        "Many=prefix\\\r\n{}\r\nNext=independent\r\nEmpty=\\\r\n\r\n",
        continuation.repeat(repetitions)
    );
    write(root, path, &source);
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let mut lookup = interface_lookup();
    lookup.context = Some(("CommonModules/OrderLabels/Module", "Many"));
    let Outcome::Translated(many) = resolve(&projects, &lookup) else {
        panic!("continued value not found");
    };
    assert_eq!(many.value, format!("prefix{}", "\\".repeat(repetitions)));
    assert_eq!(many.line, 1);
    lookup.context = Some(("CommonModules/OrderLabels/Module", "Next"));
    let Outcome::Translated(next) = resolve(&projects, &lookup) else {
        panic!("next property was consumed during continuation");
    };
    assert_eq!(next.value, "independent");
    assert_eq!(next.line, repetitions + 3);
    lookup.context = Some(("CommonModules/OrderLabels/Module", "Empty"));
    assert!(matches!(resolve(&projects, &lookup), Outcome::Empty(_)));

    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.properties",
        "#Translations for: interface\nUnfinished=\\\n",
    );
    let error = DictionaryProject::read(root, "Main").err().unwrap();
    assert_eq!(error.line, Some(2));
    assert!(error.to_string().contains("unterminated line continuation"));
}

#[test]
fn storage_preferences_preserve_domain_order_and_common_segments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        ".settings/translation_storages.yml",
        "read:\n  - dictionary:common-camelcase\n  - context:interface\n  - dictionary:common\n  - context:model\n  - dictionary:common-interface\n",
    );
    write(
        root,
        "src/common_camelcase_en.dict",
        "\u{feff}\r\n# generated dictionary\r\n #Translations for: common-camelcase\r\nExample=FromCamelCase\r\n",
    );
    write(
        root,
        "src/common_en.dict",
        "#Translations for: common\nExample=FromCommon\n",
    );
    write(
        root,
        "src/CommonModules/OrderLabels/Module_en.properties",
        "#Translations for: model\rMethod.Example.Name=FromContext\r",
    );
    let projects = [DictionaryProject::read(root, "Main").unwrap()];
    let config = StoragePreferences::read(root).unwrap().unwrap();
    assert_eq!(
        config.for_domain(Domain::Interface),
        [Storage::Context, Storage::Common]
    );

    let mut lookup = Lookup {
        domain: Domain::Model,
        language: "en",
        owners: &["Main"],
        storages: config.for_domain(Domain::Model),
        key_case: KeyCase::Exact,
        context: Some(("CommonModules/OrderLabels/Module", "Method.Example.Name")),
        source: "Example",
    };
    let Outcome::Translated(first) = resolve(&projects, &lookup) else {
        panic!("storage order missing")
    };
    assert_eq!(first.value, "FromCamelCase");
    assert_eq!(first.line, 4);

    lookup.storages = &[Storage::Context];
    let Outcome::Translated(context) = resolve(&projects, &lookup) else {
        panic!("properties context missing")
    };
    assert_eq!(context.value, "FromContext");
    assert_eq!(context.line, 2);
}

#[test]
fn invalid_storage_headers_in_the_preamble_report_their_line() {
    for (preamble, diagnostic) in [
        ("! header follows\n", "unrecognized storage header"),
        ("#Translations for: common\n", "conflicting storage headers"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        write(
            temp.path(),
            "src/common_en.dict",
            &format!("{preamble}#Translations for: unknown\nKey=Value\n"),
        );
        let error = DictionaryProject::read(temp.path(), "Main").err().unwrap();
        assert_eq!(error.line, Some(2));
        assert!(error.to_string().contains(diagnostic), "{error}");
    }
}

#[test]
fn unsupported_storage_identifier_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        ".settings/translation_storages.yml",
        "read: [external:unattested]\n",
    );
    let error = StoragePreferences::read(temp.path()).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("unsupported storage id external:unattested")
    );
}
