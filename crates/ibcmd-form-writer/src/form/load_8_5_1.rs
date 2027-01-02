//! Loading a platform 8.5 (dialects 2.21 and 2.22) `Form.xml`: the inverse of
//! `layout_8_5_1` (the down-conversion of a stored 8.5 body) and of
//! `xml_2_21_writer` (the 2.21 pass over the 8.3.27 reading).
//!
//! An 8.5 form loads in three steps:
//!
//! 1. [`down_convert_xml_2_21_form`] takes out of the XML what only the members
//!    8.5 appends can hold, keeping it as facts by item id, and puts back the
//!    8.3.27 spelling of what 8.5 keeps in the 8.3.27 part of a record -- the
//!    XML the 8.3.27 form writer reads;
//! 2. the 8.3.27 native form writer compiles that XML;
//! 3. [`up_convert_form_body_8_5_1`] bumps every record to its 8.5 revision,
//!    appends the members the facts name (their defaults elsewhere), spells
//!    colours and fonts the 8.5 way and lays the text out as the platform does.
//!
//! The original codes and defaults come from 1 120 forms of the 8.5.1.1150
//! BSP 3.2.1.356 clone, whose bodies 8.5 re-saved: each rule pairs the native
//! 2.21 element with the member the stored body holds and with what the
//! 8.3.27 part of the same record reads (`F:/ibcmd/lab/v85/tools/jq.py` over
//! `findings/join3-bsp.pickle`). A spelling outside that evidence refuses the
//! form.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_1c_text::{crlf_line_breaks, format_1c_string as quote_1c};

use super::xml_2_21_writer::{FIELD_TAGS, XmlEdits, child_text, element_name, simple_text, slots};
use ibcmd_form_body::FormLayout;
use ibcmd_form_body::layout_8_5_1::{
    Node, is_single_property_auto_font_tuple, parse_raw_node as parse_raw,
    short_tuple_end as tuple_end,
};
use ibcmd_form_schema::FormFieldSchema as Field;
use ibcmd_format_schema::ProfileId;
use ibcmd_format_schema::form::{self as form_schema, is_canonical_uuid as is_uuid};
use ibcmd_format_schema::form_commands;
use ibcmd_format_schema::form_v85_rules::{
    self as rules, COMPLEX_SETTINGS_VIEW_MODE_TYPE_UUID, FACT_OBJECT_RULES, FACT_RULES,
    FactLoadBehavior, FactObject, FactSource, is_bar_like_edit_mode_field_tag,
    is_checkbox_field_tag,
};
use ibcmd_format_schema::form_v85_slots as sweep;
use ibcmd_metadata_source::MetadataSource;
use ibcmd_schema::form_slots;
use ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant;

const FORM_ITEM_CLASS_UUID: &str = form_schema::FORM_ITEM_CLASS_UUID;
const FORM_COMMAND_CLASS_UUID: &str = form_schema::FORM_COMMAND_CLASS_UUID;
const FORM_CHOICE_LIST_VALUE_UUID: &str = form_schema::FORM_CHOICE_LIST_VALUE_UUID;
/// The event a usual group handles in 8.5 (`Click`), as its record names it.
const GROUP_CLICK_EVENT_UUID: &str = form_schema::GROUP_CLICK_EVENT_UUID;

/// The picture member of a record that names none.
const EMPTY_PICTURE: &str = form_schema::EMPTY_PICTURE_BRACE;
/// The colour member of a record that names none (8.3.27 spelling; the
/// primitive pass spells it the 8.5 way).
const UNSET_COLOR: &str = form_schema::UNSET_COLOR_8_3_BRACE;
/// The control border an HTML document field appends.
const DEFAULT_BORDER: &str = form_schema::DEFAULT_BORDER_8_3_BRACE;

/// The descriptor supplies a missing dialect before dispatch. On both
/// 8.5.1.1621 and 8.5.4.2145 the import layout is independent of the
/// existing row and of the configuration's compatibility mode.
pub fn writes_8_5_layout(xml: &[u8]) -> bool {
    form_root_version(xml).is_some_and(|(version, _)| profile_8_5(&version).is_some())
}

fn profile_8_5(version: &str) -> Option<ProfileId> {
    ProfileId::from_xml_version(version).filter(|&profile| {
        form_schema::written_root_revision(profile) == form_schema::FORM_ROOT_REVISION_8_5_1
    })
}

/// Whether a `Form.xml` is written in dialect 2.21 (platform 8.5).
pub fn is_xml_2_21_form(xml: &[u8]) -> bool {
    form_root_declares_version(xml, "2.21")
}

/// Whether a `Form.xml` is written in dialect 2.22 (platform 8.5.4).
pub fn is_xml_2_22_form(xml: &[u8]) -> bool {
    form_root_declares_version(xml, "2.22")
}

// Check the original tree. The 8.5 projection removes explicit facts such
// as ShowCommandBar and the BWA flags, and inserts defaults even on tables
// with no services. Neither the projected tree nor a writer error proves
// that the source fits the compact template.
pub(crate) fn is_compact_source_form(xml: &[u8]) -> bool {
    use ibcmd_xml::{AttributeKind, XmlNode, XmlReader};
    use rules::CompactFormElement as Part;

    let Ok(document) = XmlReader::from_slice(xml) else {
        return false;
    };
    if !form_schema::FORM_ROOT_PATH.contains(&document.root().name().raw()) {
        return false;
    }
    let mut pending = vec![(document.root(), Part::Root)];
    let mut has_bar = false;
    let mut needs_services = false;
    while let Some((owner, part)) = pending.pop() {
        let expected = part.required_attributes();
        let mut count = 0;
        for attribute in owner.attributes() {
            match attribute.kind() {
                AttributeKind::Ordinary(key) => {
                    if !expected.contains(&key.raw()) || attribute.value().trim().is_empty() {
                        return false;
                    }
                    count += 1;
                }
                AttributeKind::Namespace(None)
                    if attribute.value() != form_schema::FORM_LOGFORM_NS =>
                {
                    return false;
                }
                AttributeKind::Namespace(_) => {}
            }
        }
        if count != expected.len() {
            return false;
        }
        if matches!(part, Part::Scalar | Part::TypeName | Part::Event) {
            let [XmlNode::Text(text)] = owner.children() else {
                return false;
            };
            if text.value().trim().is_empty() {
                return false;
            }
            needs_services |= part == Part::TypeName
                && text.value().trim() == ibcmd_form_schema::DYNAMIC_LIST_FORM_ATTRIBUTE_TYPE;
            continue;
        }
        for node in owner.children() {
            match node {
                XmlNode::Element(child) => {
                    let Some(kind) = Part::child(owner.name().raw(), child.name().raw()) else {
                        return false;
                    };
                    if kind == Part::RootBar {
                        if has_bar {
                            return false;
                        }
                        has_bar = true;
                    }
                    needs_services |= kind == Part::ServiceOwner;
                    pending.push((child, kind));
                }
                XmlNode::Comment(_) => {}
                XmlNode::Text(text) if text.value().trim().is_empty() => {}
                _ => return false,
            }
        }
    }
    !has_bar || needs_services
}

/// Whether the `<Form>` root of `xml` declares the Designer XML `version`.
pub fn form_root_declares_version(xml: &[u8], version: &str) -> bool {
    form_root_version(xml).is_some_and(|(value, _)| value == version)
}

fn form_root(xml: &[u8]) -> Option<quick_xml::events::BytesStart<'_>> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(root) | Event::Empty(root) => {
                if root.local_name().as_ref() != b"Form" {
                    return None;
                }
                return Some(root);
            }
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) | Event::DocType(_) => {}
            Event::Text(text) if text.as_ref().iter().all(u8::is_ascii_whitespace) => {}
            _ => return None,
        }
    }
}

/// The slice reader borrows the actual attribute value from the input.
/// Keep its span so the 2.21 pass changes only that value, in either quote style.
fn form_root_version(xml: &[u8]) -> Option<(String, std::ops::Range<usize>)> {
    version_attribute(xml, &form_root(xml)?).ok().flatten()
}

fn version_attribute(
    xml: &[u8],
    root: &quick_xml::events::BytesStart<'_>,
) -> Result<Option<(String, std::ops::Range<usize>)>> {
    for attr in root.attributes() {
        let attr = attr?;
        if attr.key.as_ref() == b"version" {
            let value = attr.unescape_value()?.into_owned();
            return Ok(Some((value, borrowed_span(xml, attr.value.as_ref())?)));
        }
    }
    Ok(None)
}

fn borrowed_span(xml: &[u8], token: &[u8]) -> Result<std::ops::Range<usize>> {
    let start = token
        .as_ptr()
        .addr()
        .checked_sub(xml.as_ptr().addr())
        .context("missing Form root span")?;
    let end = start
        .checked_add(token.len())
        .context("invalid Form root span")?;
    anyhow::ensure!(xml.get(start..end) == Some(token), "invalid Form root span");
    Ok(start..end)
}

/// Supply the owning descriptor's dialect before dispatching to any writer.
/// Insert at the borrowed root name so BOM, comments and handler spans survive.
pub fn form_with_descriptor_version<'a>(
    xml: &'a [u8],
    descriptor: Option<&str>,
) -> Result<std::borrow::Cow<'a, [u8]>> {
    use std::borrow::Cow;
    let Some(root) = form_root(xml) else {
        // Empty module-only input and standalone Events fragments have no form root.
        return Ok(Cow::Borrowed(xml));
    };
    // Explicit versions belong to the individual writer paths. Reading
    // inherited declarations does not select a new platform profile.
    if version_attribute(xml, &root)?.is_some() {
        return Ok(Cow::Borrowed(xml));
    }
    let Some(version) = descriptor else {
        return Ok(Cow::Borrowed(xml));
    };
    if !ibcmd_form_schema::supports_form_xml_version(version) {
        bail!("unsupported Form XML dialect {version:?}");
    }
    let end = borrowed_span(xml, root.name().as_ref())?.end;
    let mut out = xml[..end].to_vec();
    out.extend_from_slice(format!(r#" version="{version}""#).as_bytes());
    out.extend_from_slice(&xml[end..]);
    Ok(Cow::Owned(out))
}

pub(crate) fn has_supported_form_version(xml: &[u8]) -> bool {
    form_root_version(xml)
        .is_some_and(|(version, _)| ibcmd_form_schema::supports_form_xml_version(&version))
}

/// What an 8.5 `Form.xml` says that only the appended members hold.
#[derive(Debug, Clone, Default)]
pub struct FormLoadFactsV8_5_1 {
    xml_2_22: bool,
    /// Root trailer members by index.
    root_tail: BTreeMap<usize, String>,
    /// The root's scale percentage, when not 100.
    root_scale: Option<String>,
    /// The root's `Group` is unset or `AutoScreenTypeSensitive`: 8.5 keeps
    /// the 8.3.27 "group set" flag (head member 11) and group code (the tenth
    /// member from the 8.3.27 root's end) at 1 (all 252 such BSP forms).
    root_group_horizontal: bool,
    /// Facts by form item id.
    items: BTreeMap<String, ItemFacts>,
    /// Appended form-command members by command id.
    commands: BTreeMap<String, BTreeMap<usize, String>>,
    /// The picture 8.5 appends to every choice-list value, in document order.
    choice_value_pictures: Vec<String>,
    /// A report form's state in the root bag, when 8.5 stores it
    /// ([`report_state_of`]).
    report_state: Option<ReportState>,
}

/// What a report form's root bag says about the report beyond `Form.xml`'s
/// own elements ([`add_report_state`]).
#[derive(Debug, Clone)]
struct ReportState {
    /// `Отчет.<name>` of the report the main attribute holds; empty for the
    /// generic `cfg:ReportObject` of a common report form.
    report: String,
    /// `Configuration.xml`'s uuid, which the default report form URNs name.
    configuration: String,
    /// A report's own main form with no commands, controls or handlers.
    quiet_main: bool,
}

#[derive(Debug, Clone, Default)]
struct ItemFacts {
    tag: String,
    name: String,
    multiple_picture: Option<String>,
    /// Members the item record appends, by index.
    tail: BTreeMap<usize, String>,
    /// Members the item's property bag appends, by index.
    bag_tail: BTreeMap<usize, String>,
    /// Members of the 8.3.27 part of the item's property bag, by index.
    bag: BTreeMap<usize, String>,
    /// Members of the 8.3.27 part of the record (before the optional common
    /// prefix shifts them), by index.
    record: BTreeMap<usize, String>,
    /// A table's `ComplexSettingsViewMode` of `Show`: key 21 of its keyed
    /// property bag, which then holds no empty key 19 (the three BSP tables).
    complex_settings_view_mode: bool,
}

/// The code a value table gives a 2.21 spelling (`None` = absent). A value the
/// table does not list, or an absence several codes share, is refused.
fn code_of(
    table: &[ibcmd_format_schema::EnumEntry],
    value: Option<&str>,
    what: &str,
) -> Result<String> {
    let found: Vec<&str> = table
        .iter()
        .filter(|entry| entry.xml == value)
        .map(|entry| entry.brace)
        .collect();
    match found.as_slice() {
        [code] => Ok((*code).to_owned()),
        [] => bail!("{what}: the value {value:?} has no 8.5 code"),
        _ => bail!("{what}: the value {value:?} maps to several 8.5 codes"),
    }
}

fn code_of_map(
    map: &ibcmd_format_schema::ValueMap,
    value: Option<&str>,
    what: &str,
) -> Result<String> {
    code_of(map.entries, value, what)
}

/// Reads a one-line child element's value.
fn peek(edits: &XmlEdits<'_>, parent: usize, tag: &str) -> Result<Option<String>> {
    Ok(child_text(edits, parent, tag)?.map(|(_, value)| value.to_owned()))
}

/// Reads a one-line child element's value and removes the element.
fn take(edits: &mut XmlEdits<'_>, parent: usize, tag: &str) -> Result<Option<String>> {
    match child_text(edits, parent, tag)? {
        Some((child, value)) => {
            let value = value.to_owned();
            edits.remove(child);
            Ok(Some(value))
        }
        None => Ok(None),
    }
}

/// Removes a child element, one-line or not, and returns its whole text.
fn take_subtree(edits: &mut XmlEdits<'_>, parent: usize, tag: &str) -> Result<Option<usize>> {
    let children = edits.direct_children(parent, tag);
    match children.as_slice() {
        [] => Ok(None),
        [child] => {
            edits.remove(*child);
            Ok(Some(*child))
        }
        _ => bail!("<{}> writes <{tag}> twice", edits.elements[parent].tag),
    }
}

/// Replaces (or adds) a one-line child element with the 8.3.27 spelling.
fn put(edits: &mut XmlEdits<'_>, parent: usize, tag: &str, value: &str) -> Result<()> {
    let line = format!("<{tag}>{value}</{tag}>\r\n");
    match edits.direct_children(parent, tag).as_slice() {
        [child] => {
            edits.replace(*child, &line);
            Ok(())
        }
        [] => {
            edits.insert_child(parent, tag, &line)?;
            Ok(())
        }
        _ => bail!("<{}> writes <{tag}> twice", edits.elements[parent].tag),
    }
}

/// Keeps a one-line element only when its value is in `keep`.
fn keep_only(edits: &mut XmlEdits<'_>, parent: usize, tag: &str, keep: &[&str]) -> Result<()> {
    if let Some((child, value)) = child_text(edits, parent, tag)?
        && !keep.contains(&value)
    {
        edits.remove(child);
    }
    Ok(())
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The text between an element's opening and closing tags.
fn inner_text<'x>(edits: &XmlEdits<'x>, element: usize) -> &'x str {
    let el = &edits.elements[element];
    let text = &edits.xml[el.open_start..el.line_end];
    let Some(open_end) = text.find('>') else {
        return "";
    };
    if el.self_closing {
        return "";
    }
    let close = text.rfind("</").unwrap_or(text.len());
    &text[open_end + 1..close.max(open_end + 1)]
}

