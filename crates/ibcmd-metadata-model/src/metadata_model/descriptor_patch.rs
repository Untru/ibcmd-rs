//! Metadata descriptor compilation and base-preserving patching for incremental
//! staging routes (`cf`, `file-infobase`, `mssql`).
//!
//! Full-property descriptor families (`CommonModule`, `Constant`, `DefinedType`,
//! `CommonCommand`, `CommandGroup`) compile directly through `ibcmd-metadata-model`
//! (single source of truth), preserving active-row identity/slots that partial
//! XML overlays cannot reconstruct. Sparse header/version/recalculation updates
//! delegate to `ibcmd_metadata_blob::patch_metadata_header_blob`.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_metadata_blob::{
    MetadataSourceContext, PackedCommonModuleMetadataBlob, PackedSimpleMetadataBlob, hex_sha256,
    parse_simple_metadata_xml_properties, patch_metadata_header_blob,
};
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_schema::metadata_kind::{
    COMMAND_GROUP_KIND, COMMON_COMMAND_KIND, CONSTANT_KIND, DEFINED_TYPE_KIND,
};

use super::brace::{Brace, parse_row, serialize_row};
use super::common;
use super::xml::{Element, MetadataXml};
use super::{DescriptorContext, ObjectXml, absent_on_adopted};

/// Compile a `CommonModule` metadata descriptor through `ibcmd-metadata-model`
/// while verifying identity against the active base row and preserving any
/// extension-adoption tail in the metadata header.
pub fn compile_common_module_descriptor_blob(
    base_blob: &[u8],
    xml: &[u8],
) -> Result<PackedCommonModuleMetadataBlob> {
    let doc = parse_xml_with_inherited_namespaces(xml)?;
    let version = doc.root.attr("version").unwrap_or("2.20");
    let profile = super::profile_for_version(version)?;
    let element = doc.object()?;
    let object = super::decode_common_module_element(element, version, profile)?;
    let properties = ibcmd_metadata_blob::common_module_properties_from_ir(&object)?;
    let base_plain =
        inflate_raw(base_blob).context("failed to inflate common module metadata blob")?;
    let base_row = parse_row(&base_plain).context("failed to parse common module metadata blob")?;
    let base_header = extract_header(&base_row, &properties.uuid)
        .ok_or_else(|| anyhow!("metadata tuple not found for {}", properties.uuid))?;

    let mut tree = super::encode_common_module_row_from_ir(&object, profile)?;
    apply_header(&mut tree, &properties.uuid, &base_header, element)?;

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
/// base-preserving patcher, including explicit catalog owner scalars.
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
    let declared = doc.version();
    let version = declared.unwrap_or("2.20");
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
    let compile = |context: &DescriptorContext| {
        compile_kind_with_base(&object, &base_row, context, declared.is_some())
    };
    let mut tree = match compile(&standalone) {
        Ok(tree) => tree,
        Err(standalone_err) => match source {
            Some(src) => {
                let cached = src.cached_descriptor_context(|| {
                    DescriptorContext::from_source_context(src, version)
                })?;
                if cached.version == version {
                    compile(&cached)?
                } else {
                    let fresh = DescriptorContext::from_source_context(src, version)?;
                    compile(&fresh)?
                }
            }
            None => return Err(standalone_err),
        },
    };

    common::crlf_strings(&mut tree);
    apply_header(&mut tree, &properties.uuid, &base_header, element)?;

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
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
    declared_version: bool,
) -> Result<Brace> {
    let kind = object.kind;
    if kind == COMMON_COMMAND_KIND {
        compile_common_command_with_base(object, base_row, context)
    } else if kind == DEFINED_TYPE_KIND {
        compile_defined_type_with_base(object, base_row, context)
    } else if kind == CONSTANT_KIND {
        compile_constant_with_base(object, base_row, context, declared_version)
    } else if let Some(codec) = super::ir_codec::for_kind(kind) {
        super::ir_codec::compile_row_from_object(codec, object, context)
    } else {
        bail!("unsupported base-preserving metadata kind {kind}")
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
    if (is_empty_xml_element(props.child("Picture"))
        || is_empty_xml_element(props.child("CommandParameterType")))
        && let Ok(base) =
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
    ibcmd_ir::brace_codec::encode_common_command_row(&ir, profile, &resolver)
}

fn compile_defined_type_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
) -> Result<Brace> {
    use ibcmd_format_schema::defined_type as dt;
    let profile = super::profile_for_version(&context.version)?;
    let resolver = super::ContextResolver(context);
    let base_ir = ibcmd_ir::brace_codec::decode_defined_type_row(
        base_row,
        profile,
        &super::ir_codec::RawUnresolvedResolver,
    )
    .context("defined type base row has an unsupported layout")?;
    let props = object.properties()?;
    let mut ir = ibcmd_ir::xml_codec::decode_xml_patch(
        &super::xml_node_from_element(object.element),
        &base_ir,
        profile,
        &resolver,
    )?;
    if is_empty_xml_element(props.child("Type")) {
        if absent_on_adopted(props, "Type") {
            if let Some(base_type) = base_ir.get(dt::F_TYPE) {
                ir.set(dt::F_TYPE, base_type.clone());
            }
        } else {
            bail!("DefinedType metadata XML is missing Type property");
        }
    }
    ibcmd_ir::brace_codec::encode_defined_type_row(&ir, profile, &resolver)
}

