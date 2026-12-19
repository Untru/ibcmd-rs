//! `TypeDescription` values (`CommandParameterType`, `<Type>`, ...):
//! canonical `{"Pattern",...}` brace tree <-> Designer XML / EDT XML.
//!
//! The canonical pattern representation is the same one the metadata blob
//! stores: primitive tags `B`/`S`/`N`/`D`/`L`/`R` and `{"#",<type id>}` entries
//! sorted by type id. Generated type ids resolve through [`RefResolver`].

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::builtin_types::{builtin_type_id, builtin_type_qname};
use ibcmd_restructure::brace::Brace;
use ibcmd_restructure::brace_list;

use crate::ir::RefResolver;
use crate::xml_codec::XmlNode;

const BOOLEAN_KEY: &str = "5d800000-0000-0000-0000-000000000000";
const STRING_KEY: &str = "9c000000-0000-0000-0000-000000000000";
const DATE_KEY: &str = "aa000000-0000-0000-0000-000000000000";
const NUMBER_KEY: &str = "af000000-0000-0000-0000-000000000000";
const NULL_KEY: &str = "f0000000-0000-0000-0000-000000000000";
const BINARY_KEY: &str = "40000000-0000-0000-0000-000000000000";

/// A minimal XML element for a type description child.
#[derive(Clone, Debug)]
pub struct TypeNode {
    pub tag: &'static str,
    pub prefix: &'static str,
    pub text: String,
    pub children: Vec<TypeNode>,
}

impl TypeNode {
    fn leaf(prefix: &'static str, tag: &'static str, text: impl Into<String>) -> Self {
        Self {
            tag,
            prefix,
            text: text.into(),
            children: Vec::new(),
        }
    }

    fn branch(prefix: &'static str, tag: &'static str, children: Vec<TypeNode>) -> Self {
        Self {
            tag,
            prefix,
            text: String::new(),
            children,
        }
    }
}

pub fn is_empty_pattern(node: &Brace) -> bool {
    node.as_list()
        .is_some_and(|items| items.len() == 1 && items[0].as_str() == Some("Pattern"))
}

/// Whether a named type is a type set (a defined type, characteristic, any
/// reference, or every object of one family) rather than a single type.
pub fn is_type_set_name(name: &str) -> bool {
    let Some(local) = name.strip_prefix("cfg:") else {
        return false;
    };
    local.starts_with("DefinedType.")
        || local.starts_with("Characteristic.")
        || local == "AnyIBRef"
        || local == "ConstantValueManager"
        || (!local.contains('.')
            && (local.ends_with("Ref")
                || local.ends_with("Object")
                || local.ends_with("RecordSet"))
            && local != "ReportObject")
}

/// Whether a built-in reference type spells one of the platform reference
/// families (and therefore excludes strings for FillValue purposes).
pub fn is_builtin_reference_set_name(name: &str) -> bool {
    builtin_type_id(name)
        .and_then(builtin_type_qname)
        .is_some_and(|canonical| {
            FAMILY_TYPE_SET_ORDER.contains(&canonical)
                && (canonical == "cfg:AnyIBRef" || canonical.ends_with("Ref"))
        })
}

/// Canonicalizes a namespace-qualified Designer type QName using the
/// namespace binding retained on the XML node or its ancestors.
fn canonical_type_name(child: &XmlNode, parent: &XmlNode) -> Result<Option<String>> {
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

fn builtin_type_id_for_name(name: &str, resolver: &dyn RefResolver) -> Result<String> {
    if let Some(id) = builtin_type_id(name) {
        return Ok(id.to_owned());
    }
    if let Some(local) = name.strip_prefix("cfg:") {
        if let Some(id) = resolver.type_id_of(local) {
            return Ok(id.to_ascii_lowercase());
        }
        if let Some(id) = builtin_type_id(local) {
            return Ok(id.to_owned());
        }
    }
    if let Some(id) = resolver.type_id_of(name) {
        return Ok(id.to_ascii_lowercase());
    }
    bail!("unknown type {name}")
}

fn primitive_item_from_xml(name: &str) -> Option<&'static str> {
    match name {
        "xs:boolean" | "Boolean" => Some("B"),
        "xs:string" | "String" => Some("S"),
        "xs:decimal" | "Number" => Some("N"),
        "xs:dateTime" | "Date" => Some("D"),
        "v8:Null" | "Null" => Some("L"),
        "xs:base64Binary" | "v8:BinaryData" | "BinaryData" => Some("R"),
        _ => None,
    }
}

