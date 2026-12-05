//! Type descriptions, typed values, design-time references and data paths:
//! the value encoders every family shares. Owned by the simple-objects track.
//!
//! Public API (stable; extended additively):
//! - [`type_pattern`]: a `v8:TypeDescription` element (`<Type>`, an event
//!   subscription's `<Source>`, a command's `<CommandParameterType>`, ...) ->
//!   `{"Pattern",<item>...}`, items in the order the platform stores them.
//! - [`typed_value`]: a value element carrying `xsi:type` / `xsi:nil`
//!   (`<MinValue>`, `<FillValue>`, a choice parameter's `<value>`) -> `{"U"}`,
//!   `{"S","..."}`, `{"B",1}`, `{"N",5}`, `{"D",20200101000000}`, a
//!   design-time reference or a fixed array of those.
//! - [`design_time_ref`]: `Catalog.X.EmptyRef`, `Enum.E.EnumValue.V`,
//!   `Catalog.X.<predefined item>`, `<type uuid>.<value uuid>` ->
//!   `{"#",5c14e26f-...,{0,<ref type id>,<value uuid>}}`.
//! - [`metadata_ref`]: an `xr:MDObjectRef` full name ->
//!   `{"#",157fa490-...,{1,<uuid>}}`.
//! - [`data_path`]: a field data path (`Catalog.X.Attribute.Y`,
//!   `Document.X.TabularSection.T.Attribute.A`,
//!   `Catalog.X.StandardAttribute.Owner`, `-8`, `0:<uuid>/0:<uuid>`, `0`) ->
//!   its segments (`{0,<uuid>}`, `{-5}`, `{0}`).
//! - [`object_uuid`]: a full name (`Catalog.X`, `Catalog.X.Form.F`,
//!   `Catalog.X.TabularSection.T.Attribute.A`, `Enum.E.EnumValue.V`) -> uuid.
//! - [`ref_type_id`]: `Catalog.X` -> the TypeId of `CatalogRef.X`.

use anyhow::{Result, anyhow, bail};

use super::brace::{Brace, NIL_UUID};
use super::xml::Element;
use super::{DescriptorContext, native_text};
use ibcmd_restructure::brace_list;

#[path = "types_export.rs"]
pub(crate) mod export;

// The built-in type table is the `ibcmd-1c-vocab` crate's; the root reaches
// it by these paths.
pub(crate) use ibcmd_1c_vocab::builtin_type_id;
pub use ibcmd_1c_vocab::{FIXED_ARRAY_TYPE, builtin_type_qname};

/// `{"#",<this>,{0,<type>,<value>}}`: a design-time reference value.
pub const DESIGN_TIME_REF_TYPE: &str = "5c14e26f-099b-4d37-84a6-b433d87400da";
/// `{"#",<this>,{1,<uuid>}}`: a metadata object reference (`xr:MDObjectRef`).
pub const METADATA_OBJECT_REF_TYPE: &str = "157fa490-4ce9-11d4-9415-008048da11f9";
/// `{"#",<this>,<pattern>}`: a `v8:TypeDescription` value.
pub const TYPE_DESCRIPTION_TYPE: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
/// `{"#",<this>,<0 active | 1 passive | 2 active-passive>}`: `ent:AccountType`.
pub const ACCOUNT_TYPE_TYPE: &str = "872f7198-7083-4e3e-b57e-a2a9802c769e";

/// Where the platform sorts its primitive pattern items among the uuid-typed
/// ones. A pattern is ordered by type id and the primitives sort as if their
/// ids were these. Every one of the 15 132 multi-item patterns stored in the
/// four corpora (every Config row, forms included) agrees, and bounds each
/// primitive to a narrow window: `B` in (5d12bac6, 5ddff675), `S` in
/// (9b601b75, 9c5f90e5), `D` in (a8154859, abb75494), `N` in (ac606d60,
/// b165a6f6), `L` above aec47505.
const BOOLEAN_KEY: &str = "5d800000-0000-0000-0000-000000000000";
const STRING_KEY: &str = "9c000000-0000-0000-0000-000000000000";
const DATE_KEY: &str = "aa000000-0000-0000-0000-000000000000";
const NUMBER_KEY: &str = "af000000-0000-0000-0000-000000000000";
const NULL_KEY: &str = "f0000000-0000-0000-0000-000000000000";
const BINARY_KEY: &str = "40000000-0000-0000-0000-000000000000";

/// A type the configuration generates (`CatalogRef.X`, `DefinedType.Y`,
/// `Characteristic.Z`, `CatalogObject.X`, ...) -> its TypeId.
pub fn generated_type_id(name: &str, context: &DescriptorContext) -> Option<String> {
    context.index.generated_type_id(name).map(str::to_owned)
}

/// A `v8:Type` / `v8:TypeSet` text -> the uuid its pattern item names.
pub fn named_type_id(name: &str, context: &DescriptorContext) -> Result<String> {
    if let Some(id) = builtin_type_id(name) {
        return Ok(id.to_string());
    }
    if let Some(local) = name.strip_prefix("cfg:")
        && let Some(id) = generated_type_id(local, context)
    {
        return Ok(id);
    }
    bail!("unknown type {name}")
}

/// `<Type>` -> `{"Pattern",<item>...}`. `None` (no type description at all)
/// is the empty pattern `{"Pattern"}`.
pub fn type_pattern(type_el: Option<&Element>, context: &DescriptorContext) -> Result<Brace> {
    let mut items = type_pattern_items(type_el, context)?;
    let mut out = Vec::with_capacity(items.len() + 1);
    out.push(Brace::str("Pattern"));
    out.append(&mut items);
    Ok(Brace::List(out))
}

/// The pattern's items without the `"Pattern"` head, in stored order.
pub fn type_pattern_items(
    type_el: Option<&Element>,
    context: &DescriptorContext,
) -> Result<Vec<Brace>> {
    let Some(type_el) = type_el else {
        return Ok(Vec::new());
    };
    let string_q = type_el.child("StringQualifiers");
    let number_q = type_el.child("NumberQualifiers");
    let date_q = type_el.child("DateQualifiers");
    let binary_q = type_el.child("BinaryDataQualifiers");
    let mut keyed: Vec<(String, Brace)> = Vec::new();
    for child in &type_el.children {
        let raw = child.text.trim();
        let canonical =
            if ibcmd_schema::metadata_storage_facts::type_description_name_member(&child.name) {
                canonical_type_name(child, type_el)?
            } else {
                None
            };
        let name = canonical.as_deref().unwrap_or(raw);
        match child.name.as_str() {
            "Type" => keyed.push(match name {
                "xs:boolean" => (BOOLEAN_KEY.to_string(), brace_list![Brace::str("B")]),
                "xs:string" => (STRING_KEY.to_string(), string_item(string_q)?),
                "xs:decimal" => (NUMBER_KEY.to_string(), number_item(number_q)?),
                "xs:dateTime" => (DATE_KEY.to_string(), date_item(date_q)),
                "v8:Null" => (NULL_KEY.to_string(), brace_list![Brace::str("L")]),
                "xs:base64Binary" | "v8:BinaryData" => {
                    (BINARY_KEY.to_string(), binary_item(binary_q)?)
                }
                other => type_id_item(named_type_id(other, context)?),
            }),
            "TypeSet" => keyed.push(type_id_item(named_type_id(name, context)?)),
            "TypeId" => keyed.push(type_id_item(name.to_ascii_lowercase())),
            _ => {}
        }
    }
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    keyed.dedup();
    Ok(keyed.into_iter().map(|(_, item)| item).collect())
}

