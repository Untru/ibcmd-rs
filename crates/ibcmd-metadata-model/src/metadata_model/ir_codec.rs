//! Central registry for schema-driven metadata codecs.
//!
//! Kinds that have completed migration to `ibcmd-ir` provide XML/row decoding,
//! compilation, export and name extraction through one table instead of
//! scattered `if kind == ...` branches in the metadata-model dispatchers.

use std::borrow::Cow;

use anyhow::{Result, anyhow};
use ibcmd_format_schema::{ObjectKind, ProfileId};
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
    Catalog,
    Document,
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
            Self::Catalog => ObjectKind::Catalog,
            Self::Document => ObjectKind::Document,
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
        ibcmd_schema::metadata_kind::CATALOG_KIND => Some(IrCodec::Catalog),
        ibcmd_schema::metadata_kind::DOCUMENT_KIND => Some(IrCodec::Document),
        _ => None,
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
    let profile = profile_for_codec(codec, context)?;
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
    if codec == IrCodec::Interface {
        super::interface::validate_object_xml(object)?;
    }
    let profile = profile_for_codec(codec, context)?;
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
    // Normal headers need no allocation. Start copying the path only at
    // the first changed child, keeping already visited siblings intact.
    let mut out: Option<Vec<Brace>> = None;
    for (index, item) in items.iter().enumerate() {
        match normalize_854_headers(item) {
            Cow::Borrowed(_) if out.is_none() => {}
            normalized => out
                .get_or_insert_with(|| {
                    let mut children = Vec::with_capacity(items.len());
                    children.extend_from_slice(&items[..index]);
                    children
                })
                .push(normalized.into_owned()),
        }
    }
    out.map_or(Cow::Borrowed(node), |items| Cow::Owned(Brace::List(items)))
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
        IrCodec::Catalog => bc::decode_catalog_row(row, profile, resolver),
        IrCodec::Document => bc::decode_document_row(row, profile, resolver),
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
        IrCodec::IntegrationService => {
            bc::encode_integration_service_row(object, profile, resolver)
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
        IrCodec::Bot => bc::encode_bot_row(object, profile, resolver),
        IrCodec::WebSocketClient => bc::encode_websocket_client_row(object, profile, resolver),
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
#[derive(Default)]
struct NamesPassStyleResolver(std::cell::OnceCell<String>);

impl RefResolver for NamesPassStyleResolver {
    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        // A style or palette descriptor has a single typed value.
        (self.0.get_or_init(|| uuid.to_owned()) == uuid).then_some("StyleItem.__pending__")
    }
}

#[derive(Default)]
struct RawUnresolvedResolver {
    picture_lookup: std::cell::Cell<bool>,
}

impl RefResolver for RawUnresolvedResolver {
    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, _uuid: &str) -> Option<&str> {
        None
    }

    fn picture_name_of(&self, _uuid: &str) -> Option<&str> {
        self.picture_lookup.set(true);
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
        IrCodec::StyleItem | IrCodec::PaletteColor => decode_row_ir(
            codec,
            row,
            ProfileId::V8_5_1,
            &NamesPassStyleResolver::default(),
        )?,
        _ => decode_row_ir(
            codec,
            row,
            ProfileId::V8_3_27,
            &RawUnresolvedResolver::default(),
        )?,
    };
    object.names()
}

/// A decoded descriptor whose outgoing references still use stored identities.
/// No brace tree or rendered XML is retained alongside it.
pub struct DeferredDescriptor {
    object: IrObject,
    picture_lookup: bool,
    style_uuid: Option<String>,
    profile: ProfileId,
}

impl DeferredDescriptor {
    /// These codecs can preserve every unresolved reference, including a
    /// command's type pattern, without guessing a qualified name.
    pub fn prepare(kind: &str, row: &Brace, version: &str) -> Option<(export::ObjectNames, Self)> {
        let codec = for_kind(kind)?;
        let profile = super::profile_for_version(version).ok()?;
        let capture = RawUnresolvedResolver::default();
        let style = NamesPassStyleResolver::default();
        let object = match codec {
            IrCodec::StyleItem | IrCodec::PaletteColor => {
                decode_row_ir(codec, row, profile, &style)
            }
            IrCodec::Subsystem => ibcmd_ir::brace_codec::decode_subsystem_with_child_ids(
                normalize_854_headers(row).as_ref(),
                profile,
                &capture,
            ),
            IrCodec::CommonCommand | IrCodec::CommandGroup | IrCodec::Bot | IrCodec::WebService => {
                decode_row_ir(codec, row, profile, &capture)
            }
            _ => return None,
        }
        .ok()?;
        let names = object.names().ok()?;
        Some((
            names,
            Self {
                object,
                style_uuid: style.0.into_inner(),
                picture_lookup: capture.picture_lookup.get(),
                profile,
            },
        ))
    }

