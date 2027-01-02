//! Bidirectional 8.5 managed-form fact rules shared by XML 2.21 and 2.22.
//!
//! Shared between forward export (`ibcmd-form-writer::xml_2_21_writer`: 8.5.1
//! body -> XML 2.21) and reverse compilation (`ibcmd-form-writer::load_8_5_1`:
//! XML 2.21 -> 8.5.1 facts), eliminating hand-duplicated forward/reverse rule
//! tables and keeping both directions guaranteed symmetric.

use crate::form::{
    self as form_schema, FormRootChildItemsTitleLocationSchema,
    FormTableHierarchyPanelLocationSchema, FormTableMarkRequiredCompleteSchema,
};
use crate::{EnumEntry, ValueMap};

/// Property containers of managed form XML. Embedded values (DCS,
/// spreadsheets, localized strings, etc.) have separate vocabularies.
pub fn is_property_container(tag: &str) -> bool {
    has_item_or_command_facts(tag)
        || is_form_collection(tag)
        || matches!(
            tag,
            "AdditionSource" | "Attribute" | "Column" | "Parameter" | "CommandInterface"
        )
}

/// The collection entries of the managed-form container table. In particular,
/// the different control kinds in one layout share a single sequence.
pub fn is_form_collection(tag: &str) -> bool {
    requires_child_identity(tag)
        || matches!(
            tag,
            "CommandSet"
                | "Attributes"
                | "Columns"
                | "AdditionalColumns"
                | "Parameters"
                | "Events"
                | "NavigationPanel"
        )
}

pub fn has_item_or_command_facts(tag: &str) -> bool {
    form_schema::is_form_child_item_xml_tag(tag) || matches!(tag, "Command" | "ExtendedTooltip")
}

pub fn requires_child_identity(tag: &str) -> bool {
    matches!(tag, "ChildItems" | "Commands")
}

/// The subset of 8.5 source XML the compact marker-50 records can retain
/// when services are omitted. A compact table has child pairs, but compact
/// fields and decorations have no slot for an explicit menu or tooltip.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompactFormElement {
    Root,
    RootBar,
    Container,
    Named,
    ServiceOwner,
    Scalar,
    Event,
    TypeName,
}

impl CompactFormElement {
    pub fn child(parent: &str, tag: &str) -> Option<Self> {
        Some(match (parent, tag) {
            ("Form", "AutoCommandBar") => Self::RootBar,
            ("Form", "Attributes" | "Commands" | "Parameters" | "Events" | "ChildItems")
            | ("Attribute", "Type")
            | ("Table", "ChildItems") => Self::Container,
            (_, "ChildItems") if form_schema::form_group_code_from_tag(parent).is_some() => {
                Self::Container
            }
            ("Attributes", "Attribute")
            | (
                "Table",
                "ContextMenu"
                | "AutoCommandBar"
                | "SearchStringAddition"
                | "ViewStatusAddition"
                | "SearchControlAddition",
            ) => Self::Named,
            ("Type", "v8:Type") => Self::TypeName,
            ("Events", "Event") => Self::Event,
            ("Form" | "InputField", "ReadOnly" | "Width" | "Height")
            | ("Button", "DefaultButton")
            | ("LabelField" | "CheckBoxField", "ShowInHeader")
            | ("UsualGroup", "Behavior")
            | ("Page", "ScrollOnCompress") => Self::Scalar,
            ("ChildItems", item) if form_schema::is_form_layout_creatable_item_tag(item) => {
                if matches!(item, "Button" | "Table" | "PictureDecoration")
                    || FORM_FIELD_TAGS.contains(&item)
                {
                    Self::ServiceOwner
                } else {
                    Self::Named
                }
            }
            _ => return None,
        })
    }

    pub const fn required_attributes(self) -> &'static [&'static str] {
        match self {
            Self::Root => &["version"],
            Self::Event => &["name"],
            Self::RootBar | Self::Named | Self::ServiceOwner => &["id", "name"],
            Self::Container | Self::Scalar | Self::TypeName => &[],
        }
    }
}

