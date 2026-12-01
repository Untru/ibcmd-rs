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
        "<v8lang:V8TranslateLanguage xmlns:v8lang=\"http://1c.ru/langtool/v8/dt/lang/model\"><languageCode>pt_BR</languageCode></v8lang:V8TranslateLanguage>",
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
fn malformed_and_unsupported_dictionaries_return_a_location() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "src/CommonModules/OrderLabels/Module_ro.lstr",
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
