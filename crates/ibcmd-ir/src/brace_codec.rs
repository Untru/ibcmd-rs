//! Single-pass, schema-driven CF/1CD/SQL brace codec (`Brace <-> IrObject`).
//!
//! Reads and writes revision slots directly from [`ResolvedSchema`] with no
//! intermediate `2.21 -> 2.20` down-conversion.

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_format_schema::{
    BraceSlot, DESIGN_TIME_REFERENCE_CLASS_ID, ObjectKind, ProfileId, ResolvedSchema,
    SlotAccounting, ValueKind, form as form_schema,
};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use ibcmd_restructure::brace_list;

use crate::ir::{
    GeneratedTypeIr, IrObject, IrValue, LocalizedText, RefResolver, XdtoPackageRef,
    check_profile_representability, check_schema_representability, validate_profile_compatibility,
};

// ---------------------------------------------------------------------------
// Primitive Brace helpers
// ---------------------------------------------------------------------------

fn as_list<'a>(node: &'a Brace, label: &str) -> Result<&'a [Brace]> {
    node.as_list()
        .ok_or_else(|| anyhow!("{label}: expected brace list"))
}

fn parse_const_default(raw: &str) -> Result<Brace> {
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

fn item<'a>(items: &'a [Brace], index: usize, label: &str) -> Result<&'a Brace> {
    items
        .get(index)
        .ok_or_else(|| anyhow!("{label}: missing element at index {index}"))
}

fn as_atom<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    match node {
        Brace::Atom(s) => Ok(s.as_str()),
        _ => bail!("{label}: expected atom"),
    }
}

fn as_str<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    match node {
        Brace::Str(s) => Ok(s.as_str()),
        _ => bail!("{label}: expected quoted string"),
    }
}

fn as_i64(node: &Brace, label: &str) -> Result<i64> {
    as_atom(node, label)?
        .parse::<i64>()
        .map_err(|_| anyhow!("{label}: expected integer"))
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

fn to_lf(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    }
}

