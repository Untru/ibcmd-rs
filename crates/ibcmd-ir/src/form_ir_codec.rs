//! Unified 4-layer managed-form IR (`FormDocumentIr` / `FormNodeIr`) and
//! schema-driven bidirectional codecs powered exclusively by
//! [`ibcmd_form_schema::oracle_schema`] (`#1622` Phase 1).
//!
//! Architecture:
//! 1. **Domain IR (`FormDocumentIr`, `FormNodeIr`)**: separates control identity,
//!    typed properties, `DataPath` resolution state (`~` unresolved marker),
//!    extension event interceptors (`Before`/`After`/`Override`/`ChangeAndValidate`),
//!    and optional recursive `BaseForm` snapshots.
//! 2. **Declarative brace codec**: reads and writes `.0` brace trees purely via
//!    [`oracle_schema::PropertySchema`] and per-tier [`oracle_schema::TierPropertySpec`]
//!    — zero hardcoded slot indices in codec code.
//! 3. **Declarative Designer XML projector**: reads and writes `Form.xml` using
//!    canonical tag ordering, automatic default omission, and platform-tier gating.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use anyhow::{Result, anyhow, bail};
use ibcmd_form_schema::oracle_schema::{
    self, FormPlatformTier, PropertySchema, PropertyValueKind, SlotAccess, TierPropertySpec,
};
use ibcmd_restructure::brace::{self, Brace};
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

const FORM_XML_HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;
const FORM_NS_ATTRS: &str = concat!(
    r#"xmlns="http://v8.1c.ru/8.3/xcf/logform" "#,
    r#"xmlns:app="http://v8.1c.ru/8.2/managed-application/core" "#,
    r#"xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" "#,
    r#"xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core" "#,
    r#"xmlns:dcssch="http://v8.1c.ru/8.1/data-composition-system/schema" "#,
    r#"xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" "#,
    r#"xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" "#,
    r#"xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" "#,
    r#"xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" "#,
    r#"xmlns:style="http://v8.1c.ru/8.1/data/ui/style" "#,
    r#"xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" "#,
    r#"xmlns:v8="http://v8.1c.ru/8.1/data/core" "#,
    r#"xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" "#,
    r#"xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" "#,
    r#"xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" "#,
    r#"xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" "#,
    r#"xmlns:xs="http://www.w3.org/2001/XMLSchema" "#,
    r#"xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#,
);

// ---------------------------------------------------------------------------
// 1. Canonical Managed-Form Domain IR
// ---------------------------------------------------------------------------

/// `DataPath` binding preserving the distinction between metadata-resolved
/// symbolic paths and unresolved `~`-prefixed bindings (e.g. `~List.Product`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormDataPathIr {
    Resolved(String),
    Unresolved(String),
}

impl FormDataPathIr {
    #[must_use]
    pub fn from_xml(raw: &str) -> Self {
        if raw.starts_with('~') {
            Self::Unresolved(raw.to_owned())
        } else {
            Self::Resolved(raw.to_owned())
        }
    }

    #[must_use]
    pub fn as_xml(&self) -> &str {
        match self {
            Self::Resolved(s) | Self::Unresolved(s) => s,
        }
    }

    #[must_use]
    pub const fn is_unresolved(&self) -> bool {
        matches!(self, Self::Unresolved(_))
    }
}

/// Extension event interceptor call type (wire codes `0..=3` in event trailers).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormEventCallType {
    #[default]
    Base,
    Before,
    After,
    Override,
    ChangeAndValidate,
}

impl FormEventCallType {
    #[must_use]
    pub fn from_xml_attr(value: &str) -> Option<Self> {
        match value {
            "Before" => Some(Self::Before),
            "After" => Some(Self::After),
            "Override" => Some(Self::Override),
            "ChangeAndValidate" => Some(Self::ChangeAndValidate),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_xml_attr(self) -> Option<&'static str> {
        match self {
            Self::Base => None,
            Self::Before => Some("Before"),
            Self::After => Some("After"),
            Self::Override => Some("Override"),
            Self::ChangeAndValidate => Some("ChangeAndValidate"),
        }
    }

    #[must_use]
    pub const fn from_wire_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Before),
            1 => Some(Self::After),
            2 => Some(Self::Override),
            3 => Some(Self::ChangeAndValidate),
            _ => None,
        }
    }

    #[must_use]
    pub const fn wire_code(self) -> Option<u8> {
        match self {
            Self::Base => None,
            Self::Before => Some(0),
            Self::After => Some(1),
            Self::Override => Some(2),
            Self::ChangeAndValidate => Some(3),
        }
    }
}

/// One event handler binding on a form root or control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormEventBindingIr {
    pub event: String,
    pub handler: String,
    pub call_type: FormEventCallType,
}

/// Typed property value stored on a [`FormNodeIr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormPropertyValue {
    Bool(bool),
    Int(i64),
    Float(String),
    Str(String),
    Enum(String),
    LocalizedText(Vec<(String, String)>),
}

