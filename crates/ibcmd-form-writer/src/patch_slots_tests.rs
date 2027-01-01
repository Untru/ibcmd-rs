//! Keep the stored writer's input vocabulary independent of whole-form import.
use super::*;

#[test]
fn measured_root_values_are_specific_to_whole_form_writes() {
    use ibcmd_form_schema::FormRootPropertyBagSchema as Bag;

    for (name, key, uuid, value, code) in [
        (
            "AutoTime",
            Bag::DOCUMENT_AUTO_TIME_KEY,
            FORM_AUTO_TIME_UUID,
            "Last",
            "1",
        ),
        (
            "UsePostingMode",
            Bag::DOCUMENT_POSTING_MODE_KEY,
            FORM_USE_POSTING_MODE_UUID,
            "Ask",
            "2",
        ),
        (
            "AutoShowState",
            Bag::REPORT_AUTO_SHOW_STATE_KEY,
            FORM_CONVERSATIONS_REPRESENTATION_UUID,
            "Show",
            "2",
        ),
        (
            "ViewModeApplicationOnSetReportResult",
            Bag::REPORT_RESULT_APPLICATION_MODE_KEY,
            FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID,
            "Apply",
            "1",
        ),
    ] {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><{name}>{value}</{name}></Form>"#
        );
        let input = xml.as_bytes();
        assert!(parse_writable_form(input).is_ok(), "{name}");
        let error = adopted_form::parse_template_form_for(input, FormReadMode::Stored).unwrap_err();
        assert!(error.to_string().contains(name), "{error:#}");
        let entry = format!(r##"{{"#",{uuid},{code}}}"##);
        assert!(
            LayoutTarget::Template.admits_root_value(key, &entry),
            "{name}"
        );
        assert!(
            !LayoutTarget::Stored.admits_root_value(key, &entry),
            "{name}"
        );
    }
}

#[test]
fn new_scalar_validation_does_not_narrow_stored_input() {
    for (tag, name) in [
        ("ColumnGroup", "HeaderDataPath"),
        ("InputField", "MultipleValueDataPath"),
        ("PeriodField", "FooterDataPath"),
    ] {
        assert_eq!(FormReadMode::Stored.scalar_is_valid(tag, name, ""), None);
        assert_eq!(
            FormReadMode::Create.scalar_is_valid(tag, name, ""),
            Some(false)
        );
    }
}
