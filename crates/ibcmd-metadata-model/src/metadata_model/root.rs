//! The Configuration object's own row, and the `root`, `version` and
//! `versions` rows an empty infobase needs beside it.
//!
//! The Configuration row is `{2,{<uuid>},7,<seven sections>,{{0,"",""}}}`.
//! The first section carries the `<Properties>` tuple and every section
//! lists the uuids of the configuration's child objects, one slot per
//! metadata class, in `<ChildObjects>` order. The tuple comes in three
//! stored shapes, all read by the platform:
//!
//! * `{67,...}`, 60 fields: a configuration kept in compatibility 8.3.24 or
//!   lower (БСП 3.1.11 as 8.3.27 stores it);
//! * `{68,...}`, 61 fields: 8.3.25 .. 8.3.27 (ERP УХ 3.3.3.3 under 8.3.27 and
//!   under 8.5, and every configuration 8.3.27.2214 builds from XML in the
//!   bundled native evidence);
//! * `{76,...}`, 77 fields: compatibility 8.5 (БСП 3.2.1 under 8.5.1).
//!
//! Every field was placed by comparing those rows with their `Configuration.xml`
//! and with the evidence corpora; a property whose place no corpus shows is
//! only accepted at the value every corpus has, and refused otherwise.

#[path = "root_export.rs"]
pub mod export;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_schema::configuration_mobile::FUNCTIONALITIES;
use ibcmd_schema::metadata_record_upgrades::LegacyConfigurationTableSpec;

use super::brace::{Brace, serialize_row};
use super::xml::{Element, MetadataXml};
use super::{ContextResolver, DescriptorContext, ObjectXml, localized, not_yet, parse_bool};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, configuration as cfg};
use ibcmd_ir::ir::IrValue;
use ibcmd_restructure::brace_list;
use ibcmd_restructure::configuration_service::CompatibilityMode;

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    match object.kind {
        ibcmd_schema::metadata_kind::CONFIGURATION_KIND => configuration(object, context, false),
        _ => Err(not_yet(object)),
    }
}

/// Validate the complete header before a byte-preserving DefaultRoles edit.
/// The lists following the property states depend on the wire revision.
pub fn adopted_property_count(header: &str) -> Result<usize> {
    let node = super::brace::parse_row_strict(header.as_bytes())?;
    let header = ibcmd_ir::MdObjectHeader::decode(&node)?;
    if header.belonging != ibcmd_ir::ObjectBelonging::Adopted {
        bail!("extension root header is not adopted");
    }
    Ok(header.property_states.len())
}

/// The stored shape of the Configuration `<Properties>` tuple, ordered from
/// the oldest shape to the newest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConfigurationShape {
    /// `{67,...}`: 60 fields.
    V67,
    /// `{68,...}`: 61 fields.
    V68,
    /// `{76,...}`: 77 fields, platform 8.5.
    V76,
}

impl ConfigurationShape {
    /// The shape a configuration of this compatibility is stored in.
    pub fn for_compatibility(compatibility: u32) -> Self {
        if compatibility >= 80500 {
            Self::V76
        } else if compatibility <= 80324 {
            Self::V67
        } else {
            Self::V68
        }
    }

    /// Stored revision and XML dialect can differ. For example an 8.5
    /// reader may be projecting a 68 root from an 8.3-compatible base.
    fn schema(self, v79: bool) -> &'static ResolvedSchema {
        let profile = match self {
            Self::V67 | Self::V68 => ProfileId::V8_3_27,
            Self::V76 if v79 => ProfileId::V8_5_4,
            Self::V76 => ProfileId::V8_5_1,
        };
        ResolvedSchema::resolve_cached(ObjectKind::Configuration, profile)
    }

    fn tag(self) -> i64 {
        match self {
            Self::V67 => 67,
            Self::V68 => 68,
            Self::V76 => 76,
        }
    }
}

/// What the service rows need to know about a tree's configuration.
#[derive(Clone, Debug)]
pub struct ConfigurationFacts {
    pub uuid: String,
    pub compatibility: u32,
    pub shape: ConfigurationShape,
    /// The restricted-compatibility features the configuration uses, the
    /// uuids `version` lists (see [`version_row`]).
    pub features: Vec<&'static str>,
}

/// Reads `Configuration.xml` for the service rows.
pub fn configuration_facts(xml: &[u8]) -> Result<ConfigurationFacts> {
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    if object.name != "Configuration" {
        bail!("expected <Configuration>, found <{}>", object.name);
    }
    let uuid = object
        .attr("uuid")
        .ok_or_else(|| anyhow!("<Configuration> has no uuid"))?
        .to_ascii_lowercase();
    let properties = object
        .child("Properties")
        .ok_or_else(|| anyhow!("<Configuration> has no <Properties>"))?;
    let compatibility = compatibility_of(properties, doc.version().unwrap_or("unspecified"))?;
    // The platform's feature "palette colors" (since 8.5.1; its uuid comes
    // from the platform registry). The platform keeps a registry of features
    // an older platform cannot use -- backend.dll 8.5.1.1150 builds it from
    // thirteen (uuid, packed version) pairs, twelve of them 8.3.9 .. 8.3.26
    // and this one 8.5.1 -- and, on save, lists in `version` those the
    // configuration's objects report using (its
    // `RestrictedCompatibilityUsedFeatures`). A platform that does not know a
    // listed uuid refuses the configuration ("Для использования этой
    // конфигурации требуется более новая версия платформы"). Every
    // PaletteColor object reports this one, unconditionally (the palette
    // colour class's feature method is the only code that names it). The 8.3
    // features are reported by other objects (web service operation
    // parameters, templates, ...) under conditions not worked out; no
    // measured configuration (БСП 8.3.24 and 8.5, ERP УХ 8.3.27) lists one.
    let uses_palette_colors = object
        .child("ChildObjects")
        .is_some_and(|children| children.children_named("PaletteColor").next().is_some());
    let uses_queues = object
        .child("ChildObjects")
        .is_some_and(|children| children.children_named("Queue").next().is_some());
    let mut features = Vec::new();
    if CompatibilityMode::from_stored(compatibility)?.uses_objects() {
        features.push(ibcmd_platform::feature_uuid(
            ibcmd_platform::FEATURE_V853_BASE,
        )?);
        if uses_queues {
            features.push(ibcmd_platform::feature_uuid(
                ibcmd_platform::FEATURE_QUEUES,
            )?);
        }
    } else if uses_palette_colors {
        features.push(ibcmd_platform::feature_uuid(
            ibcmd_platform::FEATURE_PALETTE_COLORS,
        )?);
    }
    Ok(ConfigurationFacts {
        uuid,
        compatibility,
        shape: if needs_current_root(properties, compatibility) {
            let dialect = doc.version().context("missing Configuration XML version")?;
            ConfigurationShape::for_compatibility(
                ibcmd_platform::of_xml_dialect(dialect).compatibility_packed(),
            )
        } else {
            ConfigurationShape::for_compatibility(compatibility)
        },
        features,
    })
}

/// `root`: `{2,<configuration uuid>,}`. A configuration 8.5 signed keeps a
/// signature in the third field; a load from XML has none to give, and an
/// unsigned root is what every 8.3.27 and 8.5 row of ERP УХ carries.
pub fn root_row(facts: &ConfigurationFacts) -> Vec<u8> {
    serialize_row(&brace_list![
        Brace::num(i64::from(
            ibcmd_restructure::configuration_service::CONFIGURATION_ROOT_FORMAT
        )),
        Brace::uuid(&facts.uuid),
        Brace::atom(""),
    ])
}

/// `version`: `{{<format>,0,{<compatibility>,<n>,{<feature uuid>}×n}}}`,
/// using the archive format and the configured restricted features.
/// Featureless 8.5.1 archives may use 217 even though file import on
/// 8.5.4 writes format 216 for this mode.
pub fn version_row(facts: &ConfigurationFacts) -> Result<Vec<u8>> {
    // The format follows the compatibility, not the tuple: the configuration
    // 8.5.1.1529 saved in the `{76,...}` tuple at compatibility 8.3.27 stores
    // `{216,0,{80327,0}}` (`home_page/one_column_v85/input.cf`).
    CompatibilityMode::from_stored(facts.compatibility)?.archive_version(&facts.features)
}

/// The measured native service format follows compatibility, independently
/// of the properties tuple shape. Shared by the writer and admission checks.
pub fn version_storage_format(
    compatibility: u32,
) -> Result<ibcmd_restructure::configuration_service::ConfigurationVersionFormat> {
    Ok(CompatibilityMode::from_stored(compatibility)?.archive_format())
}

/// Check the native service record against the same rule as its writer and
/// the selected platform's feature registry.
pub fn validate_service_version_plain(
    bytes: &[u8],
    compatibility: u32,
    xml_version: &str,
) -> Result<ibcmd_restructure::configuration_service::ConfigurationVersion> {
    use ibcmd_restructure::configuration_service::parse_version_plain;
    let version = parse_version_plain(bytes)?;
    anyhow::ensure!(
        version.compatibility == compatibility,
        "configuration version compatibility differs from its descriptor"
    );
    let format = ibcmd_platform::XmlFormat::from_dialect(xml_version)
        .ok_or_else(|| anyhow!("unsupported configuration service XML profile {xml_version}"))?;
    let platform = ibcmd_platform::for_xml_format(format)?;
    anyhow::ensure!(
        compatibility <= platform.compatibility_packed(),
        "configuration version requires a newer platform"
    );
    version.validate_layout(&platform)?;
    Ok(version)
}

/// `versions`: `{1,<count>,"",<uuid>,"<file>",<uuid>,...}` -- one generation
/// uuid for the configuration as a whole, then one per stored file, names in
/// byte order (`root`, `version` and `versions` included). Every stored
/// `versions` row lists exactly the Config rows beside it (dynamic-update
/// rows aside) and gives each its own uuid; the platform replaces a file's
/// uuid whenever it writes that file, so a freshly loaded configuration gets
/// a fresh uuid for every file.
pub fn versions_row(names: &[String], mut generation: impl FnMut() -> String) -> Vec<u8> {
    let mut sorted = names
        .iter()
        .map(String::as_str)
        .chain(["root", "version", "versions"])
        .collect::<Vec<_>>();
    sorted.sort_unstable();
    sorted.dedup();
    let mut items = Vec::with_capacity(sorted.len() * 2 + 4);
    items.push(Brace::num(1));
    items.push(Brace::num(sorted.len() as i64 + 1));
    items.push(Brace::str(""));
    items.push(Brace::uuid(&generation()));
    for name in sorted {
        items.push(Brace::str(name));
        items.push(Brace::uuid(&generation()));
    }
    serialize_row(&Brace::List(items))
}

use ibcmd_format_schema::configuration_root::{
    ROOT_ENVELOPE_TAG, ROOT_SECTIONS as SECTIONS, RootSectionWrapper as Wrapper,
    RootSlotSince as SlotSince, RootSlotSpec as Slot,
};

fn slot_in_shape(slot: &Slot, shape: ConfigurationShape, v79: bool) -> bool {
    match slot.since {
        SlotSince::Always => true,
        SlotSince::V68 => shape != ConfigurationShape::V67,
        SlotSince::V76 => shape == ConfigurationShape::V76,
        SlotSince::V79 => shape == ConfigurationShape::V76 && v79,
    }
}

/// The seven section class UUIDs in canonical Configuration row order.
pub fn section_class_ids() -> [&'static str; 7] {
    std::array::from_fn(|i| SECTIONS[i].class_id)
}

/// The class uuid of the section that holds the configuration's own
/// properties; its contained object is the managed-application module group
/// that the configuration's modules, help and interface assets are stored
/// under.
pub const MODULE_GROUP_CLASS_ID: &str =
    ibcmd_format_schema::configuration_root::MODULE_GROUP_CLASS_ID;

const PERMISSION_CLASS_ID: &str = ibcmd_format_schema::configuration_root::PERMISSION_CLASS_ID;
const SHARE_REQUEST_TYPE_CLASS_ID: &str =
    ibcmd_format_schema::configuration_root::SHARE_REQUEST_TYPE_CLASS_ID;

fn v79_tail_from_xml(p: &Element, extension: bool, compatibility: u32) -> Result<[Brace; 4]> {
    let missing_vec = p
        .child(cfg::F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0)
        .map(|el| {
            el.children
                .iter()
                .map(|c| (c.name.as_str(), c.text.as_str()))
                .collect::<Vec<_>>()
        });
    ibcmd_ir::v79_tail::encode_v79_tail_from_xml(
        p.child(cfg::F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0)
            .map(|e| e.text.as_str()),
        missing_vec.as_deref(),
        p.child(cfg::F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0)
            .map(|e| e.text.as_str()),
        p.child(cfg::F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE.0)
            .map(|e| e.text.as_str()),
        extension,
        compatibility,
    )
}