impl FormPropertyValue {
    /// Spell a scalar property value as Designer XML text.
    #[must_use]
    pub fn as_xml_scalar(&self) -> Option<Cow<'_, str>> {
        match self {
            Self::Bool(b) => Some(Cow::Borrowed(if *b { "true" } else { "false" })),
            Self::Int(n) => Some(Cow::Owned(n.to_string())),
            Self::Float(s) | Self::Str(s) | Self::Enum(s) => Some(Cow::Borrowed(s)),
            Self::LocalizedText(_) => None,
        }
    }

    fn parse_scalar(kind: PropertyValueKind, raw: &str) -> Result<Self> {
        match kind {
            PropertyValueKind::Bool => match raw.trim() {
                "true" => Ok(Self::Bool(true)),
                "false" => Ok(Self::Bool(false)),
                other => bail!("invalid boolean value `{other}`"),
            },
            PropertyValueKind::Int => {
                let n = raw
                    .trim()
                    .parse::<i64>()
                    .map_err(|e| anyhow!("invalid integer `{raw}`: {e}"))?;
                Ok(Self::Int(n))
            }
            PropertyValueKind::Float => Ok(Self::Float(raw.trim().to_owned())),
            PropertyValueKind::Str => Ok(Self::Str(raw.to_owned())),
            PropertyValueKind::Enum => Ok(Self::Enum(raw.trim().to_owned())),
            other => bail!("expected scalar property kind, got {other:?}"),
        }
    }
}

/// Canonical IR node for either the `<Form>` root or any nested control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormNodeIr {
    pub xml_tag: String,
    pub name: String,
    pub id: Option<i64>,
    pub data_path: Option<FormDataPathIr>,
    pub properties: BTreeMap<String, FormPropertyValue>,
    pub events: Vec<FormEventBindingIr>,
    pub extra_props: BTreeMap<u32, String>,
    pub children: Vec<FormNodeIr>,
}

