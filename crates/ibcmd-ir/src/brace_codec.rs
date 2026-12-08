//! Single-pass, schema-driven CF/1CD/SQL brace codec (`Brace <-> IrObject`).
//!
//! Reads and writes revision slots directly from [`ResolvedSchema`] with no
//! intermediate `2.21 -> 2.20` down-conversion.

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{
    BraceSlot, DESIGN_TIME_REFERENCE_CLASS_ID, ObjectKind, ProfileId, ResolvedSchema,
    SlotAccounting, ValueKind, form as form_schema,
};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use ibcmd_restructure::brace_list;

use crate::ir::{
    IrObject, IrValue, LocalizedText, PictureIr, RefResolver, check_profile_representability,
    validate_profile_compatibility,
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
    for pair in items[1..].chunks_exact(2) {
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
        let name = resolver
            .name_of(&uuid)
            .ok_or_else(|| anyhow!("{label}: unresolved object uuid `{uuid}`"))?;
        if let Some(kind) = expected_kind
            && !name.starts_with(&format!("{kind}."))
        {
            bail!("{label}: expected `{kind}.*`, resolved `{name}`");
        }
        out.push(name.to_owned());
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
        let uuid = resolver
            .uuid_of(name)
            .ok_or_else(|| anyhow!("{label}: unknown metadata reference `{name}`"))?;
        items.push(brace_list![
            Brace::str("#"),
            Brace::atom(DESIGN_TIME_REFERENCE_CLASS_ID),
            brace_list![Brace::num(1), Brace::uuid(uuid)],
        ]);
    }
    Ok(Brace::list(items))
}

fn decode_picture(node: &Brace, label: &str) -> Result<PictureIr> {
    let items = as_list(node, label)?;
    if items.len() != 9 || as_i64(&items[0], label)? != 4 {
        bail!("{label}: expected 9-field picture record opening with 4");
    }
    let present = as_i64(&items[1], label)?;
    if present == 0 {
        return Ok(PictureIr::Empty);
    }
    let reference = as_str(&items[3], label)?;
    let load_transparent = as_i64(&items[6], label)? != 0;
    Ok(PictureIr::Ref {
        reference: reference.to_owned(),
        load_transparent,
    })
}

fn encode_picture(picture: &PictureIr) -> Brace {
    match picture {
        PictureIr::Empty => brace_list![
            Brace::num(4),
            Brace::num(0),
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(-1),
            Brace::num(-1),
            Brace::num(1),
            Brace::num(0),
            Brace::str(""),
        ],
        PictureIr::Ref {
            reference,
            load_transparent,
        } => brace_list![
            Brace::num(4),
            Brace::num(1),
            brace_list![Brace::num(0)],
            Brace::str(reference),
            Brace::num(-1),
            Brace::num(-1),
            Brace::flag(*load_transparent),
            Brace::num(0),
            Brace::str(""),
        ],
    }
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
        ValueKind::Bool => match as_i64(node, label)? {
            0 => Ok(IrValue::Bool(false)),
            1 => Ok(IrValue::Bool(true)),
            other => bail!("{label}: invalid boolean wire code {other}"),
        },
        ValueKind::Int => Ok(IrValue::Int(as_i64(node, label)?)),
        ValueKind::Str => Ok(IrValue::Str(as_str(node, label)?.to_owned())),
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
        ValueKind::Picture => Ok(IrValue::Picture(decode_picture(node, label)?)),
        ValueKind::Enum(map) => {
            let atom = as_atom(node, label)?;
            let entry = map
                .from_brace(atom)
                .ok_or_else(|| anyhow!("{label}: unrecognized wire enum code `{atom}`"))?;
            Ok(IrValue::Enum(entry.xml.map(str::to_owned)))
        }
        ValueKind::VersionToken => Ok(IrValue::Enum(Some(decode_version_token(node, label)?))),
    }
}

