//! Source-input equivalence for measured Designer form defaults. Only the
//! expected input is completed; a writer's missing or incorrect value fails.
use crate::source_comparison::documents_equal;
use crate::{AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter};

fn elements(e: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    e.children().iter().filter_map(|n| {
        if let XmlNode::Element(e) = n {
            Some(e)
        } else {
            None
        }
    })
}
fn attr<'a>(e: &'a XmlElement, key: &str) -> Option<&'a str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(n) if n.raw() == key => Some(a.value()),
        _ => None,
    })
}
fn scalar<'a>(e: &'a XmlElement, name: &str) -> Option<&'a str> {
    let mut found = elements(e).filter(|n| n.name().raw() == name);
    let e = found.next()?;
    if found.next().is_some() || !e.attributes().is_empty() {
        return None;
    }
    match e.children() {
        [XmlNode::Text(t)] => Some(t.value()),
        _ => None,
    }
}
fn counterpart<'a>(e: &XmlElement, actual: Option<&'a XmlElement>) -> Option<&'a XmlElement> {
    elements(actual?).find(|candidate| {
        candidate.name() == e.name()
            && attr(candidate, "id") == attr(e, "id")
            && attr(candidate, "name") == attr(e, "name")
    })
}
fn complete(children: &mut Vec<XmlNode>, actual: Option<&XmlElement>, name: &str, value: &str) {
    if children
        .iter()
        .any(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==name))
    {
        return;
    }
    // Only the position comes from the canonical rendering; its scalar value
    // is never trusted as an input default.
    let following = actual.and_then(|a| {
        let mut fields = elements(a).skip_while(|e| e.name().raw() != name);
        fields.next()?;
        fields.next().map(|e| e.name().raw())
    });
    let at = following
        .and_then(|next| {
            children
                .iter()
                .position(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==next))
        })
        .unwrap_or(children.len());
    children.insert(
        at,
        XmlNode::Element(XmlElement::with_parts(
            QName::new(name).expect("static source property name"),
            vec![],
            vec![XmlNode::text(value)],
        )),
    );
}
fn normalized(
    expected: &XmlElement,
    actual: Option<&XmlElement>,
    edition: &str,
    body: bool,
    descriptor_form: bool,
    parent: &str,
    depth: usize,
) -> XmlElement {
    let mut children = expected
        .children()
        .iter()
        .map(|n| match n {
            XmlNode::Element(e) => XmlNode::Element(normalized(
                e,
                counterpart(e, actual),
                edition,
                body,
                descriptor_form,
                expected.name().raw(),
                depth + 1,
            )),
            _ => n.clone(),
        })
        .collect::<Vec<_>>();
    if body && parent == "ChildItems" && expected.name().raw() == "Button" {
        complete(
            &mut children,
            actual,
            "Type",
            ibcmd_schema::form_source_defaults::DESIGNER_BUTTON_TYPE,
        );
    }
    if body
        && depth == 0
        && let Some(value) = scalar(expected, "CommandBarLocation")
            .and_then(|l| ibcmd_schema::form_source_defaults::derived_show_command_bar(edition, l))
    {
        complete(&mut children, actual, "ShowCommandBar", value);
    }
    if descriptor_form
        && depth == 2
        && parent == "Form"
        && expected.name().raw() == "Properties"
        && ibcmd_schema::external_named::ExternalNamedKind::Form
            .property_available("UseInInterfaceCompatibilityMode", edition)
    {
        complete(
            &mut children,
            actual,
            "UseInInterfaceCompatibilityMode",
            ibcmd_schema::external_named::FORM_INTERFACE_COMPATIBILITY_DEFAULT,
        );
    }
    expected.with_children(children)
}
fn namespace(e: &XmlElement) -> Option<&str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Namespace(None) => Some(a.value()),
        _ => None,
    })
}

/// The XML spellings accepted by the measured sparse-empty managed-form
/// writer. No other properties, attributes or child nodes are inferred.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SparseFormEdition {
    V2_20,
    V2_21,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SparseEmptyForm {
    pub edition: SparseFormEdition,
    /// Native export writes an unnamed default bar followed by `<Attributes/>`.
    pub canonical_export: bool,
}

