//! Closed source admission for the EDS root layout and inline functions.
//! Namespace/identity/generated types are read by the existing canonical
//! envelope decoder. Unknown fields are refused, never lost by the CF encoder.

use std::collections::BTreeSet;

use ibcmd_core::artifact::ProfileId;
use ibcmd_core::diagnostic::ObjectPath;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_schema::external_data_source as schema;

use super::common::{
    MD_NAMESPACE, MetadataDecodeError, MetadataEnvelope, ResolvedNamespaces, V8_NAMESPACE,
    XR_NAMESPACE, decode_source_metadata_envelope_with_policy, namespace_uri_for_prefix,
    resolve_namespaces, typed, uri_of,
};
use crate::{AttributeKind, XmlDocument, XmlElement, XmlNode};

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
        .filter(|child| typed(child, name, Some(namespace), uris));
    let value = matches
        .next()
        .ok_or(invalid("missing ExternalDataSource required field"))?;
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

fn concrete_uuid(text: &str) -> Result<ObjectUuid, MetadataDecodeError> {
    let id =
        ObjectUuid::parse(text).map_err(|_| invalid("invalid ExternalDataSource child UUID"))?;
    if id.as_bytes().iter().all(|byte| *byte == 0) {
        return Err(invalid("nil ExternalDataSource child UUID"));
    }
    Ok(id)
}

/// The shared native type compiler consumes canonical QName spellings. Check
/// the binding at the actual text node, including locally scoped declarations,
/// so a foreign namespace cannot be mistaken for an ordinary native type.
fn type_qname(element: &XmlElement, text: &str, uris: &ResolvedNamespaces) -> bool {
    let Some((prefix, local)) = text.split_once(':') else {
        return false;
    };
    if local.is_empty() || local.contains(':') || local.chars().any(char::is_whitespace) {
        return false;
    }
    let expected = match prefix {
        "xs" => Some("http://www.w3.org/2001/XMLSchema"),
        "v8" => Some(V8_NAMESPACE),
        "cfg" => Some("http://v8.1c.ru/8.1/data/enterprise/current-config"),
        "ent" => Some("http://v8.1c.ru/8.1/data/enterprise"),
        "v8ui" => Some("http://v8.1c.ru/8.1/data/ui"),
        "dcscor" => Some("http://v8.1c.ru/8.1/data-composition-system/core"),
        "dcsset" => Some("http://v8.1c.ru/8.1/data-composition-system/settings"),
        "mxl" => Some("http://v8.1c.ru/8.2/data/spreadsheet"),
        _ => ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri_ignoring_prefix(text),
    };
    expected.is_some() && namespace_uri_for_prefix(element, prefix, uris) == expected
}

fn qualifier_number(text: &str) -> Result<u32, MetadataDecodeError> {
    text.parse()
        .map_err(|_| invalid("invalid ExternalDataSource Function type qualifier"))
}

fn validate_type(
    element: &XmlElement,
    uris: &ResolvedNamespaces,
) -> Result<(), MetadataDecodeError> {
    attributes(element, &[])?;
    let mut types = BTreeSet::new();
    let mut qualifier_kinds = BTreeSet::new();
    for child in elements(element)? {
        if uri_of(child, uris) != Some(V8_NAMESPACE) {
            return Err(invalid(
                "invalid ExternalDataSource Function Type namespace",
            ));
        }
        let kind = child.name().local();
        match kind {
            "Type" | "TypeSet" | "TypeId" => {
                let value = scalar(child)?;
                let value = value.trim();
                if kind == "TypeId" {
                    concrete_uuid(value)?;
                } else if !type_qname(child, value, uris) {
                    return Err(invalid("invalid ExternalDataSource Function Type QName"));
                }
                if !types.insert(value.to_owned()) {
                    return Err(invalid("duplicate ExternalDataSource Function type"));
                }
            }
            "StringQualifiers" | "BinaryDataQualifiers" | "NumberQualifiers" | "DateQualifiers" => {
                if !qualifier_kinds.insert(kind) {
                    return Err(invalid("duplicate ExternalDataSource Function qualifier"));
                }
                attributes(child, &[])?;
                let fields = elements(child)?;
                let field = |name| scalar(one(&fields, name, V8_NAMESPACE, uris)?);
                match kind {
                    "StringQualifiers" | "BinaryDataQualifiers" if fields.len() == 2 => {
                        let length = qualifier_number(&field("Length")?)?;
                        let allowed = field("AllowedLength")?;
                        if !matches!(allowed.as_str(), "Fixed" | "Variable")
                            || (length == 0 && allowed == "Fixed")
                        {
                            return Err(invalid(
                                "invalid ExternalDataSource Function length qualifier",
                            ));
                        }
                    }
                    "NumberQualifiers" if fields.len() == 3 => {
                        let digits = qualifier_number(&field("Digits")?)?;
                        let fraction = qualifier_number(&field("FractionDigits")?)?;
                        if fraction > digits
                            || !matches!(field("AllowedSign")?.as_str(), "Any" | "Nonnegative")
                        {
                            return Err(invalid(
                                "invalid ExternalDataSource Function number qualifier",
                            ));
                        }
                    }
                    "DateQualifiers" if fields.len() == 1 => {
                        if !matches!(
                            field("DateFractions")?.as_str(),
                            "Date" | "Time" | "DateTime"
                        ) {
                            return Err(invalid(
                                "invalid ExternalDataSource Function date qualifier",
                            ));
                        }
                    }
                    _ => {
                        return Err(invalid(
                            "unsupported ExternalDataSource Function qualifier fields",
                        ));
                    }
                }
            }
            _ => {
                return Err(invalid(
                    "unsupported ExternalDataSource Function Type field",
                ));
            }
        }
    }
    for (kind, applicable) in [
        ("StringQualifiers", types.contains("xs:string")),
        (
            "BinaryDataQualifiers",
            types.contains("xs:base64Binary") || types.contains("v8:BinaryData"),
        ),
        ("NumberQualifiers", types.contains("xs:decimal")),
        ("DateQualifiers", types.contains("xs:dateTime")),
    ] {
        if qualifier_kinds.contains(kind) && !applicable {
            return Err(invalid(
                "ExternalDataSource Function qualifier has no matching type",
            ));
        }
    }
    Ok(())
}

