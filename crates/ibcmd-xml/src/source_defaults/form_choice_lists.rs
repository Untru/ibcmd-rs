//! Native spellings of values in a managed form's choice lists.

use super::{attr, elements, namespace};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

fn has_namespace(element: &XmlElement, prefix: &str, uri: &str) -> bool {
    element.attributes().iter().any(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
            && attribute.value() == uri
    })
}

fn no_namespace_override(element: &XmlElement) -> bool {
    element.attributes().iter().all(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() != "xml:space")
    })
}

fn singleton<'a>(parent: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    let mut matches = elements(parent).filter(|element| element.name().local() == name);
    let element = matches.next()?;
    matches.next().is_none().then_some(element)
}

fn replace(parent: &XmlElement, old: &XmlElement, new: &XmlElement) -> XmlElement {
    parent.with_children(
        parent
            .children()
            .iter()
            .map(|node| match node {
                XmlNode::Element(element) if std::ptr::eq(element, old) => {
                    XmlNode::Element(new.clone())
                }
                _ => node.clone(),
            })
            .collect(),
    )
}

fn contains_only_elements_or_whitespace(element: &XmlElement) -> bool {
    element.children().iter().all(|node| match node {
        XmlNode::Text(text) => text.value().trim().is_empty(),
        XmlNode::Element(_) => true,
        _ => false,
    })
}

fn paired_value(item: &XmlElement) -> Option<(&XmlElement, &XmlElement)> {
    let wrapper = singleton(item, "Value")?;
    let value = singleton(wrapper, "Value")?;
    if wrapper.name().raw() != "xr:Value"
        || value.name().raw() != "Value"
        || wrapper.attributes().len() != 1
        || attr(wrapper, "xsi:type") != Some("FormChoiceListDesTimeValue")
        || !contains_only_elements_or_whitespace(wrapper)
    {
        return None;
    }
    Some((wrapper, value))
}

fn project_list(
    source: &XmlElement,
    actual: &XmlElement,
    resolve_enum: &impl Fn(&str) -> Option<String>,
) -> Option<XmlElement> {
    if !source.attributes().is_empty() || !actual.attributes().is_empty() {
        return None;
    }
    let source_items = elements(source).collect::<Vec<_>>();
    let actual_items = elements(actual).collect::<Vec<_>>();
    if source_items.len() != actual_items.len() {
        return None;
    }
    let mut changed = false;
    let mut observations = actual_items.into_iter();
    let children = source
        .children()
        .iter()
        .map(|child| {
            let XmlNode::Element(a) = child else {
                return child.clone();
            };
            let b = observations.next().expect("matched item count");
            let (Some((wrapper, value)), Some((_, observed))) = (paired_value(a), paired_value(b))
            else {
                return child.clone();
            };
            if a.name().raw() != "xr:Item"
                || b.name() != a.name()
                || !a.attributes().is_empty()
                || !b.attributes().is_empty()
                || value.attributes().len() != 1
                || observed.attributes().len() != 1
                || attr(value, "xsi:type") != Some("xr:DesignTimeRef")
            {
                return child.clone();
            }
            let exact = match (value.children(), observed.children()) {
                ([], []) => attr(observed, "xsi:nil") == Some("true"),
                ([XmlNode::Text(named)], [XmlNode::Text(uuid_pair)]) => {
                    attr(observed, "xsi:type") == Some("xr:DesignTimeRef")
                        && named.value().starts_with("Enum.")
                        && resolve_enum(named.value()).as_deref() == Some(uuid_pair.value())
                }
                _ => false,
            };
            if exact {
                changed = true;
                XmlNode::Element(replace(a, wrapper, &replace(wrapper, value, observed)))
            } else {
                child.clone()
            }
        })
        .collect();
    changed.then(|| source.with_children(children))
}

