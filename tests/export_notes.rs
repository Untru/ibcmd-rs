//! What the export report says about the parts it did not write. The
//! containers are platform-built fixtures damaged on purpose
//! (`_onecdec/make_export_notes_fixtures.py`).

use crate::common;

fn export_report(run: &std::process::Output) -> serde_json::Value {
    if !run.stdout.is_empty() {
        return serde_json::from_slice(&run.stdout).unwrap();
    }
    // Failed exports write the JSON report to stderr, possibly preceded by
    // diagnostic `model export:` lines.
    let stderr = std::str::from_utf8(&run.stderr).unwrap();
    let json = if stderr.starts_with('{') {
        stderr
    } else {
        let offset = stderr
            .find("\n{")
            .unwrap_or_else(|| panic!("expected JSON report on stderr, got:\n{stderr}"))
            + 1;
        &stderr[offset..]
    };
    serde_json::from_str(json).unwrap()
}

fn find_entry(report: &serde_json::Value, entry: &str) -> (String, String) {
    let found = report["export"]["storage"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|candidate| candidate["logical_name"] == entry)
        .unwrap_or_else(|| panic!("{entry} is not in the report"));
    (
        found["disposition"].as_str().unwrap_or_default().to_owned(),
        found["message"].as_str().unwrap_or_default().to_owned(),
    )
}

fn entry_message(input: &str, tag: &str, entry: &str) -> (String, String) {
    let out = common::temp_dir(tag);
    let run = common::export(&common::fixture("export_notes").join(input), &out);
    let report = export_report(&run);
    find_entry(&report, entry)
}

#[test]
fn a_metadata_object_not_written_is_named_with_its_reason() {
    // Before: "no legacy family decoder recognized this storage entry" --
    // true of root/version, misleading for an object that was recognized and
    // refused (1Cv8_обф.cf: Catalogs/узЗадачи.xml and two more). Because the
    // broken CommonForm also withholds Configuration.xml, export exits 2 with
    // `missing_root_descriptor` while preserving the per-entry reason.
    let out = common::temp_dir("notes-metadata");
    let run = common::export(
        &common::fixture("export_notes").join("metadata_miss.cf"),
        &out,
    );
    assert_eq!(run.status.code(), Some(2));
    assert!(run.stdout.is_empty());
    let report = export_report(&run);
    assert_eq!(report["ok"], false);
    assert!(
        report["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|error| error["code"] == "missing_root_descriptor"),
        "{report}"
    );
    assert!(!out.join("Configuration.xml").exists(), "{report}");
    assert!(
        report
            .to_string()
            .contains("Configuration.xml not written ("),
        "{report}"
    );
    let (disposition, message) = find_entry(&report, "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a12");
    assert_eq!(disposition, "opaque");
    assert!(
        message.contains("CommonForm 5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a12 not written (header"),
        "{message}"
    );
}

#[test]
fn an_unreadable_object_keeps_the_kind_its_configuration_gives_it() {
    // The configuration root lists ФормаСправа among its common forms; its
    // own row, unreadable, used to be guessed a common picture, and its form
    // body was written as CommonPictures/ФормаСправа/Ext/Picture.xml.
    let out = common::temp_dir("notes-kind");
    let run = common::export(&common::fixture("export_notes").join("wrong_kind.cf"), &out);
    assert!(
        run.status.code().is_some(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(!out.join("CommonPictures").exists());
}

#[test]
fn a_withheld_form_body_is_named() {
    // A form whose Form.xml is withheld as opaque used to leave no trace in
    // the report: its entry read "supported" when the module was written.
    let (_, message) = entry_message(
        "withheld_form.cf",
        "notes-form",
        "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21.0",
    );
    assert!(
        message.contains("CommonForms/ФормаДаты/Ext/Form.xml withheld (")
            && message.contains("choice_list"),
        "{message}"
    );
}

#[test]
fn an_absent_default_form_keeps_its_uuid_and_a_supported_configuration_entry() {
    // The fixture changes only DefaultSearchForm in the native search_form
    // archive. Like DefaultReportForm, it is a CommonForm object reference.
    // A complete inventory proves this UUID absent, so Designer keeps it.
    let out = common::temp_dir("notes-search-form");
    let run = common::export(
        &common::fixture("export_notes").join("unresolved_search_form.cf"),
        &out,
    );
    assert!(run.status.success(), "{run:?}");
    assert!(!run.stdout.is_empty());
    let report = export_report(&run);
    assert_eq!(report["ok"], true, "{report}");
    let (disposition, message) = find_entry(&report, "ba46775a-8ecc-49a2-8dc9-f4173b708a73");
    assert_eq!(disposition, "supported");
    assert!(message.is_empty(), "{message}");
    let native = std::fs::read_to_string(common::fixture("search_form/Configuration.xml")).unwrap();
    let expected = native.replace(
        "<DefaultSearchForm>CommonForm.ФормаПоиска</DefaultSearchForm>",
        "<DefaultSearchForm>ffffffff-0000-4000-8000-0000000000aa</DefaultSearchForm>",
    );
    assert_ne!(expected, native);
    assert_eq!(
        std::fs::read_to_string(out.join("Configuration.xml")).unwrap(),
        expected
    );
}
