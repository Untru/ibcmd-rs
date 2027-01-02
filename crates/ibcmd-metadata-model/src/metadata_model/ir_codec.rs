//! Central registry for schema-driven metadata codecs.
//!
//! Kinds that have completed migration to `ibcmd-ir` provide XML/row decoding,
//! compilation, export and name extraction through one table instead of
//! scattered `if kind == ...` branches in the metadata-model dispatchers.

use std::borrow::Cow;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{FieldId, ObjectKind, ProfileId};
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
    Template,
    Style,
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
            Self::Template => ObjectKind::Template,
            Self::Style => ObjectKind::Style,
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
        mk::TEMPLATE_KIND => Some(IrCodec::Template),
        mk::STYLE_KIND => Some(IrCodec::Style),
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
) -> Result<(ProfileId, ProfileId)> {
    let profile = profile_for_codec(codec, context)?;
    let kind = codec.object_kind();
    // Unbound conversions, extensions and patches without a stored record
    // keep their original compatibility-based selection.
    Ok(if matches!(kind, ObjectKind::Enum | ObjectKind::Report) {
        let compat = compatibility(context);
        let write_profile = if kind == ObjectKind::Report && compat.since_8_5_4() {
            profile.max(ProfileId::V8_5_4)
        } else if compat.since_8_5_1() {
            if kind == ObjectKind::Report {
                ProfileId::V8_5_1
            } else {
                profile.max(ProfileId::V8_5_1)
            }
        } else {
            ProfileId::V8_3_27
        };
        (profile.max(ProfileId::V8_5_1), write_profile)
    } else {
        (profile, profile)
    })
}

/// Older records omit these fields. Refuse a lossy edit even when the
/// caller does not run an XML export comparison.
fn record_profile(
    object: &IrObject,
    mut profile: ProfileId,
    limit: ProfileId,
) -> Result<ProfileId> {
    use ibcmd_format_schema::{
        enum_object::ENUM_VALUE_COLOR_FIELD,
        report::{AUXILIARY_VARIANT_FORM_FIELD, MAIN_ANALYTICS_SYSTEM_SCHEMA_FIELD},
    };
    let mut check = |item: &IrObject, field: &ibcmd_format_schema::FieldSpec| -> Result<()> {
        if profile < field.min_profile
            && let Some(value) = item.get(field.id)
            && !value.matches_default(field.xml.default_xml)
        {
            if limit < field.min_profile {
                bail!(super::RecordFieldError {
                    target: limit,
                    field: field.id,
                });
            }
            profile = field.min_profile;
        }
        Ok(())
    };
    match object.kind {
        ObjectKind::Enum => {
            for value in &object.children {
                check(value, &ENUM_VALUE_COLOR_FIELD)?;
            }
        }
        ObjectKind::Report => {
            check(object, &AUXILIARY_VARIANT_FORM_FIELD)?;
            check(object, &MAIN_ANALYTICS_SYSTEM_SCHEMA_FIELD)?;
        }
        _ => unreachable!("only Enum and Report have a bound record layout"),
    }
    Ok(profile)
}

