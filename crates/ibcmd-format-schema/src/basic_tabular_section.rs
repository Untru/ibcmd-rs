//! Declarative class hierarchy and wire revisions for tabular sections
//! (`BasicTabularSection`, `DbObjectTabularSection`,
//! `HierarchicalDbObjectTabularSection`, `CatalogTabularSection`,
//! `DocumentTabularSection`).
//!
//! Mirrors EDT 2026.1 `MdClass.xcore`:
//! - `abstract class BasicTabularSection extends MdObject`
//! - `abstract class DbObjectTabularSection extends BasicTabularSection`
//! - `abstract class HierarchicalDbObjectTabularSection extends DbObjectTabularSection`
//! - `class CatalogTabularSection extends HierarchicalDbObjectTabularSection`
//! - `class DocumentTabularSection extends DbObjectTabularSection`

use crate::basic_db_object::{
    TS_ATTRIBUTES_COLLECTION_CLASS, enum_field, int_field, localized_field,
};
use crate::basic_feature::{ATTRIBUTE_USE_VALUES, FILL_CHECKING_VALUES};
use crate::md_object::{
    ClassSchema, F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass,
};
use crate::{
    BaseObjectSchema, BraceSlot, FieldId, FieldSpec, ObjectKind, ProducedTypeSpec, ProfileDelta,
    ProfileId, RevisionSpec, SchemaRevision, SlotAccounting, ValueKind, XmlBinding, XmlEmptyStyle,
};

// ---------------------------------------------------------------------------
// Field IDs (`MdClass.xcore` lines 1091-1206)
// ---------------------------------------------------------------------------

pub const F_TOOL_TIP: FieldId = FieldId("BasicTabularSection.ToolTip");
pub const F_FILL_CHECKING: FieldId = FieldId("BasicTabularSection.FillChecking");
pub const F_STANDARD_ATTRIBUTES: FieldId = FieldId("BasicTabularSection.StandardAttributes");
pub const F_LINE_NUMBER_LENGTH: FieldId = FieldId("DbObjectTabularSection.LineNumberLength");
pub const F_USE: FieldId = FieldId("HierarchicalDbObjectTabularSection.Use");

const BASIC_TABULAR_SECTION_FIELDS: &[FieldSpec] = &[
    localized_field(
        F_TOOL_TIP,
        "4690ff70-e3fa-4914-9127-6a9acc5fc949",
        "ToolTip",
        "toolTip",
    ),
    enum_field(
        F_FILL_CHECKING,
        "2723eb98-b4c1-498a-a6f3-70444757902f",
        &FILL_CHECKING_VALUES,
        "FillChecking",
        "fillChecking",
        "DontCheck",
        "DontCheck",
    ),
    FieldSpec {
        id: F_STANDARD_ATTRIBUTES,
        property_id: Some("03f171e8-326f-41c6-9fa5-932a0b12cddf"),
        since: SchemaRevision::V3,
        value_kind: ValueKind::StandardAttributes,
        min_profile: ProfileId::V8_3_27,
        brace: BraceSlot::RecordField,
        xml: XmlBinding {
            tag: "StandardAttributes",
            namespace: None,
            empty_style: XmlEmptyStyle::OmitWhenEmpty,
            default_xml: None,
        },
        edt: Some(crate::EdtBinding {
            tag: "standardAttributes",
            implicit_default: None,
            list_mode: crate::EdtListMode::RepeatedSibling,
        }),
        si: None,
    },
];

const DB_OBJECT_TABULAR_SECTION_FIELDS: &[FieldSpec] = &[FieldSpec {
    xml: XmlBinding {
        tag: "LineNumberLength",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: Some("5"),
    },
    ..int_field(
        F_LINE_NUMBER_LENGTH,
        "8a4aa669-77ae-4d4f-a799-d6b496c38a26",
        "LineNumberLength",
        "lineNumberLength",
        "5",
        "5",
    )
}];

const HIERARCHICAL_DB_OBJECT_TABULAR_SECTION_FIELDS: &[FieldSpec] = &[enum_field(
    F_USE,
    "37f2fa99-b276-11d4-9435-004095e12fc7",
    &ATTRIBUTE_USE_VALUES,
    "Use",
    "use",
    "ForItem",
    "ForItem",
)];

// ---------------------------------------------------------------------------
// Designer XML emission orders
// ---------------------------------------------------------------------------

const CATALOG_TS_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TOOL_TIP,
    F_FILL_CHECKING,
    F_STANDARD_ATTRIBUTES,
    F_USE,
    F_LINE_NUMBER_LENGTH,
];

const DOCUMENT_TS_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
    F_TOOL_TIP,
    F_FILL_CHECKING,
    F_STANDARD_ATTRIBUTES,
    F_LINE_NUMBER_LENGTH,
];

// ---------------------------------------------------------------------------
// ClassSchema hierarchy
// ---------------------------------------------------------------------------

