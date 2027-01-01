//! Declarative schemas for Managed Forms (`Form` rev `50`/`59`, `Table` rev `55`/`73`,
//! `Field`/`InputField` rev `37`/`48`, `Button` rev `31`/`34`, `Group` rev `22`,
//! `Decoration` rev `12`, `ListAddition` rev `5`/`6`, `Command` rev `9`/`11`,
//! and all 30 property-bag revisions) — single source of truth shared across
//! `ibcmd-ir`, `ibcmd-form-body`, and `ibcmd-form-writer`.

use crate::{
    BaseObjectSchema, BraceSlot, DeltaField, EdtBinding, EdtListMode, EnumEntry, FieldId,
    FieldSpec, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting,
    ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const FORM_LOGFORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";

// ---------------------------------------------------------------------------
// Shared managed-form wire constants & revision specs (8.3.27 <-> 8.5.1)
// ---------------------------------------------------------------------------

/// Managed-form root layout revisions.
pub const FORM_ROOT_REVISION_8_3: &str = "50";
pub const FORM_ROOT_REVISION_8_5_1: &str = "59";

/// Imports on 8.5.1.1621 and 8.5.4.2145 wrote revision 59 even in
/// Version8_3_27. Compatibility can describe an existing row, not a new one.
pub const fn written_root_revision(profile: ProfileId) -> &'static str {
    match profile {
        ProfileId::V8_3_27 => FORM_ROOT_REVISION_8_3,
        ProfileId::V8_5_1 | ProfileId::V8_5_4 => FORM_ROOT_REVISION_8_5_1,
    }
}

/// Canonical class & event UUIDs inside native managed-form bodies.
pub const FORM_ITEM_CLASS_UUID: &str = "02023637-7868-4a5f-8576-835a76e0c9ba";

/// The service owner follows the visibility flag only when the upgrade
/// of the root-42 table succeeded and removed its default visibility tuple.
pub fn has_legacy_table_service_defaults(
    root: &str,
    upgraded_revision: Option<&str>,
    visibility: Option<&str>,
) -> bool {
    matches!(
        (root, upgraded_revision, visibility),
        ("42", Some("55"), Some("0"))
    )
}

/// Service child names stored empty on revision 49 tables in root 42.
/// An addition can have a menu and a tooltip, never its own additions.
pub fn legacy_table_service_suffix(
    revision: Option<&str>,
    kind: Option<&str>,
    table: bool,
) -> Option<&'static str> {
    match (revision?, kind?, table) {
        ("21", "8", _) => Some("КонтекстноеМеню"),
        ("21", "9", true) => Some("КоманднаяПанель"),
        ("10", "0", _) => Some("РасширеннаяПодсказка"),
        ("4", "0", true) => Some("СтрокаПоиска"),
        ("4", "1", true) => Some("СостояниеПросмотра"),
        ("4", "2", true) => Some("УправлениеПоиском"),
        _ => None,
    }
}

/// An explicit nil is a stored bag value. Leaving the key out instead
/// selects the catalogue's default (Items) on readback.
pub const NIL_FOLDER_USAGE: &str = r#"{"",00000000-0000-0000-0000-000000000000,0}"#;

pub const FORM_ROOT_PATH: [&str; 1] = ["Form"];
pub const FOLDER_USAGE_PATH: [&str; 2] = ["Form", "UseForFoldersAndItems"];

/// Compare the expanded attribute name, independent of the XML prefix.
pub fn is_true_nil_attribute(namespace: &[u8], local: &[u8], value: &[u8]) -> bool {
    namespace == b"http://www.w3.org/2001/XMLSchema-instance" && local == b"nil" && value == b"true"
}

/// System-font references measured on managed form controls (revisions 7 and 8).
pub const FORM_WINDOWS_FONTS: &[(&str, &str)] = &[
    ("0", "sys:DefaultGUIFont"),
    ("1", "sys:OEMFixedFont"),
    ("2", "sys:ANSIFixedFont"),
];
pub const FORM_COMMAND_CLASS_UUID: &str = "409b9a53-7f7e-4178-86c1-33176c7c7a7a";
pub const FORM_CHOICE_LIST_VALUE_UUID: &str = "0e704aa2-07bd-48b9-8223-a0212c4d5fc2";
/// Event UUID for `UsualGroup.Click` introduced in 8.5.
pub const GROUP_CLICK_EVENT_UUID: &str = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";

/// Designer stores the item assets below the owning form directory.
pub const FORM_ITEMS_SUFFIX: &str = "Ext/Form/Items";

/// Canonical native brace sentinels for unset/default form members.
pub const EMPTY_PICTURE_BRACE: &str = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";
/// Unset color in 8.3.27 encoding (`{3,4,{0}}`; becomes `{4,4,{0},4}` in 8.5.1).
pub const UNSET_COLOR_8_3_BRACE: &str = "{3,4,{0}}";
/// Explicit zero width with the platform appearance identifier.
pub const ZERO_WIDTH_BORDER_WITH_APPEARANCE: &str =
    "{3,0,{0},0,0,0,48312c09-257f-4b29-b280-284dd89efc1e}";
/// Default control border in 8.3.27 encoding (appended by HTMLDocumentField in 8.5.1).
pub const DEFAULT_BORDER_8_3_BRACE: &str = "{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e}";

/// Checks that `text` is a canonical hyphenated UUID (`8-4-4-4-12` ASCII hex).
pub fn is_canonical_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// Bitmask flags stored in native shortcut tuples `{0,<vk>,<modifiers>}`.
pub const SHORTCUT_MODIFIER_SHIFT: u16 = 4;
pub const SHORTCUT_MODIFIER_CTRL: u16 = 8;
pub const SHORTCUT_MODIFIER_ALT: u16 = 16;

/// Which subset of named virtual keys a shortcut codec accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutKeySet {
    /// Register commands: `BackSpace`/`Enter`/`Esc`/`Num *+-./`, no `Space` or nav keys.
    BasicNoSpace,
    /// Common commands & form shortcuts: adds `Space`.
    Standard,
    /// Object commands: adds `Tab`, `PageUp`..`Delete`.
    Extended,
}

const SHORTCUT_NAMED_KEYS: &[(u16, &str)] = &[
    (8, "BackSpace"),
    (13, "Enter"),
    (27, "Esc"),
    (32, "Space"),
    (106, "Num *"),
    (107, "Num +"),
    (109, "Num -"),
    (110, "Num ."),
    (111, "Num /"),
];

const SHORTCUT_EXTENDED_NAMED_KEYS: &[(u16, &str)] = &[
    (9, "Tab"),
    (33, "PageUp"),
    (34, "PageDown"),
    (35, "End"),
    (36, "Home"),
    (37, "Left"),
    (38, "Up"),
    (39, "Right"),
    (40, "Down"),
    (45, "Insert"),
    (46, "Delete"),
];

/// Maps a native virtual-key code from `{0,<vk>,<modifiers>}` to its XML name.
pub fn shortcut_key_name(key_code: u16) -> Option<String> {
    shortcut_key_name_in(key_code, ShortcutKeySet::Standard)
}

/// Maps a native virtual-key code to its XML name under the requested key set.
pub fn shortcut_key_name_in(key_code: u16, key_set: ShortcutKeySet) -> Option<String> {
    if key_code == 32 && key_set == ShortcutKeySet::BasicNoSpace {
        return None;
    }
    if let Some((_, name)) = SHORTCUT_NAMED_KEYS
        .iter()
        .find(|(code, _)| *code == key_code)
    {
        return Some((*name).to_owned());
    }
    if key_set == ShortcutKeySet::Extended
        && let Some((_, name)) = SHORTCUT_EXTENDED_NAMED_KEYS
            .iter()
            .find(|(code, _)| *code == key_code)
    {
        return Some((*name).to_owned());
    }
    match key_code {
        48..=57 | 65..=90 => Some(char::from_u32(u32::from(key_code))?.to_string()),
        96..=105 => Some(format!("Num {}", key_code - 96)),
        112..=123 => Some(format!("F{}", key_code - 111)),
        _ => None,
    }
}

/// Maps an XML shortcut key name to its native virtual-key code.
pub fn shortcut_key_code(key: &str) -> Option<u16> {
    shortcut_key_code_in(key, ShortcutKeySet::Standard)
}

/// Maps an XML shortcut key name to its native virtual-key code under the requested key set.
pub fn shortcut_key_code_in(key: &str, key_set: ShortcutKeySet) -> Option<u16> {
    if key == "Space" && key_set == ShortcutKeySet::BasicNoSpace {
        return None;
    }
    if let Some((code, _)) = SHORTCUT_NAMED_KEYS.iter().find(|(_, name)| *name == key) {
        return Some(*code);
    }
    if key_set == ShortcutKeySet::Extended
        && let Some((code, _)) = SHORTCUT_EXTENDED_NAMED_KEYS
            .iter()
            .find(|(_, name)| *name == key)
    {
        return Some(*code);
    }
    if let Some(digit) = key.strip_prefix("Num ") {
        let digit: u16 = digit.parse().ok()?;
        return (digit <= 9).then_some(96 + digit);
    }
    if let Some(number) = key.strip_prefix('F').filter(|rest| !rest.is_empty()) {
        let number: u16 = number.parse().ok()?;
        return (1..=12).contains(&number).then_some(111 + number);
    }
    let mut chars = key.chars();
    let single = chars.next()?;
    if chars.next().is_some() || !(single.is_ascii_uppercase() || single.is_ascii_digit()) {
        return None;
    }
    u16::try_from(u32::from(single)).ok()
}

/// Parses an XML `<Shortcut>` spelling into `(key_code, modifier_mask)`.
pub fn parse_shortcut_tuple(
    text: &str,
    accept_cmd: bool,
    key_set: ShortcutKeySet,
) -> Result<(u16, u16), String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((0, 0));
    }
    let (modifiers, key) = if let Some(prefix) = text.strip_suffix("Num +") {
        (prefix.strip_suffix('+').unwrap_or(prefix), "Num +")
    } else {
        match text.rsplit_once('+') {
            Some((prefix, key)) => (prefix, key),
            None => ("", text),
        }
    };
    let code =
        shortcut_key_code_in(key, key_set).ok_or_else(|| format!("unknown shortcut key {key}"))?;
    let mut mask = 0u16;
    if !modifiers.is_empty() {
        for modifier in modifiers.split('+') {
            mask |= match modifier {
                "Shift" => SHORTCUT_MODIFIER_SHIFT,
                "Ctrl" => SHORTCUT_MODIFIER_CTRL,
                "Cmd" if accept_cmd => SHORTCUT_MODIFIER_CTRL,
                "Alt" => SHORTCUT_MODIFIER_ALT,
                other => return Err(format!("unknown shortcut modifier {other}")),
            };
        }
    }
    Ok((code, mask))
}

