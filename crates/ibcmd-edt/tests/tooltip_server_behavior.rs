use formats_xml::form::{FormDialect, read_form, write_form};
use morph1c_core::version::{FormatVersion, with_roundtrip_target};

const SAMPLE: &str = include_str!("fixtures/v009-edt-fixes/extended-tooltip-tooltip.form");
const EDT: &str = "<onMainServerUnavalableBehavior>MakeDisable</onMainServerUnavalableBehavior>";
const XML: &str = "<OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>";

fn fixture() -> String {
    let anchor = "<extInfo xsi:type=\"form:LabelDecorationExtInfo\">";
    let source = SAMPLE.replacen(anchor, &format!("{EDT}{anchor}"), 1);
    assert_ne!(source, SAMPLE);
    source
}

#[test]
fn extended_tooltip_keeps_disable_behavior_on_both_projections() {
    let body = read_form(FormDialect::Edt, fixture().as_bytes()).unwrap();
    let designer = with_roundtrip_target(FormatVersion::new(2, 20), || {
        write_form(FormDialect::Designer, &body)
    })
    .unwrap();
    let xml = std::str::from_utf8(&designer).unwrap();
    assert_eq!(xml.matches(XML).count(), 1);
    assert!(
        xml.split_once("<ExtendedTooltip ")
            .unwrap()
            .1
            .split_once("</ExtendedTooltip>")
            .unwrap()
            .0
            .contains(XML)
    );
    let reparsed = read_form(FormDialect::Designer, &designer).unwrap();
    let out = write_form(FormDialect::Edt, &reparsed).unwrap();
    let edt = std::str::from_utf8(&out).unwrap();
    assert_eq!(edt.matches(EDT).count(), 1);
    let tooltip = edt
        .split_once("<extendedTooltip>")
        .unwrap()
        .1
        .split_once("</extendedTooltip>")
        .unwrap()
        .0;
    assert!(tooltip.find(EDT).unwrap() < tooltip.find("<extInfo ").unwrap());
    assert!(
        read_form(
            FormDialect::Designer,
            xml.replace("MakeDisable", "Invalid").as_bytes()
        )
        .is_err()
    );
}

#[test]
fn extended_tooltip_rejects_unknown_behavior_without_inventing_a_default() {
    let bad = fixture().replace("MakeDisable", "Invalid");
    assert!(read_form(FormDialect::Edt, bad.as_bytes()).is_err());
    let body = read_form(FormDialect::Edt, SAMPLE.as_bytes()).unwrap();
    for dialect in [FormDialect::Edt, FormDialect::Designer] {
        let bytes = with_roundtrip_target(FormatVersion::new(2, 20), || write_form(dialect, &body))
            .unwrap();
        assert!(
            !std::str::from_utf8(&bytes)
                .unwrap()
                .contains("MainServerUnavalableBehavior")
        );
    }
}
