//! The 2.21 writer pass for platform 8.5 forms: what the members 8.5 appends
//! say, applied to the XML the 8.3.27 codec wrote for the down-converted body
//! (see `layout_8_5_1`).
//!
//! Every rule below is a total function over the 8.5.1.1150 BSP native tree
//! (`F:/ibcmd/lab/v85/tools/factfind.py`): for every attributable item of the
//! named kinds the member reads the listed code exactly when the platform
//! writes the listed element value. A code a rule does not list refuses the
//! form instead of writing a guessed spelling.

use anyhow::{Result, anyhow, bail};
use ibcmd_form_schema::{
    FormRootChildItemsTitleLocationSchema, FormTableHierarchyPanelLocationSchema,
    FormTableMarkRequiredCompleteSchema,
};
pub use ibcmd_xml::{XmlEditElement as XmlElement, XmlEdits};

use ibcmd_form_body::layout_8_5_1::{
    FormFactsV8_5_1, FormItemFactsV8_5_1, Node, group_event_name_8_5_1,
};

/// The base form of an adopted form: a document of its own, written and passed
/// by its own facts before the form's writer encloses it
/// (`form_extension::form_adoption`), so no rule of the form's own pass reaches
/// what is under it. Its items number the same ids as the form's (fixture
/// `v85_extension/adopted_form_events`).
const BASE_FORM: &str = "BaseForm";

/// Applies queued edits using the XML 2.21 managed-form child order table.
pub fn finish_xml_2_21_edits(edits: XmlEdits<'_>) -> Result<String> {
    edits
        .finish_with_order(|parent| {
            super::xml_2_21_order::child_order(parent)
                .map(|base| ibcmd_format_schema::form::complete_xml_2_21_child_order(parent, base))
        })
        .map_err(Into::into)
}

/// Where an appended member lives.
#[derive(Debug, Clone, Copy)]
enum FactSource {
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

/// What an appended member holds, when it is not a scalar code.
#[derive(Debug, Clone, Copy)]
enum FactObject {
    /// A colour tuple; the unset `{3,4,{0}}` writes nothing.
    Color,
    /// A picture tuple; the empty `{4,0,{0},...}` writes nothing.
    Picture,
    /// A localized string; the empty `{1,0}` writes nothing.
    Localized,
}

/// A property whose appended member is a colour, picture or localized string.
struct FactObjectRule {
    tags: &'static [&'static str],
    source: FactSource,
    element: &'static str,
    object: FactObject,
}

/// Every one a total function over the 8.5.1.1150 BSP native tree, like the
/// scalar rules: the unset spelling on every item without the element, and a
/// readable value on every item with it.
const FACT_OBJECT_RULES: &[FactObjectRule] = &[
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

fn fact_object_xml(
    object: FactObject,
    element: &str,
    node: &Node,
    object_refs: &std::collections::BTreeMap<String, String>,
    payload: &mut Option<(String, Vec<u8>)>,
) -> Result<Option<String>> {
    let text = node.to_text();
    Ok(match object {
        FactObject::Color => {
            if text == "{3,4,{0}}" {
                return Ok(None);
            }
            let value = ibcmd_form_body::form_body::parse_form_control_color(&text, object_refs)
                .ok_or_else(|| anyhow!("<{element}>: unreadable 8.5 colour {text}"))?;
            Some(format!("<{element}>{value}</{element}>\r\n"))
        }
        FactObject::Picture => {
            if text.starts_with("{4,0,{0},") {
                return Ok(None);
            }
            if let Some((reference, load_transparent)) =
                ibcmd_form_body::form_body::parse_form_child_item_picture_value(&text, object_refs)
            {
                return Ok(Some(
                    ibcmd_form_body::form_body::format_form_picture_element(
                        element,
                        Some(&reference),
                        None,
                        load_transparent,
                        None,
                        0,
                    ),
                ));
            }
            // An inline picture: the element names the file the platform
            // writes beside the form (`Items/<item>/<element>.<ext>`).
            let (file_name, load_transparent, transparent_pixel, content) =
                ibcmd_form_body::form_body::parse_form_embedded_picture_payload(&text, element)
                    .ok_or_else(|| anyhow!("<{element}>: unreadable 8.5 picture {text}"))?;
            let xml = ibcmd_form_body::form_body::format_form_picture_element(
                element,
                None,
                Some(&file_name),
                load_transparent,
                transparent_pixel,
                0,
            );
            *payload = Some((file_name, content));
            Some(xml)
        }
        FactObject::Localized => {
            if text == "{1,0}" {
                return Ok(None);
            }
            let values = ibcmd_form_body::form_body::parse_form_localized_strings(&text);
            if values.is_empty() {
                bail!("<{element}>: unreadable 8.5 localized string {text}");
            }
            Some(ibcmd_form_body::form_body::format_form_localized_section(
                element, &values, 0,
            ))
        }
    })
}

/// One property the 2.21 writer reads from an appended member: its element,
/// the elements of the 2.20 reading it supersedes, and its full value table
/// (`None` writes no element).
pub(super) struct FactRule {
    tags: &'static [&'static str],
    source: FactSource,
    element: &'static str,
    replaces: &'static [&'static str],
    values: &'static ibcmd_format_schema::ValueMap,
}

pub const FIELD_TAGS: &[&str] = &[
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
    "PlannerField",
    ibcmd_form_schema::FormPeriodFieldSchema::XML_TAG,
    "PDFDocumentField",
];

impl FactRule {
    pub(super) fn values_for(&self, tag: &str) -> &'static [ibcmd_format_schema::EnumEntry] {
        // Only the named classes have measurements for the final code in these tables.
        match self.element {
            "WidthInCard" if tag != "InputField" => &self.values.entries[..2],
            "CellHyperlinkRepresentation" if !matches!(tag, "InputField" | "LabelField") => {
                &self.values.entries[..2]
            }
            _ => self.values.entries,
        }
    }
}

pub(super) const WIDTH_IN_CARD: FactRule = FactRule {
    tags: FIELD_TAGS,
    source: FactSource::Item("48", 8),
    element: "WidthInCard",
    replaces: &[],
    values: &ibcmd_format_schema::form::WIDTH_IN_CARD_VALUES,
};

pub(super) const CELL_HYPERLINK_REPRESENTATION: FactRule = FactRule {
    tags: FIELD_TAGS,
    source: FactSource::Item("48", 13),
    element: "CellHyperlinkRepresentation",
    replaces: &[],
    values: &ibcmd_format_schema::form::CELL_HYPERLINK_REPRESENTATION_VALUES,
};

