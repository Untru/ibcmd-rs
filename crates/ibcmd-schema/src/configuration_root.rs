//! Shared native Configuration XML child order. Binary section/class order is
//! independent. The existing vocabulary retains its relative order; empty
//! ExternalDataSource is witnessed immediately before IntegrationService on
//! native 8.3.27.2214 and 8.5.1.1529. Interface follows CommonPicture; native 8.5.1 puts Bot before PaletteColor.

/// Root-owned form family; its members have no subordinate form owner.
pub const COMMON_FORM_KIND: &str = "CommonForm";

/// DefaultLanguage reference within the Configuration properties tuple.
pub const DEFAULT_LANGUAGE_SLOT: usize = 10;

/// Detect a multi-supplier header even if the remaining records are unknown.
pub fn has_multiple_suppliers(fields: &[&str]) -> bool {
    matches!(fields, ["6", _, count, ..] if count.parse::<usize>().is_ok_and(|n| n > 1))
}

/// Supplier identities and quoted names in a flat version 6 distribution.
/// Each supplier header ends with the number of four-field item bindings
/// (EDT DistributionSupport, see the parent_distribution reader). Only
/// accept consecutive complete records. Do not search opaque data for IDs.
/// The caller must also match every supplier ID to a stored configuration.
pub fn distribution_suppliers<'a>(fields: &[&'a str]) -> Option<Vec<(&'a str, &'a str)>> {
    let ["6", "0" | "1", count, remaining @ ..] = fields else {
        return None;
    };
    let mut rest = remaining;
    let count = count.parse::<usize>().ok()?;
    let mut suppliers = Vec::new();
    let uuid = |id: &str| id.len() == 36 && uuid::Uuid::parse_str(id).is_ok();
    for _ in 0..count {
        let [
            id,
            "0" | "1",
            version,
            release,
            provider,
            name,
            items,
            tail @ ..,
        ] = rest
        else {
            return None;
        };
        if !uuid(id)
            || !uuid(version)
            || ![release, provider, name]
                .iter()
                .all(|field| field.starts_with('"') && field.ends_with('"'))
        {
            return None;
        }
        suppliers.push((*id, *name));
        rest = tail;
        for _ in 0..items.parse::<usize>().ok()? {
            let [
                "0" | "1" | "2",
                "-1" | "0" | "1" | "2",
                user,
                parent,
                tail @ ..,
            ] = rest
            else {
                return None;
            };
            if !uuid(user) || !uuid(parent) {
                return None;
            }
            rest = tail;
        }
    }
    // Trailing distribution flags do not supply names or file identities.
    rest.iter()
        .all(|field| matches!(*field, "0" | "1"))
        .then_some(suppliers)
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
    "PaletteColor",
    "Queue",
    "CommonCommand",
    "CommandGroup",
    "Constant",
    COMMON_FORM_KIND,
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

/// Interface mode stored by the V76 Configuration tuple in members 38/62.
/// Both coordinates matter: native 8.5.1.1529 stores Taxi as 3/3, whereas
/// BSP's Version8_5EnableTaxi stores 3/6. This is not a general enum ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V76InterfaceCompatibility {
    /// Legacy `0/0` pair stored in an 8.5-compatible tree and projected to
    /// XML 2.22 only; the legacy XML spelling has separate layout rules.
    Version8_2,
    Version8_2EnableTaxi,
    TaxiEnableVersion8_2,
    Taxi,
    TaxiEnableVersion8_5,
    Version8_5,
    Version8_5EnableTaxi,
}

impl V76InterfaceCompatibility {
    pub fn from_stored_codes(first: u8, second: u8) -> Option<Self> {
        match (first, second) {
            (0, 0) => Some(Self::Version8_2),
            (1, 1) => Some(Self::Version8_2EnableTaxi),
            (2, 2) => Some(Self::TaxiEnableVersion8_2),
            (3, 3) => Some(Self::Taxi),
            (3, 4) => Some(Self::TaxiEnableVersion8_5),
            (3, 5) => Some(Self::Version8_5),
            (3, 6) => Some(Self::Version8_5EnableTaxi),
            _ => None,
        }
    }