/// Formats `(key_code, modifier_mask)` into a Windows-style `Ctrl+Alt+Shift+Key` string.
pub fn format_shortcut_tuple(key_code: u16, mask: u16, key_set: ShortcutKeySet) -> Option<String> {
    if key_code == 0 {
        return Some(String::new());
    }
    let key = shortcut_key_name_in(key_code, key_set)?;
    let mut parts = Vec::with_capacity(4);
    if mask & SHORTCUT_MODIFIER_CTRL != 0 {
        parts.push("Ctrl".to_owned());
    }
    if mask & SHORTCUT_MODIFIER_ALT != 0 {
        parts.push("Alt".to_owned());
    }
    if mask & SHORTCUT_MODIFIER_SHIFT != 0 {
        parts.push("Shift".to_owned());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Formats an XML `<Shortcut>` spelling into its native `{0,<vk>,<modifiers>}`
/// braced representation (accepts Windows modifier names `Ctrl`/`Alt`/`Shift`).
pub fn format_shortcut_value(text: &str) -> Option<String> {
    let (code, mask) = parse_shortcut_tuple(text, false, ShortcutKeySet::Standard).ok()?;
    (code != 0).then(|| format!("{{0,{code},{mask}}}"))
}

/// Logical 12-member root trailer panel slots in rev-59 Forms.
pub const FORM_V59_PANEL_SLOTS: &[usize] = &[2, 3, 9];
pub const FORM_V59_TRAILER_LEN: usize = 12;

/// Item tail arities appended by platform 8.5.1.
pub const FIELD_V48_TAIL_LEN: usize = 15;
pub const BUTTON_V34_TAIL_LEN: usize = 7;
pub const TABLE_V73_TAIL_LEN: usize = 28;
pub const LIST_ADDITION_V6_TAIL_LEN: usize = 1;
pub const COMMAND_V11_TAIL_LEN: usize = 2;

/// Bidirectional revision mapping for a managed-form item record (`8.3.27 <-> 8.5.1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormItemRevisionSpec {
    pub v8_3_rev: &'static str,
    pub v8_5_1_rev: &'static str,
    pub v8_5_1_tail_len: usize,
    /// Property-bag slot in the 8.3.27 record before the optional common prefix.
    pub bag_base_slot: Option<usize>,
}

/// Complete table of managed-form item record revisions across `8.3.27` and `8.5.1`.
pub const FORM_ITEM_REVISIONS: &[FormItemRevisionSpec] = &[
    // Field (InputField, LabelField, CheckBoxField, ...)
    FormItemRevisionSpec {
        v8_3_rev: "37",
        v8_5_1_rev: "48",
        v8_5_1_tail_len: FIELD_V48_TAIL_LEN,
        bag_base_slot: Some(39),
    },
    // Button
    FormItemRevisionSpec {
        v8_3_rev: "31",
        v8_5_1_rev: "34",
        v8_5_1_tail_len: BUTTON_V34_TAIL_LEN,
        bag_base_slot: None,
    },
    // Table
    FormItemRevisionSpec {
        v8_3_rev: "55",
        v8_5_1_rev: "73",
        v8_5_1_tail_len: TABLE_V73_TAIL_LEN,
        bag_base_slot: None,
    },
    // Group (CommandBar, ColumnGroup, Popup, Pages, Page, UsualGroup, ...)
    FormItemRevisionSpec {
        v8_3_rev: "22",
        v8_5_1_rev: "22",
        v8_5_1_tail_len: 0,
        bag_base_slot: Some(20),
    },
    // Decoration (LabelDecoration, PictureDecoration)
    FormItemRevisionSpec {
        v8_3_rev: "12",
        v8_5_1_rev: "12",
        v8_5_1_tail_len: 0,
        bag_base_slot: Some(18),
    },
    // ListAddition (SearchStringAddition, ViewStatusAddition, SearchControlAddition)
    FormItemRevisionSpec {
        v8_3_rev: "5",
        v8_5_1_rev: "6",
        v8_5_1_tail_len: LIST_ADDITION_V6_TAIL_LEN,
        bag_base_slot: None,
    },
];

/// Bidirectional table of managed-form group discriminator codes (`wrapper 22`).
pub const FORM_GROUP_TYPE_CODES: &[(&str, &str)] = &[
    ("0", "CommandBar"),
    ("1", "Popup"),
    ("2", "ColumnGroup"),
    ("3", "Pages"),
    ("4", "Page"),
    ("5", "UsualGroup"),
    ("6", "ButtonGroup"),
    ("8", "ContextMenu"),
    ("9", "AutoCommandBar"),
];

/// Typed classification of managed-form item record wrapper revisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormWrapperKind {
    Group,
    Decoration,
    Button,
    FieldV35,
    FieldV37,
    FieldV48,
    ListAdditionV5,
    ListAdditionV6,
    Table,
}

impl FormWrapperKind {
    /// Returns the fixed XML tag for single-kind wrappers (`Button`, `Table`).
    pub const fn single_tag(self) -> Option<&'static str> {
        match self {
            Self::Button => Some("Button"),
            Self::Table => Some("Table"),
            _ => None,
        }
    }
}

/// Classifies a raw managed-form item wrapper revision tag.
pub fn form_wrapper_kind(wrapper: &str) -> Option<FormWrapperKind> {
    match wrapper {
        "22" => Some(FormWrapperKind::Group),
        "12" => Some(FormWrapperKind::Decoration),
        "31" | "34" => Some(FormWrapperKind::Button),
        "35" => Some(FormWrapperKind::FieldV35),
        "37" => Some(FormWrapperKind::FieldV37),
        "48" => Some(FormWrapperKind::FieldV48),
        "5" => Some(FormWrapperKind::ListAdditionV5),
        "6" => Some(FormWrapperKind::ListAdditionV6),
        "55" | "73" => Some(FormWrapperKind::Table),
        _ => None,
    }
}

/// Maps single-kind item wrapper revisions (`31`/`34` -> `Button`, `55`/`73` -> `Table`).
pub fn form_single_kind_wrapper_tag(wrapper: &str) -> Option<&'static str> {
    match wrapper {
        "31" | "34" => Some("Button"),
        "55" | "73" => Some("Table"),
        _ => None,
    }
}

/// Maps a group record discriminator (`wrapper 22`) to its XML tag.
pub fn form_group_tag_from_code(code: &str) -> Option<&'static str> {
    FORM_GROUP_TYPE_CODES
        .iter()
        .find_map(|(candidate, tag)| (*candidate == code).then_some(*tag))
}

/// Maps a group XML tag to its native discriminator code (`wrapper 22`).
pub fn form_group_code_from_tag(tag: &str) -> Option<&'static str> {
    FORM_GROUP_TYPE_CODES
        .iter()
        .find_map(|(code, candidate)| (*candidate == tag).then_some(*code))
}

/// Maps a list-addition discriminator (`wrapper 5` / `6`) to its XML tag.
pub fn form_list_addition_tag_from_code(code: &str) -> Option<&'static str> {
    match code {
        "0" => Some("SearchStringAddition"),
        "1" => Some("ViewStatusAddition"),
        "2" => Some("SearchControlAddition"),
        _ => None,
    }
}

/// Maps a field record discriminator (`wrapper 35` / `37` / `48`) to its XML tag.
pub fn form_field_tag_from_discriminator(wrapper: &str, code: &str) -> Option<&'static str> {
    match code {
        "1" => Some("LabelField"),
        "2" => Some("InputField"),
        "3" => Some("CheckBoxField"),
        "4" => Some("PictureField"),
        "5" => Some("RadioButtonField"),
        "6" => (wrapper == "37").then_some("SpreadSheetDocumentField"),
        "7" => Some("TextDocumentField"),
        "8" => (wrapper == "37").then_some("CalendarField"),
        "14" => (wrapper == "37").then_some("GraphicalSchemaField"),
        "15" => (wrapper == "37").then_some("HTMLDocumentField"),
        "16" => (wrapper == "37").then_some("GeographicalSchemaField"),
        "17" => Some("FormattedDocumentField"),
        "19" => (wrapper == "37").then_some("PlannerField"),
        "20" => (wrapper == "37").then_some("PDFDocumentField"),
        _ => None,
    }
}

/// Maps a rev-48 field discriminator handled by the layout patcher (`LabelField`,
/// `InputField`, `CheckBoxField`, `TextDocumentField`).
pub fn form_v48_layout_field_tag_from_discriminator(code: &str) -> Option<&'static str> {
    match code {
        "1" => Some("LabelField"),
        "2" => Some("InputField"),
        "3" => Some("CheckBoxField"),
        "7" => Some("TextDocumentField"),
        _ => None,
    }
}

/// Whether `tag` is a recognized managed-form child-item XML tag.
pub fn is_form_child_item_xml_tag(tag: &str) -> bool {
    matches!(
        tag,
        "InputField"
            | "LabelField"
            | "CheckBoxField"
            | "PictureField"
            | "RadioButtonField"
            | "UsualGroup"
            | "CommandBar"
            | "AutoCommandBar"
            | "ColumnGroup"
            | "Popup"
            | "Pages"
            | "Page"
            | "ButtonGroup"
            | "ContextMenu"
            | "Button"
            | "Table"
            | "LabelDecoration"
            | "PictureDecoration"
            | "SearchStringAddition"
            | "ViewStatusAddition"
            | "SearchControlAddition"
            | "ProgressBarField"
            | "TrackBarField"
            | "ChartField"
            | "GanttChartField"
            | "PDFDocumentField"
            | "DendrogramField"
            | "PlannerField"
            | "GeographicalSchemaField"
            | "GraphicalSchemaField"
            | "PeriodField"
            | "CalendarField"
            | "FormattedDocumentField"
            | "TextDocumentField"
            | "HTMLDocumentField"
            | "SpreadSheetDocumentField"
    )
}

