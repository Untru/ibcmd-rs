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
pub use ibcmd_schema::common_resource::{DescriptorOnlyTemplate, ScalarTemplateKind};
pub use ibcmd_schema::event_subscription::initial_event_source;
pub use ibcmd_schema::filter_service_cache;
pub use ibcmd_schema::functional_option_cache;
pub use ibcmd_schema::metadata_kind::{
    CATALOG_KIND, COMMAND_KIND, COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND, CONSTANT_CLASS, CONSTANT_KIND, DATA_PROCESSOR_KIND, DEFINED_TYPE_KIND,
    DOCUMENT_KIND, ENUM_KIND, ENUM_VALUE_KIND, EVENT_SUBSCRIPTION_KIND, FORM_KIND,
    FUNCTIONAL_OPTION_KIND, LANGUAGE_KIND, REPORT_KIND, ROLE_KIND, SCHEDULED_JOB_KIND,
    StaticRegistryKind, WS_REFERENCE_KIND,
};
pub use ibcmd_schema::metadata_storage_facts::{
    ATTRIBUTE_TAG, SETTINGS_STORAGE_KIND, TABULAR_SECTION_TAG,
};
pub use ibcmd_schema::subsystem_service_cache;
pub use ibcmd_schema::websocket_client::WebSocketClientLayout;

/// Generated category used by the ordinary manager slot in TypeIndex.
pub const MANAGER_CATEGORY: &str = "Manager";

/// Native first-publication HelpProps keys for Report/DataProcessor owners.
pub const NONPERSISTENT_FORM_PROPERTIES: &[(&str, &str)] =
    &[("4", "DefaultForm"), ("11", "AuxiliaryForm")];
pub const REPORT_COMPOSITION_PROPERTY: &str = "9";

pub mod configuration_rows {
    /// Import's removal list; a first publication consumes its empty marker.
    pub const DELETED: &str = "deleted";
    pub const ROOT: &str = "root";
    pub const VERSION: &str = "version";
    pub const VERSIONS: &str = "versions";
    /// Incomplete import rows are not ordinary prepared module bodies.
    pub const STAGE_NEW_SUFFIX: &str = ".new";
    /// Persisted native online publication markers.
    pub const DYNAMIC_MARKER: &str = "dynamicallyupdated";
    pub const DYNAMIC_ALIAS_INFIX: &str = "_dynupdate_";
}

pub const DB_NAMES: &str = "DBNames";
pub const CONSTANT_TABLE_KIND: &str = "Const";
pub const CONSTANT_VALUE_KIND: &str = "Fld";
pub const CONSTANTS_GROUP_KIND: &str = "Consts";
pub const CONSTANT_RECORD_KEY_FIELD: &str = "RecordKey";
pub const CONSTANT_EXTENDED_PRESENTATION: &str = "ExtendedPresentation";
pub const FUNCTIONAL_OPTION_CONTENT_MEMBER: &str = "Object";
pub const CONSTANT_GENERATED_CATEGORIES: &[(&str, &str)] = &[
    (MANAGER_CATEGORY, "ConstantManager"),
    ("ValueManager", "ConstantValueManager"),
    ("ValueKey", "ConstantValueKey"),
];
pub const DB_NAMES_VERSION: &str = "DBNamesVersion-DBNames";
pub const DB_NAMES_EXTENSION_PREFIX: &str = "DBNames-Ext-";
pub const DB_NAMES_EXTENSION_VERSION_PREFIX: &str = "DBNamesVersion-DBNames-Ext-";
pub const SI_VERSIONS: &str = "siVersions";
pub const SI_SUFFIX: &str = ".si";
pub const MOBILE_VERSIONS: &str = "MobileVersions.dat";

/// Native master index streams. Per-SHA records have a different name shape.
pub const HELP_SEARCH_FILE_PREFIXES: [&str; 3] = ["userDocs", "userPostings", "userVocabulary"];
pub const HELP_PAGE_UUID: &str = "038b5c85-fb1c-4082-9c4c-e69f8928bf3a";

