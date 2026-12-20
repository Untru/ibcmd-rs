//! Central registry for schema-driven metadata codecs.
//!
//! Kinds that have completed migration to `ibcmd-ir` provide XML/row decoding,
//! compilation, export and name extraction through one table instead of
//! scattered `if kind == ...` branches in the metadata-model dispatchers.

use std::borrow::Cow;

use anyhow::{Result, anyhow};
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::db_object_codec::{self, db_wire_spec};
use ibcmd_ir::ir::{DbWriteCompat, IrObject, RefResolver};

use super::brace::Brace;
use super::export::{self, ModelNames};
use super::objects::parts::{Compat, compatibility, restore_crlf};
use super::xml::Element;
use super::{ContextResolver, DescriptorContext, decode_metadata_element_with_profile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IrCodec {
    CommonModule,
    CommonCommand,
    CommandGroup,
    Language,
    Role,
    CommonPicture,
    CommonTemplate,
    StyleItem,
    PaletteColor,
    Interface,
    Subsystem,
    XDTOPackage,
    WebService,
    HTTPService,
    WSReference,
    IntegrationService,
    Bot,
    WebSocketClient,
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
    Db(ObjectKind),
}

impl IrCodec {
    pub(crate) fn object_kind(self) -> ObjectKind {
        match self {
            Self::CommonModule => ObjectKind::CommonModule,
            Self::CommonCommand => ObjectKind::CommonCommand,
            Self::CommandGroup => ObjectKind::CommandGroup,
            Self::Language => ObjectKind::Language,
            Self::Role => ObjectKind::Role,
            Self::CommonPicture => ObjectKind::CommonPicture,
            Self::CommonTemplate => ObjectKind::CommonTemplate,
            Self::StyleItem => ObjectKind::StyleItem,
            Self::PaletteColor => ObjectKind::PaletteColor,
            Self::Interface => ObjectKind::Interface,
            Self::Subsystem => ObjectKind::Subsystem,
            Self::XDTOPackage => ObjectKind::XDTOPackage,
            Self::WebService => ObjectKind::WebService,
            Self::HTTPService => ObjectKind::HTTPService,
            Self::WSReference => ObjectKind::WSReference,
            Self::IntegrationService => ObjectKind::IntegrationService,
            Self::Bot => ObjectKind::Bot,
            Self::WebSocketClient => ObjectKind::WebSocketClient,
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
            Self::Db(kind) => kind,
        }
    }
}

pub(crate) fn for_kind(kind: &str) -> Option<IrCodec> {
    use ibcmd_schema::metadata_kind as mk;
    match kind {
        mk::COMMON_MODULE_KIND => Some(IrCodec::CommonModule),
        mk::COMMON_COMMAND_KIND => Some(IrCodec::CommonCommand),
        mk::COMMAND_GROUP_KIND => Some(IrCodec::CommandGroup),
        mk::LANGUAGE_KIND => Some(IrCodec::Language),
        mk::ROLE_KIND => Some(IrCodec::Role),
        mk::COMMON_PICTURE_KIND => Some(IrCodec::CommonPicture),
        mk::COMMON_TEMPLATE_KIND => Some(IrCodec::CommonTemplate),
        mk::STYLE_ITEM_KIND => Some(IrCodec::StyleItem),
        mk::PALETTE_COLOR_KIND => Some(IrCodec::PaletteColor),
        mk::INTERFACE_KIND => Some(IrCodec::Interface),
        ibcmd_format_schema::subsystem::KIND => Some(IrCodec::Subsystem),
        ibcmd_format_schema::xdto_package::KIND => Some(IrCodec::XDTOPackage),
        ibcmd_format_schema::web_service::KIND => Some(IrCodec::WebService),
        ibcmd_format_schema::http_service::KIND => Some(IrCodec::HTTPService),
        ibcmd_format_schema::ws_reference::KIND => Some(IrCodec::WSReference),
        ibcmd_format_schema::integration_service::KIND => Some(IrCodec::IntegrationService),
        ibcmd_format_schema::bot::KIND => Some(IrCodec::Bot),
        ibcmd_format_schema::websocket_client::KIND => Some(IrCodec::WebSocketClient),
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
        // External sources need graph validation and the retained (or freshly
        // allocated) member/parent IDs before their adapters can call the IR.
        ibcmd_schema::external_data_source::KIND => None,
        kind if ibcmd_schema::external_data_source_children::is_child_kind(kind) => None,
        _ => ObjectKind::ALL
            .iter()
            .copied()
            .find(|k| k.xml_name() == kind && db_wire_spec(*k).is_some())
            .map(IrCodec::Db),
    }
}

pub(crate) fn supports_names(kind: &str) -> bool {
    for_kind(kind).is_some()
}

pub(crate) fn supports_decoder(kind: &str) -> bool {
    for_kind(kind).is_some()
}

/// Resolves the target storage profile for `codec` under `context`.
///
/// `StyleItem` color/font primitive revisions follow the configuration's stored
/// 8.5.1 layout (`stores_layout_8_5_1`), not the XML dialect alone: an 8.3.27
/// configuration carried into 8.5 (`2.21` XML with `V68` root) keeps `{3,...}`
/// colors and `{7,...}` fonts.
fn profile_for_codec(codec: IrCodec, context: &DescriptorContext) -> Result<ProfileId> {
    let base = super::profile_for_version(&context.version)?;
    match codec {
        IrCodec::StyleItem if !super::common::stores_layout_8_5_1(context) => {
            Ok(ProfileId::V8_3_27)
        }
        _ => Ok(base),
    }
}

pub(crate) fn decode_element(
    codec: IrCodec,
    element: &Element,
    context: &DescriptorContext,
) -> Result<IrObject> {
    let profile = profile_for_codec(codec, context)?;
    decode_metadata_element_with_profile(element, codec.object_kind(), profile, context)
}

fn db_write_compat(kind: &str, context: &DescriptorContext, writer_layout: bool) -> DbWriteCompat {
    if ibcmd_ir::register_codec::register_spec(kind).is_some() {
        return if super::registers::parts::Generation::of(context).is_modern() {
            DbWriteCompat::Modern8_3_27
        } else {
            DbWriteCompat::Legacy8_3_24
        };
    }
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

fn descriptor_profiles(
    codec: IrCodec,
    context: &DescriptorContext,
    writer_layout: bool,
) -> Result<(ProfileId, ProfileId)> {
    let profile = profile_for_codec(codec, context)?;
    let kind = codec.object_kind();
    // Report and Enum use the configuration compatibility mode for their
    // writer, even when the XML dialect exposes a newer optional field.
    Ok(if matches!(kind, ObjectKind::Enum | ObjectKind::Report) {
        (
            profile.max(ProfileId::V8_5_1),
            if writer_layout && kind == ObjectKind::Report {
                profile
            } else if compatibility(context).since_8_5_1() {
                profile.max(ProfileId::V8_5_1)
            } else {
                ProfileId::V8_3_27
            },
        )
    } else {
        (profile, profile)
    })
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
    if codec == IrCodec::Interface {
        super::interface::validate_source(xml, &context.version)?;
    }
    let (read_profile, profile) = descriptor_profiles(codec, context, writer_layout)?;
    let kind = codec.object_kind();
    let resolver = ContextResolver(context);
    let object = ibcmd_ir::xml_codec::decode_metadata_xml_with_resolver(
        xml,
        kind,
        read_profile,
        true,
        &resolver,
    )?;
    let mut row = match codec {
        IrCodec::Db(_) => {
            let compat = db_write_compat(kind.xml_name(), context, writer_layout);
            encode_db_row(codec, &object, profile, compat, &resolver)?
        }
        _ => encode_row_ir(codec, &object, profile, &resolver)?,
    };
    if matches!(codec, IrCodec::Db(_)) {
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
    if codec == IrCodec::Interface {
        super::interface::validate_object_xml(object)?;
    }
    let (read_profile, profile) = descriptor_profiles(codec, context, false)?;
    let resolver = ContextResolver(context);
    let ir = decode_metadata_element_with_profile(
        object.element,
        codec.object_kind(),
        read_profile,
        context,
    )?;
    let mut row = match codec {
        IrCodec::Db(_) => {
            let compat = db_write_compat(object.kind, context, false);
            encode_db_row(codec, &ir, profile, compat, &resolver)?
        }
        _ => encode_row_ir(codec, &ir, profile, &resolver)?,
    };
    if matches!(codec, IrCodec::Db(_)) {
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
    let spec = db_wire_spec(codec.object_kind()).expect("registered DB descriptor");
    db_object_codec::encode_db_object_row(object, spec, profile, compat, resolver)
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
    use ibcmd_ir::brace_codec as bc;
    let normalized = normalize_854_headers(row);
    let row = normalized.as_ref();
    match codec {
        IrCodec::CommonModule => bc::decode_common_module_row(row, profile, resolver),
        IrCodec::CommonCommand => bc::decode_common_command_row(row, profile, resolver),
        IrCodec::CommandGroup => bc::decode_command_group_row(row, profile, resolver),
        IrCodec::Language => bc::decode_language_row(row, profile, resolver),
        IrCodec::Role => bc::decode_role_row(row, profile, resolver),
        IrCodec::CommonPicture => bc::decode_common_picture_row(row, profile, resolver),
        IrCodec::CommonTemplate => bc::decode_common_template_row(row, profile, resolver),
        IrCodec::StyleItem => bc::decode_style_item_row(row, profile, resolver),
        IrCodec::PaletteColor => bc::decode_palette_color_row(row, profile, resolver),
        IrCodec::Interface => bc::decode_interface_row(row, profile, resolver),
        IrCodec::Subsystem => bc::decode_subsystem_row(row, profile, resolver),
        IrCodec::XDTOPackage => bc::decode_xdto_package_row(row, profile, resolver),
        IrCodec::WebService => bc::decode_web_service_row(row, profile, resolver),
        IrCodec::HTTPService => bc::decode_http_service_row(row, profile, resolver),
        IrCodec::WSReference => bc::decode_ws_reference_row(row, profile, resolver),
        IrCodec::IntegrationService => bc::decode_integration_service_row(row, profile, resolver),
        IrCodec::Bot => bc::decode_bot_row(row, profile, resolver),
        IrCodec::WebSocketClient => bc::decode_websocket_client_row(row, profile, resolver),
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
        IrCodec::Db(kind) => db_object_codec::decode_db_object_row(
            row,
            db_wire_spec(kind).expect("registered DB descriptor"),
            profile,
            resolver,
        ),
    }
}

pub(crate) fn encode_row_ir(
    codec: IrCodec,
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    use ibcmd_ir::brace_codec as bc;
    match codec {
        IrCodec::CommonModule => bc::encode_common_module_row(object, profile, resolver),
        IrCodec::CommonCommand => bc::encode_common_command_row(object, profile, resolver),
        IrCodec::CommandGroup => bc::encode_command_group_row(object, profile, resolver),
        IrCodec::Language => bc::encode_language_row(object, profile, resolver),
        IrCodec::Role => bc::encode_role_row(object, profile, resolver),
        IrCodec::CommonPicture => bc::encode_common_picture_row(object, profile, resolver),
        IrCodec::CommonTemplate => bc::encode_common_template_row(object, profile, resolver),
        IrCodec::StyleItem => bc::encode_style_item_row(object, profile, resolver),
        IrCodec::PaletteColor => bc::encode_palette_color_row(object, profile, resolver),
        IrCodec::Interface => bc::encode_interface_row(object, profile, resolver),
        IrCodec::Subsystem => bc::encode_subsystem_row(object, profile, resolver),
        IrCodec::XDTOPackage => bc::encode_xdto_package_row(object, profile, resolver),
        IrCodec::WebService => bc::encode_web_service_row(object, profile, resolver),
        IrCodec::HTTPService => bc::encode_http_service_row(object, profile, resolver),
        IrCodec::WSReference => bc::encode_ws_reference_row(object, profile, resolver),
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
        IrCodec::IntegrationService => {
            bc::encode_integration_service_row(object, profile, resolver)
        }
        IrCodec::Db(_) => encode_db_row(
            codec,
            object,
            profile,
            DbWriteCompat::Modern8_3_27,
            resolver,
        ),
        IrCodec::Bot => bc::encode_bot_row(object, profile, resolver),
        IrCodec::WebSocketClient => bc::encode_websocket_client_row(object, profile, resolver),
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
    let profile = match codec {
        // Stored StyleItem / PaletteColor rows may carry 8.5.1+ `pal:` tuples
        // even when inspected under a 2.20 ExportContext (e.g. bootstrap shape
        // admission); their XML property schema is identical across dialects.
        IrCodec::StyleItem | IrCodec::PaletteColor => {
            super::profile_for_version(&context.version)?.max(ProfileId::V8_5_1)
        }
        _ => super::profile_for_version(&context.version)?,
    };
    let xml = encode_xml(codec, row, profile, &context.names)?;
    let root = ibcmd_metadata_blob::xml::parse_element_tree_raw_line_breaks(xml.as_bytes())?;
    root.children
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("encoded metadata XML missing root object element"))
}

/// Placeholder resolver used exclusively during the first-pass `object_names`
/// scan, before the cross-object `NameIndex` exists. It satisfies custom
/// `StyleItem` UUID references structurally while full export uses
/// `ExportResolver(&context.names)` and fails closed on dangling UUIDs.
struct NamesPassStyleResolver;

impl RefResolver for NamesPassStyleResolver {
    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, _uuid: &str) -> Option<&str> {
        Some("StyleItem.__pending__")
    }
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
        IrCodec::Db(kind) => db_object_codec::decode_db_object_names(
            row,
            db_wire_spec(kind).expect("registered DB descriptor"),
        )?,
        IrCodec::StyleItem | IrCodec::PaletteColor => {
            decode_row_ir(codec, row, ProfileId::V8_5_1, &NamesPassStyleResolver)?
        }
        IrCodec::Constant => ibcmd_ir::brace_codec::decode_constant_row_allowing_rev14(
            normalize_854_headers(row).as_ref(),
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        IrCodec::FilterCriterion => ibcmd_ir::brace_codec::decode_filter_criterion_names(
            normalize_854_headers(row).as_ref(),
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        IrCodec::SettingsStorage => ibcmd_ir::brace_codec::decode_settings_storage_names(
            normalize_854_headers(row).as_ref(),
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        _ => decode_row_ir(codec, row, ProfileId::V8_3_27, &RawUnresolvedResolver)?,
    };
    object.names()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_format_schema::{ResolvedSchema, basic_db_object, catalog, document};
    use ibcmd_ir::{IrValue, MapResolver};

    #[test]
    fn parsed_objects_and_source_bytes_use_the_same_compatibility() -> Result<()> {
        use crate::metadata_model::{
            ObjectXml, compile_descriptor, compile_object, root::ConfigurationShape,
            xml::MetadataXml,
        };
        use std::{path::Path, sync::Arc};

        let root = Path::new("virtual-descriptor-profiles");
        for (kind, version, mode, expected) in [
            (ObjectKind::Report, "2.21", "Version8_3_27", 19),
            (ObjectKind::Enum, "2.20", "Version8_5_1", 20),
        ] {
            let config = format!(
                r#"<MetaDataObject version="{version}"><Configuration uuid="11111111-0000-4000-8000-000000000001"><Properties><Name>Config</Name><CompatibilityMode>{mode}</CompatibilityMode></Properties></Configuration></MetaDataObject>"#
            );
            let context = DescriptorContext::with_closed_files(
                root,
                version,
                &[(
                    root.join("Configuration.xml"),
                    Arc::new(config.into_bytes()),
                )],
                ConfigurationShape::V68,
            )?;
            let profile = ProfileId::V8_5_1;
            let uuid = "22222222-0000-4000-8000-000000000002";
            let mdo = format!(r#"<Object uuid="{uuid}"><name>Sample</name></Object>"#);
            let mut object = ibcmd_ir::edt_codec::decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
            for (i, ty) in ResolvedSchema::resolve_cached(kind, profile)
                .produced_types
                .iter()
                .enumerate()
            {
                let id = |n: usize| format!("33333333-0000-4000-8000-{n:012}");
                object.set_generated_type(ty.category, id(2 * i), id(2 * i + 1));
            }
            if kind == ObjectKind::Enum {
                let mut value = IrObject::new(
                    ObjectKind::EnumValue,
                    "44444444-0000-4000-8000-000000000004",
                );
                value.set(
                    ibcmd_format_schema::md_object::F_NAME,
                    IrValue::Str("Pending".into()),
                );
                value.set(
                    ibcmd_format_schema::enum_object::F_ENUM_VALUE_COLOR,
                    IrValue::Str("pal:Red".into()),
                );
                object.children.push(value);
            }
            let xml = ibcmd_ir::xml_codec::encode_metadata_xml(&object, profile)?
                .replace("version=\"2.21\"", &format!("version=\"{version}\""));
            let path = root.join(format!("{}s/Sample.xml", kind.xml_name()));
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let parsed = ObjectXml {
                element: doc.object()?,
                kind: kind.xml_name(),
                uuid: uuid.into(),
                name: "Sample".into(),
                path: &path,
            };
            let bytes = compile_descriptor(parsed.kind, &path, xml.as_bytes(), &context)?;
            let row = compile_object(&parsed, &context)?;
            assert_eq!(row.at(&[1, 0]), Some(&Brace::num(expected)));
            assert_eq!(crate::metadata_model::brace::serialize_row(&row), bytes);
        }
        Ok(())
    }

    #[test]
    fn db_references_use_the_export_indexes_raw_uuid_policy() {
        let profile = ProfileId::V8_3_27;
        let uuid = "11111111-0000-4000-8000-000000000001";
        let missing = "22222222-0000-4000-8000-000000000002";
        for (codec, field, value) in [
            (
                IrCodec::Db(ibcmd_format_schema::ObjectKind::Catalog),
                catalog::F_OWNERS,
                IrValue::RefList(vec![missing.into()]),
            ),
            (
                IrCodec::Db(ibcmd_format_schema::ObjectKind::Document),
                document::F_REGISTER_RECORDS,
                IrValue::RefList(vec![missing.into()]),
            ),
            (
                IrCodec::Db(ibcmd_format_schema::ObjectKind::Catalog),
                basic_db_object::F_DEFAULT_OBJECT_FORM,
                IrValue::Ref(missing.into()),
            ),
        ] {
            let kind = codec.object_kind();
            let mdo = format!("<Object uuid=\"{uuid}\"><name>Example</name></Object>");
            let mut object =
                ibcmd_ir::edt_codec::decode_edt_mdo(mdo.as_bytes(), kind, profile).unwrap();
            for kind in ResolvedSchema::resolve_cached(kind, profile).produced_types {
                object.set_generated_type(kind.category, uuid, uuid);
            }
            object.set(field, value);
            let row = encode_row_ir(codec, &object, profile, &MapResolver::default()).unwrap();
            let mut names = export::NameIndex::default();
            let err = encode_xml(codec, &row, profile, &names)
                .expect_err("ordinary export must resolve references");
            assert!(err.to_string().contains(missing), "{err}");
            names.set_raw_unresolved_refs(true);
            let xml = encode_xml(codec, &row, profile, &names).unwrap();
            assert!(xml.contains(missing));
        }
    }
}
