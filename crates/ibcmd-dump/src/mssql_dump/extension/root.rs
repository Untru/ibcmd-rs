//! The root `Configuration` object of an extension.
//!
//! The record is the ordinary configuration properties tuple with the same
//! member positions (`{63,...}` since 8.3.21, `{68,...}` since 8.3.24). The
//! members that matter here, each set apart by a platform probe that changed
//! one value (upstream PR 387, `external/extension_roots`):
//!
//! | member | holds                                                      |
//! |--------|------------------------------------------------------------|
//! | 3      | `ScriptVariant`: 0 English, 1 Russian                      |
//! | 4-8    | detailed, brief, copyright, vendor and configuration texts |
//! | 10     | the default language                                       |
//! | 14, 15 | `Vendor`, `Version`                                        |
//! | 21     | `DefaultRunMode`: 0 ordinary, 1 managed, 2 auto            |
//! | 26     | the configuration's compatibility mode                     |
//! | 33     | `UsePurposes`                                              |
//! | 36     | `ModalityUseMode`: 0 use, 1 use with warnings, 2 don't use |
//! | 38     | `InterfaceCompatibilityMode`                               |
//! | 39     | `DefaultRoles`                                             |
//! | 42     | `NamePrefix`                                               |
//! | 43     | `ConfigurationExtensionCompatibilityMode` (packed version) |
//! | 44     | purpose: 0 patch, 1 customization, 2 add-on                |
//! | 49     | keep the mapping to the extended objects by identity: 0, 1 |
//!
//! (Member 41 is `2` in every extension on record and in every probe; the
//! first pass took it for the mapping flag and read the run mode from member 3,
//! which happen to agree with members 49 and 21 on the two extensions and the
//! two platforms measured.)
//!
//! The platform prints a fixed set of them beside the header (the properties
//! of an extension of its own) and, from the adopted header of the root, the
//! properties the extension controls (a listed property at state 0 is not
//! controlled and prints nothing).
//!
//! Platform 8.5.1 stores an extension it has converted in the `{76,...}` tuple:
//! the `{68,...}` members at the same positions, then the 16 members of the 8.5
//! properties (61-68 the enumerations, the captions in 64 and 65, the eight
//! auxiliary forms in 69-76). It prints `Caption` and `ShortCaption` after the
//! version for every extension, converted or not (an old tuple has none: both
//! empty), and spells the compatibility of `80501` as `Version8_5_1`.

use std::collections::BTreeMap;
use std::fmt;

use ibcmd_format_schema::extension_properties::CHECKED_MANUAL_STATE;
use ibcmd_format_schema::{FieldId, ValueKind, ValueMap, configuration as cfg};

use super::properties::{Meaning, meaning};
use super::{ExtensionContext, STATE_EXTENDED, STATE_NOT_CONTROLLED};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::mssql_dump::{
    format_full_metadata_source_xml, insert_configuration_internal_info_xml,
    insert_configuration_root_child_objects_xml, insert_metadata_properties_xml,
    parse_1c_quoted_string, parse_1c_synonyms, push_localized_property,
    push_optional_simple_property_xml, refs,
};

/// Structured reason why an extension root `Configuration.xml` record was
/// rejected instead of silently falling back to an opaque `object_code_missing`
/// classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtensionRootRejection {
    signature: &'static str,
    detail: String,
}

impl ExtensionRootRejection {
    fn new(uuid: &str, signature: &'static str, detail: impl fmt::Display) -> Self {
        Self {
            signature,
            detail: format!("extension root {uuid}: {detail}"),
        }
    }

    pub(crate) fn signature(&self) -> &'static str {
        self.signature
    }
}

impl fmt::Display for ExtensionRootRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

