//! Single-pass, schema-driven CF/1CD/SQL brace codec (`Brace <-> IrObject`).
//!
//! Reads and writes revision slots directly from [`ResolvedSchema`] with no
//! intermediate `2.21 -> 2.20` down-conversion.

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_format_schema::{
    BraceSlot, DESIGN_TIME_REFERENCE_CLASS_ID, ObjectKind, ProfileId, ResolvedSchema,
    SlotAccounting, ValueKind, form as form_schema, role,
};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use ibcmd_restructure::brace_list;
use ibcmd_restructure::configuration_service::CompatibilityMode;

use crate::ir::{
    GeneratedTypeIr, IrObject, IrValue, LocalizedText, RefResolver, XdtoPackageRef,
    check_profile_representability, check_schema_representability, validate_profile_compatibility,
};
use crate::wire::{
    as_atom, as_i64, as_list, as_str, decode_localized_pairs, encode_localized, is_uuid, item,
    localized_list, to_lf,
};

pub(crate) fn parse_const_default(raw: &str) -> Result<Brace> {
    let wrapped = format!("{{{raw}}}");
    let list = ibcmd_restructure::brace::parse_row(wrapped.as_bytes())?;
    let mut items = match list {
        Brace::List(items) => items,
        _ => bail!("const default wrapper did not parse as list"),
    };
    if items.len() != 1 {
        bail!("const default `{raw}` parsed into {} items", items.len());
    }
    Ok(items.remove(0))
}

fn as_u64(node: &Brace, label: &str) -> Result<u64> {
    as_atom(node, label)?
        .parse::<u64>()
        .map_err(|_| anyhow!("{label}: expected unsigned integer"))
}

fn to_crlf(text: &str) -> String {
    if text.contains('\n') {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
}

fn decode_localized(node: &Brace, label: &str) -> Result<LocalizedText> {
    let (items, count) = localized_list(node, label)?;
    let expected = count
        .checked_mul(2)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| anyhow!("{label}: localized count overflow"))?;
    if items.len() != expected {
        bail!(
            "{label}: localized list declares {count} pairs, found {} items",
            items.len()
        );
    }
    decode_localized_pairs(&items[1..], |v| as_str(v, label))
}

/// Some metadata lists accept more than one class of object. Only the
/// class component participates in the comparison.
pub(crate) fn reference_list_accepts(kinds: &str, name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(kind, _)| kinds.split('|').any(|candidate| candidate == kind))
}

fn decode_design_time_ref_list(
    node: &Brace,
    expected_kind: Option<&str>,
    resolver: &dyn RefResolver,
    allow_unresolved: bool,
    label: &str,
) -> Result<Vec<String>> {
    decode_reference_ids(node, label)?
        .into_iter()
        .map(|uuid| {
            let uuid = uuid.to_ascii_lowercase();
            match resolver.name_of(&uuid) {
                Some(name) => {
                    if let Some(kind) = expected_kind
                        && !reference_list_accepts(kind, name)
                    {
                        bail!("{label}: expected `{kind}.*`, resolved `{name}`");
                    }
                    Ok(name.to_owned())
                }
                // Untyped configuration membership still requires a tree entry.
                None if allow_unresolved
                    || (expected_kind.is_some() && resolver.absent_object(&uuid) == Some(true)) =>
                {
                    Ok(uuid)
                }
                None => bail!("{label}: unresolved object uuid `{uuid}`"),
            }
        })
        .collect()
}

