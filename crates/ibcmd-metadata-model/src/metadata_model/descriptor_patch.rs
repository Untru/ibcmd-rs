//! Metadata descriptor compilation and base-preserving patching for incremental
//! staging routes (`cf`, `file-infobase`, `mssql`).
//!
//! Full-property descriptor families (`CommonModule`, `Constant`, `DefinedType`,
//! `CommonCommand`, `CommandGroup`) compile directly through `ibcmd-metadata-model`
//! (single source of truth), preserving active-row identity/slots that partial
//! XML overlays cannot reconstruct. Sparse header/version/recalculation updates
//! delegate to `ibcmd_metadata_blob::patch_metadata_header_blob`.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_metadata_blob::{
    MetadataSourceContext, PackedCommonModuleMetadataBlob, PackedSimpleMetadataBlob, hex_sha256,
    parse_simple_metadata_xml_properties, patch_metadata_header_blob,
};
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure::brace_list;
use ibcmd_schema::metadata_kind::{
    COMMAND_GROUP_KIND, COMMON_COMMAND_KIND, CONSTANT_KIND, DEFINED_TYPE_KIND,
};

use super::brace::{Brace, parse_row, serialize_row};
use super::common::{self, Header};
use super::types::type_pattern;
use super::xml::{Element, MetadataXml};
use super::{DescriptorContext, ObjectXml, absent_on_adopted, attribute};

/// Compile a `CommonModule` metadata descriptor through `ibcmd-metadata-model`
/// while verifying identity against the active base row and preserving any
/// extension-adoption tail in the `{3, ...}` header.
pub fn compile_common_module_descriptor_blob(
    base_blob: &[u8],
    xml: &[u8],
) -> Result<PackedCommonModuleMetadataBlob> {
    let doc = parse_xml_with_inherited_namespaces(xml)?;
    let version = doc.root.attr("version").unwrap_or("2.20");
    let profile = super::profile_for_version(version)?;
    let object = super::decode_common_module_element(doc.object()?, version, profile)?;
    let properties = ibcmd_metadata_blob::common_module_properties_from_ir(&object)?;
    let base_plain =
        inflate_raw(base_blob).context("failed to inflate common module metadata blob")?;
    let base_row = parse_row(&base_plain).context("failed to parse common module metadata blob")?;
    let base_header = extract_header(&base_row, &properties.uuid)
        .ok_or_else(|| anyhow!("metadata tuple not found for {}", properties.uuid))?;

    let mut tree = super::encode_common_module_row_from_ir(&object, profile)?;
    apply_header(&mut tree, &properties.uuid, &base_header);

    let plain = serialize_row(&tree);
    let blob = deflate_raw(&plain)?;
    let output_sha256 = hex_sha256(&blob);
    Ok(PackedCommonModuleMetadataBlob {
        properties,
        blob,
        plain_bytes: plain.len(),
        output_sha256,
    })
}

/// Compile a new `CommonModule` metadata descriptor through `ibcmd-metadata-model`
/// without requiring an existing base row.
pub fn compile_new_common_module_descriptor_blob(
    xml: &[u8],
) -> Result<PackedCommonModuleMetadataBlob> {
    let doc = parse_xml_with_inherited_namespaces(xml)?;
    let version = doc.root.attr("version").unwrap_or("2.20");
    let profile = super::profile_for_version(version)?;
    let object = super::decode_common_module_element(doc.object()?, version, profile)?;
    let properties = ibcmd_metadata_blob::common_module_properties_from_ir(&object)?;
    let tree = super::encode_common_module_row_from_ir(&object, profile)?;
    let plain = serialize_row(&tree);
    let blob = deflate_raw(&plain)?;
    let output_sha256 = hex_sha256(&blob);
    Ok(PackedCommonModuleMetadataBlob {
        properties,
        blob,
        plain_bytes: plain.len(),
        output_sha256,
    })
}