pub(super) fn configuration(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
    fresh: bool,
) -> Result<Brace> {
    let properties = object.properties()?;
    let compatibility = compatibility_of(properties, &context.version)?;
    let shape = configuration_shape(object, context)?;
    let contained = contained_objects(object.element, &object.uuid);
    let children = child_objects(object, context)?;

    let v79 = context.platform().xml_format() == ibcmd_platform::XmlFormat::V2_22;
    // Every child kind must have a slot in this shape.
    let known = SECTIONS
        .iter()
        .flat_map(|section| section.slots.iter())
        .filter(|slot| slot_in_shape(slot, shape, v79))
        .filter_map(|slot| slot.kind)
        .collect::<BTreeSet<_>>();
    if let Some((kind, _)) = children
        .iter()
        .find(|(kind, _)| !known.contains(kind.as_str()))
    {
        bail!("Configuration lists {kind} objects, which a {shape:?} row has no slot for");
    }

    let mut row = vec![
        Brace::atom(ROOT_ENVELOPE_TAG),
        brace_list![Brace::uuid(&object.uuid)],
        Brace::num(SECTIONS.len() as i64),
    ];
    for section in &SECTIONS {
        let contained_id = contained
            .iter()
            .find(|(class, _)| class == section.class_id)
            .map(|(_, id)| id.as_str())
            .ok_or_else(|| {
                anyhow!(
                    "Configuration has no <xr:ContainedObject> of class {}",
                    section.class_id
                )
            })?;
        let slots = section
            .slots
            .iter()
            .filter(|slot| slot_in_shape(slot, shape, v79))
            .map(|slot| {
                let uuids = slot
                    .kind
                    .and_then(|kind| children.iter().find(|(k, _)| k == kind))
                    .map(|(_, uuids)| uuids.as_slice())
                    .unwrap_or_default();
                let mut items = vec![Brace::atom(slot.class_id), Brace::num(uuids.len() as i64)];
                items.extend(uuids.iter().map(|uuid| Brace::uuid(uuid)));
                Brace::List(items)
            })
            .collect::<Vec<_>>();
        let count = Brace::num(slots.len() as i64);
        let identity = brace_list![Brace::num(1), Brace::num(0), Brace::uuid(contained_id)];
        let body = match section.wrapper {
            Wrapper::Properties => {
                let tuple =
                    properties_tuple(object, context, shape, compatibility, contained_id, fresh)?;
                let mut items = vec![Brace::num(1), tuple, count];
                items.extend(slots);
                Brace::List(items)
            }
            Wrapper::Directory => {
                let mut forms = properties.children_named("DefaultConstantsForm");
                let form = match forms.next() {
                    Some(element)
                        if forms.next().is_some()
                            || !element.children.is_empty()
                            || !element.attrs.is_empty() =>
                    {
                        bail!("Configuration.DefaultConstantsForm must be a CommonForm reference");
                    }
                    Some(element) if !element.text.trim().is_empty() => {
                        let id = resolve(
                            element.text.trim(),
                            ibcmd_schema::metadata_kind::COMMON_FORM_KIND,
                            context,
                        )
                        .context("Configuration.DefaultConstantsForm")?;
                        Brace::uuid(&id)
                    }
                    _ => Brace::nil_uuid(),
                };
                let mut items = vec![Brace::num(1), brace_list![identity, form], count];
                items.extend(slots);
                brace_list![Brace::num(6), Brace::List(items)]
            }
            Wrapper::Zero => {
                let mut items = vec![Brace::num(1), brace_list![Brace::num(0), identity], count];
                items.extend(slots);
                Brace::List(items)
            }
            Wrapper::Direct => {
                let mut items = vec![Brace::num(1), brace_list![identity], count];
                items.extend(slots);
                Brace::List(items)
            }
        };
        row.push(brace_list![Brace::atom(section.class_id), body]);
    }
    // Every Config-stored 8.3 row ends with the bare footer; a CF-built one
    // and БСП 8.5's carry `{1,"",""},{<n>}` instead, a counter no source
    // holds.
    row.push(brace_list![brace_list![
        Brace::num(0),
        Brace::str(""),
        Brace::str(""),
    ]]);
    Ok(Brace::List(row))
}

/// `<xr:ContainedObject>` pairs: (class id, object id).
///
/// When `<InternalInfo>` is present, its `<xr:ContainedObject>` entries are
/// used verbatim and every section class must appear there. When a minimal
/// hand-authored `Configuration.xml` omits `<InternalInfo>`, deterministic
/// section identities are derived from the configuration UUID and section class
/// UUID so base-free bootstrap remains reproducible.
pub(super) fn contained_objects(element: &Element, config_uuid: &str) -> Vec<(String, String)> {
    if let Some(info) = element.child("InternalInfo") {
        return info
            .children_named("ContainedObject")
            .map(|contained| {
                (
                    contained
                        .child_text("ClassId")
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase(),
                    contained
                        .child_text("ObjectId")
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase(),
                )
            })
            .collect();
    }
    SECTIONS
        .iter()
        .map(|section| {
            let derived = derived_contained_object_id(config_uuid, section.class_id);
            (section.class_id.to_owned(), derived)
        })
        .collect()
}

/// Stable identity for a contained object a stored Configuration row omits.
/// A six-section 2.0..2.9.1 row predates the IntegrationService section; the
/// target XML still lists its ContainedObject entry.
pub(super) fn derived_contained_object_id(config_uuid: &str, class_id: &str) -> String {
    ibcmd_compiler_families::compiler::identity::derive_generation_uuid_v8(
        b"configuration-contained-object",
        &[config_uuid.as_bytes(), class_id.as_bytes()],
    )
    .to_string()
}

/// `<ChildObjects>` by kind, uuids in document order.
fn child_objects(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
) -> Result<Vec<(String, Vec<String>)>> {
    let mut by_kind: Vec<(String, Vec<String>)> = Vec::new();
    let Some(children) = object.child_objects() else {
        return Ok(by_kind);
    };
    for child in &children.children {
        let full = format!("{}.{}", child.name, child.text.trim());
        let uuid = context
            .index
            .objects
            .get(&full)
            .map(|entry| entry.uuid.clone())
            .ok_or_else(|| anyhow!("Configuration lists {full}, which the tree has no XML for"))?;
        match by_kind.iter_mut().find(|(kind, _)| *kind == child.name) {
            Some((_, uuids)) => uuids.push(uuid),
            None => by_kind.push((child.name.clone(), vec![uuid])),
        }
    }
    Ok(by_kind)
}

/// `Version8_3_24` -> `80324`.
fn compatibility_of(properties: &Element, dialect: &str) -> Result<u32> {
    // An extension's root has no CompatibilityMode; its objects follow its
    // own ConfigurationExtensionCompatibilityMode (`cf load` of an object
    // added to an extension).
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout as Layout;
    let text = match properties
        .child_text(cfg::F_COMPATIBILITY_MODE.0)
        .map(str::trim)
    {
        Some(Layout::DISABLED_CONFIGURATION_MODE) if dialect != ProfileId::V8_5_4.xml_version() => {
            bail!(
                "Configuration.CompatibilityMode DontUse has unsupported storage in XML {dialect}: no packed version is defined for this mode"
            )
        }
        Some(text) => text,
        None => properties
            .child_text(cfg::F_CONFIG_EXT_COMPAT_MODE.0)
            .ok_or_else(|| anyhow!("Configuration.CompatibilityMode is missing in XML {dialect}"))?
            .trim(),
    };
    if properties.child(cfg::F_COMPATIBILITY_MODE.0).is_some()
        && cfg::ROOT_COMPATIBILITY_SENTINELS
            .from_xml(Some(text))
            .is_some()
    {
        super::profile_for_version(dialect)?;
        return CompatibilityMode::from_xml(text)
            .map(CompatibilityMode::packed)
            .context("unknown Configuration.CompatibilityMode sentinel");
    }
    pack_version(text, dialect)
        .ok_or_else(|| anyhow!("Configuration.CompatibilityMode {text:?} is not VersionX_Y_Z"))
}

/// Stored sentinel for Version8_1 compatibility on both 8.3.27 and 8.5.1.
pub const VERSION_8_1_PACKED: u32 = CompatibilityMode::ORDINARY_ONLY.packed();

fn pack_version(text: &str, dialect: &str) -> Option<u32> {
    let profile = ProfileId::from_xml_version(dialect)?;
    CompatibilityMode::from_xml_for(text, profile).map(CompatibilityMode::packed)
}

fn measured_extension_mode(profile: ProfileId, declared: &str) -> Option<u32> {
    let mode = pack_version(declared, profile.xml_version())?;
    match (profile, mode) {
        (ProfileId::V8_5_1 | ProfileId::V8_5_4, 80327 | 80501) | (ProfileId::V8_5_4, 80504) => {
            Some(mode)
        }
        _ => None,
    }
}

/// Warn only for an explicit declaration outside the measured V76/V79
/// combinations. An absent property has no independently measured default.
pub fn fresh_extension_mode_warning(
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Option<String>> {
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;
    if context.index.compatibility_mode.as_deref()
        != Some(ConfigurationRecordLayout::ELEVATED_CONFIGURATION_MODE)
        || !super::common::stores_layout_8_5_1(context)
    {
        return Ok(None);
    }
    let document = MetadataXml::parse(xml)?;
    let properties = document
        .object()?
        .child("Properties")
        .context("missing Configuration properties")?;
    let declared = text_of(properties, cfg::F_CONFIG_EXT_COMPAT_MODE.0);
    let profile = super::profile_for_version(&context.version)?;
    Ok((!declared.is_empty() && measured_extension_mode(profile, declared).is_none()).then(|| {
        format!("ConfigurationExtensionCompatibilityMode {declared:?} is unsupported for {profile:?}. The stored extension mode follows CompatibilityMode.")
    }))
}

fn text_of<'a>(properties: &'a Element, name: &str) -> &'a str {
    properties
        .child_text(name)
        .map(str::trim)
        .unwrap_or_default()
}

/// An element that may be absent or empty, or else must hold one of
/// `expected`.
fn require_default(
    properties: &Element,
    name: &str,
    expected: &[&str],
    dialect: &str,
) -> Result<()> {
    let Some(element) = properties.child(name) else {
        return Ok(());
    };
    let text = element.text.trim();
    if element.children.is_empty() && (text.is_empty() || expected.contains(&text)) {
        return Ok(());
    }
    let found = if element.children.is_empty() {
        text.to_string()
    } else {
        format!("<{} children>", element.children.len())
    };
    let supported = if expected.is_empty() {
        "an empty element".to_owned()
    } else {
        expected.join(" or ")
    };
    bail!(
        "Configuration.{name} {found:?} has unsupported storage in XML {dialect}: the root writer can only preserve {supported}"
    )
}

fn resolve(text: &str, kind: &str, context: &DescriptorContext) -> Result<String> {
    if ibcmd_ir::typed_value::explicit_unbound_uuid(text, &ContextResolver(context)) {
        return Ok(text.to_ascii_lowercase());
    }
    if !text.starts_with(&format!("{kind}.")) {
        bail!("{text} is not a {kind}");
    }
    context
        .index
        .uuid_of(text)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("{text} is not in the tree"))
}

// A V67 tuple cannot retain the terminal block-storage flag. Native
// imports of Use keep the writer's root even in a lower compatibility mode.
fn needs_current_root(properties: &Element, compatibility: u32) -> bool {
    compatibility == VERSION_8_1_PACKED
        || cfg::ROOT_COMPATIBILITY_SENTINELS
            .from_xml(Some(text_of(properties, cfg::F_COMPATIBILITY_MODE.0)))
            .is_some()
        || (ConfigurationShape::for_compatibility(compatibility) == ConfigurationShape::V67
            && properties
                .child_text(cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE.0)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .is_some_and(|value| {
                    cfg::field_default(cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE)
                        .is_some_and(|(_, default)| value != default)
                }))
}

/// 2.21 trees without a managed form body still need a storage decision.
/// Ordinary forms in the small legacy-mode sets have record 14 alongside
/// a V76 root. A missing base mode keeps the writer layout for extensions.
pub(super) fn minimum_shape_2_21(properties: &Element, dialect: &str) -> ConfigurationShape {
    if properties.child(cfg::F_COMPATIBILITY_MODE.0).is_none() {
        return ConfigurationShape::V76;
    }
    match compatibility_of(properties, dialect) {
        Ok(compatibility) if !needs_current_root(properties, compatibility) => {
            ConfigurationShape::for_compatibility(compatibility)
        }
        _ => ConfigurationShape::V76,
    }
}

pub(super) fn configuration_shape(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
) -> Result<ConfigurationShape> {
    let compatibility = compatibility_of(object.properties()?, &context.version)?;
    // Old compatibility does not imply a legacy root layout. Both measured
    // Version8_1 configurations use the writing platform's current shape.
    if needs_current_root(object.properties()?, compatibility) {
        return Ok(ConfigurationShape::for_compatibility(
            context.platform().compatibility_packed(),
        ));
    }
    Ok(if super::common::stores_layout_8_5_1(context) {
        ConfigurationShape::V76
    } else {
        ConfigurationShape::for_compatibility(compatibility)
    })
}

fn validate_stored_controls(model: &ibcmd_ir::IrObject) -> Result<()> {
    if let Some(IrValue::EnumList(values)) = model.get(cfg::F_USE_PURPOSES)
        && let Some(value) = values
            .iter()
            .find(|name| cfg::ROOT_STORED_PURPOSES.from_xml(Some(name)).is_none())
    {
        bail!(
            "Configuration.{} {value:?} has no known stored code",
            cfg::F_USE_PURPOSES.0
        );
    }
    Ok(())
}