/// A fully shape-checked native sparse form. The entire document must be
/// free of any form data; unused namespace declarations do not describe a
/// property. Explicit root properties, children, or unknown attributes stay
/// in the normal writer and strict verification paths.
pub fn sparse_empty_form(source: &[u8]) -> Option<SparseEmptyForm> {
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || root
            .attributes()
            .iter()
            .any(|a| matches!(a.kind(), AttributeKind::Ordinary(n) if n.raw() != "version"))
    {
        return None;
    }
    let edition = match attr(root, "version")? {
        "2.20" => SparseFormEdition::V2_20,
        "2.21" => SparseFormEdition::V2_21,
        _ => return None,
    };
    let whitespace =
        |node: &XmlNode| matches!(node, XmlNode::Text(t) if t.value().trim().is_empty());
    let mut attributes = false;
    let mut command_bar = false;
    for node in root.children() {
        if whitespace(node) {
            continue;
        }
        let XmlNode::Element(e) = node else {
            return None;
        };
        if !attributes
            && !command_bar
            && e.name().raw() == "AutoCommandBar"
            && e.attributes().len() == 2
            && attr(e, "name") == Some("")
            && attr(e, "id") == Some("-1")
            && e.children().iter().all(whitespace)
        {
            command_bar = true;
        } else if !attributes
            && e.name().raw() == "Attributes"
            && e.attributes().is_empty()
            && e.children().iter().all(whitespace)
        {
            attributes = true;
        } else {
            return None;
        }
    }
    if command_bar && !attributes {
        return None;
    }
    Some(SparseEmptyForm {
        edition,
        canonical_export: command_bar && attributes,
    })
}

/// Require the native canonical sparse export, not arbitrary omitted fields.
pub fn sparse_empty_form_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    let (Some(expected), Some(actual)) = (sparse_empty_form(expected), sparse_empty_form(actual))
    else {
        return false;
    };
    actual.canonical_export && expected.edition == actual.edition
}

