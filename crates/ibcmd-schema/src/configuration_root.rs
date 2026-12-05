//! Shared native Configuration XML child order. Binary section/class order is
//! independent. The existing vocabulary retains its relative order; empty
//! ExternalDataSource is witnessed immediately before IntegrationService on
//! native 8.3.27.2214 and 8.5.1.1529. Interface follows CommonPicture; native 8.5.1 puts Bot before PaletteColor.

/// The measured DefaultLanguage reference within the Configuration properties tuple.
pub const DEFAULT_LANGUAGE_SLOT: usize = 10;

/// V76-only configuration root membership for palette colors.
pub const PALETTE_COLOR_KIND: &str = "PaletteColor";
pub const PALETTE_COLOR_FOLDER: &str = "PaletteColors";

/// The measured ordered default-Role references in V67/V68/V76. The
/// first UUID repeats the first list member (or nil for an empty list).
pub struct ConfigurationDefaultRolesLayout;

impl ConfigurationDefaultRolesLayout {
    pub const SOURCE_PROPERTY: &'static str = "DefaultRoles";
    pub const SOURCE_ITEM: &'static str = "Item";
    pub const SOURCE_REFERENCE_TYPE: &'static str = "xr:MDObjectRef";
    pub const KIND: &'static str = "Role";
    pub const FOLDER: &'static str = "Roles";
    pub const REFERENCE_PREFIX: &'static str = "Role.";
    pub const FIRST_ROLE: usize = 12;
    pub const REFERENCES: usize = 39;
    pub const LIST_TAG: &'static str = "0";
    pub const REFERENCE_MARKER: &'static str = "#";
    pub const REFERENCE_CLASS_ID: &'static str = "157fa490-4ce9-11d4-9415-008048da11f9";
    pub const TARGET_TAG: &'static str = "1";
}

/// Text properties common to the measured native Configuration tuples. The
/// detailed/brief order is the physical order, not their Designer XML order.
/// The native reader/writer independently witness these coordinates on
/// layouts 67, 68 and 76; do not assign them to an unknown arity.
pub struct ConfigurationTextPropertiesLayout;

