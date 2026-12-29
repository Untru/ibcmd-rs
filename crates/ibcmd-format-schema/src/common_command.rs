//! Versioned wire layout and EDT class model for `CommonCommand`.
//!
//! EDT class hierarchy (`MdClass.xcore`):
//! `CommonCommand extends BasicCommand extends MdObject`.
//! `BasicCommand` is abstract and owns the shared command properties; the
//! concrete `CommonCommand` adds `IncludeHelpInContents` and the external
//! `Help` marker. The resolved schema inherits the header fields from
//! `MdObject` and the command fields from `BasicCommand`.
//!
//! The reader accepts every historical record revision and projects it into
//! the canonical current revision. Two coordinates of the descriptor wrapper
//! are versioned together here; neither is a separate metadata class:
//!
//! * wrapper flag `0` (8.2) or `1` (8.3.12+);
//! * details record revision `7` (8.2, no server behaviour slot), `8`
//!   (8.3.12–8.3.15, same member count), `9` (current 8.3.17+, appends
//!   `OnMainServerUnavailableBehavior`).
//!
//! The `MdObject` header revisions V0–V3 are handled by `ibcmd-ir`, and the
//! nested `Picture` record has its own versioned codec
//! (`ibcmd_format_schema::picture`).

use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
    TransientField,
};
use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    ObjectKind, ProfileDelta, ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind,
    ValueMap, XmlBinding, XmlEmptyStyle,
};

pub const KIND: &str = "CommonCommand";
pub const SOURCE_FOLDER: &str = "CommonCommands";

/// Defaults the adopted-object encoder writes for commands when the source XML
/// omitted these uncontrolled properties.
pub const ADOPTED_DEFAULT_PROPERTIES: &[(&str, &str)] = &[
    ("Group", "0:00000000-0000-0000-0000-000000000000"),
    ("Representation", "Auto"),
    ("Picture", ""),
    ("ParameterUseMode", "Single"),
    ("OnMainServerUnavalableBehavior", "Auto"),
    ("ModifiesData", "false"),
    ("IncludeHelpInContents", "false"),
];

/// The `CommonCommand` class UUID stored in the descriptor identity tuple.
pub const COMMON_COMMAND_CLASS: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";
/// The `CatalogCommand` class UUID (`MdClass.xcore`).
pub const CATALOG_COMMAND_CLASS: &str = "4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6";
/// The `DocumentCommand` class UUID (`MdClass.xcore`).
pub const DOCUMENT_COMMAND_CLASS: &str = "b544fc6a-2ba3-4885-8fb2-cb289fb6d65e";
/// The `InformationRegisterCommand` class UUID (`MdClass.xcore`).
pub const INFORMATION_REGISTER_COMMAND_CLASS: &str = "b44ba719-945c-445c-8aab-1088fa4df16e";
/// The `AccumulationRegisterCommand` class UUID (`MdClass.xcore`).
pub const ACCUMULATION_REGISTER_COMMAND_CLASS: &str = "99f328af-a77f-4572-a2d8-80ed20c81890";
/// The `AccountingRegisterCommand` class UUID (`MdClass.xcore`).
pub const ACCOUNTING_REGISTER_COMMAND_CLASS: &str = "7162da60-f7fe-4d78-ad5d-e31700f9af18";
/// The `CalculationRegisterCommand` class UUID (`MdClass.xcore`).
pub const CALCULATION_REGISTER_COMMAND_CLASS: &str = "acdf0f11-2d59-4e37-9945-c6721871a8fe";
/// The `TableCommand` (`ExternalDataSourceTableCommand`) class UUID (`MdClass.xcore`).
pub const EXTERNAL_DATA_SOURCE_TABLE_COMMAND_CLASS: &str = "5bb6f09e-5d80-41f6-8070-9faa4d15b69b";
/// The `CubeCommand` (`ExternalDataSourceCubeCommand`) class UUID (`MdClass.xcore`).
pub const EXTERNAL_DATA_SOURCE_CUBE_COMMAND_CLASS: &str = "4ee40ec7-3469-439f-adb4-aa26ce2d3ec3";
/// The `DimensionTableCommand` class UUID (`MdClass.xcore`).
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND_CLASS: &str =
    "8352a2a3-943d-43a2-95d9-1c592b1d337d";
/// Namespace prefix of a `CommandGroup` metadata reference.
pub const COMMAND_GROUP_REFERENCE_PREFIX: &str = "CommandGroup.";
/// Explicit stored UUID fallback in the descriptor XML vocabulary.
pub const EXPLICIT_UUID_REFERENCE_PREFIX: &str = "0:";

