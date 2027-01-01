//! Isolated 8.3.27.2214 managed-form contrasts (tools/import_form_slots.py).
//! Coordinates describe the unshifted record. Consumers must first recognize
//! the layout and account for counted or conditional members.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Property {
    pub slot_access: Vec<Vec<usize>>,
    pub bag_key: Option<usize>,
    pub default_xml: Option<String>,
    #[serde(default)]
    pub control_wire: Vec<String>,
    #[serde(default)]
    pub wire_mappings: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub replacement: BTreeMap<String, Option<String>>,
}

impl Property {
    /// Single-code properties only. A missing optional bag has no child code.
    pub fn code(&self, xml: &str) -> Option<&str> {
        let [code] = self.wire_mappings.get(xml)?.as_slice() else {
            return None;
        };
        Some(code)
    }

    pub fn code_or_default(&self, xml: Option<&str>) -> Option<&str> {
        self.code(xml.or(self.default_xml.as_deref())?)
    }

    pub fn xml(&self, code: &str) -> Option<&str> {
        self.wire_mappings.iter().find_map(|(xml, codes)| {
            (matches!(codes.as_slice(), [value] if value == code)
                && self.default_xml.as_ref() != Some(xml)
                && !self.replacement.contains_key(xml))
            .then_some(xml.as_str())
        })
    }

    pub fn non_default(&self, value: &str) -> bool {
        self.default_xml.as_deref() != Some(value)
    }

    /// Address the whole appearance tuple, never just the colour-space flag.
    pub fn path(&self) -> Option<&[usize]> {
        if self.bag_key.is_some() {
            return None;
        }
        match self.slot_access.as_slice() {
            [path] => Some(path),
            [space, payload] => {
                let parent = space.strip_suffix(&[1])?;
                (payload.strip_suffix(&[2, 0])? == parent).then_some(parent)
            }
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct Oracle {
    build: String,
    controls: BTreeMap<String, BTreeMap<String, Property>>,
}

fn oracle() -> &'static Oracle {
    static TABLE: OnceLock<Oracle> = OnceLock::new();
    TABLE.get_or_init(|| {
        let data: Oracle =
            serde_json::from_str(include_str!("../data/form-oracle-slots-8.3.27.2214.json"))
                .expect("generated form slots");
        assert_eq!(data.build, "8.3.27.2214");
        data
    })
}

/// Native import normalizes deprecated spellings. A lost variant
/// (UsualGroup.Line) writes the same code as the control.
pub fn canonical<'a>(tag: &str, name: &str, xml: &'a str) -> &'a str {
    let Some(spec) = property(tag, name) else {
        return xml;
    };
    match spec.replacement.get(xml) {
        Some(replacement) => replacement
            .as_deref()
            .or(spec.default_xml.as_deref())
            .unwrap_or(xml),
        None => xml,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FooterBackColor,
    Title,
    ToolTip,
    HeaderFormat,
    Localized,
    Font,
    TitleFont,
    Color,
    Number,
    Code,
}

pub fn kind(name: &str) -> Kind {
    match name {
        "FooterBackColor" => Kind::FooterBackColor,
        "Title" => Kind::Title,
        "ToolTip" => Kind::ToolTip,
        "HeaderFormat" => Kind::HeaderFormat,
        "FooterText" | "WarningOnEdit" => Kind::Localized,
        "Font" | "FooterFont" => Kind::Font,
        "TitleFont" => Kind::TitleFont,
        "Width" | "Height" | "MinWidth" | "MaxWidth" | "MaxHeight" | "ImageScale"
        | "HeightInTableRows" => Kind::Number,
        _ if name.ends_with("Color") => Kind::Color,
        _ => Kind::Code,
    }
}

pub fn uses_nested_bar_codec(tag: &str, name: &str) -> bool {
    tag == "AutoCommandBar"
        && matches!(name, "Enabled" | "GroupVerticalAlign" | "Title" | "ToolTip")
}

/// Native service groups use nested language pairs even for the first
/// translation. Compact templates have separate, flat title slots.
pub fn uses_nested_service_text(tag: &str, fields: &[&str], path: &[usize]) -> bool {
    matches!(tag, "ContextMenu" | "AutoCommandBar")
        && matches!(path, [slot] if record_slot(tag, fields, *slot).is_some())
}

pub fn needs_layout_check(tag: &str) -> bool {
    tag.ends_with("Field") || tag == "Table"
}

pub fn property(tag: &str, name: &str) -> Option<&'static Property> {
    oracle().controls.get(tag)?.get(name)
}

