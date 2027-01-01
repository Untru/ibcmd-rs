//! Reusable codecs for heavy DB metadata value structures:
//! - [`TypedValueIr`] (`MinValue`, `MaxValue`, `FillValue`, `ChoiceParameters`, `TypesFilterValue`)
//! - [`LinkByTypeIr`], [`ChoiceParameterLinkIr`], [`ChoiceParameterIr`]
//! - [`StandardAttributeIr`] (rev 13 & 14 bags + declarative Catalog 8-entry legacy synthesis)
//! - [`CharacteristicIr`] (including empty `from`, orphan markers, and detached `0:<uuid>`)
//! - `FieldRefList` (`InputByString`, `DataLockFields`) and `DataPath`
//!
//! Shared across `Catalog`, `Document`, and all Wave 2 DB metadata objects.

use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::basic_db_object::{
    CHARACTERISTIC_CLASS_ID, CHOICE_HISTORY_ON_INPUT_VALUES, CREATE_ON_INPUT_VALUES,
    FIELD_REF_CLASS_ID, LOCALIZED_STRING_CLASS_ID, STANDARD_ATTRIBUTE_CLASS_ID,
    USE_DONT_USE_VALUES,
};
use ibcmd_format_schema::basic_feature::{
    FILL_CHECKING_VALUES, QUICK_CHOICE_VALUES, TYPE_REDUCTION_MODE_VALUES,
};
use ibcmd_format_schema::standard_attribute_bag as bag;
use ibcmd_format_schema::{DESIGN_TIME_REFERENCE_CLASS_ID, ValueMap};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use ibcmd_restructure::brace_list;

use crate::brace_codec::InlineBrace;
use crate::ir::{
    CharacteristicIr, ChoiceParameterIr, ChoiceParameterLinkIr, CommonAttributeContentItemIr,
    DbWriteCompat, InvalidWireValue, LinkByTypeIr, LocalizedText, RefResolver, StandardAttributeIr,
    TypedValueIr,
};
pub use crate::wire::is_uuid;
use crate::wire::{
    as_atom, as_i64, as_list, as_str, decode_localized_pairs, encode_localized, item,
    localized_list,
};
use crate::xml_codec::{XmlNode, escape_xml};

/// `{"#",<this>,{0,<type>,<value>}}`: a design-time reference value.
pub const DESIGN_TIME_REF_TYPE: &str = "5c14e26f-099b-4d37-84a6-b433d87400da";
/// `{"#",<this>,<pattern>}`: a `v8:TypeDescription` value.
pub const TYPE_DESCRIPTION_TYPE: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
/// `{"#",<this>,<0 active | 1 passive | 2 active-passive>}`: `ent:AccountType`.
pub const ACCOUNT_TYPE_TYPE: &str = "872f7198-7083-4e3e-b57e-a2a9802c769e";
/// `{"#",<this>,{<count>,<items>...}}`: `v8:FixedArray`.
pub use ibcmd_format_schema::builtin_types::FIXED_ARRAY_TYPE;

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

pub fn ref_type_prefix(kind: &str) -> Option<&'static str> {
    REF_FAMILIES
        .iter()
        .find_map(|(family, prefix)| (*family == kind).then_some(*prefix))
}

pub fn ref_family(prefix: &str) -> Option<&'static str> {
    REF_FAMILIES
        .iter()
        .find_map(|(family, candidate)| (*candidate == prefix).then_some(*family))
}

/// Owner context (`Catalog`, `Catalog.Products`) for data paths and standard attributes.
#[derive(Clone, Copy, Debug)]
pub struct OwnerContext<'a> {
    pub kind: &'a str,
    pub full_name: &'a str,
}

// ---------------------------------------------------------------------------
// Standard-attribute marker tables (all DB metadata families)
// ---------------------------------------------------------------------------

pub fn standard_attribute_codes(kind: &str) -> Option<&'static [(&'static str, i64)]> {
    Some(match kind {
        "Catalog" => ibcmd_format_schema::catalog::STANDARD_ATTRIBUTES,
        "Document" => ibcmd_format_schema::document::STANDARD_ATTRIBUTES,
        "ExchangePlan" => ibcmd_format_schema::exchange_plan::STANDARD_ATTRIBUTES,
        "ChartOfCharacteristicTypes" => {
            ibcmd_format_schema::chart_of_characteristic_types::STANDARD_ATTRIBUTES
        }
        "ChartOfAccounts" => ibcmd_format_schema::chart_of_accounts::STANDARD_ATTRIBUTES,
        "ChartOfCalculationTypes" => {
            ibcmd_format_schema::chart_of_calculation_types::STANDARD_ATTRIBUTES
        }
        "BusinessProcess" => ibcmd_format_schema::business_process::STANDARD_ATTRIBUTES,
        "Task" => ibcmd_format_schema::task::STANDARD_ATTRIBUTES,
        "Enum" => ibcmd_format_schema::enum_object::STANDARD_ATTRIBUTES,
        "InformationRegister" => ibcmd_format_schema::information_register::STANDARD_ATTRIBUTES,
        "AccumulationRegister" => ibcmd_format_schema::accumulation_register::STANDARD_ATTRIBUTES,
        "AccountingRegister" => ibcmd_format_schema::accounting_register::STANDARD_ATTRIBUTES,
        "CalculationRegister" => ibcmd_format_schema::calculation_register::STANDARD_ATTRIBUTES,
        "DocumentJournal" => ibcmd_format_schema::document_journal::STANDARD_ATTRIBUTES,
        _ => return None,
    })
}

pub fn line_number_marker(kind: &str) -> i64 {
    ibcmd_restructure::descriptor::line_number_marker(kind)
}

/// The negative code a data path names a standard attribute by, per owner
/// kind. Tabular section line markers are handled separately.
pub fn standard_attribute_code(owner_kind: &str, name: &str) -> Option<i64> {
    standard_attribute_codes(owner_kind)?
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, code)| *code)
}

pub fn standard_attribute_name(base: &str, code: i64) -> Result<String> {
    let kind = base.split('.').next().unwrap_or_default();
    if base.contains(".TabularSection.") && code == line_number_marker(kind) {
        return Ok("LineNumber".to_owned());
    }
    standard_attribute_codes(kind)
        .and_then(|table| {
            table
                .iter()
                .find_map(|(name, value)| (*value == code).then_some(*name))
        })
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("no standard attribute {code} of {base}"))
}

// ---------------------------------------------------------------------------
// Primitive helpers with typed InvalidWireValue errors
// ---------------------------------------------------------------------------

pub(crate) fn decode_bool_wire(node: &Brace) -> Result<bool> {
    let raw = match node {
        Brace::Atom(s) => s.as_str(),
        _ => return Err(InvalidWireValue::Boolean(node.format_inline()).into()),
    };
    match raw {
        "0" => Ok(false),
        "1" => Ok(true),
        other => Err(InvalidWireValue::Boolean(other.to_owned()).into()),
    }
}

pub(crate) fn decode_enum_wire(node: &Brace, map: &ValueMap) -> Result<Option<String>> {
    let raw = match node {
        Brace::Atom(s) => s.as_str(),
        _ => return Err(InvalidWireValue::NonNumericEnumeration(node.format_inline()).into()),
    };
    let code = raw
        .parse::<i64>()
        .map_err(|_| InvalidWireValue::NonNumericEnumeration(raw.to_owned()))?;
    let entry = map
        .from_brace(raw)
        .ok_or(InvalidWireValue::Enumeration(code))?;
    Ok(entry.xml.map(str::to_owned))
}

pub(crate) fn decode_enum_xml_str(node: &Brace, map: &ValueMap) -> Result<String> {
    decode_enum_wire(node, map)?.ok_or_else(|| anyhow!("enum wire code has no XML spelling"))
}

pub(crate) fn encode_enum_wire(value: &str, map: &ValueMap, label: &str) -> Result<Brace> {
    let entry = map
        .from_xml(Some(value))
        .ok_or_else(|| anyhow!("{label}: unsupported enum value {value:?}"))?;
    Ok(Brace::atom(entry.brace))
}

pub(crate) fn decode_localized_brace(node: &Brace, label: &str) -> Result<LocalizedText> {
    let (items, count) = localized_list(node, label)?;
    if count.checked_mul(2).and_then(|n| n.checked_add(1)) != Some(items.len()) {
        bail!(
            "{label}: localized count {count} disagrees with {}",
            items.len()
        );
    }
    decode_localized_pairs(&items[1..], |v| as_str(v, label))
}

/// A bare UUID in Designer input cannot bypass a known target's kind check.
/// Export decisions always use the resolver's inventory policy.
pub fn explicit_unbound_uuid(text: &str, resolver: &dyn RefResolver) -> bool {
    if !is_uuid(text) || text == NIL_UUID {
        return false;
    }
    let id = text.to_ascii_lowercase();
    !resolver
        .configuration_contains_uuid(&id)
        .unwrap_or_else(|| resolver.name_of(&id).is_some())
}

pub(crate) fn resolve_uuid_or_explicit(
    reference: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let trimmed = reference.trim();
    let explicit = trimmed.strip_prefix("0:").unwrap_or(trimmed);
    if is_uuid(explicit) {
        return Ok(explicit.to_ascii_lowercase());
    }
    resolver
        .uuid_of(trimmed)
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| anyhow!("unresolved reference {trimmed}"))
}

/// Resolve a stored metadata identity under the active database reference policy.
pub fn resolve_name_or_raw(uuid: &str, resolver: &dyn RefResolver) -> Result<String> {
    let uuid = uuid.trim().to_ascii_lowercase();
    if uuid == NIL_UUID {
        return Ok(String::new());
    }
    if let Some(name) = resolver.name_of(&uuid) {
        return Ok(name.to_owned());
    }
    if resolver.allow_raw_unresolved_db_refs() || resolver.absent_object(&uuid) == Some(true) {
        return Ok(uuid);
    }
    Err(anyhow!("no name for uuid {uuid}"))
}

// ---------------------------------------------------------------------------
// Field references & Data paths
// ---------------------------------------------------------------------------

/// One stored identity, relative to the enclosing object's UUID or the preceding
/// section. A zero tag can also be the first indexed accounting dimension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FieldSegment {
    Marker(i64),
    Reference { tag: String, uuid: String },
}

impl FieldSegment {
    fn read(node: &Brace) -> Result<Self> {
        match as_list(node, "field segment")? {
            [code] => Ok(Self::Marker(as_i64(code, "field marker")?)),
            [tag, uuid] => Ok(Self::Reference {
                tag: as_atom(tag, "field tag")?.to_owned(),
                uuid: as_atom(uuid, "field uuid")?.to_owned(),
            }),
            _ => bail!("unsupported field segment {}", node.format_inline()),
        }
    }

    pub(crate) fn write(&self) -> Brace {
        match self {
            Self::Marker(code) => brace_list![Brace::num(*code)],
            Self::Reference { tag, uuid } => brace_list![Brace::atom(tag), Brace::uuid(uuid)],
        }
    }

    fn field_name(&self, base: &str, resolver: &dyn RefResolver) -> Result<String> {
        match self {
            Self::Marker(code @ (0 | -1)) => Ok(code.to_string()),
            Self::Marker(code) => Ok(format!(
                "{base}.StandardAttribute.{}",
                standard_attribute_name(base, *code)?
            )),
            Self::Reference { tag, uuid } if tag == "0" => {
                let Some(name) = field_target(base, uuid, resolver)? else {
                    return Ok(format!("0:{}", uuid.to_ascii_lowercase()));
                };
                require_field_owner(base, name)?;
                Ok(name.to_owned())
            }
            _ => bail!(
                "unsupported field reference {}",
                self.write().format_inline()
            ),
        }
    }
}

pub fn encode_field_ref(path: &str, resolver: &dyn RefResolver) -> Result<Brace> {
    let path = path.trim();
    if let Some((owner, name)) = path.rsplit_once(".StandardAttribute.") {
        let kind = owner.split('.').next().unwrap_or_default();
        let marker = if owner.contains(".TabularSection.") && name == "LineNumber" {
            line_number_marker(kind)
        } else {
            standard_attribute_code(kind, name)
                .ok_or_else(|| anyhow!("no standard attribute marker for {path}"))?
        };
        return Ok(brace_list![Brace::num(marker)]);
    }
    let uuid = resolve_uuid_or_explicit(path, resolver)?;
    Ok(brace_list![Brace::num(0), Brace::uuid(&uuid)])
}

/// A missing field on a live owner keeps its tag. A known identity still
/// goes through the caller's owner and path checks.
fn field_target<'a>(
    base: &str,
    uuid: &str,
    resolver: &'a dyn RefResolver,
) -> Result<Option<&'a str>> {
    match resolver.name_of(uuid) {
        Some(name) => Ok(Some(name)),
        None if resolver.absent_object(uuid) == Some(true) => Ok(None),
        None => Err(invalid_field(base, uuid).into()),
    }
}

