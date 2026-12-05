//! Bind the names in a copied main-form type pattern to that main source's
//! generated UUIDs. A same-named type declared by the extension cannot take
//! the place of the source form's type.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_schema::metadata_storage_facts::canonical_type_name_in_namespace;
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode};
use uuid::Uuid;

const FORM: &str = "http://v8.1c.ru/8.3/xcf/logform";
const CORE: &str = "http://v8.1c.ru/8.1/data/core";

#[derive(Debug)]
struct MissingMainFormType(String);

impl std::fmt::Display for MissingMainFormType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the main configuration supplies no UUID for inherited form type {}",
            self.0
        )
    }
}

impl std::error::Error for MissingMainFormType {}

type NamespaceScope<'a> = BTreeMap<Option<&'a str>, &'a str>;

fn scope<'a>(node: &'a XmlElement, inherited: &NamespaceScope<'a>) -> NamespaceScope<'a> {
    let mut result = inherited.clone();
    for attribute in node.attributes() {
        if let AttributeKind::Namespace(prefix) = attribute.kind() {
            result.insert(prefix.as_deref(), attribute.value());
        }
    }
    result
}

fn type_ids(by_id: &BTreeMap<String, String>) -> Result<BTreeMap<&str, Uuid>> {
    let mut result = BTreeMap::new();
    for (uuid, name) in by_id {
        if !name.starts_with("cfg:") {
            continue;
        }
        let id =
            Uuid::parse_str(uuid).with_context(|| format!("invalid main type UUID for {name}"))?;
        ensure!(!id.is_nil(), "nil main type UUID for {name}");
        ensure!(
            result.insert(name.as_str(), id).is_none(),
            "ambiguous main type name {name}"
        );
    }
    Ok(result)
}

pub(super) fn bind_main_form_types(
    root: &XmlElement,
    main_types: &BTreeMap<String, String>,
) -> Result<XmlElement> {
    bind(root, &NamespaceScope::new(), &type_ids(main_types)?)
}

fn bind<'a>(
    node: &'a XmlElement,
    inherited: &NamespaceScope<'a>,
    exact_types: &BTreeMap<&str, Uuid>,
) -> Result<XmlElement> {
    let ns = scope(node, inherited);
    let mut children = node
        .children()
        .iter()
        .map(|child| match child {
            XmlNode::Element(element) => bind(element, &ns, exact_types).map(XmlNode::Element),
            _ => Ok(child.clone()),
        })
        .collect::<Result<Vec<_>>>()?;

    if node.name().local() == "Type" && ns.get(&node.name().prefix()) == Some(&FORM) {
        let mut slots = Vec::new();
        let mut alternatives = Vec::new();
        for (index, child) in node.children().iter().enumerate() {
            let XmlNode::Element(alternative) = child else {
                continue;
            };
            if let Some(name) = main_type_name(alternative, &ns) {
                let id = exact_types
                    .get(name.as_str())
                    .copied()
                    .ok_or(MissingMainFormType(name))?;
                slots.push(index);
                alternatives.push((id, type_id_element(alternative, id)?));
            }
        }
        // The native pattern stores these generated alternatives in UUID
        // order. Only their own slots move; other members and qualifiers
        // must still match under the strict export check.
        alternatives.sort_by_key(|(id, _)| *id);
        for (index, (_, element)) in slots.into_iter().zip(alternatives) {
            children[index] = XmlNode::Element(element);
        }
    }
    Ok(node.with_children(children))
}

fn main_type_name<'a>(
    alternative: &'a XmlElement,
    inherited: &NamespaceScope<'a>,
) -> Option<String> {
    let ns = scope(alternative, inherited);
    if ns.get(&alternative.name().prefix()) != Some(&CORE)
        || alternative
            .attributes()
            .iter()
            .any(|attribute| matches!(attribute.kind(), AttributeKind::Ordinary(_)))
    {
        return None;
    }
    let [XmlNode::Text(text)] = alternative.children() else {
        return None;
    };
    let (prefix, _) = text.value().trim().split_once(':')?;
    let canonical = canonical_type_name_in_namespace(text.value(), ns.get(&Some(prefix))?)?;
    let family = canonical.strip_prefix("cfg:")?.split_once('.')?.0;
    // Native measured closure for inherited managed-form Type patterns. In
    // particular a generated Characteristic TypeSet is one pattern UUID,
    // while a symbolic built-in set such as ExchangePlanRef stays symbolic.
    if !matches!(
        (alternative.name().local(), family),
        (
            "Type",
            "CatalogRef" | "ChartOfCharacteristicTypesRef" | "EnumRef"
        ) | ("TypeSet", "Characteristic")
    ) {
        return None;
    }
    Some(canonical)
}