pub(super) fn compile_row_from_xml(
    codec: IrCodec,
    xml: &[u8],
    context: &DescriptorContext,
    layout: &super::Layout,
) -> Result<Brace> {
    use super::Layout;
    use ibcmd_format_schema::basic_db_object::F_STANDARD_TABULAR_SECTIONS;
    use ibcmd_ir::ir::IrValue;

    let writer_layout = matches!(layout, Layout::Writer | Layout::Fresh(_));
    if codec == IrCodec::WebSocketClient {
        let document = ibcmd_xml::XmlReader::from_slice(xml)?;
        ibcmd_xml::metadata::validate_websocket_client_headers_namespaces(&document)?;
    }
    if codec == IrCodec::Interface {
        super::interface::validate_source(xml, &context.version)?;
    }
    let (read_profile, profile) = match layout {
        Layout::Fresh(record) | Layout::Record(record, _) => (
            profile_for_codec(codec, context)?
                .max(record.profile)
                .max(ProfileId::V8_5_1),
            record.profile,
        ),
        _ => descriptor_profiles(codec, context)?,
    };
    let kind = codec.object_kind();
    let resolver = ContextResolver(context);
    let mut object = ibcmd_ir::xml_codec::decode_metadata_xml_with_resolver(
        xml,
        kind,
        read_profile,
        true,
        &resolver,
    )?;
    let profile = match layout {
        Layout::Fresh(_) => record_profile(&object, profile, profile)?,
        Layout::Record(_, limit) => record_profile(&object, profile, *limit)?,
        _ => profile,
    };
    // Ordinary conversion preserves these entries (v010_std_ts_synonym).
    // On import the typed values must agree with the complete XML items.
    if matches!(layout, Layout::ImportChart)
        && let Some(IrValue::StandardTabularSections(sections)) =
            object.fields.get_mut(&F_STANDARD_TABULAR_SECTIONS)
    {
        let empty = sections
            .iter()
            .flat_map(|section| &section.synonym)
            .map(|(lang, _)| lang.trim().is_empty())
            .collect::<Vec<_>>();
        if empty.contains(&true) {
            anyhow::ensure!(
                ibcmd_xml::import_synonyms::unlocalized_standard_synonyms(xml, kind.xml_name())
                    .is_some_and(|items| items == empty),
                "unrecognized unlocalized standard tabular section synonym"
            );
            for section in sections {
                section.synonym.retain(|(lang, _)| !lang.trim().is_empty());
            }
        }
    }
    let mut row = match codec {
        IrCodec::Db(_) => {
            let compat = db_write_compat(kind.xml_name(), context, writer_layout);
            if kind == ObjectKind::Report && matches!(layout, Layout::Record(..)) {
                // A retained Report can have a newer owner than its nested
                // attributes. Bind only the owner to the selected schema.
                let mut spec = *db_wire_spec(kind).expect("registered Report descriptor");
                spec.legacy_owner_tag =
                    ibcmd_format_schema::ResolvedSchema::resolve_cached(kind, profile)
                        .revision
                        .revision_tag;
                db_object_codec::encode_db_object_row(&object, &spec, profile, compat, &resolver)?
            } else {
                encode_db_row(codec, &object, profile, compat, &resolver)?
            }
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
    let (read_profile, profile) = descriptor_profiles(codec, context)?;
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
    // Import and save on 8.3.27.2214 in Version8_3_20 and Version8_3_24
    // store even Owner's default Deny explicitly (row 57, bag 14).
    // Row 56 has no TypeReductionMode member.
    let mut storage = compat;
    if !compat.is_modern()
        && object.kind == ObjectKind::Catalog
        && let Some(ibcmd_ir::IrValue::StandardAttributes(attributes)) =
            object.get(ibcmd_format_schema::basic_db_object::F_STANDARD_ATTRIBUTES)
    {
        for attribute in attributes {
            let Some(mode) = attribute.type_reduction_mode.as_deref() else {
                continue;
            };
            let default = ibcmd_schema::legacy_standard_attribute_property_default(
                object.kind.xml_name(),
                Some(&attribute.name),
                "TypeReductionMode",
            );
            let code = ibcmd_format_schema::basic_feature::TYPE_REDUCTION_MODE_VALUES
                .from_xml(Some(mode))
                .and_then(|entry| entry.brace.parse::<i64>().ok());
            let Some(code) = code else {
                bail!(
                    "Catalog.StandardAttribute.{}.TypeReductionMode {mode}: unknown value",
                    attribute.name
                );
            };
            if Some(mode) == ibcmd_format_schema::basic_feature::TYPE_REDUCTION_DENY.xml
                || Some(code) != default
            {
                storage = DbWriteCompat::Modern8_3_27;
            }
        }
    }
    db_object_codec::encode_db_object_row(object, spec, profile, storage, resolver)
}

fn decode_constant_row_for_export(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn ibcmd_ir::RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::constant;
    use ibcmd_ir::ir::GeneratedTypeIr;
    let (mut object, revision) =
        ibcmd_ir::brace_codec::decode_constant_row_with_revision(row, profile, resolver)?;
    if object.generated_type("ValueKey").is_none() {
        if *revision != constant::REV_14_SPEC {
            bail!("Constant record omits ConstantValueKey outside rev 14");
        }
        let derive = |domain: &[u8]| {
            ibcmd_compiler_families::compiler::identity::derive_generation_uuid_v8(
                domain,
                &[object.uuid.as_bytes(), object.name().as_bytes()],
            )
            .to_string()
        };
        let type_id = derive(b"constant-value-key-type");
        let value_id = derive(b"constant-value-key-value");
        object.generated_types.push(GeneratedTypeIr {
            category: "ValueKey".to_owned(),
            type_id,
            value_id,
        });
    }
    Ok(object)
}

pub(crate) fn decode_row_ir(
    codec: IrCodec,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_ir::brace_codec as bc;
    match codec {
        IrCodec::CommonModule => bc::decode_common_module_row(row, profile, resolver),
        IrCodec::CommonCommand => bc::decode_common_command_row(row, profile, resolver),
        IrCodec::CommandGroup => bc::decode_command_group_row(row, profile, resolver),
        IrCodec::Language => bc::decode_language_row(row, profile, resolver),
        IrCodec::Role => bc::decode_role_row(row, profile, resolver),
        IrCodec::CommonPicture => bc::decode_common_picture_row(row, profile, resolver),
        IrCodec::CommonTemplate => bc::decode_common_template_row(row, profile, resolver),
        IrCodec::Template => bc::decode_template_descriptor_row(row, profile),
        IrCodec::Style => bc::decode_style_row(row, profile, resolver),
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
        IrCodec::Constant => decode_constant_row_for_export(row, profile, resolver),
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
        IrCodec::Template => {
            anyhow::ensure!(
                object
                    .get(ibcmd_format_schema::basic_template::F_TEMPLATE_TYPE)
                    .is_some(),
                "missing TemplateType"
            );
            bc::encode_template_descriptor_row(object, profile)
        }
        IrCodec::Style => bc::encode_style_row(object, profile, resolver),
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
    parse_export_element(&xml)
}

pub(crate) fn parse_export_element(xml: &str) -> Result<Element> {
    let root = ibcmd_metadata_blob::xml::parse_element_tree_raw_line_breaks(xml.as_bytes())?;
    root.children
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("encoded metadata XML missing root object element"))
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

pub(super) fn indexed_resolver() -> impl RefResolver {
    DeferredResolver {
        indexed: true,
        ..Default::default()
    }
}

#[derive(Default)]
struct DeferredResolver {
    indexed: bool,
    picture_lookup: std::cell::Cell<bool>,
    attribute_fields: std::cell::RefCell<Vec<(FieldId, Brace)>>,
}
impl RefResolver for DeferredResolver {
    fn retain_reference_lists(&self) -> bool {
        !self.indexed
    }

    fn defer_indexed_fields(&self) -> bool {
        self.indexed
    }

    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, _uuid: &str) -> Option<&str> {
        None
    }

    fn defer_attribute_field(&self, id: FieldId, node: &Brace) -> bool {
        self.attribute_fields.borrow_mut().push((id, node.clone()));
        true
    }

    fn picture_name_of(&self, _uuid: &str) -> Option<&str> {
        self.picture_lookup.set(true);
        None
    }

    fn allow_raw_unresolved_refs(&self) -> bool {
        !self.indexed
    }
}

pub(crate) fn names(codec: IrCodec, row: &Brace) -> Result<export::ObjectNames> {
    let object = match codec {
        IrCodec::Template => anyhow::bail!(
            "an owned Template's full name starts with its owner's, which its row does not hold"
        ),
        IrCodec::Subsystem => {
            ibcmd_ir::brace_codec::decode_subsystem_header_only(row, ProfileId::V8_3_27)?
        }
        IrCodec::Db(kind) => db_object_codec::decode_db_object_names(
            row,
            db_wire_spec(kind).expect("registered DB descriptor"),
        )?,
        IrCodec::StyleItem | IrCodec::PaletteColor => {
            decode_row_ir(codec, row, ProfileId::V8_5_1, &RawUnresolvedResolver)?
        }
        IrCodec::Constant => {
            decode_constant_row_for_export(row, ProfileId::V8_3_27, &RawUnresolvedResolver)?
        }
        IrCodec::FilterCriterion => ibcmd_ir::brace_codec::decode_filter_criterion_names(
            row,
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        IrCodec::SettingsStorage => ibcmd_ir::brace_codec::decode_settings_storage_names(
            row,
            ProfileId::V8_3_27,
            &RawUnresolvedResolver,
        )?,
        _ => decode_row_ir(codec, row, ProfileId::V8_3_27, &RawUnresolvedResolver)?,
    };
    object.names()
}

/// Style rows keep the physical value until the name index is complete.
pub struct StyleDescriptor {
    object: IrObject,
    profile: ProfileId,
}

impl StyleDescriptor {
    pub fn prepare(kind: &str, row: &Brace, version: &str) -> Result<(export::ObjectNames, Self)> {
        let profile = super::profile_for_version(version)?;
        let Some(codec @ (IrCodec::StyleItem | IrCodec::PaletteColor)) = for_kind(kind) else {
            bail!("expected StyleItem or PaletteColor, got {kind}");
        };
        let object = decode_row_ir(codec, row, profile, &RawUnresolvedResolver)?;
        Ok((object.names()?, Self { object, profile }))
    }

    pub fn diagnostics(
        &self,
        index: &export::NameIndex,
        row: usize,
    ) -> Vec<super::command_references::Diagnostic> {
        use ibcmd_ir::ir::{ColorIr, FontReference, IrValue, StyleValueIr};
        self.object
            .fields
            .iter()
            .filter_map(|(&field, value)| {
                let target = match value {
                    IrValue::Color(ColorIr::StyleUuid(uuid))
                    | IrValue::StyleValue(StyleValueIr::Color(ColorIr::StyleUuid(uuid))) => uuid,
                    IrValue::StyleValue(StyleValueIr::Font(font)) => {
                        let Some(FontReference::StyleUuid(uuid)) = &font.reference else {
                            return None;
                        };
                        uuid
                    }
                    _ => return None,
                };
                super::command_references::check_target(
                    index,
                    row,
                    &self.object.uuid,
                    field,
                    target,
                    "StyleItem",
                )
            })
            .collect()
    }

    pub fn into_xml(self, context: &export::ExportContext) -> Result<String> {
        ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(
            &self.object,
            self.profile,
            &super::ExportResolver(&context.names),
        )
    }
}

/// A command needs the complete name index only for projection. Its IR
/// already holds all the referenced identities when it contributes its name.
pub struct CommonCommandDescriptor {
    object: IrObject,
    profile: ProfileId,
}

impl CommonCommandDescriptor {
    pub fn prepare(row: &Brace, version: &str) -> Result<(export::ObjectNames, Self)> {
        let profile = super::profile_for_version(version)?;
        let object =
            ibcmd_ir::brace_codec::decode_common_command_row(row, profile, &RawUnresolvedResolver)?;
        Ok((object.names()?, Self { object, profile }))
    }

    pub fn diagnostics(
        &self,
        index: &export::NameIndex,
        row: usize,
    ) -> Vec<super::command_references::Diagnostic> {
        use super::command_references::{CommandReferences, diagnostics};
        use ibcmd_format_schema::common_command::{F_GROUP, F_PICTURE};
        use ibcmd_ir::IrValue;
        let (Some(IrValue::StoredCommandGroup(group)), Some(IrValue::StoredPicture(picture))) =
            (self.object.get(F_GROUP), self.object.get(F_PICTURE))
        else {
            unreachable!("command storage decoder always provides group and picture")
        };
        diagnostics(
            index,
            CommandReferences {
                row,
                owner: &self.object.uuid,
                group,
                picture,
            },
        )
    }

    /// This is the post-index boundary for command reference checks.
    pub fn into_xml(self, context: &export::ExportContext) -> Result<String> {
        ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(
            &self.object,
            self.profile,
            &CommandNames(&context.names),
        )
    }
}

/// Service references are already physical identities at the names pass.
pub struct ServiceDescriptor {
    object: IrObject,
    profile: ProfileId,
}

impl ServiceDescriptor {
    pub fn supports(kind: &str) -> bool {
        matches!(
            for_kind(kind),
            Some(
                IrCodec::ScheduledJob
                    | IrCodec::EventSubscription
                    | IrCodec::WebService
                    | IrCodec::Bot
            )
        )
    }

    pub fn prepare(kind: &str, row: &Brace, version: &str) -> Result<(export::ObjectNames, Self)> {
        let codec = for_kind(kind)
            .filter(|_| Self::supports(kind))
            .ok_or_else(|| anyhow!("unsupported service {kind}"))?;
        let profile = super::profile_for_version(version)?;
        let object = decode_row_ir(codec, row, profile, &RawUnresolvedResolver)?;
        Ok((object.names()?, Self { object, profile }))
    }

    pub fn diagnostics(
        &self,
        index: &export::NameIndex,
        row: usize,
    ) -> Vec<super::command_references::Diagnostic> {
        use super::command_references::check_target;
        use ibcmd_format_schema::{common_module, common_picture, xdto_package};
        use ibcmd_ir::{
            command_storage::PictureSourceIr,
            ir::{IrValue, XdtoPackageRef},
        };
        let mut failures = Vec::new();
        for (&field, value) in &self.object.fields {
            let mut check = |target: &str, expected| {
                failures.extend(check_target(
                    index,
                    row,
                    &self.object.uuid,
                    field,
                    target,
                    expected,
                ))
            };
            match value {
                IrValue::Handler { module, method }
                    if module != super::brace::NIL_UUID || !method.is_empty() =>
                {
                    check(module, common_module::KIND)
                }
                IrValue::XdtoPackages(items) => {
                    for item in items {
                        if let XdtoPackageRef::Uuid(uuid) = item {
                            check(uuid, xdto_package::KIND);
                        }
                    }
                }
                IrValue::StoredPicture(picture) => {
                    if let PictureSourceIr::Uuid(uuid) = picture.source() {
                        check(uuid, common_picture::KIND);
                    }
                }
                _ => {}
            }
        }
        failures
    }

    pub fn into_xml(self, context: &export::ExportContext) -> Result<String> {
        ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(
            &self.object,
            self.profile,
            &CommandNames(&context.names),
        )
    }
}

// Unlike standalone descriptor inspection, a full model must resolve
// command targets. Extensions can explicitly permit inherited identities.
struct CommandNames<'a>(&'a export::NameIndex);
impl RefResolver for CommandNames<'_> {
    fn uuid_of(&self, _name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        self.0.name(uuid)
    }

    fn allow_raw_unresolved_refs(&self) -> bool {
        self.0.raw_unresolved_refs()
    }

    fn absent_object(&self, uuid: &str) -> Option<bool> {
        self.0.absent_object(uuid)
    }

    fn type_name_of(&self, id: &str) -> Option<&str> {
        self.0.type_name(id)
    }

    fn type_qname_of(&self, id: &str) -> Option<&str> {
        self.0.type_override(id)
    }
}

/// Database objects contribute their inline names and generated types before
/// the fields which depend on those names can be resolved.
pub struct IndexedDescriptor {
    object: IrObject,
    profile: ProfileId,
}

impl IndexedDescriptor {
    /// The indexed DB decoder already required the enum collection and
    /// checked its count and child headers. Every child must resolve to its
    /// own name before a lookup miss can prove deletion. A failed deferred
    /// color stays pending for normal reporting.
    pub fn finish_enum_values(&mut self, names: &export::NameIndex) -> bool {
        if self.object.kind != ObjectKind::Enum {
            return false;
        }
        let Some(owner) = names.name(&self.object.uuid) else {
            return false;
        };
        if owner.strip_prefix("Enum.") != Some(self.object.name()) {
            return false;
        }
        let prefix = format!("{owner}.EnumValue.");
        let resolver = super::ExportResolver(names);
        self.object
            .children
            .iter_mut()
            .filter(|child| child.kind == ObjectKind::EnumValue)
            .all(|child| {
                child.uuid != super::brace::NIL_UUID
                    && ibcmd_ir::typed_value::is_uuid(&child.uuid)
                    && !child.name().trim().is_empty()
                    && resolver
                        .design_time_value_name(owner, &child.uuid.to_ascii_lowercase())
                        .and_then(|name| name.strip_prefix(&prefix))
                        == Some(child.name())
                    && db_object_codec::resolve_indexed_fields(child, &resolver).is_ok()
            })
    }

    #[cfg(feature = "test-fixtures")]
    pub fn pending_count(&self) -> usize {
        fn count(object: &IrObject) -> usize {
            object
                .fields
                .values()
                .filter(|v| matches!(v, ibcmd_ir::ir::IrValue::Pending(_)))
                .count()
                + object.children.iter().map(count).sum::<usize>()
        }
        count(&self.object)
    }

    pub fn prepare(kind: &str, row: &Brace, version: &str) -> Option<(export::ObjectNames, Self)> {
        let (object, profile) = if kind == ibcmd_schema::external_data_source::KIND {
            let object = super::external_data_source::decode_indexed(row).ok()?;
            (object, super::external_data_source::PROFILE)
        } else {
            let codec = for_kind(kind)?;
            if !matches!(
                codec,
                IrCodec::Db(_)
                    | IrCodec::Sequence
                    | IrCodec::SettingsStorage
                    | IrCodec::FilterCriterion
            ) {
                return None;
            }
            let profile = super::profile_for_version(version).ok()?;
            (
                decode_row_ir(codec, row, profile, &indexed_resolver()).ok()?,
                profile,
            )
        };
        Some((object.names().ok()?, Self { object, profile }))
    }

    /// Complete the row under one index. No partly resolved object may
    /// escape, be retried against a different index, or be written to XML.
    pub fn into_xml(mut self, context: &export::ExportContext) -> Result<String> {
        let resolver = super::ExportResolver(&context.names);
        db_object_codec::resolve_indexed_fields(&mut self.object, &resolver)?;
        let xml = ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(
            &self.object,
            self.profile,
            &resolver,
        )?;
        if self.object.kind == ObjectKind::ExternalDataSource {
            let element = super::external_data_source::xml_object(&xml)?;
            return Ok(export::write_document(&element, &context.version));
        }
        Ok(xml)
    }
}

/// A decoded descriptor whose outgoing references still use stored identities.
/// Only structured attribute slots that require an index retain their
/// original nodes. Neither the whole row nor rendered XML is retained.
pub struct DeferredDescriptor {
    object: IrObject,
    attribute_fields: Vec<(FieldId, Brace)>,
    picture_lookup: bool,
    profile: ProfileId,
}

impl DeferredDescriptor {
    pub fn requires_reference_validation(kind: &str) -> bool {
        matches!(
            for_kind(kind),
            Some(
                IrCodec::Subsystem
                    | IrCodec::CommonAttribute
                    | IrCodec::FunctionalOption
                    | IrCodec::FunctionalOptionsParameter
                    | IrCodec::Constant
            )
        )
    }

    pub fn validate_before_publication(&self) -> bool {
        Self::requires_reference_validation(self.object.kind.xml_name())
    }

    /// Captures retained separately from ordinary identity-valued fields.
    #[cfg(feature = "test-fixtures")]
    pub fn capture_count(&self) -> usize {
        self.attribute_fields.len() + usize::from(self.picture_lookup)
    }

    /// These codecs can preserve every unresolved reference, without
    /// guessing a qualified name.
    pub fn prepare(kind: &str, row: &Brace, version: &str) -> Option<(export::ObjectNames, Self)> {
        Self::try_prepare(kind, row, version).ok().flatten()
    }

    /// A required projection must distinguish unsupported kinds from bad input.
    pub fn try_prepare(
        kind: &str,
        row: &Brace,
        version: &str,
    ) -> Result<Option<(export::ObjectNames, Self)>> {
        let Some(codec) = for_kind(kind) else {
            return Ok(None);
        };
        let profile = super::profile_for_version(version)?;
        let capture = DeferredResolver::default();
        let object = match codec {
            IrCodec::Subsystem
            | IrCodec::CommandGroup
            | IrCodec::DefinedType
            | IrCodec::SessionParameter
            | IrCodec::Constant
            | IrCodec::CommonAttribute
            | IrCodec::FunctionalOption
            | IrCodec::FunctionalOptionsParameter => decode_row_ir(codec, row, profile, &capture),
            _ => return Ok(None),
        }?;
        let names = object.names()?;
        Ok(Some((
            names,
            Self {
                object,
                attribute_fields: capture.attribute_fields.into_inner(),
                picture_lookup: capture.picture_lookup.get(),
                profile,
            },
        )))
    }

    pub fn render(&self, names: &export::NameIndex) -> Result<String> {
        use ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX;
        use ibcmd_ir::ir::{IrValue, PictureIr};

        let resolver = super::ExportResolver(names);
        let mut object = Cow::Borrowed(&self.object);
        if !self.attribute_fields.is_empty() {
            db_object_codec::finish_attribute_fields(
                object.to_mut(),
                self.profile,
                &self.attribute_fields,
                &resolver,
            )?;
        }

        // Scalar database references use the same refusal policy as the
        // ordinary brace codec. Empty strings already represent nil UUIDs.
        let resolve = |identity: &str| {
            if identity.is_empty() {
                Ok(String::new())
            } else {
                ibcmd_ir::typed_value::resolve_name_or_raw(identity, &resolver)
            }
        };
        for (id, value) in &self.object.fields {
            let resolved = match value {
                IrValue::Ref(identity)
                    if matches!(
                        object.kind,
                        ObjectKind::Constant
                            | ObjectKind::CommonAttribute
                            | ObjectKind::FunctionalOption
                    ) =>
                {
                    Some(IrValue::Ref(resolve(identity)?))
                }
                IrValue::Picture(PictureIr::Ref {
                    reference,
                    load_transparent,
                    pixel,
                }) if self.picture_lookup => reference
                    .strip_prefix(EXPLICIT_UUID_REFERENCE_PREFIX)
                    .map(|uuid| ibcmd_ir::picture_codec::resolve_reference(uuid, &resolver))
                    .transpose()?
                    .map(|reference| {
                        IrValue::Picture(PictureIr::Ref {
                            reference,
                            load_transparent: *load_transparent,
                            pixel: *pixel,
                        })
                    }),
                _ => None,
            };
            if let Some(value) = resolved {
                object.to_mut().set(*id, value);
            }
        }
        ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(&object, self.profile, &resolver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_format_schema::{ResolvedSchema, basic_db_object, catalog, document};
    use ibcmd_ir::{IrValue, MapResolver};

    #[test]
    fn common_template_names_validate_the_stored_action() -> Result<()> {
        use crate::metadata_model::brace::parse_row;

        let uuid = "11111111-0000-4000-8000-000000000001";
        let header = ibcmd_ir::md_header::MdObjectHeader::native(uuid, "Sample", vec![], "");
        let row = |tag, suffix: &str| {
            let revision = if tag == 5 {
                ibcmd_format_schema::md_object::MdHeaderRevision::V4
            } else {
                ibcmd_format_schema::md_object::MdHeaderRevision::V3
            };
            let stored = crate::metadata_model::brace::serialize(&header.encode_to(revision)?);
            parse_row(format!("{{1,{{{tag},{stored},0{suffix}}},0}}").as_bytes())
        };
        for (tag, suffix) in [(4, ""), (5, ",0"), (5, ",1"), (5, ",2"), (5, ",3")] {
            let names = export::object_names("CommonTemplate", &row(tag, suffix)?)?;
            assert_eq!(names.full_name, "CommonTemplate.Sample");
        }
        assert!(export::object_names("CommonTemplate", &row(5, ",4")?).is_err());
        Ok(())
    }

    #[test]
    fn catalog_input_by_string_accepts_its_explicit_attribute_uuid() -> Result<()> {
        use crate::metadata_model::compile_descriptor;
        use std::path::Path;

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
        let path = root.join("Catalogs/CovOwnedProducts.xml");
        let source = std::fs::read_to_string(&path)?;
        let context = DescriptorContext::new(&root, "2.21")?;
        let field = "Catalog.CovOwnedProducts.Attribute.UnitOfMeasure";
        let uuid = context.index.uuid_of(field).unwrap();
        assert!(!context.index.objects_by_uuid.contains_key(uuid));
        let compile = |target: &str| {
            let xml = source.replace(
                "Catalog.CovOwnedProducts.StandardAttribute.Description",
                target,
            );
            assert_ne!(xml, source);
            compile_descriptor("Catalog", &path, xml.as_bytes(), &context)
        };
        let expected = compile(field)?;
        assert_eq!(compile(uuid)?, expected);
        assert_eq!(compile(&format!("0:{uuid}"))?, expected);
        let other = context
            .index
            .uuid_of("Catalog.CovOwnedProductsAlt.Attribute.UnitOfMeasure")
            .unwrap();
        assert!(compile(&format!("0:{other}")).is_err());
        let missing = "30000000-0000-4000-8000-000000000999";
        assert!(compile(missing).is_err());
        compile(&format!("0:{missing}"))?;
        assert!(
            compile(
                "Catalog.CovOwnedProducts.TabularSection.Missing.StandardAttribute.Description"
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn style_revision_three_round_trips_as_an_independent_ir_leaf() -> Result<()> {
        use crate::metadata_model::{
            brace::parse_row, compile_descriptor, descriptor_for_dialect, types::tests::element,
        };
        use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};
        use std::path::Path;

        let codec = for_kind("Style").expect("Style must use the IR codec");
        assert_eq!(codec, IrCodec::Style);
        assert_eq!(codec.object_kind(), ObjectKind::Style);
        let uuid = "11111111-0000-4000-8000-000000000001";
        let original = element(&format!(
            r#"<Style uuid="{uuid}"><Properties><Name>Main</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Основной</v8:content></v8:item></Synonym><Comment>Sample</Comment></Properties></Style>"#
        ));
        let expected = parse_row(
            format!(
                r#"{{1,{{3,{{3,{{1,0,{uuid}}},"Main",{{1,"ru","Основной"}},"Sample",0,0,00000000-0000-0000-0000-000000000000,0}}}},0}}"#
            )
            .as_bytes(),
        )?;
        for &profile in ProfileId::ALL {
            let version = profile.xml_version();
            let xml = export::write_document(&original, version);
            let row = parse_row(&compile_descriptor(
                "Style",
                Path::new("Styles/Main.xml"),
                xml.as_bytes(),
                &DescriptorContext::standalone(version),
            )?)?;
            let expected_for_profile = descriptor_for_dialect(expected.clone(), version);
            assert_eq!(row, expected_for_profile);
            let (names, rendered) = export::prepare_independent_xml("Style", &row, version)
                .expect("Style exports without the name index");
            assert_eq!(names.full_name, "Style.Main");
            assert_eq!(names.uuid, uuid);
            assert_eq!(export::object_names("Style", &row)?, names);
            assert_eq!(rendered, xml);

            let resolver = MapResolver::default();
            let object = decode_row_ir(codec, &row, profile, &resolver)?;
            let edt = encode_edt_mdo(&object, profile)?;
            let decoded = decode_edt_mdo(edt.as_bytes(), ObjectKind::Style, profile)?;
            assert_eq!(
                encode_row_ir(codec, &decoded, profile, &resolver)?,
                expected_for_profile
            );
        }
        Ok(())
    }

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
    fn stored_use_respects_inherited_targets_and_rebinds_on_each_projection() -> Result<()> {
        use ibcmd_format_schema::{functional_options_parameter, md_object::F_NAME};
        let profile = ProfileId::V8_3_27;
        let target = "22222222-0000-4000-8000-000000000002";
        let mut object = IrObject::new(
            ObjectKind::FunctionalOptionsParameter,
            "11111111-0000-4000-8000-000000000001",
        );
        object.set(F_NAME, IrValue::Str("Scope".into()));
        object.set(
            functional_options_parameter::F_USE,
            IrValue::RefList(vec![target.into()]),
        );
        let row = encode_row_ir(
            IrCodec::FunctionalOptionsParameter,
            &object,
            profile,
            &MapResolver::default(),
        )?;
        let (_, stored) = DeferredDescriptor::prepare(
            functional_options_parameter::KIND,
            &row,
            profile.xml_version(),
        )
        .unwrap();
        let mut names = export::NameIndex::default();
        assert!(
            stored
                .render(&names)
                .unwrap_err()
                .to_string()
                .contains(target)
        );
        names.set_raw_unresolved_refs(true);
        assert!(stored.render(&names)?.contains(target));
        names.insert_name(target, "Catalog.Items");
        let xml = stored.render(&names)?;
        assert!(xml.contains("Catalog.Items") && !xml.contains(target));
        Ok(())
    }

    #[test]
    fn typed_value_reference_checks_predefined_and_base_owners() -> Result<()> {
        use crate::metadata_model::ExportResolver;
        use ibcmd_ir::typed_value::decode_design_time_ref;

        let ty = "11111111-0000-4000-8000-000000000001";
        let value = "22222222-0000-4000-8000-000000000002";
        let mut names = export::NameIndex::default();
        names.insert_type(ty, "CatalogRef.A");
        names.insert_predefined("Catalog.B", value, "Other");
        assert!(decode_design_time_ref(ty, value, &ExportResolver(&names)).is_err());
        names.insert_predefined("Catalog.A", value, "Local");
        assert_eq!(
            decode_design_time_ref(ty, value, &ExportResolver(&names))?,
            "Catalog.A.Local"
        );

        // An extension may lack an inherited value, but a known local
        // value from a different enum is not an unresolved reference.
        let mut extension = export::NameIndex::default();
        extension.set_raw_unresolved_refs(true);
        extension.insert_type(ty, "EnumRef.State");
        assert_eq!(
            decode_design_time_ref(ty, value, &ExportResolver(&extension))?,
            format!("{ty}.{value}")
        );
        extension.insert_name(value, "Enum.Other.EnumValue.Open");
        let error = decode_design_time_ref(ty, value, &ExportResolver(&extension)).unwrap_err();
        assert!(error.to_string().contains("does not belong to Enum.State"));

        let mut base = export::NameIndex::default();
        base.set_raw_unresolved_refs(true);
        base.insert_base_design_time_owner(ty, "Enum.State");
        base.insert_base_enum_owner(ty, "Enum.State");
        base.insert_base_known_id(value);
        base.insert_base_enum_value(value, "Enum.State", "Enum.State.EnumValue.Open");
        assert_eq!(
            decode_design_time_ref(ty, value, &ExportResolver(&base))?,
            "Enum.State.EnumValue.Open"
        );
        base.insert_base_enum_value(value, "Enum.Other", "Enum.Other.EnumValue.Open");
        assert!(decode_design_time_ref(ty, value, &ExportResolver(&base)).is_err());
        Ok(())
    }

    #[test]
    fn catalog_owner_stores_all_explicit_reduction_modes_in_revision_57() -> Result<()> {
        use ibcmd_ir::xml_codec::XmlNode;
        let resolver = MapResolver::default();
        let uuid = "11111111-0000-4000-8000-000000000001";
        let mdo = format!(r#"<Object uuid="{uuid}"><name>Example</name></Object>"#);
        let kind = ObjectKind::Catalog;
        let codec = IrCodec::Db(kind);
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
            let mut object = ibcmd_ir::edt_codec::decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
            for (i, ty) in ResolvedSchema::resolve_cached(kind, profile)
                .produced_types
                .iter()
                .enumerate()
            {
                let id = |n: usize| format!("33333333-0000-4000-8000-{n:012}");
                object.set_generated_type(ty.category, id(2 * i), id(2 * i + 1));
            }
            for mode in ["TransformValues", "DeleteData", "Deny", "Unknown"] {
                let node = XmlNode {
                    local: "StandardAttributes".into(),
                    children: vec![XmlNode {
                        local: "StandardAttribute".into(),
                        attrs: vec![("name".into(), "Owner".into())],
                        children: [
                            ("FillChecking", "DontCheck"),
                            ("CreateOnInput", "Auto"),
                            ("TypeReductionMode", mode),
                            ("QuickChoice", "Auto"),
                            ("ChoiceHistoryOnInput", "Auto"),
                            ("DataHistory", "Use"),
                            ("FullTextSearch", "Use"),
                        ]
                        .into_iter()
                        .map(|(tag, text)| XmlNode {
                            local: tag.into(),
                            text: text.into(),
                            ..Default::default()
                        })
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                let attributes =
                    ibcmd_ir::typed_value::decode_standard_attributes_xml(&node, &resolver)?;
                let field = basic_db_object::F_STANDARD_ATTRIBUTES;
                object.set(field, IrValue::StandardAttributes(attributes));
                let row = encode_db_row(
                    codec,
                    &object,
                    profile,
                    DbWriteCompat::Legacy8_3_24,
                    &resolver,
                );
                if mode == "Unknown" {
                    let message = row.unwrap_err().to_string();
                    assert!(
                        message
                            .contains("Catalog.StandardAttribute.Owner.TypeReductionMode Unknown"),
                        "{message}"
                    );
                    continue;
                }
                let row = row?;
                assert_eq!(row.at(&[1, 0]).and_then(Brace::as_atom), Some("57"));
                let decoded = decode_row_ir(codec, &row, profile, &resolver)?;
                let Some(IrValue::StandardAttributes(attrs)) = decoded.get(field) else {
                    panic!("missing standard attributes");
                };
                assert_eq!(attrs[0].type_reduction_mode.as_deref(), Some(mode));
            }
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
