//! Declarative command-interface standard-command and HTTP-service method tables.

/// Default standard command used to open a metadata object kind.
pub fn command_interface_standard_command(kind: &str) -> Option<&'static str> {
    match kind {
        "DataProcessor" | "Report" | "CommonForm" => Some("Open"),
        "AccountingRegister"
        | "AccumulationRegister"
        | "BusinessProcess"
        | "Catalog"
        | "ChartOfAccounts"
        | "ChartOfCalculationTypes"
        | "ChartOfCharacteristicTypes"
        | "Document"
        | "DocumentJournal"
        | "Enum"
        | "ExchangePlan"
        | "InformationRegister"
        | "Task" => Some("OpenList"),
        _ => None,
    }
}

/// Standard command name for a `(kind, code)` pair in a stored command interface.
pub fn command_interface_standard_command_for_code(kind: &str, code: &str) -> Option<&'static str> {
    match (code, kind) {
        ("0" | "100", "Constant") => Some("Open"),
        ("0" | "100", "CalculationRegister") => Some("OpenList"),
        ("0" | "100", _) => command_interface_standard_command(kind),
        (
            "1",
            "BusinessProcess"
            | "Catalog"
            | "ChartOfAccounts"
            | "Document"
            | "ExchangePlan"
            | "InformationRegister",
        ) => Some("Create"),
        ("1", "ChartOfCharacteristicTypes") => Some("CreateFolder"),
        ("2", "Catalog") => Some("CreateFolder"),
        ("2", "ChartOfCharacteristicTypes") => Some("Create"),
        _ => None,
    }
}

/// Closed platform `HTTPMethod` enum in ordinal order `(wire_code, xml_name)`.
pub const HTTP_SERVICE_METHODS: &[(&str, &str)] = &[
    ("0", "CONNECT"),
    ("1", "COPY"),
    ("2", "DELETE"),
    ("3", "GET"),
    ("4", "HEAD"),
    ("5", "LOCK"),
    ("6", "MERGE"),
    ("7", "MKCOL"),
    ("8", "MOVE"),
    ("9", "OPTIONS"),
    ("10", "PATCH"),
    ("11", "POST"),
    ("12", "PROPFIND"),
    ("13", "PROPPATCH"),
    ("14", "PUT"),
    ("15", "TRACE"),
    ("16", "UNLOCK"),
    ("1000", "Any"),
];

pub fn http_service_method_from_code(value: &str) -> Option<&'static str> {
    HTTP_SERVICE_METHODS
        .iter()
        .find_map(|(code, name)| (*code == value).then_some(*name))
}

pub fn canonical_http_service_method_name(value: &str) -> Option<&'static str> {
    HTTP_SERVICE_METHODS
        .iter()
        .find_map(|(_, name)| (*name == value).then_some(*name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_service_methods_round_trip() {
        assert_eq!(HTTP_SERVICE_METHODS.len(), 18);
        for &(code, name) in HTTP_SERVICE_METHODS {
            assert_eq!(http_service_method_from_code(code), Some(name));
            assert_eq!(canonical_http_service_method_name(name), Some(name));
        }
        assert_eq!(http_service_method_from_code("999"), None);
        assert_eq!(canonical_http_service_method_name("BOGUS"), None);
    }
}