/// Current wrapper flag in `{2,{flag,{2,uuid,class},details}}`.
pub const CURRENT_WRAPPER_TAG: &str = "1";
/// Current details record revision.
pub const CURRENT_DETAILS_TAG: &str = "9";

/// One observed `CommonCommand` record revision: wrapper coordinates and the
/// details tuple shape they carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordRevision {
    pub wrapper_tag: &'static str,
    pub details_tag: &'static str,
    pub details_members: usize,
    pub has_server_behavior: bool,
    pub details_spec: RevisionSpec,
}

/// Details tuple layout of historical revisions `7` and `8` (12 members, no
/// `OnMainServerUnavalableBehavior`).
pub const DETAILS_REV_7_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_REPRESENTATION),
    SlotAccounting::Field(F_TOOLTIP),
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::Field(F_SHORTCUT),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_GROUP),
    SlotAccounting::Field(F_COMMAND_PARAMETER_TYPE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_MODIFIES_DATA),
    SlotAccounting::Field(F_PARAMETER_USE_MODE),
];

/// Observed revisions in ascending order. Oldest: 8.2 wrapper `0`, details
/// `7`; 8.3.12: wrapper `1`, details `7`; 8.3.15: wrapper `1`, details `8`;
/// 8.3.17+: wrapper `1`, details `9`.
pub const RECORD_REVISIONS: &[RecordRevision] = &[
    RecordRevision {
        wrapper_tag: "0",
        details_tag: "7",
        details_members: 12,
        has_server_behavior: false,
        details_spec: RevisionSpec {
            revision_tag: "7",
            arity: 12,
            slots: DETAILS_REV_7_SLOTS,
        },
    },
    RecordRevision {
        wrapper_tag: "1",
        details_tag: "7",
        details_members: 12,
        has_server_behavior: false,
        details_spec: RevisionSpec {
            revision_tag: "7",
            arity: 12,
            slots: DETAILS_REV_7_SLOTS,
        },
    },
    RecordRevision {
        wrapper_tag: "1",
        details_tag: "8",
        details_members: 12,
        has_server_behavior: false,
        details_spec: RevisionSpec {
            revision_tag: "8",
            arity: 12,
            slots: DETAILS_REV_7_SLOTS,
        },
    },
    RecordRevision {
        wrapper_tag: "1",
        details_tag: "9",
        details_members: 13,
        has_server_behavior: true,
        details_spec: RevisionSpec {
            revision_tag: CURRENT_DETAILS_TAG,
            arity: 13,
            slots: DETAILS_REV_9_SLOTS,
        },
    },
];

pub fn record_revision(wrapper_tag: &str, details_tag: &str) -> Option<&'static RecordRevision> {
    RECORD_REVISIONS
        .iter()
        .find(|revision| revision.wrapper_tag == wrapper_tag && revision.details_tag == details_tag)
}

// Details tuple slots, shared by the reader and writer.
pub const DETAILS_REVISION_SLOT: usize = 0;
pub const DETAILS_PICTURE_SLOT: usize = 1;
pub const DETAILS_REPRESENTATION_SLOT: usize = 2;
pub const DETAILS_TOOLTIP_SLOT: usize = 3;
pub const DETAILS_FLAG_SLOT: usize = 4;
pub const DETAILS_SHORTCUT_SLOT: usize = 5;
pub const DETAILS_HELP_SLOT: usize = 6;
pub const DETAILS_GROUP_SLOT: usize = 7;
pub const DETAILS_PARAMETER_TYPE_SLOT: usize = 8;
pub const DETAILS_HEADER_SLOT: usize = 9;
pub const DETAILS_MODIFIES_DATA_SLOT: usize = 10;
pub const DETAILS_USE_MODE_SLOT: usize = 11;
pub const DETAILS_SERVER_BEHAVIOR_SLOT: usize = 12;

// ---------------------------------------------------------------------------
// Schema enums
// ---------------------------------------------------------------------------

/// `ButtonRepresentation` (`BasicCommand.representation`).
pub const REPRESENTATION_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Text"),
        edt: Some("Text"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Picture"),
        edt: Some("Picture"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("PictureAndText"),
        edt: Some("PictureAndText"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
]);

/// `CommandParameterUseMode` (`BasicCommand.parameterUseMode`).
pub const PARAMETER_USE_MODE_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Single"),
        edt: Some("Single"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Multiple"),
        edt: Some("Multiple"),
    },
]);