/// Whether `tag` is a form child item the layout patcher can synthesize fresh
/// (both top-level and nested).
pub fn is_form_layout_creatable_item_tag(tag: &str) -> bool {
    matches!(
        tag,
        "Button"
            | "CommandBar"
            | "AutoCommandBar"
            | "UsualGroup"
            | "ColumnGroup"
            | "Popup"
            | "Pages"
            | "Page"
            | "ButtonGroup"
            | "ContextMenu"
            | "Table"
            | "InputField"
            | "LabelField"
            | "CheckBoxField"
            | "TextDocumentField"
            | "PictureDecoration"
            | "SearchStringAddition"
            | "ViewStatusAddition"
            | "SearchControlAddition"
    )
}

/// Whether `tag` is a direct service-child parent (`ContextMenu`, `ExtendedTooltip`)
/// under the managed-form field/decoration/addition parent rules.
pub fn is_form_field_direct_service_parent(tag: &str) -> bool {
    matches!(
        tag,
        "PeriodField"
            | "InputField"
            | "LabelField"
            | "LabelDecoration"
            | "PictureField"
            | "PictureDecoration"
            | "CheckBoxField"
            | "RadioButtonField"
            | "TextDocumentField"
            | "FormattedDocumentField"
            | "CalendarField"
            | "GraphicalSchemaField"
            | "GeographicalSchemaField"
            | "SpreadSheetDocumentField"
            | "HTMLDocumentField"
            | "PDFDocumentField"
            | "PlannerField"
            | "ProgressBarField"
            | "TrackBarField"
            | "ChartField"
            | "GanttChartField"
            | "DendrogramField"
            | "SearchStringAddition"
            | "ViewStatusAddition"
            | "SearchControlAddition"
    )
}

/// Looks up an item revision spec by its 8.5.1 revision tag.
pub fn item_revision_from_8_5_1(rev_8_5_1: &str) -> Option<FormItemRevisionSpec> {
    FORM_ITEM_REVISIONS
        .iter()
        .copied()
        .find(|spec| spec.v8_5_1_rev == rev_8_5_1)
}

/// Looks up an item revision spec by its 8.3.27 revision tag.
pub fn item_revision_from_8_3(rev_8_3: &str) -> Option<FormItemRevisionSpec> {
    FORM_ITEM_REVISIONS
        .iter()
        .copied()
        .find(|spec| spec.v8_3_rev == rev_8_3)
}

/// Fixed prefix of a modern field/button after splitting the appended tail.
/// A field can carry an additional service. Button options shift its name,
/// so its prefix must be determined by length, not the name token.
pub fn modern_item_prefix(revision: &str, kept: usize, has_prefix: bool) -> Option<usize> {
    let offset = usize::from(has_prefix);
    match revision {
        "34" => match kept {
            52 => Some(0),
            53 => Some(1),
            _ => None,
        },
        "48" if !matches!(kept.checked_sub(offset), Some(59 | 60)) => None,
        _ => Some(offset),
    }
}

/// Property-bag base slot (before optional common prefix) for an 8.3.27 item revision.
pub fn bag_base_slot(v8_3_revision: &str) -> Option<usize> {
    item_revision_from_8_3(v8_3_revision).and_then(|spec| spec.bag_base_slot)
}

/// Bidirectional property-bag revision & appended defaults mapping (`8.3.27 <-> 8.5.1`).
///
/// Keyed by `(owner_v8_3_rev, kind_code)` because two kinds can share a tuple
/// shape across revisions (e.g. `ButtonGroup` kind 6 keeps `{2,...}` of len 4,
/// while `CommandBar` kind 0 upgrades from `{1,...}` len 3 to `{2,...}` len 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormBagRevisionSpec {
    pub owner_v8_3_rev: &'static str,
    pub kind_code: &'static str,
    pub bag_v8_3_rev: &'static str,
    pub bag_v8_3_len: usize,
    pub bag_v8_5_1_rev: &'static str,
    /// Defaults appended by 8.5.1 (in 8.3.27 primitive spelling before primitive up-conversion).
    pub appended_defaults: &'static [&'static str],
}

impl FormBagRevisionSpec {
    pub const fn bag_v8_5_1_len(self) -> usize {
        self.bag_v8_3_len + self.appended_defaults.len()
    }
}

/// All 30 evidenced managed-form property-bag revision mappings (`8.3.27 <-> 8.5.1`).
pub const FORM_BAG_REVISIONS: &[FormBagRevisionSpec] = &[
    // Groups (owner rev "22"): CommandBar, Popup, ColumnGroup, Pages, Page,
    // UsualGroup, ButtonGroup, ContextMenu, AutoCommandBar.
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "0",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 3,
        bag_v8_5_1_rev: "2",
        appended_defaults: &["0"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "1",
        bag_v8_3_rev: "7",
        bag_v8_3_len: 9,
        bag_v8_5_1_rev: "8",
        appended_defaults: &["1"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "2",
        bag_v8_3_rev: "2",
        bag_v8_3_len: 12,
        bag_v8_5_1_rev: "5",
        appended_defaults: &["1", "2", "2", "2"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "3",
        bag_v8_3_rev: "4",
        bag_v8_3_len: 6,
        bag_v8_5_1_rev: "4",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "4",
        bag_v8_3_rev: "18",
        bag_v8_3_len: 20,
        bag_v8_5_1_rev: "22",
        appended_defaults: &["4", "2", "0", "2"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "5",
        bag_v8_3_rev: "29",
        bag_v8_3_len: 29,
        bag_v8_5_1_rev: "38",
        appended_defaults: &[
            "0",
            "0",
            "0",
            EMPTY_PICTURE_BRACE,
            "{0,1,0}",
            "0",
            "4",
            "4",
            "0",
            "2",
            "0",
            "0",
            "2",
        ],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "6",
        bag_v8_3_rev: "2",
        bag_v8_3_len: 4,
        bag_v8_5_1_rev: "2",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "8",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 2,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "22",
        kind_code: "9",
        bag_v8_3_rev: "0",
        bag_v8_3_len: 3,
        bag_v8_5_1_rev: "1",
        appended_defaults: &["0"],
    },
    // Fields (owner rev "37"), by field kind code.
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "1",
        bag_v8_3_rev: "11",
        bag_v8_3_len: 20,
        bag_v8_5_1_rev: "12",
        appended_defaults: &["2"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "2",
        bag_v8_3_rev: "36",
        bag_v8_3_len: 66,
        bag_v8_5_1_rev: "38",
        appended_defaults: &["{1,0}", EMPTY_PICTURE_BRACE, "{1,0}", "1", "0"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "3",
        bag_v8_3_rev: "11",
        bag_v8_3_len: 13,
        bag_v8_5_1_rev: "13",
        appended_defaults: &["0", "2"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "4",
        bag_v8_3_rev: "10",
        bag_v8_3_len: 24,
        bag_v8_5_1_rev: "12",
        appended_defaults: &["0", UNSET_COLOR_8_3_BRACE],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "5",
        bag_v8_3_rev: "8",
        bag_v8_3_len: 12,
        bag_v8_5_1_rev: "11",
        appended_defaults: &["0", "1", "2"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "6",
        bag_v8_3_rev: "13",
        bag_v8_3_len: 32,
        bag_v8_5_1_rev: "15",
        appended_defaults: &["0", "0"],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "7",
        bag_v8_3_rev: "5",
        bag_v8_3_len: 16,
        bag_v8_5_1_rev: "5",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "8",
        bag_v8_3_rev: "6",
        bag_v8_3_len: 24,
        bag_v8_5_1_rev: "6",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "9",
        bag_v8_3_rev: "4",
        bag_v8_3_len: 16,
        bag_v8_5_1_rev: "4",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "10",
        bag_v8_3_rev: "2",
        bag_v8_3_len: 18,
        bag_v8_5_1_rev: "2",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "11",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 11,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "12",
        bag_v8_3_rev: "3",
        bag_v8_3_len: 16,
        bag_v8_5_1_rev: "3",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "13",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 11,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "14",
        bag_v8_3_rev: "3",
        bag_v8_3_len: 14,
        bag_v8_5_1_rev: "3",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "15",
        bag_v8_3_rev: "3",
        bag_v8_3_len: 13,
        bag_v8_5_1_rev: "4",
        appended_defaults: &[DEFAULT_BORDER_8_3_BRACE],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "16",
        bag_v8_3_rev: "2",
        bag_v8_3_len: 13,
        bag_v8_5_1_rev: "2",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "17",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 16,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "18",
        bag_v8_3_rev: "2",
        bag_v8_3_len: 14,
        bag_v8_5_1_rev: "2",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "19",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 11,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "37",
        kind_code: "20",
        bag_v8_3_rev: "1",
        bag_v8_3_len: 14,
        bag_v8_5_1_rev: "1",
        appended_defaults: &[],
    },
    // Decorations (owner rev "12"): LabelDecoration ("0"), PictureDecoration ("1").
    FormBagRevisionSpec {
        owner_v8_3_rev: "12",
        kind_code: "0",
        bag_v8_3_rev: "5",
        bag_v8_3_len: 9,
        bag_v8_5_1_rev: "5",
        appended_defaults: &[],
    },
    FormBagRevisionSpec {
        owner_v8_3_rev: "12",
        kind_code: "1",
        bag_v8_3_rev: "4",
        bag_v8_3_len: 13,
        bag_v8_5_1_rev: "6",
        appended_defaults: &["0", UNSET_COLOR_8_3_BRACE],
    },
];

/// Down-conversion lookup: `(owner_v8_3, kind, bag_8_5_1_rev, bag_8_5_1_len) -> (bag_8_3_rev, appended_len)`.
pub fn down_bag_revision(
    owner_v8_3: &str,
    kind: &str,
    rev_8_5_1: &str,
    len_8_5_1: usize,
) -> Option<(&'static str, usize)> {
    // 8.5.4 retains the two-member suffix but changes its colour semantics.
    // Match both revisions by the bag itself, including its measured length.
    let rev_8_5_1 = match (owner_v8_3, kind, rev_8_5_1, len_8_5_1) {
        // Kind 21 shares the 13-member document codec, without an HTML border.
        ("37", "21", "0", 13) => return Some(("3", 0)),
        ("37", "4", "14", 26) => "12",
        ("12", "1", "8", 15) => "6",
        _ => rev_8_5_1,
    };
    FORM_BAG_REVISIONS.iter().find_map(|spec| {
        (spec.owner_v8_3_rev == owner_v8_3
            && spec.kind_code == kind
            && spec.bag_v8_5_1_rev == rev_8_5_1
            && spec.bag_v8_5_1_len() == len_8_5_1)
            .then_some((spec.bag_v8_3_rev, spec.appended_defaults.len()))
    })
}

/// Both picture revisions retain the background and colour positions.
pub fn matches_picture_bag(expected: &str, actual: Option<&str>, kind: Option<&str>) -> bool {
    matches!(
        (expected, actual, kind),
        ("12", Some("14"), Some("4")) | ("6", Some("8"), Some("1"))
    )
}

/// Exact 2.22 picture bag markers after validating the 8.3.27 source shape.
pub fn picture_bag_revision_2_22(owner: &str, kind: &str, revision: &'static str) -> &'static str {
    match (owner, kind, revision) {
        ("37", "4", "12") => "14",
        ("12", "1", "6") => "8",
        _ => revision,
    }
}

/// Up-conversion lookup: `(owner_v8_3, kind, bag_8_3_rev, bag_8_3_len) -> (bag_8_5_1_rev, appended_defaults)`.
pub fn up_bag_revision(
    owner_v8_3: &str,
    kind: &str,
    rev_8_3: &str,
    len_8_3: usize,
) -> Option<(&'static str, &'static [&'static str])> {
    FORM_BAG_REVISIONS.iter().find_map(|spec| {
        (spec.owner_v8_3_rev == owner_v8_3
            && spec.kind_code == kind
            && spec.bag_v8_3_rev == rev_8_3
            && spec.bag_v8_3_len == len_8_3)
            .then_some((spec.bag_v8_5_1_rev, spec.appended_defaults))
    })
}

// ---------------------------------------------------------------------------
// Single-source 8.5.1 / XML 2.21 managed-form enum ValueMaps
// ---------------------------------------------------------------------------

pub static TRI_STATE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("false"),
        edt: Some("false"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("true"),
        edt: Some("true"),
    },
    EnumEntry {
        brace: "2",
        xml: None,
        edt: None,
    },
]);

pub static GROUPING_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Vertical"),
        edt: Some("Vertical"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Horizontal"),
        edt: Some("Horizontal"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("HorizontalIfPossible"),
        edt: Some("HorizontalIfPossible"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("AlwaysHorizontal"),
        edt: Some("AlwaysHorizontal"),
    },
    EnumEntry {
        brace: "4",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "5",
        xml: Some("AutoScreenTypeSensitive"),
        edt: Some("AutoScreenTypeSensitive"),
    },
]);

pub static WINDOW_OPENING_MODE_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontBlock"),
        edt: Some("DontBlock"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("LockOwner"),
        edt: Some("LockOwner"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("LockWholeInterface"),
        edt: Some("LockWholeInterface"),
    },
    EnumEntry {
        brace: "3",
        xml: None,
        edt: None,
    },
]);

pub static WINDOW_VIEW_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("InMainWindow"),
        edt: Some("InMainWindow"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("InDialogWindow"),
        edt: Some("InDialogWindow"),
    },
]);

pub static AUTO_EDIT_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "3",
        xml: Some("true"),
        edt: Some("true"),
    },
]);