impl ConfigurationTextPropertiesLayout {
    pub const KIND: &'static str = "Configuration";
    /// Qualified spelling used by readable metadata-object references to the root.
    pub const READABLE_REFERENCE_PREFIX: &'static str = "Configuration.";
    pub const SOURCE_PROPERTIES: &'static str = "Properties";
    pub const SOURCE_VERSION: &'static str = "Version";
    pub const LOCALIZED_ITEM: &'static str = "item";
    pub const LOCALIZED_LANGUAGE: &'static str = "lang";
    pub const LOCALIZED_CONTENT: &'static str = "content";
    pub const PROPERTIES_PATH: [usize; 3] = [3, 1, 1];
    pub const PROPERTIES_CLASS_PATH: [usize; 2] = [3, 0];
    pub const PROPERTIES_CLASS_ID: &'static str =
        crate::metadata_record_upgrades::ConfigurationRecordLayout::PROPERTIES_CLASS_ID;
    pub const VENDOR: usize = 14;
    pub const VERSION: usize = 15;
    pub const UPDATE_CATALOG_ADDRESS: usize = 16;
    pub const SCALARS: [(&'static str, usize); 3] = [
        ("Vendor", Self::VENDOR),
        (Self::SOURCE_VERSION, Self::VERSION),
        ("UpdateCatalogAddress", Self::UPDATE_CATALOG_ADDRESS),
    ];
    pub const DETAILED_INFORMATION: usize = 4;
    pub const BRIEF_INFORMATION: usize = 5;
    pub const COPYRIGHT: usize = 6;
    pub const VENDOR_INFORMATION_ADDRESS: usize = 7;
    pub const CONFIGURATION_INFORMATION_ADDRESS: usize = 8;
    pub const LOCALIZED: [(&'static str, usize); 5] = [
        ("DetailedInformation", Self::DETAILED_INFORMATION),
        ("BriefInformation", Self::BRIEF_INFORMATION),
        ("Copyright", Self::COPYRIGHT),
        ("VendorInformationAddress", Self::VENDOR_INFORMATION_ADDRESS),
        (
            "ConfigurationInformationAddress",
            Self::CONFIGURATION_INFORMATION_ADDRESS,
        ),
    ];

    pub fn accepts(tag: &str, fields: usize) -> bool {
        matches!((tag, fields), ("67", 60) | ("68", 61) | ("76", 77))
    }

    /// The earlier header/Version patch also admitted the legacy V63 tag.
    pub fn accepts_version_tag(tag: &str) -> bool {
        matches!(tag, "63" | "67" | "68" | "76")
    }
}

const CHILD_XML_ORDER: &[&str] = &[
    "Language",
    "Subsystem",
    "StyleItem",
    "Style",
    "CommonPicture",
    crate::interface::InterfaceLayout::KIND,
    "SessionParameter",
    "Role",
    "CommonTemplate",
    "FilterCriterion",
    "CommonModule",
    "CommonAttribute",
    "ExchangePlan",
    "XDTOPackage",
    "WebService",
    "HTTPService",
    "WSReference",
    crate::websocket_client::WebSocketClientLayout::KIND,
    "EventSubscription",
    "ScheduledJob",
    "SettingsStorage",
    "FunctionalOption",
    "FunctionalOptionsParameter",
    "DefinedType",
    "Bot",
    PALETTE_COLOR_KIND,
    "CommonCommand",
    "CommandGroup",
    "Constant",
    "CommonForm",
    "Catalog",
    "Document",
    "DocumentNumerator",
    "Sequence",
    "DocumentJournal",
    "Enum",
    "Report",
    "DataProcessor",
    "InformationRegister",
    "AccumulationRegister",
    "ChartOfCharacteristicTypes",
    "ChartOfAccounts",
    "AccountingRegister",
    "ChartOfCalculationTypes",
    "CalculationRegister",
    "BusinessProcess",
    "Task",
    crate::external_data_source::KIND,
    "IntegrationService",
];

/// Known top-level kinds in native XML emission order; not an object-count cap.
pub fn child_xml_order() -> &'static [&'static str] {
    CHILD_XML_ORDER
}

/// Rank and canonical XML element name, refusing unmeasured kinds.
pub fn child_xml_kind(kind: &str) -> Option<(usize, &'static str)> {
    child_xml_order()
        .iter()
        .enumerate()
        .find(|(_, candidate)| **candidate == kind)
        .map(|(rank, kind)| (rank, *kind))
}

/// Unsigned footer of an ordinary Configuration descriptor. The compiled
/// bare form carries an empty pair of strings. Both native import profiles
/// can attach the same empty pair and a volatile signed 32-bit stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsignedConfigurationFooter {
    Bare,
    Stamped,
}

impl UnsignedConfigurationFooter {
    pub const BARE_TAG: &str = "0";
    pub const STAMPED_TAG: &str = "1";

    /// After the structural reader has verified the exact list shapes and
    /// two empty quoted strings, classify their header and optional stamp.
    pub fn from_parts(tag: &str, stamp: Option<&str>) -> Option<Self> {
        match (tag, stamp) {
            (Self::BARE_TAG, None) => Some(Self::Bare),
            (Self::STAMPED_TAG, Some(stamp)) => stamp
                .parse::<i32>()
                .ok()
                .filter(|value| value.to_string() == stamp)
                .map(|_| Self::Stamped),
            _ => None,
        }
    }
}

/// Interface mode stored by the V76 Configuration tuple in members 38/62.
/// Both coordinates matter: native 8.5.1.1529 stores Taxi as 3/3, whereas
/// BSP's Version8_5EnableTaxi stores 3/6. This is not a general enum ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V76InterfaceCompatibility {
    Taxi,
    Version8_5EnableTaxi,
    TaxiEnableVersion8_5,
    TaxiEnableVersion8_2,
}