/// Compile or patch a metadata descriptor row against `base_blob`.
///
/// `Constant`, `DefinedType`, `CommonCommand`, and `CommandGroup` compile
/// through `ibcmd-metadata-model`; all other families use the minimal
/// base-preserving header/version/recalculation patcher.
pub fn compile_or_patch_descriptor_blob(
    base_blob: &[u8],
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
) -> Result<PackedSimpleMetadataBlob> {
    let properties = parse_simple_metadata_xml_properties(xml)?;
    let kind = properties.kind.as_str();
    if kind != CONSTANT_KIND
        && kind != DEFINED_TYPE_KIND
        && kind != COMMON_COMMAND_KIND
        && kind != COMMAND_GROUP_KIND
    {
        return patch_metadata_header_blob(base_blob, xml);
    }

    let base_plain = inflate_raw(base_blob).context("failed to inflate metadata blob")?;
    let base_row = parse_row(&base_plain).context("failed to parse metadata blob")?;
    let base_header = extract_header(&base_row, &properties.uuid)
        .ok_or_else(|| anyhow!("metadata tuple not found for {}", properties.uuid))?;

    let doc = parse_xml_with_inherited_namespaces(xml)?;
    let element = doc.object()?;
    let version = doc.root.attr("version").unwrap_or("2.20");
    let object = ObjectXml {
        element,
        kind,
        uuid: properties.uuid.clone(),
        name: properties.name.clone(),
        path: Path::new(""),
    };

    // Fast path: compile self-contained descriptors (primitives, StdPicture,
    // platform command groups) without walking `--source-root`, so an unrelated
    // unreadable XML under the root cannot fail a self-contained edit.
    let standalone = DescriptorContext::standalone(version);
    let mut tree = match compile_kind_with_base(kind, &object, &base_row, &standalone) {
        Ok(tree) => tree,
        Err(standalone_err) => match source {
            Some(src) => {
                let cached = src.cached_descriptor_context(|| {
                    DescriptorContext::from_source_context(src, version)
                })?;
                if cached.version == version {
                    compile_kind_with_base(kind, &object, &base_row, &cached)?
                } else {
                    let fresh = DescriptorContext::from_source_context(src, version)?;
                    compile_kind_with_base(kind, &object, &base_row, &fresh)?
                }
            }
            None => return Err(standalone_err),
        },
    };

    common::crlf_strings(&mut tree);
    apply_header(&mut tree, &properties.uuid, &base_header);

    let plain = serialize_row(&tree);
    let blob = deflate_raw(&plain)?;
    let output_sha256 = hex_sha256(&blob);
    Ok(PackedSimpleMetadataBlob {
        properties,
        blob,
        plain_bytes: plain.len(),
        output_sha256,
    })
}

fn compile_kind_with_base(
    kind: &str,
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    if kind == COMMON_COMMAND_KIND {
        compile_common_command_with_base(object, base_row, context)
    } else if let Some(codec) = super::ir_codec::for_kind(kind) {
        super::ir_codec::compile_row_from_object(codec, object, context)
    } else if kind == DEFINED_TYPE_KIND {
        compile_defined_type_with_base(object, base_row, context)
    } else {
        compile_constant_with_base(object, base_row, context)
    }
}

fn is_empty_xml_element(element: Option<&Element>) -> bool {
    match element {
        None => true,
        Some(el) => el.children.is_empty() && el.text.trim().is_empty(),
    }
}

fn compile_common_command_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    use ibcmd_format_schema::common_command as layout;
    let props = object.properties()?;
    let profile = super::profile_for_version(&context.version)?;
    let resolver = super::ContextResolver(context);
    let mut ir = super::decode_common_command_element(object.element, context)?;
    if is_empty_xml_element(props.child("Picture"))
        || is_empty_xml_element(props.child("CommandParameterType"))
    {
        if let Ok(base) =
            ibcmd_ir::brace_codec::decode_common_command_row(base_row, profile, &resolver)
        {
            if is_empty_xml_element(props.child("Picture"))
                && let Some(value) = base.get(layout::F_PICTURE)
            {
                ir.set(layout::F_PICTURE, value.clone());
            }
            if is_empty_xml_element(props.child("CommandParameterType"))
                && let Some(value) = base.get(layout::F_COMMAND_PARAMETER_TYPE)
            {
                ir.set(layout::F_COMMAND_PARAMETER_TYPE, value.clone());
            }
        }
    }
    ibcmd_ir::brace_codec::encode_common_command_row(&ir, profile, &resolver)
}