fn decode_reference_ids(node: &Brace, label: &str) -> Result<Vec<String>> {
    let items = as_list(node, label)?;
    if as_i64(item(items, 0, label)?, label)? != 0 {
        bail!("{label}: design-time ref list must start with 0");
    }
    if items.len() == 1 {
        return Ok(Vec::new());
    }
    let count = usize::try_from(as_i64(item(items, 1, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative design-time ref count"))?;
    let expected_len = 2usize
        .checked_add(count)
        .ok_or_else(|| anyhow!("{label}: ref count overflow"))?;
    if items.len() != expected_len {
        bail!(
            "{label}: ref list declares {count} items, holds {}",
            items.len().saturating_sub(2)
        );
    }
    items[2..]
        .iter()
        .map(|entry| decode_reference_id(entry, label))
        .collect()
}

fn decode_reference_id(entry: &Brace, label: &str) -> Result<String> {
    let fields = as_list(entry, label)?;
    let [marker, class, payload] = fields else {
        bail!(
            "{label}: ref entry must have 3 fields, got {}",
            fields.len()
        );
    };
    if as_str(marker, label)? != "#" || as_atom(class, label)? != DESIGN_TIME_REFERENCE_CLASS_ID {
        bail!("{label}: invalid design-time reference header");
    }
    let [version, target] = as_list(payload, label)? else {
        bail!("{label}: invalid design-time reference target");
    };
    let id = as_atom(target, label)?;
    if as_i64(version, label)? != 1 {
        bail!("{label}: invalid design-time reference target");
    }
    Ok(id.to_owned())
}

fn encode_design_time_ref_list(
    names: &[String],
    expected_kind: Option<&str>,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    crate::typed_value::encode_metadata_ref_list(names, |name| {
        if expected_kind.is_some() && crate::typed_value::explicit_unbound_uuid(name, resolver) {
            return Ok(name.to_ascii_lowercase());
        }
        if let Some(kind) = expected_kind
            && !reference_list_accepts(kind, name)
        {
            bail!("{label}: expected `{kind}.*`, got `{name}`");
        }
        if let Some(resolved) = resolver.uuid_of(name) {
            return Ok(resolved.to_owned());
        }
        let raw = name.strip_prefix("0:").unwrap_or(name);
        if expected_kind.is_none() && is_uuid(raw) {
            return Ok(raw.to_owned());
        }
        bail!("{label}: unknown metadata reference `{name}`")
    })
}

fn decode_string_list(node: &Brace, label: &str) -> Result<Vec<String>> {
    let items = as_list(node, label)?;
    let count = usize::try_from(as_i64(item(items, 0, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative string list count"))?;
    let expected = 1usize
        .checked_add(count)
        .ok_or_else(|| anyhow!("{label}: string list count overflow"))?;
    if items.len() != expected {
        bail!(
            "{label}: string list declares {count} items, holds {}",
            items.len().saturating_sub(1)
        );
    }
    let mut out = Vec::with_capacity(count);
    for entry in &items[1..] {
        out.push(to_lf(as_str(entry, label)?));
    }
    Ok(out)
}

fn encode_string_list(values: &[String]) -> Brace {
    let mut items = Vec::with_capacity(1 + values.len());
    items.push(Brace::num(values.len() as i64));
    for value in values {
        items.push(Brace::str(to_crlf(value)));
    }
    Brace::list(items)
}

fn decode_key_value_string_list(node: &Brace, label: &str) -> Result<Vec<(String, String)>> {
    let items = as_list(node, label)?;
    let count = usize::try_from(as_i64(item(items, 0, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative key-value list count"))?;
    let expected = count
        .checked_mul(2)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| anyhow!("{label}: key-value list count overflow"))?;
    if items.len() != expected {
        bail!(
            "{label}: key-value list declares {count} pairs, found {} items",
            items.len()
        );
    }
    let mut out = Vec::with_capacity(count);
    for pair in items[1..].chunks_exact(2) {
        let key = to_lf(as_str(&pair[0], label)?);
        let value = to_lf(as_str(&pair[1], label)?);
        out.push((key, value));
    }
    Ok(out)
}

fn encode_key_value_string_list(pairs: &[(String, String)]) -> Brace {
    let mut items = Vec::with_capacity(1 + pairs.len() * 2);
    items.push(Brace::atom(pairs.len()));
    for (key, value) in pairs {
        items.push(Brace::str(to_crlf(key)));
        items.push(Brace::str(to_crlf(value)));
    }
    Brace::list(items)
}

fn decode_xdto_qname(node: &Brace, label: &str) -> Result<IrValue> {
    let items = as_list(node, label)?;
    if items.len() != 3 || as_i64(&items[0], label)? != 0 {
        bail!("{label}: XDTO QName must be a {{0, namespace, name}} triple");
    }
    Ok(IrValue::XdtoQName {
        namespace: as_str(&items[1], label)?.to_owned(),
        name: as_str(&items[2], label)?.to_owned(),
    })
}

fn encode_xdto_qname(value: &IrValue, label: &str) -> Result<Brace> {
    let IrValue::XdtoQName { namespace, name } = value else {
        bail!("{label}: expected XdtoQName value");
    };
    Ok(brace_list![
        Brace::num(0),
        Brace::str(namespace),
        Brace::str(name),
    ])
}

fn decode_command_group(node: &Brace, resolver: &dyn RefResolver, label: &str) -> Result<IrValue> {
    let items = as_list(node, label)?;
    if items.len() != 2 || as_i64(&items[0], label)? != 1 {
        bail!("{label}: command group must be a 1,uuid pair");
    }
    let uuid = as_atom(&items[1], label)?.to_ascii_lowercase();
    if !is_uuid(&uuid) {
        bail!("{label}: bad command group uuid {uuid:?}");
    }
    if uuid == NIL_UUID {
        return Ok(IrValue::Ref(String::new()));
    }
    let reference = ibcmd_format_schema::form_commands::COMMON_COMMAND_GROUPS
        .iter()
        .find_map(|(candidate, name)| (*candidate == uuid).then_some(*name))
        .map(str::to_owned)
        .or_else(|| resolver.name_of(&uuid).map(str::to_owned))
        .or_else(|| (resolver.absent_object(&uuid) == Some(true)).then(|| uuid.clone()))
        .unwrap_or_else(|| {
            format!(
                "{}{uuid}",
                ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX
            )
        });
    Ok(IrValue::Ref(reference))
}

fn encode_command_group(value: &IrValue, resolver: &dyn RefResolver, label: &str) -> Result<Brace> {
    let IrValue::Ref(reference) = value else {
        bail!("{label}: command group expects a reference");
    };
    let reference = reference.trim();
    let uuid = if reference.is_empty() {
        NIL_UUID.to_owned()
    } else if let Some((uuid, _)) = ibcmd_format_schema::form_commands::COMMON_COMMAND_GROUPS
        .iter()
        .find(|(_, name)| *name == reference)
    {
        (*uuid).to_owned()
    } else if crate::typed_value::explicit_unbound_uuid(reference, resolver) {
        reference.to_ascii_lowercase()
    } else if reference.starts_with("CommandGroup.") {
        resolver
            .uuid_of(reference)
            .ok_or_else(|| anyhow!("{label}: unknown command group `{reference}`"))?
            .to_ascii_lowercase()
    } else if let Some(uuid) =
        reference.strip_prefix(ibcmd_format_schema::common_command::EXPLICIT_UUID_REFERENCE_PREFIX)
    {
        uuid.to_ascii_lowercase()
    } else {
        bail!("{label}: unsupported command group `{reference}`");
    };
    if !is_uuid(&uuid) {
        bail!("{label}: bad command group uuid {uuid:?}");
    }
    Ok(brace_list![Brace::num(1), Brace::uuid(&uuid)])
}

fn decode_shortcut(node: &Brace, label: &str) -> Result<IrValue> {
    let items = as_list(node, label)?;
    if items.len() != 3 || as_i64(&items[0], label)? != 0 {
        bail!("{label}: shortcut must be a 0,key,modifiers tuple");
    }
    let key = as_i64(&items[1], label)?;
    let mask = as_i64(&items[2], label)?;
    if key == 0 {
        return Ok(IrValue::Str(String::new()));
    }
    let key = u16::try_from(key).map_err(|_| anyhow!("{label}: unknown shortcut key {key}"))?;
    let mask = u16::try_from(mask).unwrap_or(0);
    let text = ibcmd_format_schema::form::format_shortcut_tuple(
        key,
        mask,
        ibcmd_format_schema::form::ShortcutKeySet::Extended,
    )
    .ok_or_else(|| anyhow!("{label}: unknown shortcut key {key}"))?;
    Ok(IrValue::Str(text))
}

fn encode_shortcut(value: &IrValue, label: &str) -> Result<Brace> {
    let IrValue::Str(text) = value else {
        bail!("{label}: shortcut expects text");
    };
    let text = text.trim();
    if text.is_empty() {
        return Ok(brace_list![Brace::num(0), Brace::num(0), Brace::num(0)]);
    }
    let raw = ibcmd_format_schema::form::format_shortcut_value(text)
        .ok_or_else(|| anyhow!("{label}: unsupported shortcut `{text}`"))?;
    ibcmd_restructure::brace::parse_row(raw.as_bytes())
}

fn decode_type_pattern(node: &Brace, label: &str) -> Result<IrValue> {
    let items = as_list(node, label)?;
    if items.first().and_then(Brace::as_str) != Some("Pattern") {
        bail!("{label}: type description must start with Pattern");
    }
    Ok(IrValue::TypePattern(Brace::List(items.to_vec())))
}

fn encode_type_pattern(value: &IrValue, label: &str) -> Result<Brace> {
    let IrValue::TypePattern(pattern) = value else {
        bail!("{label}: type description expects a Pattern value");
    };
    Ok(pattern.clone())
}

fn decode_version_token(node: &Brace, label: &str, profile: ProfileId) -> Result<String> {
    let packed = as_i64(node, label)?;
    u32::try_from(packed)
        .ok()
        .and_then(|value| CompatibilityMode::stored_xml_name(value, profile).ok())
        .ok_or_else(|| anyhow!("{label}: unsupported packed compatibility version {packed}"))
}

fn encode_version_token(token: &str, label: &str, profile: ProfileId) -> Result<Brace> {
    let mode = CompatibilityMode::from_xml_for(token, profile)
        .ok_or_else(|| anyhow!("{label}: invalid compatibility token `{token}`"))?;
    Ok(Brace::num(i64::from(mode.packed())))
}

/// Configuration and BasicForm store the same typed ApplicationUsePurpose list.
fn decode_use_purposes(
    node: &Brace,
    map: &ibcmd_format_schema::ValueMap,
    label: &str,
) -> Result<IrValue> {
    use ibcmd_format_schema::configuration_root::USE_PURPOSE_CLASS_ID;
    let [count, entries @ ..] = as_list(node, label)? else {
        bail!("{label}: missing count");
    };
    let count = usize::try_from(as_i64(count, label)?)
        .map_err(|_| anyhow!("{label}: invalid use purposes count"))?;
    if count != entries.len() {
        bail!("{label}: count mismatch");
    }
    let mut values = Vec::with_capacity(entries.len());
    for entry in entries {
        let [marker, class, code] = as_list(entry, label)? else {
            bail!("{label}: malformed entry");
        };
        if as_str(marker, label)? != "#"
            || !as_atom(class, label)?.eq_ignore_ascii_case(USE_PURPOSE_CLASS_ID)
        {
            bail!("{label}: unexpected entry type");
        }
        values.push(crate::typed_value::decode_enum_xml_str(code, map)?);
    }
    Ok(IrValue::EnumList(values))
}

/// Decode one physical member. An extension exposes only the properties
/// controlled by its header, so references in unrelated slots may be absent.
pub fn decode_record_field(
    node: &Brace,
    spec: &ibcmd_format_schema::FieldSpec,
    resolver: &dyn RefResolver,
) -> Result<IrValue> {
    use ibcmd_format_schema::configuration::{
        F_ADDITIONAL_DICTIONARIES, F_CONTENT, F_DEFAULT_ROLES, F_USE_PURPOSES,
    };
    let label = spec.id.0;
    if !matches!(spec.brace, BraceSlot::RecordField) {
        bail!("{label} is not a single record field");
    }
    match (spec.id, spec.value_kind) {
        (
            F_USE_PURPOSES | ibcmd_format_schema::basic_form::F_USE_PURPOSES,
            ValueKind::EnumList(map),
        ) => decode_use_purposes(node, map, label),
        (
            F_DEFAULT_ROLES
            | F_ADDITIONAL_DICTIONARIES
            | F_CONTENT
            | ibcmd_format_schema::configuration::F_RESTRICTION_ROLES,
            ValueKind::DesignTimeRefList { expected_kind },
        ) => {
            if as_list(node, label)?.len() < 2 {
                bail!("{label}: missing design-time list count");
            }
            // Only Content supports raw extension IDs without proof of absence.
            let allow_unresolved = spec.id == F_CONTENT && resolver.allow_raw_unresolved_refs();
            Ok(IrValue::RefList(decode_design_time_ref_list(
                node,
                expected_kind,
                resolver,
                allow_unresolved,
                label,
            )?))
        }
        _ => decode_field_value(node, spec.value_kind, resolver, label),
    }
}

fn encode_record_field(
    value: &IrValue,
    spec: &ibcmd_format_schema::FieldSpec,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    use ibcmd_format_schema::{
        configuration::F_USE_PURPOSES, configuration_root::USE_PURPOSE_CLASS_ID,
    };
    if matches!(
        spec.id,
        F_USE_PURPOSES | ibcmd_format_schema::basic_form::F_USE_PURPOSES
    ) && let (IrValue::EnumList(values), ValueKind::EnumList(map)) = (value, spec.value_kind)
    {
        let mut items = Vec::with_capacity(1 + values.len());
        items.push(Brace::num(values.len() as i64));
        for value in values {
            let code = crate::typed_value::encode_enum_wire(value, map, label)?;
            items.push(brace_list![
                Brace::str("#"),
                Brace::uuid(USE_PURPOSE_CLASS_ID),
                code
            ]);
        }
        return Ok(Brace::List(items));
    }
    encode_field_value(value, spec.value_kind, profile, resolver, label)
}

pub(crate) fn decode_field_value(
    node: &Brace,
    kind: ValueKind,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<IrValue> {
    match kind {
        ValueKind::Bool => Ok(IrValue::Bool(
            crate::typed_value::decode_bool_wire(node).with_context(|| label.to_owned())?,
        )),
        ValueKind::Int => Ok(IrValue::Int(as_i64(node, label)?)),
        ValueKind::UInt => Ok(IrValue::UInt(as_u64(node, label)?)),
        ValueKind::EnumValueColor => crate::application_codec::decode_color(node, resolver),
        ValueKind::Str => Ok(IrValue::Str(to_lf(as_str(node, label)?))),
        ValueKind::WrappedStr { trailing_const } => {
            let items = as_list(node, label)?;
            if items.len() != 2 {
                bail!(
                    "{label}: wrapped string must have 2 members, got {}",
                    items.len()
                );
            }
            let trailing = items[1].format_inline();
            if trailing != trailing_const {
                bail!(
                    "{label}: wrapped string trailing constant expected `{trailing_const}`, got `{trailing}`"
                );
            }
            Ok(IrValue::Str(to_lf(as_str(&items[0], label)?)))
        }
        ValueKind::Localized => Ok(IrValue::Localized(decode_localized(node, label)?)),
        ValueKind::Uuid => Ok(IrValue::Uuid(as_atom(node, label)?.to_ascii_lowercase())),
        ValueKind::DesignTimeRef { expected_kind } => {
            let uuid = as_atom(node, label)?.to_ascii_lowercase();
            let name = crate::typed_value::resolve_name_or_raw(&uuid, resolver)?;
            if !name.is_empty()
                && !is_uuid(&name)
                && let Some(expected) = expected_kind
                && !name.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, resolved `{name}`");
            }
            Ok(IrValue::Ref(name))
        }
        ValueKind::WrappedDesignTimeRef { expected_kind } => {
            let items = as_list(node, label)?;
            if items.len() != 2 || as_i64(&items[0], label)? != 1 {
                bail!("{label}: wrapped design-time ref must be {{1, <uuid>}}");
            }
            let uuid = as_atom(&items[1], label)?.to_ascii_lowercase();
            if !is_uuid(&uuid) {
                bail!("{label}: invalid wrapped design-time reference UUID");
            }
            let name = crate::typed_value::resolve_name_or_raw(&uuid, resolver)?;
            if !name.is_empty()
                && !is_uuid(&name)
                && let Some(expected) = expected_kind
                && !name.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, resolved `{name}`");
            }
            Ok(IrValue::Ref(name))
        }
        ValueKind::DesignTimeRefList { expected_kind }
        | ValueKind::CompactDesignTimeRefList { expected_kind } => {
            Ok(IrValue::RefList(decode_design_time_ref_list(
                node,
                expected_kind,
                resolver,
                resolver.allow_raw_unresolved_refs(),
                label,
            )?))
        }
        ValueKind::FunctionalOptionContent => Ok(IrValue::RefList(
            decode_functional_option_content(node, resolver, label)?,
        )),
        ValueKind::CommonAttributeContent => Ok(IrValue::CommonAttributeContent(
            crate::typed_value::decode_common_attribute_content_brace(node, resolver, label)?,
        )),
        ValueKind::EventName => {
            let native = as_str(node, label)?;
            let xml = ibcmd_format_schema::event_subscription::xml_event_name(native);
            Ok(IrValue::Str(xml.to_owned()))
        }
        ValueKind::Handler => {
            bail!("{label}: Handler requires HandlerModule/HandlerMethod slots")
        }
        ValueKind::XdtoQName { .. } => decode_xdto_qname(node, label),
        ValueKind::XdtoPackageList => {
            bail!("{label}: XdtoPackageList requires paired tuple slot decoding")
        }
        ValueKind::KeyValueStringList => Ok(IrValue::KeyValueStrings(
            decode_key_value_string_list(node, label)?,
        )),
        ValueKind::Picture => Ok(IrValue::Picture(crate::picture_codec::decode_brace(
            node, resolver, label,
        )?)),
        ValueKind::Color => Ok(IrValue::Color(crate::style_codec::decode_color_brace(
            node, resolver, label,
        )?)),
        ValueKind::StyleValue => Ok(IrValue::StyleValue(
            crate::style_codec::decode_style_value_brace(node, resolver, label)?,
        )),
        ValueKind::CommandGroup => decode_command_group(node, resolver, label),
        ValueKind::Shortcut => decode_shortcut(node, label),
        ValueKind::TypeDescription => decode_type_pattern(node, label),
        ValueKind::Enum(map) => Ok(IrValue::Enum(crate::typed_value::decode_enum_wire(
            node, map,
        )?)),
        // The configuration tuple and patch paths supply the actual profile.
        // Standalone fields retain the current platform convention.
        ValueKind::VersionToken => Ok(IrValue::Enum(Some(decode_version_token(
            node,
            label,
            ProfileId::V8_5_4,
        )?))),
        ValueKind::FieldRefList
        | ValueKind::StandardTabularSections
        | ValueKind::StandardAttributes
        | ValueKind::Characteristics
        | ValueKind::TypedValue
        | ValueKind::LinkByType
        | ValueKind::ChoiceParameterLinks
        | ValueKind::ChoiceParameters
        | ValueKind::EnumList(_) => {
            bail!("{label}: structured value kind {kind:?} requires DB object codec")
        }
    }
}

pub(crate) fn encode_field_value(
    value: &IrValue,
    kind: ValueKind,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    match (value, kind) {
        (IrValue::StoredList(list), kind) => {
            let mut node = encode_field_value(
                list.identities(),
                kind,
                profile,
                &crate::list_storage::StoredIds,
                label,
            )?;
            list.restore_wrapper(&mut node, kind, label)?;
            Ok(node)
        }
        (IrValue::Bool(b), ValueKind::Bool) => Ok(Brace::flag(*b)),
        (IrValue::Int(n), ValueKind::Int) => Ok(Brace::num(*n)),
        (IrValue::UInt(n), ValueKind::UInt) => Ok(Brace::atom(*n)),
        (IrValue::Str(s), ValueKind::EnumValueColor) => {
            crate::application_codec::encode_color(s, profile, resolver)
        }
        (IrValue::Str(s), ValueKind::Str) => Ok(Brace::str(to_crlf(s))),
        (IrValue::Str(s), ValueKind::WrappedStr { trailing_const }) => Ok(brace_list![
            Brace::str(to_crlf(s)),
            parse_const_default(trailing_const)?,
        ]),
        (IrValue::Localized(l), ValueKind::Localized) => Ok(encode_localized(l)),
        (IrValue::Uuid(u), ValueKind::Uuid) => Ok(Brace::uuid(u)),
        (IrValue::Ref(r), ValueKind::DesignTimeRef { expected_kind }) => {
            let trimmed = r.trim();
            if trimmed.is_empty() {
                return Ok(Brace::nil_uuid());
            }
            if !is_uuid(trimmed)
                && !trimmed.starts_with("0:")
                && let Some(expected) = expected_kind
                && !trimmed.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, got `{trimmed}`");
            }
            let uuid = crate::typed_value::resolve_uuid_or_explicit(trimmed, resolver)?;
            Ok(Brace::uuid(&uuid))
        }
        (IrValue::Ref(r), ValueKind::WrappedDesignTimeRef { expected_kind }) => {
            let trimmed = r.trim();
            if trimmed.is_empty() {
                return Ok(brace_list![Brace::num(1), Brace::nil_uuid()]);
            }
            if !is_uuid(trimmed)
                && !trimmed.starts_with("0:")
                && let Some(expected) = expected_kind
                && !trimmed.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, got `{trimmed}`");
            }
            let uuid = crate::typed_value::resolve_uuid_or_explicit(trimmed, resolver)?;
            Ok(brace_list![Brace::num(1), Brace::uuid(&uuid)])
        }
        (IrValue::RefList(refs), ValueKind::DesignTimeRefList { expected_kind }) => {
            encode_design_time_ref_list(refs, expected_kind, resolver, label)
        }
        (IrValue::RefList(refs), ValueKind::CompactDesignTimeRefList { expected_kind }) => {
            if refs.is_empty() {
                Ok(brace_list![Brace::num(0)])
            } else {
                encode_design_time_ref_list(refs, expected_kind, resolver, label)
            }
        }
        (IrValue::RefList(refs), ValueKind::FunctionalOptionContent) => {
            encode_functional_option_content(refs, resolver)
        }
        (IrValue::CommonAttributeContent(items), ValueKind::CommonAttributeContent) => {
            crate::typed_value::encode_common_attribute_content_brace(items, resolver, label)
        }
        (IrValue::Str(s), ValueKind::EventName) => {
            if s.trim().is_empty() {
                return Ok(Brace::str(""));
            }
            let native = ibcmd_schema::event_subscription::descriptor_native_event_name(s.trim())
                .ok_or_else(|| anyhow!("{label}: unknown event name `{s}`"))?;
            Ok(Brace::str(native))
        }
        (value, ValueKind::XdtoQName { .. }) => encode_xdto_qname(value, label),
        (IrValue::XdtoPackages(items), ValueKind::XdtoPackageList) => {
            let refs = items
                .iter()
                .filter_map(|entry| match entry {
                    XdtoPackageRef::Namespace(_) => None,
                    XdtoPackageRef::Uuid(id) => Some(Ok(id.clone())),
                    XdtoPackageRef::Reference(name) => {
                        Some(crate::service_storage::package_uuid(name, resolver))
                    }
                })
                .collect::<Result<Vec<_>>>()?;
            crate::typed_value::encode_metadata_ref_list(&refs, |uuid| {
                if !is_uuid(uuid) {
                    bail!("{label}: invalid XDTO package UUID");
                }
                Ok(uuid.to_owned())
            })
        }
        (IrValue::KeyValueStrings(pairs), ValueKind::KeyValueStringList) => {
            Ok(encode_key_value_string_list(pairs))
        }
        (IrValue::StoredCommandGroup(g), ValueKind::CommandGroup) => Ok(g.encode()),
        (IrValue::StoredPicture(p), ValueKind::Picture) => Ok(p.encode_current()),
        (IrValue::Picture(p), ValueKind::Picture) => {
            crate::picture_codec::encode_brace(p, resolver, label)
        }
        (IrValue::Color(c), ValueKind::Color) => {
            crate::style_codec::encode_color_brace(c, profile, resolver, label)
        }
        (IrValue::StyleValue(v), ValueKind::StyleValue) => {
            crate::style_codec::encode_style_value_brace(v, profile, resolver, label)
        }
        (value, ValueKind::CommandGroup) => encode_command_group(value, resolver, label),
        (value, ValueKind::Shortcut) => encode_shortcut(value, label),
        (value, ValueKind::TypeDescription) => encode_type_pattern(value, label),
        (IrValue::Enum(opt), ValueKind::Enum(map)) => {
            let entry = map
                .from_xml(opt.as_deref())
                .ok_or_else(|| anyhow!("{label}: unsupported enum value `{opt:?}`"))?;
            Ok(Brace::atom(entry.brace))
        }
        (IrValue::Enum(Some(tok)), ValueKind::VersionToken) => {
            encode_version_token(tok, label, profile)
        }
        _ => bail!("{label}: IR value {value:?} does not match schema kind {kind:?}"),
    }
}

// ---------------------------------------------------------------------------
// Generic header decoder/encoder (`{3,{1,0,<uuid>},"Name",<syn>,"Comment",0,0,<nil>,0}`)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Generic Tuple Codec (drives Subsystem, Configuration, etc. directly from schema)
// ---------------------------------------------------------------------------

/// 8.5.4 can read or patch an existing 8.5.1 root without adding the V79
/// suffix. The target schema still determines the compatibility checks.
fn stored_revision(items: &[Brace], schema: &ResolvedSchema) -> ibcmd_format_schema::RevisionSpec {
    use ibcmd_format_schema::configuration::V76;
    if schema.kind == ObjectKind::Configuration
        && schema.profile == ProfileId::V8_5_4
        && items.first().and_then(Brace::as_atom) == Some(V76.revision_tag)
    {
        V76
    } else {
        schema.revision
    }
}

/// Decodes a properties tuple directly using `schema.revision` + `schema.fields`.
///
/// Every slot in `schema.revision.slots` is checked:
/// - `RevisionTag` must equal `schema.revision.revision_tag`
/// - `Header` populates `uuid`, `Name`, `Synonym`, `Comment`, `ObjectBelonging`,
///   and `ExtendedConfigurationObject`
/// - `Field(id)` decodes into `IrObject.fields`
/// - `ConstDefault(expected)` is verified fail-closed
pub fn decode_tuple(
    tuple: &Brace,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let items = as_list(tuple, schema.kind.xml_name())?;
    decode_tuple_members(items, schema, &stored_revision(items, schema), resolver)
}

/// Decodes a properties tuple using an explicit historical or current
/// [`ibcmd_format_schema::RevisionSpec`] against `schema.fields`.
///
/// Any field present in `schema.revision.slots` that is omitted from an older
/// `revision.slots` is populated declaratively from `spec.xml.default_xml`,
/// avoiding raw brace mutation when projecting older wire revisions to the
/// canonical `IrObject`.
pub fn decode_tuple_with_revision(
    tuple: &Brace,
    schema: &ResolvedSchema,
    revision: &ibcmd_format_schema::RevisionSpec,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_tuple_members(
        as_list(tuple, schema.kind.xml_name())?,
        schema,
        revision,
        resolver,
    )
}

/// Decodes a borrowed record from an already validated descriptor envelope.
/// Preserves the caller's physical revision when the target XML profile differs.
pub fn decode_tuple_members(
    items: &[Brace],
    schema: &ResolvedSchema,
    revision: &ibcmd_format_schema::RevisionSpec,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_tuple_members_for_profile(items, schema, revision, resolver, schema.profile)
}

/// A V67 configuration may come from any supported platform. The revision
/// determines its fields, while the XML profile determines mode numbers.
pub fn decode_tuple_members_for_profile(
    items: &[Brace],
    schema: &ResolvedSchema,
    revision: &ibcmd_format_schema::RevisionSpec,
    resolver: &dyn RefResolver,
    profile: ProfileId,
) -> Result<IrObject> {
    if items.len() != revision.arity {
        bail!(
            "{:?}@{:?}: expected {} tuple fields for rev {}, got {}",
            schema.kind,
            schema.profile,
            revision.arity,
            revision.revision_tag,
            items.len()
        );
    }
    if as_atom(&items[0], "revision")? != revision.revision_tag {
        bail!(
            "{:?}@{:?}: expected revision {}, got {}",
            schema.kind,
            schema.profile,
            revision.revision_tag,
            as_atom(&items[0], "revision")?
        );
    }

    let mut object = IrObject::new(schema.kind, "");
    let mut generated_type_ids: Vec<(&'static str, String)> = Vec::new();
    let mut generated_value_ids: Vec<(&'static str, String)> = Vec::new();
    let mut handler_modules: Vec<(ibcmd_format_schema::FieldId, String)> = Vec::new();
    let mut handler_methods: Vec<(ibcmd_format_schema::FieldId, String)> = Vec::new();
    for (index, accounting) in revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag
            | SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::IgnoredWithDefault(_)
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::FieldPairSecond(_)
            | SlotAccounting::ThisNode
            | SlotAccounting::NilUuidDefault
            | SlotAccounting::FieldGroup(_) => {}
            SlotAccounting::AttributeBody => {
                let owner = crate::typed_value::OwnerContext {
                    kind: schema.kind.xml_name(),
                    full_name: "",
                };
                let body_obj = crate::db_object_codec::decode_attribute_body(
                    &items[index],
                    schema.kind,
                    schema,
                    owner,
                    resolver,
                )?;
                object.uuid = body_obj.uuid;
                object.header = body_obj.header;
                for (k, v) in body_obj.fields {
                    object.set(k, v);
                }
            }
            SlotAccounting::TypedHeader(type_field_id) => {
                let typed = as_list(&items[index], "typed header")?;
                if typed.len() != 3 || as_i64(&typed[0], "typed header")? != 2 {
                    bail!(
                        "{:?}@{:?}: invalid typed header",
                        schema.kind,
                        schema.profile
                    );
                }
                let header = crate::md_header::MdObjectHeader::decode(&typed[1])?;
                populate_md_header_fields(&mut object, &header, schema);
                let label = format!("{:?}.{}", schema.kind, type_field_id.0);
                let pat = decode_type_pattern(&typed[2], &label)?;
                object.set(*type_field_id, pat);
            }
            SlotAccounting::HandlerModule(field_id) => {
                let uuid = as_atom(&items[index], "handler module")?;
                if !is_uuid(uuid) {
                    bail!("invalid handler module UUID: {uuid}");
                }
                handler_modules.push((*field_id, uuid.to_owned()));
            }
            SlotAccounting::HandlerMethod(field_id) => {
                let method = as_str(&items[index], "handler method")?.to_owned();
                handler_methods.push((*field_id, method));
            }
            SlotAccounting::GeneratedTypeId(category) => {
                let uuid = as_atom(&items[index], "generated type id")?.to_ascii_lowercase();
                if !is_uuid(&uuid) {
                    bail!(
                        "{:?}@{:?}: invalid generated type id `{uuid}` for `{category}`",
                        schema.kind,
                        schema.profile
                    );
                }
                generated_type_ids.push((*category, uuid));
            }
            SlotAccounting::GeneratedValueId(category) => {
                let uuid = as_atom(&items[index], "generated value id")?.to_ascii_lowercase();
                if !is_uuid(&uuid) {
                    bail!(
                        "{:?}@{:?}: invalid generated value id `{uuid}` for `{category}`",
                        schema.kind,
                        schema.profile
                    );
                }
                generated_value_ids.push((*category, uuid));
            }
            SlotAccounting::Header | SlotAccounting::WrappedHeader => {
                let header = crate::md_header::MdObjectHeader::decode(&items[index])?;
                populate_md_header_fields(&mut object, &header, schema);
            }
            SlotAccounting::ConstDefault(expected_raw) => {
                let actual = items[index].format_inline();
                if actual != *expected_raw {
                    bail!(
                        "{:?}@{:?} slot {index}: expected constant `{expected_raw}`, got `{actual}`",
                        schema.kind,
                        schema.profile
                    );
                }
            }
            SlotAccounting::Field(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                let label = format!("{:?}.{}", schema.kind, field_id.0);
                let val = match (spec.brace, spec.value_kind) {
                    (_, ValueKind::VersionToken) => {
                        use ibcmd_format_schema::configuration as cfg;
                        let sentinel = if schema.kind == ObjectKind::Configuration
                            && *field_id == cfg::F_COMPATIBILITY_MODE
                            && !object.is_adopted()
                        {
                            cfg::ROOT_COMPATIBILITY_SENTINELS
                                .from_brace(as_atom(&items[index], &label)?)
                                .and_then(|entry| entry.xml)
                        } else {
                            None
                        };
                        let token = match sentinel {
                            Some(name) => name.to_owned(),
                            None => decode_version_token(&items[index], &label, profile)?,
                        };
                        IrValue::Enum(Some(token))
                    }
                    (_, kind)
                        if resolver.retain_reference_lists()
                            && crate::list_storage::supports(schema.kind, kind) =>
                    {
                        let value = decode_field_value(
                            &items[index],
                            kind,
                            &crate::list_storage::StoredIds,
                            &label,
                        )?;
                        crate::list_storage::retain(value, &items[index], kind, &label)?
                    }
                    (
                        _,
                        ValueKind::DesignTimeRefList {
                            expected_kind: None,
                        },
                    ) if spec.id == ibcmd_format_schema::subsystem::F_CONTENT => {
                        let members = decode_reference_ids(&items[index], &label)?
                            .into_iter()
                            .map(|mut id| {
                                id.make_ascii_lowercase();
                                crate::list_storage::subsystem_member(&id, resolver, Some(&label))
                            })
                            .collect::<Result<_>>()?;
                        IrValue::RefList(members)
                    }
                    (_, ValueKind::CommandGroup) if schema.kind == ObjectKind::CommonCommand => {
                        IrValue::StoredCommandGroup(
                            crate::command_storage::StoredCommandGroup::decode(
                                &items[index],
                                &label,
                            )?,
                        )
                    }
                    (_, ValueKind::Picture)
                        if matches!(schema.kind, ObjectKind::CommonCommand | ObjectKind::Bot) =>
                    {
                        IrValue::StoredPicture(crate::command_storage::StoredPicture::decode(
                            &items[index],
                            &label,
                        )?)
                    }
                    (BraceSlot::TuplePair(first, second), ValueKind::Enum(map)) => {
                        let pair_code = format!(
                            "{},{}",
                            as_atom(&items[first], &label)?,
                            as_atom(&items[second], &label)?
                        );
                        let entry = map.from_brace(&pair_code).ok_or_else(|| {
                            anyhow!("{label}: unsupported paired brace code `{pair_code}`")
                        })?;
                        IrValue::Enum(entry.xml.map(str::to_owned))
                    }
                    (_, ValueKind::XdtoPackageList) => {
                        let refs = decode_reference_ids(&items[index], &label)?;
                        if refs.iter().any(|id| !is_uuid(id)) {
                            bail!("{label}: invalid XDTO package UUID");
                        }
                        let second_slot = revision
                            .slots
                            .iter()
                            .position(|s| *s == SlotAccounting::FieldPairSecond(*field_id))
                            .ok_or_else(|| {
                                anyhow!("{label}: XdtoPackageList missing FieldPairSecond slot")
                            })?;
                        let namespaces = decode_string_list(&items[second_slot], &label)?;
                        let mut combined = Vec::with_capacity(refs.len() + namespaces.len());
                        combined.extend(refs.into_iter().map(XdtoPackageRef::Uuid));
                        combined.extend(namespaces.into_iter().map(XdtoPackageRef::Namespace));
                        IrValue::XdtoPackages(combined)
                    }
                    (
                        _,
                        ValueKind::DesignTimeRef { .. }
                        | ValueKind::WrappedDesignTimeRef { .. }
                        | ValueKind::DesignTimeRefList { .. }
                        | ValueKind::Picture
                        | ValueKind::CommandGroup
                        | ValueKind::EnumValueColor,
                    ) if resolver.defer_indexed_fields() => {
                        crate::db_object_codec::deferred::Source::Tuple(schema.profile)
                            .retain(&items[index])
                    }
                    (
                        BraceSlot::RecordField,
                        ValueKind::Enum(_) | ValueKind::DesignTimeRef { .. },
                    ) if schema.kind == ObjectKind::Configuration => {
                        decode_record_field(&items[index], spec, resolver).context(label)?
                    }
                    (BraceSlot::RecordField, _) => {
                        decode_record_field(&items[index], spec, resolver)?
                    }
                    _ => decode_field_value(&items[index], spec.value_kind, resolver, &label)?,
                };
                object.set(*field_id, val);
            }
        }
    }

    for (field_id, module) in handler_modules {
        let method = handler_methods
            .iter()
            .find(|(id, _)| *id == field_id)
            .map(|(_, m)| m.as_str())
            .unwrap_or("");
        object.set(
            field_id,
            IrValue::Handler {
                module,
                method: method.to_owned(),
            },
        );
    }

    for produced in schema.produced_types {
        let type_id = generated_type_ids
            .iter()
            .find(|(cat, _)| *cat == produced.category)
            .map(|(_, id)| id.clone());
        let value_id = generated_value_ids
            .iter()
            .find(|(cat, _)| *cat == produced.category)
            .map(|(_, id)| id.clone());
        if let (Some(type_id), Some(value_id)) = (type_id, value_id) {
            object.generated_types.push(GeneratedTypeIr {
                category: produced.category.to_owned(),
                type_id,
                value_id,
            });
        }
    }

    if revision.revision_tag != schema.revision.revision_tag
        || revision.arity != schema.revision.arity
    {
        for accounting in schema.revision.slots {
            let SlotAccounting::Field(field_id) = accounting else {
                continue;
            };
            if object.get(*field_id).is_some() {
                continue;
            }
            let spec = schema
                .field(*field_id)
                .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
            let default_xml = spec.xml.default_xml.ok_or_else(|| {
                anyhow!(
                    "{:?} rev {}: omitted field {} has no declarative default",
                    schema.kind,
                    revision.revision_tag,
                    field_id.0
                )
            })?;
            let value = default_ir_value(spec.value_kind, default_xml, field_id.0)?;
            object.set(*field_id, value);
        }
    }

    Ok(object)
}

fn default_ir_value(kind: ValueKind, default_xml: &str, label: &str) -> Result<IrValue> {
    match kind {
        ValueKind::Bool => match default_xml {
            "true" => Ok(IrValue::Bool(true)),
            "false" => Ok(IrValue::Bool(false)),
            other => bail!("{label}: invalid boolean default `{other}`"),
        },
        ValueKind::Int => {
            Ok(IrValue::Int(default_xml.parse::<i64>().map_err(|_| {
                anyhow!("{label}: invalid integer default `{default_xml}`")
            })?))
        }
        ValueKind::UInt => Ok(IrValue::UInt(default_xml.parse::<u64>().map_err(|_| {
            anyhow!("{label}: invalid unsigned integer default `{default_xml}`")
        })?)),
        ValueKind::Str | ValueKind::EnumValueColor | ValueKind::WrappedStr { .. } => {
            Ok(IrValue::Str(default_xml.to_owned()))
        }
        ValueKind::Enum(map) => {
            let entry = map
                .from_xml(Some(default_xml))
                .ok_or_else(|| anyhow!("{label}: invalid enum default `{default_xml}`"))?;
            Ok(IrValue::Enum(entry.xml.map(str::to_owned)))
        }
        _ => bail!("{label}: unsupported default value kind {kind:?}"),
    }
}

/// Encodes one metadata inner tuple for `schema.profile` using canonical V3.
pub fn encode_tuple(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_tuple_to(
        object,
        schema,
        resolver,
        ibcmd_format_schema::md_object::WriteTarget {
            schema: ibcmd_format_schema::SchemaRevision::V3,
            header: ibcmd_format_schema::md_object::MdHeaderRevision::for_profile(schema.profile),
        },
    )
}

/// Encodes one metadata inner tuple into the requested target revision.
///
/// Properties introduced after `target.schema` are dropped by projecting the
/// schema onto the target revision. The header is emitted in `target.header`
/// revision, with sections absent from that revision dropped.
pub fn encode_tuple_to(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    target: ibcmd_format_schema::md_object::WriteTarget,
) -> Result<Brace> {
    validate_profile_compatibility(object, schema.profile)?;
    encode_tuple_with_deferred(
        object,
        schema,
        resolver,
        schema.profile,
        target,
        &mut std::iter::empty(),
    )
}

/// Writes the physical Configuration record, with one envelope member per
/// deferred slot. A stored configuration can be staged for upgrade even if
/// the target platform cannot activate it (8.5.4 with 8.1 compatibility).
/// The apply path checks compatibility before publishing the staged rows.
pub fn encode_configuration_storage(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    writer: ProfileId,
    deferred: &mut dyn Iterator<Item = Brace>,
) -> Result<Brace> {
    anyhow::ensure!(
        object.kind == ObjectKind::Configuration && schema.kind == object.kind,
        "expected a Configuration storage record"
    );
    encode_tuple_with_deferred(
        object,
        schema,
        resolver,
        writer,
        ibcmd_format_schema::md_object::WriteTarget {
            schema: ibcmd_format_schema::SchemaRevision::V3,
            header: ibcmd_format_schema::md_object::MdHeaderRevision::for_profile(schema.profile),
        },
        deferred,
    )
}

fn encode_tuple_with_deferred(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    writer: ProfileId,
    target: ibcmd_format_schema::md_object::WriteTarget,
    deferred: &mut dyn Iterator<Item = Brace>,
) -> Result<Brace> {
    let projected;
    let schema = if schema
        .fields
        .iter()
        .any(|field| field.since > target.schema)
    {
        projected = schema.for_target(target.schema);
        &projected
    } else {
        schema
    };
    check_schema_representability(object, schema)?;

    let mut tuple_items = Vec::with_capacity(schema.revision.arity);
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag => {
                tuple_items.push(Brace::atom(schema.revision.revision_tag));
            }
            SlotAccounting::Header
            | SlotAccounting::WrappedHeader
            | SlotAccounting::TypedHeader(_) => {
                let encoded = build_md_header_from_ir(object, schema)?.encode_to(target.header)?;
                match accounting {
                    SlotAccounting::WrappedHeader => {
                        tuple_items.push(brace_list![Brace::num(0), encoded]);
                    }
                    SlotAccounting::TypedHeader(type_field_id) => {
                        let pat = object
                            .get(*type_field_id)
                            .and_then(IrValue::as_type_pattern)
                            .cloned()
                            .unwrap_or_else(|| brace_list![Brace::str("Pattern")]);
                        tuple_items.push(brace_list![Brace::num(2), encoded, pat]);
                    }
                    _ => tuple_items.push(encoded),
                }
            }
            SlotAccounting::AttributeBody => {
                tuple_items.push(crate::db_object_codec::encode_attribute_body_to(
                    object,
                    schema,
                    resolver,
                    target.header,
                )?);
            }
            SlotAccounting::HandlerModule(field_id) => {
                let (uuid, _) = handler_pair(object.get(*field_id), resolver, field_id.0)?;
                tuple_items.push(Brace::uuid(&uuid));
            }
            SlotAccounting::HandlerMethod(field_id) => {
                let (_, method) = handler_pair(object.get(*field_id), resolver, field_id.0)?;
                tuple_items.push(Brace::str(method));
            }
            SlotAccounting::ConstDefault(raw) | SlotAccounting::IgnoredWithDefault(raw) => {
                tuple_items.push(parse_const_default(raw)?);
            }
            SlotAccounting::Field(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                let label = format!("{}.{}", schema.kind.xml_name(), field_id.0);
                let fallback;
                let value = if let Some(value) = object.get(*field_id) {
                    value
                } else {
                    fallback = default_missing_field_value(spec, &label)?;
                    &fallback
                };
                // Standalone XML and EDT readers can leave names unbound.
                // A stored literal stays literal, but an unresolved name
                // must never become one through the generic picture codec.
                let encoded = if matches!(
                    *field_id,
                    ibcmd_format_schema::common_command::F_PICTURE
                        | ibcmd_format_schema::bot::F_PICTURE
                ) && let IrValue::Picture(picture) = value
                {
                    crate::command_storage::StoredPicture::from_picture(picture, resolver)?
                        .encode_current()
                } else if matches!(spec.brace, BraceSlot::TuplePair(..)) {
                    let (first, _) = enum_pair(spec.value_kind, value, &label)?;
                    Brace::atom(first)
                } else {
                    let profile = if matches!(spec.value_kind, ValueKind::VersionToken) {
                        writer
                    } else {
                        schema.profile
                    };
                    encode_record_field(value, spec, profile, resolver, &label)?
                };
                tuple_items.push(encoded);
            }
            SlotAccounting::GeneratedTypeId(category) => {
                let gt = object.generated_type(category).ok_or_else(|| {
                    anyhow!(
                        "{} missing generated type `{category}`",
                        schema.kind.xml_name()
                    )
                })?;
                tuple_items.push(Brace::uuid(&gt.type_id));
            }
            SlotAccounting::GeneratedValueId(category) => {
                let gt = object.generated_type(category).ok_or_else(|| {
                    anyhow!(
                        "{} missing generated type `{category}`",
                        schema.kind.xml_name()
                    )
                })?;
                tuple_items.push(Brace::uuid(&gt.value_id));
            }
            SlotAccounting::FieldPairSecond(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                match spec.value_kind {
                    ValueKind::Enum(_) if matches!(spec.brace, BraceSlot::TuplePair(..)) => {
                        let fallback;
                        let value = if let Some(value) = object.get(*field_id) {
                            value
                        } else {
                            fallback = default_missing_field_value(spec, field_id.0)?;
                            &fallback
                        };
                        let (_, second) = enum_pair(spec.value_kind, value, field_id.0)?;
                        tuple_items.push(Brace::atom(second));
                    }
                    ValueKind::XdtoPackageList => {
                        let namespaces: Vec<String> = object
                            .get(*field_id)
                            .and_then(IrValue::as_xdto_packages)
                            .unwrap_or(&[])
                            .iter()
                            .filter_map(|item| match item {
                                XdtoPackageRef::Namespace(ns) => Some(ns.clone()),
                                XdtoPackageRef::Reference(_) | XdtoPackageRef::Uuid(_) => None,
                            })
                            .collect();
                        tuple_items.push(encode_string_list(&namespaces));
                    }
                    _ => bail!(
                        "{} slot {index} cannot be encoded as FieldPairSecond for {:?}",
                        schema.kind.xml_name(),
                        spec.value_kind
                    ),
                }
            }
            SlotAccounting::DeferredUnmodeled => {
                tuple_items.push(deferred.next().ok_or_else(|| {
                    anyhow!(
                        "{} slot {index} requires an explicit value",
                        schema.kind.xml_name()
                    )
                })?);
            }
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::ThisNode
            | SlotAccounting::NilUuidDefault
            | SlotAccounting::FieldGroup(_) => {
                bail!(
                    "{} slot {index} cannot be encoded without explicit default",
                    schema.kind.xml_name()
                );
            }
        }
    }

    if deferred.next().is_some() {
        bail!("{} has excess deferred values", schema.kind.xml_name());
    }
    Ok(Brace::List(tuple_items))
}

fn enum_pair(
    kind: ValueKind,
    value: &IrValue,
    label: &str,
) -> Result<(&'static str, &'static str)> {
    let (ValueKind::Enum(map), IrValue::Enum(variant)) = (kind, value) else {
        bail!("{label}: expected enum value for TuplePair");
    };
    let entry = map
        .from_xml(variant.as_deref())
        .ok_or_else(|| anyhow!("{label}: unsupported enum value `{variant:?}`"))?;
    entry
        .brace
        .split_once(',')
        .ok_or_else(|| anyhow!("{label}: invalid TuplePair wire entry `{}`", entry.brace))
}

struct CommonCommandEnvelope<'a> {
    details: &'a Brace,
    identity_uuid: String,
    revision: &'static ibcmd_format_schema::common_command::RecordRevision,
}

fn parse_common_command_envelope(row: &Brace) -> Result<CommonCommandEnvelope<'_>> {
    use ibcmd_format_schema::common_command;
    let root = as_list(row, "CommonCommand row")?;
    if root.len() != 3 || as_i64(&root[0], "CommonCommand row")? != 1 {
        bail!("CommonCommand row must be a 3-member list opening with 1");
    }
    let payload = as_list(&root[1], "CommonCommand payload")?;
    if payload.len() != 2 || as_i64(&payload[0], "CommonCommand payload")? != 2 {
        bail!("CommonCommand payload must be a 2-member list opening with 2");
    }
    let body = as_list(&payload[1], "CommonCommand body")?;
    if body.len() != 3 {
        bail!("CommonCommand body must have 3 members");
    }
    let wrapper_tag = as_atom(&body[0], "CommonCommand wrapper")?;
    let identity = as_list(&body[1], "CommonCommand identity")?;
    if identity.len() != 3 || as_i64(&identity[0], "CommonCommand identity")? != 2 {
        bail!("CommonCommand identity must be a 2,uuid,class tuple");
    }
    let identity_uuid = as_atom(&identity[1], "CommonCommand identity uuid")?.to_ascii_lowercase();
    if !is_uuid(&identity_uuid) {
        bail!("CommonCommand identity uuid is malformed");
    }
    let details = as_list(&body[2], "CommonCommand details")?;
    let details_tag = as_atom(
        item(details, 0, "CommonCommand details revision")?,
        "CommonCommand details revision",
    )?;
    let revision = common_command::record_revision(wrapper_tag, details_tag).ok_or_else(|| {
        anyhow!(
            "unsupported CommonCommand record revision wrapper {wrapper_tag}, details {details_tag}"
        )
    })?;
    if details.len() != revision.details_members {
        bail!(
            "CommonCommand revision wrapper {wrapper_tag}, details {details_tag} expects {} members, got {}",
            revision.details_members,
            details.len()
        );
    }
    Ok(CommonCommandEnvelope {
        details: &body[2],
        identity_uuid,
        revision,
    })
}

/// Decodes a complete historical or current `CommonCommand` descriptor row.
///
/// The wrapper flag (`0`/`1`) and details revision (`7`/`8`/`9`) are matched
/// against the declarative `RECORD_REVISIONS` table and decoded directly via
/// [`decode_tuple_with_revision`], projecting the inherited `BasicCommand` /
/// `MdObject` fields into `IrObject`. Picture revision `3`/`4` and header
/// revisions V0–V3 are handled by the shared field codecs.
pub fn decode_common_command_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonCommand, profile);
    let envelope = parse_common_command_envelope(row)?;
    let object = decode_tuple_with_revision(
        envelope.details,
        schema,
        &envelope.revision.details_spec,
        resolver,
    )?;
    if !object.uuid.eq_ignore_ascii_case(&envelope.identity_uuid) {
        bail!("CommonCommand header uuid and identity uuid disagree");
    }
    Ok(object)
}