fn invalid_field(owner: &str, target: &str) -> InvalidWireValue {
    InvalidWireValue::FieldReference {
        owner: owner.to_owned(),
        target: target.to_owned(),
    }
}

fn require_field_owner(owner: &str, target: &str) -> Result<()> {
    let suffix = target
        .strip_prefix(owner)
        .and_then(|suffix| suffix.strip_prefix('.'))
        .ok_or_else(|| invalid_field(owner, target))?;
    // A form, command or template can also resolve under the same owner.
    // Only the field members of a declaration or its section are valid.
    let field = match suffix.strip_prefix("TabularSection.") {
        Some(section) => section.split_once('.').map(|(_, field)| field),
        None => Some(suffix),
    };
    let Some((kind, name)) = field.and_then(|field| field.split_once('.')) else {
        return Err(invalid_field(owner, target).into());
    };
    if name.is_empty()
        || name.contains('.')
        || !matches!(
            kind,
            "Attribute"
                | "StandardAttribute"
                | "Dimension"
                | "Resource"
                | "Field"
                | "AccountingFlag"
                | "ExtDimensionAccountingFlag"
                | "AddressingAttribute"
                | "Column"
        )
    {
        return Err(invalid_field(owner, target).into());
    }
    Ok(())
}

pub(crate) fn validate_field_input(
    owner: &str,
    field: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    let field = field.trim();
    // A field reference has a single marker, with no preceding section UUID.
    if let Some((base, _)) = field.rsplit_once(".StandardAttribute.")
        && base != owner
    {
        return Err(invalid_field(owner, field).into());
    }
    if let Some(uuid) = field.strip_prefix("0:")
        && explicit_unbound_uuid(uuid, resolver)
    {
        return Ok(());
    }
    let id = field.strip_prefix("0:").unwrap_or(field);
    let name = if is_uuid(id) {
        resolver
            .name_of(id)
            .ok_or_else(|| invalid_field(owner, id))?
    } else {
        field
    };
    require_field_owner(owner, name)
}

pub fn decode_field_ref(segment: &Brace, base: &str, resolver: &dyn RefResolver) -> Result<String> {
    FieldSegment::read(segment)?.field_name(base, resolver)
}

pub fn decode_field_ref_list_brace(
    node: &Brace,
    base: &str,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Vec<String>> {
    project_fields(&read_fields(node, label)?, base, resolver)
}

pub(crate) fn project_fields(
    fields: &[FieldSegment],
    base: &str,
    resolver: &dyn RefResolver,
) -> Result<Vec<String>> {
    fields
        .iter()
        .map(|field| field.field_name(base, resolver))
        .collect()
}

pub(crate) fn read_fields(node: &Brace, label: &str) -> Result<Vec<FieldSegment>> {
    let outer = as_list(node, label)?;
    let body = as_list(item(outer, 1, label)?, label)?;
    let count = usize::try_from(as_i64(item(body, 1, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative field count"))?;
    if count != body.len() - 2 {
        bail!("{label}: field count mismatch");
    }
    let mut out = Vec::with_capacity(count);
    for entry in &body[2..] {
        let segment = item(as_list(entry, label)?, 2, label)?;
        out.push(FieldSegment::read(segment)?);
    }
    Ok(out)
}

pub fn encode_field_ref_list_brace(fields: &[String], resolver: &dyn RefResolver) -> Result<Brace> {
    write_fields(fields.iter().map(|field| encode_field_ref(field, resolver)))
}

pub(crate) fn write_fields(fields: impl ExactSizeIterator<Item = Result<Brace>>) -> Result<Brace> {
    let mut items = Vec::with_capacity(2 + fields.len());
    items.push(Brace::num(0));
    items.push(Brace::num(fields.len() as i64));
    for field in fields {
        items.push(brace_list![
            Brace::str("#"),
            Brace::uuid(FIELD_REF_CLASS_ID),
            field?,
        ]);
    }
    Ok(brace_list![Brace::num(1), Brace::List(items)])
}

const EXT_DIMENSION_COUNT: i64 = 3;

fn ext_dimension_segment(owner_kind: &str, name: &str) -> Option<Brace> {
    use ibcmd_format_schema::accounting_register::{
        EXT_DIMENSION_STANDARD_CLASS as EXT_DIMENSION,
        EXT_DIMENSION_TYPE_STANDARD_CLASS as EXT_DIMENSION_TYPE,
    };
    if owner_kind != "AccountingRegister" {
        return None;
    }
    let (class, number) = match name.strip_prefix("ExtDimensionType") {
        Some(number) => (EXT_DIMENSION_TYPE, number),
        None => (EXT_DIMENSION, name.strip_prefix("ExtDimension")?),
    };
    let number: i64 = number.parse().ok()?;
    if !(1..=EXT_DIMENSION_COUNT).contains(&number) {
        return None;
    }
    Some(brace_list![Brace::num(number - 1), Brace::uuid(class)])
}

/// A link's relative marker will be read against the root descriptor even
/// when the link itself sits inside a section or a standard attribute bag.
pub(crate) fn validate_link_owners(object: &crate::ir::IrObject, owner: &str) -> Result<()> {
    use crate::ir::IrValue;

    let check = |path: &str| -> Result<()> {
        for part in path.split('/').map(str::trim) {
            let Some((base, name)) = part.rsplit_once(".StandardAttribute.") else {
                continue;
            };
            // Unlike a lone field marker, a line number can follow the
            // encoded UUID of a tabular section on this same descriptor.
            let section_line = name == "LineNumber"
                && base
                    .rsplit_once(".TabularSection.")
                    .is_some_and(|(root, section)| {
                        root == owner && !section.is_empty() && !section.contains('.')
                    });
            if base != owner && !section_line {
                return Err(invalid_field(owner, part).into());
            }
        }
        Ok(())
    };
    let links = |link: Option<&LinkByTypeIr>, choices: &[ChoiceParameterLinkIr]| -> Result<()> {
        if let Some(link) = link {
            check(&link.data_path)?;
        }
        choices
            .iter()
            .try_for_each(|choice| check(&choice.data_path))
    };
    let attributes = |attrs: &[StandardAttributeIr]| {
        attrs
            .iter()
            .try_for_each(|attr| links(attr.link_by_type.as_ref(), &attr.choice_parameter_links))
    };
    for value in object.fields.values() {
        match value {
            IrValue::LinkByType(Some(link)) => check(&link.data_path)?,
            IrValue::ChoiceParameterLinks(choices) => links(None, choices)?,
            IrValue::StandardAttributes(attrs) => attributes(attrs)?,
            IrValue::StandardTabularSections(sections) => {
                for section in sections {
                    attributes(&section.attributes)?;
                }
            }
            _ => {}
        }
    }
    object
        .children
        .iter()
        .try_for_each(|child| validate_link_owners(child, owner))
}

pub fn encode_data_path(text: &str, resolver: &dyn RefResolver) -> Result<Vec<Brace>> {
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
            segments.extend(encode_data_path(segment, resolver)?);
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
            Brace::uuid(&resolve_uuid_or_explicit(&owner, resolver)?),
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
                (member == "LineNumber").then(|| line_number_marker(owner_kind))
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
                Brace::uuid(&resolve_uuid_or_explicit(&prefix, resolver)?),
            ]);
            if member_kind == "TabularSection" {
                in_section = true;
            }
        }
    }
    Ok(segments)
}

pub fn decode_data_path(
    segments: &[Brace],
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<String> {
    project_data_path(&read_data_path(segments)?, owner, resolver)
}

fn read_data_path(nodes: &[Brace]) -> Result<Vec<FieldSegment>> {
    nodes.iter().map(FieldSegment::read).collect()
}

fn project_data_path(
    segments: &[FieldSegment],
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<String> {
    use ibcmd_format_schema::accounting_register::{
        EXT_DIMENSION_STANDARD_CLASS, EXT_DIMENSION_TYPE_STANDARD_CLASS,
    };

    let raw = || {
        segments
            .iter()
            .map(|segment| match segment {
                FieldSegment::Marker(code) => code.to_string(),
                FieldSegment::Reference { tag, uuid } => format!("{tag}:{uuid}"),
            })
            .collect::<Vec<_>>()
            .join("/")
    };
    let inside = format!("{}.", owner.full_name);
    let mut current: Option<String> = None;
    for segment in segments {
        let base = current.as_deref().unwrap_or(owner.full_name);
        current = Some(match segment {
            FieldSegment::Marker(code) => {
                let Ok(name) = standard_attribute_name(base, *code) else {
                    return Ok(raw());
                };
                format!("{base}.StandardAttribute.{name}")
            }
            FieldSegment::Reference { tag, uuid } => {
                // Accounting dimensions are indexed class IDs, including index zero.
                if tag != "0"
                    || uuid.eq_ignore_ascii_case(EXT_DIMENSION_STANDARD_CLASS)
                    || uuid.eq_ignore_ascii_case(EXT_DIMENSION_TYPE_STANDARD_CLASS)
                {
                    return Ok(raw());
                }
                let name = match field_target(base, uuid, resolver) {
                    Ok(Some(name)) => name,
                    // Only a single missing segment has a measured raw spelling.
                    Ok(None) if segments.len() == 1 => return Ok(raw()),
                    Ok(None) => return Err(invalid_field(base, uuid).into()),
                    Err(_) if resolver.allow_raw_unresolved_db_refs() => return Ok(raw()),
                    Err(error) => return Err(error),
                };
                // A foreign field stays raw, while a whole foreign object is named.
                if !name.starts_with(&inside) && name.matches('.').count() != 1 {
                    return Ok(raw());
                }
                if base.contains(".TabularSection.") {
                    require_field_owner(base, name)?;
                }
                name.to_owned()
            }
        });
    }
    Ok(current.unwrap_or_default())
}

// ---------------------------------------------------------------------------
// TypedValueIr <-> Brace & Designer XML
// ---------------------------------------------------------------------------

fn format_date_text(digits: &str) -> Result<String> {
    if digits.len() != 14 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        bail!("bad stored date {digits}");
    }
    Ok(format!(
        "{}-{}-{}T{}:{}:{}",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    ))
}

/// `0001-01-01T00:00:00` -> `00010101000000`.
pub fn parse_date_digits(text: &str) -> Result<String> {
    let digits: String = text.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() != 14 {
        bail!("bad dateTime value {text:?}");
    }
    Ok(digits)
}

fn design_time_owner(type_name: &str) -> Option<String> {
    let (prefix, object) = type_name.split_once('.')?;
    let family = ref_family(prefix)?;
    Some(format!("{family}.{object}"))
}

fn explicit_design_time_pair(text: &str) -> Option<(&str, &str)> {
    text.split_once('.')
        .filter(|(ty, value)| is_uuid(ty) && is_uuid(value))
}

/// A stored pair that could not be projected into a Designer name.
#[derive(Debug, Clone)]
pub struct UnresolvedDesignTimeRef {
    pub diagnostic: String,
    pub type_id: String,
    pub value_id: String,
    pub owner: Option<String>,
    pub path: Option<String>,
}

impl UnresolvedDesignTimeRef {
    pub(crate) fn at(mut error: anyhow::Error, prefix: impl FnOnce() -> String) -> anyhow::Error {
        if let Some(pair) = error.downcast_mut::<Self>() {
            let mut path = prefix();
            if let Some(child) = &pair.path {
                path.push('.');
                path.push_str(child);
            }
            pair.path = Some(path);
        }
        error
    }
}

impl std::fmt::Display for UnresolvedDesignTimeRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            type_id,
            value_id,
            owner,
            ..
        } = self;
        match owner {
            Some(owner) => write!(
                f,
                "design-time value {value_id} does not belong to {owner} (type {type_id})"
            ),
            None => write!(f, "unknown design-time type {type_id} for value {value_id}"),
        }?;
        f.write_str(&self.diagnostic)
    }
}

impl std::error::Error for UnresolvedDesignTimeRef {}