/// `OnMainServerUnavalableBehavior` (`BasicCommand.onMainServerUnavalableBehavior`,
/// since 8.3.16). The attribute name and tag keep the platform misspelling.
pub const ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Auto"),
        edt: Some("Auto"),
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

// ---------------------------------------------------------------------------
// Field ids
// ---------------------------------------------------------------------------

pub const F_GROUP: FieldId = FieldId("BasicCommand.Group");
pub const F_COMMAND_PARAMETER_TYPE: FieldId = FieldId("BasicCommand.CommandParameterType");
pub const F_REPRESENTATION: FieldId = FieldId("BasicCommand.Representation");
pub const F_TOOLTIP: FieldId = FieldId("BasicCommand.ToolTip");
pub const F_PICTURE: FieldId = FieldId("BasicCommand.Picture");
pub const F_SHORTCUT: FieldId = FieldId("BasicCommand.Shortcut");
pub const F_PARAMETER_USE_MODE: FieldId = FieldId("BasicCommand.ParameterUseMode");
pub const F_MODIFIES_DATA: FieldId = FieldId("BasicCommand.ModifiesData");
pub const F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR: FieldId =
    FieldId("BasicCommand.OnMainServerUnavalableBehavior");

pub const F_INCLUDE_HELP_IN_CONTENTS: FieldId = FieldId("CommonCommand.IncludeHelpInContents");

const BASIC_COMMAND_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        id: F_GROUP,
        property_id: Some("482411f7-457f-4889-a7c9-9adbfb1c7bd4"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::CommandGroup,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Group",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "group",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::CommandGroupReference),
    },
    FieldSpec {
        id: F_COMMAND_PARAMETER_TYPE,
        property_id: Some("7d14f63a-87e8-4188-a28b-02da93f6bcbd"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::TypeDescription,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "CommandParameterType",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "commandParameterType",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::ParameterType),
    },
    FieldSpec {
        id: F_REPRESENTATION,
        property_id: Some("a5085b15-9218-4da8-b2e1-3c5d357b9f82"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&REPRESENTATION_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Representation",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Text"),
        },
        edt: Some(EdtBinding {
            tag: "representation",
            implicit_default: Some("Text"),
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::Representation),
    },
    FieldSpec {
        id: F_TOOLTIP,
        property_id: Some("4c3288f7-2704-4f31-9bf3-4b8e8e080682"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Localized,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ToolTip",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "toolTip",
            implicit_default: None,
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::ToolTip),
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
        si: Some(crate::SiProjection::Picture),
    },
    FieldSpec {
        id: F_SHORTCUT,
        property_id: Some("7f647b00-8821-4452-b29c-0e953d757fde"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Shortcut,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "Shortcut",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: None,
        },
        edt: Some(EdtBinding {
            tag: "shortcut",
            implicit_default: Some(""),
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::Shortcut),
    },
    FieldSpec {
        id: F_PARAMETER_USE_MODE,
        property_id: Some("5aa63d14-f91f-4329-9cc2-03d9dfd84146"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&PARAMETER_USE_MODE_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ParameterUseMode",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Single"),
        },
        edt: Some(EdtBinding {
            tag: "parameterUseMode",
            implicit_default: Some("Single"),
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::ParameterUseMode),
    },
    FieldSpec {
        id: F_MODIFIES_DATA,
        property_id: Some("39588d76-1919-4761-a171-771b67b44ee8"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Bool,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "ModifiesData",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("false"),
        },
        edt: Some(EdtBinding {
            tag: "modifiesData",
            implicit_default: Some("false"),
            list_mode: EdtListMode::None,
        }),
        si: Some(crate::SiProjection::ModifiesData),
    },
    FieldSpec {
        id: F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
        property_id: Some("4994a976-b6d8-4efa-9484-2891e0d31f80"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::Enum(&ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_VALUES),
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "OnMainServerUnavalableBehavior",
            namespace: None,
            empty_style: XmlEmptyStyle::SelfClosing,
            default_xml: Some("Auto"),
        },
        edt: Some(EdtBinding {
            tag: "onMainServerUnavalableBehavior",
            implicit_default: Some("Auto"),
            list_mode: EdtListMode::None,
        }),
        si: None,
    },
];

const COMMON_COMMAND_OWN_FIELDS: &[FieldSpec] = &[FieldSpec {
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
    si: Some(crate::SiProjection::IncludeHelpInContents),
}];

