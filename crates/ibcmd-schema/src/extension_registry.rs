//! Independently measured File/SQL extension envelopes. The leading header
//! tag is the unsafe-action-protection flag, not a release discriminator.

pub struct ExtensionRegistryLayout;

/// Logical CFE/CAS manifest row, not a metadata object or extension name.
pub const CONFIGINFO_STORAGE_NAME: &str = "configinfo";

/// Exact profiles with native empty-extension creation witnesses. The XML
/// and storage versions are independent of the registry envelope version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionCreationProfile {
    V8327,
    V851529,
}

impl ExtensionCreationProfile {
    pub const ALL: [Self; 2] = [Self::V8327, Self::V851529];

    /// The storage format identifies the measured XML dialect, not the
    /// exact executable build which wrote or later opened the extension.
    pub fn from_storage_format(format: u32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|profile| profile.storage_format() == format)
    }

    /// Storage format of the complete measured default extension graph.
    pub const fn storage_format(self) -> u32 {
        match self {
            Self::V8327 => 80_327,
            Self::V851529 => 80_501,
        }
    }

    pub fn from_build(build: &str) -> Option<Self> {
        match build {
            "8.3.27.2214" => Some(Self::V8327),
            "8.5.1.1529" => Some(Self::V851529),
            _ => None,
        }
    }

    pub fn xml_dialect(self) -> &'static str {
        match self {
            Self::V8327 => "2.20",
            Self::V851529 => "2.21",
        }
    }

    pub fn compatibility(self) -> &'static str {
        match self {
            Self::V8327 => "Version8_3_27",
            Self::V851529 => "Version8_5_1",
        }
    }
}

/// All three purposes were witnessed separately for the default root on
/// each profile and storage backend. Do not infer a default purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionCreationPurpose {
    Patch,
    Customization,
    AddOn,
}

impl ExtensionCreationPurpose {
    pub const ALL: [Self; 3] = [Self::Patch, Self::Customization, Self::AddOn];

    pub fn stored_code(self) -> u32 {
        match self {
            Self::Patch => 0,
            Self::Customization => 1,
            Self::AddOn => 2,
        }
    }
}

/// Default empty-extension metadata in the independently measured ru_RU
/// 27 and 1529 profiles, with no caller-controlled application properties.
pub struct ExtensionCreationDefaults;

impl ExtensionCreationDefaults {
    pub const ROLE_NAME: &'static str = "ОсновнаяРоль";
    pub const MOBILE_FUNCTIONALITIES: [&'static str; 2] = ["Biometrics", "OSBackup"];
    pub const DEFAULT_ROLES_PROPERTY: &'static str = "6a447e3f-d9d7-4c97-a239-87e3fe6d8055";
    pub const EXTENDED_PROPERTY_STATE: i64 = 3;
    pub const HEADER_SHARED_FIELDS: usize = 5;
    pub const ORDINARY_HEADER_FIELDS: usize = 9;
    pub const ROOT_PROPERTIES_PATH: &'static [usize] = &[
        crate::configuration_root::ExtensionRootVersionLayout::ROOT_PROPERTIES_SECTION,
        crate::configuration_root::ExtensionRootVersionLayout::SECTION_PAYLOAD,
        crate::configuration_root::ExtensionRootVersionLayout::PAYLOAD_PROPERTIES,
    ];
    pub const ROOT_HEADER_PATH: &'static [usize] = &[1, 1];
    pub const INITIAL_ROLE_MEMBER: bool = false;
    pub const PURPOSE_SLOT: usize = 44;
}

/// SQL column widths read from three existing native catalogs. `max_length`
/// is bytes for NVARCHAR: FileName256bytes=128UTF16, ExtName510bytes=255UTF16.
/// ExtensionZippedInfo is VARBINARY(MAX), not a 4000-byte field.
pub struct SqlExtensionStorageLayout;

