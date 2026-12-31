//! Single-pass, schema-driven EDT `.mdo` codec (`EDT .mdo <-> IrObject`).
//!
//! Uses the exact same [`ibcmd_format_schema::FieldSpec`] tables as `BraceCodec`
//! and `DesignerXmlCodec`, honoring EDT's implicit defaults (omitted on write,
//! restored on read — e.g. `Automatic` for `dataLockControlMode`, `AutoFree` for
//! `objectAutonumerationMode`, `false` for boolean presence flags) and repeated
//! flat sibling lists (`<content>`, `<subsystems>`).

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::basic_feature::F_TYPE;
use ibcmd_format_schema::basic_tabular_section::F_LINE_NUMBER_LENGTH;
use ibcmd_format_schema::exchange_plan;
use ibcmd_format_schema::md_object::{
    F_EXTENDED_OBJECT, F_OBJECT_BELONGING, F_SYNONYM, WriteTarget,
};
use ibcmd_format_schema::{EdtListMode, ObjectKind, ProfileId, ResolvedSchema, ValueKind};

use crate::ir::{
    IrObject, IrValue, LocalizedText, MapResolver, PictureIr, RefResolver, XdtoPackageRef,
    check_profile_representability, check_schema_representability, db_control_id,
    validate_profile_compatibility,
};
mod properties;
use crate::xml_codec::{XmlNode, escape_xml, parse_xml_root};
use properties::{read_characteristic, read_standard, write_characteristic, write_standard};

/// Encodes [`IrObject`] into canonical EDT `.mdo` XML using `ResolvedSchema`
/// (LF line endings).
pub fn encode_edt_mdo(object: &IrObject, profile: ProfileId) -> Result<String> {
    encode_edt_mdo_with_resolver(object, profile, &MapResolver::default())
}

