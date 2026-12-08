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

/// Canonical class & event UUIDs inside native managed-form bodies.
pub const FORM_ITEM_CLASS_UUID: &str = "02023637-7868-4a5f-8576-835a76e0c9ba";
pub const FORM_COMMAND_CLASS_UUID: &str = "409b9a53-7f7e-4178-86c1-33176c7c7a7a";
pub const FORM_CHOICE_LIST_VALUE_UUID: &str = "0e704aa2-07bd-48b9-8223-a0212c4d5fc2";
/// Event UUID for `UsualGroup.Click` introduced in 8.5.
pub const GROUP_CLICK_EVENT_UUID: &str = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";

/// Canonical native brace sentinels for unset/default form members.
pub const EMPTY_PICTURE_BRACE: &str = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";
/// Unset color in 8.3.27 encoding (`{3,4,{0}}`; becomes `{4,4,{0},4}` in 8.5.1).
pub const UNSET_COLOR_8_3_BRACE: &str = "{3,4,{0}}";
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
    FORM_BAG_REVISIONS.iter().find_map(|spec| {
        (spec.owner_v8_3_rev == owner_v8_3
            && spec.kind_code == kind
            && spec.bag_v8_5_1_rev == rev_8_5_1
            && spec.bag_v8_5_1_len() == len_8_5_1)
            .then_some((spec.bag_v8_3_rev, spec.appended_defaults.len()))
    })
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
        xml: None,
        edt: None,
    },
    EnumEntry {
        brace: "2",
        xml: Some("DontChangeBehavior"),
        edt: Some("DontChangeBehavior"),
    },
]);

pub static RADIO_ORIENTATION_VALUES: ValueMap = ValueMap::new(&[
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
// Form root fields
// ---------------------------------------------------------------------------

pub const F_FORM_CHILD_ITEMS_WIDTH: FieldId = FieldId("ChildItemsWidth");
pub const F_FORM_CHILD_ITEMS_TITLE_LOCATION: FieldId = FieldId("ChildItemsTitleLocation");
pub const F_FORM_AUTO_FILL_CHECK: FieldId = FieldId("AutoFillCheck");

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
        xml: Some("LeftWidest"),
        edt: Some("LeftWidest"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("LeftNarrowest"),
        edt: Some("LeftNarrowest"),
    },
]);

const FORM_SLOTS_V50: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const FORM_FIELDS_V8_3_27: &[FieldSpec] = &[
    FieldSpec {
        id: F_FORM_CHILD_ITEMS_WIDTH,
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
    },
    FieldSpec {
        id: F_FORM_AUTO_FILL_CHECK,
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

const FORM_DELTA_V8_5_1: &[DeltaField] = &[DeltaField {
    spec: FieldSpec {
        id: F_FORM_CHILD_ITEMS_TITLE_LOCATION,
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
}];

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

pub const F_TABLE_AUTO_MARK_INCOMPLETE: FieldId = FieldId("AutoMarkIncomplete");
pub const F_TABLE_MARK_REQUIRED_COMPLETE: FieldId = FieldId("MarkRequiredComplete");
pub const F_TABLE_SEARCH_ON_INPUT: FieldId = FieldId("SearchOnInput");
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
        id: F_TABLE_AUTO_MARK_INCOMPLETE,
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
    SlotAccounting::DeferredUnmodeled, // 0: HorizontalLinesBWA
    SlotAccounting::DeferredUnmodeled, // 1: VerticalLinesBWA
    SlotAccounting::Field(F_TABLE_HIERARCHY_PANEL_LOCATION), // 2: HierarchyPanelLocation
    SlotAccounting::ConstDefault("0"), // 3
    SlotAccounting::DeferredUnmodeled, // 4
    SlotAccounting::DeferredUnmodeled, // 5
    SlotAccounting::DeferredUnmodeled, // 6: InitialRowActivation
    SlotAccounting::DeferredUnmodeled, // 7
    SlotAccounting::DeferredUnmodeled, // 8: generated selected-rows panel
    SlotAccounting::DeferredUnmodeled, // 9: RowActionsShowType
    SlotAccounting::DeferredUnmodeled, // 10: UseAlternationRowColorBWA
    SlotAccounting::DeferredUnmodeled, // 11: ShowCommandBar set flag
    SlotAccounting::DeferredUnmodeled, // 12: ShowCommandBar value
    SlotAccounting::DeferredUnmodeled, // 13
    SlotAccounting::DeferredUnmodeled, // 14: generated row-actions panel
    SlotAccounting::Field(F_TABLE_MARK_REQUIRED_COMPLETE), // 15: MarkRequiredComplete
    SlotAccounting::ConstDefault("0"), // 16
    SlotAccounting::DeferredUnmodeled, // 17: RowSelectionMode
    SlotAccounting::DeferredUnmodeled, // 18: AutoMaxCardHeight
    SlotAccounting::ConstDefault("0"), // 19
    SlotAccounting::ConstDefault("0"), // 20
    SlotAccounting::ConstDefault("0"), // 21
    SlotAccounting::ConstDefault("0"), // 22
    SlotAccounting::Field(F_TABLE_CELL_HYPERLINKS_REPRESENTATION), // 23: CellHyperlinksRepresentation
    SlotAccounting::DeferredUnmodeled,                             // 24
    SlotAccounting::DeferredUnmodeled,                             // 25: generated search string
    SlotAccounting::DeferredUnmodeled,                             // 26
    SlotAccounting::DeferredUnmodeled,                             // 27: generated search control
];

const TABLE_DELTA_V8_5_1: &[DeltaField] = &[
    DeltaField {
        spec: FieldSpec {
            id: F_TABLE_MARK_REQUIRED_COMPLETE,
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

const INPUT_SLOTS_V37: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

const INPUT_FIELDS_V8_3_27: &[FieldSpec] = &[FieldSpec {
    id: F_INPUT_AUTO_MARK_INCOMPLETE,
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
}];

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