/// A localized string element (`<v8:item><v8:lang>..</v8:lang><v8:content>..`)
/// as a body stores it: `{1,<count>,{"<lang>","<content>"}...}`.
fn localized_member(edits: &XmlEdits<'_>, element: usize) -> Result<String> {
    let mut pairs = Vec::new();
    for &item in &edits.elements[element].children {
        if edits.elements[item].tag != "v8:item" {
            bail!(
                "<{}> holds <{}>",
                edits.elements[element].tag,
                edits.elements[item].tag
            );
        }
        let mut lang = None;
        let mut content = None;
        for &part in &edits.elements[item].children {
            match edits.elements[part].tag.as_str() {
                "v8:lang" => lang = Some(unescape_xml(inner_text(edits, part))),
                "v8:content" => content = Some(unescape_xml(inner_text(edits, part))),
                other => bail!("a localized string holds <{other}>"),
            }
        }
        let (Some(lang), Some(content)) = (lang, content) else {
            bail!("a localized string item lacks its language or content");
        };
        pairs.push((lang, content));
    }
    let mut out = format!("{{1,{}", pairs.len());
    for (lang, content) in pairs {
        out.push_str(&format!(",{{{},{}}}", quote_1c(&lang), quote_1c(&content)));
    }
    out.push('}');
    Ok(out)
}

// A writer without an Items directory must still reject missing files.
// A declaration lookup discards the storage facts and needs no image data.
#[derive(Clone, Copy)]
enum PictureAssets<'a> {
    Write(Option<&'a Path>),
    Lookup,
}

/// A `<Picture>` element as the picture member of a body.
fn picture_member(
    edits: &XmlEdits<'_>,
    element: usize,
    holder: &str,
    item_name: &str,
    source: Option<&dyn MetadataSource>,
    assets: PictureAssets<'_>,
) -> Result<String> {
    let PictureAssets::Write(items_root) = assets else {
        return Ok(EMPTY_PICTURE.to_owned());
    };
    let mut abs = None;
    let mut reference = None;
    let mut load_transparent = None;
    let mut transparent_x = None;
    let mut transparent_y = None;
    for &part in &edits.elements[element].children {
        let tag = edits.elements[part].tag.as_str();
        match tag {
            "xr:Abs" => abs = simple_text(edits, part).map(unescape_xml),
            "xr:Ref" => reference = simple_text(edits, part).map(unescape_xml),
            "xr:LoadTransparent" => load_transparent = simple_text(edits, part).map(str::to_owned),
            "xr:TransparentPixel" => {
                let el = &edits.elements[part];
                let open = &edits.xml[el.open_start..el.line_end];
                let open = &open[..open.find('>').unwrap_or(open.len())];
                let attribute = |name: &str| {
                    let key = format!(" {name}=\"");
                    open.find(&key).and_then(|at| {
                        let value = &open[at + key.len()..];
                        value.find('"').map(|end| value[..end].to_owned())
                    })
                };
                transparent_x = attribute("x");
                transparent_y = attribute("y");
            }
            other => bail!("<{holder}> <Picture> holds <{other}>"),
        }
    }
    crate::native_picture_from_parts(
        holder,
        item_name,
        abs,
        reference,
        load_transparent,
        transparent_x,
        transparent_y,
        source,
        items_root,
    )
}

fn color_member(value: &str, what: &str, source: Option<&dyn MetadataSource>) -> Result<String> {
    crate::native_item_color(Some(value), source)
        .ok_or_else(|| anyhow!("{what}: the writer cannot place the colour {value}"))
}

// The legacy parser collects even unknown scalars. Validate the property
// names before editing, including empty elements and the declarations whose
// IDs are in separate spaces. Nested value formats have their own readers.
pub(crate) fn validate_2_22_properties(edits: &XmlEdits<'_>) -> Result<()> {
    let mut pending = vec![edits.root()?];
    while let Some(index) = pending.pop() {
        let owner = &edits.elements[index];
        let tag = owner.tag.as_str();
        for &child in &owner.children {
            let name = edits.elements[child].tag.as_str();
            let admitted = rules::admits_property(tag, name)
                || form_slots::Build::V854.property(tag, name).is_some()
                || form_slots::binding_path(tag, name).is_some()
                || (tag == ibcmd_form_schema::FormPeriodFieldSchema::XML_TAG
                    && ibcmd_form_schema::FormPeriodFieldSchema::supports_xml_property(name));
            if !admitted {
                let control = item_attribute(edits, index, "name")?.unwrap_or_default();
                bail!("unsupported 2.22 <{tag}> property <{name}> in Form.xml {control}");
            }
            if rules::is_property_container(name) {
                pending.push(child);
            }
        }
    }
    Ok(())
}

// The edit index recognizes the canonical id="..." spelling. Designer
// input can also use single quotes or whitespace around the equals sign.
fn item_attribute(edits: &XmlEdits<'_>, index: usize, name: &str) -> Result<Option<String>> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(&edits.xml[edits.elements[index].open_start..]);
    match reader.read_event()? {
        Event::Start(node) | Event::Empty(node) => crate::xml_attribute_value(&node, name),
        _ => bail!("missing form item opening tag"),
    }
}

/// Takes out of a 2.21 or 2.22 `Form.xml` what only the members 8.5 appends hold and
/// returns the XML the 8.3.27 writer reads, with those members as facts.
pub fn down_convert_xml_2_21_form(
    xml: &str,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
) -> Result<(String, FormLoadFactsV8_5_1)> {
    down_convert_xml_2_21_form_as(xml, source, items_root, FormLayout::V8_5_1)
}

/// The legacy projection is also exercised in isolation by storage tests.
fn down_convert_xml_2_21_form_as(
    xml: &str,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
    layout: FormLayout,
) -> Result<(String, FormLoadFactsV8_5_1)> {
    project_form(xml, source, PictureAssets::Write(items_root), layout)
        .map_err(|error| form_error(items_root, error))
}

// A standalone Form.xml has no descriptor name. A tree import supplies
// the owning folder through the optional sidecar directory.
fn form_error(items_root: Option<&Path>, error: anyhow::Error) -> anyhow::Error {
    let suffix = Path::new(form_schema::FORM_ITEMS_SUFFIX);
    let name = items_root
        .filter(|path| path.ends_with(suffix))
        .and_then(|path| path.ancestors().nth(suffix.components().count()))
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    match name {
        // The import path distinguishes a missing service from a stored
        // root that would lose state by downcasting the original error.
        Some(name)
            if crate::permits_stored_form_import_patch(&error)
                || error.is::<crate::StoredFormRootAdmissionError>() =>
        {
            error.context(format!("8.5 Form.xml {name}"))
        }
        Some(name) => anyhow!("8.5 Form.xml {name}: {error:#}"),
        None => error,
    }
}

pub(crate) fn project_inherited_form(
    xml: &str,
    source: Option<&dyn MetadataSource>,
) -> Result<String> {
    let (projected, _) = project_form(xml, source, PictureAssets::Lookup, FormLayout::V8_5_1)?;
    Ok(projected)
}

fn project_form(
    xml: &str,
    source: Option<&dyn MetadataSource>,
    assets: PictureAssets<'_>,
    layout: FormLayout,
) -> Result<(String, FormLoadFactsV8_5_1)> {
    let (version, span) =
        form_root_version(xml.as_bytes()).context("missing version on the Form root")?;
    let profile = profile_8_5(&version)
        .with_context(|| format!("unsupported 8.5 Form XML dialect {version:?}"))?;
    validate_strict_scalar_elements(xml)?;
    // Check source facets before the projection can remove an unsupported one.
    crate::validate_form_xml_document(xml.as_bytes())
        .map_err(|error| anyhow!("8.5 Form.xml {error:#}"))?;
    let mut facts = FormLoadFactsV8_5_1 {
        xml_2_22: profile == ProfileId::V8_5_4,
        ..Default::default()
    };
    let mut edits = XmlEdits::new_lenient(xml)?;
    let root = edits.root()?;
    let mut documents = std::collections::BTreeSet::new();
    for index in 0..edits.elements.len() {
        let el = &edits.elements[index];
        if el.tag != Field::REPRESENTABLE {
            continue;
        }
        if !facts.xml_2_22
            || layout == FormLayout::V8_3
            || el.self_closing
            || item_attribute(&edits, index, "id")?.is_none()
        {
            bail!("RepresentableDocumentField requires XML 2.22, 8.5 storage and an item id");
        }
        if el
            .parent
            .is_none_or(|p| edits.elements[p].tag != Field::CHILD_ITEMS)
        {
            bail!("unsupported RepresentableDocumentField parent");
        }
        for &child in &el.children {
            let name = &edits.elements[child].tag;
            if Field::document_only_property(name) {
                bail!("unmeasured RepresentableDocumentField.{name}");
            }
        }
        edits.rename_in_output(index, Field::DOCUMENT_CODEC)?;
        edits.elements[index].tag = Field::DOCUMENT_CODEC.to_owned();
        documents.insert(index);
    }
    if profile == ProfileId::V8_5_4 {
        validate_2_22_properties(&edits)?;
    }
    if let PictureAssets::Write(items_root) = assets {
        facts.report_state = report_state_of(&edits, root, source, items_root)?;
    }
    load_root(&mut edits, root, &mut facts, layout, profile)
        .map_err(|error| anyhow!("{version} Form.xml root {error:#}"))?;

    // Items by id outside the attribute, command and parameter sections,
    // whose ids number different spaces; commands by id inside theirs.
    let mut items = Vec::new();
    let mut commands = Vec::new();
    for (index, element) in edits.elements.iter().enumerate() {
        let id = match &element.id {
            Some(id) => id.clone(),
            None if rules::has_item_or_command_facts(&element.tag) => {
                let Some(id) = item_attribute(&edits, index, "id")? else {
                    if element.parent.is_some_and(|parent| {
                        rules::requires_child_identity(&edits.elements[parent].tag)
                    }) {
                        bail!(
                            "Form.xml <{}> has no id for its 8.5 properties",
                            element.tag
                        );
                    }
                    continue;
                };
                id
            }
            None => continue,
        };
        let mut section = None;
        let mut parent = element.parent;
        while let Some(ancestor) = parent {
            let tag = edits.elements[ancestor].tag.as_str();
            if matches!(
                tag,
                "Attributes" | "Commands" | "Parameters" | "CommandInterface"
            ) {
                section = Some(tag);
                break;
            }
            parent = edits.elements[ancestor].parent;
        }
        match section {
            None => items.push((index, id)),
            Some("Commands") if element.tag == "Command" => commands.push((index, id)),
            Some(_) => {}
        }
    }
    for (element, id) in items {
        let tag = edits.elements[element].tag.clone();
        let name = match element_name(&edits, element) {
            Some(name) => name,
            None => item_attribute(&edits, element, "name")?.unwrap_or_default(),
        };
        let mut item = ItemFacts {
            tag: tag.clone(),
            name: name.clone(),
            ..ItemFacts::default()
        };
        load_item(
            &mut edits, element, &tag, &name, &mut item, source, assets, layout,
        )
        .map_err(|error| anyhow!("{version} Form.xml item <{tag}> {name} (id {id}) {error:#}"))?;
        // Revision 14 mirrors TextColor. Decoration revision 8 has a
        // constant black tuple even when TextColor is absent.
        if facts.xml_2_22
            && let Some(rule) = FACT_OBJECT_RULES
                .iter()
                .find(|rule| rule.tags.contains(&tag.as_str()) && rule.object == FactObject::Color)
        {
            let colour = if tag == sweep::PICTURE_DECORATION {
                Some(sweep::BLACK_COLOR.to_owned())
            } else {
                peek(&edits, element, "TextColor")?
                    .map(|text| color_member(&text, "TextColor", source))
                    .transpose()
                    .with_context(|| format!("Form.xml <{tag}> {name} (id {id})"))?
            };
            if let Some(colour) = colour {
                store_fact_slot(rule.source, colour, None, Some(&mut item), None)?;
            }
        }
        if documents.contains(&element) {
            item.tag = Field::REPRESENTABLE.to_owned();
        }
        facts.items.insert(id, item);
    }
    for (element, id) in commands {
        let mut tail = BTreeMap::new();
        apply_declarative_load_rules(
            &mut edits,
            element,
            "Command",
            "",
            None,
            None,
            Some(&mut tail),
            source,
            assets,
            layout,
        )
        .map_err(|error| anyhow!("{version} Form.xml Command id {id} {error:#}"))?;
        facts.commands.insert(id, tail);
    }
    load_choice_value_pictures(&mut edits, &mut facts, source, assets)
        .context("Form.xml ChoiceList.Picture")?;
    // All edits start after the root opening tag. Only rewrite its version,
    // after selecting command slots from the original document.
    let mut xml20 = super::xml_2_21_writer::finish_xml_2_21_edits(edits)?;
    xml20.replace_range(span, ProfileId::V8_3_27.xml_version());
    Ok((xml20, facts))
}

/// Whether 8.5 stores a report form's state in the root bag, and what names
/// it. The state is not in `Form.xml` and the export reads none of it back;
/// which forms carry it is the forms' history. Measured on the stored rows
/// of both corpora (8.5.1.1150 BSP and ERP УХ; the 8.3.27 bodies of both hold
/// the same keys), for forms whose main attribute holds a report object:
///
/// * every form whose `<ReportFormType>` is `Main` or `Variant` carries it
///   (BSP 7 of 7, ERP УХ 206 of 208), and so does a common settings form
///   (4 of 4); a report's own settings form does not (BSP 1 of 1, ERP УХ 8 of
///   12) -- the rule this follows;
/// * key 12 names the main attribute's report (`Отчет.<name>`, empty for a
///   common form's `cfg:ReportObject`): BSP 9 of 9, ERP УХ 186 of 212, the
///   rest the names of external reports the forms were copied from;
/// * keys 8-11 are `urn:form:md:14/13/16/15:<configuration uuid>`: BSP 9 of
///   9, ERP УХ 161 of 212 (the rest external-report URNs).
fn report_state_of(
    edits: &XmlEdits<'_>,
    root: usize,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
) -> Result<Option<ReportState>> {
    let Some(form_type) = peek(edits, root, "ReportFormType")? else {
        return Ok(None);
    };
    let mut report = None;
    'attributes: for attributes in edits.direct_children(root, "Attributes") {
        for attribute in edits.direct_children(attributes, "Attribute") {
            if peek(edits, attribute, "MainAttribute")?.as_deref() != Some("true") {
                continue;
            }
            for types in edits.direct_children(attribute, "Type") {
                for value in edits.direct_children(types, "v8:Type") {
                    let text = simple_text(edits, value).unwrap_or_default().trim();
                    if text == "cfg:ReportObject" {
                        report = Some(String::new());
                    } else if let Some(name) = text.strip_prefix("cfg:ReportObject.") {
                        report = Some(format!("Отчет.{name}"));
                    }
                    if report.is_some() {
                        break 'attributes;
                    }
                }
            }
            break 'attributes;
        }
    }
    let Some(report) = report else {
        return Ok(None);
    };
    // `<tree>/CommonForms/<form>/Ext/Form/Items` or
    // `<tree>/<kind>/<owner>/Forms/<form>/Ext/Form/Items`.
    let folder = items_root
        .and_then(|path| path.ancestors().nth(4))
        .and_then(Path::file_name)
        .and_then(|folder| folder.to_str());
    let common = match folder {
        Some("CommonForms") => true,
        Some("Forms") => false,
        _ => return Ok(None),
    };
    if form_type == "Settings" && !common {
        return Ok(None);
    }
    let Some(configuration) = source.and_then(MetadataSource::configuration_uuid) else {
        return Ok(None);
    };
    let quiet_main = !common
        && form_type == ibcmd_form_schema::FormRootPropertyBagSchema::MAIN_REPORT_FORM
        && ["Events", "CommandSet", "Commands", "ChildItems"]
            .iter()
            .all(|tag| edits.direct_children(root, tag).is_empty())
        && edits
            .direct_children(root, "AutoCommandBar")
            .iter()
            .all(|&bar| edits.elements[bar].children.is_empty());
    Ok(Some(ReportState {
        report,
        configuration,
        quiet_main,
    }))
}

fn store_fact_slot(
    source: FactSource,
    value: String,
    root_tail: Option<&mut BTreeMap<usize, String>>,
    item: Option<&mut ItemFacts>,
    command_tail: Option<&mut BTreeMap<usize, String>>,
) -> Result<()> {
    match source {
        FactSource::Root(index) => {
            root_tail
                .ok_or_else(|| anyhow!("missing root fact target for slot {index}"))?
                .insert(index, value);
        }
        FactSource::Item(_, index) => {
            item.ok_or_else(|| anyhow!("missing item fact target for tail slot {index}"))?
                .tail
                .insert(index, value);
        }
        FactSource::Bag(_, index) => {
            item.ok_or_else(|| anyhow!("missing item fact target for bag tail slot {index}"))?
                .bag_tail
                .insert(index, value);
        }
        FactSource::Command(index) => {
            command_tail
                .ok_or_else(|| anyhow!("missing command fact target for slot {index}"))?
                .insert(index, value);
        }
        FactSource::BagMember(_, index) => {
            item.ok_or_else(|| anyhow!("missing item fact target for bag member {index}"))?
                .bag
                .insert(index, value);
        }
        FactSource::ItemMember(_, index) => {
            item.ok_or_else(|| anyhow!("missing item fact target for record member {index}"))?
                .record
                .insert(index, value);
        }
        FactSource::ItemPair(..) => {
            bail!("declarative load rule targeted non-tail source {source:?}");
        }
    }
    Ok(())
}

