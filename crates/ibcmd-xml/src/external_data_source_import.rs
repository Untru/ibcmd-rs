//! Measured native import canonicalization of an external-source Table.
//!
//! Only the expected source is changed. The table's other properties, key
//! references, metadata identity, names and all sibling files stay strict.

use crate::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter,
};
use ibcmd_schema::{external_data_source as root, external_data_source_children as schema};
use std::collections::BTreeSet;

fn namespace_matches(element: &XmlElement, ancestors: &[&XmlElement], namespace: &str) -> bool {
    namespace_binding(element, ancestors, element.name().prefix()) == Some(namespace)
}

fn namespace_binding<'a>(
    element: &'a XmlElement,
    ancestors: &[&'a XmlElement],
    prefix: Option<&str>,
) -> Option<&'a str> {
    std::iter::once(element)
        .chain(ancestors.iter().rev().copied())
        .find_map(|scope| {
            scope
                .attributes()
                .iter()
                .find_map(|attr| match attr.kind() {
                    AttributeKind::Namespace(declared) if declared.as_deref() == prefix => {
                        Some(attr.value())
                    }
                    _ => None,
                })
        })
}

fn unique_child<'a>(
    parent: &'a XmlElement,
    ancestors: &[&XmlElement],
    local: &str,
    namespace: &str,
) -> Option<&'a XmlElement> {
    let mut candidates = parent.children().iter().filter_map(|node| match node {
        XmlNode::Element(child) if child.name().local() == local => Some(child),
        _ => None,
    });
    let child = candidates.next()?;
    let scope = ancestors
        .iter()
        .copied()
        .chain([parent])
        .collect::<Vec<_>>();
    (candidates.next().is_none() && namespace_matches(child, &scope, namespace)).then_some(child)
}

fn scalar(element: &XmlElement) -> Option<&str> {
    // Namespace bindings do not change the scalar's value. Ordinary
    // attributes (nil, type, etc.) are different representations.
    if element
        .attributes()
        .iter()
        .any(|a| matches!(a.kind(), AttributeKind::Ordinary(_)))
    {
        return None;
    }
    let [XmlNode::Text(text)] = element.children() else {
        return None;
    };
    Some(text.value())
}

fn replace_child(parent: &XmlElement, child: &XmlElement, replacement: XmlElement) -> XmlElement {
    parent.with_children(
        parent
            .children()
            .iter()
            .map(|node| match node {
                XmlNode::Element(the_child) if std::ptr::eq(the_child, child) => {
                    XmlNode::Element(replacement.clone())
                }
                _ => node.clone(),
            })
            .collect(),
    )
}