fn compile_constant_with_base(
    object: &ObjectXml<'_>,
    base_row: &Brace,
    context: &DescriptorContext,
    declared_version: bool,
) -> Result<Brace> {
    use ibcmd_format_schema::{basic_feature as bf, constant as c, md_object};
    let profile = super::profile_for_version(&context.version)?;
    let resolver = super::ContextResolver(context);
    let mut base_ir = ibcmd_ir::brace_codec::decode_constant_row(
        base_row,
        profile,
        &super::ir_codec::RawUnresolvedResolver,
    )
    .context("constant base row has an unsupported layout")?;
    let slot11 = base_row
        .as_list()
        .and_then(|root| root.get(1))
        .and_then(Brace::as_list)
        .and_then(|fields| fields.get(c::UNREPRESENTED_SLOT))
        .cloned();
    let props = object.properties()?;
    let patch_ir = ibcmd_ir::xml_codec::decode_xml_patch(
        &super::xml_node_from_element(object.element),
        &base_ir,
        profile,
        &resolver,
    )?;
    if is_empty_xml_element(props.child("Type")) {
        if !absent_on_adopted(props, "Type") {
            bail!("Constant metadata XML is missing Type property");
        }
    } else if let Some(new_type) = patch_ir.get(bf::F_TYPE) {
        base_ir.set(bf::F_TYPE, new_type.clone());
    }
    for header_field in [
        md_object::F_NAME,
        md_object::F_SYNONYM,
        md_object::F_COMMENT,
        md_object::F_OBJECT_BELONGING,
        md_object::F_EXTENDED_OBJECT,
        md_object::F_ACTION_ON_CONFIGURATION_OBJECT_MISSING,
    ] {
        if let Some(value) = patch_ir.get(header_field) {
            base_ir.set(header_field, value.clone());
        }
    }
    use ibcmd_format_schema::{ObjectKind, ResolvedSchema};
    use ibcmd_ir::md_header::ObjectBelonging;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Constant, profile);
    let ordinary = base_ir
        .header
        .as_ref()
        .is_some_and(|h| h.belonging == ObjectBelonging::Native)
        && patch_ir
            .header
            .as_ref()
            .is_none_or(|h| h.belonging == ObjectBelonging::Native);
    for field in schema.direct_scalars() {
        if (ordinary || field.id == c::F_USE_STANDARD_COMMANDS)
            && props.explicit_scalar(field.xml.tag)?.is_some()
        {
            let value = patch_ir
                .get(field.id)
                .with_context(|| format!("missing Constant.{}", field.xml.tag))?;
            // Only UseStandardCommands predates profile-bound scalar edits.
            if field.id != c::F_USE_STANDARD_COMMANDS
                && (!declared_version || !profile.supports_stored_scalar_edits())
                && base_ir.get(field.id) != Some(value)
            {
                bail!(
                    "missing or unsupported XML profile for Constant.{} edit",
                    field.xml.tag
                );
            }
            base_ir.set(field.id, value.clone());
        }
    }
    ibcmd_ir::brace_codec::encode_constant_row_with_slot11(&base_ir, profile, &resolver, slot11)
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
) -> Result<bool> {
    use ibcmd_format_schema::md_object::{ActionOnConfigurationObjectMissing, MdHeaderRevision};

    if let Ok((revision, mut header)) =
        ibcmd_ir::md_header::MdObjectHeader::decode_with_revision(node)
        && header_matches_uuid(&header, uuid)
    {
        update(&mut header);
        // Unlike a full export, a patch must preserve the active adoption tail.
        if revision != MdHeaderRevision::V4
            && (!header.manual_check_properties.is_empty()
                || header.action_on_configuration_object_missing
                    != ActionOnConfigurationObjectMissing::Auto)
        {
            bail!(
                "metadata header V{} cannot preserve CheckedManual or ActionOnConfigurationObjectMissing for {uuid}",
                revision.tag()
            );
        }
        *node = header.encode_to(revision)?;
        return Ok(true);
    }
    if let Some(items) = node.as_list_mut() {
        for child in items {
            if replace_header(child, uuid, update)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn extract_header(node: &Brace, uuid: &str) -> Option<ibcmd_ir::md_header::MdObjectHeader> {
    find_header(node, uuid)
}

fn apply_header(
    node: &mut Brace,
    uuid: &str,
    base: &ibcmd_ir::md_header::MdObjectHeader,
    element: &Element,
) -> Result<()> {
    use ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_FIELD;

    let action = element
        .child("Properties")
        .and_then(|props| props.child(ACTION_ON_CONFIGURATION_OBJECT_MISSING_FIELD.xml.tag));
    let replaced = replace_header(node, uuid, &mut |header| {
        header.belonging = base.belonging;
        header.extended_configuration_object = base.extended_configuration_object.clone();
        header.property_states = base.property_states.clone();
        header.added_values = base.added_values.clone();
        header.manual_check_properties = base.manual_check_properties.clone();
        if action.is_none() {
            header.action_on_configuration_object_missing =
                base.action_on_configuration_object_missing;
        }
    })?;
    if !replaced {
        bail!("compiled metadata tuple not found for {uuid}");
    }
    Ok(())
}
