//! Central registry for schema-driven metadata codecs.
//!
//! Kinds that have completed migration to `ibcmd-ir` provide XML/row decoding,
//! compilation, export and name extraction through one table instead of
//! scattered `if kind == ...` branches in the metadata-model dispatchers.

use anyhow::Result;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::ir::{IrObject, MapResolver, RefResolver};

use super::brace::Brace;
use super::export::{self, ModelNames};
use super::xml::{Element, MetadataXml};
use super::{DescriptorContext, decode_metadata_element};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IrCodec {
    CommonModule,
    CommonCommand,
    CommandGroup,
}

impl IrCodec {
    pub(crate) fn object_kind(self) -> ObjectKind {
        match self {
            Self::CommonModule => ObjectKind::CommonModule,
            Self::CommonCommand => ObjectKind::CommonCommand,
            Self::CommandGroup => ObjectKind::CommandGroup,
        }
    }
}

pub(crate) fn for_kind(kind: &str) -> Option<IrCodec> {
    match kind {
        ibcmd_schema::metadata_kind::COMMON_MODULE_KIND => Some(IrCodec::CommonModule),
        ibcmd_schema::metadata_kind::COMMON_COMMAND_KIND => Some(IrCodec::CommonCommand),
        ibcmd_schema::metadata_kind::COMMAND_GROUP_KIND => Some(IrCodec::CommandGroup),
        _ => None,
    }
}

pub(crate) fn supports_names(kind: &str) -> bool {
    for_kind(kind).is_some()
}

pub(crate) fn supports_decoder(kind: &str) -> bool {
    for_kind(kind).is_some()
}

pub(crate) fn decode_element(
    codec: IrCodec,
    element: &Element,
    context: &DescriptorContext,
) -> Result<IrObject> {
    decode_metadata_element(element, codec.object_kind(), context)
}

pub(crate) fn compile_row_from_xml(
    codec: IrCodec,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Brace> {
    match codec {
        IrCodec::CommonModule => {
            let profile = super::profile_for_version(&context.version)?;
            super::compile_common_module_row(xml, profile)
        }
        IrCodec::CommonCommand => super::compile_common_command_row(xml, context),
        IrCodec::CommandGroup => super::compile_command_group_row(xml, context),
    }
}

pub(crate) fn compile_row_from_object(
    codec: IrCodec,
    object: &super::ObjectXml<'_>,
    context: &DescriptorContext,
) -> Result<Brace> {
    match codec {
        IrCodec::CommonModule => {
            let profile = super::profile_for_version(&context.version)?;
            let ir =
                super::decode_common_module_element(object.element, &context.version, profile)?;
            super::encode_common_module_row_from_ir(&ir, profile)
        }
        IrCodec::CommonCommand => super::compile_common_command_from_object(object, context),
        IrCodec::CommandGroup => super::compile_command_group_from_object(object, context),
    }
}

pub(crate) fn decode_row_ir(
    codec: IrCodec,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    match codec {
        IrCodec::CommonModule => {
            ibcmd_ir::brace_codec::decode_common_module_row(row, profile, resolver)
        }
        IrCodec::CommonCommand => {
            ibcmd_ir::brace_codec::decode_common_command_row(row, profile, resolver)
        }
        IrCodec::CommandGroup => {
            ibcmd_ir::brace_codec::decode_command_group_row(row, profile, resolver)
        }
    }
}

pub(crate) fn encode_row_ir(
    codec: IrCodec,
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    match codec {
        IrCodec::CommonModule => {
            ibcmd_ir::brace_codec::encode_common_module_row(object, profile, resolver)
        }
        IrCodec::CommonCommand => {
            ibcmd_ir::brace_codec::encode_common_command_row(object, profile, resolver)
        }
        IrCodec::CommandGroup => {
            ibcmd_ir::brace_codec::encode_command_group_row(object, profile, resolver)
        }
    }
}

pub(crate) fn encode_xml(
    codec: IrCodec,
    row: &Brace,
    profile: ProfileId,
    names: &export::NameIndex,
) -> Result<String> {
    let resolver = super::ExportResolver(names);
    let object = decode_row_ir(codec, row, profile, &resolver)?;
    ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(&object, profile, &resolver)
}

pub(crate) fn export_element(
    codec: IrCodec,
    row: &Brace,
    context: &export::ExportContext,
) -> Result<Element> {
    let profile = super::profile_for_version(&context.version)?;
    let xml = encode_xml(codec, row, profile, &context.names)?;
    let doc = MetadataXml::parse(xml.as_bytes())?;
    Ok(doc.object()?.clone())
}

pub(crate) fn names(codec: IrCodec, row: &Brace) -> Result<export::ObjectNames> {
    let object = decode_row_ir(codec, row, ProfileId::V8_3_27, &MapResolver::default())?;
    object.names()
}
