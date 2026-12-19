//! Common objects and services: CommonPicture, CommonTemplate,
//! Role, XDTOPackage, StyleItem, Style,
//! WebService, HTTPService, WSReference, IntegrationService, Bot, Subsystem,
//! owned Form and Template, CommonForm.
//!
//! One typed model per kind: `from_xml` reads the metadata XML and
//! `to_brace` writes the stored descriptor, so the export can later decode a
//! row into the same struct.
//!
//! Empty ExternalDataSource is measured against a native 8.3.27.2214 CF;
//! its nonempty child families require separate layouts. Interface has its own model.

#[path = "common_export.rs"]
pub(crate) mod export;
#[path = "forms_export.rs"]
pub(crate) mod forms_export;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, anyhow, bail};

use super::brace::{Brace, parse_row};
use super::xml::{Element, MetadataXml};
use super::{DescriptorContext, ObjectXml, native_text, not_yet, parse_bool};
use ibcmd_form_native::{format_native_color, format_native_control_border, format_native_font};
use ibcmd_restructure::brace_list;

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    let mut tree = compile_tree(object, context)?;
    crlf_strings(&mut tree);
    Ok(tree)
}

fn compile_tree(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    if let Some(codec) = super::ir_codec::for_kind(object.kind) {
        return super::ir_codec::compile_row_from_object(codec, object, context);
    }
    use ibcmd_format_schema::metadata_kind::CommonObjectKind as K;
    use ibcmd_format_schema::metadata_kind::common_object_kind;

    let Some(kind) = common_object_kind(object.kind) else {
        return Err(not_yet(object));
    };
    Ok(match kind {
        K::Interface => super::interface::Interface::from_xml(object)?.to_brace(),
        K::CommonPicture => CommonPicture::from_xml(object)?.to_brace(),
        K::CommonTemplate => Template::from_xml(object)?.to_common_brace(),
        K::Template => Template::from_xml(object)?.to_owned_brace(),
        K::Role => Role::from_xml(object)?.to_brace(),
        K::Style => Style::from_xml(object)?.to_brace(),
        K::PaletteColor => PaletteColor::from_xml(object, context)?.to_brace(),
        K::StyleItem => StyleItem::from_xml(object, context)?.to_brace(),
        K::ExternalDataSource => super::external_data_source::compile(object, context)?,
        K::Form => Form::from_xml(object, context)?.to_brace(),
        K::CommonForm => CommonForm::from_xml(object, context)?.to_brace(),
        K::XdtoPackage
        | K::CommandGroup
        | K::CommonCommand
        | K::WsReference
        | K::Bot
        | K::IntegrationService
        | K::HttpService
        | K::WebSocketClient
        | K::WebService
        | K::Subsystem => unreachable!("handled by ir_codec"),
    })
}

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

/// A stored string breaks its lines with CR LF where the XML text holds a
/// bare LF (multi-line synonyms, tooltips, explanations): `native_text` over
/// every string of a compiled tree.
pub fn crlf_strings(node: &mut Brace) {
    match node {
        Brace::Str(value) if value.contains('\n') => *value = native_text(value),
        Brace::List(items) => items.iter_mut().for_each(crlf_strings),
        _ => {}
    }
}

/// `(lang, text)` pairs of a localized string.
pub type Localized = Vec<(String, String)>;

/// The `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}` block every
/// object and child object starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub uuid: String,
    pub name: String,
    pub synonym: Localized,
    pub comment: String,
}

/// Check the textual domains used by metadata registry serialization. Display
/// text remains unrestricted; object names and language tags are identifiers.
pub fn validate_registry_identity(name: &str, synonyms: &[(String, String)]) -> Result<()> {
    let mut chars = name.chars();
    anyhow::ensure!(
        chars
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_'),
        "metadata name is not a 1C identifier"
    );
    validate_registry_synonyms(synonyms)
}

/// Validate the registry's shared language keys independently of each
/// metadata family's name domain.
pub fn validate_registry_synonyms(synonyms: &[(String, String)]) -> Result<()> {
    let mut languages = std::collections::BTreeSet::new();
    anyhow::ensure!(
        synonyms.iter().all(|(language, _)| {
            let mut parts = language.split(['-', '_']);
            parts.next().is_some_and(|first| {
                !first.is_empty() && first.bytes().all(|ch| ch.is_ascii_alphabetic())
            }) && parts
                .all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_alphanumeric()))
                && languages.insert(language.as_str())
        }),
        "metadata synonym language is malformed, empty or duplicated"
    );
    Ok(())
}

impl Header {
    pub fn from_properties(uuid: &str, properties: &Element) -> Self {
        Self {
            uuid: uuid.to_ascii_lowercase(),
            name: text(properties, "Name").to_string(),
            synonym: localized_of(properties, "Synonym"),
            comment: text(properties, "Comment").to_string(),
        }
    }

    pub fn of(object: &ObjectXml<'_>) -> Result<Self> {
        Ok(Self::from_properties(&object.uuid, object.properties()?))
    }

    /// A child object element (`<Operation uuid=...>`).
    pub fn of_child(element: &Element) -> Result<Self> {
        let uuid = element
            .attr("uuid")
            .ok_or_else(|| anyhow!("<{}> has no uuid", element.name))?;
        Ok(Self::from_properties(uuid, child_properties(element)?))
    }

    pub fn to_brace(&self) -> Brace {
        ibcmd_ir::md_header::MdObjectHeader::native(
            &self.uuid,
            &self.name,
            self.synonym.clone(),
            &self.comment,
        )
        .encode()
        .expect("native V3 md header always encodes")
    }
}