/// Normalize the early XML vocabulary before projecting fields through
/// the storage schema. Canonical input can keep borrowing the source DOM.
fn source_properties<'a>(
    input: &'a Element,
    dialect: &str,
) -> Result<std::borrow::Cow<'a, Element>> {
    use ibcmd_schema::configuration_v85_projection::{
        BINARY_DATA_STORAGE_PROPERTIES, BINARY_DATA_STORAGE_XML_VALUES, early_221_alias,
    };
    let mut result = std::borrow::Cow::Borrowed(input);
    for (index, child) in input.children.iter().enumerate() {
        let name = child.name.as_str();
        let alias = early_221_alias(name);
        let storage = BINARY_DATA_STORAGE_PROPERTIES.contains(&name);
        if alias.is_none() && !storage {
            continue;
        }
        if (alias.is_some() && dialect != ibcmd_platform::XmlFormat::V2_21.as_str())
            || !child.attrs.is_empty()
            || !child.children.is_empty()
        {
            bail!("Configuration.{name} requires a scalar property in XML 2.21");
        }
        if input.children_named(name).nth(1).is_some()
            || alias.is_some_and(|key| input.child(key).is_some())
        {
            bail!("Configuration.{name} duplicates another property");
        }
        if let Some(canonical) = alias {
            result.to_mut().children[index].name = canonical.to_owned();
        } else if !BINARY_DATA_STORAGE_XML_VALUES.contains(&child.text.trim()) {
            bail!(
                "Configuration.{name} has unsupported storage in XML {dialect}: expected DontUse or Use"
            );
        }
    }
    Ok(result)
}

// The platform stores the qualified XML text itself, not a UUID.
fn validate_appearance_template(value: &str) -> Result<()> {
    if !value.is_empty()
        && value
            .strip_prefix("CommonTemplate.")
            .is_none_or(str::is_empty)
    {
        bail!("Configuration.DefaultReportAppearanceTemplate has unknown target {value:?}");
    }
    Ok(())
}

