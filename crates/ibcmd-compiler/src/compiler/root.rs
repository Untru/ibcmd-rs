//! Exact `root` and Configuration-body codecs.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter, Write as _};
use std::io::{self, Write};

use flate2::Compression;
use flate2::write::DeflateEncoder;
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_core::storage::{
    MultipartIdentity, StorageBuildError, StorageKey, StoragePatchBuildError, StoragePatchEntry,
    StoragePatchOutcome, StoragePatchTarget, StorageProvenance,
};
use ibcmd_core::value::MAX_CANONICAL_TEXT_BYTES;

use super::graph::{BootstrapGraph, BootstrapGraphError, SpecialEntryKind};
use super::identity::{BootstrapIdentities, derive_generation_uuid_v8};
use super::version::{SpecialEntryProfile, SpecialEntryProfileError};

const UTF8_BOM: &[u8; 3] = b"\xef\xbb\xbf";
const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
const DESIGN_TIME_REFERENCE_CLASS_UUID: &str =
    ibcmd_schema::configuration_root::ConfigurationDefaultRolesLayout::REFERENCE_CLASS_ID;
const USE_PURPOSE_CLASS_UUID: &str = "1708fdaa-cbce-4289-b373-07a5a74bee91";
const COMPATIBILITY_OPTION_CLASS_UUID: &str = "e4c53f94-e5f7-4a34-8c10-218bd811cae1";
const MAX_CONFIGURATION_LANGUAGE_BYTES: usize = 64;

/// Failure to compile an evidence-backed special entry.
#[derive(Debug)]
pub enum SpecialEntryBuildError {
    /// The selected profile has no exact special-entry layout.
    Profile(SpecialEntryProfileError),
    /// The bootstrap graph cannot resolve or verify an entry.
    Graph(BootstrapGraphError),
    /// A neutral storage component rejected a derived value.
    Storage(StorageBuildError),
    /// A neutral storage patch component rejected a payload or outcome.
    Patch(StoragePatchBuildError),
    /// Raw-DEFLATE encoding failed.
    Deflate(io::Error),
    /// Physical routes and special-entry layouts came from different profiles.
    ProfileMismatch {
        /// Profile used to resolve graph routes.
        graph: ProfileId,
        /// Profile used to resolve special layouts.
        special: ProfileId,
    },
    /// A serialized service-entry pair count overflowed its machine bound.
    PairCountOverflow {
        /// Service entry being serialized.
        entry: &'static str,
    },
    /// The typed Configuration projection violates the exact layout contract.
    InvalidConfigurationModel {
        /// Stable, path-oriented explanation.
        reason: String,
    },
    /// A top-level family has no slot in the selected Configuration layout.
    UnsupportedConfigurationFamily {
        /// Object that cannot be routed.
        object: ObjectUuid,
        /// Open canonical family name.
        kind: String,
    },
    /// A top-level object is absent from the physical inventory.
    MissingConfigurationRoute {
        /// Object whose primary row cannot be resolved.
        object: ObjectUuid,
    },
}

impl Display for SpecialEntryBuildError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile(source) => {
                write!(formatter, "unsupported special-entry profile: {source}")
            }
            Self::Graph(source) => write!(formatter, "invalid bootstrap graph: {source}"),
            Self::Storage(source) => {
                write!(formatter, "invalid special-entry storage value: {source}")
            }
            Self::Patch(source) => write!(formatter, "invalid special-entry patch: {source}"),
            Self::Deflate(source) => {
                write!(formatter, "failed to raw-deflate special entry: {source}")
            }
            Self::ProfileMismatch { graph, special } => write!(
                formatter,
                "bootstrap graph profile `{graph}` differs from special-entry profile `{special}`"
            ),
            Self::PairCountOverflow { entry } => {
                write!(formatter, "{entry} pair count overflowed usize")
            }
            Self::InvalidConfigurationModel { reason } => {
                write!(formatter, "invalid Configuration body model: {reason}")
            }
            Self::UnsupportedConfigurationFamily { object, kind } => write!(
                formatter,
                "top-level Configuration child {object} has unsupported family `{kind}`"
            ),
            Self::MissingConfigurationRoute { object } => write!(
                formatter,
                "top-level Configuration child {object} has no primary storage route"
            ),
        }
    }
}

impl Error for SpecialEntryBuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Profile(source) => Some(source),
            Self::Graph(source) => Some(source),
            Self::Storage(source) => Some(source),
            Self::Patch(source) => Some(source),
            Self::Deflate(source) => Some(source),
            Self::ProfileMismatch { .. } => None,
            Self::PairCountOverflow { .. } => None,
            Self::InvalidConfigurationModel { .. }
            | Self::UnsupportedConfigurationFamily { .. }
            | Self::MissingConfigurationRoute { .. } => None,
        }
    }
}

impl From<SpecialEntryProfileError> for SpecialEntryBuildError {
    fn from(source: SpecialEntryProfileError) -> Self {
        Self::Profile(source)
    }
}

impl From<BootstrapGraphError> for SpecialEntryBuildError {
    fn from(source: BootstrapGraphError) -> Self {
        Self::Graph(source)
    }
}

impl From<StorageBuildError> for SpecialEntryBuildError {
    fn from(source: StorageBuildError) -> Self {
        Self::Storage(source)
    }
}

impl From<StoragePatchBuildError> for SpecialEntryBuildError {
    fn from(source: StoragePatchBuildError) -> Self {
        Self::Patch(source)
    }
}

/// Native startup mode retained by the Configuration root properties.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationRunMode {
    /// Ordinary application startup.
    OrdinaryApplication,
    /// Managed application startup.
    ManagedApplication,
}

impl ConfigurationRunMode {
    const fn native_code(self) -> &'static str {
        match self {
            Self::OrdinaryApplication => "0",
            Self::ManagedApplication => "1",
        }
    }
}

/// Native script language retained by the Configuration root properties.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationScriptVariant {
    /// Russian-language script syntax.
    Russian,
    /// English-language script syntax.
    English,
}

impl ConfigurationScriptVariant {
    const fn native_code(self) -> &'static str {
        match self {
            Self::Russian => "0",
            Self::English => "1",
        }
    }
}

/// One exact language/content pair in a native localized property.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigurationLocalizedString {
    /// Non-empty source language token.
    pub language: String,
    /// Exact Unicode content.
    pub content: String,
}

impl ConfigurationLocalizedString {
    /// Retains a language/content pair; compilation applies the shared bounds.
    pub fn new(language: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            content: content.into(),
        }
    }
}

/// Typed, base-free projection of the Configuration properties supported by
/// the `configuration-v68-seven-sections-v1` profile cohort.
///
/// Fields outside this projection are deliberately not accepted as raw native
/// fragments. An XML adapter must reject non-default opaque Configuration
/// facets before calling this compiler.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigurationBodyProperties {
    /// Configuration name.
    pub name: String,
    /// Localized synonym.
    pub synonyms: Vec<ConfigurationLocalizedString>,
    /// Configuration comment.
    pub comment: String,
    /// Optional object-name prefix.
    pub name_prefix: String,
    /// Startup mode.
    pub default_run_mode: ConfigurationRunMode,
    /// Localized brief information.
    pub brief_information: Vec<ConfigurationLocalizedString>,
    /// Localized detailed information.
    pub detailed_information: Vec<ConfigurationLocalizedString>,
    /// Localized copyright text.
    pub copyright: Vec<ConfigurationLocalizedString>,
    /// Localized vendor information address.
    pub vendor_information_address: Vec<ConfigurationLocalizedString>,
    /// Localized configuration information address.
    pub configuration_information_address: Vec<ConfigurationLocalizedString>,
    /// Default Style object, when explicitly selected.
    pub default_style: Option<ObjectUuid>,
    /// Default Language object, when explicitly selected.
    pub default_language: Option<ObjectUuid>,
    /// Script syntax variant.
    pub script_variant: ConfigurationScriptVariant,
    /// Vendor name.
    pub vendor: String,
    /// Application version text.
    pub version: String,
    /// Update catalog address.
    pub update_catalog_address: String,
    /// Four optional SettingsStorage references in native slot order.
    pub settings_storages: [Option<ObjectUuid>; 4],
    /// Exact numeric ConfigurationExtensionCompatibilityMode selector.
    pub extension_compatibility_mode: u32,
    /// Exact numeric CompatibilityMode selector.
    pub compatibility_mode: u32,
    /// Whether the PlatformApplication use purpose is declared.
    pub use_platform_application: bool,
    /// Default Role objects in declared order.
    pub default_roles: Vec<ObjectUuid>,
    /// Enabled mobile functionality IDs (`0..=27` and `32..=41`).
    pub enabled_mobile_functionalities: Vec<u32>,
    /// Permission-message IDs and exact localized descriptions, distinct from functionalities.
    pub mobile_permission_messages: Vec<ibcmd_xml::metadata::ConfigurationMobilePermissionMessage>,
    /// Config-body tuple bytes for the six Configuration properties whose
    /// coordinate inside that tuple is corpus-proven.
    pub evidenced_property_digits: ConfigurationEvidencedPropertyDigits,
}

/// The exact config-body tuple byte for each Configuration `<Properties>`
/// element whose position in that tuple is proven by
/// MINI-GATE-A-CONFIG-PROPS-01's single-field isolation corpora (tuple fields
/// 13/28/29/36/38/41, i.e. all-default byte offsets 428/623/625/867/906/2669).
///
/// `None` means the source tree never named that property, and the compiler
/// keeps the pre-evidence constant it has always written into that field --
/// existing callers stay byte-for-byte unchanged. `Some(digit)` is only ever
/// produced by
/// `ibcmd_schema::ConfigurationPropertiesEvidencedDefaultBlockPolicy`'s proven
/// lexeme maps, never by this compiler guessing at an encoding.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ConfigurationEvidencedPropertyDigits {
    /// `IncludeHelpInContents` (tuple field 13).
    pub include_help_in_contents: Option<u8>,
    /// `UseManagedFormInOrdinaryApplication` (tuple field 28).
    pub use_managed_form_in_ordinary_application: Option<u8>,
    /// `UseOrdinaryFormInManagedApplication` (tuple field 29).
    pub use_ordinary_form_in_managed_application: Option<u8>,
    /// `ModalityUseMode` (tuple field 36).
    pub modality_use_mode: Option<u8>,
    /// `InterfaceCompatibilityMode` (tuple field 38).
    pub interface_compatibility_mode: Option<u8>,
    /// `SynchronousPlatformExtensionAndAddInCallUseMode` (tuple field 41).
    pub synchronous_platform_extension_and_add_in_call_use_mode: Option<u8>,
}

impl ConfigurationBodyProperties {
    /// Creates the smallest fully typed projection for the selected target
    /// compatibility. All optional references and mobile capabilities are off.
    pub fn minimal(name: impl Into<String>, compatibility: u32) -> Self {
        Self {
            name: name.into(),
            synonyms: Vec::new(),
            comment: String::new(),
            name_prefix: String::new(),
            default_run_mode: ConfigurationRunMode::ManagedApplication,
            brief_information: Vec::new(),
            detailed_information: Vec::new(),
            copyright: Vec::new(),
            vendor_information_address: Vec::new(),
            configuration_information_address: Vec::new(),
            default_style: None,
            default_language: None,
            script_variant: ConfigurationScriptVariant::Russian,
            vendor: String::new(),
            version: String::new(),
            update_catalog_address: String::new(),
            settings_storages: [None; 4],
            extension_compatibility_mode: compatibility,
            compatibility_mode: compatibility,
            use_platform_application: true,
            default_roles: Vec::new(),
            enabled_mobile_functionalities: Vec::new(),
            mobile_permission_messages: Vec::new(),
            evidenced_property_digits: ConfigurationEvidencedPropertyDigits::default(),
        }
    }
}