fn child_properties(element: &Element) -> Result<&Element> {
    element
        .child("Properties")
        .ok_or_else(|| anyhow!("<{}> has no <Properties>", element.name))
}

/// `{N,"lang","text",...}`, `{0}` when empty.
pub fn localized_brace(pairs: &[(String, String)]) -> Brace {
    let mut items = vec![Brace::num(pairs.len() as i64)];
    for (lang, content) in pairs {
        items.push(Brace::str(lang.clone()));
        items.push(Brace::str(content.clone()));
    }
    Brace::List(items)
}

fn text<'a>(properties: &'a Element, name: &str) -> &'a str {
    properties.child_text(name).unwrap_or_default()
}

fn localized_of(properties: &Element, name: &str) -> Localized {
    properties
        .child(name)
        .map(Element::localized)
        .unwrap_or_default()
}

/// A boolean property; an absent one reads `false`.
fn flag(properties: &Element, name: &str) -> Result<bool> {
    match properties.child_text(name) {
        None => Ok(false),
        Some(value) => parse_bool(value.trim()).with_context(|| format!("<{name}>")),
    }
}

/// The code a table gives an enumeration value.
fn code(value: &str, table: &[(&str, i64)], what: &str) -> Result<i64> {
    let value = value.trim();
    table
        .iter()
        .find_map(|(name, code)| (*name == value).then_some(*code))
        .ok_or_else(|| anyhow!("no code for {what}"))
}

fn enum_prop(properties: &Element, name: &str, table: &[(&str, i64)]) -> Result<i64> {
    code(text(properties, name), table, name)
}

/// A brace literal written as text (`{3,0,{255}}`).
fn literal(text: &str) -> Result<Brace> {
    parse_row(text.as_bytes()).with_context(|| format!("bad brace literal {text:?}"))
}

/// `{"#",157fa490-...,{1,<uuid>}}`: a design-time reference to a metadata
/// object (subsystem content, web service packages).
const DESIGN_TIME_REFERENCE: &str = "157fa490-4ce9-11d4-9415-008048da11f9";

/// Stored subsystem content reference to a metadata object.
pub fn design_time_reference(uuid: &str) -> Brace {
    brace_list![
        Brace::str("#"),
        Brace::atom(DESIGN_TIME_REFERENCE),
        brace_list![Brace::num(1), Brace::uuid(uuid)],
    ]
}

/// Whether descriptors take the layout 8.5.1 introduced (form record 14,
/// `{4,...}` colours, `{8,...}` fonts): the tree's platform stores that
/// layout (the registry's `form_layout()`) and the tree is stored in it
/// ([`tree_stores_layout_8_5_1`]).
pub fn stores_layout_8_5_1(context: &DescriptorContext) -> bool {
    if context.platform().xml_format() == ibcmd_platform::XmlFormat::V2_22 {
        return true;
    }
    context.platform().form_layout() >= ibcmd_platform::FormLayout::V8_5_1
        && context.source.bound_form_layout().map_or_else(
            || tree_stores_layout_8_5_1(&context.root),
            |layout| layout >= ibcmd_platform::FormLayout::V8_5_1,
        )
}

/// Whether platform 8.5 stores the configuration of the XML 2.21 tree at
/// `root` in the 8.5.1 layout (forms, styles, the `{76,...}` Configuration
/// tuple) rather than the 8.3.27 one: its `CompatibilityMode` is 8.5 or later, it carries the Version8_1 sentinel,
/// or one of its managed forms can only be held by the 8.5.1 layout
/// (`form_needs_layout_8_5_1`).
///
/// The layout is the configuration's, not the XML dialect's, and not its
/// compatibility alone. The BSP 8.5 clone (`Version8_5_1`) stores every form
/// and style item the 8.5 way; the ERP УХ 8.5 clone (`Version8_3_27`, a
/// database carried over from 8.3.27) stores all 13 053 of them the 8.3.27
/// way, while both trees spell the descriptors identically; and the
/// configuration 8.5.1.1529 built from XML at `Version8_3_27` and saved
/// (`home_page/one_column_v85/input.cf`, `_onecdec/make_home_page_fixtures.py`)
/// stores its forms (`{59,...}` bodies, `{14,...}` descriptors) and its
/// Configuration tuple (`{76,...}`) the 8.5 way. Every 2.21 form of a
/// configuration stored the 8.3.27 way names its window opening mode and
/// group, which the forms of the third one do not; a tree with no form at
/// all and an 8.3 compatibility mode keeps the 8.3.27 layout, as before.
pub fn tree_stores_layout_8_5_1(root: &std::path::Path) -> bool {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(known) = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(root)
    {
        return *known;
    }
    let stores = configuration_uses_current_layout(root) || any_form_needs_layout_8_5_1(root);
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(root.to_path_buf(), stores);
    stores
}

/// Whether some managed form of the tree (`.../Ext/Form.xml`) is one only
/// the 8.5.1 layout holds ([`form_needs_layout_8_5_1`]); stops at the first.
fn any_form_needs_layout_8_5_1(root: &std::path::Path) -> bool {
    use std::io::Read;
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file()
                && entry.file_name() == "Form.xml"
                && entry
                    .path()
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .is_some_and(|name| name == "Ext")
        })
        .any(|entry| {
            // The root's leading elements come first (`xml_2_21_order`):
            // the head of the file is enough.
            let mut head = Vec::with_capacity(FORM_HEAD_BYTES);
            std::fs::File::open(entry.path())
                .and_then(|file| file.take(FORM_HEAD_BYTES as u64).read_to_end(&mut head))
                .is_ok()
                && form_needs_layout_8_5_1(&String::from_utf8_lossy(&head))
        })
}