impl V76InterfaceCompatibility {
    pub fn from_stored_codes(first: u8, second: u8) -> Option<Self> {
        match (first, second) {
            (3, 3) => Some(Self::Taxi),
            (3, 4) => Some(Self::TaxiEnableVersion8_5),
            (3, 6) => Some(Self::Version8_5EnableTaxi),
            (2, 2) => Some(Self::TaxiEnableVersion8_2),
            _ => None,
        }
    }

    pub fn from_xml_name(name: &str) -> Option<Self> {
        match name {
            "Taxi" => Some(Self::Taxi),
            "TaxiEnableVersion8_5" => Some(Self::TaxiEnableVersion8_5),
            "Version8_5EnableTaxi" => Some(Self::Version8_5EnableTaxi),
            "TaxiEnableVersion8_2" => Some(Self::TaxiEnableVersion8_2),
            _ => None,
        }
    }

    pub fn xml_name(self) -> &'static str {
        match self {
            Self::Taxi => "Taxi",
            Self::TaxiEnableVersion8_5 => "TaxiEnableVersion8_5",
            Self::Version8_5EnableTaxi => "Version8_5EnableTaxi",
            Self::TaxiEnableVersion8_2 => "TaxiEnableVersion8_2",
        }
    }

    /// The 8.5 interface lexeme was added in XML 2.21. Common Taxi modes
    /// retain the existing earlier-edition vocabulary.
    pub fn supports_xml_dialect(self, dialect: &str) -> bool {
        matches!(self, Self::Taxi | Self::TaxiEnableVersion8_2) || dialect == "2.21"
    }

    pub fn stored_codes(self) -> (u8, u8) {
        match self {
            Self::Taxi => (3, 3),
            Self::TaxiEnableVersion8_5 => (3, 4),
            Self::Version8_5EnableTaxi => (3, 6),
            Self::TaxiEnableVersion8_2 => (2, 2),
        }
    }
}

/// Measured extension root envelope and properties layouts. These coordinates
/// belong to the native schema, independently of XML 2.20/2.21 selection.
pub struct ExtensionRootVersionLayout;

impl ExtensionRootVersionLayout {
    pub const ROOT_IDENTITY_FIELDS: usize = 1;
    pub const ROOT_IDENTITY_UUID: usize = 0;
    pub fn envelope_fields(tag: &str, sections: usize, fields: usize) -> bool {
        tag == "2" && sections > 0 && sections.checked_add(4) == Some(fields)
    }
    pub const ROOT_FIELDS: usize = 11;
    pub const ROOT_TAG: usize = 0;
    pub const ROOT_IDENTITY: usize = 1;
    pub const ROOT_SECTIONS: usize = 2;
    pub const ROOT_PROPERTIES_SECTION: usize = 3;
    pub const SECTION_FIELDS: usize = 2;
    pub const SECTION_CLASS: usize = 0;
    pub const SECTION_PAYLOAD: usize = 1;
    pub const PAYLOAD_TAG: usize = 0;
    pub const PAYLOAD_PROPERTIES: usize = 1;
    pub const PAYLOAD_MEMBERS: usize = 2;
    pub const PROPERTIES_TAG: usize = 0;
    pub const VERSION: usize = 15;