/// ChildItems is heterogeneous. Its ordering table only lists insertion
/// anchors. Property owners also accept the deltas taken by the fact rules.
pub fn admits_property(tag: &str, property: &str) -> bool {
    if tag == "ChildItems" {
        return form_schema::is_form_child_item_xml_tag(property);
    }
    crate::form_xml_order::child_order(tag).is_some_and(|order| order.contains(&property))
        || stored_property(tag, property)
        || FACT_RULES
            .iter()
            .any(|rule| rule.element == property && rule.tags.contains(&tag))
        || FACT_OBJECT_RULES
            .iter()
            .any(|rule| rule.element == property && rule.tags.contains(&tag))
}

/// The 8.5.4.2072 and 8.5.4.2145 form oracles contain properties outside
/// the 2.21 insertion order. Admit those written by the common record or
/// its kind-specific payload. PeriodField has its own restricted schema.
fn stored_property(tag: &str, property: &str) -> bool {
    if (matches!(tag, "ContextMenu" | "AutoCommandBar")
        && matches!(property, "Shortcut" | "UserVisible"))
        || (matches!(
            tag,
            "ViewStatusAddition" | "SearchControlAddition" | "SearchStringAddition"
        ) && property == "UserVisible")
    {
        return true;
    }
    if tag == "CalendarField"
        && matches!(
            property,
            "BeginOfRepresentationPeriod" | "EndOfRepresentationPeriod"
        )
    {
        return true;
    }
    if property == "Table" && FORM_FIELD_TAGS.contains(&tag) {
        return true;
    }
    if tag != "PeriodField"
        && FORM_FIELD_TAGS.contains(&tag)
        && matches!(
            property,
            "AutoCellHeight"
                | "CellHyperlink"
                | "ContextMenu"
                | "DataPath"
                | "DefaultItem"
                | "Enabled"
                | "Events"
                | "ExtendedTooltip"
                | "FixingInTable"
                | "FooterDataPath"
                | "FooterFont"
                | "FooterHorizontalAlign"
                | "FooterPicture"
                | "FooterText"
                | "FooterTextColor"
                | "GroupHorizontalAlign"
                | "GroupVerticalAlign"
                | "HeaderHorizontalAlign"
                | "HeaderPicture"
                | "HorizontalAlign"
                | "ReadOnly"
                | "Shortcut"
                | "ShowInFooter"
                | "ShowInHeader"
                | "SkipOnInput"
                | "Title"
                | "TitleBackColor"
                | "TitleFont"
                | "TitleHeight"
                | "TitleLocation"
                | "TitleTextColor"
                | "ToolTip"
                | "UserVisible"
                | "VerticalAlign"
                | "Visible"
                | "WarningOnEditRepresentation"
        )
    {
        return true;
    }
    matches!(
        (tag, property),
        ("Form", "ReadOnly")
            | ("Button" | "ColumnGroup", "Shortcut")
            // The tooltip shares the label decoration's revision 5 payload.
            | ("ExtendedTooltip", "Border")
            | ("PictureDecoration", "UserVisible")
            | (
                "ButtonGroup" | "CommandBar",
                "Shortcut" | "TitleFont" | "TitleTextColor" | "UserVisible"
            )
            | ("ButtonGroup" | "Popup", "Height")
            | ("Pages", "CurrentRowUse" | "Shortcut" | "TitleTextColor")
            | (
                "Popup",
                "GroupHorizontalAlign" | "GroupVerticalAlign" | "Shortcut"
            )
            | (
                "SearchControlAddition" | "ViewStatusAddition",
                "GroupHorizontalAlign" | "ToolTip" | "Visible"
            )
            | ("SearchStringAddition" | "ViewStatusAddition", "ChildItems")
            | ("ViewStatusAddition", "HorizontalStretch" | "Title" | "Border")
            | (
                "CalendarField"
                    | "FormattedDocumentField"
                    | "GeographicalSchemaField"
                    | "GraphicalSchemaField"
                    | "HTMLDocumentField"
                    | "PictureField"
                    | "SpreadSheetDocumentField"
                    | "TextDocumentField",
                "WarningOnEdit"
            )
            | ("ChartField", "ToolTipRepresentation")
            | (
                "GeographicalSchemaField" | "PlannerField" | "PDFDocumentField",
                "EditMode"
            )
            | (
                "InputField",
                "AllowMultipleValuesDuplicates"
                    | "AutoCapitalizationOnTextInput"
                    | "AutofillHint"
                    | "MultipleValuePictureDataPath"
                    | "MultipleValuesBackColor"
                    | "MultipleValuesFont"
                    | "MultipleValuesHyperlink"
                    | "OnScreenKeyboardReturnKeyText"
            )
            | ("CheckBoxField", "BorderColor" | "Font" | "TextColor")
            | ("RadioButtonField", "BackColor" | "BorderColor")
            | (
                "CalendarField",
                "CalendarNavigation"
                    | "EnableDrag"
                    | "EnableStartDrag"
                    | "Font"
                    | "HorizontalStretch"
                    | "MaxHeight"
                    | "SelectionMode"
                    | "VerticalStretch"
            )
            | (
                "PlannerField",
                "EnableDrag"
                    | "EnableStartDrag"
                    | "Height"
                    | "HorizontalStretch"
                    | "VerticalStretch"
                    | "Width"
            )
            | (
                "ProgressBarField",
                "BorderColor" | "Height" | "MaxHeight" | "MinValue" | "MinWidth"
            )
            | (
                "ProgressBarField" | "TrackBarField",
                "Orientation" | "VerticalStretch"
            )
            | ("TrackBarField", "AutoMaxHeight" | "MaxWidth")
            | (
                "FormattedDocumentField",
                "MaxHeight" | "Output" | "TextColor"
            )
            | (
                "TextDocumentField" | "GeographicalSchemaField" | "PDFDocumentField",
                "BorderColor" | "Output"
            )
            | ("PDFDocumentField", "CommandSet" | "ViewStatusLocation")
            | (
                "GanttChartField",
                "IntervalsSelectionMode"
                    | "ShowHorizontalLinesFlag"
                    | "ShowVerticalLinesFlag"
                    | "TableLocation"
                    | "ValuesSelectionMode"
            )
            | (
                "DendrogramField" | "GeographicalSchemaField",
                "Height" | "Width"
            )
            | (
                "DendrogramField"
                    | "GeographicalSchemaField"
                    | "GraphicalSchemaField"
                    | "PDFDocumentField",
                "HorizontalStretch" | "VerticalStretch"
            )
            | (
                "DendrogramField"
                    | "GanttChartField"
                    | "GeographicalSchemaField"
                    | "GraphicalSchemaField"
                    | "PDFDocumentField",
                "AutoMaxHeight" | "AutoMaxWidth" | "MaxHeight" | "MaxWidth"
            )
    )
}