#[derive(Clone, Copy)]
struct ConfigurationFamilySlot {
    class_id: &'static str,
    kind: Option<&'static str>,
}

impl ConfigurationFamilySlot {
    const fn mapped(class_id: &'static str, kind: &'static str) -> Self {
        Self {
            class_id,
            kind: Some(kind),
        }
    }
}

#[derive(Clone, Copy)]
enum ConfigurationSectionWrapper {
    RootProperties,
    Directory,
    ZeroIdentity,
    DirectIdentity,
}

#[derive(Clone, Copy)]
struct ConfigurationSectionLayout {
    class_id: &'static str,
    wrapper: ConfigurationSectionWrapper,
    slots: &'static [ConfigurationFamilySlot],
}

const CONFIGURATION_SECTION_1: [ConfigurationFamilySlot; 25] = [
    ConfigurationFamilySlot::mapped("09736b02-9cac-4e3f-b4f7-d3e9576ab948", "Role"),
    ConfigurationFamilySlot::mapped("0c89c792-16c3-11d5-b96b-0050bae0a95d", "CommonTemplate"),
    ConfigurationFamilySlot::mapped("0fe48980-252d-11d6-a3c7-0050bae0a776", "CommonModule"),
    ConfigurationFamilySlot::mapped("0fffc09c-8f4c-47cc-b41c-8d5c5a221d79", "HTTPService"),
    ConfigurationFamilySlot::mapped("11bdaf85-d5ad-4d91-bb24-aa0eee139052", "ScheduledJob"),
    ConfigurationFamilySlot::mapped("15794563-ccec-41f6-a83c-ec5f7b9a5bc1", "CommonAttribute"),
    ConfigurationFamilySlot::mapped("24c43748-c938-45d0-8d14-01424a72b11e", "SessionParameter"),
    ConfigurationFamilySlot::mapped(
        "30d554db-541e-4f62-8970-a1c6dcfeb2bc",
        "FunctionalOptionsParameter",
    ),
    ConfigurationFamilySlot::mapped("37f2fa9a-b276-11d4-9435-004095e12fc7", "Subsystem"),
    ConfigurationFamilySlot::mapped("39bddf6a-0c3c-452b-921c-d99cfa1c2f1b", "Interface"),
    ConfigurationFamilySlot::mapped("3e5404af-6ef8-4c73-ad11-91bd2dfac4c8", "Style"),
    ConfigurationFamilySlot::mapped("3e7bfcc0-067d-11d6-a3c7-0050bae0a776", "FilterCriterion"),
    ConfigurationFamilySlot::mapped("46b4cd97-fd13-4eaa-aba2-3bddd7699218", "SettingsStorage"),
    ConfigurationFamilySlot::mapped("4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc", "EventSubscription"),
    ConfigurationFamilySlot::mapped("58848766-36ea-4076-8800-e91eb49590d7", "StyleItem"),
    ConfigurationFamilySlot::mapped("6e6dc072-b7ac-41e7-8f88-278d25b6da2a", "Bot"),
    ConfigurationFamilySlot::mapped("7dcd43d9-aca5-4926-b549-1842e6a4e8cf", "CommonPicture"),
    ConfigurationFamilySlot::mapped("857c4a91-e5f4-4fac-86ec-787626f1c108", "ExchangePlan"),
    ConfigurationFamilySlot::mapped("8657032e-7740-4e1d-a3ba-5dd6e8afb78f", "WebService"),
    ConfigurationFamilySlot::mapped("9cd510ce-abfc-11d4-9434-004095e12fc7", "Language"),
    ConfigurationFamilySlot::mapped(
        ibcmd_schema::websocket_client::WebSocketClientLayout::FAMILY_UUID,
        ibcmd_schema::websocket_client::WebSocketClientLayout::KIND,
    ),
    ConfigurationFamilySlot::mapped("af547940-3268-434f-a3e7-e47d6d2638c3", "FunctionalOption"),
    ConfigurationFamilySlot::mapped("c045099e-13b9-4fb6-9d50-fca00202971e", "DefinedType"),
    ConfigurationFamilySlot::mapped("cc9df798-7c94-4616-97d2-7aa0b7bc515e", "XDTOPackage"),
    ConfigurationFamilySlot::mapped("d26096fb-7a5d-4df9-af63-47d04771fa9b", "WSReference"),
];

const CONFIGURATION_SECTION_2: [ConfigurationFamilySlot; 15] = [
    ConfigurationFamilySlot::mapped("0195e80c-b157-11d4-9435-004095e12fc7", "Constant"),
    ConfigurationFamilySlot::mapped("061d872a-5787-460e-95ac-ed74ea3a3e84", "Document"),
    ConfigurationFamilySlot::mapped("07ee8426-87f1-11d5-b99c-0050bae0a95d", "CommonForm"),
    ConfigurationFamilySlot::mapped(
        "13134201-f60b-11d5-a3c7-0050bae0a776",
        "InformationRegister",
    ),
    ConfigurationFamilySlot::mapped("1c57eabe-7349-44b3-b1de-ebfeab67b47d", "CommandGroup"),
    ConfigurationFamilySlot::mapped("2f1a5187-fb0e-4b05-9489-dc5dd6412348", "CommonCommand"),
    ConfigurationFamilySlot::mapped("36a8e346-9aaa-4af9-bdbd-83be3c177977", "DocumentNumerator"),
    ConfigurationFamilySlot::mapped("4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d", "DocumentJournal"),
    ConfigurationFamilySlot::mapped("631b75a0-29e2-11d6-a3c7-0050bae0a776", "Report"),
    ConfigurationFamilySlot::mapped(
        "82a1b659-b220-4d94-a9bd-14d757b95a48",
        "ChartOfCharacteristicTypes",
    ),
    ConfigurationFamilySlot::mapped(
        "b64d9a40-1642-11d6-a3c7-0050bae0a776",
        "AccumulationRegister",
    ),
    ConfigurationFamilySlot::mapped("bc587f20-35d9-11d6-a3c7-0050bae0a776", "Sequence"),
    ConfigurationFamilySlot::mapped("bf845118-327b-4682-b5c6-285d2a0eb296", "DataProcessor"),
    ConfigurationFamilySlot::mapped("cf4abea6-37b2-11d4-940f-008048da11f9", "Catalog"),
    ConfigurationFamilySlot::mapped("f6a80749-5ad7-400b-8519-39dc5dff2542", "Enum"),
];

const CONFIGURATION_SECTION_3: [ConfigurationFamilySlot; 2] = [
    ConfigurationFamilySlot::mapped("238e7e88-3c5f-48b2-8a3b-81ebbecb20ed", "ChartOfAccounts"),
    ConfigurationFamilySlot::mapped("2deed9b8-0056-4ffe-a473-c20a6c32a0bc", "AccountingRegister"),
];

const CONFIGURATION_SECTION_4: [ConfigurationFamilySlot; 2] = [
    ConfigurationFamilySlot::mapped(
        "30b100d6-b29f-47ac-aec7-cb8ca8a54767",
        "ChartOfCalculationTypes",
    ),
    ConfigurationFamilySlot::mapped(
        "f2de87a8-64e5-45eb-a22d-b3aedab050e7",
        "CalculationRegister",
    ),
];

const CONFIGURATION_SECTION_5: [ConfigurationFamilySlot; 2] = [
    ConfigurationFamilySlot::mapped("3e63355c-1378-4953-be9b-1deb5fb6bec5", "Task"),
    ConfigurationFamilySlot::mapped("fcd3404e-1523-48ce-9bc0-ecdb822684a1", "BusinessProcess"),
];

const CONFIGURATION_SECTION_6: [ConfigurationFamilySlot; 1] = [ConfigurationFamilySlot::mapped(
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5",
    "ExternalDataSource",
)];

const CONFIGURATION_SECTION_7: [ConfigurationFamilySlot; 1] = [ConfigurationFamilySlot::mapped(
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d",
    "IntegrationService",
)];

const CONFIGURATION_SECTIONS: [ConfigurationSectionLayout; 7] = [
    ConfigurationSectionLayout {
        class_id: "9cd510cd-abfc-11d4-9434-004095e12fc7",
        wrapper: ConfigurationSectionWrapper::RootProperties,
        slots: &CONFIGURATION_SECTION_1,
    },
    ConfigurationSectionLayout {
        class_id: "9fcd25a0-4822-11d4-9414-008048da11f9",
        wrapper: ConfigurationSectionWrapper::Directory,
        slots: &CONFIGURATION_SECTION_2,
    },
    ConfigurationSectionLayout {
        class_id: "e3687481-0a87-462c-a166-9f34594f9bba",
        wrapper: ConfigurationSectionWrapper::ZeroIdentity,
        slots: &CONFIGURATION_SECTION_3,
    },
    ConfigurationSectionLayout {
        class_id: "9de14907-ec23-4a07-96f0-85521cb6b53b",
        wrapper: ConfigurationSectionWrapper::DirectIdentity,
        slots: &CONFIGURATION_SECTION_4,
    },
    ConfigurationSectionLayout {
        class_id: "51f2d5d8-ea4d-4064-8892-82951750031e",
        wrapper: ConfigurationSectionWrapper::ZeroIdentity,
        slots: &CONFIGURATION_SECTION_5,
    },
    ConfigurationSectionLayout {
        class_id: "e68182ea-4237-4383-967f-90c1e3370bc7",
        wrapper: ConfigurationSectionWrapper::DirectIdentity,
        slots: &CONFIGURATION_SECTION_6,
    },
    ConfigurationSectionLayout {
        class_id: "fb282519-d103-4dd3-bc12-cb271d631dfc",
        wrapper: ConfigurationSectionWrapper::DirectIdentity,
        slots: &CONFIGURATION_SECTION_7,
    },
];

/// The metadata kind a configuration root family holds, by the family's
/// class id (`{<class>,<count>,<object uuids>…}` in the root row).
#[doc(hidden)]
pub fn configuration_family_kind(class_id: &str) -> Option<&'static str> {
    CONFIGURATION_SECTIONS
        .iter()
        .flat_map(|section| section.slots.iter())
        .find(|slot| slot.class_id.eq_ignore_ascii_case(class_id))
        .and_then(|slot| slot.kind)
}

/// Compiles the exact evidence-backed native `root` row.
///
/// Plaintext is UTF-8 BOM followed by `{2,<configuration UUID>,}`. The empty
/// third field and trailing comma are part of the native contract.
pub fn compile_root(
    graph: &BootstrapGraph,
    profile: &SpecialEntryProfile,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    compile_root_with_policy(graph, profile, SourceOperationPolicy::Bounded, &mut || {
        Ok(())
    })
}

/// Compiles the same root with an explicit operation policy.
pub fn compile_root_with_policy(
    graph: &BootstrapGraph,
    profile: &SpecialEntryProfile,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    check()?;
    ensure_graph_profile(graph, profile)?;
    graph.validate_special_references()?;
    let plaintext = match policy {
        SourceOperationPolicy::Bounded => {
            let mut plaintext = Vec::with_capacity(80);
            plaintext.extend_from_slice(UTF8_BOM);
            write!(&mut plaintext, "{{2,{},}}", graph.configuration_uuid())
                .expect("writing to Vec cannot fail");
            plaintext
        }
        SourceOperationPolicy::Source => {
            let mut plaintext = CheckedText::new(check);
            write!(
                &mut plaintext,
                "\u{feff}{{2,{},}}",
                graph.configuration_uuid()
            )
            .expect("text sink retains its first failure");
            plaintext.finish()?.into_bytes()
        }
    };
    compiled_special_entry_with_policy(SpecialEntryKind::Root, &plaintext, profile, policy, check)
}