fn validate_children(
    child_objects: &XmlElement,
    uris: &ResolvedNamespaces,
) -> Result<(), MetadataDecodeError> {
    let mut names = BTreeSet::new();
    for child in elements(child_objects)? {
        let kind = child.name().local();
        if uri_of(child, uris) != Some(MD_NAMESPACE) {
            return Err(invalid("unrecognized ExternalDataSource child namespace"));
        }
        let name = match kind {
            "Table" | "Cube" => scalar(child)?,
            "Function" => {
                attributes(child, &["uuid"])?;
                let values = elements(child)?;
                if values.len() != 1 {
                    return Err(invalid("unsupported ExternalDataSource Function children"));
                }
                let props = one(&values, "Properties", MD_NAMESPACE, uris)?;
                attributes(props, &[])?;
                let fields = elements(props)?;
                if fields.len() != 6 {
                    return Err(invalid(
                        "unsupported ExternalDataSource Function properties",
                    ));
                }
                let name = scalar(one(&fields, "Name", MD_NAMESPACE, uris)?)?;
                synonym(one(&fields, "Synonym", MD_NAMESPACE, uris)?, uris)?;
                scalar(one(&fields, "Comment", MD_NAMESPACE, uris)?)?;
                if !matches!(
                    scalar(one(&fields, "ReturnValue", MD_NAMESPACE, uris)?)?.as_str(),
                    "true" | "false"
                ) {
                    return Err(invalid("invalid ExternalDataSource Function ReturnValue"));
                }
                validate_type(one(&fields, "Type", MD_NAMESPACE, uris)?, uris)?;
                scalar(one(&fields, "ExpressionInDataSource", MD_NAMESPACE, uris)?)?;
                name
            }
            _ => return Err(invalid("unsupported ExternalDataSource child kind")),
        };
        if name.is_empty() || !names.insert((kind, name.to_lowercase())) {
            return Err(invalid("empty or duplicate ExternalDataSource child name"));
        }
    }
    Ok(())
}

/// Validates the complete native source shape and returns the established
/// canonical model. Source policy has no new file/count/aggregate byte ceiling.
pub fn decode_external_data_source_root(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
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
    if !matches!(version, Some("2.20" | "2.21")) {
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
    validate_children(child_objects, &uris)?;
    let values = elements(props)?;
    if values.len() != 4 {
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
    let generated = elements(info)?;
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
    for descendant in envelope.descendants() {
        let identity = descendant.identity().uuid();
        if descendant.kind().as_str() != "Function"
            || identity.as_bytes().iter().all(|byte| *byte == 0)
            || !identities.insert(identity)
        {
            return Err(invalid(
                "invalid or duplicate ExternalDataSource Function identity",
            ));
        }
    }
    Ok(envelope)
}

/// Compatibility entry point for callers which explicitly require only an
/// empty root. The general root decoder also supports named children and
/// inline functions.
pub fn decode_empty_external_data_source(
    document: &XmlDocument,
    profile: ProfileId,
    path: ObjectPath,
) -> Result<MetadataEnvelope, MetadataDecodeError> {
    let envelope = decode_external_data_source_root(document, profile, path)?;
    let uris = resolve_namespaces(document.root())?;
    let root_children = elements(document.root())?;
    let object = one(&root_children, schema::KIND, MD_NAMESPACE, &uris)?;
    let parts = elements(object)?;
    let children = one(&parts, "ChildObjects", MD_NAMESPACE, &uris)?;
    if !elements(children)?.is_empty() {
        return Err(invalid("ExternalDataSource root is not empty"));
    }
    Ok(envelope)
}