pub static WIDTH_IN_CARD_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("Half"),
        edt: Some("Half"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Full"),
        edt: Some("Full"),
    },
]);

pub static AUTO_WIDTH_IN_TABLE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("ByData"),
        edt: Some("ByData"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("None"),
        edt: Some("None"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("ByDataAndTitle"),
        edt: Some("ByDataAndTitle"),
    },
]);

pub static CELL_HYPERLINK_REPRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Show"),
        edt: Some("Show"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontShow"),
        edt: Some("DontShow"),
    },
]);

pub static CELL_HYPERLINK_DISPLAY_VARIANT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Always"),
        edt: Some("Always"),
    },
]);

pub static TEXT_SIZE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Enlarged"),
        edt: Some("Enlarged"),
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("Reduced"),
        edt: Some("Reduced"),
    },
]);

pub static CHECK_BOX_TYPE_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("CheckBox"),
        edt: Some("CheckBox"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Tumbler"),
        edt: Some("Tumbler"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Switcher"),
        edt: Some("Switcher"),
    },
]);

pub static FIELD_EDIT_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Directly"),
        edt: Some("Directly"),
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("EnterOnInput"),
        edt: Some("EnterOnInput"),
    },
]);

pub static ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("MakeDisable"),
        edt: Some("MakeDisable"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontChangeBehavior"),
        edt: Some("DontChangeBehavior"),
    },
]);

pub static RADIO_ORIENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Horizontal"),
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("HorizontalIfPossible"),
        edt: Some("HorizontalIfPossible"),
    },
]);

pub static INITIAL_ROW_ACTIVATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Activate"),
        edt: Some("Activate"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("NoActivate"),
        edt: Some("NoActivate"),
    },
]);

pub static ROW_ACTIONS_SHOW_TYPE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("DontShow"),
        edt: Some("DontShow"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ShowOnHover"),
        edt: Some("ShowOnHover"),
    },
]);

pub static TABLE_SHOW_COMMAND_BAR_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0|0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "0|1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "0|2",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1|0",
        xml: Some("false"),
        edt: Some("false"),
    },
    EnumEntry {
        brace: "1|1",
        xml: Some("true"),
        edt: Some("true"),
    },
    EnumEntry {
        brace: "1|2",
        xml: Some("auto"),
        edt: Some("auto"),
    },
]);

pub static ROW_SELECTION_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Cell"),
        edt: Some("Cell"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Row"),
        edt: Some("Row"),
    },
    EnumEntry {
        brace: "2",
        xml: None,
        edt: None,
    },
]);

pub static AUTO_MAX_CARD_HEIGHT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("false"),
        edt: Some("false"),
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
]);

pub static CELL_HYPERLINKS_REPRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "3",
        xml: Some("DontShow"),
        edt: Some("DontShow"),
    },
]);

pub static BUTTON_IMPORTANCE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Main"),
        edt: Some("Main"),
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("Supplementary"),
        edt: Some("Supplementary"),
    },
]);

pub static BOOL_TRUE_ONLY_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("true"),
        edt: Some("true"),
    },
]);

pub static CONTROL_REPRESENTATION_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Button"),
        edt: Some("Button"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ButtonInParentElement"),
        edt: Some("ButtonInParentElement"),
    },
]);

pub static USUAL_GROUP_REPRESENTATION_2_21_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("None"),
        edt: Some("None"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("StrongSeparation"),
        edt: Some("StrongSeparation"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("WeakSeparation"),
        edt: Some("WeakSeparation"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("NormalSeparation"),
        edt: Some("NormalSeparation"),
    },
    EnumEntry {
        brace: "4",
        xml: None,
        edt: None,
    },
]);

pub static COMMAND_BAR_APPEARANCE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("CommandBar"),
        edt: Some("CommandBar"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("UsualGroup"),
        edt: Some("UsualGroup"),
    },
]);

pub static ACTION_PURPOSE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Create"),
        edt: Some("Create"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Finish"),
        edt: Some("Finish"),
    },
]);

pub static SELECTED_ROWS_USE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

// ---------------------------------------------------------------------------
// Single-source 8.5.1 root trailer & delta member helper schemas
// (previously duplicated as 4 standalone micro-schema files in ibcmd-form-schema)
// ---------------------------------------------------------------------------

/// Classification of one member inside a native revision-59 form root trailer.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootV85TrailerMember {
    Absent,
    Present,
    Revision,
    GeneratedPanel(usize),
    Other,
}

impl FormRootV85TrailerMember {
    pub fn scalar(raw: &str) -> Self {
        match raw.trim() {
            "0" => Self::Absent,
            "1" => Self::Present,
            _ => Self::Other,
        }
    }

    pub fn record(fields: &[&str]) -> Self {
        if fields.len() >= 2
            && fields.first().map(|value| value.trim()) == Some(FORM_ROOT_REVISION_8_5_1)
        {
            return Self::Revision;
        }
        // An empty native revision-22 auto command bar has no child pairs.
        // All scalar/primitive defaults are checked; a styled or configured
        // payload is outside this profile, even if its first field is 22.
        const EMPTY: [&str; 29] = [
            "22",
            "",
            "1",
            "0",
            "0",
            "9",
            "",
            "{1,0}",
            "{1,0}",
            "0",
            "1",
            "0",
            "0",
            "0",
            "2",
            "2",
            "{4,4,{0},4}",
            "{8,3,0,1,100}",
            "{0,0,0}",
            "1",
            "{1,0,1,0}",
            "0",
            "1",
            "0",
            "0",
            "0",
            "3",
            "3",
            "0",
        ];
        if fields.len() != EMPTY.len() {
            return Self::Other;
        }
        for (index, expected) in EMPTY.iter().enumerate() {
            if expected.is_empty() {
                continue;
            }
            let compact = fields[index]
                .chars()
                .filter(|ch| !ch.is_ascii_whitespace())
                .collect::<String>();
            if compact != *expected {
                return Self::Other;
            }
        }
        let name = fields[6].trim();
        if name.len() < 2 || !name.starts_with('"') || !name.ends_with('"') {
            return Self::Other;
        }
        let mut chars = name[1..name.len() - 1].chars();
        while let Some(ch) = chars.next() {
            if ch == '"' && chars.next() != Some('"') {
                return Self::Other;
            }
        }
        let Some(identity) = fields[1]
            .trim()
            .strip_prefix('{')
            .and_then(|value| value.strip_suffix('}'))
        else {
            return Self::Other;
        };
        let Some((id, class)) = identity.split_once(',') else {
            return Self::Other;
        };
        let class = class.trim();
        if !is_canonical_uuid(class) || !class.eq_ignore_ascii_case(FORM_ITEM_CLASS_UUID) {
            return Self::Other;
        }
        match id.trim() {
            "-2" => Self::GeneratedPanel(0),
            "-3" => Self::GeneratedPanel(1),
            "-4" => Self::GeneratedPanel(2),
            _ => Self::Other,
        }
    }
}