    pub fn from_xml_name(name: &str) -> Option<Self> {
        match name {
            "Version8_2" => Some(Self::Version8_2),
            "Taxi" => Some(Self::Taxi),
            "Version8_2EnableTaxi" => Some(Self::Version8_2EnableTaxi),
            "TaxiEnableVersion8_2" => Some(Self::TaxiEnableVersion8_2),
            "TaxiEnableVersion8_5" => Some(Self::TaxiEnableVersion8_5),
            "Version8_5" => Some(Self::Version8_5),
            "Version8_5EnableTaxi" => Some(Self::Version8_5EnableTaxi),
            _ => None,
        }
    }

    pub fn xml_name(self) -> &'static str {
        match self {
            Self::Version8_2 => "Version8_2",
            Self::Version8_2EnableTaxi => "Version8_2EnableTaxi",
            Self::Taxi => "Taxi",
            Self::TaxiEnableVersion8_5 => "TaxiEnableVersion8_5",
            Self::Version8_5EnableTaxi => "Version8_5EnableTaxi",
            Self::TaxiEnableVersion8_2 => "TaxiEnableVersion8_2",
            Self::Version8_5 => "Version8_5",
        }
    }

    /// The 8.5 interface lexeme was added in XML 2.21. Common Taxi modes
    /// retain the existing earlier-edition vocabulary. Both the paired `0/0`
    /// form and the independent single-coordinate V68 `Version8_2` spelling
    /// are admitted in the supported editions.
    pub fn supports_xml_dialect(self, dialect: &str) -> bool {
        match self {
            Self::Version8_2
            | Self::Version8_2EnableTaxi
            | Self::Taxi
            | Self::TaxiEnableVersion8_2 => true,
            Self::Version8_5 | Self::Version8_5EnableTaxi | Self::TaxiEnableVersion8_5 => {
                matches!(dialect, "2.21" | "2.22")
            }
        }
    }

    /// The V68 layout stores the mode as one coordinate, so its legacy
    /// spellings, including `Version8_2EnableTaxi`, are independent of the
    /// paired V76/V79 projection. The 8.5-only modes require the paired
    /// layout.
    pub fn supports_single_coordinate_xml_dialect(self, dialect: &str) -> bool {
        matches!(dialect, "2.20" | "2.21" | "2.22")
            && !matches!(
                self,
                Self::Version8_5 | Self::Version8_5EnableTaxi | Self::TaxiEnableVersion8_5
            )
    }

    pub fn stored_codes(self) -> (u8, u8) {
        match self {
            Self::Version8_2 => (0, 0),
            Self::Version8_2EnableTaxi => (1, 1),
            Self::Taxi => (3, 3),
            Self::TaxiEnableVersion8_5 => (3, 4),
            Self::Version8_5 => (3, 5),
            Self::Version8_5EnableTaxi => (3, 6),
            Self::TaxiEnableVersion8_2 => (2, 2),
        }
    }
}

/// Measured extension root envelope and properties layouts. These coordinates
/// belong to the native schema, independently of XML 2.20/2.21 selection.
pub struct ExtensionRootVersionLayout;

impl ExtensionRootVersionLayout {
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
    pub const HEADER: usize = 1;
    pub const HEADER_SYNONYM: usize = 3;
    pub const HEADER_COMMENT: usize = 4;
    pub const DETAILED_INFORMATION: usize = 4;
    pub const BRIEF_INFORMATION: usize = 5;
    pub const VERSION: usize = 15;
    pub const DEFAULT_ROLES: usize = 39;