    /// The complete V68 legacy tuple and the native V76 8.5 tuple are
    /// independently witnessed. The discriminator is not a member count.
    pub fn accepts(
        payload_fields: usize,
        members: &str,
        properties_fields: usize,
        tag: &str,
    ) -> bool {
        matches!(
            (payload_fields, members, properties_fields, tag),
            (28, "25", 61, "68") | (29, "26", 77, "76")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_text_coordinates_require_a_measured_tuple() {
        use ConfigurationTextPropertiesLayout as Layout;
        assert!(Layout::accepts("67", 60));
        assert!(Layout::accepts("68", 61));
        assert!(Layout::accepts("76", 77));
        assert!(!Layout::accepts("68", 60));
        assert!(!Layout::accepts("63", 61));
        assert_eq!(Layout::LOCALIZED.map(|(_, slot)| slot), [4, 5, 6, 7, 8]);
    }

    #[test]
    fn v76_interface_pairs_have_exact_independent_inverses() {
        for (a, b, name) in [
            (3, 3, "Taxi"),
            (3, 6, "Version8_5EnableTaxi"),
            (3, 4, "TaxiEnableVersion8_5"),
            (2, 2, "TaxiEnableVersion8_2"),
        ] {
            let mode = V76InterfaceCompatibility::from_stored_codes(a, b).unwrap();
            assert_eq!(mode.xml_name(), name);
            assert_eq!(mode.stored_codes(), (a, b));
            assert!(mode.supports_xml_dialect("2.21"));
            assert_eq!(mode.supports_xml_dialect("2.20"), b <= 3);
            assert_eq!(mode.supports_xml_dialect("2.17"), b <= 3);
            assert_eq!(V76InterfaceCompatibility::from_xml_name(name), Some(mode));
        }
        for a in 0..=9 {
            for b in 0..=9 {
                if !matches!((a, b), (3, 3) | (3, 4) | (3, 6) | (2, 2)) {
                    assert_eq!(V76InterfaceCompatibility::from_stored_codes(a, b), None);
                }
            }
        }
        for name in ["Version8_2", "Version8_5", "Taxi ", "taxi", ""] {
            assert_eq!(V76InterfaceCompatibility::from_xml_name(name), None);
        }
    }

    #[test]
    fn measured_root_order_preserves_the_remaining_vocabulary() {
        // Literal predecessor XML vocabulary is a regression oracle only.
        let prior = [
            "Language",
            "Subsystem",
            "StyleItem",
            "Style",
            "CommonPicture",
            "SessionParameter",
            "Role",
            "CommonTemplate",
            "FilterCriterion",
            "CommonModule",
            "CommonAttribute",
            "ExchangePlan",
            "XDTOPackage",
            "WebService",
            "HTTPService",
            "WSReference",
            crate::websocket_client::WebSocketClientLayout::KIND,
            "EventSubscription",
            "ScheduledJob",
            "SettingsStorage",
            "FunctionalOption",
            "FunctionalOptionsParameter",
            "DefinedType",
            "PaletteColor",
            "Bot",
            "CommonCommand",
            "CommandGroup",
            "Constant",
            "CommonForm",
            "Catalog",
            "Document",
            "DocumentNumerator",
            "Sequence",
            "DocumentJournal",
            "Enum",
            "Report",
            "DataProcessor",
            "InformationRegister",
            "AccumulationRegister",
            "ChartOfCharacteristicTypes",
            "ChartOfAccounts",
            "AccountingRegister",
            "ChartOfCalculationTypes",
            "CalculationRegister",
            "BusinessProcess",
            "Task",
            "IntegrationService",
        ];
        let current = child_xml_order();
        assert_eq!(current.len(), prior.len() + 2);
        assert_eq!(
            current
                .iter()
                .copied()
                .filter(|kind| *kind != crate::external_data_source::KIND
                    && *kind != crate::interface::InterfaceLayout::KIND
                    && *kind != "PaletteColor")
                .collect::<Vec<_>>(),
            prior
                .into_iter()
                .filter(|kind| *kind != "PaletteColor")
                .collect::<Vec<_>>()
        );
        assert_eq!(
            current
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            current.len()
        );
        let (eds, name) = child_xml_kind(crate::external_data_source::KIND).unwrap();
        assert_eq!(name, crate::external_data_source::KIND);
        assert_eq!(current[eds + 1], "IntegrationService");
        let (ws, _) = child_xml_kind(crate::websocket_client::WebSocketClientLayout::KIND).unwrap();
        assert_eq!(current[ws - 1], "WSReference");
        assert_eq!(current[ws + 1], "EventSubscription");
        let (interface, _) = child_xml_kind("Interface").unwrap();
        assert_eq!(current[interface - 1], "CommonPicture");
        assert_eq!(current[interface + 1], "SessionParameter");
        let (bot, _) = child_xml_kind("Bot").unwrap();
        assert_eq!(current[bot + 1], "PaletteColor");
        assert_eq!(child_xml_kind("Unproved435"), None);
        assert_eq!(child_xml_kind("externaldatasource"), None);
    }
}
