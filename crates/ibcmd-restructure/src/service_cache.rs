//! Native service-information identities and first-configuration layouts.
//!
//! This is the protocol vocabulary shared by readers, incremental cache
//! editors and first-configuration writers, independently of a SQL/File
//! backend. The initial layouts were measured on independent synthetic
//! Language/CommonModule configurations under 8.3.27.2214 and 8.5.1.1150.
//! See the replace-native-configuration-operations change's
//! `evidence/bootstrap-service-caches.md`; existing cache semantics are in
//! `docs/apply/derived-caches.md`. These are native protocol facts, not EDT
//! metadata-object slots or per-application identities.

pub use ibcmd_schema::command_service_cache;
pub use ibcmd_schema::filter_service_cache;
pub use ibcmd_schema::functional_option_cache;
pub use ibcmd_schema::metadata_kind::{
    ATTRIBUTE_KIND, CATALOG_KIND, COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND, CONFIGURATION_KIND, CONSTANT_CLASS, CONSTANT_KIND, DATA_PROCESSOR_KIND,
    DEFINED_TYPE_KIND, DOCUMENT_KIND, DOCUMENT_NUMERATOR_KIND,
    DOCUMENT_NUMERATOR_NUMBER_LENGTH_PROPERTY_PATH, ENUM_KIND, EXCHANGE_PLAN_CLASS,
    EXCHANGE_PLAN_KIND, FORM_KIND, FUNCTIONAL_OPTION_KIND, LANGUAGE_KIND, REPORT_KIND,
    SCHEDULED_JOB_KIND, SESSION_PARAMETER_KIND, SESSION_PARAMETER_TYPE_PROPERTY_PATH,
    SUBSYSTEM_KIND, TEMPLATE_KIND,
};
pub use ibcmd_schema::websocket_client::WebSocketClientLayout;

pub mod configuration_rows {
    /// Import's removal list; a first publication consumes its empty marker.
    pub const DELETED: &str = "deleted";
    pub const ROOT: &str = "root";
    pub const VERSION: &str = "version";
    pub const VERSIONS: &str = "versions";
    /// Temporary Config row copied from a prepared ConfigSave generation.
    pub const PREPUBLICATION_SUFFIX: &str = ".new";
}

pub const DB_NAMES: &str = "DBNames";
pub const DB_NAMES_VERSION: &str = "DBNamesVersion-DBNames";
pub const DB_NAMES_EXTENSION_PREFIX: &str = "DBNames-Ext-";
pub const SI_VERSIONS: &str = "siVersions";
pub const SI_SUFFIX: &str = ".si";
pub const MOBILE_VERSIONS: &str = "MobileVersions.dat";
/// First-publication empty-extension CAS maintenance records in Files.
pub const CAS_GC_INFO: &str = "CAS_GC_Info";
pub const EXTENSION_GC_MARKER: &str = "extd_props_cached/gc.mrk";
pub const EXTENSION_GC_CLOCK_TAG: u8 = 0x11;
pub const GC_STATE_UNPROVEN: &str =
    "Files ConfigCAS/extension GC timestamp bookkeeping is not generated";

/// Native initial publication rebuilds the help-search files on the long
/// path, or when a help body changes. This is a rebuild trigger, not a limit
/// on the number of staged rows.
pub const HELP_SEARCH_REBUILD_ROW_THRESHOLD: usize = 20;
pub const HELP_SEARCH_FILE_PREFIXES: &[&str] = &["userDocs", "userPostings", "userVocabulary"];
/// Shared native metadata help page UUID (HelpProps and the index URL use
/// different URL paths but the same page identity).
pub const HELP_PAGE_UUID: &str = "038b5c85-fb1c-4082-9c4c-e69f8928bf3a";
/// HelpProps stores the page URL immediately before the Ref-type property
/// for Catalog and Document owner entries.
pub const HELP_REFERENCE_PROPERTY: &str = "0";
pub const HELP_REF_TYPE_PROPERTY: &str = "3";

pub fn help_search_document_url(owner: &str) -> String {
    format!("v8config://mdobject/id{owner}/{HELP_PAGE_UUID}")
}

pub fn help_search_document_owner(url: &str) -> Option<&str> {
    let (owner, page) = url
        .strip_prefix("v8config://mdobject/id")?
        .split_once('/')?;
    if page == HELP_PAGE_UUID && ibcmd_1c_text::is_uuid_like_ascii(owner.as_bytes()) {
        Some(owner)
    } else {
        None
    }
}