impl SqlExtensionStorageLayout {
    pub const FILE_NAME_UTF16_UNITS: usize = 128;
    pub const EXTENSION_NAME_UTF16_UNITS: usize = 255;
    pub const MAIN_POSTGRES_TABLES: [&'static str; 2] = ["config", "configsave"];
    pub const MAIN_MSSQL_TABLES: [&'static str; 2] = ["Config", "ConfigSave"];

    /// The ordinary stage has exactly this primary storage key on both
    /// native SQL profiles (the frozen extension-registry catalogs).
    pub const MSSQL_STAGE_PRIMARY_KEY: &'static str = "ByNameNo_ConfigCASSave";
    pub const POSTGRES_STAGE_PRIMARY_KEY: &'static str = "configcassave_pkey";
    pub const MSSQL_STAGE_KEY_COLUMNS: [&'static str; 2] = ["FileName", "PartNo"];
    pub const POSTGRES_STAGE_KEY_COLUMNS: [&'static str; 2] = ["filename", "partno"];

    /// Native 27/1529 catalog column ordinal, name, type, byte width,
    /// precision and scale. Both active and next registries use this layout.
    pub const MSSQL_REGISTRY_COLUMNS: &'static [(&'static str, &'static str, i64, i64, i64)] = &[
        ("_IDRRef", "binary", 16, 0, 0),
        ("_ExtensionOrder", "numeric", 5, 9, 0),
        ("_ExtName", "nvarchar", 510, 0, 0),
        ("_UpdateTime", "datetime2", 6, 19, 0),
        ("_ExtensionUsePurpose", "numeric", 5, 2, 0),
        ("_ExtensionScope", "numeric", 5, 2, 0),
        ("_ExtensionZippedInfo", "varbinary", -1, 0, 0),
        ("_MasterNode", "nvarchar", -1, 0, 0),
        ("_UsedInDistributedInfoBase", "binary", 1, 0, 0),
        ("_Version", "timestamp", 8, 0, 0),
    ];

    /// Exact native 2214/1529 SQL Server Config, ConfigSave, ConfigCAS,
    /// ConfigCASSave and Params catalog: ordinal, name, type, byte width,
    /// precision, scale. All five relations have the same storage layout.
    /// Native extension registry controls' frozen catalog SHA-256:
    /// 15233a9202a22b19cbaf63f46f12804c439d1feef7696195a3f12c43263ba8d2 (2214),
    /// c0c70f36e7e22b421316d263b1351f89f559a78280e93f58c4eede0e5ccd8ee3 (1529).
    pub const MSSQL_STORAGE_COLUMNS: &'static [(&'static str, &'static str, i64, i64, i64)] = &[
        ("FileName", "nvarchar", 256, 0, 0),
        ("Creation", "datetime2", 6, 19, 0),
        ("Modified", "datetime2", 6, 19, 0),
        ("Attributes", "smallint", 2, 5, 0),
        ("DataSize", "bigint", 8, 19, 0),
        ("BinaryData", "varbinary", -1, 0, 0),
        ("PartNo", "int", 4, 10, 0),
    ];

    /// Native PostgreSQL 18.1-2.1C catalogs: name, type namespace, name
    /// and modifier. The 1C `mvarchar` extension defines its own modifier.
    pub const POSTGRES_REGISTRY_COLUMNS: &'static [(
        &'static str,
        &'static str,
        &'static str,
        i64,
    )] = &[
        ("_idrref", "pg_catalog", "bytea", -1),
        ("_extensionorder", "pg_catalog", "numeric", 589828),
        ("_extname", "public", "mvarchar", 255),
        ("_updatetime", "pg_catalog", "timestamp", -1),
        ("_extensionusepurpose", "pg_catalog", "numeric", 131076),
        ("_extensionscope", "pg_catalog", "numeric", 131076),
        ("_extensionzippedinfo", "pg_catalog", "bytea", -1),
        ("_masternode", "public", "mvarchar", -1),
        ("_usedindistributedinfobase", "pg_catalog", "bool", -1),
        ("_version", "pg_catalog", "int4", -1),
    ];

    /// Retained native PostgreSQL Config/CAS/Save/Params multipart layout.
    pub const POSTGRES_STORAGE_COLUMNS: &'static [(
        &'static str,
        &'static str,
        &'static str,
        i64,
    )] = &[
        ("filename", "public", "mvarchar", 128),
        ("creation", "pg_catalog", "timestamp", -1),
        ("modified", "pg_catalog", "timestamp", -1),
        ("attributes", "pg_catalog", "int4", -1),
        ("datasize", "pg_catalog", "int8", -1),
        ("binarydata", "pg_catalog", "bytea", -1),
        ("partno", "pg_catalog", "int4", -1),
    ];
}