/// Properties still constant in the base record templates. The original
/// codecs retain their typed values and layout-specific omission rules.
/// Only these properties may overlay a template or extend its XML output.
pub fn supplements(tag: &str) -> &'static [(&'static str, &'static Property)] {
    bindings(tag, false)
}

/// The writer already fills the common field header, even for fields whose
/// options have their own codec. Those header slots also participate in
/// readback, independently of the options codec's historical admission list.
pub fn reader_bindings(tag: &str) -> &'static [(&'static str, &'static Property)] {
    bindings(tag, true)
}

fn bindings(tag: &str, reader: bool) -> &'static [(&'static str, &'static Property)] {
    type Bindings = BTreeMap<&'static str, Vec<(&'static str, &'static Property)>>;
    static WRITER: OnceLock<Bindings> = OnceLock::new();
    static READER: OnceLock<Bindings> = OnceLock::new();
    let cache = if reader { &READER } else { &WRITER };
    cache
        .get_or_init(|| {
            let mut table = Bindings::new();
            for (control, properties) in &oracle().controls {
                for (name, spec) in properties {
                    if supplemental(control, name) || (reader && shared_property(control, name)) {
                        table.entry(control).or_default().push((name, spec));
                    }
                }
            }
            table
        })
        .get(tag)
        .map_or(&[], Vec::as_slice)
}

/// A local scalar or generated object declaration rules out an inherited
/// DynamicList. Type sets, opaque ids and unknown aliases cannot establish it.
pub fn plain_table_attribute(types: &[String]) -> bool {
    matches!(types, [ty] if ty.starts_with("xs:") || crate::parse_generated_metadata_owner(ty).is_some())
}

/// Typed XML properties outside the original template patchers.
fn additional_patch_property(tag: &str, name: &str) -> bool {
    if binding_path(tag, name).is_some() {
        return true;
    }
    matches!(
        (tag, name),
        ("ContextMenu", "Autofill")
            | ("ButtonGroup", "TitleTextColor")
            | ("Popup", "GroupHorizontalAlign" | "GroupVerticalAlign")
            | (
                "InputField",
                "AutoShowClearButtonMode"
                    | "AutoShowOpenButtonMode"
                    | "AutoCorrectionOnTextInput"
                    | "SpellCheckingOnTextInput"
                    | "AutoCapitalizationOnTextInput"
                    | "SpecialTextInputMode"
                    | "OnScreenKeyboardReturnKeyText"
                    | "AutofillHint",
            )
    )
}

/// Include the common header even when the typed reader already writes
/// the property. The overlay may skip an entire field inside a container.
pub fn overlay_property(tag: &str, name: &str, skipped: bool) -> bool {
    if additional_patch_property(tag, name) || (name == "FixingInTable" && tag != "ColumnGroup") {
        return true;
    }
    property(tag, name).is_some()
        && ((skipped && tag.ends_with("Field"))
            || supplemental(tag, name)
            || shared_property(tag, name)
            || (tag == "Table" && matches!(name, "RefreshRequest" | "AllowGettingCurrentRowURL"))
            || (tag.ends_with("Field")
                && matches!(
                    name,
                    "FooterText"
                        | "FooterPicture"
                        | "HeaderPicture"
                        | "FooterTextColor"
                        | "FooterFont"
                        | "FooterHorizontalAlign"
                        | "TitleBackColor"
                        | "TitleFont"
                        | "TitleTextColor"
                        | "WarningOnEdit"
                        | "WarningOnEditRepresentation"
                        | "SkipOnInput"
                )))
}

/// The field's binding owns the relative multiple-value paths.
pub const INPUT_DATA_PATH_SLOT: usize = 11;
pub const MULTIPLE_VALUE_MEMBER: usize = 9;
pub const MULTIPLE_VALUE_PICTURE_MEMBER: usize = 12;
pub const MULTIPLE_VALUE_PRESENT_MEMBER: usize = 15;

/// A menu's two-member marker must not be mistaken for a command bar's
/// alignment and autofill tuple at the same group position.
pub fn valid_service_payload(tag: &str, name: &str, values: &[&str]) -> bool {
    match (tag, name) {
        ("ContextMenu", "Autofill") => matches!(values, ["1", "0" | "1"]),
        _ => true,
    }
}