fn decode_localized(node: &Brace, label: &str) -> Result<LocalizedText> {
    let items = as_list(node, label)?;
    let count = usize::try_from(as_i64(item(items, 0, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative localized count"))?;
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
    let mut out = Vec::with_capacity(count);
    for pair in items[1..].as_chunks::<2>().0 {
        let lang = as_str(&pair[0], label)?.to_owned();
        let text = as_str(&pair[1], label)?.replace("\r\n", "\n");
        out.push((lang, text));
    }
    Ok(out)
}

fn encode_localized(values: &[(String, String)]) -> Brace {
    let mut items = Vec::with_capacity(1 + values.len() * 2);
    items.push(Brace::num(values.len() as i64));
    for (lang, text) in values {
        items.push(Brace::str(lang));
        items.push(Brace::str(text.replace('\n', "\r\n")));
    }
    Brace::list(items)
}

fn decode_design_time_ref_list(
    node: &Brace,
    expected_kind: Option<&str>,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Vec<String>> {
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
    let mut out = Vec::with_capacity(count);
    for entry in &items[2..] {
        let fields = as_list(entry, label)?;
        if fields.len() != 3 {
            bail!(
                "{label}: ref entry must have 3 fields, got {}",
                fields.len()
            );
        }
        if as_str(&fields[0], label)? != "#"
            || as_atom(&fields[1], label)? != DESIGN_TIME_REFERENCE_CLASS_ID
        {
            bail!("{label}: invalid design-time reference header");
        }
        let target = as_list(&fields[2], label)?;
        if target.len() != 2 || as_i64(&target[0], label)? != 1 {
            bail!("{label}: invalid design-time reference target");
        }
        let uuid = as_atom(&target[1], label)?.to_ascii_lowercase();
        let resolved = match resolver.name_of(&uuid) {
            Some(name) => {
                if let Some(kind) = expected_kind
                    && !name.starts_with(&format!("{kind}."))
                {
                    bail!("{label}: expected `{kind}.*`, resolved `{name}`");
                }
                name.to_owned()
            }
            None if resolver.allow_raw_unresolved_refs() => uuid,
            None => bail!("{label}: unresolved object uuid `{uuid}`"),
        };
        out.push(resolved);
    }
    Ok(out)
}

fn encode_design_time_ref_list(
    names: &[String],
    expected_kind: Option<&str>,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    let mut items = Vec::with_capacity(2 + names.len());
    items.push(Brace::num(0));
    items.push(Brace::num(names.len() as i64));
    for name in names {
        if let Some(kind) = expected_kind
            && !name.starts_with(&format!("{kind}."))
        {
            bail!("{label}: expected `{kind}.*`, got `{name}`");
        }
        let uuid = if let Some(resolved) = resolver.uuid_of(name) {
            resolved.to_owned()
        } else if expected_kind.is_none()
            && let Some(raw) = name.strip_prefix("0:")
            && is_uuid(raw)
        {
            raw.to_ascii_lowercase()
        } else if expected_kind.is_none() && is_uuid(name) {
            name.to_ascii_lowercase()
        } else {
            bail!("{label}: unknown metadata reference `{name}`");
        };
        items.push(brace_list![
            Brace::str("#"),
            Brace::atom(DESIGN_TIME_REFERENCE_CLASS_ID),
            brace_list![Brace::num(1), Brace::uuid(&uuid)],
        ]);
    }
    Ok(Brace::list(items))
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

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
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

fn decode_version_token(node: &Brace, label: &str) -> Result<String> {
    let packed = as_i64(node, label)?;
    if packed == 1 {
        return Ok("Version8_1".to_owned());
    }
    if packed == 2 {
        return Ok("Version8_2".to_owned());
    }
    if packed < 80_000 {
        bail!("{label}: unsupported packed compatibility version {packed}");
    }
    let major = packed / 10_000;
    let minor = (packed / 100) % 100;
    let patch = packed % 100;
    Ok(format!("Version{major}_{minor}_{patch}"))
}

fn encode_version_token(token: &str, label: &str) -> Result<Brace> {
    if token == "Version8_1" {
        return Ok(Brace::num(1));
    }
    if token == "Version8_2" {
        return Ok(Brace::num(2));
    }
    let rest = token
        .strip_prefix("Version")
        .ok_or_else(|| anyhow!("{label}: invalid compatibility token `{token}`"))?;
    let parts: Vec<i64> = rest
        .split('_')
        .map(str::parse::<i64>)
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("{label}: invalid compatibility token `{token}`"))?;
    if parts.len() != 3 {
        bail!("{label}: invalid compatibility token `{token}`");
    }
    Ok(Brace::num(parts[0] * 10_000 + parts[1] * 100 + parts[2]))
}

fn decode_field_value(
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
            if uuid == NIL_UUID {
                return Ok(IrValue::Ref(String::new()));
            }
            let name = resolver
                .name_of(&uuid)
                .ok_or_else(|| anyhow!("{label}: unresolved uuid `{uuid}`"))?;
            if let Some(expected) = expected_kind
                && !name.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, resolved `{name}`");
            }
            Ok(IrValue::Ref(name.to_owned()))
        }
        ValueKind::DesignTimeRefList { expected_kind } => Ok(IrValue::RefList(
            decode_design_time_ref_list(node, expected_kind, resolver, label)?,
        )),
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
        ValueKind::VersionToken => Ok(IrValue::Enum(Some(decode_version_token(node, label)?))),
        ValueKind::FieldRefList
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

fn encode_field_value(
    value: &IrValue,
    kind: ValueKind,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    match (value, kind) {
        (IrValue::Bool(b), ValueKind::Bool) => Ok(Brace::flag(*b)),
        (IrValue::Int(n), ValueKind::Int) => Ok(Brace::num(*n)),
        (IrValue::UInt(n), ValueKind::UInt) => Ok(Brace::atom(*n)),
        (IrValue::Str(s), ValueKind::Str) => Ok(Brace::str(to_crlf(s))),
        (IrValue::Str(s), ValueKind::WrappedStr { trailing_const }) => Ok(brace_list![
            Brace::str(to_crlf(s)),
            parse_const_default(trailing_const)?,
        ]),
        (IrValue::Localized(l), ValueKind::Localized) => Ok(encode_localized(l)),
        (IrValue::Uuid(u), ValueKind::Uuid) => Ok(Brace::uuid(u)),
        (IrValue::Ref(r), ValueKind::DesignTimeRef { expected_kind }) => {
            if r.is_empty() {
                return Ok(Brace::nil_uuid());
            }
            if let Some(expected) = expected_kind
                && !r.starts_with(&format!("{expected}."))
            {
                bail!("{label}: expected `{expected}.*`, got `{r}`");
            }
            let uuid = resolver
                .uuid_of(r)
                .ok_or_else(|| anyhow!("{label}: unknown ref `{r}`"))?;
            Ok(Brace::uuid(uuid))
        }
        (IrValue::RefList(refs), ValueKind::DesignTimeRefList { expected_kind }) => {
            encode_design_time_ref_list(refs, expected_kind, resolver, label)
        }
        (value, ValueKind::XdtoQName { .. }) => encode_xdto_qname(value, label),
        (IrValue::XdtoPackages(items), ValueKind::XdtoPackageList) => {
            let refs: Vec<String> = items
                .iter()
                .filter_map(|item| match item {
                    XdtoPackageRef::Reference(r) => Some(r.clone()),
                    XdtoPackageRef::Namespace(_) => None,
                })
                .collect();
            encode_design_time_ref_list(&refs, None, resolver, label)
        }
        (IrValue::KeyValueStrings(pairs), ValueKind::KeyValueStringList) => {
            Ok(encode_key_value_string_list(pairs))
        }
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
        (IrValue::Enum(Some(tok)), ValueKind::VersionToken) => encode_version_token(tok, label),
        _ => bail!("{label}: IR value {value:?} does not match schema kind {kind:?}"),
    }
}

// ---------------------------------------------------------------------------
// Generic header decoder/encoder (`{3,{1,0,<uuid>},"Name",<syn>,"Comment",0,0,<nil>,0}`)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Generic Tuple Codec (drives Subsystem, Configuration, etc. directly from schema)
// ---------------------------------------------------------------------------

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
    decode_tuple_with_revision(tuple, schema, &schema.revision, resolver)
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
    let items = as_list(tuple, schema.kind.xml_name())?;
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
    for (index, accounting) in revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag
            | SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::FieldPairSecond(_)
            | SlotAccounting::FieldGroup(_) => {}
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
                        _ => {}
                    }
                }
                object.header = Some(header);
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
                        let refs =
                            decode_design_time_ref_list(&items[index], None, resolver, &label)?;
                        let second_slot = revision
                            .slots
                            .iter()
                            .position(|s| *s == SlotAccounting::FieldPairSecond(*field_id))
                            .ok_or_else(|| {
                                anyhow!("{label}: XdtoPackageList missing FieldPairSecond slot")
                            })?;
                        let namespaces = decode_string_list(&items[second_slot], &label)?;
                        let mut combined = Vec::with_capacity(refs.len() + namespaces.len());
                        combined.extend(refs.into_iter().map(XdtoPackageRef::Reference));
                        combined.extend(namespaces.into_iter().map(XdtoPackageRef::Namespace));
                        IrValue::XdtoPackages(combined)
                    }
                    _ => decode_field_value(&items[index], spec.value_kind, resolver, &label)?,
                };
                object.set(*field_id, val);
            }
        }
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
        ValueKind::Str | ValueKind::WrappedStr { .. } => Ok(IrValue::Str(default_xml.to_owned())),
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
        ibcmd_format_schema::md_object::WriteTarget::V3,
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
    validate_profile_compatibility(object, schema.profile)?;

    let mut tuple_items = Vec::with_capacity(schema.revision.arity);
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag => {
                tuple_items.push(Brace::atom(schema.revision.revision_tag));
            }
            SlotAccounting::Header | SlotAccounting::WrappedHeader => {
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
                    crate::md_header::MdObjectHeader::native(
                        &object.uuid,
                        name,
                        syn.to_vec(),
                        comment,
                    )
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
                                    "0" | "Native" | "native" => {
                                        crate::md_header::ObjectBelonging::Native
                                    }
                                    "1" | "Adopted" | "adopted" => {
                                        crate::md_header::ObjectBelonging::Adopted
                                    }
                                    other => {
                                        anyhow::bail!("unknown ObjectBelonging {other:?}")
                                    }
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
                        _ => {}
                    }
                }
                let encoded = header.encode_to(target.header)?;
                if matches!(accounting, SlotAccounting::WrappedHeader) {
                    tuple_items.push(brace_list![Brace::num(0), encoded]);
                } else {
                    tuple_items.push(encoded);
                }
            }
            SlotAccounting::ConstDefault(raw) => {
                tuple_items.push(parse_const_default(raw)?);
            }
            SlotAccounting::Field(field_id) => {
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                let value = object.get(*field_id).ok_or_else(|| {
                    anyhow!(
                        "{} missing required field {}",
                        schema.kind.xml_name(),
                        field_id.0
                    )
                })?;
                let label = format!("{}.{}", schema.kind.xml_name(), field_id.0);
                tuple_items.push(encode_field_value(
                    value,
                    spec.value_kind,
                    schema.profile,
                    resolver,
                    &label,
                )?);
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
                    ValueKind::XdtoPackageList => {
                        let namespaces: Vec<String> = object
                            .get(*field_id)
                            .and_then(IrValue::as_xdto_packages)
                            .unwrap_or(&[])
                            .iter()
                            .filter_map(|item| match item {
                                XdtoPackageRef::Namespace(ns) => Some(ns.clone()),
                                XdtoPackageRef::Reference(_) => None,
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
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::FieldGroup(_) => {
                bail!(
                    "{} slot {index} cannot be encoded without explicit default",
                    schema.kind.xml_name()
                );
            }
        }
    }

    Ok(Brace::List(tuple_items))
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

/// Decodes a complete `Role` descriptor row `{1, {6, <header>, 1, 0, 0|1}, 0}`.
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
    let rev = if payload.get(4).and_then(Brace::as_atom) == Some("1") {
        &ibcmd_format_schema::role::REV_6_ALT_SPEC
    } else {
        &ibcmd_format_schema::role::REV_6_SPEC
    };
    decode_tuple_with_revision(&root[1], schema, rev, resolver)
}

/// Encodes an `IrObject` as the canonical `Role` descriptor row `{1, {6, <header>, 1, 0, 0}, 0}`.
pub fn encode_role_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_standard_row(object, profile, resolver)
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
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonTemplate, profile);
    decode_tuple_with_revision(&root[1], schema, rev, resolver)
}