/// Encodes an `IrObject` as the current canonical `CommonCommand` descriptor row.
pub fn encode_common_command_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    use ibcmd_format_schema::common_command;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonCommand, profile);
    let details = encode_tuple(object, schema, resolver)?;
    Ok(brace_list![
        Brace::num(1),
        brace_list![
            Brace::num(2),
            brace_list![
                Brace::atom(common_command::CURRENT_WRAPPER_TAG),
                brace_list![
                    Brace::num(2),
                    Brace::uuid(&object.uuid),
                    Brace::atom(common_command::COMMON_COMMAND_CLASS),
                ],
                details,
            ],
        ],
        Brace::num(0),
    ])
}

/// Decodes a standard `{1, <record tuple>, 0}` metadata descriptor row for
/// `kind` (e.g. `Style`, `CommonModule`, `CommandGroup`).
pub fn decode_standard_row(
    kind: ObjectKind,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let label = format!("{} row", kind.xml_name());
    let root = as_list(row, &label)?;
    if root.len() != 3 || as_i64(&root[0], &label)? != 1 {
        bail!("{label} must be a 3-member list opening with 1");
    }
    if as_i64(&root[2], &label)? != 0 {
        bail!("{label} must close with 0");
    }
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    decode_tuple(&root[1], schema, resolver)
}