pub struct ExtensionServiceIndex {
    pub name: &'static str,
    pub unique: bool,
    pub fields: &'static [(&'static str, u32)],
}

pub struct ExtensionServiceRole {
    pub logical: &'static str,
    pub physical: &'static str,
    pub indexes: &'static [ExtensionServiceIndex],
}

/// Complete independently retained service-index profiles, selected by full
/// descriptor matching rather than platform labels or application names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionServiceIndexProfile {
    Composite,
    Split,
}

const INFO_INDEX: &[ExtensionServiceIndex] = &[ExtensionServiceIndex {
    name: "_IDRREFIDX",
    unique: true,
    fields: &[("_IDRREF", 16)],
}];

impl ExtensionServiceIndexProfile {
    pub const ALL: [Self; 2] = [Self::Composite, Self::Split];

    pub fn roles(self) -> &'static [ExtensionServiceRole] {
        match self {
            Self::Composite => &[
                ExtensionServiceRole {
                    logical: "ExtensionsInfo",
                    physical: "_EXTENSIONSINFO",
                    indexes: INFO_INDEX,
                },
                ExtensionServiceRole {
                    logical: "ExtensionsInfoNGS",
                    physical: "_EXTENSIONSINFONGS",
                    indexes: INFO_INDEX,
                },
                ExtensionServiceRole {
                    logical: "ExtensionsRestruct",
                    physical: "_EXTENSIONSRESTRUCT",
                    indexes: &[ExtensionServiceIndex {
                        name: "_EXTENSIONSRE_EXTENSIONSRESTRUCTMAININDEX_BN",
                        unique: false,
                        fields: &[("_EXTDATAID", 16), ("_RESTRUCTDATATYPE", 0)],
                    }],
                },
                ExtensionServiceRole {
                    logical: "ExtensionsRestructNGS",
                    physical: "_EXTENSIONSRESTRUCTNGS",
                    indexes: &[ExtensionServiceIndex {
                        name: "_EXTENSIONSRE_EXTENSIONSRESTRUCTNGSMAININDEX_BN",
                        unique: false,
                        fields: &[("_EXTDATAID", 16), ("_RESTRUCTDATATYPE", 0)],
                    }],
                },
            ],
            Self::Split => &[
                ExtensionServiceRole {
                    logical: "ExtensionsInfo",
                    physical: "_EXTENSIONSINFO",
                    indexes: INFO_INDEX,
                },
                ExtensionServiceRole {
                    logical: "ExtensionsInfoNGS",
                    physical: "_EXTENSIONSINFONGS",
                    indexes: INFO_INDEX,
                },
                ExtensionServiceRole {
                    logical: "ExtensionsRestruct",
                    physical: "_EXTENSIONSRESTRUCT",
                    indexes: &[
                        ExtensionServiceIndex {
                            name: "_EXTENSIONSRESTRUCT_1",
                            unique: false,
                            fields: &[("_EXTDATAID", 16)],
                        },
                        ExtensionServiceIndex {
                            name: "_EXTENSIONSRESTRUCT_2",
                            unique: false,
                            fields: &[("_EXTDATAID", 16), ("_RESTRUCTDATATYPE", 0)],
                        },
                    ],
                },
                ExtensionServiceRole {
                    logical: "ExtensionsRestructNGS",
                    physical: "_EXTENSIONSRESTRUCTNGS",
                    indexes: &[
                        ExtensionServiceIndex {
                            name: "_EXTENSIONSRESTRUCTNGS_1",
                            unique: false,
                            fields: &[("_EXTDATAID", 16)],
                        },
                        ExtensionServiceIndex {
                            name: "_EXTENSIONSRESTRUCTNGS_2",
                            unique: false,
                            fields: &[("_EXTDATAID", 16), ("_RESTRUCTDATATYPE", 0)],
                        },
                    ],
                },
            ],
        }
    }
}