    pub fn render(&self, names: &export::NameIndex) -> Result<String> {
        use ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX;
        use ibcmd_ir::ir::{IrValue, PictureIr, XdtoPackageRef};

        let resolver = super::ExportResolver(names);
        let mut object = Cow::Borrowed(&self.object);
        if let Some(uuid) = &self.style_uuid {
            use ibcmd_ir::ir::{ColorIr, StyleValueIr};
            let full = names
                .name(uuid)
                .ok_or_else(|| anyhow!("unresolved StyleItem uuid {uuid}"))?;
            let name = full
                .strip_prefix("StyleItem.")
                .ok_or_else(|| anyhow!("{full} is not a StyleItem"))?;
            for value in object.to_mut().fields.values_mut() {
                match value {
                    IrValue::Color(ColorIr::Style(s))
                    | IrValue::StyleValue(StyleValueIr::Color(ColorIr::Style(s))) => {
                        name.clone_into(s)
                    }
                    IrValue::StyleValue(StyleValueIr::Font(font)) => {
                        font.reference = Some(format!("style:{name}"))
                    }
                    _ => {}
                }
            }
        }
        if !object.child_uuids.is_empty() && object.kind == ObjectKind::Subsystem {
            let children = ibcmd_ir::brace_codec::subsystem_child_names(&object, &resolver)?;
            object.to_mut().child_names = children;
        }
        // Lists here are Subsystem.Content and WebService.XDTOPackages.
        // Both allow raw unresolved UUIDs in the ordinary export resolver.
        for (id, value) in &self.object.fields {
            let resolved = match value {
                IrValue::Ref(reference) if object.kind == ObjectKind::CommonCommand => reference
                    .strip_prefix(EXPLICIT_UUID_REFERENCE_PREFIX)
                    .and_then(|uuid| names.name(uuid))
                    .map(|name| IrValue::Ref(name.to_owned())),
                IrValue::Picture(PictureIr::Ref {
                    reference,
                    load_transparent,
                    pixel,
                }) if self.picture_lookup => reference
                    .strip_prefix(EXPLICIT_UUID_REFERENCE_PREFIX)
                    .and_then(|uuid| names.name(uuid))
                    .map(|name| {
                        IrValue::Picture(PictureIr::Ref {
                            reference: name.to_owned(),
                            load_transparent: *load_transparent,
                            pixel: *pixel,
                        })
                    }),
                IrValue::RefList(ids) if !ids.is_empty() => Some(IrValue::RefList(
                    ids.iter()
                        .map(|id| names.name(id).unwrap_or(id).to_owned())
                        .collect(),
                )),
                IrValue::XdtoPackages(items) if !items.is_empty() => Some(IrValue::XdtoPackages(
                    items
                        .iter()
                        .map(|entry| match entry {
                            XdtoPackageRef::Reference(id) => {
                                XdtoPackageRef::Reference(names.name(id).unwrap_or(id).to_owned())
                            }
                            XdtoPackageRef::Namespace(_) => entry.clone(),
                        })
                        .collect(),
                )),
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
    fn db_references_use_the_export_indexes_raw_uuid_policy() {
        let profile = ProfileId::V8_3_27;
        let uuid = "11111111-0000-4000-8000-000000000001";
        let missing = "22222222-0000-4000-8000-000000000002";
        for (codec, field, value) in [
            (
                IrCodec::Catalog,
                catalog::F_OWNERS,
                IrValue::RefList(vec![missing.into()]),
            ),
            (
                IrCodec::Document,
                document::F_REGISTER_RECORDS,
                IrValue::RefList(vec![missing.into()]),
            ),
            (
                IrCodec::Catalog,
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