/// Combine complete stored patterns in the same type-id order used by the XML
/// compiler. Merge the measured competing primitive qualifiers; do not emit
/// two incompatible instances of one primitive in a physical field.
pub fn union_exact_patterns(patterns: &[Brace]) -> Result<Brace> {
    let mut keyed: Vec<(String, Brace)> = Vec::new();
    let mut positions = std::collections::BTreeMap::<(String, String), usize>::new();
    for pattern in patterns {
        let items = pattern
            .as_list()
            .ok_or_else(|| anyhow!("type union is not a pattern"))?;
        if items.len() < 2 || items[0].as_str() != Some("Pattern") {
            bail!("type union has an incomplete pattern");
        }
        for item in &items[1..] {
            let fields = item
                .as_list()
                .ok_or_else(|| anyhow!("type union item is not a list"))?;
            let tag = fields.first().and_then(Brace::as_str);
            let key = match tag {
                Some("B") => BOOLEAN_KEY,
                Some("S") => STRING_KEY,
                Some("D") => DATE_KEY,
                Some("N") => NUMBER_KEY,
                Some("L") => NULL_KEY,
                Some("R") => BINARY_KEY,
                Some("#") => fields
                    .get(1)
                    .and_then(Brace::as_atom)
                    .ok_or_else(|| anyhow!("type union reference has no identity"))?,
                _ => bail!("type union item is unrepresented"),
            };
            let identity = (
                tag.ok_or_else(|| anyhow!("type union has no item tag"))?
                    .to_owned(),
                key.to_owned(),
            );
            if let Some(&at) = positions.get(&identity) {
                if keyed[at].1 != *item {
                    keyed[at].1 = merge_union_qualifiers(&identity.0, &keyed[at].1, item)?;
                }
            } else {
                positions.insert(identity, keyed.len());
                keyed.push((key.to_owned(), item.clone()));
            }
        }
    }
    if keyed.is_empty() {
        bail!("type union is empty");
    }
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(Brace::List(
        std::iter::once(Brace::str("Pattern"))
            .chain(keyed.into_iter().map(|(_, item)| item))
            .collect(),
    ))
}

/// Native journal columns compose finite strings by maximum length and
/// broadest allowed length, finite numbers by integer/fractional capacity
/// and sign domain, and distinct date fractions as full datetime. Other
/// competing forms require their own measured contract.
fn merge_union_qualifiers(tag: &str, left: &Brace, right: &Brace) -> Result<Brace> {
    use ibcmd_schema::document_journal::ColumnQualifier;
    let incompatible = || anyhow!("type union has competing primitive qualifiers");
    let flag = |node: &Brace| match node.as_atom()?.parse::<u8>().ok()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    match ColumnQualifier::from_tag(tag).ok_or_else(incompatible)? {
        ColumnQualifier::String => {
            let finite = |item: &Brace| {
                let [_, length, mode] = item.as_list()? else {
                    return None;
                };
                let length = length.as_atom()?.parse::<u32>().ok()?;
                (length > 0 && length <= 0x7fff_ffff).then_some((length, flag(mode)?))
            };
            let (left_length, left_variable) = finite(left).ok_or_else(incompatible)?;
            let (right_length, right_variable) = finite(right).ok_or_else(incompatible)?;
            // A finite/unlimited pair is incompatible at native XML import;
            // do not widen it to an unlimited column.
            Ok(brace_list![
                Brace::str("S"),
                Brace::atom(left_length.max(right_length)),
                Brace::flag(left_variable || right_variable)
            ])
        }
        ColumnQualifier::Number => {
            let finite = |item: &Brace| {
                let [_, digits, fraction, sign] = item.as_list()? else {
                    return None;
                };
                let digits = digits.as_atom()?.parse::<u32>().ok()?;
                let fraction = fraction.as_atom()?.parse::<u32>().ok()?;
                (digits > 0 && digits <= 38 && fraction <= digits).then_some((
                    digits.checked_sub(fraction)?,
                    fraction,
                    flag(sign)?,
                ))
            };
            let (left_integer, left_fraction, left_sign) = finite(left).ok_or_else(incompatible)?;
            let (right_integer, right_fraction, right_sign) =
                finite(right).ok_or_else(incompatible)?;
            let fraction = left_fraction.max(right_fraction);
            let digits = left_integer.max(right_integer) + fraction;
            if digits > 38 {
                bail!("type union numeric precision exceeds physical capacity");
            }
            Ok(brace_list![
                Brace::str("N"),
                Brace::atom(digits),
                Brace::atom(fraction),
                Brace::flag(left_sign && right_sign)
            ])
        }
        ColumnQualifier::Date => {
            let valid = |item: &Brace| match item.as_list() {
                Some([_]) => true,
                Some([_, fraction]) => fraction
                    .as_str()
                    .is_some_and(ColumnQualifier::valid_date_fraction),
                _ => false,
            };
            if valid(left) && valid(right) {
                Ok(brace_list![Brace::str("D")])
            } else {
                Err(incompatible())
            }
        }
    }
}

/// The lexical prefix is not part of a QName's identity. The source parser
/// retains its in-scope URI, including inherited declarations. Existing
/// compiler-generated Elements and standalone test fragments without a
/// declaration may still use the canonical spellings directly.
fn canonical_type_name(child: &Element, parent: &Element) -> Result<Option<String>> {
    let raw = child.text.trim();
    let Some((prefix, _)) = raw.split_once(':') else {
        return Ok(None);
    };
    let namespace = child.type_name_namespace.as_deref().or_else(|| {
        child
            .namespaces
            .iter()
            .chain(parent.namespaces.iter())
            .find(|(name, _)| name == prefix)
            .map(|(_, uri)| uri.as_str())
    });
    let Some(namespace) = namespace else {
        return Ok(None);
    };
    ibcmd_schema::metadata_storage_facts::canonical_type_name_in_namespace(raw, namespace)
        .map(Some)
        .ok_or_else(|| anyhow!("unknown type namespace {namespace} for {raw}"))
}

fn type_id_item(id: String) -> (String, Brace) {
    let item = brace_list![Brace::str("#"), Brace::uuid(&id)];
    (id, item)
}