/// Encodes canonical EDT `.mdo` XML with an explicit reference/type resolver.
pub fn encode_edt_mdo_with_resolver(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<String> {
    encode_edt_mdo_with_eol_resolver(object, profile, "\n", resolver)
}

/// Encodes [`IrObject`] into canonical EDT `.mdo` XML with explicit line
/// endings (`"\n"` or `"\r\n"`).
pub fn encode_edt_mdo_with_eol(object: &IrObject, profile: ProfileId, eol: &str) -> Result<String> {
    encode_edt_mdo_with_eol_resolver(object, profile, eol, &MapResolver::default())
}

fn encode_edt_mdo_with_eol_resolver(
    object: &IrObject,
    profile: ProfileId,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    encode_edt_mdo_with_schema(object, schema, eol, resolver)
}

/// Encodes [`IrObject`] into EDT `.mdo` XML projected to `target` schema
/// revision (LF line endings).
pub fn encode_edt_mdo_to(
    object: &IrObject,
    profile: ProfileId,
    target: WriteTarget,
) -> Result<String> {
    encode_edt_mdo_with_eol_to(object, profile, target, "\n")
}

/// Encodes [`IrObject`] into EDT `.mdo` XML projected to `target` schema
/// revision with explicit line endings.
pub fn encode_edt_mdo_with_eol_to(
    object: &IrObject,
    profile: ProfileId,
    target: WriteTarget,
    eol: &str,
) -> Result<String> {
    let schema = ResolvedSchema::resolve_for_target_cached(object.kind, profile, target.schema);
    check_schema_representability(object, schema)?;
    validate_profile_compatibility(object, profile)?;
    encode_edt_mdo_with_schema(object, schema, eol, &MapResolver::default())
}

fn object_needs_core_ns(object: &IrObject, schema: &ResolvedSchema) -> bool {
    let own = schema.edt_fields_iter().any(|spec| match spec.value_kind {
        ValueKind::Picture => match object.get(spec.id) {
            Some(IrValue::StoredPicture(p)) => p.present,
            Some(IrValue::Picture(p)) => !p.is_empty(),
            _ => false,
        },
        ValueKind::TypedValue => matches!(
            object.get(spec.id),
            Some(IrValue::TypedValue(v)) if !v.is_undefined()
        ),
        ValueKind::ChoiceParameters => matches!(
            object.get(spec.id),
            Some(IrValue::ChoiceParameters(v)) if !v.is_empty()
        ),
        ValueKind::StandardAttributes
        | ValueKind::StandardTabularSections
        | ValueKind::Characteristics => object.get(spec.id).is_some(),
        ValueKind::XdtoPackageList => object
            .get(spec.id)
            .and_then(IrValue::as_xdto_packages)
            .is_some_and(|v| !v.is_empty()),
        ValueKind::EnumValueColor => object.get(spec.id).is_some_and(|value| {
            !value.matches_default(spec.edt.and_then(|binding| binding.implicit_default))
        }),
        ValueKind::Color | ValueKind::StyleValue => object.get(spec.id).is_some(),
        _ => false,
    });
    own || object.children.iter().any(|child| {
        let child_schema = ResolvedSchema::resolve_cached(child.kind, schema.profile);
        object_needs_core_ns(child, child_schema)
    })
}

fn object_needs_extension_ns(object: &IrObject) -> bool {
    object.adopted_db_extension().is_some() || object.children.iter().any(object_needs_extension_ns)
}

fn encode_edt_mdo_with_schema(
    object: &IrObject,
    schema: &ResolvedSchema,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let root_tag = object
        .kind
        .edt_mdo_root()
        .ok_or_else(|| anyhow!("{:?} has no EDT .mdo root element", object.kind))?;

    let needs_core_ns = object_needs_core_ns(object, schema);
    let node_attr = object
        .this_node
        .as_deref()
        .map(|id| format!(" thisNode=\"{}\"", escape_xml(id)))
        .unwrap_or_default();

    let mut out = String::with_capacity(1024);
    out.push_str(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{eol}"));
    let needs_extension = object_needs_extension_ns(object);
    out.push_str(&format!("<{root_tag}"));
    if needs_core_ns || needs_extension {
        out.push_str(" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"");
    }
    if needs_core_ns {
        out.push_str(" xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\"");
    }
    out.push_str(" xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\"");
    if needs_extension {
        out.push_str(
            " xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\"",
        );
    }
    out.push_str(&format!(
        " uuid=\"{}\"{node_attr}{}>{eol}",
        object.uuid,
        db_binding(object, schema)
    ));

    write_edt_object_body(&mut out, object, schema, "  ", eol, resolver)?;

    if out.contains("xsi:type=\"form:AccountTypeValue\"") {
        let index = out
            .find(" xmlns:mdclass=")
            .ok_or_else(|| anyhow!("no EDT namespace in root"))?;
        out.insert_str(index, " xmlns:form=\"http://g5.1c.ru/v8/dt/form\"");
    }
    out.push_str(&format!("</{root_tag}>{eol}"));
    Ok(out)
}

fn db_binding(object: &IrObject, schema: &ResolvedSchema) -> String {
    if object.adopted_db_extension().is_some()
        && let Some(field) = schema.field(F_EXTENDED_OBJECT)
        && !object.inherited_db_field(field)
        && let Some(uuid) = object.get(field.id).and_then(IrValue::as_str)
    {
        return format!(" extendedConfigurationObject=\"{}\"", escape_xml(uuid));
    }
    String::new()
}

fn check_enum_color(color: &crate::ColorIr) -> Result<()> {
    if !matches!(color, crate::ColorIr::Auto | crate::ColorIr::Palette(_)) {
        bail!("EnumValue.Color requires Auto or a palette color");
    }
    Ok(())
}

fn write_edt_object_body(
    out: &mut String,
    object: &IrObject,
    schema: &ResolvedSchema,
    field_indent: &str,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    let nested_indent = format!("{field_indent}  ");

    if !schema.produced_types.is_empty() && !object.generated_types.is_empty() {
        out.push_str(&format!("{field_indent}<producedTypes>{eol}"));
        for produced in schema.produced_types {
            if let Some(gt) = object.generated_type(produced.category) {
                out.push_str(&format!(
                    "{nested_indent}<{} typeId=\"{}\" valueTypeId=\"{}\"/>{eol}",
                    produced.edt_tag,
                    escape_xml(&gt.type_id),
                    escape_xml(&gt.value_id)
                ));
            }
        }
        out.push_str(&format!("{field_indent}</producedTypes>{eol}"));
    }

    let extension = object.checked_db_extension(schema)?;
    for spec in schema.edt_fields_iter() {
        if spec.id == exchange_plan::F_DEFAULT_PRESENTATION {
            let tag = exchange_plan::CONTENT.edt_tag;
            for item in &object.exchange_plan_content {
                out.push_str(&format!("{field_indent}<{tag}>{eol}"));
                out.push_str(&format!(
                    "{nested_indent}<mdObject>{}</mdObject>{eol}",
                    escape_xml(&item.md_object)
                ));
                if let Some(mode) = &item.auto_record {
                    out.push_str(&format!(
                        "{nested_indent}<autoRecord>{}</autoRecord>{eol}",
                        escape_xml(mode)
                    ));
                }
                out.push_str(&format!("{field_indent}</{tag}>{eol}"));
            }
        }
        if extension.is_some()
            && (matches!(spec.id, F_EXTENDED_OBJECT | F_TYPE) || object.inherited_db_field(spec))
        {
            continue;
        }
        let Some(edt) = spec.edt else {
            continue;
        };
        let Some(value) = object.get(spec.id) else {
            continue;
        };
        let projected;
        let value = if let IrValue::StoredList(list) = value {
            projected = list.project(
                spec.id,
                &format!("{}.{}", object.kind.xml_name(), object.name()),
                resolver,
            )?;
            &projected
        } else {
            value
        };
        if edt.implicit_default.is_some()
            && value.matches_default(edt.implicit_default)
            && !(extension.is_some() && spec.id == F_LINE_NUMBER_LENGTH)
        {
            continue;
        }
        match (value, edt.list_mode) {
            (IrValue::Pending(_) | IrValue::StoredList(_), _) => {
                anyhow::bail!("cannot encode unresolved metadata field")
            }
            (IrValue::Bool(b), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{}</{}>{eol}",
                    edt.tag,
                    if *b { "true" } else { "false" },
                    edt.tag
                ));
            }
            (IrValue::Int(n), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{n}</{}>{eol}",
                    edt.tag, edt.tag
                ));
            }
            (IrValue::UInt(n), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{n}</{}>{eol}",
                    edt.tag, edt.tag
                ));
            }
            (IrValue::Str(s), _) if matches!(spec.value_kind, ValueKind::EnumValueColor) => {
                let color = crate::style_codec::decode_color_designer(s, spec.id.0)?;
                check_enum_color(&color)?;
                out.push_str(&crate::style_codec::encode_color_edt(
                    &color,
                    edt.tag,
                    field_indent,
                    eol,
                    resolver,
                )?);
            }
            (IrValue::Handler { module, method }, _) => {
                let name = crate::service_storage::handler_name(module, method, resolver)?;
                if !name.is_empty() {
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(&name),
                        edt.tag
                    ));
                }
            }
            (IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s), _) => {
                if !s.is_empty() {
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(s),
                        edt.tag
                    ));
                }
            }
            (IrValue::Enum(Some(s)), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{}</{}>{eol}",
                    edt.tag,
                    escape_xml(s),
                    edt.tag
                ));
            }
            (IrValue::Enum(None), _) => {}
            (IrValue::Localized(pairs), _) => {
                // Inherited synonyms were skipped above. An empty override
                // still needs a value alongside its Extended control.
                if pairs.is_empty()
                    && extension.is_some()
                    && matches!(object.kind, ObjectKind::Enum | ObjectKind::EnumValue)
                    && spec.id == F_SYNONYM
                {
                    out.push_str(&format!("{field_indent}<synonym/>{eol}"));
                }
                for (lang, text) in pairs {
                    out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                    out.push_str(&format!(
                        "{nested_indent}<key>{}</key>{eol}",
                        escape_xml(lang)
                    ));
                    out.push_str(&format!(
                        "{nested_indent}<value>{}</value>{eol}",
                        escape_xml(text)
                    ));
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (
                IrValue::RefList(refs) | IrValue::FieldRefList(refs) | IrValue::EnumList(refs),
                EdtListMode::RepeatedSibling,
            ) => {
                for r in refs {
                    let r = if let ValueKind::EnumList(map) = spec.value_kind {
                        map.from_xml(Some(r))
                            .and_then(|entry| entry.edt)
                            .ok_or_else(|| anyhow!("{}: no EDT mapping for {r}", spec.id.0))?
                    } else {
                        r.as_str()
                    };
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(r),
                        edt.tag
                    ));
                }
            }
            (
                IrValue::RefList(_) | IrValue::FieldRefList(_) | IrValue::EnumList(_),
                EdtListMode::None,
            ) => {
                bail!("field {} is a list without RepeatedSibling mode", spec.id.0);
            }
            (IrValue::XdtoQName { namespace, name }, _) => {
                if !namespace.is_empty() || !name.is_empty() {
                    out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                    if !name.is_empty() {
                        out.push_str(&format!(
                            "{nested_indent}<name>{}</name>{eol}",
                            escape_xml(name)
                        ));
                    }
                    if !namespace.is_empty() {
                        out.push_str(&format!(
                            "{nested_indent}<nsUri>{}</nsUri>{eol}",
                            escape_xml(namespace)
                        ));
                    }
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (IrValue::StandardTabularSections(values), _) => {
                for section in values {
                    properties::write_section(out, field_indent, section, eol, resolver)?;
                }
            }
            (IrValue::StandardAttributes(values), _) => {
                for v in values {
                    write_standard(out, field_indent, v, eol, resolver)?;
                }
            }
            (IrValue::Characteristics(values), _) => {
                for v in values {
                    write_characteristic(out, field_indent, v, eol, resolver)?;
                }
            }
            (IrValue::CommonAttributeContent(items), _) => {
                for item in items {
                    out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                    if !item.metadata.is_empty() {
                        out.push_str(&format!(
                            "{nested_indent}<metadata>{}</metadata>{eol}",
                            escape_xml(&item.metadata)
                        ));
                    }
                    if item.use_mode != "Auto" {
                        out.push_str(&format!(
                            "{nested_indent}<use>{}</use>{eol}",
                            escape_xml(&item.use_mode)
                        ));
                    }
                    if !item.conditional_separation.is_empty() {
                        out.push_str(&format!(
                            "{nested_indent}<conditionalSeparation>{}</conditionalSeparation>{eol}",
                            escape_xml(&item.conditional_separation)
                        ));
                    }
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (IrValue::TypedValue(tv), _) => {
                if tv.is_undefined() {
                    continue;
                }
                write_edt_typed_value(out, field_indent, edt.tag, tv, eol, resolver)?;
            }
            (IrValue::ChoiceParameterLinks(v), _) => {
                properties::write_links(out, field_indent, v, eol)
            }
            (IrValue::ChoiceParameters(v), _) => {
                properties::write_params(out, field_indent, v, eol, resolver)?
            }
            (IrValue::LinkByType(v), _) => {
                properties::write_link(out, field_indent, v.as_ref(), eol)
            }
            (IrValue::XdtoPackages(items), _) => {
                for item in items {
                    let projected;
                    let (xsi_type, text) = match item {
                        XdtoPackageRef::Uuid(id) => {
                            projected = crate::service_storage::package_name(id, resolver)?;
                            ("core:ReferenceValue", projected.as_str())
                        }
                        XdtoPackageRef::Reference(r) => ("core:ReferenceValue", r.as_str()),
                        XdtoPackageRef::Namespace(ns) => ("core:StringValue", ns.as_str()),
                    };
                    out.push_str(&format!(
                        "{field_indent}<{} xsi:type=\"{xsi_type}\">{eol}",
                        edt.tag
                    ));
                    out.push_str(&format!(
                        "{nested_indent}<value>{}</value>{eol}",
                        escape_xml(text)
                    ));
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (IrValue::KeyValueStrings(pairs), _) => {
                for (key, val) in pairs {
                    out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                    out.push_str(&format!(
                        "{nested_indent}<key>{}</key>{eol}",
                        escape_xml(key)
                    ));
                    out.push_str(&format!(
                        "{nested_indent}<value>{}</value>{eol}",
                        escape_xml(val)
                    ));
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (IrValue::StoredCommandGroup(group), _) => {
                let name = group.reference(resolver)?;
                if !name.is_empty() {
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(&name),
                        edt.tag
                    ));
                }
            }
            (IrValue::StoredPicture(picture), _) => {
                out.push_str(&crate::picture_codec::encode_edt_field(
                    &picture.project(Some(resolver))?,
                    edt.tag,
                    eol,
                )?);
            }
            (IrValue::Picture(picture), _) => {
                out.push_str(&crate::picture_codec::encode_edt_field(
                    picture, edt.tag, eol,
                )?);
            }
            (IrValue::Color(color), _) => {
                out.push_str(&crate::style_codec::encode_color_edt(
                    color,
                    edt.tag,
                    field_indent,
                    eol,
                    resolver,
                )?);
            }
            (IrValue::StyleValue(value), _) => {
                out.push_str(&crate::style_codec::encode_style_value_edt(
                    value,
                    edt.tag,
                    field_indent,
                    eol,
                    resolver,
                )?);
            }
            (IrValue::TypePattern(pattern), _) => {
                if crate::type_pattern::is_empty_pattern(pattern) {
                    continue;
                }
                let nodes = crate::type_pattern::encode_edt(pattern, resolver)?;
                out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                write_edt_type_nodes(out, &nodes, &nested_indent, eol);
                out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
            }
        }
        if spec.id == F_OBJECT_BELONGING
            && let Some(class) = extension
        {
            out.push_str(&format!(
                "{field_indent}<extension xsi:type=\"mdclassExtension:{class}\">{eol}"
            ));
            for field in schema.edt_fields_iter() {
                // A tabular section uses MdObjectExtension, which only
                // carries the binding. It has no line length control.
                if matches!(object.kind, ObjectKind::Enum | ObjectKind::EnumValue)
                    && field.id == F_SYNONYM
                    && !object.inherited_db_field(field)
                {
                    out.push_str(&format!("{nested_indent}<synonym>Extended</synonym>{eol}"));
                    continue;
                }
                if (class == "MdObjectExtension" && field.id != F_EXTENDED_OBJECT)
                    || db_control_id(object.kind, field).is_none()
                    || object.inherited_db_field(field)
                {
                    continue;
                }
                if field.id == F_TYPE {
                    let pattern = object
                        .get(F_TYPE)
                        .and_then(IrValue::as_type_pattern)
                        .ok_or_else(|| anyhow!("missing checked EDT attribute type"))?;
                    let nodes = crate::type_pattern::encode_edt_type_extension(pattern, resolver)?;
                    out.push_str(&format!("{nested_indent}<typeExtension>{eol}"));
                    write_edt_type_nodes(out, &nodes, &format!("{nested_indent}  "), eol);
                    out.push_str(&format!("{nested_indent}</typeExtension>{eol}"));
                } else if let Some(binding) = field.edt {
                    let tag = binding.tag;
                    out.push_str(&format!("{nested_indent}<{tag}>Checked</{tag}>{eol}"));
                }
            }
            if object.enum_manager_extended() {
                out.push_str(&format!(
                    "{nested_indent}<managerModule>Extended</managerModule>{eol}"
                ));
            }
            out.push_str(&format!("{field_indent}</extension>{eol}"));
        }
    }

    if let Some(child_tag) = schema.child_edt_tag {
        for child in crate::list_storage::child_names(object, resolver)?.iter() {
            out.push_str(&format!(
                "{field_indent}<{child_tag}>{}</{child_tag}>{eol}",
                escape_xml(child)
            ));
        }
    }

    for child in &object.children {
        if let Some((tag, _, _)) = db_children(object.kind).find(|(_, kind, _)| *kind == child.kind)
        {
            let child_schema = ResolvedSchema::resolve_cached(child.kind, schema.profile);
            out.push_str(&format!(
                "{field_indent}<{tag} uuid=\"{}\"{}>{eol}",
                escape_xml(&child.uuid),
                db_binding(child, child_schema)
            ));
            write_edt_object_body(out, child, child_schema, &nested_indent, eol, resolver)?;
            out.push_str(&format!("{field_indent}</{tag}>{eol}"));
        }
    }
    for child in &object.owned_refs {
        if let Some((tag, _, _)) = db_children(object.kind).find(|(_, kind, _)| *kind == child.kind)
        {
            // Recalculations are separate rows in the DB but inline in EDT.
            if child.kind == ObjectKind::Recalculation
                && object
                    .children
                    .iter()
                    .any(|item| item.kind == child.kind && item.name() == child.short_name)
            {
                continue;
            }
            let reference = if object.kind == ObjectKind::ExternalDataSource {
                format!(
                    "ExternalDataSource.{}.{}.{}",
                    object.name(),
                    child.xml_tag,
                    child.short_name
                )
            } else {
                child.short_name.clone()
            };
            out.push_str(&format!(
                "{field_indent}<{tag}>{}</{tag}>{eol}",
                escape_xml(&reference)
            ));
        }
    }
    for owned in &object.owned_refs {
        let tag = match (object.kind, owned.kind) {
            (ObjectKind::FilterCriterion | ObjectKind::SettingsStorage, ObjectKind::Form) => {
                "forms"
            }
            (ObjectKind::SettingsStorage, ObjectKind::Template) => "templates",
            _ => continue,
        };
        out.push_str(&format!(
            "{field_indent}<{tag}>{}</{tag}>{eol}",
            escape_xml(&owned.short_name)
        ));
    }

    for spec in schema.inline_children {
        let child_schema = ResolvedSchema::resolve_cached(spec.kind, schema.profile);
        for child in object
            .children
            .iter()
            .filter(|child| child.kind == spec.kind)
        {
            out.push_str(&format!(
                "{field_indent}<{} uuid=\"{}\">{eol}",
                spec.edt_tag, child.uuid
            ));
            write_edt_object_body(out, child, child_schema, &nested_indent, eol, resolver)?;
            out.push_str(&format!("{field_indent}</{}>{eol}", spec.edt_tag));
        }
    }
    Ok(())
}

fn write_edt_typed_value(
    out: &mut String,
    indent: &str,
    tag: &str,
    value: &crate::ir::TypedValueIr,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    use crate::ir::TypedValueIr;
    let nested = format!("{indent}  ");
    match value {
        TypedValueIr::Undefined => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:UndefinedValue\"/>{eol}"
            ));
        }
        TypedValueIr::String(s) => {
            if s.is_empty() {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"core:StringValue\"/>{eol}"
                ));
            } else {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"core:StringValue\">{eol}"
                ));
                out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(s)));
                out.push_str(&format!("{indent}</{tag}>{eol}"));
            }
        }
        TypedValueIr::Bool(b) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:BooleanValue\">{eol}"
            ));
            out.push_str(&format!(
                "{nested}<value>{}</value>{eol}",
                if *b { "true" } else { "false" }
            ));
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::Decimal(n) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:NumberValue\">{eol}"
            ));
            out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(n)));
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::DateTime(d) => {
            out.push_str(&format!("{indent}<{tag} xsi:type=\"core:DateValue\">{eol}"));
            out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(d)));
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::StoredDesignTimeRef { type_id, value_id } => {
            let name = crate::typed_value::decode_design_time_ref(type_id, value_id, resolver)?;
            let projected = TypedValueIr::DesignTimeRef(name);
            write_edt_typed_value(out, indent, tag, &projected, eol, resolver)?;
        }
        TypedValueIr::DesignTimeRef(r) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:ReferenceValue\">{eol}"
            ));
            if !r.is_empty() {
                out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(r)));
            }
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::StoredMdObjectRef(uuid) => {
            let name = crate::typed_value::resolve_name_or_raw(uuid, resolver)?;
            let projected = TypedValueIr::MdObjectRef(name);
            write_edt_typed_value(out, indent, tag, &projected, eol, resolver)?;
        }
        TypedValueIr::MdObjectRef(r) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:MDObjectRefValue\">{eol}"
            ));
            if !r.is_empty() {
                out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(r)));
            }
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::TypeDescription(pattern) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:TypeDescriptionValue\">{eol}"
            ));
            let nodes = crate::type_pattern::encode_edt(pattern, resolver)?;
            write_edt_type_nodes(out, &nodes, &nested, eol);
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::AccountType(a) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"form:AccountTypeValue\">{eol}"
            ));
            out.push_str(&format!("{nested}<value>{}</value>{eol}", escape_xml(a)));
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
        TypedValueIr::FixedArray(items) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"core:FixedArrayValue\">{eol}"
            ));
            for item in items {
                write_edt_typed_value(out, &nested, "values", item, eol, resolver)?;
            }
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
    }
    Ok(())
}