/// These bindings are measured by the typed readers, outside the scalar sweep.
pub fn binding_path(tag: &str, name: &str) -> Option<&'static [usize]> {
    match (tag, name) {
        ("ColumnGroup", "HeaderDataPath") => Some(&[20, 7]),
        ("PeriodField", "FooterDataPath") => Some(&[12]),
        ("InputField", "MultipleValueDataPath") => Some(&[39, 62, MULTIPLE_VALUE_MEMBER]),
        ("InputField", "MultipleValuePictureDataPath") => {
            Some(&[39, 62, MULTIPLE_VALUE_PICTURE_MEMBER])
        }
        ("InputField", "MultipleValuePresentDataPath") => {
            Some(&[39, 62, MULTIPLE_VALUE_PRESENT_MEMBER])
        }
        _ => None,
    }
}

/// A short template lacks these suffix properties. Revision 54 lacks
/// only the final one. Accept the XML omission value without assigning
/// any coordinates to the missing members.
pub fn absent_table_default(wrapper: &str, short: bool, name: &str, xml: &str) -> bool {
    let absent = if short {
        matches!(
            name,
            "RefreshRequest" | "OnMainServerUnavalableBehavior" | "MinWidth"
        )
    } else {
        wrapper == "54" && name == "OnMainServerUnavalableBehavior"
    };
    absent
        && property("Table", name).is_some_and(|spec| {
            !spec.non_default(xml)
                || (spec.wire_mappings.is_empty()
                    && matches!(spec.control_wire.as_slice(), [default] if default == xml))
        })
}

/// A UUID-valued style or picture, as opposed to a standard numeric
/// reference. The second result selects the extended appearance revision.
pub fn appearance_reference<'a>(fields: &[&'a str]) -> Option<(&'a str, bool)> {
    match fields {
        ["3", "3", reference]
        | ["7", "2", _, reference, ..]
        | ["4", "1", reference, _, _, _, _, "0", _] => Some((*reference, false)),
        ["4", "3", reference, "3"] | ["8", "2", _, reference, ..] => Some((*reference, true)),
        _ => None,
    }
}

pub fn configuration_uuid<'a>(fields: &[&'a str]) -> Option<&'a str> {
    let ["0", id] = fields else { return None };
    uuid::Uuid::parse_str(id)
        .ok()
        .filter(|id| !id.is_nil())
        .map(|_| *id)
}

pub const TITLE_FONT: &str = "TitleFont";
pub const TITLE_TEXT_COLOR: &str = "TitleTextColor";

/// The picture marker and reference occupy a single structured member.
pub fn picture_path(spec: &Property) -> Option<&[usize]> {
    let [marker, reference] = spec.slot_access.as_slice() else {
        return None;
    };
    let parent = marker.strip_suffix(&[1])?;
    (reference.strip_suffix(&[2])? == parent).then_some(parent)
}

/// Collections in a patch replace membership. Retained records still own
/// their individual properties, even under an explicitly supplied list.
pub mod patch_xml {
    pub const CHILDREN: &str = "ChildItems";
    pub const ID: &str = "id";
    pub const NAME: &str = "name";
    pub const EVENTS: &str = "Events";

    pub const COLUMN: &str = "Column";
    pub const COLUMNS: &str = "Columns";
    pub const TYPE: &str = "Type";
    pub const TABLE: &str = "Table";
    pub const PICTURE: &str = "Picture";
    pub const MASK: &str = "Mask";
    pub const VISIBLE: &str = "Visible";