const FACT_RULES: &[FactRule] = &[
    // Form root: appended trailer members. The 8.3.27 root slot of
    // `WindowOpeningMode` cannot tell an explicit `DontBlock` from an unset
    // mode, and 2.21 spells the owner-window lock `LockOwner`.
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(4),
        element: "WindowOpeningMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::WINDOW_OPENING_MODE_2_21_VALUES,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(5),
        element: "WindowViewMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::WINDOW_VIEW_MODE_VALUES,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(6),
        element: "ShowCommandBar",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(7),
        element: "Group",
        replaces: &[],
        values: &ibcmd_format_schema::form::GROUPING_2_21_VALUES,
    },
    FactRule {
        tags: &[FormRootChildItemsTitleLocationSchema::FORM_XML_NAME],
        source: FactSource::Root(FormRootChildItemsTitleLocationSchema::tail_slot()),
        element: FormRootChildItemsTitleLocationSchema::XML_NAME,
        replaces: &[],
        values: &ibcmd_format_schema::form::CHILD_ITEMS_TITLE_LOCATION_VALUES,
    },
    FactRule {
        tags: &["Form"],
        source: FactSource::Root(10),
        element: "ShowTitle",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // Fields: members the `48` record appends.
    FactRule {
        tags: FIELD_TAGS,
        source: FactSource::Item("48", 0),
        element: "MarkRequiredComplete",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: FIELD_TAGS,
        source: FactSource::Item("48", 2),
        element: "AutoEditMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::AUTO_EDIT_MODE_VALUES,
    },
    WIDTH_IN_CARD,
    FactRule {
        tags: FIELD_TAGS,
        source: FactSource::Item("48", 12),
        element: "AutoWidthInTable",
        replaces: &[],
        values: &ibcmd_format_schema::form::AUTO_WIDTH_IN_TABLE_VALUES,
    },
    // In the 8.5.1.1529 DontShow probes only member 13 changes.
    CELL_HYPERLINK_REPRESENTATION,
    FactRule {
        tags: FIELD_TAGS,
        source: FactSource::Item("48", 14),
        element: "CellHyperlinkDisplayVariant",
        replaces: &[],
        values: &ibcmd_format_schema::form::CELL_HYPERLINK_DISPLAY_VARIANT_VALUES,
    },
    FactRule {
        tags: &["InputField"],
        source: FactSource::Bag("38", 3),
        element: "TextSize",
        replaces: &[],
        values: &ibcmd_format_schema::form::TEXT_SIZE_VALUES,
    },
    FactRule {
        tags: &["LabelField"],
        source: FactSource::Bag("12", 0),
        element: "UseCopy",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // 8.5 has no `Auto` check box: the kind member reads `0` where 8.3.27
    // needed its set flag, and every BSP check box with a `0` writes nothing.
    FactRule {
        tags: &["CheckBoxField"],
        source: FactSource::BagMember("13", 12),
        element: "CheckBoxType",
        replaces: &[],
        values: &ibcmd_format_schema::form::CHECK_BOX_TYPE_2_21_VALUES,
    },
    FactRule {
        tags: &["RadioButtonField"],
        source: FactSource::Bag("11", 2),
        element: "HorizontalStretch",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // The 8.3.27 reader reads `EditMode` for every field kind but these; the
    // member is the same on every 8.5 BSP field of any kind (0 `Directly`, 1
    // unset, 2 `EnterOnInput`): 22 bars, 2 track bars, 1 chart.
    FactRule {
        tags: &["ProgressBarField", "TrackBarField", "ChartField"],
        source: FactSource::ItemMember("48", 26),
        element: "EditMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::FIELD_EDIT_MODE_VALUES,
    },
    // Field member 7: `0` on the one BSP check box written `false`, `1` on
    // the one input field written `true`, `2` on the 8 145 others.
    FactRule {
        tags: FIELD_TAGS,
        source: FactSource::Item("48", 7),
        element: "ShowTitleInCard",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // The last member of the 8.3.27 button record: `2` on the one BSP button
    // written `DontChangeBehavior`; `0` and `1` on the others, which write
    // nothing.
    FactRule {
        tags: &["Button"],
        source: FactSource::ItemMember("34", 51),
        element: "OnMainServerUnavalableBehavior",
        replaces: &[],
        values: &ibcmd_format_schema::form::ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_2_21_VALUES,
    },
    FactRule {
        tags: &["RadioButtonField"],
        source: FactSource::Bag("11", 1),
        element: "Orientation",
        replaces: &[],
        values: &ibcmd_format_schema::form::RADIO_ORIENTATION_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item(
            FormTableHierarchyPanelLocationSchema::REVISION,
            FormTableHierarchyPanelLocationSchema::tail_slot(),
        ),
        element: FormTableHierarchyPanelLocationSchema::XML_NAME,
        replaces: &[],
        values: &ibcmd_format_schema::form::HIERARCHY_PANEL_LOCATION_VALUES,
    },
    FactRule {
        tags: &[FormTableMarkRequiredCompleteSchema::TABLE_XML_NAME],
        source: FactSource::Item(
            FormTableMarkRequiredCompleteSchema::REVISION,
            FormTableMarkRequiredCompleteSchema::tail_slot(),
        ),
        element: FormTableMarkRequiredCompleteSchema::XML_NAME,
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // Tables: members the `73` record appends. The line and alternation
    // flags moved: 2.21 names them `...BWA` and reads them here, while the
    // 8.3.27 slots stay zero.
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 0),
        element: "HorizontalLinesBWA",
        replaces: &["HorizontalLines"],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 1),
        element: "VerticalLinesBWA",
        replaces: &["VerticalLines"],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 6),
        element: "InitialRowActivation",
        replaces: &[],
        values: &ibcmd_format_schema::form::INITIAL_ROW_ACTIVATION_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 9),
        element: "RowActionsShowType",
        replaces: &[],
        values: &ibcmd_format_schema::form::ROW_ACTIONS_SHOW_TYPE_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 10),
        element: "UseAlternationRowColorBWA",
        replaces: &["UseAlternationRowColor"],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    // Member 11 says whether the table sets its own command bar visibility,
    // member 12 which (`2` is `auto`); unset writes nothing whatever 12 holds.
    FactRule {
        tags: &["Table"],
        source: FactSource::ItemPair("73", 11, 12),
        element: "ShowCommandBar",
        replaces: &[],
        values: &ibcmd_format_schema::form::TABLE_SHOW_COMMAND_BAR_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 17),
        element: "RowSelectionMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::ROW_SELECTION_MODE_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 18),
        element: "AutoMaxCardHeight",
        replaces: &[],
        values: &ibcmd_format_schema::form::AUTO_MAX_CARD_HEIGHT_VALUES,
    },
    FactRule {
        tags: &["Table"],
        source: FactSource::Item("73", 23),
        element: "CellHyperlinksRepresentation",
        replaces: &[],
        values: &ibcmd_format_schema::form::CELL_HYPERLINKS_REPRESENTATION_VALUES,
    },
    // Buttons: members the `34` record appends.
    FactRule {
        tags: &["Button"],
        source: FactSource::Item("34", 5),
        element: "ButtonImportance",
        replaces: &[],
        values: &ibcmd_format_schema::form::BUTTON_IMPORTANCE_VALUES,
    },
    // Groups: members their property bags append. `Group`, `Representation`
    // and `ShowTitle` moved here; the 8.3.27 slots cannot spell the new
    // `AutoScreenTypeSensitive`/`WeakSeparation` or an explicit `true`.
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 0),
        element: "ShowAsCard",
        replaces: &[],
        values: &ibcmd_format_schema::form::BOOL_TRUE_ONLY_VALUES,
    },
    // 8.3.27 spelled code `1` of this member `Picture`; every BSP group that
    // carries it writes `Button` under 2.21.
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::BagMember("38", 11),
        element: "ControlRepresentation",
        replaces: &[],
        values: &ibcmd_format_schema::form::CONTROL_REPRESENTATION_2_21_VALUES,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 2),
        element: "Hyperlink",
        replaces: &[],
        values: &ibcmd_format_schema::form::BOOL_TRUE_ONLY_VALUES,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 6),
        element: "Representation",
        replaces: &[],
        values: &ibcmd_format_schema::form::USUAL_GROUP_REPRESENTATION_2_21_VALUES,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 7),
        element: "Group",
        replaces: &[],
        values: &ibcmd_format_schema::form::GROUPING_2_21_VALUES,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 9),
        element: "ScrollOnCompress",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["UsualGroup"],
        source: FactSource::Bag("38", 12),
        element: "ShowTitle",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 0),
        element: "Group",
        replaces: &[],
        values: &ibcmd_format_schema::form::GROUPING_2_21_VALUES,
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 1),
        element: "ScrollOnCompress",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["Page"],
        source: FactSource::Bag("22", 3),
        element: "ShowTitle",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["ColumnGroup"],
        source: FactSource::Bag("5", 2),
        element: "ShowTitleInCard",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["ColumnGroup"],
        source: FactSource::Bag("5", 3),
        element: "ShowTitle",
        replaces: &[],
        values: &ibcmd_format_schema::form::TRI_STATE_VALUES,
    },
    FactRule {
        tags: &["CommandBar"],
        source: FactSource::Bag("2", 0),
        element: "AppearanceMode",
        replaces: &[],
        values: &ibcmd_format_schema::form::COMMAND_BAR_APPEARANCE_MODE_VALUES,
    },
    FactRule {
        tags: &["Popup"],
        source: FactSource::Bag("8", 0),
        element: "Importance",
        replaces: &[],
        values: &ibcmd_format_schema::form::BUTTON_IMPORTANCE_VALUES,
    },
    // Form commands: members the `11` record appends.
    FactRule {
        tags: &["Command"],
        source: FactSource::Command(0),
        element: "ActionPurpose",
        replaces: &[],
        values: &ibcmd_format_schema::form::ACTION_PURPOSE_VALUES,
    },
    FactRule {
        tags: &["Command"],
        source: FactSource::Command(1),
        element: "SelectedRowsUse",
        replaces: &[],
        values: &ibcmd_format_schema::form::SELECTED_ROWS_USE_VALUES,
    },
];