/// Encodes an inline EDT child entity (such as `<languages uuid="...">` inside
/// `Configuration.mdo`) with a custom element tag and indentation prefix (LF).
pub fn encode_edt_inline_entity(
    object: &IrObject,
    profile: ProfileId,
    element_tag: &str,
    indent: &str,
) -> Result<String> {
    encode_edt_inline_entity_with_eol(object, profile, element_tag, indent, "\n")
}

/// Encodes an inline EDT child entity with explicit line endings.
pub fn encode_edt_inline_entity_with_eol(
    object: &IrObject,
    profile: ProfileId,
    element_tag: &str,
    indent: &str,
    eol: &str,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let mut out = String::with_capacity(256);
    out.push_str(&format!(
        "{indent}<{element_tag} uuid=\"{}\"{}>{eol}",
        object.uuid,
        db_binding(object, schema)
    ));
    let field_indent = format!("{indent}  ");
    write_edt_object_body(
        &mut out,
        object,
        schema,
        &field_indent,
        eol,
        &MapResolver::default(),
    )?;
    out.push_str(&format!("{indent}</{element_tag}>{eol}"));
    Ok(out)
}

fn write_edt_type_nodes(
    out: &mut String,
    nodes: &[crate::type_pattern::TypeNode],
    indent: &str,
    eol: &str,
) {
    for node in nodes {
        let name = if node.prefix.is_empty() {
            node.tag.to_owned()
        } else {
            format!("{}:{}", node.prefix, node.tag)
        };
        if node.children.is_empty() {
            if node.text.is_empty() {
                out.push_str(&format!("{indent}<{name}/>{eol}"));
            } else {
                out.push_str(&format!(
                    "{indent}<{name}>{}</{name}>{eol}",
                    escape_xml(&node.text)
                ));
            }
        } else {
            out.push_str(&format!("{indent}<{name}>{eol}"));
            write_edt_type_nodes(out, &node.children, &format!("{indent}  "), eol);
            out.push_str(&format!("{indent}</{name}>{eol}"));
        }
    }
}