fn properties_tuple(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
    shape: ConfigurationShape,
    compatibility: u32,
    module_group: &str,
    fresh: bool,
) -> Result<Brace> {
    let canonical = source_properties(object.properties()?, &context.version)?;
    let p = canonical.as_ref();
    // Only these properties are default-only. Other entries in the schema's
    // default block already have their own codecs (for example DefaultRoles).
    let defaults = ibcmd_schema::configuration_properties_evidenced_default_block_policy();
    for name in [
        "RequiredMobileApplicationPermissions",
        "DatabaseTablespacesUseMode",
    ] {
        use ibcmd_schema::ConfigurationPropertyEvidencedDefault::{Empty, Text};
        let expected = match defaults.evidenced_default_property(name) {
            Some(Empty) => None,
            Some(Text(text)) => Some(text),
            _ => bail!("Configuration.{name} has no scalar default in the schema"),
        };
        require_default(p, name, expected.as_slice(), &context.version)?;
    }
    if shape != ConfigurationShape::V76 {
        // The compact direct model must also refuse non-default values.
        // Public descriptor compilation independently checks expanded names
        // and attributes before this compact model discards namespaces.
        for (name, expected) in ibcmd_schema::configuration_v85_projection::DEFAULT_PROPERTIES {
            let mut values = p.children_named(name);
            if let Some(element) = values.next() {
                if !ibcmd_schema::configuration_v85_projection::supports_xml_dialect(
                    &context.version,
                ) {
                    bail!("Configuration <{name}> older-layout projection requires XML 2.21");
                }
                if values.next().is_some()
                    || !element.attrs.is_empty()
                    || !element.children.is_empty()
                {
                    bail!("Configuration <{name}> is not one scalar older-layout projection");
                }
                let expected = match expected {
                    ibcmd_schema::ConfigurationPropertyEvidencedDefault::Empty => "",
                    ibcmd_schema::ConfigurationPropertyEvidencedDefault::Text(text) => text,
                    ibcmd_schema::ConfigurationPropertyEvidencedDefault::Block(_) => {
                        bail!("Configuration <{name}> has no scalar older-layout projection")
                    }
                };
                if element.text.trim() != expected {
                    bail!("Configuration <{name}> cannot be retained in an older layout");
                }
            }
        }
    } else {
        use cfg::WindowMigration as Pair;
        for (name, expected) in [
            (
                cfg::F_WINDOWS_OPEN_VARIANT.0,
                &[Pair::TABS.window, Pair::DIALOGS.window][..],
            ),
            (
                cfg::F_INTERFACE_MIGRATION.0,
                &[Pair::TABS.migration, Pair::DIALOGS.migration][..],
            ),
        ] {
            require_default(p, name, expected, &context.version)?;
        }
    }

    if let Some(template) = p.child(cfg::F_APPEARANCE_TEMPLATE.0) {
        if !template.children.is_empty() || !template.attrs.is_empty() {
            bail!("Configuration.DefaultReportAppearanceTemplate requires scalar text");
        }
        validate_appearance_template(&template.text)?;
    }
    let functionalities = mobile_functionalities(p)?;
    let permissions = permissions_of(&functionalities);
    let legacy_permissions = legacy_permissions_of(&functionalities);
    let messages = mobile_permission_messages(p)?;
    if shape == ConfigurationShape::V67 && !messages.is_empty() {
        bail!("permission messages require the complete mobile functionality table");
    }
    let legacy_messages = messages
        .iter()
        .map(|(id, description)| {
            ibcmd_schema::configuration_mobile::legacy_permission_id(*id)
                .map(|legacy| (legacy, description))
                .ok_or_else(|| anyhow!("mobile permission has no measured legacy capability"))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    validate_interface_edition(p, &context.version, shape)?;
    let unsupported = |reason: anyhow::Error| {
        anyhow!(
            "unsupported storage in XML {} for {shape:?}: {reason}",
            context.version
        )
    };
    validate_interface_layout(p, shape, context.platform().xml_format()).map_err(unsupported)?;

    let v79 = context.platform().xml_format() == ibcmd_platform::XmlFormat::V2_22;
    let schema = shape.schema(v79);
    // The stored header identifies the module group, not the root row.
    // Project only the property subtree. ChildObjects is the section
    // registry of out-of-line rows validated by configuration().
    use ibcmd_ir::xml_codec::XmlNode;
    let mut props = super::xml_node_from_element(p);
    props.children.retain(|node| {
        let Some(spec) = schema.field_by_xml(&node.local) else {
            return false;
        };
        // Empty scalar properties on a minimal tree take their declared
        // defaults. The root writer computes both compatibility values.
        !(matches!(
            spec.id,
            cfg::F_COMPATIBILITY_MODE | cfg::F_CONFIG_EXT_COMPAT_MODE
        ) || (spec.xml.default_xml.is_some()
            && node.text.trim().is_empty()
            && node.children.is_empty()))
    });
    let doc = XmlNode {
        local: "MetaDataObject".into(),
        children: vec![XmlNode {
            local: "Configuration".into(),
            attrs: vec![("uuid".into(), module_group.into())],
            children: vec![props],
            ..Default::default()
        }],
        ..Default::default()
    };
    let resolver = ContextResolver(context);
    let mut ir = ibcmd_ir::xml_codec::decode_metadata_xml_node(
        &doc,
        schema.kind,
        schema.profile,
        true,
        &resolver,
    )?;
    let extension = ir.is_adopted() || ir.get(cfg::F_EXTENSION_PURPOSE).is_some();
    validate_stored_controls(&ir).map_err(unsupported)?;
    let extension_compatibility = if extension {
        pack_version(
            text_of(p, cfg::F_CONFIG_EXT_COMPAT_MODE.0),
            &context.version,
        )
        .context("extension compatibility must be VersionX_Y_Z")?
    } else if needs_current_root(p, compatibility) {
        context.platform().compatibility_packed()
    } else if fresh && shape == ConfigurationShape::V76 {
        // Fresh 76/79 roots in Version8_3_27 mode retain the declared
        // extension mode. Even 8.5.4 can store 8.5.1 and re-export 8.5.4.
        // No independent default was measured. Missing, empty and
        // unrecognized values retain the previous main-mode fallback.
        let declared = text_of(p, cfg::F_CONFIG_EXT_COMPAT_MODE.0);
        measured_extension_mode(schema.profile, declared).unwrap_or(compatibility)
    } else {
        compatibility
    };
    let writer = super::profile_for_version(&context.version)?;
    let sentinel = cfg::ROOT_COMPATIBILITY_SENTINELS
        .from_xml(p.child_text(cfg::F_COMPATIBILITY_MODE.0).map(str::trim))
        .filter(|_| !extension);
    let mode = match sentinel.and_then(|entry| entry.xml) {
        Some(name) => name.to_owned(),
        None => CompatibilityMode::stored_xml_name(compatibility, writer)?,
    };
    ir.set(cfg::F_COMPATIBILITY_MODE, IrValue::Enum(Some(mode)));
    ir.set(
        cfg::F_CONFIG_EXT_COMPAT_MODE,
        IrValue::Enum(Some(CompatibilityMode::stored_xml_name(
            extension_compatibility,
            writer,
        )?)),
    );
    if ir.get(cfg::F_EXTENSION_PURPOSE).is_none() {
        // Sparse EDT extensions may omit Patch. Native root rows instead
        // reserve the Customization code, even without an extension.
        let purpose = if extension { "Patch" } else { "Customization" };
        ir.set(
            cfg::F_EXTENSION_PURPOSE,
            IrValue::Enum(Some(purpose.into())),
        );
    }
    if ir.get(cfg::F_KEEP_MAPPING).is_none() {
        ir.set(cfg::F_KEEP_MAPPING, IrValue::Bool(!extension));
    }
    let first_role = ir
        .get(cfg::F_DEFAULT_ROLES)
        .and_then(IrValue::as_ref_list)
        .and_then(|roles| roles.first())
        .map(|name| resolve(name, "Role", context))
        .transpose()?;
    if let Some(refs) = ir.get(cfg::F_CONTENT).and_then(IrValue::as_ref_list) {
        for name in refs {
            if context.index.uuid_of(name).is_none() {
                bail!("Configuration Content: {name} is not in the tree");
            }
        }
    }

    // Only non-property members are supplied here, in the schema's
    // DeferredUnmodeled order. The common encoder verifies the count.
    let mut extra = vec![
        first_role
            .as_deref()
            .map_or_else(Brace::nil_uuid, Brace::uuid),
        permission_table(
            &permissions,
            functionalities.contains(&40),
            &legacy_messages,
        ),
        Brace::str(if extension {
            text_of(p, "NamePrefix")
        } else {
            ""
        }),
        permission_flags(&legacy_permissions, &legacy_messages),
        functionality_table(&functionalities, shape, &messages),
        mobile_urls(p).context("Configuration.MobileApplicationURLs")?,
        share_request_types(p)?,
    ];
    if !v79 {
        for &prop in ibcmd_ir::v79_tail::V79_ONLY_PROPERTIES {
            if p.child(prop).is_some() {
                bail!("Configuration.{prop} requires XML 2.22");
            }
        }
    }
    if shape == ConfigurationShape::V76 {
        let pair = v76_window_and_migration(p, schema.profile)?;
        extra.extend([Brace::num(pair.code), Brace::num(pair.code)]);
        if v79 {
            extra.extend(v79_tail_from_xml(p, extension, extension_compatibility)?);
        }
    }
    if extension || compatibility != VERSION_8_1_PACKED {
        ibcmd_ir::validate_profile_compatibility(&ir, schema.profile)?;
    }
    let mut tuple = ibcmd_ir::brace_codec::encode_configuration_storage(
        &ir,
        schema,
        &resolver,
        writer,
        &mut extra.into_iter(),
    )?;
    if let Some(entry) = sentinel {
        let slot =
            cfg::property_slot(cfg::F_COMPATIBILITY_MODE).context("missing compatibility slot")?;
        let fields = tuple.as_list_mut().context("configuration properties")?;
        fields[slot] = Brace::atom(entry.brace);
    }
    if shape == ConfigurationShape::V67 {
        // 8.3.27 with older compatibility omits just the V68 terminal flag.
        let fields = tuple.as_list_mut().context("configuration properties")?;
        let default = cfg::BINARY_DATA_BLOCK_STORAGE_USE_MODE_VALUES
            .from_xml(Some("DontUse"))
            .context("BinaryDataBlockStorageUseMode has no DontUse default")?
            .brace;
        if fields.last().and_then(Brace::as_atom) != Some(default) {
            bail!("Configuration BinaryDataBlockStorageUseMode requires the V68 tuple shape");
        }
        fields.pop();
        fields[0] = Brace::num(shape.tag());
    }
    Ok(tuple)
}

fn v76_window_and_migration(p: &Element, profile: ProfileId) -> Result<cfg::WindowMigration> {
    let value = |id: ibcmd_format_schema::FieldId| p.child(id.0).map(|child| child.text.trim());
    let window = value(cfg::F_WINDOWS_OPEN_VARIANT);
    let migration = value(cfg::F_INTERFACE_MIGRATION);
    cfg::WindowMigration::from_xml(profile, window, migration).ok_or_else(|| {
        let defaults = cfg::WindowMigration::TABS;
        anyhow!(
            "Configuration <{}> {:?} with <{}> {:?}: no 8.5 tuple on record stores them",
            cfg::F_WINDOWS_OPEN_VARIANT.0,
            window.filter(|s| !s.is_empty()).unwrap_or(defaults.window),
            cfg::F_INTERFACE_MIGRATION.0,
            migration
                .filter(|s| !s.is_empty())
                .unwrap_or(defaults.migration),
        )
    })
}

/// Refuse a known interface lexeme unavailable in the selected XML edition.
/// Paired V76 modes and single-coordinate legacy V68 modes have separate
/// edition vocabularies.
pub(crate) fn validate_interface_edition(
    p: &Element,
    dialect: &str,
    shape: ConfigurationShape,
) -> Result<()> {
    if let Some(mode) = ibcmd_schema::configuration_root::V76InterfaceCompatibility::from_xml_name(
        text_of(p, "InterfaceCompatibilityMode"),
    ) {
        let supported = if dialect.is_empty() || shape == ConfigurationShape::V76 {
            mode.supports_xml_dialect(dialect)
        } else {
            mode.supports_single_coordinate_xml_dialect(dialect)
        };
        if !supported {
            bail!(
                "Configuration <InterfaceCompatibilityMode> {} requires XML 2.21; selected edition is {dialect}",
                mode.xml_name()
            );
        }
    }
    Ok(())
}

/// A V76 writer only accepts the measured interface pairs and their
/// established compatibility contexts. The schema maps the actual codes.
fn validate_interface_layout(
    p: &Element,
    shape: ConfigurationShape,
    format: ibcmd_platform::XmlFormat,
) -> Result<()> {
    let text = text_of(p, "InterfaceCompatibilityMode");
    if text.is_empty() {
        return Ok(());
    }
    if shape == ConfigurationShape::V76 {
        use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout as Layout;
        if text == Layout::LEGACY_INTERFACE_MODE
            && (text_of(p, "CompatibilityMode") == Layout::LEGACY_CONFIGURATION_MODE
                || (format == ibcmd_platform::XmlFormat::V2_22
                    && (text_of(p, "CompatibilityMode") == Layout::ELEVATED_CONFIGURATION_MODE
                        || (p.child("CompatibilityMode").is_none()
                            && p.child("ConfigurationExtensionCompatibilityMode").is_some()))))
        {
            return Ok(());
        }
        if ibcmd_schema::configuration_root::V76InterfaceCompatibility::from_xml_name(text)
            .is_none()
        {
            bail!(
                "Configuration.{} {text:?} has no known V76 pair",
                cfg::F_INTERFACE_COMPAT_MODE.0
            );
        }
    } else if text
        != ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::LEGACY_INTERFACE_MODE
        && !ibcmd_schema::configuration_root::V76InterfaceCompatibility::from_xml_name(text)
            .is_some_and(|mode| {
                mode.supports_single_coordinate_xml_dialect(ProfileId::V8_3_27.xml_version())
            })
    {
        bail!(
            "Configuration.{} {text:?} has no known stored code",
            cfg::F_INTERFACE_COMPAT_MODE.0
        );
    }
    Ok(())
}

/// `<UsedMobileApplicationFunctionalities>`: the ids in use. A name the XML
/// leaves out is off. The public descriptor route first validates the
/// complete dialect roster with the canonical namespace-aware XML parser.
fn mobile_functionalities(p: &Element) -> Result<BTreeSet<u32>> {
    let mut used = BTreeSet::new();
    let Some(list) = p.child("UsedMobileApplicationFunctionalities") else {
        return Ok(used);
    };
    for item in list.children_named("functionality") {
        let name = item.child_text("functionality").unwrap_or_default().trim();
        let on = parse_bool(item.child_text("use").unwrap_or("false").trim())
            .with_context(|| format!("mobile functionality {name}"))?;
        let id = FUNCTIONALITIES
            .iter()
            .find(|(_, candidate)| *candidate == name)
            .map(|(id, _)| *id)
            .ok_or_else(|| anyhow!("unknown mobile functionality {name:?}"))?;
        if on {
            used.insert(id);
        }
    }
    Ok(used)
}

fn mobile_permission_messages(p: &Element) -> Result<Vec<(u32, Brace)>> {
    let Some(list) = p.child("UsedMobileApplicationFunctionalities") else {
        return Ok(Vec::new());
    };
    list.children_named("permissionMessage")
        .map(|entry| {
            let name = entry.child_text("permission").unwrap_or_default().trim();
            let id = ibcmd_schema::configuration_mobile::PERMISSIONS
                .iter()
                .find_map(|(id, candidate)| (*candidate == name).then_some(*id))
                .ok_or_else(|| anyhow!("unknown mobile permission {name:?}"))?;
            Ok((id, localized(entry.child("description"))))
        })
        .collect()
}

/// Field 53: `{2,<n>,{<id>,<flag>}...,<tail>}`. The 60-field shape keeps 37
/// pairs and spends its tail scalar on the last functionality
/// (`TextToSpeech`); the longer shapes keep all 38 pairs and a tail of 0
/// (the count of permission messages).
fn functionality_table(
    used: &BTreeSet<u32>,
    shape: ConfigurationShape,
    messages: &[(u32, Brace)],
) -> Brace {
    let pairs = match shape {
        ConfigurationShape::V67 => &FUNCTIONALITIES[..FUNCTIONALITIES.len() - 1],
        _ => &FUNCTIONALITIES[..],
    };
    let mut items = vec![Brace::num(2), Brace::num(pairs.len() as i64)];
    for (id, _) in pairs {
        items.push(brace_list![
            Brace::num(*id as i64),
            Brace::flag(used.contains(id))
        ]);
    }
    items.push(match shape {
        ConfigurationShape::V67 => Brace::flag(used.contains(&41)),
        _ => Brace::num(messages.len() as i64),
    });
    for (id, description) in messages {
        items.push(brace_list![Brace::num(*id as i64), description.clone()]);
    }
    Brace::List(items)
}

/// The platform's older permission ids a functionality implies in field 40.
/// Field 40 only has buckets through 31; capabilities 32..38 are carried by
/// field 51 alone. Measured on 8.3.27 and 8.5.1 by enabling one functionality
/// at a time on the base root-matrix configuration.
const PERMISSION_MAP: &[(u32, &[u32])] = &[
    (0, &[29]),
    (1, &[1]),
    (2, &[10]),
    (3, &[7, 30]),
    (4, &[7, 31]),
    (5, &[2]),
    (6, &[3]),
    (7, &[5]),
    (8, &[6]),
    (9, &[8]),
    (10, &[12]),
    (11, &[9]),
    (12, &[13, 16]),
    (13, &[14, 18]),
    (14, &[14, 17]),
    (15, &[15, 19]),
    (16, &[15, 20]),
    (17, &[15, 21]),
    (18, &[22]),
    (19, &[23]),
    (20, &[24]),
    (21, &[25]),
    (22, &[26]),
    (23, &[11]),
    (24, &[27]),
    (25, &[28]),
    (26, &[]),
    (27, &[22]),
    (32, &[11]),
    (33, &[]),
    (34, &[22, 23]),
    (35, &[]),
    (36, &[22]),
    (37, &[23]),
    (38, &[]),
    (39, &[]),
    (40, &[]),
    (41, &[26]),
];

/// Field 51 is a superset of field 40: it also carries capability ids with no
/// field-40 bucket (32..38). Measured the same way, one functionality at a
/// time.
const LEGACY_PERMISSION_MAP: &[(u32, &[u32])] = &[
    (0, &[29]),
    (1, &[1]),
    (2, &[10, 35, 36]),
    (3, &[7, 30]),
    (4, &[7, 31]),
    (5, &[2]),
    (6, &[3]),
    (7, &[5, 35]),
    (8, &[6, 35]),
    (9, &[8]),
    (10, &[12]),
    (11, &[9]),
    (12, &[13, 16]),
    (13, &[14, 18]),
    (14, &[14, 17]),
    (15, &[15, 19]),
    (16, &[15, 20]),
    (17, &[15, 21]),
    (18, &[22]),
    (19, &[23]),
    (20, &[24]),
    (21, &[25]),
    (22, &[26]),
    (23, &[11]),
    (24, &[27]),
    (25, &[28]),
    (26, &[]),
    (27, &[22]),
    (32, &[11]),
    (33, &[32]),
    (34, &[22, 23, 33]),
    (35, &[34]),
    (36, &[22]),
    (37, &[23]),
    (38, &[35, 36]),
    (39, &[37]),
    (40, &[38]),
    (41, &[26]),
];

fn permissions_of(functionalities: &BTreeSet<u32>) -> BTreeSet<u32> {
    permission_set(functionalities, PERMISSION_MAP)
}

fn legacy_permissions_of(functionalities: &BTreeSet<u32>) -> BTreeSet<u32> {
    permission_set(functionalities, LEGACY_PERMISSION_MAP)
}

fn permission_set(functionalities: &BTreeSet<u32>, map: &[(u32, &[u32])]) -> BTreeSet<u32> {
    let mut permissions = BTreeSet::new();
    for (functionality, implied) in map {
        if functionalities.contains(functionality) {
            permissions.extend(implied.iter().copied());
        }
    }
    permissions
}

fn permission_set_with_overrides(
    functionalities: &BTreeSet<u32>,
    map: &[(u32, &[u32])],
    overrides: &[(u32, &[u32])],
) -> BTreeSet<u32> {
    let mut permissions = BTreeSet::new();
    for (functionality, implied) in map {
        if functionalities.contains(functionality)
            && !overrides
                .iter()
                .any(|(overridden, _)| overridden == functionality)
        {
            permissions.extend(implied.iter().copied());
        }
    }
    for (functionality, implied) in overrides {
        if functionalities.contains(functionality) {
            permissions.extend(implied.iter().copied());
        }
    }
    permissions
}

fn legacy_writer_permissions_of(functionalities: &BTreeSet<u32>) -> BTreeSet<u32> {
    permission_set(
        functionalities,
        ibcmd_schema::configuration_mobile::LEGACY_WRITER_PERMISSIONS,
    )
}

fn v63_permissions_of(functionalities: &BTreeSet<u32>, legacy_field: bool) -> BTreeSet<u32> {
    let base = if legacy_field {
        LEGACY_PERMISSION_MAP
    } else {
        PERMISSION_MAP
    };
    permission_set_with_overrides(
        functionalities,
        base,
        ibcmd_schema::configuration_mobile::V63_PERMISSION_OVERRIDES,
    )
}

/// Field 51: `{2,<n>,{<id>,<flag>,0}...}` over ids 1..38 but 4; 13, 14 and
/// 15 are listed when their permission is set or a message describes them.
fn permission_flags(permissions: &BTreeSet<u32>, descriptions: &BTreeMap<u32, &Brace>) -> Brace {
    let ids = (1..=38u32)
        .filter(|id| *id != 4)
        .filter(|id| {
            !matches!(id, 13..=15) || permissions.contains(id) || descriptions.contains_key(id)
        })
        .collect::<Vec<_>>();
    permission_flags_for_ids(ids, permissions, descriptions)
}

/// Field 51 shape written by pre-capability-table `ibcmd-rs` releases:
/// capability 15 was omitted unconditionally and 13/14 only appeared when set.
fn legacy_writer_permission_flags(
    permissions: &BTreeSet<u32>,
    descriptions: &BTreeMap<u32, &Brace>,
) -> Brace {
    let ids = (1..=38u32)
        .filter(|id| !matches!(id, 4 | 15))
        .filter(|id| !matches!(id, 13 | 14) || permissions.contains(id))
        .collect::<Vec<_>>();
    permission_flags_for_ids(ids, permissions, descriptions)
}

fn permission_flags_for_ids(
    ids: Vec<u32>,
    permissions: &BTreeSet<u32>,
    descriptions: &BTreeMap<u32, &Brace>,
) -> Brace {
    let mut items = vec![Brace::num(2), Brace::num(ids.len() as i64)];
    for id in ids {
        let description = descriptions.get(&id);
        let mut entry = vec![
            Brace::num(id as i64),
            Brace::flag(permissions.contains(&id)),
            Brace::flag(description.is_some()),
        ];
        if let Some(description) = description {
            entry.push((*description).clone());
        }
        items.push(Brace::List(entry));
    }
    Brace::List(items)
}

/// Functionalities the platform reconstructs for the oldest roots whose
/// field 40 carries the pre-permission capability bits `0`..`12` (measured
/// on 8.3.27 by enabling each bit alone).
fn legacy_bit_functionalities(bits: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut used = BTreeSet::from([0, 25]);
    if bits.is_empty() {
        return used;
    }
    used.insert(24);
    const MAP: &[(u32, &[u32])] = &[
        (0, &[18, 19, 20, 21, 22]),
        (1, &[1]),
        (2, &[5]),
        (3, &[6]),
        (4, &[12, 13, 14, 15, 16, 17]),
        (8, &[9]),
        (9, &[11]),
        (10, &[2, 38]),
        (11, &[23]),
        (12, &[10]),
    ];
    for (bit, functionalities) in MAP {
        if bits.contains(bit) {
            used.extend(functionalities.iter().copied());
        }
    }
    used
}

// Complete legacy prefixes measured in the all-kinds corpus and
// external/old_roots. A prefix is a field-for-field prefix of the V68
// properties tuple; its missing capability tables and tail take the values
// declared by the schema. Never promote a row during a write; only the export
// reader projects the historical physical revision to the target XML.
fn complete_export_prefix(tuple: &[Brace]) -> Result<Option<Vec<Brace>>> {
    use ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD;
    use ibcmd_schema::metadata_record_upgrades::{
        ConfigurationPrefix, ConfigurationRecordLayout as Layout, LEGACY_DEFAULT_FUNCTIONALITIES,
    };
    let tag = tuple.first().and_then(Brace::as_atom).unwrap_or_default();
    let Some(prefix) = Layout::export_prefix(tag, tuple.len()) else {
        return Ok(None);
    };
    let mut fields = tuple.to_vec();
    let default_used: BTreeSet<u32> = LEGACY_DEFAULT_FUNCTIONALITIES.iter().copied().collect();
    let functionality_specs = prefix.legacy_functionalities();
    let permission_flag_specs = prefix.legacy_permission_flags();
    let layouts = ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(prefix);
    let stored_permissions = parse_legacy_permission_map(
        fields
            .get(Layout::PERMISSION_TABLE_SLOT)
            .context("missing legacy permission table")?,
        &layouts,
    )?;
    let stored_flags = if permission_flag_specs.is_empty() {
        None
    } else {
        Some(parse_legacy_permission_flags(
            fields
                .get(LEGACY_PERMISSION_TABLE_FIELD)
                .context("missing legacy permission flags")?,
            permission_flag_specs,
        )?)
    };
    let old_bit_prefix = matches!(
        prefix,
        ConfigurationPrefix::V49
            | ConfigurationPrefix::V50
            | ConfigurationPrefix::V52
            | ConfigurationPrefix::V53
    );
    let used = if !functionality_specs.is_empty() {
        parse_legacy_functionality_table(
            fields
                .get(Layout::FUNCTIONALITY_TABLE_SLOT)
                .context("missing legacy functionality table")?,
            functionality_specs,
        )?
    } else if old_bit_prefix {
        legacy_bit_functionalities(&stored_permissions)
    } else {
        default_used
    };
    let v63 = matches!(prefix, ConfigurationPrefix::V62 | ConfigurationPrefix::V63);
    let stored_legacy_domain = if v63 {
        v63_permissions_of(&used, true)
    } else {
        legacy_permissions_of(&used)
    };
    if !functionality_specs.is_empty() {
        let (stored_flags, flag_spec) = stored_flags
            .as_ref()
            .context("missing legacy permission flags")?;
        let allowed_map_ids: BTreeSet<u32> = layouts.iter().flatten().flatten().copied().collect();
        let projected_map: BTreeSet<u32> = stored_flags
            .iter()
            .copied()
            .filter(|id| allowed_map_ids.contains(id))
            .collect();
        if stored_permissions != projected_map {
            bail!("legacy permission map disagrees with legacy functionality table");
        }
        let flag_domain: BTreeSet<u32> = stored_legacy_domain
            .iter()
            .copied()
            .filter(|id| flag_spec.contains_id(*id))
            .collect();
        if stored_flags != &flag_domain {
            bail!("legacy permission flags disagree with legacy functionality table");
        }
    } else if !old_bit_prefix && !stored_permissions.is_subset(&stored_legacy_domain) {
        bail!("legacy permission map carries a permission outside the default mobile mask");
    }
    if let Some((stored_flags, _)) = &stored_flags
        && functionality_specs.is_empty()
        && !old_bit_prefix
        && !stored_flags.is_subset(&stored_legacy_domain)
    {
        bail!("legacy permission flags carry a permission outside the default mobile mask");
    }
    // The promoted V68 transport row is validated again with the current
    // capability tables, so keep the measured current projection here.
    let permissions = permissions_of(&used);
    let legacy_permissions = legacy_permissions_of(&used);
    let flags = permission_flags(&legacy_permissions, &BTreeMap::new());
    let functions = functionality_table(&used, ConfigurationShape::V68, &[]);
    fields[Layout::PERMISSION_TABLE_SLOT] =
        permission_table(&permissions, used.contains(&40), &BTreeMap::new());
    if fields.len() > LEGACY_PERMISSION_TABLE_FIELD {
        fields[LEGACY_PERMISSION_TABLE_FIELD] = flags.clone();
    }
    if fields.len() > Layout::FUNCTIONALITY_TABLE_SLOT {
        fields[Layout::FUNCTIONALITY_TABLE_SLOT] = functions.clone();
    }
    *fields.first_mut().context("missing Configuration tag")? =
        Brace::num(ConfigurationShape::V68.tag());
    let compatibility_slot =
        cfg::property_slot(cfg::F_COMPATIBILITY_MODE).context("missing compatibility slot")?;
    let compatibility = fields
        .get(compatibility_slot)
        .cloned()
        .context("missing compatibility")?;
    let tail = cfg::historical_prefix_tail(tag, tuple.len())
        .context("missing schema historical Configuration prefix tail")?;
    if fields.len() + tail.len() != 61 {
        bail!("historical Configuration prefix tail has wrong length");
    }
    for value in tail {
        let node = match value {
            cfg::HistoricalPrefixTailValue::CopyCompatibility => compatibility.clone(),
            cfg::HistoricalPrefixTailValue::Literal(raw) => legacy_literal_brace(raw)?,
            cfg::HistoricalPrefixTailValue::FieldDefault(field) => {
                let raw = cfg::field_default_brace(field)
                    .ok_or_else(|| anyhow!("missing schema default for {}", field.0))?;
                legacy_literal_brace(raw)?
            }
            cfg::HistoricalPrefixTailValue::PermissionFlags => flags.clone(),
            cfg::HistoricalPrefixTailValue::FunctionalityTable => functions.clone(),
        };
        fields.push(node);
    }
    Ok(Some(fields))
}

fn legacy_literal_brace(raw: &str) -> Result<Brace> {
    if raw.starts_with('{') {
        return super::brace::parse_row(raw.as_bytes());
    }
    if raw.starts_with('"') {
        let wrapped = format!("{{{raw}}}");
        let row = super::brace::parse_row(wrapped.as_bytes())?;
        return row
            .as_list()
            .and_then(|items| items.first().cloned())
            .context("legacy literal string has no value");
    }
    Ok(Brace::atom(raw))
}

fn legacy_boolean(node: &Brace, label: &str) -> Result<bool> {
    match node.as_atom() {
        Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(other) => bail!("{label} holds {other}, not a flag"),
        None => bail!("{label} is not an atom"),
    }
}

fn legacy_number(node: &Brace, label: &str) -> Result<u32> {
    node.as_atom()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| anyhow!("{label} is not a non-negative integer"))
}

/// Parse and validate the pre-V68 typed permission map at field 40 against the
/// schema-owned key layouts for its prefix and return its enabled permission
/// ids.
fn parse_legacy_permission_map(
    node: &Brace,
    layouts: &[Vec<Option<u32>>],
) -> Result<BTreeSet<u32>> {
    let items = node
        .as_list()
        .context("legacy permission map is not a list")?;
    let [count, entries @ ..] = items else {
        bail!("legacy permission map is empty");
    };
    if legacy_number(count, "legacy permission map count")? as usize != entries.len() {
        bail!("legacy permission map count mismatch");
    }
    let mut keys = Vec::with_capacity(entries.len());
    let mut flags = Vec::with_capacity(entries.len());
    for entry in entries {
        let [key, value] = entry.as_list().context("legacy permission entry")? else {
            bail!("legacy permission entry has unknown shape");
        };
        let key = key.as_list().context("legacy permission key")?;
        let id = match key {
            [marker]
                if marker.as_str().is_some_and(
                    ibcmd_schema::configuration_mobile::legacy_permission_key_undefined,
                ) =>
            {
                None
            }
            [marker, class, id]
                if marker.as_str().is_some_and(
                    ibcmd_schema::configuration_mobile::legacy_permission_key_typed,
                ) =>
            {
                if class.as_atom() != Some(PERMISSION_CLASS_ID) {
                    bail!("legacy permission key has an unknown class");
                }
                Some(legacy_number(id, "legacy permission id")?)
            }
            _ => bail!("legacy permission key has unknown shape"),
        };
        let [flag, value] = value.as_list().context("legacy permission value")? else {
            bail!("legacy permission value has unknown shape");
        };
        if !flag
            .as_str()
            .is_some_and(ibcmd_schema::configuration_mobile::legacy_permission_boolean)
            || value.as_list().is_some()
        {
            bail!("legacy permission value is not a boolean atom");
        }
        keys.push(id);
        flags.push(legacy_boolean(value, "legacy permission value")?);
    }
    if !layouts
        .iter()
        .any(|layout| layout.as_slice() == keys.as_slice())
    {
        bail!("legacy permission map keys do not match a schema layout for this prefix");
    }
    let mut enabled = BTreeSet::new();
    for (id, on) in keys.into_iter().zip(flags) {
        // Older builds may set the undefined key without a permission id; it
        // carries no permission flag into the projected map.
        if on && let Some(id) = id {
            enabled.insert(id);
        }
    }
    Ok(enabled)
}

fn legacy_table_ids_match(actual: &[u32], spec: &LegacyConfigurationTableSpec) -> bool {
    if !actual.windows(2).all(|pair| pair[0] < pair[1]) {
        return false;
    }
    let mut required = spec.ids.iter().copied().peekable();
    let mut optional = spec.optional_ids.iter().copied().peekable();
    for &id in actual {
        while optional.peek().is_some_and(|candidate| *candidate < id) {
            optional.next();
        }
        if required.peek() == Some(&id) {
            required.next();
        } else if optional.peek() == Some(&id) {
            optional.next();
        } else {
            return false;
        }
    }
    required.peek().is_none()
}

/// Parse the pre-V68 permission flags list at field 51 against its schema
/// table and return the enabled permission ids and matched schema table.
fn parse_legacy_permission_flags<'a>(
    node: &Brace,
    specs: &'a [LegacyConfigurationTableSpec],
) -> Result<(BTreeSet<u32>, &'a LegacyConfigurationTableSpec)> {
    let items = node.as_list().context("legacy permission flags")?;
    let [version, count, entries @ ..] = items else {
        bail!("legacy permission flags header is incomplete");
    };
    let version = version
        .as_atom()
        .context("legacy permission flags version")?;
    let count = legacy_number(count, "legacy permission flags count")? as usize;
    if count != entries.len() {
        bail!("legacy permission flags count mismatch");
    }
    let mut parsed = Vec::with_capacity(entries.len());
    for entry in entries {
        let [id, flag, described] = entry.as_list().context("legacy permission flag entry")? else {
            bail!("legacy permission flag entry has unknown shape");
        };
        let id = legacy_number(id, "legacy permission flag id")?;
        let enabled = legacy_boolean(flag, "legacy permission flag")?;
        if !described
            .as_atom()
            .is_some_and(ibcmd_schema::configuration_mobile::legacy_zero_marker)
        {
            bail!("legacy permission flag entry {id} carries unsupported description data");
        }
        parsed.push((id, enabled));
    }
    let actual: Vec<u32> = parsed.iter().map(|(id, _)| *id).collect();
    let spec = specs
        .iter()
        .find(|spec| spec.version == version && legacy_table_ids_match(&actual, spec))
        .ok_or_else(|| {
            anyhow!(
                "legacy permission flags version {version} with {count} entries is not a schema-owned table"
            )
        })?;
    Ok((
        parsed
            .into_iter()
            .filter_map(|(id, enabled)| enabled.then_some(id))
            .collect(),
        spec,
    ))
}