/// `Configuration.xml` of an extension.
///
/// Returns `Ok(None)` when `text` is not an extension root record,
/// `Ok(Some(xml))` when every printed member is recognized, and
/// `Err(ExtensionRootRejection)` with an explicit diagnostic reason when an
/// extension root record cannot be exported.
pub(crate) fn extension_root_xml(
    context: &ExtensionContext,
    text: &str,
    uuid: &str,
    object_refs: &BTreeMap<String, String>,
    source_version: InfobaseConfigSourceVersion,
) -> Result<Option<String>, ExtensionRootRejection> {
    let Some(parts) = refs::extension_root_parts(text, uuid, object_refs) else {
        if refs::parse_configuration_header_uuid(text)
            .is_some_and(|header_uuid| context.is_root_header(&header_uuid))
        {
            return Err(ExtensionRootRejection::new(
                uuid,
                "extension_root_envelope_parse_failed",
                "failed to parse configuration root envelope or layout",
            ));
        }
        return Ok(None);
    };
    let adopted = context.adopted(&parts.header_uuid).ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_missing_adopted_header",
            format!("missing adopted header for {}", parts.header_uuid),
        )
    })?;
    let fields = &parts.fields;
    // A truncated V79 can have the exact length of a V76. Once the tag is
    // recognized, validate its layout before projecting into any XML edition.
    let tag = fields.first().map(String::as_str);
    let paired_revision = [cfg::V76, cfg::V79]
        .into_iter()
        .find(|revision| Some(revision.revision_tag) == tag);
    if let Some(revision) = paired_revision
        && fields.len() != revision.arity
    {
        return Err(ExtensionRootRejection::new(
            uuid,
            "extension_root_invalid_tuple_arity",
            format!(
                "Configuration revision {} requires {} fields, found {}",
                revision.revision_tag,
                revision.arity,
                fields.len()
            ),
        ));
    }
    let field = |index: usize, label: &str| -> Result<&str, ExtensionRootRejection> {
        fields.get(index).map(String::as_str).ok_or_else(|| {
            ExtensionRootRejection::new(
                uuid,
                "extension_root_missing_tuple_field",
                format!(
                    "missing tuple field[{index}] ({label}); tuple has {} fields",
                    fields.len()
                ),
            )
        })
    };

    let property_index = |id: FieldId| {
        cfg::property_slot(id).ok_or_else(|| {
            ExtensionRootRejection::new(uuid, "extension_root_missing_tuple_field", id.0)
        })
    };
    let property = |id: FieldId| field(property_index(id)?, id.0);
    let enum_property = |id: FieldId, values: &ValueMap, signature: &'static str| {
        let raw = property(id)?;
        values
            .from_brace(raw)
            .and_then(|entry| entry.xml)
            .ok_or_else(|| {
                ExtensionRootRejection::new(
                    uuid,
                    signature,
                    format!("unsupported {} value `{raw}`", id.0),
                )
            })
    };

    // What the header lists.
    let xml_222 = source_version == InfobaseConfigSourceVersion::V2_22;
    let mut adopted_names = Vec::<&'static str>::new();
    let mut states = Vec::<(&'static str, &'static str)>::new();
    let mut unknown = Vec::new();
    for (guid, state) in &adopted.properties {
        let Some(meaning) = meaning("Configuration", guid) else {
            // Keep the fields whose identities are known, but never report
            // this partial root as a successful, completely decoded object.
            unknown.push(guid.as_str());
            continue;
        };
        match meaning {
            Meaning::Property(name) => {
                if *state != STATE_NOT_CONTROLLED {
                    adopted_names.push(name);
                }
                if xml_222 && *state == super::STATE_RECORDED && adopted.checks_manually(guid) {
                    states.push((name, CHECKED_MANUAL_STATE));
                }
            }
            Meaning::Block(name) => {
                if *state == STATE_EXTENDED {
                    states.push((name, "Extended"));
                }
            }
            Meaning::Hidden(_) => {}
            Meaning::Group(_)
            | Meaning::Multi(_)
            | Meaning::PropertyWithState(_)
            | Meaning::ExtendedObject => {
                return Err(ExtensionRootRejection::new(
                    uuid,
                    "extension_root_unsupported_property_meaning",
                    format!("unsupported root property meaning {meaning:?} for {guid}"),
                ));
            }
        }
    }
    if xml_222 && !adopted.manual_checks_complete("Configuration", &states) {
        return Err(ExtensionRootRejection::new(
            uuid,
            "extension_root_unsupported_manual_check",
            "cannot project all CheckedManual properties".to_owned(),
        ));
    }
    // Whatever the order of the header list, the platform writes the states of
    // the root's modules, command interfaces and root asset blocks in one order.
    sort_root_states(&mut states);

    let controlled = |name: &str| adopted_names.contains(&name);
    let mut insert = String::new();
    let purpose = enum_property(
        cfg::F_EXTENSION_PURPOSE,
        &cfg::EXTENSION_PURPOSE_VALUES,
        "extension_root_invalid_purpose",
    )?;
    push_optional_simple_property_xml(&mut insert, "ConfigurationExtensionPurpose", Some(purpose));
    if xml_222 {
        push_optional_simple_property_xml(
            &mut insert,
            "ActionOnConfigurationObjectMissing",
            Some(adopted.action_on_configuration_object_missing.xml_name()),
        );
    }
    let keep_mapping_raw = property(cfg::F_KEEP_MAPPING)?;
    let keep_mapping = match keep_mapping_raw {
        "0" => "false",
        "1" => "true",
        other => {
            return Err(ExtensionRootRejection::new(
                uuid,
                "extension_root_invalid_keep_mapping",
                format!(
                    "unsupported KeepMappingToExtendedConfigurationObjectsByIDs value `{other}` in field[49]"
                ),
            ));
        }
    };
    push_optional_simple_property_xml(
        &mut insert,
        "KeepMappingToExtendedConfigurationObjectsByIDs",
        Some(keep_mapping),
    );
    if xml_222 {
        let (default_check_action, type_reduction, missing_actions) = if fields.len()
            == cfg::V79.arity
        {
            let check_raw = field(77, "DefaultExtensionPropertyCheckAction")?;
            let check = ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES
                    .from_brace(check_raw)
                    .and_then(|entry| entry.xml)
                    .ok_or_else(|| {
                        ExtensionRootRejection::new(
                            uuid,
                            "extension_root_invalid_default_check_action",
                            format!("unsupported DefaultExtensionPropertyCheckAction `{check_raw}` in field[77]"),
                        )
                    })?;
            let reduction_raw = field(79, "TypeReductionByConfigurationExtensionMode")?;
            let reduction = cfg::TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE_VALUES
                    .from_brace(reduction_raw)
                    .and_then(|entry| entry.xml)
                    .ok_or_else(|| {
                        ExtensionRootRejection::new(
                            uuid,
                            "extension_root_invalid_type_reduction_mode",
                            format!("unsupported TypeReductionByConfigurationExtensionMode `{reduction_raw}` in field[79]"),
                        )
                    })?;
            let missing_raw = field(78, "ActionOnExtendedConfigurationObjectsMissing")?;
            let missing = extended_objects_missing_xml(missing_raw).ok_or_else(|| {
                    ExtensionRootRejection::new(
                        uuid,
                        "extension_root_invalid_missing_objects_actions",
                        format!("invalid ActionOnExtendedConfigurationObjectsMissing `{missing_raw}` in field[78]"),
                    )
                })?;
            (check, reduction, missing)
        } else {
            (
                "Warning",
                "TransformValues",
                default_extended_objects_missing_xml(),
            )
        };
        push_optional_simple_property_xml(
            &mut insert,
            "DefaultExtensionPropertyCheckAction",
            Some(default_check_action),
        );
        push_optional_simple_property_xml(
            &mut insert,
            "TypeReductionByConfigurationExtensionMode",
            Some(type_reduction),
        );
        insert.push_str(&missing_actions);
    }
    let name_prefix_raw = field(cfg::EXTENSION_NAME_PREFIX_SLOT, cfg::F_NAME_PREFIX.0)?;
    let name_prefix = parse_1c_quoted_string(name_prefix_raw).ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_invalid_name_prefix",
            format!("invalid quoted NamePrefix value `{name_prefix_raw}` in field[42]"),
        )
    })?;
    push_optional_simple_property_xml(&mut insert, "NamePrefix", Some(&name_prefix));
    let compat_raw = property(cfg::F_CONFIG_EXT_COMPAT_MODE)?;
    let compatibility = refs::configuration_compatibility_mode_xml_for(compat_raw, source_version)
        .ok_or_else(|| {
            ExtensionRootRejection::new(
                uuid,
                "extension_root_unsupported_compatibility_mode",
                format!(
                    "unsupported ConfigurationExtensionCompatibilityMode `{compat_raw}` in field[43]"
                ),
            )
        })?;
    // The XML edition controls vocabulary. The stored record selects
    // paired interface coordinates and the two optional captions.
    let captions = source_version != InfobaseConfigSourceVersion::V2_20;
    let paired = captions && paired_revision.is_some();
    if let Ok(packed_version) = compat_raw.parse::<u32>() {
        context.note_compatibility(packed_version);
    }
    push_optional_simple_property_xml(
        &mut insert,
        "ConfigurationExtensionCompatibilityMode",
        Some(&compatibility),
    );
    if controlled("DefaultRunMode") {
        let default_run_mode = enum_property(
            cfg::F_DEFAULT_RUN_MODE,
            &cfg::DEFAULT_RUN_MODE_VALUES,
            "extension_root_invalid_default_run_mode",
        )?;
        push_optional_simple_property_xml(&mut insert, "DefaultRunMode", Some(default_run_mode));
    }
    if controlled("UsePurposes") {
        let raw = property(cfg::F_USE_PURPOSES)?;
        let rendered = use_purposes_xml(raw).ok_or_else(|| {
            ExtensionRootRejection::new(
                uuid,
                "extension_root_invalid_use_purposes",
                format!("invalid UsePurposes value `{raw}` in field[33]"),
            )
        })?;
        insert.push_str(&rendered);
    }
    let script_variant = enum_property(
        cfg::F_SCRIPT_VARIANT,
        &cfg::SCRIPT_VARIANT_VALUES,
        "extension_root_invalid_script_variant",
    )?;
    push_optional_simple_property_xml(&mut insert, "ScriptVariant", Some(script_variant));
    if controlled("DefaultRoles") {
        let raw = property(cfg::F_DEFAULT_ROLES)?;
        let roles = default_roles(raw, object_refs).ok_or_else(|| {
            ExtensionRootRejection::new(
                uuid,
                "extension_root_unresolved_default_roles",
                format!("failed to resolve DefaultRoles value `{raw}` in field[39]"),
            )
        })?;
        if roles.is_empty() {
            insert.push_str("\t\t\t<DefaultRoles/>\r\n");
        } else {
            insert.push_str("\t\t\t<DefaultRoles>\r\n");
            for role in &roles {
                insert.push_str(&format!(
                    "\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">{role}</xr:Item>\r\n"
                ));
            }
            insert.push_str("\t\t\t</DefaultRoles>\r\n");
        }
    }
    let vendor_raw = property(cfg::F_VENDOR)?;
    let vendor = parse_1c_quoted_string(vendor_raw).ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_invalid_vendor",
            format!("invalid quoted Vendor value `{vendor_raw}` in field[14]"),
        )
    })?;
    push_optional_simple_property_xml(&mut insert, "Vendor", Some(&vendor));
    let version_raw = property(cfg::F_VERSION)?;
    let version_text = parse_1c_quoted_string(version_raw).ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_invalid_version",
            format!("invalid quoted Version value `{version_raw}` in field[15]"),
        )
    })?;
    push_optional_simple_property_xml(&mut insert, "Version", Some(&version_text));
    if captions {
        let (caption, short_caption) = if paired {
            (
                parse_1c_synonyms(property(cfg::F_CAPTION)?),
                parse_1c_synonyms(property(cfg::F_SHORT_CAPTION)?),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        push_localized_property(&mut insert, "\t\t\t", "Caption", &caption);
        push_localized_property(&mut insert, "\t\t\t", "ShortCaption", &short_caption);
    }
    let reference_kind = |id: FieldId| {
        let spec = cfg::CONFIGURATION.fields.iter().find(|spec| spec.id == id);
        match spec.map(|spec| &spec.value_kind) {
            Some(ValueKind::DesignTimeRef {
                expected_kind: Some(kind),
            }) => Ok(*kind),
            _ => Err(ExtensionRootRejection::new(
                uuid,
                "extension_root_missing_reference_kind",
                id.0,
            )),
        }
    };
    for property_id in [cfg::F_DEFAULT_SEARCH_FORM, cfg::F_DEFAULT_STYLE] {
        let name = property_id.0;
        if !controlled(name) {
            continue;
        }
        let index = property_index(property_id)?;
        let expected = reference_kind(property_id)?;
        let id = field(index, name)?;
        let reference = if id == super::NIL_UUID {
            ""
        } else {
            let base = context.base_indexes();
            object_refs
                .get(id)
                .or_else(|| base.and_then(|index| index.object_refs.get(id)))
                .ok_or_else(|| {
                    ExtensionRootRejection::new(
                        uuid,
                        "extension_root_unresolved_default_reference",
                        format!("unresolved {name} reference {id} in field[{index}]"),
                    )
                })?
        };
        if !reference.is_empty()
            && reference.split_once('.').map(|(kind, _)| kind) != Some(expected)
        {
            return Err(ExtensionRootRejection::new(
                uuid,
                "extension_root_mismatched_default_reference",
                format!(
                    "{name} reference `{reference}` does not match expected prefix `{expected}.`"
                ),
            ));
        }
        push_optional_simple_property_xml(&mut insert, name, Some(reference));
    }
    if controlled(cfg::F_DEFAULT_LANGUAGE.0) {
        let language_id = property(cfg::F_DEFAULT_LANGUAGE)?;
        let language = object_refs.get(language_id).ok_or_else(|| {
            ExtensionRootRejection::new(
                uuid,
                "extension_root_unresolved_default_language",
                format!("unresolved DefaultLanguage reference {language_id} in field[10]"),
            )
        })?;
        if language.split_once('.').map(|(kind, _)| kind)
            != Some(reference_kind(cfg::F_DEFAULT_LANGUAGE)?)
        {
            return Err(ExtensionRootRejection::new(
                uuid,
                "extension_root_invalid_default_language",
                format!("DefaultLanguage reference `{language}` is not a Language object"),
            ));
        }
        push_optional_simple_property_xml(&mut insert, "DefaultLanguage", Some(language));
    }
    for id in [
        cfg::F_BRIEF_INFORMATION,
        cfg::F_DETAILED_INFORMATION,
        cfg::F_COPYRIGHT,
        cfg::F_VENDOR_INFO_ADDRESS,
        cfg::F_CONFIG_INFO_ADDRESS,
    ] {
        push_localized_property(
            &mut insert,
            "\t\t\t",
            id.0,
            &parse_1c_synonyms(property(id)?),
        );
    }
    if controlled("ModalityUseMode") {
        let modality = enum_property(
            cfg::F_MODALITY_USE_MODE,
            &cfg::MODALITY_USE_MODE_VALUES,
            "extension_root_invalid_modality_use_mode",
        )?;
        push_optional_simple_property_xml(&mut insert, "ModalityUseMode", Some(modality));
    }
    if controlled("InterfaceCompatibilityMode") {
        // 8.5 reads both stored interface coordinates of a converted tuple;
        // the 8.3 spelling follows member 38 alone.
        let interface = if paired {
            // Native V76 stores a pair: (3,3) Taxi, (3,6) 8.5+Taxi,
            // (2,2) Taxi+8.2, (1,1) 8.2+Taxi. Use the same evidenced
            // authority as CF roots.
            let mode = refs::configuration_v76_interface_mode(text, uuid)
                .map_err(|error| {
                    ExtensionRootRejection::new(
                        uuid,
                        "extension_root_unsupported_interface_mode",
                        format!("failed to read v76 InterfaceCompatibilityMode: {error:#}"),
                    )
                })?
                .ok_or_else(|| {
                    ExtensionRootRejection::new(
                        uuid,
                        "extension_root_unsupported_interface_mode",
                        "missing v76 InterfaceCompatibilityMode coordinates",
                    )
                })?;
            if !mode.supports_xml_dialect(source_version.as_str()) {
                return Err(ExtensionRootRejection::new(
                    uuid,
                    "extension_root_unsupported_interface_mode",
                    format!(
                        "InterfaceCompatibilityMode {} is not supported in XML {}",
                        mode.xml_name(),
                        source_version.as_str()
                    ),
                ));
            }
            mode.xml_name()
        } else {
            enum_property(
                cfg::F_INTERFACE_COMPAT_MODE,
                &cfg::INTERFACE_COMPAT_MODE_VALUES,
                "extension_root_unsupported_interface_mode",
            )?
        };
        push_optional_simple_property_xml(
            &mut insert,
            "InterfaceCompatibilityMode",
            Some(interface),
        );
    }
    if controlled("CompatibilityMode") {
        // The configuration's own compatibility mode, member 26.
        let own_raw = property(cfg::F_COMPATIBILITY_MODE)?;
        let own = refs::configuration_compatibility_mode_xml_for(own_raw, source_version)
            .ok_or_else(|| {
                ExtensionRootRejection::new(
                    uuid,
                    "extension_root_unsupported_own_compatibility_mode",
                    format!("unsupported CompatibilityMode `{own_raw}` in field[26]"),
                )
            })?;
        push_optional_simple_property_xml(&mut insert, "CompatibilityMode", Some(&own));
    }

    let child_objects = parts.child_objects.as_deref().ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_unresolved_child_objects",
            "failed to resolve one or more ChildObjects references in Configuration root",
        )
    })?;
    let xml = assemble_extension_root_xml(
        &parts.header,
        &parts.contained_objects,
        child_objects,
        &insert,
        &states,
        source_version,
    )
    .ok_or_else(|| {
        ExtensionRootRejection::new(
            uuid,
            "extension_root_xml_assembly_failed",
            "failed to assemble Configuration.xml from root sections",
        )
    })?;
    if !unknown.is_empty() {
        context.note_diagnostic(uuid, format!(
            "extension root {uuid}: controlled properties {} are not known; only known root properties retained",
            unknown.join(", ")
        ));
    }
    Ok(Some(xml))
}

