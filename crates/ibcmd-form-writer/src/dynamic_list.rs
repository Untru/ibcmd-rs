//! A dynamic list's settings bag -- member 14 of its attribute's `{9,…}`
//! record -- built from `Form.xml` and the configuration alone.
//!
//! The export reads the field map (`FieldsMapItem…`, `ReqMapFieldId…`) through
//! the references into it and writes `ServerState` as the `<Settings>`
//! children it decodes. The writer recovers native field IDs for supported
//! flat queries and reconstructs the remaining maps from form references
//! (`findings/rt-dynamic-list.md`).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow};
use ibcmd_1c_text::{
    asset_base64_token, format_1c_string as quoted, grouped_base64, platform_base64_token,
};
use ibcmd_metadata_source::MetadataSource;

#[cfg(test)]
mod automatic_tests;

const CORE: &str = "http://v8.1c.ru/8.1/data/core";
const SCHEMA: &str = "http://v8.1c.ru/8.1/data-composition-system/schema";
const UI: &str = "http://v8.1c.ru/8.1/data/ui";
const DCSCOR: &str = "http://v8.1c.ru/8.1/data-composition-system/core";
const DCSSET: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
const XS: &str = "http://www.w3.org/2001/XMLSchema";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const CFG: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const STYLE: &str = "http://v8.1c.ru/8.1/data/ui/style";
const SYS_FONTS: &str = "http://v8.1c.ru/8.1/data/ui/fonts/system";

/// The namespaces `Form.xml`'s root declares.
const FORM_ROOT_NS: &[(&str, &str)] = &[
    ("", "http://v8.1c.ru/8.3/xcf/logform"),
    ("app", "http://v8.1c.ru/8.2/managed-application/core"),
    ("cfg", CFG),
    ("dcscor", DCSCOR),
    ("dcssch", SCHEMA),
    ("dcsset", DCSSET),
    ("ent", "http://v8.1c.ru/8.1/data/enterprise"),
    ("lf", "http://v8.1c.ru/8.2/managed-application/logform"),
    ("style", STYLE),
    ("sys", SYS_FONTS),
    ("v8", CORE),
    ("v8ui", UI),
    ("web", "http://v8.1c.ru/8.1/data/ui/colors/web"),
    ("win", "http://v8.1c.ru/8.1/data/ui/colors/windows"),
    ("xr", "http://v8.1c.ru/8.3/xcf/readable"),
    ("xs", XS),
    ("xsi", XSI),
];

/// The namespaces the storage writer declares under a fixed prefix; every
/// other one gets a generated `d<depth>p<n>`.
fn fixed_prefix(namespace: &str) -> Option<&'static str> {
    match namespace {
        SCHEMA => Some("dcssch"),
        DCSCOR => Some("dcscor"),
        DCSSET => Some("dcsset"),
        XS => Some("xs"),
        XSI => Some("xsi"),
        _ => None,
    }
}

const DEFAULT_PICTURE: &str = "DefaultPicture";

/// The members of a dynamic list with fixed ids, which are not map entries.
const PSEUDO_MEMBERS: &[(&str, &str)] = &[
    (DEFAULT_PICTURE, "10000000"),
    ("Order", "-1"),
    ("Filter", "-2"),
    ("SettingsComposer", "-6"),
    ("Group", "-3"),
];

fn pseudo_id(name: &str) -> Option<&'static str> {
    PSEUDO_MEMBERS
        .iter()
        .find_map(|(candidate, id)| (*candidate == name).then_some(*id))
}

/// A `Form.xml` path into a dynamic list: `N.X[.Y]`, `Items.<T>.CurrentData.X`
/// for a table `T` bound to `N`, and either with the `~` marker the export
/// writes for a field it cannot resolve -- `~N.X`, or `~N.X~N.Y` with a twin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListPath {
    pub(crate) marker: bool,
    pub(crate) rest: String,
    pub(crate) twin: Option<String>,
    pub(crate) via_current_row: bool,
}

pub(crate) fn parse_list_path(text: &str, list: &str, tables: &[String]) -> Option<ListPath> {
    let mut body = text.trim();
    let mut marker = false;
    let mut twin = None;
    if let Some(stripped) = body.strip_prefix('~') {
        marker = true;
        match stripped.find('~') {
            Some(at) => {
                body = &stripped[..at];
                twin = Some(stripped[at + 1..].to_string());
            }
            None => body = stripped,
        }
    }
    let head = format!("{list}.");
    let (rest, via_current_row) = match body.strip_prefix(&head) {
        Some(rest) => (rest.to_string(), false),
        None => (
            tables.iter().find_map(|table| {
                body.strip_prefix(&format!("Items.{table}.CurrentData."))
                    .map(str::to_string)
            })?,
            true,
        ),
    };
    if rest.is_empty() {
        return None;
    }
    let twin = twin.map(|twin| match twin.strip_prefix(&head) {
        Some(rest) => rest.to_string(),
        None => twin,
    });
    Some(ListPath {
        marker,
        rest,
        twin,
        via_current_row,
    })
}

fn prefixes(rest: &str) -> Vec<String> {
    let parts = rest.split('.').collect::<Vec<_>>();
    (1..=parts.len())
        .map(|count| parts[..count].join("."))
        .collect()
}

/// A marked entry's variant: `Some(twin)`; `None` for a plain one.
type Variant = Option<Option<String>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FieldEntry {
    pub(crate) id: usize,
    pub(crate) name: String,
    pub(crate) secondary: Option<String>,
    pub(crate) variant: Variant,
    /// A plain entry no plain reference walks through: it exists only so the
    /// marked (`~`) entry of its name reads as shadowed.
    pub(crate) claim_only: bool,
}

/// The synthetic field map of one dynamic list.
///
/// A marker can denote a shadowed name or a missing automatic field.
/// Only the former needs a plain entry to claim its name first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FieldMap {
    pub(crate) entries: Vec<FieldEntry>,
    /// Only a fresh binding search supplies IDs for conditional appearance.
    pub(crate) ranked_bindings: bool,
    by_key: BTreeMap<(String, Variant), usize>,
}

impl FieldMap {
    pub(crate) fn appearance_entry(&self, name: &str) -> Option<&FieldEntry> {
        if !self.ranked_bindings || name.contains('.') {
            return None;
        }
        let mut matches = self
            .entries
            .iter()
            .filter(|entry| entry.name == name || entry.secondary.as_deref() == Some(name));
        let entry = matches.next()?;
        (entry.variant.is_none() && !entry.claim_only && matches.next().is_none()).then_some(entry)
    }

    /// The native writer walks the remaining query fields in sorted order
    /// for each new name it binds. It consumes an id for each field visited
    /// but keeps only the match. The unbound fields stay in the search.
    pub(crate) fn from_query_fields(
        fields: BTreeSet<String>,
        references: &[(bool, ListPath)],
    ) -> Option<Self> {
        Self::from_search_fields(fields, references, None, &BTreeSet::new(), &[])
    }

    /// Only a fresh search with known parameter state can rank a miss.
    fn from_search_fields(
        fields: BTreeSet<String>,
        references: &[(bool, ListPath)],
        parameter_group: Option<bool>,
        calculated: &BTreeSet<String>,
        pairs: &[(&str, &str)],
    ) -> Option<Self> {
        // Calculated fields are a separate, earlier search, regardless of
        // declaration order. Both groups share the same name space.
        let mut names = BTreeSet::new();
        let mut available = BTreeMap::new();
        for name in fields.iter().chain(calculated) {
            let lower = name.to_lowercase();
            if !name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ('А'..='я').contains(&ch))
                || !names.insert(lower.clone())
            {
                return None;
            }
            available.insert((!calculated.contains(name), lower), name.as_str());
        }
        let mut map = Self::default();
        let mut next_id = 0;
        for (_, path) in references {
            if path.rest.contains('.') || path.twin.is_some() {
                return None;
            }
            let key = path.rest.to_lowercase();
            // A canonical standard field owns both spellings. A literal
            // Russian alias has no English twin. Keep the input marker as
            // a lookup key for controls and UseAlways, not a second entry.
            let name = if !path.marker {
                path.rest.as_str()
            } else if let Some((ru, en)) = pairs.iter().find(|(ru, en)| {
                fields.contains(*en)
                    && (path.rest.eq_ignore_ascii_case(en) || key == ru.to_lowercase())
            }) {
                if names.contains(&ru.to_lowercase()) {
                    return None;
                }
                *en
            } else {
                let params = parameter_group?;
                if path.rest == DEFAULT_PICTURE || map.id_of(&path.rest, &Some(None)).is_some() {
                    continue;
                }
                if !automatic::identifier(&path.rest)
                    || pseudo_id(&path.rest).is_some()
                    || names.contains(&key)
                    || map
                        .entries
                        .iter()
                        .any(|entry| entry.name.to_lowercase() == key)
                {
                    return None;
                }
                // No field is consumed. The next miss visits the same names.
                next_id += available.len() + 1 + usize::from(params);
                map.add(&path.rest, Some(None), None);
                map.entries.last_mut()?.id = next_id;
                continue;
            };
            if pseudo_id(name).is_some() {
                continue;
            }
            let plain = (name.to_owned(), None);
            if !map.by_key.contains_key(&plain) {
                let lower = if path.marker {
                    name.to_lowercase()
                } else {
                    key
                };
                let key = (!calculated.contains(name), lower);
                if *available.get(&key)? != name {
                    return None;
                }
                next_id += available.range::<(bool, String), _>(..=&key).count();
                available.remove(&key);
                map.add(name, None, None);
                map.entries.last_mut()?.id = next_id;
            }
            if path.marker {
                let index = *map.by_key.get(&plain)?;
                map.by_key.insert((path.rest.clone(), Some(None)), index);
            }
        }
        Some(map)
    }

    pub(crate) fn marked_ids(&self) -> BTreeMap<(String, Option<String>), String> {
        self.by_key
            .iter()
            .filter_map(|((name, variant), index)| {
                let twin = variant.as_ref()?;
                Some((
                    (name.clone(), twin.clone()),
                    self.entries[*index].id.to_string(),
                ))
            })
            .collect()
    }

    fn add(&mut self, name: &str, variant: Variant, secondary: Option<String>) -> usize {
        self.add_entry(name, variant, secondary, false)
    }

    /// `claim`: the plain entry a marked one needs before it, added for that
    /// alone; a plain reference to the same name later makes it a real one.
    fn add_entry(
        &mut self,
        name: &str,
        variant: Variant,
        secondary: Option<String>,
        claim: bool,
    ) -> usize {
        let key = (name.to_string(), variant.clone());
        if let Some(index) = self.by_key.get(&key) {
            if !claim {
                self.entries[*index].claim_only = false;
            }
            return self.entries[*index].id;
        }
        let id = self.entries.len() + 1;
        let claim_only = claim && variant.is_none();
        self.entries.push(FieldEntry {
            id,
            name: name.to_string(),
            secondary,
            variant,
            claim_only,
        });
        self.by_key.insert(key, self.entries.len() - 1);
        id
    }

    pub(crate) fn from_references(references: &[(bool, ListPath)], _automatic: bool) -> Self {
        let mut map = Self::default();
        for (_, path) in references {
            // A sole marked (`~`) field without a plain reference to the same
            // name stores a single entry on both automatic and manual-query
            // dynamic lists (measured on native 8.3.27.2214). Inventing a
            // preceding claim-only plain entry shadows the field's real id and
            // turns valid manual-query columns into invalid references.
            if path.marker
                && path.twin.is_none()
                && !path.rest.contains('.')
                && pseudo_id(&path.rest).is_none()
                && !references
                    .iter()
                    .any(|(_, other)| !other.marker && other.rest == path.rest)
            {
                map.add(&path.rest, Some(None), None);
            } else {
                map.add_path(path);
            }
        }
        map
    }

    /// Every name a reference walks through, one entry per dotted prefix.
    pub(crate) fn add_path(&mut self, path: &ListPath) {
        let parts = prefixes(&path.rest);
        for (index, prefix) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            if parts.len() == 1 && pseudo_id(prefix).is_some() {
                continue;
            }
            if last && path.marker {
                self.add_entry(prefix, None, None, true);
                self.add(prefix, Some(path.twin.clone()), path.twin.clone());
            } else {
                self.add(prefix, None, None);
            }
        }
    }

    /// The id a dotted prefix stores: its marked entry for the terminal of a
    /// `~` path, its plain entry otherwise, a pseudo member's fixed id.
    pub(crate) fn id_of(&self, name: &str, variant: &Variant) -> Option<String> {
        if variant.is_none()
            && let Some(id) = pseudo_id(name)
            && !self.by_key.contains_key(&(name.to_string(), None))
        {
            return Some(id.to_string());
        }
        self.by_key
            .get(&(name.to_string(), variant.clone()))
            .map(|index| self.entries[*index].id.to_string())
    }

    /// Plain entries named by an English standard attribute take the
    /// Russian spelling as their secondary name: a manual query's field
    /// universe holds only that spelling, and without it the export marks the
    /// field `~`.
    ///
    /// Not a claim-only entry whose Russian spelling is an entry of its own:
    /// the form keeps the broken `~Список.Ref` (only marked references walk
    /// into `Ref`) beside the valid `Список.Ссылка` of a manual query that
    /// selects `Спр.Ссылка КАК Ссылка`. Native ibcmd lets each field of the
    /// list's universe be claimed once, by the first entry in map order that
    /// names it by its name or its secondary name, and reads every later
    /// claimant as shadowed -- so a claim-only `Ref` twinned `Ссылка` ahead of
    /// the `Ссылка` entry made native export `~Список.Ссылка` (7 ERP УХ forms
    /// in the first real cycle: `Ссылка`, `ПометкаУдаления`, `Владелец`). The
    /// platform's own maps give such an entry no twin. A `Ref` a plain
    /// reference walks through keeps its twin: a manual query's universe
    /// holds only `Ссылка`, and `Список.Ref` resolves through it.
    pub(crate) fn apply_std_twins(&mut self, twins: &BTreeMap<String, String>) {
        let names = self
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect::<std::collections::BTreeSet<_>>();
        for entry in &mut self.entries {
            if entry.secondary.is_some() || entry.variant.is_some() {
                continue;
            }
            if let Some(twin) = twins.get(&entry.name)
                && !(entry.claim_only && names.contains(twin))
            {
                entry.secondary = Some(twin.clone());
            }
        }
    }

    /// The field-map block of the bag.
    pub(crate) fn pairs(&self, required: &[String], fresh: bool) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            pairs.push((
                format!("FieldsMapItemId{index}"),
                format!("{{\"N\",{}}}", entry.id),
            ));
            pairs.push((
                format!("FieldsMapItemName{index}"),
                format!("{{\"S\",{}}}", quoted(&entry.name)),
            ));
            if let Some(secondary) = entry.secondary.as_deref().filter(|value| !value.is_empty()) {
                pairs.push((
                    format!("FieldsMapItemSecondaryName{index}"),
                    format!("{{\"S\",{}}}", quoted(secondary)),
                ));
            }
            pairs.push((
                format!("FiledsMapItemId{index}"),
                format!("{{\"N\",{}}}", entry.id),
            ));
            pairs.push((
                format!("FiledsMapItemName{index}"),
                format!("{{\"S\",{}}}", quoted(&entry.name)),
            ));
        }
        pairs.push((
            "FieldsMapSecondaryNamesLoaded".to_string(),
            format!("{{\"B\",{}}}", u8::from(!fresh || !self.entries.is_empty())),
        ));
        let mut required = required.to_vec();
        required.sort_by_key(|id| id.parse::<i64>().unwrap_or(i64::MAX));
        for (index, id) in required.iter().enumerate() {
            pairs.push((format!("ReqMapFieldId{index}"), format!("{{\"N\",{id}}}")));
        }
        pairs
    }

    /// The id a `<UseAlways><Field>` stores in `ReqMapFieldId`.
    pub(crate) fn required_id(&self, path: &ListPath) -> Option<String> {
        if !path.rest.contains('.')
            && let Some(id) = pseudo_id(&path.rest)
        {
            return Some(id.to_string());
        }
        let variant = path.marker.then(|| path.twin.clone());
        self.id_of(&path.rest, &variant)
    }
}