fn project_control_tree(
    source: &XmlElement,
    actual: &XmlElement,
    resolve_enum: &impl Fn(&str) -> Option<String>,
    parent: &str,
) -> Option<XmlElement> {
    let mut changed = false;
    let children = source
        .children()
        .iter()
        .map(|child| {
            let XmlNode::Element(node) = child else {
                return child.clone();
            };
            let tag = node.name().raw();
            if node.name().prefix().is_some() || !no_namespace_override(node) {
                return child.clone();
            }
            let find = |element: &XmlElement| {
                let mut candidates = elements(element).filter(|candidate| {
                    candidate.name().local() == tag
                        && attr(candidate, "id") == attr(node, "id")
                        && attr(candidate, "name") == attr(node, "name")
                });
                let one = candidates.next()?;
                candidates.next().is_none().then_some(one.clone())
            };
            if find(source).is_none() {
                return child.clone();
            }
            let Some(other) = find(actual)
                .filter(|other| other.name() == node.name() && no_namespace_override(other))
            else {
                return child.clone();
            };
            let projected =
                if tag == "ChoiceList" && matches!(parent, "InputField" | "RadioButtonField") {
                    project_list(node, &other, resolve_enum)
                } else if (parent == "Form" && tag == "BaseForm")
                    || tag == "ChildItems"
                    || (parent == "ChildItems"
                        && attr(node, "id").is_some()
                        && attr(node, "name").is_some())
                {
                    project_control_tree(node, &other, resolve_enum, tag)
                } else {
                    None
                };
            if let Some(projected) = projected {
                changed = true;
                XmlNode::Element(projected)
            } else {
                child.clone()
            }
        })
        .collect();
    changed.then(|| source.with_children(children))
}

/// Project an empty design-time reference or an independently resolved enum value.
/// The physical type and value UUIDs both have to match the source reference.
pub fn project_choice_list_readback(
    expected: &[u8],
    actual: &[u8],
    resolve_enum: impl Fn(&str) -> Option<String>,
) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let actual = XmlReader::from_slice(actual).ok()?;
    if [expected.root(), actual.root()].into_iter().any(|root| {
        root.name().raw() != "Form"
            || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
            || attr(root, "version") != Some("2.20")
            || attr(root, "xml:space").is_some()
            || !has_namespace(root, "v8", "http://v8.1c.ru/8.1/data/core")
            || !has_namespace(root, "xr", "http://v8.1c.ru/8.3/xcf/readable")
            || !has_namespace(root, "xsi", "http://www.w3.org/2001/XMLSchema-instance")
    }) {
        return None;
    }
    let result = project_control_tree(expected.root(), actual.root(), &resolve_enum, "Form")?;
    XmlWriter::to_vec(&expected.with_root(result), LexicalPolicy::Preserve).ok()
}

#[cfg(test)]
mod tests {
    use super::project_choice_list_readback as project;

    #[test]
    fn lists_accept_only_empty_references_and_the_exact_uuid_pair() {
        let wrap = |value: &str| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' xmlns:xr='http://v8.1c.ru/8.3/xcf/readable' xmlns:xsi='http://www.w3.org/2001/XMLSchema-instance' version='2.20'><ChildItems><InputField id='1' name='Strategy'><ChoiceList><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type='FormChoiceListDesTimeValue'><Presentation/>{value}</xr:Value></xr:Item></ChoiceList></InputField></ChildItems></Form>"
            )
        };
        const PAIR: &str =
            "c9310395-2c4b-46cb-a1c9-6d79bc798776.99d0ad0a-a8ec-44c1-94d7-92418c1ebf53";
        let resolve = |name: &str| (name == "Enum.Sample.EnumValue.First").then(|| PAIR.to_owned());
        let empty = wrap("<Value xsi:type='xr:DesignTimeRef'/>");
        let nil = wrap("<Value xsi:nil='true'/>");
        let named = wrap("<Value xsi:type='xr:DesignTimeRef'>Enum.Sample.EnumValue.First</Value>");
        let physical = wrap(&format!(
            "<Value xsi:type='xr:DesignTimeRef'>{PAIR}</Value>"
        ));
        let eq = |source: &str, readback: &str| {
            project(source.as_bytes(), readback.as_bytes(), resolve).is_some_and(|projected| {
                crate::equal_ignoring_source_formatting(&projected, readback.as_bytes())
            })
        };
        assert!(eq(&empty, &nil));
        assert!(eq(&named, &physical));
        assert!(!eq(&named, &nil));
        assert!(!eq(
            &named,
            &physical.replace("6d79bc798776", "6d79bc798777")
        ));
        assert!(!eq(
            &named,
            &physical.replace("92418c1ebf53", "92418c1ebf54")
        ));
        assert!(!eq(&empty, &nil.replace("id='1'", "id='2'")));
        assert!(!eq(&empty, &nil.replace("name='Strategy'", "name='Other'")));
        assert!(!eq(
            &empty,
            &nil.replace("xsi:nil='true'", "xsi:nil='false'")
        ));
    }
}