    pub fn column_tag(kind: Option<&str>) -> &'static str {
        match kind {
            Some("LabelField") => "LabelField",
            Some("CheckBoxField") => "CheckBoxField",
            _ => "InputField",
        }
    }

    pub fn auxiliary(tag: &str) -> bool {
        matches!(tag, "ExtendedTooltip" | "ContextMenu" | "AutoCommandBar")
    }

    pub fn content(name: &str) -> bool {
        matches!(name, CHILDREN | COLUMNS | EVENTS)
    }

    /// These members have dedicated encoders outside the oracle overlay.
    pub fn table_member(name: &str, short: bool) -> bool {
        matches!(
            name,
            "DataPath"
                | "Title"
                | "Representation"
                | "CommandBarLocation"
                | "HeightInTableRows"
                | "SkipOnInput"
                | "DefaultItem"
                | "UseAlternationRowColor"
                | "RestoreCurrentRow"
                | "RowPictureDataPath"
                | "AllowGettingCurrentRowURL"
                | "InitialTreeView"
                | "RowSelectionMode"
                | "EnableStartDrag"
                | "EnableDrag"
                | "FileDragMode"
        ) || (!short
            && matches!(
                name,
                VISIBLE
                    | "ToolTipRepresentation"
                    | "RefreshRequest"
                    | "MinWidth"
                    | "OnMainServerUnavalableBehavior"
                    | "CurrentRowUse"
                    | "SearchOnInput"
                    | "InitialListView"
                    | "HorizontalScrollBar"
                    | "MultipleChoice"
            ))
    }

    pub fn table73_member(name: &str, bound: bool) -> bool {
        matches!(name, "Title" | "Representation")
            || (bound
                && matches!(
                    name,
                    "DataPath"
                        | "HeightInTableRows"
                        | "SkipOnInput"
                        | "RowSelectionMode"
                        | "EnableStartDrag"
                        | "EnableDrag"
                        | "FileDragMode"
                ))
    }

    /// Compact controls have their own writer. A property of a native
    /// control with the same XML tag does not establish a compact slot.
    pub fn template_member(tag: &str, fields: &[&str], name: &str) -> bool {
        let Some(&wrapper) = fields.first() else {
            return false;
        };
        let offset = usize::from(super::template_field_prefix(fields).is_some());
        let present = |slot: usize| {
            fields
                .get(slot + offset)
                .is_some_and(|v| !v.starts_with('"'))
        };
        let extended = fields.get(8).is_some_and(|v| v.starts_with('{'));
        match (wrapper, tag, name) {
            ("22", _, "Title") => present(7),
            ("22", _, "ToolTip") => extended,
            ("22", "ColumnGroup", "Group" | "ShowInHeader" | "FixingInTable") => {
                extended && fields.get(20).is_some_and(|v| v.starts_with("{5,"))
            }
            ("22", "UsualGroup", "Group" | "Representation" | "Behavior") if extended => {
                fields.get(20).is_some_and(|v| v.starts_with("{38,"))
            }
            ("22", "UsualGroup", "TitleTextColor" | "TitleFont") => extended && present(17),
            ("22", "AutoCommandBar", "Autofill" | "HorizontalAlign") => extended && present(20),
            ("22", "Pages", "Height") => extended && present(13),
            ("22", "Page", "ScrollOnCompress") => extended && present(11),
            ("22", "AutoCommandBar" | "Page" | "Pages", "Group") if extended => present(9),
            ("22", "AutoCommandBar" | "Page" | "Pages" | "UsualGroup", "ShowTitle") if extended => {
                present(10)
            }
            ("22", _, "Group") => !extended && present(8),
            ("22", _, "ShowTitle") => !extended && present(9),
            ("34", _, "Title" | "Type" | "CommandName" | "DataPath") => present(9),
            ("34", _, "Representation") => present(10),
            ("34", _, "DefaultButton") => present(11),
            ("34", _, "ShowTitle" | "SkipOnInput") => present(29),
            ("34", _, "LocationInCommandBar") => present(49),
            ("48", _, "Title") => present(9),
            ("48", "InputField" | "TextDocumentField", "TitleLocation") => present(7),
            ("48", "InputField" | "TextDocumentField", "DataPath") => present(11),
            ("48", "TextDocumentField", "Width" | "Height") => present(23),
            (
                "48",
                "InputField",
                "Width"
                | "Height"
                | "AutoMaxWidth"
                | "AutoMaxHeight"
                | "MaxWidth"
                | "MaxHeight"
                | "HorizontalStretch"
                | "VerticalStretch"
                | "PasswordMode"
                | "MultiLine"
                | "Wrap"
                | "TextEdit"
                | "DropListButton"
                | "ClearButton"
                | "OpenButton"
                | "CreateButton"
                | "ChoiceButton"
                | "ChoiceListButton"
                | "SpinButton"
                | "ListChoiceMode"
                | "QuickChoice"
                | "ChooseType"
                | "AutoMarkIncomplete"
                | "MarkRequiredComplete"
                | "ChoiceButtonRepresentation",
            ) => input_options_slot(fields).is_some(),
            ("48", "InputField", "AutoEditMode") => present(20),
            ("48", _, _) => super::overlay_property(tag, name, false),
            ("12", "PictureDecoration", "Title" | PICTURE) => present(9),
            ("6", _, "AdditionSource") => present(19),
            ("6", _, "Title") => present(8),
            _ => false,
        }
    }

    pub fn input_options_slot(fields: &[&str]) -> Option<usize> {
        let base = 39 + usize::from(super::template_field_prefix(fields).is_some());
        let slot = base + usize::from(*fields.get(base)? == "1");
        fields.get(slot)?.starts_with("{38,").then_some(slot)
    }

    pub fn input_options(options: &[&str]) -> bool {
        matches!(options.len(), 51 | 53 | 54) && options.first() == Some(&"38")
    }

    pub fn root_member(name: &str) -> bool {
        match name {
            "Attributes" | "Parameters" | "Commands" | "CommandInterface" | "ReportResult"
            | "DetailsData" | "CommandSet" | "AutoCommandBar" | CHILDREN | "Events" => true,
            "Scale"
            | "Enabled"
            | "ChildItemsWidth"
            | "ChildrenAlign"
            | "VerticalSpacing"
            | "HorizontalSpacing"
            | "CollapseItemsByImportanceVariant" => false,
            _ => super::property("Form", name).is_some(),
        }
    }

    pub fn collection(tag: &str) -> bool {
        matches!(
            tag,
            "ChildItems" | "Attributes" | "Commands" | "Parameters" | "Columns"
        )
    }

    pub fn section(index: usize) -> Option<&'static str> {
        ["Attributes", "Parameters", "Commands", "CommandInterface"]
            .get(index)
            .copied()
    }
}