fn qualifier_number(qualifiers: &Element, name: &str) -> Result<i64> {
    let text = qualifiers.child_text(name).unwrap_or("0").trim();
    text.parse::<i64>()
        .map_err(|_| anyhow!("bad <{name}> qualifier {text:?}"))
}

fn allowed_length_flag(qualifiers: &Element) -> i64 {
    match qualifiers.child_text("AllowedLength") {
        Some("Fixed") => 0,
        _ => 1,
    }
}

/// `{"S"}` (unlimited) or `{"S",<length>,<1 variable | 0 fixed>}`.
fn string_item(qualifiers: Option<&Element>) -> Result<Brace> {
    let Some(qualifiers) = qualifiers else {
        return Ok(brace_list![Brace::str("S")]);
    };
    let length = qualifier_number(qualifiers, "Length")?;
    if length == 0 {
        return Ok(brace_list![Brace::str("S")]);
    }
    Ok(brace_list![
        Brace::str("S"),
        Brace::num(length),
        Brace::num(allowed_length_flag(qualifiers)),
    ])
}

/// `{"N",<digits>,<fraction digits>,<1 nonnegative | 0 any>}`; `{"N"}` for
/// the unqualified number (`0,0,Any` or no qualifiers at all, as a form's
/// `ВыгрузкаЗагрузкаДанныхXML` attribute stores it).
fn number_item(qualifiers: Option<&Element>) -> Result<Brace> {
    let Some(qualifiers) = qualifiers else {
        return Ok(brace_list![Brace::str("N")]);
    };
    let digits = qualifier_number(qualifiers, "Digits")?;
    let fraction = qualifier_number(qualifiers, "FractionDigits")?;
    let nonnegative = qualifiers.child_text("AllowedSign") == Some("Nonnegative");
    if digits == 0 && fraction == 0 && !nonnegative {
        return Ok(brace_list![Brace::str("N")]);
    }
    Ok(brace_list![
        Brace::str("N"),
        Brace::num(digits),
        Brace::num(fraction),
        Brace::flag(nonnegative),
    ])
}

/// `{"D"}` (date and time), `{"D","D"}` (date), `{"D","T"}` (time).
fn date_item(qualifiers: Option<&Element>) -> Brace {
    match qualifiers.and_then(|qualifiers| qualifiers.child_text("DateFractions")) {
        Some("Date") => brace_list![Brace::str("D"), Brace::str("D")],
        Some("Time") => brace_list![Brace::str("D"), Brace::str("T")],
        _ => brace_list![Brace::str("D")],
    }
}

/// `{"R"}` or `{"R",<length>,<1 variable | 0 fixed>}` (binary data).
fn binary_item(qualifiers: Option<&Element>) -> Result<Brace> {
    let Some(qualifiers) = qualifiers else {
        return Ok(brace_list![Brace::str("R")]);
    };
    let length = qualifier_number(qualifiers, "Length")?;
    if length == 0 {
        return Ok(brace_list![Brace::str("R")]);
    }
    Ok(brace_list![
        Brace::str("R"),
        Brace::num(length),
        Brace::num(allowed_length_flag(qualifiers)),
    ])
}

/// A value element (`<FillValue xsi:type="xs:decimal">5</FillValue>`,
/// `<MinValue xsi:nil="true"/>`, a choice parameter's `<value>`) -> its
/// typed value. An absent element is `{"U"}`.
pub fn typed_value(value: Option<&Element>, context: &DescriptorContext) -> Result<Brace> {
    let Some(value) = value else {
        return Ok(undefined());
    };
    if value.is_nil() {
        return Ok(undefined());
    }
    let text = value.text.as_str();
    match value.attr("type") {
        Some("xs:string") => Ok(brace_list![Brace::str("S"), Brace::str(native_text(text))]),
        Some("xs:boolean") => Ok(brace_list![
            Brace::str("B"),
            Brace::flag(text.trim() == "true")
        ]),
        Some("xs:decimal") => Ok(brace_list![Brace::str("N"), Brace::atom(text.trim())]),
        Some("xs:dateTime") => Ok(brace_list![
            Brace::str("D"),
            Brace::atom(date_digits(text)?)
        ]),
        Some("xr:DesignTimeRef") => design_time_ref(text, context),
        Some("xr:MDObjectRef") => metadata_ref(text, context),
        // A characteristic chart's `ValueType`: `{"#",<type description>,<pattern>}`.
        Some("v8:TypeDescription") => Ok(brace_list![
            Brace::str("#"),
            Brace::uuid(TYPE_DESCRIPTION_TYPE),
            type_pattern(Some(value), context)?,
        ]),
        // A chart of accounts' `Type`: `{"#",<account type>,<code>}`.
        Some("ent:AccountType") => {
            let code = match text.trim() {
                "Active" => 0,
                "Passive" => 1,
                "ActivePassive" => 2,
                other => bail!("unsupported account type {other}"),
            };
            Ok(brace_list![
                Brace::str("#"),
                Brace::uuid(ACCOUNT_TYPE_TYPE),
                Brace::num(code)
            ])
        }
        Some("v8:FixedArray") => {
            let mut items = vec![Brace::num(0)];
            for member in value.children_named("Value") {
                items.push(typed_value(Some(member), context)?);
            }
            items[0] = Brace::num((items.len() - 1) as i64);
            Ok(brace_list![
                Brace::str("#"),
                Brace::uuid(FIXED_ARRAY_TYPE),
                Brace::List(items)
            ])
        }
        Some(other) => bail!("unsupported value type {other}"),
        None if value.children.is_empty() && text.trim().is_empty() => Ok(undefined()),
        None => bail!("value without xsi:type: {text:?}"),
    }
}

/// `{"U"}`: Undefined.
pub fn undefined() -> Brace {
    brace_list![Brace::str("U")]
}

/// `{"S",""}`: the empty string.
pub fn empty_string_value() -> Brace {
    brace_list![Brace::str("S"), Brace::str("")]
}

/// `0001-01-01T00:00:00` -> `00010101000000`.
pub fn date_digits(text: &str) -> Result<String> {
    let digits: String = text.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() != 14 {
        bail!("bad dateTime value {text:?}");
    }
    Ok(digits)
}

/// Reference families: the metadata kind and its `...Ref` generated type
/// prefix.
const REF_FAMILIES: &[(&str, &str)] = &[
    ("Catalog", "CatalogRef"),
    ("Document", "DocumentRef"),
    ("Enum", "EnumRef"),
    ("ExchangePlan", "ExchangePlanRef"),
    (
        "ChartOfCharacteristicTypes",
        "ChartOfCharacteristicTypesRef",
    ),
    ("ChartOfAccounts", "ChartOfAccountsRef"),
    ("ChartOfCalculationTypes", "ChartOfCalculationTypesRef"),
    ("BusinessProcess", "BusinessProcessRef"),
    ("Task", "TaskRef"),
];