impl FormNodeIr {
    #[must_use]
    pub fn new(xml_tag: impl Into<String>, name: impl Into<String>, id: Option<i64>) -> Self {
        Self {
            xml_tag: xml_tag.into(),
            name: name.into(),
            id,
            data_path: None,
            properties: BTreeMap::new(),
            events: Vec::new(),
            extra_props: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub fn set_property(&mut self, xml_tag: impl Into<String>, value: FormPropertyValue) {
        self.properties.insert(xml_tag.into(), value);
    }
}

/// Complete managed-form IR document, including optional recursive `<BaseForm>`
/// for adopted extension forms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormDocumentIr {
    pub tier: FormPlatformTier,
    pub root: FormNodeIr,
    pub base_form: Option<Box<FormDocumentIr>>,
}

impl FormDocumentIr {
    #[must_use]
    pub fn new(tier: FormPlatformTier) -> Self {
        Self {
            tier,
            root: FormNodeIr::new("Form", "", None),
            base_form: None,
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Declarative Versioned Brace AST Codec (0 hardcoded slot numbers)
// ---------------------------------------------------------------------------

fn brace_at_mut<'a>(root: &'a mut Brace, path: &[usize]) -> Option<&'a mut Brace> {
    let mut cur = root;
    for &idx in path {
        cur = cur.as_list_mut()?.get_mut(idx)?;
    }
    Some(cur)
}

fn brace_token_text(node: &Brace) -> Option<String> {
    match node {
        Brace::Atom(s) => Some(s.clone()),
        Brace::Str(s) => Some(format!("\"{}\"", s.replace('"', "\"\""))),
        Brace::List(_) => None,
    }
}

fn decode_localized_brace(node: &Brace) -> Option<Vec<(String, String)>> {
    // 1C LocalWString brace shape: `{1, "en", "Text", ...}` or `{0}` / `{1, 0}` when empty.
    let items = node.as_list()?;
    if items.len() < 3 {
        return Some(Vec::new());
    }
    let mut pairs = Vec::new();
    let mut idx = 1;
    while idx + 1 < items.len() {
        let Some(lang) = items[idx].as_str() else {
            break;
        };
        let Some(text) = items[idx + 1].as_str() else {
            break;
        };
        pairs.push((lang.to_owned(), text.to_owned()));
        idx += 2;
    }
    Some(pairs)
}

fn encode_localized_brace(entries: &[(String, String)]) -> Brace {
    if entries.is_empty() {
        return Brace::list(vec![Brace::num(0)]);
    }
    let mut items = Vec::with_capacity(1 + entries.len() * 2);
    items.push(Brace::num(1));
    for (lang, text) in entries {
        items.push(Brace::str(lang.clone()));
        items.push(Brace::str(text.clone()));
    }
    Brace::list(items)
}

fn parse_wire_token(token: &str) -> Brace {
    let trimmed = token.trim();
    if trimmed.starts_with('{')
        && let Ok(parsed) = brace::parse_row(trimmed.as_bytes())
    {
        return parsed;
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        return Brace::str(inner.replace("\"\"", "\""));
    }
    Brace::atom(trimmed)
}

fn matches_control_wire(brace_node: &Brace, spec: &TierPropertySpec) -> bool {
    if spec.control_wire.is_empty() {
        return false;
    }
    spec.control_wire.iter().all(|(path, expected)| {
        brace_node
            .at(path)
            .and_then(brace_token_text)
            .is_some_and(|actual| actual == *expected)
    })
}

fn decode_property_from_brace(
    prop: &PropertySchema,
    spec: &TierPropertySpec,
    brace_node: &Brace,
) -> Option<FormPropertyValue> {
    if matches_control_wire(brace_node, spec) {
        return None;
    }

    match prop.value_kind {
        PropertyValueKind::Bool | PropertyValueKind::Enum => {
            // Exact multi-path or single-path match against measured wire mappings
            for mapping in spec.wire_mappings {
                if !mapping.wire_values.is_empty()
                    && mapping.wire_values.iter().all(|(path, expected)| {
                        brace_node
                            .at(path)
                            .and_then(brace_token_text)
                            .is_some_and(|actual| actual == *expected)
                    })
                {
                    return FormPropertyValue::parse_scalar(prop.value_kind, mapping.xml_value)
                        .ok();
                }
            }
            None
        }
        PropertyValueKind::Int | PropertyValueKind::Float => {
            let SlotAccess::Path(path) = spec.slot_access else {
                return None;
            };
            let atom = brace_node.at(path)?.as_atom()?;
            FormPropertyValue::parse_scalar(prop.value_kind, atom).ok()
        }
        PropertyValueKind::Str => {
            let SlotAccess::Path(path) = spec.slot_access else {
                return None;
            };
            let text = brace_node.at(path)?.as_str()?;
            if text.is_empty() {
                return None;
            }
            Some(FormPropertyValue::Str(text.to_owned()))
        }
        PropertyValueKind::LocalizedText => {
            // For LocalizedText, oracle records either `[..., 0]` (count slot) or `[...]`
            let path = match spec.slot_access {
                SlotAccess::Path(p) | SlotAccess::ExpandedList { path: p, .. } => p,
                SlotAccess::MultiPath([first, ..]) => first,
                SlotAccess::MultiPath([]) => return None,
            };
            let parent_path =
                if path.len() > 1 && brace_node.at(path).and_then(Brace::as_list).is_none() {
                    &path[..path.len() - 1]
                } else {
                    path
                };
            let list_node = brace_node.at(parent_path)?;
            let pairs = decode_localized_brace(list_node)?;
            if pairs.is_empty() {
                return None;
            }
            Some(FormPropertyValue::LocalizedText(pairs))
        }
        // Color, Font, Border, Picture remain delegated to structured codecs in Phase 2
        PropertyValueKind::Color
        | PropertyValueKind::Font
        | PropertyValueKind::Border
        | PropertyValueKind::Picture => None,
    }
}

/// Decode all oracle-declared non-default properties of `xml_tag` from its
/// stored `.0` [`Brace`] node at `tier` using zero hardcoded slot numbers.
pub fn decode_node_properties_from_brace(
    xml_tag: &str,
    brace_node: &Brace,
    tier: FormPlatformTier,
) -> Result<BTreeMap<String, FormPropertyValue>> {
    if oracle_schema::control_kind_schema(xml_tag).is_none() {
        bail!("unknown managed-form control kind `{xml_tag}`");
    }
    let mut out = BTreeMap::new();
    for prop in oracle_schema::properties_for_element(xml_tag, tier) {
        let Some(spec) = prop.spec_for(tier) else {
            continue;
        };
        if let Some(val) = decode_property_from_brace(prop, spec, brace_node) {
            out.insert(prop.xml_tag.to_owned(), val);
        }
    }
    Ok(out)
}

/// Apply all schema-declared properties of `node` onto a mutable `.0` [`Brace`]
/// record at `tier`. Returns the count of properties written.
///
/// Properties unavailable in `tier` are skipped when `strict_tier` is `false`
/// (enabling safe down-conversion such as `8.5.1 -> 8.3.27`), or rejected when
/// `strict_tier` is `true`.
pub fn apply_node_properties_to_brace(
    node: &FormNodeIr,
    brace_node: &mut Brace,
    tier: FormPlatformTier,
    strict_tier: bool,
) -> Result<usize> {
    let mut written = 0usize;
    for (prop_tag, value) in &node.properties {
        let Some(prop) = oracle_schema::property_by_xml_tag(&node.xml_tag, prop_tag, tier) else {
            if strict_tier {
                bail!(
                    "property `{}` on `<{}>` is not available in tier {:?}",
                    prop_tag,
                    node.xml_tag,
                    tier
                );
            }
            continue;
        };
        let Some(spec) = prop.spec_for(tier) else {
            continue;
        };

        match (prop.value_kind, value) {
            (PropertyValueKind::Bool | PropertyValueKind::Enum, _) => {
                let scalar = value.as_xml_scalar().ok_or_else(|| {
                    anyhow!(
                        "property `{}` on `<{}>` requires scalar value",
                        prop_tag,
                        node.xml_tag
                    )
                })?;
                let pairs = spec.wire_for_xml(scalar.as_ref()).ok_or_else(|| {
                    anyhow!(
                        "unmapped value `{}` for `{}` on `<{}>` in {:?}",
                        scalar,
                        prop_tag,
                        node.xml_tag,
                        tier
                    )
                })?;
                for (path, token) in pairs {
                    let slot = brace_at_mut(brace_node, path).ok_or_else(|| {
                        anyhow!(
                            "slot path {:?} out of range for `{}` on `<{}>`",
                            path,
                            prop_tag,
                            node.xml_tag
                        )
                    })?;
                    *slot = parse_wire_token(token);
                }
                written += 1;
            }
            (PropertyValueKind::Int, FormPropertyValue::Int(n)) => {
                if let SlotAccess::Path(path) = spec.slot_access {
                    let slot = brace_at_mut(brace_node, path).ok_or_else(|| {
                        anyhow!("slot path {:?} out of range for `{}`", path, prop_tag)
                    })?;
                    *slot = Brace::num(*n);
                    written += 1;
                }
            }
            (PropertyValueKind::Float, FormPropertyValue::Float(s)) => {
                if let SlotAccess::Path(path) = spec.slot_access {
                    let slot = brace_at_mut(brace_node, path).ok_or_else(|| {
                        anyhow!("slot path {:?} out of range for `{}`", path, prop_tag)
                    })?;
                    *slot = Brace::atom(s);
                    written += 1;
                }
            }
            (PropertyValueKind::Str, FormPropertyValue::Str(s)) => {
                if let SlotAccess::Path(path) = spec.slot_access {
                    let slot = brace_at_mut(brace_node, path).ok_or_else(|| {
                        anyhow!("slot path {:?} out of range for `{}`", path, prop_tag)
                    })?;
                    *slot = Brace::str(s.clone());
                    written += 1;
                }
            }
            (PropertyValueKind::LocalizedText, FormPropertyValue::LocalizedText(entries)) => {
                let path = match spec.slot_access {
                    SlotAccess::Path(p) | SlotAccess::ExpandedList { path: p, .. } => p,
                    SlotAccess::MultiPath([first, ..]) => first,
                    SlotAccess::MultiPath([]) => continue,
                };
                let parent_path =
                    if path.len() > 1 && brace_node.at(path).and_then(Brace::as_list).is_none() {
                        &path[..path.len() - 1]
                    } else {
                        path
                    };
                if let Some(slot) = brace_at_mut(brace_node, parent_path) {
                    *slot = encode_localized_brace(entries);
                    written += 1;
                }
            }
            _ => {
                if strict_tier {
                    bail!(
                        "value {value:?} does not match {:?} for `{}` on `<{}>`",
                        prop.value_kind,
                        prop_tag,
                        node.xml_tag
                    );
                }
            }
        }
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// 3. Declarative Designer XML Codec (Canonical Order + Defaults + Tier Gate)
// ---------------------------------------------------------------------------

fn local_name(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes);
    match raw.rsplit_once(':') {
        Some((_, local)) => local.to_owned(),
        None => raw.into_owned(),
    }
}

fn attr_value(ev: &BytesStart<'_>, name: &str) -> Option<String> {
    for attr in ev.attributes().flatten() {
        if local_name(attr.key.as_ref()) == name {
            return attr.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

fn read_text_until_end(reader: &mut Reader<&[u8]>, end_local: &str) -> Result<String> {
    let mut text = String::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event()? {
            Event::Start(_) => depth += 1,
            Event::Text(t) if depth == 0 => text.push_str(&t.decode()?),
            Event::CData(c) if depth == 0 => {
                text.push_str(&String::from_utf8_lossy(c.as_ref()));
            }
            Event::End(e) => {
                if depth == 0 && local_name(e.name().as_ref()) == end_local {
                    break;
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => bail!("unexpected EOF while reading <{end_local}>"),
            _ => {}
        }
    }
    Ok(text)
}

fn read_localized_text(
    reader: &mut Reader<&[u8]>,
    end_local: &str,
) -> Result<Vec<(String, String)>> {
    let mut entries = Vec::new();
    let mut cur_lang = String::new();
    let mut cur_content = String::new();
    let mut in_item = false;
    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                let tag = local_name(e.name().as_ref());
                match tag.as_str() {
                    "item" => {
                        in_item = true;
                        cur_lang.clear();
                        cur_content.clear();
                    }
                    "lang" if in_item => {
                        cur_lang = read_text_until_end(reader, "lang")?;
                    }
                    "content" if in_item => {
                        cur_content = read_text_until_end(reader, "content")?;
                    }
                    other => {
                        let _ = read_text_until_end(reader, other)?;
                    }
                }
            }
            Event::End(e) => {
                let tag = local_name(e.name().as_ref());
                if tag == "item" && in_item {
                    entries.push((cur_lang.clone(), cur_content.clone()));
                    in_item = false;
                } else if tag == end_local {
                    break;
                }
            }
            Event::Eof => bail!("unexpected EOF while reading localized <{end_local}>"),
            _ => {}
        }
    }
    Ok(entries)
}

fn read_events_block(reader: &mut Reader<&[u8]>) -> Result<Vec<FormEventBindingIr>> {
    let mut events = Vec::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                let tag = local_name(e.name().as_ref());
                if tag == "Event" {
                    let ev_name = attr_value(&e, "name").unwrap_or_default();
                    let call_type = attr_value(&e, "callType")
                        .and_then(|v| FormEventCallType::from_xml_attr(&v))
                        .unwrap_or(FormEventCallType::Base);
                    let handler = read_text_until_end(reader, "Event")?;
                    events.push(FormEventBindingIr {
                        event: ev_name,
                        handler,
                        call_type,
                    });
                } else {
                    let _ = read_text_until_end(reader, &tag)?;
                }
            }
            Event::End(e) if local_name(e.name().as_ref()) == "Events" => break,
            Event::Eof => bail!("unexpected EOF in <Events>"),
            _ => {}
        }
    }
    Ok(events)
}

fn decode_xml_node(
    reader: &mut Reader<&[u8]>,
    xml_tag: &str,
    name: String,
    id: Option<i64>,
    tier: FormPlatformTier,
    is_root: bool,
) -> Result<(FormNodeIr, Option<Box<FormDocumentIr>>)> {
    let mut node = FormNodeIr::new(xml_tag, name, id);
    let mut base_form: Option<Box<FormDocumentIr>> = None;

    loop {
        match reader.read_event()? {
            Event::Empty(e) => {
                let tag = local_name(e.name().as_ref());
                if is_root && tag == "BaseForm" {
                    base_form = Some(Box::new(FormDocumentIr::new(tier)));
                } else if oracle_schema::control_kind_schema(&tag).is_some() && tag != "Form" {
                    let cname = attr_value(&e, "name").unwrap_or_default();
                    let cid = attr_value(&e, "id").and_then(|v| v.parse::<i64>().ok());
                    node.children.push(FormNodeIr::new(tag, cname, cid));
                }
            }
            Event::Start(e) => {
                let tag = local_name(e.name().as_ref());
                if is_root && tag == "BaseForm" {
                    let (bf_root, _) =
                        decode_xml_node(reader, "Form", String::new(), None, tier, false)?;
                    let mut bf_doc = FormDocumentIr::new(tier);
                    bf_doc.root = bf_root;
                    base_form = Some(Box::new(bf_doc));
                    continue;
                }
                if tag == "ChildItems" {
                    decode_child_items(reader, &mut node.children, tier)?;
                    continue;
                }
                if tag == "Events" {
                    node.events = read_events_block(reader)?;
                    continue;
                }
                if tag == "DataPath" {
                    let raw = read_text_until_end(reader, "DataPath")?;
                    node.data_path = Some(FormDataPathIr::from_xml(raw.trim()));
                    continue;
                }
                if let Some(prop) = oracle_schema::property_by_xml_tag(xml_tag, &tag, tier) {
                    match prop.value_kind {
                        PropertyValueKind::Bool
                        | PropertyValueKind::Int
                        | PropertyValueKind::Float
                        | PropertyValueKind::Str
                        | PropertyValueKind::Enum => {
                            let raw = read_text_until_end(reader, &tag)?;
                            if let Ok(val) = FormPropertyValue::parse_scalar(prop.value_kind, &raw)
                            {
                                node.set_property(tag, val);
                            }
                        }
                        PropertyValueKind::LocalizedText => {
                            let entries = read_localized_text(reader, &tag)?;
                            if !entries.is_empty() {
                                node.set_property(tag, FormPropertyValue::LocalizedText(entries));
                            }
                        }
                        _ => {
                            let _ = read_text_until_end(reader, &tag)?;
                        }
                    }
                    continue;
                }
                // Skip unmodeled structural sections (`Attributes`, `Commands`, `AutoCommandBar`, etc.)
                let _ = read_text_until_end(reader, &tag)?;
            }
            Event::End(e)
                if local_name(e.name().as_ref()) == xml_tag
                    || (is_root && local_name(e.name().as_ref()) == "BaseForm") =>
            {
                break;
            }
            Event::Eof => break,
            _ => {}
        }
    }

    Ok((node, base_form))
}

fn decode_child_items(
    reader: &mut Reader<&[u8]>,
    out: &mut Vec<FormNodeIr>,
    tier: FormPlatformTier,
) -> Result<()> {
    loop {
        match reader.read_event()? {
            Event::Empty(e) => {
                let tag = local_name(e.name().as_ref());
                let name = attr_value(&e, "name").unwrap_or_default();
                let id = attr_value(&e, "id").and_then(|v| v.parse::<i64>().ok());
                out.push(FormNodeIr::new(tag, name, id));
            }
            Event::Start(e) => {
                let tag = local_name(e.name().as_ref());
                let name = attr_value(&e, "name").unwrap_or_default();
                let id = attr_value(&e, "id").and_then(|v| v.parse::<i64>().ok());
                let (child, _) = decode_xml_node(reader, &tag, name, id, tier, false)?;
                out.push(child);
            }
            Event::End(e) if local_name(e.name().as_ref()) == "ChildItems" => break,
            Event::Eof => bail!("unexpected EOF in <ChildItems>"),
            _ => {}
        }
    }
    Ok(())
}

/// Decode a Designer `Form.xml` document into a [`FormDocumentIr`] using
/// `oracle_schema` for property typing and tier resolution.
pub fn decode_form_xml_document(xml: &str, tier: FormPlatformTier) -> Result<FormDocumentIr> {
    let stripped = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::from_str(stripped);
    loop {
        match reader.read_event()? {
            Event::Start(e) if local_name(e.name().as_ref()) == "Form" => {
                let (root, base_form) =
                    decode_xml_node(&mut reader, "Form", String::new(), None, tier, true)?;
                return Ok(FormDocumentIr {
                    tier,
                    root,
                    base_form,
                });
            }
            Event::Empty(e) if local_name(e.name().as_ref()) == "Form" => {
                return Ok(FormDocumentIr::new(tier));
            }
            Event::Eof => bail!("missing root <Form> element"),
            _ => {}
        }
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_node_body_xml(
    out: &mut String,
    node: &FormNodeIr,
    target_tier: FormPlatformTier,
    depth: usize,
) -> Result<()> {
    let indent = "\t".repeat(depth);

    if let Some(dp) = &node.data_path {
        let _ = writeln!(
            out,
            "{indent}<DataPath>{}</DataPath>",
            escape_xml(dp.as_xml())
        );
    }

    // Order properties strictly by observed canonical XML order, then lexicographically
    let order = oracle_schema::canonical_xml_order(&node.xml_tag);
    let mut ordered_props: Vec<(&String, &FormPropertyValue)> = node.properties.iter().collect();
    ordered_props.sort_by(|(a, _), (b, _)| {
        let pa = order
            .iter()
            .position(|t| *t == a.as_str())
            .unwrap_or(usize::MAX);
        let pb = order
            .iter()
            .position(|t| *t == b.as_str())
            .unwrap_or(usize::MAX);
        pa.cmp(&pb).then_with(|| a.cmp(b))
    });

    for (tag, val) in ordered_props {
        let Some(prop) = oracle_schema::property_by_xml_tag(&node.xml_tag, tag, target_tier) else {
            // Tier-gated out (e.g. 8.5.1-only property when exporting for 8.3.27)
            continue;
        };
        let Some(spec) = prop.spec_for(target_tier) else {
            continue;
        };

        match val {
            FormPropertyValue::LocalizedText(entries) => {
                if entries.is_empty() {
                    continue;
                }
                let _ = writeln!(out, "{indent}<{tag}>");
                for (lang, content) in entries {
                    let _ = writeln!(out, "{indent}\t<v8:item>");
                    let _ = writeln!(out, "{indent}\t\t<v8:lang>{}</v8:lang>", escape_xml(lang));
                    let _ = writeln!(
                        out,
                        "{indent}\t\t<v8:content>{}</v8:content>",
                        escape_xml(content)
                    );
                    let _ = writeln!(out, "{indent}\t</v8:item>");
                }
                let _ = writeln!(out, "{indent}</{tag}>");
            }
            _ => {
                let Some(scalar) = val.as_xml_scalar() else {
                    continue;
                };
                // Automatic default omission matching native 1C XML export
                if spec.default_xml == Some(scalar.as_ref()) {
                    continue;
                }
                let _ = writeln!(
                    out,
                    "{indent}<{tag}>{}</{tag}>",
                    escape_xml(scalar.as_ref())
                );
            }
        }
    }

    if !node.events.is_empty() {
        let _ = writeln!(out, "{indent}<Events>");
        for ev in &node.events {
            if let Some(ct) = ev.call_type.as_xml_attr() {
                let _ = writeln!(
                    out,
                    "{indent}\t<Event name=\"{}\" callType=\"{}\">{}</Event>",
                    escape_xml(&ev.event),
                    ct,
                    escape_xml(&ev.handler)
                );
            } else {
                let _ = writeln!(
                    out,
                    "{indent}\t<Event name=\"{}\">{}</Event>",
                    escape_xml(&ev.event),
                    escape_xml(&ev.handler)
                );
            }
        }
        let _ = writeln!(out, "{indent}</Events>");
    }

    if !node.children.is_empty() {
        let _ = writeln!(out, "{indent}<ChildItems>");
        for child in &node.children {
            // Skip controls unsupported by target_tier (e.g., RepresentableDocumentField on 8.3.27)
            if let Some(ck) = oracle_schema::control_kind_schema(&child.xml_tag)
                && (target_tier as u8) < (ck.min_tier as u8)
            {
                continue;
            }
            let c_indent = "\t".repeat(depth + 1);
            let id_attr = child.id.map(|v| format!(" id=\"{v}\"")).unwrap_or_default();
            let _ = writeln!(
                out,
                "{c_indent}<{} name=\"{}\"{id_attr}>",
                child.xml_tag,
                escape_xml(&child.name)
            );
            write_node_body_xml(out, child, target_tier, depth + 2)?;
            let _ = writeln!(out, "{c_indent}</{}>", child.xml_tag);
        }
        let _ = writeln!(out, "{indent}</ChildItems>");
    }

    Ok(())
}

/// Encode a [`FormDocumentIr`] into canonical Designer `Form.xml` for `target_tier`.
///
/// Automatically applies canonical XML tag ordering, default omission, tier
/// compatibility gating, lossless `~` `DataPath` emission, event `callType`
/// attributes, and recursive `<BaseForm>` serialization.
pub fn encode_form_xml_document(
    doc: &FormDocumentIr,
    target_tier: FormPlatformTier,
) -> Result<String> {
    let mut out = String::new();
    let _ = writeln!(out, "{FORM_XML_HEADER}");
    let _ = writeln!(
        out,
        "<Form {FORM_NS_ATTRS} version=\"{}\">",
        target_tier.xml_version()
    );
    write_node_body_xml(&mut out, &doc.root, target_tier, 1)?;
    if let Some(bf) = &doc.base_form {
        let _ = writeln!(
            out,
            "\t<BaseForm version=\"{}\">",
            target_tier.xml_version()
        );
        write_node_body_xml(&mut out, &bf.root, target_tier, 2)?;
        let _ = writeln!(out, "\t</BaseForm>");
    }
    let _ = writeln!(out, "</Form>");
    Ok(out)
}

// ---------------------------------------------------------------------------
// 4. Unit & Integration Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_control_brace(len: usize, subbag: Option<(usize, usize, u16)>) -> Brace {
        let mut items: Vec<Brace> = (0..len).map(|_| Brace::num(0)).collect();
        if let Some((slot, sub_len, rev)) = subbag {
            let mut bag: Vec<Brace> = (0..sub_len).map(|_| Brace::num(0)).collect();
            bag[0] = Brace::num(i64::from(rev));
            items[slot] = Brace::list(bag);
        }
        Brace::list(items)
    }

    #[test]
    fn brace_roundtrip_applies_and_decodes_base_and_extinfo_across_tiers() {
        // InputField: 8.3.27 has 59 slots (subbag at [39], rev 36, len 66);
        // 8.5.1 has 74 slots (subbag at [39], rev 38, len 71).
        let mut node = FormNodeIr::new("InputField", "NameField", Some(1));
        node.set_property("CellHyperlink", FormPropertyValue::Bool(true));
        node.set_property("AutoCellHeight", FormPropertyValue::Bool(true));
        node.set_property(
            "AutoCapitalizationOnTextInput",
            FormPropertyValue::Enum("Words".to_owned()),
        );
        // 8.5.1-only property
        node.set_property(
            "AppearanceInCard",
            FormPropertyValue::Enum("Extended".to_owned()),
        );

        // 1. On 8.3.27 (non-strict): writes [22], [28], [39][59]; skips 8.5.1-only AppearanceInCard
        let mut brace_83 = make_control_brace(59, Some((39, 66, 36)));
        let n83 =
            apply_node_properties_to_brace(&node, &mut brace_83, FormPlatformTier::V8_3_27, false)
                .expect("apply 8.3.27");
        assert_eq!(n83, 3);
        assert_eq!(brace_83.at(&[22]).and_then(Brace::as_atom), Some("1"));
        assert_eq!(brace_83.at(&[28]).and_then(Brace::as_atom), Some("1"));
        assert_eq!(brace_83.at(&[39, 59]).and_then(Brace::as_atom), Some("2"));

        let dec_83 =
            decode_node_properties_from_brace("InputField", &brace_83, FormPlatformTier::V8_3_27)
                .expect("decode 8.3.27");
        assert_eq!(
            dec_83.get("CellHyperlink"),
            Some(&FormPropertyValue::Bool(true))
        );
        assert_eq!(
            dec_83.get("AutoCellHeight"),
            Some(&FormPropertyValue::Bool(true))
        );
        assert_eq!(
            dec_83.get("AutoCapitalizationOnTextInput"),
            Some(&FormPropertyValue::Enum("Words".to_owned()))
        );
        assert!(!dec_83.contains_key("AppearanceInCard"));

        // 2. On 8.5.1 (strict): writes ALL 4 including correlated CellHyperlink [22, 72, 73] & AppearanceInCard [65]!
        let mut brace_85 = make_control_brace(74, Some((39, 71, 38)));
        let n85 =
            apply_node_properties_to_brace(&node, &mut brace_85, FormPlatformTier::V8_5_1, true)
                .expect("apply 8.5.1");
        assert_eq!(n85, 4);
        assert_eq!(brace_85.at(&[65]).and_then(Brace::as_atom), Some("1"));
        assert_eq!(brace_85.at(&[22]).and_then(Brace::as_atom), Some("1"));

        let dec_85 =
            decode_node_properties_from_brace("InputField", &brace_85, FormPlatformTier::V8_5_1)
                .expect("decode 8.5.1");
        assert_eq!(
            dec_85.get("AppearanceInCard"),
            Some(&FormPropertyValue::Enum("Extended".to_owned()))
        );
        assert_eq!(
            dec_85.get("CellHyperlink"),
            Some(&FormPropertyValue::Bool(true))
        );
    }

    #[test]
    fn xml_roundtrip_preserves_tilde_datapath_calltypes_baseform_and_tier_gating() {
        let mut doc = FormDocumentIr::new(FormPlatformTier::V8_5_4);
        doc.root
            .set_property("AutoTitle", FormPropertyValue::Bool(false));
        // Default value `true` should be automatically omitted on encode!
        doc.root
            .set_property("AutoFillCheck", FormPropertyValue::Bool(true));
        // 8.5.1+ only property: present in 8.5.1/8.5.4, omitted in 8.3.27!
        doc.root.set_property(
            "ChildItemsTitleLocation",
            FormPropertyValue::Enum("Top".to_owned()),
        );
        doc.root.events.push(FormEventBindingIr {
            event: "OnCreateAtServer".to_owned(),
            handler: "Ext_OnCreateAtServer".to_owned(),
            call_type: FormEventCallType::After,
        });

        let mut field = FormNodeIr::new("InputField", "Product", Some(1));
        field.data_path = Some(FormDataPathIr::from_xml("~List.Product"));
        field.set_property("CellHyperlink", FormPropertyValue::Bool(true));
        field.set_property(
            "AppearanceInCard",
            FormPropertyValue::Enum("Extended".to_owned()),
        );
        doc.root.children.push(field);

        // 8.5.4-only control kind
        let rep = FormNodeIr::new("RepresentableDocumentField", "DocPreview", Some(2));
        doc.root.children.push(rep);

        // Adopted form BaseForm snapshot
        let mut bf = FormDocumentIr::new(FormPlatformTier::V8_5_4);
        bf.root
            .set_property("AutoTitle", FormPropertyValue::Bool(false));
        doc.base_form = Some(Box::new(bf));

        // Encode for 8.5.4 -> everything included, default AutoFillCheck omitted
        let xml_854 =
            encode_form_xml_document(&doc, FormPlatformTier::V8_5_4).expect("encode 8.5.4");
        assert!(xml_854.contains(r#"version="2.21""#));
        assert!(xml_854.contains("<AutoTitle>false</AutoTitle>"));
        assert!(!xml_854.contains("<AutoFillCheck>"));
        assert!(xml_854.contains("<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>"));
        assert!(xml_854.contains("<DataPath>~List.Product</DataPath>"));
        assert!(xml_854.contains("<AppearanceInCard>Extended</AppearanceInCard>"));
        assert!(xml_854.contains(r#"<RepresentableDocumentField name="DocPreview" id="2">"#));
        assert!(xml_854.contains(
            r#"<Event name="OnCreateAtServer" callType="After">Ext_OnCreateAtServer</Event>"#
        ));
        assert!(xml_854.contains(r#"<BaseForm version="2.21">"#));

        // Re-decode 8.5.4 XML back to FormDocumentIr
        let decoded =
            decode_form_xml_document(&xml_854, FormPlatformTier::V8_5_4).expect("decode 8.5.4");
        assert_eq!(
            decoded.root.properties.get("AutoTitle"),
            Some(&FormPropertyValue::Bool(false))
        );
        assert_eq!(
            decoded.root.properties.get("ChildItemsTitleLocation"),
            Some(&FormPropertyValue::Enum("Top".to_owned()))
        );
        assert_eq!(decoded.root.events.len(), 1);
        assert_eq!(decoded.root.events[0].call_type, FormEventCallType::After);
        assert_eq!(decoded.root.children.len(), 2);
        assert_eq!(
            decoded.root.children[0].data_path,
            Some(FormDataPathIr::Unresolved("~List.Product".to_owned()))
        );
        assert!(decoded.base_form.is_some());

        // Down-convert same IR to 8.3.27 -> 8.5.1/8.5.4-only props & controls cleanly gated out!
        let xml_83 =
            encode_form_xml_document(&decoded, FormPlatformTier::V8_3_27).expect("encode 8.3.27");
        assert!(xml_83.contains(r#"version="2.20""#));
        assert!(xml_83.contains("<AutoTitle>false</AutoTitle>"));
        assert!(xml_83.contains("<CellHyperlink>true</CellHyperlink>"));
        assert!(!xml_83.contains("ChildItemsTitleLocation"));
        assert!(!xml_83.contains("AppearanceInCard"));
        assert!(!xml_83.contains("RepresentableDocumentField"));
    }

    #[test]
    fn canonical_xml_order_respects_oracle_topological_precedence() {
        let mut doc = FormDocumentIr::new(FormPlatformTier::V8_5_1);
        let mut fld = FormNodeIr::new("HTMLDocumentField", "Html", Some(1));
        fld.set_property("Width", FormPropertyValue::Int(40));
        fld.set_property("Height", FormPropertyValue::Int(20));
        fld.set_property("AutoMaxWidth", FormPropertyValue::Bool(false));
        fld.set_property("AutoMaxHeight", FormPropertyValue::Bool(false));
        doc.root.children.push(fld);

        let xml = encode_form_xml_document(&doc, FormPlatformTier::V8_5_1).expect("encode html");
        let order = oracle_schema::canonical_xml_order("HTMLDocumentField");
        let p_w = order.iter().position(|t| *t == "Width");
        let p_h = order.iter().position(|t| *t == "Height");
        if let (Some(iw), Some(ih)) = (p_w, p_h) {
            let xml_w = xml.find("<Width>").expect("Width in XML");
            let xml_h = xml.find("<Height>").expect("Height in XML");
            assert_eq!(iw < ih, xml_w < xml_h);
        }
    }

    #[test]
    fn real_native_v85_form_xml_roundtrips_and_downgrades_to_8_3_27() {
        let fixture = include_str!(
            "../../../tests/fixtures/file-infobase/default-button-xml/CommonForms/ДополнительноеОписание/Ext/Form.xml"
        );
        let doc = decode_form_xml_document(fixture, FormPlatformTier::V8_5_1)
            .expect("decode native 8.5.1 Form.xml fixture");
        assert_eq!(
            doc.root.properties.get("AutoTitle"),
            Some(&FormPropertyValue::Bool(false))
        );
        assert_eq!(
            doc.root.properties.get("AutoFillCheck"),
            Some(&FormPropertyValue::Bool(false))
        );
        assert_eq!(doc.root.events.len(), 1);
        assert_eq!(doc.root.events[0].event, "OnCreateAtServer");
        assert_eq!(doc.root.children.len(), 1);
        let html_field = &doc.root.children[0];
        assert_eq!(html_field.xml_tag, "HTMLDocumentField");
        assert_eq!(
            html_field.data_path,
            Some(FormDataPathIr::Resolved("ПолеHTMLДокумента".to_owned()))
        );

        let reencoded_85 =
            encode_form_xml_document(&doc, FormPlatformTier::V8_5_1).expect("encode 8.5.1");
        assert!(reencoded_85.contains(r#"version="2.21""#));
        assert!(reencoded_85.contains("<AutoTitle>false</AutoTitle>"));
        assert!(reencoded_85.contains("<AutoFillCheck>false</AutoFillCheck>"));
        assert!(reencoded_85.contains("<DataPath>ПолеHTMLДокумента</DataPath>"));
        assert!(
            reencoded_85.contains(r#"<Event name="OnCreateAtServer">ПриСозданииНаСервере</Event>"#)
        );

        let downgraded_83 =
            encode_form_xml_document(&doc, FormPlatformTier::V8_3_27).expect("downgrade to 8.3.27");
        assert!(downgraded_83.contains(r#"version="2.20""#));
        assert!(downgraded_83.contains("<AutoTitle>false</AutoTitle>"));
        assert!(!downgraded_83.contains("<ShowCommandBar>"));
    }
}