fn sort_key(tag: &str) -> String {
    match tag {
        "B" => BOOLEAN_KEY.to_owned(),
        "S" => STRING_KEY.to_owned(),
        "D" => DATE_KEY.to_owned(),
        "N" => NUMBER_KEY.to_owned(),
        "L" => NULL_KEY.to_owned(),
        "R" => BINARY_KEY.to_owned(),
        other => other.to_ascii_lowercase(),
    }
}

fn child_text(node: &XmlNode, tag: &str) -> Option<String> {
    node.children
        .iter()
        .find(|child| child.local == tag)
        .map(|child| child.text.trim().to_owned())
}

fn apply_qualifiers(
    keyed: &mut [(String, Brace)],
    num: Option<&XmlNode>,
    str_q: Option<&XmlNode>,
    date: Option<&XmlNode>,
    bin: Option<&XmlNode>,
    dialect: &str,
) -> Result<()> {
    let find = |keyed: &[(String, Brace)], key: &str| -> Option<usize> {
        keyed.iter().position(|(candidate, _)| candidate == key)
    };
    if let Some(q) = str_q {
        if let Some(pos) = find(keyed, STRING_KEY) {
            let length = match (
                dialect,
                child_text(q, "Length").or_else(|| child_text(q, "length")),
            ) {
                (_, Some(value)) => value
                    .parse::<i64>()
                    .map_err(|_| anyhow!("bad string length"))?,
                (_, None) => 0,
            };
            let allowed = child_text(q, "AllowedLength")
                .or_else(|| child_text(q, "fixed"))
                .unwrap_or_default();
            let fixed = matches!(allowed.as_str(), "Fixed" | "true");
            keyed[pos].1 = if length == 0 {
                brace_list![Brace::str("S")]
            } else {
                brace_list![
                    Brace::str("S"),
                    Brace::num(length),
                    Brace::num(if fixed { 0 } else { 1 })
                ]
            };
        } else if dialect != "Designer" {
            bail!("type {dialect} string qualifier without a string item");
        }
    }
    if let Some(q) = num {
        if let Some(pos) = find(keyed, NUMBER_KEY) {
            let digits = match (
                dialect,
                child_text(q, "Digits").or_else(|| child_text(q, "precision")),
            ) {
                (_, Some(value)) => value
                    .parse::<i64>()
                    .map_err(|_| anyhow!("bad number precision"))?,
                (_, None) => 0,
            };
            let fraction = match (
                dialect,
                child_text(q, "FractionDigits").or_else(|| child_text(q, "scale")),
            ) {
                (_, Some(value)) => value
                    .parse::<i64>()
                    .map_err(|_| anyhow!("bad number scale"))?,
                (_, None) => 0,
            };
            let sign = child_text(q, "AllowedSign")
                .or_else(|| child_text(q, "nonNegative"))
                .unwrap_or_default();
            let nonnegative = matches!(sign.as_str(), "Nonnegative" | "true");
            keyed[pos].1 = if digits == 0 && fraction == 0 && !nonnegative {
                brace_list![Brace::str("N")]
            } else {
                brace_list![
                    Brace::str("N"),
                    Brace::num(digits),
                    Brace::num(fraction),
                    Brace::flag(nonnegative)
                ]
            };
        } else if dialect != "Designer" {
            bail!("type {dialect} number qualifier without a number item");
        }
    }
    if let Some(q) = date {
        if let Some(pos) = find(keyed, DATE_KEY) {
            let fractions = child_text(q, "DateFractions")
                .or_else(|| child_text(q, "dateFractions"))
                .unwrap_or_else(|| "DateTime".to_owned());
            keyed[pos].1 = match fractions.as_str() {
                "Date" => brace_list![Brace::str("D"), Brace::str("D")],
                "Time" => brace_list![Brace::str("D"), Brace::str("T")],
                "DateTime" => brace_list![Brace::str("D")],
                other => bail!("unknown date fractions `{other}`"),
            };
        } else if dialect != "Designer" {
            bail!("type {dialect} date qualifier without a date item");
        }
    }
    if let Some(q) = bin {
        if let Some(pos) = find(keyed, BINARY_KEY) {
            let length = match (
                dialect,
                child_text(q, "Length").or_else(|| child_text(q, "length")),
            ) {
                (_, Some(value)) => value
                    .parse::<i64>()
                    .map_err(|_| anyhow!("bad binary length"))?,
                (_, None) => 0,
            };
            let allowed = child_text(q, "AllowedLength")
                .or_else(|| child_text(q, "fixed"))
                .unwrap_or_default();
            let fixed = matches!(allowed.as_str(), "Fixed" | "true");
            keyed[pos].1 = if length == 0 {
                brace_list![Brace::str("R")]
            } else {
                brace_list![
                    Brace::str("R"),
                    Brace::num(length),
                    Brace::num(if fixed { 0 } else { 1 })
                ]
            };
        } else if dialect != "Designer" {
            bail!("type {dialect} binary qualifier without a binary item");
        }
    }
    Ok(())
}