/// `Catalog` -> `CatalogRef`.
pub fn ref_type_prefix(kind: &str) -> Option<&'static str> {
    REF_FAMILIES
        .iter()
        .find_map(|(family, prefix)| (*family == kind).then_some(*prefix))
}

/// The inverse: `CatalogRef` -> `Catalog`.
pub fn ref_family(prefix: &str) -> Option<&'static str> {
    REF_FAMILIES
        .iter()
        .find_map(|(family, candidate)| (*candidate == prefix).then_some(*family))
}

/// `Catalog`, `X` -> the TypeId of `CatalogRef.X`.
pub fn ref_type_id(kind: &str, name: &str, context: &DescriptorContext) -> Result<String> {
    let prefix = ref_type_prefix(kind).ok_or_else(|| anyhow!("{kind} has no reference type"))?;
    generated_type_id(&format!("{prefix}.{name}"), context)
        .ok_or_else(|| anyhow!("no generated type {prefix}.{name}"))
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.chars().enumerate().all(|(index, ch)| match index {
            8 | 13 | 18 | 23 => ch == '-',
            _ => ch.is_ascii_hexdigit(),
        })
}

/// `{"#",5c14e26f-...,{0,<ref type id>,<value uuid>}}`.
pub fn design_time_ref(text: &str, context: &DescriptorContext) -> Result<Brace> {
    let (type_id, value_id) = design_time_ref_ids(text, context)?;
    Ok(brace_list![
        Brace::str("#"),
        Brace::uuid(DESIGN_TIME_REF_TYPE),
        brace_list![Brace::num(0), Brace::uuid(&type_id), Brace::uuid(&value_id)],
    ])
}

/// The (ref type id, value id) pair a design-time reference text names.
pub fn design_time_ref_ids(text: &str, context: &DescriptorContext) -> Result<(String, String)> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((NIL_UUID.to_string(), NIL_UUID.to_string()));
    }
    if let Some((left, right)) = text.split_once('.')
        && is_uuid(left)
        && is_uuid(right)
    {
        return Ok((left.to_ascii_lowercase(), right.to_ascii_lowercase()));
    }
    let parts = text.split('.').collect::<Vec<_>>();
    if parts.len() < 3 {
        bail!("unsupported design-time reference {text}");
    }
    let (kind, name) = (parts[0], parts[1]);
    let type_id = ref_type_id(kind, name, context)?;
    let value_id = match &parts[2..] {
        ["EmptyRef"] => NIL_UUID.to_string(),
        ["EnumValue", value] => context
            .index
            .uuid_of(&format!("{kind}.{name}.EnumValue.{value}"))
            .ok_or_else(|| anyhow!("unknown enum value {text}"))?
            .to_string(),
        [item] => predefined_item_id(kind, name, item, context)?,
        _ => bail!("unsupported design-time reference {text}"),
    };
    Ok((type_id, value_id))
}

/// A predefined item of a catalog or chart by name, from the object's
/// `Ext/Predefined.xml`.
pub fn predefined_item_id(
    kind: &str,
    name: &str,
    item: &str,
    context: &DescriptorContext,
) -> Result<String> {
    let entry = context
        .index
        .objects
        .get(&format!("{kind}.{name}"))
        .ok_or_else(|| anyhow!("unknown object {kind}.{name}"))?;
    let path = super::bodies_predefined::predefined_path(&entry.path);
    let items = context.source.descriptor_predefined_names(&path)?;
    items
        .id(item)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("unknown predefined item {kind}.{name}.{item}"))
}

/// `{"#",157fa490-...,{1,<uuid>}}`: a metadata object reference by full name.
pub fn metadata_ref(full_name: &str, context: &DescriptorContext) -> Result<Brace> {
    let full_name = full_name.trim();
    if !is_uuid(full_name)
        && let Some(uuid) = context.index.metadata_reference_uuid_of(full_name)?
    {
        return Ok(metadata_ref_uuid(uuid));
    }
    Ok(metadata_ref_uuid(&object_uuid(full_name, context)?))
}

/// `{"#",157fa490-...,{1,<uuid>}}` for a known uuid.
pub fn metadata_ref_uuid(uuid: &str) -> Brace {
    brace_list![
        Brace::str("#"),
        Brace::uuid(METADATA_OBJECT_REF_TYPE),
        brace_list![Brace::num(1), Brace::uuid(uuid)],
    ]
}

/// uuid of an object or a child object by full name; a bare uuid is itself.
pub fn object_uuid(full_name: &str, context: &DescriptorContext) -> Result<String> {
    let full_name = full_name.trim();
    if is_uuid(full_name) {
        return Ok(full_name.to_ascii_lowercase());
    }
    context
        .index
        .uuid_of(full_name)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("unknown metadata object {full_name}"))
}

/// uuid of a form reference (`Catalog.X.Form.F`, `CommonForm.F`), nil uuid
/// when empty.
pub fn form_uuid(full_name: &str, context: &DescriptorContext) -> Result<String> {
    let full_name = full_name.trim();
    if full_name.is_empty() {
        return Ok(NIL_UUID.to_string());
    }
    object_uuid(full_name, context)
}

/// A family's standard attributes by the code a data path or a
/// standard-attribute block names them with.
pub fn standard_attribute_codes(kind: &str) -> Option<&'static [(&'static str, i64)]> {
    Some(match kind {
        "Catalog" => crate::metadata_model::objects::CATALOG_STANDARD,
        "Document" => crate::metadata_model::objects::DOCUMENT_STANDARD,
        "ExchangePlan" => crate::metadata_model::objects::EXCHANGE_PLAN_STANDARD,
        "ChartOfCharacteristicTypes" => crate::metadata_model::objects::CCT_STANDARD,
        "ChartOfAccounts" => crate::metadata_model::objects::COA_STANDARD,
        "ChartOfCalculationTypes" => crate::metadata_model::objects::CCALC_STANDARD,
        "BusinessProcess" => crate::metadata_model::objects::BUSINESS_PROCESS_STANDARD,
        "Task" => crate::metadata_model::objects::TASK_STANDARD,
        "Enum" => crate::metadata_model::objects::ENUM_STANDARD,
        "InformationRegister" => &[
            ("Active", -5),
            ("LineNumber", -4),
            ("Recorder", -3),
            ("Period", -2),
        ],
        "AccumulationRegister" => &[
            ("RecordType", -9),
            ("Active", -5),
            ("LineNumber", -4),
            ("Recorder", -3),
            ("Period", -2),
        ],
        "AccountingRegister" => &[
            ("PeriodAdjustment", -30),
            ("Account", -10),
            ("RecordType", -9),
            ("Active", -5),
            ("LineNumber", -4),
            ("Recorder", -3),
            ("Period", -2),
        ],
        "CalculationRegister" => &[
            ("RegistrationPeriod", -13),
            ("ReversingEntry", -11),
            ("Active", -10),
            ("EndOfBasePeriod", -9),
            ("BegOfBasePeriod", -8),
            ("EndOfActionPeriod", -7),
            ("BegOfActionPeriod", -6),
            ("ActionPeriod", -5),
            ("CalculationType", -4),
            ("LineNumber", -3),
            ("Recorder", -2),
        ],
        "DocumentJournal" => &[
            ("Type", -60003),
            ("Ref", -101),
            ("Date", -100),
            ("Posted", -7),
            ("DeletionMark", -4),
            ("Number", -2),
        ],
        _ => return None,
    })
}

