//! Shared projections from canonical IR objects to the legacy model facts
//! consumed by descriptor, export and service-cache boundaries.
//!
//! The wire codecs live in `ibcmd-ir`; this module is the single place that
//! turns an `IrObject` into the `Header`/`Localized`/`Picture`/enum-code
//! shapes the remaining model families and bootstrap caches still use.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_format_schema::{FieldId, ValueMap};
use ibcmd_ir::ir::{IrObject, IrValue, PictureIr};
use ibcmd_restructure::brace::Brace;

use super::DescriptorContext;
use super::common::{Header, Localized};
use super::xml::Element;

/// Text value of a field, or the empty string when absent.
pub fn text(object: &IrObject, field: FieldId) -> String {
    object
        .get(field)
        .and_then(IrValue::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Localized value of a field, or an empty list when absent.
pub fn localized(object: &IrObject, field: FieldId) -> Localized {
    object
        .get(field)
        .and_then(IrValue::as_localized)
        .unwrap_or(&[])
        .to_vec()
}

/// Boolean value of a field, or `default` when absent.
pub fn bool_or_default(object: &IrObject, field: FieldId, default: bool) -> bool {
    object
        .get(field)
        .and_then(IrValue::as_bool)
        .unwrap_or(default)
}

/// Non-empty reference text of a field, trimmed.
pub fn reference(object: &IrObject, field: FieldId) -> Option<String> {
    match object.get(field) {
        Some(IrValue::Ref(reference)) => Some(reference.trim().to_owned()),
        _ => None,
    }
}

/// Metadata header facts of an IR object.
pub fn header(object: &IrObject) -> Header {
    Header {
        uuid: object.uuid.clone(),
        name: text(object, ibcmd_format_schema::md_object::F_NAME),
        synonym: localized(object, ibcmd_format_schema::md_object::F_SYNONYM),
        comment: text(object, ibcmd_format_schema::md_object::F_COMMENT),
    }
}

/// Numeric brace code of an IR enum field.
pub fn enum_code(
    object: &IrObject,
    field: FieldId,
    map: ValueMap,
    owner: &str,
    what: &str,
) -> Result<i64> {
    let Some(IrValue::Enum(Some(value))) = object.get(field) else {
        bail!("{owner} {what} is missing");
    };
    let entry = map
        .from_xml(Some(value))
        .with_context(|| format!("unsupported {what} `{value}`"))?;
    entry
        .brace
        .parse::<i64>()
        .map_err(|_| anyhow::anyhow!("unsupported {what} code `{}`", entry.brace))
}

/// Canonical picture value of an IR field, or an empty picture when absent.
pub fn picture(object: &IrObject, field: FieldId) -> Result<PictureIr> {
    match object.get(field) {
        Some(IrValue::Picture(picture)) => Ok(picture.clone()),
        Some(other) => bail!("unexpected picture value {other:?}"),
        None => Ok(PictureIr::Empty),
    }
}

/// Decodes a legacy XML `<Picture>` element through the shared picture codec.
pub(crate) fn picture_from_xml(element: Option<&Element>) -> Result<PictureIr> {
    let Some(element) = element else {
        return Ok(PictureIr::Empty);
    };
    let node = super::xml_node_from_element(element);
    ibcmd_ir::picture_codec::decode_designer_xml(&node)
}

/// Renders a canonical picture into a legacy XML `<Picture>` element.
pub(crate) fn picture_to_xml(picture: &PictureIr) -> Element {
    super::element_from_xml_node(&ibcmd_ir::picture_codec::encode_designer_xml(picture))
}

/// Decodes a brace picture record with the export name index.
pub(crate) fn picture_from_brace(
    node: &Brace,
    names: &super::export::NameIndex,
) -> Result<PictureIr> {
    let resolver = super::ExportResolver(names);
    ibcmd_ir::picture_codec::decode_brace(node, &resolver, "picture")
}

/// Encodes a canonical picture to the current brace revision using the
/// compile-time metadata index for name resolution.
pub(crate) fn picture_brace_for_context(
    picture: &PictureIr,
    context: &DescriptorContext,
) -> Result<Brace> {
    let resolver = super::ContextResolver(context);
    ibcmd_ir::picture_codec::encode_brace(picture, &resolver, "picture")
}

/// Resolves `CommonPicture.*` references to their stored UUID form for
/// descriptor and service-cache brace output, and validates explicit UUIDs.
pub fn resolve_picture_for_storage(
    picture: &PictureIr,
    context: &DescriptorContext,
) -> Result<PictureIr> {
    let resolved = match picture {
        PictureIr::Empty => PictureIr::Empty,
        PictureIr::Ref {
            reference,
            load_transparent,
            pixel,
        } => {
            let reference =
                if reference.starts_with(ibcmd_format_schema::pictures::COMMON_PICTURE_PREFIX) {
                    let uuid = context
                        .index
                        .uuid_of(reference)
                        .with_context(|| format!("unknown picture {reference:?}"))?;
                    format!(
                        "{}{}",
                        ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX,
                        uuid.to_ascii_lowercase()
                    )
                } else if let Some(uuid) = reference.strip_prefix(
                    ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX,
                ) {
                    format!(
                        "{}{}",
                        ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX,
                        uuid.to_ascii_lowercase()
                    )
                } else {
                    reference.clone()
                };
            PictureIr::Ref {
                reference,
                load_transparent: *load_transparent,
                pixel: *pixel,
            }
        }
    };
    validate_picture_identity(&resolved)?;
    Ok(resolved)
}

/// Validate the spelling of an explicit picture UUID.
pub fn validate_picture_identity(picture: &PictureIr) -> Result<()> {
    if let PictureIr::Ref { reference, .. } = picture
        && let Some(id) = reference
            .strip_prefix(ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX)
    {
        let uuid = uuid::Uuid::parse_str(id).context("invalid picture UUID")?;
        ensure!(
            uuid.hyphenated().to_string() == id.to_ascii_lowercase() && !uuid.is_nil(),
            "invalid picture UUID"
        );
    }
    Ok(())
}