/// Encodes an `IrObject` into a standard `{1, <record tuple>, 0}` metadata
/// descriptor row.
pub fn encode_standard_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let tuple = encode_tuple(object, schema, resolver)?;
    Ok(brace_list![Brace::num(1), tuple, Brace::num(0)])
}

/// Decodes a complete `Style` descriptor row `{1, {3, <header>}, 0}`.
pub fn decode_style_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::Style, row, profile, resolver)
}

/// Encodes an `IrObject` as a `Style` descriptor row `{1, {3, <header>}, 0}`.
pub fn encode_style_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `Language` descriptor row `{1, {0, <header>, "<code>"}, 0}`.
pub fn decode_language_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::Language, row, profile, resolver)
}

/// Encodes an `IrObject` as a `Language` descriptor row `{1, {0, <header>, "<code>"}, 0}`.
pub fn encode_language_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `Role` descriptor row `{1, {6, <header>, b1, b2, b3}, 0}`.
pub fn decode_role_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let label = "Role row";
    let root = as_list(row, label)?;
    if root.len() != 3 || as_i64(&root[0], label)? != 1 {
        bail!("{label} must be a 3-member list opening with 1");
    }
    if as_i64(&root[2], label)? != 0 {
        bail!("{label} must close with 0");
    }
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Role, profile);
    let payload = as_list(&root[1], "Role payload")?;
    if payload.len() != role::REV_6_SPEC.arity {
        bail!("Role payload must have {} members", role::REV_6_SPEC.arity);
    }
    let mut decoded = decode_tuple_with_revision(&root[1], schema, &role::REV_6_SPEC, resolver)?;
    let flags = &payload[role::INTERNAL_FLAGS_START..];
    for (offset, (field, default)) in role::INTERNAL_FLAGS.into_iter().enumerate() {
        let value = crate::typed_value::decode_bool_wire(&flags[offset])
            .with_context(|| format!("Role internal flag {}", offset + 1))?;
        if value != default {
            decoded.set(field, IrValue::Bool(value));
        }
    }
    Ok(decoded)
}

/// Encodes an `IrObject` as a `Role` descriptor row
/// `{1, {6, <header>, b1, b2, b3}, 0}`. Missing internal flags emit the
/// canonical `1,0,0` defaults; flags decoded from a stored row are preserved.
pub fn encode_role_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let mut row = encode_standard_row(object, profile, resolver)?;
    let root = row
        .as_list_mut()
        .ok_or_else(|| anyhow!("Role row must be a list"))?;
    let [_, Brace::List(payload), _] = root.as_mut_slice() else {
        bail!("Role payload must be a list");
    };
    if payload.len() != role::REV_6_SPEC.arity {
        bail!("Role payload must have {} members", role::REV_6_SPEC.arity);
    }
    let flags = &mut payload[role::INTERNAL_FLAGS_START..];
    for (slot, (field, default)) in flags.iter_mut().zip(role::INTERNAL_FLAGS) {
        let value = match object.get(field) {
            Some(IrValue::Bool(value)) => *value,
            Some(other) => bail!("Role.{} must be a boolean, got {:?}", field.0, other),
            None => default,
        };
        *slot = Brace::flag(value);
    }
    Ok(row)
}

/// Decodes a historical rev `3` or current rev `4` `CommonPicture` descriptor row
/// declaratively via [`decode_tuple_with_revision`].
pub fn decode_common_picture_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let label = "CommonPicture row";
    let root = as_list(row, label)?;
    if root.len() != 3 || as_i64(&root[0], label)? != 1 {
        bail!("{label} must be a 3-member list opening with 1");
    }
    if as_i64(&root[2], label)? != 0 {
        bail!("{label} must close with 0");
    }
    let payload = as_list(&root[1], "CommonPicture payload")?;
    let tag = as_atom(
        item(payload, 0, "CommonPicture revision")?,
        "CommonPicture revision",
    )?;
    let rev = ibcmd_format_schema::common_picture::record_revision(tag)
        .ok_or_else(|| anyhow!("unsupported CommonPicture record revision `{tag}`"))?;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonPicture, profile);
    decode_tuple_with_revision(&root[1], schema, rev, resolver)
}

/// Encodes an `IrObject` as the canonical rev `4` `CommonPicture` descriptor row.
pub fn encode_common_picture_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a rev `4` (8.3.27/8.5.1) or rev `5` (8.5.4) `CommonTemplate` descriptor row.
pub fn decode_common_template_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let label = "CommonTemplate row";
    let root = as_list(row, label)?;
    if root.len() != 3 || as_i64(&root[0], label)? != 1 {
        bail!("{label} must be a 3-member list opening with 1");
    }
    if as_i64(&root[2], label)? != 0 {
        bail!("{label} must close with 0");
    }
    let payload = as_list(&root[1], "CommonTemplate payload")?;
    let tag = as_atom(
        item(payload, 0, "CommonTemplate revision")?,
        "CommonTemplate revision",
    )?;
    let rev = ibcmd_format_schema::common_template::record_revision(tag)
        .ok_or_else(|| anyhow!("unsupported CommonTemplate record revision `{tag}`"))?;
    let stored_profile = if rev == &ibcmd_format_schema::common_template::REV_5_SPEC {
        profile.max(ProfileId::V8_5_4)
    } else {
        profile
    };
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonTemplate, stored_profile);
    let mut object = decode_tuple_with_revision(&root[1], schema, rev, resolver)?;
    project_extension_actions(&mut object, profile);
    Ok(object)
}

// Descriptor readers can use a newer schema than the requested profile.
// Only project the public fields. Keep the stored header for later rewrites.
pub(crate) fn project_extension_actions(object: &mut IrObject, profile: ProfileId) {
    use ibcmd_format_schema::md_object::{
        F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR, F_ACTION_ON_CONFIGURATION_OBJECT_MISSING,
    };

    if profile < ProfileId::V8_5_4 {
        object
            .fields
            .remove(&F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR);
        object
            .fields
            .remove(&F_ACTION_ON_CONFIGURATION_OBJECT_MISSING);
    }
}

/// Encodes a `CommonTemplate` row using the revision selected by the profile.
pub fn encode_common_template_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `StyleItem` descriptor row `{1, {3, <Type>, <Value>, <header>}, 0}`.
pub fn decode_style_item_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::StyleItem, row, profile, resolver)
}

/// Encodes an `IrObject` as a `StyleItem` descriptor row for `profile`.
pub fn encode_style_item_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `PaletteColor` (8.5.1+) descriptor row `{1, {0, <header>, <color>}, 0}`.
pub fn decode_palette_color_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::PaletteColor, row, profile, resolver)
}