fn parse_type_node(node: &XmlNode, resolver: &dyn RefResolver, edt: bool) -> Result<Brace> {
    let mut keyed: Vec<(String, Brace)> = Vec::new();
    let mut num_q = None;
    let mut str_q = None;
    let mut date_q = None;
    let mut bin_q = None;
    for child in &node.children {
        let canonical = if !edt
            && ibcmd_schema::metadata_storage_facts::type_description_name_member(&child.local)
        {
            canonical_type_name(child, node)?
        } else {
            None
        };
        let text = canonical
            .as_deref()
            .map(str::trim)
            .unwrap_or_else(|| child.text.trim());
        match (edt, child.local.as_str()) {
            (false, "Type" | "TypeSet") => {
                if let Some(tag) = primitive_item_from_xml(text) {
                    keyed.push((sort_key(tag), brace_list![Brace::str(tag)]));
                    continue;
                }
                let is_set = child.local == "TypeSet";
                if is_set && text.starts_with("cfg:") {
                    // type-set host
                }
                let id = builtin_type_id_for_name(text, resolver)?;
                keyed.push((
                    id.to_ascii_lowercase(),
                    brace_list![Brace::str("#"), Brace::uuid(&id)],
                ));
            }
            (false, "TypeId") => {
                let id = text.to_ascii_lowercase();
                keyed.push((id.clone(), brace_list![Brace::str("#"), Brace::uuid(&id)]));
            }
            (true, "types") => {
                if let Some(tag) = primitive_item_from_xml(text) {
                    keyed.push((sort_key(tag), brace_list![Brace::str(tag)]));
                    continue;
                }
                let id = if text.len() == 36
                    && text.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                {
                    text.to_ascii_lowercase()
                } else if let Some(local) = text.strip_prefix("cfg:") {
                    builtin_type_id_for_name(local, resolver)?
                } else if builtin_type_id(text).is_some() {
                    builtin_type_id(text).unwrap().to_owned()
                } else if let Some(id) = resolver.type_id_of(text) {
                    id.to_ascii_lowercase()
                } else {
                    builtin_type_id(&format!("cfg:{text}"))
                        .map(str::to_owned)
                        .ok_or_else(|| anyhow!("unknown EDT type `{text}`"))?
                };
                keyed.push((
                    id.to_ascii_lowercase(),
                    brace_list![Brace::str("#"), Brace::uuid(&id)],
                ));
            }
            (_, "NumberQualifiers" | "numberQualifiers") => num_q = Some(child),
            (_, "StringQualifiers" | "stringQualifiers") => str_q = Some(child),
            (_, "DateQualifiers" | "dateQualifiers") => date_q = Some(child),
            (_, "BinaryDataQualifiers" | "binaryQualifiers") => bin_q = Some(child),
            _ => bail!("unexpected type child <{}>", child.local),
        }
    }
    apply_qualifiers(
        &mut keyed,
        num_q,
        str_q,
        date_q,
        bin_q,
        if edt { "EDT" } else { "Designer" },
    )?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.dedup();
    let mut items = vec![Brace::str("Pattern")];
    items.extend(keyed.into_iter().map(|(_, item)| item));
    Ok(Brace::List(items))
}

