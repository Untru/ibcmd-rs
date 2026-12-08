//! Re-exports the declarative role-right vocabulary from `ibcmd-format-schema`,
//! layering `ibcmd-schema`'s configuration termination rights on top.

pub use ibcmd_format_schema::role_rights::{
    ROLE_RIGHTS_EXT_DIMENSION_FAMILY, ROLE_RIGHTS_EXT_DIMENSION_TYPE_FAMILY,
    ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY, ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY,
    role_standard_attribute_descriptor, role_standard_attribute_slot,
    role_standard_tabular_section, role_standard_tabular_section_attribute,
    role_standard_tabular_section_attribute_slot, role_standard_tabular_section_slot,
};

pub fn role_right_name(uuid: &str) -> Option<&'static str> {
    ibcmd_schema::configuration_rights::termination_right_name(uuid)
        .or_else(|| ibcmd_format_schema::role_rights::core_role_right_name(uuid))
}

/// The right uuid a `Rights.xml` right name stands for.
pub fn role_right_uuid(name: &str) -> Option<&'static str> {
    ibcmd_schema::configuration_rights::termination_right_uuid(name)
        .or_else(|| ibcmd_format_schema::role_rights::core_role_right_uuid(name))
}