/// Parse the pre-V68 mobile functionality table at field 53 against its
/// schema table and return the used ids.
fn parse_legacy_functionality_table(
    node: &Brace,
    specs: &[LegacyConfigurationTableSpec],
) -> Result<BTreeSet<u32>> {
    let items = node.as_list().context("legacy functionality table")?;
    let [version, count, rest @ ..] = items else {
        bail!("legacy functionality table header is incomplete");
    };
    let version = version.as_atom().context("legacy functionality version")?;
    let count = legacy_number(count, "legacy functionality count")? as usize;
    let spec = specs
        .iter()
        .find(|spec| {
            spec.version == version && spec.ids.len() == count && rest.len() == count + 1
        })
        .ok_or_else(|| {
            anyhow!(
                "legacy functionality version {version} with {count} entries in {} members is not a schema-owned table",
                rest.len()
            )
        })?;
    let (pairs, tail) = rest.split_at(count);
    let [tail_flag] = tail else {
        bail!("legacy functionality table tail has unknown shape");
    };
    if !tail_flag
        .as_atom()
        .is_some_and(ibcmd_schema::configuration_mobile::legacy_zero_marker)
    {
        bail!("legacy functionality table tail is not zero");
    }
    let mut used = BTreeSet::new();
    for (pair, expected) in pairs.iter().zip(spec.ids) {
        let [id, flag] = pair.as_list().context("legacy functionality pair")? else {
            bail!("legacy functionality pair has unknown shape");
        };
        let id = legacy_number(id, "legacy functionality id")?;
        if id != *expected {
            bail!("legacy functionality table id {id} is not the schema id {expected}");
        }
        if legacy_boolean(flag, "legacy functionality flag")? {
            used.insert(id);
        }
    }
    Ok(used)
}

/// Field 40: the same flags for ids up to 31 as a typed-value map, in the
/// schema-owned map order; `None` is the map's `Undefined` key and is set by
/// the `AllIncomingShareRequestsTypesProcessing` functionality. Keys 13, 14
/// and 15 are present when their capability is enabled or described by a
/// permission message, with the map value carrying only the enabled flag.
fn permission_table(
    permissions: &BTreeSet<u32>,
    all_incoming_share_types: bool,
    descriptions: &BTreeMap<u32, &Brace>,
) -> Brace {
    permission_map(permissions, all_incoming_share_types, descriptions, false)
}

fn permission_map(
    permissions: &BTreeSet<u32>,
    all_incoming_share_types: bool,
    descriptions: &BTreeMap<u32, &Brace>,
    numeric_only: bool,
) -> Brace {
    let with_13 = permissions.contains(&13) || descriptions.contains_key(&13);
    let with_14 = permissions.contains(&14) || descriptions.contains_key(&14);
    let with_15 = permissions.contains(&15) || descriptions.contains_key(&15);
    let mut order = ibcmd_schema::metadata_record_upgrades::configuration_permission_map_order(
        with_13, with_14, with_15,
    );
    // Only the base order was observed without the disabled Undefined entry.
    if numeric_only && !all_incoming_share_types && !with_13 && !with_14 && !with_15 {
        order.retain(Option::is_some);
    }
    let mut items = vec![Brace::num(order.len() as i64)];
    for id in &order {
        let key = match id {
            Some(id) => brace_list![
                Brace::str("#"),
                Brace::atom(PERMISSION_CLASS_ID),
                Brace::num(*id as i64),
            ],
            None => brace_list![Brace::str("U")],
        };
        let on = id.map_or(all_incoming_share_types, |id| permissions.contains(&id));
        items.push(brace_list![
            key,
            brace_list![Brace::str("B"), Brace::flag(on)]
        ]);
    }
    Brace::List(items)
}