/// Unique physical boundary and the twelve logical appended members of a rev-59 form root.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormRootV85TrailerSchema {
    revision_index: usize,
    appended_start: usize,
    logical: [usize; Self::LOGICAL_MEMBERS],
    panels: Vec<usize>,
}

impl FormRootV85TrailerSchema {
    pub const REVISION: &'static str = FORM_ROOT_REVISION_8_5_1;
    pub const LOGICAL_MEMBERS: usize = FORM_V59_TRAILER_LEN;
    const RETAINED_PREFIX: usize = 2;
    const PANEL_SLOTS: [usize; 3] = [2, 3, 9];

    pub fn from_raw_layout(
        revision: Option<&str>,
        member_count: usize,
        mut classify: impl FnMut(usize) -> FormRootV85TrailerMember,
    ) -> Option<Self> {
        if revision.map(str::trim) != Some(Self::REVISION) {
            return None;
        }
        let mut found = None;
        for panel_count in 0..=Self::PANEL_SLOTS.len() {
            let Some(revision_index) = member_count
                .checked_sub(Self::LOGICAL_MEMBERS + Self::RETAINED_PREFIX + panel_count)
            else {
                continue;
            };
            if classify(revision_index) != FormRootV85TrailerMember::Revision {
                continue;
            }
            let appended_start = revision_index + Self::RETAINED_PREFIX;
            let mut cursor = appended_start;
            let mut logical = [0; Self::LOGICAL_MEMBERS];
            let mut panels = Vec::new();
            let mut valid = true;
            for (slot, physical) in logical.iter_mut().enumerate() {
                if cursor >= member_count {
                    valid = false;
                    break;
                }
                *physical = cursor - appended_start;
                let member = classify(cursor);
                cursor += 1;
                if let Some(role) = Self::PANEL_SLOTS.iter().position(|known| *known == slot) {
                    match member {
                        FormRootV85TrailerMember::Absent => {}
                        FormRootV85TrailerMember::Present
                            if cursor < member_count
                                && classify(cursor)
                                    == FormRootV85TrailerMember::GeneratedPanel(role) =>
                        {
                            panels.push(cursor - appended_start);
                            cursor += 1;
                        }
                        _ => {
                            valid = false;
                            break;
                        }
                    }
                }
            }
            if !valid || cursor != member_count || panels.len() != panel_count {
                continue;
            }
            let profile = Self {
                revision_index,
                appended_start,
                logical,
                panels,
            };
            if found.replace(profile).is_some() {
                return None;
            }
        }
        found
    }

    pub const fn revision_index(&self) -> usize {
        self.revision_index
    }
    pub const fn appended_start(&self) -> usize {
        self.appended_start
    }
    pub const fn logical_members(&self) -> &[usize; Self::LOGICAL_MEMBERS] {
        &self.logical
    }
    pub fn generated_panels(&self) -> &[usize] {
        &self.panels
    }
}

/// Helper descriptor for `Form.ChildItemsTitleLocation` backed by [`FORM_DELTAS`].
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootChildItemsTitleLocationSchema;

impl FormRootChildItemsTitleLocationSchema {
    pub const FORM_XML_NAME: &'static str = "Form";
    pub const REVISION: &'static str = FORM_ROOT_REVISION_8_5_1;
    pub const XML_NAME: &'static str = F_FORM_CHILD_ITEMS_TITLE_LOCATION.0;
    pub const XML_NAMESPACE: &'static str = FORM_LOGFORM_NS;
    pub const VALUES: &'static [(&'static str, Option<&'static str>)] = &[
        ("0", None),
        ("1", Some("Left")),
        ("2", Some("LeftIfPossible")),
        ("3", Some("Top")),
    ];

    pub const fn tail_slot() -> usize {
        8
    }

    pub fn from_raw_layout(tail_members: usize) -> Option<Self> {
        (tail_members == FORM_V59_TRAILER_LEN).then_some(Self)
    }

    pub fn complete_xml_child_order<'a>(
        parent: &str,
        existing: &'a [&'static str],
    ) -> std::borrow::Cow<'a, [&'static str]> {
        if parent != Self::FORM_XML_NAME || existing.contains(&Self::XML_NAME) {
            return std::borrow::Cow::Borrowed(existing);
        }
        let Some(anchor) = existing.iter().position(|name| *name == "AutoFillCheck") else {
            return std::borrow::Cow::Borrowed(existing);
        };
        let mut order = existing.to_vec();
        order.insert(anchor, Self::XML_NAME);
        std::borrow::Cow::Owned(order)
    }
}

/// Helper descriptor for `Table.HierarchyPanelLocation` backed by [`TABLE_DELTAS`].
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormTableHierarchyPanelLocationSchema;

impl FormTableHierarchyPanelLocationSchema {
    pub const TABLE_XML_NAME: &'static str = "Table";
    pub const REVISION: &'static str = "73";
    pub const XML_NAME: &'static str = F_TABLE_HIERARCHY_PANEL_LOCATION.0;
    pub const XML_NAMESPACE: &'static str = FORM_LOGFORM_NS;
    pub const VALUES: &'static [(&'static str, Option<&'static str>)] =
        &[("0", None), ("1", Some("None"))];

    pub const fn tail_slot() -> usize {
        2
    }

    pub fn from_raw_layout(revision: &str, tail_members: usize) -> Option<Self> {
        (revision == Self::REVISION && tail_members == TABLE_V73_TAIL_LEN).then_some(Self)
    }

    pub fn complete_xml_child_order<'a>(
        parent: &str,
        existing: &'a [&'static str],
    ) -> std::borrow::Cow<'a, [&'static str]> {
        if parent != Self::TABLE_XML_NAME || existing.contains(&Self::XML_NAME) {
            return std::borrow::Cow::Borrowed(existing);
        }
        let Some(anchor) = existing
            .iter()
            .position(|name| *name == "SearchControlLocation")
        else {
            return std::borrow::Cow::Borrowed(existing);
        };
        let mut order = existing.to_vec();
        order.insert(anchor + 1, Self::XML_NAME);
        std::borrow::Cow::Owned(order)
    }
}

/// Helper descriptor for `Table.MarkRequiredComplete` backed by [`TABLE_DELTAS`].
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormTableMarkRequiredCompleteSchema;

impl FormTableMarkRequiredCompleteSchema {
    pub const TABLE_XML_NAME: &'static str = "Table";
    pub const REVISION: &'static str = "73";
    pub const XML_NAME: &'static str = F_TABLE_MARK_REQUIRED_COMPLETE.0;
    pub const XML_NAMESPACE: &'static str = FORM_LOGFORM_NS;
    pub const VALUES: &'static [(&'static str, Option<&'static str>)] =
        &[("0", Some("false")), ("1", Some("true")), ("2", None)];

    pub const fn tail_slot() -> usize {
        15
    }

    pub fn from_raw_layout(revision: &str, tail_members: usize) -> Option<Self> {
        (revision == Self::REVISION && tail_members == TABLE_V73_TAIL_LEN).then_some(Self)
    }

    pub fn complete_xml_child_order<'a>(
        parent: &str,
        existing: &'a [&'static str],
    ) -> std::borrow::Cow<'a, [&'static str]> {
        if parent != Self::TABLE_XML_NAME || existing.contains(&Self::XML_NAME) {
            return std::borrow::Cow::Borrowed(existing);
        }
        let Some(anchor) = existing
            .iter()
            .position(|name| *name == "AutoMarkIncomplete")
        else {
            return std::borrow::Cow::Borrowed(existing);
        };
        let mut order = existing.to_vec();
        order.insert(anchor + 1, Self::XML_NAME);
        std::borrow::Cow::Owned(order)
    }
}

/// Applies all schema-declared 8.5.1 XML child-order deltas to a base order list.
pub fn complete_xml_2_21_child_order(
    parent_tag: &str,
    base: &'static [&'static str],
) -> std::borrow::Cow<'static, [&'static str]> {
    let order = FormRootChildItemsTitleLocationSchema::complete_xml_child_order(parent_tag, base);
    let order = FormTableHierarchyPanelLocationSchema::complete_xml_child_order(parent_tag, &order);
    let order = FormTableMarkRequiredCompleteSchema::complete_xml_child_order(parent_tag, &order);
    std::borrow::Cow::Owned(order.into_owned())
}

// ---------------------------------------------------------------------------
// Form root fields
// ---------------------------------------------------------------------------

pub const F_FORM_GROUP: FieldId = FieldId("Group");
pub const F_FORM_WINDOW_OPENING_MODE: FieldId = FieldId("WindowOpeningMode");
pub const F_FORM_COMMAND_BAR_LOCATION: FieldId = FieldId("CommandBarLocation");
pub const F_FORM_SHOW_COMMAND_BAR: FieldId = FieldId("ShowCommandBar");
pub const F_FORM_CHILD_ITEMS_WIDTH: FieldId = FieldId("ChildItemsWidth");
pub const F_FORM_CHILD_ITEMS_TITLE_LOCATION: FieldId = FieldId("ChildItemsTitleLocation");
pub const F_FORM_AUTO_FILL_CHECK: FieldId = FieldId("AutoFillCheck");

pub static WINDOW_OPENING_MODE_ALL_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("DontBlock"),
        edt: Some("DontBlock"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("LockOwner"),
        edt: Some("LockOwner"),
    },
    EnumEntry {
        brace: "1_83",
        xml: Some("LockOwnerWindow"),
        edt: Some("LockOwnerWindow"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("LockWholeInterface"),
        edt: Some("LockWholeInterface"),
    },
    EnumEntry {
        brace: "3",
        xml: None,
        edt: None,
    },
]);

pub static COMMAND_BAR_LOCATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Top"),
        edt: Some("Top"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Bottom"),
        edt: Some("Bottom"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("None"),
        edt: Some("None"),
    },
]);

pub static COMPLEX_SETTINGS_VIEW_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Show"),
        edt: Some("Show"),
    },
    EnumEntry {
        brace: "1",
        xml: None,
        edt: None,
    },
]);