/// The negative code a data path names a standard attribute by, per owner
/// kind (`LineNumber` of a tabular section: the family's marker).
pub fn standard_attribute_code(owner_kind: &str, name: &str) -> Option<i64> {
    standard_attribute_codes(owner_kind)?
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, code)| *code)
}

/// An accounting register's `ExtDimensionN` / `ExtDimensionTypeN` standard
/// attribute: `{N-1,<class>}`.
fn ext_dimension_segment(owner_kind: &str, name: &str) -> Option<Brace> {
    const EXT_DIMENSION: &str = "91162600-3161-4326-89a0-4a7cecd5092a";
    const EXT_DIMENSION_TYPE: &str = "b3b48b29-d652-47ab-9d21-7e06768c31b5";
    if owner_kind != "AccountingRegister" {
        return None;
    }
    let (class, number) = match name.strip_prefix("ExtDimensionType") {
        Some(number) => (EXT_DIMENSION_TYPE, number),
        None => (EXT_DIMENSION, name.strip_prefix("ExtDimension")?),
    };
    let number: i64 = number.parse().ok()?;
    Some(brace_list![Brace::num(number - 1), Brace::uuid(class)])
}

/// A field data path -> its segments.
pub fn data_path(text: &str, context: &DescriptorContext) -> Result<Vec<Brace>> {
    let text = text.trim();
    if text == "0" || text.is_empty() {
        return Ok(vec![brace_list![Brace::num(0)]]);
    }
    if let Ok(code) = text.parse::<i64>() {
        return Ok(vec![brace_list![Brace::num(code)]]);
    }
    if text.contains('/') {
        let mut segments = Vec::new();
        for segment in text.split('/') {
            segments.extend(data_path(segment, context)?);
        }
        return Ok(segments);
    }
    if let Some((kind, uuid)) = text.split_once(':') {
        if !is_uuid(uuid) {
            bail!("unsupported data path segment {text:?}");
        }
        return Ok(vec![brace_list![Brace::atom(kind), Brace::uuid(uuid)]]);
    }
    let parts = text.split('.').collect::<Vec<_>>();
    if parts.len() < 2 || parts.len() % 2 != 0 {
        bail!("unsupported data path {text}");
    }
    let owner = format!("{}.{}", parts[0], parts[1]);
    if parts.len() == 2 {
        return Ok(vec![brace_list![
            Brace::num(0),
            Brace::uuid(&object_uuid(&owner, context)?)
        ]]);
    }
    let mut segments = Vec::new();
    let mut prefix = owner;
    let owner_kind = parts[0];
    let mut in_section = false;
    for pair in parts[2..].chunks(2) {
        let (member_kind, member) = (pair[0], pair[1]);
        if member_kind == "StandardAttribute" {
            if let Some(segment) = ext_dimension_segment(owner_kind, member) {
                segments.push(segment);
                continue;
            }
            let code = if in_section {
                (member == "LineNumber")
                    .then(|| crate::metadata_model::objects::line_number_marker(owner_kind))
            } else {
                standard_attribute_code(owner_kind, member)
            }
            .ok_or_else(|| {
                anyhow!("unknown standard attribute {member} of {owner_kind} in {text}")
            })?;
            segments.push(brace_list![Brace::num(code)]);
        } else {
            prefix = format!("{prefix}.{member_kind}.{member}");
            segments.push(brace_list![
                Brace::num(0),
                Brace::uuid(&object_uuid(&prefix, context)?)
            ]);
            if member_kind == "TabularSection" {
                in_section = true;
            }
        }
    }
    Ok(segments)
}

/// Offline measurement of [`type_pattern`] against every type description of
/// a tree: each `<Type>` (any element holding `v8:Type` / `v8:TypeSet` /
/// `v8:TypeId` children) of a metadata XML is compiled and looked up in its
/// object's stored row; each one of an owned form's `Ext/Form.xml` in the
/// form body row (`<form uuid>.0`).
pub mod corpus {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    use anyhow::Result;
    use rayon::prelude::*;
    use serde::Serialize;

    use super::super::DescriptorContext;
    use super::super::audit::{descriptor_xmls, read_stored_row};
    use super::super::brace::{parse_row, serialize};
    use super::super::xml::{Element, MetadataXml, parse_element_tree};
    use super::type_pattern;
    use ibcmd_parallel as parallel;

    #[derive(Debug, Default, Serialize)]
    pub struct PatternAuditReport {
        pub total: usize,
        pub found: usize,
        pub missing: usize,
        pub failed: usize,
        /// By where the description sits (`Catalog`, `Form`) and why.
        pub missing_by: BTreeMap<String, usize>,
        pub failures: BTreeMap<String, usize>,
        pub samples: Vec<PatternSample>,
    }

    #[derive(Debug, Serialize)]
    pub struct PatternSample {
        pub file: String,
        pub types: String,
        pub compiled: String,
    }

    fn is_description(element: &Element) -> bool {
        element.children.iter().any(|child| {
            child.prefix == "v8" && matches!(child.name.as_str(), "Type" | "TypeSet" | "TypeId")
        }) && element
            .children
            .iter()
            .all(|child| child.children.is_empty() || child.name.ends_with("Qualifiers"))
    }