const COMMON_COMMAND_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_GROUP,
    F_REPRESENTATION,
    F_TOOLTIP,
    F_PICTURE,
    F_SHORTCUT,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_COMMAND_PARAMETER_TYPE,
    F_PARAMETER_USE_MODE,
    F_MODIFIES_DATA,
    F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
];

/// EDT physical emission order (`CommonCommand` EDT projection; differs from
/// the dense Designer XML order).
const COMMON_COMMAND_EDT_ORDER: &[FieldId] = &[
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_OBJECT_BELONGING,
    F_EXTENDED_OBJECT,
    F_GROUP,
    F_COMMAND_PARAMETER_TYPE,
    F_PARAMETER_USE_MODE,
    F_MODIFIES_DATA,
    F_REPRESENTATION,
    F_TOOLTIP,
    F_PICTURE,
    F_SHORTCUT,
    F_INCLUDE_HELP_IN_CONTENTS,
    F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
];

/// `BasicCommand extends MdObject` (abstract).
pub const BASIC_COMMAND: ClassSchema = ClassSchema {
    class: MdClass::BasicCommand,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_COMMAND_FIELDS,
    transient: &[TransientField {
        id: FieldId("BasicCommand.CommandModule"),
        property_id: Some(COMMON_COMMAND_CLASS),
        edt_tag: "commandModule",
        xml_tag: Some("CommandModule"),
    }],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `CommonCommand extends BasicCommand`.
pub const COMMON_COMMAND: ClassSchema = ClassSchema {
    class: MdClass::CommonCommand,
    parents: &[MdClass::BasicCommand],
    is_abstract: false,
    header: None,
    fields: COMMON_COMMAND_OWN_FIELDS,
    transient: &[
        TransientField {
            id: FieldId("CommonCommand.Help"),
            property_id: Some("038b5c85-fb1c-4082-9c4c-e69f8928bf3a"),
            edt_tag: "help",
            xml_tag: Some("Help"),
        },
        TransientField {
            id: FieldId("CommonCommand.SuppressObject"),
            property_id: Some("9885aeff-a1aa-4f00-947e-1a0e7156a113"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(COMMON_COMMAND_XML_ORDER),
    edt_order: Some(COMMON_COMMAND_EDT_ORDER),
};

/// Details tuple layout of the current record: revision `9`, 13 members.
const DETAILS_REV_9_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_REPRESENTATION),
    SlotAccounting::Field(F_TOOLTIP),
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::Field(F_SHORTCUT),
    SlotAccounting::Field(F_INCLUDE_HELP_IN_CONTENTS),
    SlotAccounting::Field(F_GROUP),
    SlotAccounting::Field(F_COMMAND_PARAMETER_TYPE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_MODIFIES_DATA),
    SlotAccounting::Field(F_PARAMETER_USE_MODE),
    SlotAccounting::Field(F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR),
];

pub const BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CommonCommand,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: CURRENT_DETAILS_TAG,
        arity: 13,
        slots: DETAILS_REV_9_SLOTS,
    },
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

/// Designer XML `<Properties>` order for owned commands (`CatalogCommand`,
/// `DocumentCommand`): inherits `BasicCommand` without `IncludeHelpInContents`.
/// Owned commands emit parameter fields (`CommandParameterType`, `ParameterUseMode`,
/// `ModifiesData`) before presentation fields (`Representation`, `ToolTip`,
/// `Picture`, `Shortcut`).
const OWNED_COMMAND_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_GROUP,
    F_COMMAND_PARAMETER_TYPE,
    F_PARAMETER_USE_MODE,
    F_MODIFIES_DATA,
    F_REPRESENTATION,
    F_TOOLTIP,
    F_PICTURE,
    F_SHORTCUT,
    F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
];

/// EDT `.mdo` emission order for owned commands.
const OWNED_COMMAND_EDT_ORDER: &[FieldId] = &[
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_OBJECT_BELONGING,
    F_EXTENDED_OBJECT,
    F_GROUP,
    F_COMMAND_PARAMETER_TYPE,
    F_PARAMETER_USE_MODE,
    F_MODIFIES_DATA,
    F_REPRESENTATION,
    F_TOOLTIP,
    F_PICTURE,
    F_SHORTCUT,
    F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
];

const fn owned_command_class(class: MdClass) -> ClassSchema {
    ClassSchema {
        class,
        parents: &[MdClass::BasicCommand],
        is_abstract: false,
        header: None,
        fields: &[],
        transient: &[],
        produced_types: &[],
        inline_children: &[],
        xml_order: Some(OWNED_COMMAND_XML_ORDER),
        edt_order: Some(OWNED_COMMAND_EDT_ORDER),
    }
}

