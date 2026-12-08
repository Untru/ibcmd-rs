//! Metadata descriptor compilation and base-preserving patching for incremental
//! staging routes (`cf`, `file-infobase`, `mssql`).
//!
//! Full-property descriptor families (`CommonModule`, `Constant`, `DefinedType`,
//! `CommonCommand`, `CommandGroup`) compile directly through `ibcmd-metadata-model`
//! (single source of truth), preserving any adopted-extension header tail from
//! the active base row. Sparse header/version/recalculation updates delegate to
//! `ibcmd_metadata_blob::patch_metadata_header_blob`.

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use ibcmd_metadata_blob::{
    MetadataSourceContext, PackedCommonModuleMetadataBlob, PackedSimpleMetadataBlob, hex_sha256,
    parse_common_module_xml_properties, parse_simple_metadata_xml_properties,
    patch_metadata_header_blob,
};
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure::brace_list;
use ibcmd_schema::metadata_kind::{
    COMMAND_GROUP_KIND, COMMON_COMMAND_KIND, COMMON_MODULE_KIND, CONSTANT_KIND, DEFINED_TYPE_KIND,
};

use super::brace::{Brace, parse_row, serialize_row};
use super::common::{self, CommandGroup, CommonCommand, CommonModule, Header};
use super::types::type_pattern;
use super::xml::MetadataXml;
use super::{DescriptorContext, ObjectXml, attribute, simple};

/// Compile a `CommonModule` metadata descriptor through `ibcmd-metadata-model`
/// while verifying identity against the active base row and preserving any
/// extension-adoption tail in the `{3, ...}` header.
pub fn compile_common_module_descriptor_blob(
    base_blob: &[u8],
    xml: &[u8],
) -> Result<PackedCommonModuleMetadataBlob> {
    let properties = parse_common_module_xml_properties(xml)?;
    let base_plain =
        inflate_raw(base_blob).context("failed to inflate common module metadata blob")?;
    let base_row = parse_row(&base_plain).context("failed to parse common module metadata blob")?;
    let base_tail = extract_header_tail(&base_row, &properties.uuid)
        .ok_or_else(|| anyhow!("metadata tuple not found for {}", properties.uuid))?;

    let doc = parse_xml_with_inherited_namespaces(xml)?;
    let element = doc.object()?;
    let object = ObjectXml {
        element,
        kind: COMMON_MODULE_KIND,
        uuid: properties.uuid.clone(),
        name: properties.name.clone(),
        path: Path::new(""),
    };
    let mut tree = CommonModule::from_xml(&object)?.to_brace();
    common::crlf_strings(&mut tree);
    apply_header_tail(&mut tree, &properties.uuid, &base_tail);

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
    let base_tail = extract_header_tail(&base_row, &properties.uuid)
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

    let cached_context =
        match source {
            Some(src) => Some(src.cached_descriptor_context(|| {
                DescriptorContext::from_source_context(src, version)
            })?),
            None => None,
        };
    let fresh_context;
    let context: &DescriptorContext = match cached_context.as_deref() {
        Some(ctx) if ctx.version == version => ctx,
        Some(_) => {
            fresh_context = DescriptorContext::from_source_context(
                source.expect("source present when cached_context is Some"),
                version,
            )?;
            &fresh_context
        }
        None => {
            fresh_context = DescriptorContext::standalone(version);
            &fresh_context
        }
    };

    let mut tree = if kind == COMMAND_GROUP_KIND {
        CommandGroup::from_xml(&object, context)?.to_brace()
    } else if kind == COMMON_COMMAND_KIND {
        CommonCommand::from_xml(&object, context)?.to_brace()
    } else if kind == DEFINED_TYPE_KIND {
        compile_defined_type_with_base(&object, &base_row, context)?
    } else {
        compile_constant_with_base(&object, &base_row, context)?
    };

    common::crlf_strings(&mut tree);
    apply_header_tail(&mut tree, &properties.uuid, &base_tail);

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

fn compile_defined_type_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    if simple::generated_ids(object.element, DEFINED_TYPE_KIND).is_ok() {
        return simple::compile(object, context);
    }
    let inner = base_row
        .as_list()
        .and_then(|items| items.get(1))
        .and_then(Brace::as_list)
        .filter(|fields| fields.len() >= 5)
        .ok_or_else(|| anyhow!("defined type base row has an unsupported layout"))?;
    let props = object.properties()?;
    Ok(brace_list![
        Brace::num(1),
        brace_list![
            inner[0].clone(),
            inner[1].clone(),
            inner[2].clone(),
            Header::of(object)?.to_brace(),
            type_pattern(props.child("Type"), context)?,
        ],
        Brace::num(0),
    ])
}

fn compile_constant_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    if object.element.child("InternalInfo").is_some()
        && let Ok(compiled) = simple::compile(object, context)
    {
        return Ok(compiled);
    }
    let mut row = base_row.clone();
    let props = object.properties()?;
    let header = Header::of(object)?.to_brace();
    let pattern = type_pattern(props.child("Type"), context)?;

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
        patch_typed_header(&mut outer[1], &object.uuid, &header, &pattern),
        "constant typed object header not found for {}",
        object.uuid
    );
    Ok(row)
}

fn patch_typed_header(node: &mut Brace, uuid: &str, header: &Brace, pattern: &Brace) -> bool {
    let Some(items) = node.as_list_mut() else {
        return false;
    };
    if items.len() >= 3 && items[0].as_atom() == Some("2") && header_matches_uuid(&items[1], uuid) {
        items[1] = header.clone();
        items[2] = pattern.clone();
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

fn header_matches_uuid(node: &Brace, uuid: &str) -> bool {
    let Some(items) = node.as_list() else {
        return false;
    };
    if items.len() < 5 || items[0].as_atom() != Some("3") {
        return false;
    }
    let Some(id_tuple) = items[1].as_list() else {
        return false;
    };
    id_tuple.len() == 3
        && id_tuple[0].as_atom() == Some("1")
        && id_tuple[1].as_atom() == Some("0")
        && id_tuple[2]
            .as_atom()
            .is_some_and(|atom| atom.eq_ignore_ascii_case(uuid))
}

fn extract_header_tail(node: &Brace, uuid: &str) -> Option<Vec<Brace>> {
    if header_matches_uuid(node, uuid) {
        let items = node.as_list()?;
        return Some(items.get(5..).unwrap_or_default().to_vec());
    }
    let items = node.as_list()?;
    for child in items {
        if let Some(tail) = extract_header_tail(child, uuid) {
            return Some(tail);
        }
    }
    None
}

fn apply_header_tail(node: &mut Brace, uuid: &str, tail: &[Brace]) -> bool {
    if header_matches_uuid(node, uuid) {
        if let Some(items) = node.as_list_mut()
            && !tail.is_empty()
        {
            items.truncate(5);
            items.extend(tail.iter().cloned());
        }
        return true;
    }
    let Some(items) = node.as_list_mut() else {
        return false;
    };
    for child in items {
        if apply_header_tail(child, uuid, tail) {
            return true;
        }
    }
    false
}