fn type_id_element(original: &XmlElement, id: Uuid) -> Result<XmlElement> {
    let tag = original
        .name()
        .prefix()
        .map_or_else(|| "TypeId".to_string(), |prefix| format!("{prefix}:TypeId"));
    Ok(XmlElement::with_parts(
        QName::new(tag).map_err(anyhow::Error::msg)?,
        original.attributes().to_vec(),
        vec![XmlNode::text(id.to_string())],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_xml::{LexicalPolicy, XmlReader, XmlWriter};

    #[test]
    fn binds_and_orders_exact_main_type_ids_within_managed_form_patterns() {
        let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:main="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:other="urn:unbound"><Type><v8:Type>main:CatalogRef.Probe</v8:Type><v8:TypeSet>main:Characteristic.Probe</v8:TypeSet><v8:Type>other:CatalogRef.Probe</v8:Type><v8:TypeSet>main:ExchangePlanRef</v8:TypeSet></Type><Type xmlns="urn:unbound"><v8:Type>main:CatalogRef.Probe</v8:Type></Type></Form>"#;
        let ids = BTreeMap::from([
            (
                "b0000000-0000-4000-8000-000000000020".to_string(),
                "cfg:CatalogRef.Probe".to_string(),
            ),
            (
                "b0000000-0000-4000-8000-000000000010".to_string(),
                "cfg:Characteristic.Probe".to_string(),
            ),
        ]);
        let input = XmlReader::from_slice(xml).unwrap();
        let output = bind_main_form_types(input.root(), &ids).unwrap();
        let projected =
            XmlWriter::to_vec(&input.with_root(output), LexicalPolicy::Preserve).unwrap();
        let projected = std::str::from_utf8(&projected).unwrap();
        assert!(projected.contains(concat!(
            "<Type><v8:TypeId>b0000000-0000-4000-8000-000000000010</v8:TypeId>",
            "<v8:TypeId>b0000000-0000-4000-8000-000000000020</v8:TypeId>",
            "<v8:Type>other:CatalogRef.Probe</v8:Type>",
            "<v8:TypeSet>main:ExchangePlanRef</v8:TypeSet></Type>",
            "<Type xmlns=\"urn:unbound\"><v8:Type>main:CatalogRef.Probe</v8:Type></Type>"
        )));

        let mut ambiguous = ids;
        ambiguous.insert(
            "b0000000-0000-4000-8000-000000000021".to_string(),
            "cfg:CatalogRef.Probe".to_string(),
        );
        let error = bind_main_form_types(input.root(), &ambiguous).unwrap_err();
        assert!(error.to_string().contains("ambiguous main type name"));
    }

    #[test]
    fn missing_recognized_main_type_cannot_remain_symbolic() {
        for (tag, reference) in [
            ("Type", "CatalogRef.Missing"),
            ("Type", "ChartOfCharacteristicTypesRef.Missing"),
            ("Type", "EnumRef.Missing"),
            ("TypeSet", "Characteristic.Missing"),
        ] {
            let xml = format!(
                r#"<Form xmlns="{FORM}" xmlns:v8="{CORE}" xmlns:main="http://v8.1c.ru/8.1/data/enterprise/current-config"><Type><v8:{tag}>main:{reference}</v8:{tag}></Type></Form>"#
            );
            let document = XmlReader::from_slice(xml.as_bytes()).unwrap();
            let error = bind_main_form_types(document.root(), &BTreeMap::new()).unwrap_err();
            let missing = error.downcast_ref::<MissingMainFormType>().unwrap();
            assert_eq!(missing.0, format!("cfg:{reference}"));
        }
    }
}