/// The native reference process uses Russian metadata-kind display names
/// regardless of database collation or the configuration's default language.
/// Other process UI locales still need dedicated native measurements.
pub fn help_search_kind_label(kind: &str) -> Option<&'static str> {
    match kind {
        CATALOG_KIND => Some("Справочник"),
        DOCUMENT_KIND => Some("Документ"),
        _ => None,
    }
}

pub fn help_search_file_names(language: &str) -> impl Iterator<Item = String> + '_ {
    HELP_SEARCH_FILE_PREFIXES
        .iter()
        .map(move |prefix| format!("{prefix}_{language}.bin"))
}
/// First-publication constant identity and physical singleton field.
pub const CONSTANT_TABLE_KIND: &str = "Const";
pub const CONSTANT_VALUE_KIND: &str = "Fld";
pub const CONSTANTS_GROUP_KIND: &str = "Consts";
pub const CONSTANT_RECORD_KEY_FIELD: &str = "RecordKey";

/// The empty configuration's XDTO model, before any family contributes
/// generated types. Its imports are platform vocabulary, not application data.
pub const EMPTY_XDTO_XML: &str = concat!(
    "<model xmlns=\"http://v8.1c.ru/8.1/xdto\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
    "\t<package targetNamespace=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">\r\n",
    "\t\t<import namespace=\"http://v8.1c.ru/8.1/data/core\"/>\r\n",
    "\t\t<import namespace=\"http://v8.1c.ru/8.1/data/enterprise\"/>\r\n",
    "\t</package>\r\n</model>"
);

pub mod rows {
    pub const TYPE_INDEX: &str = "2203278d-ef4f-4f68-98f1-feb257d53ecc.si";
    pub const NAMES_TABLES: &str = "a07b62f0-1f01-484a-93d9-d42764cedac0.si";
    pub const OWNER_MAP: &str = "42ed49cc-765d-4314-bc2d-af425af7bf13.si";
    pub const SYNONYMS: &str = "facbfffe-feb2-4d30-8930-a557b185e5c4.si";
    pub const TYPE_SETS: &str = "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si";
    pub const HELP_PROPS: &str = "c4629235-4823-4320-b8b5-1d08f4c6d612.si";
    pub const XDTO: &str = "ea13a2c9-0c2f-40fa-b855-710387e3271d.si";
    pub const REGISTRY: &str = "1a621f0f-5568-4183-bd9f-f6ef670e7090.si";
}

// The remaining caches are identified by wire ID until their nonempty
// semantics are implemented. Naming an empty envelope does not admit a
// family that would have to populate it.
pub const CACHE_0B698DCD: &str = "0b698dcd-501d-42d9-892d-5a9157bc996a.si";
pub const CACHE_215D232C: &str = "215d232c-9c9e-4f7c-8a87-142cd3797264.si";
pub const CACHE_C40AAFD6: &str = "c40aafd6-c889-4229-807a-851d0bc5bc97.si";
pub const CACHE_59274B8D: &str = "59274b8d-4447-4bf4-9d29-bfa099a1de37.si";
pub const CACHE_C77BC206: &str = "c77bc206-5935-48ea-b32e-508a572d94f4.si";
pub const CACHE_CF8B5E0F: &str = "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si";
pub const CACHE_E05C0074: &str = "e05c0074-0404-4b7a-835e-9cacd405960e.si";
pub const CACHE_FD1B2A86: &str = "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si";

pub const CONFIGURATION_CLASS: &str = "cf4abeab-37b2-11d4-940f-008048da11f9";
pub const TYPE_PATTERN_CLASS: &str = "9cd510d6-abfc-11d4-9434-004095e12fc7";
/// Type-set usage and reverse usage in the metadata service properties.
pub const TYPE_DEPENDANTS_PROPERTY: &str = "23";
pub const TYPE_DEPENDENCIES_PROPERTY: &str = "24";
pub const GLOBAL_PROPERTY_IDS: &[&str] = &[TYPE_DEPENDANTS_PROPERTY, TYPE_DEPENDENCIES_PROPERTY];