/// Encodes an `IrObject` as a `PaletteColor` descriptor row `{1, {0, <header>, <color>}, 0}`.
pub fn encode_palette_color_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    if profile < ProfileId::V8_5_1 {
        bail!("PaletteColor requires profile V8_5_1+, cannot encode for {profile:?}");
    }
    encode_standard_row(object, profile, resolver)
}

fn validate_interface_identity(object: &IrObject) -> Result<()> {
    if object.uuid.eq_ignore_ascii_case(NIL_UUID) {
        bail!("Interface nil identity");
    }
    let name = object.name();
    if name.is_empty() || name.contains('.') {
        bail!("Interface invalid metadata name `{name}`");
    }
    if let Some(synonym) = object
        .get(ibcmd_format_schema::md_object::F_SYNONYM)
        .and_then(IrValue::as_localized)
    {
        let mut langs = std::collections::BTreeSet::new();
        for (lang, _) in synonym {
            if lang.is_empty() || !langs.insert(lang.as_str()) {
                bail!("Interface duplicate or empty synonym language");
            }
        }
    }
    Ok(())
}

/// Decodes a complete legacy `Interface` descriptor row `{1, {7, <switchable>, <header>, 1}, 0}`.
pub fn decode_interface_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let object = decode_standard_row(ObjectKind::Interface, row, profile, resolver)?;
    validate_interface_identity(&object)?;
    Ok(object)
}

/// Encodes an `IrObject` as a legacy `Interface` descriptor row.
pub fn encode_interface_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    validate_interface_identity(object)?;
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `CommonModule` descriptor row `{1, <record 12>, 0}`.
pub fn decode_common_module_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::CommonModule, row, profile, resolver)
}

/// Encodes an `IrObject` as the current canonical `CommonModule` descriptor
/// row `{1, <record 12>, 0}`.
pub fn encode_common_module_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete `CommandGroup` descriptor row `{1, <record 3>, 0}`.
///
/// The record revision stays `3`; the nested picture accepts the historical
/// revision `3` and the current revision `4`, and the header accepts V0–V3.
/// The schema tuple codec normalizes them into the canonical IR object.
pub fn decode_command_group_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::CommandGroup, row, profile, resolver)
}

/// Encodes an `IrObject` as the current canonical `CommandGroup` descriptor
/// row `{1, {3, <picture 4>, ...}, 0}`.
pub fn encode_command_group_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a complete historical or current `Catalog` descriptor row.
pub fn decode_catalog_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    crate::db_object_codec::decode_db_object_row(
        row,
        &crate::db_object_codec::CATALOG_WIRE_SPEC,
        profile,
        resolver,
    )
}

/// Encodes an `IrObject` as a `Catalog` descriptor row in `compat` layout.
pub fn encode_catalog_row(
    object: &IrObject,
    profile: ProfileId,
    compat: crate::ir::DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    crate::db_object_codec::encode_db_object_row(
        object,
        &crate::db_object_codec::CATALOG_WIRE_SPEC,
        profile,
        compat,
        resolver,
    )
}

/// Decodes a complete historical or current `Document` descriptor row.
pub fn decode_document_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    crate::db_object_codec::decode_db_object_row(
        row,
        &crate::db_object_codec::DOCUMENT_WIRE_SPEC,
        profile,
        resolver,
    )
}

/// Encodes an `IrObject` as a `Document` descriptor row in `compat` layout.
pub fn encode_document_row(
    object: &IrObject,
    profile: ProfileId,
    compat: crate::ir::DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    crate::db_object_codec::encode_db_object_row(
        object,
        &crate::db_object_codec::DOCUMENT_WIRE_SPEC,
        profile,
        compat,
        resolver,
    )
}

/// Fast identity-only decode of a `Catalog` row for name-index construction.
pub fn decode_catalog_names(row: &Brace) -> Result<IrObject> {
    crate::db_object_codec::decode_db_object_names(row, &crate::db_object_codec::CATALOG_WIRE_SPEC)
}

/// Fast identity-only decode of a `Document` row for name-index construction.
pub fn decode_document_names(row: &Brace) -> Result<IrObject> {
    crate::db_object_codec::decode_db_object_names(row, &crate::db_object_codec::DOCUMENT_WIRE_SPEC)
}

/// Decodes a `BasicForm` descriptor-only row (`CatalogForm` / `DocumentForm`).
pub fn decode_form_descriptor_row(
    row: &Brace,
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    crate::db_object_codec::decode_form_descriptor_row(row, kind, profile)
}

/// Encodes a `BasicForm` descriptor-only row (`CatalogForm` / `DocumentForm`).
pub fn encode_form_descriptor_row(object: &IrObject, profile: ProfileId) -> Result<Brace> {
    crate::db_object_codec::encode_form_descriptor_row(object, profile)
}

/// Decodes an owned `Template` descriptor by its stored revision.
pub fn decode_template_descriptor_row(row: &Brace, profile: ProfileId) -> Result<IrObject> {
    crate::db_object_codec::decode_template_descriptor_row(row, profile)
}

/// Encodes an owned `Template` descriptor using the profile's revision.
pub fn encode_template_descriptor_row(object: &IrObject, profile: ProfileId) -> Result<Brace> {
    crate::db_object_codec::encode_template_descriptor_row(object, profile)
}

/// Decodes a complete historical (`rev 20`/`21`) or current (`rev 22`) `Subsystem`
/// Config row `{1, <tuple>, 1, {<class>, K, <uuids>}}`.
pub fn decode_subsystem_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let mut object = decode_subsystem_with_child_ids(row, profile, resolver)?;
    if !resolver.retain_reference_lists() {
        object.child_names = subsystem_child_names(&object, resolver)?;
    }
    Ok(object)
}

/// Keep the child identities for the name pass. Owner checks must run
/// against the complete index, where all nested names are available.
pub fn decode_subsystem_with_child_ids(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Subsystem, profile);
    let root = as_list(row, "Subsystem row")?;
    if root.len() != 4 || as_i64(&root[0], "Subsystem row")? != 1 {
        bail!("Subsystem row must be 4-member list opening with 1");
    }
    let tuple = as_list(&root[1], "Subsystem payload")?;
    let rev_tag = as_atom(item(tuple, 0, "Subsystem revision")?, "Subsystem revision")?;
    let revision = ibcmd_format_schema::subsystem::record_revision(rev_tag, tuple.len())
        .ok_or_else(|| {
            anyhow!(
                "unsupported Subsystem record revision {rev_tag} with {} members",
                tuple.len()
            )
        })?;
    let mut object = decode_tuple_with_revision(&root[1], schema, revision, resolver)?;
    if as_i64(&root[2], "Subsystem collections")? != 1 {
        bail!("Subsystem row must declare 1 child collection");
    }
    let nested = as_list(&root[3], "Subsystem children")?;
    let expected_class = schema
        .child_collection_class
        .ok_or_else(|| anyhow!("Subsystem schema missing child_collection_class"))?;
    if as_atom(item(nested, 0, "Subsystem children")?, "Subsystem children")? != expected_class {
        bail!("Subsystem child collection class mismatch");
    }
    let count = usize::try_from(as_i64(
        item(nested, 1, "Subsystem children")?,
        "Subsystem children",
    )?)
    .map_err(|_| anyhow!("negative nested subsystem count"))?;
    let end = 2usize
        .checked_add(count)
        .ok_or_else(|| anyhow!("nested subsystem count overflow"))?;
    if nested.len() != end {
        bail!(
            "Subsystem child collection declares {count} items, holds {}",
            nested.len().saturating_sub(2)
        );
    }
    for stored in &nested[2..end] {
        let uuid = as_atom(stored, "Subsystem child uuid")?.to_ascii_lowercase();
        object.child_uuids.push(uuid);
    }
    Ok(object)
}

/// Resolve in stored order and reject children of a different subsystem.
pub fn subsystem_child_names(object: &IrObject, resolver: &dyn RefResolver) -> Result<Vec<String>> {
    let mut names = Vec::with_capacity(object.child_uuids.len());
    for uuid in &object.child_uuids {
        let full = resolver
            .name_of(uuid)
            .ok_or_else(|| anyhow!("unresolved nested subsystem `{uuid}`"))?;
        let (owner, short_name) = full
            .rsplit_once(".Subsystem.")
            .ok_or_else(|| anyhow!("`{full}` is not a nested subsystem name"))?;
        if let Some(own) = resolver.name_of(&object.uuid)
            && own != owner
        {
            bail!("subsystem `{full}` is not owned by `{own}`");
        }
        names.push(short_name.to_owned());
    }
    Ok(names)
}

/// Decodes a `Subsystem` row's header and child UUIDs without resolving
/// external `Content` references or nested subsystem full names (used when
/// indexing names before the full `NameIndex` exists).
pub fn decode_subsystem_header_only(row: &Brace, profile: ProfileId) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Subsystem, profile);
    let root = as_list(row, "Subsystem row")?;
    if root.len() != 4 || as_i64(&root[0], "Subsystem row")? != 1 {
        bail!("Subsystem row must be 4-member list opening with 1");
    }
    let tuple = as_list(&root[1], "Subsystem payload")?;
    let rev_tag = as_atom(item(tuple, 0, "Subsystem revision")?, "Subsystem revision")?;
    if ibcmd_format_schema::subsystem::record_revision(rev_tag, tuple.len()).is_none() {
        bail!(
            "unsupported Subsystem record revision {rev_tag} with {} members",
            tuple.len()
        );
    }
    let header = crate::md_header::MdObjectHeader::decode(item(tuple, 1, "Subsystem header")?)?;
    let mut object = IrObject::new(ObjectKind::Subsystem, header.uuid.clone());
    for spec in &schema.fields {
        match spec.brace {
            BraceSlot::HeaderName => {
                object.set(spec.id, IrValue::Str(header.name.clone()));
            }
            BraceSlot::HeaderSynonym => {
                object.set(spec.id, IrValue::Localized(header.synonym.clone()));
            }
            BraceSlot::HeaderComment => {
                object.set(spec.id, IrValue::Str(header.comment.clone()));
            }
            _ => {}
        }
    }
    object.header = Some(header);
    Ok(object)
}

/// Encodes a complete `Subsystem` Config row directly from [`IrObject`] + schema.
pub fn encode_subsystem_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Subsystem, profile);
    let tuple = encode_tuple(object, schema, resolver)?;
    let Brace::List(tuple_items) = tuple else {
        unreachable!("encode_tuple always returns Brace::List");
    };

    let resolved_child_uuids: Vec<String> = if !object.child_uuids.is_empty() {
        object.child_uuids.clone()
    } else if !object.child_names.is_empty() {
        let parent_name = object.name();
        let own_full = resolver.name_of(&object.uuid);
        let mut uuids = Vec::with_capacity(object.child_names.len());
        for child_name in &object.child_names {
            // A known owner fixes the entire path, including its ancestors.
            // Only a standalone resolver can require a shorter spelling.
            let uuid = match own_full {
                Some(own) => resolver.uuid_of(&format!("{own}.Subsystem.{child_name}")),
                None => resolver
                    .uuid_of(&format!("Subsystem.{parent_name}.Subsystem.{child_name}"))
                    .or_else(|| resolver.uuid_of(&format!("Subsystem.{child_name}"))),
            }
            .ok_or_else(|| {
                anyhow!("Subsystem.{parent_name}: unresolved child subsystem `{child_name}`")
            })?;
            uuids.push(uuid.to_owned());
        }
        uuids
    } else {
        Vec::new()
    };

    let class = schema
        .child_collection_class
        .ok_or_else(|| anyhow!("Subsystem schema missing child_collection_class"))?;
    let mut children = Vec::with_capacity(2 + resolved_child_uuids.len());
    children.push(Brace::atom(class));
    children.push(Brace::num(resolved_child_uuids.len() as i64));
    for uuid in &resolved_child_uuids {
        children.push(Brace::uuid(uuid));
    }

    Ok(brace_list![
        Brace::num(1),
        Brace::list(tuple_items),
        Brace::num(1),
        Brace::list(children),
    ])
}

// ---------------------------------------------------------------------------
// Recursive inline-child row codec (`WebService`, `HTTPService`, `IntegrationService`, ...)
// ---------------------------------------------------------------------------

fn decode_inline_collections(
    collections: &[Brace],
    schema: &ResolvedSchema,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Vec<IrObject>> {
    let label = schema.kind.xml_name();
    if collections.len() != schema.inline_children.len() {
        bail!(
            "{label}: expected {} inline child collections, got {}",
            schema.inline_children.len(),
            collections.len()
        );
    }
    let mut out = Vec::new();
    for (spec, col_node) in schema.inline_children.iter().zip(collections) {
        let items = as_list(col_node, spec.xml_tag)?;
        if as_atom(item(items, 0, spec.xml_tag)?, spec.xml_tag)? != spec.collection_class {
            bail!(
                "{label}: expected collection class `{}`, got `{}`",
                spec.collection_class,
                as_atom(&items[0], spec.xml_tag)?
            );
        }
        let count = usize::try_from(as_i64(item(items, 1, spec.xml_tag)?, spec.xml_tag)?)
            .map_err(|_| anyhow!("{label}: negative {} count", spec.xml_tag))?;
        let expected_len = 2usize
            .checked_add(count)
            .ok_or_else(|| anyhow!("{label}: {} count overflow", spec.xml_tag))?;
        if items.len() != expected_len {
            bail!(
                "{label}: {} collection declares {count} items, holds {}",
                spec.xml_tag,
                items.len().saturating_sub(2)
            );
        }
        let child_schema = ResolvedSchema::resolve_cached(spec.kind, profile);
        for entry_node in &items[2..expected_len] {
            let entry = as_list(entry_node, spec.xml_tag)?;
            let expected_entry_len = 2 + child_schema.inline_children.len();
            if entry.len() != expected_entry_len {
                bail!(
                    "{}: expected {expected_entry_len} entry members, got {}",
                    spec.xml_tag,
                    entry.len()
                );
            }
            let mut child = decode_tuple(&entry[0], child_schema, resolver)?;
            let declared_cols = usize::try_from(as_i64(&entry[1], spec.xml_tag)?)
                .map_err(|_| anyhow!("{}: negative child collection count", spec.xml_tag))?;
            if declared_cols != child_schema.inline_children.len() {
                bail!(
                    "{}: expected {} nested collections, got {declared_cols}",
                    spec.xml_tag,
                    child_schema.inline_children.len()
                );
            }
            if !child_schema.inline_children.is_empty() {
                child.children =
                    decode_inline_collections(&entry[2..], child_schema, profile, resolver)?;
            }
            out.push(child);
        }
    }
    Ok(out)
}

fn encode_inline_collections(
    object: &IrObject,
    schema: &ResolvedSchema,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Vec<Brace>> {
    let mut collections = Vec::with_capacity(schema.inline_children.len());
    for spec in schema.inline_children {
        let child_schema = ResolvedSchema::resolve_cached(spec.kind, profile);
        let matching: Vec<&IrObject> = object
            .children
            .iter()
            .filter(|child| child.kind == spec.kind)
            .collect();
        let mut items = Vec::with_capacity(2 + matching.len());
        items.push(Brace::atom(spec.collection_class));
        items.push(Brace::num(matching.len() as i64));
        for child in matching {
            let tuple = encode_tuple(child, child_schema, resolver)?;
            let mut entry = Vec::with_capacity(2 + child_schema.inline_children.len());
            entry.push(tuple);
            entry.push(Brace::num(child_schema.inline_children.len() as i64));
            if !child_schema.inline_children.is_empty() {
                entry.extend(encode_inline_collections(
                    child,
                    child_schema,
                    profile,
                    resolver,
                )?);
            }
            items.push(Brace::List(entry));
        }
        collections.push(Brace::List(items));
    }
    Ok(collections)
}

/// Decodes a row with zero or more inline child collections (`{1, <tuple>, K, <collections>...}`),
/// optionally resolving historical revisions for the root tuple.
pub fn decode_inline_row_with_revision(
    kind: ObjectKind,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    revision_lookup: impl FnOnce(&str, usize) -> Option<&'static ibcmd_format_schema::RevisionSpec>,
) -> Result<IrObject> {
    Ok(decode_inline_row_with_revision_spec(kind, row, profile, resolver, revision_lookup)?.0)
}

/// Like [`decode_inline_row_with_revision`], returning the matched revision
/// alongside the decoded object.
pub fn decode_inline_row_with_revision_spec(
    kind: ObjectKind,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    revision_lookup: impl FnOnce(&str, usize) -> Option<&'static ibcmd_format_schema::RevisionSpec>,
) -> Result<(IrObject, &'static ibcmd_format_schema::RevisionSpec)> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let label = format!("{} row", kind.xml_name());
    let root = as_list(row, &label)?;
    let expected_len = 3 + schema.inline_children.len();
    if root.len() != expected_len || as_i64(&root[0], &label)? != 1 {
        bail!("{label} must be a {expected_len}-member list opening with 1");
    }
    let tuple_items = as_list(&root[1], &label)?;
    let rev_tag = as_atom(item(tuple_items, 0, &label)?, &label)?;
    let revision = revision_lookup(rev_tag, tuple_items.len()).ok_or_else(|| {
        anyhow!(
            "unsupported {} record revision {rev_tag} with {} members",
            kind.xml_name(),
            tuple_items.len()
        )
    })?;
    let mut object = decode_tuple_with_revision(&root[1], schema, revision, resolver)?;
    let declared_cols = usize::try_from(as_i64(&root[2], &label)?)
        .map_err(|_| anyhow!("{label}: negative inline collection count"))?;
    if declared_cols != schema.inline_children.len() {
        bail!(
            "{label}: expected {} inline child collections, got {declared_cols}",
            schema.inline_children.len()
        );
    }
    if !schema.inline_children.is_empty() {
        object.children = decode_inline_collections(&root[3..], schema, profile, resolver)?;
    }
    Ok((object, revision))
}

/// Decodes a row with zero or more inline child collections (`{1, <tuple>, K, <collections>...}`).
pub fn decode_inline_row(
    kind: ObjectKind,
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    decode_inline_row_with_revision(kind, row, profile, resolver, |tag, arity| {
        (tag == schema.revision.revision_tag && arity == schema.revision.arity)
            .then_some(&schema.revision)
    })
}

/// Encodes an [`IrObject`] with zero or more inline child collections into `{1, <tuple>, K, <collections>...}`.
pub fn encode_inline_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let tuple = encode_tuple(object, schema, resolver)?;
    let mut root = Vec::with_capacity(3 + schema.inline_children.len());
    root.push(Brace::num(1));
    root.push(tuple);
    root.push(Brace::num(schema.inline_children.len() as i64));
    if !schema.inline_children.is_empty() {
        root.extend(encode_inline_collections(
            object, schema, profile, resolver,
        )?);
    }
    Ok(Brace::List(root))
}

/// Decodes an `XDTOPackage` descriptor row `{1, {1, <header>, "Namespace"}, 0}`.
pub fn decode_xdto_package_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::XDTOPackage, row, profile, resolver)
}

