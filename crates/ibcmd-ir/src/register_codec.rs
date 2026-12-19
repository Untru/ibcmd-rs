//! Register and external data source bindings for the DB object codec.
use crate::db_object_codec::DbObjectWireSpec;
use ibcmd_format_schema::{
    ObjectKind, accounting_register, accumulation_register, calculation_register,
    external_data_source, information_register,
};

const FAMILIES: &[DbObjectWireSpec] = &[
    DbObjectWireSpec {
        kind: ObjectKind::InformationRegister,
        owner_revisions: information_register::OWNER_REVISIONS,
        legacy_owner_tag: information_register::OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: information_register::OWNER_REVISIONS[0].revision_tag,
        collections: information_register::COLLECTIONS,
        child_xml_order: information_register::CHILD_XML_ORDER,
        standard_attributes: information_register::STANDARD_ATTRIBUTES,
        produced_types: information_register::PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::AccumulationRegister,
        owner_revisions: accumulation_register::OWNER_REVISIONS,
        legacy_owner_tag: accumulation_register::OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: accumulation_register::OWNER_REVISIONS[0].revision_tag,
        collections: accumulation_register::COLLECTIONS,
        child_xml_order: accumulation_register::CHILD_XML_ORDER,
        standard_attributes: accumulation_register::STANDARD_ATTRIBUTES,
        produced_types: accumulation_register::PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::AccountingRegister,
        owner_revisions: accounting_register::OWNER_REVISIONS,
        legacy_owner_tag: accounting_register::OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: accounting_register::OWNER_REVISIONS[0].revision_tag,
        collections: accounting_register::COLLECTIONS,
        child_xml_order: accounting_register::CHILD_XML_ORDER,
        standard_attributes: accounting_register::STANDARD_ATTRIBUTES,
        produced_types: accounting_register::PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::CalculationRegister,
        owner_revisions: calculation_register::OWNER_REVISIONS,
        legacy_owner_tag: calculation_register::OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: calculation_register::OWNER_REVISIONS[0].revision_tag,
        collections: calculation_register::COLLECTIONS,
        child_xml_order: calculation_register::CHILD_XML_ORDER,
        standard_attributes: calculation_register::STANDARD_ATTRIBUTES,
        produced_types: calculation_register::PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::Recalculation,
        owner_revisions: calculation_register::RECALCULATION_OWNER_REVISIONS,
        legacy_owner_tag: calculation_register::RECALCULATION_OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: calculation_register::RECALCULATION_OWNER_REVISIONS[0].revision_tag,
        collections: calculation_register::RECALCULATION_COLLECTIONS,
        child_xml_order: calculation_register::RECALCULATION_CHILD_XML_ORDER,
        standard_attributes: &[],
        produced_types: calculation_register::RECALCULATION_PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::ExternalDataSource,
        owner_revisions: external_data_source::OWNER_REVISIONS,
        legacy_owner_tag: external_data_source::OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: external_data_source::OWNER_REVISIONS[0].revision_tag,
        collections: external_data_source::COLLECTIONS,
        child_xml_order: external_data_source::CHILD_XML_ORDER,
        standard_attributes: &[],
        produced_types: external_data_source::PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::ExternalDataSourceTable,
        owner_revisions: external_data_source::TABLE_OWNER_REVISIONS,
        legacy_owner_tag: external_data_source::TABLE_OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: external_data_source::TABLE_OWNER_REVISIONS[0].revision_tag,
        collections: external_data_source::TABLE_COLLECTIONS,
        child_xml_order: external_data_source::TABLE_CHILD_XML_ORDER,
        standard_attributes: &[],
        produced_types: external_data_source::TABLE_PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::ExternalDataSourceCube,
        owner_revisions: external_data_source::CUBE_OWNER_REVISIONS,
        legacy_owner_tag: external_data_source::CUBE_OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: external_data_source::CUBE_OWNER_REVISIONS[0].revision_tag,
        collections: external_data_source::CUBE_COLLECTIONS,
        child_xml_order: external_data_source::CUBE_CHILD_XML_ORDER,
        standard_attributes: &[],
        produced_types: external_data_source::CUBE_PRODUCED_TYPES,
    },
    DbObjectWireSpec {
        kind: ObjectKind::ExternalDataSourceCubeDimensionTable,
        owner_revisions: external_data_source::DIM_TABLE_OWNER_REVISIONS,
        legacy_owner_tag: external_data_source::DIM_TABLE_OWNER_REVISIONS[0].revision_tag,
        modern_owner_tag: external_data_source::DIM_TABLE_OWNER_REVISIONS[0].revision_tag,
        collections: external_data_source::DIM_TABLE_COLLECTIONS,
        child_xml_order: external_data_source::DIM_TABLE_CHILD_XML_ORDER,
        standard_attributes: &[],
        produced_types: external_data_source::DIM_TABLE_PRODUCED_TYPES,
    },
];

pub fn db_wire_spec(kind: ObjectKind) -> Option<&'static DbObjectWireSpec> {
    FAMILIES.iter().find(|spec| spec.kind == kind)
}

pub fn register_spec(name: &str) -> Option<&'static DbObjectWireSpec> {
    FAMILIES.iter().find(|spec| {
        spec.kind.xml_name() == name
            && matches!(
                spec.kind,
                ObjectKind::InformationRegister
                    | ObjectKind::AccountingRegister
                    | ObjectKind::AccumulationRegister
                    | ObjectKind::CalculationRegister
            )
    })
}

/// A plain v21 ledger with a present zero-count set has eleven platform
/// attributes. The absent set and linked or adjusted ledgers differ.
pub(crate) fn default_accounting_attributes(owner: &str) -> Vec<crate::ir::StandardAttributeIr> {
    use crate::ir::{LinkByTypeIr, StandardAttributeIr, TypedValueIr};
    let attribute = |name: &str, dimension: Option<usize>| StandardAttributeIr {
        name: name.to_owned(),
        link_by_type: dimension.map(|index| LinkByTypeIr {
            data_path: format!("{owner}.StandardAttribute.Account"),
            link_item: index.to_string(),
        }),
        fill_checking: if name == "Period" {
            "ShowError"
        } else {
            "DontCheck"
        }
        .to_owned(),
        multi_line: false,
        fill_from_filling_value: false,
        create_on_input: "Auto".to_owned(),
        type_reduction_mode: Some("TransformValues".to_owned()),
        max_value: TypedValueIr::Undefined,
        tool_tip: Vec::new(),
        extended_edit: false,
        format: Vec::new(),
        choice_form: String::new(),
        quick_choice: "Auto".to_owned(),
        choice_history_on_input: "Auto".to_owned(),
        edit_format: Vec::new(),
        password_mode: false,
        data_history: "Use".to_owned(),
        mark_negatives: false,
        min_value: TypedValueIr::Undefined,
        synonym: Vec::new(),
        comment: String::new(),
        full_text_search: "Use".to_owned(),
        choice_parameter_links: Vec::new(),
        fill_value: TypedValueIr::Undefined,
        mask: String::new(),
        choice_parameters: Vec::new(),
    };
    let mut attrs = vec![];
    for name in ["Account", "Active", "LineNumber", "Recorder", "Period"] {
        attrs.push(attribute(name, None));
    }
    for index in 1..=3 {
        attrs.push(attribute(&format!("ExtDimension{index}"), Some(index)));
        attrs.push(attribute(&format!("ExtDimensionType{index}"), None));
    }
    attrs
}
