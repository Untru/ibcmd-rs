//! File-owned members of the Designer external data source graph.
//!
//! The source inventory bridge needs these declarations separately from
//! opaque XML reference facets. Bind them to the schema-defined file roles
//! and actual XML namespaces, not a same-named neighboring folder or node.
use super::MetadataDecodeError;
use super::common::{MD_NAMESPACE, element_text_with_policy, resolve_namespaces, typed, uri_of};
use crate::{AttributeKind, XmlDocument, XmlElement, XmlNode};
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_schema::{external_data_source as root, external_data_source_children as child};

/// The standalone external descriptor at a schema-owned Designer path.
#[derive(Debug)]
pub struct ExternalSourceDescriptor {
    /// True for Table, Cube and DimensionTable, which require an exact
    /// declaring parent descriptor in the complete source inventory.
    pub requires_owner: bool,
    /// Complete canonical relative descriptor paths of declared standalone
    /// children, in source order. Inline metadata is not a file reference.
    pub children: Vec<String>,
}

/// The expected descriptor kind at an exact external-source XML path.
pub fn external_source_descriptor_kind(relative: &str) -> Option<&'static str> {
    child::source_descriptor_kind(relative)
}

fn elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    })
}

fn local_name(
    element: &XmlElement,
    policy: SourceOperationPolicy,
) -> Result<String, MetadataDecodeError> {
    let name = element_text_with_policy(element, policy)?.ok_or(
        MetadataDecodeError::InvalidEnvelope("external descriptor name is not scalar text"),
    )?;
    if name.is_empty() || name.contains(['/', '\\']) {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "external descriptor name is not a single nonempty component",
        ));
    }
    crate::source_tree::validate_source_path_safety(&name)
        .map_err(|error| MetadataDecodeError::Core(error.to_string()))?;
    Ok(name)
}

/// Read the strict file-owned relationship from a metadata document that
/// has already been decoded by the canonical envelope parser. All other
/// standalone and inline metadata retain their existing behavior.
pub fn external_source_descriptor_graph(
    document: &XmlDocument,
    relative: &str,
    policy: SourceOperationPolicy,
) -> Result<Option<ExternalSourceDescriptor>, MetadataDecodeError> {
    let route = external_source_descriptor_kind(relative);
    let semantic = elements(document.root())
        .next()
        .ok_or(MetadataDecodeError::Missing("metadata object"))?;
    let kind = semantic.name().local();
    if route.is_none() && kind != root::KIND && !child::is_child_kind(kind) {
        return Ok(None);
    }
    if route != Some(kind) {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "external descriptor kind and schema-owned path disagree",
        ));
    }
    let uris = resolve_namespaces(document.root())?;
    let expected = uri_of(document.root(), &uris);
    if !matches!(expected, None | Some(MD_NAMESPACE))
        || !typed(document.root(), "MetaDataObject", expected, &uris)
        || uri_of(semantic, &uris) != expected
    {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "external descriptor namespace disagrees with its envelope",
        ));
    }
    let properties = elements(semantic)
        .find(|element| typed(element, "Properties", expected, &uris))
        .ok_or(MetadataDecodeError::Missing("Properties"))?;
    let name = elements(properties)
        .find(|element| typed(element, "Name", expected, &uris))
        .ok_or(MetadataDecodeError::Missing("Name"))?;
    let name = local_name(name, policy)?;
    let stem = relative
        .strip_suffix(".xml")
        .ok_or(MetadataDecodeError::InvalidEnvelope(
            "external descriptor suffix is not canonical",
        ))?;
    if stem.rsplit('/').next() != Some(name.as_str())
        || (kind == root::KIND && stem != format!("{}/{name}", root::COLLECTION))
    {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "external descriptor local name disagrees with its file path",
        ));
    }
    let mut children = Vec::new();
    if let Some(container) =
        elements(semantic).find(|element| typed(element, "ChildObjects", expected, &uris))
    {
        for element in elements(container) {
            if uri_of(element, &uris) != expected {
                continue;
            }
            let member_kind = element.name().local();
            let Some(collection) = child::standalone_child_collection(kind, member_kind) else {
                if child::is_child_kind(member_kind) {
                    return Err(MetadataDecodeError::InvalidEnvelope(
                        "external descriptor has a child in an invalid owner chain",
                    ));
                }
                continue;
            };
            if element
                .attributes()
                .iter()
                .any(|attribute| matches!(attribute.kind(), AttributeKind::Ordinary(_)))
            {
                return Err(MetadataDecodeError::InvalidEnvelope(
                    "external standalone member must be a bare name reference",
                ));
            }
            let member_name = local_name(element, policy)?;
            let path = format!("{stem}/{collection}/{member_name}.xml");
            if external_source_descriptor_kind(&path) != Some(member_kind) {
                return Err(MetadataDecodeError::InvalidEnvelope(
                    "external member path disagrees with schema ownership",
                ));
            }
            children.push(path);
        }
    }
    Ok(Some(ExternalSourceDescriptor {
        requires_owner: kind != root::KIND,
        children,
    }))
}