fn fact_node<'f>(
    source: FactSource,
    facts: &'f FormFactsV8_5_1,
    item: Option<&'f FormItemFactsV8_5_1>,
    command: Option<&'f [Node]>,
) -> Result<Option<&'f Node>> {
    Ok(match source {
        FactSource::Root(index) => facts.root_tail.get(index),
        FactSource::Item(revision, index) => match item {
            Some(item) if item.revision == revision => Some(
                item.tail
                    .get(index)
                    .ok_or_else(|| anyhow!("8.5 item record appends no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::Bag(revision, index) => match item {
            Some(item) if item.bag_revision.as_deref() == Some(revision) => Some(
                item.bag_tail
                    .get(index)
                    .ok_or_else(|| anyhow!("8.5 property bag appends no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::BagMember(revision, index) => match item {
            Some(item) if item.bag_revision.as_deref() == Some(revision) => Some(
                item.bag
                    .get(index)
                    .ok_or_else(|| anyhow!("8.5 property bag has no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::ItemPair(..) => unreachable!("pairs are read by apply_rules"),
        FactSource::ItemMember(revision, index) => match item {
            Some(item) if item.revision == revision => Some(
                item.record
                    .get(index + item.prefix_offset)
                    .ok_or_else(|| anyhow!("8.5 item record has no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::Command(index) => match command {
            Some(tail) => Some(
                tail.get(index)
                    .ok_or_else(|| anyhow!("8.5 form command appends no member {index}"))?,
            ),
            None => None,
        },
    })
}

/// The type of the enumeration value an 8.5 table keeps in member 58 when it
/// shows a settings composer's user settings.
const COMPLEX_SETTINGS_VIEW_MODE_TYPE: &str = "2eb62aaa-e6c1-48b6-a047-435354d5ae82";

/// `ComplexSettingsViewMode`: member 58 of the 8.5 table record holds the
/// value `{"#",<type>,<index>}` on exactly the three BSP tables that bind a
/// `*.UserSettings` path, each writing `Show` for index 0; every other table
/// keeps an unrelated member there and writes nothing.
fn apply_complex_settings_view_mode(
    edits: &mut XmlEdits<'_>,
    table: usize,
    item: &FormItemFactsV8_5_1,
) -> Result<()> {
    let stored = match item.record.get(58 + item.prefix_offset) {
        Some(Node::List(members))
            if members.len() == 3
                && members[0].as_leaf() == Some("\"#\"")
                && members[1].as_leaf() == Some(COMPLEX_SETTINGS_VIEW_MODE_TYPE) =>
        {
            Some(members)
        }
        _ => None,
    };
    let Some(members) = stored else {
        // A table of a composer's user settings that stores no mode of its
        // own still writes `Show`: ERP 2.6.1 exported by 8.5.1.1529 writes
        // it on all 28 tables bound to a `*.UserSettings` path and on no
        // other, three of which keep no member 58 value
        // (`ПомощникПереносаОперацийВРесурсныеСпецификации/ФормаПроизвольныйОтбор`).
        return show_user_settings_mode(edits, table);
    };
    let value = match members[2].as_leaf() {
        Some("0") => "Show",
        other => bail!("<Table> ComplexSettingsViewMode: unknown 8.5 code {other:?}"),
    };
    for child in edits.direct_children(table, "ComplexSettingsViewMode") {
        edits.remove(child);
    }
    edits.insert_child(
        table,
        "ComplexSettingsViewMode",
        &format!("<ComplexSettingsViewMode>{value}</ComplexSettingsViewMode>\r\n"),
    )?;
    Ok(())
}

/// A usual group's event record, the member its 8.5 property bag appends:
/// `{<count>,(<id>,"<handler>")*,1,0,(<id>,0,1)*}`, or `{0,1,0}` for none.
fn apply_group_events(
    edits: &mut XmlEdits<'_>,
    group: usize,
    node: &Node,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
) -> Result<()> {
    let Node::List(members) = node else {
        bail!("<UsualGroup> events: the 8.5 member is not a tuple");
    };
    if members
        .iter()
        .map(Node::as_leaf)
        .eq([Some("0"), Some("1"), Some("0")])
    {
        return Ok(());
    }
    let record = node.to_text();
    let bindings = ibcmd_form_body::parse_form_event_block(&record)
        .ok_or_else(|| anyhow!("<UsualGroup> events: unexpected 8.5 record {record}"))?;
    let mut events = Vec::new();
    for binding in bindings {
        let name = group_event_name_8_5_1(&binding.event)
            .ok_or_else(|| anyhow!("<UsualGroup> events: unknown 8.5 event {}", binding.event))?;
        let call_type = match adoption {
            Some(adoption) => Some(
                adoption
                    .event_call_type(name, &binding.handler)
                    .ok_or_else(|| {
                        anyhow!(
                            "<UsualGroup> event {name}/{} has no unambiguous stored call type",
                            binding.handler
                        )
                    })?,
            ),
            None => None,
        };
        events.push(ibcmd_form_body::form_body::FormBodyEvent {
            name: name.to_owned(),
            handler: binding.handler,
            call_type,
        });
    }
    let body = ibcmd_form_body::form_body::format_form_events_xml(&events, 0);
    for child in edits.direct_children(group, "Events") {
        edits.remove(child);
    }
    edits.insert_child(group, "Events", &body)?;
    Ok(())
}
/// The picture 8.5 appends to a choice-list value: written after the value's
/// own `<Value>`, in document order of the values (8.5.1.1150 BSP: 17
/// pictures over 4 forms). A body whose values the written XML does not
/// match one for one refuses rather than pairing them on a guess.
fn apply_choice_value_pictures(
    edits: &mut XmlEdits<'_>,
    facts: &FormFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
) -> Result<()> {
    let is_empty = |node: &Node| node.to_text().starts_with("{4,0,{0},");
    if facts.choice_value_pictures.iter().all(&is_empty) {
        return Ok(());
    }
    let values = edits
        .elements
        .iter()
        .enumerate()
        .filter(|(index, element)| {
            element.tag == "xr:Value"
                && !edits.within(*index, BASE_FORM)
                && edits.xml[element.open_start..element.line_end]
                    .split('>')
                    .next()
                    .is_some_and(|open| open.contains("xsi:type=\"FormChoiceListDesTimeValue\""))
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if values.len() != facts.choice_value_pictures.len() {
        bail!(
            "8.5 choice-list values carry pictures, and the written XML has {} values for {} stored",
            values.len(),
            facts.choice_value_pictures.len()
        );
    }
    for (value, picture) in values.into_iter().zip(&facts.choice_value_pictures) {
        if is_empty(picture) {
            continue;
        }
        let text = picture.to_text();
        let (reference, load_transparent) =
            ibcmd_form_body::form_body::parse_form_child_item_picture_value(&text, object_refs)
                .ok_or_else(|| anyhow!("unreadable 8.5 choice-list value picture {text}"))?;
        let anchor = edits
            .direct_children(value, "Value")
            .last()
            .copied()
            .ok_or_else(|| anyhow!("a written choice-list value has no <Value>"))?;
        let body = ibcmd_form_body::form_body::format_form_picture_element(
            "Picture",
            Some(&reference),
            None,
            load_transparent,
            None,
            0,
        );
        edits.insert_after(anchor, &body);
    }
    Ok(())
}

/// The `name` attribute of a written element's opening tag.
pub fn element_name(edits: &XmlEdits<'_>, element: usize) -> Option<String> {
    let open = edits.elements[element].open_start;
    let tag_end = edits.xml[open..].find('>')? + open;
    let inner = &edits.xml[open..tag_end];
    let at = inner.find(" name=\"")? + 7;
    let end = inner[at..].find('"')? + at;
    Some(
        inner[at..end]
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_rules(
    edits: &mut XmlEdits<'_>,
    element: usize,
    facts: &FormFactsV8_5_1,
    item: Option<&FormItemFactsV8_5_1>,
    command: Option<&[Node]>,
    object_refs: &std::collections::BTreeMap<String, String>,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
    assets: &mut Vec<ibcmd_form_body::FormItemAsset>,
) -> Result<()> {
    let tag = edits.elements[element].tag.clone();
    for rule in FACT_OBJECT_RULES {
        if !rule.tags.contains(&tag.as_str()) {
            continue;
        }
        let Some(node) = fact_node(rule.source, facts, item, command)? else {
            continue;
        };
        let mut payload = None;
        let body = fact_object_xml(rule.object, rule.element, node, object_refs, &mut payload)
            .map_err(|error| anyhow!("<{tag}> {error}"))?;
        if let Some((file_name, content)) = payload {
            let item_name = element_name(edits, element)
                .ok_or_else(|| anyhow!("<{tag}> with an inline picture has no name"))?;
            assets.push(ibcmd_form_body::FormItemAsset {
                item_name,
                file_name,
                content,
            });
        }
        for child in edits.direct_children(element, rule.element) {
            edits.remove(child);
        }
        if let Some(body) = body {
            edits.insert_child(element, rule.element, &body)?;
        }
    }
    if tag == FormRootChildItemsTitleLocationSchema::FORM_XML_NAME && !facts.root_tail.is_empty() {
        let schema = FormRootChildItemsTitleLocationSchema::from_raw_layout(facts.root_tail.len());
        if schema.is_none() {
            bail!("Form has an unsupported root tail shape");
        }
    }
    if let Some(item) = item {
        match tag.as_str() {
            tag if tag == FormTableHierarchyPanelLocationSchema::TABLE_XML_NAME
                && item.revision == FormTableHierarchyPanelLocationSchema::REVISION =>
            {
                let hierarchy_schema = FormTableHierarchyPanelLocationSchema::from_raw_layout(
                    &item.revision,
                    item.tail.len(),
                );
                let mark_required_schema = FormTableMarkRequiredCompleteSchema::from_raw_layout(
                    &item.revision,
                    item.tail.len(),
                );
                if hierarchy_schema.is_none() || mark_required_schema.is_none() {
                    bail!("Table has an unsupported hierarchy-panel or mark-required tail shape");
                }
                apply_complex_settings_view_mode(edits, element, item)?
            }
            "UsualGroup" if item.bag_revision.as_deref() == Some("38") => {
                if let Some(node) = item.bag_tail.get(4) {
                    apply_group_events(edits, element, node, adoption)?;
                }
            }
            _ => {}
        }
    }
    for rule in FACT_RULES {
        if !rule.tags.contains(&tag.as_str()) {
            continue;
        }
        let code = match rule.source {
            FactSource::ItemPair(revision, first, second) => {
                let first = fact_node(FactSource::Item(revision, first), facts, item, command)?;
                let second = fact_node(FactSource::Item(revision, second), facts, item, command)?;
                match (
                    first.and_then(Node::as_leaf),
                    second.and_then(Node::as_leaf),
                ) {
                    (Some(first), Some(second)) => format!("{first}|{second}"),
                    (None, None) => continue,
                    _ => bail!(
                        "<{tag}> {}: the 8.5 member pair is not scalar",
                        rule.element
                    ),
                }
            }
            source => {
                let Some(node) = fact_node(source, facts, item, command)? else {
                    continue;
                };
                node.as_leaf()
                    .ok_or_else(|| {
                        anyhow!("<{tag}> {}: the 8.5 member is not a scalar", rule.element)
                    })?
                    .to_owned()
            }
        };
        let code = code.as_str();
        let value = rule
            .values_for(&tag)
            .iter()
            .find(|entry| entry.brace == code)
            .map(|entry| entry.xml)
            .ok_or_else(|| anyhow!("<{tag}> {}: unknown 8.5 code {code}", rule.element))?;
        for old in std::iter::once(rule.element).chain(rule.replaces.iter().copied()) {
            for child in edits.direct_children(element, old) {
                edits.remove(child);
            }
        }
        if let Some(value) = value {
            // The one element of the table that 2.21 writes typed.
            let open = match rule.element {
                "WindowViewMode" => "WindowViewMode xsi:type=\"lf:FormWindowViewMode\"",
                element => element,
            };
            edits.insert_child(
                element,
                rule.element,
                &format!("<{open}>{value}</{0}>\r\n", rule.element),
            )?;
        }
    }
    // The appended importance member says `Main` exactly for the default button
    // (88 buttons of the БСП 8.5 ServiceDesk extension, none of them the other
    // way round), while the 8.3.27 slot that also says so is set on six of the
    // eight default buttons and left `0` on two.
    if tag == "Button"
        && fact_node(FactSource::Item("34", 5), facts, item, command)?.and_then(Node::as_leaf)
            == Some("0")
        && edits.direct_children(element, "DefaultButton").is_empty()
    {
        edits.insert_child(
            element,
            "DefaultButton",
            "<DefaultButton>true</DefaultButton>\r\n",
        )?;
    }
    Ok(())
}

/// The value of a written one-line element `<Tag ...>value</Tag>`.
pub fn simple_text<'x>(edits: &XmlEdits<'x>, element: usize) -> Option<&'x str> {
    let element = &edits.elements[element];
    if element.self_closing {
        return Some("");
    }
    let line = &edits.xml[element.open_start..element.line_end];
    let open_end = line.find('>')? + 1;
    let close = line[open_end..].find("</")? + open_end;
    let value = &line[open_end..close];
    (!value.contains('<')).then_some(value)
}

/// The value of the one direct child `tag` of `parent`, when it is a
/// one-line element.
pub fn child_text<'x>(
    edits: &XmlEdits<'x>,
    parent: usize,
    tag: &str,
) -> Result<Option<(usize, &'x str)>> {
    let children = edits.direct_children(parent, tag);
    match children.as_slice() {
        [] => Ok(None),
        [child] => {
            let value = simple_text(edits, *child).ok_or_else(|| {
                anyhow!(
                    "<{tag}> of <{}> is not a one-line element",
                    edits.elements[parent].tag
                )
            })?;
            Ok(Some((*child, value)))
        }
        _ => bail!("<{}> writes <{tag}> twice", edits.elements[parent].tag),
    }
}

fn add_simple(edits: &mut XmlEdits<'_>, parent: usize, tag: &str, value: &str) -> Result<()> {
    edits.insert_child(parent, tag, &format!("<{tag}>{value}</{tag}>\r\n"))?;
    Ok(())
}

/// The 2.21 reading of a form body still in the 8.3.27 layout.
///
/// Platform 8.5 upgrades such a body in memory before it writes it: the
/// members 8.5 appends take their defaults, some of them derived from an
/// 8.3.27 property, and a few properties change their spelling. Each rule is
/// a total function over the 13 044 forms the 8.5.1.1150 ERP УХ export writes
/// from bodies its 8.3.27.2214 export wrote the same way, measured element by
/// element against the 8.3.27 property it follows
/// (`F:/ibcmd/lab/v85/tools/upg.py`). A value outside a rule's evidence
/// refuses the form rather than guessing a spelling.
pub fn apply_xml_2_21_upgrade_defaults(xml: String) -> Result<String> {
    let mut edits = XmlEdits::new(&xml)?;
    for index in 0..edits.elements.len() {
        if edits.within(index, BASE_FORM) {
            continue;
        }
        let tag = edits.elements[index].tag.clone();
        let is_root = edits.elements[index].parent.is_none();
        let is_item = edits.elements[index].id.is_some();
        match tag.as_str() {
            "Form" if is_root => upgrade_form_root(&mut edits, index)?,
            "Table" if is_item => upgrade_table(&mut edits, index)?,
            "Button" if is_item => upgrade_button(&mut edits, index)?,
            "Page" if is_item => {
                if child_text(&edits, index, "ScrollOnCompress")?.is_none() {
                    add_simple(&mut edits, index, "ScrollOnCompress", "false")?;
                }
                if child_text(&edits, index, "Group")?.is_none() {
                    add_simple(&mut edits, index, "Group", "Vertical")?;
                }
            }
            "UsualGroup" if is_item => upgrade_usual_group(&mut edits, index)?,
            "PictureDecoration" if is_item => upgrade_picture_color(&mut edits, index)?,
            tag if is_item && FIELD_TAGS.contains(&tag) => upgrade_field(&mut edits, index, tag)?,
            _ => {}
        }
    }
    finish_xml_2_21_edits(edits)
}

fn upgrade_form_root(edits: &mut XmlEdits<'_>, form: usize) -> Result<()> {
    if child_text(edits, form, "Group")?.is_none() {
        add_simple(edits, form, "Group", "Vertical")?;
    }
    match child_text(edits, form, "WindowOpeningMode")? {
        None => add_simple(edits, form, "WindowOpeningMode", "DontBlock")?,
        Some((child, "LockOwnerWindow")) => {
            edits.remove(child);
            add_simple(edits, form, "WindowOpeningMode", "LockOwner")?;
        }
        Some((_, "LockWholeInterface")) => {}
        Some((_, value)) => bail!("<Form> WindowOpeningMode {value} has no 2.21 upgrade"),
    }
    if child_text(edits, form, "ShowCommandBar")?.is_none() {
        match child_text(edits, form, "CommandBarLocation")?.map(|(_, value)| value) {
            None => {}
            Some("Top" | "Bottom") => add_simple(edits, form, "ShowCommandBar", "true")?,
            Some("None") => add_simple(edits, form, "ShowCommandBar", "false")?,
            Some(value) => bail!("<Form> CommandBarLocation {value} has no 2.21 upgrade"),
        }
    }
    Ok(())
}

fn upgrade_table(edits: &mut XmlEdits<'_>, table: usize) -> Result<()> {
    if child_text(edits, table, "RowSelectionMode")?.is_none() {
        add_simple(edits, table, "RowSelectionMode", "Cell")?;
    }
    match child_text(edits, table, "UseAlternationRowColor")? {
        None => add_simple(edits, table, "UseAlternationRowColorBWA", "false")?,
        Some((child, "true")) => edits.remove(child),
        Some((_, value)) => bail!("<Table> UseAlternationRowColor {value} has no 2.21 upgrade"),
    }
    for (old, new) in [
        ("HorizontalLines", "HorizontalLinesBWA"),
        ("VerticalLines", "VerticalLinesBWA"),
    ] {
        if let Some((child, value)) = child_text(edits, table, old)? {
            let value = value.to_owned();
            edits.remove(child);
            add_simple(edits, table, new, &value)?;
        }
    }
    show_user_settings_mode(edits, table)
}

/// `ComplexSettingsViewMode` `Show` on a table bound to a settings
/// composer's user settings (`*.UserSettings`) that names no mode.
fn show_user_settings_mode(edits: &mut XmlEdits<'_>, table: usize) -> Result<()> {
    let user_settings = child_text(edits, table, "DataPath")?
        .is_some_and(|(_, path)| path.ends_with(".UserSettings"));
    if user_settings && child_text(edits, table, "ComplexSettingsViewMode")?.is_none() {
        add_simple(edits, table, "ComplexSettingsViewMode", "Show")?;
    }
    Ok(())
}

fn upgrade_button(edits: &mut XmlEdits<'_>, button: usize) -> Result<()> {
    if child_text(edits, button, "ButtonImportance")?.is_none() {
        let default = child_text(edits, button, "DefaultButton")?.map(|(_, value)| value);
        let shape = child_text(edits, button, "ShapeRepresentation")?.map(|(_, value)| value);
        match (default, shape) {
            (Some("true"), _) => add_simple(edits, button, "ButtonImportance", "Main")?,
            (None, Some("None")) => add_simple(edits, button, "ButtonImportance", "Supplementary")?,
            (None, _) => {}
            (Some(value), _) => bail!("<Button> DefaultButton {value} has no 2.21 upgrade"),
        }
    }
    omit_automatic_button_background(edits, button)
}

fn omit_automatic_button_background(edits: &mut XmlEdits<'_>, button: usize) -> Result<()> {
    if let Some((child, "auto")) = child_text(edits, button, "BackColor")? {
        edits.remove(child);
    }
    Ok(())
}

/// An 8.5 button record whose `ButtonImportance` member holds code `1` (no
/// importance of its own) on a default button: 8.5.1.1529 writes `Main`, as
/// it does for the 8.3.27 default button [`upgrade_button`] reads (fixture
/// `v85_extension/v85_form`: a button saved by 8.5 with `DefaultButton`
/// `true` and code `1`). 8.5.1.1150 writes nothing there: three default
/// buttons of the БСП 8.5 configuration (`DataProcessors/ИнформационныйЦентр`,
/// `Reports/ИсторияРазмераПриложения`) carry code `1` and no importance in its
/// own dump. The rule therefore applies to the builds whose registry profile
/// declares `platform.form.default_button_importance`.
fn default_button_importance(
    edits: &mut XmlEdits<'_>,
    button: usize,
    item: &FormItemFactsV8_5_1,
) -> Result<()> {
    let own_importance = item.tail.get(5).and_then(Node::as_leaf);
    if edits.elements[button].tag != "Button"
        || item.revision != "34"
        || own_importance != Some("1")
    {
        return Ok(());
    }
    if child_text(edits, button, "ButtonImportance")?.is_none()
        && child_text(edits, button, "DefaultButton")?.is_some_and(|(_, value)| value == "true")
    {
        add_simple(edits, button, "ButtonImportance", "Main")?;
    }
    Ok(())
}

fn upgrade_usual_group(edits: &mut XmlEdits<'_>, group: usize) -> Result<()> {
    if child_text(edits, group, "Representation")?.is_none() {
        add_simple(edits, group, "Representation", "WeakSeparation")?;
    }
    if child_text(edits, group, "Group")?.is_none() {
        add_simple(edits, group, "Group", "HorizontalIfPossible")?;
    }
    match child_text(edits, group, "ControlRepresentation")? {
        None => {}
        Some((child, "Picture")) => {
            edits.remove(child);
            add_simple(edits, group, "ControlRepresentation", "Button")?;
        }
        Some((_, value)) => bail!("<UsualGroup> ControlRepresentation {value} has no 2.21 upgrade"),
    }
    Ok(())
}

/// 2.21 colours a picture with its own `PictureColor`, which an upgraded
/// body takes from the item's text colour.
fn upgrade_picture_color(edits: &mut XmlEdits<'_>, item: usize) -> Result<()> {
    if child_text(edits, item, "PictureColor")?.is_none()
        && let Some((_, color)) = child_text(edits, item, "TextColor")?
    {
        let color = color.to_owned();
        add_simple(edits, item, "PictureColor", &color)?;
    }
    Ok(())
}

fn upgrade_field(edits: &mut XmlEdits<'_>, field: usize, tag: &str) -> Result<()> {
    if child_text(edits, field, "AutoEditMode")?.is_none() {
        match child_text(edits, field, "EditMode")?.map(|(_, value)| value) {
            Some("EnterOnInput") => add_simple(edits, field, "AutoEditMode", "true")?,
            None | Some("Directly") => {}
            Some(value) => bail!("<{tag}> EditMode {value} has no 2.21 upgrade"),
        }
    }
    if tag == "InputField" && child_text(edits, field, "MarkRequiredComplete")?.is_none() {
        match child_text(edits, field, "AutoMarkIncomplete")?.map(|(_, value)| value) {
            None => {}
            Some(value @ ("true" | "false")) => {
                let value = value.to_owned();
                add_simple(edits, field, "MarkRequiredComplete", &value)?;
            }
            Some(value) => bail!("<{tag}> AutoMarkIncomplete {value} has no 2.21 upgrade"),
        }
    }
    match child_text(edits, field, "CellHyperlink")?.map(|(_, value)| value) {
        None => {}
        Some("true") => {
            if child_text(edits, field, "CellHyperlinkRepresentation")?.is_none() {
                add_simple(edits, field, "CellHyperlinkRepresentation", "Show")?;
            }
            if child_text(edits, field, "CellHyperlinkDisplayVariant")?.is_none() {
                add_simple(edits, field, "CellHyperlinkDisplayVariant", "Always")?;
            }
        }
        Some(value) => bail!("<{tag}> CellHyperlink {value} has no 2.21 upgrade"),
    }
    if tag == "CheckBoxField"
        && let Some((child, "Auto")) = child_text(edits, field, "CheckBoxType")?
    {
        edits.remove(child);
    }
    if tag == "PictureField" {
        upgrade_picture_color(edits, field)?;
    }
    Ok(())
}

/// Applies to a written 8.5 `Form.xml` what the appended members say, and
/// returns the inline pictures those members carry (files beside the form).
/// `writes_default_button_importance`: the build writes `ButtonImportance`
/// `Main` on a default button whose record holds no importance of its own
/// (`PlatformSpec::writes_default_button_importance`).
pub fn apply_form_facts_8_5_1(
    xml: String,
    facts: &FormFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
    writes_default_button_importance: bool,
) -> Result<(String, Vec<ibcmd_form_body::FormItemAsset>)> {
    let mut assets = Vec::new();
    let mut edits = XmlEdits::new(&xml)?;
    let root = edits.root()?;
    apply_rules(
        &mut edits,
        root,
        facts,
        None,
        None,
        object_refs,
        adoption,
        &mut assets,
    )?;
    apply_choice_value_pictures(&mut edits, facts, object_refs)?;
    match facts.root_scale.as_deref() {
        None | Some("100") => {}
        Some(scale) => {
            for child in edits.direct_children(root, "Scale") {
                edits.remove(child);
            }
            edits.insert_child(root, "Scale", &format!("<Scale>{scale}</Scale>\r\n"))?;
        }
    }
    // Items by id outside the attribute, command and parameter sections,
    // whose ids number different spaces; commands by id inside theirs.
    let mut items = Vec::new();
    let mut commands = Vec::new();
    for (index, element) in edits.elements.iter().enumerate() {
        let Some(id) = element.id.clone() else {
            continue;
        };
        if edits.within(index, BASE_FORM) {
            continue;
        }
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
        if let Some(item) = facts.items.get(&id) {
            apply_rules(
                &mut edits,
                element,
                facts,
                Some(item),
                None,
                object_refs,
                adoption,
                &mut assets,
            )?;
            if edits.elements[element].tag == "HTMLDocumentField"
                && let Some(Node::List(tuple)) = item.bag_tail.first()
                && let [_, _, _, code, width, _, _] = tuple.as_slice()
                && let Some(style) = code
                    .as_leaf()
                    .and_then(ibcmd_form_schema::FormControlBorderStyle::from_raw_code)
                && let Some(width) = width.as_leaf()
                && width.parse::<u32>().is_ok()
                && let Some(encoded) =
                    ibcmd_form_native::format_native_control_border(Some(style.xml_value()), width)
                && item.bag_tail[0].to_text() == encoded
                && (style.xml_value() != "WithoutBorder" || width != "1")
            {
                edits.insert_child(element, "Border", &format!(
                    "<Border width=\"{width}\">\r\n\t<v8ui:style xsi:type=\"v8ui:ControlBorderType\">{}</v8ui:style>\r\n</Border>\r\n",
                    style.xml_value()
                ))?;
            }
            if ibcmd_form_schema::FormButtonColorSchema::omits_automatic_background_in_2_21(
                &edits.elements[element].tag,
                &item.revision,
            ) {
                omit_automatic_button_background(&mut edits, element)?;
            }
            if writes_default_button_importance {
                default_button_importance(&mut edits, element, item)?;
            }
        }
    }
    for (element, id) in commands {
        if let Some(tail) = facts.commands.get(&id) {
            apply_rules(
                &mut edits,
                element,
                facts,
                None,
                Some(tail),
                object_refs,
                adoption,
                &mut assets,
            )?;
        }
    }
    Ok((finish_xml_2_21_edits(edits)?, assets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn button(name: &str, id: u32, extra: &str) -> String {
        format!(
            "\t\t<Button name=\"{name}\" id=\"{id}\">\r\n\
\t\t\t<Type>UsualButton</Type>\r\n{extra}\
\t\t\t<CommandName>Form.Command.{name}</CommandName>\r\n\
\t\t</Button>\r\n"
        )
    }

    fn form(buttons: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n\
\t<ChildItems>\r\n{buttons}\t</ChildItems>\r\n</Form>"
        )
    }

    /// A button record of revision 34 whose appended importance member is `importance`.
    fn button_facts(importance: &str) -> FormItemFactsV8_5_1 {
        FormItemFactsV8_5_1 {
            revision: "34".to_owned(),
            // Members 0..=5 appended; member 5 is the importance.
            tail: (0..6)
                .map(|index| Node::Leaf(if index == 5 { importance } else { "0" }.to_owned()))
                .collect(),
            // The record ahead of them; its last member (51) is the
            // main-server-unavailable behavior.
            record: vec![Node::Leaf("0".to_owned()); 60],
            ..FormItemFactsV8_5_1::default()
        }
    }

    #[test]
    fn a_user_settings_table_without_a_stored_mode_shows_complex_settings() {
        let table = |path: &str| {
            format!(
                "<Form>\r\n\t<Table name=\"Т\" id=\"1\">\r\n\t\t<DataPath>{path}</DataPath>\r\n\t</Table>\r\n</Form>"
            )
        };
        let facts = FormItemFactsV8_5_1 {
            record: vec![Node::Leaf("0".to_owned()); 60],
            ..FormItemFactsV8_5_1::default()
        };
        let written = |xml: &str| {
            let mut edits = XmlEdits::new(xml).unwrap();
            let element = edits
                .elements
                .iter()
                .position(|element| element.tag == "Table")
                .unwrap();
            apply_complex_settings_view_mode(&mut edits, element, &facts).unwrap();
            finish_xml_2_21_edits(edits).unwrap()
        };
        assert!(
            written(&table("КомпоновщикНастроек.UserSettings"))
                .contains("<ComplexSettingsViewMode>Show</ComplexSettingsViewMode>")
        );
        let other = table("Список");
        assert_eq!(written(&other), other);
    }

    /// The appended importance member of a button says `Main` exactly for its
    /// default button (88 of 88 on the БСП 8.5 extension ServiceDesk); the 8.3.27
    /// slot that also says so is set on six of the eight default buttons.
    #[test]
    fn a_main_button_is_the_default_button() {
        let xml = form(
            &[
                button("Create", 20, ""),
                button("Other", 21, ""),
                button("Help", 22, ""),
                // The 8.3.27 slot already said so: written once, not twice.
                button("Known", 23, "\t\t\t<DefaultButton>true</DefaultButton>\r\n"),
            ]
            .concat(),
        );
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([
                ("20".to_owned(), button_facts("0")),
                ("21".to_owned(), button_facts("1")),
                ("22".to_owned(), button_facts("2")),
                ("23".to_owned(), button_facts("0")),
            ]),
            ..FormFactsV8_5_1::default()
        };
        // The spelling of the oldest 8.5 build.
        let (written, assets) =
            apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), None, false).unwrap();
        assert!(assets.is_empty());
        let expected = form(
            &[
                button(
                    "Create",
                    20,
                    "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
                )
                .replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
                ),
                button("Other", 21, ""),
                button("Help", 22, "").replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Supplementary</ButtonImportance>\r\n\t\t</Button>",
                ),
                button("Known", 23, "\t\t\t<DefaultButton>true</DefaultButton>\r\n").replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
                ),
            ]
            .concat(),
        );
        assert_eq!(written, expected);
    }

    /// A default button whose record holds code `1` (no importance of its
    /// own): the builds that declare it write `Main` there, the others
    /// nothing; the writer spells what its caller says the build does.
    #[test]
    fn a_default_button_of_no_importance_is_main_only_where_the_build_writes_it() {
        let xml = form(&button(
            "Default",
            30,
            "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
        ));
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([("30".to_owned(), button_facts("1"))]),
            ..FormFactsV8_5_1::default()
        };
        let written = |writes: bool| {
            let (written, assets) =
                apply_form_facts_8_5_1(xml.clone(), &facts, &BTreeMap::new(), None, writes)
                    .unwrap();
            assert!(assets.is_empty());
            written
        };
        assert_eq!(written(false), xml);
        assert_eq!(
            written(true),
            xml.replace(
                "\t\t</Button>",
                "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
            )
        );
    }

    #[test]
    fn a_stored_8_5_button_omits_only_its_automatic_background() {
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([("30".to_owned(), button_facts("0"))]),
            ..FormFactsV8_5_1::default()
        };
        for color in ["auto", "#010203"] {
            let background = format!("\t\t\t<BackColor>{color}</BackColor>\r\n");
            let xml = form(&button("Default", 30, &background));
            let (written, _) =
                apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), None, true).unwrap();
            assert_eq!(written.contains("<BackColor>"), color != "auto");
            assert_eq!(written.contains(&background), color != "auto");
            assert!(written.contains("<ButtonImportance>Main</ButtonImportance>"));
        }
    }

    #[test]
    fn adopted_form_group_event_keeps_call_type_after_8_5_facts() {
        use ibcmd_form_body::adoption_without_base_form;
        let event_id = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";
        let block = format!("{{1,{event_id},\"ClickHandler\",1,0,{event_id},0,1}}");
        let adoption = adoption_without_base_form(&block).unwrap();
        let mut tail = vec![Node::Leaf("0".to_owned()); 13];
        tail[4] = ibcmd_form_body::layout_8_5_1::parse_node(&block).unwrap();
        let mut facts = FormFactsV8_5_1::default();
        facts.items.insert(
            "1".to_owned(),
            FormItemFactsV8_5_1 {
                revision: "22".to_owned(),
                kind: Some("5".to_owned()),
                bag_revision: Some("38".to_owned()),
                bag: vec![Node::Leaf("0".to_owned()); 42],
                bag_tail: tail,
                ..FormItemFactsV8_5_1::default()
            },
        );
        let xml = form("\t\t<UsualGroup name=\"Clickable\" id=\"1\">\r\n\t\t</UsualGroup>\r\n");
        let (written, _) =
            apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), Some(&adoption), false).unwrap();
        assert!(
            written.contains("<Event name=\"Click\" callType=\"Before\">ClickHandler</Event>"),
            "{written}"
        );
    }
    #[test]
    fn group_handler_tokens_with_unmodeled_suffixes_are_refused() {
        let id = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";
        for block in [
            format!("{{1,{id},\"ClickHandler\"UNMODELED,1,0,{id},0,1}}"),
            format!("{{1,{id},\"\",1,0,{id},0,2,\"AfterHandler\"UNMODELED,1}}"),
        ] {
            let node = ibcmd_form_body::layout_8_5_1::parse_node(&block).unwrap();
            let xml = form("\t\t<UsualGroup name=\"Clickable\" id=\"1\">\r\n\t\t</UsualGroup>\r\n");
            let mut edits = XmlEdits::new(&xml).unwrap();
            let group = edits
                .elements
                .iter()
                .position(|item| item.tag == "UsualGroup")
                .unwrap();
            assert!(
                apply_group_events(&mut edits, group, &node, None).is_err(),
                "{block}"
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_preserves_known_codes_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!("<Form>\r\n\t<Table name=\"Rows\" id=\"1\">\r\n{property}\t</Table>\r\n</Form>")
        };
        let item = |code: Node| {
            let mut tail = [
                "2", "2", "0", "0", "\"\"", "\"\"", "0", "1", "0", "0", "2", "0", "2", "1", "0",
                "2", "0", "2", "1", "0", "0", "0", "0", "0", "1", "0", "1", "0",
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[2] = code;
            FormItemFactsV8_5_1 {
                revision: "73".to_owned(),
                tail,
                ..FormItemFactsV8_5_1::default()
            }
        };
        let write = |item| {
            let facts = FormFactsV8_5_1 {
                items: BTreeMap::from([("1".to_owned(), item)]),
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            ("0", ""),
            (
                "1",
                "\t\t<HierarchyPanelLocation>None</HierarchyPanelLocation>\r\n",
            ),
        ] {
            let (actual, assets) = write(item(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property));
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("2".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(item(code)).is_err());
        }
        for length in [0, 27, 29] {
            let mut malformed = item(Node::Leaf("1".to_owned()));
            malformed.tail.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err());
        }
    }

    #[test]
    fn child_items_title_location_preserves_codes_order_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!(
                "<Form>\r\n\t<ChildItemsWidth>Equal</ChildItemsWidth>\r\n\t<HorizontalAlign>Left</HorizontalAlign>\r\n\t<VerticalAlign>Top</VerticalAlign>\r\n{property}\t<AutoFillCheck>false</AutoFillCheck>\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n</Form>"
            )
        };
        let root_tail = |code: Node| {
            let mut tail = [
                "{1,0}",
                "{4,0,{0},\"\",-1,-1,1,0,\"\"}",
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
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[8] = code;
            tail
        };
        let write = |tail: Vec<Node>| {
            let facts = FormFactsV8_5_1 {
                root_tail: tail,
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            ("0", ""),
            (
                "1",
                "\t<ChildItemsTitleLocation>Left</ChildItemsTitleLocation>\r\n",
            ),
            (
                "2",
                "\t<ChildItemsTitleLocation>LeftIfPossible</ChildItemsTitleLocation>\r\n",
            ),
            (
                "3",
                "\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n",
            ),
        ] {
            let (actual, assets) = write(root_tail(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property), "code={code}");
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("4".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(root_tail(code)).is_err());
        }
        for length in [1, 11, 13] {
            let mut malformed = root_tail(Node::Leaf("3".to_owned()));
            malformed.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err(), "length={length}");
        }
    }

    #[test]
    fn table_mark_required_complete_preserves_codes_order_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!(
                "<Form>\r\n\t<Table name=\"Rows\" id=\"1\">\r\n\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n{property}\t\t<SearchOnInput>Use</SearchOnInput>\r\n\t</Table>\r\n</Form>"
            )
        };
        let item = |code: Node| {
            let mut tail = [
                "2", "2", "0", "0", "\"\"", "\"\"", "0", "1", "0", "0", "2", "0", "2", "1", "0",
                "2", "0", "2", "1", "0", "0", "0", "0", "0", "1", "0", "1", "0",
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[15] = code;
            FormItemFactsV8_5_1 {
                revision: "73".to_owned(),
                tail,
                ..FormItemFactsV8_5_1::default()
            }
        };
        let write = |item| {
            let facts = FormFactsV8_5_1 {
                items: BTreeMap::from([("1".to_owned(), item)]),
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            (
                "0",
                "\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n",
            ),
            (
                "1",
                "\t\t<MarkRequiredComplete>true</MarkRequiredComplete>\r\n",
            ),
            ("2", ""),
        ] {
            let (actual, assets) = write(item(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property), "code={code}");
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("3".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(item(code)).is_err());
        }
        for length in [0, 27, 29] {
            let mut malformed = item(Node::Leaf("0".to_owned()));
            malformed.tail.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err(), "length={length}");
        }
    }

    #[test]
    fn upgrade_table_does_not_synthesize_mark_required_complete_from_auto_mark_incomplete() {
        let input = concat!(
            "<Form>\r\n",
            "\t<ChildItems>\r\n",
            "\t\t<Table name=\"Rows\" id=\"1\">\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t\t<DataPath>Rows</DataPath>\r\n",
            "\t\t</Table>\r\n",
            "\t\t<InputField name=\"Field\" id=\"2\">\r\n",
            "\t\t\t<DataPath>Field</DataPath>\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t</InputField>\r\n",
            "\t</ChildItems>\r\n",
            "</Form>"
        );
        let upgraded = apply_xml_2_21_upgrade_defaults(input.to_owned()).unwrap();
        let table_start = upgraded.find("<Table").unwrap();
        let table_end = upgraded.find("</Table>").unwrap();
        assert!(
            !upgraded[table_start..table_end].contains("MarkRequiredComplete"),
            "{upgraded}"
        );
        let input_start = upgraded.find("<InputField").unwrap();
        let input_end = upgraded.find("</InputField>").unwrap();
        assert!(
            upgraded[input_start..input_end]
                .contains("<MarkRequiredComplete>true</MarkRequiredComplete>"),
            "{upgraded}"
        );
    }
}
