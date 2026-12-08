//! ReportFormExtInfo follows the ownership of the effective main attribute.

use super::adopted_form_commands::{form, snapshot};
use super::adopted_form_data_paths::{attributes, field, has_native_type_prefixes};
use super::{attr, elements, scalar};
use crate::{LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const REPORT_REFERENCES: [&str; 2] = ["ReportResult", "DetailsData"];
const OPTIONAL_PROPERTIES: [&str; 2] = ["VariantAppearance", "CustomSettingsFolder"];
const DEFAULT_PROPERTIES: [(&str, &str); 4] = [
    ("ReportFormType", "Main"),
    ("AutoShowState", "Auto"),
    ("ReportResultViewMode", "Auto"),
    ("ViewModeApplicationOnSetReportResult", "Auto"),
];

type Declaration<'a> = (&'a str, i64, &'a XmlElement);

fn main_attribute<'a>(declarations: &[Declaration<'a>]) -> Option<Option<Declaration<'a>>> {
    let mut main = None;
    for &(name, id, attribute) in declarations {
        if field(attribute, "MainAttribute")?.is_some() {
            match scalar(attribute, "MainAttribute")? {
                "false" | "0" => {}
                "true" | "1" if id > 0 && main.is_none() => main = Some((name, id, attribute)),
                _ => return None,
            }
        }
    }
    Some(main)
}

fn report_type(attribute: &XmlElement) -> bool {
    let Some(Some(types)) = field(attribute, "Type") else {
        return false;
    };
    if !types.attributes().is_empty() || elements(types).count() != 1 {
        return false;
    }
    scalar(types, "v8:Type").is_some_and(|ty| {
        ty == "cfg:ReportObject"
            || ty.strip_prefix("cfg:ReportObject.").is_some_and(|name| {
                let mut characters = name.chars();
                characters
                    .next()
                    .is_some_and(|value| value == '_' || value.is_alphabetic())
                    && characters.all(|value| value == '_' || value.is_alphanumeric())
            })
    })
}

fn report_properties(root: &XmlElement) -> Option<()> {
    if !matches!(
        scalar(root, "ReportFormType"),
        Some("Main" | "Settings" | "Variant")
    ) {
        return None;
    }
    for name in REPORT_REFERENCES.into_iter().chain(OPTIONAL_PROPERTIES) {
        if let Some(reference) = field(root, name)? {
            let [XmlNode::Text(_)] = reference.children() else {
                return None;
            };
            if !reference.attributes().is_empty()
                && !(reference.attributes().len() == 1
                    && attr(reference, "xsi:type") == Some("xs:decimal"))
            {
                return None;
            }
        }
    }
    for (name, _) in DEFAULT_PROPERTIES {
        if field(root, name)?.is_some() && scalar(root, name).is_none() {
            return None;
        }
    }
    Some(())
}

fn project_scope(children: &mut Vec<XmlNode>, inherited_main: bool) -> bool {
    let before = children.len();
    children.retain(|child| {
        let XmlNode::Element(property) = child else {
            return true;
        };
        let name = property.name().raw();
        !REPORT_REFERENCES.contains(&name)
            && (!inherited_main || !OPTIONAL_PROPERTIES.contains(&name))
    });
    let mut changed = children.len() != before;
    if inherited_main {
        for child in children {
            let XmlNode::Element(property) = child else {
                continue;
            };
            let Some(&(_, value)) = DEFAULT_PROPERTIES
                .iter()
                .find(|&&(name, _)| name == property.name().raw())
            else {
                continue;
            };
            if matches!(property.children(), [XmlNode::Text(text)] if text.value() != value) {
                *property = property.with_children(vec![XmlNode::text(value)]);
                changed = true;
            }
        }
    }
    changed
}

