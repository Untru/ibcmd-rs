//! The unpublished flags framing a MOXCEL language descriptor collection.
//!
//! Fresh native configuration XML import on 8.3.27.2214 and 8.5.1.1529
//! clears both flags for absent, empty, single and multi-language records.
//! Historical stored bodies can use other flag values for the same public
//! settings. Their explicit compatibility writer and unchanged-language
//! partial updates must not discard those values.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MoxelLanguageWriteProfile {
    HistoricalStoredBody,
    ConfigurationXmlImport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MoxelLanguageFlags {
    pub leading: u8,
    pub trailing: u8,
}

impl MoxelLanguageWriteProfile {
    pub const fn flags(self, descriptor_count: usize) -> MoxelLanguageFlags {
        match self {
            Self::HistoricalStoredBody => MoxelLanguageFlags {
                leading: 1,
                trailing: if descriptor_count > 1 { 1 } else { 0 },
            },
            Self::ConfigurationXmlImport => MoxelLanguageFlags {
                leading: 0,
                trailing: 0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_xml_import_does_not_inherit_historical_stored_flags() {
        for count in [0, 1, 2, 64] {
            assert_eq!(
                MoxelLanguageWriteProfile::ConfigurationXmlImport.flags(count),
                MoxelLanguageFlags {
                    leading: 0,
                    trailing: 0
                }
            );
            assert_eq!(
                MoxelLanguageWriteProfile::HistoricalStoredBody.flags(count),
                MoxelLanguageFlags {
                    leading: 1,
                    trailing: u8::from(count > 1)
                }
            );
        }
    }
}