fn assemble_extension_root_xml(
    header: &crate::mssql_dump::MetadataHeader,
    contained_objects: &[crate::mssql_dump::ConfigurationContainedObject],
    child_objects: &[crate::mssql_dump::ConfigurationRootChildObject],
    insert: &str,
    states: &[(&'static str, &'static str)],
    source_version: InfobaseConfigSourceVersion,
) -> Option<String> {
    let mut xml = format_full_metadata_source_xml("Configuration", header, source_version);
    // ObjectBelonging opens the properties.
    let properties_open = xml.find("\t\t<Properties>\r\n")? + "\t\t<Properties>\r\n".len();
    xml.insert_str(
        properties_open,
        "\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n",
    );
    insert_metadata_properties_xml(&mut xml, insert);
    insert_configuration_internal_info_xml(&mut xml, contained_objects).ok()?;
    if !states.is_empty() {
        let mut property_states = String::new();
        for (name, state) in states {
            property_states.push_str(&format!(
                "\t\t\t<xr:PropertyState>\r\n\t\t\t\t<xr:Property>{name}</xr:Property>\r\n\t\t\t\t<xr:State>{state}</xr:State>\r\n\t\t\t</xr:PropertyState>\r\n"
            ));
        }
        let close = xml.find("\t\t</InternalInfo>\r\n")?;
        xml.insert_str(close, &property_states);
    }
    insert_configuration_root_child_objects_xml(&mut xml, child_objects);
    Some(xml)
}