/// Readback owns an independent list of the members an XML property
/// may change. Structured appearances own the complete value tuple.
pub fn patch_paths(tag: &str, name: &str) -> Vec<&'static [usize]> {
    if let Some(path) = binding_path(tag, name) {
        return vec![path];
    }
    match (tag, name) {
        ("LabelField", "Border") => return vec![&[39, 14, 3]],
        ("PictureField", "Border") => return vec![&[39, 13, 3]],
        ("LabelDecoration", "Border") => return vec![&[18, 8, 3]],
        ("PictureDecoration", "Border") => return vec![&[18, 7, 3]],
        ("Button", "CommandName") => return vec![&[BUTTON_COMMAND_SLOT]],
        ("Button", "DataPath") => return vec![&[BUTTON_DATA_PATH_SLOT]],
        (tag, "DataPath") if tag.ends_with("Field") => return vec![&[INPUT_DATA_PATH_SLOT]],
        ("InputField", "AutoEditMode") => return patch_paths(tag, EDIT_MODE),
        _ => {}
    }
    let Some(spec) = property(tag, name) else {
        return Vec::new();
    };
    if let Some(path) = spec.path().or_else(|| picture_path(spec)) {
        return vec![path];
    }
    spec.slot_access.iter().map(Vec::as_slice).collect()
}

pub fn activates_editor(old: &[&str], new: &[&str], paths: &[&[usize]]) -> bool {
    old == ["0"]
        && is_multiple_values_tuple(new)
        && paths.iter().any(|path| {
            matches!(
                *path,
                [MULTIPLE_VALUE_MEMBER
                    | MULTIPLE_VALUE_PICTURE_MEMBER
                    | MULTIPLE_VALUE_PRESENT_MEMBER]
            )
        })
}

pub fn numeric_group(fields: &[&str]) -> bool {
    matches!(fields.first(), Some(&"22"))
        && fields
            .get(8)
            .is_some_and(|v| matches!(*v, "0" | "1" | "2" | "3" | "4"))
        && fields.get(5).is_some_and(|v| !v.starts_with('{'))
}

/// The compact writers append pairs of event strings. Neither a truncated
/// property frame nor a longer unknown revision is an event suffix.
pub fn template_layout(tag: &str, fields: &[&str]) -> bool {
    let events = |start: usize| {
        fields.get(start..).is_some_and(|tail| {
            tail.len().is_multiple_of(2) && tail.iter().all(|v| v.starts_with('"'))
        })
    };
    match fields.first().copied() {
        // The table writer separately validates the counted bag or the
        // complete 73 child, bound or extended template before any edit.
        Some("54" | "55" | "73") => tag == "Table",
        Some("22") => {
            numeric_group(fields)
                || (fields.get(8).is_some_and(|v| v.starts_with('{'))
                    && (template_group_options(tag, fields).is_some()
                        || (matches!(tag, "Page" | "ContextMenu" | "AutoCommandBar")
                            && events(12))))
        }
        Some("34") => tag == "Button" && (events(10) || events(40) || events(59)),
        Some("6") => tag.ends_with("Addition") && events(20),
        Some("12") => tag == "PictureDecoration" && events(10),
        Some("48") => match tag {
            "InputField" => {
                if let Some(slot) = patch_xml::input_options_slot(fields) {
                    events(slot + 1)
                        || (template_field_prefix(fields).is_some() && fields.len() == 75)
                } else {
                    // The retained editor and embedded-menu layouts carry
                    // two additional mode flags or a menu after the header.
                    template_field_prefix(fields).is_none()
                        && (events(10) || events(25) || events(27) || events(43))
                }
            }
            "CheckBoxField" => events(11) || events(26) || events(44),
            "LabelField" => events(10) || events(25) || events(43),
            "TextDocumentField" => events(43),
            _ => false,
        },
        _ => false,
    }
}