/// All managed-form field XML tags served by the rev-37 / rev-48 field record.
pub const FORM_FIELD_TAGS: &[&str] = &[
    "InputField",
    "LabelField",
    "CheckBoxField",
    "PictureField",
    "RadioButtonField",
    "SpreadSheetDocumentField",
    "TextDocumentField",
    "FormattedDocumentField",
    "HTMLDocumentField",
    "CalendarField",
    "GraphicalSchemaField",
    "GeographicalSchemaField",
    "ProgressBarField",
    "TrackBarField",
    "ChartField",
    "DendrogramField",
    "GanttChartField",
    "PlannerField",
    "PeriodField",
    "PDFDocumentField",
];

/// The type of the enumeration value an 8.5 table keeps in member 58 when it
/// shows a settings composer's user settings (`ComplexSettingsViewMode`).
pub const COMPLEX_SETTINGS_VIEW_MODE_TYPE_UUID: &str = "2eb62aaa-e6c1-48b6-a047-435354d5ae82";

/// Defaults observed on a field's directly bound table with a table handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceTableDefaults {
    Empty,
    PicturePath,
    RowFilterAndPicturePath,
}

impl ServiceTableDefaults {
    pub fn for_handler(binding: Option<&str>) -> Self {
        use crate::builtin_types::{GANTT_CHART_TYPE_UUID, builtin_type_id};

        match binding {
            Some("v8:ValueTable") => Self::RowFilterAndPicturePath,
            Some("v8:ValueTree" | "v8:ValueListType") => Self::PicturePath,
            Some(ty) if builtin_type_id(ty) == Some(GANTT_CHART_TYPE_UUID) => Self::PicturePath,
            _ => Self::Empty,
        }
    }
}

/// Revision 73 stores the location in the table head and visibility in
/// two tail members. An omitted visibility is set only on field services.
pub struct TableCommandBar {
    pub location: Option<&'static str>,
    pub set: bool,
    pub value: &'static str,
}

impl TableCommandBar {
    pub const SET_SLOT: usize = 11;
    pub const VALUE_SLOT: usize = 12;