// ----------------------------------------------------------------- XML text

/// One tag of a `Form.xml` fragment.
struct Tag {
    start: usize,
    end: usize,
    closing: bool,
    self_closing: bool,
    name: String,
    attributes: Vec<(String, String)>,
}

fn scan_tags(text: &str) -> Result<Vec<Tag>> {
    let bytes = text.as_bytes();
    let mut tags = Vec::new();
    let mut position = 0;
    while let Some(offset) = text[position..].find('<') {
        let start = position + offset;
        let close = text[start..]
            .find('>')
            .map(|offset| start + offset + 1)
            .ok_or_else(|| anyhow!("an unclosed tag"))?;
        let raw = &text[start..close];
        position = close;
        if raw.starts_with("<?") || raw.starts_with("<!") {
            continue;
        }
        let closing = raw.starts_with("</");
        let self_closing = raw.ends_with("/>");
        let inner = if closing {
            &raw[2..raw.len() - 1]
        } else if self_closing {
            &raw[1..raw.len() - 2]
        } else {
            &raw[1..raw.len() - 1]
        };
        let name_len = inner
            .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .unwrap_or(inner.len());
        let name = inner[..name_len].to_string();
        let mut attributes = Vec::new();
        let mut rest = &inner[name_len..];
        loop {
            rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with('/') {
                break;
            }
            let eq = rest
                .find('=')
                .ok_or_else(|| anyhow!("an attribute without a value"))?;
            let key = rest[..eq].trim().to_string();
            let after = rest[eq + 1..].trim_start();
            let after = after
                .strip_prefix('"')
                .ok_or_else(|| anyhow!("an attribute value is not double-quoted"))?;
            let value_end = after
                .find('"')
                .ok_or_else(|| anyhow!("an unterminated attribute value"))?;
            attributes.push((key, after[..value_end].to_string()));
            rest = &after[value_end + 1..];
        }
        let _ = bytes;
        tags.push(Tag {
            start,
            end: close,
            closing,
            self_closing,
            name,
            attributes,
        });
    }
    Ok(tags)
}

fn format_tag(name: &str, attributes: &[(String, String)], self_closing: bool) -> String {
    let mut out = format!("<{name}");
    for (key, value) in attributes {
        out.push_str(&format!(" {key}=\"{value}\""));
    }
    if self_closing {
        out.push('/');
    }
    out.push('>');
    out
}

/// The block's own indentation and every run of layout whitespace between two
/// tags lose `shift` tabs; character data is untouched.
fn deindent(text: &str, shift: usize) -> Result<String> {
    let lead = "\t".repeat(shift);
    let body = text
        .strip_prefix(&lead)
        .ok_or_else(|| anyhow!("a settings block is not indented as measured"))?;
    let mut out = String::with_capacity(body.len());
    let chars = body.char_indices().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        let (_, c) = chars[index];
        out.push(c);
        index += 1;
        if c != '>' {
            continue;
        }
        // `>` then CR? LF, tabs, `<`
        let mut probe = index;
        if probe < chars.len() && chars[probe].1 == '\r' {
            probe += 1;
        }
        if probe < chars.len() && chars[probe].1 == '\n' {
            let newline_end = probe + 1;
            let mut tabs = newline_end;
            while tabs < chars.len() && chars[tabs].1 == '\t' {
                tabs += 1;
            }
            if tabs < chars.len() && chars[tabs].1 == '<' {
                let count = tabs - newline_end;
                if count < shift {
                    return Err(anyhow!("a settings block is not indented as measured"));
                }
                out.push_str("\r\n");
                out.push_str(&"\t".repeat(count - shift));
                index = tabs;
            }
        }
    }
    Ok(out)
}

struct Scope {
    frames: Vec<Vec<(String, String)>>,
}

impl Scope {
    fn new(first: &[(&str, &str)]) -> Self {
        Self {
            frames: vec![
                first
                    .iter()
                    .map(|(prefix, namespace)| (prefix.to_string(), namespace.to_string()))
                    .collect(),
            ],
        }
    }

    fn namespace_of(&self, prefix: &str) -> Option<&str> {
        for frame in self.frames.iter().rev() {
            for (candidate, namespace) in frame.iter().rev() {
                if candidate == prefix {
                    return Some(namespace.as_str());
                }
            }
        }
        None
    }

    fn prefix_of(&self, namespace: &str) -> Option<String> {
        for frame in self.frames.iter().rev() {
            for (prefix, candidate) in frame.iter().rev() {
                if candidate == namespace && self.namespace_of(prefix) == Some(namespace) {
                    return Some(prefix.clone());
                }
            }
        }
        None
    }

    fn expand(&self, qname: &str) -> Result<(String, String)> {
        let (prefix, local) = match qname.rsplit_once(':') {
            Some((prefix, local)) => (prefix, local),
            None => ("", qname),
        };
        let namespace = self
            .namespace_of(prefix)
            .ok_or_else(|| anyhow!("an undeclared prefix {prefix}"))?;
        Ok((namespace.to_string(), local.to_string()))
    }
}

/// What the re-spelling needs from the configuration.
pub(crate) struct ListConfiguration<'a> {
    /// The `<xr:TypeId>` of a generated type (`CatalogRef.X`), or the id of a
    /// type set when the flag says it is one.
    pub(crate) type_id: &'a dyn Fn(&str, bool) -> Result<String>,
    /// The uuid of a style item the configuration declares.
    pub(crate) style_item: &'a dyn Fn(&str) -> Result<Option<String>>,
    /// The uuid of a metadata object, `Kind.Name`.
    pub(crate) object: &'a dyn Fn(&str) -> Result<String>,
}

/// Platform type-set ids, for a `<v8:TypeSet>cfg:<X>` naming a whole family.
fn platform_type_set(name: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_commands::platform_type_set_id(name)
}