pub static CONTROL_REPRESENTATION_ALL_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Button"),
        edt: Some("Button"),
    },
    EnumEntry {
        brace: "1_83",
        xml: Some("Picture"),
        edt: Some("Picture"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("ButtonInParentElement"),
        edt: Some("ButtonInParentElement"),
    },
]);

pub static CHECK_BOX_TYPE_ALL_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "0_83",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("CheckBox"),
        edt: Some("CheckBox"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Tumbler"),
        edt: Some("Tumbler"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Switcher"),
        edt: Some("Switcher"),
    },
]);

pub static CHILD_ITEMS_TITLE_LOCATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Left"),
        edt: Some("Left"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("LeftIfPossible"),
        edt: Some("LeftIfPossible"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Top"),
        edt: Some("Top"),
    },
]);

/// Form, Page and UsualGroup share the measured codes in all three slot
/// sweeps. The default (Auto) is omitted from exported XML.
pub static CHILD_ITEMS_WIDTH_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Equal"),
        edt: Some("Equal"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("LeftWide"),
        edt: Some("LeftWide"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("LeftWidest"),
        edt: Some("LeftWidest"),
    },
    EnumEntry {
        brace: "4",
        xml: Some("LeftNarrow"),
        edt: Some("LeftNarrow"),
    },
    EnumEntry {
        brace: "5",
        xml: Some("LeftNarrowest"),
        edt: Some("LeftNarrowest"),
    },
]);