/// Native siVersions order, independent of registry or hash-map order.
pub const CACHE_ORDER: &[&str] = &[
    CACHE_0B698DCD,
    rows::HELP_PROPS,
    rows::REGISTRY,
    CACHE_215D232C,
    rows::TYPE_INDEX,
    CACHE_C40AAFD6,
    rows::OWNER_MAP,
    CACHE_59274B8D,
    rows::NAMES_TABLES,
    CACHE_C77BC206,
    CACHE_CF8B5E0F,
    CACHE_E05C0074,
    rows::XDTO,
    rows::SYNONYMS,
    CACHE_FD1B2A86,
    rows::TYPE_SETS,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyCacheLayout {
    pub file_name: &'static str,
    pub format_tag: i64,
    pub empty_lists: usize,
}

pub const EMPTY_CACHE_LAYOUTS: &[EmptyCacheLayout] = &[
    EmptyCacheLayout {
        file_name: CACHE_0B698DCD,
        format_tag: 2,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: CACHE_215D232C,
        format_tag: 0,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: rows::TYPE_INDEX,
        format_tag: 1,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: CACHE_C40AAFD6,
        format_tag: 1,
        empty_lists: 2,
    },
    EmptyCacheLayout {
        file_name: rows::OWNER_MAP,
        format_tag: 0,
        empty_lists: 3,
    },
    EmptyCacheLayout {
        file_name: rows::NAMES_TABLES,
        format_tag: 0,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: CACHE_C77BC206,
        format_tag: 0,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: CACHE_CF8B5E0F,
        format_tag: 0,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: CACHE_E05C0074,
        format_tag: 0,
        empty_lists: 1,
    },
    EmptyCacheLayout {
        file_name: rows::SYNONYMS,
        format_tag: 0,
        empty_lists: 8,
    },
    EmptyCacheLayout {
        file_name: CACHE_FD1B2A86,
        format_tag: 1,
        empty_lists: 2,
    },
];

/// The initial platform type sets. Each starts as an empty Pattern; families
/// populate the corresponding sets when their generated types are admitted.
/// The global reference set; defined-type patterns follow it during first apply.
pub const ALL_REFERENCE_TYPE_SET: &str = "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63";

pub const TYPE_SET_ORDER: &[&str] = &[
    "e61ef7b8-f3e1-4f4b-8ac7-676e90524997",
    "e2cb8e3e-31d7-4ebb-8cd2-3187c9586dce",
    "cc48cafe-e438-41a6-a8fc-b4e5abc0f313",
    "38bfd075-3e63-4aaa-a93e-94521380d579",
    "f72bc2d7-45ee-4e28-84f8-87e13876a85b",
    "90639d75-0c70-4dce-994e-17840d13a3e3",
    "474c3bf6-08b5-4ddc-a2ad-989cedf11583",
    "8c14f598-c69f-412d-bc22-8bd651798244",
    "07a69271-b204-40d7-842e-a5ce48c0c9bc",
    "99892482-ed55-4fb5-a7f7-20888820a758",
    "8f03014d-120b-4706-a0d8-d914e8fb56f3",
    "214fa4d8-6ba4-4748-a5e1-6332b5887780",
    "11e5f865-1501-40c6-b4d4-022095a296a5",
    "6291e9b3-8df5-44e1-b6b2-d9fe008016c0",
    "f2e2c026-7780-42d0-8008-4d5ba4a2432e",
    "1ea9fa7c-007b-4d21-8e10-1c311e80703f",
    "ac606d60-0209-4159-8e4c-794bc091ce38",
    "71b5c8fd-60d6-4b3f-abd6-99e41a45d05c",
    "725c537f-a2e4-4714-85c4-77a4e36fb9eb",
    "0a52f9de-73ea-4507-81e8-66217bead73a",
    "b07cb0a1-1ca9-4efd-8824-140e7c7fe683",
    ALL_REFERENCE_TYPE_SET,
    "593cd424-0877-470d-91f9-b90a982059b4",
    "58624d2c-d2af-4161-bd55-e2c2e2f2c0e6",
    "7d1d8e6f-ac14-4591-9de5-ac13d7220fa9",
    "c18ca26c-c18e-4da0-af61-fe6160d9ad11",
];

/// CommonForm native search-information property: form-kind code (managed=1).
/// Existing Windows default-button File fixture and two independent retained
/// managed-form references (standard commands false) establish this property.
pub const COMMON_FORM_TYPE_PROPERTY: &str = "15";

/// An owned form referenced by its owner's default/auxiliary form role.
/// Native27 six-body-role controls produce no key without an owner reference;
/// ten isolated role assignments and all ten pairwise collisions establish
/// the keys, codes and priority below. Retained27/85 list forms agree.
pub const OWNED_FORM_REFERENCED_PROPERTY: &str = "1";
pub const OWNED_FORM_ROLE_PROPERTY: &str = "16";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedFormRole {
    Object,
    RegisterRecord,
    List,
    Choice,
    Folder,
    FolderChoice,
    Report,
    ReportSettings,
    SettingsLoad,
    SettingsSave,
    ReportVariant,
}
impl OwnedFormRole {
    pub const fn wire_code(self) -> i64 {
        match self {
            Self::Object => 0,
            Self::Folder => 1,
            Self::RegisterRecord => 3,
            Self::List => 4,
            Self::Choice => 5,
            Self::FolderChoice => 6,
            Self::Report => 8,
            Self::ReportSettings => 9,
            Self::SettingsLoad => 10,
            Self::SettingsSave => 11,
            Self::ReportVariant => 12,
        }
    }
}

/// Priority differs from numeric code order (List/Choice beat Folder).
/// An owner schema without a named property does not participate in it.
pub const OWNED_FORM_REFERENCES: &[(&str, OwnedFormRole)] = &[
    ("DefaultObjectForm", OwnedFormRole::Object),
    ("AuxiliaryObjectForm", OwnedFormRole::Object),
    ("DefaultListForm", OwnedFormRole::List),
    ("AuxiliaryListForm", OwnedFormRole::List),
    ("DefaultChoiceForm", OwnedFormRole::Choice),
    ("AuxiliaryChoiceForm", OwnedFormRole::Choice),
    ("DefaultFolderForm", OwnedFormRole::Folder),
    ("AuxiliaryFolderForm", OwnedFormRole::Folder),
    ("DefaultFolderChoiceForm", OwnedFormRole::FolderChoice),
    ("AuxiliaryFolderChoiceForm", OwnedFormRole::FolderChoice),
];

/// Both nonpersistent families use the same main/auxiliary form role.
/// Report settings and variant forms add two distinct roles; on both
/// profiles the main role takes precedence when the same form is reused.
pub const NONPERSISTENT_FORM_REFERENCES: &[(&str, OwnedFormRole)] = &[
    ("DefaultForm", OwnedFormRole::Report),
    ("AuxiliaryForm", OwnedFormRole::Report),
    ("DefaultSettingsForm", OwnedFormRole::ReportSettings),
    ("AuxiliarySettingsForm", OwnedFormRole::ReportSettings),
    ("DefaultVariantForm", OwnedFormRole::ReportVariant),
];

/// Native first-publication HelpProps keys for Report/DataProcessor owners.
pub const NONPERSISTENT_FORM_PROPERTIES: &[(&str, &str)] =
    &[("4", "DefaultForm"), ("11", "AuxiliaryForm")];
pub const REPORT_COMPOSITION_PROPERTY: &str = "9";
pub const REPORT_MAIN_SCHEMA_PROPERTY: &str = "MainDataCompositionSchema";
pub const REPORT_AUXILIARY_VARIANT_PROPERTY: &str = "AuxiliaryVariantForm";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_empty_layout_has_one_versioned_identity() {
        let names: BTreeSet<_> = CACHE_ORDER.iter().copied().collect();
        assert_eq!(names.len(), CACHE_ORDER.len());
        let layouts: BTreeSet<_> = EMPTY_CACHE_LAYOUTS
            .iter()
            .map(|layout| layout.file_name)
            .collect();
        assert_eq!(layouts.len(), EMPTY_CACHE_LAYOUTS.len());
        assert!(layouts.is_subset(&names));
        assert_eq!(
            names.difference(&layouts).copied().collect::<BTreeSet<_>>(),
            [
                rows::HELP_PROPS,
                rows::REGISTRY,
                rows::XDTO,
                rows::TYPE_SETS,
                CACHE_59274B8D
            ]
            .into()
        );
    }

    #[test]
    fn platform_type_sets_have_unique_wire_ids() {
        assert_eq!(
            TYPE_SET_ORDER.iter().collect::<BTreeSet<_>>().len(),
            TYPE_SET_ORDER.len()
        );
        assert_eq!(TYPE_SET_ORDER.len(), 26);
    }
}