/// Native XML import on 8.3.27 and 8.5.1 keeps ObjectData only when the
/// declared external Table has exactly one key. For a measured zero/multiple
/// key list, rewrite only that scalar in the expected descriptor. The source
/// path, metadata namespace, object name, direct property and qualified key
/// references bind this rule to that particular table, not other metadata.
pub fn normalize_table_import(relative: &str, source: &[u8]) -> Option<Vec<u8>> {
    let segments = relative.split('/').collect::<Vec<_>>();
    let [collection, owner, tables, file] = segments.as_slice() else {
        return None;
    };
    if !collection.eq_ignore_ascii_case(root::COLLECTION)
        || !tables.eq_ignore_ascii_case(schema::TABLE_COLLECTION)
    {
        return None;
    }
    let (name, extension) = file.rsplit_once('.')?;
    if !extension.eq_ignore_ascii_case("xml") || name.is_empty() || owner.is_empty() {
        return None;
    }
    let document = XmlReader::from_slice(source).ok()?;
    let metadata = document.root();
    let namespace = schema::XML_METADATA_NAMESPACE;
    if metadata.name().local() != "MetaDataObject"
        || !namespace_matches(metadata, &[], namespace)
        || metadata
            .children()
            .iter()
            .filter(|node| matches!(node, XmlNode::Element(_)))
            .count()
            != 1
    {
        return None;
    }
    let version = metadata.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(qname) if qname.raw() == "version" => Some(a.value()),
        _ => None,
    })?;
    if !matches!(version, "2.20" | "2.21") {
        return None;
    }
    let table = unique_child(metadata, &[], schema::TABLE_KIND, namespace)?;
    let properties = unique_child(table, &[metadata], schema::XML_PROPERTIES, namespace)?;
    let ancestors = [metadata, table];
    if scalar(unique_child(properties, &ancestors, "Name", namespace)?)? != name {
        return None;
    }
    let data_type = unique_child(
        properties,
        &ancestors,
        schema::TABLE_DATA_TYPE_PROPERTY,
        namespace,
    )?;
    let value = scalar(data_type)?;
    if value != schema::TABLE_DATA_TYPE_OBJECT {
        return None;
    }
    let keys = unique_child(
        properties,
        &ancestors,
        schema::TABLE_KEY_FIELDS_PROPERTY,
        namespace,
    )?;
    if keys
        .attributes()
        .iter()
        .any(|a| matches!(a.kind(), AttributeKind::Ordinary(_)))
    {
        return None;
    }
    let scope = [metadata, table, properties, keys];
    let prefix = format!(
        "{}{owner}.{}.{name}.{}.",
        root::FULL_NAME_PREFIX,
        schema::TABLE_KIND,
        schema::FIELD_KIND
    );
    let mut references = BTreeSet::new();
    for node in keys.children() {
        match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => {}
            XmlNode::Element(field)
                if field.name().local() == schema::FIELD_KIND
                    && namespace_matches(field, &scope, schema::XML_READABLE_NAMESPACE) =>
            {
                let reference = scalar(field)?.strip_prefix(&prefix)?;
                if reference.is_empty() || reference.contains('.') || !references.insert(reference)
                {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let replacement = schema::normalize_table_data_type(value, references.len());
    if replacement == value {
        return None;
    }
    let changed = replace_child(
        properties,
        data_type,
        data_type.with_children(vec![XmlNode::text(replacement)]),
    );
    let changed = replace_child(table, properties, changed);
    let changed = replace_child(metadata, table, changed);
    XmlWriter::to_vec_with_policy(
        &document.with_root(changed),
        LexicalPolicy::Preserve,
        ibcmd_core::source_policy::SourceOperationPolicy::Source,
    )
    .ok()
}

fn expanded_value<'a>(
    value: &'a str,
    element: &'a XmlElement,
    ancestors: &[&'a XmlElement],
) -> Option<(&'a str, &'a str)> {
    let (prefix, local) = value.split_once(':')?;
    if local.is_empty() || local.contains(':') {
        return None;
    }
    Some((namespace_binding(element, ancestors, Some(prefix))?, local))
}

fn field_with_native_fill(field: &XmlElement, ancestors: &[&XmlElement]) -> Option<XmlElement> {
    let md = schema::XML_METADATA_NAMESPACE;
    if field.name().local() != schema::FIELD_KIND || !namespace_matches(field, ancestors, md) {
        return None;
    }
    let props = unique_child(field, ancestors, schema::XML_PROPERTIES, md)?;
    let props_scope = ancestors.iter().copied().chain([field]).collect::<Vec<_>>();
    let types = unique_child(props, &props_scope, schema::XML_TYPE_NAME, md)?;
    let fill = unique_child(props, &props_scope, "FillValue", md)?;
    let field_scope = props_scope
        .iter()
        .copied()
        .chain([props])
        .collect::<Vec<_>>();
    let type_scope = field_scope
        .iter()
        .copied()
        .chain([types])
        .collect::<Vec<_>>();
    let mut seen_type = false;
    for node in types.children() {
        match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => {}
            XmlNode::Element(child)
                if namespace_matches(child, &type_scope, schema::XML_CORE_NAMESPACE) =>
            {
                match child.name().local() {
                    schema::XML_TYPE_NAME => {
                        let (namespace, local) =
                            expanded_value(scalar(child)?, child, &type_scope)?;
                        if seen_type || !schema::direct_nonstring_fill_type(namespace, local) {
                            return None;
                        }
                        seen_type = true;
                    }
                    "NumberQualifiers" | "DateQualifiers" | "BinaryDataQualifiers" => {}
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    if !seen_type || !fill.children().is_empty() {
        return None;
    }
    let ordinary = fill
        .attributes()
        .iter()
        .filter_map(|a| match a.kind() {
            AttributeKind::Ordinary(name) => Some((a, name)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(value, name)] = ordinary.as_slice() else {
        return None;
    };
    if name.local() != schema::XML_TYPE_ATTRIBUTE
        || name.prefix().is_none()
        || namespace_binding(fill, &field_scope, name.prefix())
            != Some(schema::XML_SCHEMA_INSTANCE_NAMESPACE)
        || expanded_value(value.value(), fill, &field_scope)?
            != (schema::XML_SCHEMA_NAMESPACE, "string")
    {
        return None;
    }
    let nil = QName::new(format!("{}:nil", name.prefix()?)).ok()?;
    let attrs = fill
        .attributes()
        .iter()
        .map(|a| {
            if std::ptr::eq(a, *value) {
                Attribute::ordinary(nil.clone(), "true")
            } else {
                a.clone()
            }
        })
        .collect();
    let changed = fill.rewritten(attrs, vec![], None);
    let props_changed = replace_child(props, fill, changed);
    Some(replace_child(field, props, props_changed))
}

/// The whole measured EDS child input projection. Both the compiler and the
/// strict staged-export guard use it, so the stored descriptor and compared
/// expected tree cannot disagree over which value was normalized.
pub fn normalize_eds_child_import(relative: &str, source: &[u8]) -> Option<Vec<u8>> {
    let segments = relative.split('/').collect::<Vec<_>>();
    let (kind, file) = match segments.as_slice() {
        [collection, owner, children, file]
            if collection.eq_ignore_ascii_case(root::COLLECTION) && !owner.is_empty() =>
        {
            if children.eq_ignore_ascii_case(schema::TABLE_COLLECTION) {
                (schema::TABLE_KIND, *file)
            } else if children.eq_ignore_ascii_case(schema::CUBE_COLLECTION) {
                (schema::CUBE_KIND, *file)
            } else {
                return None;
            }
        }
        [collection, owner, cubes, cube, dimensions, file]
            if collection.eq_ignore_ascii_case(root::COLLECTION)
                && !owner.is_empty()
                && cubes.eq_ignore_ascii_case(schema::CUBE_COLLECTION)
                && !cube.is_empty()
                && dimensions.eq_ignore_ascii_case(schema::DIMENSION_TABLE_COLLECTION) =>
        {
            (schema::DIMENSION_TABLE_KIND, *file)
        }
        _ => return None,
    };
    let (name, extension) = file.rsplit_once('.')?;
    if name.is_empty() || !extension.eq_ignore_ascii_case("xml") {
        return None;
    }
    let table_canonical = normalize_table_import(relative, source);
    let document = XmlReader::from_slice(table_canonical.as_deref().unwrap_or(source)).ok()?;
    let md = schema::XML_METADATA_NAMESPACE;
    let meta = document.root();
    if meta.name().local() != "MetaDataObject"
        || !namespace_matches(meta, &[], md)
        || meta
            .children()
            .iter()
            .filter(|n| matches!(n, XmlNode::Element(_)))
            .count()
            != 1
    {
        return None;
    }
    let version = meta.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(name) if name.raw() == "version" => Some(a.value()),
        _ => None,
    })?;
    if !matches!(version, "2.20" | "2.21") {
        return None;
    }
    let object = unique_child(meta, &[], kind, md)?;
    let props = unique_child(object, &[meta], schema::XML_PROPERTIES, md)?;
    if scalar(unique_child(props, &[meta, object], "Name", md)?)? != name {
        return None;
    }
    let mut changed = false;
    let mut metadata = meta.clone();
    if matches!(kind, schema::TABLE_KIND | schema::DIMENSION_TABLE_KIND)
        && let Some(children) = unique_child(object, &[meta], "ChildObjects", md)
    {
        let scope = [meta, object, children];
        let rewritten = children
            .children()
            .iter()
            .map(|node| match node {
                XmlNode::Element(field) => {
                    if let Some(new) = field_with_native_fill(field, &scope) {
                        changed = true;
                        XmlNode::Element(new)
                    } else {
                        node.clone()
                    }
                }
                _ => node.clone(),
            })
            .collect();
        if changed {
            let new_object = replace_child(object, children, children.with_children(rewritten));
            metadata = replace_child(meta, object, new_object);
        }
    }
    let document = document.with_root(metadata);
    if version == "2.21"
        && let Some(root) = crate::palette::add_missing_unused_root_palette(&document)
    {
        return XmlWriter::to_vec_with_policy(
            &document.with_root(root),
            LexicalPolicy::Preserve,
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
        )
        .ok();
    }
    if changed {
        XmlWriter::to_vec_with_policy(
            &document,
            LexicalPolicy::Preserve,
            ibcmd_core::source_policy::SourceOperationPolicy::Source,
        )
        .ok()
    } else {
        table_canonical
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PATH: &str = "ExternalDataSources/Source/Tables/T.xml";
    fn xml(keys: &str) -> String {
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:r="http://v8.1c.ru/8.3/xcf/readable" version="2.21"><Table><Properties><Name>T</Name><TableDataType>ObjectData</TableDataType>{keys}<Comment>ObjectData</Comment></Properties></Table></MetaDataObject>"#
        )
    }
    const KEY: &str = "<r:Field>ExternalDataSource.Source.Table.T.Field.F</r:Field>";
    const SECOND_KEY: &str = "<r:Field>ExternalDataSource.Source.Table.T.Field.G</r:Field>";
    #[test]
    fn exactly_the_native_cardinality_and_scalar() {
        for source in [
            xml("<KeyFields/>"),
            xml(&format!("<KeyFields>{KEY}{SECOND_KEY}</KeyFields>")),
        ] {
            let canonical = source.replace(
                "<TableDataType>ObjectData</TableDataType>",
                "<TableDataType>NonobjectData</TableDataType>",
            );
            assert_eq!(
                normalize_table_import(PATH, source.as_bytes()).unwrap(),
                canonical.as_bytes()
            );
        }
        assert!(
            normalize_table_import(
                PATH,
                xml(&format!("<KeyFields>{KEY}</KeyFields>")).as_bytes()
            )
            .is_none()
        );
    }
    #[test]
    fn foreign_scope_or_incomplete_key_list_never_authorizes_rewrite() {
        for source in [
            xml("<KeyFields/><KeyFields/>"),
            xml(&format!("<KeyFields>{KEY}{KEY}</KeyFields>")),
            xml(
                "<KeyFields><r:Field xmlns:r=\"urn:other\">ExternalDataSource.Source.Table.T.Field.F</r:Field></KeyFields>",
            ),
            xml(
                "<KeyFields><r:Field>ExternalDataSource.Other.Table.T.Field.F</r:Field></KeyFields>",
            ),
            xml("<KeyFields><r:Field/></KeyFields>"),
            xml("<KeyFields/>").replace("http://v8.1c.ru/8.3/MDClasses", "urn:other"),
        ] {
            assert!(normalize_table_import(PATH, source.as_bytes()).is_none());
        }
        assert!(normalize_table_import("Catalogs/T.xml", xml("<KeyFields/>").as_bytes()).is_none());
    }

    fn field_xml(type_name: &str, fill: &str) -> String {
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20"><Table><Properties><Name>T</Name><TableDataType>NonobjectData</TableDataType><KeyFields/></Properties><ChildObjects><Field uuid="11111111-1111-4111-8111-111111111111"><Properties><Name>F</Name><Type><v8:Type>{type_name}</v8:Type></Type>{fill}<Comment>Keep</Comment></Properties></Field></ChildObjects></Table></MetaDataObject>"#
        )
    }

    #[test]
    fn only_measured_empty_string_fill_on_nonstring_external_field_is_undefined() {
        let fill = r#"<FillValue xsi:type="xs:string"/>"#;
        for kind in [
            "xs:decimal",
            "xs:boolean",
            "xs:dateTime",
            "xs:base64Binary",
            "v8:UUID",
        ] {
            let source = field_xml(kind, fill);
            let output = normalize_eds_child_import(PATH, source.as_bytes()).unwrap();
            assert_eq!(
                output,
                source
                    .replace(fill, r#"<FillValue xsi:nil="true"/>"#)
                    .as_bytes()
            );
        }
        for source in [
            field_xml("xs:string", fill),
            field_xml("xs:unknown", fill),
            field_xml(
                "xs:decimal",
                r#"<FillValue xsi:type="xs:string"> </FillValue>"#,
            ),
            field_xml(
                "xs:decimal",
                r#"<FillValue xsi:type="xs:string">keep</FillValue>"#,
            ),
            field_xml("xs:decimal", fill)
                .replace("http://www.w3.org/2001/XMLSchema\"", "urn:foreign\""),
            field_xml("xs:decimal", fill)
                .replace("</v8:Type>", "</v8:Type><v8:Type>xs:string</v8:Type>"),
            field_xml("xs:decimal", fill)
                .replace("</v8:Type>", "</v8:Type><v8:Type>xs:boolean</v8:Type>"),
            field_xml("v8:UUID", fill)
                .replace("</v8:Type>", "</v8:Type><v8:Type>v8:UUID</v8:Type>"),
        ] {
            assert!(
                normalize_eds_child_import(PATH, source.as_bytes()).is_none(),
                "{source}"
            );
        }
    }

    #[test]
    fn version_221_adds_only_missing_unused_palette_namespace() {
        let source =
            field_xml("xs:string", r#"<FillValue xsi:type="xs:string"/>"#).replace("2.20", "2.21");
        let changed = normalize_eds_child_import(PATH, source.as_bytes()).unwrap();
        let output = String::from_utf8(changed).unwrap();
        assert!(output.contains("xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\""));
        assert!(output.contains(r#"<FillValue xsi:type="xs:string"/>"#));
        assert!(normalize_eds_child_import(PATH, output.as_bytes()).is_none());
        let used = source.replace("Keep", "pal:Future");
        assert!(normalize_eds_child_import(PATH, used.as_bytes()).is_none());
        let spoofed = source.replace("version=", "xmlns:pal=\"urn:foreign\" version=");
        assert!(normalize_eds_child_import(PATH, spoofed.as_bytes()).is_none());
    }
}