/// Designer XML `<CommandParameterType>` children -> canonical pattern.
pub fn decode_designer(node: &XmlNode, resolver: &dyn RefResolver) -> Result<Brace> {
    parse_type_node(node, resolver, false)
}

/// EDT `.mdo` `<commandParameterType>` children -> canonical pattern.
pub fn decode_edt(node: &XmlNode, resolver: &dyn RefResolver) -> Result<Brace> {
    parse_type_node(node, resolver, true)
}

/// A checked type carries its state per member. Qualifiers use the same
/// layout as in an ordinary EDT type description.
pub(crate) fn decode_edt_type_extension(
    node: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let mut description = node.clone();
    for member in &mut description.children {
        if member.local != "types" {
            continue;
        }
        let name = member.child_text("type").unwrap_or_default().trim();
        if name.is_empty()
            || member.child_text("state").map(str::trim) != Some("Checked")
            || member.children.len() != 2
            || !member.text.trim().is_empty()
        {
            bail!("expected a checked EDT typeExtension member");
        }
        member.text = name.to_owned();
        member.children.clear();
    }
    decode_edt(&description, resolver)
}

const FAMILY_TYPE_SET_ORDER: &[&str] = &[
    "cfg:AnyIBRef",
    "cfg:ExchangePlanRef",
    "cfg:BusinessProcessRoutePointRef",
    "cfg:BusinessProcessRef",
    "cfg:DocumentRef",
    "cfg:EnumRef",
    "cfg:ChartOfCalculationTypesRef",
    "cfg:TaskRef",
    "cfg:ChartOfCharacteristicTypesRef",
    "cfg:ChartOfAccountsRef",
    "cfg:CatalogRef",
    "cfg:BusinessProcessObject",
    "cfg:ChartOfCalculationTypesObject",
    "cfg:ChartOfAccountsObject",
    "cfg:ChartOfCharacteristicTypesObject",
    "cfg:ConstantValueManager",
    "cfg:ExchangePlanObject",
    "cfg:CatalogObject",
    "cfg:TaskObject",
    "cfg:DocumentObject",
    "cfg:InformationRegisterRecordSet",
    "cfg:AccountingRegisterRecordSet",
    "cfg:AccumulationRegisterRecordSet",
    "cfg:CalculationRegisterRecordSet",
    "cfg:SequenceRecordSet",
    "cfg:RecalculationRecordSet",
];

fn type_set_rank(name: &str) -> usize {
    FAMILY_TYPE_SET_ORDER
        .iter()
        .position(|candidate| *candidate == name)
        .map_or(0, |p| p + 1)
}

fn canonical_type_name_for_id(id: &str, resolver: &dyn RefResolver) -> Option<String> {
    if let Some(qname) = resolver.type_qname_of(id) {
        return Some(qname.to_owned());
    }
    if let Some(name) = builtin_type_qname(id) {
        return Some(name.to_owned());
    }
    resolver.type_name_of(id).map(|name| format!("cfg:{name}"))
}

type EncodedPatternItem<'a> = (String, Option<&'a [Brace]>);