fn compile_defined_type_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    let inner = base_row
        .as_list()
        .and_then(|items| items.get(1))
        .and_then(Brace::as_list)
        .filter(|fields| fields.len() >= 5)
        .ok_or_else(|| anyhow!("defined type base row has an unsupported layout"))?;
    let props = object.properties()?;
    let pattern = if is_empty_xml_element(props.child("Type")) {
        if absent_on_adopted(props, "Type") {
            inner[4].clone()
        } else {
            bail!("DefinedType metadata XML is missing Type property");
        }
    } else {
        type_pattern(props.child("Type"), context)?
    };
    Ok(brace_list![
        Brace::num(1),
        brace_list![
            inner[0].clone(),
            inner[1].clone(),
            inner[2].clone(),
            Header::of(object)?.to_brace(),
            pattern,
        ],
        Brace::num(0),
    ])
}

fn compile_constant_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    let mut row = base_row.clone();
    let props = object.properties()?;
    let header = Header::of(object)?.to_brace();
    let pattern = if is_empty_xml_element(props.child("Type")) {
        if absent_on_adopted(props, "Type") {
            None
        } else {
            bail!("Constant metadata XML is missing Type property");
        }
    } else {
        Some(type_pattern(props.child("Type"), context)?)
    };

    let outer = row
        .as_list_mut()
        .and_then(|items| items.get_mut(1))
        .and_then(Brace::as_list_mut)
        .ok_or_else(|| anyhow!("constant base row has an unsupported layout"))?;
    ensure!(
        outer.len() >= 8,
        "constant object has {} fields, expected at least 8",
        outer.len()
    );
    if props.child("UseStandardCommands").is_some() {
        outer[7] = attribute::bool_prop(props, "UseStandardCommands")?;
    }
    ensure!(
        patch_typed_header(&mut outer[1], &object.uuid, &header, pattern.as_ref()),
        "constant typed object header not found for {}",
        object.uuid
    );
    Ok(row)
}

fn patch_typed_header(
    node: &mut Brace,
    uuid: &str,
    header: &Brace,
    pattern: Option<&Brace>,
) -> bool {
    let Some(items) = node.as_list_mut() else {
        return false;
    };
    if items.len() >= 3 && items[0].as_atom() == Some("2") && find_header(&items[1], uuid).is_some()
    {
        items[1] = header.clone();
        if let Some(pattern) = pattern {
            items[2] = pattern.clone();
        }
        return true;
    }
    items
        .iter_mut()
        .any(|child| patch_typed_header(child, uuid, header, pattern))
}

fn parse_xml_with_inherited_namespaces(xml: &[u8]) -> Result<MetadataXml> {
    let mut doc = MetadataXml::parse(xml)?;
    let inherited = doc.root.namespaces.clone();
    if let Some(element) = doc.root.children.first_mut() {
        for (prefix, uri) in inherited {
            if !element.namespaces.iter().any(|(p, _)| p == &prefix) {
                element.namespaces.push((prefix, uri));
            }
        }
    }
    Ok(doc)
}

fn header_matches_uuid(header: &ibcmd_ir::md_header::MdObjectHeader, uuid: &str) -> bool {
    header.uuid.eq_ignore_ascii_case(uuid)
}

fn find_header(node: &Brace, uuid: &str) -> Option<ibcmd_ir::md_header::MdObjectHeader> {
    if let Ok(header) = ibcmd_ir::md_header::MdObjectHeader::decode(node)
        && header_matches_uuid(&header, uuid)
    {
        return Some(header);
    }
    let items = node.as_list()?;
    items.iter().find_map(|child| find_header(child, uuid))
}

fn replace_header(
    node: &mut Brace,
    uuid: &str,
    update: &mut dyn FnMut(&mut ibcmd_ir::md_header::MdObjectHeader),
) -> bool {
    if let Ok(mut header) = ibcmd_ir::md_header::MdObjectHeader::decode(node)
        && header_matches_uuid(&header, uuid)
    {
        update(&mut header);
        if let Ok(encoded) = header.encode() {
            *node = encoded;
            return true;
        }
        return false;
    }
    let Some(items) = node.as_list_mut() else {
        return false;
    };
    items
        .iter_mut()
        .any(|child| replace_header(child, uuid, update))
}

fn extract_header(node: &Brace, uuid: &str) -> Option<ibcmd_ir::md_header::MdObjectHeader> {
    find_header(node, uuid)
}

fn apply_header(node: &mut Brace, uuid: &str, base: &ibcmd_ir::md_header::MdObjectHeader) -> bool {
    replace_header(node, uuid, &mut |header| {
        header.belonging = base.belonging;
        header.extended_configuration_object = base.extended_configuration_object.clone();
        header.property_states = base.property_states.clone();
        header.added_values = base.added_values.clone();
    })
}