/// `CatalogCommand extends BasicCommand` (reuses `BasicCommand` with zero duplication).
pub const CATALOG_COMMAND: ClassSchema = owned_command_class(MdClass::CatalogCommand);
/// `DocumentCommand extends BasicCommand` (reuses `BasicCommand` with zero duplication).
pub const DOCUMENT_COMMAND: ClassSchema = owned_command_class(MdClass::DocumentCommand);
pub const INFORMATION_REGISTER_COMMAND: ClassSchema =
    owned_command_class(MdClass::InformationRegisterCommand);
pub const ACCUMULATION_REGISTER_COMMAND: ClassSchema =
    owned_command_class(MdClass::AccumulationRegisterCommand);
pub const ACCOUNTING_REGISTER_COMMAND: ClassSchema =
    owned_command_class(MdClass::AccountingRegisterCommand);
pub const CALCULATION_REGISTER_COMMAND: ClassSchema =
    owned_command_class(MdClass::CalculationRegisterCommand);
pub const EXTERNAL_DATA_SOURCE_TABLE_COMMAND: ClassSchema =
    owned_command_class(MdClass::ExternalDataSourceTableCommand);
pub const EXTERNAL_DATA_SOURCE_CUBE_COMMAND: ClassSchema =
    owned_command_class(MdClass::ExternalDataSourceCubeCommand);
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND: ClassSchema =
    owned_command_class(MdClass::ExternalDataSourceDimensionTableCommand);

/// `FilterCriterionCommand extends BasicCommand` (reuses `BasicCommand` with zero duplication).
pub const FILTER_CRITERION_COMMAND: ClassSchema = ClassSchema {
    class: MdClass::FilterCriterionCommand,
    parents: &[MdClass::BasicCommand],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(OWNED_COMMAND_XML_ORDER),
    edt_order: Some(OWNED_COMMAND_EDT_ORDER),
};

/// Owned command details tuple (revisions `7`/`8`, 12 slots): slot 6 is always `0`.
pub const OWNED_DETAILS_REV_7_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_REPRESENTATION),
    SlotAccounting::Field(F_TOOLTIP),
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::Field(F_SHORTCUT),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::Field(F_GROUP),
    SlotAccounting::Field(F_COMMAND_PARAMETER_TYPE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_MODIFIES_DATA),
    SlotAccounting::Field(F_PARAMETER_USE_MODE),
];

/// Owned command details tuple (revision `9`, 13 slots): slot 6 is always `0`.
pub const OWNED_DETAILS_REV_9_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::Field(F_PICTURE),
    SlotAccounting::Field(F_REPRESENTATION),
    SlotAccounting::Field(F_TOOLTIP),
    SlotAccounting::ConstDefault("1"),
    SlotAccounting::Field(F_SHORTCUT),
    SlotAccounting::ConstDefault("0"),
    SlotAccounting::Field(F_GROUP),
    SlotAccounting::Field(F_COMMAND_PARAMETER_TYPE),
    SlotAccounting::Header,
    SlotAccounting::Field(F_MODIFIES_DATA),
    SlotAccounting::Field(F_PARAMETER_USE_MODE),
    SlotAccounting::Field(F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR),
];

/// Observed owned command revisions (`7`, `8`, `9`).
pub const OWNED_RECORD_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: CURRENT_DETAILS_TAG,
        arity: 13,
        slots: OWNED_DETAILS_REV_9_SLOTS,
    },
    RevisionSpec {
        revision_tag: "8",
        arity: 12,
        slots: OWNED_DETAILS_REV_7_SLOTS,
    },
    RevisionSpec {
        revision_tag: "7",
        arity: 12,
        slots: OWNED_DETAILS_REV_7_SLOTS,
    },
];

pub fn owned_record_revision(details_tag: &str, arity: usize) -> Option<&'static RevisionSpec> {
    OWNED_RECORD_REVISIONS
        .iter()
        .find(|spec| spec.revision_tag == details_tag && spec.arity == arity)
}

pub const EXCHANGE_PLAN_COMMAND: ClassSchema = owned_command_class(MdClass::ExchangePlanCommand);
pub const CHART_OF_CHARACTERISTIC_TYPES_COMMAND: ClassSchema =
    owned_command_class(MdClass::ChartOfCharacteristicTypesCommand);