/// How much of a `Form.xml` [`form_needs_layout_8_5_1`] reads.
const FORM_HEAD_BYTES: usize = 64 * 1024;

/// Whether the head of a 2.21 `Form.xml` describes a form only the 8.5.1
/// layout holds: its root names no `WindowOpeningMode` or no `Group`. The
/// 8.3.27 root record has no unset state for either, and platform 8.5 prints
/// a form stored that way with both (`DontBlock`, `Vertical` when 8.3.27
/// leaves them out; `mssql_dump::form::xml_2_21_writer::upgrade_form_root`,
/// fitted on ERP УХ 8.5), so a 2.21 form without one was stored the 8.5 way,
/// where both may be unset. A head that does not reach the root's first
/// nested element (`AutoCommandBar`, `ChildItems`, ...) decides nothing.
fn form_needs_layout_8_5_1(head: &str) -> bool {
    let Some(form) = head.find("<Form ") else {
        return false;
    };
    let open_end = head[form..].find('>').map_or(head.len(), |end| form + end);
    if !head[form..open_end].contains("version=\"2.21\"") {
        return false;
    }
    let Some(leading_end) = [
        "\n\t<AutoCommandBar",
        "\n\t<Events>",
        "\n\t<ChildItems>",
        "\n\t<Attributes>",
        "\n\t<Commands>",
        "\n\t<Parameters>",
        "\n\t<CommandInterface>",
        "\n</Form>",
    ]
    .iter()
    .filter_map(|marker| head[open_end..].find(marker))
    .min() else {
        return false;
    };
    let leading = &head[open_end..open_end + leading_end];
    !leading.contains("\n\t<WindowOpeningMode>") || !leading.contains("\n\t<Group>")
}

/// Current layout for Version8_5_x and later, DontUse, or the Version8_1
/// compatibility sentinel. A missing mode defaults to the writer's layout.
fn configuration_uses_current_layout(root: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(root.join("Configuration.xml")) else {
        return true;
    };
    let Ok(doc) = MetadataXml::parse(&bytes) else {
        return true;
    };
    let mode = doc
        .object()
        .ok()
        .and_then(|object| object.path(&["Properties", "CompatibilityMode"]))
        .map(|mode| mode.text.trim().to_string())
        .unwrap_or_default();
    // Version8_1 stores the writer's current root and Form layout. An
    // ordinary Form has no Ext/Form.xml from which to infer its revision.
    if mode == ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::LEGACY_CONFIGURATION_MODE {
        return true;
    }
    let Some(version) = mode.strip_prefix("Version") else {
        return true;
    };
    let parts = version
        .split('_')
        .map(|part| part.parse::<u32>().unwrap_or(0))
        .collect::<Vec<_>>();
    (
        parts.first().copied().unwrap_or(0),
        parts.get(1).copied().unwrap_or(0),
    ) >= (8, 5)
}

// ---------------------------------------------------------------------------
// CommonPicture
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonPicture {
    pub header: Header,
    pub availability_for_choice: bool,
    pub availability_for_appearance: bool,
}

impl CommonPicture {
    pub fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        let p = object.properties()?;
        Ok(Self {
            header: Header::of(object)?,
            availability_for_choice: flag(p, "AvailabilityForChoice")?,
            availability_for_appearance: flag(p, "AvailabilityForAppearance")?,
        })
    }

    /// `{1,{4,<header>,choice,appearance},0}`
    pub fn to_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(4),
                self.header.to_brace(),
                Brace::flag(self.availability_for_choice),
                Brace::flag(self.availability_for_appearance),
            ],
            Brace::num(0),
        ]
    }
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub header: Header,
    pub template_type: i64,
}

// Existing native enumeration codes have one schema owner.
use ibcmd_schema::external_named::{
    FORM_TYPES, INTERFACE_COMPATIBILITY_MODES, TEMPLATE_TYPES, USE_PURPOSES,
};

impl Template {
    /// Read an owned Template only if its entire descriptor is represented.
    pub fn from_owned_brace(row: &Brace) -> Result<Self> {
        let payload = row
            .as_list()
            .and_then(|fields| fields.get(1))
            .ok_or_else(|| anyhow!("missing owned Template descriptor payload"))?;
        let element = forms_export::template(payload)?;
        let properties = child_properties(&element)?;
        let template = Self {
            header: Header::of_child(&element)?,
            template_type: enum_prop(properties, "TemplateType", TEMPLATE_TYPES)?,
        };
        anyhow::ensure!(
            template.to_owned_brace() == *row,
            "owned Template descriptor has unrepresented stored fields"
        );
        Ok(template)
    }

    pub fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        let p = object.properties()?;
        Ok(Self {
            header: Header::of(object)?,
            template_type: enum_prop(p, "TemplateType", TEMPLATE_TYPES)?,
        })
    }

    /// A common template: `{1,{4,<header>,type},0}`.
    pub fn to_common_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(4),
                self.header.to_brace(),
                Brace::num(self.template_type)
            ],
            Brace::num(0),
        ]
    }

    /// An object's template: `{1,{2,type,<header>},0}`.
    pub fn to_owned_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(2),
                Brace::num(self.template_type),
                self.header.to_brace()
            ],
            Brace::num(0),
        ]
    }
}

// ---------------------------------------------------------------------------
// Role, XDTOPackage, Style
// ---------------------------------------------------------------------------

