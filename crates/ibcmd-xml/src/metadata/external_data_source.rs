//! Closed source admission for EDS roots and inline functions.
//! Namespace/identity/generated types are read by the existing canonical
//! envelope decoder. Unknown fields are refused, never lost by the CF encoder.

use std::collections::BTreeSet;

use ibcmd_core::artifact::ProfileId;
use ibcmd_core::diagnostic::ObjectPath;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_schema::{
    external_data_source as schema, metadata_storage_facts::canonical_type_qname_prefix,
};

use super::common::{
    MD_NAMESPACE, MetadataDecodeError, MetadataEnvelope, ResolvedNamespaces, V8_NAMESPACE,
    XR_NAMESPACE, decode_source_metadata_envelope_with_policy, namespace_uri_for_prefix,
    resolve_namespaces, typed,
};
use crate::{AttributeKind, XmlDocument, XmlElement, XmlNode};

/// Declarations of standalone external-source files must come from the
/// Configuration's metadata collection, regardless of the namespace alias.
pub fn configuration_external_sources(
    document: &XmlDocument,
) -> Result<BTreeSet<String>, MetadataDecodeError> {
    let root = document.root();
    let uris = resolve_namespaces(root)?;
    let configuration = one(&elements(root)?, "Configuration", MD_NAMESPACE, &uris)?;
    let objects = one(
        &elements(configuration)?,
        "ChildObjects",
        MD_NAMESPACE,
        &uris,
    )?;
    let mut owners = BTreeSet::new();
    for item in elements(objects)? {
        if item.name().local() != schema::KIND {
            continue;
        }
        if !typed(item, schema::KIND, Some(MD_NAMESPACE), &uris) {
            return Err(invalid("wrong ExternalDataSource declaration namespace"));
        }
        let name = scalar(item)?;
        if name.is_empty() || name.trim() != name || !owners.insert(name) {
            return Err(invalid(
                "invalid or duplicate ExternalDataSource declaration",
            ));
        }
    }
    Ok(owners)
}

fn invalid(message: &'static str) -> MetadataDecodeError {
    MetadataDecodeError::InvalidEnvelope(message)
}

fn attributes(element: &XmlElement, allowed: &[&str]) -> Result<(), MetadataDecodeError> {
    for attr in element.attributes() {
        if let AttributeKind::Ordinary(name) = attr.kind()
            && (name.prefix().is_some() || !allowed.contains(&name.local()))
        {
            return Err(invalid("unsupported ExternalDataSource attribute"));
        }
    }
    Ok(())
}

fn elements(element: &XmlElement) -> Result<Vec<&XmlElement>, MetadataDecodeError> {
    let mut children = Vec::new();
    for node in element.children() {
        match node {
            XmlNode::Element(child) => children.push(child),
            XmlNode::Text(text) if text.value().trim().is_empty() => {}
            _ => return Err(invalid("unsupported ExternalDataSource container content")),
        }
    }
    Ok(children)
}

fn scalar(element: &XmlElement) -> Result<String, MetadataDecodeError> {
    attributes(element, &[])?;
    let mut value = String::new();
    for node in element.children() {
        match node {
            XmlNode::Text(text) => value.push_str(text.value()),
            XmlNode::CData(text) => value.push_str(text.value()),
            _ => return Err(invalid("unsupported ExternalDataSource scalar content")),
        }
    }
    Ok(value)
}

fn one<'a>(
    children: &[&'a XmlElement],
    name: &str,
    namespace: &str,
    uris: &ResolvedNamespaces,
) -> Result<&'a XmlElement, MetadataDecodeError> {
    let mut matches = children
        .iter()
        .copied()
        .filter(|child| child.name().local() == name);
    let value = matches
        .next()
        .ok_or(invalid("missing ExternalDataSource required field"))?;
    if !typed(value, name, Some(namespace), uris) {
        return Err(invalid("wrong ExternalDataSource field namespace"));
    }
    if matches.next().is_some() {
        return Err(invalid("duplicate ExternalDataSource required field"));
    }
    Ok(value)
}

