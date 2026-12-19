//! Central registry for schema-driven metadata codecs.
//!
//! Kinds that have completed migration to `ibcmd-ir` provide XML/row decoding,
//! compilation, export and name extraction through one table instead of
//! scattered `if kind == ...` branches in the metadata-model dispatchers.

use std::borrow::Cow;

use anyhow::Result;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::ir::{DbWriteCompat, InvalidWireValue, IrObject, RefResolver};

use super::brace::Brace;
use super::export::values::UnsupportedDescriptorValue;
use super::export::{self, ModelNames};
use super::objects::parts::{Compat, compatibility, restore_crlf};
use super::xml::{Element, MetadataXml};
use super::{ContextResolver, DescriptorContext, decode_metadata_element};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IrCodec {
    CommonModule,
    CommonCommand,
    CommandGroup,
    Subsystem,
    XDTOPackage,
    WebService,
    HTTPService,
    WSReference,
    IntegrationService,
    Bot,
    WebSocketClient,
    Catalog,
    Document,
    Constant,
    DefinedType,
    SessionParameter,
    CommonAttribute,
    FunctionalOption,
    FunctionalOptionsParameter,
    EventSubscription,
    ScheduledJob,
    DocumentNumerator,
    Sequence,
    FilterCriterion,
    SettingsStorage,
}

impl IrCodec {
    pub(crate) fn object_kind(self) -> ObjectKind {
        match self {
            Self::CommonModule => ObjectKind::CommonModule,
            Self::CommonCommand => ObjectKind::CommonCommand,
            Self::CommandGroup => ObjectKind::CommandGroup,
            Self::Subsystem => ObjectKind::Subsystem,
            Self::XDTOPackage => ObjectKind::XDTOPackage,
            Self::WebService => ObjectKind::WebService,
            Self::HTTPService => ObjectKind::HTTPService,
            Self::WSReference => ObjectKind::WSReference,
            Self::IntegrationService => ObjectKind::IntegrationService,
            Self::Bot => ObjectKind::Bot,
            Self::WebSocketClient => ObjectKind::WebSocketClient,
            Self::Catalog => ObjectKind::Catalog,
            Self::Document => ObjectKind::Document,
            Self::Constant => ObjectKind::Constant,
            Self::DefinedType => ObjectKind::DefinedType,
            Self::SessionParameter => ObjectKind::SessionParameter,
            Self::CommonAttribute => ObjectKind::CommonAttribute,
            Self::FunctionalOption => ObjectKind::FunctionalOption,
            Self::FunctionalOptionsParameter => ObjectKind::FunctionalOptionsParameter,
            Self::EventSubscription => ObjectKind::EventSubscription,
            Self::ScheduledJob => ObjectKind::ScheduledJob,
            Self::DocumentNumerator => ObjectKind::DocumentNumerator,
            Self::Sequence => ObjectKind::Sequence,
            Self::FilterCriterion => ObjectKind::FilterCriterion,
            Self::SettingsStorage => ObjectKind::SettingsStorage,
        }
    }
}