pub fn decode_design_time_ref(
    type_id: &str,
    value: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let type_id = type_id.to_ascii_lowercase();
    let value = value.to_ascii_lowercase();
    if type_id == NIL_UUID && value == NIL_UUID {
        return Ok(String::new());
    }
    let owner = resolver
        .type_name_of(&type_id)
        .and_then(design_time_owner)
        .or_else(|| resolver.base_design_time_owner(&type_id).map(str::to_owned));
    if let Some(owner) = owner {
        if value == NIL_UUID {
            return Ok(format!("{owner}.EmptyRef"));
        }
        let local = resolver.design_time_value_name(&owner, &value);
        if let Some(full) = local
            && full.starts_with(&format!("{owner}.EnumValue."))
        {
            return Ok(full.to_owned());
        }
        if let Some(item) = resolver.predefined_item_in(&owner, &value) {
            return Ok(format!("{owner}.{item}"));
        }
        if let Some(base_enum) = resolver.resolve_base_enum_value(&type_id, &owner, &value)? {
            return Ok(base_enum);
        }
        // A complete owner list proves the miss even if another owner uses this ID.
        let absent = type_id != NIL_UUID
            && is_uuid(&type_id)
            && is_uuid(&value)
            && resolver.absent_value(&owner, &value);
        if !absent && (local.is_some() || !resolver.allow_raw_unresolved_db_refs()) {
            bail!(UnresolvedDesignTimeRef {
                diagnostic: resolver.value_diagnostic(&owner),
                type_id,
                value_id: value,
                owner: Some(owner),
                path: None
            });
        }
    } else if !resolver.allow_raw_unresolved_db_refs()
        && (type_id == NIL_UUID
            || !is_uuid(&type_id)
            || !is_uuid(&value)
            || !resolver.absent_type(&type_id))
    {
        bail!(UnresolvedDesignTimeRef {
            diagnostic: resolver.name_pass_diagnostic(),
            type_id,
            value_id: value,
            owner: None,
            path: None
        });
    }
    Ok(format!("{type_id}.{value}"))
}

pub fn encode_design_time_ref(text: &str, resolver: &dyn RefResolver) -> Result<(String, String)> {
    resolve_design_time_ref(text, resolver, str::to_ascii_lowercase)
}

/// Preserve the spelling of UUIDs resolved through the metadata index.
/// Explicit UUID pairs are already wire values and use canonical case.
pub fn design_time_ref_ids(text: &str, resolver: &dyn RefResolver) -> Result<(String, String)> {
    resolve_design_time_ref(text, resolver, str::to_owned)
}

fn resolve_design_time_ref(
    text: &str,
    resolver: &dyn RefResolver,
    indexed_id: fn(&str) -> String,
) -> Result<(String, String)> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((NIL_UUID.to_owned(), NIL_UUID.to_owned()));
    }
    if let Some((left, right)) = explicit_design_time_pair(text) {
        return Ok((left.to_ascii_lowercase(), right.to_ascii_lowercase()));
    }
    let parts = text.split('.').collect::<Vec<_>>();
    if parts.len() < 3 {
        bail!("unsupported design-time reference {text}");
    }
    let (kind, name) = (parts[0], parts[1]);
    let prefix = ref_type_prefix(kind).ok_or_else(|| anyhow!("{kind} has no reference type"))?;
    let type_id = resolver
        .type_id_of(&format!("{prefix}.{name}"))
        .map(indexed_id)
        .ok_or_else(|| anyhow!("no generated type {prefix}.{name}"))?;
    let value_id = match &parts[2..] {
        ["EmptyRef"] => NIL_UUID.to_owned(),
        ["EnumValue", value] => resolver
            .uuid_of(&format!("{kind}.{name}.EnumValue.{value}"))
            .map(indexed_id)
            .ok_or_else(|| anyhow!("unknown enum value {text}"))?,
        [item] => resolver
            .predefined_item_id(kind, name, item)?
            .ok_or_else(|| anyhow!("unknown predefined item {kind}.{name}.{item}"))?,
        _ => bail!("unsupported design-time reference {text}"),
    };
    Ok((type_id, value_id))
}

/// Preserve the public text representation of a top-level metadata reference.
pub fn decode_typed_value_brace(node: &Brace, resolver: &dyn RefResolver) -> Result<TypedValueIr> {
    let stored = decode_stored_value(node)?;
    if let TypedValueIr::StoredMdObjectRef(uuid) = stored {
        return Ok(TypedValueIr::MdObjectRef(if uuid == NIL_UUID {
            String::new()
        } else {
            resolver.name_of(&uuid).unwrap_or(&uuid).to_owned()
        }));
    }
    Ok(stored)
}

/// Parse nested typed values without requiring a complete metadata index.
pub(crate) fn decode_stored_value(node: &Brace) -> Result<TypedValueIr> {
    let fields = as_list(node, "typed value")?;
    let tag = fields.first().and_then(Brace::as_str).unwrap_or_default();
    Ok(match tag {
        "U" => TypedValueIr::Undefined,
        "S" => TypedValueIr::String(
            as_str(item(fields, 1, "typed string")?, "typed string")?.replace("\r\n", "\n"),
        ),
        "B" => TypedValueIr::Bool(decode_bool_wire(item(fields, 1, "typed bool")?)?),
        "N" => TypedValueIr::Decimal(
            as_atom(item(fields, 1, "typed decimal")?, "typed decimal")?.to_owned(),
        ),
        "D" => TypedValueIr::DateTime(format_date_text(as_atom(
            item(fields, 1, "typed date")?,
            "typed date",
        )?)?),
        "#" => {
            let type_id = as_atom(item(fields, 1, "typed # class")?, "typed # class")?;
            let payload = item(fields, 2, "typed # payload")?;
            match type_id {
                DESIGN_TIME_REF_TYPE => {
                    let [version, ty, value] = as_list(payload, "design-time ref")? else {
                        bail!("invalid design-time reference pair");
                    };
                    let type_id = as_atom(ty, "design-time ref type")?;
                    let value_id = as_atom(value, "design-time ref value")?;
                    if as_i64(version, "design-time ref version")? != 0
                        || !is_uuid(type_id)
                        || !is_uuid(value_id)
                    {
                        bail!("invalid design-time reference pair {type_id}.{value_id}");
                    }
                    TypedValueIr::StoredDesignTimeRef {
                        type_id: type_id.to_owned(),
                        value_id: value_id.to_owned(),
                    }
                }
                DESIGN_TIME_REFERENCE_CLASS_ID => {
                    let [version, id] = as_list(payload, "md object ref")? else {
                        bail!("invalid metadata reference");
                    };
                    let uuid = as_atom(id, "md object ref uuid")?;
                    if as_i64(version, "md object ref version")? != 1 || !is_uuid(uuid) {
                        bail!("invalid metadata reference {uuid}");
                    }
                    TypedValueIr::StoredMdObjectRef(uuid.to_owned())
                }
                TYPE_DESCRIPTION_TYPE => TypedValueIr::TypeDescription(payload.clone()),
                ACCOUNT_TYPE_TYPE => TypedValueIr::AccountType(
                    match as_i64(payload, "account type")? {
                        0 => "Active",
                        1 => "Passive",
                        2 => "ActivePassive",
                        other => bail!("unknown account type {other}"),
                    }
                    .to_owned(),
                ),
                // Older IR writers emitted the mutable array ID for FixedArray.
                // Keep those rows readable and always write the schema's fixed ID.
                FIXED_ARRAY_TYPE | ibcmd_format_schema::builtin_types::ARRAY_VALUE_TYPE => {
                    let members = as_list(payload, "fixed array")?;
                    let count = usize::try_from(as_i64(
                        item(members, 0, "fixed array count")?,
                        "fixed array count",
                    )?)
                    .map_err(|_| anyhow!("negative fixed array count"))?;
                    if count != members.len() - 1 {
                        bail!("fixed array count mismatch");
                    }
                    let mut out = Vec::with_capacity(count);
                    for member in &members[1..] {
                        out.push(decode_stored_value(member)?);
                    }
                    TypedValueIr::FixedArray(out)
                }
                other => bail!("unsupported typed value {other}"),
            }
        }
        other => bail!("unsupported typed value tag {other:?}"),
    })
}

/// Stored `xr:MDObjectRef` for an already resolved UUID. The descriptor
/// adapters also use this shape when comparing stored object identities.
pub fn metadata_ref_uuid(uuid: &str) -> Brace {
    brace_list![
        Brace::str("#"),
        Brace::atom(DESIGN_TIME_REFERENCE_CLASS_ID),
        brace_list![Brace::num(1), Brace::uuid(uuid)],
    ]
}

/// Counted metadata references. Each field keeps its own name and raw UUID policy.
pub(crate) fn encode_metadata_ref_list(
    names: &[String],
    resolve: impl Fn(&str) -> Result<String>,
) -> Result<Brace> {
    let mut items = Vec::with_capacity(2 + names.len());
    items.push(Brace::num(0));
    items.push(Brace::atom(names.len()));
    for name in names {
        items.push(metadata_ref_uuid(&resolve(name)?));
    }
    Ok(Brace::List(items))
}

pub fn encode_typed_value_brace(value: &TypedValueIr, resolver: &dyn RefResolver) -> Result<Brace> {
    Ok(match value {
        TypedValueIr::Undefined => brace_list![Brace::str("U")],
        TypedValueIr::String(s) => {
            brace_list![Brace::str("S"), Brace::str(s.replace('\n', "\r\n"))]
        }
        TypedValueIr::Bool(b) => brace_list![Brace::str("B"), Brace::flag(*b)],
        TypedValueIr::Decimal(n) => brace_list![Brace::str("N"), Brace::atom(n.trim())],
        TypedValueIr::DateTime(dt) => {
            brace_list![Brace::str("D"), Brace::atom(parse_date_digits(dt)?)]
        }
        TypedValueIr::StoredDesignTimeRef { type_id, value_id } => {
            brace_list![
                Brace::str("#"),
                Brace::uuid(DESIGN_TIME_REF_TYPE),
                brace_list![Brace::num(0), Brace::atom(type_id), Brace::atom(value_id)],
            ]
        }
        TypedValueIr::DesignTimeRef(text) => {
            let (type_id, value_id) = encode_design_time_ref(text, resolver)?;
            brace_list![
                Brace::str("#"),
                Brace::uuid(DESIGN_TIME_REF_TYPE),
                brace_list![Brace::num(0), Brace::uuid(&type_id), Brace::uuid(&value_id)],
            ]
        }
        TypedValueIr::StoredMdObjectRef(uuid) => metadata_ref_uuid(uuid),
        TypedValueIr::MdObjectRef(full_name) => {
            metadata_ref_uuid(&metadata_ref_id(full_name, resolver)?)
        }
        TypedValueIr::TypeDescription(pattern) => {
            brace_list![
                Brace::str("#"),
                Brace::uuid(TYPE_DESCRIPTION_TYPE),
                pattern.clone(),
            ]
        }
        TypedValueIr::AccountType(text) => {
            let code = match text.trim() {
                "Active" => 0,
                "Passive" => 1,
                "ActivePassive" => 2,
                other => bail!("unsupported account type {other}"),
            };
            brace_list![
                Brace::str("#"),
                Brace::uuid(ACCOUNT_TYPE_TYPE),
                Brace::num(code),
            ]
        }
        TypedValueIr::FixedArray(items) => {
            let mut list = Vec::with_capacity(items.len() + 1);
            list.push(Brace::num(items.len() as i64));
            for member in items {
                list.push(encode_typed_value_brace(member, resolver)?);
            }
            brace_list![
                Brace::str("#"),
                Brace::uuid(FIXED_ARRAY_TYPE),
                Brace::List(list),
            ]
        }
    })
}

// Standalone text conversion carries names. Indexed XML and EDT readers
// bind them once, before a later rename can change their meaning.
fn bind_design_time_ref(text: &str, resolver: &dyn RefResolver) -> Result<TypedValueIr> {
    if resolver.defer_command_names() {
        return Ok(TypedValueIr::DesignTimeRef(text.to_owned()));
    }
    // An explicit pair carries both stored IDs even when the value is named elsewhere.
    let (type_id, value_id) = encode_design_time_ref(text, resolver)?;
    Ok(TypedValueIr::StoredDesignTimeRef { type_id, value_id })
}

fn metadata_ref_id(text: &str, resolver: &dyn RefResolver) -> Result<String> {
    if text.is_empty() {
        Ok(NIL_UUID.to_owned())
    } else {
        resolve_uuid_or_explicit(text, resolver)
    }
}

fn bind_metadata_ref(text: &str, resolver: &dyn RefResolver) -> Result<TypedValueIr> {
    if resolver.defer_command_names() {
        return Ok(TypedValueIr::MdObjectRef(text.to_owned()));
    }
    Ok(TypedValueIr::StoredMdObjectRef(metadata_ref_id(
        text, resolver,
    )?))
}