/// Compiles the exact profile-backed Configuration metadata body without a
/// base artifact.
///
/// The seven internal object IDs are deterministic UUIDv8 values derived from
/// the target profile, outer Configuration UUID and section class ID. Family
/// lists are projected from top-level canonical identities in UUID order.
pub fn compile_configuration_body(
    identities: &BootstrapIdentities,
    graph: &BootstrapGraph,
    profile: &SpecialEntryProfile,
    properties: &ConfigurationBodyProperties,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    compile_configuration_body_with_policy(
        identities,
        graph,
        profile,
        properties,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Compiles the same Configuration body with checked source resource accounting.
pub fn compile_configuration_body_with_policy(
    identities: &BootstrapIdentities,
    graph: &BootstrapGraph,
    profile: &SpecialEntryProfile,
    properties: &ConfigurationBodyProperties,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    check()?;
    ensure_graph_profile(graph, profile)?;
    graph.validate_special_references()?;
    if identities.configuration_uuid() != graph.configuration_uuid() {
        return invalid_configuration(
            "identity and storage graphs name different Configuration UUIDs",
        );
    }
    validate_configuration_properties(identities, graph, properties, policy)?;
    let families = collect_configuration_families(identities, graph, check)?;
    let section_ids = configuration_section_ids(graph, profile);

    let plaintext = match policy {
        SourceOperationPolicy::Bounded => {
            let mut plaintext = String::new();
            render_configuration(&mut plaintext, graph, properties, &families, &section_ids);
            plaintext.into_bytes()
        }
        SourceOperationPolicy::Source => {
            let mut plaintext = CheckedText::new(check);
            render_configuration(&mut plaintext, graph, properties, &families, &section_ids);
            plaintext.finish()?.into_bytes()
        }
    };

    let key = graph.configuration_uuid().to_string();
    let bytes = raw_deflate_with_policy(&plaintext, policy, check)?;
    Ok(StoragePatchEntry::new(
        StoragePatchTarget::new(
            StorageKey::new_with_policy(&key, policy, check)?,
            MultipartIdentity::single(),
            special_provenance(profile, "configuration-body")?,
        ),
        StoragePatchOutcome::compiled_with_source_policy(bytes, policy, check)?,
    ))
}

fn render_configuration(
    plaintext: &mut impl TextSink,
    graph: &BootstrapGraph,
    properties: &ConfigurationBodyProperties,
    families: &[Vec<Vec<ObjectUuid>>],
    section_ids: &[String; 7],
) {
    plaintext.push('\u{feff}');
    write!(plaintext, "{{2,\r\n{{{}}},7", graph.configuration_uuid())
        .expect("writing to String cannot fail");
    for (index, section) in CONFIGURATION_SECTIONS.iter().enumerate() {
        plaintext.push_str(",\r\n{");
        plaintext.push_str(section.class_id);
        plaintext.push_str(",\r\n");
        push_configuration_section(
            plaintext,
            section,
            &section_ids[index],
            &families[index],
            properties,
        );
        plaintext.push('}');
    }
    plaintext.push_str(",\r\n{{0,\"\",\"\"}}\r\n}");
}

fn configuration_section_ids(graph: &BootstrapGraph, profile: &SpecialEntryProfile) -> [String; 7] {
    std::array::from_fn(|index| {
        derive_generation_uuid_v8(
            b"configuration-contained-object",
            &[
                profile.profile_id().as_str().as_bytes(),
                graph.configuration_uuid().as_bytes(),
                CONFIGURATION_SECTIONS[index].class_id.as_bytes(),
            ],
        )
        .to_string()
    })
}

fn collect_configuration_families(
    identities: &BootstrapIdentities,
    graph: &BootstrapGraph,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<Vec<Vec<ObjectUuid>>>, SpecialEntryBuildError> {
    let mut families = CONFIGURATION_SECTIONS
        .iter()
        .map(|section| vec![Vec::new(); section.slots.len()])
        .collect::<Vec<_>>();

    for object in identities.objects() {
        check()?;
        if object.uuid() == identities.configuration_uuid() {
            if object.kind().as_str() != "Configuration" || object.owner().is_some() {
                return invalid_configuration(
                    "the Configuration identity must be a top-level Configuration object",
                );
            }
            continue;
        }
        if object.owner().is_some() {
            continue;
        }
        if graph.primary_object_entry(object.uuid()).is_none() {
            return Err(SpecialEntryBuildError::MissingConfigurationRoute {
                object: object.uuid(),
            });
        }

        let mut target = None;
        for (section_index, section) in CONFIGURATION_SECTIONS.iter().enumerate() {
            for (slot_index, slot) in section.slots.iter().enumerate() {
                if slot.kind == Some(object.kind().as_str()) {
                    target = Some((section_index, slot_index));
                    break;
                }
            }
            if target.is_some() {
                break;
            }
        }
        let Some((section_index, slot_index)) = target else {
            return Err(SpecialEntryBuildError::UnsupportedConfigurationFamily {
                object: object.uuid(),
                kind: object.kind().as_str().to_owned(),
            });
        };
        families[section_index][slot_index]
            .try_reserve(1)
            .map_err(|error| allocation("Configuration family inventory", error))?;
        families[section_index][slot_index].push(object.uuid());
    }

    for section in &mut families {
        for family in section {
            family.sort_unstable();
        }
    }
    Ok(families)
}

fn validate_configuration_properties(
    identities: &BootstrapIdentities,
    graph: &BootstrapGraph,
    properties: &ConfigurationBodyProperties,
    policy: SourceOperationPolicy,
) -> Result<(), SpecialEntryBuildError> {
    if properties.name.is_empty() {
        return invalid_configuration("Properties/Name is empty");
    }
    for (path, value) in [
        ("Properties/Name", properties.name.as_str()),
        ("Properties/Comment", properties.comment.as_str()),
        ("Properties/NamePrefix", properties.name_prefix.as_str()),
        ("Properties/Vendor", properties.vendor.as_str()),
        ("Properties/Version", properties.version.as_str()),
        (
            "Properties/UpdateCatalogAddress",
            properties.update_catalog_address.as_str(),
        ),
    ] {
        validate_configuration_text(path, value, policy)?;
    }
    for (path, values) in [
        ("Properties/Synonym", properties.synonyms.as_slice()),
        (
            "Properties/BriefInformation",
            properties.brief_information.as_slice(),
        ),
        (
            "Properties/DetailedInformation",
            properties.detailed_information.as_slice(),
        ),
        ("Properties/Copyright", properties.copyright.as_slice()),
        (
            "Properties/VendorInformationAddress",
            properties.vendor_information_address.as_slice(),
        ),
        (
            "Properties/ConfigurationInformationAddress",
            properties.configuration_information_address.as_slice(),
        ),
    ] {
        validate_localized_strings(
            path,
            values
                .iter()
                .map(|value| (value.language.as_str(), value.content.as_str())),
            policy,
        )?;
    }
    for (path, value) in [
        (
            "Properties/ConfigurationExtensionCompatibilityMode",
            properties.extension_compatibility_mode,
        ),
        (
            "Properties/CompatibilityMode",
            properties.compatibility_mode,
        ),
    ] {
        if value != 0 && value < 80_000 {
            return invalid_configuration(&format!(
                "{path} selector {value} is neither zero nor a platform compatibility value"
            ));
        }
    }

    validate_reference(
        identities,
        graph,
        "Properties/DefaultStyle",
        properties.default_style,
        "Style",
    )?;
    validate_reference(
        identities,
        graph,
        "Properties/DefaultLanguage",
        properties.default_language,
        "Language",
    )?;
    for (index, reference) in properties.settings_storages.iter().enumerate() {
        validate_reference(
            identities,
            graph,
            &format!("Properties/SettingsStorage[{index}]"),
            *reference,
            "SettingsStorage",
        )?;
    }
    let mut roles = BTreeSet::new();
    for (index, role) in properties.default_roles.iter().copied().enumerate() {
        if !roles.insert(role) {
            return invalid_configuration(&format!(
                "Properties/DefaultRoles[{index}] duplicates {role}"
            ));
        }
        validate_reference(
            identities,
            graph,
            &format!("Properties/DefaultRoles[{index}]"),
            Some(role),
            "Role",
        )?;
    }

    validate_evidenced_property_digits(properties)?;

    let allowed_mobile_ids = mobile_functionality_ids().collect::<BTreeSet<_>>();
    let mut mobile_ids = BTreeSet::new();
    for id in &properties.enabled_mobile_functionalities {
        if !allowed_mobile_ids.contains(id) {
            return invalid_configuration(&format!(
                "Properties/UsedMobileApplicationFunctionalities contains unsupported ID {id}"
            ));
        }
        if !mobile_ids.insert(*id) {
            return invalid_configuration(&format!(
                "Properties/UsedMobileApplicationFunctionalities duplicates ID {id}"
            ));
        }
    }
    let mut permission_ids = BTreeSet::new();
    for message in &properties.mobile_permission_messages {
        if ibcmd_schema::configuration_mobile::legacy_permission_id(message.permission).is_none()
            || !permission_ids.insert(message.permission)
        {
            return invalid_configuration("mobile permission ID is unknown or duplicated");
        }
        validate_localized_strings(
            "Properties/UsedMobileApplicationFunctionalities/permissionMessage",
            message
                .description
                .iter()
                .map(|(language, content)| (language.as_str(), content.as_str())),
            policy,
        )?;
    }
    Ok(())
}

/// Re-checks every evidenced digit against the proven value map that produced
/// it, and refuses the one input shape this compiler cannot encode: tuple
/// field 13 is corpus-proven to carry `IncludeHelpInContents`, yet this
/// compiler's legacy projection puts `ScriptVariant` in the very same field.
/// When both are named and disagree on that byte there is no honest output,
/// so the compilation fails closed instead of silently dropping one of them.
fn validate_evidenced_property_digits(
    properties: &ConfigurationBodyProperties,
) -> Result<(), SpecialEntryBuildError> {
    let policy = ibcmd_schema::configuration_properties_evidenced_default_block_policy();
    let digits = &properties.evidenced_property_digits;
    for (path, digit, accepted) in [
        (
            "Properties/IncludeHelpInContents",
            digits.include_help_in_contents,
            policy.include_help_in_contents_xml(digits.include_help_in_contents.unwrap_or(b'0')),
        ),
        (
            "Properties/UseManagedFormInOrdinaryApplication",
            digits.use_managed_form_in_ordinary_application,
            policy.use_managed_form_in_ordinary_application_xml(
                digits
                    .use_managed_form_in_ordinary_application
                    .unwrap_or(b'0'),
            ),
        ),
        (
            "Properties/UseOrdinaryFormInManagedApplication",
            digits.use_ordinary_form_in_managed_application,
            policy.use_ordinary_form_in_managed_application_xml(
                digits
                    .use_ordinary_form_in_managed_application
                    .unwrap_or(b'0'),
            ),
        ),
        (
            "Properties/ModalityUseMode",
            digits.modality_use_mode,
            policy.modality_use_mode_xml(digits.modality_use_mode.unwrap_or(b'2')),
        ),
        (
            "Properties/InterfaceCompatibilityMode",
            digits.interface_compatibility_mode,
            policy.interface_compatibility_mode_xml(
                digits.interface_compatibility_mode.unwrap_or(b'2'),
            ),
        ),
        (
            "Properties/SynchronousPlatformExtensionAndAddInCallUseMode",
            digits.synchronous_platform_extension_and_add_in_call_use_mode,
            policy.synchronous_platform_extension_and_add_in_call_use_mode_xml(
                digits
                    .synchronous_platform_extension_and_add_in_call_use_mode
                    .unwrap_or(b'2'),
            ),
        ),
    ] {
        if digit.is_some() && accepted.is_none() {
            return invalid_configuration(&format!(
                "{path} carries a config-body byte outside its corpus-proven value map"
            ));
        }
    }

    if let Some(digit) = digits.include_help_in_contents
        && digit != properties.script_variant.native_code().as_bytes()[0]
    {
        return invalid_configuration(
            "Properties/IncludeHelpInContents and Properties/ScriptVariant both project onto \
             config-body tuple field 13 (the corpus-proven IncludeHelpInContents coordinate) \
             and disagree on its byte; ScriptVariant has no separately proven coordinate, so \
             this pair cannot be compiled",
        );
    }
    Ok(())
}

fn validate_configuration_text(
    path: &str,
    value: &str,
    policy: SourceOperationPolicy,
) -> Result<(), SpecialEntryBuildError> {
    if policy == SourceOperationPolicy::Bounded && value.len() > MAX_CANONICAL_TEXT_BYTES {
        invalid_configuration(&format!(
            "{path} has {} UTF-8 bytes, exceeding {MAX_CANONICAL_TEXT_BYTES}",
            value.len()
        ))
    } else {
        Ok(())
    }
}

fn validate_localized_strings<'a>(
    path: &str,
    values: impl IntoIterator<Item = (&'a str, &'a str)>,
    policy: SourceOperationPolicy,
) -> Result<(), SpecialEntryBuildError> {
    let mut languages = BTreeSet::new();
    for (index, (language, content)) in values.into_iter().enumerate() {
        if language.is_empty() || language.len() > MAX_CONFIGURATION_LANGUAGE_BYTES {
            return invalid_configuration(&format!(
                "{path}[{index}]/lang is empty or exceeds {MAX_CONFIGURATION_LANGUAGE_BYTES} bytes"
            ));
        }
        if !languages.insert(language) {
            return invalid_configuration(&format!(
                "{path}[{index}] duplicates language `{language}`"
            ));
        }
        validate_configuration_text(&format!("{path}[{index}]/content"), content, policy)?;
    }
    Ok(())
}

fn validate_reference(
    identities: &BootstrapIdentities,
    graph: &BootstrapGraph,
    path: &str,
    reference: Option<ObjectUuid>,
    expected_kind: &str,
) -> Result<(), SpecialEntryBuildError> {
    let Some(reference) = reference else {
        return Ok(());
    };
    let Some(object) = identities.object(reference) else {
        return invalid_configuration(&format!("{path} references unknown object {reference}"));
    };
    if object.kind().as_str() != expected_kind || object.owner().is_some() {
        return invalid_configuration(&format!(
            "{path} references {} object {reference}; expected top-level {expected_kind}",
            object.kind()
        ));
    }
    if graph.primary_object_entry(reference).is_none() {
        return invalid_configuration(&format!(
            "{path} references {reference} without a primary storage route"
        ));
    }
    Ok(())
}

fn invalid_configuration<T>(reason: &str) -> Result<T, SpecialEntryBuildError> {
    Err(SpecialEntryBuildError::InvalidConfigurationModel {
        reason: reason.to_owned(),
    })
}

fn push_configuration_section(
    output: &mut impl TextSink,
    section: &ConfigurationSectionLayout,
    object_id: &str,
    families: &[Vec<ObjectUuid>],
    properties: &ConfigurationBodyProperties,
) {
    match section.wrapper {
        ConfigurationSectionWrapper::RootProperties => {
            output.push_str("{1,\r\n");
            push_configuration_properties(output, object_id, properties);
            push_configuration_family_tail(output, section, families);
            output.push('}');
        }
        ConfigurationSectionWrapper::Directory => {
            output.push_str("{6,\r\n{1,{{1,0,");
            output.push_str(object_id);
            output.push_str("},");
            output.push_str(NIL_UUID);
            output.push('}');
            push_configuration_family_tail(output, section, families);
            output.push_str("\r\n}}");
        }
        ConfigurationSectionWrapper::ZeroIdentity => {
            output.push_str("{1,{0,{1,0,");
            output.push_str(object_id);
            output.push_str("}}");
            push_configuration_family_tail(output, section, families);
            output.push('}');
        }
        ConfigurationSectionWrapper::DirectIdentity => {
            output.push_str("{1,{{1,0,");
            output.push_str(object_id);
            output.push_str("}}");
            push_configuration_family_tail(output, section, families);
            output.push('}');
        }
    }
}

fn push_configuration_family_tail(
    output: &mut impl TextSink,
    section: &ConfigurationSectionLayout,
    families: &[Vec<ObjectUuid>],
) {
    debug_assert_eq!(section.slots.len(), families.len());
    write!(output, ",{}", section.slots.len()).expect("writing to String cannot fail");
    for (slot, objects) in section.slots.iter().zip(families) {
        output.push_str(",\r\n{");
        output.push_str(slot.class_id);
        write!(output, ",{}", objects.len()).expect("writing to String cannot fail");
        for object in objects {
            output.push(',');
            output.push_str(&object.to_string());
        }
        output.push('}');
    }
}

fn push_configuration_properties(
    output: &mut impl TextSink,
    object_id: &str,
    properties: &ConfigurationBodyProperties,
) {
    let mut fields = ConfigurationTuple::new(output);
    fields.raw("68");
    push_configuration_header(fields.next_field(), object_id, properties);
    fields.quoted(&properties.name_prefix);
    fields.raw(properties.default_run_mode.native_code());
    fields.localized(&properties.detailed_information);
    fields.localized(&properties.brief_information);
    fields.localized(&properties.copyright);
    fields.localized(&properties.vendor_information_address);
    fields.localized(&properties.configuration_information_address);
    fields.raw(&uuid_or_nil(properties.default_style));
    fields.raw(&uuid_or_nil(properties.default_language));
    fields.raw(NIL_UUID);
    fields.raw(&uuid_or_nil(properties.default_roles.first().copied()));
    // Tuple field 13. Corpus-proven to carry `IncludeHelpInContents`; this
    // compiler has always written `ScriptVariant`'s legacy code here, so the
    // legacy byte only survives when no evidenced value was supplied (and
    // `validate_configuration_properties` has already refused any input where
    // the two projections would disagree on this byte).
    fields.raw(&digit_or(
        properties
            .evidenced_property_digits
            .include_help_in_contents,
        properties.script_variant.native_code(),
    ));
    fields.quoted(&properties.vendor);
    fields.quoted(&properties.version);
    fields.quoted(&properties.update_catalog_address);
    fields.raw("1");
    fields.raw("{0,0}");
    fields.raw("1");
    fields.raw("{0,0}");
    fields.raw("1");
    for value in &properties.settings_storages {
        fields.raw(&uuid_or_nil(*value));
    }
    // Genuine {68,...} config_compat tuples independently bind the own
    // compatibility to field 26 and the requested extension compatibility to
    // field 43 (21/24, 19/12, 10/27). A native export's extension property may
    // name its reading edition; it must never overwrite the own compatibility.
    fields.raw(&properties.compatibility_mode.to_string());
    fields.raw("{0,0}");
    // Tuple fields 28/29: `UseManagedFormInOrdinaryApplication` and
    // `UseOrdinaryFormInManagedApplication`. The legacy constant already
    // equals the proven platform default here.
    fields.raw(&digit_or(
        properties
            .evidenced_property_digits
            .use_managed_form_in_ordinary_application,
        "0",
    ));
    fields.raw(&digit_or(
        properties
            .evidenced_property_digits
            .use_ordinary_form_in_managed_application,
        "0",
    ));
    fields.raw(NIL_UUID);
    fields.raw(NIL_UUID);
    fields.raw(NIL_UUID);
    fields.raw(&configuration_use_purpose(
        properties.use_platform_application,
    ));
    fields.raw(NIL_UUID);
    fields.raw(NIL_UUID);
    // Tuple field 36: `ModalityUseMode`. The legacy constant `1` is NOT the
    // platform default (the evidenced all-default tuple carries `2`), so an
    // evidenced value materially corrects this byte.
    fields.raw(&digit_or(
        properties.evidenced_property_digits.modality_use_mode,
        "1",
    ));
    fields.raw(NIL_UUID);
    // Tuple field 38: `InterfaceCompatibilityMode`. The legacy constant
    // already equals the proven platform default.
    fields.raw(&digit_or(
        properties
            .evidenced_property_digits
            .interface_compatibility_mode,
        "2",
    ));
    push_configuration_default_roles(fields.next_field(), &properties.default_roles);
    fields.raw(&configuration_compatibility_options());
    // Tuple field 41: `SynchronousPlatformExtensionAndAddInCallUseMode`. The
    // legacy constant `0` is NOT the platform default (`2`).
    fields.raw(&digit_or(
        properties
            .evidenced_property_digits
            .synchronous_platform_extension_and_add_in_call_use_mode,
        "0",
    ));
    fields.quoted("");
    fields.raw(&properties.extension_compatibility_mode.to_string());
    fields.raw("1");
    fields.raw("0");
    fields.raw(NIL_UUID);
    fields.raw(NIL_UUID);
    fields.raw(NIL_UUID);
    fields.raw("1");
    fields.raw(NIL_UUID);
    push_configuration_client_capabilities(
        fields.next_field(),
        &properties.mobile_permission_messages,
    );
    fields.raw("{0,0}");
    push_configuration_mobile_capabilities(
        fields.next_field(),
        &properties.enabled_mobile_functionalities,
        &properties.mobile_permission_messages,
    );
    fields.raw("{0}");
    fields.raw(NIL_UUID);
    fields.quoted("");
    fields.raw("0");
    fields.raw("1");
    fields.raw("{0}");
    fields.raw("1");
    fields.finish();
}

/// Emit the fixed native tuple in place. The Source sink owns the only
/// growing text buffer; bounded compatibility uses exactly the same writer.
struct ConfigurationTuple<'a, T> {
    output: &'a mut T,
    count: usize,
}

impl<'a, T: TextSink> ConfigurationTuple<'a, T> {
    fn new(output: &'a mut T) -> Self {
        output.push('{');
        Self { output, count: 0 }
    }

    fn next_field(&mut self) -> &mut T {
        if self.count != 0 {
            self.output.push_str(",\r\n");
        }
        self.count += 1;
        self.output
    }

    fn raw(&mut self, value: &str) {
        self.next_field().push_str(value);
    }

    fn quoted(&mut self, value: &str) {
        push_quoted_1c(self.next_field(), value);
    }

    fn localized(&mut self, values: &[ConfigurationLocalizedString]) {
        push_localized_1c(
            self.next_field(),
            values
                .iter()
                .map(|value| (value.language.as_str(), value.content.as_str())),
        );
    }

    fn finish(self) {
        debug_assert_eq!(self.count, 61);
        self.output.push('}');
    }
}

fn push_configuration_header(
    output: &mut impl TextSink,
    object_id: &str,
    properties: &ConfigurationBodyProperties,
) {
    write!(output, "{{0,{{3,{{1,0,{object_id}}},").expect("text sink retains its first failure");
    push_quoted_1c(output, &properties.name);
    output.push(',');
    push_localized_1c(
        output,
        properties
            .synonyms
            .iter()
            .map(|value| (value.language.as_str(), value.content.as_str())),
    );
    output.push(',');
    push_quoted_1c(output, &properties.comment);
    write!(output, ",0,0,{NIL_UUID},0}}}}").expect("text sink retains its first failure");
}

/// Emits an evidenced single-byte tuple field, or the pre-evidence constant
/// this compiler has always written there.
fn digit_or(digit: Option<u8>, legacy: &str) -> String {
    match digit {
        Some(digit) => (digit as char).to_string(),
        None => legacy.to_owned(),
    }
}

fn configuration_use_purpose(enabled: bool) -> String {
    if enabled {
        format!("{{1,{{\"#\",{USE_PURPOSE_CLASS_UUID},1}}}}")
    } else {
        "{0}".to_owned()
    }
}

fn push_configuration_default_roles(output: &mut impl TextSink, roles: &[ObjectUuid]) {
    write!(output, "{{0,{}", roles.len()).expect("text sink retains its first failure");
    for role in roles {
        write!(
            output,
            ",{{\"#\",{DESIGN_TIME_REFERENCE_CLASS_UUID},{{1,{role}}}}}"
        )
        .expect("writing to String cannot fail");
    }
    output.push('}');
}

fn configuration_compatibility_options() -> String {
    const VALUES: [Option<u32>; 29] = [
        Some(28),
        None,
        Some(25),
        Some(30),
        Some(24),
        Some(22),
        Some(21),
        Some(19),
        Some(18),
        Some(17),
        Some(13),
        Some(12),
        Some(27),
        Some(10),
        Some(31),
        Some(26),
        Some(9),
        Some(8),
        Some(20),
        Some(7),
        Some(29),
        Some(16),
        Some(6),
        Some(5),
        Some(3),
        Some(2),
        Some(11),
        Some(23),
        Some(1),
    ];
    let mut output = format!("{{{}", VALUES.len());
    for value in VALUES {
        match value {
            Some(value) => write!(
                &mut output,
                ",{{{{\"#\",{COMPATIBILITY_OPTION_CLASS_UUID},{value}}},{{\"#\",0}}}}"
            )
            .expect("writing to String cannot fail"),
            None => output.push_str(",{{\"#\"},{\"#\",0}}"),
        }
    }
    output.push('}');
    output
}

fn push_configuration_client_capabilities(
    output: &mut impl TextSink,
    messages: &[ibcmd_xml::metadata::ConfigurationMobilePermissionMessage],
) {
    const IDS: [u32; 35] = [
        1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
        29, 30, 31, 32, 33, 34, 35, 36, 37, 38,
    ];
    write!(output, "{{2,{}", IDS.len()).expect("text sink retains its first failure");
    for id in IDS {
        if let Some(message) = messages.iter().find(|message| {
            ibcmd_schema::configuration_mobile::legacy_permission_id(message.permission) == Some(id)
        }) {
            write!(output, ",{{{id},0,1,").expect("text sink retains its first failure");
            push_permission_description_1c(output, &message.description);
            output.push('}');
        } else {
            write!(output, ",{{{id},0,0}}").expect("text sink retains its first failure");
        }
    }
    output.push('}');
}

fn push_configuration_mobile_capabilities(
    output: &mut impl TextSink,
    enabled: &[u32],
    messages: &[ibcmd_xml::metadata::ConfigurationMobilePermissionMessage],
) {
    write!(
        output,
        "{{2,{}",
        ibcmd_schema::configuration_mobile::FUNCTIONALITIES.len()
    )
    .expect("text sink retains its first failure");
    for id in mobile_functionality_ids() {
        write!(
            output,
            ",{{{id},{}}}",
            if enabled.contains(&id) { 1 } else { 0 }
        )
        .expect("text sink retains its first failure");
    }
    write!(output, ",{}", messages.len()).expect("text sink retains its first failure");
    for message in messages {
        write!(output, ",{{{},", message.permission).expect("text sink retains its first failure");
        push_permission_description_1c(output, &message.description);
        output.push('}');
    }
    output.push('}');
}

fn push_permission_description_1c(output: &mut impl TextSink, values: &[(String, String)]) {
    push_localized_1c(
        output,
        values
            .iter()
            .map(|(language, content)| (language.as_str(), content.as_str())),
    )
}

fn mobile_functionality_ids() -> impl Iterator<Item = u32> {
    ibcmd_schema::configuration_mobile::FUNCTIONALITIES
        .iter()
        .map(|(id, _)| *id)
}

fn push_localized_1c<'a>(
    output: &mut impl TextSink,
    values: impl ExactSizeIterator<Item = (&'a str, &'a str)>,
) {
    write!(output, "{{{}", values.len()).expect("text sink retains its first failure");
    for (language, content) in values {
        output.push(',');
        push_quoted_1c(output, language);
        output.push(',');
        push_quoted_1c(output, content);
    }
    output.push('}');
}

