//! Declarative schemas for Managed Forms (`Form` rev `50`/`59`, `Table` rev `55`/`73`,
//! `InputField` rev `48`) — directly addressable per profile with ZERO `2.21 -> 2.20`
//! down-convert / up-convert indirection.

use crate::{
    BaseObjectSchema, BraceSlot, DeltaField, EdtBinding, EdtListMode, EnumEntry, FieldId,
    FieldSpec, ObjectKind, OrderAnchor, ProfileDelta, ProfileId, RevisionSpec, SlotAccounting,
    ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const FORM_LOGFORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";

/// Logical 12-member root trailer panel slots in rev-59 Forms (`ibcmd-form-schema`).
pub const FORM_V59_PANEL_SLOTS: &[usize] = &[2, 3, 9];
pub const FORM_V59_TRAILER_LEN: usize = 12;

/// Rev-73 Table extra-tail arity (`28` fields).
pub const TABLE_V73_TAIL_LEN: usize = 28;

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
        revision_tag: "50",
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
        revision_tag: "59",
        arity: FORM_V59_TRAILER_LEN,
        slots: FORM_SLOTS_V59_TRAILER,
    }),
    added_fields: FORM_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];

// ---------------------------------------------------------------------------
// Form Table fields (rev 55 -> rev 73)
// ---------------------------------------------------------------------------

pub const F_TABLE_AUTO_MARK_INCOMPLETE: FieldId = FieldId("AutoMarkIncomplete");
pub const F_TABLE_MARK_REQUIRED_COMPLETE: FieldId = FieldId("MarkRequiredComplete");
pub const F_TABLE_SEARCH_ON_INPUT: FieldId = FieldId("SearchOnInput");
pub const F_TABLE_HIERARCHY_PANEL_LOCATION: FieldId = FieldId("HierarchyPanelLocation");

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
    EnumEntry {
        brace: "2",
        xml: Some("Top"),
        edt: Some("Top"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Left"),
        edt: Some("Left"),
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
    SlotAccounting::ConstDefault("0"),                       // 0
    SlotAccounting::ConstDefault("0"),                       // 1
    SlotAccounting::ConstDefault("0"),                       // 2
    SlotAccounting::ConstDefault("0"),                       // 3
    SlotAccounting::ConstDefault("0"),                       // 4
    SlotAccounting::ConstDefault("0"),                       // 5
    SlotAccounting::ConstDefault("0"),                       // 6
    SlotAccounting::ConstDefault("0"),                       // 7
    SlotAccounting::ConstDefault("0"),                       // 8
    SlotAccounting::ConstDefault("0"),                       // 9
    SlotAccounting::ConstDefault("0"),                       // 10
    SlotAccounting::ConstDefault("0"),                       // 11
    SlotAccounting::ConstDefault("0"),                       // 12
    SlotAccounting::ConstDefault("0"),                       // 13
    SlotAccounting::ConstDefault("0"),                       // 14
    SlotAccounting::Field(F_TABLE_MARK_REQUIRED_COMPLETE),   // 15
    SlotAccounting::ConstDefault("0"),                       // 16
    SlotAccounting::ConstDefault("0"),                       // 17
    SlotAccounting::ConstDefault("0"),                       // 18
    SlotAccounting::ConstDefault("0"),                       // 19
    SlotAccounting::ConstDefault("0"),                       // 20
    SlotAccounting::ConstDefault("0"),                       // 21
    SlotAccounting::ConstDefault("0"),                       // 22
    SlotAccounting::Field(F_TABLE_HIERARCHY_PANEL_LOCATION), // 23
    SlotAccounting::ConstDefault("0"),                       // 24
    SlotAccounting::ConstDefault("0"),                       // 25
    SlotAccounting::ConstDefault("0"),                       // 26
    SlotAccounting::ConstDefault("0"),                       // 27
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
                slot: 23,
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
// Form InputField fields (rev 48 tail slot 0)
// ---------------------------------------------------------------------------

pub const F_INPUT_AUTO_MARK_INCOMPLETE: FieldId = FieldId("AutoMarkIncomplete");
pub const F_INPUT_MARK_REQUIRED_COMPLETE: FieldId = FieldId("MarkRequiredComplete");

const INPUT_SLOTS_V8_3: &[SlotAccounting] = &[SlotAccounting::RevisionTag];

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
        revision_tag: "40",
        arity: 1,
        slots: INPUT_SLOTS_V8_3,
    },
    fields: INPUT_FIELDS_V8_3_27,
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

const INPUT_SLOTS_V48_TAIL: &[SlotAccounting] =
    &[SlotAccounting::Field(F_INPUT_MARK_REQUIRED_COMPLETE)];

const INPUT_DELTA_V8_5_1: &[DeltaField] = &[DeltaField {
    spec: FieldSpec {
        id: F_INPUT_MARK_REQUIRED_COMPLETE,
        value_kind: ValueKind::Enum(&TRI_STATE_VALUES),
        min_profile: ProfileId::V8_5_1,
        brace: BraceSlot::FormItemTail {
            revision: "48",
            slot: 0,
            tail_len: 1,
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
}];

pub const INPUT_FIELD_DELTAS: &[ProfileDelta] = &[ProfileDelta {
    profile: ProfileId::V8_5_1,
    revision_override: Some(RevisionSpec {
        revision_tag: "48",
        arity: 1,
        slots: INPUT_SLOTS_V48_TAIL,
    }),
    added_fields: INPUT_DELTA_V8_5_1,
    override_fields: &[],
    compatibility_rules: &[],
}];