fn encoded_items<'a>(
    pattern: &'a Brace,
    resolver: &dyn RefResolver,
) -> Result<Vec<EncodedPatternItem<'a>>> {
    let items = pattern
        .as_list()
        .ok_or_else(|| anyhow!("type pattern is not a list"))?;
    if items.first().and_then(Brace::as_str) != Some("Pattern") {
        bail!("not a type pattern");
    }
    let mut types = Vec::new();
    let mut sets = Vec::new();
    let mut unnamed = Vec::new();
    for entry in &items[1..] {
        let fields = entry
            .as_list()
            .ok_or_else(|| anyhow!("type pattern item is not a list"))?;
        let tag = fields
            .first()
            .and_then(Brace::as_str)
            .ok_or_else(|| anyhow!("type pattern item has no tag"))?;
        match tag {
            "B" => types.push(("Boolean".to_owned(), Some(fields))),
            "S" => types.push(("String".to_owned(), Some(fields))),
            "N" => types.push(("Number".to_owned(), Some(fields))),
            "D" => types.push(("Date".to_owned(), Some(fields))),
            "L" => types.push(("Null".to_owned(), None)),
            "R" => types.push(("BinaryData".to_owned(), Some(fields))),
            "#" => {
                let id = fields
                    .get(1)
                    .and_then(Brace::as_atom)
                    .ok_or_else(|| anyhow!("type pattern id missing"))?;
                if let Some(name) = canonical_type_name_for_id(id, resolver) {
                    if is_type_set_name(&name) {
                        sets.push((name, None));
                    } else {
                        types.push((name, None));
                    }
                } else {
                    unnamed.push((id.to_ascii_lowercase(), None));
                }
            }
            other => bail!("unknown type pattern tag `{other}`"),
        }
    }
    sets.sort_by_key(|(name, _)| type_set_rank(name));
    types.extend(sets);
    types.extend(unnamed);
    Ok(types)
}

fn designer_name(name: &str) -> Option<String> {
    name.contains(':').then(|| name.to_owned())
}

fn qualifier_children_designer(fields: Option<&[Brace]>, tag: &str) -> Result<Option<TypeNode>> {
    let Some(fields) = fields else {
        return Ok(None);
    };
    let atom = |i: usize| -> Result<i64> {
        fields
            .get(i)
            .and_then(Brace::as_atom)
            .ok_or_else(|| anyhow!("type qualifier missing member {i}"))?
            .parse::<i64>()
            .map_err(|_| anyhow!("type qualifier member {i} is not an integer"))
    };
    let node = match tag {
        "S" | "R" => {
            let (length, fixed) = if fields.len() >= 3 {
                (atom(1)?, atom(2)? == 0)
            } else {
                (0, false)
            };
            Some(TypeNode::branch(
                "v8",
                if tag == "S" {
                    "StringQualifiers"
                } else {
                    "BinaryDataQualifiers"
                },
                vec![
                    TypeNode::leaf("v8", "Length", length.to_string()),
                    TypeNode::leaf(
                        "v8",
                        "AllowedLength",
                        if fixed { "Fixed" } else { "Variable" },
                    ),
                ],
            ))
        }
        "N" => {
            let (digits, fraction, nonnegative) = if fields.len() >= 4 {
                (atom(1)?, atom(2)?, atom(3)? == 1)
            } else {
                (0, 0, false)
            };
            Some(TypeNode::branch(
                "v8",
                "NumberQualifiers",
                vec![
                    TypeNode::leaf("v8", "Digits", digits.to_string()),
                    TypeNode::leaf("v8", "FractionDigits", fraction.to_string()),
                    TypeNode::leaf(
                        "v8",
                        "AllowedSign",
                        if nonnegative { "Nonnegative" } else { "Any" },
                    ),
                ],
            ))
        }
        "D" => {
            let fractions = match fields.get(1).and_then(Brace::as_str) {
                Some("D") => "Date",
                Some("T") => "Time",
                _ => "DateTime",
            };
            Some(TypeNode::branch(
                "v8",
                "DateQualifiers",
                vec![TypeNode::leaf("v8", "DateFractions", fractions)],
            ))
        }
        _ => None,
    };
    Ok(node)
}