fn mobile_urls(p: &Element) -> Result<Brace> {
    let mut lists = p.children_named("MobileApplicationURLs");
    let Some(urls) = lists.next() else {
        return Ok(brace_list![Brace::num(0)]);
    };
    if lists.next().is_some() || !urls.text.trim().is_empty() || !urls.attrs.is_empty() {
        bail!("expected one MobileApplicationURLs list");
    }
    let mut entries = vec![Brace::num(urls.children.len() as i64)];
    for value in &urls.children {
        if value.name != cfg::MOBILE_URL_ELEMENT
            || value.attr("type") != Some(cfg::MOBILE_URL_TYPE)
            || value.attrs.len() != 1
            || !value.text.trim().is_empty()
            || value.children.len() != 4
        {
            bail!("expected a typed MobileApplicationURL with four properties");
        }
        let field = |name: &str| -> Result<&str> {
            let node = value
                .child(name)
                .with_context(|| format!("missing {name}"))?;
            if !node.children.is_empty() || !node.attrs.is_empty() {
                bail!("expected a scalar {name}");
            }
            Ok(node.text.as_str())
        };
        let flag =
            |name: &str| -> Result<Brace> { Ok(Brace::flag(parse_bool(field(name)?.trim())?)) };
        entries.push(brace_list![
            Brace::str(cfg::MOBILE_URL_MARKER),
            Brace::atom(cfg::MOBILE_URL_CLASS_ID),
            brace_list![
                Brace::atom(cfg::MOBILE_URL_REVISION),
                Brace::str(field("baseUrl")?),
                flag("useAndroid")?,
                flag("useIOS")?,
                flag("useWindows")?,
            ],
        ]);
    }
    Ok(Brace::List(entries))
}