const CHILD_ITEMS_WIDTH_FIELD: FieldSpec = FieldSpec {
    id: F_FORM_CHILD_ITEMS_WIDTH,
    property_id: None,
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Enum(&CHILD_ITEMS_WIDTH_VALUES),
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::Absent,
    xml: XmlBinding {
        tag: "ChildItemsWidth",
        namespace: Some(FORM_LOGFORM_NS),
        empty_style: XmlEmptyStyle::OmitWhenDefault,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "childItemsWidth",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const FORM_SLOTS_V50: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const FORM_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_FORM_GROUP,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&GROUPING_2_21_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Group",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "group",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FORM_WINDOW_OPENING_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&WINDOW_OPENING_MODE_ALL_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "WindowOpeningMode",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "windowOpeningMode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FORM_COMMAND_BAR_LOCATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&COMMAND_BAR_LOCATION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CommandBarLocation",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "commandBarLocation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    CHILD_ITEMS_WIDTH_FIELD,
    FieldSpec {
        id: F_FORM_AUTO_FILL_CHECK,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "AutoFillCheck",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "autoFillCheck",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const FORM_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Form,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: FORM_ROOT_REVISION_8_3,
        arity: 1,
        slots: FORM_SLOTS_V50,
    },
    fields: FORM_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const FORM_SLOTS_V59_TRAILER: &[SlotAccounting] = &[
    SlotAccounting::ConstDefault("0"),                        // 0
    SlotAccounting::ConstDefault("0"),                        // 1
    SlotAccounting::IgnoredWithoutOutput,                     // 2 (panel slot presence flag)
    SlotAccounting::IgnoredWithoutOutput,                     // 3 (panel slot presence flag)
    SlotAccounting::ConstDefault("0"),                        // 4
    SlotAccounting::ConstDefault("0"),                        // 5
    SlotAccounting::ConstDefault("0"),                        // 6
    SlotAccounting::ConstDefault("0"),                        // 7
    SlotAccounting::Field(F_FORM_CHILD_ITEMS_TITLE_LOCATION), // 8 (-4 from end with 0 panels)
    SlotAccounting::IgnoredWithoutOutput,                     // 9 (panel slot presence flag)
    SlotAccounting::ConstDefault("0"),                        // 10
    SlotAccounting::ConstDefault("0"),                        // 11
];

const FORM_DELTA_V8_5_1: &[DeltaField] = &[
    DeltaField {
        spec: FieldSpec {
            id: F_FORM_CHILD_ITEMS_TITLE_LOCATION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&CHILD_ITEMS_TITLE_LOCATION_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormRootTrailer {
                slot: 8,
                logical_len: FORM_V59_TRAILER_LEN,
                panel_slots: FORM_V59_PANEL_SLOTS,
            },
            xml: XmlBinding {
                tag: "ChildItemsTitleLocation",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "childItemsTitleLocation",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::Before("AutoFillCheck"),
        edt_anchor: Some(OrderAnchor::Before("autoFillCheck")),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_FORM_SHOW_COMMAND_BAR,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::Absent,
            xml: XmlBinding {
                tag: "ShowCommandBar",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "showCommandBar",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
];

pub const FORM_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(RevisionSpec {
        revision_tag: FORM_ROOT_REVISION_8_5_1,
        arity: FORM_V59_TRAILER_LEN,
        slots: FORM_SLOTS_V59_TRAILER,
    }),
    added_fields: FORM_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

// ---------------------------------------------------------------------------
// Form Table fields (rev 55 -> rev 73, 28-slot appended tail)
// ---------------------------------------------------------------------------

pub const F_TABLE_DATA_PATH: FieldId = FieldId("DataPath");
pub const F_TABLE_AUTO_MARK_INCOMPLETE: FieldId = FieldId("AutoMarkIncomplete");
pub const F_TABLE_MARK_REQUIRED_COMPLETE: FieldId = FieldId("MarkRequiredComplete");
pub const F_TABLE_SEARCH_ON_INPUT: FieldId = FieldId("SearchOnInput");
pub const F_TABLE_USE_ALTERNATION_ROW_COLOR: FieldId = FieldId("UseAlternationRowColor");
pub const F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA: FieldId = FieldId("UseAlternationRowColorBWA");
pub const F_TABLE_HORIZONTAL_LINES: FieldId = FieldId("HorizontalLines");
pub const F_TABLE_HORIZONTAL_LINES_BWA: FieldId = FieldId("HorizontalLinesBWA");
pub const F_TABLE_VERTICAL_LINES: FieldId = FieldId("VerticalLines");
pub const F_TABLE_VERTICAL_LINES_BWA: FieldId = FieldId("VerticalLinesBWA");
pub const F_TABLE_ROW_SELECTION_MODE: FieldId = FieldId("RowSelectionMode");
pub const F_TABLE_COMPLEX_SETTINGS_VIEW_MODE: FieldId = FieldId("ComplexSettingsViewMode");
pub const F_TABLE_HIERARCHY_PANEL_LOCATION: FieldId = FieldId("HierarchyPanelLocation");
pub const F_TABLE_CELL_HYPERLINKS_REPRESENTATION: FieldId = FieldId("CellHyperlinksRepresentation");

pub static SEARCH_ON_INPUT_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Use"),
        edt: Some("Use"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontUse"),
        edt: Some("DontUse"),
    },
]);

pub static HIERARCHY_PANEL_LOCATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("None"),
        edt: Some("None"),
    },
]);

const TABLE_SLOTS_V55: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const TABLE_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_TABLE_DATA_PATH,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "DataPath",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "dataPath",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_TABLE_USE_ALTERNATION_ROW_COLOR,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "UseAlternationRowColor",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useAlternationRowColor",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_TABLE_HORIZONTAL_LINES,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "HorizontalLines",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "horizontalLines",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_TABLE_VERTICAL_LINES,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "VerticalLines",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("true"),
        },
        edt: Some(EdtBinding {
            tag: "verticalLines",
            implicit_default: Some("true"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_TABLE_AUTO_MARK_INCOMPLETE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "AutoMarkIncomplete",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "autoMarkIncomplete",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_TABLE_SEARCH_ON_INPUT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&SEARCH_ON_INPUT_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "SearchOnInput",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "searchOnInput",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const TABLE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormTable,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "55",
        arity: 1,
        slots: TABLE_SLOTS_V55,
    },
    fields: TABLE_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const TABLE_SLOTS_V73_TAIL: &[SlotAccounting] = &[
    SlotAccounting::Field(F_TABLE_HORIZONTAL_LINES_BWA), // 0: HorizontalLinesBWA
    SlotAccounting::Field(F_TABLE_VERTICAL_LINES_BWA),   // 1: VerticalLinesBWA
    SlotAccounting::Field(F_TABLE_HIERARCHY_PANEL_LOCATION), // 2: HierarchyPanelLocation
    SlotAccounting::DeferredUnmodeled,                   // 3: SaveColors
    SlotAccounting::DeferredUnmodeled,                   // 4: IconSaveColorsKey
    SlotAccounting::DeferredUnmodeled,                   // 5: ShapeSaveColorsKey
    SlotAccounting::DeferredUnmodeled,                   // 6: InitialRowActivation
    SlotAccounting::DeferredUnmodeled,                   // 7
    SlotAccounting::DeferredUnmodeled,                   // 8: generated selected-rows panel
    SlotAccounting::DeferredUnmodeled,                   // 9: RowActionsShowType
    SlotAccounting::Field(F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA), // 10: UseAlternationRowColorBWA
    SlotAccounting::DeferredUnmodeled,                   // 11: ShowCommandBar set flag
    SlotAccounting::DeferredUnmodeled,                   // 12: ShowCommandBar value
    SlotAccounting::DeferredUnmodeled,                   // 13
    SlotAccounting::DeferredUnmodeled,                   // 14: generated row-actions panel
    SlotAccounting::Field(F_TABLE_MARK_REQUIRED_COMPLETE), // 15: MarkRequiredComplete
    SlotAccounting::ConstDefault("0"),                   // 16
    SlotAccounting::Field(F_TABLE_ROW_SELECTION_MODE),   // 17: RowSelectionMode
    SlotAccounting::DeferredUnmodeled,                   // 18: AutoMaxCardHeight
    SlotAccounting::ConstDefault("0"),                   // 19
    SlotAccounting::ConstDefault("0"),                   // 20
    SlotAccounting::ConstDefault("0"),                   // 21
    SlotAccounting::ConstDefault("0"),                   // 22
    SlotAccounting::Field(F_TABLE_CELL_HYPERLINKS_REPRESENTATION), // 23: CellHyperlinksRepresentation
    SlotAccounting::DeferredUnmodeled,                             // 24
    SlotAccounting::DeferredUnmodeled,                             // 25: generated search string
    SlotAccounting::DeferredUnmodeled,                             // 26
    SlotAccounting::DeferredUnmodeled,                             // 27: generated search control
];

const TABLE_DELTA_V8_5_1: &[DeltaField] = &[
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_HORIZONTAL_LINES_BWA,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 0,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "HorizontalLinesBWA",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "horizontalLinesBWA",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_VERTICAL_LINES_BWA,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 1,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "VerticalLinesBWA",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "verticalLinesBWA",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 10,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "UseAlternationRowColorBWA",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "useAlternationRowColorBWA",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_ROW_SELECTION_MODE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&ROW_SELECTION_MODE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 17,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "RowSelectionMode",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "rowSelectionMode",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_COMPLEX_SETTINGS_VIEW_MODE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&COMPLEX_SETTINGS_VIEW_MODE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::Absent,
            xml: XmlBinding {
                tag: "ComplexSettingsViewMode",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "complexSettingsViewMode",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_MARK_REQUIRED_COMPLETE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 15,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "MarkRequiredComplete",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "markRequiredComplete",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::After("AutoMarkIncomplete"),
        edt_anchor: Some(OrderAnchor::After("autoMarkIncomplete")),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_HIERARCHY_PANEL_LOCATION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&HIERARCHY_PANEL_LOCATION_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 2,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "HierarchyPanelLocation",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "hierarchyPanelLocation",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_CELL_HYPERLINKS_REPRESENTATION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&CELL_HYPERLINKS_REPRESENTATION_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "73",
                slot: 23,
                tail_len: TABLE_V73_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "CellHyperlinksRepresentation",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "cellHyperlinksRepresentation",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
];

pub const TABLE_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(RevisionSpec {
        revision_tag: "73",
        arity: TABLE_V73_TAIL_LEN,
        slots: TABLE_SLOTS_V73_TAIL,
    }),
    added_fields: TABLE_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

// ---------------------------------------------------------------------------
// Form InputField / Field record (rev 37 -> rev 48, 15-slot appended tail)
// ---------------------------------------------------------------------------

pub const F_INPUT_AUTO_MARK_INCOMPLETE: FieldId = FieldId("AutoMarkIncomplete");
pub const F_INPUT_MARK_REQUIRED_COMPLETE: FieldId = FieldId("MarkRequiredComplete");
pub const F_INPUT_AUTO_EDIT_MODE: FieldId = FieldId("AutoEditMode");
pub const F_INPUT_SHOW_TITLE_IN_CARD: FieldId = FieldId("ShowTitleInCard");
pub const F_INPUT_WIDTH_IN_CARD: FieldId = FieldId("WidthInCard");
pub const F_INPUT_AUTO_WIDTH_IN_TABLE: FieldId = FieldId("AutoWidthInTable");
pub const F_INPUT_CELL_HYPERLINK_REPRESENTATION: FieldId = FieldId("CellHyperlinkRepresentation");
pub const F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT: FieldId = FieldId("CellHyperlinkDisplayVariant");
pub const F_FIELD_EDIT_MODE: FieldId = FieldId("EditMode");
pub const F_FIELD_CELL_HYPERLINK: FieldId = FieldId("CellHyperlink");
pub const F_FIELD_CHECK_BOX_TYPE: FieldId = FieldId("CheckBoxType");
pub const F_ITEM_TEXT_COLOR: FieldId = FieldId("TextColor");
pub const F_ITEM_PICTURE_COLOR: FieldId = FieldId("PictureColor");
pub const F_ITEM_BACK_COLOR: FieldId = FieldId("BackColor");

const INPUT_SLOTS_V37: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const INPUT_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_INPUT_AUTO_MARK_INCOMPLETE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "AutoMarkIncomplete",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "autoMarkIncomplete",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FIELD_EDIT_MODE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&FIELD_EDIT_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "EditMode",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "editMode",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_FIELD_CELL_HYPERLINK,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CellHyperlink",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "cellHyperlink",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const INPUT_FIELD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormInputField,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "37",
        arity: 1,
        slots: INPUT_SLOTS_V37,
    },
    fields: INPUT_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const INPUT_SLOTS_V48_TAIL: &[SlotAccounting] = &[
    SlotAccounting::Field(F_INPUT_MARK_REQUIRED_COMPLETE), // 0
    SlotAccounting::ConstDefault("0"),                     // 1
    SlotAccounting::Field(F_INPUT_AUTO_EDIT_MODE),         // 2
    SlotAccounting::DeferredUnmodeled,                     // 3 (default 1)
    SlotAccounting::DeferredUnmodeled,                     // 4 (generated selected-rows panel)
    SlotAccounting::ConstDefault("0"),                     // 5
    SlotAccounting::ConstDefault("0"),                     // 6
    SlotAccounting::Field(F_INPUT_SHOW_TITLE_IN_CARD),     // 7
    SlotAccounting::Field(F_INPUT_WIDTH_IN_CARD),          // 8
    SlotAccounting::ConstDefault("0"),                     // 9
    SlotAccounting::DeferredUnmodeled,                     // 10 (default 1)
    SlotAccounting::DeferredUnmodeled,                     // 11 (default 2)
    SlotAccounting::Field(F_INPUT_AUTO_WIDTH_IN_TABLE),    // 12
    SlotAccounting::Field(F_INPUT_CELL_HYPERLINK_REPRESENTATION), // 13
    SlotAccounting::Field(F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT), // 14
];

const INPUT_DELTA_V8_5_1: &[DeltaField] = &[
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_MARK_REQUIRED_COMPLETE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 0,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "MarkRequiredComplete",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "markRequiredComplete",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::After("AutoMarkIncomplete"),
        edt_anchor: Some(OrderAnchor::After("autoMarkIncomplete")),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_AUTO_EDIT_MODE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&AUTO_EDIT_MODE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 2,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "AutoEditMode",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "autoEditMode",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_SHOW_TITLE_IN_CARD,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 7,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "ShowTitleInCard",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "showTitleInCard",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_WIDTH_IN_CARD,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&WIDTH_IN_CARD_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 8,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "WidthInCard",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "widthInCard",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_AUTO_WIDTH_IN_TABLE,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&AUTO_WIDTH_IN_TABLE_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 12,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "AutoWidthInTable",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "autoWidthInTable",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_CELL_HYPERLINK_REPRESENTATION,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&CELL_HYPERLINK_REPRESENTATION_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 13,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "CellHyperlinkRepresentation",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "cellHyperlinkRepresentation",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
    DeltaField {
        spec: FieldSpec {
            id: F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT,
            property_id: None,
            since: crate::SchemaRevision::V3,
            value_kind: ValueKind::Enum(&CELL_HYPERLINK_DISPLAY_VARIANT_VALUES),
            min_profile: ProfileId::V8_5_1,
            brace: BraceSlot::FormItemTail {
                revision: "48",
                slot: 14,
                tail_len: FIELD_V48_TAIL_LEN,
            },
            xml: XmlBinding {
                tag: "CellHyperlinkDisplayVariant",
                namespace: Some(FORM_LOGFORM_NS),
                empty_style: XmlEmptyStyle::OmitWhenDefault,
                default_xml: None,
            },
            edt: Some(EdtBinding {
                tag: "cellHyperlinkDisplayVariant",
                implicit_default: None,
                list_mode: EdtListMode::None,
            }),
            si: None,
        },
        xml_anchor: OrderAnchor::AtEnd,
        edt_anchor: Some(OrderAnchor::AtEnd),
    },
];

pub const INPUT_FIELD_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(RevisionSpec {
        revision_tag: "48",
        arity: FIELD_V48_TAIL_LEN,
        slots: INPUT_SLOTS_V48_TAIL,
    }),
    added_fields: INPUT_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

// ---------------------------------------------------------------------------
// Generic Field, CheckBoxField, PictureField (rev 37 -> rev 48)
// ---------------------------------------------------------------------------

pub const FIELD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormField,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "37",
        arity: 1,
        slots: INPUT_SLOTS_V37,
    },
    fields: INPUT_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const FIELD_DELTAS: &[ProfileDelta] = INPUT_FIELD_DELTAS;

const CHECK_BOX_FIELDS_V8_3_27: &[FieldSpec] = &[
    INPUT_FIELDS_V8_3_27[0],
    INPUT_FIELDS_V8_3_27[1],
    INPUT_FIELDS_V8_3_27[2],
    FieldSpec {
        id: F_FIELD_CHECK_BOX_TYPE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CHECK_BOX_TYPE_ALL_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "CheckBoxType",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "checkBoxType",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const CHECK_BOX_FIELD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormCheckBoxField,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "37",
        arity: 1,
        slots: INPUT_SLOTS_V37,
    },
    fields: CHECK_BOX_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const CHECK_BOX_FIELD_DELTAS: &[ProfileDelta] = INPUT_FIELD_DELTAS;

const PICTURE_FIELD_FIELDS_V8_3_27: &[FieldSpec] = &[
    INPUT_FIELDS_V8_3_27[0],
    INPUT_FIELDS_V8_3_27[1],
    INPUT_FIELDS_V8_3_27[2],
    FieldSpec {
        id: F_ITEM_TEXT_COLOR,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "TextColor",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "textColor",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const PICTURE_FIELD_EXTRA_DELTA_V8_5_1: &[DeltaField] = &[DeltaField {
    spec: FieldSpec {
        id: F_ITEM_PICTURE_COLOR,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_5_1,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "PictureColor",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "pictureColor",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    xml_anchor: OrderAnchor::AtEnd,
    edt_anchor: Some(OrderAnchor::AtEnd),
}];

pub const PICTURE_FIELD_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormPictureField,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "37",
        arity: 1,
        slots: INPUT_SLOTS_V37,
    },
    fields: PICTURE_FIELD_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const PICTURE_FIELD_DELTAS: &[ProfileDelta] = &[
    INPUT_FIELD_DELTAS[0],
    ProfileDelta {
        profile: ProfileId::V8_5_1,
        revision_override: None,
        added_fields: PICTURE_FIELD_EXTRA_DELTA_V8_5_1,
        override_fields: &[],
        compatibility_rules: &[],
    },
];

// ---------------------------------------------------------------------------
// Form Button (rev 31 -> rev 34, 7-slot appended tail)
// ---------------------------------------------------------------------------

pub const F_BUTTON_DEFAULT_BUTTON: FieldId = FieldId("DefaultButton");
pub const F_BUTTON_SHAPE_REPRESENTATION: FieldId = FieldId("ShapeRepresentation");
pub const F_BUTTON_IMPORTANCE: FieldId = FieldId("ButtonImportance");

const BUTTON_SLOTS_V31: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const BUTTON_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_BUTTON_DEFAULT_BUTTON,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "DefaultButton",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "defaultButton",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_BUTTON_SHAPE_REPRESENTATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "ShapeRepresentation",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "shapeRepresentation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_ITEM_BACK_COLOR,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "BackColor",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "backColor",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

pub const BUTTON_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormButton,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "31",
        arity: 1,
        slots: BUTTON_SLOTS_V31,
    },
    fields: BUTTON_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// Strictly check the declared scalar enum before the classic view
/// discards the native button trailer.
pub fn button_importance_is_known<'a>(
    revision: &str,
    length: usize,
    get: impl FnOnce(usize) -> Option<&'a str>,
) -> bool {
    let BraceSlot::FormItemTail {
        revision: tag,
        slot,
        tail_len,
    } = BUTTON_DELTA_V8_5_1
        .first()
        .expect("schema declares button importance")
        .spec
        .brace
    else {
        return false;
    };
    revision != tag
        || (length == tail_len
            && get(slot).is_some_and(|value| {
                BUTTON_IMPORTANCE_VALUES
                    .entries
                    .iter()
                    .any(|entry| entry.brace == value)
            }))
}

const BUTTON_SLOTS_V34_TAIL: &[SlotAccounting] = &[
    SlotAccounting::ConstDefault("0"),          // 0
    SlotAccounting::ConstDefault("0"),          // 1
    SlotAccounting::ConstDefault("0"),          // 2
    SlotAccounting::DeferredUnmodeled,          // 3: picture/color
    SlotAccounting::DeferredUnmodeled,          // 4
    SlotAccounting::Field(F_BUTTON_IMPORTANCE), // 5: ButtonImportance
    SlotAccounting::ConstDefault("0"),          // 6
];

const BUTTON_DELTA_V8_5_1: &[DeltaField] = &[DeltaField {
    spec: FieldSpec {
        id: F_BUTTON_IMPORTANCE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&BUTTON_IMPORTANCE_VALUES),
        min_profile: ProfileId::V8_5_1,
        brace: BraceSlot::FormItemTail {
            revision: "34",
            slot: 5,
            tail_len: BUTTON_V34_TAIL_LEN,
        },
        xml: XmlBinding {
            tag: "ButtonImportance",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "buttonImportance",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    xml_anchor: OrderAnchor::AtEnd,
    edt_anchor: Some(OrderAnchor::AtEnd),
}];

pub const BUTTON_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(RevisionSpec {
        revision_tag: "34",
        arity: BUTTON_V34_TAIL_LEN,
        slots: BUTTON_SLOTS_V34_TAIL,
    }),
    added_fields: BUTTON_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

// ---------------------------------------------------------------------------
// Form Page (rev 22) & UsualGroup (rev 22) & PictureDecoration (rev 12)
// ---------------------------------------------------------------------------

pub const F_PAGE_GROUP: FieldId = FieldId("Group");
pub const F_PAGE_SCROLL_ON_COMPRESS: FieldId = FieldId("ScrollOnCompress");
pub const F_USUAL_GROUP_GROUP: FieldId = FieldId("Group");
pub const F_USUAL_GROUP_REPRESENTATION: FieldId = FieldId("Representation");
pub const F_USUAL_GROUP_CONTROL_REPRESENTATION: FieldId = FieldId("ControlRepresentation");

const GROUP_SLOTS_V22: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const PAGE_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_PAGE_GROUP,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&GROUPING_2_21_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Group",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "group",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    CHILD_ITEMS_WIDTH_FIELD,
];

const PAGE_DELTA_V8_5_1: &[DeltaField] = &[DeltaField {
    spec: FieldSpec {
        id: F_PAGE_SCROLL_ON_COMPRESS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
        min_profile: ProfileId::V8_5_1,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "ScrollOnCompress",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "scrollOnCompress",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    xml_anchor: OrderAnchor::AtEnd,
    edt_anchor: Some(OrderAnchor::AtEnd),
}];

pub const PAGE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormPage,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "22",
        arity: 1,
        slots: GROUP_SLOTS_V22,
    },
    fields: PAGE_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const PAGE_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: None,
    added_fields: PAGE_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

const USUAL_GROUP_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_USUAL_GROUP_GROUP,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&GROUPING_2_21_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Group",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "group",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USUAL_GROUP_REPRESENTATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&USUAL_GROUP_REPRESENTATION_2_21_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "Representation",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "representation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_USUAL_GROUP_CONTROL_REPRESENTATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Enum(&CONTROL_REPRESENTATION_ALL_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Absent,
        xml: XmlBinding {
            tag: "ControlRepresentation",
            namespace: Some(FORM_LOGFORM_NS),
            empty_style: XmlEmptyStyle::OmitWhenDefault,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "controlRepresentation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    CHILD_ITEMS_WIDTH_FIELD,
];

pub const USUAL_GROUP_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormUsualGroup,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "22",
        arity: 1,
        slots: GROUP_SLOTS_V22,
    },
    fields: USUAL_GROUP_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const USUAL_GROUP_DELTAS: &[ProfileDelta] = &[];

const DECORATION_SLOTS_V12: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const PICTURE_DECORATION_FIELDS_V8_3_27: &[FieldSpec] = &[FieldSpec {
    id: F_ITEM_TEXT_COLOR,
    property_id: None,
    since: crate::SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::Absent,
    xml: XmlBinding {
        tag: "TextColor",
        namespace: Some(FORM_LOGFORM_NS),
        empty_style: XmlEmptyStyle::OmitWhenDefault,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "textColor",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
}];

pub const PICTURE_DECORATION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FormPictureDecoration,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "12",
        arity: 1,
        slots: DECORATION_SLOTS_V12,
    },
    fields: PICTURE_DECORATION_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const PICTURE_DECORATION_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: None,
    added_fields: PICTURE_FIELD_EXTRA_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modern_bags_and_prefixes_require_the_measured_shape() {
        for (owner, kind, revision, len, old) in
            [("37", "4", "14", 26, "10"), ("12", "1", "8", 15, "4")]
        {
            assert_eq!(
                down_bag_revision(owner, kind, revision, len),
                Some((old, 2))
            );
            assert_eq!(down_bag_revision(owner, kind, revision, len - 1), None);
            assert_eq!(down_bag_revision(owner, kind, revision, len + 1), None);
        }
        assert_eq!(modern_item_prefix("34", 53, false), Some(1));
        assert_eq!(modern_item_prefix("34", 51, false), None);
        assert_eq!(modern_item_prefix("48", 60, true), Some(1));
        assert_eq!(modern_item_prefix("48", 59, true), None);
    }

    #[test]
    fn form_bag_revisions_are_exact_bijections() {
        for spec in FORM_BAG_REVISIONS {
            let down = down_bag_revision(
                spec.owner_v8_3_rev,
                spec.kind_code,
                spec.bag_v8_5_1_rev,
                spec.bag_v8_5_1_len(),
            );
            assert_eq!(
                down,
                Some((spec.bag_v8_3_rev, spec.appended_defaults.len())),
                "down lookup failed for {spec:?}"
            );
            let up = up_bag_revision(
                spec.owner_v8_3_rev,
                spec.kind_code,
                spec.bag_v8_3_rev,
                spec.bag_v8_3_len,
            );
            assert_eq!(
                up,
                Some((spec.bag_v8_5_1_rev, spec.appended_defaults)),
                "up lookup failed for {spec:?}"
            );
        }
    }

    #[test]
    fn canonical_uuid_requires_exact_hyphen_positions() {
        assert!(is_canonical_uuid(FORM_ITEM_CLASS_UUID));
        assert!(!is_canonical_uuid("0-1234567890123456789012345678901234"));
        assert!(!is_canonical_uuid("0202363778684a5f8576835a76e0c9ba----"));
    }

    #[test]
    fn form_item_revisions_are_exact_bijections() {
        for spec in FORM_ITEM_REVISIONS {
            assert_eq!(item_revision_from_8_5_1(spec.v8_5_1_rev), Some(*spec));
            assert_eq!(item_revision_from_8_3(spec.v8_3_rev), Some(*spec));
            assert_eq!(bag_base_slot(spec.v8_3_rev), spec.bag_base_slot);
        }
    }

    #[test]
    fn micro_schema_value_tables_match_single_source_value_maps() {
        let pairs = |map: &ValueMap| -> Vec<(&'static str, Option<&'static str>)> {
            map.entries.iter().map(|e| (e.brace, e.xml)).collect()
        };
        assert_eq!(
            FormRootChildItemsTitleLocationSchema::VALUES,
            pairs(&CHILD_ITEMS_TITLE_LOCATION_VALUES).as_slice()
        );
        assert_eq!(
            FormTableHierarchyPanelLocationSchema::VALUES,
            pairs(&HIERARCHY_PANEL_LOCATION_VALUES).as_slice()
        );
        assert_eq!(
            FormTableMarkRequiredCompleteSchema::VALUES,
            pairs(&TRI_STATE_VALUES).as_slice()
        );
    }
}

/// Types of the twelve logical root members from the paired 8.5 root writer.
/// Generated panel presence has already been checked by the physical schema.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootV85AppendedRole {
    ChildItemsTitleLocation,
    LocalizedText,
    Picture,
    Scalar,
}
impl FormRootV85TrailerSchema {
    pub fn appended_members(&self) -> impl Iterator<Item = (usize, FormRootV85AppendedRole)> + '_ {
        use FormRootV85AppendedRole::*;
        const ROLES: [FormRootV85AppendedRole; FormRootV85TrailerSchema::LOGICAL_MEMBERS] = {
            let mut roles = [
                LocalizedText,
                Picture,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
                Scalar,
            ];
            roles[FormRootChildItemsTitleLocationSchema::tail_slot()] = ChildItemsTitleLocation;
            roles
        };
        self.logical
            .iter()
            .zip(ROLES)
            .map(|(offset, role)| (self.appended_start + offset, role))
    }
}