fn synonym(element: &XmlElement, uris: &ResolvedNamespaces) -> Result<(), MetadataDecodeError> {
    attributes(element, &[])?;
    let mut languages = BTreeSet::new();
    for item in elements(element)? {
        if !typed(item, "item", Some(V8_NAMESPACE), uris) {
            return Err(invalid("invalid ExternalDataSource synonym namespace"));
        }
        attributes(item, &[])?;
        let fields = elements(item)?;
        if fields.len() != 2 {
            return Err(invalid("invalid ExternalDataSource synonym fields"));
        }
        let language = scalar(one(&fields, "lang", V8_NAMESPACE, uris)?)?;
        scalar(one(&fields, "content", V8_NAMESPACE, uris)?)?;
        if language.is_empty() || !languages.insert(language) {
            return Err(invalid("invalid ExternalDataSource synonym language"));
        }
    }
    Ok(())
}

fn function_type(
    element: &XmlElement,
    uris: &ResolvedNamespaces,
) -> Result<(), MetadataDecodeError> {
    attributes(element, &[])?;
    let fields = elements(element)?;
    let type_element = one(&fields, "Type", V8_NAMESPACE, uris)?;
    let kind = scalar(type_element)?;
    let (prefix, name) = kind
        .trim()
        .split_once(':')
        .ok_or(invalid("invalid ExternalDataSource Function type QName"))?;
    let canonical = namespace_uri_for_prefix(type_element, prefix, uris)
        .and_then(|namespace| canonical_type_qname_prefix(namespace, name));
    if canonical != Some("xs") {
        return Err(invalid(
            "invalid ExternalDataSource Function type namespace",
        ));
    }
    match (name, fields.len()) {
        ("boolean", 1) => Ok(()),
        ("string", 2) => {
            let qualifiers = one(&fields, "StringQualifiers", V8_NAMESPACE, uris)?;
            attributes(qualifiers, &[])?;
            let fields = elements(qualifiers)?;
            if fields.len() != 2 {
                return Err(invalid(
                    "invalid ExternalDataSource Function string qualifiers",
                ));
            }
            let length = scalar(one(&fields, "Length", V8_NAMESPACE, uris)?)?
                .parse::<i64>()
                .map_err(|_| invalid("invalid ExternalDataSource Function string length"))?;
            let allowed = scalar(one(&fields, "AllowedLength", V8_NAMESPACE, uris)?)?;
            if !matches!(allowed.as_str(), "Fixed" | "Variable")
                || length < 0
                || (length == 0 && allowed == "Fixed")
            {
                return Err(invalid(
                    "invalid ExternalDataSource Function string qualifiers",
                ));
            }
            Ok(())
        }
        _ => Err(invalid(
            "unsupported ExternalDataSource Function type shape",
        )),
    }
}

fn functions(
    children: &[&XmlElement],
    uris: &ResolvedNamespaces,
) -> Result<(), MetadataDecodeError> {
    let mut names = BTreeSet::new();
    for child in children {
        if !typed(child, schema::function::KIND, Some(MD_NAMESPACE), uris) {
            return Err(invalid(
                "unsupported ExternalDataSource child kind or namespace",
            ));
        }
        attributes(child, &["uuid"])?;
        let values = elements(child)?;
        if values.len() != 1 {
            return Err(invalid("unsupported ExternalDataSource Function children"));
        }
        let properties = one(&values, "Properties", MD_NAMESPACE, uris)?;
        attributes(properties, &[])?;
        let fields = elements(properties)?;
        if fields.len() != 6 {
            return Err(invalid(
                "unsupported ExternalDataSource Function properties",
            ));
        }
        let field = |name| one(&fields, name, MD_NAMESPACE, uris);
        let name = scalar(field("Name")?)?;
        if name.is_empty() || !names.insert(name.to_lowercase()) {
            return Err(invalid(
                "empty or duplicate ExternalDataSource Function name",
            ));
        }
        synonym(field("Synonym")?, uris)?;
        scalar(field("Comment")?)?;
        if !matches!(scalar(field("ReturnValue")?)?.as_str(), "true" | "false") {
            return Err(invalid("invalid ExternalDataSource Function ReturnValue"));
        }
        function_type(field("Type")?, uris)?;
        scalar(field("ExpressionInDataSource")?)?;
    }
    Ok(())
}

