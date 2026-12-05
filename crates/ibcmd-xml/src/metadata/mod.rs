//! Canonical metadata-envelope mapping and lossless fallback support.

mod business_objects;
mod characteristics;
mod children;
mod common;
mod common_objects;
mod configuration_mobile;
mod configuration_v85_projection;
mod constant;
mod defined_type;
mod external_data_source;
mod external_named;
mod external_objects;
mod external_source_graph;
mod fallback;
mod functional_option;
mod functional_options_parameter;
mod hierarchical_objects;
pub mod identity;
mod language;
mod order;
mod package;
mod register_objects;
mod registry;
mod services;
mod session_parameter;
mod utility_objects;
mod websocket_client;

pub use business_objects::{register_catalog_codec, register_document_codec};
pub use characteristics::{
    CharacteristicsXmlError, render_cct_characteristics_xml, render_characteristics_xml,
    render_metadata_characteristics_xml, validate_characteristics_document,
};
pub use children::{
    CctTemplateChildrenError, append_cct_template_children, append_owned_template_elements,
    order_configuration_children,
};
pub use common::{
    MetadataDecodeError, MetadataEnvelope, decode_configuration_envelope, decode_metadata_envelope,
    decode_metadata_envelope_with_dialect, decode_source_metadata_envelope,
    decode_source_metadata_envelope_with_policy,
};
pub use common_objects::{
    register_command_group_codec, register_common_command_codec, register_common_module_codec,
    register_common_picture_codec,
};
pub use configuration_mobile::{
    ConfigurationMobilePermissionMessage, ConfigurationMobileSettings,
    parse_configuration_mobile_functionalities, parse_configuration_mobile_settings,
};
pub use configuration_v85_projection::validate_older_configuration_v85_defaults;
pub use constant::{bundled_metadata_registry, register_constant_codec};
pub use defined_type::register_defined_type_codec;
pub use external_data_source::{
    decode_empty_external_data_source, decode_external_data_source_root,
};
pub use external_objects::{
    decode_external_root, encode_external_root, register_external_data_processor_codec,
    register_external_report_codec,
};
pub use external_source_graph::{
    ExternalSourceDescriptor, external_source_descriptor_graph, external_source_descriptor_kind,
};
pub use functional_option::register_functional_option_codec;
pub use functional_option::{
    ConfigurationReferenceContext, configuration_reference_context,
    normalize_functional_option_root_reference,
};
pub use functional_options_parameter::register_functional_options_parameter_codec;
pub use hierarchical_objects::{
    register_business_process_codec, register_exchange_plan_codec, register_subsystem_codec,
    register_task_codec,
};
pub use language::register_language_codec;
pub use order::{MetadataOrderError, order_metadata_features, order_produced_type_values};
pub use package::{
    ExternalSourceBinding, PackageContainedIdentity, PackageIntent, PackageRootIdentity,
    inspect_package_identity, inspect_package_intent,
};
pub use register_objects::{
    register_accounting_register_codec, register_accumulation_register_codec,
    register_calculation_register_codec, register_chart_of_accounts_codec,
    register_chart_of_calculation_types_codec, register_chart_of_characteristic_types_codec,
    register_information_register_codec, register_recalculation_codec,
};
pub use registry::{
    MetadataEncodeError, MetadataFamilyCodec, MetadataRegistry, MetadataRegistryError,
};
pub use services::{
    register_event_subscription_codec, register_http_service_codec,
    register_integration_service_codec, register_scheduled_job_codec, register_web_service_codec,
    register_ws_reference_codec, register_xdto_package_codec,
};
pub use session_parameter::register_session_parameter_codec;
pub use utility_objects::{
    register_data_processor_codec, register_enum_codec, register_report_codec,
    register_settings_storage_codec,
};
pub use websocket_client::validate_websocket_client_headers_namespaces;
/// Namespaces whose declaration carries a *generated* prefix, which is the
/// 1-based depth of the element holding the declaration: `d7p1` at a metadata
/// root (`<MetaDataObject>/<DataProcessor>/<ChildObjects>/<Attribute>/
/// <Properties>/<Type>/<v8:Type>`) and `d5p1` in a form body
/// (`<Form>/<Attributes>/<Attribute>/<Type>/<v8:Type>`). Each row is
/// `(namespace URI, root declaration, form declaration)`; both declarations
/// differ only in those two prefix letters.
const GENERATED_TYPE_NAMESPACES: &[(&str, &str, &str)] = &[
    // Диаграмма, ДиаграммаГанта, Дендрограмма
    (
        "http://v8.1c.ru/8.2/data/chart",
        r#" xmlns:d7p1="http://v8.1c.ru/8.2/data/chart""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.2/data/chart""#,
    ),
    (
        "http://v8.1c.ru/8.2/misc",
        r#" xmlns:d7p1="http://v8.1c.ru/8.2/misc""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.2/misc""#,
    ),
    // ГрафическаяСхема
    (
        "http://v8.1c.ru/8.2/data/graphscheme",
        r#" xmlns:d7p1="http://v8.1c.ru/8.2/data/graphscheme""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.2/data/graphscheme""#,
    ),
    // ВидДанныхАнализа и 17 перечислений анализа данных
    // (МетодКластеризации, ТипЕдиницыИнтервалаВремениАнализаДанных, ...);
    // полный список -- в DATA_PROCESSOR_TYPES.
    (
        "http://v8.1c.ru/8.2/data/data-analysis",
        r#" xmlns:d7p1="http://v8.1c.ru/8.2/data/data-analysis""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.2/data/data-analysis""#,
    ),
    // ГеографическаяСхема
    (
        "http://v8.1c.ru/8.2/data/geo",
        r#" xmlns:d7p1="http://v8.1c.ru/8.2/data/geo""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.2/data/geo""#,
    ),
    // ТекстовыйДокумент
    (
        "http://v8.1c.ru/8.1/data/txtedt",
        r#" xmlns:d7p1="http://v8.1c.ru/8.1/data/txtedt""#,
        r#" xmlns:d5p1="http://v8.1c.ru/8.1/data/txtedt""#,
    ),
];