/// One `Form.xml` element re-spelled the way the platform's storage writer
/// keeps it (`findings/rt-dynamic-list.md` §5.1):
///
/// * the block element is unqualified and, in a `ServerState`, declares
///   `xmlns:dcssch` first; `<CalculatedField>` is written
///   `<ExpressionField xsi:type="dcssch:CalculatedField">` and a
///   `<Parameter>` gets `xsi:type="dcssch:Parameter"`;
/// * an element whose namespace has a prefix in scope uses it; otherwise it
///   declares that namespace as its default and its descendants in it are
///   unprefixed;
/// * a QName -- an `xsi:type`, the body of a core `Type`/`TypeSet` or of an
///   element typed `v8:Type` or `v8ui:Color` -- whose namespace has no prefix
///   in scope declares one on its element: the fixed ones by name, any other
///   as `d<depth>p<n>`;
/// * `cfg:` types become `<TypeId>` uuids, builtins first in a run;
/// * a style item the configuration declares is written `0:<uuid>`.
fn convert_block(
    text: &str,
    configuration: &ListConfiguration<'_>,
    root_default: &str,
    shift: usize,
    server_state: bool,
) -> Result<String> {
    let base_depth = 2usize;
    let text = deindent(text, shift)?;
    let tags = scan_tags(&text)?;
    let mut scope_in = Scope::new(FORM_ROOT_NS);
    let mut scope_out = Scope::new(&[("", root_default), ("xs", XS), ("xsi", XSI)]);
    let mut out = String::with_capacity(text.len() + 256);
    let mut names = Vec::<String>::new();
    let mut position = 0usize;
    let mut depth = base_depth - 1;
    let mut replace_next_text: Option<String> = None;
    for (tag_index, tag) in tags.iter().enumerate() {
        let between = &text[position..tag.start];
        match replace_next_text.take() {
            Some(replacement) => out.push_str(&replacement),
            None => out.push_str(between),
        }
        position = tag.end;
        if tag.closing {
            scope_in.frames.pop();
            scope_out.frames.pop();
            depth -= 1;
            let name = names
                .pop()
                .ok_or_else(|| anyhow!("an unbalanced settings block"))?;
            out.push_str(&format!("</{name}>"));
            continue;
        }
        depth += 1;
        let top = depth == base_depth && server_state;
        let mut in_decls = Vec::new();
        let mut attributes = Vec::new();
        for (key, value) in &tag.attributes {
            if key == "xmlns" {
                in_decls.push((String::new(), value.clone()));
            } else if let Some(prefix) = key.strip_prefix("xmlns:") {
                in_decls.push((prefix.to_string(), value.clone()));
            } else {
                attributes.push((key.clone(), value.clone()));
            }
        }
        scope_in.frames.push(in_decls);
        let (element_namespace, mut element_local) = if top {
            if tag.name.contains(':') {
                return Err(anyhow!("a prefixed settings block element"));
            }
            (String::new(), tag.name.clone())
        } else {
            scope_in.expand(&tag.name)?
        };
        if top {
            if tag.name == "CalculatedField" {
                element_local = "ExpressionField".to_string();
                attributes.retain(|(key, _)| key != "xsi:type");
                attributes.insert(
                    0,
                    ("xsi:type".to_string(), "dcssch:CalculatedField".to_string()),
                );
            } else if tag.name == "Parameter"
                && !attributes.iter().any(|(key, _)| key == "xsi:type")
            {
                attributes.insert(0, ("xsi:type".to_string(), "dcssch:Parameter".to_string()));
            }
        }
        scope_out.frames.push(Vec::new());
        let mut declarations = Vec::<(String, String)>::new();
        let mut generated = 0usize;
        let mut declare =
            |scope_out: &mut Scope, declarations: &mut Vec<(String, String)>, namespace: &str| {
                let prefix = match fixed_prefix(namespace) {
                    Some(prefix) => prefix.to_string(),
                    None => {
                        generated += 1;
                        format!("d{depth}p{generated}")
                    }
                };
                declarations.push((prefix.clone(), namespace.to_string()));
                if let Some(frame) = scope_out.frames.last_mut() {
                    frame.push((prefix.clone(), namespace.to_string()));
                }
                prefix
            };
        let mut default_declaration = None;
        let current_default = scope_out.namespace_of("").unwrap_or("").to_string();
        let out_name = if element_namespace == current_default {
            element_local.clone()
        } else {
            let prefix = if element_namespace.is_empty() {
                None
            } else {
                scope_out.prefix_of(&element_namespace)
            };
            match prefix {
                Some(prefix) if !prefix.is_empty() => format!("{prefix}:{element_local}"),
                _ if !element_namespace.is_empty() => {
                    default_declaration = Some(element_namespace.clone());
                    if let Some(frame) = scope_out.frames.last_mut() {
                        frame.push((String::new(), element_namespace.clone()));
                    }
                    element_local.clone()
                }
                _ => return Err(anyhow!("an unqualified element under a default namespace")),
            }
        };
        if top {
            declare(&mut scope_out, &mut declarations, SCHEMA);
        }
        let typed = |namespace: &str, local: &str| {
            attributes.iter().any(|(key, value)| {
                key == "xsi:type"
                    && scope_in
                        .expand(value)
                        .is_ok_and(|(ns, name)| ns == namespace && name == local)
            })
        };
        let mut out_attributes = Vec::new();
        for (key, value) in &attributes {
            if key == "xsi:type" {
                let (namespace, local) = scope_in.expand(value)?;
                let prefix = match scope_out.prefix_of(&namespace) {
                    Some(prefix) => prefix,
                    None => declare(&mut scope_out, &mut declarations, &namespace),
                };
                out_attributes.push((
                    key.clone(),
                    if prefix.is_empty() {
                        local
                    } else {
                        format!("{prefix}:{local}")
                    },
                ));
            } else if key.contains(':') && !key.starts_with("xsi:") {
                return Err(anyhow!("an attribute {key} is not measured"));
            } else if key == ibcmd_form_schema::appearance::FONT_REF
                && typed(UI, "Font")
                && value.contains(':')
                && ibcmd_form_schema::appearance::physical_reference_uuid(value).is_none()
            {
                let (namespace, local) = scope_in.expand(value)?;
                let fixed = match namespace.as_str() {
                    STYLE => "style",
                    SYS_FONTS => "sys",
                    _ => return Err(anyhow!("a font reference {value} is not measured")),
                };
                let configured = if namespace == STYLE {
                    (configuration.style_item)(&local)?
                } else {
                    None
                };
                let prefix = match scope_out.prefix_of(&namespace) {
                    Some(prefix) => prefix,
                    None => {
                        declarations.push((fixed.to_string(), namespace.clone()));
                        if let Some(frame) = scope_out.frames.last_mut() {
                            frame.push((fixed.to_string(), namespace.clone()));
                        }
                        fixed.to_string()
                    }
                };
                out_attributes.push((
                    key.clone(),
                    match configured {
                        Some(uuid) => format!("0:{uuid}"),
                        None => format!("{prefix}:{local}"),
                    },
                ));
            } else {
                out_attributes.push((key.clone(), value.clone()));
            }
        }
        let next_text = if !tag.self_closing && tag_index + 1 < tags.len() {
            Some(&text[tag.end..tags[tag_index + 1].start])
        } else {
            None
        };
        // A colour naming a style item is stored by that item's uuid; a
        // platform colour stays a QName.
        if typed(UI, "Color")
            && let Some(raw) = next_text
        {
            let value = raw.trim();
            let configured = match value.split_once(':') {
                Some((prefix, name)) if scope_in.namespace_of(prefix) == Some(STYLE) => {
                    (configuration.style_item)(name)?
                }
                _ => None,
            };
            if let Some(uuid) = configured {
                replace_next_text = Some(raw.replace(value, &format!("0:{uuid}")));
            } else if let Some((prefix, _)) = value.split_once(':')
                && !prefix.is_empty()
                && scope_in.namespace_of(prefix).is_some()
            {
                let (namespace, local) = scope_in.expand(value)?;
                let prefix = match scope_out.prefix_of(&namespace) {
                    Some(prefix) => prefix,
                    None => declare(&mut scope_out, &mut declarations, &namespace),
                };
                let rendered = if prefix.is_empty() {
                    local
                } else {
                    format!("{prefix}:{local}")
                };
                replace_next_text = Some(raw.replace(value, &rendered));
            }
        }
        let type_body = (element_namespace == CORE
            && matches!(element_local.as_str(), "Type" | "TypeSet"))
            || typed(CORE, "Type");
        if type_body && let Some(raw) = next_text {
            let value = raw.trim();
            if !value.is_empty() {
                let (namespace, local) = scope_in.expand(value)?;
                let rendered = if namespace == CFG {
                    format!("cfg:{local}")
                } else {
                    let prefix = match scope_out.prefix_of(&namespace) {
                        Some(prefix) => prefix,
                        None => declare(&mut scope_out, &mut declarations, &namespace),
                    };
                    if prefix.is_empty() {
                        local
                    } else {
                        format!("{prefix}:{local}")
                    }
                };
                replace_next_text = Some(raw.replace(value, &rendered));
            }
        }
        let mut all_attributes = Vec::new();
        if let Some(namespace) = default_declaration {
            all_attributes.push(("xmlns".to_string(), namespace));
        }
        for (prefix, namespace) in &declarations {
            all_attributes.push((format!("xmlns:{prefix}"), namespace.clone()));
        }
        all_attributes.extend(out_attributes);
        if tag.self_closing {
            out.push_str(&format_tag(&out_name, &all_attributes, true));
            scope_in.frames.pop();
            scope_out.frames.pop();
            depth -= 1;
        } else {
            out.push_str(&format_tag(&out_name, &all_attributes, false));
            names.push(out_name);
        }
    }
    out.push_str(&text[position..]);
    if !names.is_empty() {
        return Err(anyhow!("an unbalanced settings block"));
    }
    retype(&out, configuration)
}

/// `cfg:` types become `<TypeId>` uuids; within a run of type siblings the
/// builtin `<Type>`s come first and the `TypeId`s follow, sorted.
fn retype(document: &str, configuration: &ListConfiguration<'_>) -> Result<String> {
    let type_open = format!("<Type xmlns=\"{CORE}\">");
    let set_open = format!("<TypeSet xmlns=\"{CORE}\">");
    let mut out = String::with_capacity(document.len());
    let mut position = 0usize;
    loop {
        let next = [type_open.as_str(), set_open.as_str()]
            .iter()
            .filter_map(|open| document[position..].find(open).map(|at| position + at))
            .min();
        let Some(start) = next else {
            out.push_str(&document[position..]);
            break;
        };
        out.push_str(&document[position..start]);
        // Collect the run of consecutive type siblings.
        let mut members = Vec::<(bool, String, String)>::new(); // (is set, value, separator)
        let mut cursor = start;
        loop {
            let (is_set, open) = if document[cursor..].starts_with(&type_open) {
                (false, &type_open)
            } else if document[cursor..].starts_with(&set_open) {
                (true, &set_open)
            } else {
                break;
            };
            let close = if is_set { "</TypeSet>" } else { "</Type>" };
            let value_start = cursor + open.len();
            let value_end = document[value_start..]
                .find(close)
                .map(|at| value_start + at)
                .ok_or_else(|| anyhow!("an unclosed type"))?;
            let value = document[value_start..value_end].to_string();
            let after = value_end + close.len();
            let separator_len = document[after..]
                .find(|c: char| !c.is_whitespace())
                .unwrap_or(document.len() - after);
            let separator = document[after..after + separator_len].to_string();
            members.push((is_set, value, separator));
            cursor = after + separator_len;
        }
        let separators = members
            .iter()
            .map(|(_, _, separator)| separator.clone())
            .collect::<Vec<_>>();
        let mut builtin = Vec::new();
        let mut references = Vec::<(String, String)>::new();
        for (is_set, value, _) in &members {
            let value = value.trim();
            if let Some(name) = value.strip_prefix("cfg:") {
                let id = if *is_set {
                    match platform_type_set(name) {
                        Some(id) => id.to_string(),
                        None => (configuration.type_id)(name, true)?,
                    }
                } else {
                    (configuration.type_id)(name, false)?
                };
                references.push((
                    id.clone(),
                    format!("<TypeId xmlns=\"{CORE}\">{id}</TypeId>"),
                ));
            } else if *is_set {
                return Err(anyhow!("a builtin type set {value} is not measured"));
            } else {
                builtin.push(format!("<Type xmlns=\"{CORE}\">{value}</Type>"));
            }
        }
        references.sort_by(|left, right| left.0.cmp(&right.0));
        let ordered = builtin
            .into_iter()
            .chain(references.into_iter().map(|(_, text)| text))
            .collect::<Vec<_>>();
        for (text, separator) in ordered.iter().zip(separators.iter()) {
            out.push_str(text);
            out.push_str(separator);
        }
        position = cursor;
    }
    Ok(out)
}

// ----------------------------------------------------------------- the bag

/// The `<Settings xsi:type="DynamicList">` block of an attribute, inner text.
fn settings_inner<'a>(form: &'a str, attribute: &str) -> Result<&'a str> {
    let marker = format!("<Attribute name=\"{attribute}\"");
    let at = form
        .find(&marker)
        .ok_or_else(|| anyhow!("the dynamic list {attribute} is not in Form.xml"))?;
    let open = "<Settings xsi:type=\"DynamicList\">";
    let start = form[at..]
        .find(open)
        .map(|offset| at + offset + open.len())
        .ok_or_else(|| {
            anyhow::Error::msg(crate::MissingFormService(format!(
                "the dynamic list {attribute} has no settings"
            )))
        })?;
    let end = form[start..]
        .find("</Settings>")
        .map(|offset| start + offset)
        .ok_or_else(|| anyhow!("the dynamic list {attribute}'s settings do not close"))?;
    Ok(&form[start..end])
}