/// Complete the two independently measured compact root descriptors. An
/// explicit property, even an invalid or empty value, is never rewritten.
/// This only accepts the observed complete compact inventories; it does not
/// infer defaults for partially specified, adopted or differently namespaced
/// descriptors. The lossless writer preserves all original source lexemes.
pub fn normalize_compact_metadata(source: &[u8]) -> Option<Vec<u8>> {
    use ibcmd_schema::metadata_source_defaults as defaults;
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    if root.name().raw() != "MetaDataObject"
        || namespace(root) != Some("http://v8.1c.ru/8.3/MDClasses")
        || !matches!(attr(root, "version"), Some("2.20" | "2.21"))
    {
        return None;
    }
    let mut roots = elements(root);
    let object = roots.next()?;
    if roots.next().is_some() || namespace(object).is_some() {
        return None;
    }
    let kind = object.name().raw();
    let (compact, omitted) = match kind {
        "CommonModule" => (
            defaults::COMMON_MODULE_COMPACT_PROPERTIES,
            defaults::COMMON_MODULE_DEFAULTS,
        ),
        "Document" => (
            defaults::DOCUMENT_COMPACT_PROPERTIES,
            defaults::DOCUMENT_DEFAULTS,
        ),
        _ => return None,
    };
    // The observed shapes are main-configuration roots, not extension
    // adoption descriptors. A compact Document has empty ChildObjects.
    let object_fields = elements(object).map(|e| e.name().raw()).collect::<Vec<_>>();
    if elements(object).any(|e| namespace(e).is_some()) {
        return None;
    }
    if (kind == "CommonModule" && object_fields != ["Properties"])
        || (kind == "Document" && object_fields != ["InternalInfo", "Properties", "ChildObjects"])
    {
        return None;
    }
    if kind == "Document" {
        let children = elements(object).find(|e| e.name().raw() == "ChildObjects")?;
        if !children.attributes().is_empty() || elements(children).next().is_some() {
            return None;
        }
    }
    let properties = elements(object).find(|e| e.name().raw() == "Properties")?;
    if !properties.attributes().is_empty() || elements(properties).any(|e| namespace(e).is_some()) {
        return None;
    }
    let names = elements(properties)
        .map(|e| e.name().raw())
        .collect::<Vec<_>>();
    if names.len() != compact.len() || !compact.iter().all(|name| names.contains(name)) {
        return None;
    }
    if kind == "CommonModule" && scalar(properties, "Server") != Some("true") {
        return None;
    }
    let name = scalar(properties, "Name").filter(|s| !s.is_empty())?;
    let mut completed = properties.children().to_vec();
    for &(property, value) in omitted {
        let children = if value.is_empty() {
            vec![]
        } else {
            vec![XmlNode::text(value)]
        };
        completed.push(XmlNode::Element(XmlElement::with_parts(
            QName::new(property).expect("schema property name"),
            vec![],
            children,
        )));
    }
    if kind == "Document" {
        // The native default input field refers to this very document; its
        // name is never taken from the candidate's rendered result.
        if !root.attributes().iter().any(|a| {
            matches!(a.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xr")
                && a.value() == "http://v8.1c.ru/8.3/xcf/readable"
        }) {
            return None;
        }
        let field = XmlElement::with_parts(
            QName::new("xr:Field").expect("schema field name"),
            vec![],
            vec![XmlNode::text(format!(
                "Document.{name}.{}",
                defaults::DOCUMENT_DEFAULT_INPUT_FIELD
            ))],
        );
        completed.push(XmlNode::Element(XmlElement::with_parts(
            QName::new("InputByString").expect("schema property name"),
            vec![],
            vec![XmlNode::Element(field)],
        )));
    }
    let replace = |parent: &XmlElement, child: &XmlElement, expanded: XmlElement| {
        parent.with_children(
            parent
                .children()
                .iter()
                .map(|node| match node {
                    XmlNode::Element(e) if std::ptr::eq(e, child) => {
                        XmlNode::Element(expanded.clone())
                    }
                    _ => node.clone(),
                })
                .collect(),
        )
    };
    let expanded = replace(object, properties, properties.with_children(completed));
    let expanded = replace(root, object, expanded);
    XmlWriter::to_vec_with_policy(
        &document.with_root(expanded),
        LexicalPolicy::Preserve,
        ibcmd_core::source_policy::SourceOperationPolicy::Source,
    )
    .ok()
}
fn compare(expected: &[u8], actual: &[u8], body: bool) -> bool {
    let (Ok(expected), Ok(actual)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = expected.root();
    let edition = attr(root, "version").unwrap_or("");
    let valid = if body {
        root.name().raw() == "Form" && namespace(root) == Some("http://v8.1c.ru/8.3/xcf/logform")
    } else {
        root.name().raw() == "MetaDataObject"
            && namespace(root) == Some("http://v8.1c.ru/8.3/MDClasses")
    };
    if !valid || !matches!(edition, "2.20" | "2.21") {
        return false;
    }
    let descriptor_form = !body
        && elements(root).count() == 1
        && elements(root)
            .next()
            .is_some_and(|e| e.name().raw() == "Form");
    let completed = normalized(
        root,
        Some(actual.root()),
        edition,
        body,
        descriptor_form,
        "",
        0,
    );
    documents_equal(&expected.with_root(completed), &actual)
}
/// Full form-body input equivalence after completing only measured omitted
/// Designer values. Explicit non-defaults and every unknown property remain.
pub fn form_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, true)
}
/// Metadata descriptor equivalence; the 2.21 Form compatibility mode is the
/// only completed property. Opaque XML resources never use this comparison.
pub fn metadata_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, false)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_form_comparison_requires_complete_empty_shape_and_canonical_export() {
        let compact = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"/>"#;
        let canonical = "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'><AutoCommandBar name='' id='-1'/><Attributes/></Form>";
        assert!(sparse_empty_form_input_equal(compact, canonical.as_bytes()));
        assert!(!sparse_empty_form_input_equal(compact, compact));
        for changed in [
            canonical.replace("2.20", "2.21"),
            canonical.replace("<AutoCommandBar name='' id='-1'/>", ""),
            canonical.replace("name=''", "name='FormCommandBar'"),
            canonical.replace("id='-1'", "id='1'"),
            canonical.replace(
                "<AutoCommandBar name='' id='-1'/>",
                "<AutoCommandBar name='' id='-1'><ChildItems/></AutoCommandBar>",
            ),
            canonical.replace(
                "<AutoCommandBar name='' id='-1'/>",
                "<AutoCommandBar name='' id='-1' xmlns='urn:foreign'/>",
            ),
            canonical.replace(
                "<Attributes/>",
                "<Attributes><Attribute name='Value' id='1'/></Attributes>",
            ),
            canonical.replace("<Attributes/>", "<Attributes/><Enabled>false</Enabled>"),
            canonical.replace("<Attributes/>", "<Attributes/><Attributes/>"),
            canonical.replace("<Attributes/>", "<Attributes xmlns='urn:foreign'/>"),
            canonical.replace("version='2.20'", "version='2.20' unknown='true'"),
        ] {
            assert!(
                !sparse_empty_form_input_equal(compact, changed.as_bytes()),
                "{changed}"
            );
        }
    }

    #[test]
    fn compact_metadata_adds_only_known_omissions_and_keeps_original_lexemes() {
        let compact = concat!(
            "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'>",
            "<CommonModule uuid='33333333-3333-3333-3333-333333333333'>",
            "<Properties><Name>M</Name><Synonym/><Comment>one\r\ntwo&#13;three</Comment>",
            "<Server>true</Server></Properties></CommonModule></MetaDataObject>"
        );
        let completed =
            String::from_utf8(normalize_compact_metadata(compact.as_bytes()).unwrap()).unwrap();
        assert!(completed.contains("<Comment>one\r\ntwo&#13;three</Comment>"));
        assert!(completed.contains("<ClientOrdinaryApplication>true</ClientOrdinaryApplication>"));
        assert!(completed.contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>"));
        for changed in [
            compact.replace("<Server>true</Server>", "<Server>maybe</Server>"),
            compact.replace(
                "<Server>true</Server>",
                "<Server>true</Server><ReturnValuesReuse/>",
            ),
            compact.replace(
                "<Server>true</Server>",
                "<Server>true</Server><Unknown>false</Unknown>",
            ),
            compact.replace("<Name>M</Name>", "<Name>M</Name><Name>D</Name>"),
            compact.replace("<Comment>", "<Comment xmlns='urn:foreign'>"),
        ] {
            assert!(normalize_compact_metadata(changed.as_bytes()).is_none());
        }
    }
    #[test]
    fn known_source_omissions_require_the_exact_rendered_values() {
        let wrap = |body: &str| {
            format!("<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.21'>{body}</Form>")
        };
        let source = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ChildItems><Button name='B' id='1'><CommandName>C</CommandName></Button></ChildItems>",
        );
        let rendered = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ShowCommandBar>false</ShowCommandBar><ChildItems><Button name='B' id='1'><Type>UsualButton</Type><CommandName>C</CommandName></Button></ChildItems>",
        );
        assert!(form_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace("UsualButton", "CommandBarButton")
                .as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered.replace(">false<", ">true<").as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            source.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace(
                    "<CommandName>C</CommandName>",
                    "<CommandName>C</CommandName><Unknown>1</Unknown>"
                )
                .as_bytes()
        ));
        let source = "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.21'><Form><Properties><Name>F</Name></Properties></Form></MetaDataObject>";
        let rendered = source.replace(
            "</Properties>",
            "<UseInInterfaceCompatibilityMode>Any</UseInInterfaceCompatibilityMode></Properties>",
        );
        assert!(metadata_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!metadata_source_input_equal(
            source.as_bytes(),
            rendered.replace(">Any<", ">Other<").as_bytes()
        ));
    }
}