    pub fn shown_xml(&self) -> Option<&'static str> {
        let pair = format!("{}|{}", u8::from(self.set), self.value);
        form_schema::TABLE_SHOW_COMMAND_BAR_VALUES
            .from_brace(&pair)?
            .xml
    }

    pub fn from_xml(
        parent: Option<&str>,
        location: Option<&str>,
        shown: Option<&str>,
    ) -> Result<Self, String> {
        let location = match location {
            None | Some("Auto") => None,
            Some("None") => Some("None"),
            Some("Top") => Some("Top"),
            Some("Bottom") => Some("Bottom"),
            Some(other) => return Err(format!("CommandBarLocation {other} has no 8.5 code")),
        };
        let (location, value) = match shown {
            Some("false") => (Some("None"), "0"),
            Some("true") if location == Some("Bottom") => (location, "1"),
            Some("true") => (Some("Top"), "1"),
            Some("auto") => (None, "2"),
            None => match location {
                Some("None") => (location, "0"),
                Some(_) => (location, "1"),
                None => (None, "2"),
            },
            Some(other) => return Err(format!("ShowCommandBar {other} has no 8.5 code")),
        };
        Ok(Self {
            location,
            set: shown.is_some() || parent.is_some_and(|tag| FORM_FIELD_TAGS.contains(&tag)),
            value,
        })
    }
}

/// Whether `tag` is a `CheckBoxField` (8.5.1 has no `Auto` check box).
pub fn is_checkbox_field_tag(tag: &str) -> bool {
    tag == "CheckBoxField"
}

/// Whether `tag` stores `EditMode` in record slot 26 (`ProgressBarField`,
/// `TrackBarField`, `ChartField`).
pub fn is_bar_like_edit_mode_field_tag(tag: &str) -> bool {
    matches!(tag, "ProgressBarField" | "TrackBarField" | "ChartField")
}

/// Where an 8.5.1-appended or remapped form member lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactSource {
    /// A member the root trailer appends.
    Root(usize),
    /// A member an item record appends, under the 8.5 record revision.
    Item(&'static str, usize),
    /// A member an item's property bag appends, under the 8.5 bag revision.
    Bag(&'static str, usize),
    /// Any member of an item's 8.5 property bag, where 8.5 kept a member but
    /// changed what its codes spell.
    BagMember(&'static str, usize),
    /// A member a form command appends.
    Command(usize),
    /// Two members an item record appends, read together as `a|b`.
    ItemPair(&'static str, usize, usize),
    /// A member 8.5 kept in the item record (past the optional prefix), where
    /// the 8.3.27 reader skips the item kind.
    ItemMember(&'static str, usize),
}

/// What an appended member holds when it is not a scalar code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactObject {
    /// The typed empty string has a distinct negative item id.
    EmptyItemReference,
    /// One quoted string. The empty key is omitted.
    StringKey,
    /// A colour tuple; the unset `{3,4,{0}}` writes nothing.
    Color,
    /// A picture tuple; the empty `{4,0,{0},...}` writes nothing.
    Picture,
    /// A localized string; the empty `{1,0}` writes nothing.
    Localized,
}

/// A property whose appended member is a colour, picture or localized string.
#[derive(Debug, Clone, Copy)]
pub struct FactObjectRule {
    pub tags: &'static [&'static str],
    pub source: FactSource,
    pub element: &'static str,
    pub object: FactObject,
}

/// Every object-valued 8.5.1 fact rule (total function over the 8.5.1 corpus).
pub const FACT_OBJECT_RULES: &[FactObjectRule] = &[
    FactObjectRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 11),
        element: "CollapsedRepresentationItem",
        object: FactObject::EmptyItemReference,
    },
    FactObjectRule {
        tags: &["Table"],
        source: FactSource::Item("73", 4),
        element: "IconSaveColorsKey",
        object: FactObject::StringKey,
    },
    FactObjectRule {
        tags: &["Table"],
        source: FactSource::Item("73", 5),
        element: "ShapeSaveColorsKey",
        object: FactObject::StringKey,
    },
    FactObjectRule {
        tags: &["Form"],
        source: FactSource::Root(1),
        element: "CreateButtonsGroupPicture",
        object: FactObject::Picture,
    },
    FactObjectRule {
        tags: &["Button"],
        source: FactSource::Item("34", 1),
        element: "BackPicture",
        object: FactObject::Picture,
    },
    FactObjectRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 3),
        element: "BackPicture",
        object: FactObject::Picture,
    },
    FactObjectRule {
        tags: &["Form"],
        source: FactSource::Root(0),
        element: "CreateButtonsGroupTitle",
        object: FactObject::Localized,
    },
    FactObjectRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 0),
        element: "DropListHint",
        object: FactObject::Localized,
    },
    FactObjectRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 1),
        element: "Picture",
        object: FactObject::Picture,
    },
    FactObjectRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 2),
        element: "ChoiceButtonTitle",
        object: FactObject::Localized,
    },
    FactObjectRule {
        tags: &["PictureDecoration"],
        source: FactSource::Bag("6", 1),
        element: "PictureColor",
        object: FactObject::Color,
    },
    FactObjectRule {
        tags: &["PictureField"],
        source: FactSource::Bag("12", 1),
        element: "PictureColor",
        object: FactObject::Color,
    },
];