pub(crate) fn extra_period_scalar(name: &str, value: Option<&str>) -> bool {
    sweep::period_companion(name, value)
        || FACT_RULES.iter().any(|rule| {
            rule.is_period_companion()
                && rule.element == name
                && value.is_none_or(|xml| {
                    rule.values_for(ibcmd_form_schema::FormPeriodFieldSchema::XML_TAG)
                        .iter()
                        .any(|entry| entry.xml == Some(xml))
                })
        })
        || slots::property(ibcmd_form_schema::FormPeriodFieldSchema::XML_TAG, name).is_some_and(
            |spec| {
                !spec.wire_mappings.is_empty()
                    && value.is_none_or(|xml| spec.wire_mappings.contains_key(xml))
            },
        )
}

fn normalize_omissions(edits: &mut XmlEdits<'_>, element: usize, tag: &str) -> Result<()> {
    let mut remove = Vec::new();
    for &child in &edits.elements[element].children {
        let name = &edits.elements[child].tag;
        if let Some(value) = simple_text(edits, child)
            && sweep::omitted_input(tag, name, value)
        {
            child_text(edits, element, name)?;
            remove.push(child);
        }
    }
    for child in remove {
        edits.remove(child);
    }
    Ok(())
}

fn fact_code(
    rule: &rules::FactRule,
    tag: &str,
    value: Option<&str>,
    layout: FormLayout,
) -> Result<String> {
    if layout == FormLayout::V8_5_1
        && let Some(xml) = value
        && let Some(spec) = slots::property(tag, rule.element)
    {
        if let Some(code) = spec.code(xml) {
            return Ok(code.to_owned());
        }
        if spec.default_xml.as_deref() == Some(xml) {
            return code_of(rule.values_for(tag), None, rule.element);
        }
    }
    code_of(rule.values_for(tag), value, rule.element)
}

/// Applies all declarative (non-`Custom`) rules from
/// [`ibcmd_format_schema::form_v85_rules::FACT_OBJECT_RULES`] and
/// [`ibcmd_format_schema::form_v85_rules::FACT_RULES`] in reverse (`XML 2.21 -> 8.5.1`).
#[allow(clippy::too_many_arguments)]
fn apply_declarative_load_rules(
    edits: &mut XmlEdits<'_>,
    element: usize,
    tag: &str,
    name: &str,
    mut root_tail: Option<&mut BTreeMap<usize, String>>,
    mut item: Option<&mut ItemFacts>,
    mut command_tail: Option<&mut BTreeMap<usize, String>>,
    source: Option<&dyn MetadataSource>,
    assets: PictureAssets<'_>,
    layout: FormLayout,
) -> Result<()> {
    if layout == FormLayout::V8_5_1 {
        normalize_omissions(edits, element, tag)?;
        for (property, target) in sweep::scalars(tag) {
            let Some(value) = take(edits, element, property)? else {
                continue;
            };
            let code = if let Some(number) = slots::number(tag, property, &value)? {
                number.to_string()
            } else {
                slots::property(tag, property)
                    .and_then(|spec| spec.code(&value))
                    .with_context(|| format!("unknown {tag}.{property} value"))?
                    .to_owned()
            };
            store_fact_slot(
                target,
                code,
                root_tail.as_deref_mut(),
                item.as_deref_mut(),
                None,
            )?;
        }
    }
    for rule in FACT_OBJECT_RULES {
        if !rule.tags.contains(&tag) {
            continue;
        }
        let encoded = match rule.object {
            FactObject::EmptyItemReference => match take_subtree(edits, element, rule.element)? {
                Some(index)
                    if layout != FormLayout::V8_3
                        && edits.elements[index].self_closing
                        && item_attribute(edits, index, "type")?.as_deref()
                            == Some("xs:string")
                        && item_attribute(edits, index, "nil")?.is_none() =>
                {
                    Some("-1".to_owned())
                }
                Some(_) => bail!("unsupported {tag}.{} reference", rule.element),
                None => None,
            },
            FactObject::StringKey => match take(edits, element, rule.element)? {
                Some(_) if layout == FormLayout::V8_3 => {
                    bail!("Table.{} requires 8.5 storage", rule.element)
                }
                Some(value) => Some(quote_1c(&quick_xml::escape::unescape(&value)?)),
                None => None,
            },
            FactObject::Localized => match take_subtree(edits, element, rule.element)? {
                Some(sub) => Some(localized_member(edits, sub).context(rule.element)?),
                None => None,
            },
            FactObject::Picture => match take_subtree(edits, element, rule.element)? {
                Some(sub) => Some(
                    picture_member(edits, sub, tag, name, source, assets).context(rule.element)?,
                ),
                None => None,
            },
            FactObject::Color => {
                // Native 8.5.1.1621 reads PictureColor last into the same
                // colour as TextColor. 8.5.4.2145 discards it entirely.
                let picture = take(edits, element, rule.element)?;
                if is_xml_2_22_form(edits.xml.as_bytes()) {
                    None
                } else {
                    let text = peek(edits, element, "TextColor")?;
                    if let Some(color) = &picture
                        && text.as_ref() != Some(color)
                    {
                        put(edits, element, "TextColor", color)?;
                    }
                    picture
                        .or(text)
                        .map(|color| color_member(&color, rule.element, source))
                        .transpose()?
                }
            }
        };
        if let Some(encoded) = encoded {
            store_fact_slot(
                rule.source,
                encoded,
                root_tail.as_deref_mut(),
                item.as_deref_mut(),
                command_tail.as_deref_mut(),
            )?;
        }
    }
    for rule in FACT_RULES {
        if !rule.tags.contains(&tag) {
            continue;
        }
        match rule.load {
            FactLoadBehavior::Take | FactLoadBehavior::TableFlag { .. } => {
                let value = take(edits, element, rule.element)?;
                let code = fact_code(rule, tag, value.as_deref(), layout)?;
                store_fact_slot(
                    rule.source,
                    code,
                    root_tail.as_deref_mut(),
                    item.as_deref_mut(),
                    command_tail.as_deref_mut(),
                )?;
                if let FactLoadBehavior::TableFlag {
                    when_absent,
                    legacy_default,
                } = rule.load
                {
                    let &[old] = rule.replaces else {
                        bail!("missing legacy name for {}", rule.element);
                    };
                    if let Some(stale) = take(edits, element, old)? {
                        bail!(
                            "Table uses 8.3.27 property {old}={stale} instead of {}",
                            rule.element
                        );
                    }
                    let flag = value
                        .as_deref()
                        .filter(|xml| {
                            layout == FormLayout::V8_3
                                || slots::property(tag, rule.element)
                                    .is_none_or(|spec| spec.non_default(xml))
                        })
                        .map(str::parse::<bool>)
                        .transpose()?
                        .unwrap_or(layout == FormLayout::V8_3 || when_absent);
                    if flag != legacy_default {
                        put(edits, element, old, if flag { "true" } else { "false" })?;
                    }
                }
            }
            FactLoadBehavior::TakeDisallowV83 | FactLoadBehavior::Keep => {
                let keep = rule.load == FactLoadBehavior::Keep;
                let value = if keep {
                    peek(edits, element, rule.element)?
                } else {
                    take(edits, element, rule.element)?
                };
                if !keep && layout == FormLayout::V8_3 && value.is_some() {
                    bail!(
                        "{tag} {} cannot be stored losslessly in the 8.3 layout",
                        rule.element
                    );
                }
                let code = fact_code(rule, tag, value.as_deref(), layout)?;
                store_fact_slot(
                    rule.source,
                    code,
                    root_tail.as_deref_mut(),
                    item.as_deref_mut(),
                    command_tail.as_deref_mut(),
                )?;
            }
            FactLoadBehavior::KeepOnly(keep) => {
                let value = peek(edits, element, rule.element)?;
                let code = fact_code(rule, tag, value.as_deref(), layout)?;
                store_fact_slot(
                    rule.source,
                    code,
                    root_tail.as_deref_mut(),
                    item.as_deref_mut(),
                    command_tail.as_deref_mut(),
                )?;
                keep_only(edits, element, rule.element, keep)?;
            }
            FactLoadBehavior::Custom => {}
        }
    }
    Ok(())
}