pub(crate) fn for_kind(kind: &str) -> Option<IrCodec> {
    match kind {
        ibcmd_schema::metadata_kind::COMMON_MODULE_KIND => Some(IrCodec::CommonModule),
        ibcmd_schema::metadata_kind::COMMON_COMMAND_KIND => Some(IrCodec::CommonCommand),
        ibcmd_schema::metadata_kind::COMMAND_GROUP_KIND => Some(IrCodec::CommandGroup),
        ibcmd_format_schema::subsystem::KIND => Some(IrCodec::Subsystem),
        ibcmd_format_schema::xdto_package::KIND => Some(IrCodec::XDTOPackage),
        ibcmd_format_schema::web_service::KIND => Some(IrCodec::WebService),
        ibcmd_format_schema::http_service::KIND => Some(IrCodec::HTTPService),
        ibcmd_format_schema::ws_reference::KIND => Some(IrCodec::WSReference),
        ibcmd_format_schema::integration_service::KIND => Some(IrCodec::IntegrationService),
        ibcmd_format_schema::bot::KIND => Some(IrCodec::Bot),
        ibcmd_format_schema::websocket_client::KIND => Some(IrCodec::WebSocketClient),
        ibcmd_schema::metadata_kind::CATALOG_KIND => Some(IrCodec::Catalog),
        ibcmd_schema::metadata_kind::DOCUMENT_KIND => Some(IrCodec::Document),
        ibcmd_schema::metadata_kind::CONSTANT_KIND => Some(IrCodec::Constant),
        ibcmd_schema::metadata_kind::DEFINED_TYPE_KIND => Some(IrCodec::DefinedType),
        ibcmd_format_schema::session_parameter::KIND => Some(IrCodec::SessionParameter),
        ibcmd_format_schema::common_attribute::KIND => Some(IrCodec::CommonAttribute),
        ibcmd_format_schema::functional_option::KIND => Some(IrCodec::FunctionalOption),
        ibcmd_format_schema::functional_options_parameter::KIND => {
            Some(IrCodec::FunctionalOptionsParameter)
        }
        ibcmd_format_schema::event_subscription::KIND => Some(IrCodec::EventSubscription),
        ibcmd_schema::metadata_kind::SCHEDULED_JOB_KIND => Some(IrCodec::ScheduledJob),
        ibcmd_format_schema::document_numerator::KIND => Some(IrCodec::DocumentNumerator),
        ibcmd_format_schema::sequence::KIND => Some(IrCodec::Sequence),
        ibcmd_schema::metadata_kind::FILTER_CRITERION_KIND => Some(IrCodec::FilterCriterion),
        ibcmd_format_schema::settings_storage::KIND => Some(IrCodec::SettingsStorage),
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

fn db_write_compat(kind: &str, context: &DescriptorContext, writer_layout: bool) -> DbWriteCompat {
    let mut compat = compatibility(context).for_descriptor(kind);
    if writer_layout {
        let [major, minor, patch] = context.platform().release();
        compat = compat.max(Compat(major, minor, patch));
    }
    if compat >= Compat(8, 3, 27) {
        DbWriteCompat::Modern8_3_27
    } else {
        DbWriteCompat::Legacy8_3_24
    }
}

fn map_wire_error(error: anyhow::Error) -> anyhow::Error {
    if let Some(invalid) = error.downcast_ref::<InvalidWireValue>() {
        return match invalid {
            InvalidWireValue::Boolean(v) => UnsupportedDescriptorValue::Boolean(v.clone()).into(),
            InvalidWireValue::Enumeration(c) => UnsupportedDescriptorValue::Enumeration(*c).into(),
            InvalidWireValue::NonNumericEnumeration(v) => {
                UnsupportedDescriptorValue::NonNumericEnumeration(v.clone()).into()
            }
        };
    }
    error
}

pub(crate) fn compile_row_from_xml(
    codec: IrCodec,
    xml: &[u8],
    context: &DescriptorContext,
    writer_layout: bool,
) -> Result<Brace> {
    if codec == IrCodec::WebSocketClient {
        let document = ibcmd_xml::XmlReader::from_slice(xml)?;
        ibcmd_xml::metadata::validate_websocket_client_headers_namespaces(&document)?;
    }
    let profile = super::profile_for_version(&context.version)?;
    let resolver = ContextResolver(context);
    let kind = codec.object_kind();
    let object = ibcmd_ir::xml_codec::decode_metadata_xml_with_resolver(
        xml, kind, profile, true, &resolver,
    )?;
    let mut row = match codec {
        IrCodec::Catalog | IrCodec::Document => {
            let compat = db_write_compat(kind.xml_name(), context, writer_layout);
            encode_db_row(codec, &object, profile, compat, &resolver)?
        }
        _ => encode_row_ir(codec, &object, profile, &resolver)?,
    };
    if matches!(codec, IrCodec::Catalog | IrCodec::Document) {
        restore_crlf(&mut row);
    } else {
        super::common::crlf_strings(&mut row);
    }
    Ok(row)
}

pub(crate) fn compile_row_from_object(
    codec: IrCodec,
    object: &super::ObjectXml<'_>,
    context: &DescriptorContext,
) -> Result<Brace> {
    let profile = super::profile_for_version(&context.version)?;
    let resolver = ContextResolver(context);
    let ir = decode_element(codec, object.element, context)?;
    let mut row = match codec {
        IrCodec::Catalog | IrCodec::Document => {
            let compat = db_write_compat(object.kind, context, false);
            encode_db_row(codec, &ir, profile, compat, &resolver)?
        }
        _ => encode_row_ir(codec, &ir, profile, &resolver)?,
    };
    if matches!(codec, IrCodec::Catalog | IrCodec::Document) {
        restore_crlf(&mut row);
    } else {
        super::common::crlf_strings(&mut row);
    }
    Ok(row)
}

fn encode_db_row(
    codec: IrCodec,
    object: &IrObject,
    profile: ProfileId,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    match codec {
        IrCodec::Catalog => {
            ibcmd_ir::brace_codec::encode_catalog_row(object, profile, compat, resolver)
        }
        IrCodec::Document => {
            ibcmd_ir::brace_codec::encode_document_row(object, profile, compat, resolver)
        }
        _ => unreachable!(),
    }
}

/// Projects measured 8.5.4 rev-4 md headers (`{4, ..., 0, 3}`) inside a row
/// down to canonical V3 (`{3, ...}`) before decoding through `ibcmd-ir`.
fn normalize_854_headers(node: &Brace) -> Cow<'_, Brace> {
    use ibcmd_schema::metadata_record_upgrades::file_854 as layout;
    let Brace::List(items) = node else {
        return Cow::Borrowed(node);
    };
    if items.first() == Some(&Brace::num(layout::NEW_HEADER_REVISION))
        && export::values::header_layout(items)
    {
        let mut v3 = items[..layout::HEADER_MEMBERS].to_vec();
        v3[0] = Brace::num(layout::HEADER_REVISION);
        return Cow::Owned(Brace::List(v3));
    }
    let mut changed = false;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match normalize_854_headers(item) {
            Cow::Borrowed(same) => out.push(same.clone()),
            Cow::Owned(updated) => {
                changed = true;
                out.push(updated);
            }
        }
    }
    if changed {
        Cow::Owned(Brace::List(out))
    } else {
        Cow::Borrowed(node)
    }
}

