//! Declarative schema for `Subsystem` (`rev 22`, 9-field payload).
//!
//! Single source of truth across:
//! - CF/1CD/SQL brace row (`{1,{22,<header>,help,{0,0},in_ci,<picture>,<explanation>,<content>,use_one},1,{37f2fa9a-...,K,<uuids>}}`)
//! - Designer XML (`2.20`, `2.21`, `2.22`)
//! - EDT `Subsystem.mdo`
//! - `.si` service caches (`1a621f0f`, `c4629235`, `c40aafd6`, `facbfffe`)

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec,
    HELP_PICTURE_CLASS_ID, ObjectKind, ProfileDelta, ProfileId, RevisionSpec,
    SUBSYSTEM_CHILD_COLLECTION_ID, SiProjection, SlotAccounting, ValueKind, XmlBinding,
    XmlEmptyStyle,
};

pub const F_NAME: FieldId = FieldId("Name");
pub const F_SYNONYM: FieldId = FieldId("Synonym");
pub const F_COMMENT: FieldId = FieldId("Comment");
pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("IncludeHelpInContents");
pub const F_INCLUDE_IN_COMMAND_INTERFACE: FieldId = FieldId("IncludeInCommandInterface");
pub const F_USE_ONE_COMMAND: FieldId = FieldId("UseOneCommand");
pub const F_EXPLANATION: FieldId = FieldId("Explanation");
pub const F_PICTURE: FieldId = FieldId("Picture");
pub const F_CONTENT: FieldId = FieldId("Content");

const SLOTS_V22: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::ConstDefault("{0,0}"),
    SlotAccounting::Field(F_INCLUDE_IN_COMMAND_INTERFACE),
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_CONTENT),
    SlotAccounting::Field(F_USE_ONE_COMMAND),
];

const FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_NAME,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderName,
        xml: XmlBinding {
            tag: "Name",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "name",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_SYNONYM,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderSynonym,
        xml: XmlBinding {
            tag: "Synonym",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "synonym",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_COMMENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Str,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::HeaderComment,
        xml: XmlBinding {
            tag: "Comment",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "comment",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
    FieldSpec {
        id: F_INCLUDE_HELP_IN_CONTENTS,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(2),
        xml: XmlBinding {
            tag: "IncludeHelpInContents",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "includeHelpInContents",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: Some(SiProjection::RegistryFlag { bit: 0 }),
    },
    FieldSpec {
        id: F_INCLUDE_IN_COMMAND_INTERFACE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(4),
        xml: XmlBinding {
            tag: "IncludeInCommandInterface",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "includeInCommandInterface",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: Some(SiProjection::RegistryFlag { bit: 1 }),
    },
    FieldSpec {
        id: F_USE_ONE_COMMAND,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(8),
        xml: XmlBinding {
            tag: "UseOneCommand",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "useOneCommand",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: Some(SiProjection::SubsystemUseOneCommand),
    },
    FieldSpec {
        id: F_EXPLANATION,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(6),
        xml: XmlBinding {
            tag: "Explanation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "explanation",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: Some(SiProjection::SynonymsExplanation),
    },
    FieldSpec {
        id: F_PICTURE,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::Picture,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(5),
        xml: XmlBinding {
            tag: "Picture",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "picture",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: Some(SiProjection::HelpProperty {
            id: "12",
            class_uuid: HELP_PICTURE_CLASS_ID,
        }),
    },
    FieldSpec {
        id: F_CONTENT,
        property_id: None,
        since: crate::SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::Tuple(7),
        xml: XmlBinding {
            tag: "Content",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "content",
            implicit_default: None,
            list_mode: EdtListMode::RepeatedSibling,
        }),
        si: Some(SiProjection::SubsystemContentReversed),
    },
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Subsystem,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "22",
        arity: 9,
        slots: SLOTS_V22,
    },
    fields: FIELDS,
    child_collection_class: Some(SUBSYSTEM_CHILD_COLLECTION_ID),
    child_xml_tag: Some("Subsystem"),
    child_edt_tag: Some("subsystems"),
};

/// `Subsystem` wire layout is identical across `8.3.27`, `8.5.1`, and `8.5.4`.
pub const DELTAS: &[ProfileDelta] = &[];