pub const CHART_OF_ACCOUNTS_COMMAND: ClassSchema =
    owned_command_class(MdClass::ChartOfAccountsCommand);
pub const CHART_OF_CALCULATION_TYPES_COMMAND: ClassSchema =
    owned_command_class(MdClass::ChartOfCalculationTypesCommand);
pub const BUSINESS_PROCESS_COMMAND: ClassSchema =
    owned_command_class(MdClass::BusinessProcessCommand);
pub const TASK_COMMAND: ClassSchema = owned_command_class(MdClass::TaskCommand);
pub const ENUM_COMMAND: ClassSchema = owned_command_class(MdClass::EnumCommand);
pub const DOCUMENT_JOURNAL_COMMAND: ClassSchema =
    owned_command_class(MdClass::DocumentJournalCommand);
pub const REPORT_COMMAND: ClassSchema = owned_command_class(MdClass::ReportCommand);
pub const DATA_PROCESSOR_COMMAND: ClassSchema = owned_command_class(MdClass::DataProcessorCommand);

const fn owned_command_base(kind: ObjectKind) -> BaseObjectSchema {
    BaseObjectSchema {
        kind,
        base_profile: ProfileId::V8_3_27,
        revision: OWNED_RECORD_REVISIONS[0],
        fields: &[],
        child_collection_class: None,
        child_xml_tag: None,
        child_edt_tag: None,
    }
}

pub const CATALOG_COMMAND_BASE: BaseObjectSchema = owned_command_base(ObjectKind::CatalogCommand);
pub const DOCUMENT_COMMAND_BASE: BaseObjectSchema = owned_command_base(ObjectKind::DocumentCommand);
pub const EXCHANGE_PLAN_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ExchangePlanCommand);
pub const CHART_OF_CHARACTERISTIC_TYPES_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ChartOfCharacteristicTypesCommand);
pub const CHART_OF_ACCOUNTS_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ChartOfAccountsCommand);
pub const CHART_OF_CALCULATION_TYPES_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ChartOfCalculationTypesCommand);
pub const BUSINESS_PROCESS_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::BusinessProcessCommand);
pub const TASK_COMMAND_BASE: BaseObjectSchema = owned_command_base(ObjectKind::TaskCommand);
pub const ENUM_COMMAND_BASE: BaseObjectSchema = owned_command_base(ObjectKind::EnumCommand);
pub const DOCUMENT_JOURNAL_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::DocumentJournalCommand);
pub const REPORT_COMMAND_BASE: BaseObjectSchema = owned_command_base(ObjectKind::ReportCommand);
pub const DATA_PROCESSOR_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::DataProcessorCommand);

pub const FILTER_CRITERION_COMMAND_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::FilterCriterionCommand,
    base_profile: ProfileId::V8_3_27,
    revision: OWNED_RECORD_REVISIONS[0],
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};
pub const INFORMATION_REGISTER_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::InformationRegisterCommand);
pub const ACCUMULATION_REGISTER_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::AccumulationRegisterCommand);
pub const ACCOUNTING_REGISTER_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::AccountingRegisterCommand);
pub const CALCULATION_REGISTER_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::CalculationRegisterCommand);
pub const EXTERNAL_DATA_SOURCE_TABLE_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ExternalDataSourceTableCommand);
pub const EXTERNAL_DATA_SOURCE_CUBE_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ExternalDataSourceCubeCommand);
pub const EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND_BASE: BaseObjectSchema =
    owned_command_base(ObjectKind::ExternalDataSourceDimensionTableCommand);

pub const DELTAS: &[ProfileDelta] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_command_subclasses_emit_parameter_fields_before_presentation() {
        for schema in [
            &ENUM_COMMAND,
            &EXCHANGE_PLAN_COMMAND,
            &CHART_OF_ACCOUNTS_COMMAND,
            &BUSINESS_PROCESS_COMMAND,
            &TASK_COMMAND,
            &DOCUMENT_JOURNAL_COMMAND,
            &REPORT_COMMAND,
            &DATA_PROCESSOR_COMMAND,
        ] {
            let order = schema.xml_order.expect("owned command declares xml_order");
            let param_idx = order
                .iter()
                .position(|id| *id == F_PARAMETER_USE_MODE)
                .unwrap();
            let modifies_idx = order.iter().position(|id| *id == F_MODIFIES_DATA).unwrap();
            let repr_idx = order.iter().position(|id| *id == F_REPRESENTATION).unwrap();
            assert!(param_idx < repr_idx && modifies_idx < repr_idx);
        }
    }
}
