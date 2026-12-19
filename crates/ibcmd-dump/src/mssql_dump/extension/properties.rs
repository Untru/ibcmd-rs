//! Re-exports the single bidirectional adopted-object property registry from
//! `ibcmd-format-schema::extension_properties`.

#[doc(hidden)]
pub use ibcmd_format_schema::extension_properties::guid_for;
pub(crate) use ibcmd_format_schema::extension_properties::{
    Meaning, allows_uncontrolled_property, always_printed_states, is_type_property, meaning,
    suppresses_empty_extended_state,
};

#[cfg(test)]
mod tests {
    use ibcmd_schema::extension_schema::ExtensionControlledFormPropertyIds;

    use super::*;

    #[test]
    fn schema_constants_match_format_schema_table() {
        assert_eq!(
            meaning(
                "Configuration",
                ibcmd_schema::EXTENSION_DEFAULT_SEARCH_FORM_PROPERTY
            ),
            Some(Meaning::Property("DefaultSearchForm"))
        );
        assert_eq!(
            meaning(
                "Configuration",
                ibcmd_schema::EXTENSION_DEFAULT_STYLE_PROPERTY
            ),
            Some(Meaning::Property("DefaultStyle"))
        );
        assert_eq!(
            meaning(
                "Constant",
                ExtensionControlledFormPropertyIds::CONSTANT_DEFAULT_FORM
            ),
            Some(Meaning::PropertyWithState("DefaultForm"))
        );
        assert_eq!(
            meaning(
                "InformationRegister",
                ExtensionControlledFormPropertyIds::INFORMATION_REGISTER_DEFAULT_LIST_FORM
            ),
            Some(Meaning::PropertyWithState("DefaultListForm"))
        );
    }

    #[test]
    fn adopted_default_form_properties_have_class_specific_bidirectional_ids() {
        for (kind, property, id, other) in [
            (
                "Constant",
                "DefaultForm",
                "3e8c558e-64b4-405d-8ad3-7faf63b866ba",
                "InformationRegister",
            ),
            (
                "InformationRegister",
                "DefaultListForm",
                "b69601f5-4cf6-11d4-9415-008048da11f9",
                "Constant",
            ),
        ] {
            assert_eq!(
                meaning(kind, id),
                Some(Meaning::PropertyWithState(property))
            );
            assert_eq!(guid_for(kind, property), Some(id));
            assert_eq!(meaning(other, id), None);
            assert_eq!(guid_for(other, property), None);
        }
    }

    #[test]
    fn known_ids_resolve_by_element() {
        assert_eq!(
            meaning("Language", "4b2a2bcf-a845-41ba-a03d-05b09a2c6c11"),
            Some(Meaning::Property("LanguageCode"))
        );
        assert_eq!(
            meaning("Attribute", "b1053250-abe6-11d4-9434-004095e12fc7"),
            Some(Meaning::Multi("Type"))
        );
        assert_eq!(
            meaning("Catalog", "9595ddd6-e72c-47ad-a156-672db811628c"),
            Some(Meaning::ExtendedObject)
        );
        assert_eq!(
            meaning("Language", "37f2fa9d-b276-11d4-9435-004095e12fc7"),
            None
        );
    }

    #[test]
    fn root_ext_asset_ids_are_independent_root_blocks() {
        for (guid, name) in [
            ("740eb5f6-e214-4e30-aefa-f15bab91c688", "HomePageWorkArea"),
            ("3035a9db-d6b2-450e-8b22-4430577f8dab", "Logo"),
            ("d98a8e01-7219-41ce-9f23-dada0860b9bf", "Splash"),
        ] {
            assert_eq!(
                meaning("Configuration", guid),
                Some(Meaning::Block(name)),
                "{guid}"
            );
            assert_eq!(guid_for("Configuration", name), Some(guid), "{name}");
            assert_eq!(meaning("Catalog", guid), None, "{guid} outside the root");
        }
    }

    #[test]
    fn an_adopted_command_lists_its_parameter_types() {
        assert_eq!(
            meaning("Command", "7d14f63a-87e8-4188-a28b-02da93f6bcbd"),
            Some(Meaning::Multi("CommandParameterType"))
        );
    }
}