pub fn decode_typed_value_xml(node: &XmlNode, resolver: &dyn RefResolver) -> Result<TypedValueIr> {
    if node
        .attr("xsi:nil")
        .or_else(|| node.attr("nil"))
        .is_some_and(|v| v == "true")
    {
        return Ok(TypedValueIr::Undefined);
    }
    let xsi_type = node.xsi_type_attr();
    match xsi_type {
        Some("xs:string") => Ok(TypedValueIr::String(node.text.clone())),
        Some("xs:boolean") => Ok(TypedValueIr::Bool(node.text.trim() == "true")),
        Some("xs:decimal") => Ok(TypedValueIr::Decimal(node.text.trim().to_owned())),
        Some("xs:dateTime") => Ok(TypedValueIr::DateTime(node.text.trim().to_owned())),
        Some("xr:DesignTimeRef") => bind_design_time_ref(node.text.trim(), resolver),
        Some("xr:MDObjectRef") => bind_metadata_ref(node.text.trim(), resolver),
        Some("v8:TypeDescription") => Ok(TypedValueIr::TypeDescription(
            crate::type_pattern::decode_designer(node, resolver)?,
        )),
        Some("ent:AccountType") => Ok(TypedValueIr::AccountType(node.text.trim().to_owned())),
        Some("v8:FixedArray") => {
            let mut items = Vec::new();
            for child in &node.children {
                if child.local == "Value" {
                    items.push(decode_typed_value_xml(child, resolver)?);
                }
            }
            Ok(TypedValueIr::FixedArray(items))
        }
        Some(other) => bail!("unsupported value type {other}"),
        None if node.children.is_empty() && node.text.trim().is_empty() => {
            Ok(TypedValueIr::Undefined)
        }
        None => bail!("value without xsi:type: {:?}", node.text),
    }
}