/// Encodes an `XDTOPackage` [`IrObject`] into `{1, {1, <header>, "Namespace"}, 0}`.
pub fn encode_xdto_package_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a `WebService` descriptor row (supports historical rev `3` and current rev `4`)
/// with inline `Operation` -> `Parameter` children.
pub fn decode_web_service_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_inline_row_with_revision(
        ObjectKind::WebService,
        row,
        profile,
        resolver,
        ibcmd_format_schema::web_service::record_revision,
    )
}

/// Encodes a `WebService` [`IrObject`] (canonical rev `4`) with inline `Operation` -> `Parameter`.
pub fn encode_web_service_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_inline_row(object, profile, resolver)
}

/// Decodes an `HTTPService` descriptor row (rev `2` or historical rev `1`)
/// with inline `URLTemplate` -> `Method` children.
pub fn decode_http_service_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_inline_row_with_revision(
        ObjectKind::HTTPService,
        row,
        profile,
        resolver,
        ibcmd_format_schema::http_service::record_revision,
    )
}

/// Encodes an `HTTPService` [`IrObject`] with inline `URLTemplate` -> `Method` children.
pub fn encode_http_service_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_inline_row(object, profile, resolver)
}

/// Decodes a `WSReference` descriptor row `{1, {2, {"LocationURL", 0}, <header>, <type_id>, <value_id>}, 0}`.
pub fn decode_ws_reference_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::WSReference, row, profile, resolver)
}

/// Encodes a `WSReference` [`IrObject`].
pub fn encode_ws_reference_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes an `IntegrationService` descriptor row with inline `IntegrationServiceChannel` children.
pub fn decode_integration_service_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_inline_row(ObjectKind::IntegrationService, row, profile, resolver)
}

/// Encodes an `IntegrationService` [`IrObject`] with inline `IntegrationServiceChannel` children.
pub fn encode_integration_service_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_inline_row(object, profile, resolver)
}

/// Decodes a `Bot` descriptor row `{1, {1, <header>, predefined, <picture>}, 0}`.
pub fn decode_bot_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::Bot, row, profile, resolver)
}

/// Encodes a `Bot` [`IrObject`].
pub fn encode_bot_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

fn populate_md_header_fields(
    object: &mut IrObject,
    header: &crate::md_header::MdObjectHeader,
    schema: &ResolvedSchema,
) {
    object.uuid = header.uuid.clone();
    for spec in &schema.fields {
        match spec.brace {
            BraceSlot::HeaderName => {
                object.set(spec.id, IrValue::Str(header.name.clone()));
            }
            BraceSlot::HeaderSynonym => {
                object.set(spec.id, IrValue::Localized(header.synonym.clone()));
            }
            BraceSlot::HeaderComment => {
                object.set(spec.id, IrValue::Str(header.comment.clone()));
            }
            BraceSlot::HeaderBelonging
                if header.belonging == crate::md_header::ObjectBelonging::Adopted =>
            {
                object.set(spec.id, IrValue::Str("Adopted".to_owned()));
            }
            BraceSlot::HeaderExtendedObject => {
                if let Some(base) = &header.extended_configuration_object {
                    object.set(spec.id, IrValue::Uuid(base.clone()));
                }
            }
            BraceSlot::HeaderActionOnConfigurationObjectMissing
                if header.belonging == crate::md_header::ObjectBelonging::Adopted =>
            {
                object.set(
                    spec.id,
                    IrValue::Enum(Some(
                        header
                            .action_on_configuration_object_missing
                            .xml_name()
                            .to_owned(),
                    )),
                );
            }
            _ => {}
        }
    }
    object.header = Some(header.clone());
}

fn build_md_header_from_ir(
    object: &IrObject,
    schema: &ResolvedSchema,
) -> Result<crate::md_header::MdObjectHeader> {
    let name = schema
        .fields
        .iter()
        .find(|f| f.brace == BraceSlot::HeaderName)
        .and_then(|f| object.get(f.id))
        .and_then(IrValue::as_str)
        .unwrap_or_else(|| object.name());
    let syn = schema
        .fields
        .iter()
        .find(|f| f.brace == BraceSlot::HeaderSynonym)
        .and_then(|f| object.get(f.id))
        .and_then(IrValue::as_localized)
        .unwrap_or(&[]);
    let comment = schema
        .fields
        .iter()
        .find(|f| f.brace == BraceSlot::HeaderComment)
        .and_then(|f| object.get(f.id))
        .and_then(IrValue::as_str)
        .unwrap_or("");
    let mut header = object.header.clone().unwrap_or_else(|| {
        crate::md_header::MdObjectHeader::native(&object.uuid, name, syn.to_vec(), comment)
    });
    header.uuid = object.uuid.clone();
    header.name = name.to_owned();
    header.synonym = syn.to_vec();
    header.comment = comment.to_owned();
    for spec in &schema.fields {
        match spec.brace {
            BraceSlot::HeaderBelonging => {
                if let Some(value) = object.get(spec.id).and_then(IrValue::as_str) {
                    header.belonging = match value {
                        "0" | "Native" | "native" => crate::md_header::ObjectBelonging::Native,
                        "1" | "Adopted" | "adopted" => crate::md_header::ObjectBelonging::Adopted,
                        other => anyhow::bail!("unknown ObjectBelonging {other:?}"),
                    };
                }
            }
            BraceSlot::HeaderExtendedObject => {
                if let Some(value) = object.get(spec.id).and_then(IrValue::as_str)
                    && !value.is_empty()
                {
                    header.extended_configuration_object = Some(value.to_owned());
                }
            }
            BraceSlot::HeaderActionOnConfigurationObjectMissing => {
                if let Some(value) = object.get(spec.id).and_then(IrValue::as_str) {
                    header.action_on_configuration_object_missing =
                        crate::md_header::ActionOnConfigurationObjectMissing::from_xml(value)
                            .ok_or_else(|| {
                                anyhow::anyhow!(
                                    "unknown ActionOnConfigurationObjectMissing {value:?}"
                                )
                            })?;
                }
            }
            _ => {}
        }
    }
    Ok(header)
}

fn default_missing_field_value(
    spec: &ibcmd_format_schema::FieldSpec,
    label: &str,
) -> Result<IrValue> {
    if let Some(default_xml) = spec.xml.default_xml {
        return default_ir_value(spec.value_kind, default_xml, label);
    }
    match spec.value_kind {
        ValueKind::Str
        | ValueKind::WrappedStr { .. }
        | ValueKind::EventName
        | ValueKind::Shortcut
        | ValueKind::Handler => Ok(IrValue::Str(String::new())),
        ValueKind::Localized => Ok(IrValue::Localized(Vec::new())),
        ValueKind::Picture => Ok(IrValue::Picture(crate::ir::PictureIr::Empty)),
        ValueKind::KeyValueStringList => Ok(IrValue::KeyValueStrings(Vec::new())),
        ValueKind::EnumList(_) => Ok(IrValue::EnumList(Vec::new())),
        ValueKind::DesignTimeRef { .. } | ValueKind::WrappedDesignTimeRef { .. } => {
            Ok(IrValue::Ref(String::new()))
        }
        ValueKind::DesignTimeRefList { .. }
        | ValueKind::CompactDesignTimeRefList { .. }
        | ValueKind::FunctionalOptionContent => Ok(IrValue::RefList(Vec::new())),
        ValueKind::CommonAttributeContent => Ok(IrValue::CommonAttributeContent(Vec::new())),
        ValueKind::TypeDescription => Ok(IrValue::TypePattern(brace_list![Brace::str("Pattern")])),
        ValueKind::TypedValue => Ok(IrValue::TypedValue(crate::ir::TypedValueIr::Undefined)),
        ValueKind::ChoiceParameterLinks => Ok(IrValue::ChoiceParameterLinks(Vec::new())),
        ValueKind::ChoiceParameters => Ok(IrValue::ChoiceParameters(Vec::new())),
        ValueKind::LinkByType => Ok(IrValue::LinkByType(None)),
        _ => bail!("{label}: missing required field"),
    }
}

fn decode_functional_option_content(
    node: &Brace,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Vec<String>> {
    use ibcmd_format_schema::functional_option::CONTENT_ITEM_TYPE;
    let items = as_list(node, label)?;
    let [tag, count, entries @ ..] = items else {
        bail!("{label}: missing content header")
    };
    if as_i64(tag, label)? != 0 || usize::try_from(as_i64(count, label)?)? != entries.len() {
        bail!("{label}: invalid functional option content header");
    }
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let [marker, class, packet] = as_list(entry, label)? else {
            bail!("{label}: invalid functional option content entry");
        };
        let [version, reference] = as_list(packet, label)? else {
            bail!("{label}: invalid functional option content item");
        };
        if as_str(marker, label)? != "#"
            || as_atom(class, label)? != CONTENT_ITEM_TYPE
            || as_i64(version, label)? != 0
        {
            bail!("{label}: invalid functional option content item header");
        }
        let uuid = decode_reference_id(reference, label)?;
        if !is_uuid(&uuid) || uuid == NIL_UUID {
            bail!("{label}: missing functional option content target");
        }
        if let Some(target) =
            crate::typed_value::content_target(&uuid.to_ascii_lowercase(), resolver)?
        {
            out.push(target);
        }
    }
    Ok(out)
}

fn encode_functional_option_content(refs: &[String], resolver: &dyn RefResolver) -> Result<Brace> {
    use ibcmd_format_schema::functional_option::CONTENT_ITEM_TYPE;
    let mut out = Vec::with_capacity(2 + refs.len());
    out.push(Brace::num(0));
    out.push(Brace::num(refs.len() as i64));
    for name in refs {
        let id = crate::typed_value::resolve_uuid_or_explicit(name, resolver)?;
        if id == NIL_UUID {
            bail!("FunctionalOption.Content: missing target");
        }
        let reference = crate::typed_value::metadata_ref_uuid(&id);
        out.push(brace_list![
            Brace::str("#"),
            Brace::uuid(CONTENT_ITEM_TYPE),
            brace_list![Brace::num(0), reference],
        ]);
    }
    Ok(Brace::List(out))
}

pub(crate) fn handler_pair<'a>(
    value: Option<&'a IrValue>,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<(String, &'a str)> {
    let text = match value {
        Some(IrValue::Handler { module, method }) if is_uuid(module) => {
            return Ok((module.clone(), method));
        }
        Some(IrValue::Str(text)) => text.trim(),
        None => "",
        _ => bail!("{label}: invalid handler"),
    };
    if text.is_empty() {
        return Ok((NIL_UUID.to_owned(), ""));
    }
    let Some((module, method)) = text.rsplit_once('.') else {
        bail!("{label}: invalid handler {text}");
    };
    if is_uuid(module) {
        return Ok((module.to_owned(), method));
    }
    if !module
        .strip_prefix("CommonModule.")
        .is_some_and(|s| !s.is_empty() && !s.contains('.'))
    {
        bail!("{label}: expected CommonModule.<Module>.<Method>, got {text}");
    }
    let uuid = crate::typed_value::resolve_uuid_or_explicit(module, resolver)?;
    if !is_uuid(&uuid) {
        bail!("{label}: invalid module UUID");
    }
    Ok((uuid, method))
}

/// Decodes a `WebSocketClient` descriptor row `{1, {0, <header>, ...}, 0}`.
pub fn decode_websocket_client_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::WebSocketClient, row, profile, resolver)
}

/// Encodes a `WebSocketClient` [`IrObject`].
pub fn encode_websocket_client_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

// ---------------------------------------------------------------------------
// Service & Typed MdObject Row Codecs (#1348)
// ---------------------------------------------------------------------------

/// Decodes a `Constant` descriptor row (rev `16`). Fails closed on historical
/// rev `14` which omits `ConstantValueKey` required by 8.3.27.
pub fn decode_constant_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let object = decode_constant_row_allowing_rev14(row, profile, resolver)?;
    if object.generated_type("ValueKey").is_none() {
        bail!(
            "Constant record version 14 (12 fields) omits ConstantValueKey required by 8.3.27 (expected version 16, 17 fields)"
        );
    }
    Ok(object)
}

/// Decodes a `Constant` descriptor row, accepting historical rev `14` via
/// declarative `REV_14_SPEC` (used for name-index construction and upgrade tests).
pub fn decode_constant_row_allowing_rev14(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    Ok(decode_constant_row_with_revision(row, profile, resolver)?.0)
}