    /// V79 adds one collection to V76 and four fields to its properties.
    /// The discriminator is not a member count.
    pub fn accepts(
        payload_fields: usize,
        members: &str,
        properties_fields: usize,
        tag: &str,
    ) -> bool {
        matches!(
            (payload_fields, members, properties_fields, tag),
            (28, "25", 61, "68") | (29, "26", 77, "76") | (30, "27", 81, "79")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v76_interface_pairs_have_exact_independent_inverses() {
        for (a, b, name) in [
            (1, 1, "Version8_2EnableTaxi"),
            (2, 2, "TaxiEnableVersion8_2"),
            (3, 3, "Taxi"),
            (3, 4, "TaxiEnableVersion8_5"),
            (3, 5, "Version8_5"),
            (3, 6, "Version8_5EnableTaxi"),
        ] {
            let mode = V76InterfaceCompatibility::from_stored_codes(a, b).unwrap();
            assert_eq!(mode.xml_name(), name);
            assert_eq!(mode.stored_codes(), (a, b));
            assert!(mode.supports_xml_dialect("2.21"));
            assert_eq!(mode.supports_xml_dialect("2.20"), b <= 3);
            assert_eq!(mode.supports_xml_dialect("2.17"), b <= 3);
            assert_eq!(V76InterfaceCompatibility::from_xml_name(name), Some(mode));
        }
        let legacy = V76InterfaceCompatibility::from_stored_codes(0, 0).unwrap();
        assert_eq!(legacy, V76InterfaceCompatibility::Version8_2);
        assert_eq!(legacy.xml_name(), "Version8_2");
        assert_eq!(legacy.stored_codes(), (0, 0));
        assert!(legacy.supports_xml_dialect("2.22"));
        assert!(legacy.supports_xml_dialect("2.21"));
        assert!(legacy.supports_single_coordinate_xml_dialect("2.20"));
        assert!(legacy.supports_single_coordinate_xml_dialect("2.21"));
        assert!(legacy.supports_single_coordinate_xml_dialect("2.22"));
        for enable_taxi in [
            V76InterfaceCompatibility::Version8_2EnableTaxi,
            V76InterfaceCompatibility::from_stored_codes(1, 1).unwrap(),
        ] {
            assert_eq!(
                enable_taxi,
                V76InterfaceCompatibility::from_xml_name("Version8_2EnableTaxi").unwrap()
            );
            assert!(enable_taxi.supports_xml_dialect("2.20"));
            assert!(enable_taxi.supports_xml_dialect("2.21"));
            assert!(enable_taxi.supports_xml_dialect("2.22"));
            assert!(enable_taxi.supports_single_coordinate_xml_dialect("2.20"));
            assert!(enable_taxi.supports_single_coordinate_xml_dialect("2.21"));
            assert!(enable_taxi.supports_single_coordinate_xml_dialect("2.22"));
        }
        // The legacy spelling is admitted by the compatibility-aware layout
        // rules and by the independent single-coordinate V68 form.
        assert_eq!(
            V76InterfaceCompatibility::from_xml_name("Version8_2"),
            Some(legacy)
        );
        for a in 0..=9 {
            for b in 0..=9 {
                if !matches!(
                    (a, b),
                    (0, 0) | (1, 1) | (2, 2) | (3, 3) | (3, 4) | (3, 5) | (3, 6)
                ) {
                    assert_eq!(V76InterfaceCompatibility::from_stored_codes(a, b), None);
                }
            }
        }
        for name in ["Taxi ", "taxi", ""] {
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
        assert_eq!(current.len(), prior.len() + 3);
        assert_eq!(
            current
                .iter()
                .copied()
                .filter(|kind| *kind != crate::external_data_source::KIND
                    && *kind != crate::interface::InterfaceLayout::KIND
                    && *kind != "PaletteColor"
                    && *kind != "Queue")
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
        assert_eq!(current[bot + 2], "Queue");
        assert_eq!(child_xml_kind("Unproved435"), None);
        assert_eq!(child_xml_kind("externaldatasource"), None);
    }
}