/// Decodes a standalone XML fragment for an inline EDT entity (such as
/// `<languages uuid="...">...</languages>`) into [`IrObject`].
pub fn decode_edt_inline_entity(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    decode_edt_mdo(bytes, kind, profile)
}

/// Reads an ordinary module before applying the implicit EDT value of
/// ClientOrdinaryApplication. As with Designer XML, a missing field is absent
/// from the input map and an explicit reset is `Some(IrValue::Bool(false))`.
pub fn decode_common_module_input(bytes: &[u8], profile: ProfileId) -> Result<IrObject> {
    let doc = parse_xml_root(bytes)?;
    if doc.local != ObjectKind::CommonModule.xml_name() {
        bail!("expected an EDT CommonModule");
    }
    let input = decode_edt_node_preserving(
        &doc,
        ObjectKind::CommonModule,
        profile,
        &MapResolver::default(),
        Some(ibcmd_format_schema::common_module::F_CLIENT_ORDINARY_APPLICATION),
    )?;
    validate_profile_compatibility(&input, profile)?;
    Ok(input)
}

/// Decodes an EDT `.mdo` document into [`IrObject`] using `ResolvedSchema`,
/// automatically restoring EDT's declared implicit defaults for omitted fields.
/// Qualified CommonCommand group and picture names stay unbound until an
/// indexed writer resolves them. Use the resolver variant for eager binding.
pub fn decode_edt_mdo(bytes: &[u8], kind: ObjectKind, profile: ProfileId) -> Result<IrObject> {
    decode_edt_mdo_with_resolver(
        bytes,
        kind,
        profile,
        &crate::command_storage::StandaloneText,
    )
}