/// The order the platform writes the states of the root's blocks in, whatever
/// the order of the header list (fixtures `external/extension_roots/modules`).
const ROOT_STATE_ORDER: [&str; 10] = [
    "ManagedApplicationModule",
    "SessionModule",
    "ExternalConnectionModule",
    "OrdinaryApplicationModule",
    "CommandInterface",
    "MainSectionCommandInterface",
    "ClientApplicationInterface",
    "HomePageWorkArea",
    "Logo",
    "Splash",
];

fn sort_root_states(states: &mut [(&'static str, &'static str)]) {
    states.sort_by_key(|(name, _)| {
        ROOT_STATE_ORDER
            .iter()
            .position(|known| known == name)
            .unwrap_or(usize::MAX)
    });
}

/// `{N,{"#",1708fdaa-...,<purpose>}...}` as the `UsePurposes` element: `1` is
/// the platform application, `2` the mobile one.
fn use_purposes_xml(field: &str) -> Option<String> {
    let node = ibcmd_restructure::brace::parse_row(field.as_bytes()).ok()?;
    let spec = cfg::CONFIGURATION
        .fields
        .iter()
        .find(|s| s.id == cfg::F_USE_PURPOSES)?;
    let ibcmd_ir::IrValue::EnumList(purposes) =
        ibcmd_ir::brace_codec::decode_record_field(&node, spec, &ibcmd_ir::MapResolver::default())
            .ok()?
    else {
        return None;
    };
    if purposes.is_empty() {
        return None;
    }
    let mut xml = String::from("\t\t\t<UsePurposes>\r\n");
    for purpose in purposes {
        xml.push_str(&format!(
            "\t\t\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">{purpose}</v8:Value>\r\n"
        ));
    }
    xml.push_str("\t\t\t</UsePurposes>\r\n");
    Some(xml)
}