/// The depth-0 elements of a fragment: name and raw text, with the leading
/// indentation of their line.
fn direct_children(inner: &str) -> Result<Vec<(String, String)>> {
    let tags = scan_tags(inner)?;
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<(String, usize)> = None;
    let start_with_indent = |start| {
        let line = inner[..start].rfind('\n').map_or(0, |at| at + 1);
        if inner[line..start].trim().is_empty() {
            line
        } else {
            start
        }
    };
    for tag in &tags {
        if tag.closing {
            depth = depth.saturating_sub(1);
            if depth == 0
                && let Some((name, start)) = current.take()
            {
                out.push((name, inner[start_with_indent(start)..tag.end].to_string()));
            }
            continue;
        }
        if depth == 0 {
            if tag.self_closing {
                let start = start_with_indent(tag.start);
                out.push((tag.name.clone(), inner[start..tag.end].to_string()));
                continue;
            }
            current = Some((tag.name.clone(), tag.start));
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    Ok(out)
}

fn unescape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let resolved = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match resolved {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The character data of a simple element.
fn text_of(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some(open_end) = trimmed.find('>') else {
        return String::new();
    };
    if trimmed[..open_end].ends_with('/') {
        return String::new();
    }
    let Some(close) = trimmed.rfind("</") else {
        return String::new();
    };
    unescape_text(&trimmed[open_end + 1..close])
}

fn inner_of(raw: &str) -> Option<&str> {
    let open_start = raw.find('<')?;
    let open_end = raw[open_start..].find('>')? + open_start;
    if raw[..open_end].ends_with('/') {
        return None;
    }
    let close = raw.rfind("</")?;
    Some(&raw[open_end + 1..close])
}

type XmlChildren = [(String, String)];

const CATALOG: &str = "Catalog";
const DOCUMENT: &str = "Document";
const ATTRIBUTE: &str = "Attribute";
const FOLDER_HIERARCHY: &str = "HierarchyFoldersAndItems";
const DELETION_MARK: &str = "DeletionMark";

fn element<'a>(children: &'a XmlChildren, name: &str) -> Option<&'a str> {
    children
        .iter()
        .find(|(child, _)| child == name)
        .map(|(_, raw)| raw.as_str())
}

fn scalar(children: &XmlChildren, name: &str) -> Option<String> {
    element(children, name).map(text_of)
}

pub(crate) mod automatic {
    //! The searchable fields of a fresh list. Only bindings become
    //! entries, but each search also visits unbound names, including sections.

    use std::collections::{BTreeMap, BTreeSet};

    use ibcmd_form_body::MetadataTableStandardAttributes;
    use ibcmd_form_body::form_body::{
        FormDynamicListQuerySelection, form_dynamic_list_std_attribute_pairs,
        parse_form_dynamic_list_query_selection_diagnostic,
    };
    use ibcmd_form_schema::automatic_list as schema;
    use ibcmd_format_schema::{
        business_process, chart_of_characteristic_types as characteristics, document_journal,
        enum_object,
    };
    use ibcmd_metadata_source::{FormConfiguration, MetadataSource};
    use ibcmd_schema::accumulation_register as accumulation;
    use std::sync::Arc;

    use super::{
        CATALOG, DELETION_MARK, DOCUMENT, FOLDER_HIERARCHY, XmlChildren, direct_children, element,
        inner_of, scalar, settings_inner, text_of,
    };

    pub(super) fn children(parent: &XmlChildren, tag: &str) -> Option<Vec<(String, String)>> {
        let raw = element(parent, tag)?;
        direct_children(inner_of(raw).unwrap_or_default()).ok()
    }

    pub(super) fn object(xml: &str, kind: &str) -> Option<Vec<(String, String)>> {
        let root = direct_children(xml).ok()?;
        children(&children(&root, "MetaDataObject")?, kind)
    }

    pub(super) fn identifier(name: &str) -> bool {
        !name.is_empty() && name.chars().all(|c| c == '_' || c.is_alphanumeric())
    }

    pub(super) fn common_fields(
        xml: &str,
        name: &str,
        fields: &mut BTreeMap<String, Vec<String>>,
    ) -> Option<()> {
        let attr = object(xml, schema::COMMON_ATTRIBUTE)?;
        let props = children(&attr, "Properties")?;
        if scalar(&props, "Name")? != name {
            return None;
        }
        if schema::automatic_separator(
            &scalar(&props, "AutoUse")?,
            &scalar(&props, "DataSeparation")?,
            &scalar(&props, "SeparatedDataUse")?,
        )? {
            return Some(());
        }
        for (tag, raw) in children(&props, "Content")? {
            if tag != schema::CONTENT_ITEM {
                return None;
            }
            let item = direct_children(inner_of(&raw)?).ok()?;
            if schema::explicit_use(&scalar(&item, "xr:Use")?)? {
                fields
                    .entry(scalar(&item, "xr:Metadata")?)
                    .or_default()
                    .push(name.to_owned());
            }
        }
        Some(())
    }

    fn read_configuration(source: &dyn MetadataSource) -> Option<Arc<FormConfiguration>> {
        let xml = source.configuration_xml().ok()?;
        let configuration = object(std::str::from_utf8(&xml).ok()?, "Configuration")?;
        let props = children(&configuration, "Properties")?;
        // An extension's UUID cannot stand in for the base UUID in form URNs.
        if element(&props, "ConfigurationExtensionPurpose").is_some()
            || element(&props, "ObjectBelonging").is_some()
        {
            return None;
        }
        let script_variant = scalar(&props, "ScriptVariant")?;
        let common_attributes = children(&configuration, "ChildObjects").map(|items| {
            items
                .into_iter()
                .filter(|(tag, _)| tag == schema::COMMON_ATTRIBUTE)
                .map(|(_, raw)| text_of(&raw))
                .collect()
        });
        Some(Arc::new(FormConfiguration {
            script_variant,
            common_attributes,
        }))
    }

    pub(crate) fn configuration(source: &dyn MetadataSource) -> Option<Arc<FormConfiguration>> {
        let memo = source
            .interface_memo()
            .lock()
            .ok()?
            .form_configuration
            .clone();
        memo.get_or_init(|| read_configuration(source)).clone()
    }

    fn read_common_fields(source: &dyn MetadataSource) -> Option<BTreeMap<String, Vec<String>>> {
        let root = source.source_root();
        let config = configuration(source)?;
        if config.script_variant != schema::RUSSIAN_SCRIPT {
            return None;
        }
        let mut fields = BTreeMap::new();
        for name in config.common_attributes.as_ref()? {
            if !identifier(name) {
                return None;
            }
            let path = root.join("CommonAttributes").join(format!("{name}.xml"));
            let xml = source.read_source(&path).ok()?;
            common_fields(std::str::from_utf8(&xml).ok()?, name, &mut fields)?;
        }
        Some(fields)
    }

    pub(super) fn extend_common_fields(
        source: &dyn MetadataSource,
        table: &str,
        fields: &mut BTreeSet<String>,
    ) -> Option<()> {
        // Release the shared memo lock before reading metadata. Concurrent
        // writers await the same initialization, including a refusal.
        let memo = source
            .interface_memo()
            .lock()
            .ok()?
            .list_common_fields
            .clone();
        let index = memo.get_or_init(|| read_common_fields(source)).as_ref()?;
        if let Some(names) = index.get(table) {
            fields.extend(names.iter().cloned());
        }
        Some(())
    }

    pub(crate) fn table_fields(xml: &str, kind: &str, name: &str) -> Option<BTreeSet<String>> {
        table_fields_for_search(xml, kind, name, false)
    }

    pub(super) fn table_fields_for_search(
        xml: &str,
        kind: &str,
        name: &str,
        plain_settings: bool,
    ) -> Option<BTreeSet<String>> {
        let table = object(xml, kind)?;
        let props = children(&table, "Properties")?;
        if scalar(&props, "Name")? != name {
            return None;
        }
        let mut declared = MetadataTableStandardAttributes::default();
        let standard: &[&str] = match kind {
            CATALOG => {
                declared.code_length = Some(scalar(&props, "CodeLength")?.parse().ok()?);
                declared.description_length =
                    Some(scalar(&props, "DescriptionLength")?.parse().ok()?);
                declared.owned = Some(!children(&props, "Owners")?.is_empty());
                declared.hierarchical = Some(scalar(&props, "Hierarchical")?.parse().ok()?);
                declared.folder_hierarchy =
                    Some(scalar(&props, "HierarchyType")? == FOLDER_HIERARCHY);
                &[
                    "Code",
                    DELETION_MARK,
                    "Description",
                    schema::IS_FOLDER,
                    schema::OWNER,
                    schema::PARENT,
                    "Predefined",
                    "PredefinedDataName",
                    "Ref",
                ]
            }
            DOCUMENT => match scalar(&props, "NumberLength")?.parse::<u32>().ok()? {
                0 if plain_settings => &["Date", DELETION_MARK, "PointInTime", "Posted", "Ref"],
                0 => return None,
                _ => &[
                    "Date",
                    DELETION_MARK,
                    "Number",
                    "PointInTime",
                    "Posted",
                    "Ref",
                ],
            },
            document_journal::KIND if plain_settings => {
                &["Date", DELETION_MARK, "Number", "Posted", "Ref", "Type"]
            }
            enum_object::KIND if plain_settings => &["Order", "Ref"],
            accumulation::KIND if plain_settings => {
                match scalar(&props, "RegisterType")?.as_str() {
                    accumulation::BALANCE => &[
                        "Active",
                        "LineNumber",
                        "Period",
                        schema::POINT_IN_TIME,
                        "Recorder",
                        "RecordType",
                    ],
                    accumulation::TURNOVERS => &[
                        "Active",
                        "LineNumber",
                        "Period",
                        schema::POINT_IN_TIME,
                        "Recorder",
                    ],
                    _ => return None,
                }
            }
            business_process::KIND if plain_settings => {
                if scalar(&props, "NumberLength")?.parse::<u32>().ok()? == 0 {
                    return None;
                }
                &[
                    "Completed",
                    "Date",
                    DELETION_MARK,
                    "HeadTask",
                    "Number",
                    "Ref",
                    "Started",
                ]
            }
            characteristics::KIND if plain_settings => {
                declared.code_length = Some(scalar(&props, "CodeLength")?.parse().ok()?);
                declared.description_length =
                    Some(scalar(&props, "DescriptionLength")?.parse().ok()?);
                declared.hierarchical = Some(scalar(&props, "Hierarchical")?.parse().ok()?);
                &[
                    "Code",
                    DELETION_MARK,
                    "Description",
                    schema::IS_FOLDER,
                    schema::PARENT,
                    "Predefined",
                    "PredefinedDataName",
                    "Ref",
                    "ValueType",
                ]
            }
            schema::REGISTER => {
                let period = scalar(&props, "InformationRegisterPeriodicity")?;
                declared.periodical = Some(schema::register_period(&period)?);
                match scalar(&props, "WriteMode")?.as_str() {
                    schema::INDEPENDENT => &["Period"],
                    schema::RECORDER_SUBORDINATE if plain_settings && period == schema::SECOND => {
                        &["Active", "LineNumber", "Period", "Recorder"]
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let mut fields = standard
            .iter()
            .copied()
            .filter(|field| declared.declares(field))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        for (tag, raw) in children(&table, "ChildObjects")? {
            if !(schema::table_member(&tag)
                || kind == document_journal::KIND && tag == schema::JOURNAL_COLUMN)
            {
                continue;
            }
            let member = direct_children(inner_of(&raw)?).ok()?;
            let props = children(&member, "Properties")?;
            if let Some(password) = scalar(&props, "PasswordMode")
                && password.parse::<bool>().ok()?
            {
                continue;
            }
            if !fields.insert(scalar(&props, "Name")?) {
                return None;
            }
        }
        Some(fields)
    }

    /// Use result names verbatim, including implicit document paths that
    /// bind by their localized name. Require the key projections so
    /// that an implicit field cannot change the ranks.
    pub(super) fn projected_fields(
        query: &FormDynamicListQuerySelection,
        reference: &str,
        xml: &str,
    ) -> Option<BTreeSet<String>> {
        let (kind, name) = reference.split_once('.')?;
        let [(Some(source), Some(alias))] = query.sources().as_slice() else {
            return None;
        };
        if source != reference || !query.complete_projection(kind == DOCUMENT, true) {
            return None;
        }
        let fields = query.aliases();
        let pairs = form_dynamic_list_std_attribute_pairs(kind)?;
        if pairs.iter().any(|(_, english)| fields.contains(*english)) {
            return None;
        }
        let mut projected = BTreeSet::new();
        let alias = alias.to_lowercase();
        for (owner, field, _) in query.plain_path_occurrences() {
            if owner.to_lowercase() != alias {
                return None;
            }
            if let Some((_, canonical)) = pairs.iter().find(|(local, english)| {
                field.to_lowercase() == local.to_lowercase() || field.eq_ignore_ascii_case(english)
            }) && !projected.insert(*canonical)
            {
                return None;
            }
        }
        let table = object(xml, kind)?;
        let props = children(&table, "Properties")?;
        if scalar(&props, "Name")? != name {
            return None;
        }
        let required: &[&str] = match kind {
            CATALOG => {
                if scalar(&props, "Hierarchical")?.parse::<bool>().ok()?
                    && !(projected.contains(schema::PARENT)
                        && projected.contains(schema::IS_FOLDER))
                {
                    return None;
                }
                if !children(&props, "Owners")?.is_empty() && !projected.contains(schema::OWNER) {
                    return None;
                }
                &["Ref", DELETION_MARK]
            }
            DOCUMENT => &["Ref", DELETION_MARK, "Date", "Posted", "Number"],
            schema::REGISTER if scalar(&props, "WriteMode")? == schema::INDEPENDENT => {
                for (tag, raw) in children(&table, "ChildObjects")? {
                    if tag == schema::DIMENSION {
                        let dimension = direct_children(inner_of(&raw)?).ok()?;
                        let name = scalar(&children(&dimension, "Properties")?, "Name")?;
                        if !fields.contains(&name) {
                            return None;
                        }
                    }
                }
                let period = scalar(&props, "InformationRegisterPeriodicity")?;
                if schema::register_period(&period)? {
                    &["Period"]
                } else {
                    &[]
                }
            }
            _ => return None,
        };
        required
            .iter()
            .all(|name| projected.contains(*name))
            .then(|| fields.clone())
    }

    pub(crate) fn fields(
        form: &str,
        attribute: &str,
        source: &dyn MetadataSource,
    ) -> Option<BTreeSet<String>> {
        let settings = direct_children(settings_inner(form, attribute).ok()?).ok()?;
        if scalar(&settings, "AutoFillAvailableFields")
            .map(|flag| flag.parse::<bool>())
            .transpose()
            .ok()?
            == Some(false)
            || element(&settings, "CalculatedField").is_some()
        {
            return None;
        }
        let manual = scalar(&settings, "ManualQuery")?.parse::<bool>().ok()?;
        let table = scalar(&settings, "MainTable").unwrap_or_default();
        let query = if manual {
            if configuration(source)?.script_variant != schema::RUSSIAN_SCRIPT {
                return None;
            }
            let text = scalar(&settings, "QueryText")?;
            let query = parse_form_dynamic_list_query_selection_diagnostic(&text)?;
            if query.sources().len() != 1 {
                return None;
            }
            if table.is_empty() {
                if !query.complete_projection(false, false) {
                    return None;
                }
                // Without a main table there is no standard-field owner.
                // Avoid names for which the fallback could supply a twin.
                return query
                    .aliases()
                    .iter()
                    .all(|name| !name.is_ascii())
                    .then(|| query.aliases().clone());
            }
            Some(query)
        } else {
            None
        };
        let (kind, name) = table.split_once('.')?;
        if !matches!(kind, CATALOG | DOCUMENT | schema::REGISTER) || !identifier(name) {
            return None;
        }
        if query
            .as_ref()
            .is_some_and(|query| !query.complete_projection(kind == DOCUMENT, true))
        {
            return None;
        }
        let path = source
            .source_root()
            .join(format!("{kind}s"))
            .join(format!("{name}.xml"));
        let xml = source.read_source(&path).ok()?;
        let xml = std::str::from_utf8(&xml).ok()?;
        if let Some(query) = query {
            return projected_fields(&query, &table, xml);
        }
        let mut fields = table_fields(xml, kind, name)?;
        extend_common_fields(source, &table, &mut fields)?;
        Some(fields)
    }
}

pub(crate) mod available {
    //! Additional field searches on fresh lists. Result names belong to the
    //! outer SELECT. Only a projection from the main source supplies a system key.

    use std::collections::BTreeSet;

    use ibcmd_form_body::form_body::{
        FormDynamicListQuerySelection, form_dynamic_list_std_attribute_pairs,
        parse_form_dynamic_list_query_selection_diagnostic,
    };
    use ibcmd_form_schema::automatic_list as schema;
    use ibcmd_format_schema::{
        business_process, chart_of_characteristic_types as characteristics, document_journal,
        enum_object, exchange_plan, task,
    };
    use ibcmd_metadata_source::MetadataSource;
    use ibcmd_schema::accumulation_register as accumulation;

    use super::automatic::{
        children, configuration, extend_common_fields, identifier, object, table_fields,
        table_fields_for_search,
    };
    use super::{
        CATALOG, DEFAULT_PICTURE, DELETION_MARK, DOCUMENT, FOLDER_HIERARCHY, FieldMap, ListPath,
        XmlChildren, direct_children, element, inner_of, pseudo_id, scalar, settings_inner,
    };

    const FIELD: &str = "Field";
    const CALCULATED: &str = "CalculatedField";
    const REFERENCE: &str = "Ref";

    #[derive(Default)]
    pub(super) struct Declarations {
        named: BTreeSet<String>,
        hidden: BTreeSet<String>,
        pub(super) calculated: BTreeSet<String>,
    }

    impl Declarations {
        pub(super) fn read(settings: &XmlChildren) -> Option<Self> {
            let mut fields = Self::default();
            let pairs = scalar(settings, "MainTable")
                .and_then(|table| form_dynamic_list_std_attribute_pairs(table.split_once('.')?.0))
                .unwrap_or_default();
            for (tag, raw) in settings {
                if tag != FIELD && tag != CALCULATED {
                    continue;
                }
                let field = direct_children(inner_of(raw)?).ok()?;
                let name = scalar(&field, "dcssch:dataPath")?;
                if tag == CALCULATED {
                    // Even an unselected key can claim its secondary name.
                    // A control and an appearance operand may then disagree
                    // about which field owns it.
                    let lower = name.to_lowercase();
                    if !identifier(&name)
                        || pseudo_id(&name).is_some()
                        || pairs.iter().any(|(ru, en)| {
                            name.eq_ignore_ascii_case(en) || lower == ru.to_lowercase()
                        })
                        || !fields.calculated.insert(name.clone())
                    {
                        return None;
                    }
                } else if scalar(&field, "dcssch:field")? != name
                    || !fields.named.insert(name.clone())
                {
                    return None;
                }
                if element(&field, "dcssch:useRestriction").is_some() {
                    let restriction = children(&field, "dcssch:useRestriction")?;
                    if scalar(&restriction, "dcssch:field")
                        .map(|value| value.parse::<bool>())
                        .transpose()
                        .ok()?
                        == Some(true)
                    {
                        if tag == CALCULATED {
                            return None;
                        }
                        fields.hidden.insert(name);
                    }
                }
            }
            Some(fields)
        }
    }

    fn main_alias<'a>(
        query: &'a FormDynamicListQuerySelection,
        reference: &str,
    ) -> Option<&'a str> {
        let ((table, alias), others) = query.sources().split_first()?;
        let alias = alias
            .as_deref()
            .or_else(|| query.alias_before_extension())?;
        if table.as_deref()? != reference
            || query.has_braced_self_join()
            || others.iter().any(|(table, other)| {
                table
                    .as_ref()
                    .is_some_and(|s| s.to_lowercase() == reference.to_lowercase())
                    || other
                        .as_ref()
                        .is_some_and(|s| s.to_lowercase() == alias.to_lowercase())
            })
        {
            return None;
        }
        Some(alias)
    }

    fn missing_keys(
        xml: &str,
        reference: &str,
        projected: &BTreeSet<String>,
        query: &FormDynamicListQuerySelection,
        decl: &Declarations,
    ) -> Option<BTreeSet<String>> {
        let (kind, name) = reference.split_once('.')?;
        let table = object(xml, kind)?;
        let props = children(&table, "Properties")?;
        if scalar(&props, "Name")? != name {
            return None;
        }
        let sections = query.section_stars();
        if !sections.is_empty() {
            if !matches!(kind, CATALOG | DOCUMENT) {
                return None;
            }
            let mut declared = BTreeSet::new();
            for (tag, raw) in children(&table, "ChildObjects")? {
                if tag == schema::SECTION {
                    let section = direct_children(inner_of(&raw)?).ok()?;
                    let props = children(&section, "Properties")?;
                    declared.insert(scalar(&props, "Name")?);
                }
            }
            if sections.iter().any(|(_, name)| !declared.contains(name)) {
                return None;
            }
        }
        let mut keys = BTreeSet::new();
        match kind {
            CATALOG => {
                let owned = !children(&props, "Owners")?.is_empty();
                let hierarchy = scalar(&props, "Hierarchical")?.parse::<bool>().ok()?;
                if owned && !projected.contains(schema::OWNER) {
                    return None;
                }
                if !projected.contains(REFERENCE) {
                    if owned
                        || hierarchy
                        || query.sources().len() != 1
                        || !query.complete_projection(false, true)
                        || !decl.calculated.is_empty()
                    {
                        return None;
                    }
                    keys.insert(REFERENCE.to_owned());
                }
                keys.insert(DELETION_MARK.to_owned());
                if hierarchy {
                    keys.insert(schema::PARENT.to_owned());
                    if scalar(&props, "HierarchyType")? == FOLDER_HIERARCHY {
                        keys.insert(schema::IS_FOLDER.to_owned());
                    }
                }
            }
            exchange_plan::KIND | characteristics::KIND if projected.contains(REFERENCE) => {
                keys.insert(DELETION_MARK.to_owned());
                if kind == characteristics::KIND
                    && scalar(&props, "Hierarchical")?.parse::<bool>().ok()?
                {
                    keys.extend([schema::PARENT, schema::IS_FOLDER].map(String::from));
                }
            }
            DOCUMENT | document_journal::KIND if projected.contains(REFERENCE) => {
                keys.extend([DELETION_MARK, "Date", "Posted"].map(String::from));
            }
            business_process::KIND | task::KIND if projected.contains(REFERENCE) => {
                keys.extend([DELETION_MARK, "Date"].map(String::from));
            }
            accumulation::KIND => {
                let register_type = scalar(&props, "RegisterType")?;
                if !matches!(
                    register_type.as_str(),
                    accumulation::BALANCE | accumulation::TURNOVERS
                ) {
                    return None;
                }
                keys.extend(["Period", "Recorder", "LineNumber"].map(String::from));
            }
            schema::REGISTER if scalar(&props, "WriteMode")? == schema::INDEPENDENT => {
                let projected = projected
                    .iter()
                    .map(|name| name.to_lowercase())
                    .collect::<BTreeSet<_>>();
                for (tag, raw) in children(&table, "ChildObjects")? {
                    if tag == schema::DIMENSION {
                        let dimension = direct_children(inner_of(&raw)?).ok()?;
                        let name = scalar(&children(&dimension, "Properties")?, "Name")?;
                        if projected.contains(&name.to_lowercase()) {
                            continue;
                        }
                        // A selection extension can change the available
                        // dimensions. Braced filters and joins leave them
                        // in the search even when they are not projected.
                        if query.extension().is_some() {
                            return None;
                        }
                        keys.insert(name);
                    }
                }
                if schema::register_period(&scalar(&props, "InformationRegisterPeriodicity")?)? {
                    keys.insert("Period".to_owned());
                }
            }
            _ => return None,
        }
        keys.retain(|key| !projected.contains(key));
        Some(keys)
    }

    // In a document query a plain member of the joined physical register
    // keeps its result name. Only the main table contributes omitted keys.
    fn joined_register_member(
        query: &FormDynamicListQuerySelection,
        reference: &str,
        decl: &Declarations,
        owner: &str,
        field: &str,
    ) -> bool {
        let [_, (Some(table), Some(alias))] = query.sources().as_slice() else {
            return false;
        };
        let Some((schema::REGISTER, name)) = table.split_once('.') else {
            return false;
        };
        matches!(reference.split_once('.'), Some((DOCUMENT, _)))
            && identifier(name)
            && alias.to_lowercase() == owner.to_lowercase()
            && !query.has_extensions()
            && decl.calculated.is_empty()
            && decl.hidden.is_empty()
            && [DOCUMENT, schema::REGISTER].into_iter().all(|kind| {
                form_dynamic_list_std_attribute_pairs(kind).is_some_and(|pairs| {
                    pairs.iter().all(|(ru, en)| {
                        !field.eq_ignore_ascii_case(en) && field.to_lowercase() != ru.to_lowercase()
                    })
                })
            })
    }

    pub(super) fn projection(
        query: &FormDynamicListQuerySelection,
        reference: &str,
        xml: &str,
        decl: &Declarations,
    ) -> Option<BTreeSet<String>> {
        let implicit = query.implicit_results()?;
        // A query-only union exposes the first SELECT's explicit result
        // names. No table key or implicit spelling is inferred across arms.
        if query.has_union()
            && (!reference.is_empty() || !implicit.is_empty() || !decl.calculated.is_empty())
        {
            return None;
        }
        if query.star_with_parameter() {
            let (kind, name) = reference.split_once('.')?;
            let [Some(owner)] = query.stars().as_slice() else {
                return None;
            };
            if kind != schema::REGISTER
                || query.sources().len() != 1
                || owner != main_alias(query, reference)?
                || !decl.named.is_empty()
                || !decl.calculated.is_empty()
            {
                return None;
            }
            let mut fields = table_fields(xml, kind, name)?;
            let parameter = query.aliases().first()?;
            if pseudo_id(parameter).is_some() || !fields.insert(parameter.clone()) {
                return None;
            }
            return Some(fields);
        }
        if !query.stars().is_empty() {
            return None;
        }
        let mut fields = query.aliases().clone();
        let (alias, pairs) = if reference.is_empty() {
            if fields
                .iter()
                .chain(&decl.calculated)
                .any(|name| name.is_ascii())
            {
                return None;
            }
            (None, &[][..])
        } else {
            let (kind, _) = reference.split_once('.')?;
            if kind == schema::REGISTER && query.has_extensions() && !decl.calculated.is_empty() {
                return None;
            }
            if !matches!(kind, CATALOG | DOCUMENT | schema::REGISTER)
                && (!decl.calculated.is_empty() || !decl.hidden.is_empty())
            {
                return None;
            }
            let pairs = form_dynamic_list_std_attribute_pairs(kind)?;
            if pairs
                .iter()
                .any(|(_, en)| fields.iter().any(|field| field.eq_ignore_ascii_case(en)))
            {
                return None;
            }
            (Some(main_alias(query, reference)?.to_lowercase()), pairs)
        };
        if query
            .section_stars()
            .iter()
            .any(|(owner, _)| alias.as_ref() != Some(&owner.to_lowercase()))
        {
            return None;
        }
        let mut projected = BTreeSet::new();
        for (owner, field, result) in query.plain_path_occurrences() {
            if schema::presentation_field(field) {
                fields.remove(result);
                continue;
            }
            let unassigned = implicit.contains(result) && !decl.named.contains(result);
            if alias.as_ref() != Some(&owner.to_lowercase()) {
                if unassigned && !joined_register_member(query, reference, decl, owner, field) {
                    return None;
                }
                continue;
            }
            let standard = pairs.iter().find(|(ru, en)| {
                field.eq_ignore_ascii_case(en) || field.to_lowercase() == ru.to_lowercase()
            });
            if let Some((_, canonical)) = standard {
                projected.insert((*canonical).to_owned());
                if unassigned {
                    fields.remove(result);
                    if !fields.insert((*canonical).to_owned()) {
                        return None;
                    }
                }
            } else {
                projected.insert(field.clone());
            }
        }
        let missing = if reference.is_empty() {
            BTreeSet::new()
        } else {
            missing_keys(xml, reference, &projected, query, decl)?
        };
        if !missing.is_empty() {
            let mut claimed = decl
                .hidden
                .iter()
                .chain(&fields)
                .map(|field| field.to_lowercase())
                .collect::<BTreeSet<_>>();
            for key in missing {
                let local = pairs.iter().find(|(_, en)| *en == key).map(|(ru, _)| *ru);
                // A restriction on an omitted key is not a projection.
                // Native import can even reject the other control paths.
                if !claimed.insert(key.to_lowercase())
                    || local.is_some_and(|ru| !claimed.insert(ru.to_lowercase()))
                {
                    return None;
                }
                let name = local.filter(|ru| decl.named.contains(*ru)).unwrap_or(&key);
                fields.insert(name.to_owned());
            }
        }
        fields.retain(|field| !decl.hidden.contains(field));
        if fields.is_empty() || fields.iter().any(|name| pseudo_id(name).is_some()) {
            return None;
        }
        Some(fields)
    }

    pub(super) fn manual_map(
        query: &FormDynamicListQuerySelection,
        table: &str,
        xml: &str,
        decl: &Declarations,
        parameter: bool,
        references: &[(bool, ListPath)],
    ) -> Option<FieldMap> {
        // DefaultPicture keeps its fixed ID across union arms. A real
        // failed lookup would also need the parameter state of each arm.
        if (query.has_union()
            && references
                .iter()
                .any(|(_, path)| path.marker && path.rest != DEFAULT_PICTURE))
            || (query.star_with_parameter() && parameter)
        {
            return None;
        }
        let group = if parameter {
            Some(true)
        } else {
            query.parameter_group()
        };
        let fields = projection(query, table, xml, decl)?;
        let pairs = table
            .split_once('.')
            .and_then(|(kind, _)| form_dynamic_list_std_attribute_pairs(kind))
            .unwrap_or_default();
        FieldMap::from_search_fields(fields, references, group, &decl.calculated, pairs)
    }

    pub(crate) fn map(
        form: &str,
        attribute: &str,
        source: &dyn MetadataSource,
        references: &[(bool, ListPath)],
    ) -> Option<FieldMap> {
        let settings = direct_children(settings_inner(form, attribute).ok()?).ok()?;
        let manual = scalar(&settings, "ManualQuery")?.parse::<bool>().ok()?;
        if manual && configuration(source)?.script_variant != schema::RUSSIAN_SCRIPT {
            return None;
        }
        if scalar(&settings, "AutoFillAvailableFields")
            .is_some_and(|flag| flag.parse::<bool>() != Ok(true))
        {
            return None;
        }
        let decl = Declarations::read(&settings)?;
        let table = scalar(&settings, "MainTable").unwrap_or_default();
        let parameter = element(&settings, "Parameter").is_some();
        let query = if manual {
            let text = scalar(&settings, "QueryText")?;
            let query = parse_form_dynamic_list_query_selection_diagnostic(&text)?;
            query.implicit_results()?;
            if (query.has_union() && !table.is_empty())
                || (!query.stars().is_empty() && !query.star_with_parameter())
            {
                return None;
            }
            Some(query)
        } else {
            if parameter || !decl.named.is_empty() {
                return None;
            }
            None
        };
        let xml = if table.is_empty() {
            None
        } else {
            let (kind, name) = table.split_once('.')?;
            let supported = match kind {
                CATALOG
                | DOCUMENT
                | schema::REGISTER
                | document_journal::KIND
                | business_process::KIND
                | accumulation::KIND
                | characteristics::KIND => true,
                task::KIND | exchange_plan::KIND => manual,
                enum_object::KIND => !manual,
                _ => false,
            };
            if !supported || !identifier(name) {
                return None;
            }
            let folder =
                ibcmd_format_schema::metadata_kind::configuration_object_source_folder(kind)?;
            let path = source
                .source_root()
                .join(folder)
                .join(format!("{name}.xml"));
            Some(source.read_source(&path).ok()?)
        };
        let xml = std::str::from_utf8(xml.as_deref().unwrap_or_default()).ok()?;
        if let Some(query) = query {
            return manual_map(&query, &table, xml, &decl, parameter, references);
        }
        let (kind, name) = table.split_once('.')?;
        // PointInTime consumes a rank. The movement reader does not
        // expose the corresponding secondary spelling for direct paths.
        if kind == accumulation::KIND
            && references.iter().any(|(_, path)| {
                path.rest.eq_ignore_ascii_case(schema::POINT_IN_TIME)
                    || path.rest.to_lowercase() == schema::POINT_IN_TIME_RU.to_lowercase()
            })
        {
            return None;
        }
        let mut fields = table_fields_for_search(xml, kind, name, decl.calculated.is_empty())?;
        extend_common_fields(source, &table, &mut fields)?;
        let pairs = form_dynamic_list_std_attribute_pairs(kind)?;
        FieldMap::from_search_fields(fields, references, Some(false), &decl.calculated, pairs)
    }
}

/// Diagnostics for a failed binding search. Calculated and manual fields
/// are supported only when the available-field search proves their IDs.
pub(crate) fn unresolved_fields_reason(form: Option<&str>, attribute: &str) -> &'static str {
    let Some(settings) = form
        .and_then(|form| settings_inner(form, attribute).ok())
        .and_then(|inner| direct_children(inner).ok())
    else {
        return "missing or unreadable list settings";
    };
    if scalar(&settings, "AutoFillAvailableFields").as_deref() == Some("false") {
        "AutoFillAvailableFields=false has no measured field mapping"
    } else if element(&settings, "CalculatedField").is_some() {
        "cannot establish field IDs with CalculatedField declarations"
    } else if scalar(&settings, "ManualQuery").as_deref() == Some("true") {
        "cannot establish the manual query projection and field IDs"
    } else {
        "cannot bind automatic fields to the stored table and common attributes"
    }
}

pub(crate) fn native_query_fields(
    form: &str,
    attribute: &str,
    source: Option<&dyn MetadataSource>,
) -> Option<BTreeSet<String>> {
    let children = direct_children(settings_inner(form, attribute).ok()?).ok()?;
    if scalar(&children, "AutoFillAvailableFields").as_deref() == Some("false")
        || element(&children, "CalculatedField").is_some()
    {
        return None;
    }
    match scalar(&children, "ManualQuery").as_deref() {
        Some("true") => manual_query_fields(&children),
        Some("false") => {
            let table = scalar(&children, "MainTable")?;
            let name = table.strip_prefix("Catalog.")?;
            if name.is_empty() || name.contains(['.', '/', '\\']) {
                return None;
            }
            let source = source?;
            let path = source
                .source_root()
                .join("Catalogs")
                .join(format!("{name}.xml"));
            let xml = source.read_source(&path).ok()?;
            catalog_query_fields(std::str::from_utf8(&xml).ok()?, name)
        }
        _ => None,
    }
}

/// Top-level fields of the manual queries whose native allocation is known.
/// The main table's unaliased standard fields use their canonical names.
fn manual_query_fields(children: &XmlChildren) -> Option<BTreeSet<String>> {
    use ibcmd_form_body::form_body::{
        form_dynamic_list_std_attribute_pairs, parse_form_dynamic_list_query_selection_diagnostic,
    };

    let query =
        parse_form_dynamic_list_query_selection_diagnostic(&scalar(children, "QueryText")?)?;
    if !query.stars().is_empty() || query.extension().is_some() || query.aliases().is_empty() {
        return None;
    }
    let mut fields = query.aliases().clone();
    if let Some(main_table) = scalar(children, "MainTable").filter(|name| !name.is_empty()) {
        let (kind, table) = main_table.split_once('.')?;
        if !matches!(kind, CATALOG | DOCUMENT) || table.contains('.') {
            return None;
        }
        let mut sources = query
            .sources()
            .iter()
            .filter(|(reference, _)| reference.as_deref() == Some(main_table.as_str()));
        let (_, source_alias) = sources.next()?;
        let source_alias = source_alias.as_deref()?.to_lowercase();
        if sources.next().is_some() {
            return None;
        }
        let pairs = form_dynamic_list_std_attribute_pairs(kind)?;
        let mut projects_deletion_mark = false;
        for (alias, name, result) in query.plain_path_occurrences() {
            if alias.to_lowercase() != source_alias {
                continue;
            }
            let Some((_, canonical)) = pairs.iter().find(|(local, canonical)| {
                name.to_lowercase() == local.to_lowercase() || name.eq_ignore_ascii_case(canonical)
            }) else {
                continue;
            };
            projects_deletion_mark |= *canonical == DELETION_MARK;
            if name.to_lowercase() == result.to_lowercase() && result != *canonical {
                if fields.contains(*canonical) {
                    return None;
                }
                fields.remove(result);
                fields.insert((*canonical).to_owned());
            }
        }
        // The implicit deletion marker is present even when the query
        // merely projects other fields from the main table.
        if !projects_deletion_mark {
            fields.insert(DELETION_MARK.to_owned());
        }
    } else if !query.sources().is_empty() {
        return None;
    }
    Some(fields)
}

/// An automatic catalog query searches the catalog's own scalar fields.
/// Owner-dependent queries have a separate, unmeasured field universe.
pub(crate) fn catalog_query_fields(xml: &str, name: &str) -> Option<BTreeSet<String>> {
    use ibcmd_form_body::MetadataTableStandardAttributes;

    let root = direct_children(xml).ok()?;
    let metadata = direct_children(inner_of(element(&root, "MetaDataObject")?)?).ok()?;
    let catalog = direct_children(inner_of(element(&metadata, CATALOG)?)?).ok()?;
    let properties = direct_children(inner_of(element(&catalog, "Properties")?)?).ok()?;
    if scalar(&properties, "Name")?.as_str() != name
        || element(&properties, "Owners")
            .and_then(inner_of)
            .is_some_and(|owners| !owners.trim().is_empty())
    {
        return None;
    }
    let declared = MetadataTableStandardAttributes {
        code_length: Some(scalar(&properties, "CodeLength")?.parse().ok()?),
        description_length: Some(scalar(&properties, "DescriptionLength")?.parse().ok()?),
        hierarchical: Some(scalar(&properties, "Hierarchical")?.parse().ok()?),
        folder_hierarchy: Some(scalar(&properties, "HierarchyType")? == FOLDER_HIERARCHY),
        ..Default::default()
    };
    let mut fields = [
        "Code",
        DELETION_MARK,
        "Description",
        "IsFolder",
        "Parent",
        "Predefined",
        "PredefinedDataName",
        "Ref",
    ]
    .into_iter()
    .filter(|field| declared.declares(field))
    .map(str::to_owned)
    .collect::<BTreeSet<_>>();
    if let Some(children) = element(&catalog, "ChildObjects").and_then(inner_of) {
        for (_, child) in direct_children(children)
            .ok()?
            .into_iter()
            .filter(|(tag, _)| tag == ATTRIBUTE)
        {
            let attribute = direct_children(inner_of(&child)?).ok()?;
            let properties = direct_children(inner_of(element(&attribute, "Properties")?)?).ok()?;
            if scalar(&properties, "PasswordMode").as_deref() != Some("true") {
                fields.insert(scalar(&properties, "Name")?);
            }
        }
    }
    Some(fields)
}

pub(super) fn document_field(kind: &str, document: &str) -> String {
    let mut payload = vec![0xEF, 0xBB, 0xBF];
    payload.extend_from_slice(document.as_bytes());
    let token = if kind == KIND_APPEARANCE {
        asset_base64_token(&payload)
    } else {
        platform_base64_token(&payload)
    };
    format!("{{\"#\",{kind},{token}}}")
}

const DOCUMENT_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n";

/// A DCS settings storage document: the `Form.xml` children re-spelled under
/// a root whose default namespace is the settings namespace.
fn dcs_document(
    root: &str,
    blocks: &[(String, usize)],
    configuration: &ListConfiguration<'_>,
) -> Result<String> {
    let open = format!("<{root} xmlns=\"{DCSSET}\" xmlns:xs=\"{XS}\" xmlns:xsi=\"{XSI}\"");
    if blocks.is_empty() {
        return Ok(format!("{DOCUMENT_HEAD}{open}/>"));
    }
    let mut body = String::new();
    for (raw, shift) in blocks {
        body.push_str(&convert_block(raw, configuration, DCSSET, *shift, false)?);
        body.push_str("\r\n");
    }
    Ok(format!("{DOCUMENT_HEAD}{open}>\r\n{body}</{root}>"))
}

fn children_blocks(inner: Option<&str>, shift: usize) -> Result<Vec<(String, usize)>> {
    let Some(inner) = inner else {
        return Ok(Vec::new());
    };
    Ok(direct_children(inner)?
        .into_iter()
        .map(|(_, raw)| (raw, shift))
        .collect())
}

/// `ServerState`: the `<Settings>` children `Field`, `Parameter` and
/// `CalculatedField` as a `<UniversalListServerOnlyState>` document, framed.
fn server_state(
    children: &[(String, String)],
    configuration: &ListConfiguration<'_>,
) -> Result<String> {
    let blocks = children
        .iter()
        .filter(|(name, _)| matches!(name.as_str(), "Field" | "Parameter" | "CalculatedField"))
        .collect::<Vec<_>>();
    let open =
        format!("<UniversalListServerOnlyState xmlns=\"\" xmlns:xs=\"{XS}\" xmlns:xsi=\"{XSI}\"");
    let document = if blocks.is_empty() {
        format!("{DOCUMENT_HEAD}{open}/>")
    } else {
        let mut body = String::new();
        for (_, raw) in blocks {
            body.push_str(&convert_block(raw, configuration, "", 3, true)?);
            body.push_str("\r\n");
        }
        format!("{DOCUMENT_HEAD}{open}>\r\n{body}</UniversalListServerOnlyState>")
    };
    let mut payload = vec![0xEF, 0xBB, 0xBF];
    payload.extend_from_slice(document.as_bytes());
    // The platform's chunking: a first run of two bytes, then runs of up to
    // 32 768; any chunking decodes the same.
    let mut raw = vec![0x41, 0xC1];
    let mut sizes = vec![payload.len().min(2)];
    let mut position = sizes[0];
    while position < payload.len() {
        let size = (payload.len() - position).min(32_768);
        sizes.push(size);
        position += size;
    }
    let mut position = 0usize;
    for size in sizes {
        if size < 256 {
            raw.push(0x9A);
            raw.push(size as u8);
        } else {
            raw.push(0x9B);
            raw.extend_from_slice(&(size as u16).to_le_bytes());
        }
        raw.extend_from_slice(&payload[position..position + size]);
        position += size;
    }
    raw.extend_from_slice(b"  ");
    Ok(format!("{{\"S\",\"{}\"}}", grouped_base64(&raw)))
}

use ibcmd_format_schema::form_commands::{
    DYNAMIC_LIST_DEFAULT_APPEARANCE_ID as DEFAULT_APPEARANCE_ID,
    DYNAMIC_LIST_DEFAULT_FILTER_ID as DEFAULT_FILTER_ID,
    DYNAMIC_LIST_DEFAULT_ORDER_ID as DEFAULT_ORDER_ID,
    DYNAMIC_LIST_ITEMS_DEFAULT_ID as ITEMS_DEFAULT_ID,
    DYNAMIC_LIST_KEY_FIELDS_ARRAY_UUID as KEY_FIELDS_ARRAY,
    DYNAMIC_LIST_KIND_APPEARANCE_UUID as KIND_APPEARANCE,
    DYNAMIC_LIST_KIND_DATA_PARAMETERS_UUID as KIND_DATA_PARAMETERS,
    DYNAMIC_LIST_KIND_FILTER_UUID as KIND_FILTER, DYNAMIC_LIST_KIND_GROUP_UUID as KIND_GROUP,
    DYNAMIC_LIST_KIND_ORDER_UUID as KIND_ORDER,
    FORM_LOCALIZED_STRING_TYPE_UUID as LOCALIZED_STRING,
    FORM_METADATA_OBJECT_REFERENCE_TYPE_UUID as MAIN_TABLE_REF, NIL_UUID as ZERO_UUID,
};

fn boolean(value: bool) -> String {
    format!("{{\"B\",{}}}", u8::from(value))
}

/// A `ListSettings` part that is only `viewMode Normal` and its default
/// `userSettingID` is not written at all.
fn part_is_default(raw: &str, default_id: &str) -> Result<bool> {
    let Some(inner) = inner_of(raw) else {
        return Ok(false);
    };
    let children = direct_children(inner)?
        .into_iter()
        .map(|(name, raw)| (name, text_of(&raw)))
        .collect::<Vec<_>>();
    Ok(children
        == vec![
            ("dcsset:viewMode".to_string(), "Normal".to_string()),
            ("dcsset:userSettingID".to_string(), default_id.to_string()),
        ])
}

fn localized_pairs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(at) = rest.find("<v8:lang>") {
        let after = &rest[at + "<v8:lang>".len()..];
        let Some(lang_end) = after.find("</v8:lang>") else {
            break;
        };
        let lang = unescape_text(&after[..lang_end]);
        let after = &after[lang_end..];
        let Some(content_start) = after.find("<v8:content>") else {
            break;
        };
        let after = &after[content_start + "<v8:content>".len()..];
        let Some(content_end) = after.find("</v8:content>") else {
            break;
        };
        out.push((lang, unescape_text(&after[..content_end])));
        rest = &after[content_end..];
    }
    out
}

fn main_table_properties(
    main_table: Option<&str>,
    object: &dyn Fn(&str) -> Result<String>,
) -> Result<[(String, String); 2]> {
    let (main_table, category) = match main_table {
        Some(table) if !table.trim().is_empty() => {
            let parts = table.trim().split('.').collect::<Vec<_>>();
            if parts.len() < 2 {
                return Err(anyhow!("the main table {table} is not measured"));
            }
            let uuid = object(&format!("{}.{}", parts[0], parts[1]))?;
            let category = match (parts.len(), parts[0], parts.get(2).copied()) {
                (2, _, _) => 1,
                (3, "Task", Some("TasksByExecutive")) => 2,
                (3, "AccountingRegister", Some("RecordsWithExtDimensions")) => 3,
                (3, "AccountingRegister", Some("Balance")) => 4,
                (3, "AccumulationRegister", Some("Balance")) => 3,
                (3, "AccumulationRegister", Some("Turnovers")) => 4,
                (3, "InformationRegister", Some("SliceLast")) => 3,
                _ => return Err(anyhow!("the virtual table {table} is not measured")),
            };
            (uuid, category)
        }
        _ => (ZERO_UUID.to_string(), 0),
    };
    Ok([
        (
            "MainTable".into(),
            format!("{{\"#\",{MAIN_TABLE_REF},{main_table}}}"),
        ),
        ("MainTableCategory".into(), format!("{{\"N\",{category}}}")),
    ])
}

fn stored_query_text(query: &str) -> (String, String) {
    // A stored line break is spelled CR LF. A CR already in the query
    // stays in front of it, so the text keeps its original line endings.
    (
        "QueryText".into(),
        format!("{{\"S\",{}}}", quoted(&query.replace('\n', "\r\n"))),
    )
}

/// The inherited list's typed declaration suffices to resolve its owner and
/// standard commands even if the complete list presentation cannot be packed.
pub(crate) fn inherited_dynamic_list_bag(
    settings: &crate::FormXmlDynamicListSettings,
    object: &dyn Fn(&str) -> Result<String>,
) -> Result<String> {
    let mut pairs = vec![stored_query_text(
        settings.query_text.as_deref().unwrap_or_default(),
    )];
    pairs.extend(main_table_properties(
        settings.main_table.as_deref(),
        object,
    )?);
    if let Some(value) = settings.manual_query {
        pairs.push(("ManualQuery".into(), boolean(value)));
    }
    if let Some(value) = settings.dynamic_data_read {
        pairs.push(("DynamicalDataSelection".into(), boolean(!value)));
    }
    Ok(format_settings_bag(pairs))
}

/// The whole bag of one dynamic list, `{0,<pairs>,"Key",<value>,…}`.
pub(crate) fn dynamic_list_bag(
    form: &str,
    attribute: &str,
    map: &FieldMap,
    required: &[String],
    fresh: bool,
    configuration: &ListConfiguration<'_>,
) -> Result<String> {
    let inner = settings_inner(form, attribute)?;
    let children = direct_children(inner)?;
    let first = |name: &str| {
        children
            .iter()
            .find(|(child, _)| child == name)
            .map(|(_, raw)| raw.as_str())
    };
    let scalar = |name: &str| first(name).map(text_of);

    let mut pairs = vec![stored_query_text(&scalar("QueryText").unwrap_or_default())];
    pairs.extend(main_table_properties(
        scalar("MainTable").as_deref(),
        configuration.object,
    )?);
    let key_type = match scalar("KeyType").as_deref() {
        None => 0,
        Some("FieldValue") => 1,
        Some("RowKey") => 2,
        Some("RowNumber") => 3,
        Some(other) => return Err(anyhow!("a dynamic list's <KeyType>{other} is not measured")),
    };
    pairs.push(("KeyType".into(), format!("{{\"N\",{key_type}}}")));
    let key_fields = children
        .iter()
        .filter(|(name, _)| name == "KeyField")
        .map(|(_, raw)| format!("{{\"S\",{}}}", quoted(&text_of(raw))))
        .collect::<Vec<_>>();
    let key_fields = if key_fields.is_empty() {
        "{0}".to_string()
    } else {
        format!("{{{},{}}}", key_fields.len(), key_fields.join(","))
    };
    pairs.push((
        "KeyFields".into(),
        format!("{{\"#\",{KEY_FIELDS_ARRAY},{key_fields}}}"),
    ));
    let dynamic_data_read = scalar("DynamicDataRead")
        .ok_or_else(|| anyhow!("a dynamic list names no <DynamicDataRead>"))?;
    pairs.push((
        "DynamicalDataSelection".into(),
        boolean(dynamic_data_read != "true"),
    ));
    pairs.push((
        "AutoFillAvailableFields".into(),
        boolean(scalar("AutoFillAvailableFields").as_deref() != Some("false")),
    ));
    let manual_query =
        scalar("ManualQuery").ok_or_else(|| anyhow!("a dynamic list names no <ManualQuery>"))?;
    pairs.push(("ManualQuery".into(), boolean(manual_query == "true")));
    pairs.extend(map.pairs(required, fresh));
    pairs.push((
        "AutoSaveUserSettings".into(),
        boolean(scalar("AutoSaveUserSettings").as_deref() != Some("false")),
    ));

    // The list settings' parts.
    let list_settings = first("ListSettings").and_then(inner_of);
    let parts = match list_settings {
        Some(inner) => direct_children(inner)?,
        None => Vec::new(),
    };
    let part = |name: &str| {
        parts
            .iter()
            .find(|(part, _)| part == name)
            .map(|(_, raw)| raw.as_str())
    };
    for (key, name, root, kind, default_id) in [
        (
            "Filter",
            "dcsset:filter",
            "Filter",
            KIND_FILTER,
            DEFAULT_FILTER_ID,
        ),
        (
            "Order",
            "dcsset:order",
            "Order",
            KIND_ORDER,
            DEFAULT_ORDER_ID,
        ),
    ] {
        let raw = part(name);
        if let Some(raw) = raw
            && part_is_default(raw, default_id)?
        {
            continue;
        }
        let blocks = children_blocks(raw.and_then(inner_of), 5)?;
        pairs.push((
            key.into(),
            document_field(kind, &dcs_document(root, &blocks, configuration)?),
        ));
    }
    // The group block.
    let items = parts
        .iter()
        .filter(|(name, _)| name == "dcsset:item")
        .map(|(_, raw)| raw.as_str())
        .collect::<Vec<_>>();
    let items_view_mode = part("dcsset:itemsViewMode").map(text_of);
    let items_id = part("dcsset:itemsUserSettingID").map(text_of);
    let items_presentation = part("dcsset:itemsUserSettingPresentation");
    if !items.is_empty()
        || items_view_mode.as_deref() != Some("Normal")
        || items_id.as_deref() != Some(ITEMS_DEFAULT_ID)
        || items_presentation.is_some()
    {
        pairs.push((
            "GroupSelectedSettingId".into(),
            format!("{{\"S\",{}}}", quoted(items_id.as_deref().unwrap_or(""))),
        ));
        pairs.push((
            "GroupSelectedSettingViewMode".into(),
            format!(
                "{{\"N\",{}}}",
                if items_view_mode.as_deref() == Some("Normal") {
                    0
                } else {
                    1
                }
            ),
        ));
        if items.len() > 1 {
            return Err(anyhow!(
                "a dynamic list with more than one structure item is not measured"
            ));
        }
        let mut blocks = Vec::new();
        let mut level = 0usize;
        let mut item = items.first().map(|raw| raw.to_string());
        while let Some(raw) = item {
            let first_line = raw.lines().next().unwrap_or("");
            if !first_line.contains("xsi:type=\"dcsset:StructureItemGroup\"") {
                return Err(anyhow!(
                    "a dynamic list's structure item kind is not measured"
                ));
            }
            let kids = direct_children(inner_of(&raw).unwrap_or(""))?;
            let groups = kids
                .iter()
                .filter(|(name, _)| name == "dcsset:groupItems")
                .count();
            let nested = kids
                .iter()
                .filter(|(name, _)| name == "dcsset:item")
                .count();
            if kids
                .iter()
                .any(|(name, _)| !matches!(name.as_str(), "dcsset:groupItems" | "dcsset:item"))
                || groups > 1
                || nested > 1
            {
                return Err(anyhow!(
                    "a dynamic list's structure item group is not measured"
                ));
            }
            let mut next = None;
            for (name, raw) in &kids {
                if name == "dcsset:groupItems" {
                    if let Some(inner) = inner_of(raw) {
                        for (_, child) in direct_children(inner)? {
                            blocks.push((child, 6 + level));
                        }
                    }
                } else {
                    next = Some(raw.clone());
                }
            }
            item = next;
            level += 1;
        }
        pairs.push((
            "Group".into(),
            document_field(
                KIND_GROUP,
                &dcs_document("GroupItems", &blocks, configuration)?,
            ),
        ));
        let presentation = match items_presentation {
            Some(raw) => {
                let values = localized_pairs(raw);
                format!(
                    "{{{},{}}}",
                    values.len(),
                    values
                        .iter()
                        .map(|(lang, content)| format!("{},{}", quoted(lang), quoted(content)))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
            None => "{0}".to_string(),
        };
        pairs.push((
            "GroupSelectedSettingPresentation".into(),
            format!("{{\"#\",{LOCALIZED_STRING},{presentation}}}"),
        ));
    }
    let appearance = part("dcsset:conditionalAppearance");
    let default_appearance = match appearance {
        Some(raw) => part_is_default(raw, DEFAULT_APPEARANCE_ID)?,
        None => false,
    };
    if !default_appearance {
        let blocks = children_blocks(appearance.and_then(inner_of), 5)?;
        pairs.push((
            "Appearance".into(),
            document_field(
                KIND_APPEARANCE,
                &dcs_document("ConditionalAppearance", &blocks, configuration)?,
            ),
        ));
    }
    pairs.push((
        "GetInvisibleFieldPresentations".into(),
        boolean(scalar("GetInvisibleFieldPresentations").as_deref() != Some("false")),
    ));
    pairs.push((
        "ServerState".into(),
        server_state(&children, configuration)?,
    ));
    let mut parameters = children_blocks(part("dcsset:dataParameters").and_then(inner_of), 5)?;
    // The exporter drops a stored `use=false`, nil-valued item of a parameter
    // the schema declares with `useRestriction` and a nil value
    // (`reconcile_nil_data_parameter_items`), so the element it publishes can
    // be empty while the platform keeps the item: ЛИМС КОРП
    // `Catalogs/лимсЛабораторноеОборудование/Forms/
    // ФормаВыбораИзмеряемойВеличиныПоМетоду` stores `Метод` that way and
    // publishes `<dcsset:dataParameters/>`. Put such items back, in the
    // schema's parameter order, when the element is there at all.
    if part("dcsset:dataParameters").is_some() {
        let tag_text = |raw: &str, tag: &str| -> Option<String> {
            let open = format!("<{tag}>");
            let start = raw.find(&open)? + open.len();
            let end = raw[start..].find(&format!("</{tag}>"))? + start;
            Some(raw[start..end].trim().to_string())
        };
        let declared = children
            .iter()
            .filter(|(name, _)| name == "Parameter")
            .filter_map(|(_, raw)| {
                let name = tag_text(raw, "dcssch:name")?;
                let restricted = tag_text(raw, "dcssch:useRestriction").as_deref() == Some("true")
                    && raw.contains("<dcssch:value xsi:nil=\"true\"/>");
                Some((name, restricted))
            })
            .collect::<Vec<_>>();
        let present = |name: &str| {
            parameters
                .iter()
                .any(|(raw, _)| tag_text(raw, "dcscor:parameter").as_deref() == Some(name))
        };
        let missing = declared
            .iter()
            .filter(|(name, restricted)| *restricted && !present(name))
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            let order = |raw: &str| {
                tag_text(raw, "dcscor:parameter")
                    .and_then(|name| declared.iter().position(|(declared, _)| *declared == name))
                    .unwrap_or(usize::MAX)
            };
            for name in missing {
                parameters.push((
                    format!(
                        // Laid out as the item sits in `Form.xml`: the
                        // element at six tabs, its members at seven.
                        "\t\t\t\t\t\t<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">\r\n\
                         \t\t\t\t\t\t\t<dcscor:use>false</dcscor:use>\r\n\
                         \t\t\t\t\t\t\t<dcscor:parameter>{}</dcscor:parameter>\r\n\
                         \t\t\t\t\t\t\t<dcscor:value xsi:nil=\"true\"/>\r\n\
                         \t\t\t\t\t\t</dcscor:item>",
                        quick_xml::escape::escape(name.as_str())
                    ),
                    5,
                ));
            }
            parameters.sort_by_key(|(raw, _)| order(raw));
        }
    }
    pairs.push((
        "DataParameters".into(),
        document_field(
            KIND_DATA_PARAMETERS,
            &dcs_document("DataParameterValues", &parameters, configuration)?,
        ),
    ));

    Ok(format_settings_bag(pairs))
}

fn format_settings_bag(pairs: Vec<(String, String)>) -> String {
    let mut out = format!("{{0,{}", pairs.len());
    for (key, value) in pairs {
        out.push(',');
        out.push_str(&quoted(&key));
        out.push(',');
        out.push_str(&value);
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_mark_projection_matches_cyrillic_aliases_across_case() {
        let query = "SELECT л.ПометкаУдаления AS Flag FROM Catalog.Sample AS Л";
        let children = [
            (
                "MainTable".to_owned(),
                "<MainTable>Catalog.Sample</MainTable>".to_owned(),
            ),
            (
                "QueryText".to_owned(),
                format!("<QueryText>{query}</QueryText>"),
            ),
        ];
        assert_eq!(
            manual_query_fields(&children).unwrap(),
            BTreeSet::from(["Flag".to_owned()])
        );
    }

    #[test]
    fn list_appearance_omits_the_final_break_after_sixteen_lines_and_one() {
        for lines in [16, 17, 18, 32, 33, 34, 48, 49, 50] {
            // A line encodes 48 bytes. The writer prepends a three-byte BOM.
            let text = "x".repeat(48 * lines - 3);
            let appearance = document_field(KIND_APPEARANCE, &text);
            let final_break = !matches!(lines, 17 | 33 | 49);
            assert_eq!(appearance.ends_with("\r\r\n}}"), final_break);
            let stored = crate::form::load_8_5_1::format_8_3_form_storage(&appearance).unwrap();
            assert_eq!(
                stored.matches("\r\r\n").count(),
                lines - usize::from(!final_break)
            );
        }
    }

    #[test]
    fn list_preserves_physical_style_values_in_storage() -> Result<()> {
        let configuration = ListConfiguration {
            type_id: &|_, _| unreachable!(),
            style_item: &|name| Err(anyhow!("unexpected style lookup: {name}")),
            object: &|_| unreachable!(),
        };
        let id = "0:12345678-9abc-4def-8012-3456789abcde";
        let raw = format!(
            r#"<dcscor:value xsi:type="v8ui:Color">{id}</dcscor:value><dcscor:value xsi:type="v8ui:Font" ref="{id}"/>"#
        );
        let open = format!(r#"<value xmlns="{DCSCOR}" xmlns:d2p1="{UI}""#);
        assert_eq!(
            convert_block(&raw, &configuration, DCSSET, 0, false)?,
            format!(
                r#"{open} xsi:type="d2p1:Color">{id}</value>{open} xsi:type="d2p1:Font" ref="{id}"/>"#
            )
        );
        Ok(())
    }

    #[test]
    fn only_a_typed_font_uses_ref_as_a_style() -> Result<()> {
        let configuration = ListConfiguration {
            type_id: &|_, _| unreachable!(),
            style_item: &|name| Err(anyhow!("unexpected style lookup: {name}")),
            object: &|_| unreachable!(),
        };
        let raw =
            r#"<dcscor:value ref="style:Literal" xsi:type="xs:string">style:Text</dcscor:value>"#;
        let text = convert_block(raw, &configuration, DCSSET, 0, false)?;
        assert!(text.contains(r#"ref="style:Literal""#));
        assert!(text.contains(">style:Text<"));
        let font = raw.replace("xs:string", "v8ui:Font");
        let error = convert_block(&font, &configuration, DCSSET, 0, false).unwrap_err();
        assert!(error.to_string().contains("Literal"));
        Ok(())
    }

    #[test]
    fn empty_server_state_matches_native_storage() -> Result<()> {
        let native_body = ibcmd_1c_text::decode_base64_mime_lenient(include_str!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/form-body-unpacked.bin.b64"
        ))
        .expect("native form fixture is base64");
        let native_body = std::str::from_utf8(&native_body)?;
        let (_, native_value) = native_body.split_once("\"ServerState\",").unwrap();
        let native_value = native_value.trim_start().split_once('}').unwrap().0;
        let configuration = ListConfiguration {
            type_id: &|name, _| Err(anyhow!("unexpected type lookup: {name}")),
            style_item: &|_| Ok(None),
            object: &|name| Err(anyhow!("unexpected object lookup: {name}")),
        };
        assert_eq!(
            server_state(&[], &configuration)?,
            format!("{native_value}}}")
        );
        Ok(())
    }

    #[test]
    fn dynamic_table_omits_default_bag_entries() -> Result<()> {
        let xml = include_bytes!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/seed/Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml"
        );
        let form = crate::parse_form_xml_body_properties(xml)?;
        let mut table = form
            .child_items
            .into_iter()
            .find(|item| item.tag == "Table")
            .unwrap();
        let items = BTreeMap::new();
        let bag = crate::native_table_property_bag(&table, &items, &[])?;
        let keys = bag.iter().map(|(key, _)| *key).collect::<Vec<_>>();
        assert_eq!(
            keys,
            ["5", "6", "7", "8", "9", "10", "11", "12", "14", "20"]
        );

        table.row_filter_nil = Some(true);
        table.user_settings_group = Some("101:02023637-7868-4a5f-8576-835a76e0c9ba".to_owned());
        let bag = crate::native_table_property_bag(&table, &items, &[])?;
        let keys = bag.iter().map(|(key, _)| *key).collect::<Vec<_>>();
        assert_eq!(
            keys,
            [
                "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "16", "20"
            ]
        );
        assert_eq!(bag[8].1, "{\"U\"}");
        assert_eq!(bag[10].1, "{\"N\",101}");
        Ok(())
    }

    #[test]
    fn inherited_main_table_survives_an_unsupported_list_presentation() -> Result<()> {
        const OWNER: &str = "7c3d356a-d1ee-466a-b211-fe41dc74d1dd";
        let resolve = |reference: &str| {
            if reference == "Catalog.Sample" {
                Ok(OWNER.to_owned())
            } else {
                Err(anyhow!("unknown table {reference}"))
            }
        };
        let configuration = ListConfiguration {
            type_id: &|_, _| Err(anyhow!("unavailable type")),
            style_item: &|_| Ok(None),
            object: &resolve,
        };
        let form = r#"<Attribute name="List">
    <Settings xsi:type="DynamicList">
        <MainTable>Catalog.Sample</MainTable>
        <DynamicDataRead>true</DynamicDataRead>
        <ManualQuery>true</ManualQuery>
        <KeyType>UnsupportedKey</KeyType>
    </Settings>
</Attribute>"#;
        assert!(
            dynamic_list_bag(
                form,
                "List",
                &FieldMap::default(),
                &[],
                false,
                &configuration,
            )
            .unwrap_err()
            .to_string()
            .contains("UnsupportedKey")
        );
        let mut settings = crate::FormXmlDynamicListSettings {
            main_table: Some("Catalog.Sample".into()),
            dynamic_data_read: Some(true),
            manual_query: Some(true),
            query_text: Some("select\nfrom Catalog.Sample".into()),
            ..Default::default()
        };
        let bag = inherited_dynamic_list_bag(&settings, &resolve)?;
        assert_eq!(
            bag,
            format!(
                "{{0,5,\"QueryText\",{{\"S\",\"select\r\nfrom Catalog.Sample\"}},\"MainTable\",{{\"#\",{MAIN_TABLE_REF},{OWNER}}},\"MainTableCategory\",{{\"N\",1}},\"ManualQuery\",{{\"B\",1}},\"DynamicalDataSelection\",{{\"B\",0}}}}"
            )
        );
        settings.main_table = Some("Catalog.Unknown".into());
        assert!(inherited_dynamic_list_bag(&settings, &resolve).is_err());
        Ok(())
    }

    fn list_path(text: &str) -> ListPath {
        parse_list_path(text, "Список", &[]).expect("a list path")
    }

    fn twins() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("Ref".to_string(), "Ссылка".to_string()),
            ("Code".to_string(), "Код".to_string()),
            ("DeletionMark".to_string(), "ПометкаУдаления".to_string()),
        ])
    }

    #[test]
    fn dynamic_list_one_entry_per_unresolved_field() {
        let paths = [
            "Список.Ref",
            "~Список.Missing",
            "~Список.Missing",
            "~Список.Other",
        ]
        .map(|path| (false, list_path(path)));
        for automatic in [true, false] {
            let map = FieldMap::from_references(&paths, automatic);
            assert_eq!(map.entries.len(), 3);
            assert_eq!(map.id_of("Missing", &Some(None)).as_deref(), Some("2"));
            assert_eq!(map.id_of("Other", &Some(None)).as_deref(), Some("3"));
        }
        // When both plain and marked references exist for the same name,
        // the plain entry precedes the shadowed marked entry.
        let shadowed =
            ["Список.Ref", "Список.Dup", "~Список.Dup"].map(|path| (false, list_path(path)));
        let map = FieldMap::from_references(&shadowed, false);
        assert_eq!(map.entries.len(), 3);
        assert_eq!(map.id_of("Dup", &None).as_deref(), Some("2"));
        assert_eq!(map.id_of("Dup", &Some(None)).as_deref(), Some("3"));
    }

    #[test]
    fn a_plain_standard_attribute_takes_its_russian_twin() {
        let mut map = FieldMap::default();
        map.add_path(&list_path("Список.Ref"));
        map.add_path(&list_path("Список.Code"));
        map.apply_std_twins(&twins());
        let secondary = map
            .entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.secondary.as_deref()))
            .collect::<Vec<_>>();
        assert_eq!(
            secondary,
            vec![("Ref", Some("Ссылка")), ("Code", Some("Код"))]
        );
    }

    fn twin_of<'a>(map: &'a FieldMap, name: &str) -> Option<&'a str> {
        map.entries
            .iter()
            .find(|entry| entry.name == name && entry.variant.is_none())
            .and_then(|entry| entry.secondary.as_deref())
    }

    #[test]
    fn a_claim_only_entry_takes_no_twin_that_is_an_entry_of_its_own() {
        // Documents/Лот/Forms/ЛотыДоступныеПоставщику: a manual query selects
        // `Лоты.Ссылка КАК Ссылка`; <UseAlways> keeps `~Список.Ref` and
        // `Список.Ссылка`. Native ibcmd exported `~Список.Ссылка` while the
        // claim-only `Ref` entry carried the secondary name `Ссылка`.
        let mut map = FieldMap::default();
        map.add_path(&list_path("~Список.Ref"));
        map.add_path(&list_path("Список.Ссылка"));
        map.add_path(&list_path("~Список.DeletionMark"));
        map.add_path(&list_path("Список.ПометкаУдаления"));
        map.add_path(&list_path("Список.Code"));
        map.apply_std_twins(&twins());

        assert_eq!(twin_of(&map, "Ref"), None);
        assert_eq!(twin_of(&map, "DeletionMark"), None);
        assert_eq!(twin_of(&map, "Code"), Some("Код"));
        let pairs = map.pairs(&[], true);
        let secondary = pairs
            .iter()
            .filter(|(key, _)| key.starts_with("FieldsMapItemSecondaryName"))
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(secondary, vec!["{\"S\",\"Код\"}"]);
        // The references still resolve to their own entries.
        assert_eq!(
            map.required_id(&list_path("Список.Ссылка")).as_deref(),
            Some("3")
        );
        assert_eq!(
            map.required_id(&list_path("~Список.Ref")).as_deref(),
            Some("2")
        );
    }

    #[test]
    fn a_claim_only_entry_keeps_its_twin_when_that_spelling_is_no_entry() {
        let mut map = FieldMap::default();
        map.add_path(&list_path("~Список.Ref"));
        map.apply_std_twins(&twins());
        assert_eq!(twin_of(&map, "Ref"), Some("Ссылка"));
    }

    #[test]
    fn a_plainly_referenced_entry_keeps_its_twin_beside_an_entry_of_that_spelling() {
        // Catalogs/Должности/Forms/ФормаСписка: `Список.Ref` resolves through
        // `Ссылка` in the manual query's universe; the conditional appearance
        // adds a `Ссылка` entry after it. Native reads this map as the source.
        let mut map = FieldMap::default();
        map.add_path(&list_path("Список.Ref"));
        map.add_path(&list_path("Список.Ссылка"));
        map.apply_std_twins(&twins());
        assert_eq!(twin_of(&map, "Ref"), Some("Ссылка"));

        // A marked reference first, a plain one after it: the entry is real.
        let mut map = FieldMap::default();
        map.add_path(&list_path("~Список.Ref"));
        map.add_path(&list_path("Список.Ссылка"));
        map.add_path(&list_path("Список.Ref"));
        map.apply_std_twins(&twins());
        assert_eq!(twin_of(&map, "Ref"), Some("Ссылка"));
    }
}