/// Decodes EDT `.mdo` XML with an explicit reference/type resolver.
pub fn decode_edt_mdo_with_resolver(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let doc = parse_xml_root(bytes)?;
    if matches!(kind, ObjectKind::Enum | ObjectKind::EnumValue) {
        let values = if kind == ObjectKind::Enum {
            doc.children.as_slice()
        } else {
            std::slice::from_ref(&doc)
        };
        for value in values.iter().filter(|item| item.child("color").is_some()) {
            for (prefix, uri) in [
                ("core", "http://g5.1c.ru/v8/dt/mcore"),
                ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
            ] {
                if !doc.namespaces.iter().any(|(p, u)| p == prefix && u == uri)
                    || (kind == ObjectKind::Enum
                        && value.namespaces.iter().any(|(p, _)| p == prefix))
                {
                    bail!("EnumValue.Color requires root xmlns:{prefix}=\"{uri}\"");
                }
            }
        }
    }
    if kind == ObjectKind::Enum {
        for entry in std::iter::once(&doc).chain(
            doc.children
                .iter()
                .filter(|entry| entry.local == "enumValues"),
        ) {
            let Some(controls) = entry.child("extension") else {
                continue;
            };
            let ancestors: &[&[(String, String)]] = &[&doc.namespaces, &entry.namespaces];
            let binding = controls
                .attr("xsi:type")
                .and_then(|value| value.split_once(':'));
            if controls.namespace_uri("xsi", ancestors)
                != Some("http://www.w3.org/2001/XMLSchema-instance")
                || binding.and_then(|(prefix, _)| controls.namespace_uri(prefix, ancestors))
                    != Some("http://g5.1c.ru/v8/dt/metadata/mdclass/extension")
            {
                bail!("invalid EDT enum extension namespace");
            }
        }
    }
    let object = decode_edt_node(&doc, kind, profile, resolver)?;
    validate_profile_compatibility(&object, profile)?;
    Ok(object)
}

fn db_children(kind: ObjectKind) -> impl Iterator<Item = (String, ObjectKind, bool)> {
    use ibcmd_format_schema::basic_tabular_section as ts;
    let collections = crate::db_object_codec::db_wire_spec(kind)
        .into_iter()
        .flat_map(|db| db.collections);
    collections
        .map(move |coll| {
            let mut tag = match (kind, coll.xml_tag) {
                (ObjectKind::ExternalDataSourceTable, "Field") => "tableField",
                _ => coll.xml_tag,
            }
            .to_owned();
            tag[..1].make_ascii_lowercase();
            tag.push('s');
            (tag, coll.kind.child_kind(), coll.kind.is_owned_ref())
        })
        .chain(ts::is_tabular_section_kind(kind).then(|| {
            (
                "attributes".to_owned(),
                ts::tabular_section_attribute_kind(kind),
                false,
            )
        }))
}

fn exchange_plan_item(node: &XmlNode) -> Result<crate::ir::ExchangePlanContentItemIr> {
    let leaf = |field: &XmlNode, tag: &str| -> Result<String> {
        if field.local != tag
            || !field.prefix.is_empty()
            || !field.namespaces.is_empty()
            || !field.attrs.is_empty()
            || !field.children.is_empty()
            || field.text.trim().is_empty()
        {
            bail!("ExchangePlan.Content expects a text-only <{tag}>");
        }
        Ok(field.text.clone())
    };
    if !node.prefix.is_empty()
        || !node.attrs.is_empty()
        || !node.namespaces.is_empty()
        || !node.text.trim().is_empty()
    {
        bail!("invalid ExchangePlan.Content");
    }
    let (md, mode) = match node.children.as_slice() {
        [md] => (md, None),
        [md, mode] => (md, Some(leaf(mode, "autoRecord")?)),
        _ => bail!("ExchangePlan.Content expects mdObject and optional autoRecord"),
    };
    Ok(crate::ir::ExchangePlanContentItemIr {
        md_object: leaf(md, "mdObject")?,
        auto_record: mode,
    })
}

fn decode_edt_node(
    doc: &XmlNode,
    kind: ObjectKind,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_edt_node_preserving(doc, kind, profile, resolver, None)
}