fn encode_field_value(
    value: &IrValue,
    kind: ValueKind,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    match (value, kind) {
        (IrValue::Bool(b), ValueKind::Bool) => Ok(Brace::flag(*b)),
        (IrValue::Int(n), ValueKind::Int) => Ok(Brace::num(*n)),
        (IrValue::Str(s), ValueKind::Str) => Ok(Brace::str(s)),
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
        (IrValue::Picture(p), ValueKind::Picture) => Ok(encode_picture(p)),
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

fn decode_header(node: &Brace, label: &str) -> Result<(String, String, LocalizedText, String)> {
    let items = as_list(node, label)?;
    let inner = if as_atom(item(items, 0, label)?, label)? == "0" {
        // Configuration wraps the header in `{0,{3,...}}`.
        as_list(item(items, 1, label)?, label)?
    } else {
        items
    };
    if as_atom(item(inner, 0, label)?, label)? != "3" {
        bail!("{label}: metadata header does not open with 3");
    }
    let id_tuple = as_list(item(inner, 1, label)?, label)?;
    let uuid = as_atom(item(id_tuple, 2, label)?, label)?.to_ascii_lowercase();
    let name = as_str(item(inner, 2, label)?, label)?.to_owned();
    let synonym = decode_localized(item(inner, 3, label)?, label)?;
    let comment = as_str(item(inner, 4, label)?, label)?.to_owned();
    Ok((uuid, name, synonym, comment))
}

fn encode_header(uuid: &str, name: &str, synonym: &[(String, String)], comment: &str) -> Brace {
    brace_list![
        Brace::num(3),
        brace_list![Brace::num(1), Brace::num(0), Brace::uuid(uuid)],
        Brace::str(name),
        encode_localized(synonym),
        Brace::str(comment),
        Brace::num(0),
        Brace::num(0),
        Brace::nil_uuid(),
        Brace::num(0),
    ]
}

// ---------------------------------------------------------------------------
// Generic Tuple Codec (drives Subsystem, Configuration, etc. directly from schema)
// ---------------------------------------------------------------------------

/// Decodes a properties tuple directly using `schema.revision` + `schema.fields`.
///
/// Every slot in `schema.revision.slots` is checked:
/// - `RevisionTag` must equal `schema.revision.revision_tag`
/// - `Header` populates `uuid`, `Name`, `Synonym`, `Comment`
/// - `Field(id)` decodes into `IrObject.fields`
/// - `ConstDefault(expected)` is verified fail-closed
pub fn decode_tuple(
    tuple: &Brace,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let items = as_list(tuple, schema.kind.xml_name())?;
    if items.len() != schema.revision.arity {
        bail!(
            "{:?}@{:?}: expected {} tuple fields for rev {}, got {}",
            schema.kind,
            schema.profile,
            schema.revision.arity,
            schema.revision.revision_tag,
            items.len()
        );
    }
    if as_atom(&items[0], "revision")? != schema.revision.revision_tag {
        bail!(
            "{:?}@{:?}: expected revision {}, got {}",
            schema.kind,
            schema.profile,
            schema.revision.revision_tag,
            as_atom(&items[0], "revision")?
        );
    }

    let mut object = IrObject::new(schema.kind, "");
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag
            | SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::FieldPairSecond(_) => {}
            SlotAccounting::Header => {
                let (uuid, name, synonym, comment) =
                    decode_header(&items[index], schema.kind.xml_name())?;
                object.uuid = uuid;
                for spec in &schema.fields {
                    match spec.brace {
                        BraceSlot::HeaderName => {
                            object.set(spec.id, IrValue::Str(name.clone()));
                        }
                        BraceSlot::HeaderSynonym => {
                            object.set(spec.id, IrValue::Localized(synonym.clone()));
                        }
                        BraceSlot::HeaderComment => {
                            object.set(spec.id, IrValue::Str(comment.clone()));
                        }
                        _ => {}
                    }
                }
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
                    _ => decode_field_value(&items[index], spec.value_kind, resolver, &label)?,
                };
                object.set(*field_id, val);
            }
        }
    }
    Ok(object)
}