/// Namespaces the platform names with a canonical prefix, which is the same in
/// every document, so neither form nor root scope changes the declaration.
const CANONICAL_TYPE_NAMESPACES: &[(&str, &str)] = &[
    // ФорматированныйДокумент
    (
        "http://v8.1c.ru/8.2/data/formatted-document",
        r#" xmlns:fd="http://v8.1c.ru/8.2/data/formatted-document""#,
    ),
    // ДокументPDF
    (
        "http://v8.1c.ru/8.3/data/pdf",
        r#" xmlns:pdfdoc="http://v8.1c.ru/8.3/data/pdf""#,
    ),
    // Планировщик
    (
        "http://v8.1c.ru/8.3/data/planner",
        r#" xmlns:pl="http://v8.1c.ru/8.3/data/planner""#,
    ),
];

fn type_namespace_attribute(uri: &str, form_scoped: bool) -> Option<&'static str> {
    GENERATED_TYPE_NAMESPACES
        .iter()
        .find_map(|(candidate, root, form)| {
            (*candidate == uri).then_some(if form_scoped { *form } else { *root })
        })
        .or_else(|| {
            CANONICAL_TYPE_NAMESPACES
                .iter()
                .find_map(|(candidate, attribute)| (*candidate == uri).then_some(*attribute))
        })
}

/// Emits the namespace declaration for a schema-known processor value type.
pub fn data_processor_builtin_type_namespace_attribute(reference: &str) -> Option<&'static str> {
    type_namespace_attribute(
        ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri(reference)?,
        false,
    )
}

/// Emits the same declaration for a form body, where a generated prefix is
/// fixed at the depth of the `<v8:Type>` element carrying it -- 5 in a form
/// (`<Form>/<Attributes>/<Attribute>/<Type>/<v8:Type>`), hence `d5p1`. The
/// canonical prefixes (`fd`, `pdfdoc`, `pl`) are the same in both documents and
/// are kept as they are.
pub fn form_data_processor_builtin_type_namespace_attribute(
    reference: &str,
) -> Option<&'static str> {
    type_namespace_attribute(
        ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri_ignoring_prefix(
            reference,
        )?,
        true,
    )
}

/// Declares a schema-known processor type using the supplied QName prefix.
/// Generated d<N>p1 prefixes can name the declaring element at any depth.
pub fn data_processor_builtin_type_namespace_attribute_for_qname(
    reference: &str,
) -> Option<String> {
    let namespace = ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri_ignoring_prefix(reference)?;
    let (prefix, _) = reference.split_once(':')?;
    Some(format!(" xmlns:{prefix}=\"{namespace}\""))
}

/// A FilterCriterion with an empty type pattern keeps the Type property as
/// a self-closing element, at the standard metadata property indentation.
/// Populated patterns retain their existing typed children and qualifiers.
pub const FILTER_CRITERION_EMPTY_TYPE_XML: &str = "\t\t\t<Type/>\r\n";

pub use external_named::{
    ExternalNamedOwnerContext, decode_external_named_owner, encode_external_named_owner,
    validate_external_owned_body,
};
