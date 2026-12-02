//! Independently measured SQL extension envelopes. The legacy header is
//! witnessed on 8.3.27; exact 8.5.1.1150 also creates the current header.

pub struct ExtensionRegistryLayout;

/// SQL column widths read from three existing native catalogs. `max_length`
/// is bytes for NVARCHAR: FileName256bytes=128UTF16, ExtName510bytes=255UTF16.
/// ExtensionZippedInfo is VARBINARY(MAX), not a 4000-byte field.
pub struct SqlExtensionStorageLayout;

impl SqlExtensionStorageLayout {
    pub const FILE_NAME_UTF16_UNITS: usize = 128;
    pub const EXTENSION_NAME_UTF16_UNITS: usize = 255;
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
    pub const EMPTY_FILE_MASTER_NODE: &'static str = "0:00000000000000000000000000000000";
    pub fn file_number(name: &str, value: u32) -> bool {
        match name {
            "_EXTENSIONORDER" => value <= 999_999_999,
            "_EXTENSIONUSEPURPOSE" => value <= 2,
            "_EXTENSIONSCOPE" => value <= 1,
            _ => false,
        }
    }
    pub const MAGIC: [u8; 4] = [0x43, 0xc2, 0x9a, 0x14];
    pub const DIGEST_BYTES: usize = 20;
    pub const PREFIX_BYTES: usize = Self::MAGIC.len() + Self::DIGEST_BYTES;
    pub const SAFE_MODE: usize = 11;
    pub const UNSAFE_ACTION_PROTECTION: usize = 12;
    pub const TRAILER_ACTIVE: usize = 0;
    pub const TRAILER_FLAG: usize = 1;
    pub const TRAILER_END: usize = 2;
    pub const LEGACY_HEADER: [u8; 3] = [0xa1, 0x9a, 0x08];
    pub const CURRENT_HEADER: [u8; 3] = [0xa2, 0x9a, 0x08];
    pub const BODY_HEADER_BYTES: usize = 15;
    pub const METADATA_ENCODING: usize = 13;
    pub const METADATA_UNITS: usize = 14;
    pub const TRAILER_BYTES: usize = 3;
    pub const UTF16_MARKER: u8 = 0x97;
    pub const UTF8_MARKER: u8 = 0x9a;
    pub const EMPTY_STRING_MARKER: u8 = 0x81;

    pub fn accepts_sql_header(header: &[u8]) -> bool {
        header == Self::LEGACY_HEADER || header == Self::CURRENT_HEADER
    }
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
}