/// The caller resolves the adopted form's main-configuration UUID before
/// supplying the live form. EDT uses the active extension's effective
/// attribute for both layers. Without an extension-owned main report
/// attribute the whole ReportFormExtInfo is suppressed, and the native
/// reader renders its bare report defaults. When the attribute is local,
/// only the two links ignored by the extension writer are omitted.
pub fn project_adopted_report_form(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let active = expected.root();
    let main = inherited.root();
    if !form(active) || !form(main) || !has_native_type_prefixes(main) {
        return None;
    }
    let base = snapshot(active)??;
    report_properties(active)?;
    report_properties(base)?;
    report_properties(main)?;
    let main_declarations = attributes(main)?;
    let (main_name, main_id, primary) = main_attribute(&main_declarations)??;
    if !report_type(primary) {
        return None;
    }

    let declarations = attributes(active)?;
    let base_declarations = attributes(base)?;
    let inherited_main = match main_attribute(&declarations)? {
        Some((_, _, local)) => {
            if !has_native_type_prefixes(active) || !report_type(local) {
                return None;
            }
            false
        }
        None => {
            if main_attribute(&base_declarations)?.is_some()
                || declarations
                    .iter()
                    .chain(&base_declarations)
                    .any(|&(name, id, _)| name == main_name || id == main_id)
            {
                return None;
            }
            true
        }
    };

    let mut active_children = active.children().to_vec();
    let mut changed = project_scope(&mut active_children, inherited_main);
    for child in &mut active_children {
        if let XmlNode::Element(snapshot) = child
            && snapshot.name().raw() == "BaseForm"
        {
            let mut children = snapshot.children().to_vec();
            if project_scope(&mut children, inherited_main) {
                *snapshot = snapshot.with_children(children);
                changed = true;
            }
        }
    }
    if !changed {
        return None;
    }
    let result = expected.with_root(active.with_children(active_children));
    XmlWriter::to_vec(&result, LexicalPolicy::Preserve).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"<ReportResult xsi:type="xs:decimal">3</ReportResult><DetailsData>4</DetailsData><ReportFormType>Settings</ReportFormType><VariantAppearance>2</VariantAppearance><AutoShowState>DontShow</AutoShowState><CustomSettingsFolder>FilterGroup</CustomSettingsFolder><ReportResultViewMode>Compact</ReportResultViewMode><ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>"#;
    const DEFAULT_REPORT: &str = "<ReportFormType>Main</ReportFormType><AutoShowState>Auto</AutoShowState><ReportResultViewMode>Auto</ReportResultViewMode><ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>";
    const UNRELATED: &str =
        "<AutoTitle>false</AutoTitle><Events><Event name='OnOpen'>OnOpen</Event></Events>";

    fn source(active: &str, base: Option<&str>) -> String {
        let snapshot = base.map_or_else(String::new, |base| format!("<BaseForm>{base}</BaseForm>"));
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.20">{active}{snapshot}</Form>"#
        )
    }

    fn declaration(name: &str, id: i64, kind: &str) -> String {
        format!(
            r#"<Attributes><Attribute id="{id}" name="{name}"><Type><v8:Type>{kind}</v8:Type></Type><MainAttribute>true</MainAttribute></Attribute></Attributes>"#
        )
    }

    fn live_report() -> String {
        source(
            &format!("{REPORT}{}", declaration("Report", 39, "cfg:ReportObject")),
            None,
        )
    }

    #[test]
    fn inherited_report_scope_gets_only_the_bare_report_defaults() {
        let active = format!("{UNRELATED}{REPORT}");
        let expected = source(&active, Some(&active));
        let result =
            project_adopted_report_form(expected.as_bytes(), live_report().as_bytes()).unwrap();
        let active = format!("{UNRELATED}{DEFAULT_REPORT}");
        let expected = source(&active, Some(&active));
        assert!(crate::equal_ignoring_source_formatting(
            expected.as_bytes(),
            &result
        ));
    }

    #[test]
    fn owned_main_report_keeps_its_declaration_and_report_configuration() {
        let local = declaration("Report", 42, "cfg:ReportObject.SalesReport");
        let active = format!("{UNRELATED}{REPORT}{local}");
        let expected = source(&active, Some(REPORT));
        let result =
            project_adopted_report_form(expected.as_bytes(), live_report().as_bytes()).unwrap();
        let retained = REPORT
            .replace(
                r#"<ReportResult xsi:type="xs:decimal">3</ReportResult>"#,
                "",
            )
            .replace("<DetailsData>4</DetailsData>", "");
        let active = format!("{UNRELATED}{retained}{local}");
        let expected = source(&active, Some(&retained));
        assert!(crate::equal_ignoring_source_formatting(
            expected.as_bytes(),
            &result
        ));
    }

    #[test]
    fn unknown_report_ownership_and_non_adopted_and_foreign_forms_do_not_change() {
        let main = live_report();
        let unrelated_main = main.replace("cfg:ReportObject", "cfg:CatalogObject.Inventory");
        let conflicting_declaration = declaration("Other", 39, "xs:string")
            .replace("<MainAttribute>true</MainAttribute>", "");
        let owned = source(REPORT, None);
        let adopted = source(REPORT, Some(REPORT));
        let conflicting = source(&format!("{REPORT}{conflicting_declaration}"), Some(REPORT));
        let foreign = source(REPORT, Some(REPORT)).replace(
            "<VariantAppearance>",
            "<VariantAppearance xmlns='urn:unrelated'>",
        );
        for (active, inherited) in [
            (&owned, &main),
            (&adopted, &unrelated_main),
            (&conflicting, &main),
            (&foreign, &main),
        ] {
            assert!(project_adopted_report_form(active.as_bytes(), inherited.as_bytes()).is_none());
        }
    }
}