/// `{0,N,{"#",157fa490-...,{1,<role uuid>}}...}` as `Role.Name` references.
fn default_roles(field: &str, object_refs: &BTreeMap<String, String>) -> Option<Vec<String>> {
    struct Names<'a>(&'a BTreeMap<String, String>);
    impl ibcmd_ir::RefResolver for Names<'_> {
        fn uuid_of(&self, _name: &str) -> Option<&str> {
            None
        }
        fn name_of(&self, uuid: &str) -> Option<&str> {
            self.0.get(uuid).map(String::as_str)
        }
    }
    let node = ibcmd_restructure::brace::parse_row(field.as_bytes()).ok()?;
    let spec = cfg::CONFIGURATION
        .fields
        .iter()
        .find(|s| s.id == cfg::F_DEFAULT_ROLES)?;
    let ibcmd_ir::IrValue::RefList(roles) =
        ibcmd_ir::brace_codec::decode_record_field(&node, spec, &Names(object_refs)).ok()?
    else {
        return None;
    };
    Some(roles)
}

fn format_extended_objects_missing_xml(actions: &BTreeMap<i64, &'static str>) -> Option<String> {
    let mut xml = String::from("\t\t\t<ActionOnExtendedConfigurationObjectsMissing>\r\n");
    for &(key, tag) in cfg::EXTENDED_OBJECTS_MISSING_XML_ORDER {
        let value = *actions.get(&key)?;
        xml.push_str(&format!("\t\t\t\t<xr:{tag}>{value}</xr:{tag}>\r\n"));
    }
    xml.push_str("\t\t\t</ActionOnExtendedConfigurationObjectsMissing>\r\n");
    Some(xml)
}

fn default_extended_objects_missing_xml() -> String {
    let mut actions = BTreeMap::new();
    for &(key, _, default_code) in cfg::EXTENDED_OBJECTS_MISSING_WIRE_SLOTS {
        let value = match default_code {
            0 => "Error",
            1 => "Warning",
            2 => "Ignore",
            3 => "Auto",
            _ => unreachable!(),
        };
        actions.insert(key, value);
    }
    format_extended_objects_missing_xml(&actions).expect("all default keys present")
}