/// Compact records have their own grammar. In particular a compact group
/// with many children is still compact, irrespective of its total length.
pub fn native_candidate(wrapper: &str, fields: &[&str]) -> bool {
    match wrapper {
        "37" | "31" | "5" | "35" => true,
        "12" => fields.len() >= 36,
        "22" => {
            let offset = usize::from(fields.get(5).is_some_and(|v| v.starts_with('{')));
            if numeric_group(fields) {
                return false;
            }
            let kind = fields.get(5 + offset).copied();
            let Some(options) = fields.get(20 + offset) else {
                return fields.len() > 12;
            };
            let marker = options
                .strip_prefix('{')
                .and_then(|v| v.split_once(','))
                .map(|(v, _)| v.trim());
            // The paired extended group templates and retained typed
            // column-group template have distinct option revisions.
            match (kind, marker) {
                (Some("5"), Some("38"))
                | (Some("9"), Some("1"))
                | (Some("2"), Some("5"))
                | (Some("4"), Some("4")) => false,
                (Some("3"), Some("4")) => {
                    let end = fields
                        .get(21 + offset)
                        .and_then(|v| v.parse::<usize>().ok())
                        .and_then(|count| count.checked_mul(2)?.checked_add(22 + offset));
                    !end.is_some_and(|start| {
                        fields
                            .get(start..)
                            .is_some_and(|tail| tail.iter().all(|v| v.starts_with('"')))
                    })
                }
                _ => true,
            }
        }
        _ => false,
    }
}

/// The compact writers' group options have different revisions from the
/// native sweep. The retained extended usual group has a shorter option tail.
pub fn template_group_options(tag: &str, fields: &[&str]) -> Option<usize> {
    if fields.first().copied()? != "22" || !fields.get(8)?.starts_with('{') {
        return None;
    }
    matches!(
        tag,
        "UsualGroup" | "AutoCommandBar" | "ColumnGroup" | "Pages" | "Page"
    )
    .then_some(20)
    .filter(|slot| fields.get(*slot).is_some())
}

pub fn template_group_revision(tag: &str, options: &[&str]) -> bool {
    matches!(
        (tag, options.first().copied(), options.len()),
        ("UsualGroup", Some("38"), 42 | 49)
            | ("ColumnGroup", Some("5"), 16)
            | ("AutoCommandBar", Some("1"), 4)
            | ("Pages" | "Page", Some("4"), 6)
    )
}

pub fn template_field_prefix(fields: &[&str]) -> Option<usize> {
    (*fields.first()? == "48" && fields.get(5)?.starts_with('{')).then_some(5)
}

pub fn native_bar_options(options: &[&str]) -> bool {
    matches!(options, ["0", "0" | "1" | "2" | "3", "0" | "1"])
}

/// The reader also recognizes some shorter revisions. Only the measured
/// revision can use the complete set of oracle coordinates.
pub fn measured_revision(tag: &str, options: &[&str]) -> bool {
    let revision = match tag {
        "UsualGroup" => "29",
        "Page" => "18",
        "Pages" | "PictureDecoration" => "4",
        _ => return true,
    };
    options.first().copied() == Some(revision)
}

/// Group paths in the matrix assume an empty list and (except for service
/// groups) an extended tooltip. Only the suffix moves when either varies.
fn group_slot(tag: &str, fields: &[&str], index: usize) -> Option<usize> {
    let pairs = fields.get(21)?.parse::<usize>().ok()?.checked_mul(2)?;
    let tail = 22usize.checked_add(pairs)?;
    let tooltip = match *fields.get(tail..)?.get(2)? {
        "0" => 0,
        "1" => 1,
        _ => return None,
    };
    if fields.len() != tail + 7 + tooltip {
        return None;
    }
    let service = matches!(tag, "ContextMenu" | "AutoCommandBar");
    let slot = match index {
        0..=21 => index,
        22..=24 => index + pairs,
        _ => index + pairs + tooltip - usize::from(!service),
    };
    (slot < fields.len()).then_some(slot)
}

pub const GROUP_NAME_SLOT: usize = 6;
pub const GROUP_OPTIONS_SLOT: usize = 20;
pub const COMPACT_GROUP_COUNT_SLOT: usize = 10;
pub fn compact_group_property(slot: usize) -> Option<&'static str> {
    match slot {
        7 => Some("Title"),
        8 => Some("Group"),
        9 => Some("ShowTitle"),
        _ => None,
    }
}
pub const BUTTON_COMMAND_SLOT: usize = 8;
pub const BUTTON_DATA_PATH_SLOT: usize = 9;