fn decode_edt_node_preserving(
    doc: &XmlNode,
    kind: ObjectKind,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    preserve_absence: Option<ibcmd_format_schema::FieldId>,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let uuid = doc
        .attr("uuid")
        .ok_or_else(|| anyhow!("EDT .mdo <{}> missing uuid attribute", doc.local))?;
    let mut object = IrObject::new(kind, uuid);
    if kind == ObjectKind::ExchangePlan {
        let node = doc
            .attr("thisNode")
            .filter(|id| crate::wire::is_uuid(id))
            .ok_or_else(|| anyhow!("invalid or missing ExchangePlan thisNode"))?;
        object.this_node = Some(node.to_ascii_lowercase());
    }

    // Pre-populate repeated/localized accumulators.
    let mut localized_acc: std::collections::BTreeMap<ibcmd_format_schema::FieldId, LocalizedText> =
        std::collections::BTreeMap::new();
    let mut list_acc: std::collections::BTreeMap<ibcmd_format_schema::FieldId, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut xdto_pkg_acc: std::collections::BTreeMap<
        ibcmd_format_schema::FieldId,
        Vec<XdtoPackageRef>,
    > = std::collections::BTreeMap::new();
    let mut kv_acc: std::collections::BTreeMap<
        ibcmd_format_schema::FieldId,
        Vec<(String, String)>,
    > = std::collections::BTreeMap::new();

    let mut ca_content_acc: std::collections::BTreeMap<
        ibcmd_format_schema::FieldId,
        Vec<crate::ir::CommonAttributeContentItemIr>,
    > = std::collections::BTreeMap::new();
    let mut links_acc: std::collections::BTreeMap<
        ibcmd_format_schema::FieldId,
        Vec<crate::ir::ChoiceParameterLinkIr>,
    > = std::collections::BTreeMap::new();
    let mut params_acc: std::collections::BTreeMap<
        ibcmd_format_schema::FieldId,
        Vec<crate::ir::ChoiceParameterIr>,
    > = std::collections::BTreeMap::new();

    let mut sections = Vec::new();
    let mut attrs = Vec::new();
    let mut chars = Vec::new();
    let extension = doc.child("extension");
    for child in &doc.children {
        if kind == ObjectKind::ExchangePlan && child.local == exchange_plan::CONTENT.edt_tag {
            object
                .exchange_plan_content
                .push(exchange_plan_item(child)?);
            continue;
        }
        if child.local == "extension" {
            continue;
        }
        if child.local == "producedTypes" && !schema.produced_types.is_empty() {
            for entry in &child.children {
                let Some(spec) = schema
                    .produced_types
                    .iter()
                    .find(|spec| spec.edt_tag == entry.local)
                else {
                    continue;
                };
                let type_id = entry
                    .attr("typeId")
                    .ok_or_else(|| anyhow!("EDT <{}> missing typeId", entry.local))?;
                let value_id = entry
                    .attr("valueTypeId")
                    .ok_or_else(|| anyhow!("EDT <{}> missing valueTypeId", entry.local))?;
                object.set_generated_type(spec.category, type_id, value_id);
            }
            continue;
        }
        if let Some((_, child_kind, owned)) =
            db_children(kind).find(|(tag, _, _)| *tag == child.local)
        {
            if child_kind == ObjectKind::Recalculation && child.attr("uuid").is_some() {
                let item = decode_edt_node(child, child_kind, profile, resolver)?;
                object.owned_refs.push(crate::ir::OwnedChildRefIr {
                    kind: child_kind,
                    xml_tag: child_kind.xml_name().to_owned(),
                    short_name: item.name().to_owned(),
                    uuid: item.uuid.clone(),
                });
                object.children.push(item);
            } else if owned {
                let mut name = child.text.trim();
                if kind == ObjectKind::ExternalDataSource && name.contains('.') {
                    let prefix = format!(
                        "ExternalDataSource.{}.{}.",
                        doc.child_text("name").unwrap_or_default(),
                        child_kind.xml_name()
                    );
                    name = name.strip_prefix(&prefix).ok_or_else(|| {
                        anyhow!("invalid external data source child reference {name}")
                    })?;
                }
                object.owned_refs.push(crate::ir::OwnedChildRefIr {
                    kind: child_kind,
                    xml_tag: child_kind.xml_name().to_owned(),
                    short_name: name.to_owned(),
                    uuid: String::new(),
                });
            } else {
                object
                    .children
                    .push(decode_edt_node(child, child_kind, profile, resolver)?);
            }
            continue;
        }
        let owned_kind = match (kind, child.local.as_str()) {
            (ObjectKind::FilterCriterion | ObjectKind::SettingsStorage, "forms") => {
                Some(ObjectKind::Form)
            }
            (ObjectKind::SettingsStorage, "templates") => Some(ObjectKind::Template),
            _ => None,
        };
        if let Some(kind) = owned_kind {
            object.owned_refs.push(crate::ir::OwnedChildRefIr {
                kind,
                xml_tag: kind.xml_name().to_owned(),
                short_name: child.text.trim().to_owned(),
                uuid: String::new(),
            });
            continue;
        }
        if schema.child_edt_tag == Some(child.local.as_str()) {
            object.child_names.push(child.text.trim().to_owned());
            continue;
        }
        if let Some(child_spec) = schema
            .inline_children
            .iter()
            .find(|spec| spec.edt_tag == child.local)
        {
            let child_obj = decode_edt_node(child, child_spec.kind, profile, resolver)?;
            object.children.push(child_obj);
            continue;
        }
        let Some(spec) = schema.field_by_edt(&child.local) else {
            bail!(
                "{kind:?}@{profile:?}: unrecognized EDT .mdo element <{}>",
                child.local
            );
        };
        match spec.value_kind {
            ValueKind::Localized => {
                if extension.is_some()
                    && matches!(kind, ObjectKind::Enum | ObjectKind::EnumValue)
                    && spec.id == F_SYNONYM
                {
                    if object.get(spec.id).is_some() {
                        bail!("{kind:?}: duplicate empty synonym override");
                    }
                    if child.children.is_empty()
                        && child.text.trim().is_empty()
                        && child.attrs.is_empty()
                    {
                        if localized_acc.contains_key(&spec.id) {
                            bail!("{kind:?}: empty synonym override after localized entries");
                        }
                        object.set(spec.id, IrValue::Localized(Vec::new()));
                        continue;
                    }
                }
                let (key, value) = decode_edt_localized_entry(child)?;
                localized_acc.entry(spec.id).or_default().push((key, value));
            }
            ValueKind::DesignTimeRefList { expected_kind }
            | ValueKind::CompactDesignTimeRefList { expected_kind } => {
                let text = child.text.trim();
                if let Some(expected) = expected_kind
                    && !text.starts_with(&format!("{expected}."))
                {
                    bail!(
                        "EDT <{}> expected `{expected}.*`, got `{text}`",
                        child.local
                    );
                }
                list_acc.entry(spec.id).or_default().push(text.to_owned());
            }
            ValueKind::XdtoQName { .. } => {
                let name = child
                    .child_text("name")
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
                let namespace = child
                    .child_text("nsUri")
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
                object.set(spec.id, IrValue::XdtoQName { namespace, name });
            }
            ValueKind::XdtoPackageList => {
                let value = child
                    .child_text("value")
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
                let xsi_type = child.xsi_type_attr();
                let entry = match xsi_type {
                    Some("core:ReferenceValue") => XdtoPackageRef::Reference(value),
                    Some("core:StringValue") => XdtoPackageRef::Namespace(value),
                    other => bail!("EDT <{}> unsupported xsi:type {other:?}", child.local),
                };
                xdto_pkg_acc.entry(spec.id).or_default().push(entry);
            }
            ValueKind::KeyValueStringList => {
                let (key, value) = decode_edt_localized_entry(child)?;
                kv_acc.entry(spec.id).or_default().push((key, value));
            }
            ValueKind::FieldRefList => {
                list_acc
                    .entry(spec.id)
                    .or_default()
                    .push(child.text.trim().to_owned());
            }
            ValueKind::EnumList(map) => {
                let text = child.text.trim();
                let entry = map
                    .from_edt(Some(text))
                    .or_else(|| map.from_xml(Some(text)))
                    .ok_or_else(|| {
                        anyhow!("EDT <{}> unsupported enum value `{text}`", child.local)
                    })?;
                if let Some(xml) = entry.xml {
                    list_acc.entry(spec.id).or_default().push(xml.to_owned());
                }
            }
            ValueKind::FunctionalOptionContent => {
                list_acc
                    .entry(spec.id)
                    .or_default()
                    .push(child.text.trim().to_owned());
            }
            ValueKind::CommonAttributeContent => {
                ca_content_acc
                    .entry(spec.id)
                    .or_default()
                    .push(crate::typed_value::decode_common_attribute_content_item_edt(child)?);
            }
            ValueKind::Picture => {
                object.set(
                    spec.id,
                    IrValue::Picture(crate::picture_codec::decode_edt_node(child)?),
                );
            }
            ValueKind::EnumValueColor => {
                if object.get(spec.id).is_some()
                    || !child.prefix.is_empty()
                    || !child.namespaces.is_empty()
                    || !child.text.trim().is_empty()
                    || child.attrs.len() != 1
                    || child.attr("xsi:type").is_none()
                    || child.children.iter().any(|leaf| {
                        !leaf.prefix.is_empty()
                            || !leaf.namespaces.is_empty()
                            || !leaf.attrs.is_empty()
                            || !leaf.children.is_empty()
                    })
                {
                    bail!("invalid EDT EnumValue.Color");
                }
                let color = crate::style_codec::decode_color_edt(child, spec.id.0)?;
                check_enum_color(&color)?;
                object.set(
                    spec.id,
                    IrValue::Str(crate::style_codec::encode_color_designer(&color, resolver)?),
                );
            }
            ValueKind::Color => {
                object.set(
                    spec.id,
                    IrValue::Color(crate::style_codec::decode_color_edt(child, &child.local)?),
                );
            }
            ValueKind::StyleValue => {
                object.set(
                    spec.id,
                    IrValue::StyleValue(crate::style_codec::decode_style_value_edt(
                        child,
                        &child.local,
                    )?),
                );
            }
            ValueKind::TypeDescription => {
                let pattern = crate::type_pattern::decode_edt(child, resolver)?;
                object.set(spec.id, IrValue::TypePattern(pattern));
            }
            ValueKind::TypedValue => {
                let value = crate::typed_value::decode_typed_value_edt(child, resolver)?;
                object.set(spec.id, IrValue::TypedValue(value));
            }
            ValueKind::ChoiceParameterLinks => {
                links_acc
                    .entry(spec.id)
                    .or_default()
                    .push(crate::typed_value::decode_choice_parameter_link_edt(child)?);
            }
            ValueKind::ChoiceParameters => {
                params_acc.entry(spec.id).or_default().push(
                    crate::typed_value::decode_choice_parameter_edt(child, resolver)?,
                );
            }
            ValueKind::LinkByType => {
                let link = crate::typed_value::decode_link_by_type_edt(child)?;
                if kind == ObjectKind::ExternalDataSourceCubeResource && link.is_some() {
                    bail!("ExternalDataSourceCubeResource cannot store LinkByType");
                }
                object.set(spec.id, IrValue::LinkByType(link));
            }
            ValueKind::StandardTabularSections => {
                sections.push(properties::read_section(child, resolver)?)
            }
            ValueKind::StandardAttributes => attrs.push(read_standard(child, resolver)?),
            ValueKind::Characteristics => chars.push(read_characteristic(child, resolver)?),
            other => {
                let value = IrValue::parse_text(other, Some(&child.text))?;
                object.set(spec.id, value);
            }
        }
    }

    for (id, pairs) in localized_acc {
        object.set(id, IrValue::Localized(pairs));
    }
    for (id, items) in list_acc {
        let value = match schema.field(id).map(|s| s.value_kind) {
            Some(ValueKind::FieldRefList) => IrValue::FieldRefList(items),
            Some(ValueKind::EnumList(_)) => IrValue::EnumList(items),
            _ => IrValue::RefList(items),
        };
        object.set(id, value);
    }
    for (id, items) in xdto_pkg_acc {
        object.set(id, IrValue::XdtoPackages(items));
    }
    for (id, pairs) in kv_acc {
        object.set(id, IrValue::KeyValueStrings(pairs));
    }

    for (id, items) in ca_content_acc {
        object.set(id, IrValue::CommonAttributeContent(items));
    }
    for (id, links) in links_acc {
        object.set(id, IrValue::ChoiceParameterLinks(links));
    }
    for (id, params) in params_acc {
        object.set(id, IrValue::ChoiceParameters(params));
    }

    let adopted = object.adopted_db_extension();
    if kind == ObjectKind::EnumValue
        && extension.is_none()
        && (adopted.is_some() || doc.attr("extendedConfigurationObject").is_some())
    {
        bail!("incomplete adopted EnumValue binding");
    }
    let mut enum_manager = false;
    if let Some(controls) = extension {
        let class = adopted.ok_or_else(|| anyhow!("{kind:?}: unexpected EDT extension"))?;
        if controls.xsi_type_attr().and_then(|t| t.rsplit(':').next()) != Some(class) {
            bail!("{kind:?}: expected EDT {class}");
        }
        if matches!(kind, ObjectKind::Enum | ObjectKind::EnumValue) {
            if controls.child("synonym").is_some() != doc.child("synonym").is_some() {
                bail!("{kind:?}: EDT synonym and control disagree");
            }
            if kind == ObjectKind::EnumValue
                && doc
                    .attr("extendedConfigurationObject")
                    .is_none_or(|id| id.eq_ignore_ascii_case(&object.uuid))
            {
                bail!("invalid adopted EnumValue binding");
            }
            // EDT may include an inherited UseStandardCommands without its checked control.
            if kind == ObjectKind::Enum && controls.child("useStandardCommands").is_none() {
                object
                    .fields
                    .remove(&ibcmd_format_schema::basic_db_object::F_USE_STANDARD_COMMANDS);
            }
        }
        for control in &controls.children {
            if matches!(kind, ObjectKind::Enum | ObjectKind::EnumValue)
                && control.local == "synonym"
            {
                if control.text.trim() != "Extended" {
                    bail!("{kind:?}: unsupported synonym control");
                }
                continue;
            }
            if kind == ObjectKind::Enum
                && control.local == "managerModule"
                && control.text.trim() == "Extended"
            {
                enum_manager = true;
                continue;
            }
            if class == "BasicFeatureExtension" && control.local == "typeExtension" {
                if object
                    .get(F_TYPE)
                    .and_then(IrValue::as_type_pattern)
                    .is_some_and(|pattern| !crate::type_pattern::is_empty_pattern(pattern))
                {
                    bail!("{kind:?}: conflicting EDT attribute types");
                }
                let pattern = crate::type_pattern::decode_edt_type_extension(control, resolver)?;
                object.set(F_TYPE, IrValue::TypePattern(pattern));
                continue;
            }
            if control.text.trim() != "Checked"
                || schema
                    .field_by_edt(&control.local)
                    .filter(|field| field.id != F_TYPE)
                    .and_then(|field| db_control_id(kind, field))
                    .is_none()
            {
                bail!(
                    "{kind:?}: unsupported EDT extension control {}",
                    control.local
                );
            }
        }
        let base = doc.attr("extendedConfigurationObject");
        if controls.child("extendedConfigurationObject").is_some() != base.is_some() {
            bail!("{kind:?}: EDT extension binding and control disagree");
        }
        if let Some(uuid) = base {
            object.set(F_EXTENDED_OBJECT, IrValue::Uuid(uuid.to_ascii_lowercase()));
        }
    }
    // Restore EDT implicit defaults for omitted fields declared in the schema.
    for spec in schema.edt_fields_iter() {
        let Some(edt) = spec.edt else {
            continue;
        };
        let control = if spec.id == F_TYPE {
            "typeExtension"
        } else {
            edt.tag
        };
        let checked = extension.is_some_and(|controls| controls.child(control).is_some());
        // EDT may carry a value inherited from the base. Only the controls
        // declare checked fields. MdObjectExtension has no line-length control,
        // so the explicit value itself distinguishes an override from omission.
        if adopted.is_some()
            && !checked
            && spec.id != F_LINE_NUMBER_LENGTH
            && db_control_id(kind, spec).is_some()
        {
            object.fields.remove(&spec.id);
            continue;
        }
        if object.get(spec.id).is_some()
            || (adopted.is_some() && !checked && object.inherited_db_field(spec))
        {
            continue;
        }
        match spec.value_kind {
            ValueKind::Localized => {
                object.set(spec.id, IrValue::Localized(Vec::new()));
            }
            ValueKind::DesignTimeRefList { .. }
            | ValueKind::CompactDesignTimeRefList { .. }
            | ValueKind::FunctionalOptionContent => {
                object.set(spec.id, IrValue::RefList(Vec::new()));
            }
            ValueKind::CommonAttributeContent => {
                object.set(spec.id, IrValue::CommonAttributeContent(Vec::new()));
            }
            ValueKind::XdtoQName { .. } => {
                object.set(
                    spec.id,
                    IrValue::XdtoQName {
                        namespace: String::new(),
                        name: String::new(),
                    },
                );
            }
            ValueKind::XdtoPackageList => {
                object.set(spec.id, IrValue::XdtoPackages(Vec::new()));
            }
            ValueKind::KeyValueStringList => {
                object.set(spec.id, IrValue::KeyValueStrings(Vec::new()));
            }
            ValueKind::FieldRefList => {
                object.set(spec.id, IrValue::FieldRefList(Vec::new()));
            }
            ValueKind::EnumList(_) => {
                object.set(spec.id, IrValue::EnumList(Vec::new()));
            }
            ValueKind::StandardTabularSections => {
                if !sections.is_empty() {
                    object.set(
                        spec.id,
                        IrValue::StandardTabularSections(std::mem::take(&mut sections)),
                    );
                }
            }
            ValueKind::StandardAttributes => {
                if checked || !attrs.is_empty() {
                    object.set(
                        spec.id,
                        IrValue::StandardAttributes(std::mem::take(&mut attrs)),
                    );
                }
            }
            ValueKind::Characteristics => {
                object.set(
                    spec.id,
                    IrValue::Characteristics(std::mem::take(&mut chars)),
                );
            }
            ValueKind::Picture => {
                object.set(spec.id, IrValue::Picture(PictureIr::Empty));
            }
            ValueKind::TypeDescription => {
                object.set(
                    spec.id,
                    IrValue::TypePattern(ibcmd_restructure::brace::Brace::List(vec![
                        ibcmd_restructure::brace::Brace::str("Pattern"),
                    ])),
                );
            }
            ValueKind::TypedValue => {
                object.set(
                    spec.id,
                    IrValue::TypedValue(crate::ir::TypedValueIr::Undefined),
                );
            }
            ValueKind::ChoiceParameterLinks => {
                object.set(spec.id, IrValue::ChoiceParameterLinks(Vec::new()));
            }
            ValueKind::ChoiceParameters => {
                object.set(spec.id, IrValue::ChoiceParameters(Vec::new()));
            }
            ValueKind::LinkByType => {
                object.set(spec.id, IrValue::LinkByType(None));
            }
            ValueKind::CommandGroup
            | ValueKind::DesignTimeRef { .. }
            | ValueKind::WrappedDesignTimeRef { .. } => {
                object.set(spec.id, IrValue::Ref(String::new()));
            }
            ValueKind::Shortcut | ValueKind::Handler | ValueKind::EventName => {
                object.set(spec.id, IrValue::Str(String::new()));
            }
            other => {
                // Both the tuple and Designer XML writers already resolve the
                // schema default. Preserve omission until then, so a descriptor
                // update cannot mistake an absent tag for an explicit reset.
                if preserve_absence == Some(spec.id)
                    && !object.is_adopted()
                    && edt.implicit_default == spec.xml.default_xml
                {
                    continue;
                }
                if let Some(default_val) = edt.implicit_default {
                    object.set(spec.id, IrValue::parse_text(other, Some(default_val))?);
                }
            }
        }
    }

    crate::command_storage::bind_command(&mut object, resolver)?;
    crate::service_storage::bind(&mut object, resolver)?;
    let mut header = crate::ir::header_from_fields(&object, schema, &object.uuid);
    if enum_manager {
        let guid = ibcmd_format_schema::extension_properties::guid_for("Enum", "ManagerModule")
            .expect("Enum manager module");
        header
            .property_states
            .push((guid.into(), crate::PropertyState::Extended));
    }
    object.header = Some(header);
    Ok(object)
}