/// A role's descriptor carries only its header; the rights live in the
/// `<uuid>.0` row.
///
/// The three members after the header are `1,0,0` in every role of the four
/// corpora but one: ERP УХ `ИспользованиеПлатежногоКалендаряУХ` stores
/// `1,0,1`, and neither its XML nor its `Rights.xml` (whose three flags do not
/// correlate with these members) says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    pub header: Header,
}

impl Role {
    pub fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        Ok(Self {
            header: Header::of(object)?,
        })
    }

    /// `{1,{6,<header>,1,0,0},0}`
    pub fn to_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(6),
                self.header.to_brace(),
                Brace::num(1),
                Brace::num(0),
                Brace::num(0),
            ],
            Brace::num(0),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub header: Header,
}

impl Style {
    pub fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        Ok(Self {
            header: Header::of(object)?,
        })
    }

    /// `{1,{3,<header>},0}`
    pub fn to_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![Brace::num(3), self.header.to_brace()],
            Brace::num(0),
        ]
    }
}

// ---------------------------------------------------------------------------
// PaletteColor (8.5)
// ---------------------------------------------------------------------------

/// An 8.5 palette colour: `{1,{0,<header>,<colour>},0}`, the colour in the
/// 8.5 record (`#FFEC9D` is `{4,0,{10349823},0}`, blue first). Only an 8.5
/// configuration has palette colours, so the record is always the 8.5 one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteColor {
    pub header: Header,
    pub color: Brace,
}

impl PaletteColor {
    pub fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let p = object.properties()?;
        let spelled = text(p, "Color").trim();
        let native = format_native_color(Some(spelled), |name| {
            context
                .index
                .uuid_of(&format!("StyleItem.{name}"))
                .map(str::to_string)
        })
        .ok_or_else(|| anyhow!("unsupported palette colour {spelled:?}"))?;
        let mut color = literal(&native)?;
        up_convert_primitives_8_5_1(&mut color);
        Ok(Self {
            header: Header::of(object)?,
            color,
        })
    }

    pub fn to_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![Brace::num(0), self.header.to_brace(), self.color.clone()],
            Brace::num(0),
        ]
    }
}

// ---------------------------------------------------------------------------
// StyleItem
// ---------------------------------------------------------------------------

const COLOR_TYPE: &str = "9cd510c7-abfc-11d4-9434-004095e12fc7";
const FONT_TYPE: &str = "9cd510c8-abfc-11d4-9434-004095e12fc7";
const BORDER_TYPE: &str = "4d10ca00-111a-4d43-9c96-92cd773716de";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleItemValue {
    /// `{3,...}` as a form body stores a colour.
    Color(Brace),
    /// `{7,...}` as a form body stores a font.
    Font(Brace),
    /// `{3,0,{0},style,width,0,<appearance>}` as a form body stores a border.
    Border(Brace),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleItem {
    pub header: Header,
    pub kind: u8,
    pub value: StyleItemValue,
}

/// A canonical StyleItem descriptor value using the measured 8.5 palette
/// vocabulary. This fact is used by first publication's shape admission;
/// source compilation and export behavior remain unchanged.
pub fn style_item_uses_modern_palette(properties: &Element) -> bool {
    properties.child("Value").is_some_and(|value| {
        ibcmd_1c_vocab::palette::index_of_spelling(value.text.trim()).is_some()
    })
}

impl StyleItem {
    pub fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let p = object.properties()?;
        let value = p
            .child("Value")
            .ok_or_else(|| anyhow!("StyleItem {} has no <Value>", object.name))?;
        let style_item = |name: &str| {
            context
                .index
                .uuid_of(&format!("StyleItem.{name}"))
                .map(str::to_string)
        };
        const STYLE_ITEM_TYPES: [(&str, &str, u8); 3] = [
            ("Color", "v8ui:Color", 0),
            ("Font", "v8ui:Font", 1),
            ("Border", "v8ui:Border", 2),
        ];
        let declared_type = text(p, "Type").trim();
        let kind = STYLE_ITEM_TYPES
            .iter()
            .find_map(|(name, _, code)| (*name == declared_type).then_some(*code))
            .ok_or_else(|| anyhow!("unsupported StyleItem type {declared_type:?}"))?;
        // Native 1C stores the `<Value>` payload according to its own `xsi:type`
        // even when `<Type>` disagrees (e.g. `<Type>Font</Type>` carrying
        // `<Value xsi:type="v8ui:Color">#000000</Value>`).
        let value_kind = if let Some(xsi) = value.attr("type").map(str::trim) {
            let (prefix, local) = xsi.split_once(':').unwrap_or(("", xsi));
            let mut ns = BTreeMap::new();
            for element in [object.element, p, value] {
                ns.extend(
                    element
                        .namespaces
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str())),
                );
            }
            let namespace = ns
                .get(prefix)
                .copied()
                .or_else(|| ibcmd_ir::xml_codec::standard_namespace(prefix));
            STYLE_ITEM_TYPES
                .iter()
                .find_map(|(name, _, _)| {
                    (namespace == ibcmd_ir::xml_codec::standard_namespace("v8ui") && *name == local)
                        .then_some(*name)
                })
                .ok_or_else(|| anyhow!("unsupported StyleItem value type {xsi:?}"))?
        } else {
            declared_type
        };
        let value = match value_kind {
            "Color" => {
                let spelled = value.text.trim();
                let native = format_native_color(Some(spelled), style_item)
                    .ok_or_else(|| anyhow!("unsupported colour {spelled:?}"))?;
                StyleItemValue::Color(primitive_8_5_1(literal(&native)?, context))
            }
            "Font" => {
                let attributes = value
                    .attrs
                    .iter()
                    .filter(|(key, _)| key != "type")
                    .cloned()
                    .collect::<BTreeMap<_, _>>();
                let native = format_native_font(&attributes, style_item)
                    .ok_or_else(|| anyhow!("unsupported font {attributes:?}"))?;
                StyleItemValue::Font(primitive_8_5_1(literal(&native)?, context))
            }
            "Border" => {
                let style = value.child_text("style").map(str::trim);
                let width = value.attr("width").unwrap_or("1").trim();
                let native = format_native_control_border(style, width)
                    .ok_or_else(|| anyhow!("unsupported border {style:?} {width:?}"))?;
                StyleItemValue::Border(literal(&native)?)
            }
            other => bail!("unsupported StyleItem value type {other:?}"),
        };
        Ok(Self {
            header: Header::of(object)?,
            kind,
            value,
        })
    }

    /// Colour: `{1,{3,0,{"#",<colour type>,2,<colour>},<header>},0}`;
    /// font: `{1,{3,1,{"#",<font type>,1,<font>,0},<header>},0}`;
    /// border: `{1,{3,2,{"#",<border type>,1,<border>,0},<header>},0}`.
    pub fn to_brace(&self) -> Brace {
        let value = match &self.value {
            StyleItemValue::Color(color) => brace_list![
                Brace::str("#"),
                Brace::atom(COLOR_TYPE),
                Brace::num(2),
                color.clone()
            ],
            StyleItemValue::Font(font) => brace_list![
                Brace::str("#"),
                Brace::atom(FONT_TYPE),
                Brace::num(1),
                font.clone(),
                Brace::num(0)
            ],
            StyleItemValue::Border(border) => brace_list![
                Brace::str("#"),
                Brace::atom(BORDER_TYPE),
                Brace::num(1),
                border.clone(),
                Brace::num(0)
            ],
        };
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(3),
                Brace::num(i64::from(self.kind)),
                value,
                self.header.to_brace()
            ],
            Brace::num(0),
        ]
    }
}