/// `abstract class BasicTabularSection extends MdObject`.
pub const BASIC_TABULAR_SECTION: ClassSchema = ClassSchema {
    class: MdClass::BasicTabularSection,
    parents: &[MdClass::MdObject],
    is_abstract: true,
    header: None,
    fields: BASIC_TABULAR_SECTION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `abstract class DbObjectTabularSection extends BasicTabularSection`.
pub const DB_OBJECT_TABULAR_SECTION: ClassSchema = ClassSchema {
    class: MdClass::DbObjectTabularSection,
    parents: &[MdClass::BasicTabularSection],
    is_abstract: true,
    header: None,
    fields: DB_OBJECT_TABULAR_SECTION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `abstract class HierarchicalDbObjectTabularSection extends DbObjectTabularSection`.
pub const HIERARCHICAL_DB_OBJECT_TABULAR_SECTION: ClassSchema = ClassSchema {
    class: MdClass::HierarchicalDbObjectTabularSection,
    parents: &[MdClass::DbObjectTabularSection],
    is_abstract: true,
    header: None,
    fields: HIERARCHICAL_DB_OBJECT_TABULAR_SECTION_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

/// `class CatalogTabularSection extends HierarchicalDbObjectTabularSection`.
pub const CATALOG_TABULAR_SECTION: ClassSchema = ClassSchema {
    class: MdClass::CatalogTabularSection,
    parents: &[MdClass::HierarchicalDbObjectTabularSection],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[
        ProducedTypeSpec {
            category: "TabularSection",
            designer_type_prefix: "CatalogTabularSection",
            edt_tag: "objectType",
        },
        ProducedTypeSpec {
            category: "TabularSectionRow",
            designer_type_prefix: "CatalogTabularSectionRow",
            edt_tag: "rowType",
        },
    ],
    inline_children: &[],
    xml_order: Some(CATALOG_TS_XML_ORDER),
    edt_order: None,
};

/// `class DocumentTabularSection extends DbObjectTabularSection`.
pub const DOCUMENT_TABULAR_SECTION: ClassSchema = ClassSchema {
    class: MdClass::DocumentTabularSection,
    parents: &[MdClass::DbObjectTabularSection],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[],
    produced_types: &[
        ProducedTypeSpec {
            category: "TabularSection",
            designer_type_prefix: "DocumentTabularSection",
            edt_tag: "objectType",
        },
        ProducedTypeSpec {
            category: "TabularSectionRow",
            designer_type_prefix: "DocumentTabularSectionRow",
            edt_tag: "rowType",
        },
    ],
    inline_children: &[],
    xml_order: Some(DOCUMENT_TS_XML_ORDER),
    edt_order: None,
};

// ---------------------------------------------------------------------------
// Inner `{11, ts_type, ts_val, row_type, row_val, {0, header}, fill, std_attrs, tooltip}`
// and outer wrapper revisions (`1` legacy / `2` modern with LineNumberLength).
// ---------------------------------------------------------------------------

pub const INNER_RECORD_REV_11_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::GeneratedTypeId("TabularSection"),
    SlotAccounting::GeneratedValueId("TabularSection"),
    SlotAccounting::GeneratedTypeId("TabularSectionRow"),
    SlotAccounting::GeneratedValueId("TabularSectionRow"),
    SlotAccounting::WrappedHeader,
    SlotAccounting::Field(F_FILL_CHECKING),
    SlotAccounting::Field(F_STANDARD_ATTRIBUTES),
    SlotAccounting::Field(F_TOOL_TIP),
];

pub const INNER_RECORD_REV_11: RevisionSpec = RevisionSpec {
    revision_tag: "11",
    arity: 9,
    slots: INNER_RECORD_REV_11_SLOTS,
};

const CATALOG_TS_WRAPPER_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput, // inner `{11,...}` record
    SlotAccounting::Field(F_USE),
    SlotAccounting::Field(F_LINE_NUMBER_LENGTH),
];

const CATALOG_TS_WRAPPER_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_USE),
];

pub const CATALOG_TS_WRAPPER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "2",
        arity: 4,
        slots: CATALOG_TS_WRAPPER_REV_2_SLOTS,
    },
    RevisionSpec {
        revision_tag: "1",
        arity: 3,
        slots: CATALOG_TS_WRAPPER_REV_1_SLOTS,
    },
];

const DOCUMENT_TS_WRAPPER_REV_2_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
    SlotAccounting::Field(F_LINE_NUMBER_LENGTH),
];

const DOCUMENT_TS_WRAPPER_REV_1_SLOTS: &[SlotAccounting] = &[
    SlotAccounting::RevisionTag,
    SlotAccounting::IgnoredWithoutOutput,
];

pub const DOCUMENT_TS_WRAPPER_REVISIONS: &[RevisionSpec] = &[
    RevisionSpec {
        revision_tag: "2",
        arity: 3,
        slots: DOCUMENT_TS_WRAPPER_REV_2_SLOTS,
    },
    RevisionSpec {
        revision_tag: "1",
        arity: 2,
        slots: DOCUMENT_TS_WRAPPER_REV_1_SLOTS,
    },
];

pub const CATALOG_TABULAR_SECTION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::CatalogTabularSection,
    base_profile: ProfileId::V8_3_27,
    revision: CATALOG_TS_WRAPPER_REVISIONS[0],
    fields: &[],
    child_collection_class: Some(TS_ATTRIBUTES_COLLECTION_CLASS),
    child_xml_tag: Some("Attribute"),
    child_edt_tag: Some("attributes"),
};

pub const DOCUMENT_TABULAR_SECTION_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::DocumentTabularSection,
    base_profile: ProfileId::V8_3_27,
    revision: DOCUMENT_TS_WRAPPER_REVISIONS[0],
    fields: &[],
    child_collection_class: Some(TS_ATTRIBUTES_COLLECTION_CLASS),
    child_xml_tag: Some("Attribute"),
    child_edt_tag: Some("attributes"),
};

pub const EMPTY_DELTAS: &[ProfileDelta] = &[];
