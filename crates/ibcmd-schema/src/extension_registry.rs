//! Independently measured File and SQL extension envelopes. Keep the former
//! narrow publication layout separate from the read-only inventory layout.

pub struct ExtensionRegistryLayout;
impl ExtensionRegistryLayout {
    pub const LEGACY_HEADER: [u8; 3] = [0xa1, 0x9a, 0x08];
    pub const CURRENT_HEADER: [u8; 3] = [0xa2, 0x9a, 0x08];
    pub const BODY_HEADER_BYTES: usize = 15;
    pub const METADATA_ENCODING: usize = 13;
    pub const METADATA_UNITS: usize = 14;
    pub const TRAILER_BYTES: usize = 3;
    pub const UTF16_MARKER: u8 = 0x97;
    pub const UTF8_MARKER: u8 = 0x9a;
    pub const EMPTY_STRING_MARKER: u8 = 0x81;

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
    /// each a little-endian records-object counter and ordinal.
    pub const FILE_VERSION_HALF_BYTES: usize = 8;
    pub const FILE_VERSION_COUNTER_BYTES: usize = 4;
    pub const BOOL_FALSE: u8 = 0x81;
    pub const BOOL_TRUE: u8 = 0x82;
    pub const SAFE_MODE: usize = 11;
    pub const SECURITY_PROFILE: usize = 12;
    pub const TRAILER_ACTIVE: usize = 0;
    pub const TRAILER_FLAG: usize = 1;
    pub const TRAILER_END: usize = 2;
    pub const UNSAFE_DISABLED_HEADER: [u8; 3] = Self::LEGACY_HEADER;
    pub const UNSAFE_ENABLED_HEADER: [u8; 3] = Self::CURRENT_HEADER;
    pub const COUNTED_STRING_HEADER_BYTES: usize = 2;
    pub const MIN_BODY_HEADER_BYTES: usize =
        Self::SECURITY_PROFILE + 1 + Self::COUNTED_STRING_HEADER_BYTES;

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

    pub fn accepts_sql_header(header: &[u8]) -> bool {
        header == Self::LEGACY_HEADER || header == Self::CURRENT_HEADER
    }
}

/// SQL column widths read from three existing native catalogs. `max_length`
/// is bytes for NVARCHAR: FileName256bytes=128UTF16, ExtName510bytes=255UTF16.
/// ExtensionZippedInfo is VARBINARY(MAX), not a 4000-byte field.
pub struct SqlExtensionStorageLayout;