pub fn overlay_slot(tag: &str, fields: &[&str], name: &str, index: usize) -> Option<usize> {
    let wrapper = fields.first()?.trim();
    match (wrapper, tag, name) {
        // Only the header positions already used by the extended template
        // writer are established for 48. Its options are a different revision.
        ("48", "InputField", "EditMode" | "SkipOnInput" | "AutoCellHeight")
        | ("48", "InputField" | "TextDocumentField", "ReadOnly")
        | ("48", "InputField" | "LabelField" | "CheckBoxField", "ShowInHeader")
            if fields.len() > 20 =>
        {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            index
                .checked_add(offset)
                .filter(|slot| *slot < fields.len())
        }
        // The compact service template stores its title as flat synonyms.
        // A braced tooltip is present only on the 12-member variant.
        ("22", "ContextMenu" | "AutoCommandBar", "Title" | "ToolTip")
            if matches!(fields.len(), 11 | 12)
                && fields.get(6)?.trim().starts_with('"')
                && fields.get(index)?.trim().starts_with('{') =>
        {
            Some(index)
        }
        ("22", _, _) if numeric_group(fields) => None,
        ("22", "ButtonGroup", "TitleTextColor") => {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            (fields.len() >= 29 + offset).then_some(index + offset)
        }
        ("22", _, _) => group_slot(tag, fields, index),
        _ => record_slot(tag, fields, index),
    }
}

pub const EDIT_MODE: &str = "EditMode";

fn shared_property(tag: &str, name: &str) -> bool {
    if tag == "Popup" {
        return matches!(name, "GroupHorizontalAlign" | "GroupVerticalAlign");
    }
    if !tag.ends_with("Field") {
        return false;
    }
    match name {
        EDIT_MODE
        | "HeaderHorizontalAlign"
        | "ShowInHeader"
        | "ShowInFooter"
        | "AutoCellHeight"
        | "CellHyperlink"
        | "FixingInTable"
        | "HorizontalAlign"
        | "TitleHeight"
        | "ReadOnly"
        | "Enabled"
        | "Visible"
        | "DefaultItem"
        | "VerticalAlign"
        | "GroupHorizontalAlign"
        | "GroupVerticalAlign"
        | "ToolTipRepresentation" => true,
        "SkipOnInput"
        | "FooterHorizontalAlign"
        | "FooterText"
        | "FooterTextColor"
        | "FooterFont"
        | "TitleBackColor"
        | "WarningOnEdit"
        | "WarningOnEditRepresentation" => {
            matches!(
                tag,
                "ChartField"
                    | "DendrogramField"
                    | "GanttChartField"
                    | "ProgressBarField"
                    | "TrackBarField"
            )
        }
        "TitleTextColor" => tag == "DendrogramField",
        "TitleFont" => matches!(
            tag,
            "DendrogramField"
                | "GanttChartField"
                | "GeographicalSchemaField"
                | "PDFDocumentField"
                | "PlannerField"
        ),
        "Font" => matches!(tag, "CalendarField" | "CheckBoxField"),
        "EnableDrag" => tag == "PlannerField",
        _ => false,
    }
}

fn supplemental(tag: &str, name: &str) -> bool {
    match name {
        "MinWidth" => tag != "ProgressBarField",
        "OnMainServerUnavalableBehavior" | "PlacementArea" | "FooterBackColor" => true,
        _ => match tag {
            "InputField" => matches!(
                name,
                "MultipleValuesTextColor"
                    | "MultipleValuePictureSize"
                    | "MultipleValuePictureShape"
            ),
            "PlannerField" => matches!(
                name,
                "HorizontalStretch"
                    | "VerticalStretch"
                    | "TimeScaleItemHyperlink"
                    | "DimensionItemHyperlink"
                    | "WrappedTimeScaleHeaderHyperlink"
            ),
            "CalendarField" => matches!(name, "MaxWidth" | "BorderColor"),
            "TrackBarField" => matches!(name, "MaxHeight" | "BorderColor"),
            "TextDocumentField" => name == "TextColor",
            "FormattedDocumentField" => name == "MaxWidth",
            "PictureField" => matches!(name, "EnableStartDrag" | "ImageScale"),
            "SpreadSheetDocumentField" => name == "BlackAndWhiteView",
            "ColumnGroup" => name == "HeaderFormat",
            "ContextMenu" | "AutoCommandBar" => matches!(
                name,
                "EnableContentChange"
                    | "Enabled"
                    | "ReadOnly"
                    | "Visible"
                    | "Title"
                    | "TitleFont"
                    | "TitleTextColor"
                    | "ToolTip"
                    | "ToolTipRepresentation"
                    | "Width"
                    | "Height"
                    | "HorizontalStretch"
                    | "VerticalStretch"
                    | "GroupHorizontalAlign"
                    | "GroupVerticalAlign"
            ),
            "SearchControlAddition" | "SearchStringAddition" | "ViewStatusAddition" => {
                name.ends_with("Color")
                    || name.ends_with("Font")
                    || name == "GroupVerticalAlign"
                    || (tag != "SearchStringAddition"
                        && matches!(name, "MaxWidth" | "GroupHorizontalAlign"))
                    || (tag == "SearchControlAddition" && name == "HorizontalStretch")
                    || (tag == "ViewStatusAddition" && name == "Width")
            }
            _ => false,
        },
    }
}

