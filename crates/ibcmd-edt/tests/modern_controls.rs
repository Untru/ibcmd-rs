//! XML 2.21 managed controls must survive the EDT codec without source replay.
use formats_xml::form::{FormDialect, read_form, write_form};
use morph1c_core::version::{FormatVersion, with_roundtrip_target};
use std::path::Path;

fn fixture(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native")
        .join(path)
        .join("Ext/Form.xml")
}

fn round_trip(path: &str) -> Result<(), String> {
    let xml = std::fs::read(fixture(path)).map_err(|e| e.to_string())?;
    with_roundtrip_target(FormatVersion::new(2, 21), || {
        let form = read_form(FormDialect::Designer, &xml).map_err(|e| format!("read XML: {e}"))?;
        let edt = write_form(FormDialect::Edt, &form).map_err(|e| format!("write EDT: {e}"))?;
        let current = read_form(FormDialect::Edt, &edt).map_err(|e| format!("read EDT: {e}"))?;
        let returned =
            write_form(FormDialect::Designer, &current).map_err(|e| format!("write XML: {e}"))?;
        if xml != returned {
            return Err("XML differs after EDT conversion".into());
        }
        Ok(())
    })
}

fn check_forms(forms: impl Iterator<Item = String>) {
    let failures: Vec<_> = forms
        .filter_map(|path| round_trip(&path).err().map(|why| format!("{path}: {why}")))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn malformed_controls_are_still_rejected() {
    for (form, from, to, expected) in [
        (
            "CovCheckBoxFieldHorizontalStretch_true",
            "HorizontalStretch",
            "UnexpectedStretch",
            "UnexpectedStretch",
        ),
        (
            "CovModernInputFieldWidthInCard",
            ">Full</WidthInCard>",
            ">UnknownWidth</WidthInCard>",
            "UnknownWidth",
        ),
    ] {
        let xml = std::fs::read_to_string(fixture(&format!("CommonForms/{form}"))).unwrap();
        let changed = xml.replace(from, to);
        assert_ne!(changed, xml);
        let err = with_roundtrip_target(FormatVersion::new(2, 21), || {
            read_form(FormDialect::Designer, changed.as_bytes())
        })
        .unwrap_err();
        assert!(err.to_string().contains(expected), "{form}: {err}");
    }
}

#[test]
fn button_controls() {
    check_forms(
        [
            "CommonForms/CovBoundButtonCheck_true",
            "Catalogs/CovObservedOwnerModern/Forms/CovOwnedScalarButtonCheck_true",
        ]
        .into_iter()
        .map(String::from),
    );
}

#[test]
fn scalar_values_in_common_and_owned_forms() {
    let names = [
        "CheckBoxFieldHorizontalStretch_true",
        "CheckBoxFieldTumblerRepresentation_Text",
        "InputFieldCellMark_IconCircle",
        "InputFieldCellMark_ShapeUnderTextOval",
        "InputFieldTimeChoiceMode_Interval60Minutes",
        "LabelFieldCellMark_IconCircle",
        "LabelFieldCellMark_ShapeUnderTextOval",
        "PictureDecorationBackgroundShowMode_ShowAndIncreaseSize",
        "PictureFieldBackgroundShowMode_DontShow",
        "PictureFieldBackgroundShowMode_ShowAndDontIncreaseSize",
        "SpreadSheetDocumentFieldCellActionsButtonViewMode_DontShow",
        "TableMobileDeviceTableType_Cards",
    ];
    let prefixes = [
        "CommonForms/Cov",
        "CommonForms/CovBound",
        "Catalogs/CovObservedOwnerModern/Forms/CovOwnedScalar",
        "Catalogs/CovOwnedScalarModernTemplate/Forms/CovOwnedScalar",
    ];
    check_forms(names.into_iter().flat_map(|name| {
        prefixes
            .into_iter()
            .map(move |prefix| format!("{prefix}{name}"))
    }));
}

#[test]
fn modern_and_hybrid_controls() {
    let names = [
        "InputFieldAutofillHint",
        "InputFieldWidthInCard",
        "GeographicalSchema",
        "ChoicePeriod",
    ];
    check_forms(names.into_iter().flat_map(|name| {
        ["CovModern", "CovHybrid"]
            .into_iter()
            .map(move |prefix| format!("CommonForms/{prefix}{name}"))
    }));
}