fn extended_objects_missing_xml(field: &str) -> Option<String> {
    use ibcmd_format_schema::configuration_root::V79_OPTION_CLASS;
    use ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES;

    let node = ibcmd_restructure::brace::parse_row(field.as_bytes()).ok()?;
    let items = node.as_list()?;
    if items.len() != 5 || items.first().and_then(|n| n.as_atom()) != Some("4") {
        return None;
    }
    let mut actions = BTreeMap::new();
    for entry in &items[1..] {
        let pair = entry.as_list()?;
        if pair.len() != 2 {
            return None;
        }
        let key_pair = pair[0].as_list()?;
        if key_pair.len() != 2 || key_pair[0].as_str() != Some("N") {
            return None;
        }
        let key = key_pair[1].as_atom()?.parse::<i64>().ok()?;
        let val_wrap = pair[1].as_list()?;
        if val_wrap.len() != 3
            || val_wrap[0].as_str() != Some("#")
            || val_wrap[1].as_atom() != Some(V79_OPTION_CLASS)
        {
            return None;
        }
        let inner = val_wrap[2].as_list()?;
        if inner.len() != 2 || inner[0].as_atom() != Some(V79_OPTION_CLASS) {
            return None;
        }
        let code = inner[1].as_atom()?;
        let xml_name = ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES
            .from_brace(code)?
            .xml?;
        if actions.insert(key, xml_name).is_some() {
            return None;
        }
    }
    format_extended_objects_missing_xml(&actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The root of the `modules` probe lists its blocks in the order
    /// `7f676314`, `a4a9c1e2`, `9dfcabbf`, `d22e852a`, `a78d9ce3`, `9b7bbbae`;
    /// the platform prints their states in the fixed order.
    #[test]
    fn the_states_of_the_root_blocks_come_out_in_the_platforms_order() {
        let mut states = vec![
            ("Splash", "Extended"),
            ("ClientApplicationInterface", "Extended"),
            ("Logo", "Extended"),
            ("CommandInterface", "Extended"),
            ("ExternalConnectionModule", "Extended"),
            ("HomePageWorkArea", "Extended"),
            ("MainSectionCommandInterface", "Extended"),
            ("ManagedApplicationModule", "Extended"),
            ("OrdinaryApplicationModule", "Extended"),
            ("SessionModule", "Extended"),
        ];
        sort_root_states(&mut states);
        assert_eq!(
            states.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            [
                "ManagedApplicationModule",
                "SessionModule",
                "ExternalConnectionModule",
                "OrdinaryApplicationModule",
                "CommandInterface",
                "MainSectionCommandInterface",
                "ClientApplicationInterface",
                "HomePageWorkArea",
                "Logo",
                "Splash",
            ]
        );
    }

    #[test]
    fn use_purposes_list_the_applications_in_stored_order() {
        const CLASS: &str = "1708fdaa-cbce-4289-b373-07a5a74bee91";
        let both = format!("{{2,{{\"#\",{CLASS},1}},{{\"#\",{CLASS},2}}}}");
        assert_eq!(
            use_purposes_xml(&both).unwrap(),
            "\t\t\t<UsePurposes>\r\n\
\t\t\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value>\r\n\
\t\t\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">MobilePlatformApplication</v8:Value>\r\n\
\t\t\t</UsePurposes>\r\n"
        );
        // The `spellings` probe stores the mobile application alone.
        let mobile = format!("{{1,{{\"#\",{CLASS},2}}}}");
        assert!(
            use_purposes_xml(&mobile)
                .unwrap()
                .contains(">MobilePlatformApplication<")
        );
        // An empty list, a foreign class and an unknown purpose are refused.
        assert!(use_purposes_xml("{0}").is_none());
        let foreign = "{1,{\"#\",00000000-0000-0000-0000-000000000000,1}}";
        assert!(use_purposes_xml(foreign).is_none());
        let unknown = format!("{{1,{{\"#\",{CLASS},3}}}}");
        assert!(use_purposes_xml(&unknown).is_none());
    }

    const ROOT_UUID: &str = "11111111-1111-4111-8111-111111111111";

    fn compiled_extension_root(
        dialect: &str,
        compatibility: &str,
        tag: &str,
    ) -> anyhow::Result<(String, ExtensionContext)> {
        use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, ObjectXml, brace::serialize, root, xml::MetadataXml,
        };

        let xml = format!(
            r#"<MetaDataObject><Configuration uuid="{ROOT_UUID}"><Properties>
                <ObjectBelonging>Adopted</ObjectBelonging><Name>Probe</Name>
                <ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>
                <NamePrefix>Own_</NamePrefix>
                <ConfigurationExtensionCompatibilityMode>{compatibility}</ConfigurationExtensionCompatibilityMode>
                <InterfaceCompatibilityMode>Version8_5EnableTaxi</InterfaceCompatibilityMode>
                <Caption><item><lang>en</lang><content>Probe title</content></item></Caption>
                <ShortCaption><item><lang>en</lang><content>Short title</content></item></ShortCaption>
            </Properties></Configuration></MetaDataObject>"#
        );
        let parsed = MetadataXml::parse(xml.as_bytes())?;
        let object = ObjectXml {
            element: parsed.object()?,
            kind: "Configuration",
            uuid: ROOT_UUID.into(),
            name: "Probe".into(),
            path: std::path::Path::new("unused.xml"),
        };
        let descriptor = root::compile(&object, &DescriptorContext::standalone(dialect))?;
        assert_eq!(descriptor.at(&[3, 1, 1, 0]).unwrap().as_atom(), Some(tag));
        let mut normalized = super::super::normalize_descriptor(&serialize(&descriptor))?;
        let profile = ProfileId::from_xml_version(dialect).unwrap();
        let schema = ResolvedSchema::resolve_cached(ObjectKind::Configuration, profile);
        let interface = schema
            .field(cfg::F_INTERFACE_COMPAT_MODE)
            .unwrap()
            .property_id
            .unwrap();
        let header = &mut normalized.adopted[0];
        header
            .properties
            .push((interface.into(), super::super::STATE_RECORDED));
        if dialect == "2.22" {
            header.manual_check_properties.push(interface.to_owned());
        }
        let module = header.uuid.clone();
        let context = ExtensionContext::new(normalized.adopted).with_root_header(Some(module));
        Ok((normalized.text, context))
    }

    #[test]
    fn extension_root_222_exports_inherited_and_current_configuration_records() -> anyhow::Result<()>
    {
        use ibcmd_metadata_model::metadata_model::xml::MetadataXml;

        for (dialect, compatibility, tag) in [
            ("2.21", "Version8_5_1", "76"),
            ("2.22", "Version8_5_4", "79"),
        ] {
            let (text, context) = compiled_extension_root(dialect, compatibility, tag)?;
            let out = extension_root_xml(
                &context,
                &text,
                ROOT_UUID,
                &BTreeMap::new(),
                InfobaseConfigSourceVersion::V2_22,
            )
            .map_err(|error| anyhow::anyhow!("{error}"))?
            .expect("compiled extension root");
            let exported = MetadataXml::parse(out.as_bytes())?;
            let manual = "<xr:Property>InterfaceCompatibilityMode</xr:Property>\r\n\t\t\t\t<xr:State>CheckedManual</xr:State>";
            assert_eq!(out.contains(manual), dialect == "2.22");
            let properties = exported.object()?.child("Properties").unwrap();
            assert_eq!(
                properties.child_text("ActionOnConfigurationObjectMissing"),
                Some("Auto")
            );
            assert_eq!(
                properties.child_text("ConfigurationExtensionCompatibilityMode"),
                Some(compatibility)
            );
            assert_eq!(
                properties.child_text("InterfaceCompatibilityMode"),
                Some("Version8_5EnableTaxi")
            );
            assert_eq!(
                properties.child_text("ConfigurationExtensionPurpose"),
                Some("AddOn")
            );
            assert_eq!(properties.child_text("NamePrefix"), Some("Own_"));
            for (property, title) in [("Caption", "Probe title"), ("ShortCaption", "Short title")] {
                assert_eq!(
                    properties
                        .path(&[property, "item"])
                        .unwrap()
                        .child_text("content"),
                    Some(title)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn extension_root_222_recompiles_controlled_legacy_interface() -> anyhow::Result<()> {
        use crate::mssql_dump::configuration_interface_pair_tests::tuple_mut;
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, ObjectXml,
            brace::{Brace, parse_row, serialize},
            root,
            xml::MetadataXml,
        };
        use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout as Layout;

        for (first, second, mode) in [(0, 0, "Version8_2"), (1, 1, "Version8_2EnableTaxi")] {
            let (text, context) = compiled_extension_root("2.22", "Version8_5_4", "79")?;
            let mut row = parse_row(text.as_bytes())?;
            let fields = tuple_mut(&mut row);
            fields[Layout::INTERFACE_MODE] = Brace::num(first);
            fields[Layout::V76_INTERFACE_MODE] = Brace::num(second);
            let xml = extension_root_xml(
                &context,
                &serialize(&row),
                ROOT_UUID,
                &BTreeMap::new(),
                InfobaseConfigSourceVersion::V2_22,
            )
            .map_err(|error| anyhow::anyhow!("{error}"))?
            .expect("compiled extension root");
            let exported = MetadataXml::parse(xml.as_bytes())?;
            let object = ObjectXml {
                element: exported.object()?,
                kind: "Configuration",
                uuid: ROOT_UUID.into(),
                name: "Probe".into(),
                path: std::path::Path::new("Configuration.xml"),
            };
            let properties = object.element.child("Properties").unwrap();
            assert!(properties.child("CompatibilityMode").is_none());
            assert_eq!(
                properties.child_text("InterfaceCompatibilityMode"),
                Some(mode)
            );
            let mut rebuilt = root::compile(&object, &DescriptorContext::standalone("2.22"))?;
            let fields = tuple_mut(&mut rebuilt);
            assert_eq!(fields[Layout::INTERFACE_MODE], Brace::num(first));
            assert_eq!(fields[Layout::V76_INTERFACE_MODE], Brace::num(second));
        }
        Ok(())
    }

    #[test]
    fn extension_root_222_round_trips_resilience_properties() -> anyhow::Result<()> {
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, ObjectXml, brace::serialize, root, xml::MetadataXml,
        };

        let xml = format!(
            r#"<MetaDataObject version="2.22"><Configuration uuid="{ROOT_UUID}">
              <InternalInfo>
                <xr:ContainedObject><xr:ClassId>9cd510cd-abfc-11d4-9434-004095e12fc7</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000001</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>9fcd25a0-4822-11d4-9414-008048da11f9</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000002</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>e3687481-0a87-462c-a166-9f34594f9bba</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000003</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>9de14907-ec23-4a07-96f0-85521cb6b53b</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000004</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>51f2d5d8-ea4d-4064-8892-82951750031e</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000005</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>e68182ea-4237-4383-967f-90c1e3370bc7</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000006</xr:ObjectId></xr:ContainedObject>
                <xr:ContainedObject><xr:ClassId>fb282519-d103-4dd3-bc12-cb271d631dfc</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-000000000007</xr:ObjectId></xr:ContainedObject>
              </InternalInfo>
              <Properties>
                <ObjectBelonging>Adopted</ObjectBelonging>
                <Name>ResProbe</Name>
                <Synonym/>
                <Comment/>
                <ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>
                <ActionOnConfigurationObjectMissing>Auto</ActionOnConfigurationObjectMissing>
                <KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>
                <DefaultExtensionPropertyCheckAction>Auto</DefaultExtensionPropertyCheckAction>
                <TypeReductionByConfigurationExtensionMode>Deny</TypeReductionByConfigurationExtensionMode>
                <ActionOnExtendedConfigurationObjectsMissing>
                  <xr:AdoptedObject>Error</xr:AdoptedObject>
                  <xr:NotifiedObject>Warning</xr:NotifiedObject>
                  <xr:CheckedObject>Ignore</xr:CheckedObject>
                  <xr:ExtendedObject>Auto</xr:ExtendedObject>
                </ActionOnExtendedConfigurationObjectsMissing>
                <NamePrefix>Res_</NamePrefix>
                <ConfigurationExtensionCompatibilityMode>Version8_5_4</ConfigurationExtensionCompatibilityMode>
                <ScriptVariant>Russian</ScriptVariant>
                <Vendor/>
                <Version/>
                <Caption/>
                <ShortCaption/>
                <BriefInformation/>
                <DetailedInformation/>
                <Copyright/>
                <VendorInformationAddress/>
                <ConfigurationInformationAddress/>
              </Properties>
              <ChildObjects/>
            </Configuration></MetaDataObject>"#
        );
        let parsed = MetadataXml::parse(xml.as_bytes())?;
        let object = ObjectXml {
            element: parsed.object()?,
            kind: "Configuration",
            uuid: ROOT_UUID.into(),
            name: "ResProbe".into(),
            path: std::path::Path::new("Configuration.xml"),
        };
        let descriptor = root::compile(&object, &DescriptorContext::standalone("2.22"))?;
        let normalized = super::super::normalize_descriptor(&serialize(&descriptor))?;
        let module = normalized.adopted[0].uuid.clone();
        let context = ExtensionContext::new(normalized.adopted).with_root_header(Some(module));
        let out = extension_root_xml(
            &context,
            &normalized.text,
            ROOT_UUID,
            &BTreeMap::new(),
            InfobaseConfigSourceVersion::V2_22,
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?
        .expect("compiled extension root");
        let exported = MetadataXml::parse(out.as_bytes())?;
        let props = exported.object()?.child("Properties").unwrap();
        assert_eq!(
            props.child_text("DefaultExtensionPropertyCheckAction"),
            Some("Auto")
        );
        assert_eq!(
            props.child_text("TypeReductionByConfigurationExtensionMode"),
            Some("Deny")
        );
        let missing = props
            .child("ActionOnExtendedConfigurationObjectsMissing")
            .expect("ActionOnExtendedConfigurationObjectsMissing");
        assert_eq!(missing.child_text("AdoptedObject"), Some("Error"));
        assert_eq!(missing.child_text("NotifiedObject"), Some("Warning"));
        assert_eq!(missing.child_text("CheckedObject"), Some("Ignore"));
        assert_eq!(missing.child_text("ExtendedObject"), Some("Auto"));
        Ok(())
    }

    #[test]
    fn extension_root_checks_controlled_reference_kinds() -> anyhow::Result<()> {
        use crate::mssql_dump::configuration_interface_pair_tests::tuple_mut;
        use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize};

        let target = "22222222-2222-4222-8222-222222222222";
        for (id, guid, name) in [
            (
                cfg::F_DEFAULT_SEARCH_FORM,
                cfg::DEFAULT_SEARCH_FORM_GUID,
                "CommonForm.Search",
            ),
            (cfg::F_DEFAULT_STYLE, cfg::DEFAULT_STYLE_GUID, "Style.Basic"),
        ] {
            let (text, mut context) = compiled_extension_root("2.22", "Version8_5_4", "79")?;
            context
                .adopted
                .values_mut()
                .next()
                .unwrap()
                .properties
                .push((guid.into(), super::super::STATE_RECORDED));
            let mut row = parse_row(text.as_bytes())?;
            tuple_mut(&mut row)[cfg::property_slot(id).unwrap()] = Brace::uuid(target);
            let text = serialize(&row);
            let export = |reference: &str| {
                extension_root_xml(
                    &context,
                    &text,
                    ROOT_UUID,
                    &BTreeMap::from([(target.to_owned(), reference.to_owned())]),
                    InfobaseConfigSourceVersion::V2_22,
                )
            };
            let xml = export(name).unwrap().unwrap();
            assert!(xml.contains(&format!("<{0}>{name}</{0}>", id.0)));
            assert_eq!(
                export("Catalog.Other").unwrap_err().signature(),
                "extension_root_mismatched_default_reference"
            );
        }
        Ok(())
    }

    #[test]
    fn extension_root_222_rejects_malformed_configuration_arity() -> anyhow::Result<()> {
        use crate::mssql_dump::configuration_interface_pair_tests::tuple_mut;
        use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize};

        // V79 without the four additional options is exactly as long as V76.
        // Neither a wrong length nor an older XML target may downgrade the record.
        for (dialect, compatibility, tag, arity, wrong_lengths) in [
            ("2.22", "Version8_5_4", "79", 81, [77, 82]),
            ("2.21", "Version8_5_1", "76", 77, [76, 81]),
        ] {
            let (text, context) = compiled_extension_root(dialect, compatibility, tag)?;
            for length in wrong_lengths {
                let mut row = parse_row(text.as_bytes())?;
                let fields = tuple_mut(&mut row);
                assert_eq!(fields.len(), arity);
                fields.resize(length, Brace::num(0));
                let malformed = serialize(&row);
                for version in [
                    InfobaseConfigSourceVersion::V2_22,
                    InfobaseConfigSourceVersion::V2_20,
                ] {
                    let error = extension_root_xml(
                        &context,
                        &malformed,
                        ROOT_UUID,
                        &BTreeMap::new(),
                        version,
                    )
                    .expect_err("invalid arity must not silently select the 8.3 layout");
                    assert_eq!(error.signature(), "extension_root_invalid_tuple_arity");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn extension_root_returns_ok_none_for_non_root_and_explicit_rejection_for_invalid_root() {
        let context = ExtensionContext::new(Vec::new());
        let non_root = extension_root_xml(
            &context,
            "{1,{2,0}}",
            "11111111-1111-4111-8111-111111111111",
            &BTreeMap::new(),
            InfobaseConfigSourceVersion::V2_20,
        )
        .unwrap();
        assert!(non_root.is_none());

        // A valid root header whose envelope cannot be parsed must surface an
        // explicit rejection instead of silently returning None.
        let header_uuid = "22222222-2222-4222-8222-222222222222";
        let root_ctx = ExtensionContext::new(Vec::new()).with_root_header(Some(header_uuid.into()));
        let malformed_root = format!(
            "{{2,1,9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,0,{header_uuid}}},\"Broken\"}}"
        );
        if refs::parse_configuration_header_uuid(&malformed_root).is_some() {
            let err = extension_root_xml(
                &root_ctx,
                &malformed_root,
                "11111111-1111-4111-8111-111111111111",
                &BTreeMap::new(),
                InfobaseConfigSourceVersion::V2_20,
            )
            .unwrap_err();
            assert_eq!(err.signature(), "extension_root_envelope_parse_failed");
            assert!(
                err.to_string()
                    .contains("extension root 11111111-1111-4111-8111-111111111111")
            );
        }
    }
}