/// A functional-option prefix shifts the long button's type and its suffix together.
pub fn long_button_offset(tag: &str, wrapper: &str, len: usize) -> Option<usize> {
    match (tag, wrapper, len) {
        ("Button", "31", 52) => Some(0),
        ("Button", "31", 53) => Some(1),
        _ => None,
    }
}

/// Resolve only the record families covered by the sweep. The table tail
/// follows both the bag and the column pairs. Service groups have no tooltip
/// record, unlike ordinary groups. Their suffix follows the child pairs.
pub fn record_slot(tag: &str, fields: &[&str], index: usize) -> Option<usize> {
    let len = fields.len();
    let wrapper = fields.first()?.trim();
    let after_children = |count: usize, base: usize| {
        let extra = fields
            .get(count)?
            .trim()
            .parse::<usize>()
            .ok()?
            .checked_mul(2)?;
        (base.checked_add(extra)? == len).then_some(if index > count { extra } else { 0 })
    };
    let offset = match (wrapper, tag) {
        ("37", field) if field.ends_with("Field") => {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            let size = len.checked_sub(offset)?;
            let extra_service = match field {
                "PDFDocumentField" => fields.get(57 + offset)?.trim() == "1",
                "GanttChartField" => fields.get(58 + offset)?.trim() == "1",
                _ => false,
            };
            if size != 59 + usize::from(extra_service) {
                return None;
            }
            offset
        }
        ("31", "Button") => long_button_offset(tag, wrapper, len)?,
        ("12", "LabelDecoration" | "PictureDecoration") if matches!(len, 36 | 37) => len - 36,
        ("55", "Table") if len >= 99 && index < 54 => 0,
        ("55", "Table") if index >= 62 => len.checked_sub(99)?,
        ("22", "Popup") if index > 21 => after_children(21, 30)?,
        ("22", "ContextMenu" | "AutoCommandBar") => after_children(21, 29)?,
        ("22", "ColumnGroup" | "ButtonGroup" | "Popup") if index == 20 => {
            usize::from(fields.get(5)?.trim().starts_with('{'))
        }
        ("5", addition) if addition.ends_with("Addition") => after_children(20, 24)?,
        _ => return None,
    };
    index.checked_add(offset).filter(|slot| *slot < len)
}

pub fn is_multiple_values_tuple(values: &[&str]) -> bool {
    values.len() == 20 && values.first().map(|field| field.trim()) == Some("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplemental_properties_have_reversible_scalar_codes_or_typed_slots() {
        let mut errors = Vec::new();
        let mut bindings = 0;
        for tag in oracle().controls.keys() {
            for &(name, spec) in supplements(tag) {
                bindings += 1;
                if spec.path().is_none() {
                    errors.push(format!("{tag}.{name} unresolved {:?}", spec.slot_access));
                }
                match kind(name) {
                    Kind::Number if spec.control_wire.len() != 1 => {
                        errors.push(format!("{tag}.{name} missing numerical control"));
                    }
                    Kind::Code => {
                        if spec.wire_mappings.is_empty() {
                            errors.push(format!("{tag}.{name} missing codes"));
                        }
                        for xml in spec.wire_mappings.keys() {
                            let expected = canonical(tag, name, xml);
                            let expected = spec.non_default(expected).then_some(expected);
                            let code = spec.code(xml);
                            if code.is_none() || code.and_then(|value| spec.xml(value)) != expected
                            {
                                errors.push(format!(
                                    "{tag}.{name}={xml} code {code:?} expected {expected:?}"
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        // 146 reported constants, except the unisolated header path and
        // two typed command-bar settings. Two additions also need alignment.
        assert_eq!(bindings, 145);
    }
}
