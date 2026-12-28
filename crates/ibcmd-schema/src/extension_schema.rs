//! Native extension schema facts measured on 8.3.27.2214 and 8.5.1.1150.
//! The synthetic one/two-job Coverage transitions are tracked by issue #582.

/// Adoption header property identifiers, measured by the `combined-real-world`
/// fixtures on 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529 (#577). The ordinary
/// descriptor codecs store the referenced form; the adoption header records
/// whether the extension controls that property.
pub struct ExtensionControlledFormPropertyIds;

/// Local service rows retained by an independent register on File 8.3.27.2214.
/// Service keys are stored as little-endian GUIDs in _ExtensionsRestruct.
pub struct FileRegisterServiceLayout;

impl FileRegisterServiceLayout {
    pub const COUNTER: &str = "8f49d367-8b1e-4bc4-bae4-7043102f3bcf";
    pub const REGISTRY: &str = "a5199518-a78e-46dd-a4ab-49f2d4fd4bcd";
    pub const REGISTRY_CLASS: &str = "20c78819-4009-4150-9803-579a91764fcc";
    pub const EMPTY_DATA: &str = "f1a84553-7b24-40f6-8241-af73ba6b9760";
    pub const EMPTY_BODY: &str =
        "\u{feff}b634f04e-f3c7-4931-b7b9-f93913b1f595,\r\n{1,\r\n{#base64:}\r\n}";
}

impl ExtensionControlledFormPropertyIds {
    pub const CONSTANT_DEFAULT_FORM: &str = "3e8c558e-64b4-405d-8ad3-7faf63b866ba";
    pub const INFORMATION_REGISTER_DEFAULT_LIST_FORM: &str = "b69601f5-4cf6-11d4-9415-008048da11f9";
}

/// Service classes and property IDs from the adopted-type update on 8.3.27.2214 (#817).
pub struct ExtensionDefinedTypeServiceLayout;

impl ExtensionDefinedTypeServiceLayout {
    pub const IDENTITY_MAP: &str = "92bc517f-0d2c-4f8b-93ca-4aed5b66b941";
    pub const OBJECT_DELTA: &str = "9f90fecc-08d6-4f99-acd9-02ea4c3c112d";
    pub const CONTROLLED_TYPE: &str = "b1053250-abe6-11d4-9434-004095e12fc7";
    pub const TYPE_DESCRIPTION: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
    pub const REGISTER_COLLECTIONS: &[&str] = &[
        "13134202-f60b-11d5-a3c7-0050bae0a776", // Resources
        "a2207540-1400-11d6-a3c7-0050bae0a776", // Attributes
        "13134203-f60b-11d5-a3c7-0050bae0a776", // Dimensions
    ];
    pub const REGISTER_TAIL: &str = "698908ed-0576-4d61-83c0-0355f34aedea";
}

/// Catalogue object-delta record classes measured on 8.3.27.2214 (#817).
pub struct ExtensionAdoptedCatalogFieldLayout;

impl ExtensionAdoptedCatalogFieldLayout {
    pub const COLLECTIONS: &[&str] = &[
        "cf4abea7-37b2-11d4-940f-008048da11f9",
        "932159f9-95b2-4e76-a8dd-8849fe5c5ded",
    ];
    pub const ATTRIBUTE: &str = "fbd478f7-e93e-4eb4-8f67-28a24b7a8651";
}

/// Compact owned document field records measured on 8.3.27.2214 (#817).
pub struct ExtensionAdoptedDocumentFieldLayout;

impl ExtensionAdoptedDocumentFieldLayout {
    pub const COLLECTIONS: &[&str] = &[
        "45e46cbc-3e24-4165-8b7b-cc98a6f80211",
        "21c53e09-8950-4b5e-a6a0-1054f1bbc274",
    ];
    pub const ATTRIBUTE: &str = "f4d10b46-c33b-4bd2-afa0-b51b0e4edc8b";
}

/// Catalogue change-registration payloads and table names observed on 8.3.27.2214 (#817).
pub struct ExtensionCatalogRegistrationLayout;

impl ExtensionCatalogRegistrationLayout {
    pub const TABLE_KIND: &str = "ReferenceChngR";
    pub const SERVICE_DATA_INT: i64 = 0;
    pub const SERVICE_DATA_TYPE: i64 = 1;
}

/// The scheduled-job service record and the table definition it names.
/// Stored base ScheduledJob descriptor fields used to instantiate runtime rows.
pub struct ScheduledJobDescriptorLayout;

impl ScheduledJobDescriptorLayout {
    pub const ROW_TAG: usize = 0;
    pub const ROW_PAYLOAD: usize = 1;
    pub const RECORD_TAG: &str = "2";
    pub const KEY: usize = 2;
    pub const DESCRIPTION: usize = 3;
}

pub struct ExtensionScheduledJobsLayout;