/// Requires an empty owner. Existing callers retain this stricter admission.
pub fn decode_empty_external_data_source(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
) -> Result<MetadataEnvelope, MetadataDecodeError> {
    decode_external_data_source(document, profile, path, Children::Empty)
}

/// Admit an ordinary EDS owner with the measured inline Function records.
pub fn decode_external_data_source_with_functions(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
) -> Result<MetadataEnvelope, MetadataDecodeError> {
    decode_external_data_source(document, profile, path, Children::Functions)
}

/// Validate references to separately indexed Table and Cube descriptors.
/// Only the complete source compiler can resolve the references to their owners.
pub fn decode_external_data_source_graph(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
) -> Result<MetadataEnvelope, MetadataDecodeError> {
    decode_external_data_source(document, profile, path, Children::Graph)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Children {
    Empty,
    Functions,
    Graph,
}

fn decode_external_data_source(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
    admission: Children,
) -> Result<MetadataEnvelope, MetadataDecodeError> {
    let uris = resolve_namespaces(document.root())?;
    let root = document.root();
    if !typed(root, "MetaDataObject", Some(MD_NAMESPACE), &uris) {
        return Err(invalid(
            "ExternalDataSource requires the metadata namespace",
        ));
    }
    attributes(root, &["version"])?;
    let version = root.attributes().iter().find_map(|attr| match attr.kind() {
        AttributeKind::Ordinary(name) if name.raw() == "version" => Some(attr.value()),
        _ => None,
    });
    if !matches!(version, Some("2.20" | "2.21" | "2.22")) {
        return Err(invalid("unsupported ExternalDataSource XML dialect"));
    }
    if profile.as_str() != format!("xml-{}", version.expect("checked dialect")) {
        return Err(invalid(
            "ExternalDataSource source profile differs from XML dialect",
        ));
    }
    let children = elements(root)?;
    if children.len() != 1 {
        return Err(invalid("ExternalDataSource requires one metadata object"));
    }
    let object = one(&children, schema::KIND, MD_NAMESPACE, &uris)?;
    attributes(object, &["uuid"])?;
    let parts = elements(object)?;
    if parts.len() != 3 {
        return Err(invalid("unsupported ExternalDataSource object fields"));
    }
    let info = one(&parts, "InternalInfo", MD_NAMESPACE, &uris)?;
    let props = one(&parts, "Properties", MD_NAMESPACE, &uris)?;
    let child_objects = one(&parts, "ChildObjects", MD_NAMESPACE, &uris)?;
    attributes(info, &[])?;
    attributes(props, &[])?;
    attributes(child_objects, &[])?;
    let children = elements(child_objects)?;
    if admission == Children::Empty && !children.is_empty() {
        return Err(invalid(
            "nonempty ExternalDataSource requires a child codec",
        ));
    }
    let mut inline = Vec::new();
    let mut named = BTreeSet::new();
    for child in children {
        let kind = child.name().local();
        if admission == Children::Graph && matches!(kind, "Table" | "Cube") {
            if !typed(child, kind, Some(MD_NAMESPACE), &uris) {
                return Err(invalid("wrong external-source reference namespace"));
            }
            let name = scalar(child)?;
            if name.is_empty() || name.trim() != name || !named.insert((kind, name.to_lowercase()))
            {
                return Err(invalid("empty or duplicate external-source reference"));
            }
        } else {
            inline.push(child);
        }
    }
    functions(&inline, &uris)?;
    let values = elements(props)?;
    let is_adopted = values.iter().any(|child| {
        typed(child, "ObjectBelonging", Some(MD_NAMESPACE), &uris)
            && scalar(child).is_ok_and(|value| value == "Adopted")
    });
    if is_adopted {
        let allowed_adopted = [
            "ObjectBelonging",
            "Name",
            "Synonym",
            "Comment",
            "ExtendedConfigurationObject",
            "ActionOnConfigurationObjectMissing",
            "DataLockControlMode",
        ];
        if !values.iter().all(|child| {
            allowed_adopted.contains(&child.name().local())
                && typed(child, child.name().local(), Some(MD_NAMESPACE), &uris)
        }) {
            return Err(invalid("unsupported ExternalDataSource properties"));
        }
    } else if values.len() != 4 {
        return Err(invalid("unsupported ExternalDataSource properties"));
    }
    let name = scalar(one(&values, "Name", MD_NAMESPACE, &uris)?)?;
    if name.is_empty() {
        return Err(invalid("ExternalDataSource name is empty"));
    }
    scalar(one(&values, "Comment", MD_NAMESPACE, &uris)?)?;
    let mode = scalar(one(&values, "DataLockControlMode", MD_NAMESPACE, &uris)?)?;
    if schema::data_lock_code(&mode).is_none() {
        return Err(invalid("unknown ExternalDataSource DataLockControlMode"));
    }
    synonym(one(&values, "Synonym", MD_NAMESPACE, &uris)?, &uris)?;
    let info_children = elements(info)?;
    let generated: Vec<_> = info_children
        .into_iter()
        .filter(|child| !(is_adopted && typed(child, "PropertyState", Some(XR_NAMESPACE), &uris)))
        .collect();
    if generated.len() != schema::GENERATED_CATEGORIES.len() {
        return Err(invalid("ExternalDataSource needs three generated types"));
    }
    let mut seen = BTreeSet::new();
    for generated in generated {
        if !typed(generated, "GeneratedType", Some(XR_NAMESPACE), &uris) {
            return Err(invalid("invalid ExternalDataSource generated namespace"));
        }
        attributes(generated, &["name", "category"])?;
        let attr = |key: &str| {
            generated
                .attributes()
                .iter()
                .find_map(|attr| match attr.kind() {
                    AttributeKind::Ordinary(name) if name.raw() == key => Some(attr.value()),
                    _ => None,
                })
        };
        let category = schema::GENERATED_CATEGORIES
            .iter()
            .copied()
            .find(|entry| Some(entry.category) == attr("category"))
            .ok_or(invalid("unknown ExternalDataSource generated category"))?;
        if !seen.insert(category.category)
            || attr("name") != Some(schema::generated_name(category, &name).as_str())
        {
            return Err(invalid(
                "ExternalDataSource generated identity/name differs",
            ));
        }
        let fields = elements(generated)?;
        if fields.len() != 2 {
            return Err(invalid("unsupported ExternalDataSource generated fields"));
        }
        scalar(one(&fields, "TypeId", XR_NAMESPACE, &uris)?)?;
        scalar(one(&fields, "ValueId", XR_NAMESPACE, &uris)?)?;
    }
    let envelope = decode_source_metadata_envelope_with_policy(
        document,
        profile,
        path,
        SourceOperationPolicy::Source,
    )?;
    if envelope.root().generated_types().len() != schema::GENERATED_CATEGORIES.len() {
        return Err(invalid(
            "ExternalDataSource generated identities must be concrete",
        ));
    }
    envelope
        .configuration()
        .map_err(|_| invalid("ExternalDataSource generated identity graph differs"))?;
    let mut identities = BTreeSet::from([envelope.root().identity().uuid()]);
    if envelope
        .root()
        .identity()
        .uuid()
        .as_bytes()
        .iter()
        .all(|byte| *byte == 0)
    {
        return Err(invalid("nil ExternalDataSource object identity"));
    }
    for generated in envelope.root().generated_types() {
        let value_id = generated
            .value_id()
            .ok_or(invalid("missing ExternalDataSource generated ValueId"))?;
        if generated.uuid().as_bytes().iter().all(|byte| *byte == 0)
            || value_id.as_bytes().iter().all(|byte| *byte == 0)
        {
            return Err(invalid("nil ExternalDataSource generated identity"));
        }
        if !identities.insert(generated.uuid()) || !identities.insert(value_id) {
            return Err(invalid("duplicate ExternalDataSource generated identity"));
        }
    }
    if envelope.descendants().len() != inline.len() {
        return Err(invalid("ExternalDataSource Function inventory differs"));
    }
    for function in envelope.descendants() {
        let id = function.identity().uuid();
        if function.kind().as_str() != schema::function::KIND
            || id.as_bytes().iter().all(|byte| *byte == 0)
            || !identities.insert(id)
        {
            return Err(invalid(
                "invalid or duplicate ExternalDataSource Function identity",
            ));
        }
    }
    Ok(envelope)
}