/// Field 59: `{<n>,{"#",<type>,{0,"<mime>","<uti>","<ext>",<variant>,<custom>}}...}`.
fn share_request_types(p: &Element) -> Result<Brace> {
    let values = p
        .child("AllowedIncomingShareRequestTypes")
        .map(|list| list.children_named("Value").collect::<Vec<_>>())
        .unwrap_or_default();
    let mut items = vec![Brace::num(values.len() as i64)];
    for value in values {
        let custom = match value.child_text("isCustom").map(str::trim) {
            None | Some("") => false,
            Some(text) => parse_bool(text)?,
        };
        let variant = value
            .child_text("processingVariant")
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or("0");
        items.push(brace_list![
            Brace::str("#"),
            Brace::atom(SHARE_REQUEST_TYPE_CLASS_ID),
            brace_list![
                Brace::num(0),
                Brace::str(value.child_text("mime").unwrap_or_default()),
                Brace::str(value.child_text("uti").unwrap_or_default()),
                Brace::str(value.child_text("ext").unwrap_or_default()),
                Brace::atom(variant),
                Brace::flag(custom),
            ],
        ]);
    }
    Ok(Brace::List(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_reference_resolves_main_configuration_objects_without_importing_them() {
        let root = std::path::PathBuf::from("unused-reference-context");
        let mut context = DescriptorContext {
            root: root.clone(),
            index: super::super::index::ConfigIndex::default(),
            source: ibcmd_metadata_blob::MetadataSourceContext::new(root),
            version: "2.20".to_owned(),
        };
        let form_id = "10000000-0000-4000-8000-000000000001";
        let style_id = "10000000-0000-4000-8000-000000000002";
        context
            .index
            .external_objects
            .insert("CommonForm.Search".into(), form_id.into());
        context
            .index
            .external_objects
            .insert("Style.Main".into(), style_id.into());

        assert_eq!(
            resolve("CommonForm.Search", "CommonForm", &context).unwrap(),
            form_id
        );
        assert_eq!(resolve("Style.Main", "Style", &context).unwrap(), style_id);
        assert!(resolve("Style.Unknown", "Style", &context).is_err());
        assert!(resolve("CommonForm.Search", "Style", &context).is_err());
    }

    #[test]
    fn extension_properties_use_the_shared_configuration_tuple() -> Result<()> {
        use ibcmd_ir::brace_codec::{decode_tuple, patch_tuple_fields};
        use ibcmd_ir::ir::{IrObject, MapResolver};

        let id = "10000000-0000-4000-8000-000000000001";
        let module = "20000000-0000-4000-8000-000000000001";
        let role = "30000000-0000-4000-8000-000000000001";
        let mut names = MapResolver::default();
        names.insert("Role.Reader", role);
        for (dialect, shape, tag, arity) in [
            ("2.20", ConfigurationShape::V68, "68", 61),
            ("2.21", ConfigurationShape::V76, "76", 77),
            ("2.22", ConfigurationShape::V76, "79", 81),
        ] {
            let root = std::path::PathBuf::from("unused-extension-context");
            let mut context = DescriptorContext {
                root: root.clone(),
                index: super::super::index::ConfigIndex::default(),
                source: ibcmd_metadata_blob::MetadataSourceContext::new(root),
                version: dialect.to_owned(),
            };
            context
                .index
                .external_objects
                .insert("Role.Reader".into(), role.into());
            let xml = format!(
                r#"<MetaDataObject><Configuration uuid="{id}"><Properties>
                <ObjectBelonging>Adopted</ObjectBelonging><Name>Own</Name>
                <ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>
                <ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>
                <KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>
                <NamePrefix>Own_</NamePrefix><DefaultRunMode>Auto</DefaultRunMode>
                <UsePurposes><Value>PlatformApplication</Value></UsePurposes>
                <ScriptVariant>English</ScriptVariant><Version>1.0</Version>
                <DefaultRoles><Item>Role.Reader</Item></DefaultRoles>
            </Properties></Configuration></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let object = ObjectXml {
                element: doc.object()?,
                kind: "Configuration",
                uuid: id.into(),
                name: "Own".into(),
                path: std::path::Path::new("unused.xml"),
            };
            for (name, old, current) in [
                ("Version8_2_13", "80213", "2"),
                ("Version8_2_16", "80216", "80214"),
            ] {
                let input = xml.replace("Version8_3_27", name);
                let document = MetadataXml::parse(input.as_bytes())?;
                let changed = ObjectXml {
                    element: document.object()?,
                    kind: "Configuration",
                    uuid: id.into(),
                    name: "Own".into(),
                    path: std::path::Path::new("unused.xml"),
                };
                let expected = if dialect == "2.22" { current } else { old };
                let tuple =
                    properties_tuple(&changed, &context, shape, expected.parse()?, module, false)?;
                for field in [cfg::F_COMPATIBILITY_MODE, cfg::F_CONFIG_EXT_COMPAT_MODE] {
                    let slot = cfg::property_slot(field).unwrap();
                    assert_eq!(tuple.as_list().unwrap()[slot].as_atom(), Some(expected));
                }
            }
            let row = properties_tuple(&object, &context, shape, 80327, module, false)?;
            let fields = row.as_list().unwrap();
            assert_eq!(fields.len(), arity);
            assert_eq!(fields[0].as_atom(), Some(tag));
            assert_eq!(fields[12].as_atom(), Some(role));
            assert_eq!(fields[21].as_atom(), Some("2"));
            assert_eq!(fields[42].as_str(), Some("Own_"));
            assert_eq!(fields[43].as_atom(), Some("80327"));
            assert_eq!(fields[44].as_atom(), Some("2"));
            assert_eq!(fields[49].as_atom(), Some("1"));
            let schema = shape.schema(tag == "79");
            let model = decode_tuple(&row, schema, &names)?;
            assert_eq!(model.uuid, module);
            assert!(model.is_adopted());
            assert_eq!(
                model.get(cfg::F_USE_PURPOSES),
                Some(&IrValue::EnumList(vec!["PlatformApplication".into()]))
            );
            for (field, value) in [
                (cfg::F_NAME, "Own"),
                (cfg::F_EXTENSION_PURPOSE, "AddOn"),
                (cfg::F_DEFAULT_RUN_MODE, "Auto"),
                (cfg::F_SCRIPT_VARIANT, "English"),
                (cfg::F_VERSION, "1.0"),
            ] {
                assert_eq!(model.get(field).and_then(IrValue::as_str), Some(value));
            }
            if tag == "76" {
                let mut expected_model = model.clone();
                expected_model.set(
                    ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_OBJECT_MISSING,
                    IrValue::Enum(Some("Auto".into())),
                );
                assert_eq!(
                    decode_tuple(&row, shape.schema(true), &names)?,
                    expected_model
                );
                let mut patch = IrObject::new(ObjectKind::Configuration, module);
                patch.set(cfg::F_VERSION, IrValue::Str("1.1".into()));
                let updated = patch_tuple_fields(&row, &patch, ProfileId::V8_5_4, &names)?;
                let mut expected = row;
                expected.as_list_mut().unwrap()[15] = Brace::str("1.1");
                assert_eq!(updated, expected);
            }
        }
        Ok(())
    }

    #[test]
    fn configuration_221_reports_unsupported_storage_separately_from_invalid_input() {
        let root = std::path::PathBuf::from("unused-configuration-context");
        let context = DescriptorContext {
            root: root.clone(),
            index: super::super::index::ConfigIndex::default(),
            source: ibcmd_metadata_blob::MetadataSourceContext::new(root),
            version: "2.21".into(),
        };
        let compile_root = |name: &str, value: &str| {
            let uuid = "10000000-0000-4000-8000-000000000001";
            let compatibility = if name == "CompatibilityMode" {
                ""
            } else {
                "<CompatibilityMode>Version8_5_1</CompatibilityMode>"
            };
            let xml = format!(
                r#"<MetaDataObject version="2.21"><Configuration uuid="{uuid}"><Properties>
                <Name>Example</Name><{name}>{value}</{name}>{compatibility}
                </Properties></Configuration></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
            let object = ObjectXml {
                element: doc.object().unwrap(),
                kind: "Configuration",
                uuid: uuid.into(),
                name: "Example".into(),
                path: std::path::Path::new("Configuration.xml"),
            };
            compile(&object, &context)
        };
        compile_root("DefaultRunMode", "ManagedApplication").unwrap();
        compile_root("DefaultRunMode", "Auto").unwrap();
        assert!(compile_root("DefaultRunMode", "Unknown").is_err());
        for (name, value) in [
            ("ClientApplicationTheme", "Light"),
            ("ClientApplicationTheme", "Dark"),
            (
                "MainClientApplicationWindowInterfaceVariant",
                "NavigationTop",
            ),
        ] {
            compile_root(name, value).unwrap();
            assert!(compile_root(name, "Unknown").is_err());
        }
        assert!(compile_root("DefaultReportAppearanceTemplate", "Catalog.A").is_err());
        assert!(
            compile_root(
                "StandaloneConfigurationRestrictionRoles",
                "<Item>Catalog.A</Item>"
            )
            .is_err()
        );
        assert!(compile_root("MobileApplicationURLs", "<Value/>").is_err());
        assert!(compile_root("DefaultInterface", "Interface.Unknown").is_err());
        assert!(
            compile_root(
                "AdditionalFullTextSearchDictionaries",
                "<Item>Constant.A</Item>"
            )
            .is_err()
        );
        for (name, value) in [
            ("UsePurposes", "<Value>MobilePlatformApplication</Value>"),
            (
                "RequiredMobileApplicationPermissions",
                "<Value>Camera</Value>",
            ),
            ("CompatibilityMode", "DontUse"),
            ("DatabaseTablespacesUseMode", "Use"),
        ] {
            let error = compile_root(name, value).unwrap_err();
            let message = format!("{error:#}");
            assert!(message.contains("unsupported storage"), "{name}: {message}");
            assert!(message.contains("XML 2.21"), "{name}: {message}");
            assert!(
                message.contains(&format!("Configuration.{name}")),
                "{message}"
            );
        }
        let invalid = compile_root("CompatibilityMode", "VersionX").unwrap_err();
        assert!(invalid.to_string().contains("is not VersionX_Y_Z"));
        assert!(compile_root("InterfaceCompatibilityMode", "Version8_5").is_ok());
    }

    #[test]
    fn configuration_v85_older_projection_never_discards_values_or_changes_76_pairs() {
        let root = std::path::PathBuf::from("unused-projection-context");
        let context = DescriptorContext {
            root: root.clone(),
            index: super::super::index::ConfigIndex::default(),
            source: ibcmd_metadata_blob::MetadataSourceContext::new(root),
            version: "2.21".to_owned(),
        };
        let tuple = |properties: &str, shape| {
            let xml = format!(
                "<MetaDataObject><Configuration uuid=\"10000000-0000-4000-8000-000000000435\"><Properties><Name>Own</Name>{properties}</Properties><ChildObjects/></Configuration></MetaDataObject>"
            );
            let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
            let object = ObjectXml {
                element: doc.object().unwrap(),
                kind: "Configuration",
                uuid: "10000000-0000-4000-8000-000000000435".to_owned(),
                name: "Own".to_owned(),
                path: std::path::Path::new("unused.xml"),
            };
            properties_tuple(
                &object,
                &context,
                shape,
                80327,
                "20000000-0000-4000-8000-000000000001",
                false,
            )
        };
        let old_defaults = "<AuxiliaryReportForm/><ClientApplicationWindowsOpenVariant>OpenDataInDialogs</ClientApplicationWindowsOpenVariant><Version85InterfaceMigrationMode>DontUse</Version85InterfaceMigrationMode><Caption/><ShortCaption/>";
        let early = "<AuxiliaryDefaultReportForm/><ClientApplicationWindowsOpeningVariant>OpenDataInDialogs</ClientApplicationWindowsOpeningVariant><InterfaceVersion85ConvertationMode>DontUse</InterfaceVersion85ConvertationMode><BinaryDataStorageMode>Use</BinaryDataStorageMode><BinaryDataBlockStorageUseMode>Use</BinaryDataBlockStorageUseMode><Caption/><ShortCaption/>";
        let explicit = format!(
            "{old_defaults}<BinaryDataStorageMode>Use</BinaryDataStorageMode><BinaryDataBlockStorageUseMode>Use</BinaryDataBlockStorageUseMode>"
        );
        // The 60-field V67 tuple has no BinaryDataBlockStorageUseMode slot:
        // a non-default Use value cannot be represented and fails closed.
        assert!(tuple(early, ConfigurationShape::V67).is_err());
        for shape in [ConfigurationShape::V68, ConfigurationShape::V76] {
            let actual = tuple(early, shape).unwrap();
            let canonical = tuple(&explicit, shape).unwrap();
            assert!(
                actual == canonical,
                "wrong early XML 2.21 pair in {shape:?}"
            );
            for bad in [
                format!(
                    "{early}<ClientApplicationWindowsOpenVariant>OpenDataInTabs</ClientApplicationWindowsOpenVariant>"
                ),
                format!("{early}<AuxiliaryReportForm/>"),
                early.replace(
                    "<AuxiliaryDefaultReportForm/>",
                    "<AuxiliaryDefaultReportForm>CommonForm.Own</AuxiliaryDefaultReportForm>",
                ),
            ] {
                assert!(tuple(&bad, shape).is_err(), "lost early property: {bad}");
            }
            let explicit_default = early.replace(">Use<", ">DontUse<");
            assert!(tuple(&explicit_default, shape).is_ok());
        }
        for shape in [ConfigurationShape::V67, ConfigurationShape::V68] {
            assert_eq!(
                tuple(old_defaults, shape).unwrap(),
                tuple("", shape).unwrap()
            );
            for changed in [
                "<AuxiliaryReportForm>CommonForm.Own</AuxiliaryReportForm>",
                "<Caption><item><lang>en</lang><content>Own caption</content></item></Caption>",
                "<ClientApplicationWindowsOpenVariant>OpenDataInTabs</ClientApplicationWindowsOpenVariant>",
                "<Version85InterfaceMigrationMode>Use</Version85InterfaceMigrationMode>",
                "<ClientApplicationTheme/>",
                "<AuxiliaryReportForm future=\"1\"/>",
                "<AuxiliaryReportForm/><AuxiliaryReportForm/>",
            ] {
                assert!(tuple(changed, shape).is_err(), "{shape:?}: {changed}");
            }
        }
        // Each spelling alone projects to the same pair. Even equal values
        // cannot be supplied twice, in either document order.
        for (alias, canonical, value) in [
            (
                "ClientApplicationWindowsOpeningVariant",
                "ClientApplicationWindowsOpenVariant",
                "OpenDataInDialogs",
            ),
            (
                "InterfaceVersion85ConvertationMode",
                "Version85InterfaceMigrationMode",
                "DontUse",
            ),
        ] {
            let early_only = old_defaults.replace(canonical, alias);
            let duplicate = format!("<{alias}>{value}</{alias}>");
            for shape in [
                ConfigurationShape::V67,
                ConfigurationShape::V68,
                ConfigurationShape::V76,
            ] {
                assert_eq!(
                    tuple(&early_only, shape).unwrap(),
                    tuple(old_defaults, shape).unwrap()
                );
                for input in [
                    format!("{duplicate}{old_defaults}"),
                    format!("{old_defaults}{duplicate}"),
                ] {
                    let error = tuple(&input, shape).unwrap_err().to_string();
                    assert!(
                        error.contains("duplicates another property"),
                        "{shape:?}: {error}"
                    );
                }
            }
        }
        for mode in ["Use", "Future"] {
            let input = old_defaults.replace("DontUse", mode);
            let error = tuple(&input, ConfigurationShape::V76)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("Version85InterfaceMigrationMode")
                    && error.contains(if mode == "Use" {
                        "no 8.5 tuple on record"
                    } else {
                        "has unsupported storage in XML"
                    }),
                "{mode}: {error}"
            );
        }
        for (window, migration, code) in [
            ("OpenDataInTabs", "Use", "0"),
            ("OpenDataInDialogs", "DontUse", "1"),
        ] {
            let input = format!(
                "<ClientApplicationWindowsOpenVariant>{window}</ClientApplicationWindowsOpenVariant><Version85InterfaceMigrationMode>{migration}</Version85InterfaceMigrationMode><Caption><item><lang>en</lang><content>Own caption</content></item></Caption><ShortCaption><item><lang>en</lang><content>Short</content></item></ShortCaption>"
            );
            let value = tuple(&input, ConfigurationShape::V76).unwrap();
            let fields = value.as_list().unwrap();
            assert_eq!(fields.len(), 77);
            assert_eq!(fields[67].as_atom(), Some(code));
            assert_eq!(fields[68].as_atom(), Some(code));
            assert_eq!(
                fields[64].as_list().unwrap()[2].as_str(),
                Some("Own caption")
            );
            assert_eq!(fields[65].as_list().unwrap()[2].as_str(), Some("Short"));
        }
        assert!(tuple("<ClientApplicationWindowsOpenVariant>OpenDataInTabs</ClientApplicationWindowsOpenVariant><Version85InterfaceMigrationMode>DontUse</Version85InterfaceMigrationMode>", ConfigurationShape::V76).is_err());
    }

    #[test]
    fn packs_compatibility_and_picks_the_shape() {
        assert_eq!(pack_version("Version8_3_24", "2.22"), Some(80324));
        assert_eq!(pack_version("Version8_5_1", "2.22"), Some(80501));
        assert_eq!(pack_version("DontUse", "2.22"), Some(80308));
        assert_eq!(
            ConfigurationShape::for_compatibility(80324),
            ConfigurationShape::V67
        );
        assert_eq!(
            ConfigurationShape::for_compatibility(80327),
            ConfigurationShape::V68
        );
        assert_eq!(
            ConfigurationShape::for_compatibility(80501),
            ConfigurationShape::V76
        );
    }

    #[test]
    fn palette_colours_bring_the_8_5_1_feature() {
        let xml = |children: &str| {
            format!(
                "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"2.21\"><Configuration uuid=\"66193438-ABC5-410b-a1f1-a204102d1a62\"><Properties><Name>Б</Name><CompatibilityMode>Version8_5_1</CompatibilityMode></Properties><ChildObjects>{children}</ChildObjects></Configuration></MetaDataObject>"
            )
        };
        let with = configuration_facts(
            xml("<Language>Русский</Language><PaletteColor>Фон</PaletteColor>").as_bytes(),
        )
        .unwrap();
        assert_eq!(with.features, vec!["2dd2d9e1-40c8-430b-a433-a81ec6856ab0"]);
        assert_eq!(with.uuid, "66193438-abc5-410b-a1f1-a204102d1a62");
        let without = configuration_facts(xml("<Language>Русский</Language>").as_bytes()).unwrap();
        assert!(without.features.is_empty());
    }

    #[test]
    fn base_service_rows_use_the_native_compatibility_numbers() {
        for dialect in ["2.20", "2.21"] {
            for (name, number) in [("Version8_2_13", 2), ("Version8_2_16", 80214)] {
                let xml = format!(
                    r#"<MetaDataObject version="{dialect}"><Configuration uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
                    <Properties><CompatibilityMode>{name}</CompatibilityMode></Properties>
                    </Configuration></MetaDataObject>"#
                );
                let facts = configuration_facts(xml.as_bytes()).unwrap();
                assert_eq!(facts.compatibility, number);
                let bytes = version_row(&facts).unwrap();
                validate_service_version_plain(&bytes, number, dialect).unwrap();
                assert_eq!(export::version_text(number), name);
            }
        }
    }

    #[test]
    fn current_xml_uses_native_file_compatibility_numbers() {
        for (name, number) in [
            ("Version8_1", 1),
            ("Version8_2_13", 2),
            ("Version8_2_14", 80214),
            ("Version8_2_16", 80214),
            ("DontUse", 80308),
            ("Version8_4_1", 80401),
            ("Version8_5_2", 80502),
            ("Version8_5_3", 80503),
            ("Version8_5_5", 80505),
        ] {
            let xml = format!(
                r#"<MetaDataObject version="2.22"><Configuration uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
                <Properties><DefaultRunMode>OrdinaryApplication</DefaultRunMode>
                <CompatibilityMode>{name}</CompatibilityMode></Properties></Configuration></MetaDataObject>"#
            );
            let facts = configuration_facts(xml.as_bytes()).unwrap();
            assert_eq!(facts.compatibility, number);
            let bytes = version_row(&facts).unwrap();
            let mode = CompatibilityMode::from_packed(number).unwrap();
            assert_eq!(bytes, mode.file_version(false));
            assert_eq!(
                validate_service_version_plain(&bytes, number, "2.22").is_ok(),
                number <= 80504
            );
        }
    }

    #[test]
    fn service_rows_match_the_stored_layout() {
        let facts = ConfigurationFacts {
            uuid: "66193438-abc5-410b-a1f1-a204102d1a62".into(),
            compatibility: 80324,
            shape: ConfigurationShape::V67,
            features: Vec::new(),
        };
        assert_eq!(
            root_row(&facts),
            "\u{feff}{2,66193438-abc5-410b-a1f1-a204102d1a62,}".as_bytes()
        );
        assert_eq!(
            version_row(&facts).unwrap(),
            "\u{feff}{\r\n{216,0,\r\n{80324,0}\r\n}\r\n}".as_bytes()
        );
        // БСП 8.5's stored row: its two palette colours bring the feature.
        let facts_8_5_1 = ConfigurationFacts {
            compatibility: 80501,
            shape: ConfigurationShape::V76,
            features: vec!["2dd2d9e1-40c8-430b-a433-a81ec6856ab0"],
            ..facts.clone()
        };
        assert_eq!(
            version_row(&facts_8_5_1).unwrap(),
            "\u{feff}{\r\n{217,0,\r\n{80501,1,\r\n{2dd2d9e1-40c8-430b-a433-a81ec6856ab0}\r\n}\r\n}\r\n}"
                .as_bytes()
        );
        let bare = ConfigurationFacts {
            features: Vec::new(),
            ..facts_8_5_1.clone()
        };
        assert_eq!(
            version_row(&bare).unwrap(),
            "\u{feff}{\r\n{217,0,\r\n{80501,0}\r\n}\r\n}".as_bytes()
        );
        // 8.5.4.2072 measured rows: base feature (empty & PaletteColor) + Queue feature.
        let facts_8_5_4_base = ConfigurationFacts {
            compatibility: 80504,
            shape: ConfigurationShape::V76,
            features: vec!["3b294bed-fed0-4338-ba85-4a9e4d03f4ed"],
            ..facts.clone()
        };
        assert_eq!(
            version_row(&facts_8_5_4_base).unwrap(),
            "\u{feff}{\r\n{217,0,\r\n{80504,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}"
                .as_bytes()
        );
        let facts_8_5_4_queue = ConfigurationFacts {
            features: vec![
                "3b294bed-fed0-4338-ba85-4a9e4d03f4ed",
                "d9a36878-00ca-4552-aca4-ca39ced07242",
            ],
            ..facts_8_5_4_base
        };
        assert_eq!(
            version_row(&facts_8_5_4_queue).unwrap(),
            "\u{feff}{\r\n{217,0,\r\n{80504,2,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed},\r\n{d9a36878-00ca-4552-aca4-ca39ced07242}\r\n}\r\n}\r\n}"
                .as_bytes()
        );
        let unmeasured = ConfigurationFacts {
            compatibility: 80502,
            ..facts_8_5_1.clone()
        };
        assert!(version_row(&unmeasured).is_err());
        // The 8.5 tuple at compatibility 8.3.27 keeps the 8.3 format, as
        // 8.5.1.1529 saved `home_page/one_column_v85/input.cf`.
        let tuple_8_5_at_8_3_27 = ConfigurationFacts {
            compatibility: 80327,
            features: Vec::new(),
            ..facts_8_5_1
        };
        assert_eq!(
            version_row(&tuple_8_5_at_8_3_27).unwrap(),
            "\u{feff}{\r\n{216,0,\r\n{80327,0}\r\n}\r\n}".as_bytes()
        );
        let mut counter = 0;
        let versions = versions_row(&["b".to_string(), "a.0".to_string()], || {
            counter += 1;
            format!("00000000-0000-0000-0000-{counter:012}")
        });
        assert_eq!(
            String::from_utf8(versions).unwrap(),
            "\u{feff}{1,6,\"\",00000000-0000-0000-0000-000000000001,\"a.0\",00000000-0000-0000-0000-000000000002,\"b\",00000000-0000-0000-0000-000000000003,\"root\",00000000-0000-0000-0000-000000000004,\"version\",00000000-0000-0000-0000-000000000005,\"versions\",00000000-0000-0000-0000-000000000006}"
        );
    }
}

#[cfg(test)]
mod legacy_prefix_tests {
    use super::*;
    use ibcmd_schema::metadata_record_upgrades::{
        ConfigurationPrefix, ConfigurationRecordLayout as Layout, LEGACY_DEFAULT_FUNCTIONALITIES,
    };

    fn legacy_permission_map(keys: &[Option<u32>], enabled: &[u32]) -> Brace {
        let mut items = vec![Brace::num(keys.len() as i64)];
        for id in keys {
            let key = match id {
                Some(id) => brace_list![
                    Brace::str("#"),
                    Brace::atom(PERMISSION_CLASS_ID),
                    Brace::num(*id as i64)
                ],
                None => brace_list![Brace::str("U")],
            };
            items.push(brace_list![
                key,
                brace_list![
                    Brace::str("B"),
                    Brace::flag(id.is_some_and(|id| enabled.contains(&id)))
                ]
            ]);
        }
        Brace::List(items)
    }

    fn legacy_permission_flags(spec: &LegacyConfigurationTableSpec, enabled: &[u32]) -> Brace {
        let mut ids = spec.ids.to_vec();
        for id in spec.optional_ids {
            if enabled.contains(id) {
                ids.push(*id);
            }
        }
        ids.sort_unstable();
        let mut items = vec![Brace::atom(spec.version), Brace::num(ids.len() as i64)];
        for id in &ids {
            items.push(brace_list![
                Brace::num(*id as i64),
                Brace::flag(enabled.contains(id)),
                Brace::num(0)
            ]);
        }
        Brace::List(items)
    }

    fn legacy_functionality_table(spec: &LegacyConfigurationTableSpec, used: &[u32]) -> Brace {
        let mut items = vec![Brace::atom(spec.version), Brace::num(spec.ids.len() as i64)];
        for id in spec.ids {
            items.push(brace_list![
                Brace::num(*id as i64),
                Brace::flag(used.contains(id))
            ]);
        }
        items.push(Brace::num(0));
        Brace::List(items)
    }

    fn legacy_tuple(tag: &str) -> (ConfigurationPrefix, Vec<Brace>) {
        let arity = match tag {
            "49" => 43,
            "50" => 44,
            "52" => 46,
            "53" => 49,
            "56" => 52,
            "59" => 53,
            "62" => 55,
            "63" => 56,
            "64" => 57,
            "66" => 59,
            other => panic!("unknown tag {other}"),
        };
        let prefix = Layout::export_prefix(tag, arity).unwrap();
        let permissions: BTreeSet<u32> =
            permissions_of(&LEGACY_DEFAULT_FUNCTIONALITIES.iter().copied().collect());
        let (perm_enabled, flag_enabled): (Vec<u32>, Vec<u32>) =
            if !prefix.legacy_functionalities().is_empty() {
                (
                    permissions.iter().copied().collect(),
                    permissions.iter().copied().collect(),
                )
            } else if prefix == ConfigurationPrefix::V59 {
                (vec![28], vec![28])
            } else {
                (Vec::new(), Vec::new())
            };
        let mut fields = vec![Brace::num(0); arity];
        fields[0] = Brace::atom(tag);
        fields[26] = Brace::num(80327);
        if arity > 43 {
            fields[43] = Brace::num(80327);
        }
        fields[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(
            &ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(prefix)[0],
            &perm_enabled,
        );
        if let Some(spec) = prefix.legacy_permission_flags().first() {
            fields[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD] =
                legacy_permission_flags(spec, &flag_enabled);
        }
        if let Some(spec) = prefix.legacy_functionalities().first() {
            fields[Layout::FUNCTIONALITY_TABLE_SLOT] =
                legacy_functionality_table(spec, LEGACY_DEFAULT_FUNCTIONALITIES);
        }
        (prefix, fields)
    }

    #[test]
    fn measured_legacy_prefixes_project_to_v68() {
        let permissions = permissions_of(&LEGACY_DEFAULT_FUNCTIONALITIES.iter().copied().collect());
        let legacy_permissions =
            legacy_permissions_of(&LEGACY_DEFAULT_FUNCTIONALITIES.iter().copied().collect());
        let flags = permission_flags(&legacy_permissions, &BTreeMap::new());
        let functions = functionality_table(
            &LEGACY_DEFAULT_FUNCTIONALITIES.iter().copied().collect(),
            ConfigurationShape::V68,
            &[],
        );
        for tag in ["49", "50", "52", "53", "56", "59", "62", "63", "64", "66"] {
            let (prefix, fields) = legacy_tuple(tag);
            let perm_enabled: Vec<u32> = permissions.iter().copied().collect();
            for layout in
                ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(prefix)
            {
                let mut fields = fields.clone();
                fields[Layout::PERMISSION_TABLE_SLOT] =
                    legacy_permission_map(&layout, &perm_enabled);
                let projected = complete_export_prefix(&fields)
                    .unwrap_or_else(|error| panic!("tag {tag}: {error:#}"))
                    .unwrap_or_else(|| panic!("tag {tag}: not a legacy prefix"));
                assert_eq!(projected.len(), 61, "{tag}");
                assert_eq!(projected[0], Brace::num(68), "{tag}");
                assert_eq!(
                    projected[Layout::PERMISSION_TABLE_SLOT],
                    permission_table(&permissions, false, &BTreeMap::new())
                );
                assert_eq!(
                    projected[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD],
                    flags,
                    "{tag}"
                );
                assert_eq!(
                    projected[Layout::FUNCTIONALITY_TABLE_SLOT],
                    functions,
                    "{tag}"
                );
                assert_eq!(projected[43], Brace::num(80327), "{tag}");
                assert_eq!(projected[57], Brace::num(0), "{tag}");
                assert_eq!(projected[60], Brace::num(1), "{tag}");
            }
        }
    }

    #[test]
    fn oldest_root_permission_bits_project_the_platform_functionality_set() {
        let bits = BTreeSet::from([0, 1, 3, 5, 7, 9, 10]);
        assert_eq!(
            legacy_bit_functionalities(&bits),
            BTreeSet::from([0, 1, 2, 6, 11, 18, 19, 20, 21, 22, 24, 25, 38])
        );
        assert_eq!(
            legacy_bit_functionalities(&BTreeSet::new()),
            BTreeSet::from([0, 25])
        );
    }

    #[test]
    fn v64_functionality_34_keeps_permission_33_outside_field_40() {
        let (prefix, mut fields) = legacy_tuple("64");
        let function_spec = &prefix.legacy_functionalities()[0];
        let used = BTreeSet::from([0, 25, 34]);
        let used_vec: Vec<u32> = used.iter().copied().collect();
        fields[Layout::FUNCTIONALITY_TABLE_SLOT] =
            legacy_functionality_table(function_spec, &used_vec);
        let permissions = permissions_of(&used);
        let legacy_permissions = legacy_permissions_of(&used);
        assert!(!permissions.contains(&33));
        assert!(legacy_permissions.contains(&33));
        assert_eq!(prefix.legacy_permission_max_id(), 31);
        let low: Vec<u32> = permissions.iter().copied().collect();
        fields[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(
            &ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(prefix)[0],
            &low,
        );
        let flag_spec = &prefix.legacy_permission_flags()[0];
        let high: Vec<u32> = legacy_permissions.iter().copied().collect();
        fields[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD] =
            legacy_permission_flags(flag_spec, &high);
        let projected = complete_export_prefix(&fields).unwrap().unwrap();
        assert_eq!(
            projected[Layout::PERMISSION_TABLE_SLOT],
            permission_table(&permissions, false, &BTreeMap::new())
        );
        assert_eq!(
            projected[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD],
            permission_flags(&legacy_permissions, &BTreeMap::new())
        );
    }

    #[test]
    fn legacy_prefix_tables_reject_unmeasured_shapes() {
        let (_, fields) = legacy_tuple("62");
        let mut bad_version = fields.clone();
        let table = bad_version[Layout::FUNCTIONALITY_TABLE_SLOT]
            .as_list_mut()
            .unwrap();
        table[0] = Brace::atom("9");
        assert!(complete_export_prefix(&bad_version).is_err());

        let mut truncated = fields.clone();
        let table = truncated[Layout::FUNCTIONALITY_TABLE_SLOT]
            .as_list_mut()
            .unwrap();
        let last_pair = table.remove(table.len() - 2);
        assert!(last_pair.as_list().is_some());
        table[1] = Brace::num(table.len() as i64 - 3);
        assert!(complete_export_prefix(&truncated).is_err());

        let mut bad_map = fields.clone();
        let v62_layouts = ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(
            ConfigurationPrefix::V62,
        );
        bad_map[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(&v62_layouts[0], &[1]);
        assert!(complete_export_prefix(&bad_map).is_err());

        let mut empty_map = fields.clone();
        empty_map[Layout::PERMISSION_TABLE_SLOT] = super::super::brace::parse_row(b"{0}").unwrap();
        assert!(complete_export_prefix(&empty_map).is_err());

        let mut reordered = fields.clone();
        let mut layout = v62_layouts[0].clone();
        layout.swap(0, 1);
        reordered[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(&layout, &[]);
        assert!(complete_export_prefix(&reordered).is_err());

        let mut bad_flags = fields.clone();
        let spec = &ConfigurationPrefix::V62.legacy_permission_flags()[0];
        let table = bad_flags[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD]
            .as_list_mut()
            .unwrap();
        table[2].as_list_mut().unwrap()[1] = Brace::flag(true);
        assert!(complete_export_prefix(&bad_flags).is_err());
        assert_eq!(spec.version, "2");

        let (_, short_fields) = legacy_tuple("49");
        let mut out_of_range = short_fields;
        out_of_range[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(
            &[
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(6),
                Some(8),
            ],
            &[],
        );
        assert!(complete_export_prefix(&out_of_range).is_err());
    }

    #[test]
    fn v63_permission_tables_require_the_measured_pre_8322_mapping() {
        let (prefix, base) = legacy_tuple("63");
        assert_eq!(prefix, ConfigurationPrefix::V63);
        let flag_spec = &prefix.legacy_permission_flags()[0];
        let map_layout =
            &ibcmd_schema::metadata_record_upgrades::legacy_permission_map_layouts(prefix)[0];

        let used = BTreeSet::from([0, 12, 25]);
        let used_vec: Vec<u32> = used.iter().copied().collect();
        let mut fields = base.clone();
        fields[Layout::FUNCTIONALITY_TABLE_SLOT] =
            legacy_functionality_table(&prefix.legacy_functionalities()[0], &used_vec);
        fields[Layout::PERMISSION_TABLE_SLOT] = legacy_permission_map(map_layout, &[16, 28, 29]);
        fields[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD] =
            legacy_permission_flags(flag_spec, &[16, 28, 29]);
        assert!(complete_export_prefix(&fields).is_ok());

        let used_camera = BTreeSet::from([0, 18, 25]);
        let used_camera_vec: Vec<u32> = used_camera.iter().copied().collect();
        let mut missing_camera = base;
        missing_camera[Layout::FUNCTIONALITY_TABLE_SLOT] =
            legacy_functionality_table(&prefix.legacy_functionalities()[0], &used_camera_vec);
        missing_camera[Layout::PERMISSION_TABLE_SLOT] =
            legacy_permission_map(map_layout, &[28, 29]);
        missing_camera[ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD] =
            legacy_permission_flags(flag_spec, &[28, 29]);
        assert!(complete_export_prefix(&missing_camera).is_err());
    }
}

#[cfg(test)]
mod service_version_tests {
    use super::*;
    #[test]
    fn service_reader_and_writer_share_compatibility_and_feature_rules() {
        for (compatibility, xml) in [
            (80324, "2.20"),
            (80327, "2.20"),
            (80327, "2.21"),
            (80501, "2.21"),
        ] {
            let facts = ConfigurationFacts {
                uuid: String::new(),
                compatibility,
                shape: ConfigurationShape::V76,
                features: vec![],
            };
            let bytes = version_row(&facts).unwrap();
            assert!(validate_service_version_plain(&bytes, compatibility, xml).is_ok());
            assert!(validate_service_version_plain(&bytes, compatibility + 1, xml).is_err());
            assert!(validate_service_version_plain(&bytes, compatibility, "unknown").is_err());
        }
        let palette = ibcmd_platform::feature_uuid(ibcmd_platform::FEATURE_PALETTE_COLORS).unwrap();
        let facts = ConfigurationFacts {
            uuid: String::new(),
            compatibility: 80501,
            shape: ConfigurationShape::V76,
            features: vec![palette],
        };
        let bytes = version_row(&facts).unwrap();
        assert!(validate_service_version_plain(&bytes, 80501, "2.21").is_ok());
        assert!(validate_service_version_plain(&bytes, 80501, "2.20").is_err());
        let wrong_feature = String::from_utf8(bytes)
            .unwrap()
            .replace(palette, super::super::brace::NIL_UUID);
        assert!(validate_service_version_plain(wrong_feature.as_bytes(), 80501, "2.21").is_err());
        assert!(validate_service_version_plain(b"{{216,0,{80501,0}}}", 80501, "2.21").is_ok());
    }
}

#[cfg(test)]
mod native_legacy_version_tests {
    /// Native Linux 8.5.1.1150, tracked file-infobase/tiny.1CD.gz. Its
    /// descriptor compatibility is 80501 but its no-feature version is 216.
    #[test]
    fn native_linux_tiny_85_accepts_216_at_80501_without_features() {
        assert!(
            super::validate_service_version_plain(b"{{216,0,{80501,0}}}", 80501, "2.21").is_ok()
        );
    }
}