/// A language used in a master Files name must remain a single language
/// tag. In particular it must not absorb the underscore and SHA-1 suffix
/// reserved for a separate search shard.
pub fn valid_help_search_language(language: &str) -> bool {
    let mut components = language.split(['-', '_']);
    components
        .next()
        .is_some_and(|base| !base.is_empty() && base.bytes().all(|byte| byte.is_ascii_alphabetic()))
        && components
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        && !language.rsplit_once('_').is_some_and(|(_, suffix)| {
            suffix.len() == 40 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

pub fn help_search_file_names(language: &str) -> [String; 3] {
    HELP_SEARCH_FILE_PREFIXES.map(|prefix| format!("{prefix}_{language}.bin"))
}

pub fn help_search_document_url(owner: &str) -> String {
    format!("v8config://mdobject/id{owner}/{HELP_PAGE_UUID}")
}

/// Fallback title labels measured with the Russian process UI.
pub fn help_search_kind_label(kind: &str) -> Option<&'static str> {
    match kind {
        CATALOG_KIND => Some("Справочник"),
        DOCUMENT_KIND => Some("Документ"),
        _ => None,
    }
}

pub fn help_search_document_owner(url: &str) -> Option<&str> {
    let (owner, page) = url
        .strip_prefix("v8config://mdobject/id")?
        .split_once('/')?;
    (page == HELP_PAGE_UUID && ibcmd_1c_text::is_uuid_like_ascii(owner.as_bytes())).then_some(owner)
}
/// The native prospective Files/Params publication suffix.
pub const PROSPECTIVE_SERVICE_SUFFIX: &str = "NEW";
pub use ibcmd_schema::external_data_source::{
    FILE_OWNER_PREFIX as EDS_FILE_OWNER_PREFIX, FILE_OWNER_VECTOR as EDS_FILE_OWNER_VECTOR,
};

/// The empty configuration's XDTO model, before any family contributes
/// generated types. Its imports are platform vocabulary, not application data.
pub const EMPTY_XDTO_XML: &str = concat!(
    "<model xmlns=\"http://v8.1c.ru/8.1/xdto\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
    "\t<package targetNamespace=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">\r\n",
    "\t\t<import namespace=\"http://v8.1c.ru/8.1/data/core\"/>\r\n",
    "\t\t<import namespace=\"http://v8.1c.ru/8.1/data/enterprise\"/>\r\n",
    "\t</package>\r\n</model>"
);
pub const XDTO_PACKAGE_END: &str = "\t</package>";

/// Native XDTO value-type envelope for a first Enumeration. The empty
/// enumeration member is a protocol element, followed by named values in
/// descriptor order; both exact profiles use this same service format.
pub fn enumeration_xdto_type(name: &str, values: &[String]) -> anyhow::Result<String> {
    use ibcmd_1c_text::{escape_xml_character_data, escape_xml_text};

    anyhow::ensure!(!name.is_empty(), "empty initial XDTO enumeration name");
    let mut block = format!(
        "\t\t<valueType xmlns:d3p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"EnumRef.{}\" base=\"d3p1:AnyMDEnum\">\r\n\t\t\t<enumeration/>\r\n",
        escape_xml_text(name)
    );
    let mut seen = std::collections::BTreeSet::new();
    for value in values {
        anyhow::ensure!(
            !value.is_empty() && seen.insert(value.to_lowercase()),
            "empty or duplicate initial enumeration value name"
        );
        block.push_str(&format!(
            "\t\t\t<enumeration>{}</enumeration>\r\n",
            escape_xml_character_data(value)
        ));
    }
    block.push_str("\t\t</valueType>\r\n");
    Ok(block)
}

/// The prefixed names, rather than the bare metadata segment, are XML NCNames.
pub fn constant_xdto_types(name: &str, value: &str) -> anyhow::Result<String> {
    let manager = format!("ConstantValueManager.{name}");
    let key = format!("ConstantValueKey.{name}");
    anyhow::ensure!(
        !name.is_empty() && ibcmd_1c_text::is_ncname(&manager) && ibcmd_1c_text::is_ncname(&key),
        "invalid constant XDTO name"
    );
    Ok(format!(
        "\t\t<objectType name=\"{manager}\">\r\n{value}\t\t</objectType>\r\n\t\t<objectType name=\"{key}\"/>\r\n"
    ))
}

/// Native first InformationRegister XDTO envelope. The physical planner
/// supplies the already typed, validated member/key property lines; this
/// protocol owner controls the standard fields and exact wire formatting.
pub fn information_register_xdto_types(
    name: &str,
    properties: &[String],
    keys: &[String],
) -> anyhow::Result<String> {
    register_xdto_types(
        ibcmd_schema::information_register::KIND,
        name,
        properties,
        Some(keys),
    )
}

/// AccumulationRegister has the same record/set/key envelope; the measured
/// recorder and movement fields differ, and are built by the typed planner.
pub fn accumulation_register_xdto_types(
    name: &str,
    properties: &[String],
    keys: &[String],
) -> anyhow::Result<String> {
    register_xdto_types(
        ibcmd_schema::accumulation_register::KIND,
        name,
        properties,
        Some(keys),
    )
}

/// Standard record, record set and recorder-bound calculation register key.
pub fn calculation_register_xdto_types(
    name: &str,
    properties: &[String],
    keys: &[String],
) -> anyhow::Result<String> {
    register_xdto_types(
        ibcmd_schema::calculation_chart::REGISTER_KIND,
        name,
        properties,
        Some(keys),
    )
}

/// An accounting register without extra dimensions still exposes the
/// untyped Type and Value properties in its ExtDimensions block.
pub fn accounting_register_xdto_types(
    name: &str,
    properties: &[String],
    keys: &[String],
) -> anyhow::Result<String> {
    use ibcmd_schema::accounting_register as layout;
    let mut text = register_xdto_types(layout::KIND, name, properties, Some(keys))?;
    let name = ibcmd_1c_text::escape_xml_text(name);
    text.push_str(&format!(
        "\t\t<objectType name=\"{}.{name}\">\r\n",
        layout::EXT_DIMENSIONS_XDTO
    ));
    text.push_str("\t\t\t<property name=\"Type\" nillable=\"true\"/>\r\n");
    text.push_str("\t\t\t<property name=\"Value\" nillable=\"true\"/>\r\n");
    text.push_str("\t\t</objectType>\r\n");
    Ok(text)
}

/// The direction of a movement without correspondence.
pub fn accounting_record_type_xdto_property() -> String {
    "\t\t\t<property xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"RecordType\" type=\"d4p1:AccountingRecordType\"/>\r\n".to_owned()
}

/// Standard polymorphic recorder property in a multi-recorder register.
pub fn polymorphic_recorder_xdto_property() -> String {
    "\t\t\t<property name=\"Recorder\" nillable=\"true\"/>\r\n".to_owned()
}

/// Leading and displacing chart rows share the same native XDTO envelope.
pub fn calculation_row_xdto(name: &str, properties: &[String]) -> String {
    let name = ibcmd_1c_text::escape_xml_text(name);
    format!(
        "\t\t<objectType name=\"{name}\">\r\n{}\t\t</objectType>\r\n",
        properties.concat()
    )
}

/// In a multi-chart domain the leading calculation type is polymorphic.
pub fn leading_calculation_type_xdto_property() -> String {
    "\t\t\t<property name=\"CalculationType\" nillable=\"true\"/>\r\n".to_owned()
}

/// The chart's account type is an enterprise enum.
pub fn account_type_xdto_property() -> String {
    "\t\t\t<property xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"Type\" type=\"d4p1:AccountType\"/>\r\n".to_owned()
}

/// Standard balance-register record kind is an enterprise enum.
pub fn accumulation_record_type_xdto_property() -> String {
    "\t\t\t<property xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"RecordType\" type=\"d4p1:AccumulationRecordType\"/>\r\n".to_owned()
}

/// A Sequence has record and record-set blocks without a record key.
pub fn sequence_xdto_types(name: &str, properties: &[String]) -> anyhow::Result<String> {
    register_xdto_types(ibcmd_schema::sequence::KIND, name, properties, None)
}

fn register_xdto_types(
    family: &str,
    name: &str,
    properties: &[String],
    keys: Option<&[String]>,
) -> anyhow::Result<String> {
    const ENTERPRISE: &str = "http://v8.1c.ru/8.1/data/enterprise";
    const CURRENT_CONFIG: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
    const UPPER_BOUND: u64 = 999_999_999; // measured RecordSet protocol cardinality
    anyhow::ensure!(
        !name.is_empty() && ibcmd_1c_text::is_ncname(&format!("{family}Record.{name}")),
        "invalid register XDTO identity"
    );
    let name = ibcmd_1c_text::escape_xml_text(name);
    let object = format!("{family}Record");
    let mut text = format!("\t\t<objectType name=\"{object}.{name}\">\r\n");
    for property in properties {
        text.push_str(property);
    }
    text.push_str(&format!(
        "\t\t</objectType>\r\n\t\t<objectType name=\"{family}RecordSet.{name}\">\r\n"
    ));
    text.push_str(&format!(
        "\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Filter\" type=\"d4p1:Filter\"/>\r\n"
    ));
    text.push_str(&format!("\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"Record\" type=\"d4p1:{object}.{name}\" lowerBound=\"0\" upperBound=\"{UPPER_BOUND}\"/>\r\n"));
    let Some(keys) = keys else {
        text.push_str("\t\t</objectType>\r\n");
        return Ok(text);
    };
    text.push_str(&format!(
        "\t\t</objectType>\r\n\t\t<objectType name=\"{family}RecordKey.{name}\">\r\n"
    ));
    for property in keys {
        text.push_str(property);
    }
    text.push_str("\t\t</objectType>\r\n");
    Ok(text)
}

#[cfg(test)]
#[test]
fn constant_xdto_prefix_uses_measured_xml_name_domain() {
    for name in ["1Leading", "-Dash", "Name.With.Dot", "Константа"] {
        let value = constant_xdto_types(name, "value").unwrap();
        assert!(value.contains(&format!("ConstantValueManager.{name}")));
        assert!(value.contains(&format!("ConstantValueKey.{name}")));
    }
    for name in ["", "Hash#Inside", "white space", "Namespace:Name"] {
        assert!(constant_xdto_types(name, "value").is_err());
    }
}

#[cfg(test)]
#[test]
fn register_xdto_prefix_uses_measured_xml_name_domain() {
    for name in ["1Leading", "-Dash", "Name.With.Dot", "Регистр"] {
        let value = information_register_xdto_types(name, &[], &[]).unwrap();
        assert!(value.contains(&format!("InformationRegisterRecord.{name}")));
    }
    for name in ["", "Hash#Inside", "white space", "Namespace:Name"] {
        assert!(information_register_xdto_types(name, &[], &[]).is_err());
    }
}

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
pub const TYPE_DEPENDANTS_PROPERTY: &str = "23";
pub const TYPE_DEPENDENCIES_PROPERTY: &str = "24";
pub const ENUM_QUICK_CHOICE_PROPERTY: &str = "10";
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

/// The global reference set; declared DefinedType patterns follow it during first apply.
pub const ALL_REFERENCE_TYPE_SET: &str = "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63";

/// The initial platform type sets. Each starts as an empty Pattern; families
/// populate the corresponding sets when their generated types are admitted.
pub const TYPE_SET_ORDER: &[&str] = &[
    "e61ef7b8-f3e1-4f4b-8ac7-676e90524997",
    "e2cb8e3e-31d7-4ebb-8cd2-3187c9586dce",
    "cc48cafe-e438-41a6-a8fc-b4e5abc0f313",
    "38bfd075-3e63-4aaa-a93e-94521380d579",
    "f72bc2d7-45ee-4e28-84f8-87e13876a85b",
    "90639d75-0c70-4dce-994e-17840d13a3e3",
    "474c3bf6-08b5-4ddc-a2ad-989cedf11583",
    ibcmd_schema::accumulation_register::RECORD_SET_TYPE_SET,
    ibcmd_schema::information_register::RECORD_SET_TYPE_SET,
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

/// HelpProps numeric key for the declared common form type.
pub const COMMON_FORM_TYPE_PROPERTY: &str = "15";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn help_search_language_tags_never_name_shards() {
        for language in ["en", "RU", "de_DE", "es-419", "zh-Hans-CN"] {
            assert!(valid_help_search_language(language), "{language}");
        }
        for invalid in [
            "",
            "_en",
            "en_",
            "ru-DE-",
            "en--US",
            "en.1",
            "en/US",
            "en\\US",
            "en_0123456789ABCDEF0123456789ABCDEF01234567",
        ] {
            assert!(!valid_help_search_language(invalid), "{invalid}");
        }
    }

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

/// An owned form referenced by its owner's default/auxiliary form role.
/// Native27 six-body-role controls produce no key without an owner reference;
/// ten isolated role assignments and all ten pairwise collisions establish
/// the keys, codes and priority below. Retained27/85 list forms agree.
pub const OWNED_FORM_REFERENCED_PROPERTY: &str = "1";
pub const OWNED_FORM_ROLE_PROPERTY: &str = "16";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedFormRole {
    Object,
    List,
    Choice,
    Folder,
    FolderChoice,
}
impl OwnedFormRole {
    pub const fn wire_code(self) -> i64 {
        match self {
            Self::Object => 0,
            Self::Folder => 1,
            Self::List => 4,
            Self::Choice => 5,
            Self::FolderChoice => 6,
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