/// Encodes one metadata inner tuple directly from [`IrObject`] + [`ResolvedSchema`].
pub fn encode_tuple(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    check_profile_representability(object, schema.profile)?;
    validate_profile_compatibility(object, schema.profile)?;

    let mut tuple_items = Vec::with_capacity(schema.revision.arity);
    for (index, accounting) in schema.revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag => {
                tuple_items.push(Brace::atom(schema.revision.revision_tag));
            }
            SlotAccounting::Header => {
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
                tuple_items.push(encode_header(&object.uuid, name, syn, comment));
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
                    resolver,
                    &label,
                )?);
            }
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::FieldPairSecond(_) => {
                bail!(
                    "{} slot {index} cannot be encoded without explicit default",
                    schema.kind.xml_name()
                );
            }
        }
    }

    Ok(Brace::List(tuple_items))
}

/// Decodes a complete `Subsystem` Config row `{1, <v22 tuple>, 1, {<class>, K, <uuids>}}`.
pub fn decode_subsystem_row(
    row: &Brace,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve(ObjectKind::Subsystem, profile);
    let root = as_list(row, "Subsystem row")?;
    if root.len() != 4 || as_i64(&root[0], "Subsystem row")? != 1 {
        bail!("Subsystem row must be 4-member list opening with 1");
    }
    let mut object = decode_tuple(&root[1], &schema, resolver)?;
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
        let full = resolver
            .name_of(&uuid)
            .ok_or_else(|| anyhow!("unresolved nested subsystem `{uuid}`"))?;
        let (_, short_name) = full
            .rsplit_once(".Subsystem.")
            .ok_or_else(|| anyhow!("`{full}` is not a nested subsystem name"))?;
        object.child_uuids.push(uuid);
        object.child_names.push(short_name.to_owned());
    }
    Ok(object)
}

/// Encodes a complete `Subsystem` Config row directly from [`IrObject`] + schema.
pub fn encode_subsystem_row(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve(ObjectKind::Subsystem, profile);
    let tuple = encode_tuple(object, &schema, resolver)?;
    let Brace::List(tuple_items) = tuple else {
        unreachable!("encode_tuple always returns Brace::List");
    };

    let resolved_child_uuids: Vec<String> = if !object.child_uuids.is_empty() {
        object.child_uuids.clone()
    } else if !object.child_names.is_empty() {
        let parent_name = object.name();
        let mut uuids = Vec::with_capacity(object.child_names.len());
        for child_name in &object.child_names {
            let scoped = format!("Subsystem.{parent_name}.Subsystem.{child_name}");
            let flat = format!("Subsystem.{child_name}");
            let uuid = resolver
                .uuid_of(&scoped)
                .or_else(|| resolver.uuid_of(&flat))
                .ok_or_else(|| {
                    anyhow!(
                        "Subsystem.{parent_name}: unresolved child subsystem `{child_name}` (tried `{scoped}` and `{flat}`)"
                    )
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
    let schema = ResolvedSchema::resolve(object.kind, profile);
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
                items[slot] = encode_field_value(value, spec.value_kind, resolver, &label)?;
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
                && let BraceSlot::Tuple(slot) = spec.brace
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
    let is_wrapped = matches!(outer.first(), Some(Brace::Atom(a)) if a == "0");
    let inner = if is_wrapped {
        outer
            .get_mut(1)
            .and_then(Brace::as_list_mut)
            .ok_or_else(|| anyhow!("{label}: wrapped header inner node is not a list"))?
    } else {
        outer
    };
    if !matches!(inner.first(), Some(Brace::Atom(a)) if a == "3") || inner.len() < 5 {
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
    let schema = ResolvedSchema::resolve(ObjectKind::Form, profile);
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
    let schema = ResolvedSchema::resolve(ObjectKind::Form, profile);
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
            raw[positions[slot]] = encode_field_value(value, spec.value_kind, resolver, &label)?;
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
    let schema = ResolvedSchema::resolve(kind, profile);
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
    let schema = ResolvedSchema::resolve(object.kind, profile);
    let mut tail = if base_tail.is_empty() {
        default_item_tail(object.kind, &schema)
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
            tail[slot] = encode_field_value(value, spec.value_kind, resolver, &label)?;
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
trait InlineBrace {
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