/// How `load_8_5_1` (XML 2.21 -> 8.5.1 facts + 8.3.27 XML) handles a scalar
/// [`FactRule`] in the reverse direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactLoadBehavior {
    /// Take the element from XML 2.21, map via `rule.values_for(tag)`, and
    /// store into the `FactSource` slot (no 8.3.27 projection needed).
    Take,
    /// Same as `Take`, plus reject when compiling into the 8.3 layout if present.
    TakeDisallowV83,
    /// Validate the scalar and retain it in both the XML projection and the bag.
    Keep,
    /// Peek the element, map via `rule.values_for(tag)` into the `FactSource`
    /// slot, and keep the element in 8.3.27 XML only when its value is in this list.
    KeepOnly(&'static [&'static str]),
    /// On 8.5.1.1621 and 8.5.4.2145 an absent BWA value stores 2 in the
    /// tail. The corresponding old member has its own import default.
    TableFlag {
        when_absent: bool,
        legacy_default: bool,
    },
    /// Handled by a custom multi-slot / cross-field hook in `load_8_5_1`.
    Custom,
}

/// One scalar/pair property mapped bidirectionally between an 8.5.1 stored
/// member and XML 2.21.
#[derive(Debug, Clone, Copy)]
pub struct FactRule {
    pub tags: &'static [&'static str],
    pub source: FactSource,
    pub element: &'static str,
    pub replaces: &'static [&'static str],
    pub values: &'static ValueMap,
    pub load: FactLoadBehavior,
}

impl FactRule {
    pub fn is_period_companion(&self) -> bool {
        matches!(self.element, "AutoWidthInTable" | "CellMark")
    }

    /// Original paired-corpus entries. The isolated sweeps extend this domain.
    pub fn values_for(&self, tag: &str) -> &'static [EnumEntry] {
        // Additional classes are bound by the versioned form slot oracle.
        match self.element {
            "WidthInCard" if tag != "InputField" => &self.values.entries[..2],
            "CellHyperlinkRepresentation" if !matches!(tag, "InputField" | "LabelField") => {
                &self.values.entries[..2]
            }
            _ => self.values.entries,
        }
    }
}

// Non-default values measured against the paired 8.5.1 form records in
// corpus-form-observed-scalars and corpus-form-bound-scalars. Unknown
// wire codes and unknown spellings must fail in both directions.
static SAVE_COLORS: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("ForUser"),
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("ByKeyForUser"),
        edt: None,
    },
    EnumEntry {
        brace: "3",
        xml: Some("DontUse"),
        edt: None,
    },
]);

static POINTER_TYPE: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Regular"),
        edt: None,
    },
]);

static CELL_MARK: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("ShapeUnderTextOval"),
        edt: Some("ShapeUnderTextOval"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("IconCircle"),
        edt: Some("IconCircle"),
    },
]);

static TIME_CHOICE: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "10",
        xml: Some("Interval60Minutes"),
        edt: Some("Interval60Minutes"),
    },
]);

static TUMBLER: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "1",
        xml: Some("Text"),
        edt: Some("Text"),
    },
]);

static BACKGROUND_SHOW: ValueMap = ValueMap::new(&[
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
        xml: Some("ShowAndIncreaseSize"),
        edt: Some("ShowAndIncreaseSize"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("ShowAndDontIncreaseSize"),
        edt: Some("ShowAndDontIncreaseSize"),
    },
]);

static RADIO_ALIGN: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "3",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "0",
        xml: Some("Left"),
        edt: Some("Left"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Center"),
        edt: Some("Center"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Right"),
        edt: Some("Right"),
    },
]);