/// Encodes an `IrObject` as the canonical rev `4` `CommonTemplate` descriptor row.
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

/// Decodes an owned `Template` descriptor-only row (`{1, {2, <type>, <header>}, 0}`).
pub fn decode_template_descriptor_row(row: &Brace, profile: ProfileId) -> Result<IrObject> {
    crate::db_object_codec::decode_template_descriptor_row(row, profile)
}

/// Encodes an owned `Template` descriptor-only row (`{1, {2, <type>, <header>}, 0}`).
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
    object.child_names = subsystem_child_names(&object, resolver)?;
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
            let uuid = own_full
                .and_then(|own| resolver.uuid_of(&format!("{own}.Subsystem.{child_name}")))
                .or_else(|| {
                    resolver.uuid_of(&format!("Subsystem.{parent_name}.Subsystem.{child_name}"))
                })
                .or_else(|| resolver.uuid_of(&format!("Subsystem.{child_name}")))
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
    Ok(object)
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

/// Decodes an `HTTPService` descriptor row with inline `URLTemplate` -> `Method` children.
pub fn decode_http_service_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    decode_inline_row(ObjectKind::HTTPService, row, profile, resolver)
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

/// Applies non-default modeled fields of `object` directly onto an existing
/// `Configuration` properties tuple (`v68` or `v76`), verifying profile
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
    if items.len() != schema.revision.arity {
        bail!(
            "{:?}@{:?}: base tuple has {} fields, expected {}",
            object.kind,
            profile,
            items.len(),
            schema.revision.arity
        );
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
                items[slot] =
                    encode_field_value(value, spec.value_kind, profile, resolver, &label)?;
            }
            (BraceSlot::TuplePair(first, second), ValueKind::Enum(map)) => {
                let IrValue::Enum(enum_val) = value else {
                    bail!("{label}: expected enum value for TuplePair");
                };
                let entry = map
                    .from_xml(enum_val.as_deref())
                    .ok_or_else(|| anyhow!("{label}: unsupported enum value `{enum_val:?}`"))?;
                let (c1, c2) = entry.brace.split_once(',').ok_or_else(|| {
                    anyhow!("{label}: invalid TuplePair wire entry `{}`", entry.brace)
                })?;
                items[first] = Brace::atom(c1);
                items[second] = Brace::atom(c2);
            }
            (BraceSlot::HeaderName | BraceSlot::HeaderSynonym | BraceSlot::HeaderComment, _) => {
                let header_slot = schema
                    .revision
                    .slots
                    .iter()
                    .position(|s| matches!(s, SlotAccounting::Header))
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
                let val =
                    decode_field_value(&final_items[slot], spec.value_kind, resolver, &label)?;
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
        Some(Brace::Atom(a)) if matches!(a.as_str(), "0" | "1" | "2" | "3")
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
            | SlotAccounting::FieldGroup(_)
            | SlotAccounting::DeferredUnmodeled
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
            | SlotAccounting::FieldGroup(_)
            | SlotAccounting::DeferredUnmodeled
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
