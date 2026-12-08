//! Platform type identifiers and the XML names they are written as: delegates
//! static built-in type tables to `ibcmd-format-schema::builtin_types`, and
//! holds the `ConstantValueType` model produced by pattern readers.

use std::collections::{BTreeMap, BTreeSet};

pub use ibcmd_format_schema::builtin_types::{
    CONSTANTS_SET_TYPE_UUID, DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME,
    DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID, DCS_BUILTIN_REFERENCE_TYPE_SETS,
    GANTT_CHART_TYPE_REFERENCE, GANTT_CHART_TYPE_UUID, TYPE_DESCRIPTION_TYPE_UUID,
};

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ConstantValueType {
    Boolean,
    String {
        length: Option<u32>,
        allowed_length_flag: u8,
    },
    Number {
        digits: u32,
        fraction_digits: u32,
        allowed_sign_flag: u8,
    },
    DateTime {
        date_fractions: &'static str,
    },
    /// `{"R"}` / `{"R",<length>,<allowed length>}`: `xs:base64Binary`, the 8.5
    /// binary data type.
    BinaryData {
        length: u32,
        allowed_length_flag: u8,
    },
    Reference {
        reference: String,
    },
    ReferenceTypeSet {
        reference: String,
    },
    /// A form pattern can legally name a platform type that neither the
    /// configuration index nor the platform-QName table knows.
    TypeId {
        type_id: String,
    },
}

pub fn unique_metadata_type_reference<'a>(
    type_index: &'a BTreeMap<String, String>,
    reference_collisions: &BTreeSet<String>,
    type_id: &str,
) -> Option<&'a str> {
    let normalized = type_id.to_ascii_lowercase();
    if reference_collisions.contains(&normalized) {
        return None;
    }
    let mut matches = type_index
        .iter()
        .filter(|(candidate, _)| candidate.eq_ignore_ascii_case(type_id));
    let (_, reference) = matches.next()?;
    matches.next().is_none().then_some(reference.as_str())
}

pub fn metadata_reference_is_type_set(reference: &str) -> bool {
    reference.starts_with("cfg:DefinedType.")
        || reference.starts_with("cfg:Characteristic.")
        || reference == "cfg:AnyIBRef"
        || (reference.starts_with("cfg:") && reference.ends_with("Ref") && !reference.contains('.'))
}

pub fn builtin_type_reference(type_id: &str) -> Option<&'static str> {
    ibcmd_format_schema::builtin_types::builtin_type_reference_core(type_id).or_else(|| {
        ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_reference(type_id)
    })
}

pub(crate) fn form_builtin_type_reference(type_id: &str) -> Option<&'static str> {
    ibcmd_format_schema::builtin_types::form_builtin_type_reference_direct(type_id)
        .or_else(|| platform_reference_family_type_reference(type_id))
}

pub fn data_processor_builtin_type_reference(type_id: &str) -> Option<&'static str> {
    ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_reference(type_id)
        .or_else(|| platform_reference_family_type_reference(type_id))
}

pub fn platform_reference_family_type_reference(type_id: &str) -> Option<&'static str> {
    DCS_BUILTIN_REFERENCE_TYPE_SETS
        .iter()
        .find_map(|(candidate, reference)| {
            candidate
                .eq_ignore_ascii_case(type_id)
                .then_some(*reference)
        })
        .or_else(|| builtin_type_reference(type_id))
}

#[cfg(test)]
mod tests {
    use ibcmd_format_schema::builtin_types::{
        FORM_BUILTIN_TYPE_REFERENCES, ROOT_BOUND_PLATFORM_TYPE_REFERENCES,
    };

    use super::*;

    #[test]
    fn a_root_bound_platform_type_name_is_one_fact_for_every_reader() {
        for (identifier, reference) in ROOT_BOUND_PLATFORM_TYPE_REFERENCES {
            assert_eq!(builtin_type_reference(identifier), Some(*reference));
            assert_eq!(form_builtin_type_reference(identifier), Some(*reference));
            assert_eq!(
                data_processor_builtin_type_reference(identifier),
                Some(*reference)
            );
        }
        for (_, reference) in FORM_BUILTIN_TYPE_REFERENCES
            .iter()
            .copied()
            .chain(ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_references())
        {
            assert!(
                !reference.starts_with("cfg:")
                    && !reference.starts_with("v8:")
                    && !reference.starts_with("v8ui:"),
                "{reference} is spelled with a root-bound prefix and belongs to the shared table"
            );
        }
    }
}
