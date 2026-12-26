//! Public compatibility paths for the descriptor compiler.
//!
//! Export the established API explicitly. The model crate also exposes internal
//! helpers to its sibling crates. They are not part of the root's API.

pub use ibcmd_metadata_model::metadata_model::{
    ContextResolver, DescriptorContext, ObjectXml, attribute, audit, bodies_aggregates,
    bodies_flowchart, bodies_predefined, bodies_rows, bodies_value_table, brace,
    compile_descriptor, compile_initial_external_source, compile_object, compile_patch_descriptor,
    decode_metadata_element, descriptor_for_dialect, descriptor_patch, index, localized,
    matches_report_writer_layout, md_base, native_text, not_yet, parse_bool, projection, types,
    validate_orphan_characteristics_source, xml, xml_names,
};

pub mod objects {
    pub use ibcmd_metadata_model::metadata_model::objects::{
        compile, matches_native_task_projection, owned_command_id, task_reserved_uuids,
    };
}

pub mod registers {
    pub use ibcmd_metadata_model::metadata_model::registers::{
        INFORMATION_REGISTER_GENERATED_TYPES, compile, journal_initial_forms,
        matches_native_information_register_projection,
    };
    pub mod parts {
        pub use ibcmd_metadata_model::metadata_model::registers::parts::{
            Generation, StandardAttribute, StandardAttributes, code, collection, command,
            full_name, generated, item, md_ref, md_ref_list, owned_uuids, reference, shortcut,
        };
    }
}

pub mod simple {
    pub use ibcmd_metadata_model::metadata_model::simple::{
        compile, data_history, data_lock_control_mode, generated_ids, indexing,
    };
}

pub mod common {
    pub use ibcmd_metadata_model::metadata_model::common::{
        CommonFormServiceFacts, FormWrapper, Header, Localized, Template,
        common_form_service_facts, compile, crlf_strings, design_time_reference,
        detect_tree_layout_8_5_1, form_type_code, localized_brace, stores_layout_8_5_1,
        style_item_uses_modern_palette, tree_stores_layout_8_5_1, up_convert_primitives_8_5_1,
        validate_registry_identity, validate_registry_synonyms,
    };
}

pub mod root {
    pub use ibcmd_metadata_model::metadata_model::root::{
        ConfigurationFacts, ConfigurationShape, MODULE_GROUP_CLASS_ID, VERSION_8_1_PACKED, compile,
        configuration_facts, root_row, section_class_ids, validate_service_version_plain,
        version_row, version_storage_format, versions_row,
    };
    pub mod export {
        pub use ibcmd_metadata_model::metadata_model::root::export::{
            ConfigurationServiceFacts, PreparedConfiguration, configuration_module_group,
            configuration_section_ids, configuration_service_facts,
            configuration_version_and_comment, patch_root_collections,
            remove_root_collection_members, replace_child_roster, root_collection_groups,
            top_level_objects,
        };
    }
}

pub mod export {
    pub use ibcmd_metadata_model::metadata_model::export::{
        DeferredDescriptor, ExportContext, GeneratedTypeName, IndexedDescriptor, ModelNames,
        NameIndex, ObjectNames, PreparedConfiguration, audit, configuration_objects, decode_object,
        defined_type_pattern_has_string, export_descriptor, export_parsed_descriptor,
        export_standalone_form_descriptor, has_ir_codec, is_independent_leaf, object_names,
        owned_object_names, prepare_independent_xml, qualify_prepared_names, rewrite_file,
        tree_version, try_decode_descriptor_ir, try_export_descriptor_xml, write_document,
    };
    pub mod names {
        pub use ibcmd_metadata_model::metadata_model::export::names::{
            CategoryComparison, IndexComparison, KindDifferences, OwnedGroup, compare, has_decoder,
            has_names, has_owned_names, may_own_objects, own_header, owned_groups, owned_objects,
            owned_objects_strict, owned_objects_with_classes_strict, predefined_items,
            predefined_suffix, remove_owned, root_kinds, root_members,
        };
    }
}

#[cfg(test)]
mod collection_tests;
#[cfg(test)]
pub(crate) mod external_data_source;