impl ExtensionScheduledJobsLayout {
    pub const SERVICE_ID: &str = "b5156fba-6391-4a93-8888-7c063a551319";
    pub const PAYLOAD_TYPE: &str = "dc25cb71-037a-4e2a-a4fd-12362b81a772";
    pub const TABLE_KIND: &str = "ScheduledJobs";
    /// Measured initial predefined instance defaults shared by both base
    /// configuration profiles. The payload is logical V8 data, not a copy
    /// of container allocation pages or their unused padding.
    pub const DEFAULT_ACTIVATION_TYPE: &str = "28193e3e-c6a3-4d30-b4e7-9f8ff23b3931";
    pub const ACTIVATION_STREAM_NAME: &str = "$Stream$";
    pub const EMPTY_PARAMETERS: &[u8] = &[0x41, 0x20];
    pub const FIELDS: &[(&str, &str, u64, u64)] = &[
        ("ID", "B", 16, 0),
        ("Description", "S", 0x8000_0080, 0),
        ("JobKey", "S", 0x8000_0080, 0),
        ("MetadataID", "B", 16, 0),
        ("Predefined", "L", 0, 0),
        ("Parameters", "B", 0x8000_0000, 0),
        ("UserName", "S", 0x8000_00ff, 0),
        ("ActivationCondition", "B", 0x8000_0000, 0),
        ("Use", "L", 0, 0),
        ("RestartCount", "N", 9, 0),
        ("RestartPeriod", "N", 9, 0),
        ("RestartAttemptNumber", "N", 9, 0),
        ("State", "N", 9, 0),
        ("StartTime", "T", 0, 0),
        ("FinishTime", "T", 0, 0),
        ("Version", "N", 9, 0),
    ];
}

/// Context columns shared by the extension registry and its service records.
pub struct ExtensionServiceScopeLayout;
impl ExtensionServiceScopeLayout {
    pub const SERVICE_TABLE: &str = "ExtensionsRestruct";
    pub const REGISTRY_TABLE: &str = "ExtensionsInfo";
    pub const USE_PREFIX: &str = "DataSeparationUse";
    pub const VALUE_PREFIX: &str = "Fld";
    pub fn is_context_field(name: &str) -> bool {
        [Self::USE_PREFIX, Self::VALUE_PREFIX].iter().any(|prefix| {
            name.strip_prefix(prefix).is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        })
    }
}

/// Initial infobase-wide extension services on SQL Server 8.3.27.2214.
/// See #1555, first-install controls in the add-mssql-first-extension change.
pub mod first_install {
    use crate::service_relations::Relation;
    pub const EXTENSIONS: &str = "a5199518-a78e-46dd-a4ab-49f2d4fd4bcd";
    pub const EXTENSIONS_CLASS: &str = "20c78819-4009-4150-9803-579a91764fcc";
    pub const GENERATION: &str = "8f49d367-8b1e-4bc4-bae4-7043102f3bcf";
    pub const EMPTY_DATA: &str = "f1a84553-7b24-40f6-8241-af73ba6b9760";
    pub const EMPTY_DATA_CLASS: &str = "b634f04e-f3c7-4931-b7b9-f93913b1f595";

    const BLOB: u64 = 0x8000_0000;
    pub const HISTORY: [Relation; 4] = [
        Relation {
            kind: "DataHistoryVersionsExt",
            fields: &[
                ("HistoryDataId", "B", 16, 0, false),
                ("VersionNumber", "N", 9, 0, false),
                ("MetadataVersionNumber", "N", 9, 0, false),
                ("Date", "T", 0, 0, false),
                ("ChangeType", "N", 1, 0, false),
                ("UserId", "B", 16, 0, false),
                ("UserName", "S", BLOB + 256, 0, false),
                ("UserFullName", "S", BLOB + 256, 0, false),
                ("Comment", "S", BLOB + 1024, 0, false),
                ("Transaction", "B", 16, 0, false),
                ("Node", "E", 0, 0, false),
                ("Content", "B", BLOB, 0, false),
            ],
            indexes: &[(
                "HistoryDataIdVersionNumber",
                true,
                true,
                &["HistoryDataId", "VersionNumber"],
            )],
        },
        Relation {
            kind: "DataHistoryLatestVerExt",
            fields: &[
                ("MetadataId", "B", 16, 0, false),
                ("DataId", "B", 20, 0, false),
                ("HistoryDataId", "B", 16, 0, false),
                ("VersionNumber", "N", 9, 0, false),
                ("Content", "B", BLOB, 0, false),
            ],
            indexes: &[(
                "SeparatorsMetadataIdDataId",
                false,
                true,
                &["MetadataId", "DataId"],
            )],
        },
        Relation {
            kind: "DataHistoryMetadataExt",
            fields: &[
                ("MetadataId", "B", 16, 0, false),
                ("IsSettings", "L", 0, 0, false),
                ("IsActual", "L", 0, 0, false),
                ("MetadataVersionNumber", "N", 9, 0, false),
                ("Content", "B", BLOB, 0, false),
            ],
            indexes: &[
                (
                    "SeparatorsIdIsSetIsActNumber",
                    true,
                    true,
                    &[
                        "MetadataId",
                        "IsSettings",
                        "IsActual",
                        "MetadataVersionNumber",
                    ],
                ),
                (
                    "MetadataIdMetadataVersion",
                    true,
                    false,
                    &["MetadataId", "MetadataVersionNumber"],
                ),
            ],
        },
        Relation {
            kind: "DataHistorySettingsExt",
            fields: &[
                ("MetadataId", "B", 16, 0, false),
                ("Content", "B", BLOB, 0, false),
            ],
            indexes: &[("SeparatorsMetadataId", true, true, &["MetadataId"])],
        },
    ];
}