/// Decodes a `Constant` descriptor row and returns the schema revision that
/// admitted it, so callers can gate historical-only projections without
/// repeating the envelope layout.
pub fn decode_constant_row_with_revision(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<(IrObject, &'static ibcmd_format_schema::RevisionSpec)> {
    decode_inline_row_with_revision_spec(
        ObjectKind::Constant,
        row,
        profile,
        resolver,
        ibcmd_format_schema::constant::record_revision,
    )
}

/// Encodes a `Constant` [`IrObject`] into a canonical rev `16` descriptor row.
pub fn encode_constant_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_constant_row_with_slot11(object, profile, resolver, None)
}

/// Encodes a `Constant` [`IrObject`], optionally preserving an existing slot-11
/// value on incremental descriptor patching.
pub fn encode_constant_row_with_slot11(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    slot11: Option<Brace>,
) -> Result<Brace> {
    let mut row = encode_standard_row(object, profile, resolver)?;
    if let Some(preserved) = slot11
        && let Some(root) = row.as_list_mut()
        && let Some(payload) = root.get_mut(1).and_then(Brace::as_list_mut)
        && let Some(slot) = payload.get_mut(ibcmd_format_schema::constant::UNREPRESENTED_SLOT)
    {
        *slot = preserved;
    }
    Ok(row)
}

pub fn decode_defined_type_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::DefinedType, row, profile, resolver)
}

pub fn encode_defined_type_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_session_parameter_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::SessionParameter, row, profile, resolver)
}

// Legacy headers can be indexed, but declared separation needs an ordinary
// metadata identity. Check the stored tag before it is lost in the IR.
fn require_ordinary_identity(header: &Brace, kind: &str) -> Result<()> {
    use ibcmd_schema::common_attribute as layout;
    let identity = as_list(
        item(as_list(header, kind)?, layout::HEADER_IDENTITY_SLOT, kind)?,
        kind,
    )?;
    if identity.len() != layout::HEADER_IDENTITY_FIELDS
        || identity[layout::HEADER_IDENTITY_VERSION] != Brace::num(1)
        || identity[layout::HEADER_IDENTITY_RESERVED] != Brace::num(0)
    {
        bail!("invalid ordinary {kind} metadata identity");
    }
    Ok(())
}

/// Decode a session parameter used to declare a data separator.
pub fn decode_declared_session_parameter_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_schema::common_attribute::{self as layout, SessionParameterLayout};
    let header = row
        .at(&[
            layout::ROW_PAYLOAD_SLOT,
            SessionParameterLayout::TYPED_HEADER_SLOT,
            layout::TYPED_HEADER_IDENTITY,
        ])
        .ok_or_else(|| anyhow!("missing SessionParameter header"))?;
    require_ordinary_identity(header, "SessionParameter")?;
    decode_session_parameter_row(row, profile, resolver)
}

pub fn encode_session_parameter_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_common_attribute_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::common_attribute as schema;
    let mut object = decode_inline_row_with_revision(
        ObjectKind::CommonAttribute,
        row,
        profile,
        resolver,
        schema::record_revision,
    )?;
    let revision_tag = row
        .as_list()
        .and_then(|root| root.get(1))
        .and_then(Brace::as_list)
        .and_then(|payload| payload.first())
        .and_then(Brace::as_atom)
        .ok_or_else(|| anyhow!("CommonAttribute row has no revision tag"))?;
    let resolved = ResolvedSchema::resolve_cached(ObjectKind::CommonAttribute, profile);
    for spec in &resolved.fields {
        if let Some(default_xml) = schema::omitted_field_value(revision_tag, spec.id) {
            let value = default_ir_value(spec.value_kind, default_xml, spec.id.0)?;
            object.set(spec.id, value);
        }
    }
    Ok(object)
}

pub fn encode_common_attribute_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Reads only the validated identity and data-separation switch from an ordinary
/// `CommonAttribute` descriptor row (envelope, header identity, `DataSeparation`,
/// and `SeparatedDataUse`), leaving unrelated slots such as `Indexing` to
/// downstream restructure classification.
pub fn decode_common_attribute_separator_identity(row: &Brace) -> Result<(String, String, bool)> {
    use ibcmd_format_schema::common_attribute;
    use ibcmd_schema::common_attribute as layout;
    let root = as_list(row, "CommonAttribute row")?;
    if root.len() != layout::ROW_FIELDS
        || root[layout::ROW_VERSION_SLOT] != Brace::num(layout::ROW_VERSION)
        || root[layout::ROW_FOOTER_SLOT] != Brace::num(layout::ROW_FOOTER)
    {
        bail!("invalid ordinary CommonAttribute descriptor envelope");
    }
    let rev = &common_attribute::BASE.revision;
    let fields = as_list(&root[layout::ROW_PAYLOAD_SLOT], "CommonAttribute record")?;
    if fields.len() != rev.arity
        || as_atom(&fields[0], "CommonAttribute version")? != rev.revision_tag
    {
        bail!("invalid ordinary CommonAttribute descriptor record");
    }
    let body = as_list(&fields[layout::BODY_SLOT], "CommonAttribute body")?;
    if body.len() != layout::BODY_FIELDS || body[0] != Brace::num(layout::BODY_VERSION) {
        bail!("invalid ordinary CommonAttribute body");
    }
    let typed = as_list(
        &body[layout::TYPED_HEADER_SLOT],
        "CommonAttribute typed header",
    )?;
    if typed.len() != layout::TYPED_HEADER_FIELDS
        || typed[0] != Brace::num(layout::TYPED_HEADER_VERSION)
    {
        bail!("invalid ordinary CommonAttribute typed header");
    }
    as_list(
        &typed[layout::TYPED_HEADER_PATTERN],
        "CommonAttribute pattern",
    )?;
    let header_node = &typed[layout::TYPED_HEADER_IDENTITY];
    require_ordinary_identity(header_node, "CommonAttribute")?;
    let header = crate::md_header::MdObjectHeader::decode(header_node)?;
    let slot_of = |target: ibcmd_format_schema::FieldId| -> Result<usize> {
        rev.slots
            .iter()
            .position(|slot| matches!(slot, SlotAccounting::Field(id) if *id == target))
            .ok_or_else(|| anyhow!("CommonAttribute schema missing slot {}", target.0))
    };
    let use_mode_slot = slot_of(common_attribute::F_SEPARATED_DATA_USE)?;
    crate::typed_value::decode_enum_wire(
        &fields[use_mode_slot],
        &common_attribute::SEPARATED_DATA_USE_VALUES,
    )?;
    let sep_slot = slot_of(common_attribute::F_DATA_SEPARATION)?;
    let sep = crate::typed_value::decode_enum_wire(
        &fields[sep_slot],
        &common_attribute::DATA_SEPARATION_VALUES,
    )?;
    Ok((header.uuid, header.name, sep.as_deref() == Some("Separate")))
}

pub fn decode_functional_option_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::FunctionalOption, row, profile, resolver)
}

pub fn encode_functional_option_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_functional_options_parameter_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(
        ObjectKind::FunctionalOptionsParameter,
        row,
        profile,
        resolver,
    )
}

pub fn encode_functional_options_parameter_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_event_subscription_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::EventSubscription, row, profile, resolver)
}

pub fn encode_event_subscription_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_scheduled_job_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::ScheduledJob, row, profile, resolver)
}

pub fn encode_scheduled_job_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

pub fn decode_document_numerator_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_standard_row(ObjectKind::DocumentNumerator, row, profile, resolver)
}

pub fn encode_document_numerator_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
}

/// Decodes a `Sequence` descriptor row (rev `6` or historical rev `5`) with
/// inline `SequenceDimension` children via [`decode_inline_row_with_revision`].
pub fn decode_sequence_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::sequence;
    decode_inline_row_with_revision(
        ObjectKind::Sequence,
        row,
        profile,
        resolver,
        sequence::record_revision,
    )
}

/// Encodes a `Sequence` [`IrObject`] (canonical rev `6`) with inline `Dimensions`.
pub fn encode_sequence_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_inline_row(object, profile, resolver)
}

fn find_collection_entries<'a>(
    root: &'a [Brace],
    class_id: &str,
    label: &str,
) -> Result<&'a [Brace]> {
    let declared = usize::try_from(as_i64(item(root, 2, label)?, label)?)?;
    if declared.checked_add(3) != Some(root.len()) {
        bail!("{label}: collection count mismatch");
    }
    for section in &root[3..] {
        let (class, entries) = crate::db_object_codec::collection_members(section)?;
        if class == class_id {
            return Ok(entries);
        }
    }
    bail!("{label}: missing collection {class_id}")
}

fn decode_owned_ref_collection(
    entries: &[Brace],
    owner_full_name: &str,
    kind: ObjectKind,
    resolver: &dyn RefResolver,
) -> Result<Vec<crate::ir::OwnedChildRefIr>> {
    let tag = kind.xml_name();
    entries
        .iter()
        .map(|entry| {
            let uuid = as_atom(entry, tag)?.to_ascii_lowercase();
            let short_name =
                crate::db_object_codec::owned_short_name(tag, &uuid, owner_full_name, resolver)?;
            Ok(crate::ir::OwnedChildRefIr {
                kind,
                xml_tag: tag.to_owned(),
                short_name,
                uuid,
            })
        })
        .collect()
}

fn encode_owned_ref_collection(
    class_id: &str,
    owner_full_name: &str,
    xml_tag: &str,
    object: &IrObject,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let refs =
        crate::db_object_codec::encode_owned_refs(object, xml_tag, owner_full_name, resolver)?;
    Ok(crate::db_object_codec::make_collection(class_id, refs))
}

/// Reads the names contributed by the owner row itself. Forms and templates
/// live in separate rows and cannot be named until the owner is indexed.
pub fn decode_filter_criterion_names(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::filter_criterion as fc;
    let root = as_list(row, "FilterCriterion row")?;
    if root.len() < 3 || as_i64(&root[0], "FilterCriterion row")? != 1 {
        bail!("FilterCriterion row must open with 1");
    }
    let schema = ResolvedSchema::resolve_cached(ObjectKind::FilterCriterion, profile);
    let mut object = decode_tuple(&root[1], schema, resolver)?;
    for stored in find_collection_entries(root, fc::COMMANDS_COLLECTION_ID, "FilterCriterion")? {
        object
            .children
            .push(crate::db_object_codec::decode_owned_command_item(
                stored,
                ObjectKind::FilterCriterionCommand,
                true,
                profile,
                resolver,
            )?);
    }
    Ok(object)
}

/// Decodes a `FilterCriterion` row including the separately stored form references.
pub fn decode_filter_criterion_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::filter_criterion as fc;
    let mut object = decode_filter_criterion_names(row, profile, resolver)?;
    let root = as_list(row, "FilterCriterion row")?;
    if root.len() != 5 {
        bail!("FilterCriterion: expected exactly two collections");
    }
    let full_name = format!("FilterCriterion.{}", object.name());
    object.owned_refs = decode_owned_ref_collection(
        find_collection_entries(root, fc::FORMS_COLLECTION_ID, "FilterCriterion")?,
        &full_name,
        ObjectKind::Form,
        resolver,
    )?;
    Ok(object)
}

/// Encodes a `FilterCriterion` [`IrObject`] with owned `Form` and `Command` collections.
pub fn encode_filter_criterion_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    use ibcmd_format_schema::filter_criterion as fc;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::FilterCriterion, profile);
    let tuple = encode_tuple(object, schema, resolver)?;
    let full_name = format!("FilterCriterion.{}", object.name());
    let forms = encode_owned_ref_collection(
        fc::FORMS_COLLECTION_ID,
        &full_name,
        "Form",
        object,
        resolver,
    )?;
    let cmds = object
        .children
        .iter()
        .filter(|child| child.kind == ObjectKind::FilterCriterionCommand)
        .map(|cmd| crate::db_object_codec::encode_owned_command_item(cmd, true, profile, resolver))
        .collect::<Result<Vec<_>>>()?;
    Ok(brace_list![
        Brace::num(1),
        tuple,
        Brace::num(2),
        forms,
        crate::db_object_codec::make_collection(fc::COMMANDS_COLLECTION_ID, cmds),
    ])
}

/// Reads the storage name and generated type before forms and templates are indexed.
pub fn decode_settings_storage_names(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let root = as_list(row, "SettingsStorage row")?;
    if root.len() < 3 || as_i64(&root[0], "SettingsStorage row")? != 1 {
        bail!("SettingsStorage row must open with 1");
    }
    let schema = ResolvedSchema::resolve_cached(ObjectKind::SettingsStorage, profile);
    decode_tuple(&root[1], schema, resolver)
}

/// Decodes a `SettingsStorage` descriptor row with owned `Template` and `Form` refs.
pub fn decode_settings_storage_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    use ibcmd_format_schema::settings_storage as ss;
    let mut object = decode_settings_storage_names(row, profile, resolver)?;
    let root = as_list(row, "SettingsStorage row")?;
    if root.len() != 5 {
        bail!("SettingsStorage: expected exactly two collections");
    }
    let full_name = format!("SettingsStorage.{}", object.name());
    let forms = decode_owned_ref_collection(
        find_collection_entries(root, ss::FORMS_COLLECTION_ID, "SettingsStorage")?,
        &full_name,
        ObjectKind::Form,
        resolver,
    )?;
    let templates = decode_owned_ref_collection(
        find_collection_entries(root, ss::TEMPLATES_COLLECTION_ID, "SettingsStorage")?,
        &full_name,
        ObjectKind::Template,
        resolver,
    )?;
    object.owned_refs.extend(forms);
    object.owned_refs.extend(templates);
    Ok(object)
}

/// Encodes a `SettingsStorage` [`IrObject`] with owned `Template` and `Form` collections.
pub fn encode_settings_storage_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    use ibcmd_format_schema::settings_storage as ss;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::SettingsStorage, profile);
    let tuple = encode_tuple(object, schema, resolver)?;
    let full_name = format!("SettingsStorage.{}", object.name());
    let templates = encode_owned_ref_collection(
        ss::TEMPLATES_COLLECTION_ID,
        &full_name,
        "Template",
        object,
        resolver,
    )?;
    let forms = encode_owned_ref_collection(
        ss::FORMS_COLLECTION_ID,
        &full_name,
        "Form",
        object,
        resolver,
    )?;
    Ok(brace_list![
        Brace::num(1),
        tuple,
        Brace::num(2),
        templates,
        forms,
    ])
}

