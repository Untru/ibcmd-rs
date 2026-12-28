//! Declarative schema and class model for `Subsystem` metadata objects.
//!
//! EDT class hierarchy (`MdClass.xcore`): `Subsystem extends MdObject`.
//! Header fields are inherited from `MdObject`; the class declares only its
//! six own persisted properties and marks `help`, `commandInterface`, and
//! `suppressObject` transient.
//!
//! Single source of truth across:
//! - CF/1CD/SQL brace row (`{1,{20|21|22,<header>,help,{0,0},in_ci,<picture>,<explanation>,<content>[,use_one]},1,{37f2fa9a-...,K,<uuids>}}`)
//! - Designer XML (`2.20`, `2.21`, `2.22`)
//! - EDT `Subsystem.mdo`
//! - `.si` service caches (`1a621f0f`, `c4629235`, `c40aafd6`, `facbfffe`)

use crate::md_object::{ClassSchema, MdClass, TransientField};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, FieldId, FieldSpec,
    HELP_PICTURE_CLASS_ID, ObjectKind, ProfileDelta, ProfileId, RevisionSpec,
    SUBSYSTEM_CHILD_COLLECTION_ID, SchemaRevision, SiProjection, SlotAccounting, ValueKind,
    XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "Subsystem";
pub const SOURCE_FOLDER: &str = "Subsystems";

/// Current revision tag of the `Subsystem` owner record.
pub const RECORD_REVISION_TAG: &str = "22";

/// Uncontrolled property defaults the adopted-object encoder writes when the
/// source XML omitted them (measured in 8.3.27.2214).
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[
    ("IncludeHelpInContents", "true"),
    ("IncludeInCommandInterface", "true"),
    ("Picture", ""),
];

/// Header fields inherited from `MdObject`, re-exported for callers.
pub use crate::md_object::{F_COMMENT, F_NAME, F_SYNONYM};

pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("Subsystem.IncludeHelpInContents");
pub const F_INCLUDE_IN_COMMAND_INTERFACE: FieldId = FieldId("Subsystem.IncludeInCommandInterface");
pub const F_USE_ONE_COMMAND: FieldId = FieldId("Subsystem.UseOneCommand");
pub const F_EXPLANATION: FieldId = FieldId("Subsystem.Explanation");
pub const F_PICTURE: FieldId = FieldId("Subsystem.Picture");
pub const F_CONTENT: FieldId = FieldId("Subsystem.Content");

/// Historical 8-member layout (`rev 20` and 8-member `rev 21`, before `UseOneCommand`).
pub const SLOTS_V20: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Header,
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::ConstDefault("{0,0}"),
    SlotAccounting::Field(F_INCLUDE_IN_COMMAND_INTERFACE),
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_EXPLANATION),
    SlotAccounting::Field(F_CONTENT),
];

/// Current 9-member layout (`rev 22`, and 9-member `rev 21` carrying `UseOneCommand`).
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

/// Observed `Subsystem` owner record revisions in ascending order.
pub const RECORD_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "20",
        arity: 8,
        slots: SLOTS_V20,
    },
    RevisionSpec {
        revision_tag: "21",
        arity: 8,
        slots: SLOTS_V20,
    },
    RevisionSpec {
        revision_tag: "21",
        arity: 9,
        slots: SLOTS_V22,
    },
    RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 9,
        slots: SLOTS_V22,
    },
];

pub fn record_revision(tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == tag && spec.arity == arity)
}

const OWN_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_INCLUDE_HELP_IN_CONTENTS,
        property_id: Some("1f2b167a-25fe-4f47-8710-933567dfa7d9"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("5e3f7fa0-5dd7-4f18-aca7-7132bab274ed"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("0e30a46e-01c4-4fb7-876d-41c1ddf36b66"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("719346a1-02d5-4311-a141-4d22470a7ac3"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("58e51e5d-aee0-41ea-89c0-b0962a74d237"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Picture,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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
        property_id: Some("c6690627-40cf-4741-8719-4e7feb832b84"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::DesignTimeRefList {
            expected_kind: None,
        },
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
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

/// Class descriptor: `Subsystem extends MdObject`.
pub const SUBSYSTEM: ClassSchema = ClassSchema {
    class: MdClass::Subsystem,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("Subsystem.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("Subsystem.CommandInterface"),
            property_id: Some("7f676314-716a-4d54-8335-a71a3857b21c"),
            edt_tag: "commandInterface",
            xml_tag: Some("CommandInterface"),
        },
        TransientField {
            id: FieldId("Subsystem.SuppressObject"),
            property_id: Some("957ebb98-f305-43e0-a3af-69b2d71c3ed7"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Subsystem,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: RECORD_REVISION_TAG,
        arity: 9,
        slots: SLOTS_V22,
    },
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: Some(SUBSYSTEM_CHILD_COLLECTION_ID),
    child_xml_tag: Some("Subsystem"),
    child_edt_tag: Some("subsystems"),
};

/// `Subsystem` wire layout is identical across `8.3.27`, `8.5.1`, and `8.5.4`.
pub const DELTAS: &[ProfileDelta] = &[];