pub fn write_typed_value_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    value: &TypedValueIr,
    resolver: &dyn RefResolver,
) -> Result<()> {
    match value {
        TypedValueIr::Undefined => {
            out.push_str(&format!("{indent}<{tag} xsi:nil=\"true\"/>\r\n"));
        }
        TypedValueIr::String(s) => {
            if s.is_empty() {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"xs:string\"/>\r\n"));
            } else {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"xs:string\">{}</{tag}>\r\n",
                    escape_xml(s)
                ));
            }
        }
        TypedValueIr::Bool(b) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"xs:boolean\">{}</{tag}>\r\n",
                if *b { "true" } else { "false" }
            ));
        }
        TypedValueIr::Decimal(n) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"xs:decimal\">{}</{tag}>\r\n",
                escape_xml(n)
            ));
        }
        TypedValueIr::DateTime(dt) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"xs:dateTime\">{}</{tag}>\r\n",
                escape_xml(dt)
            ));
        }
        TypedValueIr::StoredDesignTimeRef { type_id, value_id } => {
            let name = decode_design_time_ref(type_id, value_id, resolver)?;
            let projected = TypedValueIr::DesignTimeRef(name);
            write_typed_value_xml(out, indent, tag, &projected, resolver)?;
        }
        TypedValueIr::DesignTimeRef(r) => {
            if r.is_empty() {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"xr:DesignTimeRef\"/>\r\n"
                ));
            } else {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"xr:DesignTimeRef\">{}</{tag}>\r\n",
                    escape_xml(r)
                ));
            }
        }
        TypedValueIr::StoredMdObjectRef(uuid) => {
            let name = resolve_name_or_raw(uuid, resolver)?;
            let projected = TypedValueIr::MdObjectRef(name);
            write_typed_value_xml(out, indent, tag, &projected, resolver)?;
        }
        TypedValueIr::MdObjectRef(r) => {
            if r.is_empty() {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"xr:MDObjectRef\"/>\r\n"));
            } else {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"xr:MDObjectRef\">{}</{tag}>\r\n",
                    escape_xml(r)
                ));
            }
        }
        TypedValueIr::TypeDescription(pattern) => {
            let nodes = crate::type_pattern::encode_designer(pattern, resolver)?;
            if nodes.is_empty() {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"v8:TypeDescription\"/>\r\n"
                ));
            } else {
                out.push_str(&format!(
                    "{indent}<{tag} xsi:type=\"v8:TypeDescription\">\r\n"
                ));
                crate::xml_codec::write_type_nodes(out, &nodes, &format!("{indent}\t"));
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        TypedValueIr::AccountType(a) => {
            out.push_str(&format!(
                "{indent}<{tag} xsi:type=\"ent:AccountType\">{}</{tag}>\r\n",
                escape_xml(a)
            ));
        }
        TypedValueIr::FixedArray(items) => {
            if items.is_empty() {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"v8:FixedArray\"/>\r\n"));
            } else {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"v8:FixedArray\">\r\n"));
                let child_indent = format!("{indent}\t");
                for member in items {
                    write_typed_value_xml(out, &child_indent, "v8:Value", member, resolver)?;
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// LinkByType, ChoiceParameterLinks, ChoiceParameters
// ---------------------------------------------------------------------------

pub fn decode_link_by_type_brace(
    node: &Brace,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<Option<LinkByTypeIr>> {
    project_link(read_link(node)?.as_ref(), owner, resolver)
}

pub(crate) type StoredLink = LinkByTypeIr<Vec<FieldSegment>>;
pub(crate) type StoredChoice = ChoiceParameterLinkIr<Vec<FieldSegment>>;

pub(crate) fn project_link(
    link: Option<&StoredLink>,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<Option<LinkByTypeIr>> {
    link.map(|link| {
        Ok(LinkByTypeIr {
            data_path: project_data_path(&link.data_path, owner, resolver)?,
            link_item: link.link_item.clone(),
        })
    })
    .transpose()
}

pub(crate) fn read_link(node: &Brace) -> Result<Option<StoredLink>> {
    let fields = as_list(node, "LinkByType")?;
    let count = usize::try_from(as_i64(item(fields, 1, "LinkByType count")?, "LinkByType")?)
        .map_err(|_| anyhow!("negative LinkByType segment count"))?;
    if count == 0 {
        return Ok(None);
    }
    let segments = fields
        .get(2..2 + count)
        .ok_or_else(|| anyhow!("short LinkByType"))?;
    let link_item = as_atom(item(fields, 2 + count, "LinkItem")?, "LinkItem")?.to_owned();
    Ok(Some(LinkByTypeIr {
        data_path: read_data_path(segments)?,
        link_item,
    }))
}

pub fn encode_link_by_type_brace(
    link: Option<&LinkByTypeIr>,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    write_link(link, |path| encode_data_path(path, resolver))
}

pub(crate) fn write_link<P>(
    link: Option<&LinkByTypeIr<P>>,
    encode: impl FnOnce(&P) -> Result<Vec<Brace>>,
) -> Result<Brace> {
    let Some(link) = link else {
        return Ok(brace_list![Brace::num(3), Brace::num(0), Brace::num(0)]);
    };
    let segments = encode(&link.data_path)?;
    let mut items = Vec::with_capacity(3 + segments.len());
    items.push(Brace::num(3));
    items.push(Brace::num(segments.len() as i64));
    items.extend(segments);
    items.push(Brace::atom(link.link_item.trim()));
    Ok(Brace::List(items))
}

pub fn decode_link_by_type_xml(node: &XmlNode) -> Option<LinkByTypeIr> {
    let data_path = node.child_text("DataPath")?.trim().to_owned();
    let link_item = node.child_text("LinkItem").unwrap_or("0").trim().to_owned();
    Some(LinkByTypeIr {
        data_path,
        link_item,
    })
}

pub fn write_link_by_type_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    link: Option<&LinkByTypeIr>,
) {
    let Some(link) = link else {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return;
    };
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    out.push_str(&format!(
        "{indent}\t<xr:DataPath>{}</xr:DataPath>\r\n",
        escape_xml(&link.data_path)
    ));
    out.push_str(&format!(
        "{indent}\t<xr:LinkItem>{}</xr:LinkItem>\r\n",
        escape_xml(&link.link_item)
    ));
    out.push_str(&format!("{indent}</{tag}>\r\n"));
}

pub fn decode_choice_parameter_links_brace(
    node: &Brace,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<Vec<ChoiceParameterLinkIr>> {
    project_choices(&read_choices(node)?, owner, resolver)
}

pub(crate) fn project_choices(
    links: &[StoredChoice],
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<Vec<ChoiceParameterLinkIr>> {
    links
        .iter()
        .map(|link| {
            Ok(ChoiceParameterLinkIr {
                name: link.name.clone(),
                data_path: project_data_path(&link.data_path, owner, resolver)?,
                value_change: link.value_change.clone(),
            })
        })
        .collect()
}

pub(crate) fn read_choices(node: &Brace) -> Result<Vec<StoredChoice>> {
    let fields = as_list(node, "ChoiceParameterLinks")?;
    let count = usize::try_from(as_i64(
        item(fields, 1, "ChoiceParameterLinks count")?,
        "ChoiceParameterLinks",
    )?)
    .map_err(|_| anyhow!("negative ChoiceParameterLinks count"))?;
    if count > (fields.len() - 2) / 3 {
        bail!("ChoiceParameterLinks count mismatch");
    }
    let mut out = Vec::with_capacity(count);
    let mut pos = 2;
    for _ in 0..count {
        let name = as_str(item(fields, pos, "link name")?, "link name")?.to_owned();
        let seg_count = usize::try_from(as_i64(
            item(fields, pos + 1, "link segments")?,
            "link segments",
        )?)
        .map_err(|_| anyhow!("negative link segment count"))?;
        let segments = fields
            .get(pos + 2..)
            .and_then(|s| s.get(..seg_count))
            .ok_or_else(|| anyhow!("short ChoiceParameterLink"))?;
        let change = match as_atom(
            item(fields, pos + 2 + seg_count, "ValueChange")?,
            "ValueChange",
        )? {
            "0" => "Clear",
            "1" => "DontChange",
            other => bail!("unknown ValueChange {other}"),
        };
        out.push(ChoiceParameterLinkIr {
            name,
            data_path: read_data_path(segments)?,
            value_change: change.to_owned(),
        });
        pos += 3 + seg_count;
    }
    if pos != fields.len() {
        bail!("unexpected trailing ChoiceParameterLinks fields");
    }
    Ok(out)
}

pub fn encode_choice_parameter_links_brace(
    links: &[ChoiceParameterLinkIr],
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    write_choices(links, |path| encode_data_path(path, resolver))
}

pub(crate) fn write_choices<P>(
    links: &[ChoiceParameterLinkIr<P>],
    encode: impl Fn(&P) -> Result<Vec<Brace>>,
) -> Result<Brace> {
    let mut items = vec![Brace::num(5006), Brace::num(links.len() as i64)];
    for link in links {
        items.push(Brace::str(&link.name));
        let segments = encode(&link.data_path)?;
        items.push(Brace::num(segments.len() as i64));
        items.extend(segments);
        items.push(match link.value_change.as_str() {
            "Clear" => Brace::num(0),
            "DontChange" => Brace::num(1),
            other => bail!("unknown ValueChange {other:?}"),
        });
    }
    Ok(Brace::List(items))
}

pub fn decode_choice_parameter_links_xml(node: &XmlNode) -> Result<Vec<ChoiceParameterLinkIr>> {
    let mut out = Vec::new();
    for child in &node.children {
        if child.local != "Link" {
            continue;
        }
        out.push(ChoiceParameterLinkIr {
            name: child.child_text("Name").unwrap_or_default().to_owned(),
            data_path: child.child_text("DataPath").unwrap_or_default().to_owned(),
            value_change: child
                .child_text("ValueChange")
                .unwrap_or("Clear")
                .trim()
                .to_owned(),
        });
    }
    Ok(out)
}

pub fn write_choice_parameter_links_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    links: &[ChoiceParameterLinkIr],
) {
    if links.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return;
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    for link in links {
        out.push_str(&format!("{indent}\t<xr:Link>\r\n"));
        out.push_str(&format!(
            "{indent}\t\t<xr:Name>{}</xr:Name>\r\n",
            escape_xml(&link.name)
        ));
        out.push_str(&format!(
            "{indent}\t\t<xr:DataPath xsi:type=\"xs:string\">{}</xr:DataPath>\r\n",
            escape_xml(&link.data_path)
        ));
        out.push_str(&format!(
            "{indent}\t\t<xr:ValueChange>{}</xr:ValueChange>\r\n",
            escape_xml(&link.value_change)
        ));
        out.push_str(&format!("{indent}\t</xr:Link>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
}

pub fn decode_choice_parameters_brace(
    node: &Brace,
    _resolver: &dyn RefResolver,
) -> Result<Vec<ChoiceParameterIr>> {
    let fields = as_list(node, "ChoiceParameters")?;
    let count = usize::try_from(as_i64(
        item(fields, 1, "ChoiceParameters count")?,
        "ChoiceParameters",
    )?)
    .map_err(|_| anyhow!("negative ChoiceParameters count"))?;
    if count.checked_mul(2) != Some(fields.len() - 2) {
        bail!("ChoiceParameters count mismatch");
    }
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let name = as_str(item(fields, 2 + 2 * idx, "param name")?, "param name")?.to_owned();
        let value = decode_stored_value(item(fields, 3 + 2 * idx, "param value")?)?;
        out.push(ChoiceParameterIr { name, value });
    }
    Ok(out)
}

pub fn encode_choice_parameters_brace(
    params: &[ChoiceParameterIr],
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let mut items = Vec::with_capacity(2 + 2 * params.len());
    items.push(Brace::num(0));
    items.push(Brace::num(params.len() as i64));
    for param in params {
        items.push(Brace::str(&param.name));
        items.push(encode_typed_value_brace(&param.value, resolver)?);
    }
    Ok(Brace::List(items))
}

pub fn decode_choice_parameters_xml(
    node: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<Vec<ChoiceParameterIr>> {
    let mut out = Vec::new();
    for child in &node.children {
        if child.local != "item" {
            continue;
        }
        let name = child.attr("name").unwrap_or_default().to_owned();
        let value = match child.child("value") {
            Some(v) => decode_typed_value_xml(v, resolver)?,
            None => TypedValueIr::Undefined,
        };
        out.push(ChoiceParameterIr { name, value });
    }
    Ok(out)
}

pub fn write_choice_parameters_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    params: &[ChoiceParameterIr],
    resolver: &dyn RefResolver,
) -> Result<()> {
    if params.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return Ok(());
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    let value_indent = format!("{indent}\t\t");
    for param in params {
        out.push_str(&format!(
            "{indent}\t<app:item name=\"{}\">\r\n",
            escape_xml(&param.name).replace('"', "&quot;")
        ));
        write_typed_value_xml(out, &value_indent, "app:value", &param.value, resolver)?;
        out.push_str(&format!("{indent}\t</app:item>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
    Ok(())
}

// ---------------------------------------------------------------------------
// StandardAttributes (`{0}` or `{1, {1, N, {marker}, <class>, <bag>...}}`)
// ---------------------------------------------------------------------------

pub fn decode_standard_attributes_brace(
    node: &Brace,
    codes: &[(&'static str, i64)],
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<Vec<StandardAttributeIr>> {
    let fields = as_list(node, "StandardAttributes")?;
    let body = match fields {
        [flag] if as_atom(flag, "StandardAttributes flag")? == "0" => return Ok(Vec::new()),
        [flag, body] if as_atom(flag, "StandardAttributes flag")? == "1" => body,
        _ => bail!("bad StandardAttributes {}", node.format_inline()),
    };
    let entries = as_list(body, "StandardAttributes body")?;
    if as_atom(
        item(entries, 0, "StandardAttributes body tag")?,
        "StandardAttributes",
    )? != "1"
    {
        bail!("not a standard attribute block");
    }
    let count = usize::try_from(as_i64(
        item(entries, 1, "StandardAttributes count")?,
        "StandardAttributes",
    )?)
    .map_err(|_| anyhow!("negative StandardAttributes count"))?;
    if count == 0 {
        bail!("empty standard attributes block {}", node.format_inline());
    }
    if count.checked_mul(3).and_then(|n| n.checked_add(2)) != Some(entries.len()) {
        bail!("standard attribute count does not match its payload");
    }
    let mut out = Vec::with_capacity(count);
    let mut seen_markers = Vec::with_capacity(count);
    for idx in 0..count {
        let marker = as_list(
            item(entries, 2 + 3 * idx, "std attr marker")?,
            "std attr marker",
        )?;
        let code = as_i64(item(marker, 0, "std attr code")?, "std attr code")?;
        if as_atom(
            item(entries, 3 + 3 * idx, "std attr class")?,
            "std attr class",
        )? != STANDARD_ATTRIBUTE_CLASS_ID
        {
            bail!("unexpected standard attribute class");
        }
        let ext_name;
        let name = if owner.kind == "AccountingRegister"
            && let [_, class] = marker
        {
            use ibcmd_format_schema::accounting_register::{
                EXT_DIMENSION_STANDARD_CLASS, EXT_DIMENSION_TYPE_STANDARD_CLASS,
            };
            if !(0..EXT_DIMENSION_COUNT).contains(&code) {
                bail!("unsupported ext dimension {code}")
            }
            let prefix = match as_atom(class, "ext dimension class")? {
                EXT_DIMENSION_STANDARD_CLASS => "ExtDimension",
                EXT_DIMENSION_TYPE_STANDARD_CLASS => "ExtDimensionType",
                other => bail!("unknown standard attribute class {other}"),
            };
            ext_name = format!("{prefix}{}", code + 1);
            ext_name.as_str()
        } else {
            codes
                .iter()
                .find_map(|(n, v)| (*v == code).then_some(*n))
                .ok_or_else(|| anyhow!("no standard attribute {code} for {}", owner.kind))?
        };
        let bag_node = item(entries, 4 + 3 * idx, "std attr bag")?;
        out.push(decode_standard_attribute_bag(
            name, bag_node, owner, resolver,
        )?);
        seen_markers.push(code);
    }

    // Declarative historical Catalog rev-46/47 rule: 8-entry standard attribute list
    // (`[-10, -8, -7, -6, -5, -4, -3, -2]`) omits `PredefinedDataName` (`-13`), which
    // 8.3.27+ synthesizes as a copy of `Predefined` (`-10`) at index 0.
    if owner.kind == "Catalog" && seen_markers == [-10, -8, -7, -6, -5, -4, -3, -2] {
        let mut predefined_data_name = out[0].clone();
        predefined_data_name.name = "PredefinedDataName".to_owned();
        out.insert(0, predefined_data_name);
    }

    Ok(out)
}

fn is_undefined_sentinel(node: &Brace) -> bool {
    matches!(
        node,
        Brace::List(items) if matches!(items.as_slice(), [Brace::Str(tag)] if tag == "U")
    )
}

/// Standard attributes whose value type can hold `xs:string` (including
/// `Code`/`Number` when the owner's code/number type is String).
fn standard_attribute_allows_string(kind: &str, name: &str) -> bool {
    matches!(
        (kind, name),
        (_, "Description" | "PredefinedDataName" | "Code" | "Number")
            | ("ChartOfAccounts", "Order")
    )
}

fn decode_standard_attribute_bag(
    name: &str,
    bag_node: &Brace,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<StandardAttributeIr> {
    let fields = as_list(bag_node, "standard attribute bag")?;
    let revision = as_i64(item(fields, 0, "bag revision")?, "bag revision")?;
    let declared = usize::try_from(as_i64(item(fields, 1, "bag count")?, "bag count")?)
        .map_err(|_| anyhow!("negative bag count"))?;
    if declared.checked_mul(2) != Some(fields.len() - 2) {
        bail!("bad standard attribute bag");
    }
    let mut values: HashMap<&str, &Brace> = HashMap::with_capacity(declared);
    for pair in fields[2..].chunks(2) {
        values.insert(as_atom(&pair[0], "bag key")?, &pair[1]);
    }
    let get = |key: &str| -> Result<&Brace> {
        values
            .get(key)
            .copied()
            .ok_or_else(|| anyhow!("standard attribute {name} has no {key}"))
    };
    let payload = |key: &str| -> Result<&Brace> { item(as_list(get(key)?, key)?, 2, key) };
    let nested = |key: &str| -> Result<&Brace> { item(as_list(payload(key)?, key)?, 1, key) };
    let flag =
        |key: &str| -> Result<bool> { decode_bool_wire(item(as_list(get(key)?, key)?, 1, key)?) };
    let text = |key: &str| -> Result<String> {
        Ok(as_str(item(as_list(get(key)?, key)?, 1, key)?, key)?.replace("\r\n", "\n"))
    };

    let choice_form_ref = as_list(payload(bag::KEY_CHOICE_FORM)?, "ChoiceForm")?;
    let choice_form = resolve_name_or_raw(
        as_atom(item(choice_form_ref, 1, "ChoiceForm uuid")?, "ChoiceForm")?,
        resolver,
    )?;

    let default_type_reduction_mode = if name == "Owner" {
        "Deny"
    } else {
        "TransformValues"
    };
    let type_reduction_mode = match values.get(bag::KEY_TYPE_REDUCTION_MODE) {
        None => Some(default_type_reduction_mode.to_owned()),
        Some(node) if is_undefined_sentinel(node) => Some(default_type_reduction_mode.to_owned()),
        Some(_) => Some(decode_enum_xml_str(
            nested(bag::KEY_TYPE_REDUCTION_MODE)?,
            &TYPE_REDUCTION_MODE_VALUES,
        )?),
    };
    let fill_from_filling_value = match values.get(bag::KEY_FILL_FROM_FILLING_VALUE) {
        None => false,
        Some(node) if is_undefined_sentinel(node) => false,
        Some(node) => decode_bool_wire(item(
            as_list(node, bag::KEY_FILL_FROM_FILLING_VALUE)?,
            1,
            bag::KEY_FILL_FROM_FILLING_VALUE,
        )?)?,
    };
    let create_on_input = match values.get(bag::KEY_CREATE_ON_INPUT) {
        None => "Auto".to_owned(),
        Some(node) if is_undefined_sentinel(node) => "Auto".to_owned(),
        Some(_) => decode_enum_xml_str(nested(bag::KEY_CREATE_ON_INPUT)?, &CREATE_ON_INPUT_VALUES)?,
    };
    let choice_history_on_input = match values.get(bag::KEY_CHOICE_HISTORY_ON_INPUT) {
        None => "Auto".to_owned(),
        Some(node) if is_undefined_sentinel(node) => "Auto".to_owned(),
        Some(_) => decode_enum_xml_str(
            payload(bag::KEY_CHOICE_HISTORY_ON_INPUT)?,
            &CHOICE_HISTORY_ON_INPUT_VALUES,
        )?,
    };
    let data_history = match values.get(bag::KEY_DATA_HISTORY) {
        None => "Use".to_owned(),
        Some(node) if is_undefined_sentinel(node) => "Use".to_owned(),
        Some(_) => {
            let decoded =
                decode_enum_xml_str(nested(bag::KEY_DATA_HISTORY)?, &USE_DONT_USE_VALUES)?;
            // Before revision 13 the platform projects a present DataHistory
            // entry to Use regardless of its stored 0/1 enum value; revision
            // 13+ keeps the ordinary enum meaning (0 = DontUse, 1 = Use).
            if revision < 13 {
                "Use".to_owned()
            } else {
                decoded
            }
        }
    };
    let fill_value = match values.get(bag::KEY_FILL_VALUE) {
        Some(node) => decode_stored_value(node)?,
        None => TypedValueIr::Undefined,
    };
    // An empty-string StandardAttribute FillValue is normalized to the
    // undefined/nil value only for attributes whose value domain excludes
    // strings. String-valued attributes (Description, Number, Code, ...)
    // keep the explicit empty string.
    let fill_value = match fill_value {
        TypedValueIr::String(ref text)
            if text.is_empty() && !standard_attribute_allows_string(owner.kind, name) =>
        {
            TypedValueIr::Undefined
        }
        other => other,
    };

    Ok(StandardAttributeIr {
        name: name.to_owned(),
        link_by_type: decode_link_by_type_brace(payload(bag::KEY_LINK_BY_TYPE)?, owner, resolver)?,
        fill_checking: decode_enum_xml_str(
            payload(bag::KEY_FILL_CHECKING)?,
            &FILL_CHECKING_VALUES,
        )?,
        multi_line: flag(bag::KEY_MULTI_LINE)?,
        fill_from_filling_value,
        create_on_input,
        type_reduction_mode,
        max_value: decode_stored_value(get(bag::KEY_MAX_VALUE)?)?,
        tool_tip: decode_localized_brace(payload(bag::KEY_TOOL_TIP)?, "ToolTip")?,
        extended_edit: flag(bag::KEY_EXTENDED_EDIT)?,
        format: decode_localized_brace(payload(bag::KEY_FORMAT)?, "Format")?,
        choice_form,
        quick_choice: decode_enum_xml_str(nested(bag::KEY_QUICK_CHOICE)?, &QUICK_CHOICE_VALUES)?,
        choice_history_on_input,
        edit_format: decode_localized_brace(payload(bag::KEY_EDIT_FORMAT)?, "EditFormat")?,
        password_mode: flag(bag::KEY_PASSWORD_MODE)?,
        data_history,
        mark_negatives: flag(bag::KEY_MARK_NEGATIVES)?,
        min_value: decode_stored_value(get(bag::KEY_MIN_VALUE)?)?,
        synonym: decode_localized_brace(payload(bag::KEY_SYNONYM)?, "Synonym")?,
        comment: text(bag::KEY_COMMENT)?,
        full_text_search: decode_enum_xml_str(
            nested(bag::KEY_FULL_TEXT_SEARCH)?,
            &USE_DONT_USE_VALUES,
        )?,
        choice_parameter_links: decode_choice_parameter_links_brace(
            payload(bag::KEY_CHOICE_PARAMETER_LINKS)?,
            owner,
            resolver,
        )?,
        fill_value,
        mask: text(bag::KEY_MASK)?,
        choice_parameters: decode_choice_parameters_brace(
            payload(bag::KEY_CHOICE_PARAMETERS)?,
            resolver,
        )?,
    })
}

pub fn encode_standard_attributes_brace(
    attrs: &[StandardAttributeIr],
    codes: &[(&'static str, i64)],
    owner_kind: &str,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    if attrs.is_empty() {
        return Ok(brace_list![Brace::num(0)]);
    }
    let mut items = Vec::with_capacity(2 + 3 * attrs.len());
    items.push(Brace::num(1));
    items.push(Brace::num(attrs.len() as i64));
    for attr in attrs {
        let marker = codes
            .iter()
            .find_map(|(n, v)| (*n == attr.name).then(|| brace_list![Brace::num(*v)]))
            .or_else(|| ext_dimension_segment(owner_kind, &attr.name))
            .ok_or_else(|| anyhow!("no marker for standard attribute {}", attr.name))?;
        items.push(marker);
        items.push(Brace::uuid(STANDARD_ATTRIBUTE_CLASS_ID));
        items.push(encode_standard_attribute_bag(
            attr, owner_kind, compat, resolver,
        )?);
    }
    Ok(brace_list![Brace::num(1), Brace::List(items)])
}

fn encode_standard_attribute_bag(
    attr: &StandardAttributeIr,
    owner_kind: &str,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let typed = |type_uuid: &str, value: Brace| -> Brace {
        brace_list![Brace::str("#"), Brace::uuid(type_uuid), value]
    };
    let nested = |type_uuid: &str, value: Brace| -> Brace {
        typed(type_uuid, brace_list![Brace::uuid(type_uuid), value])
    };
    let boolean = |b: bool| brace_list![Brace::str("B"), Brace::flag(b)];
    let text = |s: &str| brace_list![Brace::str("S"), Brace::str(s.replace('\n', "\r\n"))];
    let loc =
        |pairs: &[(String, String)]| typed(LOCALIZED_STRING_CLASS_ID, encode_localized(pairs));

    let choice_form_uuid = if attr.choice_form.trim().is_empty() {
        NIL_UUID.to_owned()
    } else {
        resolve_uuid_or_explicit(&attr.choice_form, resolver)?
    };
    let choice_form = metadata_ref_uuid(&choice_form_uuid);

    let modern = compat.is_modern();
    let mut items = vec![
        Brace::num(if modern { 14 } else { 13 }),
        Brace::num(if modern { 25 } else { 24 }),
    ];
    let mut push = |key: &str, value: Brace| {
        items.push(Brace::uuid(key));
        items.push(value);
    };

    push(
        bag::KEY_LINK_BY_TYPE,
        typed(
            bag::WRAPPER_LINK_BY_TYPE,
            encode_link_by_type_brace(attr.link_by_type.as_ref(), resolver)?,
        ),
    );
    push(
        bag::KEY_FILL_CHECKING,
        typed(
            bag::WRAPPER_FILL_CHECKING,
            encode_enum_wire(&attr.fill_checking, &FILL_CHECKING_VALUES, "FillChecking")?,
        ),
    );
    push(bag::KEY_MULTI_LINE, boolean(attr.multi_line));
    push(
        bag::KEY_FILL_FROM_FILLING_VALUE,
        boolean(attr.fill_from_filling_value),
    );
    push(
        bag::KEY_CREATE_ON_INPUT,
        nested(
            bag::WRAPPER_CREATE_ON_INPUT,
            encode_enum_wire(
                &attr.create_on_input,
                &CREATE_ON_INPUT_VALUES,
                "CreateOnInput",
            )?,
        ),
    );
    if modern {
        let reduction_code = match attr.type_reduction_mode.as_deref() {
            Some(mode) => encode_enum_wire(mode, &TYPE_REDUCTION_MODE_VALUES, "TypeReductionMode")?,
            None => {
                let default_code = ibcmd_schema::legacy_standard_attribute_property_default(
                    owner_kind,
                    Some(&attr.name),
                    "TypeReductionMode",
                )
                .unwrap_or(if attr.name == "Owner" { 2 } else { 0 });
                Brace::num(default_code)
            }
        };
        push(
            bag::KEY_TYPE_REDUCTION_MODE,
            nested(bag::WRAPPER_TYPE_REDUCTION_MODE, reduction_code),
        );
    }
    push(
        bag::KEY_MAX_VALUE,
        encode_typed_value_brace(&attr.max_value, resolver)?,
    );
    push(bag::KEY_TOOL_TIP, loc(&attr.tool_tip));
    push(bag::KEY_EXTENDED_EDIT, boolean(attr.extended_edit));
    push(bag::KEY_FORMAT, loc(&attr.format));
    push(bag::KEY_CHOICE_FORM, choice_form);
    push(
        bag::KEY_QUICK_CHOICE,
        nested(
            bag::WRAPPER_QUICK_CHOICE,
            encode_enum_wire(&attr.quick_choice, &QUICK_CHOICE_VALUES, "QuickChoice")?,
        ),
    );
    push(
        bag::KEY_CHOICE_HISTORY_ON_INPUT,
        typed(
            bag::WRAPPER_CHOICE_HISTORY_ON_INPUT,
            encode_enum_wire(
                &attr.choice_history_on_input,
                &CHOICE_HISTORY_ON_INPUT_VALUES,
                "ChoiceHistoryOnInput",
            )?,
        ),
    );
    push(bag::KEY_EDIT_FORMAT, loc(&attr.edit_format));
    push(bag::KEY_PASSWORD_MODE, boolean(attr.password_mode));
    push(
        bag::KEY_DATA_HISTORY,
        nested(
            bag::WRAPPER_DATA_HISTORY,
            encode_enum_wire(&attr.data_history, &USE_DONT_USE_VALUES, "DataHistory")?,
        ),
    );
    push(bag::KEY_MARK_NEGATIVES, boolean(attr.mark_negatives));
    push(
        bag::KEY_MIN_VALUE,
        encode_typed_value_brace(&attr.min_value, resolver)?,
    );
    push(bag::KEY_SYNONYM, loc(&attr.synonym));
    push(bag::KEY_COMMENT, text(&attr.comment));
    push(
        bag::KEY_FULL_TEXT_SEARCH,
        nested(
            bag::WRAPPER_FULL_TEXT_SEARCH,
            encode_enum_wire(
                &attr.full_text_search,
                &USE_DONT_USE_VALUES,
                "FullTextSearch",
            )?,
        ),
    );
    push(
        bag::KEY_CHOICE_PARAMETER_LINKS,
        typed(
            bag::WRAPPER_CHOICE_PARAMETER_LINKS,
            encode_choice_parameter_links_brace(&attr.choice_parameter_links, resolver)?,
        ),
    );
    push(
        bag::KEY_FILL_VALUE,
        encode_typed_value_brace(&attr.fill_value, resolver)?,
    );
    push(bag::KEY_MASK, text(&attr.mask));
    push(
        bag::KEY_CHOICE_PARAMETERS,
        typed(
            bag::WRAPPER_CHOICE_PARAMETERS,
            encode_choice_parameters_brace(&attr.choice_parameters, resolver)?,
        ),
    );
    Ok(Brace::List(items))
}

pub fn decode_standard_attributes_xml(
    node: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<Vec<StandardAttributeIr>> {
    let mut out = Vec::new();
    for attr in &node.children {
        if attr.local != "StandardAttribute" {
            continue;
        }
        let name = attr.attr("name").unwrap_or_default().to_owned();
        let loc = |tag: &str| -> Result<LocalizedText> {
            match attr.child(tag) {
                Some(child) => crate::xml_codec::decode_localized_xml(child),
                None => Ok(Vec::new()),
            }
        };
        let typed = |tag: &str| -> Result<TypedValueIr> {
            match attr.child(tag) {
                Some(child) => decode_typed_value_xml(child, resolver),
                None => Ok(TypedValueIr::Undefined),
            }
        };
        let boolean = |tag: &str| attr.child_text(tag).unwrap_or("false").trim() == "true";
        let req_str = |tag: &str| -> Result<String> {
            attr.child_text(tag)
                .map(|s| s.trim().to_owned())
                .ok_or_else(|| anyhow!("standard attribute {name} has no <{tag}>"))
        };
        out.push(StandardAttributeIr {
            name: name.clone(),
            link_by_type: attr.child("LinkByType").and_then(decode_link_by_type_xml),
            fill_checking: req_str("FillChecking")?,
            multi_line: boolean("MultiLine"),
            fill_from_filling_value: boolean("FillFromFillingValue"),
            create_on_input: req_str("CreateOnInput")?,
            type_reduction_mode: attr
                .child_text("TypeReductionMode")
                .map(|s| s.trim().to_owned()),
            max_value: typed("MaxValue")?,
            tool_tip: loc("ToolTip")?,
            extended_edit: boolean("ExtendedEdit"),
            format: loc("Format")?,
            choice_form: attr
                .child_text("ChoiceForm")
                .unwrap_or_default()
                .trim()
                .to_owned(),
            quick_choice: req_str("QuickChoice")?,
            choice_history_on_input: req_str("ChoiceHistoryOnInput")?,
            edit_format: loc("EditFormat")?,
            password_mode: boolean("PasswordMode"),
            data_history: req_str("DataHistory")?,
            mark_negatives: boolean("MarkNegatives"),
            min_value: typed("MinValue")?,
            synonym: loc("Synonym")?,
            comment: attr.child_text("Comment").unwrap_or_default().to_owned(),
            full_text_search: req_str("FullTextSearch")?,
            choice_parameter_links: match attr.child("ChoiceParameterLinks") {
                Some(c) => decode_choice_parameter_links_xml(c)?,
                None => Vec::new(),
            },
            fill_value: typed("FillValue")?,
            mask: attr.child_text("Mask").unwrap_or_default().to_owned(),
            choice_parameters: match attr.child("ChoiceParameters") {
                Some(c) => decode_choice_parameters_xml(c, resolver)?,
                None => Vec::new(),
            },
        });
    }
    Ok(out)
}

pub fn write_standard_attributes_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    attrs: &[StandardAttributeIr],
    resolver: &dyn RefResolver,
) -> Result<()> {
    if attrs.is_empty() {
        return Ok(());
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    let item_indent = format!("{indent}\t");
    let prop_indent = format!("{indent}\t\t");
    for attr in attrs {
        let member = |name: &'static str| {
            move |error| UnresolvedDesignTimeRef::at(error, || format!("{}.{name}", attr.name))
        };
        out.push_str(&format!(
            "{item_indent}<xr:StandardAttribute name=\"{}\">\r\n",
            escape_xml(&attr.name).replace('"', "&quot;")
        ));
        write_link_by_type_xml(
            out,
            &prop_indent,
            "xr:LinkByType",
            attr.link_by_type.as_ref(),
        );
        write_leaf(out, &prop_indent, "xr:FillChecking", &attr.fill_checking);
        write_bool_leaf(out, &prop_indent, "xr:MultiLine", attr.multi_line);
        write_bool_leaf(
            out,
            &prop_indent,
            "xr:FillFromFillingValue",
            attr.fill_from_filling_value,
        );
        write_leaf(out, &prop_indent, "xr:CreateOnInput", &attr.create_on_input);
        let trm = attr
            .type_reduction_mode
            .as_deref()
            .unwrap_or(if attr.name == "Owner" {
                "Deny"
            } else {
                "TransformValues"
            });
        write_leaf(out, &prop_indent, "xr:TypeReductionMode", trm);
        write_typed_value_xml(out, &prop_indent, "xr:MaxValue", &attr.max_value, resolver)
            .map_err(member("MaxValue"))?;
        write_localized_xml(out, &prop_indent, "xr:ToolTip", &attr.tool_tip);
        write_bool_leaf(out, &prop_indent, "xr:ExtendedEdit", attr.extended_edit);
        write_localized_xml(out, &prop_indent, "xr:Format", &attr.format);
        write_leaf(out, &prop_indent, "xr:ChoiceForm", &attr.choice_form);
        write_leaf(out, &prop_indent, "xr:QuickChoice", &attr.quick_choice);
        write_leaf(
            out,
            &prop_indent,
            "xr:ChoiceHistoryOnInput",
            &attr.choice_history_on_input,
        );
        write_localized_xml(out, &prop_indent, "xr:EditFormat", &attr.edit_format);
        write_bool_leaf(out, &prop_indent, "xr:PasswordMode", attr.password_mode);
        write_leaf(out, &prop_indent, "xr:DataHistory", &attr.data_history);
        write_bool_leaf(out, &prop_indent, "xr:MarkNegatives", attr.mark_negatives);
        write_typed_value_xml(out, &prop_indent, "xr:MinValue", &attr.min_value, resolver)
            .map_err(member("MinValue"))?;
        write_localized_xml(out, &prop_indent, "xr:Synonym", &attr.synonym);
        write_leaf(out, &prop_indent, "xr:Comment", &attr.comment);
        write_leaf(
            out,
            &prop_indent,
            "xr:FullTextSearch",
            &attr.full_text_search,
        );
        write_choice_parameter_links_xml(
            out,
            &prop_indent,
            "xr:ChoiceParameterLinks",
            &attr.choice_parameter_links,
        );
        write_typed_value_xml(
            out,
            &prop_indent,
            "xr:FillValue",
            &attr.fill_value,
            resolver,
        )
        .map_err(member("FillValue"))?;
        write_leaf(out, &prop_indent, "xr:Mask", &attr.mask);
        write_choice_parameters_xml(
            out,
            &prop_indent,
            "xr:ChoiceParameters",
            &attr.choice_parameters,
            resolver,
        )
        .map_err(member("ChoiceParameters"))?;
        out.push_str(&format!("{item_indent}</xr:StandardAttribute>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
    Ok(())
}

// ---------------------------------------------------------------------------
// Characteristics (`{0, {N, {"#", <CHARACTERISTIC>, {4, ...}}...}}`)
// ---------------------------------------------------------------------------

// The measured Catalog.Ref marker is -8. The other markers follow the same
// rule: a missing source loses its kind, but keeps the stored field number.
fn known_characteristic_marker(code: i64) -> bool {
    ibcmd_format_schema::ObjectKind::ALL.iter().any(|kind| {
        let kind = kind.xml_name();
        line_number_marker(kind) == code
            || standard_attribute_codes(kind)
                .is_some_and(|fields| fields.iter().any(|&(_, marker)| marker == code))
    })
}

/// Exact Designer spelling for a standard field of an unbound UUID source.
pub fn detached_characteristic_marker(text: &str) -> Option<i32> {
    let code = text.parse::<i32>().ok()?;
    (known_characteristic_marker(i64::from(code)) && text == code.to_string()).then_some(code)
}

pub fn decode_characteristics_brace(
    node: &Brace,
    resolver: &dyn RefResolver,
) -> Result<Vec<CharacteristicIr>> {
    let outer = as_list(node, "Characteristics")?;
    let body = as_list(item(outer, 1, "Characteristics body")?, "Characteristics")?;
    let count = usize::try_from(as_i64(
        item(body, 0, "Characteristics count")?,
        "Characteristics",
    )?)
    .map_err(|_| anyhow!("negative Characteristics count"))?;
    if count != body.len() - 1 {
        bail!("Characteristics count mismatch");
    }
    let mut out = Vec::with_capacity(count);
    for typed in &body[1..] {
        let fields = as_list(
            item(as_list(typed, "Characteristic")?, 2, "Characteristic body")?,
            "Characteristic body",
        )?;
        let source = |idx: usize| -> Result<String> {
            let reference = as_list(item(fields, idx, "Characteristic source")?, "source")?;
            resolve_name_or_raw(
                as_atom(item(reference, 1, "source uuid")?, "source")?,
                resolver,
            )
        };
        let types_from = source(1)?;
        let values_from = source(2)?;
        let field = |idx: usize, base: &str| -> Result<String> {
            match fields.get(idx) {
                None => Ok("-1".to_owned()),
                Some(value) => {
                    let payload = item(as_list(value, "Characteristic field")?, 1, "field")?;
                    if is_uuid(base) && resolver.absent_object(base) == Some(true) {
                        return match FieldSegment::read(payload)? {
                            FieldSegment::Marker(code)
                                if matches!(code, 0 | -1) || known_characteristic_marker(code) =>
                            {
                                Ok(code.to_string())
                            }
                            FieldSegment::Reference { tag, uuid }
                                if ibcmd_schema::characteristics::is_uuid_field_kind(&tag)
                                    && is_uuid(&uuid)
                                    && uuid != NIL_UUID =>
                            {
                                Ok(format!("0:{}", uuid.to_ascii_lowercase()))
                            }
                            _ => bail!("invalid characteristic field for absent source {base}"),
                        };
                    }
                    if base.is_empty() {
                        match as_list(payload, "Characteristic field payload")? {
                            [marker]
                                if ibcmd_schema::characteristics::orphan_standard_attribute_marker(
                                    as_atom(marker, "marker")?,
                                )
                                .is_some() =>
                            {
                                return Ok(as_atom(marker, "marker")?.to_owned());
                            }
                            [kind, uuid]
                                if ibcmd_schema::characteristics::is_uuid_field_kind(as_atom(
                                    kind, "kind",
                                )?) =>
                            {
                                let uuid_str = as_atom(uuid, "uuid")?;
                                if uuid_str == NIL_UUID {
                                    bail!("an unresolved characteristic field has a nil UUID");
                                }
                                if resolver.name_of(uuid_str).is_some() {
                                    bail!("a resolved characteristic field has no source");
                                }
                                if !is_uuid(uuid_str) {
                                    bail!("invalid unresolved characteristic field: {uuid_str}");
                                }
                                return Ok(format!("0:{}", uuid_str.to_ascii_lowercase()));
                            }
                            _ => {}
                        }
                    }
                    decode_field_ref(payload, base, resolver)
                }
            }
        };
        out.push(CharacteristicIr {
            types_from: types_from.clone(),
            key_field: field(8, &types_from)?,
            types_filter_field: field(6, &types_from)?,
            types_filter_value: decode_stored_value(item(fields, 7, "TypesFilterValue")?)?,
            data_path_field: field(9, &types_from)?,
            multiple_values_use_field: field(10, &types_from)?,
            values_from: values_from.clone(),
            object_field: field(3, &values_from)?,
            type_field: field(4, &values_from)?,
            value_field: field(5, &values_from)?,
            multiple_values_key_field: field(11, &values_from)?,
            multiple_values_order_field: field(12, &values_from)?,
        });
    }
    Ok(out)
}

fn encode_characteristic_field(
    raw_text: &str,
    from: &str,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let text = raw_text.trim();
    let detached = explicit_unbound_uuid(from, resolver);
    let field = match text {
        "" | "-1" => brace_list![Brace::num(-1)],
        "0" => brace_list![Brace::num(0)],
        _ if detached && !text.starts_with("0:") => {
            let marker = detached_characteristic_marker(raw_text).ok_or_else(|| {
                anyhow!("invalid characteristic field for absent source {from}: {raw_text}")
            })?;
            brace_list![Brace::num(i64::from(marker))]
        }
        _ if ibcmd_schema::characteristics::orphan_standard_attribute_marker(text).is_some() => {
            if raw_text != text || !from.is_empty() {
                bail!(
                    "an unresolved characteristic standard attribute requires its exact marker and an empty source"
                );
            }
            let marker = ibcmd_schema::characteristics::orphan_standard_attribute_marker(text)
                .expect("checked above");
            brace_list![Brace::num(i64::from(marker))]
        }
        _ if text.starts_with("0:") => {
            let uuid = &text[2..];
            if !is_uuid(uuid) || (detached && uuid == NIL_UUID) {
                bail!("invalid unresolved characteristic field: {text}");
            }
            if !from.is_empty() && !detached {
                validate_field_input(from, text, resolver)?;
            }
            brace_list![Brace::num(0), Brace::uuid(&uuid.to_ascii_lowercase())]
        }
        _ => {
            validate_field_input(from, text, resolver)?;
            encode_field_ref(text, resolver)?
        }
    };
    Ok(brace_list![Brace::num(1), field, Brace::num(0)])
}

pub fn encode_characteristics_brace(
    items: &[CharacteristicIr],
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let mut list = Vec::with_capacity(1 + items.len());
    list.push(Brace::num(items.len() as i64));
    for item in items {
        let source = |from: &str| -> Result<Brace> {
            if from.trim().is_empty() {
                return Ok(brace_list![Brace::num(1), Brace::nil_uuid()]);
            }
            Ok(brace_list![
                Brace::num(1),
                Brace::uuid(&resolve_uuid_or_explicit(from, resolver)?),
            ])
        };
        let body = brace_list![
            Brace::num(4),
            source(&item.types_from)?,
            source(&item.values_from)?,
            encode_characteristic_field(&item.object_field, &item.values_from, resolver)?,
            encode_characteristic_field(&item.type_field, &item.values_from, resolver)?,
            encode_characteristic_field(&item.value_field, &item.values_from, resolver)?,
            encode_characteristic_field(&item.types_filter_field, &item.types_from, resolver)?,
            encode_typed_value_brace(&item.types_filter_value, resolver)?,
            encode_characteristic_field(&item.key_field, &item.types_from, resolver)?,
            encode_characteristic_field(&item.data_path_field, &item.types_from, resolver)?,
            encode_characteristic_field(
                &item.multiple_values_use_field,
                &item.types_from,
                resolver
            )?,
            encode_characteristic_field(
                &item.multiple_values_key_field,
                &item.values_from,
                resolver
            )?,
            encode_characteristic_field(
                &item.multiple_values_order_field,
                &item.values_from,
                resolver
            )?,
        ];
        list.push(brace_list![
            Brace::str("#"),
            Brace::uuid(CHARACTERISTIC_CLASS_ID),
            body,
        ]);
    }
    Ok(brace_list![Brace::num(0), Brace::List(list)])
}

pub fn decode_characteristics_xml(
    node: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<Vec<CharacteristicIr>> {
    let mut out = Vec::new();
    for item in &node.children {
        if item.local != "Characteristic" {
            continue;
        }
        let types = item
            .child("CharacteristicTypes")
            .ok_or_else(|| anyhow!("Characteristic has no CharacteristicTypes"))?;
        let values = item
            .child("CharacteristicValues")
            .ok_or_else(|| anyhow!("Characteristic has no CharacteristicValues"))?;
        let field = |parent: &XmlNode, tag: &str| parent.child_text(tag).unwrap_or("-1").to_owned();
        let filter_value = match types.child("TypesFilterValue") {
            Some(v) => decode_typed_value_xml(v, resolver)?,
            None => TypedValueIr::Undefined,
        };
        out.push(CharacteristicIr {
            types_from: types.attr("from").unwrap_or_default().to_owned(),
            key_field: field(types, "KeyField"),
            types_filter_field: field(types, "TypesFilterField"),
            types_filter_value: filter_value,
            data_path_field: field(types, "DataPathField"),
            multiple_values_use_field: field(types, "MultipleValuesUseField"),
            values_from: values.attr("from").unwrap_or_default().to_owned(),
            object_field: field(values, "ObjectField"),
            type_field: field(values, "TypeField"),
            value_field: field(values, "ValueField"),
            multiple_values_key_field: field(values, "MultipleValuesKeyField"),
            multiple_values_order_field: field(values, "MultipleValuesOrderField"),
        });
    }
    Ok(out)
}

pub fn write_characteristics_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    items: &[CharacteristicIr],
    resolver: &dyn RefResolver,
) -> Result<()> {
    if items.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return Ok(());
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    let char_indent = format!("{indent}\t");
    let group_indent = format!("{indent}\t\t");
    let field_indent = format!("{indent}\t\t\t");
    for item in items {
        out.push_str(&format!("{char_indent}<xr:Characteristic>\r\n"));
        out.push_str(&format!(
            "{group_indent}<xr:CharacteristicTypes from=\"{}\">\r\n",
            escape_xml(&item.types_from).replace('"', "&quot;")
        ));
        write_leaf(out, &field_indent, "xr:KeyField", &item.key_field);
        write_leaf(
            out,
            &field_indent,
            "xr:TypesFilterField",
            &item.types_filter_field,
        );
        write_typed_value_xml(
            out,
            &field_indent,
            "xr:TypesFilterValue",
            &item.types_filter_value,
            resolver,
        )?;
        write_leaf(
            out,
            &field_indent,
            "xr:DataPathField",
            &item.data_path_field,
        );
        write_leaf(
            out,
            &field_indent,
            "xr:MultipleValuesUseField",
            &item.multiple_values_use_field,
        );
        out.push_str(&format!("{group_indent}</xr:CharacteristicTypes>\r\n"));
        out.push_str(&format!(
            "{group_indent}<xr:CharacteristicValues from=\"{}\">\r\n",
            escape_xml(&item.values_from).replace('"', "&quot;")
        ));
        write_leaf(out, &field_indent, "xr:ObjectField", &item.object_field);
        write_leaf(out, &field_indent, "xr:TypeField", &item.type_field);
        write_leaf(out, &field_indent, "xr:ValueField", &item.value_field);
        write_leaf(
            out,
            &field_indent,
            "xr:MultipleValuesKeyField",
            &item.multiple_values_key_field,
        );
        write_leaf(
            out,
            &field_indent,
            "xr:MultipleValuesOrderField",
            &item.multiple_values_order_field,
        );
        out.push_str(&format!("{group_indent}</xr:CharacteristicValues>\r\n"));
        out.push_str(&format!("{char_indent}</xr:Characteristic>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
    Ok(())
}

// ---------------------------------------------------------------------------
// Small XML writing helpers
// ---------------------------------------------------------------------------

pub(crate) fn write_leaf(out: &mut String, indent: &str, tag: &str, text: &str) {
    if text.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
    } else {
        out.push_str(&format!("{indent}<{tag}>{}</{tag}>\r\n", escape_xml(text)));
    }
}

fn write_bool_leaf(out: &mut String, indent: &str, tag: &str, value: bool) {
    out.push_str(&format!(
        "{indent}<{tag}>{}</{tag}>\r\n",
        if value { "true" } else { "false" }
    ));
}

pub(crate) fn write_localized_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    pairs: &[(String, String)],
) {
    if pairs.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return;
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    for (lang, text) in pairs {
        out.push_str(&format!("{indent}\t<v8:item>\r\n"));
        let inner = format!("{indent}\t\t");
        write_leaf(out, &inner, "v8:lang", lang);
        write_leaf(out, &inner, "v8:content", text);
        out.push_str(&format!("{indent}\t</v8:item>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
}

// ---------------------------------------------------------------------------
// CommonAttribute.Content (Brace <-> Designer XML <-> EDT .mdo)
// ---------------------------------------------------------------------------

/// CommonAttribute and FunctionalOption omit items with absent metadata.
/// Conditional separation on a retained item is an ordinary reference.
pub(crate) fn content_target(uuid: &str, resolver: &dyn RefResolver) -> Result<Option<String>> {
    if uuid == NIL_UUID {
        return Ok(Some(String::new()));
    }
    if let Some(name) = resolver.name_of(uuid) {
        return Ok(Some(name.to_owned()));
    }
    if is_uuid(uuid) && resolver.absent_object(uuid) == Some(true) {
        return Ok(None);
    }
    if resolver.allow_raw_unresolved_db_refs() {
        return Ok(Some(uuid.to_owned()));
    }
    bail!("no name for uuid {uuid}{}", resolver.name_pass_diagnostic())
}

pub fn decode_common_attribute_content_brace(
    node: &Brace,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Vec<CommonAttributeContentItemIr>> {
    use ibcmd_format_schema::common_attribute::CONTENT_USE_VALUES;
    use ibcmd_schema::common_attribute as layout;
    let fields = as_list(node, label)?;
    let [tag, count, entries @ ..] = fields else {
        bail!("{label}: missing content header")
    };
    let count = usize::try_from(as_i64(count, label)?)?;
    let tag = as_i64(tag, label)?;
    let legacy_v1 = tag == layout::LEGACY_CONTENT_VERSION;
    let legacy_v2 = tag == layout::LEGACY_CONTENT_VERSION_2;
    if (tag != layout::CONTENT_VERSION && !legacy_v1 && !legacy_v2)
        || count.checked_mul(layout::CONTENT_ITEM_WIDTH) != Some(entries.len())
    {
        bail!("{label}: invalid CommonAttribute content header or count");
    }
    let mut out = Vec::with_capacity(count);
    for (idx, pair) in entries.chunks_exact(layout::CONTENT_ITEM_WIDTH).enumerate() {
        let meta_uuid = as_atom(&pair[0], label)?.trim().to_ascii_lowercase();
        let metadata = content_target(&meta_uuid, resolver)?;
        let usage = as_list(&pair[1], label)?;
        if usage.len() != layout::CONTENT_USE_FIELDS
            || as_i64(&usage[0], label)? != layout::CONTENT_USE_VERSION
        {
            bail!("{label}: invalid CommonAttribute content item {idx}");
        }
        let use_mode = decode_enum_wire(
            item(usage, layout::CONTENT_USE_SLOT, label)?,
            &CONTENT_USE_VALUES,
        )?
        .ok_or_else(|| anyhow!("{label}: content item {idx} missing use mode"))?;
        let cond_uuid = as_atom(item(usage, layout::CONTENT_CONDITION_SLOT, label)?, label)?;
        let Some(metadata) = metadata else {
            if !is_uuid(cond_uuid) {
                bail!("{label}: invalid conditional separation uuid");
            }
            continue;
        };
        let conditional_separation = resolve_name_or_raw(cond_uuid, resolver)?;
        out.push(CommonAttributeContentItemIr {
            metadata,
            use_mode,
            conditional_separation,
        });
    }
    Ok(out)
}

pub fn encode_common_attribute_content_brace(
    items: &[CommonAttributeContentItemIr],
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    use ibcmd_format_schema::common_attribute::CONTENT_USE_VALUES;
    use ibcmd_schema::common_attribute as layout;
    let mut out =
        Vec::with_capacity(layout::CONTENT_ITEMS_START + items.len() * layout::CONTENT_ITEM_WIDTH);
    out.push(Brace::num(layout::CONTENT_VERSION));
    out.push(Brace::num(items.len() as i64));
    for entry in items {
        let meta_uuid = resolve_uuid_or_explicit(&entry.metadata, resolver)?;
        let use_code = encode_enum_wire(&entry.use_mode, &CONTENT_USE_VALUES, label)?;
        let cond_uuid = if entry.conditional_separation.trim().is_empty() {
            NIL_UUID.to_owned()
        } else {
            resolve_uuid_or_explicit(&entry.conditional_separation, resolver)?
        };
        out.push(Brace::uuid(&meta_uuid));
        out.push(brace_list![
            Brace::num(layout::CONTENT_USE_VERSION),
            use_code,
            Brace::uuid(&cond_uuid),
        ]);
    }
    Ok(Brace::List(out))
}

pub fn decode_common_attribute_content_xml(
    node: &XmlNode,
) -> Result<Vec<CommonAttributeContentItemIr>> {
    let mut out = Vec::with_capacity(node.children.len());
    for entry in &node.children {
        if entry.local != "Item" {
            bail!("CommonAttribute.Content unexpected child <{}>", entry.local);
        }
        let metadata = entry
            .child_text("Metadata")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let use_mode = entry
            .child_text("Use")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Auto")
            .to_owned();
        let conditional_separation = entry
            .child_text("ConditionalSeparation")
            .unwrap_or_default()
            .trim()
            .to_owned();
        out.push(CommonAttributeContentItemIr {
            metadata,
            use_mode,
            conditional_separation,
        });
    }
    Ok(out)
}

pub fn write_common_attribute_content_xml(
    out: &mut String,
    indent: &str,
    tag: &str,
    items: &[CommonAttributeContentItemIr],
) {
    if items.is_empty() {
        out.push_str(&format!("{indent}<{tag}/>\r\n"));
        return;
    }
    out.push_str(&format!("{indent}<{tag}>\r\n"));
    let item_indent = format!("{indent}\t");
    let field_indent = format!("{indent}\t\t");
    for entry in items {
        out.push_str(&format!("{item_indent}<xr:Item>\r\n"));
        write_leaf(out, &field_indent, "xr:Metadata", &entry.metadata);
        write_leaf(out, &field_indent, "xr:Use", &entry.use_mode);
        write_leaf(
            out,
            &field_indent,
            "xr:ConditionalSeparation",
            &entry.conditional_separation,
        );
        out.push_str(&format!("{item_indent}</xr:Item>\r\n"));
    }
    out.push_str(&format!("{indent}</{tag}>\r\n"));
}

pub fn decode_common_attribute_content_item_edt(
    node: &XmlNode,
) -> Result<CommonAttributeContentItemIr> {
    let metadata = node
        .child_text("metadata")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let use_mode = node
        .child_text("use")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Auto")
        .to_owned();
    let conditional_separation = node
        .child_text("conditionalSeparation")
        .unwrap_or_default()
        .trim()
        .to_owned();
    Ok(CommonAttributeContentItemIr {
        metadata,
        use_mode,
        conditional_separation,
    })
}

// ---------------------------------------------------------------------------
// EDT .mdo codecs for TypedValue / ChoiceParameterLinks / ChoiceParameters / LinkByType
// ---------------------------------------------------------------------------

pub fn decode_typed_value_edt(node: &XmlNode, resolver: &dyn RefResolver) -> Result<TypedValueIr> {
    let mut xsi_type = node.attr("type");
    for (key, value) in &node.attrs {
        if let Some(prefix) = key.strip_suffix(":type") {
            if node.namespace_uri(prefix, &[]) != crate::xml_codec::standard_namespace("xsi") {
                bail!("EDT typed value: invalid namespace for {key}");
            }
            if xsi_type.replace(value.as_str()).is_some() {
                bail!("EDT typed value: duplicate xsi:type");
            }
        }
    }
    match xsi_type {
        None | Some("core:UndefinedValue") => Ok(TypedValueIr::Undefined),
        Some("core:StringValue") => Ok(TypedValueIr::String(
            node.child_text("value").unwrap_or_default().to_owned(),
        )),
        Some("core:BooleanValue") => match node.child_text("value").map(str::trim) {
            None | Some("false") => Ok(TypedValueIr::Bool(false)),
            Some("true") => Ok(TypedValueIr::Bool(true)),
            Some(other) => bail!("invalid EDT core:BooleanValue `{other}`"),
        },
        Some("core:NumberValue") => Ok(TypedValueIr::Decimal(
            node.child_text("value")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("0")
                .to_owned(),
        )),
        Some("core:DateValue") => Ok(TypedValueIr::DateTime(
            node.child_text("value")
                .unwrap_or_default()
                .trim()
                .to_owned(),
        )),
        Some("core:ReferenceValue") => bind_design_time_ref(
            node.child_text("value").unwrap_or_default().trim(),
            resolver,
        ),
        Some("core:MDObjectRefValue") => bind_metadata_ref(
            node.child_text("value").unwrap_or_default().trim(),
            resolver,
        ),
        Some("core:TypeDescriptionValue") => {
            let inner = node.child("value").unwrap_or(node);
            Ok(TypedValueIr::TypeDescription(
                crate::type_pattern::decode_edt(inner, resolver)?,
            ))
        }
        Some("form:AccountTypeValue") => Ok(TypedValueIr::AccountType(
            node.child_text("value")
                .map(str::trim)
                .unwrap_or("Active")
                .to_owned(),
        )),
        Some("core:FixedArrayValue") => {
            let mut items = Vec::new();
            for child in &node.children {
                if child.local == "values" {
                    items.push(decode_typed_value_edt(child, resolver)?);
                }
            }
            Ok(TypedValueIr::FixedArray(items))
        }
        Some(other) => bail!("unsupported EDT value xsi:type `{other}`"),
    }
}

pub fn decode_choice_parameter_link_edt(node: &XmlNode) -> Result<ChoiceParameterLinkIr> {
    let name = node.child_text("name").unwrap_or_default().to_owned();
    let data_path = node
        .child_text("field")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let value_change = node
        .child_text("changeMode")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Clear")
        .to_owned();
    Ok(ChoiceParameterLinkIr {
        name,
        data_path,
        value_change,
    })
}

pub fn decode_choice_parameter_edt(
    node: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<ChoiceParameterIr> {
    let name = node.child_text("name").unwrap_or_default().to_owned();
    let value = match node.child("value") {
        Some(v) => decode_typed_value_edt(v, resolver)?,
        None => TypedValueIr::Undefined,
    };
    Ok(ChoiceParameterIr { name, value })
}

pub fn decode_link_by_type_edt(node: &XmlNode) -> Result<Option<LinkByTypeIr>> {
    let Some(field) = node.child_text("field") else {
        return Ok(None);
    };
    let link_item = node
        .child_text("linkItem")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("0")
        .to_owned();
    Ok(Some(LinkByTypeIr {
        data_path: field.trim().to_owned(),
        link_item,
    }))
}

#[test]
fn accounting_dimension_markers_match_the_readable_range() {
    for prefix in ["ExtDimension", "ExtDimensionType"] {
        for suffix in ["0", "1", "3", "4", "-9223372036854775808"] {
            let name = format!("{prefix}{suffix}");
            assert_eq!(
                ext_dimension_segment("AccountingRegister", &name).is_some(),
                matches!(suffix, "1" | "3")
            );
        }
    }
}