    fn descriptions<'a>(element: &'a Element, out: &mut Vec<&'a Element>) {
        for child in &element.children {
            if is_description(child) {
                out.push(child);
            } else {
                descriptions(child, out);
            }
        }
    }

    fn summary(element: &Element) -> String {
        element
            .children
            .iter()
            .map(|child| format!("{}={}", child.name, child.text.trim()))
            .collect::<Vec<_>>()
            .join(",")
    }

    enum Outcome {
        Found,
        Missing(String, String, String, String),
        Failed(String),
    }

    fn check(
        relative: &str,
        kind: &str,
        element: &Element,
        stored: &str,
        context: &DescriptorContext,
    ) -> Outcome {
        match type_pattern(Some(element), context) {
            Err(error) => Outcome::Failed(format!("{error:#}")),
            Ok(pattern) => {
                let text = serialize(&pattern);
                if stored.contains(&text) {
                    Outcome::Found
                } else {
                    Outcome::Missing(
                        kind.to_string(),
                        relative.to_string(),
                        summary(element),
                        text,
                    )
                }
            }
        }
    }

    fn measure_object(
        root: &Path,
        rows: &Path,
        path: &Path,
        context: &DescriptorContext,
    ) -> Result<Vec<Outcome>> {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(bytes) = fs::read(path) else {
            return Ok(Vec::new());
        };
        let Ok(doc) = MetadataXml::parse(&bytes) else {
            return Ok(Vec::new());
        };
        let Ok(object) = doc.object() else {
            return Ok(Vec::new());
        };
        let Some(uuid) = object.attr("uuid").map(str::to_ascii_lowercase) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let mut found = Vec::new();
        descriptions(object, &mut found);
        if !found.is_empty()
            && let Some(stored) = read_stored_row(rows, &uuid)?
            && let Ok(tree) = parse_row(&stored)
        {
            let stored = serialize(&tree);
            for element in found {
                out.push(check(&relative, &object.name, element, &stored, context));
            }
        }
        // An owned form's body: `<...>/Forms/F.xml` + `<...>/Forms/F/Ext/Form.xml`.
        if object.name == "Form" || object.name == "CommonForm" {
            let form = path.with_extension("").join("Ext").join("Form.xml");
            if let Ok(bytes) = fs::read(&form)
                && let Ok(body) = parse_element_tree(&bytes)
            {
                let mut found = Vec::new();
                descriptions(&body, &mut found);
                if !found.is_empty()
                    && let Some(stored) = read_stored_row(rows, &format!("{uuid}.0"))?
                    && let Ok(tree) = parse_row(&stored)
                {
                    let stored = serialize(&tree);
                    for element in found {
                        out.push(check(&relative, "Form.xml", element, &stored, context));
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn audit(
        root: &Path,
        rows: &Path,
        version: &str,
        max_samples: usize,
    ) -> Result<PatternAuditReport> {
        let context = DescriptorContext::new(root, version)?;
        // Owned forms' descriptors sit next to their bodies, so
        // `descriptor_xmls` already yields everything measured here.
        let paths = descriptor_xmls(root);
        let outcomes = parallel::install(|| {
            paths
                .par_iter()
                .map(|path| measure_object(root, rows, path, &context))
                .collect::<Result<Vec<_>>>()
        })??;
        let mut report = PatternAuditReport::default();
        for outcome in outcomes.into_iter().flatten() {
            report.total += 1;
            match outcome {
                Outcome::Found => report.found += 1,
                Outcome::Failed(message) => {
                    report.failed += 1;
                    let key: String = message.chars().take(160).collect();
                    *report.failures.entry(key).or_default() += 1;
                }
                Outcome::Missing(kind, file, types, compiled) => {
                    report.missing += 1;
                    *report.missing_by.entry(kind).or_default() += 1;
                    if report.samples.len() < max_samples {
                        report.samples.push(PatternSample {
                            file,
                            types,
                            compiled,
                        });
                    }
                }
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::brace::serialize;

    use super::super::index::{ConfigIndex, GeneratedType};
    use super::super::xml::parse_element_tree;
    use super::*;
    use ibcmd_metadata_blob::MetadataSourceContext;
    use std::{fs, path::PathBuf, sync::Arc};

    #[test]
    fn predefined_references_resolve_only_the_operation_source() {
        struct TestTree(PathBuf);
        impl Drop for TestTree {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let tree = TestTree(
            std::env::temp_dir().join(format!("ibcmd-predefined-source-{}", uuid::Uuid::new_v4())),
        );
        let owner = tree.0.join("Catalogs/Fixture.xml");
        let sidecar = owner.with_extension("").join("Ext/Predefined.xml");
        let descriptor = Arc::new(br#"<MetaDataObject><Catalog uuid="b21704f3-6453-4e2f-a5ce-961efab26764"><Properties><Name>Fixture</Name></Properties></Catalog></MetaDataObject>"#.to_vec());
        let first = "7702bc18-0fab-4bc6-a0ea-a88854186f39";
        let second = "f948e148-e6e9-4f55-a83b-f3972f548925";
        let predefined = |id: &str| {
            format!(r#"<PredefinedData><Item id="4cbbf4a1-0c60-4f61-9029-75fb3b0fadf6"><Name>Folder</Name><ChildItems><Item id="{id}"><Name>Nested</Name></Item></ChildItems></Item></PredefinedData>"#)
                .into_bytes()
        };
        fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        fs::write(&sidecar, predefined(first)).unwrap();
        let make_context = |id: &str| {
            let files = [
                (owner.clone(), descriptor.clone()),
                (sidecar.clone(), Arc::new(predefined(id))),
            ];
            DescriptorContext::with_files(&tree.0, "2.20", &files).unwrap()
        };
        // Both captures use the same path. The live file happens to match the
        // first, but a new operation is bound to its own bytes instead.
        let first_context = make_context(first);
        let second_context = make_context(second);
        let item = |context: &DescriptorContext| {
            predefined_item_id("Catalog", "Fixture", "Nested", context)
        };
        assert_eq!(item(&first_context).unwrap(), first);
        assert_eq!(item(&second_context).unwrap(), second);
        let names = super::super::export::NameIndex::from_descriptor_context(&second_context);
        assert_eq!(
            names.predefined_in("Catalog.Fixture", second),
            Some("Nested")
        );
        assert_eq!(names.predefined_in("Catalog.Fixture", first), None);
        fs::write(&sidecar, predefined(second)).unwrap();
        assert_eq!(item(&first_context).unwrap(), first);
        let closed = DescriptorContext::with_closed_files(
            &tree.0,
            "2.20",
            &[(owner, descriptor)],
            super::super::root::ConfigurationShape::V68,
        )
        .unwrap();
        assert!(item(&closed).is_err(), "uncaptured sidecar was resolved");
        let closed_names = super::super::export::NameIndex::from_descriptor_context(&closed);
        assert_eq!(closed_names.predefined_in("Catalog.Fixture", second), None);
    }

    #[test]
    fn journal_column_pattern_union_preserves_distinct_types_and_refuses_unmeasured_qualifiers() {
        let pattern = |item: Brace| Brace::List(vec![Brace::str("Pattern"), item]);
        let boolean = pattern(Brace::List(vec![Brace::str("B")]));
        let string = |length| {
            pattern(Brace::List(vec![
                Brace::str("S"),
                Brace::num(length),
                Brace::num(1),
            ]))
        };
        let result = union_exact_patterns(&[string(12), boolean.clone(), string(12)]).unwrap();
        assert_eq!(
            result,
            super::super::brace::parse_row(br#"{"Pattern",{"B"},{"S",12,1}}"#).unwrap()
        );
        assert_eq!(
            union_exact_patterns(&[string(12), string(20)]).unwrap(),
            string(20)
        );
        let equal_sort_key = pattern(Brace::List(vec![Brace::str("#"), Brace::atom(BOOLEAN_KEY)]));
        assert_eq!(
            union_exact_patterns(&[boolean, equal_sort_key])
                .unwrap()
                .as_list()
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn journal_column_pattern_union_merges_measured_qualifiers() {
        let parse = |value: &[u8]| super::super::brace::parse_row(value).unwrap();
        for (left, right, expected) in [
            (
                br#"{"Pattern",{"S",12,1}}"#.as_slice(),
                br#"{"Pattern",{"S",20,0}}"#.as_slice(),
                br#"{"Pattern",{"S",20,1}}"#.as_slice(),
            ),
            (
                br#"{"Pattern",{"S",12,0}}"#.as_slice(),
                br#"{"Pattern",{"S",20,0}}"#.as_slice(),
                br#"{"Pattern",{"S",20,0}}"#.as_slice(),
            ),
            (
                br#"{"Pattern",{"N",8,2,0}}"#.as_slice(),
                br#"{"Pattern",{"N",10,0,1}}"#.as_slice(),
                br#"{"Pattern",{"N",12,2,0}}"#.as_slice(),
            ),
            (
                br#"{"Pattern",{"D","D"}}"#.as_slice(),
                br#"{"Pattern",{"D","T"}}"#.as_slice(),
                br#"{"Pattern",{"D"}}"#.as_slice(),
            ),
        ] {
            let expected = parse(expected);
            assert_eq!(
                union_exact_patterns(&[parse(left), parse(right)]).unwrap(),
                expected
            );
            assert_eq!(
                union_exact_patterns(&[parse(right), parse(left)]).unwrap(),
                expected
            );
        }
        // Native rejects a finite/unlimited pair at XML import on both profiles.
        assert!(
            union_exact_patterns(&[
                parse(br#"{"Pattern",{"S"}}"#),
                parse(br#"{"Pattern",{"S",20,0}}"#),
            ])
            .is_err()
        );
        // Binary qualifier composition is not inferred from the string rule.
        assert!(
            union_exact_patterns(&[
                parse(br#"{"Pattern",{"R",10,1}}"#),
                parse(br#"{"Pattern",{"R",20,1}}"#),
            ])
            .unwrap_err()
            .to_string()
            .contains("competing primitive qualifiers")
        );
    }

    pub(crate) const VALUTA_TYPE: &str = "41dbb66b-ff77-4b8f-aaf8-0ca2012d3a6f";
    pub(crate) const ENUM_TYPE: &str = "31af3c5b-3472-4ad9-86b2-453cc31d397e";
    pub(crate) const ENUM_VALUE: &str = "b8b7b82f-9a9b-4688-8045-dcfa3d202fa6";
    pub(crate) const ATTRIBUTE: &str = "9e7b0920-3d4f-481a-9dce-a789a4e9ef73";
    pub(crate) const SECTION: &str = "34c16381-7743-4b26-a54e-6b35290ab531";
    pub(crate) const SECTION_ATTRIBUTE: &str = "d1280594-c1ac-4b9a-b5ff-9a768102422a";

    /// A context whose index knows a handful of names.
    pub(crate) fn context() -> DescriptorContext {
        let mut index = ConfigIndex::default();
        for (name, type_id) in [
            ("CatalogRef.Валюты", VALUTA_TYPE),
            ("EnumRef.Виды", ENUM_TYPE),
            ("DefinedType.Сумма", "5ddef559-eb73-4233-842e-6548a5404b56"),
        ] {
            index.generated_types.insert(
                name.to_string(),
                GeneratedType {
                    name: name.to_string(),
                    category: String::new(),
                    type_id: type_id.to_string(),
                    value_id: NIL_UUID.to_string(),
                },
            );
        }
        for (name, uuid) in [
            ("Enum.Виды.EnumValue.Первый", ENUM_VALUE),
            ("Catalog.Счета.Attribute.Банк", ATTRIBUTE),
            ("Catalog.Счета.TabularSection.Строки", SECTION),
            (
                "Catalog.Счета.TabularSection.Строки.Attribute.Свойство",
                SECTION_ATTRIBUTE,
            ),
        ] {
            index.children.insert(name.to_string(), uuid.to_string());
        }
        DescriptorContext {
            root: PathBuf::from("."),
            index,
            source: MetadataSourceContext::new(PathBuf::from(".")),
            version: "2.20".to_string(),
        }
    }

    pub(crate) fn element(xml: &str) -> Element {
        parse_element_tree(xml.as_bytes()).unwrap()
    }

    fn text(brace: Result<Brace>) -> String {
        serialize(&brace.unwrap()).replace("\r\n", "")
    }

    #[test]
    fn dates_uuids_and_builtins() {
        assert_eq!(
            date_digits("0001-01-01T00:00:00").unwrap(),
            "00010101000000"
        );
        assert!(is_uuid("5c14e26f-099b-4d37-84a6-b433d87400da"));
        assert!(!is_uuid("Catalog.X"));
        assert_eq!(
            builtin_type_id("d7p1:Chart"),
            Some("3543ef08-3316-4f7e-9447-0cd0a1cbf1d5")
        );
        assert_eq!(
            builtin_type_id("cfg:CatalogRef"),
            Some("e61ef7b8-f3e1-4f4b-8ac7-676e90524997")
        );
        assert_eq!(standard_attribute_code("Catalog", "Owner"), Some(-5));
        assert_eq!(standard_attribute_code("Document", "Date"), Some(-3));
    }

    #[test]
    fn patterns_sort_by_type_id_with_qualified_primitives() {
        let context = context();
        let description = element(
            r##"<Type xmlns:v8="v8"><v8:Type>xs:string</v8:Type><v8:Type>xs:boolean</v8:Type><v8:TypeSet>cfg:CatalogRef</v8:TypeSet><v8:Type>cfg:CatalogRef.Валюты</v8:Type><v8:Type>xs:decimal</v8:Type><v8:Type>xs:dateTime</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers><v8:NumberQualifiers><v8:Digits>15</v8:Digits><v8:FractionDigits>2</v8:FractionDigits><v8:AllowedSign>Nonnegative</v8:AllowedSign></v8:NumberQualifiers><v8:DateQualifiers><v8:DateFractions>Date</v8:DateFractions></v8:DateQualifiers></Type>"##,
        );
        assert_eq!(
            text(type_pattern(Some(&description), &context)),
            format!(
                r##"{{"Pattern",{{"#",{VALUTA_TYPE}}},{{"B"}},{{"S",10,0}},{{"D","D"}},{{"N",15,2,1}},{{"#",e61ef7b8-f3e1-4f4b-8ac7-676e90524997}}}}"##
            )
        );
        let unlimited = element(
            r##"<Type><v8:Type>xs:string</v8:Type><v8:Type>xs:decimal</v8:Type><v8:StringQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers><v8:NumberQualifiers><v8:Digits>0</v8:Digits><v8:FractionDigits>0</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers></Type>"##,
        );
        assert_eq!(
            text(type_pattern(Some(&unlimited), &context)),
            r##"{"Pattern",{"S"},{"N"}}"##
        );
        let defined = element(r##"<Type><v8:TypeSet>cfg:DefinedType.Сумма</v8:TypeSet></Type>"##);
        assert_eq!(
            text(type_pattern(Some(&defined), &context)),
            r##"{"Pattern",{"#",5ddef559-eb73-4233-842e-6548a5404b56}}"##
        );
        assert_eq!(text(type_pattern(None, &context)), r##"{"Pattern"}"##);
    }

    #[test]
    fn typed_values() {
        let context = context();
        let value = |xml: &str| text(typed_value(Some(&element(xml)), &context));
        assert_eq!(value(r##"<FillValue xsi:nil="true"/>"##), r##"{"U"}"##);
        assert_eq!(
            value(r##"<FillValue xsi:type="xs:string"/>"##),
            r##"{"S",""}"##
        );
        assert_eq!(
            serialize(
                &typed_value(
                    Some(&element("<V xsi:type=\"xs:string\">a\nb</V>")),
                    &context
                )
                .unwrap()
            ),
            "{\"S\",\"a\r\nb\"}"
        );
        assert_eq!(
            value(r##"<V xsi:type="xs:decimal">0.5</V>"##),
            r##"{"N",0.5}"##
        );
        assert_eq!(
            value(r##"<V xsi:type="xs:boolean">true</V>"##),
            r##"{"B",1}"##
        );
        assert_eq!(
            value(r##"<V xsi:type="xs:dateTime">0001-01-01T23:59:59</V>"##),
            r##"{"D",00010101235959}"##
        );
        assert_eq!(
            value(r##"<V xsi:type="xr:DesignTimeRef">Catalog.Валюты.EmptyRef</V>"##),
            format!(r##"{{"#",{DESIGN_TIME_REF_TYPE},{{0,{VALUTA_TYPE},{NIL_UUID}}}}}"##)
        );
        assert_eq!(
            value(r##"<V xsi:type="xr:DesignTimeRef"/>"##),
            format!(r##"{{"#",{DESIGN_TIME_REF_TYPE},{{0,{NIL_UUID},{NIL_UUID}}}}}"##)
        );
        assert_eq!(
            value(
                r##"<V xsi:type="v8:FixedArray"><v8:Value xsi:type="xr:DesignTimeRef">Enum.Виды.EnumValue.Первый</v8:Value><v8:Value xsi:type="xs:decimal">30</v8:Value></V>"##
            ),
            format!(
                r##"{{"#",{FIXED_ARRAY_TYPE},{{2,{{"#",{DESIGN_TIME_REF_TYPE},{{0,{ENUM_TYPE},{ENUM_VALUE}}}}},{{"N",30}}}}}}"##
            )
        );
    }

    #[test]
    fn type_qname_resolves_inherited_and_nearest_namespace() {
        let context = context();
        let inherited = element(
            r#"<Root xmlns:alias="http://v8.1c.ru/8.1/data/enterprise/current-config"><Type><v8:Type>alias:CatalogRef.Валюты</v8:Type></Type></Root>"#,
        );
        let local = element(
            r#"<Type><v8:Type xmlns:d5p1="http://v8.1c.ru/8.1/data/enterprise/current-config">d5p1:CatalogRef.Валюты</v8:Type></Type>"#,
        );
        let expected = format!(r##"{{"Pattern",{{"#",{VALUTA_TYPE}}}}}"##);
        assert_eq!(
            text(type_pattern(inherited.child("Type"), &context)),
            expected
        );
        assert_eq!(text(type_pattern(Some(&local), &context)), expected);
        let shadowed = element(
            r#"<Root xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config"><Type><v8:Type xmlns:cfg="urn:not-config">cfg:CatalogRef.Валюты</v8:Type></Type></Root>"#,
        );
        assert!(
            type_pattern(shadowed.child("Type"), &context)
                .unwrap_err()
                .to_string()
                .contains("unknown type namespace urn:not-config")
        );
        for (uri, spelling, canonical) in [
            ("http://v8.1c.ru/8.2/data/chart", "Chart", "d0p1:Chart"),
            (
                "http://v8.1c.ru/8.2/data/formatted-document",
                "FormattedDocument",
                "fd:FormattedDocument",
            ),
            (
                "http://v8.1c.ru/8.1/data-composition-system/settings",
                "SettingsComposer",
                "dcsset:SettingsComposer",
            ),
        ] {
            let description = element(&format!(
                r#"<Type><v8:Type xmlns:alias="{uri}">alias:{spelling}</v8:Type></Type>"#
            ));
            let id = builtin_type_id(canonical).unwrap();
            assert_eq!(
                text(type_pattern(Some(&description), &context)),
                format!(r##"{{"Pattern",{{"#",{id}}}}}"##)
            );
        }
    }

    #[test]
    fn external_reference_lookup_is_separate_and_local_identity_wins() {
        let mut context = context();
        const BASE_TYPE: &str = "47480654-5aab-4b06-b8c5-800c9ca60824";
        assert!(design_time_ref_ids("Catalog.External.EmptyRef", &context).is_err());
        context
            .index
            .external_types
            .insert("CatalogRef.External".into(), BASE_TYPE.into());
        context
            .index
            .external_types
            .insert("CatalogRef.Валюты".into(), BASE_TYPE.into());
        assert_eq!(
            design_time_ref_ids("Catalog.External.EmptyRef", &context).unwrap(),
            (BASE_TYPE.to_owned(), NIL_UUID.to_owned())
        );
        assert_eq!(
            named_type_id("cfg:CatalogRef.Валюты", &context).unwrap(),
            VALUTA_TYPE
        );
        assert!(
            context
                .index
                .generated_type("CatalogRef.External")
                .is_none(),
            "the main configuration's type must not become a CFE object"
        );
    }

    #[test]
    fn data_paths() {
        let context = context();
        let path = |text: &str| {
            data_path(text, &context)
                .unwrap()
                .iter()
                .map(serialize)
                .collect::<Vec<_>>()
                .join("|")
        };
        assert_eq!(
            path("Catalog.Счета.Attribute.Банк"),
            format!("{{0,{ATTRIBUTE}}}")
        );
        assert_eq!(
            path("Catalog.Счета.TabularSection.Строки.Attribute.Свойство"),
            format!("{{0,{SECTION}}}|{{0,{SECTION_ATTRIBUTE}}}")
        );
        assert_eq!(path("Catalog.Счета.StandardAttribute.Owner"), "{-5}");
        assert_eq!(path("Document.Акт.StandardAttribute.Date"), "{-3}");
        assert_eq!(
            path("AccountingRegister.Хозрасчетный.StandardAttribute.ExtDimension2"),
            "{1,91162600-3161-4326-89a0-4a7cecd5092a}"
        );
        assert_eq!(path("-8"), "{-8}");
        assert_eq!(path("0"), "{0}");
        assert_eq!(
            path(&format!("0:{SECTION}/0:{ATTRIBUTE}")),
            format!("{{0,{SECTION}}}|{{0,{ATTRIBUTE}}}")
        );
    }
}