fn qualifier_children_edt(fields: Option<&[Brace]>, tag: &str) -> Result<Option<TypeNode>> {
    let Some(fields) = fields else {
        return Ok(None);
    };
    let atom = |i: usize| -> Result<i64> {
        fields
            .get(i)
            .and_then(Brace::as_atom)
            .ok_or_else(|| anyhow!("type qualifier missing member {i}"))?
            .parse::<i64>()
            .map_err(|_| anyhow!("type qualifier member {i} is not an integer"))
    };
    let node = match tag {
        "S" | "R" => {
            if fields.len() < 3 {
                return Ok(None);
            }
            let mut children = Vec::new();
            let length = atom(1)?;
            if length != 0 {
                children.push(TypeNode::leaf("", "length", length.to_string()));
            }
            if atom(2)? == 0 {
                children.push(TypeNode::leaf("", "fixed", "true"));
            }
            Some(TypeNode::branch(
                "",
                if tag == "S" {
                    "stringQualifiers"
                } else {
                    "binaryQualifiers"
                },
                children,
            ))
        }
        "N" => {
            if fields.len() < 4 {
                return Ok(None);
            }
            let mut children = Vec::new();
            let precision = atom(1)?;
            let scale = atom(2)?;
            if precision != 0 {
                children.push(TypeNode::leaf("", "precision", precision.to_string()));
            }
            if scale != 0 {
                children.push(TypeNode::leaf("", "scale", scale.to_string()));
            }
            if atom(3)? == 1 {
                children.push(TypeNode::leaf("", "nonNegative", "true"));
            }
            Some(TypeNode::branch("", "numberQualifiers", children))
        }
        "D" => {
            let fractions = match fields.get(1).and_then(Brace::as_str) {
                Some("D") => "Date",
                Some("T") => "Time",
                _ => "DateTime",
            };
            let children = if fractions == "DateTime" {
                Vec::new()
            } else {
                vec![TypeNode::leaf("", "dateFractions", fractions)]
            };
            Some(TypeNode::branch("", "dateQualifiers", children))
        }
        _ => None,
    };
    Ok(node)
}

/// Canonical pattern -> Designer XML `<CommandParameterType>` children.
pub fn encode_designer(pattern: &Brace, resolver: &dyn RefResolver) -> Result<Vec<TypeNode>> {
    let items = encoded_items(pattern, resolver)?;
    let mut out = Vec::new();
    let mut number_q = None;
    let mut string_q = None;
    let mut date_q = None;
    let mut binary_q = None;
    for (name, fields) in &items {
        if let Some(qname) = designer_name(name) {
            let is_set = is_type_set_name(name);
            out.push(TypeNode::leaf(
                "v8",
                if is_set { "TypeSet" } else { "Type" },
                qname,
            ));
            let _ = fields;
            continue;
        }
        let (tag, qname) = match name.as_str() {
            "Boolean" => ("B", "xs:boolean"),
            "String" => ("S", "xs:string"),
            "Number" => ("N", "xs:decimal"),
            "Date" => ("D", "xs:dateTime"),
            "Null" => ("L", "v8:Null"),
            "BinaryData" => ("R", "xs:base64Binary"),
            _ => {
                out.push(TypeNode::leaf("v8", "TypeId", name.clone()));
                continue;
            }
        };
        out.push(TypeNode::leaf("v8", "Type", qname));
        if let Some(q) = qualifier_children_designer(*fields, tag)? {
            match tag {
                "S" => string_q = Some(q),
                "N" => number_q = Some(q),
                "D" => date_q = Some(q),
                "R" => binary_q = Some(q),
                _ => {}
            }
        }
    }
    out.extend(number_q);
    out.extend(string_q);
    out.extend(date_q);
    out.extend(binary_q);
    Ok(out)
}

/// Canonical pattern -> EDT `.mdo` `<commandParameterType>` children.
pub fn encode_edt(pattern: &Brace, resolver: &dyn RefResolver) -> Result<Vec<TypeNode>> {
    let items = encoded_items(pattern, resolver)?;
    let mut out = Vec::new();
    let mut number_q = None;
    let mut string_q = None;
    let mut date_q = None;
    let mut binary_q = None;
    for (name, fields) in &items {
        let text = if let Some(name) = name.strip_prefix("cfg:") {
            name.to_owned()
        } else if let Some(name) = name.strip_prefix("v8:") {
            name.to_owned()
        } else {
            name.clone()
        };
        out.push(TypeNode::leaf("", "types", text));
        let tag = match name.as_str() {
            "Boolean" => "B",
            "String" => "S",
            "Number" => "N",
            "Date" => "D",
            "Null" => "L",
            "BinaryData" => "R",
            _ => "#",
        };
        if let Some(q) = qualifier_children_edt(*fields, tag)? {
            match tag {
                "S" => string_q = Some(q),
                "N" => number_q = Some(q),
                "D" => date_q = Some(q),
                "R" => binary_q = Some(q),
                _ => {}
            }
        }
    }
    out.extend(number_q);
    out.extend(string_q);
    out.extend(date_q);
    out.extend(binary_q);
    Ok(out)
}