/// Applies non-default modeled fields of `object` directly onto an existing
/// `Configuration` properties tuple, verifying profile
/// representability and compatibility rules first.
pub fn patch_tuple_fields(
    base_tuple: &Brace,
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let mut items = as_list(base_tuple, schema.kind.xml_name())?.to_vec();
    let revision = stored_revision(&items, schema);
    if items.len() != revision.arity {
        bail!(
            "{:?}@{:?}: base tuple has {} fields, expected {}",
            object.kind,
            profile,
            items.len(),
            revision.arity
        );
    }
    if schema.kind == ObjectKind::Configuration
        && items.first().and_then(Brace::as_atom) != Some(revision.revision_tag)
    {
        bail!("Configuration: expected revision {}", revision.revision_tag);
    }
    for spec in &schema.fields {
        let Some(value) = object.get(spec.id) else {
            continue;
        };
        let label = format!("{:?}.{}", object.kind, spec.id.0);
        match (spec.brace, spec.value_kind) {
            (BraceSlot::Tuple(slot), _) => {
                items[slot] =
                    encode_field_value(value, spec.value_kind, profile, resolver, &label)?;
            }
            (BraceSlot::RecordField, _) => {
                let slot = schema
                    .revision
                    .slots
                    .iter()
                    .position(|s| *s == SlotAccounting::Field(spec.id))
                    .ok_or_else(|| anyhow!("{label}: field has no slot in revision"))?;
                items[slot] = encode_record_field(value, spec, profile, resolver, &label)?;
            }
            (BraceSlot::TuplePair(first, second), ValueKind::Enum(_)) => {
                let (c1, c2) = enum_pair(spec.value_kind, value, &label)?;
                items[first] = Brace::atom(c1);
                items[second] = Brace::atom(c2);
            }
            (BraceSlot::HeaderName | BraceSlot::HeaderSynonym | BraceSlot::HeaderComment, _) => {
                let header_slot = schema
                    .revision
                    .slots
                    .iter()
                    .position(|s| {
                        matches!(s, SlotAccounting::Header | SlotAccounting::WrappedHeader)
                    })
                    .ok_or_else(|| anyhow!("{label}: schema has no Header slot"))?;
                patch_header_field(&mut items[header_slot], spec.brace, value, &label)?;
            }
            _ => {}
        }
    }
    let result = Brace::list(items);
    // Validate profile compatibility rules against the final effective tuple
    // (catches forbidden values inherited from `base_tuple`, e.g. Version8_1 on V8_5_4).
    if !schema.compatibility_rules.is_empty() {
        let final_items = as_list(&result, schema.kind.xml_name())?;
        let mut effective = IrObject::new(object.kind, &object.uuid);
        for rule in &schema.compatibility_rules {
            let ibcmd_format_schema::CompatibilityRule::ForbidFieldValue { field, .. } = rule;
            if let Some(spec) = schema.field(*field)
                && let Some(slot) = match spec.brace {
                    BraceSlot::Tuple(slot) => Some(slot),
                    BraceSlot::RecordField => schema
                        .revision
                        .slots
                        .iter()
                        .position(|s| *s == SlotAccounting::Field(spec.id)),
                    _ => None,
                }
            {
                let label = format!("{:?}.{}", object.kind, spec.id.0);
                let val = if matches!(spec.value_kind, ValueKind::VersionToken) {
                    IrValue::Enum(Some(decode_version_token(
                        &final_items[slot],
                        &label,
                        profile,
                    )?))
                } else {
                    decode_field_value(&final_items[slot], spec.value_kind, resolver, &label)?
                };
                effective.set(*field, val);
            }
        }
        validate_profile_compatibility(&effective, profile)?;
    }
    Ok(result)
}

fn patch_header_field(
    header_node: &mut Brace,
    slot: BraceSlot,
    value: &IrValue,
    label: &str,
) -> Result<()> {
    let outer = header_node
        .as_list_mut()
        .ok_or_else(|| anyhow!("{label}: header slot is not a list"))?;
    let is_wrapped = outer.len() == 2
        && matches!(outer.first(), Some(Brace::Atom(a)) if a == "0")
        && outer.get(1).and_then(Brace::as_list).is_some();
    let inner = if is_wrapped {
        outer
            .get_mut(1)
            .and_then(Brace::as_list_mut)
            .ok_or_else(|| anyhow!("{label}: wrapped header inner node is not a list"))?
    } else {
        outer
    };
    if !matches!(
        inner.first(),
        Some(Brace::Atom(a)) if matches!(a.as_str(), "0" | "1" | "2" | "3" | "4")
    ) || inner.len() < 5
    {
        bail!("{label}: malformed metadata header");
    }
    match (slot, value) {
        (BraceSlot::HeaderName, IrValue::Str(s)) => inner[2] = Brace::str(s),
        (BraceSlot::HeaderSynonym, IrValue::Localized(v)) => inner[3] = encode_localized(v),
        (BraceSlot::HeaderComment, IrValue::Str(s)) => inner[4] = Brace::str(s),
        _ => bail!("{label}: incompatible IR value {value:?} for header slot {slot:?}"),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Direct Single-Pass Form V8.5 Trailer & Item Tail Codecs (NO 2.21->2.20!)
// ---------------------------------------------------------------------------

/// Decodes the 12 logical trailer slots of a rev-59 Form root directly from
/// its raw trailer members (handling all 8 optional panel bitmasks `0..8`).
pub fn decode_form_root_trailer(
    raw_trailer: &[Brace],
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Form, profile);
    let mut object = IrObject::new(ObjectKind::Form, "");
    if profile == ProfileId::V8_3_27 {
        if !raw_trailer.is_empty() {
            bail!("Form@V8_3_27 (rev 50) does not accept a rev-59 trailer");
        }
        return Ok(object);
    }

    let logical = extract_form_v59_logical_trailer(raw_trailer)?;
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::ConstDefault(expected_raw) => {
                let actual = logical[index].format_inline();
                if actual != *expected_raw {
                    bail!(
                        "Form@{profile:?} trailer slot {index}: expected constant `{expected_raw}`, got `{actual}`"
                    );
                }
            }
            SlotAccounting::Field(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                let label = format!("Form.{}", spec.id.0);
                let val = decode_field_value(&logical[index], spec.value_kind, resolver, &label)?;
                object.set(spec.id, val);
            }
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::RevisionTag
            | SlotAccounting::Header
            | SlotAccounting::WrappedHeader
            | SlotAccounting::GeneratedTypeId(_)
            | SlotAccounting::GeneratedValueId(_)
            | SlotAccounting::ThisNode
            | SlotAccounting::NilUuidDefault
            | SlotAccounting::FieldGroup(_)
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::TypedHeader(_)
            | SlotAccounting::AttributeBody
            | SlotAccounting::HandlerModule(_)
            | SlotAccounting::HandlerMethod(_)
            | SlotAccounting::IgnoredWithDefault(_)
            | SlotAccounting::FieldPairSecond(_) => {}
        }
    }
    Ok(object)
}

/// Encodes the 12 logical trailer slots of a rev-59 Form root directly from `IrObject`
/// (preserving any optional panels present in `base_raw_trailer`).
pub fn encode_form_root_trailer(
    object: &IrObject,
    base_raw_trailer: &[Brace],
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Vec<Brace>> {
    check_profile_representability(object, profile)?;
    if profile == ProfileId::V8_3_27 {
        return Ok(Vec::new());
    }
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Form, profile);
    let mut raw = if base_raw_trailer.is_empty() {
        vec![Brace::num(0); form_schema::FORM_V59_TRAILER_LEN]
    } else {
        base_raw_trailer.to_vec()
    };
    let positions = form_v59_logical_positions(&raw)?;
    for spec in &schema.fields {
        if let BraceSlot::FormRootTrailer { slot, .. } = spec.brace
            && let Some(value) = object.get(spec.id)
        {
            let label = format!("Form.{}", spec.id.0);
            raw[positions[slot]] =
                encode_field_value(value, spec.value_kind, profile, resolver, &label)?;
        }
    }
    Ok(raw)
}

// SaveColors is carried in the base tail for the fact writer. The raw
// codec must still reject codes that have no XML spelling.
fn check_table_save_colors(kind: ObjectKind, revision: &str, tail: &[Brace]) -> Result<()> {
    use ibcmd_format_schema::form_v85_rules::{FactSource, TABLE_SAVE_COLORS};
    let rule = TABLE_SAVE_COLORS;
    if kind == ObjectKind::FormTable
        && let FactSource::Item(expected, slot) = rule.source
        && revision == expected
    {
        let raw = as_atom(item(tail, slot, rule.element)?, rule.element)?;
        if rule.values.from_brace(raw).is_none() {
            bail!("Table.{}: unknown code {raw}", rule.element);
        }
    }
    Ok(())
}

/// Decodes a form control's appended tail (e.g. rev-73 Table 28-slot tail or
/// rev-48 InputField 1-slot tail) directly from `ResolvedSchema`.
pub fn decode_form_item_tail(
    kind: ObjectKind,
    revision: &str,
    tail: &[Brace],
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let mut object = IrObject::new(kind, "");
    if profile == ProfileId::V8_3_27 {
        if !tail.is_empty() {
            bail!("{kind:?}@V8_3_27 does not accept an 8.5 item tail");
        }
        return Ok(object);
    }
    if revision != schema.revision.revision_tag || tail.len() != schema.revision.arity {
        bail!(
            "{kind:?}@{profile:?}: expected rev {} with {} tail slots, got rev {revision} with {}",
            schema.revision.revision_tag,
            schema.revision.arity,
            tail.len()
        );
    }
    check_table_save_colors(kind, revision, tail)?;
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::ConstDefault(expected_raw) => {
                let actual = tail[index].format_inline();
                if actual != *expected_raw {
                    bail!(
                        "{kind:?}@{profile:?} tail slot {index}: expected constant `{expected_raw}`, got `{actual}`"
                    );
                }
            }
            SlotAccounting::Field(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                if let BraceSlot::FormItemTail {
                    revision: expected_rev,
                    slot,
                    tail_len,
                } = spec.brace
                    && (revision != expected_rev || tail.len() != tail_len || slot != index)
                {
                    bail!("{kind:?}.{}: tail shape mismatch", spec.id.0);
                }
                let label = format!("{kind:?}.{}", spec.id.0);
                let val = decode_field_value(&tail[index], spec.value_kind, resolver, &label)?;
                object.set(spec.id, val);
            }
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::RevisionTag
            | SlotAccounting::Header
            | SlotAccounting::WrappedHeader
            | SlotAccounting::GeneratedTypeId(_)
            | SlotAccounting::GeneratedValueId(_)
            | SlotAccounting::ThisNode
            | SlotAccounting::NilUuidDefault
            | SlotAccounting::FieldGroup(_)
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::TypedHeader(_)
            | SlotAccounting::AttributeBody
            | SlotAccounting::HandlerModule(_)
            | SlotAccounting::HandlerMethod(_)
            | SlotAccounting::IgnoredWithDefault(_)
            | SlotAccounting::FieldPairSecond(_) => {}
        }
    }
    Ok(object)
}

/// Encodes a form control's appended tail directly from `IrObject` + `ResolvedSchema`.
pub fn encode_form_item_tail(
    object: &IrObject,
    base_tail: &[Brace],
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Vec<Brace>> {
    check_profile_representability(object, profile)?;
    if profile == ProfileId::V8_3_27 {
        return Ok(Vec::new());
    }
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let mut tail = if base_tail.is_empty() {
        default_item_tail(object.kind, schema)
    } else {
        if base_tail.len() != schema.revision.arity {
            bail!(
                "{:?}@{profile:?}: expected {} tail slots, got {}",
                object.kind,
                schema.revision.arity,
                base_tail.len()
            );
        }
        base_tail.to_vec()
    };
    for spec in &schema.fields {
        if let BraceSlot::FormItemTail { slot, .. } = spec.brace
            && let Some(value) = object.get(spec.id)
        {
            let label = format!("{:?}.{}", object.kind, spec.id.0);
            tail[slot] = encode_field_value(value, spec.value_kind, profile, resolver, &label)?;
        }
    }
    check_table_save_colors(object.kind, schema.revision.revision_tag, &tail)?;
    Ok(tail)
}

fn default_item_tail(kind: ObjectKind, schema: &ResolvedSchema) -> Vec<Brace> {
    let mut tail = vec![Brace::num(0); schema.revision.arity];
    match kind {
        ObjectKind::FormTable => {
            // Native rev-73 Table defaults for tri-state / unset slots.
            for (slot, val) in [(0, 2), (1, 2), (10, 2), (12, 2), (15, 2), (17, 2), (18, 1)] {
                if let Some(cell) = tail.get_mut(slot) {
                    *cell = Brace::num(val);
                }
            }
        }
        ObjectKind::FormInputField
        | ObjectKind::FormField
        | ObjectKind::FormCheckBoxField
        | ObjectKind::FormPictureField => {
            // Native rev-48 Field defaults: slot 0=2 (MarkRequiredComplete=auto),
            // slot 2=1 (AutoEditMode=unset), slot 3=1, slot 7=2 (ShowTitleInCard=auto),
            // slot 10=1, slot 11=2.
            for (slot, val) in [(0, 2), (2, 1), (3, 1), (7, 2), (10, 1), (11, 2)] {
                if let Some(cell) = tail.get_mut(slot) {
                    *cell = Brace::num(val);
                }
            }
        }
        ObjectKind::FormButton => {
            // Native rev-34 Button defaults: slot 5=1 (ButtonImportance=unset).
            if let Some(cell) = tail.get_mut(5) {
                *cell = Brace::num(1);
            }
        }
        _ => {}
    }
    tail
}

/// Resolves physical indices of the 12 logical members of a rev-59 Form root
/// trailer when 0..=3 optional generated panel lists follow panel slots `[2, 3, 9]`.
fn form_v59_logical_positions(raw: &[Brace]) -> Result<[usize; form_schema::FORM_V59_TRAILER_LEN]> {
    let mut positions = [0usize; form_schema::FORM_V59_TRAILER_LEN];
    let mut cursor = 0usize;
    for (logical_index, pos) in positions.iter_mut().enumerate() {
        if cursor >= raw.len() {
            bail!(
                "short rev-59 Form root trailer: ended at logical slot {logical_index} (raw len {})",
                raw.len()
            );
        }
        *pos = cursor;
        let is_panel_slot = form_schema::FORM_V59_PANEL_SLOTS.contains(&logical_index);
        if is_panel_slot {
            let flag = as_i64(&raw[cursor], "Form rev-59 panel flag")?;
            cursor += 1;
            if flag == 1 {
                // Skip the generated panel braced list immediately following the flag.
                if cursor >= raw.len() || raw[cursor].as_list().is_none() {
                    bail!("Form rev-59 panel slot {logical_index} flag=1 without panel list");
                }
                cursor += 1;
            } else if flag != 0 {
                bail!("Form rev-59 panel slot {logical_index} invalid flag {flag}");
            }
        } else {
            cursor += 1;
        }
    }
    if cursor != raw.len() {
        bail!(
            "rev-59 Form root trailer has trailing elements: consumed {cursor} of {}",
            raw.len()
        );
    }
    Ok(positions)
}

fn extract_form_v59_logical_trailer(raw: &[Brace]) -> Result<Vec<Brace>> {
    let positions = form_v59_logical_positions(raw)?;
    Ok(positions.into_iter().map(|p| raw[p].clone()).collect())
}

/// Small formatting helper to inspect a `Brace` inline for const checks.
pub(crate) trait InlineBrace {
    fn format_inline(&self) -> String;
}

impl InlineBrace for Brace {
    fn format_inline(&self) -> String {
        match self {
            Brace::Atom(a) => a.clone(),
            Brace::Str(s) => format!("\"{}\"", s.replace('"', "\"\"")),
            Brace::List(items) => {
                let mut out = String::from("{");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&item.format_inline());
                }
                out.push('}');
                out
            }
        }
    }
}

#[test]
fn metadata_reference_lists_preserve_kind_and_explicit_uuid_rules() -> Result<()> {
    let mut resolver = crate::ir::MapResolver::default();
    let role = "aaaa1111-0000-4000-8000-000000000001";
    let other = "bbbb2222-0000-4000-8000-000000000002";
    resolver.insert("Role.Reader", role);
    resolver.insert("Catalog.Items", other);
    let explicit = format!("0:{}", other.to_ascii_uppercase());
    let roles = |name: &str| {
        encode_design_time_ref_list(&[name.into()], Some("Role"), &resolver, "DefaultRoles")
    };
    assert_eq!(
        roles("Role.Reader")?.format_inline(),
        format!(r##"{{0,1,{{"#",{DESIGN_TIME_REFERENCE_CLASS_ID},{{1,{role}}}}}}}"##)
    );
    for invalid in ["Catalog.Items", "Role.Missing", other, &explicit] {
        assert!(roles(invalid).is_err(), "accepted {invalid} as a role");
    }
    let content = encode_design_time_ref_list(
        &[role.to_ascii_uppercase(), explicit],
        None,
        &resolver,
        "Content",
    )?;
    assert!(content.format_inline().contains(other));
    assert_eq!(
        decode_design_time_ref_list(&content, None, &resolver, false, "Content")?,
        ["Role.Reader", "Catalog.Items"]
    );
    Ok(())
}