static CELL_ACTIONS_BUTTON: ValueMap = ValueMap::new(&[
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
]);

static MOBILE_TABLE: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("Cards"),
        edt: Some("Cards"),
    },
]);

pub const WIDTH_IN_CARD: FactRule = FactRule {
    tags: FORM_FIELD_TAGS,
    source: FactSource::Item("48", 8),
    element: "WidthInCard",
    replaces: &[],
    values: &form_schema::WIDTH_IN_CARD_VALUES,
    load: FactLoadBehavior::Take,
};

pub const CELL_HYPERLINK_REPRESENTATION: FactRule = FactRule {
    tags: FORM_FIELD_TAGS,
    source: FactSource::Item("48", 13),
    element: "CellHyperlinkRepresentation",
    replaces: &[],
    values: &form_schema::CELL_HYPERLINK_REPRESENTATION_VALUES,
    load: FactLoadBehavior::Take,
};

/// Table record member shared by the fact writer and the raw tail codec.
pub const TABLE_SAVE_COLORS: FactRule = FactRule {
    tags: &["Table"],
    source: FactSource::Item("73", 3),
    element: "SaveColors",
    replaces: &[],
    values: &SAVE_COLORS,
    load: FactLoadBehavior::TakeDisallowV83,
};

/// Complete declarative table of scalar/pair 8.5.1 <-> XML 2.21 fact rules.
pub const FACT_RULES: &[FactRule] = &[
    TABLE_SAVE_COLORS,
    FactRule {
        tags: &["SpreadSheetDocumentField"],
        source: FactSource::BagMember("15", 27),
        element: "PointerType",
        replaces: &[],
        values: &POINTER_TYPE,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    // Form root: appended trailer members.
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(4),
        element: "WindowOpeningMode",
        replaces: &[],
        values: &form_schema::WINDOW_OPENING_MODE_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(5),
        element: "WindowViewMode",
        replaces: &[],
        values: &form_schema::WINDOW_VIEW_MODE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(6),
        element: "ShowCommandBar",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(7),
        element: "Group",
        replaces: &[],
        values: &form_schema::GROUPING_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &[FormRootChildItemsTitleLocationSchema::FORM_XML_NAME],
        source: FactSource::Root(FormRootChildItemsTitleLocationSchema::tail_slot()),
        element: FormRootChildItemsTitleLocationSchema::XML_NAME,
        replaces: &[],
        values: &form_schema::CHILD_ITEMS_TITLE_LOCATION_VALUES,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(10),
        element: "ShowTitle",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["false"]),
    },
    FactRule {
        tags: &["Button"],
        source: FactSource::Item("34", 0),
        element: "ShowAsCard",
        replaces: &[],
        values: &form_schema::BOOL_TRUE_ONLY_VALUES,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["CheckBoxField"],
        source: FactSource::Bag("13", 1),
        element: "HorizontalStretch",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["CheckBoxField"],
        source: FactSource::Bag("13", 0),
        element: "TumblerRepresentation",
        replaces: &[],
        values: &TUMBLER,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 1),
        element: "CellMark",
        replaces: &[],
        values: &CELL_MARK,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 4),
        element: "TimeChoiceMode",
        replaces: &[],
        values: &TIME_CHOICE,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["LabelField"],
        source: FactSource::BagMember("12", 11),
        element: "PasswordMode",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        // 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145 use the same member
        // for explicit false and true on labels in both layouts.
        load: FactLoadBehavior::Keep,
    },
    FactRule {
        tags: &["PictureDecoration"],
        source: FactSource::Bag("6", 0),
        element: "BackgroundShowMode",
        replaces: &[],
        values: &BACKGROUND_SHOW,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["PictureField"],
        source: FactSource::Bag("12", 0),
        element: "BackgroundShowMode",
        replaces: &[],
        values: &BACKGROUND_SHOW,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["RadioButtonField"],
        source: FactSource::ItemMember("48", 23),
        element: "HorizontalAlign",
        replaces: &[],
        values: &RADIO_ALIGN,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["SpreadSheetDocumentField"],
        source: FactSource::Bag("15", 0),
        element: "CellActionsButtonViewMode",
        replaces: &[],
        values: &CELL_ACTIONS_BUTTON,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 16),
        element: "MobileDeviceTableType",
        replaces: &[],
        values: &MOBILE_TABLE,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    // Fields: members the `48` record appends.
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 0),
        element: "MarkRequiredComplete",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 2),
        element: "AutoEditMode",
        replaces: &[],
        values: &form_schema::AUTO_EDIT_MODE_VALUES,
        load: FactLoadBehavior::Custom,
    },
    WIDTH_IN_CARD,
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 12),
        element: "AutoWidthInTable",
        replaces: &[],
        values: &form_schema::AUTO_WIDTH_IN_TABLE_VALUES,
        load: FactLoadBehavior::Take,
    },
    CELL_HYPERLINK_REPRESENTATION,
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 14),
        element: "CellHyperlinkDisplayVariant",
        replaces: &[],
        values: &form_schema::CELL_HYPERLINK_DISPLAY_VARIANT_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 3),
        element: "TextSize",
        replaces: &[],
        values: &form_schema::TEXT_SIZE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["LabelField"],
        source: FactSource::Bag("12", 0),
        element: "UseCopy",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["CheckBoxField"],
        source: FactSource::BagMember("13", 12),
        element: "CheckBoxType",
        replaces: &[],
        values: &form_schema::CHECK_BOX_TYPE_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["RadioButtonField"],
        source: FactSource::Bag("11", 2),
        element: "HorizontalStretch",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["ProgressBarField", "TrackBarField", "ChartField"],
        source: FactSource::ItemMember("48", 26),
        element: "EditMode",
        replaces: &[],
        values: &form_schema::FIELD_EDIT_MODE_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: FORM_FIELD_TAGS,
        source: FactSource::Item("48", 7),
        element: "ShowTitleInCard",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Button"],
        source: FactSource::ItemMember("34", 51),
        element: "OnMainServerUnavalableBehavior",
        replaces: &[],
        values: &form_schema::ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["RadioButtonField"],
        source: FactSource::Bag("11", 1),
        element: "Orientation",
        replaces: &[],
        values: &form_schema::RADIO_ORIENTATION_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item(
            FormTableHierarchyPanelLocationSchema::REVISION,
            FormTableHierarchyPanelLocationSchema::tail_slot(),
        ),
        element: FormTableHierarchyPanelLocationSchema::XML_NAME,
        replaces: &[],
        values: &form_schema::HIERARCHY_PANEL_LOCATION_VALUES,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    FactRule {
        tags: &[FormTableMarkRequiredCompleteSchema::TABLE_XML_NAME],
        source: FactSource::Item(
            FormTableMarkRequiredCompleteSchema::REVISION,
            FormTableMarkRequiredCompleteSchema::tail_slot(),
        ),
        element: FormTableMarkRequiredCompleteSchema::XML_NAME,
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::TakeDisallowV83,
    },
    // Tables: members the `73` record appends.
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 0),
        element: "HorizontalLinesBWA",
        replaces: &["HorizontalLines"],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::TableFlag {
            when_absent: true,
            legacy_default: true,
        },
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 1),
        element: "VerticalLinesBWA",
        replaces: &["VerticalLines"],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::TableFlag {
            when_absent: false,
            legacy_default: true,
        },
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 6),
        element: "InitialRowActivation",
        replaces: &[],
        values: &form_schema::INITIAL_ROW_ACTIVATION_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 9),
        element: "RowActionsShowType",
        replaces: &[],
        values: &form_schema::ROW_ACTIONS_SHOW_TYPE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 10),
        element: "UseAlternationRowColorBWA",
        replaces: &["UseAlternationRowColor"],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::TableFlag {
            when_absent: true,
            legacy_default: false,
        },
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::ItemPair("73", TableCommandBar::SET_SLOT, TableCommandBar::VALUE_SLOT),
        element: "ShowCommandBar",
        replaces: &[],
        values: &form_schema::TABLE_SHOW_COMMAND_BAR_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 17),
        element: "RowSelectionMode",
        replaces: &[],
        values: &form_schema::ROW_SELECTION_MODE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["Row"]),
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 18),
        element: "AutoMaxCardHeight",
        replaces: &[],
        values: &form_schema::AUTO_MAX_CARD_HEIGHT_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 23),
        element: "CellHyperlinksRepresentation",
        replaces: &[],
        values: &form_schema::CELL_HYPERLINKS_REPRESENTATION_VALUES,
        load: FactLoadBehavior::Take,
    },
    // Buttons: members the `34` record appends.
    FactRule {
        tags: &["Button"],
        source: crate::form_v85_slots::BUTTON_IMPORTANCE,
        element: "ButtonImportance",
        replaces: &[],
        values: &form_schema::BUTTON_IMPORTANCE_VALUES,
        load: FactLoadBehavior::Take,
    },
    // Groups: members their property bags append.
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 0),
        element: "ShowAsCard",
        replaces: &[],
        values: &form_schema::BOOL_TRUE_ONLY_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::BagMember("38", 11),
        element: "ControlRepresentation",
        replaces: &[],
        values: &form_schema::CONTROL_REPRESENTATION_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 2),
        element: "Hyperlink",
        replaces: &[],
        values: &form_schema::BOOL_TRUE_ONLY_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 6),
        element: "Representation",
        replaces: &[],
        values: &form_schema::USUAL_GROUP_REPRESENTATION_2_21_VALUES,
        load: FactLoadBehavior::KeepOnly(&["None", "StrongSeparation", "NormalSeparation"]),
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 7),
        element: "Group",
        replaces: &[],
        values: &form_schema::GROUPING_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 9),
        element: "ScrollOnCompress",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 12),
        element: "ShowTitle",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["false"]),
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 0),
        element: "Group",
        replaces: &[],
        values: &form_schema::GROUPING_2_21_VALUES,
        load: FactLoadBehavior::Custom,
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 1),
        element: "ScrollOnCompress",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["true"]),
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 3),
        element: "ShowTitle",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["false"]),
    },
    FactRule {
        tags: &["ColumnGroup"],
        source: FactSource::Bag("5", 2),
        element: "ShowTitleInCard",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["ColumnGroup"],
        source: FactSource::Bag("5", 3),
        element: "ShowTitle",
        replaces: &[],
        values: &form_schema::TRI_STATE_VALUES,
        load: FactLoadBehavior::KeepOnly(&["false"]),
    },
    FactRule {
        tags: &["CommandBar"],
        source: FactSource::Bag("2", 0),
        element: "AppearanceMode",
        replaces: &[],
        values: &form_schema::COMMAND_BAR_APPEARANCE_MODE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Popup"],
        source: FactSource::Bag("8", 0),
        element: "Importance",
        replaces: &[],
        values: &form_schema::BUTTON_IMPORTANCE_VALUES,
        load: FactLoadBehavior::Take,
    },
    // Form commands: members the `11` record appends.
    FactRule {
        tags: &["Command"],
        source: FactSource::Command(0),
        element: "ActionPurpose",
        replaces: &[],
        values: &form_schema::ACTION_PURPOSE_VALUES,
        load: FactLoadBehavior::Take,
    },
    FactRule {
        tags: &["Command"],
        source: FactSource::Command(1),
        element: "SelectedRowsUse",
        replaces: &[],
        values: &form_schema::SELECTED_ROWS_USE_VALUES,
        load: FactLoadBehavior::Take,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::is_canonical_uuid;

    #[test]
    fn v85_fact_rules_are_well_formed() {
        assert!(is_canonical_uuid(COMPLEX_SETTINGS_VIEW_MODE_TYPE_UUID));
        assert_eq!(FACT_OBJECT_RULES.len(), 12);
        assert_eq!(FACT_RULES.len(), 61);
        let mut projections = std::collections::BTreeSet::new();
        for rule in FACT_RULES {
            for tag in rule.tags {
                assert!(
                    projections.insert((tag, rule.element)),
                    "duplicate {tag} {}",
                    rule.element
                );
                let values = rule.values_for(tag);
                for (i, value) in values.iter().enumerate() {
                    assert!(
                        values[..i].iter().all(|entry| entry.brace != value.brace),
                        "repeated code on {tag} {}",
                        rule.element
                    );
                }
            }
        }
        assert_eq!(WIDTH_IN_CARD.values_for("InputField").len(), 3);
        assert_eq!(WIDTH_IN_CARD.values_for("LabelField").len(), 2);
        assert_eq!(
            CELL_HYPERLINK_REPRESENTATION.values_for("InputField").len(),
            3
        );
        assert_eq!(
            CELL_HYPERLINK_REPRESENTATION.values_for("LabelField").len(),
            3
        );
        assert_eq!(
            CELL_HYPERLINK_REPRESENTATION
                .values_for("CheckBoxField")
                .len(),
            2
        );
    }
}