impl SqlExtensionStorageLayout {
    /// Main-configuration service names are not extension logical content.
    /// Extension manifests are stored separately from their mapped content.
    pub const CONFIGINFO_LOGICAL_NAME: &'static str = "configinfo";
    const MAIN_SERVICE_LOGICAL_NAMES: &'static [&'static str] = &["root", "version", "versions"];

    /// Accepts a lower-case logical key in an existing extension archive.
    pub fn source_logical_name(key: &str) -> bool {
        !Self::MAIN_SERVICE_LOGICAL_NAMES.contains(&key)
    }

    /// Accepts a mapped content key, excluding the manifest itself.
    pub fn source_content_name(key: &str) -> bool {
        Self::source_logical_name(key) && key != Self::CONFIGINFO_LOGICAL_NAME
    }
    /// Exact persisted manifest profiles measured for ordinary local staging.
    pub const SOURCE_8327_FORMAT: u32 = 80_327;
    pub const SOURCE_851529_FORMAT: u32 = 80_501;
    pub const POSTGRES_STORED_MAIN_RELATIONS: &'static [&'static str] = &["config"];
    pub const POSTGRES_EFFECTIVE_MAIN_RELATIONS: &'static [&'static str] =
        &["config", "configsave"];
    pub const POSTGRES_REGISTRY_RELATIONS: &'static [&'static str] =
        &["_extensionsinfo", "_extensionsinfongs"];
    /// Fixed ordinary relation scope of a settled active CFE read.
    pub const POSTGRES_ACTIVE_RELATIONS: &'static [&'static str] = &[
        "config",
        "configsave",
        "configcas",
        "configcassave",
        "params",
        "dbschema",
        "schemastorage",
        "_extensionsinfo",
        "_extensionsinfongs",
        "_extensionsrestruct",
        "_extensionsrestructngs",
        "_yearoffset",
    ];
    pub const MSSQL_ACTIVE_RELATIONS: &'static [&'static str] = &[
        "Config",
        "ConfigSave",
        "ConfigCAS",
        "ConfigCASSave",
        "Params",
        "DBSchema",
        "SchemaStorage",
        "_ExtensionsInfo",
        "_ExtensionsInfoNGS",
        "_ExtensionsRestruct",
        "_ExtensionsRestructNGS",
    ];
    /// Existing stage and property update hold the native date-offset relation.
    pub const MSSQL_STAGE_RELATIONS: &'static [&'static str] = &[
        "Config",
        "ConfigSave",
        "ConfigCAS",
        "ConfigCASSave",
        "Params",
        "DBSchema",
        "SchemaStorage",
        "_ExtensionsInfo",
        "_ExtensionsInfoNGS",
        "_ExtensionsRestruct",
        "_ExtensionsRestructNGS",
        "_YearOffset",
    ];
    pub const MSSQL_PROPERTY_UPDATE_RELATIONS: &'static [&'static str] =
        Self::MSSQL_STAGE_RELATIONS;
    /// Measured Config-family multipart column layout, including CAS.
    pub const MSSQL_STORAGE_COLUMNS: &'static [(&'static str, &'static str, i64, i64, i64)] = &[
        ("FileName", "nvarchar", 256, 0, 0),
        ("Creation", "datetime2", 6, 19, 0),
        ("Modified", "datetime2", 6, 19, 0),
        ("Attributes", "smallint", 2, 5, 0),
        ("DataSize", "bigint", 8, 19, 0),
        ("BinaryData", "varbinary", -1, 0, 0),
        ("PartNo", "int", 4, 10, 0),
    ];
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
    pub const FILE_NAME_UTF16_UNITS: usize = 128;
    pub const EXTENSION_NAME_UTF16_UNITS: usize = 255;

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

    /// Whether a trailing column past [`Self::MSSQL_REGISTRY_COLUMNS`] in
    /// `_ExtensionsInfo` / `_ExtensionsInfoNGS` is a native 1C data-separation
    /// column (`_DataSeparationUse<digits>` binary(1) or `_Fld<digits>`).
    pub fn is_mssql_separator_column(
        name: &str,
        sql_type: &str,
        max_length: i64,
        precision: i64,
        scale: i64,
    ) -> bool {
        if let Some(digits) = name.strip_prefix("_DataSeparationUse") {
            return !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && sql_type == "binary"
                && max_length == 1
                && precision == 0
                && scale == 0;
        }
        if let Some(digits) = name.strip_prefix("_Fld") {
            return !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && matches!(
                    sql_type,
                    "numeric"
                        | "binary"
                        | "varbinary"
                        | "nvarchar"
                        | "nchar"
                        | "varchar"
                        | "char"
                        | "datetime2"
                        | "int"
                        | "bigint"
                        | "smallint"
                        | "tinyint"
                        | "bit"
                );
        }
        false
    }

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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_independently_measured_sql_headers_are_admitted() {
        assert!(ExtensionRegistryLayout::accepts_sql_header(&[
            0xa1, 0x9a, 8
        ]));
        assert!(ExtensionRegistryLayout::accepts_sql_header(&[
            0xa2, 0x9a, 8
        ]));
        for tag in [0, 0xa0, 0xa3, 0xff] {
            assert!(!ExtensionRegistryLayout::accepts_sql_header(&[
                tag, 0x9a, 8
            ]));
        }
        assert!(!ExtensionRegistryLayout::accepts_sql_header(&[
            0xa2, 0x9a, 9
        ]));
    }

    #[test]
    fn mssql_separator_columns_match_native_shapes_and_reject_unknowns() {
        assert!(SqlExtensionStorageLayout::is_mssql_separator_column(
            "_DataSeparationUse18450",
            "binary",
            1,
            0,
            0
        ));
        assert!(SqlExtensionStorageLayout::is_mssql_separator_column(
            "_Fld1092", "numeric", 5, 7, 0
        ));
        assert!(!SqlExtensionStorageLayout::is_mssql_separator_column(
            "_DataSeparationUse18450",
            "binary",
            2,
            0,
            0
        ));
        assert!(!SqlExtensionStorageLayout::is_mssql_separator_column(
            "_ExtraCol",
            "numeric",
            5,
            7,
            0
        ));
    }
}
