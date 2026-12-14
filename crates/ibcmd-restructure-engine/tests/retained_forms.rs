//! Sanitized records with CF load / save and native re-export evidence in each recipe.
use ibcmd_form_body::FormBodyContainer;
use std::{collections::BTreeMap, fs, path::Path};

const HTML: &str = "corpus-legacy-html-layout37/input/body.txt";
const TABLE: &str = "corpus-legacy-dynamic-table42/input/body.txt";
const INPUT: &str = "corpus-legacy-object-bindings46/input/input-code.txt";
const LABEL: &str = "corpus-legacy-object-bindings46/input/label-code.txt";

fn load(version: &str, path: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join(path),
    )
    .unwrap()
}

fn check(text: &str) -> anyhow::Result<()> {
    let refs = BTreeMap::from([(
        "755fcf1d-ba3d-5d55-b66f-890051f29cdf".to_owned(),
        "CatalogObject.Sample".to_owned(),
    )]);
    FormBodyContainer::validate_retained(text, &refs)
}

#[test]
fn retains_measured_storage_across_profiles() {
    for version in ["8.3.27.2214", "8.5.1.1150"] {
        for path in [HTML, TABLE, INPUT, LABEL] {
            let text = load(version, path);
            check(&text).unwrap_or_else(|err| panic!("{version}/{path}: {err:#}"));
            check(&text.replace("Probe", "Renamed")).unwrap();
        }
    }
}

#[test]
fn malformed_storage_cannot_hide_behind_the_export_view() {
    for (path, original, replacement) in [
        (HTML, "{2,{37,", "{3,{37,"),
        (TABLE, "{3,{42,", "{3,{38,"),
        (LABEL, "{3,{46,", "{4,{46,"),
        (TABLE, "{21,{0},0,0,0,7,", "{21,{0},0,0,0,9,"),
        (INPUT, "{10,{0},0,0,0,0,", "{10,{0},0,0,0,0,0,"),
        (INPUT, "{2,{1},{-2}}", "{2,{2},{-2}}"),
        (LABEL, "{2,{1},{-2}}", "{1,{1},{-2}}"),
        (LABEL, "{2,{1},{-2}}", "{2,{1},{2}}"),
        (LABEL, "{2,{1},{-2}}", "{2,{1},{-98765}}"),
        (
            TABLE,
            "{1,00000000-0000-0000-0000-000000000000}",
            "{2,00000000-0000-0000-0000-000000000000}",
        ),
        (TABLE, "{49,{1,", "{51,{1,"),
        (HTML, "{32,{1,", "{33,{1,"),
        (HTML, "{4,1,{9,", "{4,2,{9,"),
        (HTML, r#"{1,1,{"",""}}"#, r#"{1,1,{"","bad"}}"#),
        (HTML, r#"{"",{"S"}}"#, r#"{"",{"S",99,9}}"#),
        (
            HTML,
            "1,00000000-0000-0000-0000-000000000000,{22,",
            "0,00000000-0000-0000-0000-000000000000,{22,",
        ),
        (HTML, r#""","",0,1,"",0,0}"#, r#""","",0,1,"",0,0,0}"#),
        (TABLE, "{0,0},{0,0},0,0}", "{0,0},{0,0},1,0}"),
    ] {
        let text = load("8.3.27.2214", path);
        let broken = text.replacen(original, replacement, 1);
        assert_ne!(text, broken, "{path}: missing {original}");
        assert!(check(&broken).is_err(), "{path}: accepted {replacement}");
    }
}

#[test]
fn nested_event_and_command_counts_are_checked_before_projection() {
    let mut failures = Vec::new();
    for (path, original, replacement) in [
        (
            HTML,
            "{0,00000000-0000-0000-0000-000000000000},{0},0,1,0,0,2,2",
            "{0,not-a-uuid},{0},0,1,0,0,2,2",
        ),
        (
            INPUT,
            "{0,00000000-0000-0000-0000-000000000000},{0},0,1,0,0,2,2",
            "{0,00000000-0000-0000-0000-000000000000},{1},0,1,0,0,2,2",
        ),
        (
            TABLE,
            "{0,0,0},1,{0,2,0},1,00000000-",
            "{0,0,0},1,{0,2,1},1,00000000-",
        ),
        (
            HTML,
            "{2,90,40,{3,4,{0}},0,{0}},{0},1,{19,",
            "{2,90,40,{3,4,{0}},0,{1}},{0},1,{19,",
        ),
        (
            HTML,
            "{2,90,40,{3,4,{0}},0,{0}},{0},1,{19,",
            "{2,90,40,{3,4,{0}},0,{0}},{1},1,{19,",
        ),
        (
            TABLE,
            r#"19,{"S",""},{0,0,0},{1,00000000-0000-0000-0000-000000000000},1,{21,"#,
            r#"19,{"S",""},{0,0,0},{2,00000000-0000-0000-0000-000000000000},1,{21,"#,
        ),
        (
            TABLE,
            r#"19,{"S",""},{0,0,0},{1,00000000-0000-0000-0000-000000000000},1,{21,"#,
            r#"19,{"S",""},{1,0,0},{1,00000000-0000-0000-0000-000000000000},1,{21,"#,
        ),
        (INPUT, "{0,1,0},1,{21,", "{9,1,0},1,{21,"),
        (
            INPUT,
            "{0,1,0},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100}",
            "{2,1,0},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100}",
        ),
        (
            LABEL,
            "{0,1,0},{3,4,{0}},{3,0,{0},0,1,0,",
            "{2,1,0},{3,4,{0}},{3,0,{0},0,1,0,",
        ),
        (LABEL, "{0,1,0},1,{21,", "{1,1,0},1,{21,"),
    ] {
        let text = load("8.3.27.2214", path);
        let broken = text.replacen(original, replacement, 1);
        assert_ne!(text, broken, "{path}: missing {original}");
        if check(&broken).is_ok() {
            failures.push(replacement);
        }
    }
    assert!(failures.is_empty(), "accepted {failures:?}");
}

#[test]
fn owner_binding_accepts_the_descriptor_spelling_and_the_xml_qname() {
    let mut refs = BTreeMap::new();
    let owner = "755fcf1d-ba3d-5d55-b66f-890051f29cdf";
    for path in [INPUT, LABEL] {
        let text = load("8.3.27.2214", path);
        for (name, valid) in [
            ("cfg:CatalogObject.Sample", true),
            ("CatalogObject.Sample", true),
            ("bad:CatalogObject.Sample", false),
            ("CatalogObject.", false),
            ("UnknownObject.Sample", false),
        ] {
            refs.insert(owner.to_owned(), name.to_owned());
            let result = FormBodyContainer::validate_retained(&text, &refs);
            assert_eq!(result.is_ok(), valid, "{name}: {result:?}");
        }
    }
}