pub(crate) fn decode_row_ir(
    codec: IrCodec,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let normalized = normalize_854_headers(row);
    let row = normalized.as_ref();
    let result = match codec {
        IrCodec::CommonModule => {
            ibcmd_ir::brace_codec::decode_common_module_row(row, profile, resolver)
        }
        IrCodec::CommonCommand => {
            ibcmd_ir::brace_codec::decode_common_command_row(row, profile, resolver)
        }
        IrCodec::CommandGroup => {
            ibcmd_ir::brace_codec::decode_command_group_row(row, profile, resolver)
        }
        IrCodec::Subsystem => ibcmd_ir::brace_codec::decode_subsystem_row(row, profile, resolver),
        IrCodec::XDTOPackage => {
            ibcmd_ir::brace_codec::decode_xdto_package_row(row, profile, resolver)
        }
        IrCodec::WebService => {
            ibcmd_ir::brace_codec::decode_web_service_row(row, profile, resolver)
        }
        IrCodec::HTTPService => {
            ibcmd_ir::brace_codec::decode_http_service_row(row, profile, resolver)
        }
        IrCodec::WSReference => {
            ibcmd_ir::brace_codec::decode_ws_reference_row(row, profile, resolver)
        }
        IrCodec::IntegrationService => {
            ibcmd_ir::brace_codec::decode_integration_service_row(row, profile, resolver)
        }
        IrCodec::Bot => ibcmd_ir::brace_codec::decode_bot_row(row, profile, resolver),
        IrCodec::WebSocketClient => {
            ibcmd_ir::brace_codec::decode_websocket_client_row(row, profile, resolver)
        }
        IrCodec::Catalog => ibcmd_ir::brace_codec::decode_catalog_row(row, profile, resolver),
        IrCodec::Document => ibcmd_ir::brace_codec::decode_document_row(row, profile, resolver),
        IrCodec::Constant => ibcmd_ir::brace_codec::decode_constant_row(row, profile, resolver),
        IrCodec::DefinedType => {
            ibcmd_ir::brace_codec::decode_defined_type_row(row, profile, resolver)
        }
        IrCodec::SessionParameter => {
            ibcmd_ir::brace_codec::decode_session_parameter_row(row, profile, resolver)
        }
        IrCodec::CommonAttribute => {
            ibcmd_ir::brace_codec::decode_common_attribute_row(row, profile, resolver)
        }
        IrCodec::FunctionalOption => {
            ibcmd_ir::brace_codec::decode_functional_option_row(row, profile, resolver)
        }
        IrCodec::FunctionalOptionsParameter => {
            ibcmd_ir::brace_codec::decode_functional_options_parameter_row(row, profile, resolver)
        }
        IrCodec::EventSubscription => {
            ibcmd_ir::brace_codec::decode_event_subscription_row(row, profile, resolver)
        }
        IrCodec::ScheduledJob => {
            ibcmd_ir::brace_codec::decode_scheduled_job_row(row, profile, resolver)
        }
        IrCodec::DocumentNumerator => {
            ibcmd_ir::brace_codec::decode_document_numerator_row(row, profile, resolver)
        }
        IrCodec::Sequence => ibcmd_ir::brace_codec::decode_sequence_row(row, profile, resolver),
        IrCodec::FilterCriterion => {
            ibcmd_ir::brace_codec::decode_filter_criterion_row(row, profile, resolver)
        }
        IrCodec::SettingsStorage => {
            ibcmd_ir::brace_codec::decode_settings_storage_row(row, profile, resolver)
        }
    };
    result.map_err(map_wire_error)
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
        IrCodec::Constant => ibcmd_ir::brace_codec::encode_constant_row(object, profile, resolver),
        IrCodec::DefinedType => {
            ibcmd_ir::brace_codec::encode_defined_type_row(object, profile, resolver)
        }
        IrCodec::SessionParameter => {
            ibcmd_ir::brace_codec::encode_session_parameter_row(object, profile, resolver)
        }
        IrCodec::CommonAttribute => {
            ibcmd_ir::brace_codec::encode_common_attribute_row(object, profile, resolver)
        }
        IrCodec::FunctionalOption => {
            ibcmd_ir::brace_codec::encode_functional_option_row(object, profile, resolver)
        }
        IrCodec::FunctionalOptionsParameter => {
            ibcmd_ir::brace_codec::encode_functional_options_parameter_row(
                object, profile, resolver,
            )
        }
        IrCodec::Subsystem => {
            ibcmd_ir::brace_codec::encode_subsystem_row(object, profile, resolver)
        }
        IrCodec::XDTOPackage => {
            ibcmd_ir::brace_codec::encode_xdto_package_row(object, profile, resolver)
        }
        IrCodec::WebService => {
            ibcmd_ir::brace_codec::encode_web_service_row(object, profile, resolver)
        }
        IrCodec::HTTPService => {
            ibcmd_ir::brace_codec::encode_http_service_row(object, profile, resolver)
        }
        IrCodec::WSReference => {
            ibcmd_ir::brace_codec::encode_ws_reference_row(object, profile, resolver)
        }
        IrCodec::IntegrationService => {
            ibcmd_ir::brace_codec::encode_integration_service_row(object, profile, resolver)
        }
        IrCodec::Bot => ibcmd_ir::brace_codec::encode_bot_row(object, profile, resolver),
        IrCodec::WebSocketClient => {
            ibcmd_ir::brace_codec::encode_websocket_client_row(object, profile, resolver)
        }
        IrCodec::Catalog => ibcmd_ir::brace_codec::encode_catalog_row(
            object,
            profile,
            DbWriteCompat::Modern8_3_27,
            resolver,
        ),
        IrCodec::Document => ibcmd_ir::brace_codec::encode_document_row(
            object,
            profile,
            DbWriteCompat::Modern8_3_27,
            resolver,
        ),
        IrCodec::EventSubscription => {
            ibcmd_ir::brace_codec::encode_event_subscription_row(object, profile, resolver)
        }
        IrCodec::ScheduledJob => {
            ibcmd_ir::brace_codec::encode_scheduled_job_row(object, profile, resolver)
        }
        IrCodec::DocumentNumerator => {
            ibcmd_ir::brace_codec::encode_document_numerator_row(object, profile, resolver)
        }
        IrCodec::Sequence => ibcmd_ir::brace_codec::encode_sequence_row(object, profile, resolver),
        IrCodec::FilterCriterion => {
            ibcmd_ir::brace_codec::encode_filter_criterion_row(object, profile, resolver)
        }
        IrCodec::SettingsStorage => {
            ibcmd_ir::brace_codec::encode_settings_storage_row(object, profile, resolver)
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

pub(crate) struct RawUnresolvedResolver;

impl RefResolver for RawUnresolvedResolver {
    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, _uuid: &str) -> Option<&str> {
        None
    }

    fn allow_raw_unresolved_refs(&self) -> bool {
        true
    }
}

pub(crate) fn names(codec: IrCodec, row: &Brace) -> Result<export::ObjectNames> {
    let object = match codec {
        IrCodec::Subsystem => {
            let normalized = normalize_854_headers(row);
            ibcmd_ir::brace_codec::decode_subsystem_header_only(
                normalized.as_ref(),
                ProfileId::V8_3_27,
            )?
        }
        IrCodec::Catalog => ibcmd_ir::brace_codec::decode_catalog_names(row)?,
        IrCodec::Document => ibcmd_ir::brace_codec::decode_document_names(row)?,
        IrCodec::Constant => ibcmd_ir::brace_codec::decode_constant_row_allowing_rev14(
            normalize_854_headers(row).as_ref(),
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        _ => decode_row_ir(codec, row, ProfileId::V8_3_27, &RawUnresolvedResolver)?,
    };
    object.names()
}