fn decode_edt_localized_entry(node: &XmlNode) -> Result<(String, String)> {
    let key = node
        .child("key")
        .ok_or_else(|| anyhow!("EDT localized element <{}> missing <key>", node.local))?
        .text
        .clone();
    let value = node
        .child("value")
        .map(|v| v.text.clone())
        .unwrap_or_default();
    Ok((key, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_format_schema::role as role_schema;
    use ibcmd_format_schema::{FieldId, SchemaRevision};

    fn schema_with_v4_field() -> (ResolvedSchema, FieldId) {
        let mut schema = ResolvedSchema::resolve(ObjectKind::Role, ProfileId::V8_3_27);
        let mut future = schema
            .fields
            .iter()
            .find(|field| field.id == role_schema::F_COMMENT)
            .copied()
            .expect("Role Comment field");
        future.id = FieldId("Role.FutureV4Field");
        future.since = SchemaRevision::V4;
        future.xml.tag = "FutureV4Field";
        future.edt = Some(ibcmd_format_schema::EdtBinding {
            tag: "futureV4Field",
            implicit_default: None,
            list_mode: EdtListMode::None,
        });
        let id = future.id;
        schema.fields.push(future);
        schema.edt_order.push(id);
        (schema, id)
    }

    #[test]
    fn mdo_writer_downgrades_by_dropping_v4_properties() {
        let (schema, future_id) = schema_with_v4_field();
        let mut object = IrObject::new(ObjectKind::Role, "00090429-5429-451f-ab46-3a46bc232a60");
        object.set(role_schema::F_NAME, IrValue::Str("Роль".to_owned()));
        object.set(
            role_schema::F_SYNONYM,
            IrValue::Localized(vec![("ru".to_owned(), "Роль".to_owned())]),
        );
        object.set(role_schema::F_COMMENT, IrValue::Str(String::new()));
        object.set(future_id, IrValue::Str("future".to_owned()));

        let v3 = encode_edt_mdo_with_schema(
            &object,
            &schema.for_target(SchemaRevision::V3),
            "\n",
            &MapResolver::default(),
        )
        .unwrap();
        assert!(!v3.contains("futureV4Field"), "{v3}");

        let v4 = encode_edt_mdo_with_schema(
            &object,
            &schema.for_target(SchemaRevision::V4),
            "\n",
            &MapResolver::default(),
        )
        .unwrap();
        assert!(v4.contains("<futureV4Field>future</futureV4Field>"), "{v4}");
    }
}
