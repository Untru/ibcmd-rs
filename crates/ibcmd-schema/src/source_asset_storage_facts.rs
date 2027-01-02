//! Closed source-asset storage policies shared by physical decoders and writers.

/// Text-code admission is tied to the predefined source type. Numeric codes
/// and other owner families retain their spelling without catalog truncation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredefinedTextCodePolicy {
    Preserve,
    CatalogCodeLength,
}

impl PredefinedTextCodePolicy {
    pub fn for_source_type(xsi_type: &str) -> Self {
        match xsi_type {
            "CatalogPredefinedItems" => Self::CatalogCodeLength,
            _ => Self::Preserve,
        }
    }

    /// A zero or absent catalog length preserves the stored string. A positive
    /// length limits characters, rather than bytes, in every nested text code.
    pub fn maximum_text_code_length(self, declared_length: Option<usize>) -> Option<usize> {
        match self {
            Self::CatalogCodeLength => declared_length.filter(|length| *length > 0),
            Self::Preserve => None,
        }
    }
}

/// How column 6 of a chart of accounts predefined-item row stores extra
/// dimension types: `{"U"}` when the chart declares no `<ExtDimensionTypes>`,
/// or `{"#",<value-table-type>,<table-payload>}` when it declares one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredefinedExtDimensionStorage {
    Undefined,
    TypedValue,
}

impl PredefinedExtDimensionStorage {
    pub fn parse_tag(token: &str) -> Option<Self> {
        match token.trim() {
            r#""U""# => Some(Self::Undefined),
            r##""#""## => Some(Self::TypedValue),
            _ => None,
        }
    }
}

/// Full standalone content records in Designer XML 2.20 through 2.22.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StandaloneContentRevision {
    V2,
    V3,
}

impl StandaloneContentRevision {
    pub fn for_xml(version: &str) -> Option<Self> {
        match version {
            "2.20" | "2.21" => Some(Self::V2),
            "2.22" => Some(Self::V3),
            _ => None,
        }
    }
}

/// A PriorityItem stores a metadata UUID followed by the server code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StandalonePriority {
    MainServer,
    LocalServer,
}

impl StandalonePriority {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "1" => Some(Self::MainServer),
            "2" => Some(Self::LocalServer),
            _ => None,
        }
    }

    pub fn from_xml(value: &str) -> Option<Self> {
        match value {
            "MainServer" => Some(Self::MainServer),
            "LocalServer" => Some(Self::LocalServer),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::MainServer => "1",
            Self::LocalServer => "2",
        }
    }

    pub fn xml_line(self) -> &'static str {
        match self {
            Self::MainServer => "\t\t<Priority>MainServer</Priority>\r\n",
            Self::LocalServer => "\t\t<Priority>LocalServer</Priority>\r\n",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DataExchangeSettings {
    pub exchange_on_change_data: bool,
    pub exchange_period: u32,
    pub transaction_count: u32,
    pub inactive_nodes_cleanup_timeout: u32,
}

/// The platform supplies these values when the entire settings element
/// is absent, including on an empty standalone content document.
impl Default for DataExchangeSettings {
    fn default() -> Self {
        Self {
            exchange_on_change_data: true,
            exchange_period: 300,
            transaction_count: 1000,
            inactive_nodes_cleanup_timeout: 0,
        }
    }
}

impl DataExchangeSettings {
    pub fn to_xml(&self, escaped_plan: Option<&str>) -> String {
        let plan = escaped_plan.map_or_else(String::new, |name| {
            format!("\t\t<ExchangePlanUUID>{name}</ExchangePlanUUID>\r\n")
        });
        format!(
            "\t<DataExchangeSettings>\r\n{plan}\
\t\t<ExchangeOnChangeData>{}</ExchangeOnChangeData>\r\n\
\t\t<ExchangePeriod>{}</ExchangePeriod>\r\n\
\t\t<TransactionCount>{}</TransactionCount>\r\n\
\t\t<InactiveNodesCleanupTimeout>{}</InactiveNodesCleanupTimeout>\r\n\
\t</DataExchangeSettings>\r\n",
            self.exchange_on_change_data,
            self.exchange_period,
            self.transaction_count,
            self.inactive_nodes_cleanup_timeout
        )
    }
}

/// Formats one self-closed empty XML element line at `indent` tab stops.
pub fn empty_xml_element_line(indent: usize, element_name: &str) -> String {
    let tab = "\t".repeat(indent);
    format!("{tab}<{element_name}/>\r\n")
}

#[cfg(test)]
mod tests {
    use super::{PredefinedExtDimensionStorage, PredefinedTextCodePolicy, empty_xml_element_line};

    #[test]
    fn only_positive_catalog_string_code_length_admits_truncation() {
        let catalog = PredefinedTextCodePolicy::for_source_type("CatalogPredefinedItems");
        assert_eq!(catalog.maximum_text_code_length(None), None);
        assert_eq!(catalog.maximum_text_code_length(Some(0)), None);
        assert_eq!(catalog.maximum_text_code_length(Some(5)), Some(5));
        for source_type in ["ChartOfAccountsPredefinedItems", "unknown"] {
            let policy = PredefinedTextCodePolicy::for_source_type(source_type);
            assert_eq!(policy.maximum_text_code_length(Some(5)), None);
        }
    }

    #[test]
    fn predefined_ext_dimension_storage_tag_parses_undefined_and_typed_value() {
        assert_eq!(
            PredefinedExtDimensionStorage::parse_tag(r#""U""#),
            Some(PredefinedExtDimensionStorage::Undefined)
        );
        assert_eq!(
            PredefinedExtDimensionStorage::parse_tag(r##" "#" "##),
            Some(PredefinedExtDimensionStorage::TypedValue)
        );
        assert_eq!(PredefinedExtDimensionStorage::parse_tag(r#""S""#), None);
        assert_eq!(PredefinedExtDimensionStorage::parse_tag(""), None);
    }

    #[test]
    fn empty_xml_element_line_formats_tab_indented_self_closed_tag() {
        assert_eq!(
            empty_xml_element_line(2, "AccountingFlags"),
            "\t\t<AccountingFlags/>\r\n"
        );
        assert_eq!(empty_xml_element_line(0, "Order"), "<Order/>\r\n");
    }
}