fn load_root(
    edits: &mut XmlEdits<'_>,
    root: usize,
    facts: &mut FormLoadFactsV8_5_1,
    layout: FormLayout,
    profile: ProfileId,
) -> Result<()> {
    apply_declarative_load_rules(
        edits,
        root,
        "Form",
        "",
        Some(&mut facts.root_tail),
        None,
        None,
        None,
        PictureAssets::Write(None),
        layout,
    )?;
    // WindowOpeningMode: 8.5 keeps `LockOwnerWindow` and `LockWholeInterface`
    // in the 8.3.27 slot and leaves an explicit `DontBlock` unset there.
    let mode = peek(edits, root, "WindowOpeningMode")?;
    let mode = mode.as_deref().map(|xml| {
        slots::property("Form", "WindowOpeningMode")
            .and_then(|spec| spec.replacement.get(xml))
            .and_then(Option::as_deref)
            .unwrap_or(xml)
            .to_owned()
    });
    facts.root_tail.insert(
        4,
        code_of_map(
            &form_schema::WINDOW_OPENING_MODE_2_21_VALUES,
            mode.as_deref(),
            "<Form> WindowOpeningMode",
        )?,
    );
    match mode.as_deref() {
        Some("LockOwner") => put(edits, root, "WindowOpeningMode", "LockOwnerWindow")?,
        Some("DontBlock") => {
            take(edits, root, "WindowOpeningMode")?;
        }
        _ => {}
    }
    let bar = take(edits, root, "ShowCommandBar")?;
    let location = peek(edits, root, "CommandBarLocation")?;
    let bar = bar.or_else(|| {
        location
            .as_deref()
            .and_then(|value| {
                ibcmd_schema::form_source_defaults::derived_show_command_bar(
                    profile.xml_version(),
                    value,
                )
            })
            .map(str::to_owned)
    });
    facts.root_tail.insert(
        6,
        code_of_map(
            &form_schema::TRI_STATE_VALUES,
            bar.as_deref(),
            "<Form> ShowCommandBar",
        )?,
    );
    let group = peek(edits, root, "Group")?;
    let group_code = code_of_map(
        &form_schema::GROUPING_2_21_VALUES,
        group.as_deref(),
        "<Form> Group",
    )?;
    facts.root_group_horizontal = matches!(group_code.as_str(), "4" | "5");
    facts.root_tail.insert(7, group_code);
    keep_only(
        edits,
        root,
        "Group",
        &["Horizontal", "HorizontalIfPossible", "AlwaysHorizontal"],
    )?;
    facts.root_scale = take(edits, root, "Scale")?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn load_item(
    edits: &mut XmlEdits<'_>,
    element: usize,
    tag: &str,
    name: &str,
    item: &mut ItemFacts,
    source: Option<&dyn MetadataSource>,
    assets: PictureAssets<'_>,
    layout: FormLayout,
) -> Result<()> {
    apply_declarative_load_rules(
        edits,
        element,
        tag,
        name,
        None,
        Some(item),
        None,
        source,
        assets,
        layout,
    )?;
    if tag == sweep::INPUT_TAG
        && let Some(child) = take_subtree(edits, element, sweep::MULTIPLE_PICTURE)?
    {
        if layout == FormLayout::V8_3 {
            bail!("MultipleValuesPicture requires 8.5 storage");
        }
        item.multiple_picture = Some(
            picture_member(edits, child, tag, name, source, assets)
                .context(sweep::MULTIPLE_PICTURE)?,
        );
    }
    if FIELD_TAGS.contains(&tag) {
        load_field_custom(edits, element, tag, item)?;
    }
    match tag {
        "Button" => {
            if let Some(value) = take(edits, element, sweep::SERVER_BEHAVIOR)? {
                let code = slots::property(tag, sweep::SERVER_BEHAVIOR)
                    .and_then(|spec| spec.code(&value))
                    .with_context(|| format!("unknown {} value", sweep::SERVER_BEHAVIOR))?;
                store_fact_slot(
                    sweep::BUTTON_SERVER,
                    code.to_owned(),
                    None,
                    Some(item),
                    None,
                )?;
            }
        }
        ibcmd_form_schema::FormTableSchema::XML_TAG => load_table(edits, element, item)?,
        "UsualGroup" => load_usual_group(edits, element, item)?,
        "HTMLDocumentField" => {
            let borders = edits.direct_children(element, "Border");
            if let [border] = borders.as_slice() {
                let el = &edits.elements[*border];
                let mut reader =
                    quick_xml::Reader::from_str(&edits.xml[el.open_start..el.line_end]);
                let quick_xml::events::Event::Start(open) = reader.read_event()? else {
                    bail!("unsupported HTML document field border");
                };
                let props = crate::parse_form_xml_control_border(&open)?;
                let children = &el.children;
                let [style] = children.as_slice() else {
                    bail!("expected one style in HTML document field border");
                };
                let style_element = &edits.elements[*style];
                let mut style_reader = quick_xml::Reader::from_str(
                    &edits.xml[style_element.open_start..style_element.line_end],
                );
                let quick_xml::events::Event::Start(style_open) = style_reader.read_event()? else {
                    bail!("expected a border style with a value");
                };
                if !props.valid
                    || props.reference.is_some()
                    || style_element.tag
                        != ibcmd_form_schema::FormControlBorderSchema::STYLE_ELEMENT
                    || !crate::form_xml_control_border_style_attrs_are_valid(&style_open)?
                {
                    bail!("unsupported HTML document field border style or attributes");
                }
                let style = simple_text(edits, *style)
                    .ok_or_else(|| anyhow!("missing HTML document field border style"))?;
                let encoded =
                    ibcmd_form_native::format_native_control_border(Some(style), &props.width)
                        .ok_or_else(|| anyhow!("unsupported HTML document field border {style}"))?;
                item.bag_tail.insert(0, encoded);
                edits.remove(*border);
            } else if !borders.is_empty() {
                bail!("duplicate HTML document field border");
            }
        }
        "Page" => {
            let group = peek(edits, element, "Group")?;
            let group_code = code_of_map(
                &form_schema::GROUPING_2_21_VALUES,
                group.as_deref(),
                "Group",
            )?;
            // Unset or AutoScreenTypeSensitive: 8.5 keeps both 8.3.27 group
            // members of the page bag at 1 (184 of 184 BSP pages).
            if matches!(group_code.as_str(), "4" | "5") {
                item.bag.insert(2, "1".to_owned());
                item.bag.insert(16, "1".to_owned());
            }
            item.bag_tail.insert(0, group_code);
            keep_only(
                edits,
                element,
                "Group",
                &["Horizontal", "HorizontalIfPossible", "AlwaysHorizontal"],
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn load_field_custom(
    edits: &mut XmlEdits<'_>,
    element: usize,
    tag: &str,
    item: &mut ItemFacts,
) -> Result<()> {
    // AutoEditMode reads together with EditMode: `true` over EnterOnInput is
    // 3; without it the member is EditMode's own code (Directly 0, unset 1,
    // EnterOnInput 2). The bars and the chart keep EditMode in record member
    // 26, where the 8.3.27 reader skips it.
    let behavior = sweep::SERVER_BEHAVIOR;
    let copies = edits.direct_children(element, behavior);
    if copies.len() > 1 {
        let [first, second, third] = copies.as_slice() else {
            bail!("unexpected number of <{behavior}> copies");
        };
        let value =
            simple_text(edits, *first).with_context(|| format!("missing <{behavior}> value"))?;
        if [second, third]
            .iter()
            .any(|child| simple_text(edits, **child) != Some(value))
        {
            bail!("conflicting <{behavior}> copies");
        }
        edits.remove(*second);
        edits.remove(*third);
    }
    let mut auto = take(edits, element, sweep::AUTO_EDIT)?;
    let bar_like = is_bar_like_edit_mode_field_tag(tag);
    let mut edit_mode = if bar_like {
        take(edits, element, "EditMode")?
    } else {
        peek(edits, element, "EditMode")?
    };
    if edit_mode.as_deref() == Some(sweep::AUTO) && auto.is_none() {
        edit_mode = Some(sweep::ENTER_ON_INPUT.to_owned());
        auto = Some(true.to_string());
        if !bar_like {
            put(edits, element, form_slots::EDIT_MODE, sweep::ENTER_ON_INPUT)?;
        }
    }
    let edit_code = code_of_map(
        &form_schema::FIELD_EDIT_MODE_VALUES,
        edit_mode.as_deref(),
        "EditMode",
    )?;
    let auto_code = match (auto.as_deref(), edit_mode.as_deref()) {
        (Some("true"), Some("EnterOnInput")) => "3".to_owned(),
        (None, _) => edit_code.clone(),
        (Some(auto), mode) => bail!("AutoEditMode {auto} beside EditMode {mode:?} has no 8.5 code"),
    };
    item.tail.insert(2, auto_code);
    if bar_like {
        item.record.insert(26, edit_code);
    }
    if !is_checkbox_field_tag(tag) {
        return Ok(());
    }
    if peek(edits, element, "CheckBoxType")?.is_none()
        && peek(edits, element, "ThreeState")?.as_deref() != Some("true")
    {
        // 8.5 has no `Auto` check box: an unset type is 8.3.27's `Auto`
        // unless the box has three states.
        put(edits, element, "CheckBoxType", "Auto")?;
    }
    Ok(())
}

// Validate each scalar before removing it from the XML. Use the same rules
// as the writer, scanning a form only once even when several facts occur.
fn validate_strict_scalar_elements(xml: &str) -> Result<()> {
    use quick_xml::events::Event;
    let rules = FACT_RULES
        .iter()
        .filter(|rule| {
            matches!(
                rule.load,
                FactLoadBehavior::TakeDisallowV83
                    | FactLoadBehavior::Keep
                    | FactLoadBehavior::TableFlag { .. }
            ) && xml.contains(rule.element)
        })
        .collect::<Vec<_>>();
    let mut reader = quick_xml::NsReader::from_str(xml);
    let mut path = Vec::<(String, bool, quick_xml::events::BytesStart<'_>)>::new();
    loop {
        let event = reader.read_event()?;
        match &event {
            Event::Start(node) | Event::Empty(node) => {
                let local = node.local_name();
                let name = std::str::from_utf8(local.as_ref())?;
                let in_form = matches!(reader.resolve_element(node.name()).0,
                    quick_xml::name::ResolveResult::Bound(ns)
                    if ns.as_ref() == form_schema::FORM_LOGFORM_NS.as_bytes());
                if let Some((parent, parent_in_form, owner)) = path.last()
                    && (rules
                        .iter()
                        .any(|rule| rule.element == name && rule.tags.contains(&parent.as_str()))
                        || sweep::scalars(parent).any(|(property, _)| property == name)
                        || (name == sweep::SERVER_BEHAVIOR
                            && FIELD_TAGS.contains(&parent.as_str())))
                {
                    let refusal = |reason: &str| {
                        let control = crate::xml_attribute_value(owner, "name")
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        anyhow!("Form.xml <{parent}> {control} <{name}> {reason}")
                    };
                    if !in_form || !*parent_in_form || node.name().as_ref() != name.as_bytes() {
                        return Err(refusal("has an unsupported namespace or qualified name"));
                    }
                    if matches!(event, Event::Empty(_)) {
                        return Err(refusal("must carry a value"));
                    }
                    for attribute in node.attributes() {
                        let attr = attribute.map_err(|_| refusal("has a malformed attribute"))?;
                        if attr.key.as_namespace_binding().is_none() {
                            return Err(refusal("has an unsupported attribute"));
                        }
                    }
                }
                if matches!(event, Event::Start(_)) {
                    path.push((name.to_owned(), in_form, node.clone()));
                }
            }
            Event::End(_) => {
                path.pop();
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

fn load_table(edits: &mut XmlEdits<'_>, element: usize, item: &mut ItemFacts) -> Result<()> {
    use rules::TableCommandBar;

    let shown = take(edits, element, "ShowCommandBar")?;
    let location = peek(edits, element, "CommandBarLocation")?;
    let parent = edits.elements[element]
        .parent
        .map(|index| edits.elements[index].tag.as_str());
    let bar = TableCommandBar::from_xml(parent, location.as_deref(), shown.as_deref())
        .map_err(|error| anyhow!("Table.{error}"))?;
    if bar.location != location.as_deref() {
        if let Some(value) = bar.location {
            put(edits, element, "CommandBarLocation", value)?;
        } else {
            take(edits, element, "CommandBarLocation")?;
        }
    }
    item.tail
        .insert(TableCommandBar::SET_SLOT, u8::from(bar.set).to_string());
    item.tail
        .insert(TableCommandBar::VALUE_SLOT, bar.value.to_owned());
    match take(edits, element, "ComplexSettingsViewMode")?.as_deref() {
        None => {}
        Some("Show") => item.complex_settings_view_mode = true,
        Some(other) => bail!("<Table> ComplexSettingsViewMode {other} has no 8.5 code"),
    }
    Ok(())
}

/// A patch retains the inherited body. Native reimport still sets the flag
/// in its field tables. Match both IDs and require the stored location and
/// dormant value to agree before changing that single byte.
pub(crate) fn materialize_snapshot_bars(edits: &XmlEdits<'_>, body: &mut String) -> Result<()> {
    use ibcmd_form_schema::{FormTableSchema, form_control_record_id};
    use rules::TableCommandBar;

    let mut requests = BTreeMap::new();
    for (index, table) in edits.elements.iter().enumerate() {
        let Some(parent) = table.parent else { continue };
        if table.tag != FormTableSchema::XML_TAG
            || !edits.direct_children(index, "ShowCommandBar").is_empty()
        {
            continue;
        }
        let owner = match edits.elements[parent].tag.as_str() {
            Field::REPRESENTABLE => Field::DOCUMENT_CODEC,
            tag => tag,
        };
        if !FIELD_TAGS.contains(&owner) {
            continue;
        }
        let location = peek(edits, index, "CommandBarLocation")?;
        let bar = TableCommandBar::from_xml(Some(owner), location.as_deref(), None)
            .map_err(|error| anyhow!("BaseForm.Table.{error}"))?;
        let key = (
            item_attribute(edits, parent, "id")?.context("missing snapshot field id")?,
            item_attribute(edits, index, "id")?.context("missing snapshot table id")?,
        );
        if requests.insert(key, bar).is_some() {
            bail!("ambiguous snapshot table");
        }
    }
    if requests.is_empty() {
        return Ok(());
    }
    let layout = crate::FormBodyContainer::parse(body)?.layout_range;
    if !ibcmd_form_body::layout_8_5_1::has_valid_form_root_8_5_1_trailer(&body[layout.clone()]) {
        return Ok(());
    }
    let mut stack = vec![layout.start];
    let mut matched = std::collections::BTreeSet::new();
    let mut flags = Vec::new();
    while let Some(start) = stack.pop() {
        let fields = crate::scan_braced_fields(body, start)?;
        stack.extend(fields.iter().filter_map(|range| {
            let nested = body[range.clone()].strip_prefix('{')?;
            (!nested.starts_with('#')).then_some(range.start)
        }));
        let raw = fields.iter().map(|r| &body[r.clone()]).collect::<Vec<_>>();
        let Some(slot) = Field::modern_table_slot(&raw) else {
            continue;
        };
        let Some(field_id) = form_control_record_id(&raw) else {
            continue;
        };
        let table = crate::scan_braced_fields(body, fields[slot].start)?;
        let values = table.iter().map(|r| &body[r.clone()]).collect::<Vec<_>>();
        let Some(id) = form_control_record_id(&values) else {
            continue;
        };
        let Some(bar) = requests.get(&(field_id.to_owned(), id.to_owned())) else {
            continue;
        };
        if !matched.insert((field_id, id)) {
            bail!("ambiguous stored snapshot table");
        }
        if let Some(flag) = crate::stored_table::snapshot_bar_flag(body, &table, bar)? {
            flags.push(flag);
        }
    }
    for flag in flags {
        body.replace_range(flag, "1");
    }
    Ok(())
}

fn load_usual_group(edits: &mut XmlEdits<'_>, element: usize, item: &mut ItemFacts) -> Result<()> {
    if let Some(events) = take_subtree(edits, element, "Events")? {
        let mut handlers = Vec::new();
        for &event in &edits.elements[events].children {
            let open = &edits.xml[edits.elements[event].open_start..edits.elements[event].line_end];
            let name = open
                .find(" name=\"")
                .and_then(|at| {
                    open[at + 7..]
                        .find('"')
                        .map(|end| &open[at + 7..at + 7 + end])
                })
                .ok_or_else(|| anyhow!("a usual group event has no name"))?;
            if name != "Click" {
                bail!("usual group event {name} has no 8.5 identifier");
            }
            handlers.push(unescape_xml(inner_text(edits, event)));
        }
        let mut record = format!("{{{}", handlers.len());
        for handler in &handlers {
            record.push_str(&format!(",{GROUP_CLICK_EVENT_UUID},{}", quote_1c(handler)));
        }
        record.push_str(",1,0");
        for _ in &handlers {
            record.push_str(&format!(",{GROUP_CLICK_EVENT_UUID},0,1"));
        }
        record.push('}');
        item.bag_tail.insert(4, record);
    }
    // A usual group's 8.3.27 default is HorizontalIfPossible.
    let group = peek(edits, element, "Group")?;
    let group_code = code_of_map(
        &form_schema::GROUPING_2_21_VALUES,
        group.as_deref(),
        "Group",
    )?;
    // Unset or AutoScreenTypeSensitive: 8.5 keeps the 8.3.27 group member of
    // the bag at 1 (858 of 858 BSP usual groups).
    if matches!(group_code.as_str(), "4" | "5") {
        item.bag.insert(22, "1".to_owned());
    }
    item.bag_tail.insert(7, group_code);
    keep_only(
        edits,
        element,
        "Group",
        &["Vertical", "Horizontal", "AlwaysHorizontal"],
    )?;
    let scroll = take(edits, element, "ScrollOnCompress")?;
    item.bag_tail.insert(
        8,
        if scroll.as_deref() == Some("true") {
            "1"
        } else {
            "0"
        }
        .to_owned(),
    );
    item.bag_tail.insert(
        9,
        code_of_map(
            &form_schema::TRI_STATE_VALUES,
            scroll.as_deref(),
            "ScrollOnCompress",
        )?,
    );
    // 8.3.27 spelled the button representation `Picture`.
    match peek(edits, element, "ControlRepresentation")?.as_deref() {
        None => {}
        Some("Button") => put(edits, element, "ControlRepresentation", "Picture")?,
        // 8.5.1.1621 and 8.5.4.2145 also accept Picture and omit TitleHyperlink.
        Some("Picture") => {}
        Some("TitleHyperlink") => {
            take(edits, element, "ControlRepresentation")?;
        }
        Some("ButtonInParentElement") => {
            take(edits, element, "ControlRepresentation")?;
            item.bag.insert(11, "2".to_owned());
        }
        Some(other) => bail!("ControlRepresentation {other} has no 8.3.27 spelling"),
    }
    Ok(())
}

/// The pictures 8.5 appends to choice-list values, in document order.
fn load_choice_value_pictures(
    edits: &mut XmlEdits<'_>,
    facts: &mut FormLoadFactsV8_5_1,
    source: Option<&dyn MetadataSource>,
    assets: PictureAssets<'_>,
) -> Result<()> {
    let values = edits
        .elements
        .iter()
        .enumerate()
        .filter(|(_, element)| {
            element.tag == "xr:Value"
                && edits.xml[element.open_start..element.line_end]
                    .split('>')
                    .next()
                    .is_some_and(|open| open.contains("xsi:type=\"FormChoiceListDesTimeValue\""))
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    for value in values {
        let picture = match take_subtree(edits, value, "Picture")? {
            Some(picture) => picture_member(edits, picture, "ChoiceList", "", source, assets)?,
            None => EMPTY_PICTURE.to_owned(),
        };
        facts.choice_value_pictures.push(picture);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The body side (reuses `ibcmd_form_body::layout_8_5_1::parse_raw_node`).

/// Lays a tuple out as the platform writes a form body: a line break before
/// every nested tuple, and before the closing brace of a tuple whose last
/// member is a tuple (1 111 of the 1 120 BSP 8.5 bodies byte for byte with
/// these two rules alone; the rest differ in base64 line breaks only).
fn emit_1c(node: &Node, out: &mut String) {
    match node {
        Node::Leaf(text) => out.push_str(text),
        Node::List(items) => {
            out.push('{');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if matches!(item, Node::List(_)) {
                    out.push_str("\r\n");
                }
                emit_1c(item, out);
            }
            if matches!(items.last(), Some(Node::List(_))) {
                out.push_str("\r\n");
            }
            out.push('}');
        }
    }
}

/// Lays out the generated 8.3 body before it is written to storage.
pub(crate) fn format_8_3_form_storage(body: &str) -> Result<String> {
    let mut node = parse_raw(body)?;
    normalize_8_3_storage_leaves(&mut node)?;
    let mut out = String::with_capacity(body.len());
    emit_1c(&node, &mut out);
    Ok(out)
}

// List appearance uses the grouped line endings of its own document writer.
// Only preserve that representation on the typed, validated binary payload.
fn grouped_list_appearance(members: &[Node]) -> bool {
    let [Node::Leaf(tag), Node::Leaf(kind), Node::List(data)] = members else {
        return false;
    };
    if tag != ibcmd_form_schema::automatic_list::TYPED_VALUE_TAG
        || kind != ibcmd_format_schema::form_commands::DYNAMIC_LIST_KIND_APPEARANCE_UUID
    {
        return false;
    }
    let [Node::Leaf(text)] = data.as_slice() else {
        return false;
    };
    let Some(payload) = text.strip_prefix("#base64:") else {
        return false;
    };
    ibcmd_1c_text::decode_base64_mime(payload)
        .is_some_and(|bytes| payload == ibcmd_1c_text::grouped_base64(&bytes))
}

fn normalize_8_3_storage_leaves(node: &mut Node) -> Result<()> {
    match node {
        Node::List(members) if grouped_list_appearance(members) => {}
        Node::List(members) => {
            for member in members {
                normalize_8_3_storage_leaves(member)?;
            }
        }
        Node::Leaf(text) => {
            if text.starts_with('"') && text.contains('\n') {
                *text = crlf_line_breaks(text);
            } else if let Some(payload) = text.strip_prefix("#base64:") {
                let bytes = ibcmd_1c_text::decode_base64_mime(payload)
                    .ok_or_else(|| anyhow!("the generated form contains invalid base64"))?;
                *text = format!("#base64:{}", ibcmd_1c_text::platform_base64(&bytes));
            }
        }
    }
    Ok(())
}

fn leaf(node: &Node) -> Option<&str> {
    match node {
        Node::Leaf(text) => Some(text),
        Node::List(_) => None,
    }
}

fn is_int(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// `{3,<space>,{<payload>}}`, an 8.3.27 colour.
fn is_color_8_3(members: &[Node]) -> bool {
    if members.len() != 3 || leaf(&members[0]) != Some("3") {
        return false;
    }
    if !matches!(leaf(&members[1]), Some("0" | "1" | "2" | "3" | "4")) {
        return false;
    }
    match &members[2] {
        Node::List(payload) => match payload.as_slice() {
            [Node::Leaf(value)] => is_int(value),
            [Node::Leaf(zero), Node::Leaf(uuid)] => zero == "0" && is_uuid(uuid),
            _ => false,
        },
        Node::Leaf(_) => false,
    }
}

/// `{7,<kind>,<mask>,...,1,<scale>}`, an 8.3.27 font (the 8.5 `{8,...}` is
/// the same tuple renumbered).
fn is_font_8_3(members: &[Node]) -> bool {
    if members.len() < 5 || leaf(&members[0]) != Some("7") {
        return false;
    }
    let (Some(kind), Some(mask)) = (leaf(&members[1]), leaf(&members[2])) else {
        return false;
    };
    if !is_int(mask) || leaf(&members[members.len() - 2]) != Some("1") {
        return false;
    }
    if !leaf(&members[members.len() - 1]).is_some_and(is_int) {
        return false;
    }
    match kind {
        ibcmd_form_schema::FormFontMaskLayout::AUTO_KIND => {
            (members.len() == 5 && mask == ibcmd_form_schema::FormFontMaskLayout::EMPTY_MASK)
                || is_single_property_auto_font_tuple(members)
        }
        "1" | "2" => matches!(members[3], Node::List(_)),
        _ => false,
    }
}

/// `{7,0,<mask>,...,"<face>",1,<scale>}` of 19 members, an 8.3.27 absolute
/// font; 8.5 appends one `0`.
fn is_absolute_font_8_3(members: &[Node]) -> bool {
    members.len() == 19
        && leaf(&members[0]) == Some("7")
        && leaf(&members[1]) == Some("0")
        && leaf(&members[2]).is_some_and(is_int)
        && leaf(&members[16]).is_some_and(|face| face.starts_with('"'))
        && leaf(&members[17]) == Some("1")
        && leaf(&members[18]).is_some_and(is_int)
}

/// Spells every colour and font of a tuple the 8.5 way. No 8.3.27-shaped
/// colour occurs in any of the 9 935 rows of the BSP 8.5 clone
/// (`F:/ibcmd/lab/v85/tools/primcensus.py`), so every one the 8.3.27 writer
/// produces is one 8.5 re-spells.
fn up_convert_primitives(node: &mut Node) {
    let Node::List(members) = node else {
        return;
    };
    for member in members.iter_mut() {
        up_convert_primitives(member);
    }
    if is_color_8_3(members) {
        let space = members[1].clone();
        members[0] = Node::Leaf("4".to_owned());
        members.push(space);
    } else if is_font_8_3(members) {
        members[0] = Node::Leaf("8".to_owned());
    } else if is_absolute_font_8_3(members) {
        members[0] = Node::Leaf("8".to_owned());
        members.push(Node::Leaf("0".to_owned()));
    }
}

/// Rewrites, in place, every 8.3.27 colour and font tuple of a stored text
/// into the 8.5 spelling, leaving every other byte as written: the inverse of
/// `layout_8_5_1::rewrite_primitives_8_5_1_in_place`. For a body 8.5 stores whole
/// (a spreadsheet template), where no 8.3.27-shaped tuple survives
/// (`F:/ibcmd/lab/v85/tools/primcensus.py`: none in the 9 935 BSP 8.5 rows).
pub fn up_convert_primitives_8_5_1_in_place(text: &str) -> String {
    const MAX_TUPLE: usize = 512;
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    let mut cursor = 0;
    let mut index = 0;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'"' {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 2;
                    continue;
                }
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            index += 1;
            continue;
        }
        if byte == b'{'
            && matches!(bytes.get(index + 1), Some(b'3' | b'7'))
            && bytes.get(index + 2) == Some(&b',')
            && let Some(end) = tuple_end(bytes, index, MAX_TUPLE)
            && let Ok(Node::List(members)) = parse_raw(&text[index..end])
        {
            let mut node = Node::List(members);
            let converted = match &mut node {
                Node::List(members) if is_color_8_3(members) => {
                    let space = members[1].clone();
                    members[0] = Node::Leaf("4".to_owned());
                    members.push(space);
                    true
                }
                Node::List(members) if is_font_8_3(members) => {
                    members[0] = Node::Leaf("8".to_owned());
                    true
                }
                Node::List(members) if is_absolute_font_8_3(members) => {
                    members[0] = Node::Leaf("8".to_owned());
                    members.push(Node::Leaf("0".to_owned()));
                    true
                }
                _ => false,
            };
            if converted {
                out.push_str(&text[cursor..index]);
                emit_1c(&node, &mut out);
                cursor = end;
                index = end;
                continue;
            }
        }
        index += 1;
    }
    out.push_str(&text[cursor..]);
    out
}

fn node_of(text: &str) -> Result<Node> {
    let mut node = if text.trim_start().starts_with('{') {
        parse_raw(text)?
    } else {
        Node::Leaf(text.to_owned())
    };
    up_convert_primitives(&mut node);
    Ok(node)
}

/// A group record 8.5 appends to a field or table: the panel the platform
/// generates for it, named after its owner (kind 10 selected-rows actions,
/// 11 row actions).
fn generated_panel(name: &str, kind: u8) -> String {
    format!(
        "{{22,{{0}},1,0,0,{kind},{name},{{1,0}},{{1,0}},0,1,0,0,0,2,2,{UNSET_COLOR},{{7,3,0,1,100}},{{0,0,0}},1,{{0,1,0,1}},0,1,0,0,0,3,3,0}}",
        name = quote_1c(name),
    )
}

/// The search string (`kind` 0) or search control (`kind` 2) addition 8.5
/// appends to a table's selected-rows panel.
fn generated_search_panel(table: &str, table_id: &str, kind: u8) -> String {
    let (suffix, payload, own) = match kind {
        0 => (
            "СтрокаПоиска",
            format!(
                "{{1,0,2,{UNSET_COLOR},{UNSET_COLOR},{UNSET_COLOR},{{7,3,0,1,100}},{{0,1,0}},1,0,0}}"
            ),
            "СтрокаПоиска",
        ),
        _ => (
            "УправлениеПоиском",
            format!(
                "{{1,0,{UNSET_COLOR},{UNSET_COLOR},{UNSET_COLOR},{{7,3,0,1,100}},{{0,1,0}},1,0,0,2}}"
            ),
            "УправлениеПоиском",
        ),
    };
    let panel = format!("{table}ПанельДействийВыделенныхСтрок{suffix}");
    format!(
        "{{6,{{0}},0,0,0,{kind},{panel_name},{{1,0}},{{1,0}},1,1,0,1,{payload},1,\
{{22,{{0}},0,0,0,8,{menu},{{1,0}},{{1,0}},0,1,0,0,0,2,2,{UNSET_COLOR},{{7,3,0,1,100}},{{0,0,0}},1,{{1,1}},0,1,0,0,0,3,3,0}},1,\
{{12,{{0}},0,0,0,0,{tooltip},{{1,0}},{{1,0}},1,0,0,2,2,{UNSET_COLOR},{{7,3,0,1,100}},{{0,0,0}},1,\
{{5,0,0,3,0,{{0,1,0}},{UNSET_COLOR},{UNSET_COLOR},{DEFAULT_BORDER}}},0,1,2,{{1,{{1,0}},0}},0,0,1,0,0,1,0,3,3,0,0}},\
2,{{{table_id},{kind}}},0,3,3,0,{own_name}}}",
        panel_name = quote_1c(&panel),
        menu = quote_1c(&format!("{panel}КонтекстноеМеню")),
        tooltip = quote_1c(&format!("{panel}РасширеннаяПодсказка")),
        own_name = quote_1c(&format!("{table}{own}")),
    )
}

/// The inverse of `layout_8_5_1::bag_revision`, delegated to `ibcmd_format_schema::form`.
fn up_bag(
    owner: &str,
    kind: &str,
    revision: &str,
    len: usize,
) -> Option<(&'static str, &'static [&'static str])> {
    form_schema::up_bag_revision(owner, kind, revision, len)
}

fn fill_multiple_picture(bag: &mut [Node], picture: &str) -> Result<()> {
    let block = bag
        .get_mut(form_slots::MULTIPLE_VALUES_BLOCK)
        .context("missing multiple-value settings")?;
    if matches!(block, Node::List(values) if matches!(values.as_slice(), [node] if leaf(node) == Some(form_slots::INACTIVE_BLOCK)))
    {
        *block = node_of(&ibcmd_form_native::format_input_drop_list_settings(
            false,
            false,
            None,
            "{0}",
            "{0}",
            "{0}",
            None,
            "{7,3,0,1,100}",
            UNSET_COLOR,
        ))?;
    }
    let Node::List(members) = block else {
        bail!("expected a multiple-value settings tuple");
    };
    let fields: Vec<_> = members.iter().map(|n| leaf(n).unwrap_or("")).collect();
    if !form_slots::is_multiple_values_tuple(&fields) {
        bail!("unknown multiple-value settings tuple");
    }
    *members
        .get_mut(form_slots::MULTIPLE_VALUES_PICTURE)
        .context("missing picture member")? = node_of(picture)?;
    Ok(())
}

struct UpConversion<'f> {
    facts: &'f FormLoadFactsV8_5_1,
    choice_values: usize,
}

/// Bumps one form body written in the 8.3.27 layout to what 8.5 stores.
pub fn up_convert_form_body_8_5_1(body: &str, facts: &FormLoadFactsV8_5_1) -> Result<String> {
    let text = body.trim_start_matches('\u{feff}');
    let mut container = parse_raw(text)?;
    let mut state = UpConversion {
        facts,
        choice_values: 0,
    };
    let Node::List(members) = &mut container else {
        bail!("form body is not a tuple");
    };
    // The records first (items, commands, values), then the root trailer.
    for member in members.iter_mut() {
        state.convert(member)?;
    }
    let root = members
        .get_mut(1)
        .ok_or_else(|| anyhow!("form body has no layout"))?;
    up_convert_root(root, facts)?;
    if state.choice_values != facts.choice_value_pictures.len()
        && facts
            .choice_value_pictures
            .iter()
            .any(|picture| picture != EMPTY_PICTURE)
    {
        bail!(
            "the form XML names {} choice-list values with pictures and the body holds {}",
            facts.choice_value_pictures.len(),
            state.choice_values
        );
    }
    up_convert_primitives(&mut container);
    up_convert_leaves(&mut container);
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    emit_1c(&container, &mut out);
    Ok(out)
}

/// Spells the leaves of a form body the way 8.5 stores them (all 1 120 BSP
/// 8.5.1.1150 bodies; the 8.3.27 writer spells them the 8.3.27 way):
///
/// * a line break inside a quoted string is CR LF -- not one lone LF in the
///   strings of those bodies, where the 8.3.27 writer keeps the LF the XML
///   reader gives it;
/// * a base64 payload runs 64 characters a line, each full line followed by
///   CR CR LF (1 523 of 1 523 payloads, the nine whose length is a multiple
///   of 64 included), where 8.3.27 writes CR LF or one line;
/// * an embedded XML document declares the palette namespace wherever it
///   declares the style one, as the exporter's 2.21 files do: the settings
///   document of the attributes section, `<Settings ... xmlns:dcscor=...
///   xmlns:pal=... xmlns:style=...>` in all 1 120 bodies, the only embedded
///   documents that declare the style namespace.
fn up_convert_leaves(node: &mut Node) {
    match node {
        // A list's Appearance is a separate document. Native 8.5 keeps
        // its original namespaces and grouped base64 line endings.
        Node::List(members) if grouped_list_appearance(members) => {}
        Node::List(members) => {
            for member in members.iter_mut() {
                up_convert_leaves(member);
            }
        }
        Node::Leaf(text) => {
            if text.starts_with('"') {
                if text.contains('\n') {
                    *text = crlf_line_breaks(text);
                }
            } else if let Some(payload) = text.strip_prefix("#base64:") {
                *text = base64_leaf_8_5_1(payload);
            }
        }
    }
}

/// A base64 leaf as 8.5 stores it; see [`up_convert_leaves`]. A payload that
/// does not decode is only laid out; one that is not base64 text is kept.
fn base64_leaf_8_5_1(payload: &str) -> String {
    let compact: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    if !compact.is_ascii() {
        return format!("#base64:{payload}");
    }
    let declared = ibcmd_1c_text::decode_base64_mime_lenient(&compact).and_then(|bytes| {
        let document = bytes
            .strip_prefix(b"\xEF\xBB\xBF".as_slice())
            .unwrap_or(&bytes);
        if !document.starts_with(b"<?xml") {
            return None;
        }
        let declared = ibcmd_1c_text::declare_palette_namespace_beside_style(bytes.clone());
        (declared != bytes).then_some(declared)
    });
    let encoded = match declared {
        Some(bytes) => ibcmd_1c_text::encode_base64(&bytes),
        None => compact,
    };
    let mut out = String::with_capacity(8 + encoded.len() + encoded.len() / 64 * 3);
    out.push_str("#base64:");
    for chunk in encoded.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).expect("base64 is ASCII"));
        if chunk.len() == 64 {
            out.push_str("\r\r\n");
        }
    }
    out
}

fn up_convert_root(root: &mut Node, facts: &FormLoadFactsV8_5_1) -> Result<()> {
    let Node::List(members) = root else {
        bail!("form layout is not a tuple");
    };
    if members.first().and_then(leaf) != Some("50") {
        bail!("the 8.3.27 form layout does not declare revision 50");
    }
    members[0] = Node::Leaf("59".to_owned());
    if let Some(state) = &facts.report_state {
        add_report_state(members, state)?;
    }
    let len = members.len();
    if facts.root_group_horizontal {
        let group_at = len
            .checked_sub(10)
            .ok_or_else(|| anyhow!("form root is too short for its group"))?;
        for at in [11, group_at] {
            match members.get_mut(at) {
                Some(Node::Leaf(value)) if value == "0" => *value = "1".to_owned(),
                _ => bail!("the 8.3.27 form root keeps no group member {at} to set"),
            }
        }
    }
    // The trailer's own `{50,...}` tuple sits one member before the end.
    match members.get_mut(
        len.checked_sub(2)
            .ok_or_else(|| anyhow!("form root is too short"))?,
    ) {
        Some(Node::List(tuple)) if tuple.first().and_then(leaf) == Some("50") => {
            tuple[0] = Node::Leaf("59".to_owned());
        }
        _ => bail!("the 8.3.27 form root carries no `{{50,...}}` trailer tuple"),
    }
    if let Some(scale) = &facts.root_scale {
        let at = len
            .checked_sub(8)
            .ok_or_else(|| anyhow!("form root is too short for its scale"))?;
        if leaf(&members[at]) != Some("100") {
            bail!("the 8.3.27 form root keeps no scale where 8.5 reads it");
        }
        members[at] = Node::Leaf(scale.clone());
    }
    let defaults = [
        "{1,0}",
        EMPTY_PICTURE,
        "0",
        "0",
        "3",
        "0",
        "2",
        "4",
        "0",
        "0",
        "2",
        "0",
    ];
    for (index, default) in defaults.iter().enumerate() {
        let value = facts.root_tail.get(&index).map_or(*default, String::as_str);
        members.push(node_of(value)?);
    }
    Ok(())
}

impl UpConversion<'_> {
    fn convert(&mut self, node: &mut Node) -> Result<()> {
        let Node::List(members) = node else {
            return Ok(());
        };
        for member in members.iter_mut() {
            self.convert(member)?;
        }
        if let Some(id) = item_identity(members) {
            return self.convert_item(members, &id).map_err(|error| {
                if let Some(item) = self.facts.items.get(&id) {
                    anyhow!("Form.xml <{}> {} (id {id}) {error:#}", item.tag, item.name)
                } else {
                    anyhow!("Form.xml item id {id} {error:#}")
                }
            });
        }
        if let Some(id) = command_identity(members) {
            let member_count = members
                .get(ibcmd_form_schema::FormCommandSchema::ACTION_BINDING_COUNT_SLOT)
                .and_then(leaf)
                .and_then(|bindings| bindings.parse().ok())
                .and_then(ibcmd_form_schema::FormCommandSchema::member_count_8_3_27);
            if leaf(&members[0]) != Some("9") || member_count != Some(members.len()) {
                bail!(
                    "form command {id} has an invalid 8.3.27 layout ({} members)",
                    members.len()
                );
            }
            members[0] = Node::Leaf("11".to_owned());
            let tail = self.facts.commands.get(&id);
            for index in 0..2 {
                let value = tail
                    .and_then(|tail| tail.get(&index))
                    .map_or("0", String::as_str);
                members.push(node_of(value)?);
            }
            return Ok(());
        }
        // A choice-list value: `{"#",<value class>,{0,...}}` with six members,
        // 8.5 `{1,...}` with its picture appended.
        if members.len() == 3
            && leaf(&members[0]) == Some("\"#\"")
            && leaf(&members[1]) == Some(FORM_CHOICE_LIST_VALUE_UUID)
            && let Node::List(value) = &mut members[2]
        {
            if value.first().and_then(leaf) != Some("0") || value.len() != 6 {
                bail!("a choice-list value is not the 8.3.27 `{{0,...}}` of six members");
            }
            value[0] = Node::Leaf("1".to_owned());
            let picture = self
                .facts
                .choice_value_pictures
                .get(self.choice_values)
                .map_or(EMPTY_PICTURE, String::as_str);
            value.push(node_of(picture)?);
            self.choice_values += 1;
        }
        Ok(())
    }

    fn convert_item(&mut self, members: &mut Vec<Node>, id: &str) -> Result<()> {
        let revision = leaf(&members[0]).unwrap_or_default().to_owned();
        let facts = self.facts.items.get(id);
        let (v8_5_1, tail_defaults): (&str, Vec<String>) = match revision.as_str() {
            "37" => {
                let name = facts
                    .map(|facts| facts.name.clone())
                    .ok_or_else(|| anyhow!("form field {id} is not in the XML"))?;
                let panel = generated_panel(&format!("{name}ПанельДействийВыделенныхСтрок"), 10);
                (
                    "48",
                    [
                        "2", "0", "1", "1", &panel, "0", "0", "2", "0", "0", "1", "2", "0", "0",
                        "0",
                    ]
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                )
            }
            "31" => (
                "34",
                ["0", EMPTY_PICTURE, "0", "0", "0", "1", "\"\""]
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
            ),
            "55" => {
                let name = facts
                    .map(|facts| facts.name.clone())
                    .ok_or_else(|| anyhow!("form table {id} is not in the XML"))?;
                let selected = generated_panel(&format!("{name}ПанельДействийВыделенныхСтрок"), 10);
                let rows = generated_panel(&format!("{name}ДействияСтроки"), 11);
                let search = generated_search_panel(&name, id, 0);
                let control = generated_search_panel(&name, id, 2);
                (
                    "73",
                    [
                        "2", "2", "0", "0", "\"\"", "\"\"", "0", "1", &selected, "0", "2", "0",
                        "2", "1", &rows, "2", "0", "2", "1", "0", "0", "0", "0", "0", "1", &search,
                        "1", &control,
                    ]
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                )
            }
            "22" => ("22", Vec::new()),
            "12" => ("12", Vec::new()),
            "5" => ("6", vec!["\"\"".to_owned()]),
            other => {
                bail!("form item {id} declares 8.3.27 revision {other}, which 8.5 does not name")
            }
        };
        let has_prefix = matches!(members.get(5), Some(Node::List(_)));
        let prefix = form_schema::modern_item_prefix(v8_5_1, members.len(), has_prefix)
            .with_context(|| format!("unsupported revision {v8_5_1} record prefix"))?;
        if revision == "55" && facts.is_some_and(|facts| facts.complex_settings_view_mode) {
            set_complex_settings_view_mode(members, prefix)
                .context("Table ComplexSettingsViewMode")?;
        }
        if let Some(facts) = facts {
            for (index, value) in &facts.record {
                let at = index + prefix;
                if at >= members.len() {
                    bail!("form item {id} has no record member {index}");
                }
                members[at] = node_of(value)?;
            }
        }
        // The property bag, for the records that carry one.
        let bag_slot = form_schema::bag_base_slot(&revision);
        if let Some(base) = bag_slot {
            let kind = members
                .get(5 + prefix)
                .and_then(leaf)
                .ok_or_else(|| anyhow!("form item {id} carries no kind code"))?
                .to_owned();
            let slot = base + prefix;
            let Some(Node::List(bag)) = members.get_mut(slot) else {
                bail!("form item {id} (kind {kind}) carries no property bag at member {slot}");
            };
            let bag_revision = bag.first().and_then(leaf).unwrap_or_default().to_owned();
            let document = facts.is_some_and(|f| f.tag == Field::REPRESENTABLE);
            let (bag_v8_5_1, bag_defaults) = if document {
                if !self.facts.xml_2_22 || revision != Field::RECORD || kind != Field::DOCUMENT_KIND
                    || bag_revision != Field::DOCUMENT_BAG || bag.len() != Field::DOCUMENT_BAG_LEN {
                    bail!("unexpected RepresentableDocumentField property bag");
                }
                Some(("0", &[] as &[&str]))
            } else {
                up_bag(&revision, &kind, &bag_revision, bag.len())
            }
                .ok_or_else(|| {
                    anyhow!(
                        "form item {id} (revision {revision}, kind {kind}) carries a property bag {{{bag_revision},...}} of {} members 8.5 does not name",
                        bag.len()
                    )
                })?;
            if let Some(facts) = facts {
                for (index, value) in &facts.bag {
                    let member = bag.get_mut(*index).ok_or_else(|| {
                        anyhow!("form item {id} has no property bag member {index}")
                    })?;
                    *member = node_of(value)?;
                }
            }
            if let Some(picture) = facts.and_then(|f| f.multiple_picture.as_deref()) {
                fill_multiple_picture(bag, picture).context(sweep::MULTIPLE_PICTURE)?;
            }
            let revision = if self.facts.xml_2_22 {
                form_schema::picture_bag_revision_2_22(&revision, &kind, bag_v8_5_1)
            } else {
                bag_v8_5_1
            };
            bag[0] = Node::Leaf(revision.to_owned());
            for (index, default) in bag_defaults.iter().enumerate() {
                let value = facts
                    .and_then(|facts| facts.bag_tail.get(&index))
                    .map_or(*default, String::as_str);
                bag.push(node_of(value)?);
            }
            if let Some(facts) = facts
                && let Some(index) = facts
                    .bag_tail
                    .keys()
                    .find(|index| **index >= bag_defaults.len())
            {
                bail!("form item {id} names bag member {index}, which its 8.5 bag does not append");
            }
            if document {
                members[Field::KIND + prefix] = Node::Leaf(Field::REPRESENTABLE_KIND.to_owned());
            }
        } else if let Some(facts) = facts
            && (!facts.bag_tail.is_empty() || !facts.bag.is_empty())
        {
            bail!(
                "form item {id} ({}) names bag members and has no bag",
                facts.tag
            );
        }
        members[0] = Node::Leaf(v8_5_1.to_owned());
        for (index, default) in tail_defaults.iter().enumerate() {
            let value = facts
                .and_then(|facts| facts.tail.get(&index))
                .map_or(default.as_str(), String::as_str);
            members.push(node_of(value)?);
        }
        if let Some(facts) = facts
            && let Some(index) = facts
                .tail
                .keys()
                .find(|index| **index >= tail_defaults.len())
        {
            bail!(
                "form item {id} ({}) names record member {index}, which 8.5 does not append",
                facts.tag
            );
        }
        Ok(())
    }
}

/// The state common to freshly initialized report bags in both layouts.
pub(crate) fn report_state_values(
    report: &str,
    configuration: &str,
    script: ConfigurationScriptVariant,
) -> impl Iterator<Item = (&'static str, String)> {
    // The stored value follows the script. The display text in keys 17
    // and 18 stayed the same for both scripts and both language codes.
    const DISPLAY: &str = "{\"S\",\"Основной\"}";
    let variant = match script {
        ConfigurationScriptVariant::Russian => DISPLAY,
        ConfigurationScriptVariant::English => "{\"S\",\"Default\"}",
    };
    let variants = format!(
        "{{\"#\",{},{{6,{},0,0,\
{{1,{{{},{{\"Основной\",0,{variant},{{4,0,{{0}},\"\",-1,-1,0,0,\"\"}},0,0,\"\"}}}}}},\
{{\"Pattern\"}},0,0}}}}",
        form_commands::FORM_VALUE_LIST_TYPE_UUID,
        form_commands::FORM_REPORT_VARIANT_LIST_ITEM_UUID,
        form_commands::FORM_REPORT_VARIANT_LIST_ITEM_UUID,
    );
    let urn = |property: u8| format!("{{\"S\",\"urn:form:md:{property}:{configuration}\"}}");
    let values = [
        urn(14),
        urn(13),
        urn(16),
        urn(15),
        format!("{{\"S\",{}}}", quote_1c(report)),
        variant.to_owned(),
        "{\"B\",0}".to_owned(),
        "{\"U\"}".to_owned(),
        "{\"B\",0}".to_owned(),
        variants,
        DISPLAY.to_owned(),
        "{\"S\",\"\"}".to_owned(),
        format!("{{\"S\",\"{}\"}}", form_commands::NIL_UUID),
    ];
    ibcmd_form_schema::FormRootPropertyBagSchema::REPORT_STORED_STATE_KEYS
        .into_iter()
        .zip(values)
}

/// The report state of a report form's root bag (member 18: a count, then
/// that many key/value pairs, keys ascending), as the 8.5.1.1150 BSP forms
/// store it beside the keys the 8.3.27 writer takes from `Form.xml` (5, 6,
/// 20 references, 7, 21, 23, 27, 29): the default report forms 8-11, the
/// report 12, the variant `Основной` (13, 18 and the one-item variant list
/// 17), flags 14 and 16, 15 undefined, 19 empty, 22 the empty uuid, and the
/// empty references 5, 6, 20 and item 0 in 23 where the XML names none. All
/// but 8-12 are one spelling in every form of both corpora that carries the
/// state (ERP УХ: 210 of 212, the other two external-report copies).
fn add_report_state(members: &mut Vec<Node>, state: &ReportState) -> Result<()> {
    const BAG: usize = 18;
    let empty_reference = format!(
        "{{\"#\",{},{{0,\"\"}}}}",
        form_commands::FORM_REPORT_ATTRIBUTE_REF_UUID
    );
    let count: usize = members
        .get(BAG)
        .and_then(leaf)
        .and_then(|count| count.parse().ok())
        .ok_or_else(|| {
            anyhow!("the report form root carries no property bag count at member {BAG}")
        })?;
    let mut pairs = BTreeMap::new();
    for index in 0..count {
        let key = members
            .get(BAG + 1 + 2 * index)
            .and_then(leaf)
            .and_then(|key| key.parse::<u32>().ok())
            .ok_or_else(|| anyhow!("the report form root bag has no key {index}"))?;
        let value = members
            .get(BAG + 2 + 2 * index)
            .cloned()
            .ok_or_else(|| anyhow!("the report form root bag has no value {index}"))?;
        pairs.insert(key, value);
    }
    if !pairs.contains_key(&7) {
        bail!("the report form root bag holds no report form type (key 7)");
    }
    let defaults = [
        (5, empty_reference.clone()),
        (6, empty_reference.clone()),
        (20, empty_reference),
        (23, "{\"N\",0}".to_owned()),
    ];
    // This older 8.5 path fills vacancies only. Fresh imports already
    // carry the measured script-specific values when available.
    let stored = report_state_values(
        &state.report,
        &state.configuration,
        ConfigurationScriptVariant::Russian,
    )
    .map(|(key, value)| (key.parse::<u32>().expect("numeric report key"), value));
    for (key, value) in defaults.into_iter().chain(stored) {
        if let std::collections::btree_map::Entry::Vacant(entry) = pairs.entry(key) {
            entry.insert(node_of(&value)?);
        }
    }
    let mut replacement = vec![Node::Leaf(pairs.len().to_string())];
    for (key, value) in pairs {
        replacement.push(Node::Leaf(key.to_string()));
        replacement.push(value);
    }
    members.splice(BAG..BAG + 1 + 2 * count, replacement);
    Ok(())
}

/// Key 21 of a table's keyed property bag (member 54: a count, then that many
/// key/value pairs, keys ascending): `ComplexSettingsViewMode` `Show`. The
/// three 8.5.1.1150 BSP tables that write it hold no empty key 19 beside it.
fn set_complex_settings_view_mode(members: &mut Vec<Node>, prefix: usize) -> Result<()> {
    let at = 54 + prefix;
    let count: usize = members
        .get(at)
        .and_then(leaf)
        .and_then(|count| count.parse().ok())
        .ok_or_else(|| anyhow!("the table record carries no property bag count at member {at}"))?;
    // The count comes from the record. Bound it before reserving or
    // computing the end of the key/value range.
    if count > (members.len() - at - 1) / 2 {
        bail!("property bag count {count} exceeds the table record");
    }
    let mut pairs = Vec::with_capacity(count + 1);
    for index in 0..count {
        let key = members
            .get(at + 1 + 2 * index)
            .and_then(leaf)
            .and_then(|key| key.parse::<u32>().ok())
            .ok_or_else(|| anyhow!("the table property bag has no key {index}"))?;
        let value = members
            .get(at + 2 + 2 * index)
            .cloned()
            .ok_or_else(|| anyhow!("the table property bag has no value {index}"))?;
        pairs.push((key, value));
    }
    pairs.retain(|(key, value)| {
        !(*key == 19 && matches!(value, Node::List(items) if items.len() == 2 && leaf(&items[0]) == Some("\"S\"") && leaf(&items[1]) == Some("\"\"")))
    });
    if pairs.iter().any(|(key, _)| *key == 21) {
        bail!("the table property bag already holds key 21");
    }
    pairs.push((
        21,
        parse_raw(&format!(
            "{{\"#\",{},0}}",
            COMPLEX_SETTINGS_VIEW_MODE_TYPE_UUID
        ))?,
    ));
    pairs.sort_by_key(|(key, _)| *key);
    let mut replacement = vec![Node::Leaf(pairs.len().to_string())];
    for (key, value) in pairs {
        replacement.push(Node::Leaf(key.to_string()));
        replacement.push(value);
    }
    members.splice(at..at + 1 + 2 * count, replacement);
    Ok(())
}

/// A form item record: `{<revision>,{<id>,<form item class>},...}`.
fn item_identity(members: &[Node]) -> Option<String> {
    if members.len() < 20 || !leaf(&members[0]).is_some_and(is_int) {
        return None;
    }
    match &members[1] {
        Node::List(identity) => match identity.as_slice() {
            [Node::Leaf(id), Node::Leaf(class)] if class == FORM_ITEM_CLASS_UUID && is_int(id) => {
                Some(id.clone())
            }
            _ => None,
        },
        Node::Leaf(_) => None,
    }
}

fn command_identity(members: &[Node]) -> Option<String> {
    if members.len() <= 4 {
        return None;
    }
    match &members[1] {
        Node::List(identity) => match identity.as_slice() {
            [Node::Leaf(id), Node::Leaf(class)]
                if class == FORM_COMMAND_CLASS_UUID && is_int(id) =>
            {
                Some(id.clone())
            }
            _ => None,
        },
        Node::Leaf(_) => None,
    }
}

pub(crate) fn compile_form_8_5_with_defaults(
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
    layout: FormLayout,
    mut defaults: crate::RootPatchDefaults,
) -> Result<String> {
    let xml = std::str::from_utf8(form_xml).context("8.5 Form.xml is not valid UTF-8")?;
    let (xml20, mut facts) = down_convert_xml_2_21_form_as(xml, source, items_root, layout)?;
    // The native 2.21 and 2.22 imports leave this bag empty of variant
    // state. Do not reintroduce it when promoting a fresh quiet main form.
    if defaults.fresh_ordinary
        && facts
            .report_state
            .as_ref()
            .is_some_and(|state| state.quiet_main)
        && let Some(config) = source.and_then(crate::dynamic_list::automatic::configuration)
        && ConfigurationScriptVariant::from_metadata_name(&config.script_variant).is_some()
    {
        facts.report_state = None;
    }
    // The projected root says 2.20 even when Gantt settings use 2.22.
    defaults.projected_from_xml_2_22 = is_xml_2_22_form(form_xml);
    defaults.native_8_5_layout = layout == FormLayout::V8_5_1;
    let body = crate::compile_native_form_body_8_3_inner(
        xml20.as_bytes(),
        module_text,
        source,
        items_root,
        None,
        defaults,
    )
    .map_err(|error| form_error(items_root, error))?;
    match layout {
        FormLayout::V8_3 => Ok(body),
        FormLayout::V8_5_1 => {
            up_convert_form_body_8_5_1(&body, &facts).map_err(|error| form_error(items_root, error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_version_fills_only_a_missing_unqualified_version() {
        let source =
            "\u{feff}<!-- <Form version='2.20'/> --><Form xmlns:x='urn:other' x:version='2.21'/>";
        let versioned = form_with_descriptor_version(source.as_bytes(), Some("2.22")).unwrap();
        assert!(is_xml_2_22_form(&versioned));
        assert!(versioned.starts_with(b"\xef\xbb\xbf"));
        assert_eq!(
            form_with_descriptor_version(&versioned, Some("2.20")).unwrap(),
            versioned
        );
        assert!(form_with_descriptor_version(source.as_bytes(), Some("2.19")).is_err());
    }

    #[test]
    fn dialect_comes_from_the_real_form_root() {
        let prologue = format!("<!-- <Form version='2.22'> {} -->", "x".repeat(9000));
        let source = format!(
            r#"{prologue}<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version = '2.21'><Attributes/></Form>"#
        );
        assert!(is_xml_2_21_form(source.as_bytes()));
        assert!(!is_xml_2_22_form(source.as_bytes()));
        let (converted, _) = down_convert_xml_2_21_form(&source, None, None).unwrap();
        assert!(converted.starts_with(&prologue));
        assert!(converted.contains("version = '2.20'"));
        let modern = format!("{}<Form version='2.22'/>", " ".repeat(9000));
        assert!(is_xml_2_22_form(modern.as_bytes()));
        assert!(!is_xml_2_21_form(
            b"<!-- <Form version='2.21'> --><Form version='2.20'/>"
        ));
    }

    #[test]
    fn conversion_preserves_inline_table_and_data_path() {
        let input = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
            <ChildItems>
                <Table name="Probe" id="1"><DataPath>Rows</DataPath><ContextMenu name="Menu" id="2"/>
                </Table>
            </ChildItems>
        </Form>"#;
        let (xml, _) =
            down_convert_xml_2_21_form_as(input, None, None, FormLayout::V8_5_1).unwrap();
        crate::validate_form_xml_document(xml.as_bytes()).unwrap();
        assert!(xml.contains("<DataPath>Rows</DataPath>"), "{xml}");
    }

    #[test]
    fn page_preserves_horizontal_defaults_and_explicit_hidden_title() {
        let input = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
            <ChildItems><Pages name="Tabs" id="1"><ChildItems><Page name="Details" id="2">
            <ShowTitle>false</ShowTitle></Page></ChildItems></Pages></ChildItems></Form>"#;
        let (xml, facts) =
            down_convert_xml_2_21_form_as(input, None, None, FormLayout::V8_5_1).unwrap();
        let page = &facts.items["2"];
        assert_eq!(page.bag[&2], "1");
        assert_eq!(page.bag[&16], "1");
        assert!(xml.contains("<ShowTitle>false</ShowTitle>"), "{xml}");
    }

    #[test]
    fn field_sweep_extends_the_paired_corpus_only_in_modern_storage() {
        for (rule, tag, xml, code) in [
            (rules::WIDTH_IN_CARD, "LabelField", "Full", "1"),
            (
                rules::CELL_HYPERLINK_REPRESENTATION,
                "CheckBoxField",
                "DontShow",
                "2",
            ),
        ] {
            assert_eq!(
                fact_code(&rule, tag, Some(xml), FormLayout::V8_5_1).unwrap(),
                code
            );
            assert!(fact_code(&rule, tag, Some(xml), FormLayout::V8_3).is_err());
            assert!(fact_code(&rule, tag, Some("Unknown"), FormLayout::V8_5_1).is_err());
        }
    }

    #[test]
    fn paired_corpus_alone_limits_the_field_classes() {
        let width = ibcmd_format_schema::form_v85_rules::WIDTH_IN_CARD.values_for("LabelField");
        assert!(code_of(width, Some("Full"), "WidthInCard").is_err());
        assert_eq!(code_of(width, Some("Half"), "WidthInCard").unwrap(), "2");

        let hyperlink = ibcmd_format_schema::form_v85_rules::CELL_HYPERLINK_REPRESENTATION
            .values_for("CheckBoxField");
        assert!(code_of(hyperlink, Some("DontShow"), "CellHyperlinkRepresentation").is_err());
        assert_eq!(
            code_of(hyperlink, Some("Show"), "CellHyperlinkRepresentation").unwrap(),
            "1"
        );
    }

    #[test]
    fn unset_table_flags_use_the_measured_defaults_of_each_layout() {
        let form = |members: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n\t<ChildItems>\r\n\t\t<Table name=\"Список\" id=\"1\">\r\n\t\t\t<Representation>List</Representation>\r\n{members}\t\t\t<DataPath>Список</DataPath>\r\n\t\t</Table>\r\n\t</ChildItems>\r\n</Form>"
            )
        };
        let table = |xml: &str, layout| {
            let (xml20, _) = down_convert_xml_2_21_form_as(xml, None, None, layout).unwrap();
            let start = xml20.find("<Table").unwrap();
            let end = xml20.find("</Table>").unwrap();
            xml20[start..end].to_string()
        };
        // 8.5.1.1621 and 8.5.4.2145 clear only the old vertical flag on import.
        let unset = form("");
        let v8_5_1 = table(&unset, FormLayout::V8_5_1);
        assert!(!v8_5_1.contains("HorizontalLines"), "{v8_5_1}");
        assert!(
            v8_5_1.contains("<VerticalLines>false</VerticalLines>"),
            "{v8_5_1}"
        );
        assert!(
            v8_5_1.contains("<UseAlternationRowColor>true</UseAlternationRowColor>"),
            "{v8_5_1}"
        );
        let v8_3 = table(&unset, FormLayout::V8_3);
        assert!(
            !v8_3.contains("HorizontalLines") && !v8_3.contains("VerticalLines"),
            "{v8_3}"
        );
        assert!(
            v8_3.contains("<UseAlternationRowColor>true</UseAlternationRowColor>"),
            "{v8_3}"
        );
        // An explicit false reads the same in both.
        let off = form(
            "\t\t\t<HorizontalLinesBWA>false</HorizontalLinesBWA>\r\n\t\t\t<VerticalLinesBWA>false</VerticalLinesBWA>\r\n\t\t\t<UseAlternationRowColorBWA>false</UseAlternationRowColorBWA>\r\n",
        );
        for layout in [FormLayout::V8_5_1, FormLayout::V8_3] {
            let read = table(&off, layout);
            assert!(
                read.contains("<HorizontalLines>false</HorizontalLines>"),
                "{read}"
            );
            assert!(
                read.contains("<VerticalLines>false</VerticalLines>"),
                "{read}"
            );
            assert!(!read.contains("UseAlternationRowColor"), "{read}");
        }
    }

    #[test]
    fn bag_table_inverts_the_exporter_table() {
        let owners = [("22", 0..=9), ("37", 0..=20), ("12", 0..=1)];
        let mut checked = 0;
        let mut aliases = 0;
        for (owner, kinds) in owners {
            for kind in kinds {
                let kind = kind.to_string();
                for revision in 0..=40 {
                    for len in 0..=80 {
                        let revision = revision.to_string();
                        if let Some((v8_3, appended)) = ibcmd_form_body::layout_8_5_1::bag_revision(
                            owner, &kind, &revision, len,
                        ) {
                            let (v8_5_1, defaults) = up_bag(owner, &kind, v8_3, len - appended)
                                .unwrap_or_else(|| {
                                    panic!("no inverse for {owner}/{kind}/{revision}/{len}")
                                });
                            // E16 measures two additional revisions with the same suffix
                            // lengths, 14/26 for fields and 8/15 for decorations.
                            let expected = match (owner, kind.as_str(), revision.as_str(), len) {
                                ("37", "4", "14", 26) | ("12", "1", "8", 15) => {
                                    aliases += 1;
                                    form_schema::picture_bag_revision_2_22(owner, &kind, v8_5_1)
                                }
                                _ => v8_5_1,
                            };
                            assert_eq!((expected, defaults.len()), (revision.as_str(), appended));
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert_eq!((checked, aliases), (33, 2));
    }

    #[test]
    fn list_appearance_keeps_its_own_namespaces_in_8_5() {
        // A lone style declaration never gets a palette, even in an ordinary
        // document. Include a second prefix to exercise the typed exception.
        let xml = r#"<?xml version="1.0"?><ConditionalAppearance xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core" xmlns:style="http://v8.1c.ru/8.1/data/ui/style"/>"#;
        let kind = ibcmd_format_schema::form_commands::DYNAMIC_LIST_KIND_APPEARANCE_UUID;
        let token = ibcmd_1c_text::asset_base64_token(xml.as_bytes());
        let mut node = parse_raw(&format!("{{\"#\",{kind},{token}}}")).unwrap();
        let original = node.clone();
        up_convert_leaves(&mut node);
        assert_eq!(node, original);
        let mut other = parse_raw(&format!("{{{token}}}")).unwrap();
        up_convert_leaves(&mut other);
        let with_palette = xml.replace(
            " xmlns:style=",
            r#" xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" xmlns:style="#,
        );
        let expected = ibcmd_1c_text::platform_base64_token(with_palette.as_bytes());
        assert_eq!(other, parse_raw(&format!("{{{expected}}}")).unwrap());
    }

    #[test]
    fn spells_strings_and_base64_the_8_5_1_way() {
        let settings = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Settings xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\"/>";
        let with_pal = settings.replace(
            " xmlns:style=",
            " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" xmlns:style=",
        );
        let body = format!(
            "{{\"a\nb\",\"c\r\nd\",{{#base64:{}}}}}",
            ibcmd_1c_text::encode_base64(settings.as_bytes())
        );
        let mut node = parse_raw(&body).unwrap();
        up_convert_leaves(&mut node);
        let Node::List(members) = &node else { panic!() };
        assert_eq!(leaf(&members[0]), Some("\"a\r\nb\""));
        assert_eq!(leaf(&members[1]), Some("\"c\r\nd\""));
        let Node::List(document) = &members[2] else {
            panic!()
        };
        let text = leaf(&document[0]).unwrap();
        let encoded = ibcmd_1c_text::encode_base64(with_pal.as_bytes());
        let lines: Vec<&str> = text["#base64:".len()..].split("\r\r\n").collect();
        assert_eq!(lines.concat(), encoded);
        assert!(lines[..lines.len() - 1].iter().all(|line| line.len() == 64));
        assert!(!lines.last().unwrap().is_empty() || encoded.len().is_multiple_of(64));
        // A payload of exactly 64 characters keeps the break after it.
        assert_eq!(
            base64_leaf_8_5_1(&"A".repeat(64)),
            format!("#base64:{}\r\r\n", "A".repeat(64))
        );
    }

    #[test]
    fn writes_the_report_state_beside_the_xml_keys() {
        let mut members = vec![Node::Leaf("59".to_owned())];
        members.extend((1..18).map(|_| Node::Leaf("0".to_owned())));
        members.push(Node::Leaf("2".to_owned()));
        members.push(Node::Leaf("7".to_owned()));
        members.push(parse_raw("{\"#\",acbc2eeb-2efb-48e4-b78a-661fd09fcf80,0}").unwrap());
        members.push(Node::Leaf("23".to_owned()));
        members.push(parse_raw("{\"N\",3}").unwrap());
        members.push(Node::Leaf("tail".to_owned()));
        let state = ReportState {
            report: "Отчет.Пример".to_owned(),
            quiet_main: false,
            configuration: "11111111-2222-3333-4444-555555555555".to_owned(),
        };
        add_report_state(&mut members, &state).unwrap();
        let mut out = String::new();
        emit_1c(&Node::List(members.clone()), &mut out);
        let flat = out.replace("\r\n", "");
        // Keys 7 and 23 from the XML, sixteen added: 5, 6, 8-20, 22.
        assert!(flat.contains(",18,5,{\"#\",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{0,\"\"}},6,"));
        assert!(
            flat.contains(",8,{\"S\",\"urn:form:md:14:11111111-2222-3333-4444-555555555555\"},9,")
        );
        assert!(flat.contains(",12,{\"S\",\"Отчет.Пример\"},13,{\"S\",\"Основной\"},14,{\"B\",0},15,{\"U\"},16,{\"B\",0},17,"));
        assert!(
            flat.contains(
                ",22,{\"S\",\"00000000-0000-0000-0000-000000000000\"},23,{\"N\",3},tail}"
            )
        );
        assert_eq!(leaf(&members[18]), Some("18"));
    }

    #[test]
    fn lays_out_like_the_platform() {
        let node = parse_raw("{4,{59,0,{1,1,{\"ru\",\"a\"}},{0}},\"m\"}").unwrap();
        let mut out = String::new();
        emit_1c(&node, &mut out);
        assert_eq!(
            out,
            "{4,\r\n{59,0,\r\n{1,1,\r\n{\"ru\",\"a\"}\r\n},\r\n{0}\r\n},\"m\"}"
        );
    }

    #[test]
    fn auto_font_height_up_converts_in_place() {
        for height in ["90", "95"] {
            let input = format!("{{0,\r\n{{7,3,2,{height},1,100}},\"keep\"}}");
            let expected = format!("{{0,\r\n{{8,3,2,{height},1,100}},\"keep\"}}");
            assert_eq!(up_convert_primitives_8_5_1_in_place(&input), expected);
        }
    }

    #[test]
    fn auto_font_height_up_converts_as_a_tree() {
        let mut node = parse_raw("{0,{7,3,2,90,1,100},\"keep\"}").unwrap();
        up_convert_primitives(&mut node);
        assert_eq!(node, parse_raw("{0,{8,3,2,90,1,100},\"keep\"}").unwrap());
    }

    #[test]
    fn auto_font_up_conversion_keeps_known_profiles_and_unknown_bytes() {
        for (input, expected) in [
            ("{7,3,0,1,100}", "{8,3,0,1,100}"),
            ("{7,3,4,700,1,100}", "{8,3,4,700,1,100}"),
            ("{7,3,8,1,1,100}", "{8,3,8,1,1,100}"),
            (
                "{7,1,3,{1},120,\"Arial\",1,100}",
                "{8,1,3,{1},120,\"Arial\",1,100}",
            ),
        ] {
            let mut node = parse_raw(input).unwrap();
            up_convert_primitives(&mut node);
            assert_eq!(node, parse_raw(expected).unwrap());
            assert_eq!(
                parse_raw(&up_convert_primitives_8_5_1_in_place(input)).unwrap(),
                node
            );
        }
        for input in [
            "{8,3,2,90,1,100}",
            "{7,3,0,90,1,100}",
            "{7,3,4,90,1,100}",
            "{7,3,8,0,1,100}",
            "{7,3,4,700,1,110}",
            "{7,3,514,90,1,100}",
            "{7,3,2,90,91,1,100}",
            "{7,3,2,\"90\",1,100}",
            "{7,3,2,90,0,100}",
            "{7,3,2,90,1,101}",
        ] {
            assert_eq!(up_convert_primitives_8_5_1_in_place(input), input);
            let mut node = parse_raw(input).unwrap();
            let expected = node.clone();
            up_convert_primitives(&mut node);
            assert_eq!(node, expected, "{input}");
        }
    }

    #[test]
    fn respells_colours_and_fonts() {
        let mut node =
            parse_raw("{{3,4,{0}},{3,3,{0,11111111-2222-3333-4444-555555555555}},{7,3,0,1,100}}")
                .unwrap();
        up_convert_primitives(&mut node);
        let mut out = String::new();
        emit_1c(&node, &mut out);
        assert_eq!(
            out.replace("\r\n", ""),
            "{{4,4,{0},4},{4,3,{0,11111111-2222-3333-4444-555555555555},3},{8,3,0,1,100}}"
        );
    }

    fn hierarchy_table(property: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n\t<ChildItems>\r\n\t\t<Table name=\"Rows\" id=\"1\">\r\n{property}\t\t</Table>\r\n\t</ChildItems>\r\n</Form>"
        )
    }

    #[test]
    fn explicit_table_visibility_cannot_hide_an_unknown_location() {
        for (location, shown) in [("Side", "auto"), ("Bottom", "sometimes")] {
            let xml = hierarchy_table(&format!(
                "\t\t\t<CommandBarLocation>{location}</CommandBarLocation>\r\n\
                 \t\t\t<ShowCommandBar>{shown}</ShowCommandBar>\r\n"
            ));
            assert!(down_convert_xml_2_21_form(&xml, None, None).is_err());
        }
    }

    #[test]
    fn picture_color_alias_in_221_and_direct_load_item_for_222_without_production_routing() {
        for tag in ["PictureField", "PictureDecoration"] {
            let xml = hierarchy_table("\t\t\t<TextColor>#112233</TextColor>\r\n\t\t\t<PictureColor>#445566</PictureColor>\r\n")
                .replace("Table", tag);
            let (projected, _) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert!(projected.contains("<TextColor>#445566</TextColor>"));
            assert!(!projected.contains("PictureColor"));
            let xml = xml.replace("2.21", "2.22");
            let mut edits = XmlEdits::new_lenient(&xml).unwrap();
            let index = edits
                .elements
                .iter()
                .position(|item| item.tag == tag)
                .unwrap();
            let mut item = ItemFacts::default();
            load_item(
                &mut edits,
                index,
                tag,
                "Rows",
                &mut item,
                None,
                PictureAssets::Write(None),
                FormLayout::V8_5_1,
            )
            .unwrap();
            let projected = super::super::xml_2_21_writer::finish_xml_2_21_edits(edits).unwrap();
            assert!(projected.contains("<TextColor>#112233</TextColor>"));
            assert!(!projected.contains("PictureColor"));
            let rule = FACT_OBJECT_RULES
                .iter()
                .find(|rule| rule.tags.contains(&tag) && rule.object == FactObject::Color)
                .unwrap();
            let FactSource::Bag(_, slot) = rule.source else {
                unreachable!()
            };
            assert!(!item.bag_tail.contains_key(&slot));
        }
    }

    #[test]
    fn table_bag_count_is_bounded_before_allocation() {
        let mut members = vec![Node::Leaf("0".into()); 55];
        members[0] = Node::Leaf("55".into());
        members[1] = Node::List(vec![
            Node::Leaf("17".into()),
            Node::Leaf(FORM_ITEM_CLASS_UUID.into()),
        ]);
        members[54] = Node::Leaf(usize::MAX.to_string());
        let mut facts = FormLoadFactsV8_5_1::default();
        facts.items.insert(
            "17".into(),
            ItemFacts {
                tag: "Table".into(),
                name: "Rows".into(),
                complex_settings_view_mode: true,
                ..Default::default()
            },
        );
        let mut state = UpConversion {
            facts: &facts,
            choice_values: 0,
        };
        let error = state.convert(&mut Node::List(members)).unwrap_err();
        let message = error.to_string();
        for part in [
            "Form.xml",
            "Table",
            "Rows",
            "ComplexSettingsViewMode",
            "count",
        ] {
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn form_context_preserves_missing_input_but_never_allows_damaged_metadata() {
        use std::io::ErrorKind;
        for kind in [ErrorKind::NotFound, ErrorKind::InvalidData] {
            let error = form_error(
                Some(Path::new("Item/Ext/Form/Items")),
                std::io::Error::new(kind, "Role.Reader").into(),
            );
            assert_eq!(
                crate::permits_stored_form_import_patch(&error),
                kind == ErrorKind::NotFound
            );
            assert!(format!("{error:#}").contains("Role.Reader"));
        }
    }

    #[test]
    fn named_forms_keep_the_missing_service_refusal_for_compact_fallback() {
        let items = Path::new("Item/Ext/Form/Items");
        for dialect in ["2.21", "2.22"] {
            let xml =
                format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}"/>"#);
            let xml = xml.as_bytes();
            let error = crate::compile_native_form_body_through(xml, None, None, Some(items))
                .expect_err("the native writer requires an auto command bar");
            assert!(
                crate::permits_compact_form_fallback(xml, &error),
                "{error:#}"
            );
            let message = format!("{error:#}");
            assert!(message.contains("Form.xml Item"), "{message}");
            assert!(message.contains("no auto command bar"), "{message}");
        }
    }

    #[test]
    fn named_forms_keep_stored_root_refusals_out_of_the_compact_writer() {
        use ibcmd_form_schema::FormRootItemReferenceSchema;

        let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><AutoCommandBar name="Bar" id="-1"/></Form>"#;
        let defaults = crate::RootPatchDefaults {
            stored_keys: vec![FormRootItemReferenceSchema::GROUP_LIST_KEY.to_owned()],
            ..Default::default()
        };
        let error = compile_form_8_5_with_defaults(
            xml,
            None,
            None,
            Some(Path::new("Item/Ext/Form/Items")),
            FormLayout::V8_5_1,
            defaults,
        )
        .expect_err("a plain form cannot preserve a dynamic list's stored group");
        assert!(
            error.is::<crate::StoredFormRootAdmissionError>(),
            "{error:#}"
        );
        assert!(!crate::permits_compact_form_fallback(xml, &error));
        assert!(format!("{error:#}").contains("Form.xml Item"));
    }

    #[test]
    fn strict_scalar_errors_identify_the_form_control_without_echoing_input() {
        for property in [
            "<Orientation/>",
            "<Orientation xmlns='urn:other'>private-input</Orientation>",
            "<Orientation extra='x'>private-input</Orientation>",
            "<Orientation>private-input</Orientation>",
        ] {
            let xml = hierarchy_table(property).replace("Table", "TrackBarField");
            let items = Path::new("Example/Ext/Form/Items");
            let error = down_convert_xml_2_21_form(&xml, None, Some(items)).unwrap_err();
            let message = error.to_string();
            for part in [
                "Form.xml",
                "Example",
                "TrackBarField",
                "Rows",
                "Orientation",
            ] {
                assert!(message.contains(part), "{message}");
            }
            assert!(!message.contains("private-input"), "{message}");
        }
    }

    #[test]
    fn label_password_mode_survives_both_layouts() {
        for layout in [FormLayout::V8_3, FormLayout::V8_5_1] {
            for value in ["false", "true"] {
                let property = format!("<PasswordMode>{value}</PasswordMode>");
                let xml = hierarchy_table(&format!("\t\t\t{property}\r\n"))
                    .replace("Table", "LabelField");
                let (projected, _) =
                    down_convert_xml_2_21_form_as(&xml, None, None, layout).unwrap();
                assert!(projected.contains(&property));
                let invalid = xml.replace(&property, "<PasswordMode>bad</PasswordMode>");
                let error =
                    down_convert_xml_2_21_form_as(&invalid, None, None, layout).unwrap_err();
                assert!(format!("{error:#}").contains("bad"));
            }
        }
    }

    #[test]
    fn extended_facts_cannot_disappear_in_legacy_storage() {
        for (tag, element, value) in [
            ("Button", "ShowAsCard", "true"),
            ("CheckBoxField", "HorizontalStretch", "true"),
            ("CheckBoxField", "TumblerRepresentation", "Text"),
            ("InputField", "CellMark", "IconCircle"),
            ("LabelField", "CellMark", "ShapeUnderTextOval"),
            ("InputField", "TimeChoiceMode", "Interval60Minutes"),
            ("PictureDecoration", "BackgroundShowMode", "DontShow"),
            ("PictureField", "BackgroundShowMode", "ShowAndIncreaseSize"),
            ("RadioButtonField", "HorizontalAlign", "Center"),
            (
                "SpreadSheetDocumentField",
                "CellActionsButtonViewMode",
                "DontShow",
            ),
            ("Table", "MobileDeviceTableType", "Cards"),
        ] {
            let form = |property: &str| {
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
    <ChildItems><{tag} name="Control" id="1">
        {property}
    </{tag}></ChildItems>
</Form>"#
                )
            };
            let xml = form(&format!("<{element}>{value}</{element}>"));
            down_convert_xml_2_21_form_as(&xml, None, None, FormLayout::V8_5_1)
                .unwrap_or_else(|error| panic!("{tag} {element}: {error:#}"));
            down_convert_xml_2_21_form_as(&form(""), None, None, FormLayout::V8_3)
                .unwrap_or_else(|error| panic!("empty {tag}: {error:#}"));
            for attr in [r#"extra="x""#, r#"xmlns="urn:other""#, r#"xmlns="""#] {
                let bad = form(&format!("<{element} {attr}>{value}</{element}>"));
                assert!(
                    down_convert_xml_2_21_form_as(&bad, None, None, FormLayout::V8_5_1).is_err(),
                    "lost {tag} {element} {attr}"
                );
            }
            let err = down_convert_xml_2_21_form_as(&xml, None, None, FormLayout::V8_3)
                .err()
                .unwrap_or_else(|| panic!("lost {tag} {element}"));
            assert!(
                format!("{err:#}")
                    .contains(&format!("{tag} {element} cannot be stored losslessly")),
                "{err:#}"
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_is_encoded_in_table_tail() {
        for (property, expected) in [
            ("", "0"),
            (
                "\t\t\t<HierarchyPanelLocation>None</HierarchyPanelLocation>\r\n",
                "1",
            ),
        ] {
            let xml = hierarchy_table(property);
            let (xml20, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert!(!xml20.contains("HierarchyPanelLocation"));
            assert_eq!(
                facts.items["1"].tail.get(&2).map(String::as_str),
                Some(expected)
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_rejects_unknown_and_lossy_layouts() {
        let unknown =
            hierarchy_table("\t\t\t<HierarchyPanelLocation>Unknown</HierarchyPanelLocation>\r\n");
        assert!(down_convert_xml_2_21_form(&unknown, None, None).is_err());
        let explicit =
            hierarchy_table("\t\t\t<HierarchyPanelLocation>None</HierarchyPanelLocation>\r\n");
        assert!(down_convert_xml_2_21_form_as(&explicit, None, None, FormLayout::V8_3).is_err());
    }

    #[test]
    fn hierarchy_panel_location_rejects_unknown_attributes() {
        for property in [
            "<HierarchyPanelLocation extra=\"x\">None</HierarchyPanelLocation>",
            "<HierarchyPanelLocation xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:nil=\"true\">None</HierarchyPanelLocation>",
        ] {
            assert!(
                down_convert_xml_2_21_form(
                    &hierarchy_table(&format!("\t\t\t{property}\r\n")),
                    None,
                    None
                )
                .is_err(),
                "{property}"
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_rejects_foreign_namespaces() {
        for property in [
            "<HierarchyPanelLocation xmlns=\"urn:foreign\">None</HierarchyPanelLocation>",
            "<foreign:HierarchyPanelLocation xmlns:foreign=\"urn:foreign\">None</foreign:HierarchyPanelLocation>",
            "<missing:HierarchyPanelLocation>None</missing:HierarchyPanelLocation>",
        ] {
            assert!(
                down_convert_xml_2_21_form(
                    &hierarchy_table(&format!("\t\t\t{property}\r\n")),
                    None,
                    None
                )
                .is_err(),
                "{property}"
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_preserves_namespace_declarations_and_rejects_nonvalues() {
        for declaration in [
            "xmlns=\"http://v8.1c.ru/8.3/xcf/logform\"",
            "xmlns:unused=\"urn:unused\"",
        ] {
            let xml = hierarchy_table(&format!(
                "\t\t\t<HierarchyPanelLocation {declaration}>None</HierarchyPanelLocation>\r\n"
            ));
            let (_, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert_eq!(facts.items["1"].tail.get(&2).map(String::as_str), Some("1"));
        }
        for property in [
            "<HierarchyPanelLocation/>",
            "<HierarchyPanelLocation></HierarchyPanelLocation>",
            "<HierarchyPanelLocation><Unknown>None</Unknown></HierarchyPanelLocation>",
            "<HierarchyPanelLocation>None</HierarchyPanelLocation><HierarchyPanelLocation>None</HierarchyPanelLocation>",
        ] {
            assert!(
                down_convert_xml_2_21_form(
                    &hierarchy_table(&format!("\t\t\t{property}\r\n")),
                    None,
                    None
                )
                .is_err(),
                "{property}"
            );
        }
    }

    fn root_with_title_location(property: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n{property}\t<ChildItems/>\r\n</Form>"
        )
    }

    #[test]
    fn child_items_title_location_is_encoded_in_root_tail() {
        for (property, expected) in [
            ("", "0"),
            (
                "\t<ChildItemsTitleLocation>Left</ChildItemsTitleLocation>\r\n",
                "1",
            ),
            (
                "\t<ChildItemsTitleLocation>LeftIfPossible</ChildItemsTitleLocation>\r\n",
                "2",
            ),
            (
                "\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n",
                "3",
            ),
        ] {
            let xml = root_with_title_location(property);
            let (xml20, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert!(!xml20.contains("ChildItemsTitleLocation"));
            assert_eq!(
                facts.root_tail.get(&8).map(String::as_str),
                Some(expected),
                "{property}"
            );
        }
    }

    #[test]
    fn child_items_title_location_rejects_unknown_lossy_and_invalid_xml() {
        for value in ["Unknown", "Right", "Bottom", "None"] {
            let xml = root_with_title_location(&format!(
                "\t<ChildItemsTitleLocation>{value}</ChildItemsTitleLocation>\r\n"
            ));
            assert!(
                down_convert_xml_2_21_form(&xml, None, None).is_err(),
                "{value}"
            );
        }
        let explicit = root_with_title_location(
            "\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n",
        );
        assert!(down_convert_xml_2_21_form_as(&explicit, None, None, FormLayout::V8_3).is_err());

        for declaration in [
            "xmlns=\"http://v8.1c.ru/8.3/xcf/logform\"",
            "xmlns:unused=\"urn:unused\"",
        ] {
            let xml = root_with_title_location(&format!(
                "\t<ChildItemsTitleLocation {declaration}>Top</ChildItemsTitleLocation>\r\n"
            ));
            let (_, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert_eq!(facts.root_tail.get(&8).map(String::as_str), Some("3"));
        }

        for property in [
            "<ChildItemsTitleLocation extra=\"x\">Top</ChildItemsTitleLocation>",
            "<ChildItemsTitleLocation xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:nil=\"true\">Top</ChildItemsTitleLocation>",
            "<ChildItemsTitleLocation xmlns=\"urn:foreign\">Top</ChildItemsTitleLocation>",
            "<foreign:ChildItemsTitleLocation xmlns:foreign=\"urn:foreign\">Top</foreign:ChildItemsTitleLocation>",
            "<missing:ChildItemsTitleLocation>Top</missing:ChildItemsTitleLocation>",
            "<ChildItemsTitleLocation/>",
            "<ChildItemsTitleLocation></ChildItemsTitleLocation>",
            "<ChildItemsTitleLocation><Unknown>Top</Unknown></ChildItemsTitleLocation>",
            "<ChildItemsTitleLocation>Top</ChildItemsTitleLocation><ChildItemsTitleLocation>Left</ChildItemsTitleLocation>",
        ] {
            assert!(
                down_convert_xml_2_21_form(
                    &root_with_title_location(&format!("\t{property}\r\n")),
                    None,
                    None
                )
                .is_err(),
                "{property}"
            );
        }
    }

    #[test]
    fn table_mark_required_complete_is_encoded_in_table_tail_independently_of_input_field() {
        let form = |table_prop: &str, input_prop: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n\t<ChildItems>\r\n\t\t<Table name=\"Rows\" id=\"1\">\r\n{table_prop}\t\t</Table>\r\n\t\t<InputField name=\"Field\" id=\"2\">\r\n{input_prop}\t\t</InputField>\r\n\t</ChildItems>\r\n</Form>"
            )
        };
        for (table_prop, expected_table, input_prop, expected_input) in [
            ("", "2", "", "2"),
            (
                "\t\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n",
                "0",
                "\t\t\t<MarkRequiredComplete>true</MarkRequiredComplete>\r\n",
                "1",
            ),
            (
                "\t\t\t<MarkRequiredComplete>true</MarkRequiredComplete>\r\n",
                "1",
                "\t\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n",
                "0",
            ),
        ] {
            let xml = form(table_prop, input_prop);
            let (xml20, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert!(!xml20.contains("MarkRequiredComplete"));
            assert_eq!(
                facts.items["1"].tail.get(&15).map(String::as_str),
                Some(expected_table)
            );
            assert_eq!(
                facts.items["2"].tail.get(&0).map(String::as_str),
                Some(expected_input)
            );
        }
    }

    #[test]
    fn table_mark_required_complete_rejects_unknown_lossy_and_invalid_xml() {
        for value in ["Unknown", "Auto"] {
            let xml = hierarchy_table(&format!(
                "\t\t\t<MarkRequiredComplete>{value}</MarkRequiredComplete>\r\n"
            ));
            assert!(
                down_convert_xml_2_21_form(&xml, None, None).is_err(),
                "{value}"
            );
        }
        let explicit =
            hierarchy_table("\t\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n");
        assert!(down_convert_xml_2_21_form_as(&explicit, None, None, FormLayout::V8_3).is_err());

        for declaration in [
            "xmlns=\"http://v8.1c.ru/8.3/xcf/logform\"",
            "xmlns:unused=\"urn:unused\"",
        ] {
            let xml = hierarchy_table(&format!(
                "\t\t\t<MarkRequiredComplete {declaration}>false</MarkRequiredComplete>\r\n"
            ));
            let (_, facts) = down_convert_xml_2_21_form(&xml, None, None).unwrap();
            assert_eq!(
                facts.items["1"].tail.get(&15).map(String::as_str),
                Some("0")
            );
        }

        for property in [
            "<MarkRequiredComplete extra=\"x\">false</MarkRequiredComplete>",
            "<MarkRequiredComplete xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:nil=\"true\">false</MarkRequiredComplete>",
            "<MarkRequiredComplete xmlns=\"urn:foreign\">false</MarkRequiredComplete>",
            "<foreign:MarkRequiredComplete xmlns:foreign=\"urn:foreign\">false</foreign:MarkRequiredComplete>",
            "<missing:MarkRequiredComplete>false</missing:MarkRequiredComplete>",
            "<MarkRequiredComplete/>",
            "<MarkRequiredComplete></MarkRequiredComplete>",
            "<MarkRequiredComplete><Unknown>false</Unknown></MarkRequiredComplete>",
            "<MarkRequiredComplete>false</MarkRequiredComplete><MarkRequiredComplete>true</MarkRequiredComplete>",
        ] {
            assert!(
                down_convert_xml_2_21_form(
                    &hierarchy_table(&format!("\t\t\t{property}\r\n")),
                    None,
                    None
                )
                .is_err(),
                "{property}"
            );
        }
    }
}