pub(crate) fn encode_edt_type_extension(
    pattern: &Brace,
    resolver: &dyn RefResolver,
) -> Result<Vec<TypeNode>> {
    let mut nodes = encode_edt(pattern, resolver)?;
    for member in &mut nodes {
        if member.tag == "types" {
            member.children = vec![
                TypeNode::leaf("", "state", "Checked"),
                TypeNode::leaf("", "type", std::mem::take(&mut member.text)),
            ];
        }
    }
    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::MapResolver;
    use ibcmd_restructure::brace::parse_row;

    fn xml_from_type_nodes(nodes: &[TypeNode]) -> XmlNode {
        fn convert(node: &TypeNode) -> XmlNode {
            XmlNode {
                local: node.tag.to_owned(),
                prefix: node.prefix.to_owned(),
                attrs: Vec::new(),
                text: node.text.clone(),
                children: node.children.iter().map(convert).collect(),
                namespaces: Vec::new(),
                type_name_namespace: None,
            }
        }
        XmlNode {
            local: "Type".to_owned(),
            prefix: String::new(),
            attrs: Vec::new(),
            text: String::new(),
            children: nodes.iter().map(convert).collect(),
            namespaces: Vec::new(),
            type_name_namespace: None,
        }
    }

    #[test]
    fn unqualified_primitives_emit_default_designer_qualifiers_and_roundtrip() {
        let resolver = MapResolver::default();
        let pattern = parse_row(br#"{"Pattern",{"R"},{"S"},{"N"}}"#).unwrap();
        let nodes = encode_designer(&pattern, &resolver).unwrap();

        let number_q = nodes
            .iter()
            .find(|n| n.tag == "NumberQualifiers")
            .expect("NumberQualifiers must be emitted for unqualified Number");
        assert_eq!(number_q.children[0].text, "0");
        assert_eq!(number_q.children[1].text, "0");
        assert_eq!(number_q.children[2].text, "Any");

        let string_q = nodes
            .iter()
            .find(|n| n.tag == "StringQualifiers")
            .expect("StringQualifiers must be emitted for unqualified String");
        assert_eq!(string_q.children[0].text, "0");
        assert_eq!(string_q.children[1].text, "Variable");

        let binary_q = nodes
            .iter()
            .find(|n| n.tag == "BinaryDataQualifiers")
            .expect("BinaryDataQualifiers must be emitted for unqualified BinaryData");
        assert_eq!(binary_q.children[0].text, "0");
        assert_eq!(binary_q.children[1].text, "Variable");

        let decoded = decode_designer(&xml_from_type_nodes(&nodes), &resolver).unwrap();
        assert_eq!(decoded, pattern);
    }

    #[test]
    fn non_cfg_builtin_qnames_emit_type_not_type_id_and_roundtrip() {
        let resolver = MapResolver::default();
        let color_id = builtin_type_id("v8ui:Color").expect("v8ui:Color id");
        let account_type_id = builtin_type_id("ent:AccountType").expect("ent:AccountType id");
        let raw = format!(r##"{{"Pattern",{{"#",{color_id}}},{{"#",{account_type_id}}}}}"##);
        let pattern = parse_row(raw.as_bytes()).unwrap();
        let nodes = encode_designer(&pattern, &resolver).unwrap();

        assert!(
            nodes
                .iter()
                .any(|n| n.tag == "Type" && n.text == "v8ui:Color"),
            "v8ui:Color must emit <v8:Type>, got {nodes:?}"
        );
        assert!(
            nodes
                .iter()
                .any(|n| n.tag == "Type" && n.text == "ent:AccountType"),
            "ent:AccountType must emit <v8:Type>, got {nodes:?}"
        );
        assert!(
            nodes.iter().all(|n| n.tag != "TypeId"),
            "known builtin QNames must not emit <v8:TypeId>: {nodes:?}"
        );

        let decoded = decode_designer(&xml_from_type_nodes(&nodes), &resolver).unwrap();
        let expected = parse_row(
            format!(
                r##"{{"Pattern",{{"#",{}}},{{"#",{}}}}}"##,
                color_id.min(account_type_id),
                color_id.max(account_type_id)
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(decoded, expected);
    }
}