fn push_quoted_1c(output: &mut impl TextSink, value: &str) {
    output.push('"');
    let mut start = 0;
    for (index, _) in value.match_indices('"') {
        // Copy complete UTF-8 spans, including each original quote, then
        // double just that quote. No extra escaped String is constructed.
        output.push_str(&value[start..=index]);
        output.push('"');
        start = index + 1;
    }
    output.push_str(&value[start..]);
    output.push('"');
}

fn uuid_or_nil(value: Option<ObjectUuid>) -> String {
    value
        .map(|value| value.to_string())
        .unwrap_or_else(|| NIL_UUID.to_owned())
}

pub(crate) fn ensure_graph_profile(
    graph: &BootstrapGraph,
    profile: &SpecialEntryProfile,
) -> Result<(), SpecialEntryBuildError> {
    graph.require_configuration_scope()?;
    if graph.profile_id() == profile.profile_id() {
        Ok(())
    } else {
        Err(SpecialEntryBuildError::ProfileMismatch {
            graph: graph.profile_id().clone(),
            special: profile.profile_id().clone(),
        })
    }
}

pub(crate) fn compiled_special_entry(
    kind: SpecialEntryKind,
    plaintext: &[u8],
    profile: &SpecialEntryProfile,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    compiled_special_entry_with_policy(
        kind,
        plaintext,
        profile,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

pub(crate) fn compiled_special_entry_with_policy(
    kind: SpecialEntryKind,
    plaintext: &[u8],
    profile: &SpecialEntryProfile,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<StoragePatchEntry, SpecialEntryBuildError> {
    check()?;
    let bytes = raw_deflate_with_policy(plaintext, policy, check)?;
    Ok(StoragePatchEntry::new(
        StoragePatchTarget::new(
            StorageKey::new(kind.key())?,
            MultipartIdentity::single(),
            special_provenance(profile, kind.key())?,
        ),
        StoragePatchOutcome::compiled_with_source_policy(bytes, policy, check)?,
    ))
}

pub(crate) fn special_provenance(
    profile: &SpecialEntryProfile,
    role: &str,
) -> Result<StorageProvenance, StorageBuildError> {
    StorageProvenance::new(&format!(
        "bootstrap:{}:{role}",
        profile.profile_id().as_str()
    ))
}

fn raw_deflate_with_policy(
    plaintext: &[u8],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, SpecialEntryBuildError> {
    if policy == SourceOperationPolicy::Bounded {
        return raw_deflate(plaintext);
    }
    ibcmd_module_blob::deflate_raw_with_compression_checked(
        plaintext,
        Compression::best(),
        &mut || check().map_err(Into::into),
    )
    .map_err(checked_deflate_error)
}

fn checked_deflate_error(error: anyhow::Error) -> SpecialEntryBuildError {
    match error.downcast::<StorageBuildError>() {
        Ok(error) => SpecialEntryBuildError::Storage(error),
        Err(error) => match error.downcast::<io::Error>() {
            Ok(error) if error.kind() == io::ErrorKind::OutOfMemory => {
                SpecialEntryBuildError::Storage(StorageBuildError::AllocationFailed {
                    resource: "bootstrap raw deflate output",
                    reason: error.to_string(),
                })
            }
            Ok(error) => SpecialEntryBuildError::Deflate(error),
            Err(error) => SpecialEntryBuildError::Deflate(io::Error::other(error.to_string())),
        },
    }
}

pub(crate) fn allocation(
    resource: &'static str,
    error: std::collections::TryReserveError,
) -> StorageBuildError {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
}

trait TextSink: fmt::Write {
    fn push_str(&mut self, value: &str) {
        self.write_str(value)
            .expect("text sink retains its first failure");
    }
    fn push(&mut self, value: char) {
        self.write_char(value)
            .expect("text sink retains its first failure");
    }
}
impl TextSink for String {}

/// The formatter remains infallible to its existing callers; publication must
/// consume `finish`, which returns the first resource or cancellation failure.
pub(crate) struct CheckedText<'a> {
    text: String,
    error: Option<StorageBuildError>,
    check: &'a mut dyn FnMut() -> Result<(), StorageBuildError>,
}
impl<'a> CheckedText<'a> {
    pub(crate) fn new(check: &'a mut dyn FnMut() -> Result<(), StorageBuildError>) -> Self {
        Self {
            text: String::new(),
            error: None,
            check,
        }
    }
    pub(crate) fn finish(self) -> Result<String, StorageBuildError> {
        match self.error {
            Some(error) => Err(error),
            None => Ok(self.text),
        }
    }
    fn reserve(&mut self, additional: usize) -> Result<(), StorageBuildError> {
        self.text
            .try_reserve(additional)
            .map_err(|error| allocation("Configuration service plaintext", error))
    }
    fn append(&mut self, value: &str) -> Result<(), StorageBuildError> {
        (self.check)()?;
        self.reserve(value.len())?;
        // Input is valid UTF-8; chunk only the byte copy, not the string boundary.
        self.text.push_str(value);
        Ok(())
    }
}
impl fmt::Write for CheckedText<'_> {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        if self.error.is_none() {
            self.error = self.append(value).err();
        }
        Ok(())
    }
}
impl TextSink for CheckedText<'_> {}

