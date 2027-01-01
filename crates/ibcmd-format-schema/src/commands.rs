//! Declarative command-interface standard-command and HTTP-service method tables.

/// A stored command UUID or the default standard command of its owner.
pub const COMMAND_INTERFACE_UUID_CODE: &str = "0";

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
///
/// A chart of calculation types is not hierarchical (its metadata carries no
/// `Hierarchical` property, unlike `ChartOfCharacteristicTypes`), so its
/// standard commands are the flat `OpenList`/`Create` pair the catalogs and
/// documents carry: `Create` is ordinal 1. The ЗУП 3.1 subsystem command
/// interfaces name `ChartOfCalculationTypes.<chart>.StandardCommand.Create`
/// beside `OpenList`.
pub fn command_interface_standard_command_for_code(kind: &str, code: &str) -> Option<&'static str> {
    match (code, kind) {
        (COMMAND_INTERFACE_UUID_CODE | "100", "Constant") => Some("Open"),
        (COMMAND_INTERFACE_UUID_CODE | "100", "CalculationRegister") => Some("OpenList"),
        (COMMAND_INTERFACE_UUID_CODE | "100", _) => command_interface_standard_command(kind),
        (
            "1",
            "BusinessProcess"
            | "Catalog"
            | "ChartOfAccounts"
            | "ChartOfCalculationTypes"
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

pub fn http_service_method_from_code(value: &str) -> Option<&'static str> {
    crate::http_service::HTTP_METHOD_VALUES
        .from_brace(value)?
        .xml
}

pub fn canonical_http_service_method_name(value: &str) -> Option<&'static str> {
    crate::http_service::HTTP_METHOD_VALUES
        .from_xml(Some(value))?
        .xml
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed platform `HTTPMethod` enum in ordinal order `(wire_code, xml_name)`.
    const HTTP_SERVICE_METHODS: &[(&str, &str)] = &[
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

    #[test]
    fn http_service_methods_round_trip() {
        assert_eq!(
            crate::http_service::HTTP_METHOD_VALUES.entries.len(),
            HTTP_SERVICE_METHODS.len()
        );
        for &(code, name) in HTTP_SERVICE_METHODS {
            assert_eq!(http_service_method_from_code(code), Some(name));
            assert_eq!(canonical_http_service_method_name(name), Some(name));
        }
        assert_eq!(http_service_method_from_code("999"), None);
        assert_eq!(canonical_http_service_method_name("BOGUS"), None);
    }

    #[test]
    fn non_hierarchical_chart_standard_commands_are_open_list_and_create() {
        assert_eq!(
            command_interface_standard_command("ChartOfCalculationTypes"),
            Some("OpenList")
        );
        for code in ["0", "100"] {
            assert_eq!(
                command_interface_standard_command_for_code("ChartOfCalculationTypes", code),
                Some("OpenList")
            );
        }
        assert_eq!(
            command_interface_standard_command_for_code("ChartOfCalculationTypes", "1"),
            Some("Create")
        );
        // Nothing else is a measured ChartOfCalculationTypes command.
        assert_eq!(
            command_interface_standard_command_for_code("ChartOfCalculationTypes", "2"),
            None
        );
        assert_eq!(
            command_interface_standard_command_for_code("ChartOfCalculationTypes", "3"),
            None
        );
    }
}