impl ExtensionRegistryLayout {
    /// Storage formats admitted by the two measured local update profiles.
    pub fn supports_property_update_manifest(format: u32) -> bool {
        ExtensionCreationProfile::from_storage_format(format).is_some()
    }
    pub const EMPTY_FILE_MASTER_NODE: &'static str = "0:00000000000000000000000000000000";
    pub fn file_number(name: &str, value: u32) -> bool {
        match name {
            "_EXTENSIONORDER" => value <= 999_999_999,
            "_EXTENSIONUSEPURPOSE" => Self::purpose_name(value).is_some(),
            "_EXTENSIONSCOPE" => Self::scope_name(value).is_some(),
            _ => false,
        }
    }
    pub fn purpose_name(value: u32) -> Option<&'static str> {
        match value {
            0 => Some("patch"),
            1 => Some("customization"),
            2 => Some("add-on"),
            _ => None,
        }
    }
    pub fn scope_name(value: u32) -> Option<&'static str> {
        match value {
            0 => Some("data-separation"),
            1 => Some("infobase"),
            _ => None,
        }
    }
    pub const MAGIC: [u8; 4] = [0x43, 0xc2, 0x9a, 0x14];
    pub const DIGEST_BYTES: usize = 20;
    pub const PREFIX_BYTES: usize = Self::MAGIC.len() + Self::DIGEST_BYTES;
    /// Big-endian prior native rowversion, preceding safe-mode in the body.
    pub const PRIOR_ROW_VERSION: std::ops::Range<usize> = 3..11;
    /// File physical row version consists of creation and current halves,
    /// each containing a little-endian records-object counter and ordinal.
    pub const FILE_VERSION_HALF_BYTES: usize = 8;
    pub const FILE_VERSION_COUNTER_BYTES: usize = 4;
    pub const BOOL_FALSE: u8 = 0x81;
    pub const BOOL_TRUE: u8 = 0x82;
    pub const SAFE_MODE: usize = 11;
    pub const SECURITY_PROFILE: usize = 12;
    pub const TRAILER_ACTIVE: usize = 0;
    pub const TRAILER_FLAG: usize = 1;
    pub const TRAILER_END: usize = 2;
    pub const UNSAFE_DISABLED_HEADER: [u8; 3] = [0xa1, 0x9a, 0x08];
    pub const UNSAFE_ENABLED_HEADER: [u8; 3] = [0xa2, 0x9a, 0x08];
    pub const COUNTED_STRING_HEADER_BYTES: usize = 2;
    pub const MIN_BODY_HEADER_BYTES: usize =
        Self::SECURITY_PROFILE + 1 + Self::COUNTED_STRING_HEADER_BYTES;
    pub const TRAILER_BYTES: usize = 3;
    pub const UTF16_MARKER: u8 = 0x97;
    pub const UTF8_MARKER: u8 = 0x9a;
    pub const EMPTY_STRING_MARKER: u8 = 0x81;
    /// Structural upper bound of the measured byte-counted strings, not a
    /// quota on the number of extensions or on their actual CAS contents.
    pub const MAX_ENVELOPE_BYTES: usize = Self::PREFIX_BYTES
        + Self::SECURITY_PROFILE
        + 2 * (Self::COUNTED_STRING_HEADER_BYTES + 2 * u8::MAX as usize)
        + Self::COUNTED_STRING_HEADER_BYTES
        + u8::MAX as usize
        + Self::TRAILER_BYTES;

    pub fn unsafe_action_protection(header: &[u8]) -> Option<bool> {
        if header == Self::UNSAFE_DISABLED_HEADER {
            Some(false)
        } else if header == Self::UNSAFE_ENABLED_HEADER {
            Some(true)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_independently_measured_security_headers_are_admitted() {
        assert_eq!(
            ExtensionRegistryLayout::unsafe_action_protection(&[0xa1, 0x9a, 8]),
            Some(false)
        );
        assert_eq!(
            ExtensionRegistryLayout::unsafe_action_protection(&[0xa2, 0x9a, 8]),
            Some(true)
        );
        for tag in [0, 0xa0, 0xa3, 0xff] {
            assert_eq!(
                ExtensionRegistryLayout::unsafe_action_protection(&[tag, 0x9a, 8]),
                None
            );
        }
        assert_eq!(
            ExtensionRegistryLayout::unsafe_action_protection(&[0xa2, 0x9a, 9]),
            None
        );
    }
}