fn raw_deflate(plaintext: &[u8]) -> Result<Vec<u8>, SpecialEntryBuildError> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(plaintext)
        .map_err(SpecialEntryBuildError::Deflate)?;
    encoder.finish().map_err(SpecialEntryBuildError::Deflate)
}

#[cfg(test)]
pub(crate) fn inflate_for_test(bytes: &[u8]) -> Vec<u8> {
    use std::io::Read;

    let mut decoder = flate2::read::DeflateDecoder::new(bytes);
    let mut plaintext = Vec::new();
    decoder.read_to_end(&mut plaintext).unwrap();
    plaintext
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ibcmd_core::artifact::ProfileId;

    use ibcmd_core::diagnostic::{ObjectPath, PathSegment, PropertyPath};
    use ibcmd_core::identity::{LogicalIdentity, ObjectUuid};
    use ibcmd_core::model::{
        CanonicalConfiguration, CanonicalObject, CanonicalObjectParts, MetadataKind,
    };
    use ibcmd_core::provenance::{CanonicalAnchor, SourceProvenance};
    use ibcmd_core::validate::validate_configuration;

    use crate::compiler::graph::{ObjectStorageRoute, build_bootstrap_graph};
    use crate::compiler::identity::{BootstrapIdentities, collect_bootstrap_identities};

    use super::*;

    #[test]
    fn checked_text_never_publishes_partial_cancellation_or_capacity_failure() {
        let mut calls = 0;
        let mut callback = || {
            calls += 1;
            if calls == 2 {
                Err(StorageBuildError::Interrupted("controlled".into()))
            } else {
                Ok(())
            }
        };
        let mut text = CheckedText::new(&mut callback);
        write!(&mut text, "first").unwrap();
        write!(&mut text, "second").unwrap();
        write!(&mut text, "third").unwrap();
        assert!(matches!(
            text.finish(),
            Err(StorageBuildError::Interrupted(_))
        ));
        assert_eq!(calls, 2, "the first failure is sticky");
        let mut check = || Ok(());
        let mut text = CheckedText::new(&mut check);
        assert!(matches!(
            text.reserve(usize::MAX),
            Err(StorageBuildError::AllocationFailed { .. })
        ));
    }

    const CONFIGURATION_UUID: &str = "10000000-0000-4000-8000-000000000001";
    const ALL_ROOT_FAMILIES: [&str; 48] = [
        "Role",
        "CommonTemplate",
        "CommonModule",
        "HTTPService",
        "ScheduledJob",
        "CommonAttribute",
        "SessionParameter",
        "FunctionalOptionsParameter",
        "Subsystem",
        "Interface",
        "Style",
        "FilterCriterion",
        "SettingsStorage",
        "EventSubscription",
        "StyleItem",
        "Bot",
        "CommonPicture",
        "ExchangePlan",
        "WebService",
        "Language",
        "FunctionalOption",
        "DefinedType",
        "XDTOPackage",
        "WSReference",
        "WebSocketClient",
        "Constant",
        "Document",
        "CommonForm",
        "InformationRegister",
        "CommandGroup",
        "CommonCommand",
        "DocumentNumerator",
        "DocumentJournal",
        "Report",
        "ChartOfCharacteristicTypes",
        "AccumulationRegister",
        "Sequence",
        "DataProcessor",
        "Catalog",
        "Enum",
        "ChartOfAccounts",
        "AccountingRegister",
        "ChartOfCalculationTypes",
        "CalculationRegister",
        "Task",
        "BusinessProcess",
        "ExternalDataSource",
        "IntegrationService",
    ];

    fn uuid(index: usize) -> ObjectUuid {
        ObjectUuid::parse(&format!("10000000-0000-4000-8000-{index:012x}")).unwrap()
    }

    fn object(index: usize, kind: &str) -> CanonicalObject {
        let path = ObjectPath::new(vec![
            PathSegment::name(&format!("object-{index}"))
                .expect("clean-room object path must be valid"),
        ])
        .unwrap();
        let provenance = SourceProvenance::new(
            ProfileId::parse("profile:test").unwrap(),
            CanonicalAnchor::new(path.clone(), PropertyPath::root()),
        );
        CanonicalObject::new(CanonicalObjectParts::new(
            LogicalIdentity::new(uuid(index), path),
            MetadataKind::new(kind).unwrap(),
            provenance,
        ))
        .unwrap()
    }

    fn fixture(kinds: &[&str]) -> (BootstrapIdentities, BootstrapGraph) {
        let mut objects = vec![object(1, "Configuration")];
        objects.extend(
            kinds
                .iter()
                .enumerate()
                .map(|(index, kind)| object(index + 2, kind)),
        );
        let configuration = CanonicalConfiguration::new(objects).unwrap();
        let validated = validate_configuration(&configuration).unwrap();
        let identities = collect_bootstrap_identities(&validated).unwrap();
        let routes = identities
            .objects()
            .iter()
            .filter(|object| object.owner().is_none())
            .map(|object| ObjectStorageRoute::new(object.uuid(), Vec::new()).unwrap())
            .collect();
        let graph = build_bootstrap_graph(
            &identities,
            ProfileId::parse("platform-8.3.27.1989").unwrap(),
            routes,
        )
        .unwrap();
        (identities, graph)
    }

    fn graph() -> BootstrapGraph {
        fixture(&[]).1
    }

    fn profile() -> SpecialEntryProfile {
        SpecialEntryProfile::fixture("platform-8.3.27.1989", 80_327)
    }

    #[test]
    fn checked_deflate_error_preserves_other_io_and_original_cancellation() {
        for kind in [
            io::ErrorKind::WriteZero,
            io::ErrorKind::InvalidData,
            io::ErrorKind::Other,
        ] {
            let mapped = checked_deflate_error(io::Error::new(kind, "original IO cause").into());
            let SpecialEntryBuildError::Deflate(error) = mapped else {
                panic!("non-resource IO became a resource error: {mapped}");
            };
            assert_eq!(error.kind(), kind);
            assert_eq!(error.to_string(), "original IO cause");
        }
        let original = StorageBuildError::Interrupted("original cancellation".into());
        let mapped = checked_deflate_error(original.clone().into());
        assert!(matches!(mapped, SpecialEntryBuildError::Storage(error) if error == original));
    }

    #[test]
    fn root_plaintext_matches_exact_native_golden_and_is_deterministic() {
        let graph = graph();
        let first = compile_root(&graph, &profile()).unwrap();
        let second = compile_root(&graph, &profile()).unwrap();
        assert_eq!(first, second);
        let payload = first.outcome().compiled_payload().unwrap();
        assert_eq!(
            inflate_for_test(payload.bytes()),
            format!("\u{feff}{{2,{CONFIGURATION_UUID},}}").as_bytes()
        );
    }

    #[test]
    fn independent_configuration_compatibility_coordinates_are_not_swapped() {
        let (identities, graph) = fixture(&[]);
        // Independent stored coordinates measured in genuine native tuples,
        // plus the current 8.5 reading edition of an older ordinary root.
        for (own, extension) in [
            (80_321, 80_324),
            (80_319, 80_312),
            (80_310, 80_327),
            (80_324, 80_501),
        ] {
            let mut properties = ConfigurationBodyProperties::minimal("Own", own);
            properties.extension_compatibility_mode = extension;
            let entry =
                compile_configuration_body(&identities, &graph, &profile(), &properties).unwrap();
            let bytes = inflate_for_test(entry.outcome().compiled_payload().unwrap().bytes());
            let row = ibcmd_restructure::brace::parse_row(&bytes).unwrap();
            let tuple = row.at(&[3, 1, 1]).unwrap().as_list().unwrap();
            assert_eq!(tuple.len(), 61);
            assert_eq!(tuple[0].as_atom(), Some("68"));
            assert_eq!(tuple[26].as_atom(), Some(own.to_string().as_str()));
            assert_eq!(tuple[43].as_atom(), Some(extension.to_string().as_str()));
        }
    }

    #[test]
    fn configuration_scalar_information_patch_preserves_the_rest_of_the_tuple() {
        use ibcmd_restructure::brace::{self, Brace};
        let (identities, graph) = fixture(&[]);
        let mut properties = ConfigurationBodyProperties::minimal("Demo", 80_327);
        properties.vendor = "prior vendor".into();
        properties.version = "1.0".into();
        properties.update_catalog_address = "https://old.example.invalid".into();
        let entry =
            compile_configuration_body(&identities, &graph, &profile(), &properties).unwrap();
        let base = entry.outcome().compiled_payload().unwrap().bytes();
        let source = |properties: &str| {
            format!(
                r#"<MetaDataObject><Configuration uuid="{CONFIGURATION_UUID}"><Properties><Name>Demo</Name><Comment/><Synonym/>{properties}</Properties></Configuration></MetaDataObject>"#
            )
        };
        let edited = source(
            "<Vendor>Новый &amp; &quot;vendor&quot;</Vendor><Version>2.0.1</Version><UpdateCatalogAddress>https://example.invalid/catalog?a=1&amp;b=2</UpdateCatalogAddress>",
        );
        let packed =
            ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml(base, edited.as_bytes())
                .unwrap();
        let before = brace::parse_row(&inflate_for_test(base)).unwrap();
        let after = brace::parse_row(&inflate_for_test(&packed.blob)).unwrap();
        let original = before.at(&[3, 1, 1]).unwrap().as_list().unwrap();
        let actual = after.at(&[3, 1, 1]).unwrap().as_list().unwrap();
        assert_eq!(actual[14].as_str(), Some("Новый & \"vendor\""));
        assert_eq!(actual[15].as_str(), Some("2.0.1"));
        assert_eq!(
            actual[16].as_str(),
            Some("https://example.invalid/catalog?a=1&b=2")
        );
        for (i, (old, new)) in original.iter().zip(actual).enumerate() {
            if ![14, 15, 16].contains(&i) {
                assert_eq!(old, new, "unrelated property {i}");
            }
        }
        let only_vendor = ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml(
            &packed.blob,
            source("<Vendor/>").as_bytes(),
        )
        .unwrap();
        let cleared = brace::parse_row(&inflate_for_test(&only_vendor.blob)).unwrap();
        let values = cleared.at(&[3, 1, 1]).unwrap().as_list().unwrap();
        assert_eq!(values[14].as_str(), Some(""));
        assert_eq!(values[15], actual[15]);
        assert_eq!(values[16], actual[16]);
        assert!(
            ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml(
                base,
                source("<Vendor><Unexpected/></Vendor>").as_bytes()
            )
            .is_err()
        );
        assert!(
            ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml(
                base,
                source("<Version>one</Version><Version>two</Version>").as_bytes()
            )
            .is_err()
        );
        let mut malformed = before.clone();
        let mut tuple = &mut malformed;
        for index in [3, 1, 1] {
            tuple = &mut tuple.as_list_mut().unwrap()[index];
        }
        tuple.as_list_mut().unwrap()[14] = Brace::num(7);
        let malformed = ibcmd_module_blob::deflate_raw(&brace::serialize_row(&malformed)).unwrap();
        assert!(
            ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml(&malformed, edited.as_bytes())
                .is_err()
        );
    }

    #[test]
    fn configuration_default_roles_emit_the_ordered_pair_in_both_policies() {
        let (identities, graph) = fixture(&["Role", "Role"]);
        let first = uuid(2);
        let second = uuid(3);
        for roles in [vec![], vec![first], vec![second, first]] {
            let mut properties = ConfigurationBodyProperties::minimal("Demo", 80_327);
            properties.default_roles = roles.clone();
            for policy in [
                SourceOperationPolicy::Bounded,
                SourceOperationPolicy::Source,
            ] {
                let entry = compile_configuration_body_with_policy(
                    &identities,
                    &graph,
                    &profile(),
                    &properties,
                    policy,
                    &mut || Ok(()),
                )
                .unwrap();
                let plain = inflate_for_test(entry.outcome().compiled_payload().unwrap().bytes());
                let row = ibcmd_restructure::brace::parse_row(&plain).unwrap();
                let tuple = row.at(&[3, 1, 1]).unwrap().as_list().unwrap();
                let expected_first = roles
                    .first()
                    .map_or_else(|| NIL_UUID.to_owned(), |id| id.to_string());
                assert_eq!(
                    tuple[12].as_atom(),
                    Some(expected_first.as_str()),
                    "redundant native default Role identity"
                );
                let list = tuple[39].as_list().unwrap();
                assert_eq!(list.len(), roles.len() + 2);
                assert_eq!(list[0].as_atom(), Some("0"));
                assert_eq!(list[1].as_atom(), Some(roles.len().to_string().as_str()));
                for (item, expected) in list[2..].iter().zip(&roles) {
                    assert_eq!(
                        item.at(&[2, 1]).unwrap().as_atom(),
                        Some(expected.to_string().as_str())
                    );
                }
            }
        }
    }

    #[test]
    fn existing_configuration_source_default_role_list_replaces_only_the_pair() {
        use ibcmd_metadata_blob::{
            MetadataSourceContext, pack_simple_metadata_blob_from_xml_with_source,
        };
        use std::{collections::HashMap, path::PathBuf, sync::Arc};
        let (identities, graph) = fixture(&["Role", "Role"]);
        let root = PathBuf::from("in-memory-role-source");
        let first = uuid(2);
        let second = uuid(3);
        let descriptor = |name: &str, id: ObjectUuid| {
            Arc::new(format!(r#"<MetaDataObject><Role uuid="{id}"><Properties><Name>{name}</Name><Comment/><Synonym/></Properties></Role></MetaDataObject>"#).into_bytes())
        };
        let context = MetadataSourceContext::with_preloaded(
            root.clone(),
            Arc::new(HashMap::from([
                (root.join("Roles/First.xml"), descriptor("First", first)),
                (root.join("Roles/Second.xml"), descriptor("Second", second)),
                (root.join("Roles/Alias.xml"), descriptor("Alias", second)),
                (
                    root.join("Roles/Wrong.xml"),
                    descriptor("DifferentName", second),
                ),
            ])),
        );
        let props = ConfigurationBodyProperties::minimal("Demo", 80_327);
        let entry = compile_configuration_body(&identities, &graph, &profile(), &props).unwrap();
        let base = entry.outcome().compiled_payload().unwrap().bytes();
        let root_xml = |members: &str, roles: &str| {
            format!(
                r#"<MetaDataObject xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Configuration uuid="{CONFIGURATION_UUID}"><Properties><Name>Demo</Name><Synonym/><Comment/><DefaultRoles>{roles}</DefaultRoles></Properties><ChildObjects>{members}</ChildObjects></Configuration></MetaDataObject>"#
            )
        };
        let item = |name: &str| format!(r#"<xr:Item xsi:type="xr:MDObjectRef">{name}</xr:Item>"#);
        let members = "<Role>First</Role><Role>Second</Role>";
        let ordered = item("Role.Second") + &item("Role.First");
        let changed = pack_simple_metadata_blob_from_xml_with_source(
            base,
            root_xml(members, &ordered).as_bytes(),
            Some(&context),
        )
        .unwrap();
        let before = ibcmd_restructure::brace::parse_row(&inflate_for_test(base)).unwrap();
        let after = ibcmd_restructure::brace::parse_row(&inflate_for_test(&changed.blob)).unwrap();
        let original = before.at(&[3, 1, 1]).unwrap().as_list().unwrap();
        let actual = after.at(&[3, 1, 1]).unwrap().as_list().unwrap();
        assert_eq!(actual[12].as_atom(), Some(second.to_string().as_str()));
        assert_eq!(
            actual[39].at(&[2, 2, 1]).unwrap().as_atom(),
            Some(second.to_string().as_str())
        );
        assert_eq!(
            actual[39].at(&[3, 2, 1]).unwrap().as_atom(),
            Some(first.to_string().as_str())
        );
        assert_eq!(actual[39].as_list().unwrap().len(), 4);
        for (i, (old, new)) in original.iter().zip(actual).enumerate() {
            if i != 12 && i != 39 {
                assert_eq!(old, new, "unrelated property {i}");
            }
        }
        let cleared = pack_simple_metadata_blob_from_xml_with_source(
            &changed.blob,
            root_xml(members, "").as_bytes(),
            Some(&context),
        )
        .unwrap();
        assert_eq!(
            ibcmd_restructure::brace::parse_row(&inflate_for_test(&cleared.blob)).unwrap(),
            before
        );
        for (members, roles) in [
            (members, item("Role.First") + &item("Role.First")),
            (members, item("Role.Unknown")),
            (members, item("Catalog.First")),
            ("<Role>First</Role><Role>First</Role>", item("Role.First")),
            ("<Role>Wrong</Role>", item("Role.Wrong")),
            (
                "<Role>Second</Role><Role>Alias</Role>",
                item("Role.Second") + &item("Role.Alias"),
            ),
            (members, "<Unexpected>Role.First</Unexpected>".into()),
        ] {
            assert!(
                pack_simple_metadata_blob_from_xml_with_source(
                    base,
                    root_xml(members, &roles).as_bytes(),
                    Some(&context)
                )
                .is_err(),
                "invalid default roles: {members} / {roles}"
            );
        }

        // Invalid redundant UUID or counted preimage cannot be silently fixed
        // by accepting an otherwise valid edited source.
        use ibcmd_restructure::brace::{self, Brace};
        for (slot, invalid) in [
            (12, Brace::atom(first.to_string())),
            (39, Brace::list(vec![Brace::num(0), Brace::num(1)])),
        ] {
            let mut malformed = before.clone();
            let mut tuple = &mut malformed;
            for index in [3, 1, 1] {
                tuple = &mut tuple.as_list_mut().unwrap()[index];
            }
            tuple.as_list_mut().unwrap()[slot] = invalid;
            let packed = ibcmd_module_blob::deflate_raw(&brace::serialize_row(&malformed)).unwrap();
            assert!(
                pack_simple_metadata_blob_from_xml_with_source(
                    &packed,
                    root_xml(members, &ordered).as_bytes(),
                    Some(&context)
                )
                .is_err()
            );
        }
    }

    #[test]
    fn configuration_body_is_complete_deterministic_and_inventory_exact() {
        let (identities, graph) = fixture(&ALL_ROOT_FAMILIES);
        let by_kind = |kind: &str| {
            identities
                .objects()
                .iter()
                .find(|object| object.kind().as_str() == kind)
                .unwrap()
                .uuid()
        };
        let mut properties = ConfigurationBodyProperties::minimal("Demo \"Configuration\"", 80_327);
        properties.synonyms = vec![ConfigurationLocalizedString::new("en", "Demo")];
        properties.comment = "offline fixture".to_owned();
        properties.default_style = Some(by_kind("Style"));
        properties.default_language = Some(by_kind("Language"));
        properties.settings_storages[0] = Some(by_kind("SettingsStorage"));
        properties.default_roles = vec![by_kind("Role")];
        properties.enabled_mobile_functionalities = vec![0, 18, 41];
        properties.mobile_permission_messages =
            vec![ibcmd_xml::metadata::ConfigurationMobilePermissionMessage {
                permission: 12,
                description: vec![
                    ("en".into(), "Camera \"permission\"".into()),
                    ("ru".into(), "Камера".into()),
                ],
            }];

        let first =
            compile_configuration_body(&identities, &graph, &profile(), &properties).unwrap();
        let second =
            compile_configuration_body(&identities, &graph, &profile(), &properties).unwrap();
        assert_eq!(first, second);
        let source = compile_configuration_body_with_policy(
            &identities,
            &graph,
            &profile(),
            &properties,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            first, source,
            "small bounded and Source outputs must agree exactly"
        );
        assert_eq!(first.target().key().as_str(), CONFIGURATION_UUID);
        let plain = inflate_for_test(first.outcome().compiled_payload().unwrap().bytes());
        let text = std::str::from_utf8(&plain).unwrap();
        let root = braced_fields(text.trim_start_matches('\u{feff}'));
        assert_eq!(root.len(), 11);
        assert_eq!(root[0], "2");
        assert_eq!(braced_fields(root[1]), [CONFIGURATION_UUID]);
        assert_eq!(root[2], "7");
        assert_eq!(root[10], "{{0,\"\",\"\"}}");
        assert!(text.contains("\"Demo \"\"Configuration\"\"\""));

        let expected_objects = identities
            .objects()
            .iter()
            .filter(|object| object.uuid() != identities.configuration_uuid())
            .map(|object| object.uuid().to_string())
            .collect::<BTreeSet<_>>();
        let mut actual_objects = BTreeSet::new();
        let mut contained_ids = BTreeSet::new();
        let mut slot_count = 0;
        for (index, section) in CONFIGURATION_SECTIONS.iter().enumerate() {
            let contained = braced_fields(root[index + 3]);
            assert_eq!(contained.len(), 2);
            assert_eq!(contained[0], section.class_id);
            let payload = braced_fields(contained[1]);
            let directory = matches!(section.wrapper, ConfigurationSectionWrapper::Directory)
                .then(|| braced_fields(payload[1]));
            let (prefix, family_fields) = match section.wrapper {
                ConfigurationSectionWrapper::RootProperties => {
                    let properties = braced_fields(payload[1]);
                    assert_eq!(properties.len(), 61);
                    assert_eq!(properties[0], "68");
                    assert_eq!(properties[60], "1");
                    (&payload[..2], &payload[3..])
                }
                ConfigurationSectionWrapper::Directory => {
                    assert_eq!(payload[0], "6");
                    let nested = directory.as_ref().unwrap();
                    (&nested[..2], &nested[3..])
                }
                ConfigurationSectionWrapper::ZeroIdentity
                | ConfigurationSectionWrapper::DirectIdentity => (&payload[..2], &payload[3..]),
            };
            let prefix_text = prefix.join(",");
            let marker = "{1,0,";
            let marker_start = prefix_text.find(marker).unwrap() + marker.len();
            let object_id = &prefix_text[marker_start..marker_start + 36];
            let object_id = ObjectUuid::parse(object_id).unwrap();
            assert_eq!(object_id.as_bytes()[6] >> 4, 8);
            assert!(contained_ids.insert(object_id));
            assert_eq!(family_fields.len(), section.slots.len());
            slot_count += family_fields.len();
            for (slot, family) in section.slots.iter().zip(family_fields) {
                let fields = braced_fields(family);
                assert_eq!(fields[0], slot.class_id);
                let count = fields[1].parse::<usize>().unwrap();
                assert_eq!(fields.len(), count + 2);
                for object in &fields[2..] {
                    assert!(actual_objects.insert((*object).to_owned()));
                }
            }
        }
        assert_eq!(contained_ids.len(), 7);
        assert_eq!(slot_count, 48);
        assert_eq!(actual_objects, expected_objects);
    }

    #[test]
    fn source_configuration_body_preserves_large_authored_text() {
        let (identities, graph) = fixture(&["Language"]);
        let mut properties = ConfigurationBodyProperties::minimal("SourcePropertyFixture", 80_327);
        let mut content = "x".repeat(MAX_CANONICAL_TEXT_BYTES);
        content.push_str("\"текст\"\r\n終");
        properties.detailed_information = vec![ConfigurationLocalizedString::new("en", &content)];
        properties.comment = content.clone();

        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("Properties/Comment") && reason.contains("exceeding")
        ));
        let entry = compile_configuration_body_with_policy(
            &identities,
            &graph,
            &profile(),
            &properties,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        let packed = entry.outcome().compiled_payload().unwrap();
        let plain = inflate_for_test(packed.bytes());
        let text = std::str::from_utf8(&plain).unwrap();
        let expected = format!("\"{}\"", content.replace('"', "\"\""));
        assert_eq!(text.matches(&expected).count(), 2);
        assert!(text.contains(&format!("{{1,\"en\",{expected}}}")));
        let root = braced_fields(text.trim_start_matches('\u{feff}'));
        assert_eq!(root.len(), 11);
        let fields = properties_tuple_fields(text);
        use ibcmd_schema::configuration_root::ConfigurationTextPropertiesLayout as Layout;
        assert_eq!(fields.len(), 61);
        assert_eq!(
            fields[Layout::DETAILED_INFORMATION],
            format!("{{1,\"en\",{expected}}}").replace("\r\n", "")
        );
        assert_eq!(fields[Layout::BRIEF_INFORMATION], "{0}");

        properties.comment.clear();
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("Properties/DetailedInformation[0]/content")
        ));
        properties.detailed_information.clear();
        properties.mobile_permission_messages =
            vec![ibcmd_xml::metadata::ConfigurationMobilePermissionMessage {
                permission: 12,
                description: vec![("ru".into(), content.clone())],
            }];
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("permissionMessage[0]/content")
        ));
        let entry = compile_configuration_body_with_policy(
            &identities,
            &graph,
            &profile(),
            &properties,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        let plain = inflate_for_test(entry.outcome().compiled_payload().unwrap().bytes());
        let text = std::str::from_utf8(&plain).unwrap();
        assert_eq!(text.matches(&format!("{{1,\"ru\",{expected}}}")).count(), 2);
        properties.mobile_permission_messages[0]
            .description
            .push(("ru".into(), "duplicate".into()));
        assert!(matches!(
            compile_configuration_body_with_policy(&identities, &graph, &profile(), &properties,
                SourceOperationPolicy::Source, &mut || Ok(())),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("duplicates language `ru`")
        ));
    }

    #[test]
    fn configuration_body_fails_closed_for_unknown_families_and_wrong_refs() {
        let (identities, graph) = fixture(&["FutureFamily"]);
        let properties = ConfigurationBodyProperties::minimal("Demo", 80_327);
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::UnsupportedConfigurationFamily { kind, .. })
                if kind == "FutureFamily"
        ));

        let (identities, graph) = fixture(&["Language", "Style"]);
        let language = identities
            .objects()
            .iter()
            .find(|object| object.kind().as_str() == "Language")
            .unwrap()
            .uuid();
        let mut properties = ConfigurationBodyProperties::minimal("Demo", 80_327);
        properties.default_style = Some(language);
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("DefaultStyle") && reason.contains("expected top-level Style")
        ));
    }

    /// REVERSE-GATE-R2-CONFIG-PROJECTION-01, emit half: driven with exactly
    /// the values the load direction projects out of the all-default
    /// `dcs-area-style-item-uuid` native `Configuration.xml`, this compiler
    /// must reproduce that corpus's own retained config-body Properties tuple
    /// field for field.
    ///
    /// Four fields are excluded, each for a stated reason -- and the test
    /// asserts they really are the only exclusions by checking every other
    /// index:
    ///
    /// * 1 -- the Configuration header carries this fixture's derived
    ///   contained-object UUID, not the corpus's;
    /// * 10 -- `DefaultLanguage` points at this fixture's Language object;
    /// * 40 -- `configuration_compatibility_options()` is a pre-existing
    ///   constant that differs from the platform's own shape
    ///   (`{29,...,{"#",0}}` versus `{28,...,{"B",n}}`);
    /// * 51 -- `configuration_client_capabilities()` likewise
    ///   (`{2,35,...}` versus `{2,34,...}`).
    ///
    /// Both 40 and 51 are outside the Configuration `<Properties>` element
    /// inventory this gate covers and remain unproven coordinates.
    #[test]
    fn evidenced_all_default_properties_compile_to_the_retained_native_tuple() {
        const REFERENCE_B64: &str = include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/config-body-unpacked.bin.b64"
        );
        let (identities, graph) = fixture(&ALL_ROOT_FAMILIES);
        let language = identities
            .objects()
            .iter()
            .find(|object| object.kind().as_str() == "Language")
            .unwrap()
            .uuid();

        let mut properties = ConfigurationBodyProperties::minimal("DcsEvidence", 80_327);
        properties.synonyms = vec![ConfigurationLocalizedString::new("ru", "DCS evidence")];
        properties.default_language = Some(language);
        properties.enabled_mobile_functionalities = vec![0, 25];
        properties.evidenced_property_digits = ConfigurationEvidencedPropertyDigits {
            include_help_in_contents: Some(b'0'),
            use_managed_form_in_ordinary_application: Some(b'0'),
            use_ordinary_form_in_managed_application: Some(b'0'),
            modality_use_mode: Some(b'2'),
            interface_compatibility_mode: Some(b'2'),
            synchronous_platform_extension_and_add_in_call_use_mode: Some(b'2'),
        };

        let compiled =
            compile_configuration_body(&identities, &graph, &profile(), &properties).unwrap();
        let plain = inflate_for_test(compiled.outcome().compiled_payload().unwrap().bytes());
        let actual = properties_tuple_fields(std::str::from_utf8(&plain).unwrap());
        let reference = ibcmd_1c_text::decode_base64_mime_lenient(REFERENCE_B64.trim()).unwrap();
        let expected = properties_tuple_fields(std::str::from_utf8(&reference).unwrap());

        assert_eq!(actual.len(), 61);
        assert_eq!(expected.len(), 61);
        let excluded = [1usize, 10, 40, 51];
        for index in 0..61 {
            if excluded.contains(&index) {
                assert_ne!(
                    actual[index], expected[index],
                    "field {index} is excluded but no longer differs; tighten this test"
                );
                continue;
            }
            assert_eq!(
                actual[index], expected[index],
                "config-body Properties tuple field {index} diverges from the retained native corpus"
            );
        }
    }

    /// The three non-default evidenced enum values of the
    /// `configuration-properties-enum-group` corpus must land as exactly
    /// three changed bytes, in the proven tuple fields and nowhere else.
    #[test]
    fn non_default_evidenced_digits_change_only_their_own_tuple_fields() {
        let (identities, graph) = fixture(&ALL_ROOT_FAMILIES);
        let mut properties = ConfigurationBodyProperties::minimal("DcsEvidence", 80_327);
        properties.evidenced_property_digits = ConfigurationEvidencedPropertyDigits {
            include_help_in_contents: Some(b'0'),
            use_managed_form_in_ordinary_application: Some(b'0'),
            use_ordinary_form_in_managed_application: Some(b'0'),
            modality_use_mode: Some(b'2'),
            interface_compatibility_mode: Some(b'2'),
            synchronous_platform_extension_and_add_in_call_use_mode: Some(b'2'),
        };
        let baseline = compile_configuration_body(&identities, &graph, &profile(), &properties)
            .map(|entry| {
                properties_tuple_fields(
                    std::str::from_utf8(&inflate_for_test(
                        entry.outcome().compiled_payload().unwrap().bytes(),
                    ))
                    .unwrap(),
                )
            })
            .unwrap();

        properties.evidenced_property_digits.modality_use_mode = Some(b'0');
        properties
            .evidenced_property_digits
            .interface_compatibility_mode = Some(b'0');
        properties
            .evidenced_property_digits
            .synchronous_platform_extension_and_add_in_call_use_mode = Some(b'0');
        let changed = compile_configuration_body(&identities, &graph, &profile(), &properties)
            .map(|entry| {
                properties_tuple_fields(
                    std::str::from_utf8(&inflate_for_test(
                        entry.outcome().compiled_payload().unwrap().bytes(),
                    ))
                    .unwrap(),
                )
            })
            .unwrap();

        let differing = (0..61)
            .filter(|index| baseline[*index] != changed[*index])
            .collect::<Vec<_>>();
        let policy = ibcmd_schema::configuration_properties_evidenced_default_block_policy();
        assert_eq!(
            differing,
            [
                policy.modality_use_mode_tuple_field(),
                policy.interface_compatibility_mode_tuple_field(),
                policy.synchronous_platform_extension_and_add_in_call_use_mode_tuple_field(),
            ]
        );
        assert_eq!(changed[policy.modality_use_mode_tuple_field()], "0");
    }

    /// Tuple field 13 is corpus-proven to be `IncludeHelpInContents`, but this
    /// compiler's legacy projection writes `ScriptVariant` into the same
    /// field. A source tree that needs both bytes at once has no honest
    /// encoding and must fail closed rather than silently lose one.
    #[test]
    fn the_unresolved_tuple_field_13_collision_fails_closed() {
        let (identities, graph) = fixture(&ALL_ROOT_FAMILIES);
        let mut properties = ConfigurationBodyProperties::minimal("DcsEvidence", 80_327);
        properties.script_variant = ConfigurationScriptVariant::English;
        properties
            .evidenced_property_digits
            .include_help_in_contents = Some(b'0');
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("tuple field 13")
        ));

        // The agreeing pair every evidenced corpus actually carries compiles.
        properties.script_variant = ConfigurationScriptVariant::Russian;
        assert!(compile_configuration_body(&identities, &graph, &profile(), &properties).is_ok());
    }

    /// A byte no evidenced value map produces can never reach the tuple.
    #[test]
    fn an_unproven_evidenced_digit_is_refused_by_the_compiler() {
        let (identities, graph) = fixture(&ALL_ROOT_FAMILIES);
        let mut properties = ConfigurationBodyProperties::minimal("DcsEvidence", 80_327);
        properties.evidenced_property_digits.modality_use_mode = Some(b'7');
        assert!(matches!(
            compile_configuration_body(&identities, &graph, &profile(), &properties),
            Err(SpecialEntryBuildError::InvalidConfigurationModel { reason })
                if reason.contains("Properties/ModalityUseMode")
                    && reason.contains("outside its corpus-proven value map")
        ));
    }

    /// Whitespace-normalized top-level fields of the config-body's
    /// Configuration `<Properties>` tuple. The `\r\n` padding the platform
    /// puts before nested containers is a separate, still-unclosed gap; this
    /// helper deliberately looks past it so that field *content* can be
    /// compared on its own.
    fn properties_tuple_fields(text: &str) -> Vec<String> {
        let start = text
            .find("{68,")
            .expect("a compiled config body always opens its Properties tuple with `{68,`");
        braced_fields(&balanced_slice(&text[start..]))
            .into_iter()
            .map(|field| field.replace("\r\n", ""))
            .collect()
    }

    fn balanced_slice(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut depth = 0usize;
        let mut quoted = false;
        let mut index = 0usize;
        while index < bytes.len() {
            match bytes[index] {
                b'"' if quoted && bytes.get(index + 1) == Some(&b'"') => index += 2,
                b'"' => {
                    quoted = !quoted;
                    index += 1;
                }
                _ if quoted => index += 1,
                b'{' => {
                    depth += 1;
                    index += 1;
                }
                b'}' => {
                    depth -= 1;
                    index += 1;
                    if depth == 0 {
                        return text[..index].to_owned();
                    }
                }
                _ => index += 1,
            }
        }
        panic!("an unbalanced container never leaves a compiled config body");
    }

    #[test]
    fn graph_and_special_layout_profiles_cannot_be_mixed() {
        let error = compile_root(
            &graph(),
            &SpecialEntryProfile::fixture("platform-other", 80_327),
        )
        .unwrap_err();
        assert!(matches!(
            error,
            SpecialEntryBuildError::ProfileMismatch { graph, special }
                if graph.as_str() == "platform-8.3.27.1989"
                    && special.as_str() == "platform-other"
        ));
    }

    fn braced_fields(value: &str) -> Vec<&str> {
        let value = value.trim();
        let bytes = value.as_bytes();
        assert_eq!(bytes.first(), Some(&b'{'));
        let mut fields = Vec::new();
        let mut depth = 1_usize;
        let mut quoted = false;
        let mut start = 1_usize;
        let mut index = 1_usize;
        while index < bytes.len() {
            match bytes[index] {
                b'"' if quoted && bytes.get(index + 1) == Some(&b'"') => index += 2,
                b'"' => {
                    quoted = !quoted;
                    index += 1;
                }
                b'{' if !quoted => {
                    depth += 1;
                    index += 1;
                }
                b'}' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        fields.push(value[start..index].trim());
                        assert!(value[index + 1..].trim().is_empty());
                        return fields;
                    }
                    index += 1;
                }
                b',' if !quoted && depth == 1 => {
                    fields.push(value[start..index].trim());
                    start = index + 1;
                    index += 1;
                }
                _ => index += 1,
            }
        }
        panic!("unterminated braced value")
    }
}