/// A colour or font as 8.5 stores it, from the 8.3.27 spelling the form
/// writer produces: a colour `{3,<space>,{..}}` becomes `{4,<space>,{..},<space>}`,
/// a font `{7,...}` becomes `{8,...}`, and the nineteen-member absolute font
/// also appends `0` (the rule of `load_8_5_1::up_convert_primitives`).
fn primitive_8_5_1(mut value: Brace, context: &DescriptorContext) -> Brace {
    if !stores_layout_8_5_1(context) {
        return value;
    }
    let Some(members) = value.as_list_mut() else {
        return value;
    };
    match members.first().and_then(Brace::as_atom) {
        Some("3") if members.len() == 3 => {
            let space = members[1].clone();
            members[0] = Brace::num(4);
            members.push(space);
        }
        Some("7") => {
            let absolute = members.len() == 19 && members[1].as_atom() == Some("0");
            members[0] = Brace::num(8);
            if absolute {
                members.push(Brace::num(0));
            }
        }
        _ => {}
    }
    value
}

/// Every colour and font tuple of a tree respelled the 8.5 way, members
/// recognised by shape: a colour is `{3,<space 0-4>,{<int>}|{0,<uuid>}}`,
/// a font `{7,<kind>,<mask>,...,1,<scale>}` (kind 3 with no members, kinds
/// 1 and 2 with a reference list) or the nineteen-member absolute font --
/// the tests of `load_8_5_1::up_convert_primitives`.
pub fn up_convert_primitives_8_5_1(node: &mut Brace) {
    let Brace::List(members) = node else {
        return;
    };
    for member in members.iter_mut() {
        up_convert_primitives_8_5_1(member);
    }
    let atom = |index: usize| members.get(index).and_then(Brace::as_atom);
    let is_int = |text: Option<&str>| {
        text.is_some_and(|text| {
            let digits = text.strip_prefix('-').unwrap_or(text);
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    };
    let color = members.len() == 3
        && atom(0) == Some("3")
        && matches!(atom(1), Some("0" | "1" | "2" | "3" | "4"))
        && match members[2].as_list() {
            Some([Brace::Atom(value)]) => is_int(Some(value)),
            Some([Brace::Atom(zero), Brace::Atom(uuid)]) => {
                zero == "0" && super::types::is_uuid(uuid)
            }
            _ => false,
        };
    let absolute_font = members.len() == 19
        && atom(0) == Some("7")
        && atom(1) == Some("0")
        && is_int(atom(2))
        && matches!(members[16], Brace::Str(_))
        && atom(17) == Some("1")
        && is_int(atom(18));
    let font = members.len() >= 5
        && atom(0) == Some("7")
        && is_int(atom(2))
        && atom(members.len() - 2) == Some("1")
        && is_int(atom(members.len() - 1))
        && match atom(1) {
            Some("3") => members.len() == 5 && atom(2) == Some("0"),
            Some("1" | "2") => matches!(members[3], Brace::List(_)),
            _ => false,
        };
    if color {
        let space = members[1].clone();
        members[0] = Brace::num(4);
        members.push(space);
    } else if absolute_font {
        members[0] = Brace::num(8);
        members.push(Brace::num(0));
    } else if font {
        members[0] = Brace::num(8);
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[doc(hidden)]
pub const PARAMETER_USE_MODES: &[(&str, i64)] = &[("Single", 0), ("Multiple", 1)];

/// `<OnMainServerUnavalableBehavior>`. The stored codes are read off the
/// matrix corpus: `Auto` writes `0`, `MakeDisable` `1`, `DontChangeBehavior`
/// `2` (the two commands that are not `Auto`).
#[doc(hidden)]
pub const MAIN_SERVER_UNAVAILABLE_BEHAVIORS: &[(&str, i64)] =
    &[("Auto", 0), ("MakeDisable", 1), ("DontChangeBehavior", 2)];

// ---------------------------------------------------------------------------
// Forms
// ---------------------------------------------------------------------------

/// The class of an `ApplicationUsePurpose` value.
const USE_PURPOSE_CLASS: &str = "1708fdaa-cbce-4289-b373-07a5a74bee91";

/// The record every form descriptor holds:
/// `{13,<header>,help,type,{N,{"#",<class>,purpose}...}}`, and on 8.5
/// `{14,...,compatibility mode}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormRecord {
    pub header: Header,
    pub include_help_in_contents: bool,
    pub form_type: i64,
    pub use_purposes: Vec<i64>,
    /// `UseInInterfaceCompatibilityMode`, written by 8.5 only.
    pub interface_compatibility_mode: Option<i64>,
}

impl FormRecord {
    fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let p = object.properties()?;
        let use_purposes = p
            .child("UsePurposes")
            .into_iter()
            .flat_map(|list| list.children_named("Value"))
            .map(|value| code(&value.text, USE_PURPOSES, "UsePurposes"))
            .collect::<Result<Vec<_>>>()?;
        let mode = match p.child_text("UseInInterfaceCompatibilityMode") {
            Some(value) => code(
                value,
                INTERFACE_COMPATIBILITY_MODES,
                "UseInInterfaceCompatibilityMode",
            )?,
            None => 0,
        };
        let interface_compatibility_mode = if stores_layout_8_5_1(context) {
            Some(mode)
        } else if mode == 0 {
            None
        } else {
            bail!(
                "UseInInterfaceCompatibilityMode requires a revision 14 form record for code {mode}"
            );
        };
        Ok(Self {
            header: Header::of(object)?,
            include_help_in_contents: flag(p, "IncludeHelpInContents")?,
            form_type: enum_prop(p, "FormType", FORM_TYPES)?,
            use_purposes,
            interface_compatibility_mode,
        })
    }

    fn to_brace(&self) -> Brace {
        let mut purposes = vec![Brace::num(self.use_purposes.len() as i64)];
        purposes.extend(self.use_purposes.iter().map(|purpose| {
            brace_list![
                Brace::str("#"),
                Brace::atom(USE_PURPOSE_CLASS),
                Brace::num(*purpose)
            ]
        }));
        let version = if self.interface_compatibility_mode.is_some() {
            14
        } else {
            13
        };
        let mut items = vec![
            Brace::num(version),
            self.header.to_brace(),
            Brace::flag(self.include_help_in_contents),
            Brace::num(self.form_type),
            Brace::List(purposes),
        ];
        if let Some(mode) = self.interface_compatibility_mode {
            items.push(Brace::num(mode));
        }
        Brace::List(items)
    }
}

/// How an owner kind wraps its forms' record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormWrapper {
    /// `{1,<record>,0}`: business processes, tasks, charts of accounts and of
    /// characteristic types, accounting registers.
    Bare,
    /// `{1,{0,<record>},0}`: catalogs, documents, registers, ...
    Versioned,
    /// `{1,{1,{0,<record>,<extended presentation>}},0}`: data processors and
    /// reports.
    WithPresentation,
}

fn form_wrapper(owner_folder: &str) -> Result<FormWrapper> {
    use ibcmd_format_schema::metadata_kind::OwnerFormWrapper;
    match ibcmd_format_schema::metadata_kind::form_wrapper_for_owner_folder(owner_folder) {
        Some(OwnerFormWrapper::Bare) => Ok(FormWrapper::Bare),
        Some(OwnerFormWrapper::Versioned) => Ok(FormWrapper::Versioned),
        Some(OwnerFormWrapper::WithPresentation) => Ok(FormWrapper::WithPresentation),
        None => bail!("no form wrapper for owner folder {owner_folder}"),
    }
}

/// The first folder of an object's path under the tree (`Catalogs`).
fn owner_folder(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<String> {
    let relative = object
        .path
        .strip_prefix(&context.root)
        .unwrap_or(object.path);
    relative
        .components()
        .next()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .ok_or_else(|| anyhow!("{} {} has no owner folder", object.kind, object.name))
}

/// An object's form (`Catalogs/X/Forms/F.xml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub record: FormRecord,
    pub wrapper: FormWrapper,
    pub extended_presentation: Localized,
}

impl Form {
    pub fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let p = object.properties()?;
        Ok(Self {
            record: FormRecord::from_xml(object, context)?,
            wrapper: form_wrapper(&owner_folder(object, context)?)?,
            extended_presentation: localized_of(p, "ExtendedPresentation"),
        })
    }

    pub fn to_brace(&self) -> Brace {
        let record = self.record.to_brace();
        let body = match self.wrapper {
            FormWrapper::Bare => record,
            FormWrapper::Versioned => brace_list![Brace::num(0), record],
            FormWrapper::WithPresentation => brace_list![
                Brace::num(1),
                brace_list![
                    Brace::num(0),
                    record,
                    localized_brace(&self.extended_presentation)
                ],
            ],
        };
        brace_list![Brace::num(1), body, Brace::num(0)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonFormServiceFacts {
    pub header: Header,
    pub include_help_in_contents: bool,
    pub use_standard_commands: bool,
    pub form_type: i64,
    pub is_managed: bool,
    pub extended_presentation: Localized,
    pub explanation: Localized,
}
pub fn form_type_code(properties: &Element) -> Result<i64> {
    enum_prop(properties, "FormType", FORM_TYPES)
}
pub fn common_form_service_facts(
    uuid: &str,
    properties: &Element,
) -> Result<CommonFormServiceFacts> {
    let form_type = form_type_code(properties)?;
    Ok(CommonFormServiceFacts {
        header: Header::from_properties(uuid, properties),
        include_help_in_contents: flag(properties, "IncludeHelpInContents")?,
        use_standard_commands: flag(properties, "UseStandardCommands")?,
        form_type,
        is_managed: form_type == code("Managed", FORM_TYPES, "FormType")?,
        extended_presentation: localized_of(properties, "ExtendedPresentation"),
        explanation: localized_of(properties, "Explanation"),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonForm {
    pub record: FormRecord,
    pub extended_presentation: Localized,
    pub explanation: Localized,
    pub use_standard_commands: bool,
}

impl CommonForm {
    pub fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let p = object.properties()?;
        Ok(Self {
            record: FormRecord::from_xml(object, context)?,
            extended_presentation: localized_of(p, "ExtendedPresentation"),
            explanation: localized_of(p, "Explanation"),
            use_standard_commands: flag(p, "UseStandardCommands")?,
        })
    }

    /// `{1,{4,<record>,<extended presentation>,<explanation>,standard commands},0}`
    pub fn to_brace(&self) -> Brace {
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(4),
                self.record.to_brace(),
                localized_brace(&self.extended_presentation),
                localized_brace(&self.explanation),
                Brace::flag(self.use_standard_commands),
            ],
            Brace::num(0),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::metadata_model::compile_descriptor;

    const NIL: &str = "00000000-0000-0000-0000-000000000000";

    #[test]
    fn a_2_21_form_without_its_opening_mode_or_group_needs_the_8_5_layout() {
        let form = |leading: &str| {
            format!(
                "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n{leading}\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<ChildItems>\r\n\t\t<Group>x</Group>\r\n\t</ChildItems>\r\n</Form>"
            )
        };
        // How 8.5 prints a form stored the 8.3.27 way (ERP УХ 8.5).
        let both =
            "\t<WindowOpeningMode>DontBlock</WindowOpeningMode>\r\n\t<Group>Vertical</Group>\r\n";
        assert!(!form_needs_layout_8_5_1(&form(both)));
        // `home_page/one_column_v85`: neither (a nested `<Group>` does not count).
        assert!(form_needs_layout_8_5_1(&form("")));
        assert!(form_needs_layout_8_5_1(&form(
            "\t<WindowOpeningMode>LockOwner</WindowOpeningMode>\r\n"
        )));
        // 2.20 is read by 8.3.27, and a head that ends inside the root's
        // leading elements decides nothing.
        assert!(!form_needs_layout_8_5_1(
            &form("").replace("version=\"2.21\"", "version=\"2.20\"")
        ));
        let whole = form("");
        let cut = whole.find("\t<AutoCommandBar").unwrap();
        assert!(!form_needs_layout_8_5_1(&whole[..cut]));
    }

    #[test]
    fn resolves_xdto_type_prefixes_declared_on_the_element() {
        let xml = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
            "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" version=\"2.20\">",
            "<WebService uuid=\"300c8045-655d-41da-bf92-d3de432334e1\"><Properties>",
            "<Name>S</Name><Synonym/><Comment/><Namespace>urn:test</Namespace>",
            "<XDTOPackages/><DescriptorFileName>s.1cws</DescriptorFileName>",
            "<ReuseSessions>DontUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
            "</Properties><ChildObjects>",
            "<Operation uuid=\"0dd304ca-64fa-498e-b327-3219a9ef243e\"><Properties>",
            "<Name>Op</Name><Synonym/><Comment/>",
            "<XDTOReturningValueType xmlns:d6p1=\"urn:exchange\">d6p1:Features</XDTOReturningValueType>",
            "<Nillable>false</Nillable><Transactioned>false</Transactioned>",
            "<ProcedureName>Op</ProcedureName><DataLockControlMode>Managed</DataLockControlMode>",
            "</Properties><ChildObjects>",
            "<Parameter uuid=\"4b7df58c-b9fb-4e11-875a-9b1990515b8d\"><Properties>",
            "<Name>P</Name><Synonym/><Comment/>",
            "<XDTOValueType>xs:string</XDTOValueType>",
            "<Nillable>false</Nillable><TransferDirection>In</TransferDirection>",
            "</Properties></Parameter></ChildObjects></Operation>",
            "</ChildObjects></WebService></MetaDataObject>",
        );
        let ws = ibcmd_ir::xml_codec::decode_metadata_xml(
            xml.as_bytes(),
            ibcmd_format_schema::ObjectKind::WebService,
            ibcmd_format_schema::ProfileId::V8_3_27,
            true,
        )
        .unwrap();
        let op = &ws.children[0];
        assert_eq!(
            op.get(ibcmd_format_schema::web_service::F_OP_RETURNING_VALUE_TYPE)
                .and_then(ibcmd_ir::IrValue::as_xdto_qname),
            Some(("urn:exchange", "Features"))
        );
        let param = &op.children[0];
        assert_eq!(
            param
                .get(ibcmd_format_schema::web_service::F_PARAM_VALUE_TYPE)
                .and_then(ibcmd_ir::IrValue::as_xdto_qname),
            Some(("http://www.w3.org/2001/XMLSchema", "string"))
        );
    }

    fn write(root: &Path, relative: &str, body: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<MetaDataObject \
                 xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" \
                 xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" \
                 xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\n{body}\n</MetaDataObject>"
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn compiles_a_subsystem_with_content_children_and_a_multiline_explanation() {
        let root = std::env::temp_dir().join(format!("ibcmd_rs_common_{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let _ = fs::remove_dir_all(&root);
        write(
            &root,
            "CommonModules/M.xml",
            "<CommonModule uuid=\"cccccccc-0000-0000-0000-000000000003\"><Properties><Name>M</Name>\
             </Properties></CommonModule>",
        );
        write(
            &root,
            "Subsystems/A/Subsystems/B.xml",
            "<Subsystem uuid=\"bbbbbbbb-0000-0000-0000-000000000002\"><Properties><Name>B</Name>\
             </Properties><ChildObjects/></Subsystem>",
        );
        let a = write(
            &root,
            "Subsystems/A.xml",
            "<Subsystem uuid=\"AAAAAAAA-0000-0000-0000-000000000001\"><Properties><Name>A</Name>\
             <Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>А</v8:content></v8:item></Synonym>\
             <Comment/><IncludeHelpInContents>true</IncludeHelpInContents>\
             <IncludeInCommandInterface>true</IncludeInCommandInterface>\
             <UseOneCommand>false</UseOneCommand>\
             <Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Line one\nline two</v8:content>\
             </v8:item></Explanation><Picture/>\
             <Content><xr:Item xsi:type=\"xr:MDObjectRef\">CommonModule.M</xr:Item>\
             <xr:Item xsi:type=\"xr:MDObjectRef\">0:dddddddd-0000-0000-0000-000000000004</xr:Item>\
             </Content></Properties><ChildObjects><Subsystem>B</Subsystem></ChildObjects></Subsystem>",
        );
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let compiled =
            compile_descriptor("Subsystem", &a, &fs::read(&a).unwrap(), &context).unwrap();
        let _ = fs::remove_dir_all(&root);
        let reference =
            |uuid: &str| format!("\r\n{{\"#\",{DESIGN_TIME_REFERENCE},\r\n{{1,{uuid}}}\r\n}}");
        let expected = format!(
            "\u{feff}{{1,\r\n{{22,\r\n{{3,\r\n{{1,0,aaaaaaaa-0000-0000-0000-000000000001}},\"A\",\
             \r\n{{1,\"ru\",\"А\"}},\"\",0,0,{NIL},0}},1,\r\n{{0,0}},1,\
             \r\n{{4,0,\r\n{{0}},\"\",-1,-1,1,0,\"\"}},\r\n{{1,\"ru\",\"Line one\r\nline two\"}},\
             \r\n{{0,2,{},{}\r\n}},0}},1,\r\n{{{},1,bbbbbbbb-0000-0000-0000-000000000002}}\r\n}}",
            reference("cccccccc-0000-0000-0000-000000000003"),
            reference("dddddddd-0000-0000-0000-000000000004"),
            ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID,
        );
        assert_eq!(String::from_utf8(compiled).unwrap(), expected);
    }

    #[test]
    fn review_style_item_type_aliases_preserve_the_complete_payload() {
        let root =
            std::env::temp_dir().join(format!("ibcmd-review-style-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let canonical = "<MetaDataObject xmlns:ui=\"http://v8.1c.ru/8.1/data/ui\"><StyleItem uuid=\"aaaaaaaa-0000-0000-0000-000000000010\"><Properties><Name>Probe</Name><Synonym/><Comment/><Type>Font</Type><Value xsi:type=\"v8ui:Color\">#000000</Value></Properties></StyleItem></MetaDataObject>";
        let path = write(&root, "StyleItems/Probe.xml", canonical);
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let expected =
            compile_descriptor("StyleItem", &path, canonical.as_bytes(), &context).unwrap();
        let alias = canonical.replace("v8ui:Color", "ui:Color");
        assert_eq!(
            compile_descriptor("StyleItem", &path, alias.as_bytes(), &context).unwrap(),
            expected
        );
        let unknown = canonical.replace("v8ui:Color", "ui:Unknown");
        assert!(compile_descriptor("StyleItem", &path, unknown.as_bytes(), &context).is_err());
    }

    #[test]
    fn compiles_style_item_with_font_type_and_color_value_payload() {
        let root = std::env::temp_dir().join(format!("ibcmd_rs_style_{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let _ = fs::remove_dir_all(&root);
        let path = write(
            &root,
            "StyleItems/CovType_Font.xml",
            "<StyleItem uuid=\"aaaaaaaa-0000-0000-0000-000000000010\">\
             <Properties><Name>CovType_Font</Name><Synonym/><Comment/>\
             <Type>Font</Type><Value xsi:type=\"v8ui:Color\">#000000</Value>\
             </Properties></StyleItem>",
        );
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let compiled =
            compile_descriptor("StyleItem", &path, &fs::read(&path).unwrap(), &context).unwrap();
        let _ = fs::remove_dir_all(&root);
        let text = String::from_utf8(compiled).unwrap();
        assert!(
            text.contains("{3,1,\r\n{\"#\","),
            "kind must stay Font (1): {text}"
        );
        assert!(
            text.contains(COLOR_TYPE),
            "value must encode Color type: {text}"
        );
        assert!(
            text.replace("\r\n", "").contains("{3,0,{0}}"),
            "color payload #000000: {text}"
        );
    }
}
