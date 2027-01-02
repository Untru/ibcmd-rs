//! Typed slot schemas of the records a managed-form body stores: which
//! member of a form item, attribute, command or property-bag record carries
//! which property, for each record revision the platform writes, and the
//! codes those members hold.
//!
//! The root crate's form decoder (`mssql_dump::form_body`), the form packer
//! (`module_blob`) and the form compilers (`compiler::bodies`) read the
//! records through these schemas instead of numeric slot indices. The crate
//! depends on none of them, so it builds once and in parallel with the root
//! crate.

mod historical;
pub mod measured_order;
pub use historical::HistoricalForm;
mod control_kind;
pub use control_kind::FormControlKind;
mod control_frame;
pub use control_frame::{
    FormControlFramingSchema, FormControlMemberKind, FormEmbeddedControlKind,
    FormGroupLocalizedTextRole,
};
mod event_collection;
pub use event_collection::{FormEventCollectionSchema, FormEventHandlerSlots};
mod handler_slots;
pub use handler_slots::{
    AfterSlot, CHANGE_AND_VALIDATE_ACTION_CODE, FormCommandActionCallType, FormHandlerSlots,
};
mod body_envelope;
pub mod embedded_spreadsheet;
mod root_records;
pub use root_records::{
    FormRootObjectActionDefaults, FormRootPropertyKind, FormRootTrailerRecords,
    FormRootTrailerRole, FormRootVariant,
};
mod root_prefix;
pub use body_envelope::{
    FormBodyEnvelopeSchema, FormBodyFieldRole, FormBodyRootKind, InitialFormAttribute,
    InitialFormColumn, form_body_initial_footer, form_body_section_records,
    initial_attribute_entries, initial_attribute_path, initial_attribute_settings,
    initial_form_parameter, initial_type_member,
};
pub use root_prefix::{FormRootMemberKind, FormRootPrefixSchema};

/// Placeholder for a trailing member a short record or property-bag revision
/// does not carry.  Deliberately unparseable as a 1C scalar, quoted string or
/// block, so a reader that reaches one refuses (doctrine point 2) instead of
/// reading a fabricated default (doctrine point 6).
///
/// It lives here rather than beside the normalizer that writes it because the
/// schema has to recognize it too: a slot addressed by a schema that the short
/// revision does not reach is *absent*, which is a different answer from
/// *malformed*.
pub const FORM_ABSENT_MEMBER: &str = "\u{1}absent";

/// Designer dialects with a supported managed-form writer.
pub fn supports_form_xml_version(version: &str) -> bool {
    matches!(version, "2.20" | "2.21" | "2.22")
}

/// Managed-form XML event element and its extension interceptor attribute.
pub const FORM_EVENT_ELEMENT: &str = "Event";
pub const FORM_EVENT_CALL_TYPE_ATTRIBUTE: &str = "callType";

/// Designer form envelope and file references, shared by export and import.
pub const FORM_BASE_ELEMENT: &str = "BaseForm";
pub const FORM_VERSION_ATTRIBUTE: &str = "version";
pub const FORM_ITEM_FILE_ELEMENT: &str = "Abs";
pub const FORM_ITEMS_PATH_PREFIX: &str = "Items.";

pub const FORM_LOCALIZED_ITEM: &str = "item";

pub fn is_form_child_localized_property(name: &str) -> bool {
    matches!(name, "Title" | "ToolTip" | "WarningOnEdit")
}

/// The managed-form attribute type that gives a table dynamic-list commands.
pub const DYNAMIC_LIST_FORM_ATTRIBUTE_TYPE: &str = "cfg:DynamicList";

/// A conditional appearance value can itself carry a field binding.
pub mod appearance {
    pub const ATTRIBUTE: &str = "Attribute";
    pub const SECTION: &str = "TabularSection";
    pub const FORM_NS: &[u8] = b"http://v8.1c.ru/8.3/xcf/logform";
    pub const DCS_CORE_NS: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/core";
    pub const DCS_SETTINGS_NS: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/settings";
    pub const DATA_CORE_NS: &[u8] = b"http://v8.1c.ru/8.1/data/core";
    pub const DATA_UI_NS: &[u8] = b"http://v8.1c.ru/8.1/data/ui";
    pub const XSI_NS: &[u8] = b"http://www.w3.org/2001/XMLSchema-instance";
    pub const XS_NS: &[u8] = b"http://www.w3.org/2001/XMLSchema";
    pub const TYPE: &[u8] = b"type";
    pub const NIL: &[u8] = b"nil";
    pub const SECTION_NAME: &[u8] = b"ConditionalAppearance";
    pub const FILTER_NAME: &[u8] = b"filter";
    pub const VALUE_NAME: &[u8] = b"value";
    pub const COLOR_TYPE: &[u8] = b"Color";
    pub const FONT_REF: &str = "ref";
    pub const LEFT: &[u8] = b"left";
    pub const RIGHT: &[u8] = b"right";

    /// A filter operand can be a scalar or contain typed ValueListType entries.
    pub fn is_filter_value(ns: &[u8], local: &[u8]) -> bool {
        matches!(
            (ns, local),
            (DCS_SETTINGS_NS, LEFT | RIGHT) | (DATA_CORE_NS, VALUE_NAME)
        )
    }

    /// The zero in a stored reference is an index. A removed style item
    /// can retain this spelling in the form XML, including the UUID's case.
    pub fn physical_reference_uuid(value: &str) -> Option<&str> {
        value
            .trim()
            .strip_prefix("0:")
            .filter(|id| ibcmd_format_schema::form::is_canonical_uuid(id))
    }

    pub fn field_type(ns: &[u8], local: &[u8]) -> Option<bool> {
        match (ns, local) {
            (DCS_CORE_NS, b"Field") => Some(true),
            (DCS_CORE_NS, b"DesignTimeValue")
            | (XS_NS, b"boolean" | b"string" | b"decimal" | b"dateTime" | b"date" | b"time")
            | (DATA_UI_NS, COLOR_TYPE | b"Font" | b"HorizontalAlign" | b"VerticalAlign")
            | (DCS_SETTINGS_NS, b"ComparisonType")
            | (
                DATA_CORE_NS,
                b"LocalStringType"
                | b"StandardBeginningDate"
                | b"StandardPeriod"
                | b"StandardPeriodVariant"
                | b"Type"
                | b"TypeDescription"
                | b"ValueListType",
            ) => Some(false),
            _ => None,
        }
    }

    pub fn register_field(tag: &str) -> bool {
        matches!(tag, "Dimension" | "Resource")
    }
}

/// In a column or parameter, the general reference set precedes these
/// builtins. Other metadata references do not have this ordering.
pub const ANY_IB_REF: &str = "cfg:AnyIBRef";

pub fn is_any_ref_set(part: &str, value: &str) -> bool {
    part == "TypeSet" && value == ANY_IB_REF
}

pub fn any_ref_position(types: &[String]) -> Option<usize> {
    let mut position = None;
    for (index, ty) in types.iter().enumerate() {
        match ty.as_str() {
            ANY_IB_REF if position.is_none() => position = Some(index),
            "xs:boolean" | "xs:string" | "xs:dateTime" | "xs:decimal" | "v8:ValueListType"
            | "v8:TypeDescription" => {}
            _ => return None,
        }
    }
    position
}

/// Whether the authored type declares its own form columns.
pub fn is_declared_form_column_collection_type(name: &str) -> bool {
    matches!(name, "v8:ValueTable" | "v8:ValueTree")
}

/// A physically unbound control stores exactly an empty path.
pub fn is_empty_form_data_path(path: &str) -> bool {
    path.trim() == "{0}"
}

pub use ibcmd_format_schema::form::{
    FormRootChildItemsTitleLocationSchema, FormRootV85AppendedRole, FormRootV85TrailerMember,
    FormRootV85TrailerSchema, FormTableHierarchyPanelLocationSchema,
    FormTableMarkRequiredCompleteSchema, is_form_child_item_xml_tag,
};
pub use ibcmd_format_schema::form_v85_rules::{
    TableCommandBar, is_form_collection, is_property_container,
};
pub use ibcmd_format_schema::form_xml_order::child_order_2_21;

/// Fresh attribute titles with measured UTF-16 escapes.
pub fn attribute_title_uses_utf16_escapes(types: &[String]) -> bool {
    matches!(types, [ty] if matches!(ty.as_str(), "xs:string" | "xs:boolean"))
}

/// Selection's boolean Use member in a settings-composer binding. Both
/// public deep-binding native records store this member after Settings/Selection.
pub const FORM_SETTINGS_SELECTION_USE_MEMBER: (&str, &str) = ("Use", "10000");

/// Remaining DataParameters / OutputParameters (Appearance) members verified on
/// native 8.3.27.2214 alongside `Use` (10000), `Parameter` (10001),
/// `ValuePicture` (10002), and `Value` (10003).
pub const FORM_SETTINGS_APPEARANCE_DATE_MEMBER: (&str, &str) = ("Date", "10004");
pub const FORM_SETTINGS_APPEARANCE_START_DATE_MEMBER: (&str, &str) = ("StartDate", "10005");
pub const FORM_SETTINGS_APPEARANCE_END_DATE_MEMBER: (&str, &str) = ("EndDate", "10006");

/// Whether an object-reference path names a metadata tabular section.
pub fn is_tabular_section_object_ref(reference: &str) -> bool {
    reference.contains(".TabularSection.")
}

/// Whether a form item colour property spells the unset `auto` default.
pub fn is_auto_color_spelling(value: Option<&str>) -> bool {
    value.map(str::trim) == Some("auto")
}

/// Formatted property-bag value for `<ChoiceFoldersAndItems>` on `<Table>`.
pub fn table_choice_folders_and_items_bag_value(value: &str) -> Option<String> {
    let code = match value {
        "Items" => "0",
        "Folders" => "1",
        "FoldersAndItems" => "2",
        _ => return None,
    };
    Some(format!(
        "{{\"#\",59ef2b80-c86b-11d5-a3c1-0050bae0a776,{code}}}"
    ))
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormChildItemKind {
    UsualGroup,
    Other,
}

impl FormChildItemKind {
    fn from_xml_tag(tag: &str) -> Self {
        match tag {
            "UsualGroup" => Self::UsualGroup,
            _ => Self::Other,
        }
    }
}

pub fn is_form_usual_group(tag: &str) -> bool {
    FormChildItemKind::from_xml_tag(tag) == FormChildItemKind::UsualGroup
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormChildItemRepresentation {
    WeakSeparation,
    Other,
}

impl FormChildItemRepresentation {
    fn from_xml_value(value: &str) -> Self {
        match value {
            "WeakSeparation" => Self::WeakSeparation,
            _ => Self::Other,
        }
    }
}

pub fn form_child_item_representation_is_default(tag: &str, value: &str) -> bool {
    matches!(
        (
            FormChildItemKind::from_xml_tag(tag),
            FormChildItemRepresentation::from_xml_value(value),
        ),
        (
            FormChildItemKind::UsualGroup,
            FormChildItemRepresentation::WeakSeparation,
        )
    )
}

/// Schema bridge for the sole direct child admitted by a TextDocumentField.
pub fn form_text_document_context_menu_child_is_valid(tag: &str) -> bool {
    tag == "ContextMenu"
}

// Platform type IDs used by serialized Form type patterns. Every prefix below
// - `dcscor`, `dcsset`, `v8`, `ent` and `v8ui` - is declared on the root element
// of every `Form.xml` the platform writes, so these references are emitted bare,
// with no namespace attribute of their own, exactly as the platform writes them.
//
// The table was first measured on a Form attribute *column*, because that was
// the only role UT 11.5.27.75 showed these identifiers in: across the 1 245
// files that still differed from its native tree, the first eight references
// below appeared on 13 native-only lines in 6 files and every one of those
// lines was inside a `<Column>` of a Form attribute. ERP УХ 3.2.12.6 shows the
// same grammar one level up -- `Catalogs/ТиповыеОперацииМеждународныйУчет/
// Forms/ФормаЭлемента` declares the attributes `ВидДвиженияДебет` and
// `ВидДвиженияКредит` as `{"Pattern",{"#",741ae838-…}}` and the platform writes
// `<v8:Type>ent:AccountingRecordType</v8:Type>` for each -- so the overlay is
// read for an attribute's own pattern too. The role never changes what a type
// identifier is called; it only changes which record the pattern sits in.
//
// The last three rows are ERP УХ's own, one native spelling each and no other:
//
// * `741ae838-…` -- `ent:AccountingRecordType`, the two attributes above and
//   four more like them, six `<v8:Type>` lines on one form.
// * `b1b064f3-…` -- `ent:ComparisonType`. `Catalogs/ЭтапыСогласования/Forms/
//   ФормаНастройкиУсловногоПерехода` column `Значение` is
//   `{"Pattern",{"#",67e063e3-…},{"#",b1b064f3-…},{"#",f2c84078-…}}`, and the
//   platform writes `cfg:EnumRef.ВидСравненияЛимитовЗаявок`,
//   `ent:ComparisonType`, `cfg:CatalogRef.ЭтапыСогласования` in that order --
//   `67e063e3` and `f2c84078` are the two generated `Ref` type ids the
//   configuration declares, so the middle element is the platform type, named
//   in the middle position the pattern puts it in.
// * `43f9c095-…` -- `v8ui:HorizontalAlign`. `Catalogs/ЭлементыФинансовыхОтчетов/
//   Forms/РедактированиеЭлементаУсловногоОформления` declares the neighbouring
//   columns `ГоризонтальноеПоложение` `{"#",43f9c095-…}` and
//   `ВертикальноеПоложение` `{"#",52616226-…}`; the configuration's own type
//   index already names the second `v8ui:VerticalAlign` and the export writes
//   it, and the platform writes `v8ui:HorizontalAlign` for the first.
//
// A census of every `<v8:Type>` the platform writes and the export does not,
// over the whole differing set of ERP УХ 3.2.12.6, names exactly these three
// platform types (7, 6 and 1 occurrences) and nothing else; the `cfg:` siblings
// that vanish with them -- 7 `EnumRef.ВидСравненияЛимитовЗаявок`, 5
// `CatalogRef.ЭтапыУниверсальныхПроцессов`, 2 `CatalogRef.ЭтапыСогласования` --
// are the rest of the tuples the unresolved element refuses whole.
const FORM_COLUMN_BUILTIN_TYPE_REFERENCES: &[(&str, &str)] = &[
    ("f6841c6b-6c71-4c82-ae9e-d08b49db326c", "dcsset:Filter"),
    (
        "7dd764b6-b22f-4712-8edc-c0d634340e60",
        "d7p1:ConditionalAppearance",
    ),
    (
        "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
        "dcsset:DataCompositionComparisonType",
    ),
    (
        "a090004e-b706-453f-aa10-090a77b53757",
        "dcsset:DataCompositionFieldPlacement",
    ),
    (
        "af4a19b5-da3d-406f-be0c-81143e400452",
        "dcscor:DataCompositionSortDirection",
    ),
    (
        "0e0850cf-0634-414e-85ba-9a88a8bd44c4",
        "dcscor:DataCompositionGroupType",
    ),
    (
        "c6a52555-d20f-452c-bfc2-1b53e9a56063",
        "dcscor:DataCompositionPeriodAdditionType",
    ),
    ("913e8016-6e90-47a0-b2a0-4513f4edad61", "dcscor:Field"),
    ("98ea8e5a-b586-442b-b944-6e3447734aa7", "v8:FillChecking"),
    (
        "741ae838-6e42-4ac0-b6a4-17e5604b0669",
        "ent:AccountingRecordType",
    ),
    ("b1b064f3-ae38-49bf-8c6d-390c65fd94af", "ent:ComparisonType"),
    (
        "43f9c095-40e8-441a-8fad-20a45798c71b",
        "v8ui:HorizontalAlign",
    ),
];

pub fn form_attribute_column_builtin_type_reference(type_id: &str) -> Option<&'static str> {
    FORM_COLUMN_BUILTIN_TYPE_REFERENCES
        .iter()
        .find_map(|(candidate, reference)| {
            type_id
                .eq_ignore_ascii_case(candidate)
                .then_some(*reference)
        })
}

/// Children of a StandardPeriod literal in a choice list or choice parameter.
pub fn form_choice_period_member(name: &str) -> bool {
    matches!(name, "variant" | "startDate" | "endDate")
}

// A `ChoiceList` item whose value is a design-time value of a platform-defined
// type names the type by identifier and the member by ordinal, and the platform
// writes both out: the type's QName as the `xsi:type` of the `<Value>` element
// and the member's own spelling as its text.  Neither spelling is derivable
// from the bytes, so this is the whole of what the corpus proves, member for
// member, and an ordinal that is not listed is a refusal.
//
// The prefixes are declared on the root element of every `Form.xml` the
// platform writes -- `dcsset` and `ent` both sit in the fixed prologue -- so
// the references are emitted bare, exactly as the platform writes them, just
// like the attribute-column table above.  `dcbf2698` occurs in both roles and
// is spelled the same way in each; the test below pins that agreement.
//
// Evidence, item for item and in order:
//
// * ERP УХ 3.2.12.6 `Catalogs/Запросы/Forms/НастройкаОтборов` spells the six
//   items `0,1,7,11,9,8` of `dcbf2698` and the platform writes `Equal`,
//   `NotEqual`, `InList`, `NotInList`, `InHierarchy`, `InListByHierarchy`;
//   `Catalogs/ПоложениеОЗакупках/Forms/ФормаЭлемента` spells `0,1,7,11,14,15`
//   and the platform writes `Equal`, `NotEqual`, `InList`, `NotInList`,
//   `Filled`, `NotFilled`.  Those twelve items are every
//   `dcsset:DataCompositionComparisonType` value in the configuration, and the
//   eight ordinals are every ordinal it spells.
// * `ChartsOfAccounts/Хозрасчетный/Forms/ФормаСчета` spells `0,1,2` of
//   `872f7198` and the platform writes `Active`, `Passive`, `ActivePassive`;
//   БСП демо 3.1.12.297 `ChartsOfAccounts/_ДемоОсновной/Forms/ФормаСчета`
//   spells the same three ordinals and the platform writes the same three
//   members.  No other configuration of the eight writes a design-time
//   platform value at all.
/// `(type uuid, QName, [(ordinal, member)])` of one platform-defined type.
type DesignTimePlatformValueType = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const FORM_DESIGN_TIME_PLATFORM_VALUE_TYPES: &[DesignTimePlatformValueType] = &[
    (
        "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
        "dcsset:DataCompositionComparisonType",
        &[
            ("0", "Equal"),
            ("1", "NotEqual"),
            ("7", "InList"),
            ("8", "InListByHierarchy"),
            ("9", "InHierarchy"),
            ("11", "NotInList"),
            ("14", "Filled"),
            ("15", "NotFilled"),
        ],
    ),
    (
        "872f7198-7083-4e3e-b57e-a2a9802c769e",
        "ent:AccountType",
        &[("0", "Active"), ("1", "Passive"), ("2", "ActivePassive")],
    ),
];

/// The QName and member spelling the platform writes for one design-time value
/// of a platform-defined type, or `None` when the corpus has never shown what
/// this type or this ordinal is spelled as.
pub fn form_choice_list_design_time_platform_value(
    type_id: &str,
    member_ordinal: &str,
) -> Option<(&'static str, &'static str)> {
    FORM_DESIGN_TIME_PLATFORM_VALUE_TYPES
        .iter()
        .find(|(candidate, _, _)| type_id.eq_ignore_ascii_case(candidate))
        .and_then(|(_, reference, members)| {
            members
                .iter()
                .find_map(|(ordinal, member)| (*ordinal == member_ordinal).then_some(*member))
                .map(|member| (*reference, member))
        })
}

/// Slot holding `FormButtonType` in the long extended Button layout, before the
/// top-level name offset is applied.
const FORM_LONG_BUTTON_TYPE_SLOT: usize = 46;
/// Slot the shorter extended Button layout uses for the same property.
const FORM_SHORT_BUTTON_TYPE_SLOT: usize = 4;
/// Field count of the long extended Button layout, before the offset.
const FORM_LONG_BUTTON_FIELD_COUNT: usize = 52;

/// Which slot of an extended Button layout carries `FormButtonType`.
///
/// Every Button the platform wrote into the UT 11.5.27.75 native tree uses the
/// long layout: 27 771 items with 52 fields and no name offset, 20 items with
/// 53 fields and offset 1 - one shape, no third variant. There, slot
/// `FORM_LONG_BUTTON_TYPE_SLOT` is the four-valued `FormButtonType` code, while
/// slot `FORM_SHORT_BUTTON_TYPE_SLOT` folds `CommandBarHyperlink` onto
/// `CommandBarButton` and so cannot express the enumeration. The short extended
/// layout is unobserved in every corpus available here (UT, the three reference
/// trees and the nine bundled configurations contain no such Button), so it
/// keeps reading the slot it always read rather than being changed on a guess.
pub fn form_extended_button_type_slot(field_count: usize, offset: usize) -> usize {
    if field_count >= FORM_LONG_BUTTON_FIELD_COUNT + offset {
        FORM_LONG_BUTTON_TYPE_SLOT + offset
    } else {
        FORM_SHORT_BUTTON_TYPE_SLOT + offset
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormAttributeAdditionalColumnsBindingKind {
    Attribute,
    Numeric,
    /// A single negative marker: the group is bound to a *standard* member of
    /// the attribute's own family, not to a column the attribute declares.
    /// Declared column ids are non-negative, so the two never collide.
    StandardMember,
    MetadataReference,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormAttributeAdditionalColumnsGroupSchema {
    column_count: usize,
    binding_kind: FormAttributeAdditionalColumnsBindingKind,
}

impl FormAttributeAdditionalColumnsGroupSchema {
    pub fn from_raw_layout(
        fields: &[&str],
        target: &[&str],
        owner: &[&str],
        binding: &[&str],
    ) -> Option<Self> {
        let column_count = fields.get(2)?.trim().parse::<usize>().ok()?;
        let expected_field_count = column_count.checked_add(3)?;
        let target_arity = target.first()?.trim().parse::<usize>().ok()?;
        let expected_target_len = target_arity.checked_add(1)?;
        if fields.len() != expected_field_count
            || fields.first().map(|field| field.trim()) != Some("0")
            || target_arity < 1
            || target.len() != expected_target_len
            || owner.len() != 1
            || owner.first()?.trim().is_empty()
        {
            return None;
        }
        let binding_kind = if target_arity == 1 {
            // A group bound straight to the attribute carries columns just like
            // every other binding kind; the column count was additionally
            // pinned to zero, which refused the group whole and dropped it
            // silently. Perepis of the eight stand corpora over every
            // `<AdditionalColumns table="…">` whose table names an attribute
            // and not one of its columns: 14 are written self-closed (no
            // column) and 34 carry columns. The refusal cost 21 `uh` form
            // bodies their whole `<Columns>` block, among them the sixteen
            // `InformationRegisters/*/Forms/РедактированиеИстории` that declare
            // one `ПериодСтрокой` column on their `НаборЗаписей` attribute.
            if !binding.is_empty() {
                return None;
            }
            FormAttributeAdditionalColumnsBindingKind::Attribute
        } else {
            match binding {
                [number] if number.trim().parse::<u64>().is_ok() => {
                    FormAttributeAdditionalColumnsBindingKind::Numeric
                }
                [marker] if marker.trim().parse::<i64>().is_ok_and(|value| value < 0) => {
                    FormAttributeAdditionalColumnsBindingKind::StandardMember
                }
                [prefix, uuid] if prefix.trim() == "0" && !uuid.trim().is_empty() => {
                    FormAttributeAdditionalColumnsBindingKind::MetadataReference
                }
                _ => return None,
            }
        };
        Some(Self {
            column_count,
            binding_kind,
        })
    }

    pub const fn column_count(self) -> usize {
        self.column_count
    }

    pub const fn binding_kind(self) -> FormAttributeAdditionalColumnsBindingKind {
        self.binding_kind
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormAttributeColumnSchema;

impl FormAttributeColumnSchema {
    pub fn from_raw_layout(fields: &[&str]) -> Option<Self> {
        (fields.len() == 10 && fields.first().map(|field| field.trim()) == Some("5"))
            .then_some(Self)
    }
}

/// The four enumerations the grouping controls share, as one table each.
///
/// `HorizontalSpacing`/`VerticalSpacing`, `ChildItemsWidth` and the two
/// `Group*Align` properties are plain enumerations: the raw slot holds the
/// ordinal and `0` (spacing, width) or `3` (alignment) means "the platform omits
/// the property". Every owner reads the *same* table, so there is one table per
/// enumeration here instead of a per-owner transcription that drifts.
///
/// Measured on the UT 11.5.27.75 native tree, keyed by output path so every one
/// of the 5 201 native `Form.xml` documents is attributable:
///
/// * spacing - 26 258 `UsualGroup`, 6 807 `Page` and 5 184 `Form` observations;
///   `1->None 2->Half 3->Single 4->OneAndHalf 5->Double`, `0` absent, and the
///   map is a total function on every owner with no counter-example.  Reading it
///   per owner had left `UsualGroup` without `Single` and `Double`, `Page`
///   without every value but two, and `Form` without the property entirely.
/// * children width - `1->Equal 2->LeftWide 3->LeftWidest 4->LeftNarrow
///   5->LeftNarrowest`, `0` absent; same three owners, no counter-example.
/// * alignment - `0->Left/Top 1->Center 2->Right/Bottom`, `3` absent, over all
///   18 owner tags that carry it (109 262 observations), no counter-example.
pub fn form_item_spacing_xml(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "1" => Some("None"),
        "2" => Some("Half"),
        "3" => Some("Single"),
        "4" => Some("OneAndHalf"),
        "5" => Some("Double"),
        _ => None,
    }
}

pub fn form_children_width_xml(raw: &str) -> Option<&'static str> {
    ibcmd_format_schema::form::CHILD_ITEMS_WIDTH_VALUES
        .from_brace(raw.trim())?
        .xml
}

pub fn form_group_horizontal_align_xml(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "0" => Some("Left"),
        "1" => Some("Center"),
        "2" => Some("Right"),
        _ => None,
    }
}

pub fn form_group_vertical_align_xml(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "0" => Some("Top"),
        "1" => Some("Center"),
        "2" => Some("Bottom"),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormPageXmlProperty {
    EnableContentChange,
    Title,
    TitleFont,
    ToolTip,
    ToolTipRepresentation,
    Shortcut,
    Width,
    Height,
    HorizontalStretch,
    VerticalStretch,
    Picture,
    Format,
    GroupHorizontalAlign,
    GroupVerticalAlign,
    Group,
    ChildrenAlign,
    HorizontalSpacing,
    VerticalSpacing,
    HorizontalAlign,
    VerticalAlign,
    ChildItemsWidth,
    ShowTitle,
}

pub const FORM_PAGE_XML_ORDER: &[FormPageXmlProperty] = &[
    FormPageXmlProperty::EnableContentChange,
    FormPageXmlProperty::Title,
    // `TitleFont` trails `Title` and leads `ToolTip` and `Group` on the one
    // native page that carries it; it used to be written ahead of the title.
    FormPageXmlProperty::TitleFont,
    FormPageXmlProperty::ToolTip,
    FormPageXmlProperty::ToolTipRepresentation,
    // A page's `Shortcut` sits inside the ordered block, not behind it: over
    // all eight native stand trees it trails `Title` (24) and `ToolTip` (1)
    // and leads `Picture` (2), `Group` (1), `TitleDataPath` (6),
    // `ExtendedTooltip` (24) and `ChildItems` (24), with no pair counted both
    // ways.  The UT 11.5.27.75 census that first placed it saw neither the
    // picture nor the group beside it, so it was written after the whole
    // block.  It is never observed beside the geometry run, so opening the
    // run is the earliest position the evidence allows.
    FormPageXmlProperty::Shortcut,
    // A page's geometry sits behind its title block, not in front of it.  UT
    // 11.5.27.75 native tree, 7 016 `Page` instances: `Width` (57) trails
    // `Title` (57), `ToolTip` (6), `EnableContentChange` (4) and
    // `ToolTipRepresentation` (1) and leads `HorizontalStretch` (51),
    // `VerticalStretch` (7), `Height` (4), `Picture` (4), `Group` (12),
    // `HorizontalAlign` (4), `ShowTitle` (4) and `ChildItemsWidth` (4);
    // `Height` (74) trails `Title` (72), `ToolTip` (9), `Width` (4),
    // `EnableContentChange` (4), `Visible` (1) and `Enabled` (1) and leads
    // `VerticalStretch` (41), `HorizontalStretch` (39), `ShowTitle` (38),
    // `BackColor` (34), `HorizontalAlign` (32), the two spacings (24 each),
    // `Group` (17) and `VerticalAlign` (9).  `Picture` (95) trails `Width`,
    // `HorizontalStretch` and `VerticalStretch` (4 each) and leads `Group`
    // (14), `TitleDataPath` (11) and `ChildItemsWidth` (5), so it moves behind
    // the stretch pair.  No pair is observed in both directions.
    FormPageXmlProperty::Width,
    FormPageXmlProperty::Height,
    FormPageXmlProperty::HorizontalStretch,
    FormPageXmlProperty::VerticalStretch,
    FormPageXmlProperty::Picture,
    // A page carries the same localised `<Format>` its sibling grouping
    // controls do, in option member 5 of its own tuple.  Over all 5 801 `Page`
    // records the export walks the member is the empty container `{1,0}` on
    // 5 799 and a populated one on exactly the two the platform writes a
    // `<Format>` for -- `СтраницаТовары` (in four forms) and
    // `СтраницаСертификаты` -- which are, block for block, the five native
    // `Page`/`Format` pairs in the configuration.  The member had no reader, so
    // the block was never written.
    //
    // Position: on all five, `Title` leads it (5), `Picture` leads it (1), and
    // it leads `TitleDataPath` (5), `ExtendedTooltip` (5) and `ChildItems` (5),
    // with no pair counted both ways.
    FormPageXmlProperty::Format,
    // A page's group alignment pair sits between its geometry block and its
    // `Group`, exactly where `UsualGroup` puts its own.  UT 11.5.27.75 native
    // tree, the 4 pages that carry `GroupVerticalAlign`: `Title` leads it (4)
    // and it leads `Group` (1), `HorizontalSpacing` (1), `ExtendedTooltip` (4)
    // and `ChildItems` (4), with no pair counted the other way.
    FormPageXmlProperty::GroupHorizontalAlign,
    FormPageXmlProperty::GroupVerticalAlign,
    FormPageXmlProperty::Group,
    // `ChildrenAlign` sits behind `Group` and ahead of the spacing pair, the
    // slot `UsualGroup` gives it.  The two native pages that carry it show only
    // `Title` and `VerticalStretch` in front and `ExtendedTooltip` behind, so
    // its place inside that run is fixed by the sibling table rather than
    // guessed; every position between them writes the same bytes here.
    FormPageXmlProperty::ChildrenAlign,
    // `HorizontalSpacing` then `VerticalSpacing` sit between `Group` and the
    // `*Align` pair on `Page`, which is where `UsualGroup` already puts them.
    // UT 11.5.27.75 native tree, 7 016 `Page` instances: HorizontalSpacing
    // trails Group (53), VerticalStretch (35), HorizontalStretch (34), Height
    // (24), EnableContentChange (17) and Title (87), and leads VerticalSpacing
    // (61), HorizontalAlign (30), VerticalAlign (3), ShowTitle (40), BackColor
    // (31) and ChildItems (96); VerticalSpacing repeats the same relations
    // (31/45/44/24/17/94 and 33/5/43/39/110).  No pair is observed in both
    // directions.
    FormPageXmlProperty::HorizontalSpacing,
    FormPageXmlProperty::VerticalSpacing,
    FormPageXmlProperty::HorizontalAlign,
    FormPageXmlProperty::VerticalAlign,
    FormPageXmlProperty::ChildItemsWidth,
    FormPageXmlProperty::ShowTitle,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormPopupRepresentation {
    Text,
    Picture,
    PictureAndText,
    Default,
}

impl FormPopupRepresentation {
    fn from_raw_scalar(value: &str) -> Option<Self> {
        match value {
            "0" => Some(Self::Text),
            "1" => Some(Self::Picture),
            "2" => Some(Self::PictureAndText),
            "3" => Some(Self::Default),
            _ => None,
        }
    }

    const fn xml_value(self) -> Option<&'static str> {
        match self {
            Self::Text => Some("Text"),
            Self::Picture => Some("Picture"),
            Self::PictureAndText => Some("PictureAndText"),
            Self::Default => None,
        }
    }
}

/// A popup's `Representation`, member 4 of its nine-member option tuple.
///
/// Member 6 of the same tuple is the popup's `ShapeRepresentation`, a property
/// in its own right: over the 3 911 native popups of UT 11.5.27.75 it reads `0`
/// on 3 822, `3` on the 86 that say `None` and `2` on the 3 that say
/// `WhenActive`.  Requiring it to be `0` here therefore refused to read member 4
/// on 89 popups, three of which carry `<Representation>Text</Representation>`.
/// Member 4 alone is a total function of the native spelling on all 3 911
/// popups (`3` -> nothing 2 300 times, `1` -> `Picture` 1 163, `2` ->
/// `PictureAndText` 440, `0` -> `Text` 8), so the shape guard keeps only the
/// members that are constant across the corpus.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPopupSchema {
    representation: FormPopupRepresentation,
}

impl FormPopupSchema {
    pub const OPTIONS_SLOT: usize = 20;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        if wrapper != "22"
            || field_count < 30
            || !(field_count - 30).is_multiple_of(2)
            || item_tag != "Popup"
            || direct_discriminator != Some("1")
            || options.len() != 9
            || options.first().map(|field| field.trim()) != Some("7")
            || options.get(3).map(|field| field.trim()) != Some("2")
        {
            return None;
        }
        Some(Self {
            representation: FormPopupRepresentation::from_raw_scalar(options.get(4)?.trim())?,
        })
    }

    pub const fn representation(self) -> Option<&'static str> {
        self.representation.xml_value()
    }

    /// The popup's own `<Shape>`, member 5 of the same tuple.
    ///
    /// The member used to be a *guard*: the schema refused any tuple whose
    /// member 5 was not `0`, so a popup that carries a shape lost its
    /// `<Representation>` as well as its `<Shape>` -- a condition on one
    /// property's value deciding whether another is read at all.
    ///
    /// The code table is the one `FormButtonShapeSchema` already reads, and it
    /// is measured here, not borrowed: seed `hg7-e` against 8.3.27.2214
    /// carries six popups that differ only in these two elements --
    /// `<Representation>PictureAndText</Representation><Shape>Usual</Shape>`,
    /// neither, `Representation` alone, `Shape` alone,
    /// `<Shape>Oval</Shape><ShapeRepresentation>WhenActive</ShapeRepresentation>`
    /// and `<Shape>Auto</Shape>` -- and their tuples read `(4,5) = (2,1)`,
    /// `(3,0)`, `(2,0)`, `(3,1)`, `(3,2)` and `(3,0)` respectively. `Auto` is
    /// the state the platform writes no element for, so `0` is an absence and
    /// not a spelling; `Rectangle` and `None` are refused by the XDTO
    /// enumeration itself, so the type has no further value to miss.
    ///
    /// Census over the whole native population: the eight stand corpora spell
    /// `<Shape>` on 4 of their 16 217 popups -- `Usual` once and `Oval` three
    /// times, all in ERP УХ 3.2.12.6 -- and member 4 stays a total function of
    /// `<Representation>` across the 5 143 popups of the seven corpora whose
    /// dumped tuples were joined with the platform's element (`3` on the 3 208
    /// written none, `1`/`2`/`0` on exactly the 1 373/540/22 written `Picture`,
    /// `PictureAndText` and `Text`).
    pub fn shape(self, options: &[&str]) -> Option<&'static str> {
        match options.get(5)?.trim() {
            "1" => Some("Usual"),
            "2" => Some("Oval"),
            _ => None,
        }
    }
}

/// The two colours a `Popup` keeps in its own option tuple.
///
/// The tuple is the popup's, not the shape's, so the guard is the tuple itself:
/// wrapper `22`, tag `Popup`, nine members, member 0 spelling the tuple kind.
/// All 3 911 popups of the native UT 11.5.27.75 form dumps satisfy it, and
/// under the one colour grammar slot 7 reproduces `<BackColor>` on every one of
/// them (5 written) and slot 8 reproduces `<BorderColor>` on every one of them
/// (1 written), with the unset shape coinciding exactly with the absences.
///
/// `FormPopupSchema` reaches the same tuple behind three further equalities
/// that belong to the representation it reads, one of which -- member 6 being
/// `0` -- is the shape representation another schema reads as a property. That
/// narrower guard refuses 89 popups, and the single popup that carries a
/// `<BorderColor>` is one of them, which is why the colours read their tuple
/// through this guard instead. On the 3 822 popups both guards admit the two
/// agree exactly, and none of the 89 the narrow guard refuses carries a
/// `<BackColor>`, so nothing this schema adds contradicts what it replaces.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPopupColorSchema;

impl FormPopupColorSchema {
    pub const OPTIONS_SLOT: usize = FormPopupSchema::OPTIONS_SLOT;
    const OPTION_COUNT: usize = 9;
    const OPTION_KIND: &'static str = "7";
    pub const BACK_COLOR_OPTION_SLOT: usize = 7;
    pub const BORDER_COLOR_OPTION_SLOT: usize = 8;

    pub fn from_raw_layout(wrapper: &str, item_tag: &str, options: &[&str]) -> Option<Self> {
        (wrapper == "22"
            && item_tag == "Popup"
            && options.len() == Self::OPTION_COUNT
            && options.first().map(|field| field.trim()) == Some(Self::OPTION_KIND))
        .then_some(Self)
    }
}

/// The managed form's built-in navigator group is never published, and its
/// anonymous service items do not take part in emitted item numbering.
pub fn form_item_is_hidden_navigator(wrapper: &str, kind: &str) -> bool {
    matches!((wrapper, kind), ("22", "7"))
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormNestedAutoCommandBarSchema {
    marker: FormAutoCommandBarMarker,
    enabled: Option<bool>,
    group_vertical_align: Option<&'static str>,
    empty_shape: bool,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
struct FormAutoCommandBarMarker {
    horizontal_align: FormAutoCommandBarHorizontalAlign,
    autofill: bool,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormAutoCommandBarHorizontalAlign {
    Default,
    Center,
    Right,
    Auto,
}

impl FormAutoCommandBarHorizontalAlign {
    const fn xml_value(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Center => Some("Center"),
            Self::Right => Some("Right"),
            Self::Auto => Some("Auto"),
        }
    }
}

impl FormNestedAutoCommandBarSchema {
    pub const XML_TAG: &'static str = "AutoCommandBar";

    pub fn is_property(name: &[u8]) -> bool {
        name != b"ChildItems"
    }

    pub fn is_item_tag(tag: &str) -> bool {
        tag == Self::XML_TAG
    }

    pub const MARKER_SLOT: usize = 20;
    const MIN_FIELD_COUNT: usize = 29;
    const MAX_MARKER_BYTES: usize = 128;

    pub fn from_raw_layout(
        wrapper: &str,
        item_tag: &str,
        item_id: &str,
        direct_discriminator: Option<&str>,
        fields: &[&str],
    ) -> Option<Self> {
        if wrapper != "22"
            || fields.len() < Self::MIN_FIELD_COUNT
            || !(fields.len() - Self::MIN_FIELD_COUNT).is_multiple_of(2)
            || item_tag != "AutoCommandBar"
            || item_id == "-1"
            || direct_discriminator != Some("9")
        {
            return None;
        }
        let marker = parse_nested_auto_command_bar_marker(fields.get(Self::MARKER_SLOT)?)?;
        let enabled = (fields.get(10).map(|value| value.trim()) == Some("0")).then_some(false);
        let group_vertical_align = fields
            .len()
            .checked_sub(2)
            .and_then(|slot| fields.get(slot))
            .and_then(|value| form_group_vertical_align_xml(value));
        let empty_shape = fields.len() == Self::MIN_FIELD_COUNT
            && marker.horizontal_align == FormAutoCommandBarHorizontalAlign::Default
            && marker.autofill
            && enabled.is_none()
            && group_vertical_align.is_none();
        Some(Self {
            marker,
            enabled,
            group_vertical_align,
            empty_shape,
        })
    }

    pub const fn horizontal_align(self) -> Option<&'static str> {
        self.marker.horizontal_align.xml_value()
    }

    pub const fn autofill(self) -> bool {
        self.marker.autofill
    }

    pub const fn enabled(self) -> Option<bool> {
        self.enabled
    }

    pub const fn group_vertical_align(self) -> Option<&'static str> {
        self.group_vertical_align
    }

    pub const fn is_empty_shape(self) -> bool {
        self.empty_shape
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootAutoCommandBarSchema {
    marker: Option<FormAutoCommandBarMarker>,
}

impl FormRootAutoCommandBarSchema {
    /// An empty managed form can store an explicit zero bar flag. Native
    /// export still writes an unnamed bar with the default identity. The
    /// 8.5 reader lowers root 59 to 50 before this check (1c-fixtures#10).
    /// A missing or undecodable *present* record is not evidence of absence.
    pub fn implicit_empty_identity<'a>(
        revision: &str,
        trailing_fields: usize,
        fields: &[&'a str],
        split: impl Fn(&'a str) -> Option<Vec<&'a str>>,
    ) -> Option<(&'static str, &'static str)> {
        const TITLE_SLOT: usize = 10;
        if revision != "4" || !matches!(trailing_fields, 4 | 7) || fields.first()?.trim() != "50" {
            return None;
        }
        let header = fields.get(..FormRootPropertyBagSchema::COUNT_SLOT)?;
        for (index, value) in header.iter().enumerate() {
            let value = value.trim();
            match index {
                FormRootSettingsStorageSchema::SLOT => {
                    uuid::Uuid::parse_str(value).ok()?;
                }
                TITLE_SLOT => {
                    if split(value)?.as_slice() != ["1", "0"] {
                        return None;
                    }
                }
                _ => {
                    value.parse::<i64>().ok()?;
                }
            }
        }
        let bag = FormRootPropertyBagSchema::from_raw_layout(
            fields.get(FormRootPropertyBagSchema::COUNT_SLOT).copied(),
            fields.len(),
        )?;
        if bag.entry_count() != 0 {
            return None;
        }
        let [events, commands, bar_flag, children, tail @ ..] =
            fields.get(FormRootPropertyBagSchema::FIRST_ENTRY_SLOT..)?
        else {
            return None;
        };
        if bar_flag.trim() != "0"
            || children.trim() != "0"
            || split(events.trim())?.as_slice() != ["0", "1", "0"]
            || split(commands.trim())?.as_slice() != ["0"]
        {
            return None;
        }
        form_root_trailer_optional_blocks(Some("50"), tail)?;
        Some(("", "-1"))
    }

    /// The item id of a form's own command bar is `-1` on 5 200 of the 5 201
    /// forms of UT 11.5.27.75 -- and on the 5 201st it is an ordinary item id.
    /// Requiring `-1` therefore refused that one record outright and the whole
    /// `<AutoCommandBar>` block, its `<Autofill>false</Autofill>` and its
    /// fourteen buttons went unwritten.
    ///
    /// Evidence: `Documents/ЭлектроннаяСопроводительнаяВедомость/Forms/ОсновнаяФорма`
    /// carries `{22,{607,02023637-…},0,0,0,9,"ФормаКоманднаяПанель",…}` as a
    /// direct member of its form record, and the platform writes
    /// `<AutoCommandBar name="ФормаКоманднаяПанель" id="607">`.
    ///
    /// The `-1` route stays exactly as it was, so none of the 5 200 can change
    /// answer; a record with any other id is accepted only when it declares
    /// itself an auto command bar in slot 5, the same `9` the nested schema
    /// already requires.  On all 22 form records dumped for this package the
    /// two routes select the same record wherever the `-1` one selects any.
    pub fn from_raw_layout(wrapper: &str, item_id: &str, fields: &[&str]) -> Option<Self> {
        const AUTO_COMMAND_BAR_DISCRIMINATOR_SLOT: usize = 5;
        let legacy_root = wrapper == "19"
            && item_id == "-1"
            && fields.len() == 27
            && fields.get(AUTO_COMMAND_BAR_DISCRIMINATOR_SLOT) == Some(&"9");
        if wrapper != "22" && !legacy_root {
            return None;
        }
        if item_id != "-1"
            && fields
                .get(AUTO_COMMAND_BAR_DISCRIMINATOR_SLOT)
                .map(|field| field.trim())
                != Some("9")
        {
            return None;
        }
        let marker = match fields.get(FormNestedAutoCommandBarSchema::MARKER_SLOT) {
            Some(raw) => Some(
                parse_revision_one_auto_command_bar_marker(raw)
                    .or_else(|| parse_nested_auto_command_bar_marker(raw))?,
            ),
            None => None,
        };
        Some(Self { marker })
    }

    pub fn display_importance(self, fields: &[&str]) -> Option<&'static str> {
        FormChildItemDisplayImportanceSchema::from_raw_layout(
            "22",
            fields.len(),
            "AutoCommandBar",
            0,
        )
        .and_then(|schema| schema.display_importance(fields))
    }

    pub const fn horizontal_align(self) -> Option<&'static str> {
        match self.marker {
            Some(marker) => marker.horizontal_align.xml_value(),
            None => None,
        }
    }

    pub const fn autofill(self) -> Option<bool> {
        match self.marker {
            Some(marker) => Some(marker.autofill),
            None => None,
        }
    }
}

fn parse_auto_command_bar_marker_fields<const N: usize>(raw: &str) -> Option<[&str; N]> {
    if raw.len() > FormNestedAutoCommandBarSchema::MAX_MARKER_BYTES {
        return None;
    }
    let raw = raw.trim();
    let inner = raw.strip_prefix('{')?.strip_suffix('}')?;
    if inner.contains(['{', '}']) {
        return None;
    }
    let mut raw_fields = inner.split(',').map(str::trim);
    let mut fields = [""; N];
    for field in &mut fields {
        *field = raw_fields.next()?;
    }
    raw_fields.next().is_none().then_some(fields)
}

fn parse_nested_auto_command_bar_marker(raw: &str) -> Option<FormAutoCommandBarMarker> {
    // Revision one is shared by the root and nested panels in 8.5 records.
    if let Some(marker) = parse_revision_one_auto_command_bar_marker(raw) {
        return Some(marker);
    }
    let marker = parse_auto_command_bar_marker_fields::<3>(raw)?;
    if marker[0] != "0" {
        return None;
    }
    let horizontal_align = match marker[1] {
        "0" => FormAutoCommandBarHorizontalAlign::Default,
        "1" => FormAutoCommandBarHorizontalAlign::Center,
        "2" => FormAutoCommandBarHorizontalAlign::Right,
        "3" => FormAutoCommandBarHorizontalAlign::Auto,
        _ => return None,
    };
    let autofill = match marker[2] {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    Some(FormAutoCommandBarMarker {
        horizontal_align,
        autofill,
    })
}

fn parse_revision_one_auto_command_bar_marker(raw: &str) -> Option<FormAutoCommandBarMarker> {
    let marker = parse_auto_command_bar_marker_fields::<4>(raw)?;
    if marker[0] != "1" || marker[3] != "0" {
        return None;
    }
    let horizontal_align = match marker[1] {
        "0" => FormAutoCommandBarHorizontalAlign::Default,
        "1" => FormAutoCommandBarHorizontalAlign::Center,
        "2" => FormAutoCommandBarHorizontalAlign::Right,
        "3" => FormAutoCommandBarHorizontalAlign::Auto,
        _ => return None,
    };
    let autofill = match marker[2] {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    Some(FormAutoCommandBarMarker {
        horizontal_align,
        autofill,
    })
}

#[cfg(test)]
mod nested_auto_command_bar_tests {
    use super::*;

    fn fixture(marker: &str, field_count: usize) -> Vec<&str> {
        let mut fields = vec!["0"; field_count];
        if field_count > 10 {
            fields[10] = "1";
        }
        if field_count >= 2 {
            fields[field_count - 2] = "3";
        }
        fields[FormNestedAutoCommandBarSchema::MARKER_SLOT] = marker;
        fields
    }

    fn parse(
        fields: &[&str],
        discriminator: Option<&str>,
    ) -> Option<FormNestedAutoCommandBarSchema> {
        FormNestedAutoCommandBarSchema::from_raw_layout(
            "22",
            "AutoCommandBar",
            "58",
            discriminator,
            fields,
        )
    }

    #[test]
    fn extraction_autofill_and_empty_shape_fixtures_are_typed() {
        let empty = parse(&fixture("{0,0,1}", 29), Some("9")).unwrap();
        assert_eq!(empty.horizontal_align(), None);
        assert!(empty.autofill());
        assert!(empty.is_empty_shape());

        let configured = parse(&fixture("{0,2,0}", 31), Some("9")).unwrap();
        assert_eq!(configured.horizontal_align(), Some("Right"));
        assert!(!configured.autofill());
        assert!(!configured.is_empty_shape());
        assert_eq!(configured.group_vertical_align(), None);

        let mut with_child_align = fixture("{0,0,1}", 31);
        with_child_align[29] = "1";
        let aligned = parse(&with_child_align, Some("9")).unwrap();
        assert_eq!(aligned.group_vertical_align(), Some("Center"));
    }

    #[test]
    fn revision_one_nested_command_bars_preserve_empty_and_configured_shapes() {
        let empty = parse(&fixture("{1,0,1,0}", 29), Some("9")).unwrap();
        assert!(empty.is_empty_shape());
        assert!(empty.autofill());
        assert_eq!(empty.horizontal_align(), None);
        for marker in ["{1,2,1,0}", "{1,0,0,0}"] {
            assert!(
                !parse(&fixture(marker, 29), Some("9"))
                    .unwrap()
                    .is_empty_shape()
            );
        }
        for marker in ["{1,0,1,1}", "{1,0,1}", "{1,0,1,0,0}", "{2,0,1,0}"] {
            assert!(parse(&fixture(marker, 29), Some("9")).is_none(), "{marker}");
        }
    }

    #[test]
    fn discriminator_length_slot_and_enum_near_misses_fail_closed() {
        assert!(parse(&fixture("{0,0,1}", 29), Some("8")).is_none());
        assert!(parse(&fixture("{0,0,1}", 28), Some("9")).is_none());
        assert!(parse(&fixture("{0,0,1}", 30), Some("9")).is_none());
        for marker in [
            "{0,4,1}",
            "{0,0,2}",
            "{1,0,1}",
            "{0,0}",
            "{0,0,1,0}",
            "{0,0,1}tail",
        ] {
            assert!(parse(&fixture(marker, 29), Some("9")).is_none(), "{marker}");
        }
        let mut wrong_slot = fixture("{0,0,1}", 29);
        wrong_slot[FormNestedAutoCommandBarSchema::MARKER_SLOT] = "0";
        wrong_slot[19] = "{0,0,1}";
        assert!(parse(&wrong_slot, Some("9")).is_none());

        let huge_comma_marker = format!("{{0,0,1{}}}", ",".repeat(129));
        assert!(parse(&fixture(&huge_comma_marker, 29), Some("9")).is_none());
        let huge_whitespace_marker = format!("{{0,{},1}}", " ".repeat(129));
        assert!(parse(&fixture(&huge_whitespace_marker, 29), Some("9")).is_none());
        let huge_outer_whitespace_marker = format!("{}{{0,0,1}}", " ".repeat(129));
        assert!(parse(&fixture(&huge_outer_whitespace_marker, 29), Some("9")).is_none());
    }

    #[test]
    fn root_profile_marker_is_typed_and_present_malformed_marker_is_rejected() {
        let fields = fixture("{1,2,0,0}", 29);
        let schema = FormRootAutoCommandBarSchema::from_raw_layout("22", "-1", &fields).unwrap();
        assert_eq!(schema.horizontal_align(), Some("Right"));
        assert_eq!(schema.autofill(), Some(false));

        let platform_8_3_27_fields = fixture("{0,0,1}", 29);
        let platform_8_3_27_schema =
            FormRootAutoCommandBarSchema::from_raw_layout("22", "-1", &platform_8_3_27_fields)
                .unwrap();
        assert_eq!(platform_8_3_27_schema.horizontal_align(), None);
        assert_eq!(platform_8_3_27_schema.autofill(), Some(true));

        for marker in ["{1,4,0,0}", "{1,2,2,0}", "{0,2,0,0}", "{1,2,0}"] {
            let fields = fixture(marker, 29);
            assert!(
                FormRootAutoCommandBarSchema::from_raw_layout("22", "-1", &fields).is_none(),
                "{marker}"
            );
        }
        let huge_comma_marker = format!("{{1,2,0,0{}}}", ",".repeat(129));
        assert!(
            FormRootAutoCommandBarSchema::from_raw_layout(
                "22",
                "-1",
                &fixture(&huge_comma_marker, 29),
            )
            .is_none()
        );
        let huge_whitespace_marker = format!("{{1,{},0,0}}", " ".repeat(129));
        assert!(
            FormRootAutoCommandBarSchema::from_raw_layout(
                "22",
                "-1",
                &fixture(&huge_whitespace_marker, 29),
            )
            .is_none()
        );
        assert!(FormRootAutoCommandBarSchema::from_raw_layout("22", "58", &fields).is_none());
    }

    #[test]
    fn root_profile_preserves_genuinely_absent_marker_semantics() {
        let fields = vec!["0"; FormNestedAutoCommandBarSchema::MARKER_SLOT];
        let schema = FormRootAutoCommandBarSchema::from_raw_layout("22", "-1", &fields).unwrap();
        assert_eq!(schema.horizontal_align(), None);
        assert_eq!(schema.autofill(), None);
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPageSchema;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPageProperties {
    enable_content_change: Option<bool>,
    horizontal_stretch: Option<bool>,
    vertical_stretch: Option<bool>,
    group: Option<&'static str>,
    horizontal_align: Option<&'static str>,
    vertical_align: Option<&'static str>,
    children_align: Option<&'static str>,
    child_items_width: Option<&'static str>,
    horizontal_spacing: Option<&'static str>,
    vertical_spacing: Option<&'static str>,
    scroll_on_compress: Option<bool>,
}

impl FormPageSchema {
    pub const OPTIONS_SLOT: usize = 20;
    /// Option slots of the spacing pair and the children width on a `Page`.
    /// UT 11.5.27.75 native tree, 6 807 traced pages: slot 10 is a total
    /// function for `HorizontalSpacing` (95 present), slot 11 for
    /// `VerticalSpacing` (110) and slot 3 for `ChildItemsWidth` (39), all three
    /// under the shared enumeration tables and with no counter-example.
    const HORIZONTAL_SPACING_OPTION_SLOT: usize = 10;
    const VERTICAL_SPACING_OPTION_SLOT: usize = 11;
    const CHILD_ITEMS_WIDTH_OPTION_SLOT: usize = 3;
    const SCROLL_ON_COMPRESS_OPTION_SLOT: usize = 15;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        (wrapper == "22"
            && field_count >= 30
            && (field_count - 30).is_multiple_of(2)
            && item_tag == "Page"
            && direct_discriminator == Some("4")
            && options.len() == 20
            && options.first().map(|field| field.trim()) == Some("18"))
        .then_some(Self)
    }

    /// The grouping triple of a `Page`'s option bag, read off the three slots
    /// that carry it in *both* revisions of the bag.
    ///
    /// Evidence, the compiled bodies of six ERP УХ 3.2.12.6 forms joined
    /// against the pages the platform writes for them, fourteen pages in all
    /// and no counter-example: the canonical `18`-lead 20-member bag
    /// (`Catalogs/ЭлементыФинансовыхОтчетов/Forms/
    /// РедактированиеЭлементаУсловногоОформления` page `СтраницаУсловие`
    /// `(1,1,1)` -> `Horizontal`, `Catalogs/ТиповыеОперацииМеждународныйУчет/
    /// Forms/ФормаЭлемента` page `СтраницаВыберитеПланСчетов` `(1,1,3)` ->
    /// `AlwaysHorizontal`, four more `(0,0,0)` pages with no element) and the
    /// short `17`-lead 18-member one
    /// (`InformationRegisters/ЗапросыВычислявшиеРасхождения/Forms/ФормаЗаписи`
    /// page `Группа1`, `Catalogs/ЭтапыСогласования/Forms/ФормаСписка` page
    /// `ПустойМаршрут` and `.../ФормаНастройкиУсловногоПерехода` page
    /// `УсловныйПереход`, all `(1,1,1)` -> `Horizontal`, against five sibling
    /// pages of the same three forms reading `(0,0,0)` with no element) put the
    /// same codes in the same three slots.
    pub fn group_from_options(options: &[&str]) -> Option<&'static str> {
        match (
            options.get(2).map(|field| field.trim()),
            options.get(16).map(|field| field.trim()),
            options.get(17).map(|field| field.trim()),
        ) {
            (Some("1"), Some("1"), Some("1")) => Some("Horizontal"),
            (Some("1"), Some("2"), Some("2")) => Some("HorizontalIfPossible"),
            (Some("1"), Some("1"), Some("3")) => Some("AlwaysHorizontal"),
            _ => None,
        }
    }

    /// Whether an option bag is the short `17`/18 revision of a `Page`'s.
    ///
    /// The short bag is *not* admitted as the whole schema: only the two
    /// members measured against the platform below are read out of it, and its
    /// remaining ones -- the spacing pair, the alignment pair, the children
    /// width, the scroll flag, the colour and the picture -- have no such
    /// measurement, so every reader but those two keeps refusing it rather than
    /// reading a canonical slot number in a bag two members shorter.
    fn is_short_revision(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> bool {
        wrapper == "22"
            && field_count >= 30
            && (field_count - 30).is_multiple_of(2)
            && item_tag == "Page"
            && direct_discriminator == Some("4")
            && options.len() == 18
            && options.first().map(|field| field.trim()) == Some("17")
    }

    /// The grouping of a `Page` whose option bag is the short `17`/18 revision.
    pub fn short_revision_group(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<&'static str> {
        Self::is_short_revision(
            wrapper,
            field_count,
            item_tag,
            direct_discriminator,
            options,
        )
        .then(|| Self::group_from_options(options))
        .flatten()
    }

    /// `<ShowTitle>false</ShowTitle>` of a `Page` whose option bag is the short
    /// `17`/18 revision, read off the same slot the canonical bag holds it in.
    ///
    /// `FormChildItemShowTitleSchema` reads member 6 of the canonical bag and
    /// admits nothing else; the short bag holds the same flag in the same
    /// member. Evidence, the compiled bodies of eleven ERP УХ 3.2.12.6 forms
    /// joined against the pages the platform writes for them -- 28 pages, both
    /// revisions, no counter-example: member 6 reads `0` on exactly the two
    /// that carry `<ShowTitle>false</ShowTitle>`
    /// (`Catalogs/ОписиИсходящихДокументовВНалоговыеОрганы/Forms/
    /// ФормаЗагруженныхXMLФайлов` page `ГруппаПодтверждение` and
    /// `CommonForms/РабочийСтолОператораОтправки` page
    /// `ГруппаПраваяОтчетность`, both short) and `1` on the other 26, of which
    /// thirteen are canonical and thirteen short.
    pub fn short_revision_show_title(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<bool> {
        if !Self::is_short_revision(
            wrapper,
            field_count,
            item_tag,
            direct_discriminator,
            options,
        ) {
            return None;
        }
        (options.get(6).map(|field| field.trim()) == Some("0")).then_some(false)
    }

    pub fn properties(self, fields: &[&str], options: &[&str]) -> FormPageProperties {
        let group = Self::group_from_options(options);
        FormPageProperties {
            enable_content_change: match fields.get(9).map(|field| field.trim()) {
                Some("1") => Some(true),
                _ => None,
            },
            horizontal_stretch: match fields.get(14).map(|field| field.trim()) {
                Some("0") => Some(false),
                Some("1") => Some(true),
                _ => None,
            },
            vertical_stretch: match fields.get(15).map(|field| field.trim()) {
                Some("0") => Some(false),
                Some("1") => Some(true),
                _ => None,
            },
            group,
            // The alignment code runs `0 -> Left`, `1 -> Center`,
            // `2 -> Right`, `3 -> nothing`, the same table the grouping
            // controls use; only `Center` used to be decoded, so the 37 left-
            // and 47 right-aligned pages were dropped.  UT 11.5.27.75, all
            // 6 983 traced pages: option member 12 is a total function of the
            // platform answer with those four codes and no other, and no code
            // maps to two answers.
            horizontal_align: match options.get(12).map(|field| field.trim()) {
                Some("0") => Some("Left"),
                Some("1") => Some("Center"),
                Some("2") => Some("Right"),
                _ => None,
            },
            // The vertical code runs `0 -> Top`, `1 -> Center`, `2 -> Bottom`,
            // `3 -> nothing`, the same four-code table the horizontal one uses;
            // `Top` used to be missing, which dropped the three top-aligned
            // pages.  UT 11.5.27.75, all 7 016 traced pages: option member 13
            // is a total function of the platform answer -- `3` on the 6 779
            // pages without the element and `0`/`1`/`2` on exactly the
            // 3/223/11 that say `Top`, `Center` and `Bottom`.
            vertical_align: match options.get(13).map(|field| field.trim()) {
                Some("0") => Some("Top"),
                Some("1") => Some("Center"),
                Some("2") => Some("Bottom"),
                _ => None,
            },
            // `ChildrenAlign` rides option member 14 under the same six-code
            // table the `UsualGroup` tuple uses one member further along: over
            // all 7 016 traced pages the member is `0` on the 7 014 without the
            // element and `1`/`6` on exactly the two that say `None` and
            // `TitlesLeftDataAuto`, with no code mapping to two answers.
            children_align: match options.get(14).map(|field| field.trim()) {
                Some("1") => Some("None"),
                Some("2") => Some("ItemsLeftTitlesLeft"),
                Some("3") => Some("ItemsRightTitlesLeft"),
                Some("4") => Some("ItemsLeftTitlesRight"),
                Some("5") => Some("ItemsRightTitlesRight"),
                Some("6") => Some("TitlesLeftDataAuto"),
                _ => None,
            },
            child_items_width: options
                .get(Self::CHILD_ITEMS_WIDTH_OPTION_SLOT)
                .and_then(|field| form_children_width_xml(field)),
            horizontal_spacing: options
                .get(Self::HORIZONTAL_SPACING_OPTION_SLOT)
                .and_then(|field| form_item_spacing_xml(field)),
            vertical_spacing: options
                .get(Self::VERTICAL_SPACING_OPTION_SLOT)
                .and_then(|field| form_item_spacing_xml(field)),
            // `ScrollOnCompress` lives in the page's own option tuple, not in
            // the top-level slot the reader used to sample: UT 11.5.27.75, all
            // 6 983 traced pages, option member 15 is `1` on exactly the 104
            // pages the platform writes `<ScrollOnCompress>true` on and `0` on
            // the other 6 879, with no counter-example.  The former rule (top
            // level slot 11, gated on slot 8 opening a brace) missed 103 of the
            // 104 and invented 15 the platform never writes.
            scroll_on_compress: match options
                .get(Self::SCROLL_ON_COMPRESS_OPTION_SLOT)
                .map(|field| field.trim())
            {
                Some("1") => Some(true),
                _ => None,
            },
        }
    }

    /// The four members of a short-`17`/18-revision page that were measured
    /// against the platform, and nothing else.
    ///
    /// The stretch pair is not in the option bag at all -- it is top-level
    /// slots 14 and 15, which the canonical reader already samples -- so the
    /// short bag only gated it. The two members that *are* in the bag sit in
    /// the same slots the canonical bag holds them in, exactly as the grouping
    /// triple and the title flag above already do.
    ///
    /// Census over the whole population the construct has: 122 short-revision
    /// pages, all of them in ERP УХ 3.2.12.6 -- the other seven stand corpora
    /// spell no short page bag at all, all 17 963 of their pages carry the
    /// canonical `18`/20 one -- joined against the pages the platform writes.
    /// Top-level slot 14 reads `2` on all 121 that carry no
    /// `<HorizontalStretch>` and `1` on exactly the one that carries `true`;
    /// slot 15 reads `2` on 120 and `1` on exactly the two that carry
    /// `<VerticalStretch>true</VerticalStretch>`. Of the 119 whose bag the
    /// dump carries in full, member 11 reads `0` on all 118 that carry no
    /// `<VerticalSpacing>` and `2` on exactly the one that carries `Half`, and
    /// member 13 reads `3` on all 118 that carry no `<VerticalAlign>` and `0`
    /// on exactly the one that carries `Top` -- the same codes, under the same
    /// two tables, the canonical revision uses. Every remaining member of the
    /// short bag stays unread: nothing measures it.
    pub fn short_revision_properties(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        fields: &[&str],
        options: &[&str],
    ) -> Option<FormPageProperties> {
        if !Self::is_short_revision(
            wrapper,
            field_count,
            item_tag,
            direct_discriminator,
            options,
        ) {
            return None;
        }
        // Every member the canonical bag is read at sits in the same slot
        // here: ERP WE 2.5.8 (4 271 short pages, compatibility 8.3.17) makes
        // option members 3, 10, 11, 12, 13 and 15 and top-level slots 9, 14
        // and 15 total functions of `ChildItemsWidth`, the spacing pair, the
        // alignment pair, `ScrollOnCompress`, `EnableContentChange` and the
        // stretch pair under the canonical tables. The grouping keeps its own
        // short reader.
        Some(FormPageProperties {
            group: None,
            ..Self.properties(fields, options)
        })
    }

    pub const fn picture_option_slot(self) -> usize {
        1
    }

    /// Option member 1 carries the page picture in both the canonical and
    /// short revisions. Across all 25 101 observed pages it is populated
    /// exactly when the platform publishes a picture value.
    pub fn picture_revision(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        (Self::from_raw_layout(
            wrapper,
            field_count,
            item_tag,
            direct_discriminator,
            options,
        )
        .is_some()
            || Self::is_short_revision(
                wrapper,
                field_count,
                item_tag,
                direct_discriminator,
                options,
            ))
        .then_some(Self)
    }

    /// A page's picture value is the ordinary picture value, all three of its
    /// kinds included.
    ///
    /// The payload kind used to be excluded here alone, which is a bound on the
    /// value's own shape stated outside the schema that owns that shape: the
    /// three kinds are told apart by their declared member counts and their
    /// own members, and the page reads the value at the same option slot
    /// whatever the kind is. ERP УХ 3.2.12.6
    /// `DataProcessors/ОбщиеОбъектыРеглОтчетности/Forms/ФормаСозданияОтчета`
    /// page `ГруппаРанееСозданные` carries `{4,3,{0},"",31,15,1,{<payload>},
    /// 0,""}` and the platform writes `<Picture><xr:Abs>Picture.png</xr:Abs>
    /// <xr:LoadTransparent>true</xr:LoadTransparent>
    /// <xr:TransparentPixel x="31" y="15"/></Picture>` for it, together with
    /// the `Picture.png` file beside the form; the exclusion dropped both.
    pub fn picture(self, value: &[&str]) -> Option<FormPictureValueSchema> {
        FormPictureValueSchema::from_raw_layout(value)
    }
}

impl FormPageProperties {
    pub const fn enable_content_change(self) -> Option<bool> {
        self.enable_content_change
    }

    pub const fn horizontal_stretch(self) -> Option<bool> {
        self.horizontal_stretch
    }

    pub const fn vertical_stretch(self) -> Option<bool> {
        self.vertical_stretch
    }

    pub const fn group(self) -> Option<&'static str> {
        self.group
    }

    pub const fn horizontal_align(self) -> Option<&'static str> {
        self.horizontal_align
    }

    pub const fn vertical_align(self) -> Option<&'static str> {
        self.vertical_align
    }

    pub const fn children_align(self) -> Option<&'static str> {
        self.children_align
    }

    pub const fn child_items_width(self) -> Option<&'static str> {
        self.child_items_width
    }

    pub const fn horizontal_spacing(self) -> Option<&'static str> {
        self.horizontal_spacing
    }

    pub const fn vertical_spacing(self) -> Option<&'static str> {
        self.vertical_spacing
    }

    pub const fn scroll_on_compress(self) -> Option<bool> {
        self.scroll_on_compress
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormUsualGroupHeaderXmlProperty {
    Title,
    Shortcut,
    TitleTextColor,
    TitleFont,
    ToolTip,
    ToolTipRepresentation,
}

pub const FORM_USUAL_GROUP_HEADER_XML_ORDER: &[FormUsualGroupHeaderXmlProperty] = &[
    FormUsualGroupHeaderXmlProperty::Title,
    FormUsualGroupHeaderXmlProperty::TitleTextColor,
    FormUsualGroupHeaderXmlProperty::TitleFont,
    FormUsualGroupHeaderXmlProperty::ToolTip,
    FormUsualGroupHeaderXmlProperty::ToolTipRepresentation,
    // `Shortcut` closes the header: on the 10 native groups that carry it, it
    // trails `Title` (10), `ToolTipRepresentation` (1), `ReadOnly` (1) and
    // `EnableContentChange` (1) and leads `ShowTitle` (9), `Behavior` (9),
    // `Representation` (8), `Group` (4), `ChildItemsWidth` (2), `ThroughAlign`
    // (1) and `HorizontalStretch` (1).  It never shares a group with
    // `TitleTextColor`, `TitleFont` or `ToolTip`, so the end of the header is
    // the nearest position that satisfies every observed pair.
    FormUsualGroupHeaderXmlProperty::Shortcut,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormUsualGroupXmlAnchor {
    BeforeTitle,
    BeforeGroup,
    BeforeBehavior,
    AfterBehavior,
    AfterRepresentation,
    AfterShowTitle,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormUsualGroupXmlProperty {
    ReadOnly,
    Enabled,
    EnableContentChange,
    GroupHorizontalAlign,
    GroupVerticalAlign,
    ChildrenAlign,
    HorizontalSpacing,
    VerticalSpacing,
    HorizontalAlign,
    VerticalAlign,
    CollapsedRepresentationTitle,
    Collapsed,
    ControlRepresentation,
    Format,
    ShowLeftMargin,
    United,
    ChildItemsWidth,
    BackColor,
    HiddenStateTitleBackColor,
    ThroughAlign,
    CurrentRowUse,
}

pub const FORM_USUAL_GROUP_XML_ORDER: &[FormUsualGroupXmlProperty] = &[
    // `Enabled` leads `ReadOnly` on all 3 native groups that carry both, and
    // both lead `EnableContentChange` (4 each); never the other way round.
    FormUsualGroupXmlProperty::Enabled,
    FormUsualGroupXmlProperty::ReadOnly,
    FormUsualGroupXmlProperty::EnableContentChange,
    FormUsualGroupXmlProperty::GroupHorizontalAlign,
    FormUsualGroupXmlProperty::GroupVerticalAlign,
    FormUsualGroupXmlProperty::ChildrenAlign,
    FormUsualGroupXmlProperty::HorizontalSpacing,
    FormUsualGroupXmlProperty::VerticalSpacing,
    FormUsualGroupXmlProperty::HorizontalAlign,
    FormUsualGroupXmlProperty::VerticalAlign,
    FormUsualGroupXmlProperty::CollapsedRepresentationTitle,
    FormUsualGroupXmlProperty::Collapsed,
    FormUsualGroupXmlProperty::ControlRepresentation,
    FormUsualGroupXmlProperty::Format,
    FormUsualGroupXmlProperty::ShowLeftMargin,
    FormUsualGroupXmlProperty::United,
    FormUsualGroupXmlProperty::ChildItemsWidth,
    FormUsualGroupXmlProperty::BackColor,
    // The one native usual group that carries `HiddenStateTitleBackColor`
    // writes it behind `Title`, `Behavior`, `Representation` and `ShowTitle`
    // and ahead of `ExtendedTooltip` and `ChildItems`; it shares no group with
    // `BackColor`, `ThroughAlign` or `CurrentRowUse`, so it joins their site
    // rather than opening a second one.
    FormUsualGroupXmlProperty::HiddenStateTitleBackColor,
    FormUsualGroupXmlProperty::ThroughAlign,
    // The one native usual group that carries `CurrentRowUse` writes it
    // behind `Title`, `HorizontalStretch`, `GroupHorizontalAlign`, `Group`,
    // `Representation`, `ShowTitle` and `BackColor`, and ahead of
    // `ExtendedTooltip` and `ChildItems`.
    FormUsualGroupXmlProperty::CurrentRowUse,
];

impl FormUsualGroupXmlProperty {
    pub const fn anchor(self) -> FormUsualGroupXmlAnchor {
        match self {
            Self::ReadOnly | Self::Enabled | Self::EnableContentChange => {
                FormUsualGroupXmlAnchor::BeforeTitle
            }
            Self::GroupHorizontalAlign | Self::GroupVerticalAlign => {
                FormUsualGroupXmlAnchor::BeforeGroup
            }
            Self::ChildrenAlign
            | Self::HorizontalSpacing
            | Self::VerticalSpacing
            | Self::HorizontalAlign
            | Self::VerticalAlign => FormUsualGroupXmlAnchor::BeforeBehavior,
            Self::CollapsedRepresentationTitle | Self::Collapsed | Self::ControlRepresentation => {
                FormUsualGroupXmlAnchor::AfterBehavior
            }
            Self::Format | Self::ShowLeftMargin | Self::United | Self::ChildItemsWidth => {
                FormUsualGroupXmlAnchor::AfterRepresentation
            }
            Self::BackColor
            | Self::HiddenStateTitleBackColor
            | Self::ThroughAlign
            | Self::CurrentRowUse => FormUsualGroupXmlAnchor::AfterShowTitle,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormUsualGroupSchema;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormUsualGroupProperties {
    enabled: Option<bool>,
    read_only: Option<bool>,
    enable_content_change: Option<bool>,
    group_horizontal_align: Option<&'static str>,
    group_vertical_align: Option<FormUsualGroupGroupVerticalAlign>,
    children_align: Option<&'static str>,
    horizontal_spacing: Option<&'static str>,
    vertical_spacing: Option<&'static str>,
    child_items_width: Option<&'static str>,
    control_representation: Option<&'static str>,
    collapsed: Option<bool>,
    horizontal_align: Option<&'static str>,
    vertical_align: Option<&'static str>,
    through_align: Option<&'static str>,
    united: Option<bool>,
    show_left_margin: Option<bool>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormUsualGroupGroupVerticalAlign {
    Top,
    Center,
    Bottom,
}

impl FormUsualGroupGroupVerticalAlign {
    /// Decoded through the one shared alignment table, so this owner cannot
    /// drift away from the other seventeen that read the same enumeration.
    pub fn from_raw_value(raw: &str) -> Option<Self> {
        match form_group_vertical_align_xml(raw)? {
            "Top" => Some(Self::Top),
            "Center" => Some(Self::Center),
            "Bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Center => "Center",
            Self::Bottom => "Bottom",
        }
    }
}

/// Reads the form-item binding published by container groups as
/// `<AssociatedTableElementId>`. A census of all eight corpora places the raw
/// item id in option member 26 for `UsualGroup` and member 4 for `Pages`; zero
/// is the unbound state and no observed value maps to two platform answers.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormGroupAssociatedTableElementSchema {
    option_slot: usize,
}

impl FormGroupAssociatedTableElementSchema {
    pub fn for_item_tag(item_tag: &str) -> Option<Self> {
        match item_tag {
            "UsualGroup" => Some(Self { option_slot: 26 }),
            "Pages" => Some(Self { option_slot: 4 }),
            _ => None,
        }
    }

    pub fn item_id<'a>(self, options: &'a [&'a str]) -> Option<&'a str> {
        let value = options.get(self.option_slot)?.trim();
        match value {
            "-1" => Some(""),
            "0" => None,
            _ => value.parse::<u64>().ok().map(|_| value),
        }
    }
}

impl FormUsualGroupSchema {
    pub const OPTIONS_SLOT: usize = 20;
    const GROUP_HORIZONTAL_ALIGN_REVERSE_OFFSET: usize = 3;
    const GROUP_VERTICAL_ALIGN_REVERSE_OFFSET: usize = 2;
    /// UT 11.5.27.75 native tree, 26 258 traced groups: option slot 15 is a
    /// total function for `HorizontalSpacing` (825 present), slot 16 for
    /// `VerticalSpacing` (732) and slot 2 for `ChildItemsWidth` (472), all under
    /// the shared enumeration tables and with no counter-example.
    const HORIZONTAL_SPACING_OPTION_SLOT: usize = 15;
    const VERTICAL_SPACING_OPTION_SLOT: usize = 16;
    const CHILD_ITEMS_WIDTH_OPTION_SLOT: usize = 2;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        // A `UsualGroup` is the same `30 + 2n` layout family that `Page` and
        // `Popup` already state structurally, so it is tested structurally here
        // too.  The previous guard listed the fourteen even counts that happened
        // to be in view when it was written and so rejected 48 of the 26 258
        // native groups outright - every count of 56, 58, 62, 64, 66, 68, 70,
        // 72, 74, 76, 80, 86 and 88 - while admitting 60.  Rejecting the item
        // discards the whole property bag, not just one property: one of the 48
        // carries `GroupVerticalAlign`, `HorizontalSpacing`, `VerticalSpacing`
        // and `ChildItemsWidth` at once.
        (field_count >= 30
            && (field_count - 30).is_multiple_of(2)
            && matches!(
                (
                    wrapper,
                    item_tag,
                    direct_discriminator,
                    options.len(),
                    options.first().map(|field| field.trim()),
                ),
                ("22", "UsualGroup", Some("5"), 29, Some("29"))
            ))
        .then_some(Self)
    }

    pub fn properties(self, fields: &[&str], options: &[&str]) -> FormUsualGroupProperties {
        FormUsualGroupProperties {
            enabled: (fields.get(10).map(|field| field.trim()) == Some("0")).then_some(false),
            read_only: (fields.get(11).map(|field| field.trim()) == Some("1")).then_some(true),
            enable_content_change: (fields.get(9).map(|field| field.trim()) == Some("1"))
                .then_some(true),
            group_horizontal_align: self.group_horizontal_align(fields),
            group_vertical_align: self.group_vertical_align(fields),
            // The two right-titled codes used to be missing from the table.
            // UT 11.5.27.75, all 26 672 traced `UsualGroup` items: option
            // member 20 is a total function of the platform answer -- `0` on
            // the 26 629 groups without a `<ChildrenAlign>` and `1`..`6` on the
            // 9/30/7/1/4/2 that say `None`, `ItemsLeftTitlesLeft`,
            // `ItemsRightTitlesLeft`, `ItemsLeftTitlesRight`,
            // `ItemsRightTitlesRight` and `TitlesLeftDataAuto`, with no code
            // mapping to two answers.
            children_align: options.get(20).and_then(|field| match field.trim() {
                "1" => Some("None"),
                "2" => Some("ItemsLeftTitlesLeft"),
                "3" => Some("ItemsRightTitlesLeft"),
                "4" => Some("ItemsLeftTitlesRight"),
                "5" => Some("ItemsRightTitlesRight"),
                "6" => Some("TitlesLeftDataAuto"),
                _ => None,
            }),
            horizontal_spacing: options
                .get(Self::HORIZONTAL_SPACING_OPTION_SLOT)
                .and_then(|field| form_item_spacing_xml(field)),
            vertical_spacing: options
                .get(Self::VERTICAL_SPACING_OPTION_SLOT)
                .and_then(|field| form_item_spacing_xml(field)),
            child_items_width: options
                .get(Self::CHILD_ITEMS_WIDTH_OPTION_SLOT)
                .and_then(|field| form_children_width_xml(field)),
            control_representation: (options.get(11).map(|field| field.trim()) == Some("1"))
                .then_some("Picture"),
            collapsed: (options.get(12).map(|field| field.trim()) == Some("1")).then_some(true),
            horizontal_align: options.get(17).and_then(|field| match field.trim() {
                "0" => Some("Left"),
                "1" => Some("Center"),
                "2" => Some("Right"),
                _ => None,
            }),
            vertical_align: options.get(18).and_then(|field| match field.trim() {
                "0" => Some("Top"),
                "1" => Some("Center"),
                "2" => Some("Bottom"),
                _ => None,
            }),
            through_align: options.get(19).and_then(|field| match field.trim() {
                "0" => Some("Use"),
                "1" => Some("DontUse"),
                _ => None,
            }),
            united: (options.get(21).map(|field| field.trim()) == Some("0")).then_some(false),
            show_left_margin: (options.get(13).map(|field| field.trim()) == Some("0"))
                .then_some(false),
        }
    }

    pub fn height(self, fields: &[&str]) -> Option<String> {
        let value = fields.get(13)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    pub fn shortcut_field<'a>(self, fields: &'a [&'a str]) -> Option<&'a str> {
        fields.get(18).copied()
    }

    pub fn format_field<'a>(self, options: &'a [&'a str]) -> Option<&'a str> {
        options.get(6).copied()
    }

    pub fn collapsed_representation_title_field<'a>(
        self,
        options: &'a [&'a str],
    ) -> Option<&'a str> {
        options.get(14).copied()
    }

    fn group_horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        let slot = fields
            .len()
            .checked_sub(Self::GROUP_HORIZONTAL_ALIGN_REVERSE_OFFSET)?;
        form_group_horizontal_align_xml(fields.get(slot)?)
    }

    fn group_vertical_align(self, fields: &[&str]) -> Option<FormUsualGroupGroupVerticalAlign> {
        let slot = fields
            .len()
            .checked_sub(Self::GROUP_VERTICAL_ALIGN_REVERSE_OFFSET)?;
        FormUsualGroupGroupVerticalAlign::from_raw_value(fields.get(slot)?)
    }
}

impl FormUsualGroupProperties {
    pub const fn enabled(self) -> Option<bool> {
        self.enabled
    }

    pub const fn read_only(self) -> Option<bool> {
        self.read_only
    }

    pub const fn enable_content_change(self) -> Option<bool> {
        self.enable_content_change
    }

    pub const fn group_horizontal_align(self) -> Option<&'static str> {
        self.group_horizontal_align
    }

    pub const fn group_vertical_align(self) -> Option<FormUsualGroupGroupVerticalAlign> {
        self.group_vertical_align
    }

    pub const fn child_items_width(self) -> Option<&'static str> {
        self.child_items_width
    }

    pub const fn children_align(self) -> Option<&'static str> {
        self.children_align
    }

    pub const fn horizontal_spacing(self) -> Option<&'static str> {
        self.horizontal_spacing
    }

    pub const fn vertical_spacing(self) -> Option<&'static str> {
        self.vertical_spacing
    }

    pub const fn control_representation(self) -> Option<&'static str> {
        self.control_representation
    }

    pub const fn collapsed(self) -> Option<bool> {
        self.collapsed
    }

    pub const fn horizontal_align(self) -> Option<&'static str> {
        self.horizontal_align
    }

    pub const fn vertical_align(self) -> Option<&'static str> {
        self.vertical_align
    }

    pub const fn through_align(self) -> Option<&'static str> {
        self.through_align
    }

    pub const fn united(self) -> Option<bool> {
        self.united
    }

    pub const fn show_left_margin(self) -> Option<bool> {
        self.show_left_margin
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormPictureValueKind {
    Empty,
    Reference,
    Embedded,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPictureValueSchema {
    kind: FormPictureValueKind,
    load_transparent: bool,
    transparent_pixel: Option<(i64, i64)>,
}

impl FormPictureValueSchema {
    pub fn from_raw_layout(value: &[&str]) -> Option<Self> {
        if value.first().map(|field| field.trim()) != Some("4")
            || value.get(3).map(|field| field.trim()) != Some("\"\"")
        {
            return None;
        }
        // Members 4 and 5 are the transparent pixel's coordinates, `-1, -1`
        // when the picture declares none. The pair was read as a fixed `-1,
        // -1` prologue, so a record that does declare a pixel failed the shape
        // test and the whole picture went unwritten -- not just the pixel.
        //
        // Evidence: UT 11.5.27.75,
        // `Catalogs/ИсточникиДанныхПланирования/Forms/ФормаЗаполнения`
        // `PictureField` `ПравилоЗаполненияПрисоединять`, whose picture record
        // reads `{4,3,{0},"",7,4,1,{<payload>},0,""}` and which the platform
        // writes as `<xr:Abs>ValuesPicture.bmp</xr:Abs>`,
        // `<xr:LoadTransparent>true</xr:LoadTransparent>` and
        // `<xr:TransparentPixel x="7" y="4"/>`. The same pair in the same two
        // members is what the `ExtPicture` writer already reads for the
        // stand-alone common pictures.
        let transparent_pixel = match (
            value.get(4).map(|field| field.trim()),
            value.get(5).map(|field| field.trim()),
        ) {
            (Some("-1"), Some("-1")) => None,
            (Some(x), Some(y)) => Some((x.parse().ok()?, y.parse().ok()?)),
            _ => return None,
        };
        let load_transparent = match value.get(6).map(|field| field.trim()) {
            Some("0") => false,
            Some("1") => true,
            _ => return None,
        };
        let kind =
            match value.get(1).map(|field| field.trim()) {
                Some("0")
                    if value.len() == 9
                        && value.get(2).map(|field| field.trim()) == Some("{0}")
                        && value.get(7).map(|field| field.trim()) == Some("0")
                        && value.get(8).map(|field| field.trim()) == Some("\"\"") =>
                {
                    FormPictureValueKind::Empty
                }
                Some("1")
                    if value.len() == 9
                        && value.get(2).map(|field| field.trim()).is_some_and(|field| {
                            field.starts_with('{') && field.ends_with('}')
                        })
                        && value.get(7).map(|field| field.trim()) == Some("0")
                        && value.get(8).map(|field| field.trim()) == Some("\"\"") =>
                {
                    FormPictureValueKind::Reference
                }
                Some("3")
                    if value.len() == 10
                        && value.get(2).map(|field| field.trim()) == Some("{0}")
                        && value.get(7).map(|field| field.trim()).is_some_and(|field| {
                            field.starts_with('{') && field.ends_with('}')
                        })
                        && value.get(8).map(|field| field.trim()) == Some("0")
                        && value.get(9).map(|field| field.trim()) == Some("\"\"") =>
                {
                    FormPictureValueKind::Embedded
                }
                _ => return None,
            };
        Some(Self {
            kind,
            load_transparent,
            transparent_pixel,
        })
    }

    pub const fn kind(self) -> FormPictureValueKind {
        self.kind
    }

    pub const fn load_transparent(self) -> bool {
        self.load_transparent
    }

    pub const fn transparent_pixel(self) -> Option<(i64, i64)> {
        self.transparent_pixel
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormCommandCurrentRowUse {
    Use,
    DontUse,
}

impl FormCommandCurrentRowUse {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Use => "Use",
            Self::DontUse => "DontUse",
        }
    }
}

/// Document main tables keep their implicit standard list fields when the
/// query renames the reference. The aliased reference itself is still filtered
/// as a selected column by the dynamic-list query resolver.
pub fn form_dynamic_list_aliased_reference_suppresses_auto_fields(owner_kind: &str) -> bool {
    owner_kind != "Document"
}

/// Appends a command action whose name and attributes are already XML-escaped.
pub fn append_form_command_action_xml(xml: &mut String, attributes: &str, action: &str) {
    use std::fmt::Write as _;
    let _ = write!(xml, "\t\t\t<Action{attributes}>{action}</Action>\r\n");
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCommandSchema<'a> {
    picture: FormPictureValueSchema,
    current_row_use: Option<FormCommandCurrentRowUse>,
    associated_table_element_id: Option<&'a str>,
    extra_action_slots: (usize, usize),
}

/// The exact empty later binding in a command or event trailer.
pub fn is_cleared_after(handler: &str, code: &str) -> bool {
    handler.trim() == r#""""# && code.trim() == "0"
}

impl<'a> FormCommandSchema<'a> {
    pub const ACTION_XML_NAME: &'static str = "Action";
    pub const ACTION_BINDING_COUNT_SLOT: usize = 15;
    pub const PRIMARY_ACTION_CALL_TYPE_SLOT: usize = 16;
    const PRIMARY_ACTION_SLOT: usize = 8;

    pub const IDENTITY_SLOT: usize = 1;
    pub const NAME_SLOT: usize = 2;
    pub const TITLE_SLOT: usize = 3;
    pub const TOOLTIP_SLOT: usize = 4;
    pub const USE_RIGHTS_SLOT: usize = 5;

    /// Full tokens for the initial command, before projection to the export
    /// model can discard a malformed handler or an unknown call type.
    pub fn initial_strings_are_valid(
        fields: &[&str],
        mut string: impl FnMut(&str, bool) -> bool,
    ) -> bool {
        let Some(extra) = fields.get(Self::PRIMARY_ACTION_CALL_TYPE_SLOT + 1..) else {
            return false;
        };
        let [bindings @ .., _, _] = extra else {
            return false;
        };
        string(fields[Self::NAME_SLOT], false)
            && string(fields[Self::PRIMARY_ACTION_SLOT], true)
            && bindings.len().is_multiple_of(2)
            && bindings.chunks_exact(2).all(|binding| {
                let cleared = bindings.len() == 2 && is_cleared_after(binding[0], binding[1]);
                string(binding[0], cleared)
            })
    }

    /// Handler and call type tokens, including empty slots, in storage order.
    pub fn initial_bindings(
        fields: &'a [&'a str],
    ) -> Option<impl Iterator<Item = (&'a str, &'a str)>> {
        let members = Self::initial_members(fields)?;
        let primary = (
            members[Self::PRIMARY_ACTION_SLOT],
            members[Self::PRIMARY_ACTION_CALL_TYPE_SLOT],
        );
        let [extra @ .., _, _] = members.get(Self::PRIMARY_ACTION_CALL_TYPE_SLOT + 1..)? else {
            return None;
        };
        Some(std::iter::once(primary).chain(extra.chunks_exact(2).map(|pair| (pair[0], pair[1]))))
    }

    /// Number of members in an 8.3.27 command with the given action-binding count.
    pub fn member_count_8_3_27(bindings: usize) -> Option<usize> {
        19usize.checked_add(bindings.checked_sub(1)?.checked_mul(2)?)
    }

    /// Initial publication requires both appended values of a revision 11
    /// command. The shared reader also handles projection-only records from
    /// adopted commands, where the two values have already been split off.
    pub fn initial_members(fields: &'a [&'a str]) -> Option<&'a [&'a str]> {
        let bindings = fields
            .get(Self::ACTION_BINDING_COUNT_SLOT)?
            .trim()
            .parse()
            .ok()?;
        let count = Self::member_count_8_3_27(bindings)?;
        let (base, tail) = fields.split_at_checked(count)?;
        match (base.first()?.trim(), tail) {
            ("9", []) => Some(base),
            ("11", [purpose, selection])
                if [purpose, selection]
                    .iter()
                    .all(|value| matches!(value.trim(), "0" | "1" | "2")) =>
            {
                Some(base)
            }
            _ => None,
        }
    }

    /// Slot 15 is the command's action-binding count, and each binding past
    /// the first inserts a `<handler>,1` pair behind slot 16, moving the two
    /// members that close the record along with it.
    ///
    /// Evidence, ERP УХ 3.3.3.3
    /// `Catalogs/НастройкиРаспределенияЗатратМСФО/Forms/ФормаЭлемента`: four
    /// of its six commands are the ordinary nineteen-member record with `1` at
    /// slot 15 and `0,0,<current row use>` closing it, and the other two carry
    /// `2` there, an empty action at slot 8 and one
    /// `"Расш1_…После",1` pair behind slot 16, closed by the identical
    /// `0,<current row use>`. The platform writes both of those commands, with
    /// the extra binding as their `<Action>`; this reader refused the whole
    /// record on its arity, so the form lost two `<Command>` elements and
    /// every `<CommandName>` that named them.
    pub fn from_raw_layout(
        fields: &'a [&'a str],
        picture_value: &[&str],
        picture_reference: &[&str],
    ) -> Option<Self> {
        if !matches!(fields.first().map(|field| field.trim()), Some("9" | "11")) {
            return None;
        }
        let bindings = fields
            .get(Self::ACTION_BINDING_COUNT_SLOT)
            .and_then(|field| field.trim().parse::<usize>().ok())
            .filter(|bindings| *bindings >= 1)?;
        let member_count = Self::member_count_8_3_27(bindings)?;
        if fields.len() != member_count {
            return None;
        }
        for index in 0..bindings.checked_sub(1)? {
            let handler = fields.get(17 + index * 2)?.trim();
            let code = fields.get(18 + index * 2).map(|field| field.trim());
            // A named handler with code 1, or the `"",0` pair an empty
            // `<Action callType="After"/>` leaves behind a named one
            // (`handler-slots` row `[["After","First"],["After",""]]`).
            let named = handler.starts_with('"') && handler.ends_with('"') && handler.len() >= 3;
            if !(named && code == Some("1") || handler == r#""""# && code == Some("0")) {
                return None;
            }
        }

        let picture = FormPictureValueSchema::from_raw_layout(picture_value)?;
        let picture_reference_is_exact = match picture.kind() {
            FormPictureValueKind::Empty => {
                matches!(picture_reference, [kind] if kind.trim() == "0")
            }
            FormPictureValueKind::Reference => match picture_reference {
                [kind, uuid] => kind.trim() == "0" && !uuid.trim().is_empty(),
                // A reference naming nothing, `{0}`, is published as
                // `<xr:Ref>0</xr:Ref>` (ERP WE 2.5 `CommonForms/
                // ФормаНастроекОтчета`, commands `ВыбратьПериод1`/`2`).
                [code] => code
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .is_some_and(|code| code <= 0),
                _ => false,
            },
            _ => false,
        };
        if !picture_reference_is_exact {
            return None;
        }

        let current_row_use = match fields.last().map(|field| field.trim()) {
            Some("0") => Some(FormCommandCurrentRowUse::Use),
            Some("1") => Some(FormCommandCurrentRowUse::DontUse),
            Some("2") => None,
            _ => return None,
        };
        let associated_table_element_id = match fields.get(14).map(|field| field.trim()) {
            Some("0") => None,
            Some(id) if id.parse::<u64>().ok().is_some_and(|id| id != 0) => Some(id),
            _ => return None,
        };

        Some(Self {
            picture,
            current_row_use,
            associated_table_element_id,
            extra_action_slots: (17, bindings - 1),
        })
    }

    /// The record slots that carry the command's action bindings past the
    /// first: a start slot and how many `<handler>,1` pairs follow it.
    pub const fn extra_action_slots(self) -> (usize, usize) {
        self.extra_action_slots
    }

    pub const fn picture(self) -> FormPictureValueSchema {
        self.picture
    }

    pub const fn current_row_use(self) -> Option<FormCommandCurrentRowUse> {
        self.current_row_use
    }

    pub const fn associated_table_element_id(self) -> Option<&'a str> {
        self.associated_table_element_id
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormFieldHeaderPictureSchema {
    picture_slot: usize,
    value: FormPictureValueSchema,
}

impl FormFieldHeaderPictureSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        value: &[&str],
    ) -> Option<Self> {
        let field_count_ok = if matches!(item_tag, "PDFDocumentField" | "GanttChartField") {
            field_count == 59 + top_level_offset || field_count == 60 + top_level_offset
        } else {
            field_count == 59 + top_level_offset
        };
        if wrapper != "37"
            || !field_count_ok
            || top_level_offset > 1
            || !Self::has_picture_slots(item_tag)
        {
            return None;
        }
        let value = FormPictureValueSchema::from_raw_layout(value)?;
        Some(Self {
            picture_slot: 29 + top_level_offset,
            value,
        })
    }

    /// Slot of the header container a `ColumnGroup` keeps its header properties
    /// in, and the slot of the picture record inside that container.
    ///
    /// A `ColumnGroup` does not carry the header picture at the flat index the
    /// four field kinds use - it has no such slot - so the record was never
    /// reached and the element was never written.  Over all 3 008 native
    /// `ColumnGroup` items the container at slot 20 is invariably a
    /// twelve-field record led by `2`, and slot 5 of it is a total function of
    /// the platform's answer: the empty picture record on exactly the 2 989 that
    /// carry no `<HeaderPicture>`, and a reference record on exactly the 19 that
    /// do, with no observation on an ambiguous key.
    pub const COLUMN_GROUP_CONTAINER_SLOT: usize = 20;
    pub const COLUMN_GROUP_CONTAINER_FIELDS: usize = 12;
    pub const COLUMN_GROUP_PICTURE_SLOT: usize = 5;
    /// The same header container carries the group's `TitleBackColor` one slot
    /// behind the picture, in the ordinary three-member control-colour record.
    ///
    /// Evidence, ERP УХ 3.3.3.3: the native tree writes
    /// `<TitleBackColor>` inside exactly one of its 7 389 `<ColumnGroup>`
    /// items -- `DataProcessors/ОбработкаПлановыхПотребностей/Forms/
    /// ФормаЛотирование`, group `ТППодборГруппаВДокумент`,
    /// `style:ДобавленныйРеквизитФон` -- and that group is the only one of the
    /// nine in its form whose container slot 6 holds a colour
    /// (`{3,3,{0,42544966-…}}`, the uuid of `StyleItems/ДобавленныйРеквизитФон`);
    /// the other eight hold the unset encoding `{3,4,{0}}`.
    pub const COLUMN_GROUP_TITLE_BACK_COLOR_SLOT: usize = 6;

    pub fn from_column_group_layout(
        wrapper: &str,
        item_tag: &str,
        container: &[&str],
        value: &[&str],
    ) -> Option<Self> {
        if wrapper != "22"
            || item_tag != "ColumnGroup"
            || container.len() != Self::COLUMN_GROUP_CONTAINER_FIELDS
            || container.first().map(|field| field.trim()) != Some("2")
        {
            return None;
        }
        let value = FormPictureValueSchema::from_raw_layout(value)?;
        Some(Self {
            picture_slot: Self::COLUMN_GROUP_PICTURE_SLOT,
            value,
        })
    }

    /// The footer picture of the same four field kinds, read from the slot
    /// directly behind the header one.
    ///
    /// The header picture already establishes that a field carries its two
    /// column pictures as adjacent picture records; the footer is the second
    /// of the pair.  Evidence, UT 11.5.27.75: slot `30 + offset` holds the
    /// platform's "empty" picture record on every field of the corpus but two,
    /// and a reference record on exactly the two the platform writes
    /// `<FooterPicture>` on - `CommonForms/РаспределениеРасходовНаПоступления`
    /// item `СписокДокументовВес` (`CommonPicture.Предупреждение32`) and
    /// `DataProcessors/ТорговыеПредложения/Forms/ФормированиеЗаказов` item
    /// `КонтрагентыСуммаСНДС` (`CommonPicture.Сумма`), both with the
    /// transparency flag clear.  The record was never read, so the element was
    /// never written.
    pub fn from_footer_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        value: &[&str],
    ) -> Option<Self> {
        let field_count_ok = if matches!(item_tag, "PDFDocumentField" | "GanttChartField") {
            field_count == 59 + top_level_offset || field_count == 60 + top_level_offset
        } else {
            field_count == 59 + top_level_offset
        };
        if wrapper != "37"
            || !field_count_ok
            || top_level_offset > 1
            || !Self::has_picture_slots(item_tag)
        {
            return None;
        }
        let value = FormPictureValueSchema::from_raw_layout(value)?;
        Some(Self {
            picture_slot: 30 + top_level_offset,
            value,
        })
    }

    fn has_picture_slots(tag: &str) -> bool {
        FormFieldSchema::supports_item_tag(tag)
            || matches!(
                tag,
                "ChartField"
                    | "DendrogramField"
                    | "GanttChartField"
                    | "PDFDocumentField"
                    | "PlannerField"
                    | "ProgressBarField"
                    | "TrackBarField"
            )
    }

    pub const FIELD_HEADER_BASE_SLOT: usize = 29;
    pub const FIELD_FOOTER_BASE_SLOT: usize = 30;
    pub const HEADER_PROPERTY: &'static str = "HeaderPicture";
    pub const FOOTER_PROPERTY: &'static str = "FooterPicture";
    pub const CHOICE_BUTTON_PROPERTY: &'static str = "ChoiceButtonPicture";

    pub const fn picture_slot(self) -> usize {
        self.picture_slot
    }

    /// The whole picture value, so a reader of this schema answers about the
    /// transparent pixel from the same record it answers about the reference
    /// and the transparency flag.
    pub const fn picture(self) -> FormPictureValueSchema {
        self.value
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormFieldHeaderPictureXmlProperty {
    Value,
    LoadTransparent,
    TransparentPixel,
}

/// `<xr:TransparentPixel>` closes a picture element, behind
/// `<xr:LoadTransparent>`, exactly as the stand-alone `ExtPicture` writer and
/// the form command's own picture writer already spell it.  Over the 63 449
/// picture elements of the five reference trees no picture writes the pixel
/// anywhere but last.
pub const FORM_FIELD_HEADER_PICTURE_XML_ORDER: &[FormFieldHeaderPictureXmlProperty] = &[
    FormFieldHeaderPictureXmlProperty::Value,
    FormFieldHeaderPictureXmlProperty::LoadTransparent,
    FormFieldHeaderPictureXmlProperty::TransparentPixel,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootMobileDeviceCommandBarContentSchema {
    item_count: usize,
}

impl FormRootMobileDeviceCommandBarContentSchema {
    /// The content tuple sits at trailer slot 22 plus the trailer's declared
    /// optional-block count.
    ///
    /// The block the count introduces is the form root's built-in
    /// Navigator/quick-search item. Evidence: ERP УХ 3.2.12.6, four native
    /// forms spanning `BusinessProcesses`/`Catalogs`/`CommonForms`
    /// (`Задание/Forms/ФормаСписка`, `Валюты/Forms/ФормаСписка`,
    /// `ВерсииФайлов/Forms/ФормаВыбора`, `ФормаОтчета`): the shared
    /// count-list scan (`form_root_child_items_tail_start_at`,
    /// `mssql_dump::form_body`) validates cleanly at `fields.len() - 25` on
    /// all four where `fields.len() - 24` finds no valid count-list at all,
    /// and in every case the resulting trailer's second-to-last field is a
    /// `{50,1,...}`-shaped content tuple identical in shape to the
    /// already-working 24-trailer case. 84 native ERP УХ forms carry
    /// `<MobileDeviceCommandBarContent>`; the 24-only trailer this schema
    /// previously required matched none of the 25-trailer forms among them,
    /// silently dropping the whole block.
    pub const CONTENT_TRAILER_SLOT: usize = 22;
    pub const COUNT_SLOT: usize = 1;
    pub const FIRST_ITEM_SLOT: usize = 2;
    pub fn item_id<'a>(presentation: &str, value: &[&'a str]) -> Option<&'a str> {
        match value {
            [kind, id]
                if presentation.trim() == "\"\""
                    && kind.trim() == "\"N\""
                    && id.trim().parse::<u64>().is_ok() =>
            {
                Some(id.trim())
            }
            _ => None,
        }
    }

    /// The content block is validated against the trailer's declared
    /// optional-block count, not against a fixed trailer length.
    ///
    /// The previous gate required exactly 24 trailer members, which is the
    /// count-0 shape БСП, БСП демо, УТ and WMS use -- where the property is
    /// already byte-exact on all 210 forms that carry it. ERP УХ declares a
    /// count of 1, so its trailer runs to 25 and the gate rejected every one
    /// of its forms, dropping the block entirely rather than reading it at the
    /// wrong offset.
    ///
    /// The block leads with its own copy of the root discriminator -- `{50,0}`
    /// under root `50`, `{49,0}` under root `49` -- so `content_kind` is
    /// checked against the root rather than against a literal `50`.
    pub fn from_raw_layout(
        root_discriminator: Option<&str>,
        trailer: &[&str],
        content_kind: Option<&str>,
        content_field_count: usize,
        declared_item_count: usize,
        typed_item_count: usize,
    ) -> Option<Self> {
        if !matches!(root_discriminator, Some("49") | Some("50")) {
            return None;
        }
        form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        let expected_field_count = declared_item_count.checked_mul(2)?.checked_add(2)?;
        (content_kind == root_discriminator
            && content_field_count == expected_field_count
            && typed_item_count == declared_item_count)
            .then_some(Self {
                item_count: declared_item_count,
            })
    }

    pub const fn item_count(self) -> usize {
        self.item_count
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormMobileDeviceCommandBarContentItemXmlProperty {
    Presentation,
    CheckState,
    Value,
}

pub const FORM_MOBILE_DEVICE_COMMAND_BAR_CONTENT_ITEM_XML_ORDER:
    &[FormMobileDeviceCommandBarContentItemXmlProperty] = &[
    FormMobileDeviceCommandBarContentItemXmlProperty::Presentation,
    FormMobileDeviceCommandBarContentItemXmlProperty::CheckState,
    FormMobileDeviceCommandBarContentItemXmlProperty::Value,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormDecorationHeaderXmlProperty {
    Title,
    ToolTip,
    ToolTipRepresentation,
    GroupHorizontalAlign,
    GroupVerticalAlign,
}

pub const FORM_DECORATION_HEADER_XML_ORDER: &[FormDecorationHeaderXmlProperty] = &[
    FormDecorationHeaderXmlProperty::Title,
    FormDecorationHeaderXmlProperty::ToolTip,
    FormDecorationHeaderXmlProperty::ToolTipRepresentation,
    FormDecorationHeaderXmlProperty::GroupHorizontalAlign,
    FormDecorationHeaderXmlProperty::GroupVerticalAlign,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormExtendedTooltipXmlProperty {
    Border,
    Width,
    AutoMaxWidth,
    MaxWidth,
    Height,
    AutoMaxHeight,
    MaxHeight,
    HorizontalStretch,
    VerticalStretch,
    TextColor,
    Font,
    Title,
    TitleHeight,
    Hyperlink,
    GroupHorizontalAlign,
    GroupVerticalAlign,
    HorizontalAlign,
    VerticalAlign,
    BorderColor,
    BackColor,
    Events,
}

/// `Hyperlink` follows `Title` and precedes `Events`.  Only two of the 8 native
/// `ExtendedTooltip` items that carry it carry anything else, and they pin the
/// property from both sides with no counter-example: one reads `TextColor`,
/// `Title`, `Hyperlink` and the other `TextColor`, `Hyperlink`, `Events`.  Its
/// position relative to `GroupHorizontalAlign` and `VerticalAlign` is
/// unobserved, since it never co-occurs with either.
pub const FORM_EXTENDED_TOOLTIP_XML_ORDER: &[FormExtendedTooltipXmlProperty] = &[
    FormExtendedTooltipXmlProperty::Width,
    FormExtendedTooltipXmlProperty::AutoMaxWidth,
    FormExtendedTooltipXmlProperty::MaxWidth,
    FormExtendedTooltipXmlProperty::Height,
    FormExtendedTooltipXmlProperty::AutoMaxHeight,
    // `MaxHeight` follows the auto flag that bounds it, exactly as `MaxWidth`
    // follows `AutoMaxWidth` two lines above. Of the 736 377 native
    // `ExtendedTooltip` elements of the eight stand corpora, exactly 2 carry
    // it; the one that shares a tooltip with other geometry writes
    // `AutoMaxWidth`, `MaxWidth`, `MaxHeight` in that order, and no tooltip
    // anywhere carries `MaxHeight` together with `AutoMaxHeight`, `Height` or
    // either stretch flag, so those pairs are unobserved and this position is
    // the nearest one that satisfies the pair that is.
    FormExtendedTooltipXmlProperty::MaxHeight,
    FormExtendedTooltipXmlProperty::HorizontalStretch,
    FormExtendedTooltipXmlProperty::VerticalStretch,
    FormExtendedTooltipXmlProperty::TextColor,
    FormExtendedTooltipXmlProperty::Font,
    FormExtendedTooltipXmlProperty::Title,
    FormExtendedTooltipXmlProperty::Hyperlink,
    FormExtendedTooltipXmlProperty::GroupHorizontalAlign,
    // The alignment run of a tooltip is `GroupHorizontalAlign`,
    // `GroupVerticalAlign`, `HorizontalAlign`, `VerticalAlign`.  UT 11.5.27.75
    // native tree: `GroupHorizontalAlign` leads `GroupVerticalAlign` (3
    // co-occurrences) and `HorizontalAlign` (1), with no counter-example; the
    // three remaining pairs never share a tooltip, so their order is fixed by
    // the two that do rather than by the field family's opposite run.
    FormExtendedTooltipXmlProperty::GroupVerticalAlign,
    // One measured form places TitleHeight after GroupVerticalAlign in a tooltip.
    FormExtendedTooltipXmlProperty::TitleHeight,
    FormExtendedTooltipXmlProperty::HorizontalAlign,
    FormExtendedTooltipXmlProperty::VerticalAlign,
    // The sole native tooltip carrying `BorderColor` writes it after `Title`;
    // it co-occurs with no later property, so it closes the alignment/title
    // run immediately before the already-evidenced BackColor/Events tail.
    FormExtendedTooltipXmlProperty::BorderColor,
    FormExtendedTooltipXmlProperty::Border,
    // A tooltip's `BackColor` closes its property block, immediately ahead of
    // `Events`.  Both native tooltips that carry one pin it from a different
    // side and neither is contradicted: one reads `TextColor`, `Title`,
    // `Hyperlink`, `BackColor` and the other `BackColor`, `Events`.
    FormExtendedTooltipXmlProperty::BackColor,
    FormExtendedTooltipXmlProperty::Events,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormExtendedTooltipSchema {
    width_slot: usize,
    height_slot: usize,
    horizontal_stretch_slot: usize,
    vertical_stretch_slot: usize,
    text_color_slot: usize,
    font_slot: usize,
    auto_max_width_slot: usize,
    max_width_slot: usize,
    auto_max_height_slot: usize,
    max_height_slot: usize,
    group_horizontal_align_slot: usize,
    group_vertical_align_slot: usize,
    horizontal_align_option_slot: usize,
    title_height_option_slot: usize,
    vertical_align_option_slot: usize,
    title_values_slot: usize,
    title_formatted_slot: usize,
}

impl FormExtendedTooltipSchema {
    pub fn border_discriminator<'a>(&self, fields: &'a [&str]) -> Option<&'a str> {
        fields.get(2).map(|value| value.trim())
    }

    pub const OPTIONS_SLOT: usize = 18;
    pub const TITLE_SLOT: usize = 22;
    pub const EVENT_OPTION_SLOT: usize = 5;
    /// The option slot immediately behind the event record carries the
    /// tooltip's `BackColor`, in the same three-member `{3, space, payload}`
    /// shape every control colour uses.  Census of all 206 891 traced
    /// `ExtendedTooltip` records of UT 11.5.27.75: exactly two option slots in
    /// the whole configuration hold a colour that is not the platform's
    /// "unset" encoding, both of them this one, and they are exactly the two
    /// tooltips the platform writes `<BackColor>` on -- `style:ToolTipBackColor`
    /// and `#FFDCDC`, value for value.
    pub const BACK_COLOR_OPTION_SLOT: usize = 6;
    /// The adjacent option member carries `BorderColor`. In the complete
    /// measured population it departs from `{3,4,{0}}` once, as raw
    /// `{3,3,{-22}}`; that same tooltip is the sole native item carrying
    /// `style:BorderColor`.
    pub const BORDER_COLOR_OPTION_SLOT: usize = 7;
    /// `Hyperlink` flag slot of the tooltip option tuple: `1` on exactly the 8
    /// native `ExtendedTooltip` items that carry `<Hyperlink>true</Hyperlink>`
    /// and `0` on the other 170 224.
    pub const HYPERLINK_OPTION_SLOT: usize = 1;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
        title: &[&str],
        event_fields: &[&str],
    ) -> Option<Self> {
        FormEventCollectionSchema::native(event_fields, 4)?;
        Self::from_frame(wrapper, field_count, direct_discriminator, options, title)
    }

    /// Read a stored tooltip without imposing initial-publication rules.
    pub fn from_stored_layout(
        wrapper: &str,
        field_count: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
        title: &[&str],
        event_fields: &[&str],
    ) -> Option<Self> {
        FormEventCollectionSchema::stored(event_fields, 4)?;
        Self::from_frame(wrapper, field_count, direct_discriminator, options, title)
    }

    fn from_frame(
        wrapper: &str,
        field_count: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
        title: &[&str],
    ) -> Option<Self> {
        if !matches!(
            (
                wrapper,
                field_count,
                direct_discriminator,
                options.len(),
                options.first().map(|field| field.trim()),
                title.len(),
                title.first().map(|field| field.trim()),
                title.get(2).map(|field| field.trim()),
            ),
            (
                "12",
                34,
                Some("0"),
                9,
                Some("5"),
                3,
                Some("1"),
                Some("0" | "1")
            )
        ) {
            return None;
        }
        Some(Self {
            width_slot: 10,
            height_slot: 11,
            horizontal_stretch_slot: 12,
            vertical_stretch_slot: 13,
            text_color_slot: 14,
            font_slot: 15,
            auto_max_width_slot: 25,
            max_width_slot: 26,
            auto_max_height_slot: 28,
            // The height cap sits immediately behind the auto flag that bounds
            // it, in the slot the width pair's own spacing already names:
            // `auto_max_width` 25, `max_width` 26, `auto_max_height` 28,
            // `max_height` 29.
            //
            // Measured on real bytes, not inferred from the shape: seed
            // `hg7-a` against 8.3.27.2214 carries two `ExtendedTooltip`
            // records that differ in exactly one element -- `Надпись`'s is
            // written `<MaxHeight>2</MaxHeight>` and `Картинка`'s is written
            // empty -- and their 34-member records agree member for member
            // except at slot 29, which reads `2` on the first and `0` on the
            // second. `0` is therefore the unwritten state, which is what
            // `extract_form_dimension` already treats it as.
            max_height_slot: 29,
            group_horizontal_align_slot: 30,
            // The tooltip's group alignment pair sits in adjacent top-level
            // slots, the vertical one directly behind the horizontal one.
            // Measured on all 206 891 `ExtendedTooltip` records the export
            // walks in UT 11.5.27.75: slot 31 reads `3` on every one of the
            // 206 879 tooltips the platform writes no `<GroupVerticalAlign>`
            // on, and `0`/`1`/`2` on exactly the 1/9/2 it writes `Top`,
            // `Center` and `Bottom` on, with no counter-example.
            group_vertical_align_slot: 31,
            // Option member 2 carries `<HorizontalAlign>`: `0` on all 206 881
            // tooltips without the element and `1`/`2`/`3` on exactly the
            // 2/3/5 that say `Center`, `Right` and `Auto`.  `Left` is the
            // suppressed default and is never written, which is why `0` maps
            // to no element rather than to a spelling.
            horizontal_align_option_slot: 2,
            // Option member 4 carries `<TitleHeight>` as its own value: `0` on
            // all 206 888 tooltips without the element and `2`/`3` on exactly
            // the 2/1 that write those heights.
            title_height_option_slot: 4,
            vertical_align_option_slot: 3,
            title_values_slot: 1,
            title_formatted_slot: 2,
        })
    }

    pub const fn width_slot(self) -> usize {
        self.width_slot
    }

    pub const fn height_slot(self) -> usize {
        self.height_slot
    }

    pub const fn horizontal_stretch_slot(self) -> usize {
        self.horizontal_stretch_slot
    }

    pub const fn vertical_stretch_slot(self) -> usize {
        self.vertical_stretch_slot
    }

    pub const fn text_color_slot(self) -> usize {
        self.text_color_slot
    }

    pub const fn font_slot(self) -> usize {
        self.font_slot
    }

    pub const fn auto_max_width_slot(self) -> usize {
        self.auto_max_width_slot
    }

    pub const fn max_width_slot(self) -> usize {
        self.max_width_slot
    }

    pub const fn auto_max_height_slot(self) -> usize {
        self.auto_max_height_slot
    }

    pub const fn max_height_slot(self) -> usize {
        self.max_height_slot
    }

    pub const fn group_horizontal_align_slot(self) -> usize {
        self.group_horizontal_align_slot
    }

    pub const fn group_vertical_align_slot(self) -> usize {
        self.group_vertical_align_slot
    }

    pub const fn horizontal_align_option_slot(self) -> usize {
        self.horizontal_align_option_slot
    }

    pub const fn title_height_option_slot(self) -> usize {
        self.title_height_option_slot
    }

    pub const fn vertical_align_option_slot(self) -> usize {
        self.vertical_align_option_slot
    }

    pub const fn title_values_slot(self) -> usize {
        self.title_values_slot
    }

    pub const fn title_formatted_slot(self) -> usize {
        self.title_formatted_slot
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormDecorationHeaderSchema {
    tooltip_slot: usize,
    tooltip_representation_slot: usize,
}

impl FormDecorationHeaderSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
    ) -> Option<Self> {
        match (wrapper, field_count, item_tag, direct_discriminator) {
            ("12", 36, "LabelDecoration", Some("0"))
            | ("12", 36, "PictureDecoration", Some("1")) => Some(Self {
                tooltip_slot: 8,
                tooltip_representation_slot: 24,
            }),
            _ => None,
        }
    }

    pub const fn tooltip_slot(self) -> usize {
        self.tooltip_slot
    }

    pub const fn tooltip_representation_slot(self) -> usize {
        self.tooltip_representation_slot
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormPictureDecorationGeometryXmlProperty {
    Width,
    AutoMaxWidth,
    MaxWidth,
    Height,
    AutoMaxHeight,
    MaxHeight,
    HorizontalStretch,
    VerticalStretch,
}

pub const FORM_PICTURE_DECORATION_GEOMETRY_XML_ORDER:
    &[FormPictureDecorationGeometryXmlProperty] = &[
    FormPictureDecorationGeometryXmlProperty::Width,
    FormPictureDecorationGeometryXmlProperty::AutoMaxWidth,
    FormPictureDecorationGeometryXmlProperty::MaxWidth,
    FormPictureDecorationGeometryXmlProperty::Height,
    FormPictureDecorationGeometryXmlProperty::AutoMaxHeight,
    FormPictureDecorationGeometryXmlProperty::MaxHeight,
    FormPictureDecorationGeometryXmlProperty::HorizontalStretch,
    FormPictureDecorationGeometryXmlProperty::VerticalStretch,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormControlBorderStyle {
    WithoutBorder,
    Single,
    Embossed,
    Indented,
    Underline,
    Overline,
    Double,
}

impl FormControlBorderStyle {
    /// Style codes of the seven-member control-border tuple, read off the whole
    /// native UT 11.5.27.75 tree against the platform's own
    /// `<v8ui:style xsi:type="v8ui:ControlBorderType">`: member 3 is a total
    /// function of the spelling on every owner that carries one -- `0`
    /// `WithoutBorder` (468), `1` `Single` (18), `2` `Embossed` (3), `4`
    /// `Underline` (10), `7` `Overline` (3) and `200` `Double` (4) -- and no
    /// code maps to two spellings.  `Embossed` and `Double` used to be missing,
    /// which dropped seven borders outright.
    ///
    /// `3` is `Indented`, and the eight stand corpora spell it exactly twice:
    /// the `LabelDecoration` items `Режим` (id 341) and `СуммаЯчеек` (id 344)
    /// of ERP УХ 3.2.12.6
    /// `Catalogs/УдалитьПанелиОтчетов/Forms/ФормаЭлемента_Управляемая`, whose
    /// border tuples read `{3,0,{0},3,1,0,<border uuid>}` and which the
    /// platform writes `<Border width="1">` with `Indented` on. They are also
    /// the only two `<v8ui:style xsi:type="v8ui:ControlBorderType">Indented</>`
    /// elements in the eight native trees. The code had no arm, so both
    /// borders went unwritten.
    pub fn from_raw_code(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::WithoutBorder),
            "1" => Some(Self::Single),
            "2" => Some(Self::Embossed),
            "3" => Some(Self::Indented),
            "4" => Some(Self::Underline),
            "7" => Some(Self::Overline),
            "200" => Some(Self::Double),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::WithoutBorder => "0",
            Self::Single => "1",
            Self::Embossed => "2",
            Self::Indented => "3",
            Self::Underline => "4",
            Self::Overline => "7",
            Self::Double => "200",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value.trim() {
            "WithoutBorder" => Some(Self::WithoutBorder),
            "Single" => Some(Self::Single),
            "Embossed" => Some(Self::Embossed),
            "Indented" => Some(Self::Indented),
            "Underline" => Some(Self::Underline),
            "Overline" => Some(Self::Overline),
            "Double" => Some(Self::Double),
            _ => None,
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::WithoutBorder => "WithoutBorder",
            Self::Single => "Single",
            Self::Embossed => "Embossed",
            Self::Indented => "Indented",
            Self::Underline => "Underline",
            Self::Overline => "Overline",
            Self::Double => "Double",
        }
    }
}

/// A control border as the platform writes it: the style spelling and the
/// `width` attribute that rides member 4 of the same tuple.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormControlBorder {
    pub style: FormControlBorderStyle,
    pub width: u32,
    pub reference: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormControlBorderSchema {
    border_option_slot: usize,
    default_style: FormControlBorderStyle,
}

impl FormControlBorderSchema {
    pub fn follows_colors(tag: &str) -> bool {
        matches!(
            tag,
            "LabelDecoration" | "PeriodField" | "ViewStatusAddition"
        )
    }
    pub const STYLE_ELEMENT: &'static str = "v8ui:style";

    pub fn supports_item(item_tag: &str) -> bool {
        Self::options_slot(item_tag, 0).is_some()
    }

    pub fn options_slot(item_tag: &str, top_level_offset: usize) -> Option<usize> {
        match item_tag {
            "LabelField" | "PictureField" | "PeriodField" if top_level_offset <= 1 => {
                Some(FormFieldSchema::OPTIONS_BASE_SLOT + top_level_offset)
            }
            "CalendarField" if top_level_offset == 0 => Some(FormFieldSchema::OPTIONS_BASE_SLOT),
            "ViewStatusAddition" if top_level_offset == 0 => Some(13),
            "LabelDecoration" | "PictureDecoration" | "ExtendedTooltip"
                if top_level_offset == 0 =>
            {
                Some(18)
            }
            _ => None,
        }
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        let (border_option_slot, default_style) = match (
            wrapper,
            field_count,
            item_tag,
            top_level_offset,
            direct_discriminator,
            options.len(),
            options.first().map(|field| field.trim()),
        ) {
            ("5", 24, "ViewStatusAddition", 0, Some("1"), 16, Some("1")) => {
                (10, FormControlBorderStyle::WithoutBorder)
            }
            ("37", 59, "LabelField", 0, Some("1"), 20, Some("11"))
            | ("37", 60, "LabelField", 1, Some("1"), 20, Some("11")) => {
                (14, FormControlBorderStyle::WithoutBorder)
            }
            ("37", 59, "PictureField", 0, Some("4"), 24, Some("10"))
            | ("37", 60, "PictureField", 1, Some("4"), 24, Some("10")) => {
                (13, FormControlBorderStyle::Single)
            }
            ("12", 36, "LabelDecoration", 0, Some("0"), 9, Some("5"))
            | ("12", 34, "ExtendedTooltip", 0, Some("0"), 9, Some("5")) => {
                (8, FormControlBorderStyle::WithoutBorder)
            }
            ("12", 36, "PictureDecoration", 0, Some("1"), 13, Some("4")) => {
                (7, FormControlBorderStyle::WithoutBorder)
            }
            // A calendar field carries the same tuple in member 18 of its own
            // option tuple: over the 5 native `CalendarField` records the
            // export walks, member 3 of that tuple is `1` on the 4 that carry
            // no `<Border>` and `0` on the one that writes `WithoutBorder`,
            // which is the same `Single`-is-the-default shape a picture field
            // has.
            ("37", 59, "CalendarField", 0, Some("8"), 24, Some("6")) => {
                (18, FormControlBorderStyle::Single)
            }
            ("37", 59, "PeriodField", 0, Some("18"), 14, Some("2"))
            | ("37", 60, "PeriodField", 1, Some("18"), 14, Some("2")) => (
                FormPeriodFieldSchema::BORDER,
                FormControlBorderStyle::Single,
            ),
            _ => return None,
        };
        Some(Self {
            border_option_slot,
            default_style,
        })
    }

    pub const fn border_option_slot(self) -> usize {
        self.border_option_slot
    }

    pub fn reference_tuple(reference: &str) -> Option<&'static str> {
        match reference {
            "style:ControlBorder" => Some("{3,1,{-18},1,1,0}"),
            "0" => Some("{3,1,{0},0,0,0}"),
            _ => None,
        }
    }

    /// Member 4 of the tuple is the `width` attribute the platform writes on
    /// the element, not a shape constant: over the whole native UT 11.5.27.75
    /// tree it reads `1` on every border written as `width="1"` and `5`, `3`
    /// and `0` on exactly the three `width="5"`, the one `width="3"` and the
    /// one `width="0"` label decorations.  Pinning it to `1` had made the
    /// reader refuse those five borders and had hard-coded the attribute.
    pub fn tuple_border(self, tuple: &[&str]) -> Option<FormControlBorder> {
        if tuple.len() != 7
            || tuple.first().map(|field| field.trim()) != Some("3")
            || tuple.get(1).map(|field| field.trim()) != Some("0")
            || tuple.get(2).map(|field| field.trim()) != Some("{0}")
            || tuple.get(5).map(|field| field.trim()) != Some("0")
            || uuid::Uuid::parse_str(tuple.get(6)?.trim()).is_err()
        {
            return None;
        }
        Some(FormControlBorder {
            style: FormControlBorderStyle::from_raw_code(tuple.get(3)?)?,
            width: tuple.get(4)?.trim().parse::<u32>().ok()?,
            reference: None,
        })
    }

    /// A reference has six members. An explicit zero reference differs from
    /// an absent border (the seven-member default style). In the XML 2.21
    /// sample, all 136 picture decorations and one label field with ref="0"
    /// had the same zero reference and two zero fallback fields.
    fn reference_border(tuple: &[&str]) -> Option<FormControlBorder> {
        let fields: [&str; 6] = tuple.try_into().ok()?;
        let reference = match fields.map(str::trim) {
            ["3", "1", "{0}", "0", "0", "0"] => "0",
            ["3", "1", "{-18}", "0", "0", "0"] | ["3", "1", "{-18}", "1", "1", "0"] => {
                "style:ControlBorder"
            }
            _ => return None,
        };
        Some(FormControlBorder {
            style: FormControlBorderStyle::WithoutBorder,
            width: 1,
            reference: Some(reference),
        })
    }

    /// The platform writes the element when the style is not the owner's
    /// default *or* the width is not `1`: on the whole native tree every
    /// `<Border>` satisfies one of the two and every record satisfying neither
    /// carries none, with no counter-example on any of the five owners.
    pub fn non_default_tuple_border(self, tuple: &[&str]) -> Option<FormControlBorder> {
        Self::reference_border(tuple).or_else(|| {
            self.tuple_border(tuple)
                .filter(|border| border.style != self.default_style || border.width != 1)
        })
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPictureDecorationSchema;

#[cfg(test)]
#[test]
fn extended_tooltip_round_trip_reads_its_native_double_border() {
    let mut options = [""; 9];
    options[0] = "5";
    let schema = FormControlBorderSchema::from_raw_layout(
        "12",
        34,
        "ExtendedTooltip",
        0,
        Some("0"),
        &options,
    )
    .expect("native tooltip layout");
    assert_eq!(schema.border_option_slot(), 8);
    let identity = uuid::Uuid::nil().to_string();
    let tuple = ["3", "0", "{0}", "200", "1", "0", identity.as_str()];
    let border = schema
        .non_default_tuple_border(&tuple)
        .expect("explicit border");
    assert_eq!(border.style.xml_value(), "Double");
    assert_eq!(border.width, 1);
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormPictureDecorationProperties {
    width: Option<String>,
    auto_max_width: Option<bool>,
    max_width: Option<String>,
    height: Option<String>,
    auto_max_height: Option<bool>,
    max_height: Option<String>,
    horizontal_stretch: Option<bool>,
    vertical_stretch: Option<bool>,
    skip_on_input: Option<bool>,
    group_horizontal_align: Option<&'static str>,
    group_vertical_align: Option<&'static str>,
}

impl FormPictureDecorationSchema {
    pub const OPTIONS_SLOT: usize = 18;
    /// `BorderColor` of the decoration, inside its own option tuple.
    pub const BORDER_COLOR_SLOT: usize = 6;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
    ) -> Option<Self> {
        matches!(
            (wrapper, field_count, item_tag, direct_discriminator),
            ("12", 36, "PictureDecoration", Some("1"))
        )
        .then_some(Self)
    }

    /// The shorter revision omits the final two options. The embedded
    /// picture still belongs to the same member as in revision four.
    pub fn inline_picture_slot(options: &[&str]) -> Option<usize> {
        match (options.first()?.trim(), options.len()) {
            ("4", _) => Some(1),
            ("2", 11) if matches!(options.get(2)?.trim(), "0" | "1") => Some(1),
            _ => None,
        }
    }

    pub fn hyperlink(self, options: &[&str]) -> Option<bool> {
        self.hyperlink_option_slot(options)?;
        (options[2].trim() == "1").then_some(true)
    }

    pub fn hyperlink_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(2)
    }

    /// Picture-size code slot of the decoration option tuple.  Over all 3 666
    /// native `PictureDecoration` items the slot is a total function of the
    /// native spelling: `0` with no `<PictureSize>` (3 281), `2` ->
    /// `Proportionally` (161), `1` -> `Stretch` (138), `4` -> `AutoSize` (58),
    /// `7` -> `ByFontSize` (25), `6` -> `AutoSizeIgnoreScale` (2) and `5` ->
    /// `RealSizeIgnoreScale` (1).  Every code shared with the `PictureField`
    /// tuple maps to the same spelling in both, so the two owners read one
    /// table, not two.
    pub fn picture_size_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(3)
    }

    /// `NonselectedPictureText` slot of the decoration option tuple: the empty
    /// localised-string record `{1,0}` on exactly the 3 650 native
    /// `PictureDecoration` items without the property and a populated record on
    /// the other 16.
    pub fn nonselected_picture_text_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(5)
    }

    /// The drag pair of the decoration option tuple.  Over all 3 725
    /// `PictureDecoration` option tuples the export walks -- every one of them
    /// a thirteen-member record opening with `4` -- slot 8 holds `1` on exactly
    /// the 2 decorations the platform writes `<EnableStartDrag>true</...>` on
    /// and slot 9 holds `1` on exactly the 4 it writes `<EnableDrag>true</...>`
    /// on; both slots hold `0` on every other decoration and no other code
    /// occurs in either.
    pub fn enable_start_drag_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(8)
    }

    pub fn enable_drag_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(9)
    }

    /// `Zoomable` flag of the decoration option tuple.  Over all 3 725
    /// `PictureDecoration` option tuples the export walks, the slot holds `1`
    /// on exactly the 7 the platform writes `<Zoomable>true</Zoomable>` on and
    /// `0` on the other 3 718; the platform never writes the element with any
    /// other value.
    pub fn zoomable_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(4)
    }

    /// `ImageScale` percentage of the decoration option tuple.  Over the same
    /// 3 725 tuples the slot holds `100` on the 3 718 items that carry no
    /// `<ImageScale>` and, on the 7 that do, exactly the number the platform
    /// writes -- `200` six times and `108` once.  `100` is therefore the
    /// unwritten default, not an absence.
    pub fn image_scale_option_slot(self, options: &[&str]) -> Option<usize> {
        self.option_tuple_is_exact(options).then_some(12)
    }

    /// The option tuple a native `PictureDecoration` carries, in either of its
    /// two revisions: the canonical 13 slots discriminated by a leading `4`,
    /// and the short 12 slots discriminated by a leading `3` -- the same
    /// `len - lead` of 9, one member shorter. Slot 2 is a plain hyperlink flag
    /// in both.
    ///
    /// The short revision is a tail truncation of the canonical one, confirmed
    /// by value rather than by shape. Its whole population across the eight
    /// stand corpora is 7 items, all in ERP УХ 3.2.12.6, and every coordinate
    /// the canonical layout names lands on its own value in all seven: member
    /// 3 reads `0` on the six the platform writes no `<PictureSize>` for and
    /// `4` -- the code the canonical census pins to `AutoSize` -- on exactly
    /// the one it writes `<PictureSize>AutoSize</PictureSize>` for
    /// (`Catalogs/ОтправкиМинобороны/Forms/ФормаЭлемента`,
    /// `КартинкаПервичноеСообщениеЭмблема`); member 2 reads `0` and none of
    /// the seven carries `<Hyperlink>`; member 4 reads `0` and none carries
    /// `<Zoomable>`; member 5 reads the empty `{1,0}` and none carries
    /// `<NonselectedPictureText>`; members 8 and 9 read `0` and none carries
    /// either drag flag. The dropped member is the tuple's last, `ImageScale`,
    /// whose unwritten default `100` is exactly what its absence stands for --
    /// and no short-revision decoration carries the element.
    fn option_tuple_is_exact(self, options: &[&str]) -> bool {
        let lead = options.first().map(|field| field.trim());
        let revision = (options.len() == 13 && lead == Some("4"))
            || (options.len() == 12 && lead == Some("3"));
        revision && matches!(options.get(2).map(|field| field.trim()), Some("0" | "1"))
    }

    pub fn properties(self, fields: &[&str]) -> FormPictureDecorationProperties {
        FormPictureDecorationProperties {
            width: Self::non_zero_u32(fields, 10),
            height: Self::non_zero_u32(fields, 11),
            horizontal_stretch: Self::stretch(fields, 12),
            vertical_stretch: Self::stretch(fields, 13),
            skip_on_input: Self::bool_or_omit(fields, 22),
            auto_max_width: Self::false_or_omit(fields, 27),
            max_width: Self::non_zero_u32(fields, 28),
            auto_max_height: Self::false_or_omit(fields, 30),
            max_height: Self::non_zero_u32(fields, 31),
            // Slots 32 and 33 are total functions for the two alignment
            // properties on all 3 666 traced picture decorations under the
            // shared tables (110 and 417 present).  Reading vertical alignment
            // without the `Bottom` ordinal had dropped 28 of those 417.
            group_horizontal_align: fields
                .get(32)
                .and_then(|field| form_group_horizontal_align_xml(field)),
            group_vertical_align: fields
                .get(33)
                .and_then(|field| form_group_vertical_align_xml(field)),
        }
    }

    fn non_zero_u32(fields: &[&str], slot: usize) -> Option<String> {
        let value = fields.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    fn false_or_omit(fields: &[&str], slot: usize) -> Option<bool> {
        (fields.get(slot)?.trim() == "0").then_some(false)
    }

    fn bool_or_omit(fields: &[&str], slot: usize) -> Option<bool> {
        match fields.get(slot)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    fn stretch(fields: &[&str], slot: usize) -> Option<bool> {
        Self::bool_or_omit(fields, slot)
    }
}

impl FormPictureDecorationProperties {
    pub fn width(&self) -> Option<&str> {
        self.width.as_deref()
    }

    pub const fn auto_max_width(&self) -> Option<bool> {
        self.auto_max_width
    }

    pub fn max_width(&self) -> Option<&str> {
        self.max_width.as_deref()
    }

    pub fn height(&self) -> Option<&str> {
        self.height.as_deref()
    }

    pub const fn auto_max_height(&self) -> Option<bool> {
        self.auto_max_height
    }

    pub fn max_height(&self) -> Option<&str> {
        self.max_height.as_deref()
    }

    pub const fn horizontal_stretch(&self) -> Option<bool> {
        self.horizontal_stretch
    }

    pub const fn vertical_stretch(&self) -> Option<bool> {
        self.vertical_stretch
    }

    pub const fn skip_on_input(&self) -> Option<bool> {
        self.skip_on_input
    }

    pub const fn group_horizontal_align(&self) -> Option<&'static str> {
        self.group_horizontal_align
    }

    pub const fn group_vertical_align(&self) -> Option<&'static str> {
        self.group_vertical_align
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormChildItemDisplayImportanceSchema {
    slot: usize,
}

impl FormChildItemDisplayImportanceSchema {
    pub const ATTRIBUTE: &'static str = "DisplayImportance";
    pub const TOOLTIP: &'static str = "ExtendedTooltip";

    pub fn tooltip(fields: &[&str]) -> Option<Self> {
        Self::from_raw_layout(fields.first()?.trim(), fields.len(), Self::TOOLTIP, 0)
    }

    pub fn service_open(
        tab: &str,
        tag: &str,
        name: &str,
        id: &str,
        importance: &str,
        empty: bool,
    ) -> String {
        let end = if empty { "/>" } else { ">" };
        format!("{tab}<{tag} name=\"{name}\" id=\"{id}\"{importance}{end}\r\n")
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
    ) -> Option<Self> {
        let slot = match (wrapper, field_count, item_tag, top_level_offset) {
            (
                "22",
                field_count,
                "CommandBar" | "Popup" | "ColumnGroup" | "Pages" | "Page" | "UsualGroup"
                | "ButtonGroup" | "AutoCommandBar" | "ContextMenu",
                0,
            ) if field_count >= 29 => field_count.checked_sub(1)?,
            ("12", 36, "LabelDecoration" | "PictureDecoration", 0) => 34,
            // An extended tooltip keeps the same importance ordinal at
            // reverse offset two of its own 34-member wrapper-`12` record.
            // Across every dumped layout of the eight stand corpora the tail
            // `...,3,3,2,0` occurs exactly once. The native trees contain
            // exactly one importance-bearing ExtendedTooltip, that same item
            // written `High`. No other layout or native tree carries a
            // non-default occurrence.
            ("12", 34, "ExtendedTooltip", 0) => 32,
            // The three list additions keep the importance code in the last
            // member of their own 24-member wrapper-`5` record, exactly as the
            // wrapper-`22` containers do.  Across all 13 942 of them in UT
            // 11.5.27.75 the slot reads `0` on every addition the platform
            // gives no `DisplayImportance`, `1` on the one it marks
            // `VeryHigh` and `5` on the two it marks `VeryLow`.
            (
                "5",
                24,
                "SearchStringAddition" | "ViewStatusAddition" | "SearchControlAddition",
                0,
            ) => 23,
            ("31", 52, "Button", 0) | ("31", 53, "Button", 1) => field_count.checked_sub(4)?,
            // The optional rights tuple shifts the header. Additions and the
            // nested table follow it and never move the importance member.
            ("37", count, tag, offset @ 0..=1)
                if (59..=61).contains(&(count.saturating_sub(offset)))
                    && FormFieldSchema::has_common_header(tag) =>
            {
                55 + offset
            }
            ("55", field_count, "Table", 0) if field_count >= 99 && (field_count - 99) % 2 == 0 => {
                field_count.checked_sub(3)?
            }
            _ => return None,
        };
        Some(Self { slot })
    }

    pub fn has_stored_importance(self, fields: &[&str]) -> bool {
        fields.get(self.slot).is_some_and(|raw| raw.trim() != "0")
    }

    pub fn display_importance(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(self.slot)?.trim() {
            "1" => Some("VeryHigh"),
            "2" => Some("High"),
            "3" => Some("Usual"),
            "4" => Some("Low"),
            "5" => Some("VeryLow"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormLabelDecorationSchema {
    width_slot: usize,
    height_slot: usize,
    horizontal_stretch_slot: usize,
    vertical_stretch_slot: usize,
    skip_on_input_slot: usize,
    auto_max_width_slot: usize,
    max_width_slot: usize,
    auto_max_height_slot: usize,
    max_height_slot: usize,
    group_horizontal_align_slot: usize,
    group_vertical_align_slot: usize,
    horizontal_align_option_slot: usize,
    vertical_align_option_slot: usize,
    title_height_option_slot: usize,
    title_values_slot: usize,
    title_formatted_slot: usize,
}

impl FormLabelDecorationSchema {
    pub const OPTIONS_SLOT: usize = 18;
    pub const TITLE_SLOT: usize = 23;

    /// The decoration keeps its border colour in option slot 7, one slot ahead
    /// of the back colour it already reads from slot 6.
    ///
    /// Read over all 11 550 native `LabelDecoration` items of UT 11.5.27.75
    /// under the one colour grammar, the slot is a total function of the
    /// platform's `<BorderColor>`: the unset shape on the 11 545 that carry no
    /// element and a readable colour on all five that do.
    pub const BORDER_COLOR_OPTION_SLOT: usize = 7;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        match (
            wrapper,
            field_count,
            item_tag,
            direct_discriminator,
            options.len(),
            options.first().map(|field| field.trim()),
        ) {
            ("12", 36, "LabelDecoration", Some("0"), 9, Some("5")) => Some(Self {
                width_slot: 10,
                height_slot: 11,
                horizontal_stretch_slot: 12,
                vertical_stretch_slot: 13,
                skip_on_input_slot: 22,
                auto_max_width_slot: 27,
                max_width_slot: 28,
                auto_max_height_slot: 30,
                max_height_slot: 31,
                group_horizontal_align_slot: 32,
                group_vertical_align_slot: 33,
                horizontal_align_option_slot: 2,
                vertical_align_option_slot: 3,
                title_height_option_slot: 4,
                title_values_slot: 1,
                title_formatted_slot: 2,
            }),
            _ => None,
        }
    }

    pub const fn group_horizontal_align_slot(self) -> usize {
        self.group_horizontal_align_slot
    }

    pub const fn group_vertical_align_slot(self) -> usize {
        self.group_vertical_align_slot
    }

    pub const fn horizontal_align_option_slot(self) -> usize {
        self.horizontal_align_option_slot
    }

    pub const fn vertical_align_option_slot(self) -> usize {
        self.vertical_align_option_slot
    }

    pub fn title_schema(self, title: &[&str]) -> Option<FormLabelDecorationTitleSchema> {
        matches!(
            (
                title.len(),
                title.first().map(|field| field.trim()),
                title
                    .get(self.title_formatted_slot)
                    .map(|field| field.trim()),
            ),
            (3, Some("1"), Some("0" | "1"))
        )
        .then_some(FormLabelDecorationTitleSchema {
            values_slot: self.title_values_slot,
            formatted_slot: self.title_formatted_slot,
        })
    }

    pub fn alignment(self, fields: &[&str], options: &[&str]) -> FormLabelDecorationAlignment {
        FormLabelDecorationAlignment {
            // 11 463 traced label decorations, 438 carrying the property: slot 33
            // is a total function under the shared table.  Omitting the `Top`
            // ordinal had dropped 44 of the 438.
            group_vertical_align: fields
                .get(self.group_vertical_align_slot())
                .and_then(|field| form_group_vertical_align_xml(field)),
            horizontal_align: options
                .get(self.horizontal_align_option_slot())
                .and_then(|field| match field.trim() {
                    "1" => Some("Center"),
                    "2" => Some("Right"),
                    "3" => Some("Auto"),
                    _ => None,
                }),
            vertical_align: options
                .get(self.vertical_align_option_slot())
                .and_then(|field| match field.trim() {
                    "0" => Some("Top"),
                    "1" => Some("Center"),
                    "2" => Some("Bottom"),
                    _ => None,
                }),
        }
    }

    pub fn geometry(self, fields: &[&str]) -> FormLabelDecorationGeometry {
        FormLabelDecorationGeometry {
            width: Self::non_zero_u32(fields, self.width_slot),
            auto_max_width: Self::false_or_omit(fields, self.auto_max_width_slot),
            max_width: Self::non_zero_u32(fields, self.max_width_slot),
            height: Self::non_zero_u32(fields, self.height_slot),
            auto_max_height: Self::false_or_omit(fields, self.auto_max_height_slot),
            max_height: Self::non_zero_u32(fields, self.max_height_slot),
            horizontal_stretch: Self::stretch(fields, self.horizontal_stretch_slot),
            vertical_stretch: Self::stretch(fields, self.vertical_stretch_slot),
        }
    }

    pub fn visual_tail(self, options: &[&str]) -> FormLabelDecorationVisualTail {
        FormLabelDecorationVisualTail {
            title_height: Self::non_zero_u32(options, self.title_height_option_slot),
        }
    }

    pub fn skip_on_input(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.skip_on_input_slot)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    fn non_zero_u32(fields: &[&str], slot: usize) -> Option<String> {
        let value = fields.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    fn false_or_omit(fields: &[&str], slot: usize) -> Option<bool> {
        (fields.get(slot)?.trim() == "0").then_some(false)
    }

    fn stretch(fields: &[&str], slot: usize) -> Option<bool> {
        match fields.get(slot)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormLabelDecorationTitleSchema {
    values_slot: usize,
    formatted_slot: usize,
}

impl FormLabelDecorationTitleSchema {
    pub const fn values_slot(self) -> usize {
        self.values_slot
    }

    pub const fn formatted_slot(self) -> usize {
        self.formatted_slot
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormLabelDecorationVisualTail {
    title_height: Option<String>,
}

impl FormLabelDecorationVisualTail {
    pub fn title_height(&self) -> Option<&str> {
        self.title_height.as_deref()
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormLabelDecorationAlignment {
    group_vertical_align: Option<&'static str>,
    horizontal_align: Option<&'static str>,
    vertical_align: Option<&'static str>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormLabelDecorationGeometry {
    width: Option<String>,
    auto_max_width: Option<bool>,
    max_width: Option<String>,
    height: Option<String>,
    auto_max_height: Option<bool>,
    max_height: Option<String>,
    horizontal_stretch: Option<bool>,
    vertical_stretch: Option<bool>,
}

impl FormLabelDecorationGeometry {
    pub fn width(&self) -> Option<&str> {
        self.width.as_deref()
    }

    pub const fn auto_max_width(&self) -> Option<bool> {
        self.auto_max_width
    }

    pub fn max_width(&self) -> Option<&str> {
        self.max_width.as_deref()
    }

    pub fn height(&self) -> Option<&str> {
        self.height.as_deref()
    }

    pub const fn auto_max_height(&self) -> Option<bool> {
        self.auto_max_height
    }

    pub fn max_height(&self) -> Option<&str> {
        self.max_height.as_deref()
    }

    pub const fn horizontal_stretch(&self) -> Option<bool> {
        self.horizontal_stretch
    }

    pub const fn vertical_stretch(&self) -> Option<bool> {
        self.vertical_stretch
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormChildItemAlignment {
    Horizontal(&'static str),
    LabelDecoration(FormLabelDecorationAlignment),
}

impl FormChildItemAlignment {
    pub const fn horizontal_align(self) -> Option<&'static str> {
        match self {
            Self::Horizontal(value) => Some(value),
            Self::LabelDecoration(alignment) => alignment.horizontal_align,
        }
    }

    pub const fn group_vertical_align(self) -> Option<&'static str> {
        match self {
            Self::Horizontal(_) => None,
            Self::LabelDecoration(alignment) => alignment.group_vertical_align,
        }
    }

    pub const fn vertical_align(self) -> Option<&'static str> {
        match self {
            Self::Horizontal(_) => None,
            Self::LabelDecoration(alignment) => alignment.vertical_align,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormLabelDecorationAlignmentTailXmlProperty {
    HorizontalAlign,
    VerticalAlign,
}

pub const FORM_LABEL_DECORATION_ALIGNMENT_TAIL_XML_ORDER:
    &[FormLabelDecorationAlignmentTailXmlProperty] = &[
    FormLabelDecorationAlignmentTailXmlProperty::HorizontalAlign,
    FormLabelDecorationAlignmentTailXmlProperty::VerticalAlign,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormLabelDecorationVisualTailXmlProperty {
    TitleHeight,
}

pub const FORM_LABEL_DECORATION_VISUAL_TAIL_XML_ORDER:
    &[FormLabelDecorationVisualTailXmlProperty] =
    &[FormLabelDecorationVisualTailXmlProperty::TitleHeight];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormLabelDecorationGeometryXmlProperty {
    Width,
    AutoMaxWidth,
    MaxWidth,
    Height,
    AutoMaxHeight,
    MaxHeight,
    HorizontalStretch,
    VerticalStretch,
}

pub const FORM_LABEL_DECORATION_GEOMETRY_XML_ORDER: &[FormLabelDecorationGeometryXmlProperty] = &[
    FormLabelDecorationGeometryXmlProperty::Width,
    FormLabelDecorationGeometryXmlProperty::AutoMaxWidth,
    FormLabelDecorationGeometryXmlProperty::MaxWidth,
    FormLabelDecorationGeometryXmlProperty::Height,
    FormLabelDecorationGeometryXmlProperty::AutoMaxHeight,
    FormLabelDecorationGeometryXmlProperty::MaxHeight,
    FormLabelDecorationGeometryXmlProperty::HorizontalStretch,
    FormLabelDecorationGeometryXmlProperty::VerticalStretch,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCheckBoxFieldSchema {
    top_level_offset: usize,
    /// Option slot the block's own declared revision keeps `CheckBoxType` in.
    check_box_type_option_slot: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormFieldTitleLocationSchema {
    slot: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormWarningOnEditRepresentation {
    Show,
    DontShow,
    Auto,
}

impl FormWarningOnEditRepresentation {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Show => "Show",
            Self::DontShow => "DontShow",
            Self::Auto => "Auto",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "Show" => Some(Self::Show),
            "DontShow" => Some(Self::DontShow),
            "Auto" => Some(Self::Auto),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Show => "0",
            Self::DontShow => "1",
            Self::Auto => "2",
        }
    }
}

impl FormFieldTitleLocationSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        direct_discriminator: Option<&str>,
    ) -> Option<Self> {
        let discriminator = match item_tag {
            "LabelField" => "1",
            "InputField" => "2",
            "CheckBoxField" => "3",
            "PictureField" => "4",
            "RadioButtonField" => "5",
            "SpreadSheetDocumentField" => "6",
            "TextDocumentField" => "7",
            "CalendarField" => "8",
            "ProgressBarField" => "9",
            "TrackBarField" => "10",
            "ChartField" => "11",
            "GanttChartField" => "12",
            "DendrogramField" => "13",
            "GraphicalSchemaField" => "14",
            "HTMLDocumentField" => "15",
            "GeographicalSchemaField" => "16",
            "FormattedDocumentField" => "17",
            "PeriodField" => "18",
            // Slot 7 reads `0` on all five `PDFDocumentField` items of UT
            // 11.5.27.75 and the platform writes `<TitleLocation>None</TitleLocation>`
            // on all five, the same code-to-value pair the other field kinds use.
            "PDFDocumentField" => "20",
            // Slot 7 reads `0` on all five `PlannerField` items of
            // Документооборот КОРП 3.0.21.3 and the platform writes
            // `<TitleLocation>None</TitleLocation>` on all five.
            "PlannerField" => "19",
            _ => return None,
        };
        if !matches!(wrapper, "37" | "48")
            || field_count <= 20
            || top_level_offset > 1
            || direct_discriminator != Some(discriminator)
        {
            return None;
        }
        Some(Self {
            slot: 7 + top_level_offset,
        })
    }

    pub fn title_location(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(self.slot)?.trim() {
            "0" => Some("None"),
            "2" => Some("Left"),
            "3" => Some("Top"),
            "4" => Some("Right"),
            // The fourth side of the same enumeration. Evidence:
            // Документооборот КОРП 3.0.21.3
            // `DataProcessors/УправлениеРасчетомПрав/Forms/Форма`, ChartField
            // `Диаграмма` reads `5` in this slot and the platform writes
            // `<TitleLocation>Bottom</TitleLocation>`; ERP УХ 3.2.12.6
            // `Reports/УправлениеЛимитами/Forms/ФормаОтчета`, LabelField
            // `СписокГруппКонтрольРезервов`, is the second. Those two are the
            // only field items the eight native trees write `Bottom` on, and
            // the code occurs nowhere else in the slot.
            "5" => Some("Bottom"),
            _ => None,
        }
    }

    pub fn follows_title_in_xml(item_tag: &str, has_title: bool) -> bool {
        item_tag == "FormattedDocumentField" && has_title
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormFieldGroupHorizontalAlign {
    Left,
    Center,
    Right,
}

impl FormFieldGroupHorizontalAlign {
    pub fn from_raw_value(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::Left),
            "1" => Some(Self::Center),
            "2" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value.trim() {
            "Left" => Some(Self::Left),
            "Center" => Some(Self::Center),
            "Right" => Some(Self::Right),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Left => "0",
            Self::Center => "1",
            Self::Right => "2",
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormFixingInTable {
    Left,
    Right,
}

impl FormFixingInTable {
    pub fn from_field_raw_value(value: &str) -> Option<Self> {
        match value.trim() {
            "1" => Some(Self::Left),
            "2" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value.trim() {
            "Left" => Some(Self::Left),
            "Right" => Some(Self::Right),
            _ => None,
        }
    }

    pub const fn field_raw_code(self) -> &'static str {
        match self {
            Self::Left => "1",
            Self::Right => "2",
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormColumnGroupSchema;

impl FormColumnGroupSchema {
    pub const XML_TAG: &str = "ColumnGroup";
    pub const OPTIONS_SLOT: usize = 20;
    pub const FIXING_IN_TABLE_OPTION_SLOT: usize = 11;
    pub const COLUMN_TAG: &str = "Column";
    pub const HEADER_PATH: &str = "HeaderDataPath";
    const HEADER_PATH_OPTION_SLOT: usize = 7;

    /// The binding is inside the options preceding the counted children.
    /// The optional tooltip adds one member after those pairs.
    pub fn header_binding<'a>(tag: &str, fields: &[&str], options: &[&'a str]) -> Option<&'a str> {
        let children = fields
            .get(21)?
            .trim()
            .parse::<usize>()
            .ok()?
            .checked_mul(2)?;
        let base = fields.len().checked_sub(children)?;
        if !matches!(base, 29 | 30) {
            return None;
        }
        Self::from_options(
            fields.first()?.trim(),
            tag,
            Some(fields.get(5)?.trim()),
            options,
        )?;
        options.get(Self::HEADER_PATH_OPTION_SLOT).copied()
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        if field_count < 30 || !(field_count - 30).is_multiple_of(2) {
            return None;
        }
        Self::from_options(wrapper, item_tag, direct_discriminator, options)
    }

    fn from_options(
        wrapper: &str,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        (wrapper == "22"
            && item_tag == "ColumnGroup"
            && direct_discriminator == Some("2")
            && options.len() == 12
            && options.first().map(|field| field.trim()) == Some("2")
            && matches!(
                options
                    .get(Self::FIXING_IN_TABLE_OPTION_SLOT)
                    .map(|field| field.trim()),
                Some("0" | "1" | "2")
            ))
        .then_some(Self)
    }

    /// The column group's `FixingInTable` runs the same three codes the field
    /// family does -- `0` nothing, `1` `Left`, `2` `Right`.  UT 11.5.27.75, all
    /// 3 008 `ColumnGroup` records the export walks: option member 11 is `0` on
    /// the 2 980 groups without the element and `1`/`2` on exactly the 26
    /// `Left` and 2 `Right`, with no counter-example.  `2` used to be rejected
    /// by the layout gate itself, which threw away the whole schema -- and with
    /// it every other property -- on those two groups.
    pub fn fixing_in_table(self, options: &[&str]) -> Option<FormFixingInTable> {
        FormFixingInTable::from_field_raw_value(options.get(Self::FIXING_IN_TABLE_OPTION_SLOT)?)
    }

    pub const fn fixing_in_table_raw_code(self, value: FormFixingInTable) -> Option<&'static str> {
        Some(value.field_raw_code())
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormFieldVerticalAlign {
    Top,
    Center,
    Bottom,
}

impl FormFieldVerticalAlign {
    pub fn from_raw_value(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::Top),
            "1" => Some(Self::Center),
            "2" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value.trim() {
            "Top" => Some(Self::Top),
            "Center" => Some(Self::Center),
            "Bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Top => "0",
            Self::Center => "1",
            Self::Bottom => "2",
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Center => "Center",
            Self::Bottom => "Bottom",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormFieldSchema {
    top_level_offset: usize,
    input_field_options: bool,
    spreadsheet_document_options: bool,
    calendar_field_options: bool,
    document_output_option_slot: Option<usize>,
    view_status_location_option_slot: Option<usize>,
    picture_field_options: bool,
    title_slot: usize,
    footer_text_slot: usize,
    width_option_slot: Option<usize>,
    height_option_slot: Option<usize>,
    horizontal_stretch_option_slot: Option<usize>,
    vertical_stretch_option_slot: Option<usize>,
    show_in_header_slot: Option<usize>,
    auto_cell_height_slot: Option<usize>,
    cell_hyperlink_slot: Option<usize>,
    show_in_footer_slot: Option<usize>,
    read_only_slot: Option<usize>,
    title_height_slot: Option<usize>,
    horizontal_align_slot: Option<usize>,
    fixing_in_table_slot: Option<usize>,
    enabled_slot: Option<usize>,
    text_color_option_slot: Option<usize>,
    back_color_option_slot: Option<usize>,
    border_color_option_slot: Option<usize>,
    extended_edit_multiple_values_option_slot: Option<usize>,
    picture_size_option_slot: Option<usize>,
    hyperlink_option_slot: Option<usize>,
    nonselected_picture_text_option_slot: Option<usize>,
    auto_max_width_option_slot: Option<usize>,
    equal_items_width_option_slot: Option<usize>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormSpreadsheetDocumentFieldProperties {
    pub default_item: Option<bool>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub auto_max_width: Option<bool>,
    pub auto_max_height: Option<bool>,
    pub vertical_stretch: Option<bool>,
    pub show_grid: Option<bool>,
    pub show_headers: Option<bool>,
    pub show_cell_names: Option<bool>,
    pub show_row_and_column_names: Option<bool>,
    pub vertical_scroll_bar: Option<bool>,
    pub horizontal_scroll_bar: Option<bool>,
    pub edit: Option<bool>,
    pub selection_show_mode: Option<&'static str>,
    pub output: Option<&'static str>,
    pub protection: Option<bool>,
    pub enable_start_drag: Option<bool>,
    pub enable_drag: Option<bool>,
    pub view_scaling_mode: Option<&'static str>,
    pub show_groups: Option<bool>,
    pub drawing_selection_show_mode: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormChildItemEventCollectionOwner {
    LabelField,
    PictureField,
    SpreadSheetDocumentField,
    CalendarField,
    GraphicalSchemaField,
    PlannerField,
    ChartField,
    GanttChartField,
    Pages,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormChildItemEventCollectionSchema {
    owner: FormChildItemEventCollectionOwner,
    collection_slot: usize,
}

impl FormChildItemEventCollectionSchema {
    pub fn from_field_schema(_field_schema: FormFieldSchema, item_tag: &str) -> Option<Self> {
        let (owner, collection_slot) = match item_tag {
            "LabelField" => (FormChildItemEventCollectionOwner::LabelField, 12),
            "PictureField" => (FormChildItemEventCollectionOwner::PictureField, 16),
            "SpreadSheetDocumentField" => (
                FormChildItemEventCollectionOwner::SpreadSheetDocumentField,
                18,
            ),
            "CalendarField" => (FormChildItemEventCollectionOwner::CalendarField, 14),
            "GraphicalSchemaField" => (FormChildItemEventCollectionOwner::GraphicalSchemaField, 6),
            "PlannerField" => (FormChildItemEventCollectionOwner::PlannerField, 7),
            _ => return None,
        };
        Some(Self {
            owner,
            collection_slot,
        })
    }

    /// The chart field's own event collection, at option slot 5 of its
    /// 11-member tuple.
    ///
    /// The chart is not one of the kinds `FormFieldSchema` serves -- it is read
    /// through [`FormSpecialFieldSchema`] instead -- so its collection had no
    /// route to this reader at all and every event on every chart of every
    /// corpus went unwritten.
    ///
    /// Evidence: the 24 `ChartField` items of the eight stand corpora carry an
    /// event collection on exactly three, and those three are exactly the ones
    /// the platform writes `<Events>` on. Документооборот КОРП 3.0.21.3
    /// `DataProcessors/ОчисткаУстаревшихВерсийФайлов/Forms/Форма` `Диаграмма`
    /// names one identifier and is written
    /// `<Event name="Selection">ДиаграммаВыбор</Event>`; ERP УХ 3.2.12.6
    /// `DataProcessors/ПланированиеГрафикаПроизводства2_2/Forms/
    /// ПланированиеГрафикаЗаказа` carries two charts, each naming the same
    /// identifier beside a second, and both are written `Selection` followed
    /// by `DetailProcessing`. The other 21 hold `{0,1,0}` in the slot and
    /// carry no element.
    pub fn from_special_field_schema(schema: FormSpecialFieldSchema) -> Option<Self> {
        let owner = match schema.xml_tag() {
            "ChartField" => FormChildItemEventCollectionOwner::ChartField,
            // The Gantt chart keeps its collection in the same option member
            // the chart does. Census of the whole population the eight stand
            // corpora have -- 20 items: option member 5 holds the empty
            // collection `{0,1,0}` on exactly the 5 the platform writes no
            // `<Events>` on and a well-formed record on the other 15, and each
            // of those records names exactly the identifiers the platform
            // prints for that item, in the order it prints them.
            "GanttChartField" if !schema.gantt_short_option_revision() => {
                FormChildItemEventCollectionOwner::GanttChartField
            }
            _ => return None,
        };
        Some(Self {
            owner,
            collection_slot: 5,
        })
    }

    /// What identifies a `Pages` event container is the container's own shape,
    /// and nothing about the two members that are properties in their own
    /// right.
    ///
    /// Census of all 2 687 native `Pages` items of UT 11.5.27.75: every one of
    /// them has a six-member container whose slot 0 is `4`, slot 3 is `2` and
    /// slot 4 is `0`. Slots 1 and 5 vary -- 1 999 read `0`/`0`, 631 read
    /// `1`/`1`, 51 read `1`/`6`, four read `2`/`2`, one `3`/`3` and one `5`/`5`
    /// -- and under this guard the event record at slot 2 is a total function
    /// of the platform's `<Events>` on all 2 687: it decodes to no event on the
    /// 2 487 that carry no element and to exactly the written handler on the
    /// 200 that do, the 51 items whose two slots disagree included (41 without
    /// an event, 10 with). Requiring slot 5 to repeat slot 1 is what lost those
    /// ten `OnCurrentPageChange` handlers.
    ///
    /// Slot 0 is the container's own declared member count, not the constant
    /// `4` that census read off a corpus which only ever spells one revision:
    /// every one of the 2 687 UT containers reads `4` at six members, and ERP
    /// УХ 3.2.12.6 spells a shorter revision that reads `3` at five --
    /// `{3,1,{1,526c501f-…,"ГруппаРежимПриСменеСтраницы",1,0,526c501f-…,0,1},2,0}`
    /// on `DataProcessors/ВыгрузкаЗагрузкаДанныхXML/Forms/Форма` `ГруппаРежим`
    /// and the identically shaped one on
    /// `CommonForms/ФормаИзмененияПоказателейСводнойТаблицы` `Действия`. Both
    /// keep the canonical `2`/`0` at slots 3/4 and hold a well-formed event
    /// record at slot 2 naming the `OnCurrentPageChange` identifier and the
    /// handler the platform writes, so the revision drops the trailing member
    /// the count already accounts for. Reading the declared count admits both
    /// without naming either arity.
    pub fn from_pages_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        container: &[&str],
    ) -> Option<Self> {
        let declared_members = container
            .first()
            .and_then(|field| field.trim().parse::<usize>().ok());
        (wrapper == "22"
            && field_count >= 30
            && (field_count - 30).is_multiple_of(2)
            && item_tag == "Pages"
            && direct_discriminator == Some("3")
            && declared_members
                .and_then(|declared| declared.checked_add(2))
                .is_some_and(|declared| declared == container.len())
            && container.get(3).map(|field| field.trim()) == Some("2")
            && container.get(4).map(|field| field.trim()) == Some("0"))
        .then_some(Self {
            owner: FormChildItemEventCollectionOwner::Pages,
            collection_slot: 2,
        })
    }

    pub const fn collection_slot(self) -> usize {
        self.collection_slot
    }

    pub fn event_name(self, event_id: &str) -> Option<&'static str> {
        let owner_tag = match self.owner {
            FormChildItemEventCollectionOwner::LabelField => "LabelField",
            FormChildItemEventCollectionOwner::PictureField => "PictureField",
            FormChildItemEventCollectionOwner::SpreadSheetDocumentField => {
                "SpreadSheetDocumentField"
            }
            FormChildItemEventCollectionOwner::CalendarField => "CalendarField",
            FormChildItemEventCollectionOwner::GraphicalSchemaField => "GraphicalSchemaField",
            FormChildItemEventCollectionOwner::PlannerField => "PlannerField",
            FormChildItemEventCollectionOwner::ChartField => "ChartField",
            FormChildItemEventCollectionOwner::GanttChartField => "GanttChartField",
            FormChildItemEventCollectionOwner::Pages => "Pages",
        };
        ibcmd_format_schema::form_events::form_child_collection_event_name(owner_tag, event_id)
    }
}

/// The `<Output>` code a form item stores, under the one table every item kind
/// that writes the element shares: `0` writes nothing, `1` writes `Enable`,
/// `2` writes `Disable`.
///
/// Evidence: UT 11.5.27.75, equality of sets per item kind against every
/// `<Output>` the platform writes anywhere in the configuration -- `Table` slot
/// 40 (4 536 / 5 / 1), `SpreadSheetDocumentField` option 12 (144 records with
/// `0` and no element, 3 with `1` and `Enable`, 1 with `2` and `Disable`) and
/// `HTMLDocumentField` option 4 (171 / 4 / 3), each with no record holding a
/// code the platform writes nothing for and no element written without it.
pub fn form_output_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        Some("1") => Some("Enable"),
        Some("2") => Some("Disable"),
        _ => None,
    }
}

/// Encodes an XML `<Output>` (`UseOutput`) value into its native option code:
/// absent or `Auto` -> `"0"`, `Enable` -> `"1"`, `Disable` -> `"2"`.
/// Measured identically on native 8.3.27.2214 and 8.5.1.1150 for
/// `FormattedDocumentField` and `TextDocumentField` (option slot 5).
pub fn form_output_write_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        None | Some("Auto") => Some("0"),
        Some("Enable") => Some("1"),
        Some("Disable") => Some("2"),
        _ => None,
    }
}

/// Encodes an XML `<Orientation>` (`FormItemOrientation`) value for
/// `ProgressBarField` (option slot 7) and `TrackBarField` (option slot 8):
/// absent or `Horizontal` -> `"0"`, `Vertical` -> `"1"`.
/// Measured identically on native 8.3.27.2214 and 8.5.1.1150.
pub fn form_bar_orientation_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        None | Some("Horizontal") => Some("0"),
        Some("Vertical") => Some("1"),
        _ => None,
    }
}

/// Encodes `<Representation>` for `ProgressBarField` (option slot 8):
/// absent or `Smooth` -> `"1"`, `Broken` -> `"0"`, `BrokenTilt` -> `"2"`.
pub fn form_progress_bar_representation_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        None | Some("Smooth") => Some("1"),
        Some("Broken") => Some("0"),
        Some("BrokenTilt") => Some("2"),
        _ => None,
    }
}

/// Encodes `<CalendarNavigation>` for `CalendarField` (option slot 7):
/// absent or `true` -> `"1"` (default), `false` -> `"0"`.
/// Measured identically on native 8.3.27.2214 and 8.5.1.1150.
pub fn form_calendar_navigation_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        None | Some("true") => Some("1"),
        Some("false") => Some("0"),
        _ => None,
    }
}

/// Only the explicit empty string takes the self-closing typed spelling.
pub fn typed_value_xml(tab: &str, tag: &str, ty: &str, escaped: &str) -> String {
    if ty == "xs:string" && escaped.is_empty() {
        format!("{tab}<{tag} xsi:type=\"xs:string\"/>\r\n")
    } else {
        format!("{tab}<{tag} xsi:type=\"{ty}\">{escaped}</{tag}>\r\n")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmptyFormString {
    AssociatedTable,
    Bound,
}

impl EmptyFormString {
    pub const EMPTY_ID: &'static str = "-1";
    pub const ABSENT_ID: &'static str = "0";
    pub fn property(owner: &str, tag: &str) -> Option<Self> {
        match (owner, tag) {
            ("Pages" | "UsualGroup", "AssociatedTableElementId") => Some(Self::AssociatedTable),
            ("InputField", "MinValue" | "MaxValue") => Some(Self::Bound),
            _ => None,
        }
    }
}

/// Formats one indented scalar XML element line (`\t*<Tag>value</Tag>\r\n`).
/// Lives in `ibcmd-form-schema` so physical adapters emit schema-owned tags
/// without inline XML literals.
pub fn format_form_scalar_xml_line(indent: usize, tag: &str, value: &str) -> String {
    let tab = "\t".repeat(indent);
    format!("{tab}<{tag}>{value}</{tag}>\r\n")
}

/// The unchanged period-field property bag of the public native form corpus.
/// Both saved editions use revision 2 and fourteen members. Native controls
/// on 8.3.27.2214 and 8.5.1.1529 vary the geometry independently of the
/// common field record.
/// Geographical schema field item tag schema shared by form-body decode/dispatch.
pub struct FormGeographicalSchemaFieldSchema;

impl FormGeographicalSchemaFieldSchema {
    pub const XML_TAG: &'static str = "GeographicalSchemaField";

    pub fn is_item_tag(tag: &str) -> bool {
        tag == Self::XML_TAG
    }

    /// Revision-2 geographical schema option bag has 13 members with valid numeric geometry.
    pub fn options_are_known(options: &[&str]) -> bool {
        options.len() == 13
            && options.first().map(|s| s.trim()) == Some("2")
            && [1usize, 2, 9, 12]
                .iter()
                .all(|slot| options[*slot].trim().parse::<u32>().is_ok())
            && [3usize, 4, 8, 11]
                .iter()
                .all(|slot| matches!(options[*slot].trim(), "0" | "1"))
    }
}

/// Encodes `PDFDocumentField` `<ViewStatusLocation>` (option slot 13).
/// Measured on native 8.3.27.2214: `Auto` -> `"0"`, `Bottom` -> `"7274562"`,
/// `None` -> `"7274574"`, `Top` -> `"7274580"`.
pub fn form_pdf_view_status_location_code(value: Option<&str>) -> Option<&'static str> {
    match value.map(str::trim) {
        None | Some("Auto") => Some("0"),
        Some("Bottom") => Some("7274562"),
        Some("None") => Some("7274574"),
        Some("Top") => Some("7274580"),
        _ => None,
    }
}

/// Native 8.3.27.2214 stores `PDFDocumentField` `<ViewStatusLocation>` in
/// option slot 13 (`7274562` Bottom, `7274574` None, `7274580` Top) on import,
/// but never re-emits `<ViewStatusLocation>` on `config export` for any of
/// those codes.
pub fn form_pdf_view_status_location_xml(_value: Option<&str>) -> Option<&'static str> {
    None
}

pub struct FormPeriodFieldSchema;

impl FormPeriodFieldSchema {
    pub const XML_NAMESPACE: &'static [u8] = b"http://v8.1c.ru/8.3/xcf/logform";
    pub const XML_TAG: &'static str = "PeriodField";
    pub const XML_ATTRIBUTE_COUNT: usize = 2;
    pub fn is_item_tag(tag: &str) -> bool {
        tag == Self::XML_TAG
    }
    pub const WIDTH: usize = 1;
    pub const HEIGHT: usize = 2;
    pub const FONT: usize = 3;
    pub const BORDER_COLOR: usize = 4;
    pub const EVENTS: usize = 5;
    pub const HORIZONTAL_STRETCH: usize = 6;
    pub const VERTICAL_STRETCH: usize = 7;
    pub const BORDER: usize = 8;
    pub const AUTO_MAX_WIDTH: usize = 9;
    pub const MAX_WIDTH: usize = 10;
    pub const MIN_WIDTH: usize = 11;
    pub const AUTO_MAX_HEIGHT: usize = 12;
    pub const MAX_HEIGHT: usize = 13;

    pub fn supports_xml_property(name: &str) -> bool {
        matches!(
            name,
            "Shortcut"
                | "Table"
                | "UserVisible"
                | "Title"
                | "ToolTip"
                | "WarningOnEdit"
                | "WarningOnEditRepresentation"
                | "EditMode"
                | "AutoCellHeight"
                | "CellHyperlink"
                | "ShowInHeader"
                | "ShowInFooter"
                | "HeaderPicture"
                | "FooterPicture"
                | "HeaderHorizontalAlign"
                | "FooterHorizontalAlign"
                | "FooterText"
                | "FooterTextColor"
                | "FooterBackColor"
                | "FooterFont"
                | "FixingInTable"
                | "OnMainServerUnavalableBehavior"
                | "FooterDataPath"
        ) || Self::supports_stored_xml_property(name)
    }

    /// The rows command checks XML before entering the stored range writer.
    pub fn supports_stored_xml_property(name: &str) -> bool {
        matches!(
            name,
            "DataPath"
                | "Width"
                | FormFieldSchema::MIN_WIDTH_XML_TAG
                | "Height"
                | "HorizontalStretch"
                | "VerticalStretch"
                | "AutoMaxWidth"
                | "MaxWidth"
                | "AutoMaxHeight"
                | "MaxHeight"
                | "Font"
                | "BorderColor"
                | "Border"
                | "ReadOnly"
                | "Visible"
                | "Enabled"
                | "TitleLocation"
                | "TitleHeight"
                | "TitleBackColor"
                | "TitleTextColor"
                | "TitleFont"
                | "HorizontalAlign"
                | "VerticalAlign"
                | "GroupHorizontalAlign"
                | "GroupVerticalAlign"
                | "ToolTipRepresentation"
                | "SkipOnInput"
                | "DefaultItem"
                | "ContextMenu"
                | "ExtendedTooltip"
        )
    }

    pub fn stored_xml_scalar_is_measured(name: &str, value: &str) -> bool {
        if name == "SkipOnInput" {
            return matches!(value.trim(), "Auto" | "true" | "false");
        }
        Self::xml_scalar_is_measured(name, value)
    }

    pub fn xml_attribute_is_measured(name: &[u8], value: &str) -> bool {
        match name {
            b"name" => !value.is_empty(),
            b"id" => value.parse::<i64>().is_ok_and(|id| id > 0),
            _ => false,
        }
    }

    pub fn is_xml_service_property(name: &str) -> bool {
        matches!(
            name,
            "ContextMenu"
                | "Table"
                | "UserVisible"
                | "ExtendedTooltip"
                | "Font"
                | "TitleFont"
                | "Border"
                | "Title"
                | "ToolTip"
                | "WarningOnEdit"
                | "HeaderPicture"
                | "FooterPicture"
                | "FooterText"
                | "FooterFont"
        )
    }

    pub fn xml_scalar_is_measured(name: &str, value: &str) -> bool {
        let trimmed = value.trim();
        match name {
            "Shortcut" => !trimmed.is_empty() && trimmed == value,
            "FooterDataPath" => {
                !trimmed.contains('.') && Self::xml_scalar_is_measured("DataPath", value)
            }
            "DataPath" => {
                trimmed == value
                    && !trimmed.is_empty()
                    && trimmed.split('.').all(|segment| {
                        !segment.is_empty() && !segment.chars().any(char::is_whitespace)
                    })
            }
            "WarningOnEditRepresentation" => matches!(trimmed, "Show" | "DontShow" | "Auto"),
            "EditMode" => matches!(trimmed, "Directly" | "EnterOnInput"),
            "FixingInTable" => matches!(trimmed, "None" | "Left" | "Right"),
            "OnMainServerUnavalableBehavior" => {
                matches!(trimmed, "Auto" | "MakeDisable" | "DontChangeBehavior")
            }
            "AutoCellHeight" | "CellHyperlink" | "ShowInHeader" | "ShowInFooter" => {
                matches!(trimmed, "true" | "false")
            }
            "Width" | "Height" | "MinWidth" | "MaxWidth" | "MaxHeight" | "TitleHeight" => trimmed
                .parse::<u32>()
                .is_ok_and(|number| number.to_string() == trimmed),
            "HorizontalStretch" | "VerticalStretch" | "AutoMaxWidth" | "AutoMaxHeight"
            | "ReadOnly" | "Visible" | "Enabled" | "DefaultItem" => {
                matches!(trimmed, "true" | "false")
            }
            "BorderColor" | "TitleBackColor" | "TitleTextColor" | "FooterTextColor"
            | "FooterBackColor" => !trimmed.is_empty(),
            "TitleLocation" => matches!(
                trimmed,
                "Auto" | "None" | "Left" | "Top" | "Right" | "Bottom"
            ),
            "HorizontalAlign"
            | "GroupHorizontalAlign"
            | "HeaderHorizontalAlign"
            | "FooterHorizontalAlign" => {
                matches!(trimmed, "Auto" | "Left" | "Center" | "Right")
            }
            "VerticalAlign" | "GroupVerticalAlign" => {
                matches!(trimmed, "Auto" | "Top" | "Center" | "Bottom")
            }
            "ToolTipRepresentation" => matches!(
                trimmed,
                "Auto"
                    | "None"
                    | "Balloon"
                    | "Button"
                    | "ShowAuto"
                    | "ShowTop"
                    | "ShowLeft"
                    | "ShowBottom"
                    | "ShowRight"
            ),
            "SkipOnInput" => matches!(trimmed, "Auto" | "auto" | "true" | "false"),
            _ => false,
        }
    }

    pub fn events_are_measured(events: &str) -> bool {
        events
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            == "{0,1,0}"
    }

    pub fn record_header_is_measured(fields: &[&str]) -> bool {
        let offset = usize::from(fields.get(5).is_some_and(|value| value.starts_with('{')));
        let prefix = offset == 0
            || fields.get(4) == Some(&"1")
                && matches!(
                    fields[5].split_whitespace().collect::<String>().as_str(),
                    r#"{0,{0,{"B",0},0}}"# | r#"{0,{0,{"B",1},0}}"#
                );
        prefix
            && Self::has_item_namespace(fields)
            && control_identity_tuple(fields)
                .is_some_and(|(id, _)| id.trim().parse::<i64>().is_ok_and(|id| id > 0))
            && fields
                .get(6 + offset)
                .and_then(|name| name.strip_prefix('"')?.strip_suffix('"'))
                .is_some_and(|name| !name.is_empty())
            && match fields.first().copied() {
                Some("37") => FormFieldSchema::header_without_table(fields).len() == 59 + offset,
                Some("48") => {
                    fields.len() == 74 + offset
                        || (fields.len() == 75 + offset
                            && fields[57 + offset] == "0"
                            && fields[58 + offset] == "1"
                            && fields[59 + offset].starts_with("{73,"))
                }
                _ => false,
            }
    }

    pub fn options_slot_for_record(fields: &[&str]) -> Option<usize> {
        let known_wrapper = matches!(fields.first().copied(), Some("37" | "48"));
        if !(Self::has_item_namespace(fields)
            || known_wrapper && control_identity_tuple(fields).is_some())
        {
            return None;
        }
        let offset = usize::from(fields.get(5).is_some_and(|value| value.starts_with('{')));
        (fields.get(5 + offset).copied() == Some("18"))
            .then_some(FormFieldSchema::OPTIONS_BASE_SLOT + offset)
    }

    fn has_item_namespace(fields: &[&str]) -> bool {
        control_identity_tuple(fields).is_some_and(|(_, class)| {
            class
                .trim()
                .eq_ignore_ascii_case("02023637-7868-4a5f-8576-835a76e0c9ba")
        })
    }

    pub fn item_tag_from_raw_layout(wrapper: &str, fields: &[&str]) -> Option<&'static str> {
        (matches!(wrapper, "37" | "48") && Self::options_slot_for_record(fields).is_some())
            .then_some(Self::XML_TAG)
    }

    pub fn record_options_are_measured(fields: &[&str], options: &[&str]) -> bool {
        matches!(fields.first().copied(), Some("37" | "48")) && Self::options_are_measured(options)
    }

    /// Admit the measured geometry cohort; event and appearance variants
    /// remain errors until independently measured rather than disappearing.
    pub fn options_are_measured(options: &[&str]) -> bool {
        if options.len() != 14 || options.first().copied() != Some("2") {
            return false;
        }
        let compact = |value: &str| {
            value
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        let dimensions = [
            Self::WIDTH,
            Self::HEIGHT,
            Self::MIN_WIDTH,
            Self::MAX_WIDTH,
            Self::MAX_HEIGHT,
        ];
        dimensions
            .iter()
            .all(|slot| options[*slot].parse::<u32>().is_ok())
            && [
                Self::HORIZONTAL_STRETCH,
                Self::VERTICAL_STRETCH,
                Self::AUTO_MAX_WIDTH,
                Self::AUTO_MAX_HEIGHT,
            ]
            .iter()
            .all(|slot| matches!(options[*slot], "0" | "1"))
            && compact(options[Self::FONT]).starts_with('{')
            && compact(options[Self::BORDER_COLOR]).starts_with('{')
            && compact(options[Self::EVENTS]) == "{0,1,0}"
            && (compact(options[Self::BORDER]).starts_with("{3,0,")
                || compact(options[Self::BORDER]).starts_with("{4,0,"))
    }
}

fn control_identity_tuple<'a>(fields: &[&'a str]) -> Option<(&'a str, &'a str)> {
    fields
        .get(1)
        .and_then(|identity| identity.strip_prefix('{')?.strip_suffix('}'))
        .and_then(|identity| identity.split_once(','))
        .filter(|(_, class)| !class.chars().any(|ch| matches!(ch, ',' | '{' | '}')))
}

/// Identity shared by full field and table records.
pub fn form_control_record_id<'a>(fields: &[&'a str]) -> Option<&'a str> {
    let (id, class) = control_identity_tuple(fields)?;
    let id = id.trim();
    (class.trim() == ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID && id.parse::<u32>().ok()? > 0)
        .then_some(id)
}

impl FormFieldSchema {
    /// The counted service table directly before the revision 48 suffix.
    pub fn modern_table_slot(fields: &[&str]) -> Option<usize> {
        use ibcmd_format_schema::form::{FIELD_V48_TAIL_LEN, modern_item_prefix};

        if *fields.first()? != Self::MODERN_RECORD {
            return None;
        }
        let kept = fields.len().checked_sub(FIELD_V48_TAIL_LEN)?;
        let offset = modern_item_prefix(
            Self::MODERN_RECORD,
            kept,
            fields.get(Self::KIND)?.starts_with('{'),
        )?;
        let count = FormSpecialFieldSchema::NESTED_ITEM_COUNT_SLOT + offset;
        if kept != count + 2 || fields[count] != "1" {
            return None;
        }
        let table = ibcmd_format_schema::form::item_revision_from_8_3(FormTableSchema::REVISION)?;
        let (revision, _) = fields[count + 1].strip_prefix('{')?.split_once(',')?;
        (revision.trim() == table.v8_5_1_rev).then_some(count + 1)
    }

    pub fn supports_title_font_slot(wrapper: &str, tag: &str) -> bool {
        matches!(wrapper, "37" | "48")
            && matches!(
                tag,
                "InputField"
                    | FormPeriodFieldSchema::XML_TAG
                    | "LabelField"
                    | "CheckBoxField"
                    | "PictureField"
                    | "RadioButtonField"
                    | "TextDocumentField"
                    | "FormattedDocumentField"
                    | "HTMLDocumentField"
                    | "CalendarField"
                    | "GraphicalSchemaField"
                    | "SpreadSheetDocumentField"
                    | "ProgressBarField"
                    | "TrackBarField"
                    | "ChartField"
            )
    }

    /// A single counted table follows the addition list. Gantt has a
    /// dedicated schema that checks the count against the complete record.
    pub fn header_without_table<'a>(fields: &'a [&'a str]) -> &'a [&'a str] {
        if fields.first().copied() != Some("37") {
            return fields;
        }
        let offset = usize::from(fields.get(5).is_some_and(|s| s.trim().starts_with('{')));
        let count = FormSpecialFieldSchema::NESTED_ITEM_COUNT_SLOT + offset;
        // With both services present 8.3.27 publishes only the view.
        // The modern adapter selects the table before reading this header.
        if fields.len() == count + 3
            && fields[5 + offset].trim() == "20"
            && fields[count - 1].trim() == "1"
            && fields[count].trim().starts_with("{5,")
            && fields[count + 1].trim() == "1"
            && fields[count + 2].trim().starts_with("{55,")
        {
            return &fields[..=count + 1];
        }
        if fields.len() == count + 2
            && fields[5 + offset].trim() != "12"
            && fields[count - 1].trim() == "0"
            && fields[count].trim() == "1"
            && fields[count + 1].trim().starts_with("{55,")
        {
            &fields[..=count]
        } else {
            fields
        }
    }

    // The 2.22 document bag shares the thirteen HTML members up to,
    // but excluding, the 8.5 HTML border. Kind 21 has no 2.20 spelling.
    pub const REPRESENTABLE: &'static str = "RepresentableDocumentField";
    pub const REPRESENTABLE_KIND: &'static str = "21";
    pub const DOCUMENT_CODEC: &'static str = "HTMLDocumentField";
    pub const DOCUMENT_KIND: &'static str = "15";
    pub const DOCUMENT_BAG_LEN: usize = 13;
    pub const DOCUMENT_EVENTS: usize = 5;
    pub const SERVICE_NAME: usize = 6;
    pub const KIND: usize = 5;
    pub const PDF_VIEW_COUNT: usize = 57;
    pub const CALENDAR: &'static str = "CalendarField";
    pub const RECORD: &'static str = "37";
    pub const MODERN_RECORD: &'static str = "48";
    pub const DOCUMENT_BAG: &'static str = "3";
    pub const CHILD_ITEMS: &'static str = "ChildItems";

    pub fn document_only_property(name: &str) -> bool {
        matches!(name, "Border" | "Events")
    }

    pub fn pdf_view(tag: &str, child: &str) -> bool {
        tag == "PDFDocumentField" && child == "ViewStatusAddition"
    }

    pub fn direct_services(tag: &str, header: &[&str], full_len: usize) -> &'static [&'static str] {
        let offset = usize::from(
            header
                .get(Self::KIND)
                .is_some_and(|s| s.trim().starts_with('{')),
        );
        if tag == "PDFDocumentField"
            && (header.len() == full_len
                || header
                    .get(Self::PDF_VIEW_COUNT + offset)
                    .is_some_and(|count| count.trim() == "1"))
        {
            &["ContextMenu", "ViewStatusAddition"]
        } else if header.len() != full_len || tag == "GanttChartField" {
            &["ContextMenu", "Table"]
        } else {
            &["ContextMenu"]
        }
    }

    pub fn header_shortcut(tag: &str) -> bool {
        Self::has_common_header(tag)
            || matches!(
                tag,
                "CommandBar" | "Popup" | "ColumnGroup" | "Pages" | "ButtonGroup" | "AutoCommandBar"
            )
    }

    pub fn shortcut_slot(wrapper: &str, tag: &str, offset: usize) -> Option<usize> {
        match wrapper {
            "37" if Self::has_common_header(tag) => Some(Self::SHORTCUT + offset),
            "31" if tag == "Button" => Some(Self::BUTTON_SHORTCUT + offset),
            // Page and UsualGroup order their XML through their own property
            // lists. Neither should also emit the common header shortcut.
            "22" if Self::header_shortcut(tag)
                || matches!(tag, "ContextMenu" | "Page" | "UsualGroup") =>
            {
                Some(Self::GROUP_SHORTCUT)
            }
            _ => None,
        }
    }

    pub fn stored_shortcut(raw: &str) -> bool {
        raw.trim() != "{0,0,0}" && raw.trim().starts_with("{0,")
    }

    pub const SHORTCUT: usize = 37;
    pub const GROUP_SHORTCUT: usize = 18;
    pub const BUTTON_SHORTCUT: usize = 23;

    pub fn has_common_header(tag: &str) -> bool {
        FormControlKind::from_xml_tag(tag).is_some_and(|kind| {
            kind.is_standard_field()
                || kind.is_special_field()
                || kind == FormControlKind::GeographicalSchemaField
        })
    }

    pub fn has_simple_header(tag: &str) -> bool {
        matches!(
            tag,
            "InputField"
                | FormPeriodFieldSchema::XML_TAG
                | "LabelField"
                | "CheckBoxField"
                | "PictureField"
        )
    }

    pub fn has_early_tooltip(tag: &str) -> bool {
        matches!(
            tag,
            "InputField"
                | FormPeriodFieldSchema::XML_TAG
                | "LabelField"
                | "CheckBoxField"
                | "PictureField"
                | "RadioButtonField"
                | "CalendarField"
                | "ProgressBarField"
                | "TrackBarField"
                | "ChartField"
                | "GanttChartField"
                | "ColumnGroup"
                | "TextDocumentField"
                | "FormattedDocumentField"
                | "HTMLDocumentField"
        )
    }

    pub fn has_late_tooltip(tag: &str) -> bool {
        !Self::has_early_tooltip(tag)
            && !matches!(
                tag,
                "SpreadSheetDocumentField"
                    | "Table"
                    | "LabelDecoration"
                    | "PictureDecoration"
                    | "UsualGroup"
                    | "ButtonGroup"
                    | "Popup"
                    | "Pages"
                    | "Page"
                    | "CommandBar"
            )
    }

    pub fn multiple_values_hyperlink(members: &[&str]) -> Option<bool> {
        match members.get(1)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    /// Known XML declarations without a measured storage mapping for this field kind.
    pub fn has_unmapped_xml_property(field: &str, property: &str) -> bool {
        matches!((field, property), ("InputField", "MultipleValuesPicture"))
    }

    /// Validates a scalar property value for measured field properties
    /// during write parsing. Returns `Some(true)` for a valid spelling,
    /// `Some(false)` for an empty or unmeasured spelling, or `None` for other
    /// `(field, property)` pairs.
    pub fn validate_measured_scalar_property_value(
        field: &str,
        property: &str,
        value: &str,
    ) -> Option<bool> {
        let value = value.trim();
        match (field, property) {
            (
                "InputField",
                "MultipleValueDataPath"
                | "MultipleValuePictureDataPath"
                | "MultipleValuePresentDataPath",
            ) => Some(!value.is_empty()),
            ("ColumnGroup", FormColumnGroupSchema::HEADER_PATH)
            | ("PeriodField", "FooterDataPath") => Some(
                FormPeriodFieldSchema::xml_scalar_is_measured("FooterDataPath", value),
            ),
            _ => Self::validate_patch_scalar_property_value(field, property, value),
        }
    }

    /// The scalar validation shared with the stored range writer.
    pub fn validate_patch_scalar_property_value(
        field: &str,
        property: &str,
        value: &str,
    ) -> Option<bool> {
        let value = value.trim();
        match (field, property) {
            ("CalendarField", "CalendarNavigation" | "EnableStartDrag")
            | ("InputField", "AllowMultipleValuesDuplicates")
            | ("ProgressBarField", "VerticalStretch")
            | ("TrackBarField", "AutoMaxHeight" | "VerticalStretch") => {
                Some(matches!(value, "true" | "false"))
            }
            ("FormattedDocumentField" | "TextDocumentField", "Output") => {
                Some(matches!(value, "Auto" | "Enable" | "Disable"))
            }
            ("ProgressBarField" | "TrackBarField", "Orientation") => {
                Some(matches!(value, "Horizontal" | "Vertical"))
            }
            _ => None,
        }
    }

    pub fn rejects_empty_measured_scalar_property(field: &str, property: &str) -> bool {
        Self::validate_measured_scalar_property_value(field, property, "") == Some(false)
    }

    // Fixed coordinates of the existing range writer, before any additional
    // properties are filled on a newly constructed template.
    pub const PATCH_READ_ONLY_SLOT: usize = 14;
    pub const PATCH_SKIP_ON_INPUT_SLOT: usize = 15;
    pub const PATCH_EDIT_MODE_SLOT: usize = 26;

    pub fn supports_patch_read_only(tag: &str) -> bool {
        matches!(tag, "InputField" | "TextDocumentField")
    }

    pub fn is_input_field(tag: &str) -> bool {
        tag == "InputField"
    }

    pub fn is_patch_column(tag: &str) -> bool {
        matches!(tag, "InputField" | "LabelField")
    }

    pub const TEXT_DOCUMENT_XML_TAG: &'static str = "TextDocumentField";

    /// The short text editor template stores dimensions directly. Event
    /// name/handler pairs may follow its 43 fixed members.
    pub const TEXT_DOCUMENT_TEMPLATE_SIZE_SLOTS: [usize; 2] = [22, 23];

    pub fn compact_document_size_slots(fields: &[&str]) -> Option<[usize; 2]> {
        let events = fields.get(43..)?;
        if fields[0] != "48"
            || Self::item_tag_from_discriminator(fields[5]) != Some(Self::TEXT_DOCUMENT_XML_TAG)
            || fields[Self::OPTIONS_BASE_SLOT] != "0"
            || !events.len().is_multiple_of(2)
            || !events.iter().all(|value| value.starts_with('"'))
        {
            return None;
        }
        Some(Self::TEXT_DOCUMENT_TEMPLATE_SIZE_SLOTS)
    }

    /// The 8.3.27.2214 isolated field probes place Width and Height in
    /// options 1 and 2 for these controls. InputField has its own layout.
    pub fn has_document_dimensions(tag: &str) -> bool {
        matches!(
            tag,
            "SpreadSheetDocumentField"
                | "TextDocumentField"
                | "FormattedDocumentField"
                | "HTMLDocumentField"
                | "PDFDocumentField"
                | "ChartField"
                | "GanttChartField"
                | "PlannerField"
                | "DendrogramField"
                | "GraphicalSchemaField"
                | "GeographicalSchemaField"
                | "CalendarField"
                | "ProgressBarField"
                | "TrackBarField"
        )
    }

    pub fn document_options_slot(fields: &[&str], tag: &str) -> Option<usize> {
        let offset = usize::from(fields.get(5)?.starts_with('{'));
        FormFieldTitleLocationSchema::from_raw_layout(
            fields.first()?,
            fields.len(),
            tag,
            offset,
            fields.get(5 + offset).copied(),
        )?;
        Some(Self::OPTIONS_BASE_SLOT + offset)
    }

    /// Validate against the template writer's measured layouts after removing
    /// the 8.5 extensions. The caller reads dimensions through the slot table.
    pub fn document_options<'a>(
        fields: &[&str],
        tag: &str,
        mut options: Vec<&'a str>,
    ) -> Option<Vec<&'a str>> {
        if !Self::has_document_dimensions(tag) {
            return None;
        }
        let offset = Self::document_options_slot(fields, tag)? - Self::OPTIONS_BASE_SLOT;
        let kind = *fields.get(5 + offset)?;
        let mut normalized;
        let fields = if fields[0] == "48" {
            let spec = ibcmd_format_schema::form::item_revision_from_8_5_1(fields[0])?;
            let count = fields.len().checked_sub(spec.v8_5_1_tail_len)?;
            let (revision, tail) = ibcmd_format_schema::form::down_bag_revision(
                spec.v8_3_rev,
                kind,
                options.first()?,
                options.len(),
            )?;
            options.truncate(options.len().checked_sub(tail)?);
            *options.first_mut()? = revision;
            normalized = fields[..count].to_vec();
            *normalized.first_mut()? = spec.v8_3_rev;
            normalized.as_slice()
        } else {
            fields
        };
        Self::overlay_options(fields, tag, &options).then_some(options)
    }

    /// The oracle's option coordinates refer to the lowered record. Short
    /// bags below share the measured prefix only, so callers must also check
    /// the actual member bound. Additions have no separate 8.5 bag mapping.
    pub fn measured_options(
        wrapper: &str,
        tag: &str,
        fields: &[&str],
        offset: usize,
        options: &[&str],
    ) -> bool {
        let Some(kind) = fields.get(Self::KIND + offset).map(|raw| raw.trim()) else {
            return false;
        };
        let Some(revision) = options.first().map(|raw| raw.trim()) else {
            return false;
        };
        ibcmd_format_schema::form::up_bag_revision(wrapper, kind, revision, options.len()).is_some()
            || matches!(
                (wrapper, tag, revision, options.len()),
                ("37", "InputField", "32", 62)
                    | ("37", "CheckBoxField", "10", 12)
                    | ("37", "SpreadSheetDocumentField", "12", 31)
                    | ("37", "GanttChartField", "1", 11)
                    | ("37", "GanttChartField", "2", 12)
                    | ("22", "UsualGroup", "28", 28)
                    | ("22", "Page", "17", 18)
                    | ("22", "Pages", "3", 5)
                    | ("22", "AutoCommandBar", "1", 4)
                    | ("12", "PictureDecoration", "2", 11)
                    | ("12", "PictureDecoration", "3", 12)
                    | (
                        "5",
                        "SearchStringAddition" | "SearchControlAddition",
                        "1",
                        11
                    )
                    | ("5", "ViewStatusAddition", "1", 16)
            )
    }

    pub const OPTIONS_BASE_SLOT: usize = 39;
    pub const CALENDAR_DATES: [(&'static str, usize); 2] = [
        ("BeginOfRepresentationPeriod", 8),
        ("EndOfRepresentationPeriod", 9),
    ];
    pub const EMPTY_DATE: &'static str = "00010101000000";
    pub const CALENDAR_NAVIGATION_XML_TAG: &'static str = "CalendarNavigation";
    pub const ENABLE_START_DRAG_XML_TAG: &'static str = "EnableStartDrag";
    pub const OUTPUT_XML_TAG: &'static str = "Output";
    pub const ENABLED_XML_TAG: &'static str = "Enabled";
    pub const TITLE_HEIGHT_XML_TAG: &'static str = "TitleHeight";
    pub const ORIENTATION_XML_TAG: &'static str = "Orientation";
    pub const VIEW_STATUS_LOCATION_XML_TAG: &'static str = "ViewStatusLocation";
    pub const MIN_WIDTH_XML_TAG: &'static str = "MinWidth";
    pub const TABLE_LOCATION_XML_TAG: &'static str = "TableLocation";
    pub const VALUES_SELECTION_MODE_XML_TAG: &'static str = "ValuesSelectionMode";
    pub const INTERVALS_SELECTION_MODE_XML_TAG: &'static str = "IntervalsSelectionMode";
    pub const SHOW_HORIZONTAL_LINES_FLAG_XML_TAG: &'static str = "ShowHorizontalLinesFlag";
    pub const SHOW_VERTICAL_LINES_FLAG_XML_TAG: &'static str = "ShowVerticalLinesFlag";
    pub const ALLOW_MULTIPLE_VALUES_DUPLICATES_XML_TAG: &'static str =
        "AllowMultipleValuesDuplicates";

    /// The `<Output>` of an `HTMLDocumentField` (option slot 4),
    /// `FormattedDocumentField` (option slot 5), or `TextDocumentField`
    /// (option slot 5). Measured identically on native 8.3.27.2214 and
    /// 8.5.1.1150 (`0` = default `Auto`, `1` = `Enable`, `2` = `Disable`).
    pub fn document_field_output(self, options: &[&str]) -> Option<&'static str> {
        form_output_code(options.get(self.document_output_option_slot?).copied())
    }

    pub fn pdf_view_status_location(self, options: &[&str]) -> Option<&'static str> {
        form_pdf_view_status_location_xml(
            options.get(self.view_status_location_option_slot?).copied(),
        )
    }

    /// Whether this field tag emits `<Output>` immediately after the stretch
    /// pair and ahead of its colour properties (measured on native 8.3.27.2214
    /// and 8.5.1.1150 for `FormattedDocumentField` and `TextDocumentField`).
    pub fn emits_document_output_after_stretch(item_tag: &str) -> bool {
        matches!(item_tag, "FormattedDocumentField" | "TextDocumentField")
    }

    /// Whether this field tag emits `<Output>` in the trailing document scalar run.
    pub fn emits_document_output_in_tail(item_tag: &str) -> bool {
        matches!(
            item_tag,
            "HTMLDocumentField"
                | "GraphicalSchemaField"
                | "GeographicalSchemaField"
                | "PDFDocumentField"
        )
    }

    /// Whether this item emits `<BorderColor>` in the trailing colour block.
    pub fn emits_border_color_in_tail(item_tag: &str) -> bool {
        matches!(
            item_tag,
            "LabelDecoration"
                | "HTMLDocumentField"
                | "GraphicalSchemaField"
                | "GeographicalSchemaField"
                | "PDFDocumentField"
                | "SpreadSheetDocumentField"
                | "CheckBoxField"
                | "RadioButtonField"
                | "ProgressBarField"
                | "PeriodField"
        )
    }

    /// Whether this wrapper-37 item carries `<EditMode>` in shared slot 26.
    pub fn supports_edit_mode_slot(item_tag: &str) -> bool {
        matches!(
            item_tag,
            "InputField"
                | "PeriodField"
                | "LabelField"
                | "CheckBoxField"
                | "PictureField"
                | "RadioButtonField"
                | "TextDocumentField"
                | "FormattedDocumentField"
                | "HTMLDocumentField"
                | "SpreadSheetDocumentField"
                | "CalendarField"
                | "GraphicalSchemaField"
                | "GanttChartField"
        )
    }

    /// `CalendarField` option member 7 is `<CalendarNavigation>` (`1` = default
    /// `true`, `0` = `false`). Measured identically on native 8.3.27.2214 and
    /// 8.5.1.1150.
    pub fn calendar_navigation(self, options: &[&str]) -> Option<bool> {
        (self.calendar_field_options && options.get(7).map(|field| field.trim()) == Some("0"))
            .then_some(false)
    }

    /// `CalendarField` option member 12 is `<EnableStartDrag>` (`0` = default
    /// `false`, `1` = `true`). Measured identically on native 8.3.27.2214 and
    /// 8.5.1.1150.
    pub fn calendar_enable_start_drag(self, options: &[&str]) -> Option<bool> {
        (self.calendar_field_options && options.get(12).map(|field| field.trim()) == Some("1"))
            .then_some(true)
    }

    /// Member 3 of the 20-member `InputField` multiple-values sub-bag (option
    /// slot 62) is `<AllowMultipleValuesDuplicates>` (`0` = default `false`,
    /// `1` = `true`). Measured identically on native 8.3.27.2214 and 8.5.1.1150.
    pub fn allow_multiple_values_duplicates_from_bag(members: &[&str]) -> Option<bool> {
        (members.get(3).map(|field| field.trim()) == Some("1")).then_some(true)
    }

    pub const fn options_slot(self) -> usize {
        Self::OPTIONS_BASE_SLOT + self.top_level_offset
    }

    /// The field's `TitleBackColor`, a top-level slot carrying the same
    /// three-member `{3, space, payload}` value every control colour uses, and
    /// shifted by the same head offset the options slot is.
    ///
    /// Census of every colour-bearing item record of UT 11.5.27.75 -- all
    /// 11 099 of them, scanned at every top-level and every nested slot: this
    /// coordinate holds a colour on exactly two items, and they are exactly
    /// the two the platform writes `<TitleBackColor>` on, value for value. No
    /// other item in the configuration holds anything but the platform's
    /// "unset" encoding here.
    pub const TITLE_BACK_COLOR_BASE_SLOT: usize = 33;

    pub const fn title_back_color_slot(self) -> usize {
        Self::TITLE_BACK_COLOR_BASE_SLOT + self.top_level_offset
    }

    pub fn item_tag_from_discriminator(discriminator: &str) -> Option<&'static str> {
        match discriminator {
            "1" => Some("LabelField"),
            "2" => Some("InputField"),
            "3" => Some("CheckBoxField"),
            "4" => Some("PictureField"),
            "5" => Some("RadioButtonField"),
            "6" => Some("SpreadSheetDocumentField"),
            "7" => Some("TextDocumentField"),
            "8" => Some("CalendarField"),
            "14" => Some("GraphicalSchemaField"),
            "15" => Some("HTMLDocumentField"),
            "16" => Some("GeographicalSchemaField"),
            "17" => Some("FormattedDocumentField"),
            "18" => Some("PeriodField"),
            _ => None,
        }
    }

    /// Options from older revisions can have the same header but different
    /// members. Only the exact measured option bag can be edited in place.
    pub fn overlay_options(fields: &[&str], tag: &str, options: &[&str]) -> bool {
        let Some(wrapper) = fields.first() else {
            return false;
        };
        let offset = usize::from(fields.get(5).is_some_and(|v| v.trim().starts_with('{')));
        let discriminator = fields.get(5 + offset).map(|v| v.trim());
        Self::from_raw_layout(wrapper, fields.len(), tag, offset, discriminator, options).is_some()
            || FormSpecialFieldSchema::from_raw_layout(
                wrapper,
                fields.len(),
                discriminator,
                offset,
                options,
                fields
                    .get(FormSpecialFieldSchema::NESTED_ITEM_COUNT_SLOT + offset)
                    .copied(),
            )
            .is_some_and(|schema| schema.xml_tag() == tag && !schema.gantt_short_option_revision())
    }

    pub fn supports_item_tag(item_tag: &str) -> bool {
        matches!(
            item_tag,
            "LabelField"
                | "InputField"
                | "CheckBoxField"
                | "PictureField"
                | "RadioButtonField"
                | "SpreadSheetDocumentField"
                | "TextDocumentField"
                | "CalendarField"
                | "GraphicalSchemaField"
                | "HTMLDocumentField"
                | "GeographicalSchemaField"
                | "FormattedDocumentField"
                | "PeriodField"
        )
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        // The border colour rides the option tuple of every field kind that
        // writes one, and each of the three kinds added here was read off the
        // whole native UT 11.5.27.75 tree as a total function of the platform's
        // `<BorderColor>` under the one colour grammar: option slot 13 on all
        // 16 203 `LabelField` items (4 written), slot 11 on all 1 209
        // `PictureField` items (24 written), slot 8 on all 41
        // `FormattedDocumentField` items (7 written). In each case the unset
        // shape `{3,4,{0}}` coincides exactly with the items that carry no
        // element and no other shape ever coincides with an absence.
        let (discriminator, options_len, options_kind, text, back, border) = match item_tag {
            "LabelField" => ("1", 20, "11", Some(8), Some(9), Some(13)),
            "InputField" => ("2", 66, "36", Some(37), Some(38), Some(39)),
            // The check box keeps its `BackColor` in option member 3. Census of
            // the dumped layouts of all eight stand corpora, joined to the
            // platform's own element for the same item id: 21 302 check boxes
            // carry the 13-member `11` tuple, its members 2, 3 and 6 are the
            // three colour-shaped slots, and member 3 holds the "unset" shape
            // `{3,4,{0}}` on all 21 296 that carry no `<BackColor>` and a real
            // colour on all 6 that do -- `style:ToolTipBackColor` on four
            // fields of ERP УХ
            // `InformationRegisters/НастройкиПравДоступаПользователейБланки/
            // Forms/ФормаСписка` and two of
            // `Catalogs/БланкиОтчетов/Forms/МастерСозданияНовыхСтрок` -- with no
            // counter-example on any corpus. The isolated colour sweep
            // distinguishes the other two slots (border 2, text 6).
            "CheckBoxField" => ("3", 13, "11", Some(6), Some(3), Some(2)),
            // Option slot 10 holds the text colour on all 2 212 native
            // `PictureField` items: unset on the 2 195 without a `<TextColor>`,
            // readable on all 17 that carry one.
            "PictureField" => ("4", 24, "10", Some(10), None, Some(11)),
            // Likewise option slot 3 on all 1 381 native `RadioButtonField`
            // items.
            "RadioButtonField" => ("5", 12, "8", Some(3), Some(8), Some(5)),
            "SpreadSheetDocumentField" => ("6", 32, "13", None, None, Some(15)),
            "TextDocumentField" => ("7", 16, "5", None, None, Some(8)),
            "CalendarField" => ("8", 24, "6", None, None, None),
            "GraphicalSchemaField" => ("14", 14, "3", None, None, Some(5)),
            "HTMLDocumentField" => ("15", 13, "3", None, None, Some(3)),
            "GeographicalSchemaField" => ("16", 13, "2", None, None, Some(7)),
            // The formatted document keeps the whole colour triple in three
            // adjacent option slots, and only the border one had been claimed.
            // Over the 35 native `FormattedDocumentField` items of
            // Документооборот КОРП 3.0.21.3 option slot 6 carries the unset
            // shape `{3,4,{0}}` on 34 and `{3,3,{-11}}` -- `style:FieldTextColor`
            // -- on exactly the one whose document writes `<TextColor>`, and
            // option slot 7 is unset on 33 and `{3,3,{-1}}` --
            // `style:FormBackColor` -- on exactly the two that write
            // `<BackColor>`.  БСП base, БСП demo and УТ 11.5.27.75 write
            // neither element on any of their 89 items and read the unset shape
            // in both slots throughout.
            "FormattedDocumentField" => ("17", 16, "1", Some(6), Some(7), Some(8)),
            // The public native managed-form corpus in both saved editions
            // uses this unchanged fourteen-member period-field bag.
            "PeriodField" => (
                "18",
                14,
                "2",
                None,
                None,
                Some(FormPeriodFieldSchema::BORDER_COLOR),
            ),
            // The PDF viewer field carries one member more than the other
            // field kinds at the same head offset when it holds a
            // ViewStatusAddition (60 members) or 59 without one. Option slot 3
            // carries BorderColor, slot 4 carries Output, slot 13 carries
            // ViewStatusLocation.
            "PDFDocumentField" => ("20", 14, "1", None, None, Some(3)),
            // The planner field's own 11-member option tuple. Its
            // discriminator `19` had no arm anywhere, so every
            // `<PlannerField>` of the corpus was dropped whole. No colour
            // coordinate is claimed: all five items of Документооборот КОРП
            // 3.0.21.3 -- the construct's whole population across the eight
            // stand corpora -- agree slot for slot outside the extent pair,
            // the drag flag and the event collection, and none of them
            // carries a colour element.
            "PlannerField" => ("19", 11, "1", None, None, None),
            _ => return None,
        };
        let field_count_ok = if item_tag == "PDFDocumentField" {
            field_count == 59 + top_level_offset || field_count == 60 + top_level_offset
        } else {
            field_count == 59 + top_level_offset
        };
        if wrapper != "37"
            || !field_count_ok
            || top_level_offset > 1
            || direct_discriminator != Some(discriminator)
            || options.len() != options_len
            || options.first().map(|field| field.trim()) != Some(options_kind)
        {
            return None;
        }
        Some(Self {
            top_level_offset,
            input_field_options: item_tag == "InputField",
            spreadsheet_document_options: item_tag == "SpreadSheetDocumentField",
            calendar_field_options: item_tag == "CalendarField",
            document_output_option_slot: match item_tag {
                "GraphicalSchemaField" => Some(3),
                "HTMLDocumentField" | "PDFDocumentField" => Some(4),
                "FormattedDocumentField" | "TextDocumentField" | "GeographicalSchemaField" => {
                    Some(5)
                }
                _ => None,
            },
            view_status_location_option_slot: (item_tag == "PDFDocumentField").then_some(13),
            picture_field_options: item_tag == "PictureField",
            title_slot: 9 + top_level_offset,
            // The footer's own caption sits ten slots past the title's, in the
            // slot that holds the localised-string container the platform fills
            // for `<FooterText>`.  Read off the field items of the native
            // "1С:Управление торговлей 11.5.27.75" form dumps: the slot holds a
            // populated container on every one of the 9 items the platform
            // writes a `<FooterText>` on -- one `LabelField`, seven
            // `InputField`, one `PictureField` -- and an empty one on every
            // field item that carries none.
            footer_text_slot: 19 + top_level_offset,
            width_option_slot: (item_tag == "PictureField").then_some(1),
            height_option_slot: (item_tag == "PictureField").then_some(2),
            horizontal_stretch_option_slot: (item_tag == "PictureField").then_some(3),
            vertical_stretch_option_slot: (item_tag == "PictureField").then_some(4),
            show_in_header_slot: matches!(
                item_tag,
                "InputField" | "PeriodField" | "LabelField" | "CheckBoxField" | "PictureField"
            )
            .then_some(20 + top_level_offset),
            // `CheckBoxField` reads the flag out of the very same
            // offset-corrected slot and was simply not listed.  Over the 2 760
            // `CheckBoxField` records of Документооборот КОРП 3.0.21.3 slot
            // `28 + offset` reads `1` on exactly the one item the platform
            // writes `<AutoCellHeight>true</AutoCellHeight>` on and `0` on
            // every other one; over all 6 295 of УТ 11.5.27.75 it reads `0`
            // throughout and no check box there carries the element.
            auto_cell_height_slot: matches!(
                item_tag,
                "InputField" | "PeriodField" | "LabelField" | "PictureField" | "CheckBoxField"
            )
            .then_some(28 + top_level_offset),
            // Slot `22 + top_level_offset` carries `CellHyperlink` for every
            // field kind that can sit in a table cell, not only the two the
            // decoder used to admit: on the 1 181 nested `PictureField` items
            // the slot reads `1` on exactly the 47 that carry
            // `<CellHyperlink>true</CellHyperlink>` and `0` on the other 1 134,
            // and on the 4 687 nested `CheckBoxField` items on exactly the 3
            // that carry it.  The 12 top-level items of either kind read the
            // slot at the shifted index and never carry the property.
            cell_hyperlink_slot: matches!(
                item_tag,
                "InputField" | "PeriodField" | "LabelField" | "PictureField" | "CheckBoxField"
            )
            .then_some(22 + top_level_offset),
            show_in_footer_slot: matches!(
                item_tag,
                "InputField" | "PeriodField" | "LabelField" | "PictureField"
            )
            .then_some(21 + top_level_offset),
            read_only_slot: matches!(
                item_tag,
                "InputField"
                    | "LabelField"
                    | "CheckBoxField"
                    | "PictureField"
                    | "SpreadSheetDocumentField"
                    | "FormattedDocumentField"
                    // Slot 14 reads `1` on the one `PDFDocumentField` of UT
                    // 11.5.27.75 the platform writes `<ReadOnly>true</ReadOnly>`
                    // on and `0` on the other four, which carry no element.
                    | "PDFDocumentField"
                    | "PeriodField"
            )
            .then_some(14 + top_level_offset),
            title_height_slot: matches!(
                item_tag,
                "InputField"
                    | "LabelField"
                    | "CheckBoxField"
                    | "PictureField"
                    | "RadioButtonField"
                    | "PeriodField"
            )
            .then_some(8 + top_level_offset),
            horizontal_align_slot: matches!(
                item_tag,
                "InputField" | "LabelField" | "CheckBoxField" | "PictureField" | "PeriodField"
            )
            .then_some(23 + top_level_offset),
            fixing_in_table_slot: matches!(
                item_tag,
                "InputField"
                    | "PeriodField"
                    | "LabelField"
                    | "CheckBoxField"
                    | "PictureField"
                    | "GeographicalSchemaField"
            )
            .then_some(49 + top_level_offset),
            // `Enabled` is not a property of four favoured field kinds: slot
            // `13 + top_level_offset` carries it on every kind this schema
            // admits. Read on the whole native UT 11.5.27.75 tree the slot is a
            // total function on each of them - `0` on exactly the items that
            // carry `<Enabled>false</Enabled>` and never on one that does not:
            // `RadioButtonField` 6 of 1 386, `SpreadSheetDocumentField` 1 of
            // 222, `HTMLDocumentField` 1 of 178, and no `0` at all on the 68
            // `TextDocumentField`, 41 `FormattedDocumentField`, 7
            // `CalendarField` and 2 `GraphicalSchemaField` items, which is why
            // restricting the slot to four kinds hid three writable items
            // instead of protecting anything.
            enabled_slot: Some(13 + top_level_offset),
            text_color_option_slot: text,
            back_color_option_slot: back,
            border_color_option_slot: border,
            extended_edit_multiple_values_option_slot: (item_tag == "InputField")
                .then_some(FormInputFieldExtendedOptionSlot::ExtendedEditMultipleValues.index()),
            // The `PictureField` option tuple (kind `10`, 24 slots) carries the
            // three picture properties in a fixed run: slot 6 the picture size
            // code, slot 8 the hyperlink flag, slot 9 the unselected-picture
            // caption.  Each is a total function of the native XML over all
            // 1 193 native `PictureField` items - see the accessors below.
            picture_size_option_slot: (item_tag == "PictureField").then_some(6),
            hyperlink_option_slot: (item_tag == "PictureField").then_some(8),
            nonselected_picture_text_option_slot: (item_tag == "PictureField").then_some(9),
            // The text document field keeps its width cap in its own option
            // tuple, not in the extended input-field tuple the shared reader
            // samples: over all 68 `TextDocumentField` records the export
            // walks, member 10 is `1` on the 65 without an `<AutoMaxWidth>`
            // and `0` on exactly the 3 that carry
            // `<AutoMaxWidth>false</AutoMaxWidth>`.
            auto_max_width_option_slot: (item_tag == "TextDocumentField").then_some(10),
            // `EqualItemsWidth` rides member 11 of the check box option tuple:
            // over all 5 954 `CheckBoxField` records with that tuple the member
            // is `2` on the 5 951 without the element and `1`/`0` on exactly
            // the 2 `true` and 1 `false` the platform writes.
            equal_items_width_option_slot: (item_tag == "CheckBoxField").then_some(11),
        })
    }

    pub const fn title_slot(self) -> usize {
        self.title_slot
    }

    pub const fn footer_text_slot(self) -> usize {
        self.footer_text_slot
    }

    /// `Zoomable` flag of the `PictureField` option tuple.  Over all 2 220
    /// `PictureField` option tuples the export walks, the slot holds `1` on
    /// exactly the 6 items the platform writes `<Zoomable>true</Zoomable>` on
    /// and `0` on the other 2 214.
    pub const fn picture_field_zoomable_option_slot(self) -> Option<usize> {
        if self.picture_field_options {
            Some(7)
        } else {
            None
        }
    }

    pub const fn tooltip_slot(self) -> usize {
        10 + self.top_level_offset
    }

    pub fn width(self, options: &[&str]) -> Option<String> {
        self.dimension(options, self.width_option_slot?)
    }

    pub fn height(self, options: &[&str]) -> Option<String> {
        self.dimension(options, self.height_option_slot?)
    }

    pub fn horizontal_stretch(self, options: &[&str]) -> Option<bool> {
        (options.get(self.horizontal_stretch_option_slot?)?.trim() == "0").then_some(false)
    }

    pub fn auto_max_width(self, options: &[&str]) -> Option<bool> {
        (options.get(self.auto_max_width_option_slot?)?.trim() == "0").then_some(false)
    }

    pub fn equal_items_width(self, options: &[&str]) -> Option<bool> {
        match options.get(self.equal_items_width_option_slot?)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn vertical_stretch(self, options: &[&str]) -> Option<bool> {
        (options.get(self.vertical_stretch_option_slot?)?.trim() == "0").then_some(false)
    }

    pub fn show_in_header(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.show_in_header_slot?)?.trim() == "0").then_some(false)
    }

    pub fn auto_cell_height(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.auto_cell_height_slot?)?.trim() == "1").then_some(true)
    }

    /// Picture-size code slot of the owning field's option tuple.
    ///
    /// Read on all 1 193 native `PictureField` items the slot takes six values,
    /// each mapping to exactly one native spelling and never to two: `0` with no
    /// `<PictureSize>` at all (1 055), `2` -> `Proportionally` (101), `4` ->
    /// `AutoSize` (29), `7` -> `ByFontSize` (5), `6` -> `AutoSizeIgnoreScale`
    /// (2) and `1` -> `Stretch` (1).
    pub const fn picture_size_option_slot(self) -> Option<usize> {
        self.picture_size_option_slot
    }

    /// `Hyperlink` flag slot of the owning field's option tuple: `1` on exactly
    /// the 51 native `PictureField` items that carry
    /// `<Hyperlink>true</Hyperlink>` and `0` on the other 1 142.
    pub fn hyperlink(self, options: &[&str]) -> Option<bool> {
        match options.get(self.hyperlink_option_slot?)?.trim() {
            "1" => Some(true),
            _ => None,
        }
    }

    /// `NonselectedPictureText` slot of the owning field's option tuple: the
    /// empty localised-string record `{1,0}` on exactly the 1 166 native
    /// `PictureField` items without the property and a populated record on the
    /// other 27.
    pub const fn nonselected_picture_text_option_slot(self) -> Option<usize> {
        self.nonselected_picture_text_option_slot
    }

    pub fn cell_hyperlink(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.cell_hyperlink_slot?)?.trim() {
            "1" => Some(true),
            "0" => None,
            _ => None,
        }
    }

    pub const fn cell_hyperlink_slot(self) -> Option<usize> {
        self.cell_hyperlink_slot
    }

    pub fn show_in_footer(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.show_in_footer_slot?)?.trim() {
            "0" => Some(false),
            "1" => None,
            _ => None,
        }
    }

    pub const fn show_in_footer_slot(self) -> Option<usize> {
        self.show_in_footer_slot
    }

    pub fn read_only(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.read_only_slot?)?.trim() == "1").then_some(true)
    }

    pub fn title_height(self, fields: &[&str]) -> Option<String> {
        self.dimension(fields, self.title_height_slot?)
    }

    pub fn horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(self.horizontal_align_slot?)?.trim() {
            "0" => Some("Left"),
            "1" => Some("Center"),
            "2" => Some("Right"),
            "3" => None,
            _ => None,
        }
    }

    pub const fn fixing_in_table_slot(self) -> Option<usize> {
        self.fixing_in_table_slot
    }

    pub fn fixing_in_table(self, fields: &[&str]) -> Option<FormFixingInTable> {
        FormFixingInTable::from_field_raw_value(fields.get(self.fixing_in_table_slot?)?)
    }

    pub const fn vertical_align_slot(self) -> usize {
        27 + self.top_level_offset
    }

    pub fn vertical_align(self, fields: &[&str]) -> Option<FormFieldVerticalAlign> {
        FormFieldVerticalAlign::from_raw_value(fields.get(self.vertical_align_slot())?)
    }

    pub const fn group_horizontal_align_slot(self) -> usize {
        53 + self.top_level_offset
    }

    pub fn group_horizontal_align(self, fields: &[&str]) -> Option<FormFieldGroupHorizontalAlign> {
        FormFieldGroupHorizontalAlign::from_raw_value(
            fields.get(self.group_horizontal_align_slot())?,
        )
    }

    pub const fn group_vertical_align_slot(self) -> usize {
        54 + self.top_level_offset
    }

    pub fn group_vertical_align(self, fields: &[&str]) -> Option<FormFieldVerticalAlign> {
        FormFieldVerticalAlign::from_raw_value(fields.get(self.group_vertical_align_slot())?)
    }

    pub fn enabled(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.enabled_slot?)?.trim() == "0").then_some(false)
    }

    pub const fn warning_on_edit_representation_slot(self) -> usize {
        17 + self.top_level_offset
    }

    pub fn warning_on_edit_representation(
        self,
        fields: &[&str],
    ) -> Option<FormWarningOnEditRepresentation> {
        match fields
            .get(self.warning_on_edit_representation_slot())?
            .trim()
        {
            "0" => Some(FormWarningOnEditRepresentation::Show),
            "1" => Some(FormWarningOnEditRepresentation::DontShow),
            _ => None,
        }
    }

    pub const fn warning_on_edit_slot(self) -> usize {
        18 + self.top_level_offset
    }

    /// Slot `25 + top_level_offset` is the footer alignment of *every* field
    /// kind this schema admits, and it carries all three written codes, not
    /// only `Left`.
    ///
    /// Read over the whole native UT 11.5.27.75 tree -- 59 121 items across the
    /// eleven admitted kinds -- the slot is a total function of the platform's
    /// `<FooterHorizontalAlign>`: `0` on the 241 items that say `Left`, `1` on
    /// the 5 that say `Center`, `2` on the 14 that say `Right`, and `3` on all
    /// 58 861 that carry no element at all. No code maps to two answers and no
    /// kind disagrees with another: `InputField` 143/0/9, `LabelField` 71/2/0,
    /// `PictureField` 9/3/5, `CheckBoxField` 15/0/0, `RadioButtonField` 1/0/0
    /// and `SpreadSheetDocumentField` 2/0/0 written, with `CalendarField`,
    /// `TextDocumentField`, `FormattedDocumentField`, `GraphicalSchemaField`
    /// and `HTMLDocumentField` reading `3` throughout and writing nothing.
    /// Reading only code `0` is what hid the nineteen `Center`/`Right` items.
    pub fn footer_horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(25 + self.top_level_offset)?.trim() {
            "0" => Some("Left"),
            "1" => Some("Center"),
            "2" => Some("Right"),
            _ => None,
        }
    }

    pub fn skip_on_input(self, fields: &[&str]) -> Option<bool> {
        match fields.get(15 + self.top_level_offset)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn picture_field_file_drag_mode(self, options: &[&str]) -> Option<&'static str> {
        (options.get(22)?.trim() == "0").then_some("AsFile")
    }

    pub fn extended_edit_multiple_values(self, options: &[&str]) -> Option<bool> {
        match options
            .get(self.extended_edit_multiple_values_option_slot?)?
            .trim()
        {
            "1" => Some(true),
            "0" => None,
            _ => None,
        }
    }

    pub fn spreadsheet_document_properties(
        self,
        fields: &[&str],
        options: &[&str],
    ) -> Option<FormSpreadsheetDocumentFieldProperties> {
        self.spreadsheet_document_options
            .then(|| {
                FormSpreadsheetDocumentFieldProperties::from_raw_layout(
                    fields,
                    options,
                    self.top_level_offset,
                )
            })
            .flatten()
    }

    /// The member of the field's option tuple a slot names, or `None` when the
    /// tuple does not carry it.
    ///
    /// A tuple normalized up from a short revision holds
    /// [`FORM_ABSENT_MEMBER`] in every member that revision does not carry.
    /// That is an absence, not a value: a reader that got the placeholder
    /// through would report the property malformed rather than missing, and a
    /// malformed choice-parameter member is a hard writer refusal.
    pub fn input_field_option<'a>(
        self,
        options: &'a [&'a str],
        slot: FormInputFieldExtendedOptionSlot,
    ) -> Option<&'a str> {
        self.input_field_options
            .then(|| options.get(slot.index()).copied())
            .flatten()
            .filter(|member| *member != FORM_ABSENT_MEMBER)
    }

    pub fn choice_button_picture(self, value: &[&str]) -> Option<FormPictureValueSchema> {
        self.input_field_options.then_some(())?;
        let picture = FormPictureValueSchema::from_raw_layout(value)?;
        matches!(
            picture.kind(),
            FormPictureValueKind::Empty
                | FormPictureValueKind::Reference
                | FormPictureValueKind::Embedded
        )
        .then_some(picture)
    }

    pub const fn text_color_option_slot(self) -> Option<usize> {
        self.text_color_option_slot
    }

    pub const fn back_color_option_slot(self) -> Option<usize> {
        self.back_color_option_slot
    }

    pub const fn border_color_option_slot(self) -> Option<usize> {
        self.border_color_option_slot
    }

    fn dimension(self, options: &[&str], slot: usize) -> Option<String> {
        let value = options.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormButtonColorSchema {
    top_level_offset: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormButtonCommonSchema {
    top_level_offset: usize,
}

impl FormButtonCommonSchema {
    pub const XML_TAG: &'static str = "Button";
    // The range writer updates only the coarse type and the fine location.
    // A long button can have a prefix before these five scalar slots.
    pub const COARSE_TYPE_SLOT: usize = FORM_SHORT_BUTTON_TYPE_SLOT;
    pub const REPRESENTATION_SLOT: usize = 10;
    pub const DEFAULT_BUTTON_SLOT: usize = 11;
    pub const SKIP_ON_INPUT_SLOT: usize = 29;
    pub const FINE_LOCATION_SLOT: usize = 49;

    pub fn is_item_tag(tag: &str) -> bool {
        tag == "Button"
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
    ) -> Option<Self> {
        match (wrapper, field_count, item_tag, top_level_offset) {
            ("31", 52, "Button", 0) | ("31", 53, "Button", 1) => Some(Self { top_level_offset }),
            _ => None,
        }
    }

    pub fn enabled(self, fields: &[&str]) -> Option<bool> {
        (fields.get(7 + self.top_level_offset)?.trim() == "0").then_some(false)
    }

    /// The bound slot a command button spells its command's parameter source
    /// in.
    ///
    /// The 53-member layout is the 52-member one with the conditional-appearance
    /// prefix inserted ahead of the name, which is what `top_level_offset`
    /// carries for `enabled`, `check`, `font`, `parameter`, the geometry pair
    /// and both stretch flags on this very schema. The slot used to be spelled
    /// for the unprefixed layout alone and answered nothing for the prefixed
    /// one, so a prefixed command button was written with no `<DataPath>` at
    /// all. ERP УХ 3.2.12.6
    /// `Catalogs/ГруппыВНАМСФО/Forms/ФормаЭлемента` button
    /// `ФормаОтчетДвиженияВНАДвиженияВНАМСФО` spells its name at member 6 and
    /// the chain `{2,{1},{-8}}` at member 10, one behind each of the
    /// unprefixed positions, and the platform writes
    /// `<DataPath>Объект.Ref</DataPath>` for it.
    pub const fn data_path_slot(self) -> Option<usize> {
        Some(9 + self.top_level_offset)
    }

    /// The metadata object a command button passes to its command.
    ///
    /// Slot `33 + top_level_offset` is a total function of the platform's
    /// `<Parameter>` over all 27 776 native `Button` items of UT 11.5.27.75:
    /// it holds the single member `"U"` on the 27 766 that carry no element,
    /// and the typed value `{"#", <type>, <value>}` on exactly the ten that do,
    /// the type being the metadata-object-reference type on all ten and the
    /// value dereferencing to the reference the platform writes, character for
    /// character. The property had no reader at all, so the writer had nothing
    /// to emit.
    pub const fn parameter_slot(self) -> usize {
        33 + self.top_level_offset
    }

    /// The check-mark state a command-bar button shows next to its title.
    ///
    /// Slot `24 + top_level_offset` is a total function of the platform's
    /// `<Check>` over all 27 779 native `Button` items of UT 11.5.27.75: it
    /// holds `1` on exactly the 47 items that carry `<Check>true</Check>` and
    /// `0` on every other item of the 52-slot layout, with no item holding `1`
    /// and no element, and none holding the element without the `1`. The
    /// 53-slot layout shifts the whole record one slot behind its
    /// conditional-appearance prefix, which is what `top_level_offset` already
    /// carries for every other member of this schema.
    ///
    /// The property had no reader at all, so the writer had nothing to emit.
    pub fn check(self, fields: &[&str]) -> Option<bool> {
        (fields.get(24 + self.top_level_offset)?.trim() == "1").then_some(true)
    }

    pub fn height(self, fields: &[&str]) -> Option<String> {
        self.non_zero_dimension(fields, 17)
    }

    pub fn title_height(self, fields: &[&str]) -> Option<String> {
        self.non_zero_dimension(fields, 18)
    }

    pub fn font<'a>(self, fields: &'a [&'a str]) -> Option<&'a str> {
        let value = fields.get(22 + self.top_level_offset)?.trim();
        (value != "{7,3,0,1,100}").then_some(value)
    }

    pub fn horizontal_stretch(self, fields: &[&str]) -> Option<bool> {
        (fields.get(39 + self.top_level_offset)?.trim() == "1").then_some(true)
    }

    pub fn vertical_stretch(self, fields: &[&str]) -> Option<bool> {
        (fields.get(40 + self.top_level_offset)?.trim() == "1").then_some(true)
    }

    pub fn group_vertical_align(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(42 + self.top_level_offset)?.trim() {
            "0" => Some("Top"),
            "1" => Some("Center"),
            "2" => Some("Bottom"),
            "3" => None,
            _ => None,
        }
    }

    fn non_zero_dimension(self, fields: &[&str], slot: usize) -> Option<String> {
        let value = fields.get(slot + self.top_level_offset)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }
}

impl FormButtonColorSchema {
    /// XML 2.21 omits the automatic background on this stored button layout.
    pub fn omits_automatic_background_in_2_21(item_tag: &str, revision: &str) -> bool {
        (item_tag, revision) == ("Button", "34")
    }

    /// The three colour members of a `Button`, in both of its record shapes.
    ///
    /// The 53-member record is the 52-member one with the
    /// conditional-appearance prefix ahead of the name; the schema used to
    /// admit only the unprefixed shape, so a prefixed button lost `<BackColor>`,
    /// `<TextColor>` and `<BorderColor>` outright rather than reading them one
    /// slot later.
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
    ) -> Option<Self> {
        match (wrapper, field_count, item_tag, top_level_offset) {
            ("31", 52, "Button", 0) | ("31", 53, "Button", 1) => Some(Self { top_level_offset }),
            _ => None,
        }
    }

    pub const fn back_color_slot(self) -> usize {
        19 + self.top_level_offset
    }

    pub const fn text_color_slot(self) -> usize {
        20 + self.top_level_offset
    }

    pub const fn border_color_slot(self) -> usize {
        21 + self.top_level_offset
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormButtonShapeRepresentationSchema {
    slot: usize,
}

impl FormButtonShapeRepresentationSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
    ) -> Option<Self> {
        match (wrapper, field_count, item_tag, top_level_offset) {
            // Same prefixed/unprefixed pair as every other member of a
            // `Button`: the 53-member record carries the conditional-appearance
            // prefix ahead of the name and shifts the whole tail one slot.
            ("31", 52, "Button", 0) | ("31", 53, "Button", 1) => Some(Self {
                slot: 45 + top_level_offset,
            }),
            _ => None,
        }
    }

    pub fn shape_representation(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(self.slot)?.trim() {
            "1" => Some("Always"),
            "2" => Some("WhenActive"),
            "3" => Some("None"),
            _ => None,
        }
    }
}

/// `Shape` and `PictureLocation` of a `Button`, the two neighbours of the
/// shape-representation code in the same fixed tail.
///
/// UT 11.5.27.75, all 27 774 traced `Button` items (field counts 52 and 53):
/// reverse offset 8 is `0` on the 27 746 buttons without a `<Shape>` and `1`/`2`
/// on the 8 that say `Usual` and the 20 that say `Oval`; reverse offset 5 is `0`
/// on the 27 745 without a `<PictureLocation>` and `1`/`2` on the 17 that say
/// `Left` and the 12 that say `Right`.  Neither code ever maps to two different
/// platform answers, and no other code occurs.  The properties were read
/// nowhere before, so the writer had nothing to emit.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormButtonShapeSchema;

impl FormButtonShapeSchema {
    const SHAPE_REVERSE_OFFSET: usize = 8;
    const PICTURE_LOCATION_REVERSE_OFFSET: usize = 5;

    pub fn from_raw_layout(wrapper: &str, field_count: usize, item_tag: &str) -> Option<Self> {
        (wrapper == "31" && matches!(field_count, 52 | 53) && item_tag == "Button").then_some(Self)
    }

    pub fn shape(self, fields: &[&str]) -> Option<&'static str> {
        let slot = fields.len().checked_sub(Self::SHAPE_REVERSE_OFFSET)?;
        match fields.get(slot)?.trim() {
            "1" => Some("Usual"),
            "2" => Some("Oval"),
            _ => None,
        }
    }

    pub fn picture_location(self, fields: &[&str]) -> Option<&'static str> {
        let slot = fields
            .len()
            .checked_sub(Self::PICTURE_LOCATION_REVERSE_OFFSET)?;
        match fields.get(slot)?.trim() {
            "1" => Some("Left"),
            "2" => Some("Right"),
            // 8.5.1.1150 BSP `DataProcessors/ПомощникСозданияОбменаДанными/
            // Forms/НастройкаСинхронизации` `ОтобразитьПодсказку`: the one
            // button of the corpus that stores `3` writes `Top`.
            "3" => Some("Top"),
            _ => None,
        }
    }
}

/// Geometry and alignment of a `SearchStringAddition`.
///
/// The addition is a fixed 24-member `5`-wrapped record whose own option tuple
/// sits in slot 13 and always has 11 members.  UT 11.5.27.75, all 4 772 traced
/// `SearchStringAddition` items, every position below a total function of the
/// platform answer with no code mapping to two answers:
///
///   * option member 1 is `0` on the 4 755 additions without a `<Width>` and
///     the written width itself on all 17 that carry one;
///   * option member 2 is `2` on the 4 753 without a `<HorizontalStretch>` and
///     `0`/`1` on the 15 that say `false` and the 4 that say `true`;
///   * option member 8 is `1` on the 4 757 without an `<AutoMaxWidth>` and `0`
///     on all 15 that say `false`;
///   * option member 9 is `0` on the 4 765 without a `<MaxWidth>` and the
///     written width on all 7 that carry one;
///   * top-level slot 21 is `3` on the 4 765 without a
///     `<GroupHorizontalAlign>` and `0`/`2` on the 1 that says `Left` and the 6
///     that say `Right`;
///   * top-level slot 11 is `0` on the 4 766 without a
///     `<ToolTipRepresentation>` and `1`/`3` on the 3 that say `None` and the 3
///     that say `Button`.
///
/// None of the six had a reader, so the writer had nothing to emit.
///
/// The three addition kinds share the record but **not** the option tuple.
/// Census of the dumped layouts of all eight stand corpora: every
/// `SearchStringAddition` and `SearchControlAddition` carries an 11-member
/// tuple and every `ViewStatusAddition` a 16-member one, one shape each and no
/// exception, and the two 11-member shapes are not the same tuple -- the search
/// string spends member 2 on `HorizontalStretch` where the search control
/// already holds the first of its three colours, and the search control ends
/// with a member the search string does not have. Only the coordinates
/// measured against the platform's own elements are claimed here; the rest stay
/// `None`, so a property this pass has not measured is absent rather than
/// invented.
///
/// What the other two kinds write at all, over that whole corpus: 3
/// `SearchControlAddition` carry `<AutoMaxWidth>` and 1 a
/// `<ToolTipRepresentation>`; 3 `ViewStatusAddition` carry `<AutoMaxWidth>`
/// (read by `parse_form_view_status_addition_auto_max_width`, from its own
/// member 13) and 4 a `<ToolTipRepresentation>` (read from the top-level slot
/// by `list_addition_tooltip_representation`). Neither kind carries `<Width>`,
/// `<MaxWidth>`, `<HorizontalStretch>` or `<GroupHorizontalAlign>` anywhere in
/// the corpus, so the one coordinate this schema adds for them is the search
/// control's `AutoMaxWidth`: option member 7 is `1` on all 19 496 search
/// controls without the element and `0` on all 6 records that carry
/// `<AutoMaxWidth>false</AutoMaxWidth>`, across all eight corpora, with no
/// counter-example.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormSearchStringAdditionSchema {
    width_option_slot: Option<usize>,
    horizontal_stretch_option_slot: Option<usize>,
    auto_max_width_option_slot: Option<usize>,
    max_width_option_slot: Option<usize>,
    group_horizontal_align_slot: Option<usize>,
    tooltip_representation_slot: Option<usize>,
}

impl FormSearchStringAdditionSchema {
    pub const MENU_SLOT: usize = 15;
    pub const TIP_SLOT: usize = 17;
    pub const EMPTY_MODERN_TAIL: &'static str = "\"\"";
    pub const SOURCE_SLOT: usize = 19;
    pub const OPTIONS_SLOT: usize = 13;
    const FIELD_COUNT: usize = 24;
    const TOOLTIP_REPRESENTATION_SLOT: usize = 11;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        options: &[&str],
    ) -> Option<Self> {
        if wrapper != "5" || field_count != Self::FIELD_COUNT {
            return None;
        }
        match (item_tag, options.len()) {
            ("SearchStringAddition", 11) => Some(Self {
                width_option_slot: Some(1),
                horizontal_stretch_option_slot: Some(2),
                auto_max_width_option_slot: Some(8),
                max_width_option_slot: Some(9),
                group_horizontal_align_slot: Some(21),
                tooltip_representation_slot: Some(Self::TOOLTIP_REPRESENTATION_SLOT),
            }),
            // The search control's own tuple is 11 members like the search
            // string's but is *not* the same tuple: slot 1 holds `Width`
            // (measured on native 8.3.27.2214) and slot 7 holds
            // `AutoMaxWidth`, while member 2 begins its three colours where
            // the search string holds `HorizontalStretch`. Its
            // `ToolTipRepresentation` is answered from the top-level slot by
            // `list_addition_tooltip_representation`, which covers this kind
            // and its view-status sibling, so it stays unclaimed here rather
            // than being read a second way.
            ("SearchControlAddition", 11) => Some(Self {
                width_option_slot: Some(1),
                horizontal_stretch_option_slot: None,
                auto_max_width_option_slot: Some(7),
                max_width_option_slot: None,
                group_horizontal_align_slot: None,
                tooltip_representation_slot: None,
            }),
            _ => None,
        }
    }

    fn dimension(self, options: &[&str], slot: usize) -> Option<String> {
        let value = options.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    pub fn width(self, options: &[&str]) -> Option<String> {
        self.dimension(options, self.width_option_slot?)
    }

    pub fn max_width(self, options: &[&str]) -> Option<String> {
        self.dimension(options, self.max_width_option_slot?)
    }

    pub fn horizontal_stretch(self, options: &[&str]) -> Option<bool> {
        match options
            .get(self.horizontal_stretch_option_slot?)
            .map(|field| field.trim())
        {
            Some("0") => Some(false),
            Some("1") => Some(true),
            _ => None,
        }
    }

    pub fn auto_max_width(self, options: &[&str]) -> Option<bool> {
        (options
            .get(self.auto_max_width_option_slot?)
            .map(|field| field.trim())
            == Some("0"))
        .then_some(false)
    }

    pub fn group_horizontal_align(self, fields: &[&str]) -> Option<FormFieldGroupHorizontalAlign> {
        FormFieldGroupHorizontalAlign::from_raw_value(
            fields.get(self.group_horizontal_align_slot?)?.trim(),
        )
    }

    pub fn tooltip_representation(self, fields: &[&str]) -> Option<&'static str> {
        decode_form_tooltip_representation(fields.get(self.tooltip_representation_slot?)?.trim())
    }

    pub fn properties(
        self,
        fields: &[&str],
        options: &[&str],
    ) -> FormSearchStringAdditionProperties {
        FormSearchStringAdditionProperties {
            width: self.width(options),
            max_width: self.max_width(options),
            horizontal_stretch: self.horizontal_stretch(options),
            auto_max_width: self.auto_max_width(options),
            group_horizontal_align: self
                .group_horizontal_align(fields)
                .map(FormFieldGroupHorizontalAlign::xml_value),
            tooltip_representation: self.tooltip_representation(fields),
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormSearchStringAdditionProperties {
    pub width: Option<String>,
    pub max_width: Option<String>,
    pub horizontal_stretch: Option<bool>,
    pub auto_max_width: Option<bool>,
    pub group_horizontal_align: Option<&'static str>,
    pub tooltip_representation: Option<&'static str>,
}

/// `ShapeRepresentation` of a `Popup`.
///
/// The code lives in member 6 of the popup's own nine-member option tuple, not
/// in a top-level slot; the property had no reader at all, so all 89 native
/// occurrences were lost.  UT 11.5.27.75, all 3 911 traced `Popup` items:
/// member 6 is `0` on the 3 822 popups that carry nothing, `2` on the 3 that
/// say `WhenActive` and `3` on the 86 that say `None`, with no code mapping to
/// two answers -- the same table `Button` uses for the property.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormPopupShapeRepresentationSchema;

impl FormPopupShapeRepresentationSchema {
    pub const OPTIONS_SLOT: usize = 20;
    const OPTION_COUNT: usize = 9;
    const SHAPE_REPRESENTATION_OPTION_SLOT: usize = 6;

    pub fn from_raw_layout(wrapper: &str, item_tag: &str, options: &[&str]) -> Option<Self> {
        (wrapper == "22"
            && item_tag == "Popup"
            && options.len() == Self::OPTION_COUNT
            && options.first().map(|field| field.trim()) == Some("7"))
        .then_some(Self)
    }

    pub fn shape_representation(self, options: &[&str]) -> Option<&'static str> {
        match options
            .get(Self::SHAPE_REPRESENTATION_OPTION_SLOT)
            .map(|field| field.trim())
        {
            Some("1") => Some("Always"),
            Some("2") => Some("WhenActive"),
            Some("3") => Some("None"),
            _ => None,
        }
    }
}

impl FormCheckBoxFieldSchema {
    const SHOW_IN_FOOTER_SLOT: usize = 21;
    const GROUP_HORIZONTAL_ALIGN_SLOT: usize = 53;
    const GROUP_VERTICAL_ALIGN_SLOT: usize = 54;
    const THREE_STATE_OPTION_SLOT: usize = 1;
    /// `EditFormat` slot of the 13-member `11`-discriminated option tuple.
    ///
    /// The check box spells its two captions the same way an input field spells
    /// a picture format, as an ordinary localized-string tuple. Over all 6 286
    /// `CheckBoxField` option tuples of the native UT 11.5.27.75 form bodies the
    /// slot holds the empty tuple `{1,0}` on 6 222, none of whose items carries
    /// an `<EditFormat>`, and a non-empty tuple on exactly the 64 items the
    /// platform writes one on, with the decoded text equal to the platform's own
    /// `<v8:content>` on every one of them.
    const EDIT_FORMAT_OPTION_SLOT: usize = 5;
    /// All 20 386 observed check boxes place `ItemTitleHeight` in member 8:
    /// zero on the 20 385 absent values and `1` on the single written value.
    const ITEM_TITLE_HEIGHT_OPTION_SLOT: usize = 8;
    /// `ItemHeight` of the 13-member revision-`11` tuple. Across all native
    /// stand check boxes member 10 is zero except on one item, where it is `1`;
    /// that is also the sole CheckBoxField carrying
    /// `<ItemHeight>1</ItemHeight>`. The short revision does not expose this
    /// coordinate and remains unread.
    const ITEM_HEIGHT_OPTION_SLOT: usize = 10;

    pub fn top_level_offset_for_raw_layout(wrapper: &str, field_count: usize) -> Option<usize> {
        match (wrapper, field_count) {
            ("37", 59) => Some(0),
            ("37", 60) => Some(1),
            // A `Table`'s own implicit `CheckBoxField` column (wrapper `35`,
            // see `form_child_item_tag`) reaches this schema with its own
            // conditional `UserVisible`-common prefix already stripped by
            // the caller (`parse_form_child_item_with_metadata_owners`'s
            // `wrapper35_prefix_slot` normalization), unlike wrapper `37`
            // whose own shift this schema still has to read itself. ERP УХ
            // MDM_Management's `InformationRegisters/СоответствиеЗаявокНаИзменениеНСИ/Forms/ФормаСписка`
            // carries its `ОбменВыполнен` `CheckBoxField` at 57 members
            // after that normalization, with the name already unshifted at
            // slot 6 exactly like wrapper `37`'s own offset-`0` shape --
            // hence offset `0` here too, not a new value.
            ("35", 57) => Some(0),
            _ => None,
        }
    }

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        let top_level_offset = Self::top_level_offset_for_raw_layout(wrapper, field_count)?;
        if direct_discriminator != Some("3") {
            return None;
        }
        // The option block declares its own revision in its leading member, and
        // that revision names which slot holds `CheckBoxType`.
        //
        // Revision `11` at 13 members is the block every corpus writes under
        // form-body container revision `4`, and slot 12 is its code.  ERP УХ
        // 3.2.12.6's container-revision-`3` form bodies write revision `10` at
        // 12 members instead -- one member shorter, the leading member one
        // lower, `len - lead` the same 2 -- and the missing member is the last
        // one: over the whole block the two revisions agree member for member
        // on slots 0..11, both in kind and in value distribution, and `11` adds
        // slot 12 on the end.
        //
        // The code revision `10` reads is slot 4, the three-valued predecessor
        // `11` still mirrors.  On all 887 revision-`11` blocks of the БСП base
        // tree, slot 4 equals slot 12 wherever slot 12 is `0`/`1`/`2` and reads
        // `0` on the eight where slot 12 is `3` -- `Switcher`, the ordinal
        // revision `11` added.  On all 18 revision-`10` blocks the stand
        // carries, the platform's own `<CheckBoxType>` is `Auto` on the sixteen
        // whose slot 4 is `0`, `CheckBox` on the one that reads `1` and
        // `Tumbler` on the one that reads `2`, with no counter-example.  Slot 4
        // is not read under revision `11`, where slot 12 is authoritative and
        // already proven byte-for-byte across the corpus.
        let check_box_type_option_slot =
            match (options.first().map(|field| field.trim()), options.len()) {
                (Some("11"), 13) => 12,
                (Some("10"), 12) => 4,
                _ => return None,
            };
        Some(Self {
            top_level_offset,
            check_box_type_option_slot,
        })
    }

    pub const fn options_slot(self) -> usize {
        39 + self.top_level_offset
    }

    pub const fn edit_format_option_slot(self) -> usize {
        Self::EDIT_FORMAT_OPTION_SLOT
    }

    pub fn item_title_height(self, options: &[&str]) -> Option<String> {
        let value = options.get(Self::ITEM_TITLE_HEIGHT_OPTION_SLOT)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    pub fn item_height(self, options: &[&str]) -> Option<String> {
        if options.first().map(|field| field.trim()) != Some("11") || options.len() != 13 {
            return None;
        }
        let value = options.get(Self::ITEM_HEIGHT_OPTION_SLOT)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    pub const fn tooltip_slot(self) -> usize {
        10 + self.top_level_offset
    }

    pub fn horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        match fields
            .get(23 + self.top_level_offset)
            .map(|field| field.trim())?
        {
            "0" => Some("Left"),
            "1" => Some("Center"),
            "3" => None,
            _ => None,
        }
    }

    pub fn show_in_footer(self, fields: &[&str]) -> Option<bool> {
        match fields
            .get(Self::SHOW_IN_FOOTER_SLOT + self.top_level_offset)?
            .trim()
        {
            "0" => Some(false),
            "1" => None,
            _ => None,
        }
    }

    // 6 210 traced check boxes: both slots are total functions under the shared
    // alignment tables (47 and 22 present).  The transcribed pair had omitted
    // `Center` from the horizontal table and `Bottom` from the vertical one,
    // which dropped 4 of the 22.
    pub fn group_horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        form_group_horizontal_align_xml(
            fields.get(Self::GROUP_HORIZONTAL_ALIGN_SLOT + self.top_level_offset)?,
        )
    }

    pub fn group_vertical_align(self, fields: &[&str]) -> Option<&'static str> {
        form_group_vertical_align_xml(
            fields.get(Self::GROUP_VERTICAL_ALIGN_SLOT + self.top_level_offset)?,
        )
    }

    pub fn check_box_type(self, options: &[&str]) -> Option<&'static str> {
        match (
            options.get(1).map(|field| field.trim()),
            options
                .get(self.check_box_type_option_slot)
                .map(|field| field.trim()),
        ) {
            (Some("1"), Some("0")) => None,
            (Some("0"), Some("0")) => Some("Auto"),
            (Some("0"), Some("1")) => Some("CheckBox"),
            (Some("0"), Some("2")) => Some("Tumbler"),
            (Some("0"), Some("3")) => Some("Switcher"),
            _ => None,
        }
    }

    pub fn three_state(self, options: &[&str]) -> Option<bool> {
        match options
            .get(Self::THREE_STATE_OPTION_SLOT)
            .map(|field| field.trim())?
        {
            "1" => Some(true),
            "0" => None,
            _ => None,
        }
    }

    pub const fn three_state_option_slot(self) -> usize {
        Self::THREE_STATE_OPTION_SLOT
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormChildItemUserVisibleSchema;

impl FormChildItemUserVisibleSchema {
    /// Validates the conditional-`UserVisible` prefix shape and returns the
    /// value it actually carries.
    ///
    /// The census that named this slot only ever saw `Some(false)` -- the
    /// non-default state the platform writes
    /// `<UserVisible><xr:Common>false</xr:Common></UserVisible>` for -- on
    /// `Button` and `PictureField`. ERP UH MDM_Management's `LabelField` and
    /// `InputField` items carry the identical marker-and-tuple pair at the
    /// identical slots of the same wrapper-`37` layout, at the same
    /// evidenced field count and offset, but at the *default* value `true`,
    /// which the platform writes no `<UserVisible>` element for at all. The
    /// shape is the same envelope regardless of which field kind wraps it or
    /// which of the two values it holds, so both are read through here
    /// instead of only the one value the original two tags happened to show,
    /// and the caller gets the value itself rather than a presence marker.
    ///
    /// The payload is whatever the caller read out of the prefix tuple, not a
    /// bare flag: the envelope is the platform's rights tuple
    /// `{0,{0,{"B",<common>},<n>,<role uuid>,{"B",<value>},…}}`, whose
    /// declared member `<n>` may name roles that override the common answer.
    /// This function validates the record shape that puts a tuple at that
    /// slot and passes the caller's reading of it straight through.
    ///
    /// Public native formatted-document visibility cases carry the same
    /// 60-member wrapper-37 prefix in root and nested fields, with both
    /// common true (omitted XML) and false (an explicit rights element).
    pub fn from_raw_layout<T>(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        top_level_offset: usize,
        conditional_marker: Option<&str>,
        user_visible: Option<T>,
    ) -> Option<T> {
        match (
            wrapper,
            field_count,
            item_tag,
            top_level_offset,
            conditional_marker,
        ) {
            ("31", 53, "Button", 1, Some("1")) => user_visible,
            ("37", 60, tag, 1, Some("1")) if FormFieldSchema::has_common_header(tag) => {
                user_visible
            }
            ("37", 61, "PDFDocumentField" | "GanttChartField", 1, Some("1")) => user_visible,
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormChildItemVisibleSchema {
    slot: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormConditionalGroupSchema {
    prefix_slot: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormConditionalTableSchema {
    prefix_slot: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormCommandInterfaceContainerOwner {
    CommandBar,
    NavigationPanel,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCommandInterfaceContainerSchema {
    owner: FormCommandInterfaceContainerOwner,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCommandInterfaceItemSchema;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCommandInterfaceVisibilitySchema {
    role_count: usize,
}

impl FormCommandInterfaceContainerSchema {
    pub fn from_raw_layout(
        trailing_slot: usize,
        wrapper: &str,
        field_count: usize,
        declared_item_count: usize,
        typed_item_count: usize,
    ) -> Option<Self> {
        let owner = match trailing_slot {
            3 => FormCommandInterfaceContainerOwner::NavigationPanel,
            4 => FormCommandInterfaceContainerOwner::CommandBar,
            _ => return None,
        };
        (wrapper == "0"
            && declared_item_count > 0
            && field_count == declared_item_count.checked_add(2)?
            && typed_item_count == declared_item_count)
            .then_some(Self { owner })
    }

    pub const fn owner(self) -> FormCommandInterfaceContainerOwner {
        self.owner
    }
}

impl FormCommandInterfaceItemSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_type: &str,
        default_visible: &str,
    ) -> Option<Self> {
        (wrapper == "3"
            && field_count == 9
            && matches!(item_type, "0" | "1")
            && matches!(default_visible, "0" | "1"))
        .then_some(Self)
    }
}

impl FormCommandInterfaceVisibilitySchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        scope_wrapper: &str,
        scope_field_count: usize,
        role_count: usize,
        typed_role_count: usize,
    ) -> Option<Self> {
        let expected_scope_fields = role_count.checked_mul(2)?.checked_add(3)?;
        (wrapper == "0"
            && field_count == 2
            && scope_wrapper == "0"
            && scope_field_count == expected_scope_fields
            && typed_role_count == role_count)
            .then_some(Self { role_count })
    }

    pub const fn role_count(self) -> usize {
        self.role_count
    }
}

impl FormConditionalGroupSchema {
    pub const DISCRIMINATOR_SLOT: usize = 5;
    pub const SHIFTED_NAME_SLOT: usize = 7;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        user_visible_common: Option<bool>,
        shifted_discriminator: Option<&str>,
    ) -> Option<Self> {
        match (
            wrapper,
            field_count,
            user_visible_common,
            shifted_discriminator,
        ) {
            // `Page` (discriminator `4`) carries the same conditional
            // `UserVisible` prefix as the other grouping controls.  UT
            // 11.5.27.75: of the wrapper-`22` items the reader used to drop
            // whole, all 23 carry the prefix tuple `{0,{0,{"B",0},0}}` in slot
            // 5 and discriminator `4` behind it, at field counts 33, 35 and 37
            // -- the same `31 + 2k` progression the accepted discriminators
            // run on.  Each of the 23 is a `Page` the platform writes with
            // `<UserVisible><xr:Common>false</xr:Common></UserVisible>`, so the
            // whole page and its subtree were being lost to the discriminator
            // whitelist alone.
            //
            // `Some(true)` -- the default state the platform writes no
            // `<UserVisible>` for -- belongs here too, the same way it
            // already does for the `8`/`9` arm below: ERP УХ
            // MDM_Management's `Catalogs/ВнешниеИнформационныеБазы/Forms/ФормаЭлемента`
            // carries four root `UsualGroup` items (discriminator `5`,
            // field counts 31/33/35/35) with the tuple's own flag reading
            // `1`, and the platform writes none of their four with a
            // `<UserVisible>` element. Requiring `false` dropped all four
            // groups, and with them the `LabelDecoration` sibling below and
            // the whole subtree each carried.
            //
            // `CommandBar` (`0`), `Popup` (`1`) and `ButtonGroup` (`6`) carry
            // the identical prefix tuple in the identical slot, on the
            // identical `31 + 2k` progression -- confirmed directly on real
            // ERP УХ 3.2.12.6 bytes at field count 35 (`k = 2`) for all
            // three: `CommandBar` `ГруппаКоманднаяПанель`
            // (`Documents/ВерсияДокументацииЗакупочныхПроцедур/Forms/ФормаРедактированияТекстаЗакупочнойПроцедуры`),
            // `Popup` `ИзменитьДолюУчастия`
            // (`DocumentJournals/ДвижениеИнвестиций/Forms/ФормаРеестраИнвестиций`)
            // and `ButtonGroup` `ФормаГруппаВерсии`
            // (`DataProcessors/ГрафикФИМСФО/Forms/ГрафикФИ`). Before this,
            // `form_child_item_tag` read the shifted-discriminator slot
            // without the shift (landing on the prefix tuple's own opening
            // brace, never `"0"`..`"9"`) and `form_child_item_tag`/
            // `parse_form_child_item_name` both refused, so the whole item
            // -- and, when it was a container, everything nested inside it
            // -- was dropped silently rather than just the `<UserVisible>`
            // property this schema exists to read (doctrine point 2/6).
            // `FormChildItemVisibleSchema` below already lists all seven
            // wrapper-`22` kinds together for the very same prefix tuple;
            // this arm had only ever grown the four grouping kinds.
            (
                "22",
                field_count,
                Some(false) | Some(true),
                Some("0" | "1" | "2" | "3" | "4" | "5" | "6"),
            ) if field_count >= 31 && (field_count - 31) % 2 == 0 => Some(Self { prefix_slot: 5 }),
            // A `Table`'s own service `ContextMenu` (discriminator `8`) and
            // `AutoCommandBar` (discriminator `9`) carry the identical
            // marker-and-tuple prefix at the identical slot, but at their own
            // much shorter 30-member base layout rather than the 31+2k one
            // `Page`/group items run on, and ERP UH MDM_Management's `Список`
            // dynamic-list tables carry it at the *default* value `true` --
            // the state the platform writes no `<UserVisible>` for -- rather
            // than the only value the `Page` census saw. Without this arm the
            // reader lost the `ContextMenu`/`AutoCommandBar` item whole.
            // The 30-member base layout above is itself the *childless*
            // shape: a root `AutoCommandBar` that carries its own
            // `<ChildItems>` (e.g. ERP УХ MDM_Management's
            // `Catalogs/ВнешниеИнформационныеБазы/Forms/ФормаЭлемента`, whose
            // root command bar holds one `<Button name="Справка">`) appends
            // the same trailing `count,(uuid,value)*count` pairs the
            // `Page`/group items already run 31+2k on, so admitting the same
            // `+2k` progression here rather than the bare `30` reproduces it
            // instead of losing the whole `<AutoCommandBar>` a second time.
            ("22", field_count, Some(false) | Some(true), Some("8" | "9"))
                if field_count >= 30 && (field_count - 30) % 2 == 0 =>
            {
                Some(Self { prefix_slot: 5 })
            }
            // A decoration takes the very same prefix in the very same slot.
            // UT 11.5.27.75 spells exactly one: a 37-member wrapper-`12`
            // record -- the 36-member decoration layout plus the tuple
            // `{0,{0,{"B",0},0}}` at slot 5, with the decoration discriminator
            // behind it at slot 6 -- and the platform writes that item as a
            // `LabelDecoration` carrying
            // `<UserVisible><xr:Common>false</xr:Common></UserVisible>`.  It
            // was dropped whole, subtree and all, because only wrapper `22`
            // was ever admitted here.  The normalized record is re-checked by
            // `FormDecorationHeaderSchema`, so this arm only has to name the
            // one member the prefix adds.
            //
            // `Some(true)` admits the default (no `<UserVisible>` written)
            // state here too: ERP УХ MDM_Management's root `LabelDecoration`
            // `ДекорацияНСИ` (`Catalogs/ВнешниеИнформационныеБазы/Forms/ФормаЭлемента`
            // and its siblings) carries the identical 37-member layout and
            // discriminator `0` with the tuple's flag reading `1`, and the
            // platform writes no `<UserVisible>` for it.
            ("12", 37, Some(false) | Some(true), Some("0" | "1")) => Some(Self { prefix_slot: 5 }),
            _ => None,
        }
    }

    pub const fn prefix_slot(self) -> usize {
        self.prefix_slot
    }
}

impl FormConditionalTableSchema {
    pub const MARKER_SLOT: usize = 4;
    pub const PREFIX_SLOT: usize = 5;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        user_visible_common: Option<bool>,
        conditional_marker: Option<&str>,
    ) -> Option<Self> {
        match (
            wrapper,
            field_count,
            user_visible_common,
            conditional_marker,
        ) {
            // `Some(false)` is the non-default state the platform writes
            // `<UserVisible><xr:Common>false</xr:Common></UserVisible>` for.
            // `Some(true)` is the default state, written as no `<UserVisible>`
            // element at all -- ERP UH MDM_Management's `Список` dynamic-list
            // tables carry the very same prefix tuple at its default value, so
            // the slot has to be recognized on both values or a default-valued
            // table is misread past this point entirely.
            ("55", field_count, Some(false) | Some(true), Some("1"))
                if field_count >= 100 && (field_count - 100) % 2 == 0 =>
            {
                Some(Self {
                    prefix_slot: Self::PREFIX_SLOT,
                })
            }
            _ => None,
        }
    }

    pub const fn prefix_slot(self) -> usize {
        self.prefix_slot
    }

    pub const fn raw_slot_for_normalized(self, normalized_slot: usize) -> usize {
        if normalized_slot < self.prefix_slot {
            normalized_slot
        } else {
            normalized_slot + 1
        }
    }
}

impl FormChildItemVisibleSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        top_level_offset: usize,
        button_top_level_offset: usize,
    ) -> Option<Self> {
        let slot = match (wrapper, item_tag, direct_discriminator) {
            ("22", "CommandBar", Some("0"))
            | ("22", "Popup", Some("1"))
            | ("22", "ColumnGroup", Some("2"))
            | ("22", "Pages", Some("3"))
            | ("22", "Page", Some("4"))
            | ("22", "UsualGroup", Some("5"))
            | ("22", "ButtonGroup", Some("6"))
                if field_count >= 30 && (field_count - 30).is_multiple_of(2) =>
            {
                field_count.checked_sub(8)?
            }
            ("12", "LabelDecoration", Some("0")) | ("12", "PictureDecoration", Some("1"))
                if field_count == 36 =>
            {
                21
            }
            // The conditional `UserVisible` prefix takes the button's name slot
            // and pushes every later member of the record along by one, so a
            // shifted button is a 53-member record whose `Visible` code sits at
            // 27, not 26.  Spelling the length and the slot at offset 0 alone
            // declined the shifted record outright and the element went
            // unwritten.
            //
            // Census over both configurations whose form layouts were dumped,
            // pairing each `31` record with the native `<Button>` of the same
            // name: ERP УХ 3.2.12.6 has 80 430 unshifted buttons and 4 916
            // shifted ones, Документооборот КОРП 3.0.21.3 15 076 and 91.  Slot
            // `26 + offset` is a total function of the native spelling in every
            // one of the four groups -- `0` on all 5 395 + 166 + 524 + 0 that
            // carry `<Visible>false</Visible>` and `1` on all the rest -- with
            // no third code and no counter-example.
            ("31", "Button", _) if field_count == 52 + button_top_level_offset => {
                26 + button_top_level_offset
            }
            // Preserve the three wrapper-48 field owners decoded by the legacy path.
            ("48", "LabelField", Some("1"))
            | ("48", "InputField", Some("2"))
            | ("48", "CheckBoxField", Some("3"))
                if field_count > 20 =>
            {
                43 + top_level_offset
            }
            // The five document-shaped field kinds share the wrapper-37 layout
            // and the same visibility slot as the six kinds already listed.
            // Over the 518 `SpreadSheetDocumentField`, `TextDocumentField`,
            // `FormattedDocumentField`, `HTMLDocumentField`, `CalendarField`
            // and `GraphicalSchemaField` items of the UT 11.5.27.75 native tree
            // slot 43 reads `0` on exactly the 10 whose native document carries
            // `<Visible>false</Visible>` and `1` on the other 508, with no
            // third code -- the same total function the listed kinds show.
            ("37", "LabelField", Some("1"))
            | ("37", "InputField", Some("2"))
            | ("37", "CheckBoxField", Some("3"))
            | ("37", "PictureField", Some("4"))
            | ("37", "RadioButtonField", Some("5"))
            | ("37", "SpreadSheetDocumentField", Some("6"))
            | ("37", "TextDocumentField", Some("7"))
            | ("37", "CalendarField", Some("8"))
            | ("37", "GraphicalSchemaField", Some("14"))
            | ("37", "HTMLDocumentField", Some("15"))
            | ("37", "FormattedDocumentField", Some("17"))
                if matches!((field_count, top_level_offset), (59, 0) | (60, 1)) =>
            {
                43 + top_level_offset
            }
            // The three special-field kinds share that very layout: all 56
            // `ProgressBarField`, `TrackBarField` and `ChartField` items of
            // UT 11.5.27.75 are wrapper-`37` 59-member records, and slot 43
            // reads `1` on the 55 whose native document carries no
            // `<Visible>`, and `0` on the one chart field it writes
            // `<Visible>false</Visible>` on. They were simply never listed.
            ("37", "ProgressBarField", Some("9"))
            | ("37", "TrackBarField", Some("10"))
            | ("37", "ChartField", Some("11"))
                if field_count == 59 && top_level_offset == 0 =>
            {
                43
            }
            // The three list additions share one 24-member wrapper-`5` layout
            // and keep the flag in slot 9. All 13 942 of them in UT
            // 11.5.27.75 -- 4 773 search strings, 4 543 view statuses and
            // 4 626 search controls -- read `1` there except the single
            // search string the platform writes `<Visible>false</Visible>`
            // on, which reads `0`. No third code occurs.
            ("5", "SearchStringAddition", Some("0"))
            | ("5", "ViewStatusAddition", Some("1"))
            | ("5", "SearchControlAddition", Some("2"))
                if field_count == 24 =>
            {
                9
            }
            ("55", "Table", _) if field_count >= 99 && (field_count - 99).is_multiple_of(2) => {
                field_count.checked_sub(35)?
            }
            _ => return None,
        };
        Some(Self { slot })
    }

    pub fn visible(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.slot)?.trim() == "0").then_some(false)
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormCommandBarSchema;

impl FormCommandBarSchema {
    pub const OPTIONS_SLOT: usize = 20;
    const CHILD_COUNT_SLOT: usize = 21;
    const ENABLED_SLOT: usize = 10;
    const READ_ONLY_SLOT: usize = 11;
    const WIDTH_SLOT: usize = 12;
    const HEIGHT_SLOT: usize = 13;
    const HORIZONTAL_STRETCH_SLOT: usize = 14;
    const GROUP_HORIZONTAL_ALIGN_REVERSE_OFFSET: usize = 3;
    const GROUP_VERTICAL_ALIGN_REVERSE_OFFSET: usize = 2;

    pub fn from_raw_layout(
        wrapper: &str,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        fields: &[&str],
        options: &[&str],
        source: &[&str],
    ) -> Option<Self> {
        if wrapper != "22"
            || item_tag != "CommandBar"
            || direct_discriminator != Some("0")
            || options.len() != 3
            || options.first().map(|field| field.trim()) != Some("1")
            || !matches!(
                options.get(1).map(|field| field.trim()),
                Some("0" | "1" | "2" | "3")
            )
        {
            return None;
        }

        let child_count = fields
            .get(Self::CHILD_COUNT_SLOT)?
            .trim()
            .parse::<usize>()
            .ok()?;
        let expected_field_count = child_count.checked_mul(2)?.checked_add(30)?;
        if fields.len() != expected_field_count
            || !matches!(
                fields.get(Self::ENABLED_SLOT).map(|field| field.trim()),
                Some("0" | "1")
            )
            || !matches!(
                fields.get(Self::READ_ONLY_SLOT).map(|field| field.trim()),
                Some("0" | "1")
            )
            || fields.get(Self::WIDTH_SLOT)?.trim().parse::<u32>().is_err()
            || fields
                .get(Self::HEIGHT_SLOT)?
                .trim()
                .parse::<u32>()
                .is_err()
            || !matches!(
                fields
                    .get(Self::HORIZONTAL_STRETCH_SLOT)
                    .map(|field| field.trim()),
                Some("0" | "1" | "2")
            )
            // The two alignment slots are enumerations with four ordinals, so the
            // layout test admits all four.  Admitting only the values that had
            // been seen (`2|3` and `1|2|3`) rejected 15 of the 1 840 native
            // command bars outright - and rejecting the item discards every
            // property this schema reads, not just the alignment: 14 of those 15
            // carry `GroupHorizontalAlign` and 8 carry `GroupVerticalAlign`.
            || !matches!(
                fields
                    .get(
                        fields
                            .len()
                            .checked_sub(Self::GROUP_HORIZONTAL_ALIGN_REVERSE_OFFSET)?
                    )
                    .map(|field| field.trim()),
                Some("0" | "1" | "2" | "3")
            )
            || !matches!(
                fields
                    .get(
                        fields
                            .len()
                            .checked_sub(Self::GROUP_VERTICAL_ALIGN_REVERSE_OFFSET)?
                    )
                    .map(|field| field.trim()),
                Some("0" | "1" | "2" | "3")
            )
        {
            return None;
        }

        let source_is_valid = match source {
            [source_id] => source_id.trim().parse::<i64>().is_ok(),
            [source_id, source_type] => {
                source_id.trim().parse::<i64>().is_ok()
                    && uuid::Uuid::parse_str(source_type.trim())
                        .ok()
                        .is_some_and(|value| !value.is_nil())
            }
            _ => false,
        };
        source_is_valid.then_some(Self)
    }

    pub fn enabled(self, fields: &[&str]) -> Option<bool> {
        (fields.get(Self::ENABLED_SLOT)?.trim() == "0").then_some(false)
    }

    pub fn read_only(self, fields: &[&str]) -> Option<bool> {
        (fields.get(Self::READ_ONLY_SLOT)?.trim() == "1").then_some(true)
    }

    /// Native 8.3.27.2214 emits `<ReadOnly>true</ReadOnly>` on a `<CommandBar>`
    /// directly after `<Enabled>` and before `<EnableContentChange>` / `<Title>`.
    pub fn emits_read_only_before_title(item_tag: &str) -> bool {
        item_tag == "CommandBar"
    }

    pub fn width(self, fields: &[&str]) -> Option<String> {
        Self::dimension(fields, Self::WIDTH_SLOT)
    }

    pub fn height(self, fields: &[&str]) -> Option<String> {
        Self::dimension(fields, Self::HEIGHT_SLOT)
    }

    pub fn horizontal_stretch(self, fields: &[&str]) -> Option<bool> {
        match fields.get(Self::HORIZONTAL_STRETCH_SLOT)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    // Reverse slots 3 and 2 are total functions on all 1 840 traced command bars
    // under the shared alignment tables (111 and 29 present).  The transcribed
    // pair had omitted `Left` and `Top`, losing 11 and 4 respectively.
    pub fn group_horizontal_align(self, fields: &[&str]) -> Option<&'static str> {
        form_group_horizontal_align_xml(
            fields.get(
                fields
                    .len()
                    .checked_sub(Self::GROUP_HORIZONTAL_ALIGN_REVERSE_OFFSET)?,
            )?,
        )
    }

    pub fn group_vertical_align(self, fields: &[&str]) -> Option<&'static str> {
        form_group_vertical_align_xml(
            fields.get(
                fields
                    .len()
                    .checked_sub(Self::GROUP_VERTICAL_ALIGN_REVERSE_OFFSET)?,
            )?,
        )
    }

    fn dimension(fields: &[&str], slot: usize) -> Option<String> {
        let value = fields.get(slot)?.trim();
        value
            .parse::<u32>()
            .ok()
            .filter(|value| *value != 0)
            .map(|_| value.to_owned())
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormChildItemShowTitleSchema {
    option_slot: usize,
    back_color_option_slot: Option<usize>,
    hidden_state_title_back_color_option_slot: Option<usize>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormSharedContainerContentChangeSchema {
    enable_content_change: Option<bool>,
}

impl FormSharedContainerContentChangeSchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        marker: Option<&str>,
    ) -> Option<Self> {
        if wrapper != "22" || field_count < 30 || !(field_count - 30).is_multiple_of(2) {
            return None;
        }
        match (item_tag, direct_discriminator) {
            ("CommandBar", Some("0"))
            | ("Popup", Some("1"))
            | ("ColumnGroup", Some("2"))
            | ("Pages", Some("3"))
            | ("ButtonGroup", Some("6")) => {}
            _ => return None,
        }
        let enable_content_change = match marker {
            Some("0") => None,
            Some("1") => Some(true),
            _ => return None,
        };
        Some(Self {
            enable_content_change,
        })
    }

    pub const fn enable_content_change(self) -> Option<bool> {
        self.enable_content_change
    }

    pub fn supports_xml_tag(item_tag: &str) -> bool {
        matches!(
            item_tag,
            "CommandBar" | "Popup" | "ColumnGroup" | "Pages" | "ButtonGroup"
        )
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormContainerReadOnlySchema;

impl FormContainerReadOnlySchema {
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        if wrapper != "22" || field_count < 30 || !(field_count - 30).is_multiple_of(2) {
            return None;
        }
        match (
            item_tag,
            direct_discriminator,
            options.len(),
            options.first().map(|field| field.trim()),
        ) {
            ("ColumnGroup", Some("2"), 12, Some("2"))
            | ("Page", Some("4"), 20, Some("18"))
            | ("Page", Some("4"), 18, Some("17"))
            | ("ButtonGroup", Some("6"), 4, Some("2")) => Some(Self),
            // A `Popup` keeps the same flag in the same slot: over all 3 911
            // native popups of UT 11.5.27.75 slot 11 reads `1` on exactly the
            // one whose document carries `<ReadOnly>true</ReadOnly>` and `0` on
            // the other 3 910, with no third code.
            ("Popup", Some("1"), 9, Some("7")) => Some(Self),
            _ => None,
        }
    }

    pub fn read_only(self, fields: &[&str]) -> Option<bool> {
        (fields.get(11).map(|field| field.trim()) == Some("1")).then_some(true)
    }
}

impl FormChildItemShowTitleSchema {
    pub const OPTIONS_SLOT: usize = FormPageSchema::OPTIONS_SLOT;

    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        item_tag: &str,
        direct_discriminator: Option<&str>,
        options: &[&str],
    ) -> Option<Self> {
        if item_tag == "Page" {
            // The short revision keeps `ShowTitle` and `BackColor` at the
            // canonical option members too: ERP WE 2.5 pages publish
            // `<BackColor>#FFFFFF</BackColor>` for member 9 `{3,0,{16777215}}`.
            if FormPageSchema::from_raw_layout(
                wrapper,
                field_count,
                item_tag,
                direct_discriminator,
                options,
            )
            .is_none()
                && !FormPageSchema::is_short_revision(
                    wrapper,
                    field_count,
                    item_tag,
                    direct_discriminator,
                    options,
                )
            {
                return None;
            }
            return Some(Self {
                option_slot: 6,
                back_color_option_slot: Some(9),
                // Unobserved on a `Page`: no native page carries a
                // `HiddenStateTitleBackColor`, so this layout refuses rather
                // than borrowing the usual group's coordinate.
                hidden_state_title_back_color_option_slot: None,
            });
        }
        if wrapper != "22" || field_count < 30 || !(field_count - 30).is_multiple_of(2) {
            return None;
        }
        // The usual group's own 29-member option tuple carries a second
        // colour beside `BackColor`: option 23 is its
        // `HiddenStateTitleBackColor`.  Census of every colour-bearing item
        // record of UT 11.5.27.75 -- all 11 099, scanned at every top-level
        // and nested slot -- finds a colour there on exactly one item, and it
        // is exactly the one the platform writes the element on.
        let (option_slot, back_color_option_slot, hidden_state_title_back_color_option_slot) =
            match (
                item_tag,
                direct_discriminator,
                options.len(),
                options.first().map(|field| field.trim()),
            ) {
                ("ColumnGroup", Some("2"), 12, Some("2")) => (2, None, None),
                ("UsualGroup", Some("5"), 29, Some("29")) => (4, Some(9), Some(23)),
                // The compact/legacy 28-member bag keeps `ShowTitle` at the
                // same slot 4 the wide bag uses; see
                // `parse_form_usual_group_extended_options`'s `"28"` arm for
                // the evidence (five native records, two configurations).
                // The compact bag keeps `BackColor` at the same member 9 the
                // wide one does. The note this replaces -- "no colour has been
                // observed at any slot of this bag" -- was a UT-only reading,
                // and UT writes no compact bag at all: the shape lives only in
                // ERP УХ and its MDM_Management. Census of the dumped layouts
                // of all eight stand corpora, joined to the platform's own
                // element for the same item id: 662 compact-bag usual groups,
                // member 9 holding the "no colour" tuple `{3,4,{0}}` on the 657
                // that carry no `<BackColor>` and a real colour on all 5 that
                // do -- `{3,3,{0,<style-item uuid>}}` on the 3 that write
                // `style:…` and `{3,0,{<rgb>}}` on the 2 that write `#RRGGBB`
                // -- with no counter-example. That is the same shape rule
                // `parse_form_control_color` already applies to the wide bag's
                // member 9, so the coordinate is shared rather than re-derived.
                //
                // `HiddenStateTitleBackColor` stays unclaimed: member 23 of the
                // compact bag reads `{3,4,{0}}` on all 662 records and no
                // compact-bag group carries the element, so the corpus says
                // nothing about that coordinate either way.
                ("UsualGroup", Some("5"), 28, Some("28")) => (4, Some(9), None),
                _ => return None,
            };
        Some(Self {
            option_slot,
            back_color_option_slot,
            hidden_state_title_back_color_option_slot,
        })
    }

    pub fn show_title(self, options: &[&str]) -> Option<bool> {
        (options.get(self.option_slot)?.trim() == "0").then_some(false)
    }

    pub const fn back_color_option_slot(self) -> Option<usize> {
        self.back_color_option_slot
    }

    pub const fn hidden_state_title_back_color_option_slot(self) -> Option<usize> {
        self.hidden_state_title_back_color_option_slot
    }
}

/// The form root's property bag: field 18 declares how many `key`/`value`
/// pairs follow at field 19, and the bag is that many pairs wide - a declared
/// count, not a fixed slot window.
///
/// UT 11.5.27.75 native tree, 5 075 attributable roots: the declared count is
/// 0 (2 881 roots), 1 (1 400), 3 (47), 4 (373), 5 (2), 6 (320) or 21 (52), and
/// in every single one of them the field is an integer, the layout carries the
/// full `19 + 2 * count` fields, and every key in the walk is an integer -
/// zero counter-examples. Reading the bag only when the count exceeds one
/// hides the 1 400 single-entry bags, 13 of which carry the
/// `UseForFoldersAndItems` entry under key 0.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootPropertyBagSchema {
    entry_count: usize,
}

impl FormRootPropertyBagSchema {
    /// The isolated Form probe has 26 members before the trailer. Stored
    /// roots move the trailer past property pairs, the optional command bar
    /// and child pairs, then insert the declared optional blocks inside it.
    pub fn measured_slot(index: usize, trailer: usize, blocks: usize) -> Option<usize> {
        const PROBE_TRAILER: usize = 26;
        const FIRST_AFTER_BLOCKS: usize = 3;
        if index < Self::COUNT_SLOT {
            return Some(index);
        }
        let relative = index.checked_sub(PROBE_TRAILER)?;
        (relative >= FIRST_AFTER_BLOCKS).then_some(())?;
        trailer.checked_add(blocks)?.checked_add(relative)
    }

    pub const COUNT_SLOT: usize = 18;
    pub const FIRST_ENTRY_SLOT: usize = 19;
    /// Root revision 59 reads AutoFillCheck from the property bag.
    pub const AUTO_FILL_CHECK_KEY: &'static str = "24";
    /// The two additional stored defaults have measured encodings but no
    /// source property whose meaning would justify a name beyond their shape.
    pub const CATALOG_STORAGE_UNDEFINED_KEY: &'static str = "25";
    pub const CATALOG_STORAGE_FLAG_KEY: &'static str = "26";
    pub const CATALOG_STORAGE_KEYS: [&'static str; 3] = [
        Self::AUTO_FILL_CHECK_KEY,
        Self::CATALOG_STORAGE_UNDEFINED_KEY,
        Self::CATALOG_STORAGE_FLAG_KEY,
    ];
    pub const CATALOG_USE_FOR_FOLDERS_KEY: &'static str = "0";
    pub const CATALOG_OBJECT_TYPE: &'static str = "cfg:CatalogObject";
    pub const EXCHANGE_PLAN_OBJECT_TYPE: &'static str = "cfg:ExchangePlanObject";
    pub const DOCUMENT_AUTO_TIME_KEY: &'static str = "2";
    pub const DOCUMENT_POSTING_MODE_KEY: &'static str = "3";
    pub const DOCUMENT_REPOST_ON_WRITE_KEY: &'static str = "4";
    pub const CATALOG_KEYS: [&'static str; 4] = [
        Self::CATALOG_USE_FOR_FOLDERS_KEY,
        Self::AUTO_FILL_CHECK_KEY,
        Self::CATALOG_STORAGE_UNDEFINED_KEY,
        Self::CATALOG_STORAGE_FLAG_KEY,
    ];
    pub const DOCUMENT_PROPERTY_KEYS: [&'static str; 3] = [
        Self::DOCUMENT_AUTO_TIME_KEY,
        Self::DOCUMENT_POSTING_MODE_KEY,
        Self::DOCUMENT_REPOST_ON_WRITE_KEY,
    ];
    pub const DOCUMENT_KEYS: [&'static str; 6] = [
        Self::DOCUMENT_AUTO_TIME_KEY,
        Self::DOCUMENT_POSTING_MODE_KEY,
        Self::DOCUMENT_REPOST_ON_WRITE_KEY,
        Self::AUTO_FILL_CHECK_KEY,
        Self::CATALOG_STORAGE_UNDEFINED_KEY,
        Self::CATALOG_STORAGE_FLAG_KEY,
    ];
    // Stored-body edits accept only the original XML and wire spellings.
    // The measured writer also uses the expanded sets below for new records.
    pub const PATCH_DOCUMENT_AUTO_TIME_VALUES: [(&'static str, &'static str); 2] =
        [("DontUse", "0"), ("CurrentOrLast", "3")];
    pub const PATCH_DOCUMENT_POSTING_MODE_VALUES: [(&'static str, &'static str); 2] =
        [("Regular", "0"), ("Auto", "3")];
    pub const PATCH_REPORT_AUTO_SHOW_STATE_VALUES: [(&'static str, &'static str); 3] =
        [("Auto", "0"), ("DontShow", "1"), ("ShowOnComposition", "3")];
    pub const PATCH_REPORT_RESULT_APPLICATION_MODE_VALUES: [(&'static str, &'static str); 1] =
        [("Auto", "0")];

    pub const DOCUMENT_AUTO_TIME_VALUES: [(&'static str, &'static str); 5] = [
        ("DontUse", "0"),
        ("Last", "1"),
        ("First", "2"),
        ("CurrentOrLast", "3"),
        ("CurrentOrFirst", "4"),
    ];
    pub const DOCUMENT_POSTING_MODE_VALUES: [(&'static str, &'static str); 4] = [
        ("Regular", "0"),
        ("RealTime", "1"),
        ("Ask", "2"),
        ("Auto", "3"),
    ];
    pub const SETTINGS_COMPOSER_TYPE: &'static str = "dcsset:SettingsComposer";
    /// On the measured settings-composer forms these storage-only fields
    /// are fixed. They share key numbers with report fields, but not their
    /// semantics: enforce these constants only for the complete composer bag.
    pub const SETTINGS_COMPOSER_STORED_DEFAULTS: [(&'static str, &'static str); 3] = [
        ("12", "{\"S\",\"\"}"),
        ("16", "{\"B\",0}"),
        ("28", "{\"B\",0}"),
    ];
    pub const SETTINGS_COMPOSER_KEYS: [&'static str; 4] = [
        "12",
        "16",
        FormRootItemReferenceSchema::CUSTOM_SETTINGS_FOLDER_KEY,
        "28",
    ];
    pub const MAIN_REPORT_FORM: &'static str = "Main";
    pub const REPORT_OBJECT_TYPE: &'static str = "cfg:ReportObject";
    pub const REPORT_RESULT_KEY: &'static str = "5";
    pub const REPORT_DETAILS_DATA_KEY: &'static str = "6";
    pub const REPORT_FORM_TYPE_KEY: &'static str = "7";
    pub const REPORT_AUTO_SHOW_STATE_KEY: &'static str = "21";
    pub const REPORT_RESULT_VIEW_MODE_KEY: &'static str = "27";
    pub const REPORT_RESULT_APPLICATION_MODE_KEY: &'static str = "29";
    pub const REPORT_FORM_TYPE_VALUES: [(&'static str, &'static str); 3] =
        [("Main", "0"), ("Settings", "1"), ("Variant", "2")];
    pub const REPORT_AUTO_SHOW_STATE_VALUES: [(&'static str, &'static str); 4] = [
        ("Auto", "0"),
        ("DontShow", "1"),
        ("Show", "2"),
        ("ShowOnComposition", "3"),
    ];
    pub const REPORT_RESULT_VIEW_MODE_VALUES: [(&'static str, &'static str); 3] =
        [("Auto", "0"), ("Default", "1"), ("Compact", "2")];
    pub const REPORT_RESULT_APPLICATION_MODE_VALUES: [(&'static str, &'static str); 3] =
        [("Auto", "0"), ("Apply", "1"), ("DontApply", "2")];
    pub const REPORT_SOURCE_KEYS: [&'static str; 8] = [
        Self::REPORT_RESULT_KEY,
        Self::REPORT_DETAILS_DATA_KEY,
        Self::REPORT_FORM_TYPE_KEY,
        FormRootVariantAppearanceSchema::PROPERTY_BAG_KEY,
        Self::REPORT_AUTO_SHOW_STATE_KEY,
        FormRootItemReferenceSchema::CUSTOM_SETTINGS_FOLDER_KEY,
        Self::REPORT_RESULT_VIEW_MODE_KEY,
        Self::REPORT_RESULT_APPLICATION_MODE_KEY,
    ];
    /// Report defaults and variant state that Form.xml does not express.
    pub const REPORT_STORED_STATE_KEYS: [&'static str; 13] = [
        "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "22",
    ];

    pub fn uses_fixed_object_storage(class: &str) -> bool {
        matches!(
            class,
            "cfg:TaskObject"
                | Self::EXCHANGE_PLAN_OBJECT_TYPE
                | "cfg:BusinessProcessObject"
                | "cfg:ChartOfAccountsObject"
                | "cfg:ChartOfCalculationTypesObject"
        )
    }

    /// The measured writer cohorts, not a union of individually known keys.
    /// In particular, the storage-only catalog subset overlaps the fixed
    /// object defaults, so the keys alone cannot identify the precise class.
    /// A patch also checks the destination cohort and the retained values.
    pub fn admits_stored_patch_keys(keys: &[&str]) -> bool {
        [
            Self::CATALOG_OBJECT_TYPE,
            "cfg:DynamicList",
            "cfg:DocumentObject",
            Self::REPORT_OBJECT_TYPE,
            Self::SETTINGS_COMPOSER_TYPE,
        ]
        .into_iter()
        .any(|class| Self::admits_stored_keys_for_class(class, keys))
    }

    /// Can the measured writer for this main-attribute class account for
    /// every entry of this existing bag? Empty bags have no state to lose.
    /// Nonempty fixed cohorts must have the complete measured key set.
    pub fn admits_stored_keys_for_class(class: &str, keys: &[&str]) -> bool {
        if keys.is_empty() {
            return true;
        }
        if keys
            .iter()
            .enumerate()
            .any(|(index, key)| keys[..index].contains(key))
        {
            return false;
        }
        let subset = |allowed: &[&str]| keys.iter().all(|key| allowed.contains(key));
        let exact =
            |allowed: &[&str]| subset(allowed) && allowed.iter().all(|key| keys.contains(key));
        match class {
            Self::CATALOG_OBJECT_TYPE => subset(&Self::CATALOG_KEYS),
            "cfg:ChartOfCharacteristicTypesObject" => {
                subset(&Self::CATALOG_KEYS)
                    && Self::CATALOG_STORAGE_KEYS
                        .iter()
                        .all(|key| keys.contains(key))
            }
            "cfg:DynamicList" => exact(&[FormRootItemReferenceSchema::GROUP_LIST_KEY]),
            "cfg:DocumentObject" => {
                exact(&Self::DOCUMENT_PROPERTY_KEYS) || exact(&Self::DOCUMENT_KEYS)
            }
            class if Self::uses_fixed_object_storage(class) => {
                exact(&[Self::AUTO_FILL_CHECK_KEY]) || exact(&Self::CATALOG_STORAGE_KEYS)
            }
            Self::REPORT_OBJECT_TYPE => {
                keys.contains(&Self::REPORT_FORM_TYPE_KEY)
                    && keys.iter().all(|key| {
                        Self::REPORT_SOURCE_KEYS.contains(key)
                            || Self::REPORT_STORED_STATE_KEYS.contains(key)
                    })
            }
            Self::SETTINGS_COMPOSER_TYPE => exact(&Self::SETTINGS_COMPOSER_KEYS),
            _ => false,
        }
    }

    pub fn from_raw_layout(count_field: Option<&str>, field_count: usize) -> Option<Self> {
        let entry_count = count_field?.trim().parse::<usize>().ok()?;
        let required = Self::FIRST_ENTRY_SLOT.checked_add(entry_count.checked_mul(2)?)?;
        (field_count >= required).then_some(Self { entry_count })
    }

    pub const fn entry_count(self) -> usize {
        self.entry_count
    }

    pub const fn value_slot(self, entry_index: usize) -> usize {
        Self::FIRST_ENTRY_SLOT + entry_index * 2 + 1
    }

    pub const fn key_slot(self, entry_index: usize) -> usize {
        Self::FIRST_ENTRY_SLOT + entry_index * 2
    }
}

/// `Customizable` sits alone in root field 14, in both root revisions.
///
/// UT 11.5.27.75 native tree, 5 075 attributable roots: field 14 reads `0` for
/// all 359 roots whose native document carries `<Customizable>false</...>` and
/// `1` for all 4 716 that omit it - a total function with no counter-example.
/// Field 11 is the root's `Group` marker (`1` for the 39 roots that carry a
/// horizontal `Group`, `0` for the other 5 036), so pairing it into the
/// `Customizable` test only suppressed the 12 roots that have both.
///
/// The `49` revision keeps the field where `50` does. Census of the dumped root
/// layouts of all eight stand corpora, joined to the direct children of each
/// form's own `<Form>` element: 22 637 roots, 1 652 of them under `49`, and
/// field 14 reads `0` on all 1 406 roots that carry
/// `<Customizable>false</Customizable>` - 1 359 under `50` and 47 under `49` -
/// and `1` on all 21 231 that omit it, with no third code and no root
/// disagreeing. Admitting only `50` left the `49` roots to the older pair test
/// (fields 11 and 14 both `0`), which the four `49` roots that carry a
/// horizontal `Group` fail: ERP УХ
/// `DataProcessors/{ОбщиеОбъектыРеглОтчетности/Forms/ДлительнаяОперацияПри
/// ПолученииМЧБ, ОнлайнСервисыРегламентированнойОтчетности/Forms/
/// ИдетОбновлениеИнформацииМеханизмаОнлайнСервисов, ЕдиныйНалоговыйСчет
/// ЛичныйКабинет/Forms/ФормаДлительнаяОперация}` and
/// `Catalogs/БланкиОтчетов/Forms/СопоставлениеАналитике`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootCustomizableSchema {
    slot: usize,
}

impl FormRootCustomizableSchema {
    const SLOT: usize = 14;

    pub fn from_raw_layout(root_discriminator: Option<&str>, field_count: usize) -> Option<Self> {
        (matches!(root_discriminator, Some("49" | "50")) && field_count > Self::SLOT)
            .then_some(Self { slot: Self::SLOT })
    }

    pub fn customizable(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.slot)?.trim() {
            "0" => Some(false),
            _ => None,
        }
    }
}

/// The form's own `Enabled` sits alone in root field 15 of the `50` layout,
/// immediately behind the `Customizable` field.
///
/// UT 11.5.27.75 native tree, all 5 201 `Form.xml` roots (every one of them a
/// `50` layout): field 15 reads `0` for exactly the three roots whose native
/// document carries `<Enabled>false</Enabled>` and `1` for the other 5 198 that
/// omit it - a total function with no third code and no counter-example.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootEnabledSchema {
    slot: usize,
}

impl FormRootEnabledSchema {
    const SLOT: usize = 15;

    /// Both root revisions keep it in the same slot.
    ///
    /// Census of the dumped layouts of all eight stand corpora, joined to the
    /// direct children of each form's own `<Form>` element: 21 392 roots, 1 650
    /// of them under discriminator `49` and the rest under `50`, and slot 15
    /// reads `1` on all 21 377 that carry no `<Enabled>` and `0` on all 15 that
    /// carry `<Enabled>false</Enabled>` -- 13 under `50`, 2 under `49` -- with
    /// no third code and no root disagreeing. Admitting only `50` hid exactly
    /// those two: ERP УХ `Catalogs/{ВидыСобытийОповещений,
    /// КатегорииСобытийОповещений}/Forms/ФормаЭлемента`.
    pub fn from_raw_layout(root_discriminator: Option<&str>, field_count: usize) -> Option<Self> {
        (matches!(root_discriminator, Some("49" | "50")) && field_count > Self::SLOT)
            .then_some(Self { slot: Self::SLOT })
    }

    pub fn enabled(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.slot)?.trim() {
            "0" => Some(false),
            _ => None,
        }
    }
}

/// `VariantAppearance` is property-bag key 20: the same `{"#", uuid, {1, {id},
/// ""}}` reference to one of the form's own attributes that `ReportResult`
/// (key 5) and `DetailsData` (key 6) carry.
///
/// UT 11.5.27.75 native tree, all 5 201 roots: reading key 20 through that
/// shape resolves to exactly the four attribute names the native documents
/// write in `<VariantAppearance>` and to nothing on the other 5 197, the same
/// score the two neighbouring keys post (25/25 and 14/14, no false positive).
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootVariantAppearanceSchema;

impl FormRootVariantAppearanceSchema {
    pub const PROPERTY_BAG_KEY: &'static str = "20";

    pub fn from_raw_layout(root_discriminator: Option<&str>) -> Option<Self> {
        matches!(root_discriminator, Some("49" | "50")).then_some(Self)
    }
}

/// `SettingsStorage` sits alone in root field 8: the uuid of the metadata
/// object the form saves its user settings into, or the nil uuid when it saves
/// them where it saves them by default.
///
/// The field is not a bag entry, which is why the bag-keyed readers never found
/// it: it sits between the `AutoSaveDataInSettings` flag (field 7) and the
/// title (field 10), ahead of the bag's own count in field 18.
///
/// Evidence: the eight stand corpora, all 22 632 native `Form.xml` roots read
/// through the export's own root census. Field 8 holds a non-nil uuid on
/// exactly the 20 roots whose native document carries `<SettingsStorage>` and
/// the nil uuid on the other 22 612 - a total function with no counter-example
/// in either direction, over both the `49` and the `50` discriminator. The
/// uuid names either a settings-storage object (`SettingsStorage.Общие` on 13
/// roots, `SettingsStorage.ХранилищеВариантовОтчетов` on 3) or a form
/// (`Report.<…>.Form.<…>` on 4, each of them the naming form itself), so it is
/// read through the reference index that carries both.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootSettingsStorageSchema {
    slot: usize,
}

impl FormRootSettingsStorageSchema {
    const SLOT: usize = 8;

    pub fn from_raw_layout(root_discriminator: Option<&str>, field_count: usize) -> Option<Self> {
        (matches!(root_discriminator, Some("49") | Some("50")) && field_count > Self::SLOT)
            .then_some(Self { slot: Self::SLOT })
    }

    pub const fn slot(self) -> usize {
        self.slot
    }
}

/// A form-root property that names one of the form's own items: an `{"N", id}`
/// property-bag value, with `0` standing for "no item".
///
/// Two properties are written in exactly this shape and are read through one
/// schema rather than two, so the pair cannot drift apart the way this series
/// has watched twinned tables drift four times already:
///
///   * `CustomSettingsFolder`, property-bag key 23;
///   * `GroupList`, property-bag key 1.
///
/// Evidence, the eight stand corpora (22 632 native `Form.xml` roots read
/// through the export's own root census):
///
///   * key 23 reads `{"N",0}` on every root whose native document omits
///     `<CustomSettingsFolder>` (169 of them) and a non-zero id on every root
///     that carries it (30), and no root carries the property without the key.
///     ERP УХ contributes 16 of the 30 on a `49` root, which is why the
///     discriminator gate below admits `49` beside `50`: gating on `50` alone
///     dropped every one of them;
///   * key 1 reads `{"N",0}` or nothing at all on all 22 620 roots whose
///     native document omits `<GroupList>` and a non-zero id on all 12 that
///     carry it, again across both discriminators.
///
/// An id the form's own item table does not know is not a refusal: the platform
/// writes the dangling `<id>:<form-item class uuid>` spelling instead, the same
/// spelling it uses for a picture or a command it cannot name. Three ERP УХ
/// roots spell `<CustomSettingsFolder>3:02023637-…` and two spell
/// `<GroupList>5:02023637-…`, at ids that no item of those forms declares.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootItemReferenceSchema {
    property_bag_key: &'static str,
}

impl FormRootItemReferenceSchema {
    pub const CUSTOM_SETTINGS_FOLDER_XML_NAME: &'static str = "CustomSettingsFolder";
    pub const CUSTOM_SETTINGS_FOLDER_KEY: &'static str = "23";
    pub const GROUP_LIST_KEY: &'static str = "1";

    pub fn from_raw_layout(
        root_discriminator: Option<&str>,
        property_bag_key: &'static str,
    ) -> Option<Self> {
        matches!(root_discriminator, Some("49") | Some("50")).then_some(Self { property_bag_key })
    }

    pub const fn property_bag_key(self) -> &'static str {
        self.property_bag_key
    }

    pub fn item_id(self, value_fields: &[&str]) -> Option<String> {
        match (
            value_fields.first().map(|field| field.trim()),
            value_fields.get(1).map(|field| field.trim()),
            value_fields.len(),
        ) {
            (Some(r##""N""##), Some("0"), 2) => None,
            (Some(r##""N""##), Some(id), 2) if id.parse::<u64>().is_ok() => Some(id.to_owned()),
            _ => None,
        }
    }
}

/// How many optional blocks the root `50` trailer declares in its own member 2.
///
/// Every start-anchored slot in the trailer from member 3 onwards sits that
/// many members further out, because the declared blocks are inserted right
/// there. БСП, БСП демо, УТ and WMS declare `0` and end in the classic
/// 24-member trailer; ERP УХ and its MDM_Management declare `1`, carry one
/// `{22,...}` block, and run to 25:
///
/// ```text
/// count 0:  "" | "" | 0 |              1 | "" | 0 0 0 0 0 0 | 3 3 0 ...
/// count 1:  "" | "" | 1 | {22,{0},0,0,0,} | 1 | "" | 0 0 0 0 0 0 | 3 3 0 ...
///                     ^         block(s)    ^
///                   count                 member 3
/// ```
///
/// Over all 18 634 root `50` forms the export walks on the stand the declared
/// count equals `trailer.len() - 24` without a single exception, so the length
/// is used here to verify the count rather than to guess it: a trailer whose
/// two disagree is refused outright, and every reader that adds this offset to
/// its own base slot is then reading a position the blob itself declared.
///
/// Root `49` shares the layout exactly, minus root `50`'s one trailing member,
/// so its trailer runs to `23 + count` and its slots are the same `base +
/// count`. Its 1 548 forms (ERP УХ 1 543, MDM_Management 5) all declare a
/// count of `1`, all validate at 24 members and never at 23 or 25, and
/// reproduce root `50`'s value tables property for property with no
/// contradiction.
///
/// The block the count introduces is the form root's built-in
/// Navigator/quick-search child item, which is why the shift was first
/// described as a "Navigator gap". Every per-property confirmation gathered
/// under that name is a confirmation of this count, each on real ERP УХ
/// 3.2.12.6 bytes:
///
/// | property | form | native | wrong slot | right slot |
/// |---|---|---|---|---|
/// | `VerticalSpacing` | `Catalogs/ЗаявлениеОНазначенииПенсии/Forms/ФормаЭлемента` | `Half` (`2`) | 10 reads `0` | 11 reads `2` |
/// | `ConversationsRepresentation` | `Catalogs/ВариантыОтчетов/Forms/ФормаЭлемента` | `Show` (`1`) | 19 reads `0` | 20 reads `1` |
/// | `VerticalAlign` | `Catalogs/ВидыКонтактнойИнформации/Forms/ИсправлениеВидовКонтактнойИнформации` | `Bottom` (`2`) | 12, no count-list at all | 13 reads `2` |
/// | `SaveWindowSettings` | `Catalogs/КартыИсследованияТоваров/Forms/ФормаСписка` | `false` (`0`) | 23, no count-list at all | 24 reads `0` |
///
/// The shift is not one property's alone, and it was reached from two
/// directions: `FormRootVerticalScrollSchema` (slots 5/15 -> 6/16) and
/// `extract_form_show_title` (slot 17 -> 18) each arrived at the same
/// one-member offset independently, from ERP УХ MDM_Management, before the
/// count behind it was identified.
pub fn form_root_trailer_optional_blocks(
    root_discriminator: Option<&str>,
    trailer: &[&str],
) -> Option<usize> {
    const OPTIONAL_BLOCK_COUNT_SLOT: usize = 2;

    let base_trailer_fields = match root_discriminator {
        Some("50") => 24usize,
        Some("49") => 23,
        _ => return None,
    };
    let declared = trailer
        .get(OPTIONAL_BLOCK_COUNT_SLOT)?
        .trim()
        .parse::<usize>()
        .ok()?;
    (trailer.len() == base_trailer_fields.checked_add(declared)?).then_some(declared)
}

/// An offline source row can retain the complete writer trailer under
/// marker 49. Both classic layouts share the same prefix and optional
/// block count. Only the overlay path may retain this extra member.
pub fn source_overlay_trailer_marker<'a>(marker: &'a str, trailer: &[&str]) -> &'a str {
    if marker == "49" && form_root_trailer_optional_blocks(Some("50"), trailer).is_some() {
        "50"
    } else {
        marker
    }
}

/// `ConversationsRepresentation` lives in trailer slot 19 of the `50` layout,
/// not in the property bag.
///
/// UT 11.5.27.75 native tree, 5 075 attributable roots: trailer slot 19 reads
/// `2` for all 16 roots whose native document says `DontShow`, `1` for all 3
/// that say `Show`, and `0` for the remaining 5 056 that omit the property -
/// a total function with no counter-example. Property-bag key 21 carries the
/// report form's `AutoShowState` instead, which is why the previous bag-keyed
/// reader never emitted the property on any of the 5 075 roots.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootConversationsRepresentationSchema {
    trailer_slot: usize,
}

impl FormRootConversationsRepresentationSchema {
    const TRAILER_SLOT: usize = 19;

    pub fn from_raw_layout(root_discriminator: Option<&str>, trailer: &[&str]) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        Some(Self {
            trailer_slot: Self::TRAILER_SLOT.checked_add(blocks)?,
        })
    }

    pub fn conversations_representation(self, trailer: &[&str]) -> Option<&'static str> {
        match trailer.get(self.trailer_slot)?.trim() {
            "1" => Some("Show"),
            "2" => Some("DontShow"),
            _ => None,
        }
    }
}

/// The form root's own grouping properties: the spacing pair and
/// `CollapseItemsByImportanceVariant` in the 24-slot trailer, and
/// `ChildItemsWidth` in root field 12.
///
/// UT 11.5.27.75 native tree, 5 184 traced roots keyed by output path: trailer
/// slot 9 is a total function for `HorizontalSpacing` (24 present), trailer slot
/// 10 for `VerticalSpacing` (33), trailer slot 20 for
/// `CollapseItemsByImportanceVariant` (27, `1->Use 2->DontUse`, `0` absent) and
/// root field 12 for `ChildItemsWidth` (14).  No counter-example on any of the
/// four; the spacing pair and the width read the same shared tables as
/// `UsualGroup` and `Page`.  The root carried none of the four before.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootGroupingSchema {
    horizontal_spacing_trailer_slot: usize,
    vertical_spacing_trailer_slot: usize,
    collapse_items_by_importance_trailer_slot: usize,
}

impl FormRootGroupingSchema {
    const CHILD_ITEMS_WIDTH_SLOT: usize = 12;

    const HORIZONTAL_SPACING_SLOT: usize = 9;
    const VERTICAL_SPACING_SLOT: usize = 10;
    const COLLAPSE_ITEMS_BY_IMPORTANCE_SLOT: usize = 20;

    pub fn from_raw_layout(root_discriminator: Option<&str>, trailer: &[&str]) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        Some(Self {
            horizontal_spacing_trailer_slot: Self::HORIZONTAL_SPACING_SLOT.checked_add(blocks)?,
            vertical_spacing_trailer_slot: Self::VERTICAL_SPACING_SLOT.checked_add(blocks)?,
            collapse_items_by_importance_trailer_slot: Self::COLLAPSE_ITEMS_BY_IMPORTANCE_SLOT
                .checked_add(blocks)?,
        })
    }

    pub fn horizontal_spacing(self, trailer: &[&str]) -> Option<&'static str> {
        form_item_spacing_xml(trailer.get(self.horizontal_spacing_trailer_slot)?)
    }

    pub fn vertical_spacing(self, trailer: &[&str]) -> Option<&'static str> {
        form_item_spacing_xml(trailer.get(self.vertical_spacing_trailer_slot)?)
    }

    pub fn collapse_items_by_importance_variant(self, trailer: &[&str]) -> Option<&'static str> {
        match trailer
            .get(self.collapse_items_by_importance_trailer_slot)?
            .trim()
        {
            "1" => Some("Use"),
            "2" => Some("DontUse"),
            _ => None,
        }
    }

    /// The width lives in the fixed root header, not in the trailer, so it is
    /// read from the root field array directly, in both root revisions.
    ///
    /// Census of the dumped root layouts of all eight stand corpora, joined to
    /// the direct children of each form's own `<Form>` element: 22 637 roots,
    /// 1 652 of them under discriminator `49` and 20 985 under `50`, and field
    /// 12 is a total function of the platform's root-level `<ChildItemsWidth>`
    /// under both. Under `49` it reads `0` on all 1 645 roots that carry no
    /// element and `1`/`2`/`3`/`5` on the 1/2/3/1 that carry
    /// `Equal`/`LeftWide`/`LeftWidest`/`LeftNarrowest`; under `50` it reads `0`
    /// on all 20 929 that carry none and `1`/`2`/`3`/`4` on the 22/24/5/5 that
    /// carry `Equal`/`LeftWide`/`LeftWidest`/`LeftNarrow`. No root disagrees in
    /// either direction, and no code outside the shared width table occurs.
    ///
    /// The slot also sits between two neighbours that were already read the
    /// same way under either discriminator -- field 11 (`Group`) and field 13
    /// (`AutoFillCheck`, whose own census records the identical `49`/`50`
    /// split) -- so admitting only `50` was a gate on the discriminator, not on
    /// anything the record says. It cost the element on seven ERP УХ forms.
    pub fn child_items_width(
        root_discriminator: Option<&str>,
        fields: &[&str],
    ) -> Option<&'static str> {
        if !matches!(root_discriminator, Some("49") | Some("50")) {
            return None;
        }
        form_children_width_xml(fields.get(Self::CHILD_ITEMS_WIDTH_SLOT)?)
    }
}

/// Native root scrolling uses a qualifier and a mode, not one repeated code.
/// The public form-settings `use` case stores 1/1 on 8.3.27 and 8.5.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootVerticalScroll {
    Use,
    UseIfNecessary,
    UseWithoutStretch,
}

impl FormRootVerticalScroll {
    pub fn from_xml(value: &str) -> Option<Self> {
        match value {
            "use" => Some(Self::Use),
            "useIfNecessary" => Some(Self::UseIfNecessary),
            "useWithoutStretch" => Some(Self::UseWithoutStretch),
            _ => None,
        }
    }

    pub const fn xml(self) -> &'static str {
        match self {
            Self::Use => "use",
            Self::UseIfNecessary => "useIfNecessary",
            Self::UseWithoutStretch => "useWithoutStretch",
        }
    }

    pub const fn storage_parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Use => ("1", "1"),
            Self::UseIfNecessary => ("2", "2"),
            Self::UseWithoutStretch => ("0", "3"),
        }
    }

    fn from_storage(qualifier: &str, mode: &str) -> Option<Self> {
        match (qualifier, mode) {
            ("1", "1") => Some(Self::Use),
            ("2", "2") => Some(Self::UseIfNecessary),
            ("0", "3") => Some(Self::UseWithoutStretch),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootVerticalScrollSchema {
    qualifier_slot: usize,
    mode_slot: usize,
    complete_trailer: bool,
}

impl FormRootVerticalScrollSchema {
    /// The qualifier/mode pair sits at trailer slots 5 and 15 plus whatever
    /// count the trailer declares in its own member 2.
    ///
    /// This started as three separate cases -- `(50, 24)` at 5/15, `(49, 24)`
    /// and `(49|50, 25)` at 6/16 -- each attributed one corpus at a time. They
    /// are the same rule: root `50` with count 0 runs to 24 members and reads
    /// 5/15; root `49` with count 1 also runs to 24 (it lacks root `50`'s
    /// trailing member) and root `50` with count 1 runs to 25, and both read
    /// 6/16. `form_root_trailer_optional_blocks` recovers the count, so the
    /// offsets follow from it rather than from a table of shapes.
    const QUALIFIER_SLOT: usize = 5;
    const MODE_SLOT: usize = 15;

    pub fn from_raw_layout(root_discriminator: Option<&str>, trailer: &[&str]) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        Some(Self {
            qualifier_slot: Self::QUALIFIER_SLOT.checked_add(blocks)?,
            mode_slot: Self::MODE_SLOT.checked_add(blocks)?,
            complete_trailer: true,
        })
    }

    /// Overlay reads native 8.5's unchanged core before its appended tail.
    /// Historical partial root-59 overlays retain the two pre-existing modes;
    /// the newly supported `use` value requires a complete evidenced trailer.
    pub fn from_overlay_layout(
        root_discriminator: Option<&str>,
        trailer: &[&str],
        value: FormRootVerticalScroll,
    ) -> Option<Self> {
        if let Some(schema) = Self::from_raw_layout(root_discriminator, trailer) {
            return Some(schema);
        }
        if root_discriminator != Some("59") {
            return None;
        }
        const V85_APPENDED_FIELDS: usize = 12;
        const VERSION_FROM_CORE_END: usize = 2;
        const LEGACY_PARTIAL_FIELDS: usize = 17;
        if let Some(core_len) = trailer.len().checked_sub(V85_APPENDED_FIELDS) {
            let core = &trailer[..core_len];
            if let Some(blocks) = form_root_trailer_optional_blocks(Some("50"), core)
                && core
                    .get(core_len.checked_sub(VERSION_FROM_CORE_END)?)
                    .is_some_and(|marker| marker.trim() == "{59,0}")
            {
                return Some(Self {
                    qualifier_slot: Self::QUALIFIER_SLOT.checked_add(blocks)?,
                    mode_slot: Self::MODE_SLOT.checked_add(blocks)?,
                    complete_trailer: true,
                });
            }
        }
        if value != FormRootVerticalScroll::Use
            && trailer.len() == LEGACY_PARTIAL_FIELDS
            && matches!(trailer, [empty, second_empty, count, ..]
                if empty.trim() == "\"\"" && second_empty.trim() == "\"\"" && count.trim() == "0")
        {
            return Some(Self {
                qualifier_slot: Self::QUALIFIER_SLOT,
                mode_slot: Self::MODE_SLOT,
                complete_trailer: false,
            });
        }
        None
    }

    /// Locate a root-59 overlay by its bounded trailer, including when there
    /// are no ordinary child items for the historical pair walker to find.
    pub fn locate_native_overlay(
        fields: &[&str],
        value: FormRootVerticalScroll,
    ) -> Option<(usize, Self)> {
        if fields.first().map(|field| field.trim()) != Some("59") {
            return None;
        }
        fields.iter().enumerate().find_map(|(start, _)| {
            Self::from_overlay_layout(Some("59"), &fields[start..], value)
                .map(|schema| (start, schema))
        })
    }

    pub fn vertical_scroll(self, trailer: &[&str]) -> Option<&'static str> {
        let value = FormRootVerticalScroll::from_storage(
            trailer.get(self.qualifier_slot)?.trim(),
            trailer.get(self.mode_slot)?.trim(),
        )?;
        (self.complete_trailer || value != FormRootVerticalScroll::Use).then_some(value.xml())
    }

    /// Both edits are derived from the same bounded trailer. Unknown input
    /// pairs refuse before either member is replaced; 0/0 is the omitted value.
    pub fn assignments(
        self,
        trailer: &[&str],
        value: FormRootVerticalScroll,
    ) -> Option<[(usize, &'static str); 2]> {
        if !self.complete_trailer && value == FormRootVerticalScroll::Use {
            return None;
        }
        let qualifier = trailer.get(self.qualifier_slot)?.trim();
        let mode = trailer.get(self.mode_slot)?.trim();
        let original = FormRootVerticalScroll::from_storage(qualifier, mode);
        if (qualifier, mode) != ("0", "0")
            && (original.is_none()
                || (!self.complete_trailer && original == Some(FormRootVerticalScroll::Use)))
        {
            return None;
        }
        let (qualifier, mode) = value.storage_parts();
        Some([(self.qualifier_slot, qualifier), (self.mode_slot, mode)])
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootVerticalAlign {
    Top,
    Center,
    Bottom,
}

impl FormRootVerticalAlign {
    /// The form root runs the same four-code alignment table its grouping
    /// controls do -- `0` `Top`, `1` `Center`, `2` `Bottom`, `3` nothing.
    /// Measured over all 5 139 form roots the export walks in UT 11.5.27.75:
    /// the trailer member is `3` on the 5 132 forms without a `<VerticalAlign>`
    /// and `0`/`1`/`2` on exactly the 2/2/3 that say `Top`, `Center` and
    /// `Bottom`, with no counter-example.  Only `Bottom` used to be decoded.
    pub fn from_raw_value(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::Top),
            "1" => Some(Self::Center),
            "2" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "Top" => Some(Self::Top),
            "Center" => Some(Self::Center),
            "Bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub const fn raw_value(self) -> &'static str {
        match self {
            Self::Top => "0",
            Self::Center => "1",
            Self::Bottom => "2",
        }
    }

    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Center => "Center",
            Self::Bottom => "Bottom",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootVerticalAlignSchema {
    trailer_slot: usize,
    children_align_trailer_slot: usize,
}

impl FormRootVerticalAlignSchema {
    const TRAILER_SLOT: usize = 12;

    pub fn from_raw_layout(root_discriminator: Option<&str>, trailer: &[&str]) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        Some(Self {
            trailer_slot: Self::TRAILER_SLOT.checked_add(blocks)?,
            children_align_trailer_slot: Self::CHILDREN_ALIGN_TRAILER_SLOT.checked_add(blocks)?,
        })
    }

    /// `ChildrenAlign` sits one member behind the vertical alignment in the
    /// same trailer, under the six-code table the grouping controls use.  Over
    /// all 5 139 form roots the export walks the member is `0` on the 5 134
    /// forms without the element and `1` on exactly the 5 that say `None`; the
    /// remaining five codes are the ones `UsualGroup` and `Page` already read
    /// off their own tuples, so the roots share one table rather than a second.
    const CHILDREN_ALIGN_TRAILER_SLOT: usize = 13;

    pub fn vertical_align(self, trailer: &[&str]) -> Option<FormRootVerticalAlign> {
        FormRootVerticalAlign::from_raw_value(trailer.get(self.trailer_slot)?.trim())
    }

    pub fn children_align(self, trailer: &[&str]) -> Option<&'static str> {
        match trailer.get(self.children_align_trailer_slot)?.trim() {
            "1" => Some("None"),
            "2" => Some("ItemsLeftTitlesLeft"),
            "3" => Some("ItemsRightTitlesLeft"),
            "4" => Some("ItemsLeftTitlesRight"),
            "5" => Some("ItemsRightTitlesRight"),
            "6" => Some("TitlesLeftDataAuto"),
            _ => None,
        }
    }

    pub const fn trailer_slot(self) -> usize {
        self.trailer_slot
    }

    pub fn accepts_raw_value(self, value: &str) -> bool {
        matches!(value.trim(), "0" | "1" | "2" | "3")
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootAutoUrlSchema {
    auto_url: Option<bool>,
}

impl FormRootAutoUrlSchema {
    /// The root trailer declares how many optional blocks sit ahead of
    /// `AutoURL`, and the flag is read from that declared count rather than
    /// from the trailer's overall length.
    ///
    /// Trailer member 2 is that count. Where it reads `0` the trailer is 24
    /// members long and `AutoURL` follows immediately at index 3; where it
    /// reads `1` a single `{22,...}` block sits between them, the trailer is
    /// 25 members long, and `AutoURL` moves to index 4. Both shapes are the
    /// same layout, so the slot is `3 + count`, never a per-arity constant:
    ///
    /// ```text
    /// count 0 (БСП):  "" | "" | 0 |              1 | "" | 0 0 0 0 0 0 | ...
    /// count 1 (УХ):   "" | "" | 1 | {22,{0},0,0,0,} | 0 | "" | 0 0 0 0 0 0 | ...
    ///                            ^         block      ^
    ///                          count                AutoURL
    /// ```
    ///
    /// Measured over all 18 634 root `50` forms the export walks on the stand,
    /// member 2 equals `trailer.len() - 24` on every single one, with no
    /// exception, and the member at `3 + count` is `0` on exactly the 587
    /// forms whose native document carries `<AutoURL>false</AutoURL>` and `1`
    /// on the other 18 047 -- no form reads anything else, and the two
    /// populations do not overlap:
    ///
    /// | corpus  | count | trailer | `0` (element present) | `1` (absent) |
    /// |---------|------:|--------:|----------------------:|-------------:|
    /// | wms     |     0 |      24 |                     0 |            5 |
    /// | sslbase |     0 |      24 |                    31 |          878 |
    /// | ssl     |     0 |      24 |                    44 |        1 119 |
    /// | ut      |     0 |      24 |                   231 |        4 970 |
    /// | mdm     |     1 |      25 |                     0 |            7 |
    /// | uh      |     1 |      25 |                   281 |       11 068 |
    ///
    /// Reading the count instead of trusting the length also keeps the search
    /// honest: `from_raw_layout` is handed whichever trailer the tail search
    /// validated, and a trailer whose declared count disagrees with its own
    /// length is refused rather than read at a guessed offset.
    ///
    /// Root `49` is deliberately left out. Its 1 543 ERP УХ roots put a braced
    /// group where root `50` keeps the count, and the 3 of them that carry the
    /// element are too thin a positive population to attribute a slot from, so
    /// they stay fail-closed.
    const AUTO_URL_SLOT_WITHOUT_OPTIONAL_BLOCKS: usize = 3;

    pub fn from_raw_layout(root_discriminator: Option<&str>, trailer: &[&str]) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        let slot = Self::AUTO_URL_SLOT_WITHOUT_OPTIONAL_BLOCKS.checked_add(blocks)?;
        let auto_url = match trailer.get(slot)?.trim() {
            "0" => Some(false),
            "1" => None,
            _ => return None,
        };
        Some(Self { auto_url })
    }

    pub fn from_legacy_raw_layout(
        root_discriminator: Option<&str>,
        fields: &[&str],
        uses_property_bag: bool,
    ) -> Option<Self> {
        if root_discriminator != Some("59") || uses_property_bag {
            return None;
        }
        let auto_url = match (
            fields.get(11).map(|field| field.trim()),
            fields.get(13).map(|field| field.trim()),
        ) {
            (Some("0"), Some("0")) => Some(false),
            (Some("0"), Some("1")) => None,
            _ => return None,
        };
        Some(Self { auto_url })
    }

    pub const fn auto_url(self) -> Option<bool> {
        self.auto_url
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootGroupSchema {
    group: Option<&'static str>,
}

impl FormRootGroupSchema {
    const GROUP_KIND_SLOT: usize = 14;
    const GROUP_VALUE_SLOT: usize = 21;

    pub fn from_raw_layout(
        root_discriminator: Option<&str>,
        header_group_marker: Option<&str>,
        trailer: &[&str],
    ) -> Option<Self> {
        let blocks = form_root_trailer_optional_blocks(root_discriminator, trailer)?;
        let group = match (
            header_group_marker.map(str::trim),
            trailer
                .get(Self::GROUP_KIND_SLOT.checked_add(blocks)?)
                .map(|field| field.trim()),
            trailer
                .get(Self::GROUP_VALUE_SLOT.checked_add(blocks)?)
                .map(|field| field.trim()),
        ) {
            (Some("0"), Some("0"), Some("0")) => None,
            (Some("1"), Some("1"), Some("1")) => Some("Horizontal"),
            (Some("1"), Some("2"), Some("2")) => Some("HorizontalIfPossible"),
            (Some("1"), Some("1"), Some("3")) => Some("AlwaysHorizontal"),
            _ => return None,
        };
        Some(Self { group })
    }

    pub fn from_legacy_raw_layout(
        root_discriminator: Option<&str>,
        fields: &[&str],
    ) -> Option<Self> {
        matches!(
            (
                root_discriminator,
                fields.get(11).map(|field| field.trim()),
                fields.get(13).map(|field| field.trim()),
                fields.get(14).map(|field| field.trim()),
            ),
            (Some("59"), Some("1"), Some("0"), Some("0"))
        )
        .then_some(Self {
            group: Some("Horizontal"),
        })
    }

    pub const fn group(self) -> Option<&'static str> {
        self.group
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormSpecialFieldKind {
    ProgressBar,
    TrackBar,
    Chart,
    GanttChart,
    Dendrogram,
}

/// Calendar option member 5; the reader publishes Multiple=1 and Interval=2.
pub fn form_calendar_selection_mode_code(value: Option<&str>) -> Option<&'static str> {
    match value {
        None => Some("0"),
        Some("Multiple") => Some("1"),
        Some("Interval") => Some("2"),
        _ => None,
    }
}

/// The measured 8.5.1.1529 options of an unconfigured geographical schema field.
pub const GEOGRAPHICAL_SCHEMA_DEFAULT_OPTIONS: &str =
    "{2,50,10,1,1,0,{0,1,0},{4,4,{0},4},1,0,0,1,0}";

/// The two stored exclusions that 8.5.1.1529 writes as FormattedString.
pub const SPREADSHEET_FORMATTED_STRING_EXCLUSION: [&str; 2] = [
    "7101b64b-3ee6-4bb8-a6b4-f80ffc54122e",
    "96a49a89-ccb4-4b16-8e6e-1b0e678f67a1",
];

/// Track-bar option member 11, shared with `FormSpecialFieldSchema::marking_appearance`.
/// Управление задачами Reports/узПланированиеПроекта/Forms/ФормаУправляемая
/// stores 0 for DontShow; the omitted/default spelling stores 2.
pub fn form_track_bar_marking_appearance_code(value: Option<&str>) -> Option<&'static str> {
    match value {
        None => Some("2"),
        Some("TopLeft") => Some("1"),
        Some("BothSides") => Some("3"),
        Some("DontShow") => Some("0"),
        _ => None,
    }
}

/// The literal `2`-revision option bag the one short-revision `GanttChartField`
/// of the stand carries. See [`FormSpecialFieldSchema::from_raw_layout`].
const FORM_GANTT_CHART_SHORT_OPTION_BAG: [&str; 12] = [
    "2", "50", "10", "1", "1", "{0,1,0}", "1", "0", "0", "1", "0", "0",
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormSpecialFieldSchema {
    kind: FormSpecialFieldKind,
    /// The optional conditional-appearance head shifts every shared field
    /// coordinate by one member, including the two group-alignment slots.
    top_level_offset: usize,
    /// The `GanttChartField` whose option bag declares revision `2`. Its
    /// properties are not published from it -- see `from_raw_layout`.
    gantt_short_option_revision: bool,
}

impl FormSpecialFieldSchema {
    pub const OPTIONS_SLOT: usize = 39;
    /// The slot that declares whether a trailing member follows the shared
    /// 59-member field layout, at the record's own top-level offset.
    pub const NESTED_ITEM_COUNT_SLOT: usize = 58;

    /// `wrapper`, `field_count` and `discriminator` are the record's own; the
    /// last three are read at the record's `top_level_offset`, which the caller
    /// detects off the name slot.
    ///
    /// Track bars and charts keep the unshifted layouts they were measured on.
    /// Progress bars have one measured shifted record too: it is the ordinary
    /// 59-member record with the conditional-UserVisible member inserted at
    /// slot 5; the platform writes the complete ProgressBarField.
    ///
    /// `GanttChartField` is discriminator `12`. Census of the whole population
    /// the eight stand corpora have -- 20 items, one in Документооборот КОРП
    /// 3.0.21.3 and 19 in ERP УХ 3.2.12.6, and the reader had no arm for the
    /// code at all, so every one of them was dropped whole. All 20 spell a
    /// wrapper-`37` record; 17 carry a trailing 60th member and 3 do not, and
    /// slot 58 reads `1` on exactly those 17 and `0` on the 3. Over every
    /// wrapper-`37` field record of the same 20 bodies -- 366 of them, every
    /// field kind the forms use -- slot 58 reads `0` on all 349 that carry no
    /// member past the shared 59-member layout and `1` on exactly the 17 that
    /// do, and the trailing member is a wrapper-`55` `Table` record on all 17.
    /// So the slot is the declared count of the trailing member, and the arity
    /// is checked against what the record declares rather than against a list
    /// of observed lengths.
    ///
    /// The option bag is `3` at 16 members on 19 of the 20. The twentieth --
    /// ERP УХ `Reports/ИсполнениеСтадийМеропритияДиаграммаГанта/Forms/
    /// ФормаОтчета`, `ГантРезультат` -- declares `2` at 12, and its twelve
    /// members are member for member the first twelve of the `3`/16 bag four
    /// other items of the same corpus carry (`{3,50,10,1,1,{0,1,0},1,0,0,1,0,
    /// 0,0,0,2,2}`), the leading member apart. That pairing proves the
    /// truncation for *that* value tuple and nothing more: every member of the
    /// short bag holds the value the platform publishes nothing for, so no
    /// coordinate of revision `2` is told apart from its neighbours by any
    /// observation. The revision is therefore admitted only as that exact
    /// literal, and the schema then publishes no extent, no stretch and no
    /// event from it -- which is what the platform writes on the one record
    /// that has it. A revision-`2` bag with any other member is refused rather
    /// than read at revision-`3` coordinates.
    pub fn from_raw_layout(
        wrapper: &str,
        field_count: usize,
        discriminator: Option<&str>,
        top_level_offset: usize,
        options: &[&str],
        nested_item_count: Option<&str>,
    ) -> Option<Self> {
        let option_count = options.len();
        let option_kind = options.first().map(|field| field.trim());
        let kind =
            match (
                wrapper,
                field_count,
                top_level_offset,
                discriminator,
                option_count,
                option_kind,
            ) {
                ("37", 59, 0, Some("9"), 16, Some("4"))
                | ("37", 60, 1, Some("9"), 16, Some("4")) => FormSpecialFieldKind::ProgressBar,
                ("37", 59, 0, Some("10"), 18, Some("2"))
                | ("37", 60, 1, Some("10"), 18, Some("2")) => FormSpecialFieldKind::TrackBar,
                ("37", _, _, Some("11"), 11, Some("1")) => FormSpecialFieldKind::Chart,
                ("37", _, _, Some("12"), 16, Some("3"))
                | ("37", _, _, Some("12"), 12, Some("2")) => FormSpecialFieldKind::GanttChart,
                ("37", _, _, Some("13"), 11, Some("1")) => FormSpecialFieldKind::Dendrogram,
                _ => return None,
            };
        let mut gantt_short_option_revision = false;
        if matches!(
            kind,
            FormSpecialFieldKind::Chart | FormSpecialFieldKind::Dendrogram
        ) && field_count != 59 + top_level_offset
        {
            return None;
        }
        if kind == FormSpecialFieldKind::GanttChart {
            gantt_short_option_revision = option_kind == Some("2");
            if gantt_short_option_revision
                && !options
                    .iter()
                    .map(|field| field.trim())
                    .eq(FORM_GANTT_CHART_SHORT_OPTION_BAG)
            {
                return None;
            }
            let trailing_members = match nested_item_count.map(str::trim) {
                Some("0") => 0,
                Some("1") => 1,
                _ => return None,
            };
            if field_count != 59 + top_level_offset + trailing_members {
                return None;
            }
        }
        Some(Self {
            kind,
            top_level_offset,
            gantt_short_option_revision,
        })
    }

    pub const fn gantt_short_option_revision(self) -> bool {
        self.gantt_short_option_revision
    }

    pub const fn xml_tag(self) -> &'static str {
        match self.kind {
            FormSpecialFieldKind::ProgressBar => "ProgressBarField",
            FormSpecialFieldKind::TrackBar => "TrackBarField",
            FormSpecialFieldKind::Chart => "ChartField",
            FormSpecialFieldKind::GanttChart => "GanttChartField",
            FormSpecialFieldKind::Dendrogram => "DendrogramField",
        }
    }

    pub const DENDROGRAM_XML_TAG: &'static str = "DendrogramField";

    pub fn is_dendrogram_tag(tag: &str) -> bool {
        tag == Self::DENDROGRAM_XML_TAG
    }

    /// The 18-member track-bar option tuple, read off the whole population it
    /// has in UT 11.5.27.75 -- all 9 `TrackBarField` items of the
    /// configuration, joined to the platform's own element for each. Every
    /// member below is a total function of the platform answer on those 9:
    /// the value the platform prints where it prints one, and one fixed
    /// default where it prints nothing.
    ///
    /// * 1 `Width`, default `32` -- printed `35`, `9`, `20`, silent on the 6
    ///   that hold `32`. The arm used to admit `32` and so wrote a width on
    ///   all six.
    /// * 2 `Height`, default `2` -- printed `1` on 3, silent on the 6 that
    ///   hold `2`.
    /// * 5 `MinValue`, default `0`; 6 `MaxValue`, default `100`; 7 `Step`,
    ///   default `1`; 9 `LargeStep`, default `10`; 10 `MarkingStep`, default
    ///   `5`.
    /// * 11 `MarkingAppearance`: `1` on exactly the 3 items the platform
    ///   writes `TopLeft` on, `2` on the other 6. Src also stores `0` on a
    ///   track bar whose native XML publishes `DontShow`.
    /// * 13 `AutoMaxWidth`: `0` on the one item the platform writes `false`
    ///   on, `1` on the other 8.
    fn track_bar_dimension(options: &[&str], slot: usize, default: &str) -> Option<String> {
        let value = options.get(slot)?.trim();
        (value != default && value.parse::<i64>().is_ok()).then(|| value.to_string())
    }

    /// The Gantt chart's own extent pair, read off the whole population the
    /// eight stand corpora have.
    ///
    /// Option member 1 is `Width`, default `50`: over the 19 revision-`3`
    /// items it reads `50` on the 17 the platform writes no `<Width>` on, `30`
    /// on ERP УХ `DataProcessors/ПланированиеГрафикаПроизводства2_2/Forms/
    /// ПланированиеГрафикаЗаказа` `СрокиВыполнения` (`<Width>30</Width>`) and
    /// `150` on `Reports/МониторБюджетныхПроцессов/Forms/ФормаОтчета`
    /// `Результат` (`<Width>150</Width>`).
    ///
    /// Option member 2 is `Height`, default `10`: `10` on the 17 without the
    /// element, `5` on the same `СрокиВыполнения` (`<Height>5</Height>`) and
    /// `3` on `DataProcessors/ДиспетчированиеГрафикаПроизводства/Forms/
    /// ДиагностикаФормированияГрафика` `ДиаграммаГанта` (`<Height>3</Height>`).
    fn gantt_dimension(self, options: &[&str], slot: usize, default: &str) -> Option<String> {
        if self.gantt_short_option_revision {
            return None;
        }
        let value = options.get(slot)?.trim();
        (value != default && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    pub fn width(self, options: &[&str]) -> Option<String> {
        if self.kind == FormSpecialFieldKind::GanttChart {
            return self.gantt_dimension(options, 1, "50");
        }
        let value = options.get(1)?.trim();
        let is_non_default = match self.kind {
            FormSpecialFieldKind::ProgressBar | FormSpecialFieldKind::TrackBar => {
                value != "0" && value != "32"
            }
            FormSpecialFieldKind::Chart
            | FormSpecialFieldKind::GanttChart
            | FormSpecialFieldKind::Dendrogram => false,
        };
        (is_non_default && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    pub fn height(self, options: &[&str]) -> Option<String> {
        match self.kind {
            FormSpecialFieldKind::ProgressBar => Self::track_bar_dimension(options, 2, "1"),
            FormSpecialFieldKind::TrackBar => Self::track_bar_dimension(options, 2, "2"),
            FormSpecialFieldKind::GanttChart => self.gantt_dimension(options, 2, "10"),
            FormSpecialFieldKind::Chart | FormSpecialFieldKind::Dendrogram => None,
        }
    }

    pub fn min_value(self, options: &[&str]) -> Option<String> {
        match self.kind {
            FormSpecialFieldKind::ProgressBar | FormSpecialFieldKind::TrackBar => {
                Self::track_bar_dimension(options, 5, "0")
            }
            _ => None,
        }
    }

    pub fn min_width(self, options: &[&str]) -> Option<String> {
        (self.kind == FormSpecialFieldKind::ProgressBar)
            .then(|| Self::track_bar_dimension(options, 13, "0"))
            .flatten()
    }

    pub fn border_color_option_slot(self) -> Option<usize> {
        (self.kind == FormSpecialFieldKind::ProgressBar).then_some(10)
    }

    pub fn gantt_table_location(self, options: &[&str]) -> Option<&'static str> {
        if self.kind != FormSpecialFieldKind::GanttChart || self.gantt_short_option_revision {
            return None;
        }
        match options.get(11)?.trim() {
            "1" => Some("Left"),
            "2" => Some("Right"),
            "3" => Some("None"),
            _ => None,
        }
    }

    pub fn gantt_values_selection_mode(self, options: &[&str]) -> Option<&'static str> {
        if self.kind != FormSpecialFieldKind::GanttChart || self.gantt_short_option_revision {
            return None;
        }
        match options.get(12)?.trim() {
            "1" => Some("Multiple"),
            "2" => Some("Single"),
            "3" => Some("None"),
            _ => None,
        }
    }

    pub fn gantt_intervals_selection_mode(self, options: &[&str]) -> Option<&'static str> {
        if self.kind != FormSpecialFieldKind::GanttChart || self.gantt_short_option_revision {
            return None;
        }
        match options.get(13)?.trim() {
            "1" => Some("Multiple"),
            "2" => Some("Single"),
            "3" => Some("None"),
            _ => None,
        }
    }

    pub fn gantt_show_horizontal_lines_flag(self, options: &[&str]) -> Option<bool> {
        if self.kind != FormSpecialFieldKind::GanttChart || self.gantt_short_option_revision {
            return None;
        }
        match options.get(14)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn gantt_show_vertical_lines_flag(self, options: &[&str]) -> Option<bool> {
        if self.kind != FormSpecialFieldKind::GanttChart || self.gantt_short_option_revision {
            return None;
        }
        match options.get(15)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn step(self, options: &[&str]) -> Option<String> {
        (self.kind == FormSpecialFieldKind::TrackBar)
            .then(|| Self::track_bar_dimension(options, 7, "1"))
            .flatten()
    }

    pub fn large_step(self, options: &[&str]) -> Option<String> {
        (self.kind == FormSpecialFieldKind::TrackBar)
            .then(|| Self::track_bar_dimension(options, 9, "10"))
            .flatten()
    }

    pub fn marking_step(self, options: &[&str]) -> Option<String> {
        (self.kind == FormSpecialFieldKind::TrackBar)
            .then(|| Self::track_bar_dimension(options, 10, "5"))
            .flatten()
    }

    pub fn marking_appearance(self, options: &[&str]) -> Option<&'static str> {
        match (self.kind, options.get(11).map(|field| field.trim())) {
            (FormSpecialFieldKind::TrackBar, Some("0")) => Some("DontShow"),
            (FormSpecialFieldKind::TrackBar, Some("1")) => Some("TopLeft"),
            (FormSpecialFieldKind::TrackBar, Some("3")) => Some("BothSides"),
            _ => None,
        }
    }

    pub fn auto_max_width(self, options: &[&str]) -> Option<bool> {
        let slot = match self.kind {
            FormSpecialFieldKind::ProgressBar => 11,
            FormSpecialFieldKind::TrackBar => 13,
            // Gantt option member 6: `1` on every chart the platform writes no
            // `AutoMaxWidth` for, `0` on Монитор `Catalogs/Блокировки` whose
            // two charts publish `<AutoMaxWidth>false</AutoMaxWidth>`.
            FormSpecialFieldKind::GanttChart => 6,
            FormSpecialFieldKind::Chart | FormSpecialFieldKind::Dendrogram => return None,
        };
        (options.get(slot).map(|field| field.trim()) == Some("0")).then_some(false)
    }

    /// Progress-bar option member 14 and track-bar option member 16 carry
    /// `AutoMaxHeight` (`1` = default `true`, `0` = `false`). Measured
    /// identically on native 8.3.27.2214 and 8.5.1.1150.
    /// The revision-3 Gantt bag uses member 9: Src stores `0` where native
    /// XML publishes false, while the existing default bags store `1`.
    pub fn auto_max_height(self, options: &[&str]) -> Option<bool> {
        let slot = match self.kind {
            FormSpecialFieldKind::ProgressBar => 14,
            FormSpecialFieldKind::TrackBar => 16,
            FormSpecialFieldKind::GanttChart if !self.gantt_short_option_revision => 9,
            _ => return None,
        };
        (options.get(slot).map(|field| field.trim()) == Some("0")).then_some(false)
    }

    /// The progress bar keeps `HorizontalStretch` in the same option member the
    /// track bar does.  Over all 42 `ProgressBarField` records the export walks,
    /// member 3 is `1` on the 39 bars the platform writes no
    /// `<HorizontalStretch>` on and `0` on exactly the 3 that carry
    /// `<HorizontalStretch>false</HorizontalStretch>`; the member never carries
    /// any other value on this owner, so the raised state stays unread rather
    /// than guessed.
    pub fn horizontal_stretch(self, options: &[&str]) -> Option<bool> {
        match self.kind {
            FormSpecialFieldKind::TrackBar | FormSpecialFieldKind::ProgressBar
                if options.get(3).map(|field| field.trim()) == Some("0") =>
            {
                Some(false)
            }
            FormSpecialFieldKind::GanttChart => self.gantt_stretch(options, 3),
            _ => None,
        }
    }

    /// The Gantt chart's own stretch pair, option members 3 and 4. Over the 19
    /// revision-`3` items of the stand both read `1` on the 18 the platform
    /// writes neither element on, and both read `0` on the one that carries
    /// `<HorizontalStretch>false</HorizontalStretch>` and
    /// `<VerticalStretch>false</VerticalStretch>` -- ERP УХ
    /// `DataProcessors/ПланированиеГрафикаПроизводства2_2/Forms/
    /// ПланированиеГрафикаЗаказа` `СрокиВыполнения`. No other code occurs in
    /// either member, so the raised state stays unread rather than guessed.
    fn gantt_stretch(self, options: &[&str], slot: usize) -> Option<bool> {
        (!self.gantt_short_option_revision
            && options.get(slot).map(|field| field.trim()) == Some("0"))
        .then_some(false)
    }

    /// Option member 4 carries `VerticalStretch` on `ProgressBarField` and
    /// `TrackBarField` (`0` = default `false`, `1` = `true`), measured
    /// identically on native 8.3.27.2214 and 8.5.1.1150, and on `GanttChartField`
    /// (`1` = default `true`, `0` = `false`).
    pub fn vertical_stretch(self, options: &[&str]) -> Option<bool> {
        match self.kind {
            FormSpecialFieldKind::ProgressBar | FormSpecialFieldKind::TrackBar => {
                (options.get(4).map(|field| field.trim()) == Some("1")).then_some(true)
            }
            FormSpecialFieldKind::GanttChart => self.gantt_stretch(options, 4),
            FormSpecialFieldKind::Chart | FormSpecialFieldKind::Dendrogram => None,
        }
    }

    /// `ProgressBarField` option member 7 and `TrackBarField` option member 8
    /// carry `<Orientation>` (`0` = default `Horizontal`, `1` = `Vertical`).
    /// Measured identically on native 8.3.27.2214 and 8.5.1.1150.
    pub fn orientation(self, options: &[&str]) -> Option<&'static str> {
        let slot = match self.kind {
            FormSpecialFieldKind::ProgressBar => 7,
            FormSpecialFieldKind::TrackBar => 8,
            FormSpecialFieldKind::Chart
            | FormSpecialFieldKind::GanttChart
            | FormSpecialFieldKind::Dendrogram => return None,
        };
        (options.get(slot).map(|field| field.trim()) == Some("1")).then_some("Vertical")
    }

    /// Slot 53 belongs to the shared wrapper-`37` field layout, not to any
    /// kind-specific option tuple. Census of all 215 special fields in the
    /// eight native stand trees (`148` progress bars, `27` track bars, `23`
    /// charts and `17` Gantt charts) makes the ordinary three-code table a
    /// total function of the platform answer: raw `3` on the 214 items with no
    /// element and raw `1` on exactly the mobile chart written
    /// `<GroupHorizontalAlign>Center</GroupHorizontalAlign>`, with no mismatch.
    pub fn group_horizontal_align(self, fields: &[&str]) -> Option<FormFieldGroupHorizontalAlign> {
        FormFieldGroupHorizontalAlign::from_raw_value(fields.get(53 + self.top_level_offset)?)
    }

    /// Slot 54 is the shared alignment slot of the 59-field field layout, so it
    /// goes through the shared table.  Pinning it to raw `1` had made the reader
    /// answer `Center` for an ordinal the corpus never carries here while
    /// answering nothing for the one progress bar that does carry the property -
    /// raw `2`, which the platform writes as `Bottom`.
    pub fn group_vertical_align(self, fields: &[&str]) -> Option<&'static str> {
        match self.kind {
            FormSpecialFieldKind::ProgressBar => form_group_vertical_align_xml(fields.get(54)?),
            // The same shared slot on the Gantt chart: Монитор
            // `Catalogs/Блокировки/Forms/ФормаЭлемента` stores `1` and the
            // platform writes `Center`.
            FormSpecialFieldKind::GanttChart => {
                form_group_vertical_align_xml(fields.get(54 + self.top_level_offset)?)
            }
            _ => None,
        }
    }

    /// Progress-bar option member 12 is its `MaxWidth`: `40` on the one
    /// 8.5.1.1150 BSP bar written `<MaxWidth>40</MaxWidth>`, `0` on the 20
    /// others (the member beside `AutoMaxWidth`, as on the other kinds).
    pub fn max_width(self, options: &[&str]) -> Option<String> {
        // The track bar keeps its cap in member 14, behind the `AutoMaxWidth`
        // flag at 13 (1C:Документооборот `ТочностьПоискаРегулирование`:
        // `...,{3,4,{0}},0,20,0,1,0}` writes `<AutoMaxWidth>false` and
        // `<MaxWidth>20`); `0` is unwritten.
        let slot = match self.kind {
            FormSpecialFieldKind::ProgressBar => 12,
            FormSpecialFieldKind::TrackBar => 14,
            FormSpecialFieldKind::GanttChart if !self.gantt_short_option_revision => 7,
            _ => return None,
        };
        let value = options.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    pub fn max_height(self, options: &[&str]) -> Option<String> {
        let slot = match self.kind {
            FormSpecialFieldKind::ProgressBar => 15,
            FormSpecialFieldKind::GanttChart if !self.gantt_short_option_revision => 10,
            _ => return None,
        };
        let value = options.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }

    pub fn max_value(self, options: &[&str]) -> Option<String> {
        match self.kind {
            FormSpecialFieldKind::ProgressBar | FormSpecialFieldKind::TrackBar => {
                Self::track_bar_dimension(options, 6, "100")
            }
            FormSpecialFieldKind::Chart
            | FormSpecialFieldKind::GanttChart
            | FormSpecialFieldKind::Dendrogram => None,
        }
    }

    pub fn show_percent(self, options: &[&str]) -> Option<bool> {
        matches!(
            (self.kind, options.get(9).map(|field| field.trim())),
            (FormSpecialFieldKind::ProgressBar, Some("1"))
        )
        .then_some(true)
    }

    /// Progress-bar option member 8 is its representation code. Across all
    /// 149 wrapper-`37` progress bars in the eight corpora it is `1` on the
    /// 148 bars with no XML property and `0` on the sole bar whose native XML
    /// says `Broken`. Other codes remain unread.
    pub fn representation(self, options: &[&str]) -> Option<&'static str> {
        match (self.kind, options.get(8).map(|field| field.trim())) {
            (FormSpecialFieldKind::ProgressBar, Some("0")) => Some("Broken"),
            (FormSpecialFieldKind::ProgressBar, Some("2")) => Some("BrokenTilt"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormTooltipRepresentationItemKind {
    UsualGroup,
    Popup,
    ColumnGroup,
    Pages,
    Page,
    ButtonGroup,
    Table,
    LabelDecoration,
    PictureDecoration,
    LabelField,
    InputField,
    CheckBoxField,
    PictureField,
    RadioButtonField,
    CalendarField,
    ProgressBarField,
    TrackBarField,
    ChartField,
    SpreadSheetDocumentField,
    HTMLDocumentField,
    FormattedDocumentField,
    TextDocumentField,
    CommandBar,
    Button,
    Other,
}

impl FormTooltipRepresentationItemKind {
    fn from_xml_tag(tag: &str) -> Self {
        match tag {
            "UsualGroup" => Self::UsualGroup,
            "Popup" => Self::Popup,
            "ColumnGroup" => Self::ColumnGroup,
            "Pages" => Self::Pages,
            "Page" => Self::Page,
            "ButtonGroup" => Self::ButtonGroup,
            "Table" => Self::Table,
            "LabelDecoration" => Self::LabelDecoration,
            "PictureDecoration" => Self::PictureDecoration,
            "LabelField" => Self::LabelField,
            "InputField" => Self::InputField,
            "CheckBoxField" => Self::CheckBoxField,
            "PictureField" => Self::PictureField,
            "RadioButtonField" => Self::RadioButtonField,
            "CalendarField" => Self::CalendarField,
            "ProgressBarField" => Self::ProgressBarField,
            "TrackBarField" => Self::TrackBarField,
            // The Gantt chart and Dendrogram fields write the property where the chart does.
            "ChartField" | "GanttChartField" | "DendrogramField" => Self::ChartField,
            "SpreadSheetDocumentField" => Self::SpreadSheetDocumentField,
            "HTMLDocumentField" => Self::HTMLDocumentField,
            "FormattedDocumentField" => Self::FormattedDocumentField,
            "TextDocumentField" => Self::TextDocumentField,
            "CommandBar" => Self::CommandBar,
            "Button" => Self::Button,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTooltipRepresentationXmlOrder {
    UsualGroupHeader,
    DecorationHeader,
    FieldProperties,
    FieldPropertiesBeforeCommandSet,
    ButtonGroupHeader,
    AfterTitle,
    CommandBarHeader,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormTooltipRepresentationSchema {
    slot: usize,
}

impl FormTooltipRepresentationSchema {
    pub const fn slot(self) -> usize {
        self.slot
    }
}

pub fn form_tooltip_representation_schema(
    wrapper: &str,
    field_count: usize,
    item_tag: &str,
    direct_discriminator: Option<&str>,
) -> Option<FormTooltipRepresentationSchema> {
    if let Some(schema) = FormDecorationHeaderSchema::from_raw_layout(
        wrapper,
        field_count,
        item_tag,
        direct_discriminator,
    ) {
        return Some(FormTooltipRepresentationSchema {
            slot: schema.tooltip_representation_slot(),
        });
    }
    let item_kind = FormTooltipRepresentationItemKind::from_xml_tag(item_tag);
    if wrapper == "22" && field_count >= 30 && (field_count - 30).is_multiple_of(2) {
        let admitted = matches!(
            (item_kind, direct_discriminator),
            (FormTooltipRepresentationItemKind::Popup, Some("1"))
                | (FormTooltipRepresentationItemKind::ColumnGroup, Some("2"))
                | (FormTooltipRepresentationItemKind::Pages, Some("3"))
                | (FormTooltipRepresentationItemKind::Page, Some("4"))
                // `UsualGroup` obeys the same `field_count - 7` rule as its
                // sibling grouping controls; it used to be admitted through a
                // whitelist of the four shortest field counts (30, 32, 34, 36
                // -> 23, 25, 27, 29), which is that very rule spelled out four
                // times, so every longer group silently lost the property.  UT
                // 11.5.27.75, all 26 672 traced `UsualGroup` items: reverse
                // offset 7 is a total function of the platform answer -- `0` on
                // the 26 260 that carry nothing and `1`..`8` on the 412 that
                // carry `None`, `Balloon`, `Button`, `ShowAuto`, `ShowTop`,
                // `ShowLeft`, `ShowBottom` and `ShowRight`, with no code
                // mapping to two answers.
                | (FormTooltipRepresentationItemKind::UsualGroup, Some("5"))
                | (FormTooltipRepresentationItemKind::ButtonGroup, Some("6"))
                // A `CommandBar` is the wrapper-`22` item the same discriminator
                // slot codes `0`, and it obeys the very same `field_count - 7`
                // rule; it was simply never admitted.  UT 11.5.27.75, all 1 842
                // native command bars: reverse offset 7 reads `1` on exactly the
                // 3 the platform answers `<ToolTipRepresentation>None`, and `0`
                // on the other 1 839.  Reverse offset 8 reads `1` on 1 841 of
                // them, so the neighbouring slot is excluded outright rather
                // than merely unpreferred.
                | (FormTooltipRepresentationItemKind::CommandBar, Some("0"))
        );
        if admitted {
            return Some(FormTooltipRepresentationSchema {
                slot: field_count.checked_sub(7)?,
            });
        }
    }
    // A wrapper-`37` field carries its `ToolTipRepresentation` code at reverse
    // offset 9, not at the absolute slot 50 a 59-member record happens to spell
    // it in.  The record grows by one member when the item carries an extended
    // top-level head (`form_input_field_top_level_offset`), which also moves the
    // kind discriminator off slot 5 -- so the pairing this arm used to demand
    // could never match a 60-member record, and every such field silently lost
    // the property.  The kind alone decides admission here because
    // `form_child_item_tag` already derives the tag from that very
    // discriminator, read at its shifted position.
    //
    // Evidence, UT 11.5.27.75 native tree: at reverse offset 9 the 60-member
    // records answer non-`Omit` on exactly 16 items, and the platform prints
    // exactly those 16, value for value (`Button` 4, `ShowBottom` 8,
    // `ShowRight` 3, `Balloon` 1); the 59-member records keep the reading the
    // absolute slot 50 already gave them.  The same offset carries the two
    // document-field kinds the whitelist never named: it answers `None` on
    // exactly the 4 `HTMLDocumentField` and 2 `SpreadSheetDocumentField` items
    // the platform answers `None` on, and `Omit` on the other 172 and 220.
    if wrapper == "37"
        && matches!(
            item_kind,
            FormTooltipRepresentationItemKind::LabelField
                | FormTooltipRepresentationItemKind::InputField
                | FormTooltipRepresentationItemKind::CheckBoxField
                | FormTooltipRepresentationItemKind::PictureField
                | FormTooltipRepresentationItemKind::RadioButtonField
                | FormTooltipRepresentationItemKind::CalendarField
                | FormTooltipRepresentationItemKind::ProgressBarField
                | FormTooltipRepresentationItemKind::TrackBarField
                | FormTooltipRepresentationItemKind::ChartField
                | FormTooltipRepresentationItemKind::SpreadSheetDocumentField
                | FormTooltipRepresentationItemKind::HTMLDocumentField
                | FormTooltipRepresentationItemKind::FormattedDocumentField
                // A `TextDocumentField` is the third document-field kind the
                // whitelist never named, and it reads the same offset.
                // Evidence, ERP УХ 3.3.3.3: the native tree carries 140 of
                // them and prints `<ToolTipRepresentation>` on exactly 2 --
                // both `Button`, both in
                // `Catalogs/РасширенияПанелиНалоговогоМониторинга/Forms/ФормаЭлемента`
                // -- whose 60-member records read `3` (`Button`) at reverse
                // offset 9, while the 59-member records of
                // `DataProcessors/НастройкаОтраженияДокументовВРеглУчете/Forms/ТестированиеПроводок`,
                // which print nothing, read `0` (`Omit`) at the same offset.
                | FormTooltipRepresentationItemKind::TextDocumentField
        )
    {
        return Some(FormTooltipRepresentationSchema {
            slot: field_count.checked_sub(9)?,
        });
    }
    let slot = match (wrapper, field_count, item_kind, direct_discriminator) {
        ("31", 52, FormTooltipRepresentationItemKind::Button, _) => 30,
        // The prefixed `Button` record is the same record one slot later.
        ("31", 53, FormTooltipRepresentationItemKind::Button, _) => 31,
        _ => return None,
    };
    Some(FormTooltipRepresentationSchema { slot })
}

pub fn form_tooltip_representation_xml_order(
    item_tag: &str,
) -> Option<FormTooltipRepresentationXmlOrder> {
    match FormTooltipRepresentationItemKind::from_xml_tag(item_tag) {
        FormTooltipRepresentationItemKind::UsualGroup => {
            Some(FormTooltipRepresentationXmlOrder::UsualGroupHeader)
        }
        FormTooltipRepresentationItemKind::Popup | FormTooltipRepresentationItemKind::Pages => {
            Some(FormTooltipRepresentationXmlOrder::AfterTitle)
        }
        FormTooltipRepresentationItemKind::ButtonGroup => {
            Some(FormTooltipRepresentationXmlOrder::ButtonGroupHeader)
        }
        // A command bar writes the property directly behind its title block and
        // ahead of its own geometry run, which is one site earlier than
        // `AfterTitle`: that site sits behind `Width`, `Height`,
        // `HorizontalStretch`, `VerticalStretch` and the two group alignments.
        //
        // Census over the native `Form.xml` of all eight stand corpora, every
        // `<CommandBar>` element (9 613 of them, 17 carrying the property):
        // `<ToolTipRepresentation>` trails `Title` (17), `ToolTip` (2) and
        // `Visible` (1), and leads `HorizontalStretch` (2),
        // `HorizontalLocation` (6), `ChildItems` (16) and `ExtendedTooltip`
        // (17). No pair is counted in both directions, and the property never
        // shares a command bar with `Width`, `Height`, `VerticalStretch`,
        // `GroupHorizontalAlign` or `GroupVerticalAlign`, so the move past them
        // is unconstrained. The earlier placement came from a census of three
        // command bars, none of which carried `HorizontalStretch`.
        FormTooltipRepresentationItemKind::CommandBar => {
            Some(FormTooltipRepresentationXmlOrder::CommandBarHeader)
        }
        FormTooltipRepresentationItemKind::ColumnGroup => {
            Some(FormTooltipRepresentationXmlOrder::FieldProperties)
        }
        FormTooltipRepresentationItemKind::Page | FormTooltipRepresentationItemKind::Table => None,
        FormTooltipRepresentationItemKind::LabelDecoration
        | FormTooltipRepresentationItemKind::PictureDecoration => {
            Some(FormTooltipRepresentationXmlOrder::DecorationHeader)
        }
        FormTooltipRepresentationItemKind::LabelField
        | FormTooltipRepresentationItemKind::InputField
        | FormTooltipRepresentationItemKind::CheckBoxField
        | FormTooltipRepresentationItemKind::PictureField
        | FormTooltipRepresentationItemKind::RadioButtonField
        | FormTooltipRepresentationItemKind::CalendarField
        | FormTooltipRepresentationItemKind::ProgressBarField
        | FormTooltipRepresentationItemKind::TrackBarField
        | FormTooltipRepresentationItemKind::ChartField
        // An `HTMLDocumentField` places it exactly where its sibling fields
        // do: behind `DataPath`/`SkipOnInput`/`TitleLocation` and ahead of the
        // geometry run (`Width`, `Height`, `MaxHeight`), `BorderColor`,
        // `ContextMenu` and `ExtendedTooltip`.
        | FormTooltipRepresentationItemKind::HTMLDocumentField
        // A `TextDocumentField` writes it at the same site: both native
        // occurrences trail `DataPath` and `ToolTip` and lead `Height`,
        // `ContextMenu` and `ExtendedTooltip`.
        | FormTooltipRepresentationItemKind::TextDocumentField
        | FormTooltipRepresentationItemKind::FormattedDocumentField => {
            Some(FormTooltipRepresentationXmlOrder::FieldProperties)
        }
        // A `SpreadSheetDocumentField` writes it one step earlier, ahead of its
        // own `CommandSet`: both native spreadsheet fields that carry the
        // property carry a command set too, and both write `DataPath`,
        // `TitleLocation`, `ToolTipRepresentation`, `CommandSet`,
        // `SelectionShowMode`, `ContextMenu`, `ExtendedTooltip` in that order.
        // (A `Table` writes the two the other way round, on all 18 that carry
        // both, but it has its own ordered property list.)
        FormTooltipRepresentationItemKind::SpreadSheetDocumentField => {
            Some(FormTooltipRepresentationXmlOrder::FieldPropertiesBeforeCommandSet)
        }
        FormTooltipRepresentationItemKind::Button => {
            Some(FormTooltipRepresentationXmlOrder::AfterTitle)
        }
        FormTooltipRepresentationItemKind::Other => None,
    }
}

pub fn form_tooltip_representation_supports_xml_tag(item_tag: &str) -> bool {
    !matches!(
        FormTooltipRepresentationItemKind::from_xml_tag(item_tag),
        FormTooltipRepresentationItemKind::Other
    )
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTooltipRepresentation {
    Omit,
    None,
    Balloon,
    Button,
    ShowAuto,
    ShowTop,
    ShowLeft,
    ShowBottom,
    ShowRight,
}

impl FormTooltipRepresentation {
    pub fn from_raw_scalar(value: &str) -> Option<Self> {
        match value {
            "0" => Some(Self::Omit),
            "1" => Some(Self::None),
            "2" => Some(Self::Balloon),
            "3" => Some(Self::Button),
            "4" => Some(Self::ShowAuto),
            "5" => Some(Self::ShowTop),
            "6" => Some(Self::ShowLeft),
            "7" => Some(Self::ShowBottom),
            "8" => Some(Self::ShowRight),
            _ => None,
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "None" => Some(Self::None),
            "Balloon" => Some(Self::Balloon),
            "Button" => Some(Self::Button),
            "ShowAuto" => Some(Self::ShowAuto),
            "ShowTop" => Some(Self::ShowTop),
            "ShowLeft" => Some(Self::ShowLeft),
            "ShowBottom" => Some(Self::ShowBottom),
            "ShowRight" => Some(Self::ShowRight),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Omit => "0",
            Self::None => "1",
            Self::Balloon => "2",
            Self::Button => "3",
            Self::ShowAuto => "4",
            Self::ShowTop => "5",
            Self::ShowLeft => "6",
            Self::ShowBottom => "7",
            Self::ShowRight => "8",
        }
    }

    const fn xml_value(self) -> Option<&'static str> {
        match self {
            Self::Omit => None,
            Self::None => Some("None"),
            Self::Balloon => Some("Balloon"),
            Self::Button => Some("Button"),
            Self::ShowAuto => Some("ShowAuto"),
            Self::ShowTop => Some("ShowTop"),
            Self::ShowLeft => Some("ShowLeft"),
            Self::ShowBottom => Some("ShowBottom"),
            Self::ShowRight => Some("ShowRight"),
        }
    }
}

pub fn decode_form_tooltip_representation(value: &str) -> Option<&'static str> {
    FormTooltipRepresentation::from_raw_scalar(value)?.xml_value()
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormInputFieldXmlProperty {
    DropListButton,
    ChoiceButton,
    ChoiceButtonRepresentation,
    ClearButton,
    SpinButton,
    OpenButton,
    CreateButton,
    ChoiceListButton,
}

pub const FORM_INPUT_FIELD_BUTTON_XML_ORDER: &[FormInputFieldXmlProperty] = &[
    FormInputFieldXmlProperty::DropListButton,
    FormInputFieldXmlProperty::ChoiceButton,
    FormInputFieldXmlProperty::ChoiceButtonRepresentation,
    FormInputFieldXmlProperty::ClearButton,
    FormInputFieldXmlProperty::SpinButton,
    FormInputFieldXmlProperty::OpenButton,
    FormInputFieldXmlProperty::CreateButton,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormInputFieldTailXmlProperty {
    MultipleValuesFont,
    MultipleValuesBackColor,
    MultipleValuesHyperlink,
    MultipleValueDataPath,
    MultipleValuePictureDataPath,
    MultipleValuePresentDataPath,
    AllowInputEmptyMultipleValues,
    AllowMultipleValuesDuplicates,
    ListChoiceMode,
    ShowCheckBoxesInDropList,
    ExtendedEditMultipleValues,
    AutoMarkIncomplete,
}

pub const FORM_INPUT_FIELD_TAIL_XML_ORDER: &[FormInputFieldTailXmlProperty] = &[
    // `AllowInputEmptyMultipleValues` opens the tail: the one native item that
    // carries it puts it behind `DataPath`, `EditMode`, `Width` and
    // `HorizontalStretch` and ahead of `ExtendedEditMultipleValues`,
    // `ChoiceFoldersAndItems`, `ContextMenu` and `ExtendedTooltip`.
    FormInputFieldTailXmlProperty::AllowInputEmptyMultipleValues,
    // `AllowMultipleValuesDuplicates` trails `AllowInputEmptyMultipleValues`
    // and leads `ExtendedEditMultipleValues`, `ShowCheckBoxesInDropList`, and
    // `MultipleValuesHyperlink` (measured on native 8.3.27.2214 and 8.5.1.1150).
    FormInputFieldTailXmlProperty::AllowMultipleValuesDuplicates,
    FormInputFieldTailXmlProperty::ListChoiceMode,
    // The multiple-value editor's own look leads its `ExtendedEdit` switch.
    // Документооборот КОРП 3.0.21.3 is the only stand corpus that writes any
    // of these, and it writes them in exactly one order: `MultipleValuesFont`
    // (5 items) leads `MultipleValuesBackColor` (1),
    // `ExtendedEditMultipleValues` (2), `MultipleValueDataPath` (5),
    // `MultipleValuePictureDataPath` (1), `MultipleValuePresentDataPath` (4)
    // and `TextEdit` (5); `MultipleValuesHyperlink` (2) trails
    // `ExtendedEditMultipleValues` (2) and leads `MultipleValueDataPath` (2);
    // and the picture path sits between the value path (1) and the
    // presentation path (1).  No pair is counted both ways.
    FormInputFieldTailXmlProperty::MultipleValuesFont,
    FormInputFieldTailXmlProperty::MultipleValuesBackColor,
    FormInputFieldTailXmlProperty::ExtendedEditMultipleValues,
    FormInputFieldTailXmlProperty::MultipleValuesHyperlink,
    // `ShowCheckBoxesInDropList` trails `ListChoiceMode` (4),
    // `ExtendedEditMultipleValues` (2), `ExtendedEdit` (2), `ClearButton` (6),
    // `ChoiceButton` (3), `OpenButton` (2), `CreateButton` (1),
    // `DropListButton` (1), `MaxWidth` (5), `AutoMaxWidth` (3), `Width` (3),
    // `HorizontalStretch` (3), `Title` (3), `TitleLocation` (7),
    // `ToolTipRepresentation` (2) and `DataPath` (8), and leads `ChooseType`
    // (4), `TextEdit` (3), `InputHint` (3), `ChoiceList` (2), `ContextMenu`
    // (8), `ExtendedTooltip` (8) and `Events` (8), over all eight native stand
    // trees with no pair counted both ways.  The UT 11.5.27.75 census that
    // first placed it saw neither of the two items that carry
    // `ExtendedEditMultipleValues` beside it, so it took the slot ahead of it.
    // It never shares an item with `AllowInputEmptyMultipleValues` or the two
    // multiple-value paths, so those orders stay unobserved.
    FormInputFieldTailXmlProperty::ShowCheckBoxesInDropList,
    // The two multiple-value bound paths trail `ExtendedEditMultipleValues`,
    // `ChoiceButton` and `DataPath` and precede `ContextMenu`, `ExtendedTooltip`
    // and `Events`, and the value path precedes the presentation path, on all 3
    // native items that carry them.
    FormInputFieldTailXmlProperty::MultipleValueDataPath,
    FormInputFieldTailXmlProperty::MultipleValuePictureDataPath,
    FormInputFieldTailXmlProperty::MultipleValuePresentDataPath,
    FormInputFieldTailXmlProperty::AutoMarkIncomplete,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableXmlProperty {
    Representation,
    HeaderHeight,
    VerticalScrollBar,
    TitleLocation,
    UserVisible,
    Visible,
    CommandBarLocation,
    Enabled,
    Autofill,
    ReadOnly,
    SkipOnInput,
    DefaultItem,
    ChangeRowSet,
    ChangeRowOrder,
    Width,
    AutoMaxWidth,
    MaxWidth,
    Height,
    AutoMaxHeight,
    MaxHeight,
    HeightInTableRows,
    ChoiceMode,
    MultipleChoice,
    RowInputMode,
    SelectionMode,
    RowSelectionMode,
    Header,
    Footer,
    HorizontalScrollBar,
    HorizontalLines,
    VerticalLines,
    UseAlternationRowColor,
    AutoInsertNewRow,
    AutoAddIncomplete,
    AutoMarkIncomplete,
    HeightControlVariant,
    AutoMaxRowsCount,
    MaxRowsCount,
    TitleHeight,
    FooterHeight,
    Output,
    SearchOnInput,
    InitialListView,
    InitialTreeView,
    HorizontalStretch,
    VerticalStretch,
    EnableStartDrag,
    EnableDrag,
    FileDragMode,
    DataPath,
    RowPictureDataPath,
    RowsPicture,
    BackColor,
    TextColor,
    BorderColor,
    Title,
    TitleFont,
    Font,
    Shortcut,
    CommandSet,
    BehaviorOnHorizontalCompression,
    CurrentRowUse,
    ToolTip,
    ToolTipRepresentation,
    SearchStringLocation,
    ViewStatusLocation,
    SearchControlLocation,
    GroupHorizontalAlign,
    GroupVerticalAlign,
    RefreshRequest,
    AutoRefresh,
    AutoRefreshPeriod,
    Period,
    ChoiceFoldersAndItems,
    RestoreCurrentRow,
    TopLevelParent,
    ShowRoot,
    AllowRootChoice,
    UpdateOnDataChange,
    UserSettingsGroup,
    AllowGettingCurrentRowURL,
}

// Table head member 8 (table-head-20260921). The native omission probe
// confirms Auto's code, None and Top. Bottom comes from the head model.
const TABLE_COMMAND_BAR_LOCATIONS: [(&str, &str); 4] =
    [("None", "0"), ("Auto", "1"), ("Top", "2"), ("Bottom", "3")];

pub fn normalize_form_table_command_bar_location_xml(value: &str) -> Option<&'static str> {
    TABLE_COMMAND_BAR_LOCATIONS
        .into_iter()
        .find_map(|(name, _)| (value == name).then_some(name))
}

pub fn encode_form_table_command_bar_location(value: &str) -> Option<&'static str> {
    TABLE_COMMAND_BAR_LOCATIONS
        .into_iter()
        .find_map(|(name, code)| (value == name).then_some(code))
}

pub const FORM_TABLE_XML_ORDER: &[FormTableXmlProperty] = &[
    FormTableXmlProperty::Representation,
    // Native `Table` bodies run `Visible` -> `UserVisible` -> `TitleLocation`
    // (UT 11.5.27.75 native tree: Visible<UserVisible 2, Visible<TitleLocation 1,
    // UserVisible<TitleLocation 1, no counter-example).
    FormTableXmlProperty::Visible,
    FormTableXmlProperty::UserVisible,
    FormTableXmlProperty::TitleLocation,
    // `TitleHeight` sits at the head of the table body: on all 5 native tables
    // that carry it, only `Representation` (2) and `TitleLocation` (1) precede
    // it, and it leads `ChangeRowSet` (2), `ChangeRowOrder` (1), `DefaultItem`
    // (1), `ReadOnly` (1), `HeaderHeight` (1), `RowSelectionMode` (1),
    // `UseAlternationRowColor` (5), `AutoInsertNewRow` (1), `EnableStartDrag`
    // (5), `DataPath` (5), `Title` (3) and `CommandSet` (2), with no pair
    // counted both ways.
    FormTableXmlProperty::TitleHeight,
    FormTableXmlProperty::CommandBarLocation,
    // `Enabled` opens the table's property run behind `Representation` (2) and
    // `CommandBarLocation` (2) and ahead of `ReadOnly` (1), `SelectionMode` (1),
    // `AutoInsertNewRow` (3), `FileDragMode` (3), `EnableDrag` (3),
    // `EnableStartDrag` (3), `RowFilter` (3), `DataPath` (3), `Title` (2) and
    // the three search/status locations (1 each), on all 3 native tables that
    // carry it, with no pair counted both ways.
    //
    // `Autofill` leads it: over all eight native stand trees the platform
    // writes `Autofill` before `Enabled` on the 3 tables that carry both, and
    // never the other way round. `Autofill` also leads `ReadOnly` (22) and
    // `SkipOnInput` (200) there, so it takes the slot ahead of `Enabled`
    // rather than between `Enabled` and `ReadOnly`.
    FormTableXmlProperty::Autofill,
    FormTableXmlProperty::Enabled,
    FormTableXmlProperty::ReadOnly,
    FormTableXmlProperty::SkipOnInput,
    FormTableXmlProperty::DefaultItem,
    FormTableXmlProperty::ChangeRowSet,
    FormTableXmlProperty::ChangeRowOrder,
    // The two caps sit inside the table's own geometry run, each directly
    // behind the auto flag it bounds, and not down in the shared visual tail
    // where every other table property had already been written.  UT
    // 11.5.27.75 native tree, 4 543 `Table` instances: `MaxWidth` (44) trails
    // `AutoMaxWidth` (36), `Width` (19), `ReadOnly` (19), `ChangeRowSet` (16),
    // `ChangeRowOrder` (16) and `CommandBarLocation` (14) and leads `Height`
    // (2), `AutoMaxHeight` (3), `MaxHeight` (3), `HeightInTableRows` (6),
    // `Header` (23), `AutoInsertNewRow` (27), `EnableStartDrag` (28),
    // `DataPath` (44), `Title` (18) and `CommandSet` (19); `MaxHeight` (34)
    // trails `AutoMaxHeight` (20), `Height` (7), `AutoMaxWidth` (6) and
    // `MaxWidth` (3) and leads `HeightInTableRows` (8), `Header` (21),
    // `AutoInsertNewRow` (21), `EnableStartDrag` (24), `DataPath` (34) and
    // `Title` (12).  No pair is observed in both directions.
    FormTableXmlProperty::Width,
    FormTableXmlProperty::AutoMaxWidth,
    FormTableXmlProperty::MaxWidth,
    FormTableXmlProperty::Height,
    FormTableXmlProperty::AutoMaxHeight,
    FormTableXmlProperty::MaxHeight,
    FormTableXmlProperty::HeightInTableRows,
    // The row-count trio closes the table's own height run.  UT 11.5.27.75
    // native tree: `HeightControlVariant` (43 owners) trails `HeightInTableRows`
    // (6), `AutoMaxHeight` (6), `MaxHeight` (4), `Height` (4), `MaxWidth` (12),
    // `AutoMaxWidth` (16), `Width` (9), `CommandBarLocation` (16), `ReadOnly`
    // (18), `ChangeRowSet` (18), `ChangeRowOrder` (19), `SkipOnInput` (5),
    // `TitleLocation` (4), `DefaultItem` (2), `UserVisible` (1), `Autofill` (1)
    // and `Representation` (40), and leads `AutoMaxRowsCount` (11),
    // `MaxRowsCount` (8), `Header` (20), `ChoiceMode` (1), `SelectionMode` (2),
    // `RowSelectionMode` (9), `HorizontalScrollBar` (5), `HorizontalLines` (10),
    // `VerticalLines` (10), `UseAlternationRowColor` (7), `Footer` (2),
    // `AutoInsertNewRow` (26) and `DataPath` (43).  `AutoMaxRowsCount` (35)
    // leads `MaxRowsCount` (17), and `MaxRowsCount` (27) leads `ChoiceMode` (1),
    // `SelectionMode` (6), `Header` (8) and `DataPath` (27).  No pair is
    // observed in both directions.
    FormTableXmlProperty::HeightControlVariant,
    FormTableXmlProperty::AutoMaxRowsCount,
    FormTableXmlProperty::MaxRowsCount,
    FormTableXmlProperty::ChoiceMode,
    FormTableXmlProperty::MultipleChoice,
    FormTableXmlProperty::RowInputMode,
    FormTableXmlProperty::SelectionMode,
    FormTableXmlProperty::RowSelectionMode,
    FormTableXmlProperty::Header,
    // The two header/footer switches and their two heights run
    // `Header HeaderHeight Footer FooterHeight`, ahead of the scrollbar and
    // line run, not inside it.  Census over all eight native stand trees, with
    // no pair counted both ways anywhere: `HeaderHeight` precedes `Footer` (9),
    // `HorizontalScrollBar` (1), `HorizontalLines` (2), `VerticalLines` (3),
    // `UseAlternationRowColor` (62), `Title` (87) and `CommandSet` (78);
    // `Footer` precedes `FooterHeight` (4), `HorizontalScrollBar` (1),
    // `HorizontalLines` (4), `VerticalLines` (4), `UseAlternationRowColor`
    // (25), `Title` (170), `TitleFont` (8), `TitleTextColor` (7) and
    // `CommandSet` (62); `FooterHeight` precedes `HorizontalScrollBar` (6),
    // `HorizontalLines` (9), `VerticalLines` (9), `Title` (20) and `CommandSet`
    // (20).  Reading the heights as members of the line run is what put
    // `HeaderHeight` and `Footer` behind `VerticalLines`.
    FormTableXmlProperty::HeaderHeight,
    FormTableXmlProperty::Footer,
    FormTableXmlProperty::FooterHeight,
    FormTableXmlProperty::HorizontalScrollBar,
    // `VerticalScrollBar` trails `HorizontalScrollBar` (4), `Header` (13),
    // `ChangeRowOrder` (7), `SkipOnInput` (3), `SelectionMode` (2) and
    // `ChoiceMode` (2) and precedes `HorizontalLines` (7),
    // `UseAlternationRowColor` and `AutoInsertNewRow`, with no counter-example.
    FormTableXmlProperty::VerticalScrollBar,
    FormTableXmlProperty::HorizontalLines,
    FormTableXmlProperty::VerticalLines,
    FormTableXmlProperty::UseAlternationRowColor,
    FormTableXmlProperty::AutoInsertNewRow,
    FormTableXmlProperty::AutoAddIncomplete,
    FormTableXmlProperty::AutoMarkIncomplete,
    FormTableXmlProperty::SearchOnInput,
    FormTableXmlProperty::InitialListView,
    FormTableXmlProperty::InitialTreeView,
    // `Output` closes the behaviour run: on all 6 native tables that carry it,
    // it trails `Representation` (6), `ReadOnly` (6), `InitialListView` (6),
    // `ChangeRowSet` (6), `ChangeRowOrder` (6), `SkipOnInput` (5),
    // `UseAlternationRowColor` (3), `SelectionMode` (3), `HorizontalLines` (2),
    // `HeightInTableRows` (2), `Header` (2), `CommandBarLocation` (2) and, once
    // each, `VerticalScrollBar`, `VerticalLines`, `TitleLocation`,
    // `SearchOnInput`, `MaxWidth`, `MaxRowsCount`, `InitialTreeView`,
    // `HorizontalScrollBar`, `AutoMaxRowsCount`, `AutoMarkIncomplete`,
    // `AutoInsertNewRow` and `AutoAddIncomplete`; it leads `VerticalStretch`
    // (1), `EnableStartDrag` (1), `EnableDrag` (1), `FileDragMode` (5),
    // `DataPath` (6), `RowPictureDataPath` (4), `RowsPicture` (4), `BackColor`
    // (1), `BorderColor` (5), `Title` (5), `CommandSet` (5),
    // `ToolTipRepresentation` (2), the three locations (2 each),
    // `CurrentRowUse` (1), `RowFilter` (5), `Events` (5) and `ChildItems` (6).
    FormTableXmlProperty::Output,
    // The stretch pair closes the layout run and opens the drag run.  Same
    // native tree: `HorizontalStretch` (35) trails `Header` (25),
    // `AutoInsertNewRow` (20), `HorizontalLines` (18), `VerticalLines` (16),
    // `AutoMaxHeight` (13), `MaxHeight` (10), `InitialTreeView` (10),
    // `MaxWidth` (5), `AutoAddIncomplete` (4), `UseAlternationRowColor` (3),
    // `InitialListView` (2) and `AutoMarkIncomplete` (2) and leads
    // `VerticalStretch` (17), `EnableStartDrag` (18), `EnableDrag` (18),
    // `FileDragMode` (18), `DataPath` (35), `RowPictureDataPath` (9), `Title`
    // (16) and `CommandSet` (13); `VerticalStretch` (53) trails
    // `AutoInsertNewRow` (32), `Header` (25), `HorizontalStretch` (17),
    // `AutoMaxHeight` (11), `MaxHeight` (8), `InitialTreeView` (3),
    // `AutoAddIncomplete` (2) and `InitialListView` (1) and leads
    // `EnableStartDrag` (39), `EnableDrag` (41), `FileDragMode` (26),
    // `DataPath` (53), `Title` (27) and `CommandSet` (20).  `SearchOnInput`
    // never shares a table with either, so it keeps its place ahead of them.
    FormTableXmlProperty::HorizontalStretch,
    FormTableXmlProperty::VerticalStretch,
    FormTableXmlProperty::EnableStartDrag,
    FormTableXmlProperty::EnableDrag,
    FormTableXmlProperty::FileDragMode,
    FormTableXmlProperty::DataPath,
    FormTableXmlProperty::RowPictureDataPath,
    FormTableXmlProperty::RowsPicture,
    FormTableXmlProperty::BackColor,
    FormTableXmlProperty::TextColor,
    FormTableXmlProperty::BorderColor,
    // A table's own `Font` leads its title block, not trails it.  The UT
    // 11.5.27.75 census that first placed it saw only 2 occurrences and
    // neither shared a table with `Title` or `TitleFont`, so it took the
    // position beside `TitleFont`.  Over all eight native stand trees the
    // pair is observed: `Font` precedes `Title` (8) and `TitleFont` (3), and
    // never follows either.  It still trails `UseAlternationRowColor` (2),
    // `HorizontalScrollBar` (5), `VerticalScrollBar` (4), `HorizontalLines`
    // (10) and `VerticalLines` (12), all of which this block already writes
    // ahead of the colour triple.
    FormTableXmlProperty::Font,
    FormTableXmlProperty::Title,
    // A table's `TitleFont` follows its title block and precedes the command
    // set, like every other titled owner: it trails `Title` (73) and
    // `TitleTextColor` (58) and leads `CommandSet` (48), `RowFilter` (20),
    // `SearchStringLocation`, `ViewStatusLocation` and `SearchControlLocation`
    // (12 each) and `ToolTip` (1) on all native occurrences.
    FormTableXmlProperty::TitleFont,
    // A table's `Shortcut` sits between its title block and its command set.
    // UT 11.5.27.75 native tree, the 3 tables that carry one: it trails
    // `Title` (2), `RowPictureDataPath` (1), `DataPath` (3),
    // `EnableStartDrag` (3) and `Representation` (1), and leads `RowFilter`
    // (3), `CommandSet` (1), `ContextMenu` (3) and `AutoCommandBar` (3);
    // nothing this block writes ever follows it.
    FormTableXmlProperty::Shortcut,
    FormTableXmlProperty::CommandSet,
    // `BehaviorOnHorizontalCompression` follows `CommandSet` and leads
    // `RowFilter` on both evidenced occurrences: SSL/БСП 3.1.12.297's shared
    // `sslbase`/`ssl` `ДействияПриПолученииДанныхОбмена/.../НастройкаДействий`
    // and ERP УХ 3.2.12.6's `СообщенияФССОбИзмененииСостоянийЭЛН/.../ФормаСписка`,
    // both writing the same one spelling, `MoveItemsByImportance`. `RowFilter`
    // itself is emitted separately right after this ordered block (see the
    // `item.tag == "Table" && item.row_filter_nil` check in
    // `format_form_child_item_xml`), so this position alone reproduces the
    // evidenced order. It sits behind `CurrentRowUse` (below): ЛИМС КОРП
    // `Documents/лимсРегистрацияРезультатовКонтроля/Forms/ФормаДокумента`
    // `ДеревоНормативов` writes `CurrentRowUse` first.
    FormTableXmlProperty::ToolTip,
    FormTableXmlProperty::ToolTipRepresentation,
    FormTableXmlProperty::SearchStringLocation,
    FormTableXmlProperty::ViewStatusLocation,
    FormTableXmlProperty::SearchControlLocation,
    // A table's group alignment pair trails everything its property block
    // writes and leads `RowFilter`.  UT 11.5.27.75 native tree, the 4 tables
    // that carry one: `DataPath` leads it (4), and so do `Title` (3),
    // `CommandSet` (2), `ToolTipRepresentation` (1), `SearchStringLocation`,
    // `ViewStatusLocation` and `SearchControlLocation` (1 each); nothing this
    // block writes ever follows it.
    FormTableXmlProperty::GroupHorizontalAlign,
    FormTableXmlProperty::GroupVerticalAlign,
    // `RefreshRequest` closes the table's own scalar block, immediately ahead of
    // the `AutoRefresh` group.  UT 11.5.27.75 native tree, 4 543 `Table`
    // instances and 30 carrying the property: it trails `CommandBarLocation`
    // (28), `EnableStartDrag` (27), `ChangeRowOrder` (27), `SearchStringLocation`
    // (27), `Representation` (26), `InitialListView` (26), `CommandSet` (25),
    // `ViewStatusLocation` (25), `EnableDrag` (23), `Header` (22),
    // `SearchControlLocation` (22), `DataPath` (30) and `Title` (7), and leads
    // `AutoRefresh`, `AutoRefreshPeriod`, `Period`, `ChoiceFoldersAndItems`,
    // `RestoreCurrentRow`, `TopLevelParent`, `ShowRoot`, `AllowRootChoice`,
    // `UpdateOnDataChange` and `AllowGettingCurrentRowURL` (6 each), plus
    // `RowFilter` (23), `Events` (30) and `ChildItems` (30).  No pair is observed
    // in both directions.
    //
    // That census saw no table carrying both `RefreshRequest` and
    // `CurrentRowUse`, so their relative order was a guess.  Over all eight
    // native stand trees the pair is observed 6 times, every one of them
    // `RefreshRequest` first, so `CurrentRowUse` moves behind it -- still
    // ahead of `AutoRefresh` (108) and behind the three search/status
    // locations (97 / 102 / 83), `ToolTip` (4), `ToolTipRepresentation` (6)
    // and `GroupVerticalAlign` (1), with no pair counted both ways.
    FormTableXmlProperty::RefreshRequest,
    FormTableXmlProperty::CurrentRowUse,
    FormTableXmlProperty::BehaviorOnHorizontalCompression,
    FormTableXmlProperty::AutoRefresh,
    FormTableXmlProperty::AutoRefreshPeriod,
    FormTableXmlProperty::Period,
    FormTableXmlProperty::ChoiceFoldersAndItems,
    FormTableXmlProperty::RestoreCurrentRow,
    FormTableXmlProperty::TopLevelParent,
    FormTableXmlProperty::ShowRoot,
    FormTableXmlProperty::AllowRootChoice,
    FormTableXmlProperty::UpdateOnDataChange,
    FormTableXmlProperty::UserSettingsGroup,
    FormTableXmlProperty::AllowGettingCurrentRowURL,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormTableSlot {
    Autofill,
    ReadOnly,
    DefaultItem,
    ChangeRowSet,
    ChangeRowOrder,
    Width,
    Height,
    ChoiceMode,
    RowInputMode,
    SelectionMode,
    RowSelectionMode,
    Header,
    Footer,
    HorizontalScrollBar,
    HorizontalLines,
    VerticalLines,
    UseAlternationRowColor,
    AutoInsertNewRow,
    InitialListView,
    InitialTreeView,
    EnableStartDrag,
    EnableDrag,
}

impl FormTableSlot {
    const ALL: [Self; 21] = [
        Self::Autofill,
        Self::ReadOnly,
        Self::DefaultItem,
        Self::ChangeRowSet,
        Self::ChangeRowOrder,
        Self::Width,
        Self::Height,
        Self::ChoiceMode,
        Self::RowInputMode,
        Self::SelectionMode,
        Self::RowSelectionMode,
        Self::Header,
        Self::HorizontalScrollBar,
        Self::HorizontalLines,
        Self::VerticalLines,
        Self::UseAlternationRowColor,
        Self::AutoInsertNewRow,
        Self::InitialListView,
        Self::InitialTreeView,
        Self::EnableStartDrag,
        Self::EnableDrag,
    ];

    const fn index(self) -> usize {
        match self {
            Self::Autofill => 12,
            Self::ReadOnly => 14,
            Self::DefaultItem => 16,
            Self::ChangeRowSet => 17,
            Self::ChangeRowOrder => 18,
            Self::Width => 19,
            Self::Height => 20,
            Self::ChoiceMode => 22,
            Self::RowInputMode => 23,
            Self::SelectionMode => 24,
            Self::RowSelectionMode => 25,
            Self::Header => 26,
            // The column footer's own switch, one slot past the header's, and
            // the only slot that tells the two apart: `1` on all 39 native
            // tables that write `<Footer>true</Footer>` and `0` on all 4 490
            // that write nothing, with no counter-example.
            Self::Footer => 28,
            Self::HorizontalScrollBar => 30,
            Self::HorizontalLines => 32,
            Self::VerticalLines => 33,
            Self::UseAlternationRowColor => 36,
            Self::AutoInsertNewRow => 37,
            Self::InitialListView => 38,
            Self::InitialTreeView => 39,
            Self::EnableStartDrag => 52,
            Self::EnableDrag => 53,
        }
    }

    fn accepts(self, field: &str) -> bool {
        match self {
            // Code `3` is `BeforeCurrentRow`.  It occurs nowhere in УТ
            // 11.5.27.75 or either БСП, so the gate that admits a table's whole
            // layout only knew `0` and `2` -- and one table of Документооборот
            // КОРП 3.0.21.3 was refused outright, losing every property the
            // gate guards.  Over that configuration's 2 010 native tables the
            // slot reads `0` on 1 988 that write no `<RowInputMode>`, `2` on
            // exactly the 20 that write `AfterCurrentRow` and `3` on exactly
            // the one that writes `BeforeCurrentRow`. Code `1` occurs on the
            // sole table the platform writes as `EndOfWindow`.
            Self::RowInputMode => matches!(field.trim(), "0" | "1" | "2" | "3"),
            Self::HorizontalScrollBar => matches!(field.trim(), "0" | "1" | "2"),
            Self::InitialListView | Self::InitialTreeView => {
                matches!(field.trim(), "0" | "1" | "2")
            }
            Self::Width | Self::Height => field.trim().parse::<u32>().is_ok(),
            _ => matches!(field.trim(), "0" | "1"),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableHorizontalScrollBar {
    DontUse,
    UseAlways,
}

impl FormTableHorizontalScrollBar {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::DontUse => "DontUse",
            Self::UseAlways => "UseAlways",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "DontUse" => Some(Self::DontUse),
            "UseAlways" => Some(Self::UseAlways),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::DontUse => "0",
            Self::UseAlways => "1",
        }
    }
}

/// The row-picture slot of a `Table`, read as the chain it is.
///
/// The slot is `{K,s1,…,sK}`: it declares how many members the picture is
/// reached by and then spells that many. `{0}` states there is no picture, and
/// every other count states a walk of that length from the table's own row.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableRowPictureDataPath<'a> {
    Empty,
    Payload(&'a [&'a str]),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableCurrentRowUse {
    Choice,
    SelectionPresentation,
    SelectionPresentationAndChoice,
}

impl FormTableCurrentRowUse {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Choice => "Choice",
            Self::SelectionPresentation => "SelectionPresentation",
            Self::SelectionPresentationAndChoice => "SelectionPresentationAndChoice",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "Choice" => Some(Self::Choice),
            "SelectionPresentation" => Some(Self::SelectionPresentation),
            "SelectionPresentationAndChoice" => Some(Self::SelectionPresentationAndChoice),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Choice => "1",
            Self::SelectionPresentation => "2",
            Self::SelectionPresentationAndChoice => "3",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableSearchOnInput {
    Use,
    DontUse,
}

impl FormTableSearchOnInput {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Use => "Use",
            Self::DontUse => "DontUse",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "Use" => Some(Self::Use),
            "DontUse" => Some(Self::DontUse),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Use => "0",
            Self::DontUse => "1",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableInitialListView {
    Beginning,
    End,
}

impl FormTableInitialListView {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::Beginning => "Beginning",
            Self::End => "End",
        }
    }

    pub fn from_xml_value(value: &str) -> Option<Self> {
        match value {
            "Beginning" => Some(Self::Beginning),
            "End" => Some(Self::End),
            _ => None,
        }
    }

    pub const fn raw_code(self) -> &'static str {
        match self {
            Self::Beginning => "0",
            Self::End => "1",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableSearchStringLocation {
    None,
    CommandBar,
    Top,
    Bottom,
    FormCaption,
    PullFromTop,
}

impl FormTableSearchStringLocation {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::CommandBar => "CommandBar",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::FormCaption => "FormCaption",
            Self::PullFromTop => "PullFromTop",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableViewStatusLocation {
    None,
    Top,
    Bottom,
}

impl FormTableViewStatusLocation {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableSearchControlLocation {
    None,
    CommandBar,
}

impl FormTableSearchControlLocation {
    pub const fn xml_value(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::CommandBar => "CommandBar",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormTableFileDragMode {
    AsFile,
    Omit,
}

impl FormTableFileDragMode {
    fn from_raw(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::AsFile),
            "1" => Some(Self::Omit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum FormTableSkipOnInput {
    False,
    True,
    Omit,
}

impl FormTableSkipOnInput {
    fn from_raw(value: &str) -> Option<Self> {
        match value.trim() {
            "0" => Some(Self::False),
            "1" => Some(Self::True),
            "2" => Some(Self::Omit),
            _ => None,
        }
    }
}

/// Bounds of a `Table`'s counted property bag, read from the pair count alone.
///
/// The bag is a counted record list: slot 54 declares the pair count and the
/// pairs follow it.  The walk is the same whether or not the item also passes
/// the strict `FormTableSchema` shape test -- it reads cleanly on all 4 543
/// native `Table` items of UT 11.5.27.75 -- so the readers that only need one
/// bag key take this function rather than a schema they do not otherwise use.
pub fn form_table_counted_property_bag_bounds(fields: &[&str]) -> Option<(usize, usize)> {
    const PAIR_COUNT_SLOT: usize = 54;
    let pair_count = fields.get(PAIR_COUNT_SLOT)?.trim().parse::<usize>().ok()?;
    let start = PAIR_COUNT_SLOT.checked_add(1)?;
    let end = pair_count.checked_mul(2)?.checked_add(start)?;
    (end <= fields.len()).then_some((start, end))
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormTableSchema;

/// Publication order on both sides of a table's extended tooltip.
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum FormTableChild {
    ContextMenu,
    AutoCommandBar,
    Addition,
    Regular,
}

impl FormTableChild {
    pub fn of(tag: &str) -> Self {
        match tag {
            "ContextMenu" => Self::ContextMenu,
            FormNestedAutoCommandBarSchema::XML_TAG => Self::AutoCommandBar,
            "SearchStringAddition" | "ViewStatusAddition" | "SearchControlAddition" => {
                Self::Addition
            }
            _ => Self::Regular,
        }
    }
}

/// Short wrapper-55 patch templates end with a counted patch bag directly
/// after the command/event markers. Full records instead have the complete
/// appearance run, a different bag and a fixed suffix. The keys overlap.
#[derive(Clone, Copy)]
pub enum FormTableTemplateProperty {
    UseAlternationRowColor,
    DefaultItem,
    RestoreCurrentRow,
    RowPictureDataPath,
}

impl FormTableTemplateProperty {
    const COUNT: usize = 49;

    pub fn matches_layout(fields: &[&str]) -> bool {
        Self::pairs(fields).is_some()
    }

    fn pairs<'a>(fields: &'a [&'a str]) -> Option<&'a [&'a str]> {
        let count_slot = Self::COUNT;
        if fields.first()?.trim() != "55" || !fields.get(5)?.trim().starts_with('"') {
            return None;
        }
        let count = fields.get(count_slot)?.trim().parse::<usize>().ok()?;
        if fields.len() >= FormTableSchema::BASE_FIELD_COUNT {
            return None;
        }
        // A short record can retain one empty record after the counted
        // entries. It never contributes a key or value to the bag.
        let (pairs, tail) = fields
            .get(count_slot + 1..)?
            .split_at_checked(count.checked_mul(2)?)?;
        match tail {
            [] => Some(pairs),
            [marker] if marker.trim() == "{0}" => Some(pairs),
            _ => None,
        }
    }

    pub const fn xml_name(self) -> &'static str {
        match self {
            Self::UseAlternationRowColor => "UseAlternationRowColor",
            Self::DefaultItem => "DefaultItem",
            Self::RestoreCurrentRow => "RestoreCurrentRow",
            Self::RowPictureDataPath => "RowPictureDataPath",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::UseAlternationRowColor => "9",
            Self::DefaultItem => "11",
            Self::RestoreCurrentRow => "12",
            Self::RowPictureDataPath => "19",
        }
    }

    pub fn slot(self, fields: &[&str]) -> Option<usize> {
        Self::value_slot(fields, self.key())
    }

    pub fn value_slot(fields: &[&str], key: &str) -> Option<usize> {
        let pairs = Self::pairs(fields)?;
        let mut found = pairs
            .chunks_exact(2)
            .enumerate()
            .filter(|(_, pair)| pair[0].trim() == key);
        let (index, _) = found.next()?;
        found
            .next()
            .is_none()
            .then_some(Self::COUNT + 2 + index * 2)
    }
}

/// Stored ranges distinguish a short group's fifth child from an option
/// record by requiring the original extended options or a complete span.
pub fn stored_group_child_pairs(
    wrapper: &str,
    kind: Option<&str>,
    has_options: impl FnOnce() -> bool,
    has_span: impl FnOnce(usize, usize) -> bool,
) -> Option<(usize, usize)> {
    let count = FormControlFramingSchema::GROUP_CHILD_COUNT_SLOT;
    (wrapper == "22"
        && (has_options() || (matches!(kind, Some("9" | "3" | "4")) && has_span(count, count + 1))))
    .then_some((count, count + 1))
}

pub fn short_child_pairs(wrapper: &str) -> Option<(usize, usize)> {
    matches!(wrapper, "22" | "73").then_some((10, 11))
}

/// Container kinds with child pairs after the common group payload.
pub fn group_child_pairs(wrapper: &str, fields: &[&str]) -> Option<(usize, usize)> {
    if wrapper != "22" {
        return None;
    }
    let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
    let kind = fields.get(5 + offset)?.trim();
    let payload = fields.get(20 + offset)?.trim();
    (matches!(kind, "2" | "3" | "4" | "5" | "9") && payload.starts_with('{'))
        .then_some((21 + offset, 22 + offset))
}

/// The overlay's wrapper 73 stores either child pairs, a direct binding,
/// or the extended drag settings. Quoted event pairs follow the record.
/// None of these variants has a counted property bag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FormTableTemplate73 {
    Children,
    Bound,
    Extended,
}

impl FormTableTemplate73 {
    pub fn supports(self, property: &str, value: &str) -> bool {
        match property {
            "Representation" => value == "List",
            "HeightInTableRows" | "SkipOnInput" => self != Self::Children,
            "RowSelectionMode" => self == Self::Extended && value == "Cell",
            "EnableStartDrag" | "EnableDrag" => self == Self::Extended,
            "FileDragMode" => self == Self::Extended && value == "AsFile",
            "CommandBarLocation"
            | "DefaultItem"
            | "UseAlternationRowColor"
            | "RowPictureDataPath" => false,
            _ => true,
        }
    }

    pub fn recognize(fields: &[&str]) -> Option<Self> {
        let events = |start: usize| {
            fields.get(start..).is_some_and(|tail| {
                tail.len().is_multiple_of(2)
                    && tail.iter().all(|value| value.trim().starts_with('"'))
            })
        };
        if fields.first()?.trim() != "73" || !fields.get(5)?.trim().starts_with('"') {
            return None;
        }
        if fields.get(10)?.trim().starts_with('{')
            && fields.get(11)?.trim().starts_with('{')
            && fields.get(22)?.trim().starts_with('{')
            && events(23)
        {
            return Some(Self::Bound);
        }
        let count = fields.get(10)?.trim().parse::<usize>().ok()?;
        // An empty child list may end at the count itself. Only the
        // extended layout needs a binding after that zero.
        if count == 0 && fields.get(11).is_some_and(|v| v.trim().starts_with('{')) && events(31) {
            return Some(Self::Extended);
        }
        let end = count.checked_mul(2)?.checked_add(11)?;
        (events(end)
            && fields.get(11..end)?.chunks_exact(2).all(|pair| {
                uuid::Uuid::parse_str(pair[0].trim()).is_ok() && pair[1].trim().starts_with('{')
            }))
        .then_some(Self::Children)
    }
}

impl FormTableSchema {
    /// Revision 54 drops exactly the final member (296 measured records,
    /// uh-form-item-tree-revision-map-20260825). Pad only the lookup view.
    /// The writer bounds every returned slot by the original record.
    pub fn normalize_patch_revision(fields: &mut Vec<&str>) {
        if fields
            .first()
            .is_some_and(|v| Self::is_previous_revision(v.trim()))
            && fields.len() >= Self::BASE_FIELD_COUNT - 1
        {
            fields[0] = "55";
            fields.push("");
        }
    }

    pub fn is_table_wrapper(wrapper: &str) -> bool {
        matches!(wrapper, "73" | "54" | "55")
    }

    /// A damaged full record must never fall back to short-template keys.
    /// Validate the header and the counted bag separately before writing.
    pub fn has_full_record_size(wrapper: &str, field_count: usize) -> bool {
        wrapper == Self::REVISION && field_count >= Self::BASE_FIELD_COUNT
    }

    pub fn name_slots(wrapper: &str) -> &'static [usize] {
        if wrapper == "73" { &[5] } else { &[5, 6] }
    }

    pub const PATCH_TITLE_SLOTS: &[usize] = &[9];

    pub fn title_slots(wrapper: &str, first_name_slot: &str) -> &'static [usize] {
        if wrapper != "73" && first_name_slot.trim().starts_with('{') {
            &[10]
        } else {
            &[9]
        }
    }

    pub fn is_previous_revision(wrapper: &str) -> bool {
        wrapper == "54"
    }

    /// Standard command for clearing stored marks on a table.
    pub const CLEAR_MARKS_COMMAND: &str = "ClearTableMarksAppearance";

    /// Profile omission applies to a table's command set, not other controls.
    pub fn writes_item_excluded_command(item_tag: &str, command: &str, xml_profile: &str) -> bool {
        item_tag != "Table" || Self::writes_excluded_command(command, xml_profile)
    }

    /// XML 2.20 omits these table command exclusions even when stored.
    pub fn writes_excluded_command(command: &str, xml_profile: &str) -> bool {
        xml_profile != "xml-2.20" || !matches!(command, "DeselectAll" | Self::CLEAR_MARKS_COMMAND)
    }

    const BASE_FIELD_COUNT: usize = 99;
    const COUNTED_PROPERTY_BAG_PAIR_COUNT_SLOT: usize = 54;
    const DATA_PATH_SLOT: usize = 11;
    const ROW_PICTURE_DATA_PATH_SLOT: usize = 43;
    const ROWS_PICTURE_SLOT: usize = 44;
    const BACK_COLOR_SLOT: usize = 45;
    const TEXT_COLOR_SLOT: usize = 46;
    const BORDER_COLOR_SLOT: usize = 47;
    const FILE_DRAG_MODE_REVERSE_OFFSET: usize = 2;
    const MULTIPLE_CHOICE_REVERSE_OFFSET: usize = 34;
    const SKIP_ON_INPUT_REVERSE_OFFSET: usize = 30;
    const SEARCH_ON_INPUT_REVERSE_OFFSET: usize = 29;
    const SEARCH_STRING_LOCATION_REVERSE_OFFSET: usize = 25;
    const VIEW_STATUS_LOCATION_REVERSE_OFFSET: usize = 24;
    const SEARCH_CONTROL_LOCATION_REVERSE_OFFSET: usize = 23;
    const TOOLTIP_REPRESENTATION_REVERSE_OFFSET: usize = 28;
    const CURRENT_ROW_USE_REVERSE_OFFSET: usize = 5;
    // Walking every `Table` item of the `sslbase`/`ssl` corpora (both SSL/БСП
    // 3.1.12.297) whose fixed tail is long enough to hold it: reverse offset 4
    // is `0` on all 642 that write no `<BehaviorOnHorizontalCompression>` and
    // `2` on the single one that does --
    // `ДействияПриПолученииДанныхОбмена/.../НастройкаДействий`'s
    // `ДействияПриПолучении` table, native `MoveItemsByImportance`. No other
    // code is observed at this coordinate. Independently, ERP УХ 3.2.12.6's
    // `SообщенияФССОбИзмененииСостоянийЭЛН/.../ФормаСписка` carries the
    // identical native spelling on its own table, corroborating the property
    // (not the exact raw coordinate, not re-derived from that corpus here).
    const BEHAVIOR_ON_HORIZONTAL_COMPRESSION_REVERSE_OFFSET: usize = 4;
    // This scalar is part of the fixed tail, not the counted property bag.
    // Native ibcmd emits AutoMaxWidth=false only for raw code 0 here.
    const AUTO_MAX_WIDTH_REVERSE_OFFSET: usize = 15;
    // Fixed tail scalar: 0=false, 1=true, 2=platform default (omitted).
    const AUTO_ADD_INCOMPLETE_REVERSE_OFFSET: usize = 36;
    /// The height/row-count run at the very end of the fixed tail, directly
    /// behind `CurrentRowUse` (reverse offset 5).  Same corpus, same totality:
    /// reverse offset 8 is `0` on the 4 485 tables without a
    /// `<HeightControlVariant>` and `1`/`2`/`3` on the 7/10/26 that say
    /// `UseHeightInFormRows`, `UseHeightInTableRows` and `UseContentHeight`;
    /// reverse offset 7 is `1` on the 4 493 without an `<AutoMaxRowsCount>` and
    /// `0` on all 35 that say `false`; reverse offset 6 is `0` on the 4 501
    /// without a `<MaxRowsCount>` and the written count itself on all 27 that
    /// carry one.  No code maps to two different answers in any of the three.
    const HEIGHT_CONTROL_VARIANT_REVERSE_OFFSET: usize = 8;
    const AUTO_MAX_ROWS_COUNT_REVERSE_OFFSET: usize = 7;
    const MAX_ROWS_COUNT_REVERSE_OFFSET: usize = 6;
    const TITLE_HEIGHT_SLOT: usize = 7;
    const FOOTER_HEIGHT_SLOT: usize = 29;
    const OUTPUT_SLOT: usize = 40;

    /// `AutoMarkIncomplete` is the fixed-tail scalar directly ahead of
    /// `AutoAddIncomplete`, sharing its tri-state code map.
    ///
    /// No forward slot explains it, because the columns and the counted property
    /// bag between them make the table layout variable-length. Read from the end
    /// over all 4 528 `Table` items of the native UT 11.5.27.75 form bodies,
    /// reverse offset 37 is a total function: `2` on the 4 481 tables the
    /// platform writes nothing on, `1` on exactly the 36 it writes `true` on and
    /// `0` on exactly the 11 it writes `false` on, with no counter-example and
    /// no fourth code.
    const AUTO_MARK_INCOMPLETE_REVERSE_OFFSET: usize = 37;
    /// `Enabled` sits in the same plain top-level slot the field kinds use.
    ///
    /// Over the same 4 528 `Table` items slot 13 reads `1` on the 4 525 tables
    /// with no `<Enabled>` and `0` on exactly the 3 that carry
    /// `<Enabled>false</Enabled>`, with no other code.
    const ENABLED_SLOT: usize = 13;
    /// `RefreshRequest` is a fixed-tail scalar addressed from the end, which is
    /// why no forward slot explains it.  UT 11.5.27.75 native tree, 4 509 traced
    /// tables: reverse offset 16 is a total function - `1` on all 30 tables whose
    /// native document says `PullFromTop` and `0` on the other 4 479, with no
    /// counter-example.
    const REFRESH_REQUEST_REVERSE_OFFSET: usize = 16;

    pub fn from_raw_layout(wrapper: &str, item_tag: &str, fields: &[&str]) -> Option<Self> {
        if wrapper != Self::REVISION
            || item_tag != Self::XML_TAG
            || fields.first().map(|field| field.trim()) != Some(Self::REVISION)
            || fields.len() < Self::BASE_FIELD_COUNT
        {
            return None;
        }
        // The suffix combines several paired sections; the bag at slot 54 is only one of them.
        if !(fields.len() - Self::BASE_FIELD_COUNT).is_multiple_of(2) {
            return None;
        }

        if !FormTableSlot::ALL.iter().all(|slot| {
            fields
                .get(slot.index())
                .is_some_and(|field| slot.accepts(field))
        }) {
            return None;
        }
        FormTableFileDragMode::from_raw(Self::reverse_field(
            fields,
            Self::FILE_DRAG_MODE_REVERSE_OFFSET,
        )?)?;
        if !matches!(
            Self::reverse_field(fields, Self::MULTIPLE_CHOICE_REVERSE_OFFSET)?.trim(),
            "0" | "1"
        ) {
            return None;
        }
        FormTableSkipOnInput::from_raw(Self::reverse_field(
            fields,
            Self::SKIP_ON_INPUT_REVERSE_OFFSET,
        )?)?;
        if !matches!(
            Self::reverse_field(fields, Self::SEARCH_ON_INPUT_REVERSE_OFFSET)?.trim(),
            "0" | "1" | "2"
        ) {
            return None;
        }
        if !matches!(
            Self::reverse_field(fields, Self::CURRENT_ROW_USE_REVERSE_OFFSET)?.trim(),
            "0" | "1" | "2" | "3"
        ) {
            return None;
        }
        if !matches!(
            Self::reverse_field(fields, Self::AUTO_MAX_WIDTH_REVERSE_OFFSET)?.trim(),
            "0" | "1"
        ) {
            return None;
        }
        if !matches!(
            Self::reverse_field(fields, Self::AUTO_ADD_INCOMPLETE_REVERSE_OFFSET)?.trim(),
            "0" | "1" | "2"
        ) {
            return None;
        }
        Some(Self)
    }

    pub const REVISION: &str = "55";
    pub const CHANGE_ROW_ORDER: &str = "ChangeRowOrder";
    pub const SHOW_ROOT: &str = "ShowRoot";
    pub const ALLOW_ROOT_CHOICE: &str = "AllowRootChoice";

    pub fn is_revision_54(wrapper: &str, field_count: usize) -> bool {
        Self::is_previous_revision(wrapper) && field_count >= Self::BASE_FIELD_COUNT - 1
    }

    pub fn is_short_record(wrapper: &str, field_count: usize) -> bool {
        matches!(wrapper, Self::REVISION | "73") && field_count < Self::BASE_FIELD_COUNT
    }

    /// Slots in the normalized record accepted by `from_raw_layout`.
    /// Counted pairs have separate keys and are never addressed as scalars.
    pub fn overlay_slot(self, fields: &[&str], property: FormTableXmlProperty) -> Option<usize> {
        use FormTableXmlProperty as P;
        Some(match property {
            P::Representation if matches!(fields.get(3)?.trim(), "0" | "1" | "2") => 3,
            P::CommandBarLocation => {
                let current = fields.get(8)?.trim();
                TABLE_COMMAND_BAR_LOCATIONS
                    .iter()
                    .any(|&(_, code)| code == current)
                    .then_some(8)?
            }
            P::Title => 9,
            P::ToolTip => self.tooltip_slot(),
            P::DataPath => self.data_path_slot(),
            P::HeightInTableRows => 21,
            P::DefaultItem => FormTableSlot::DefaultItem.index(),
            P::ChangeRowOrder => FormTableSlot::ChangeRowOrder.index(),
            P::UseAlternationRowColor => FormTableSlot::UseAlternationRowColor.index(),
            P::RowSelectionMode => FormTableSlot::RowSelectionMode.index(),
            P::EnableStartDrag => FormTableSlot::EnableStartDrag.index(),
            P::EnableDrag => FormTableSlot::EnableDrag.index(),
            P::HorizontalScrollBar => self.horizontal_scroll_bar_slot(),
            P::InitialTreeView => self.initial_tree_view_slot(fields)?,
            P::InitialListView => self.initial_list_view_slot(fields)?,
            P::SkipOnInput => fields
                .len()
                .checked_sub(Self::SKIP_ON_INPUT_REVERSE_OFFSET)?,
            P::MultipleChoice => self.multiple_choice_slot(fields)?,
            P::CurrentRowUse => self.current_row_use_slot(fields)?,
            P::SearchOnInput => self.search_on_input_slot(fields)?,
            P::FileDragMode => self.file_drag_mode_slot(fields)?,
            _ => return None,
        })
    }

    pub fn representation_code(self, value: &str) -> Option<&'static str> {
        match value {
            "List" => Some("0"),
            "Tree" => Some("2"),
            _ => None,
        }
    }

    pub fn row_selection_mode_code(self, value: &str) -> Option<&'static str> {
        match value {
            "Cell" => Some("0"),
            "Row" => Some("1"),
            _ => None,
        }
    }

    /// A stored snapshot can acquire a missing flag without changing its
    /// location, its dormant value or any explicit visibility.
    pub fn snapshot_bar_flag(
        self,
        values: &[&str],
        tail: &[&str],
        bar: &TableCommandBar,
    ) -> Result<Option<usize>, &'static str> {
        if tail.len() != ibcmd_format_schema::form::TABLE_V73_TAIL_LEN
            || tail[TableCommandBar::SET_SLOT] == "1"
        {
            return Ok(None);
        }
        let location = self
            .overlay_slot(values, FormTableXmlProperty::CommandBarLocation)
            .ok_or("invalid snapshot table location")?;
        if !bar.set
            || tail[TableCommandBar::SET_SLOT] != "0"
            || tail[TableCommandBar::VALUE_SLOT] != bar.value
            || Some(values[location])
                != encode_form_table_command_bar_location(bar.location.unwrap_or("Auto"))
        {
            return Err("inconsistent snapshot table command bar");
        }
        Ok(Some(TableCommandBar::SET_SLOT))
    }

    /// XML 2.21 reads RowSelectionMode from the appended members. In
    /// particular, the code for an omitted property is distinct from Cell.
    pub fn v85_row_selection_matches(self, revision: &str, tail: &[&str], requested: &str) -> bool {
        use ibcmd_format_schema::form_v85_rules::{FACT_RULES, FactSource};

        FACT_RULES.iter().any(|rule| {
            if rule.element == "RowSelectionMode"
                && rule.tags.contains(&Self::XML_TAG)
                && let FactSource::Item(owner, slot) = rule.source
                && owner == revision
                && let Some(code) = tail.get(slot)
            {
                return rule
                    .values_for(Self::XML_TAG)
                    .iter()
                    .any(|entry| entry.brace == code.trim() && entry.xml == Some(requested));
            }
            false
        })
    }

    // The short synthetic wrapper has its own vocabulary. These offsets
    // must never be applied to a native table, including a truncated one.
    pub const COMPACT_SKIP_ON_INPUT: usize = 12;
    pub const COMPACT_ROW_SELECTION_MODE: usize = 24;
    pub const COMPACT_ENABLE_START_DRAG: usize = 26;
    pub const COMPACT_ENABLE_DRAG: usize = 29;
    pub const COMPACT_FILE_DRAG_MODE: usize = 30;

    /// Only the short synthetic wrapper uses this member for Representation.
    pub fn compact_representation_slot(wrapper: &str, field_count: usize) -> Option<usize> {
        (wrapper == "73" && field_count < Self::BASE_FIELD_COUNT).then_some(8)
    }

    pub const fn counted_property_bag_pair_count_slot(self) -> usize {
        Self::COUNTED_PROPERTY_BAG_PAIR_COUNT_SLOT
    }

    pub fn bag_fits_before_tail(self, fields: &[&str], end: usize) -> bool {
        let fixed = Self::BASE_FIELD_COUNT - Self::COUNTED_PROPERTY_BAG_PAIR_COUNT_SLOT - 1;
        fields.len().saturating_sub(end) >= fixed
    }

    pub fn counted_property_bag_bounds(self, fields: &[&str]) -> Option<(usize, usize)> {
        form_table_counted_property_bag_bounds(fields)
    }

    /// Counted entries cannot consume the fixed suffix. Extra pairs there
    /// belong to columns, independently of the property count.
    pub fn patch_bag_bounds(self, fields: &[&str]) -> Option<(usize, usize)> {
        let (start, end) = self.counted_property_bag_bounds(fields)?;
        if !self.bag_fits_before_tail(fields, end) {
            return None;
        }
        let mut previous = None;
        for pair in fields[start..end].chunks_exact(2) {
            let raw = pair[0].trim();
            let key = raw.parse::<usize>().ok()?;
            if key.to_string() != raw || previous.is_some_and(|p| key <= p) {
                return None;
            }
            previous = Some(key);
        }
        Some((start, end))
    }

    pub fn is_single_property_record(self, fields: &[&str]) -> bool {
        fields.len() == Self::BASE_FIELD_COUNT + 2
            && self
                .patch_bag_bounds(fields)
                .is_some_and(|(start, end)| end - start == 2)
    }

    /// The sweep inserts an explicit boolean even for false. Only extend a
    /// well-formed, ordered bag with enough room for the full record suffix.
    pub fn missing_property_insertion_slot(
        self,
        fields: &[&str],
        missing: FormTablePropertyBagKey,
    ) -> Option<usize> {
        let (start, end) = self.patch_bag_bounds(fields)?;
        let wanted = missing.key().parse::<usize>().ok()?;
        let mut insertion = end;
        for index in (start..end).step_by(2) {
            let key = fields[index].trim().parse::<usize>().ok()?;
            if key == wanted {
                return None;
            }
            if key > wanted {
                insertion = index;
                break;
            }
        }
        Some(insertion)
    }

    pub fn counted_property_bag_value_slot(
        self,
        fields: &[&str],
        expected_key: FormTablePropertyBagKey,
    ) -> Option<usize> {
        let (start, end) = self.counted_property_bag_bounds(fields)?;
        let mut result = None;
        for key_slot in (start..end).step_by(2) {
            let raw_key = fields.get(key_slot)?.trim();
            let key = raw_key.parse::<usize>().ok()?;
            if key.to_string() != raw_key
                || (start..key_slot)
                    .step_by(2)
                    .any(|previous| fields[previous].trim() == raw_key)
            {
                return None;
            }
            if raw_key == expected_key.key() {
                result = Some(key_slot + 1);
            }
        }
        result
    }

    pub const fn tooltip_slot(self) -> usize {
        10
    }

    pub fn tooltip_representation_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::TOOLTIP_REPRESENTATION_REVERSE_OFFSET)?;
        FormTooltipRepresentation::from_raw_scalar(fields.get(slot)?.trim())?;
        Some(slot)
    }

    pub fn title_location(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(6)?.trim() {
            "1" => Some("Auto"),
            // Census of all 19 078 tables: code 2 occurs once and that table
            // is written with `<TitleLocation>Left</TitleLocation>`.
            "2" => Some("Left"),
            "3" => Some("Top"),
            // The table writer (format_table_head) stores Right as 4, matching
            // EDT FormElementTitleLocation.Right. The table default remains 0.
            "4" => Some("Right"),
            // Read off the platform, not interpolated: of the 4 543 traced
            // `Table` items of UT 11.5.27.75 exactly one holds `5` here, and
            // the platform writes `<TitleLocation>Bottom</TitleLocation>` on
            // exactly that table. The remaining ordinals stay unread.
            "5" => Some("Bottom"),
            _ => None,
        }
    }

    pub const XML_TAG: &str = "Table";
    pub const ZERO_ID: &str = "0";

    pub fn empty_picture_binding(raw: &str) -> bool {
        raw.trim() == "{0}"
    }

    pub fn populated_picture_string(compact: &str) -> bool {
        compact != r#"{"S",""}"#
    }

    pub const fn data_path_slot(self) -> usize {
        Self::DATA_PATH_SLOT
    }

    /// An adopted table can inherit the binding while its own slot is empty.
    pub fn has_empty_data_path(self, fields: &[&str]) -> bool {
        fields
            .get(self.data_path_slot())
            .is_some_and(|field| field.trim() == "{0}")
    }

    /// A two-member metadata path ends in the tabular-section reference.
    pub fn two_member_data_path_terminal<'a>(self, members: &[&'a str]) -> Option<&'a str> {
        match members {
            [count, _, terminal] if count.trim().parse::<usize>() == Ok(2) => Some(terminal),
            _ => None,
        }
    }

    pub const fn row_picture_data_path_slot(self) -> usize {
        Self::ROW_PICTURE_DATA_PATH_SLOT
    }

    /// Reads the declared member count instead of admitting only a walk of one.
    ///
    /// The slot spells its own length, and a two-member walk is the same
    /// grammar as a one-member walk: Документооборот КОРП 3.0.21.3
    /// `Documents/ВыгрузкаВССТУ/Forms/ФормаДокумента` holds
    /// `{2,{0,c1204302-…},{-7}}` against a Table bound to `Объект.Обращения`,
    /// and the platform writes
    /// `<RowPictureDataPath>Объект.Обращения.Обращение.DeletionMark</RowPictureDataPath>`.
    /// The arity bound refused that slot whole and the element went unwritten.
    pub fn row_picture_data_path<'a>(
        self,
        value: &'a [&'a str],
    ) -> Option<FormTableRowPictureDataPath<'a>> {
        match value {
            [marker] if marker.trim() == "0" => Some(FormTableRowPictureDataPath::Empty),
            [marker, segments @ ..]
                if marker.trim().parse::<usize>() == Ok(segments.len()) && !segments.is_empty() =>
            {
                Some(FormTableRowPictureDataPath::Payload(segments))
            }
            _ => None,
        }
    }

    pub const fn rows_picture_slot(self) -> usize {
        Self::ROWS_PICTURE_SLOT
    }

    pub const fn back_color_slot(self) -> usize {
        Self::BACK_COLOR_SLOT
    }

    pub const fn text_color_slot(self) -> usize {
        Self::TEXT_COLOR_SLOT
    }

    pub const fn border_color_slot(self) -> usize {
        Self::BORDER_COLOR_SLOT
    }

    pub fn search_string_location(self, fields: &[&str]) -> Option<FormTableSearchStringLocation> {
        let slot = fields
            .len()
            .checked_sub(Self::SEARCH_STRING_LOCATION_REVERSE_OFFSET)?;
        // The slot is a total function of the native spelling over all 4 543
        // `Table` items of UT 11.5.27.75: `0` on the 3 934 that write nothing,
        // `1` on all 505 that say `None`, `3` on all 56 that say `Top`, `2` on
        // all 44 that say `CommandBar`, `6` on all 3 that say `PullFromTop`
        // and `4` on the one that says `Bottom`.  The last two codes had no
        // spelling, so those four tables lost the element.
        match fields.get(slot)?.trim() {
            "1" => Some(FormTableSearchStringLocation::None),
            "2" => Some(FormTableSearchStringLocation::CommandBar),
            "3" => Some(FormTableSearchStringLocation::Top),
            "4" => Some(FormTableSearchStringLocation::Bottom),
            // Code `5` occurs in no other stand corpus at all -- not in БСП
            // demo, not in УТ, and in Документооборот КОРП 3.0.21.3 on
            // exactly two tables, which are exactly the two the platform
            // writes `<SearchStringLocation>FormCaption</...>` on anywhere in
            // the eight native trees.  It is the only unmapped non-zero code
            // any of the three configurations spells in this slot.
            "5" => Some(FormTableSearchStringLocation::FormCaption),
            "6" => Some(FormTableSearchStringLocation::PullFromTop),
            _ => None,
        }
    }

    pub fn view_status_location(self, fields: &[&str]) -> Option<FormTableViewStatusLocation> {
        let slot = fields
            .len()
            .checked_sub(Self::VIEW_STATUS_LOCATION_REVERSE_OFFSET)?;
        // The code is a total function of the native spelling over both
        // configurations whose form layouts were censused, and neither
        // contradicts the other.  Документооборот КОРП 3.0.21.3, 1 551 tables
        // paired with their layout record by the item's own name: `0` on the
        // 903 that write nothing, `1` on all 619 that say `None`, `2` on all 18
        // that say `Top` and `3` on all 11 that say `Bottom`.  ERP УХ 3.2.12.6,
        // 7 967 tables: `0` on 5 362, `1` on 2 529 and `2` on 76, with the same
        // spellings and no `3` at all.  `3` had no spelling, so those 11 tables
        // lost the element.
        match fields.get(slot)?.trim() {
            "1" => Some(FormTableViewStatusLocation::None),
            "2" => Some(FormTableViewStatusLocation::Top),
            "3" => Some(FormTableViewStatusLocation::Bottom),
            _ => None,
        }
    }

    pub fn search_control_location(
        self,
        fields: &[&str],
    ) -> Option<FormTableSearchControlLocation> {
        let slot = fields
            .len()
            .checked_sub(Self::SEARCH_CONTROL_LOCATION_REVERSE_OFFSET)?;
        match fields.get(slot)?.trim() {
            "1" => Some(FormTableSearchControlLocation::None),
            "2" => Some(FormTableSearchControlLocation::CommandBar),
            _ => None,
        }
    }

    pub fn behavior_on_horizontal_compression_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::BEHAVIOR_ON_HORIZONTAL_COMPRESSION_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    /// `<BehaviorOnHorizontalCompression>`, evidenced only as
    /// `MoveItemsByImportance` (raw `2`); raw `0` is the platform default and
    /// writes nothing. See `BEHAVIOR_ON_HORIZONTAL_COMPRESSION_REVERSE_OFFSET`
    /// for the evidence.
    pub fn behavior_on_horizontal_compression(self, fields: &[&str]) -> Option<&'static str> {
        // `1` is `HideItemsByImportance`: ЛИМС КОРП
        // `Documents/лимсРегистрацияРезультатовКонтроля/Forms/ФормаДокумента`
        // `ДеревоНормативов` holds it and the platform writes that spelling.
        match fields
            .get(self.behavior_on_horizontal_compression_slot(fields)?)?
            .trim()
        {
            "1" => Some("HideItemsByImportance"),
            "2" => Some("MoveItemsByImportance"),
            _ => None,
        }
    }

    pub fn current_row_use_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::CURRENT_ROW_USE_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2" | "3").then_some(slot)
    }

    pub fn current_row_use(self, fields: &[&str]) -> Option<FormTableCurrentRowUse> {
        match fields.get(self.current_row_use_slot(fields)?)?.trim() {
            "1" => Some(FormTableCurrentRowUse::Choice),
            "2" => Some(FormTableCurrentRowUse::SelectionPresentation),
            "3" => Some(FormTableCurrentRowUse::SelectionPresentationAndChoice),
            _ => None,
        }
    }

    pub fn auto_max_width_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::AUTO_MAX_WIDTH_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1").then_some(slot)
    }

    pub fn auto_max_width(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.auto_max_width_slot(fields)?)?.trim() == "0").then_some(false)
    }

    pub fn auto_add_incomplete_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::AUTO_ADD_INCOMPLETE_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    pub fn auto_add_incomplete(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.auto_add_incomplete_slot(fields)?)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            "2" => None,
            _ => None,
        }
    }

    pub fn auto_mark_incomplete_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::AUTO_MARK_INCOMPLETE_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    pub fn auto_mark_incomplete(self, fields: &[&str]) -> Option<bool> {
        match fields.get(self.auto_mark_incomplete_slot(fields)?)?.trim() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn enabled(self, fields: &[&str]) -> Option<bool> {
        (fields.get(Self::ENABLED_SLOT)?.trim() == "0").then_some(false)
    }

    pub fn height_control_variant(self, fields: &[&str]) -> Option<&'static str> {
        let slot = fields
            .len()
            .checked_sub(Self::HEIGHT_CONTROL_VARIANT_REVERSE_OFFSET)?;
        match fields.get(slot)?.trim() {
            "1" => Some("UseHeightInFormRows"),
            "2" => Some("UseHeightInTableRows"),
            "3" => Some("UseContentHeight"),
            _ => None,
        }
    }

    pub fn auto_max_rows_count(self, fields: &[&str]) -> Option<bool> {
        let slot = fields
            .len()
            .checked_sub(Self::AUTO_MAX_ROWS_COUNT_REVERSE_OFFSET)?;
        (fields.get(slot)?.trim() == "0").then_some(false)
    }

    pub fn max_rows_count(self, fields: &[&str]) -> Option<String> {
        let slot = fields
            .len()
            .checked_sub(Self::MAX_ROWS_COUNT_REVERSE_OFFSET)?;
        let value = fields.get(slot)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    /// The three title/footer/output scalars of the table header, each a total
    /// function of the platform answer over all 4 542 traced `Table` items:
    /// slot 7 is `0` on the 4 537 tables without a `<TitleHeight>` and the
    /// written height on all 5 that carry one; slot 29 is `1` on the 4 537
    /// without a `<FooterHeight>` and the written height - `0`, `2` or `3` - on
    /// all 5 that carry one; slot 40 is `0` on the 4 536 without an
    /// `<Output>`, `1` on the 5 that say `Enable` and `2` on the one that says
    /// `Disable`.
    pub fn title_height(self, fields: &[&str]) -> Option<String> {
        let value = fields.get(Self::TITLE_HEIGHT_SLOT)?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    pub fn footer_height(self, fields: &[&str]) -> Option<String> {
        let value = fields.get(Self::FOOTER_HEIGHT_SLOT)?.trim();
        (value != "1" && value.parse::<u32>().is_ok()).then(|| value.to_owned())
    }

    pub fn output(self, fields: &[&str]) -> Option<&'static str> {
        form_output_code(fields.get(Self::OUTPUT_SLOT).copied())
    }

    pub fn refresh_request(self, fields: &[&str]) -> Option<&'static str> {
        let slot = fields
            .len()
            .checked_sub(Self::REFRESH_REQUEST_REVERSE_OFFSET)?;
        // Same pairing, same two configurations.  Документооборот КОРП
        // 3.0.21.3, 1 551 tables: `0` on the 1 503 that write nothing, `1` on
        // all 43 that say `PullFromTop` and `3` on all 5 that say
        // `PullFromTopOrBottom`.  ERP УХ 3.2.12.6, 7 967 tables: `0` on 7 627
        // and `1` on all 30 that say `PullFromTop`, with no `3`. The isolated sweep adds 2.
        match fields.get(slot)?.trim() {
            "1" => Some("PullFromTop"),
            "2" => Some("PullFromBottom"),
            "3" => Some("PullFromTopOrBottom"),
            _ => None,
        }
    }

    pub fn rows_picture(self, value: &[&str]) -> Option<FormPictureValueSchema> {
        FormPictureValueSchema::from_raw_layout(value)
    }

    pub fn autofill(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::Autofill)
    }

    pub fn read_only(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::ReadOnly)
    }

    pub const fn default_item_slot(self) -> usize {
        FormTableSlot::DefaultItem.index()
    }

    pub const fn use_alternation_row_color_slot(self) -> usize {
        FormTableSlot::UseAlternationRowColor.index()
    }

    pub fn default_item(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::DefaultItem)
    }

    pub fn change_row_set(self, fields: &[&str]) -> Option<bool> {
        self.explicit_false(fields, FormTableSlot::ChangeRowSet)
    }

    pub fn change_row_order(self, fields: &[&str]) -> Option<bool> {
        self.explicit_false(fields, FormTableSlot::ChangeRowOrder)
    }

    pub fn width(self, fields: &[&str]) -> Option<String> {
        self.non_zero_u32(fields, FormTableSlot::Width)
    }

    pub fn height(self, fields: &[&str]) -> Option<String> {
        self.non_zero_u32(fields, FormTableSlot::Height)
    }

    pub fn choice_mode(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::ChoiceMode)
    }

    pub fn multiple_choice_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::MULTIPLE_CHOICE_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1").then_some(slot)
    }

    pub fn multiple_choice(self, fields: &[&str]) -> Option<bool> {
        (fields.get(self.multiple_choice_slot(fields)?)?.trim() == "1").then_some(true)
    }

    pub fn row_input_mode(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(FormTableSlot::RowInputMode.index())?.trim() {
            "1" => Some("EndOfWindow"),
            "2" => Some("AfterCurrentRow"),
            "3" => Some("BeforeCurrentRow"),
            _ => None,
        }
    }

    pub fn selection_mode(self, fields: &[&str]) -> Option<&'static str> {
        (fields.get(FormTableSlot::SelectionMode.index())?.trim() == "0").then_some("SingleRow")
    }

    pub fn row_selection_mode(self, fields: &[&str]) -> Option<&'static str> {
        (fields.get(FormTableSlot::RowSelectionMode.index())?.trim() == "1").then_some("Row")
    }

    pub fn header(self, fields: &[&str]) -> Option<bool> {
        self.explicit_false(fields, FormTableSlot::Header)
    }

    pub fn footer(self, fields: &[&str]) -> Option<bool> {
        (fields.get(FormTableSlot::Footer.index())?.trim() == "1").then_some(true)
    }

    pub const fn horizontal_scroll_bar_slot(self) -> usize {
        FormTableSlot::HorizontalScrollBar.index()
    }

    pub fn horizontal_scroll_bar(self, fields: &[&str]) -> Option<FormTableHorizontalScrollBar> {
        match fields.get(self.horizontal_scroll_bar_slot())?.trim() {
            "0" => Some(FormTableHorizontalScrollBar::DontUse),
            "1" => Some(FormTableHorizontalScrollBar::UseAlways),
            _ => None,
        }
    }

    pub fn horizontal_lines(self, fields: &[&str]) -> Option<bool> {
        self.explicit_false(fields, FormTableSlot::HorizontalLines)
    }

    pub fn vertical_lines(self, fields: &[&str]) -> Option<bool> {
        self.explicit_false(fields, FormTableSlot::VerticalLines)
    }

    pub fn use_alternation_row_color(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::UseAlternationRowColor)
    }

    pub fn auto_insert_new_row(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::AutoInsertNewRow)
    }

    pub fn enable_start_drag(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::EnableStartDrag)
    }

    pub fn enable_drag(self, fields: &[&str]) -> Option<bool> {
        self.explicit_true(fields, FormTableSlot::EnableDrag)
    }

    pub fn file_drag_mode_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::FILE_DRAG_MODE_REVERSE_OFFSET)?;
        FormTableFileDragMode::from_raw(fields.get(slot)?)?;
        Some(slot)
    }

    pub fn file_drag_mode_raw_code(self, value: &str) -> Option<&'static str> {
        match value {
            "AsFile" => Some("0"),
            "AsFileRef" => Some("1"),
            _ => None,
        }
    }

    pub fn file_drag_mode(self, fields: &[&str]) -> Option<&'static str> {
        match FormTableFileDragMode::from_raw(fields.get(self.file_drag_mode_slot(fields)?)?)? {
            FormTableFileDragMode::AsFile => Some("AsFile"),
            FormTableFileDragMode::Omit => None,
        }
    }

    pub fn skip_on_input(self, fields: &[&str]) -> Option<bool> {
        match FormTableSkipOnInput::from_raw(Self::reverse_field(
            fields,
            Self::SKIP_ON_INPUT_REVERSE_OFFSET,
        )?)? {
            FormTableSkipOnInput::False => Some(false),
            FormTableSkipOnInput::True => Some(true),
            FormTableSkipOnInput::Omit => None,
        }
    }

    pub fn search_on_input_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = fields
            .len()
            .checked_sub(Self::SEARCH_ON_INPUT_REVERSE_OFFSET)?;
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    pub fn search_on_input(self, fields: &[&str]) -> Option<FormTableSearchOnInput> {
        match fields.get(self.search_on_input_slot(fields)?)?.trim() {
            "0" => Some(FormTableSearchOnInput::Use),
            "1" => Some(FormTableSearchOnInput::DontUse),
            _ => None,
        }
    }

    pub fn initial_list_view_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = FormTableSlot::InitialListView.index();
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    pub fn initial_list_view(self, fields: &[&str]) -> Option<FormTableInitialListView> {
        match fields.get(self.initial_list_view_slot(fields)?)?.trim() {
            "0" => Some(FormTableInitialListView::Beginning),
            "1" => Some(FormTableInitialListView::End),
            _ => None,
        }
    }

    pub fn initial_tree_view_slot(self, fields: &[&str]) -> Option<usize> {
        let slot = FormTableSlot::InitialTreeView.index();
        matches!(fields.get(slot)?.trim(), "0" | "1" | "2").then_some(slot)
    }

    pub fn initial_tree_view(self, fields: &[&str]) -> Option<&'static str> {
        match fields.get(self.initial_tree_view_slot(fields)?)?.trim() {
            "1" => Some("ExpandTopLevel"),
            "2" => Some("ExpandAllLevels"),
            _ => None,
        }
    }

    fn reverse_field<'a>(fields: &[&'a str], reverse_offset: usize) -> Option<&'a str> {
        fields
            .len()
            .checked_sub(reverse_offset)
            .and_then(|slot| fields.get(slot))
            .copied()
    }

    fn explicit_true(self, fields: &[&str], slot: FormTableSlot) -> Option<bool> {
        (fields.get(slot.index())?.trim() == "1").then_some(true)
    }

    fn explicit_false(self, fields: &[&str], slot: FormTableSlot) -> Option<bool> {
        (fields.get(slot.index())?.trim() == "0").then_some(false)
    }

    fn non_zero_u32(self, fields: &[&str], slot: FormTableSlot) -> Option<String> {
        let value = fields.get(slot.index())?.trim();
        (value != "0" && value.parse::<u32>().is_ok()).then(|| value.to_string())
    }
}

impl FormSpreadsheetDocumentFieldProperties {
    /// The conditional `UserVisible`-common prefix shifts every top-level
    /// member of the record by one, and this reader addresses three of them --
    /// the record length, the discriminator and the `DefaultItem` flag.  Its
    /// guard used to spell all three at offset `0`, so a shifted record was
    /// refused outright and the field lost `VerticalScrollBar`,
    /// `HorizontalScrollBar`, `ViewScalingMode`, `Output`, `Protection`, the
    /// geometry pair and everything else this tuple carries -- 27 ERP УХ forms
    /// whose whole remaining diff is exactly that.  The offset is the one
    /// `FormFieldSchema` already computed and stored to reach this tuple at
    /// all (`OPTIONS_BASE_SLOT + offset`); the *option* slots do not shift,
    /// because the shift is on the record, not inside the tuple.
    fn from_raw_layout(fields: &[&str], options: &[&str], top_level_offset: usize) -> Option<Self> {
        if fields.len() != 59 + top_level_offset
            || fields.get(5 + top_level_offset).map(|field| field.trim()) != Some("6")
            || options.len() != 32
            || options.first().map(|field| field.trim()) != Some("13")
        {
            return None;
        }

        let option = |slot: usize| options.get(slot).map(|field| field.trim());
        let dimension = |slot: usize, default: &str| {
            option(slot)
                .filter(|value| *value != "0" && *value != default)
                .filter(|value| value.parse::<u32>().is_ok())
                .map(str::to_owned)
        };
        let explicit_true = |slot: usize| (option(slot) == Some("1")).then_some(true);
        let explicit_false = |slot: usize| (option(slot) == Some("0")).then_some(false);
        let scroll_bar = |slot: usize| match option(slot) {
            Some("0") => Some(false),
            Some("1") => Some(true),
            _ => None,
        };

        Some(Self {
            default_item: (fields.get(16 + top_level_offset)?.trim() == "1").then_some(true),
            width: dimension(1, "50"),
            height: dimension(2, "10"),
            auto_max_width: explicit_false(20),
            auto_max_height: explicit_false(23),
            vertical_stretch: explicit_false(4),
            show_grid: explicit_true(5),
            show_headers: explicit_true(6),
            show_cell_names: explicit_true(25),
            show_row_and_column_names: explicit_true(26),
            vertical_scroll_bar: scroll_bar(28),
            horizontal_scroll_bar: scroll_bar(29),
            edit: explicit_true(13),
            // Slot 30 is one code, not a two-value flag with a hole in it: of
            // the 222 `SpreadSheetDocumentField` option tuples UT 11.5.27.75
            // spells out, 190 hold `1` and write nothing, 15 hold `0` and write
            // `WhenActive`, 1 holds `3` and writes
            // `WhenMultipleCellsSelected`, and the remaining 16 hold `2` --
            // which are, item for item, exactly the 16 items the platform
            // writes `<SelectionShowMode>DontShow</SelectionShowMode>` on, with
            // no miss and no item written where the platform writes none.
            selection_show_mode: match option(30) {
                Some("0") => Some("WhenActive"),
                Some("2") => Some("DontShow"),
                Some("3") => Some("WhenMultipleCellsSelected"),
                Some("4") => Some("WhenMultipleCellsSelectedWhenActive"),
                _ => None,
            },
            // Slot 12 is one code, not a flag with a hole in it, and it uses
            // the same `1`/`2` pairing the `Table` header does: of the 184
            // `SpreadSheetDocumentField` option tuples UT 11.5.27.75 spells
            // out, 180 hold `0` and write nothing, 3 hold `1` and write
            // `Enable`, and the one that holds `2` is the one the platform
            // writes `<Output>Disable</Output>` on.  Reading only `1` lost it.
            output: form_output_code(option(12)),
            protection: explicit_true(10),
            enable_start_drag: explicit_false(16),
            enable_drag: explicit_false(17),
            // Of the 222 `SpreadSheetDocumentField` option tuples UT
            // 11.5.27.75 spells out, slot 19 holds `1` on exactly the 40 items
            // the platform writes `<ViewScalingMode>Normal</ViewScalingMode>`
            // on and `0` on the other 182, with no miss on either side.  The
            // slot had no reader, so none of the 40 was ever written.
            // `2` is `Large`: Монитор `Catalogs/Взаимоблокировки/Forms/
            // ФормаАнализа`, `СхемаДедлока`.
            view_scaling_mode: match option(19) {
                Some("1") => Some("Normal"),
                Some("2") => Some("Large"),
                _ => None,
            },
            // Slot 14 is the group ruler switch: 218 of the 222 native
            // `SpreadSheetDocumentField` option tuples hold `1` and carry no
            // `<ShowGroups>`, and the 4 that hold `0` are exactly the 4 the
            // platform writes `<ShowGroups>false</ShowGroups>` on.  No other
            // code occurs.
            show_groups: explicit_false(14),
            // The isolated sweep also produced 1 for DontShow.
            drawing_selection_show_mode: match option(31) {
                Some("0") => Some("Show"),
                Some("1") => Some("DontShow"),
                _ => None,
            },
        })
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableRootPropertyBagKey {
    RestoreCurrentRow,
    TopLevelParent,
    ShowRoot,
    AllowRootChoice,
}

impl FormTableRootPropertyBagKey {
    pub const EMPTY_PARENT_KEY: &'static str = "10";

    pub const fn key(self) -> usize {
        match self {
            Self::RestoreCurrentRow => 9,
            Self::TopLevelParent => 10,
            Self::ShowRoot => 11,
            Self::AllowRootChoice => 12,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableUseRestrictions {
    Fields,
    Parameters,
}

impl FormTableUseRestrictions {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Fields => "0",
            Self::Parameters => "1",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Fields, Self::Parameters]
            .into_iter()
            .find(|entry| entry.key() == key)
    }

    /// Relative to the settings composer, including a report's composer.
    pub fn for_composer(path: &str) -> Option<Self> {
        match path {
            "Settings.Filter.FilterAvailableFields"
            | "Settings.Order.OrderAvailableFields"
            | "Settings.Selection.SelectionAvailableFields"
            | "FixedSettings.Selection.SelectionAvailableFields" => Some(Self::Fields),
            "Settings.DataParameters"
            | "Settings.OutputParameters"
            | "Settings.ConditionalAppearance[0].Appearance" => Some(Self::Parameters),
            _ => None,
        }
    }

    pub fn for_current_row(parent: &str, path: &str) -> Option<Self> {
        if parent != "Settings" {
            return None;
        }
        match path {
            "ItemSelection.SelectionAvailableFields"
            | "ItemGroupFields.GroupFieldsAvailableFields" => Some(Self::Fields),
            "ItemOutputParameters" => Some(Self::Parameters),
            _ => None,
        }
    }

    fn document_type(self) -> &'static str {
        match self {
            Self::Fields => "54ea12c9-d306-418f-93c0-586cb80d41a5",
            Self::Parameters => "f33178f9-6060-48d3-bcd4-3f8682618c3f",
        }
    }

    /// Skip unrelated subtrees. The counted bag still has to match exactly.
    pub fn may_be_present(record: &str) -> bool {
        [Self::Fields, Self::Parameters]
            .iter()
            .any(|kind| record.contains(kind.document_type()))
    }

    /// Stored property key, document type UUID and empty settings XML.
    pub fn empty_document(self) -> (&'static str, &'static str, String) {
        let root = match self {
            Self::Fields => "AvailableFieldUseRestrictions",
            Self::Parameters => "AvailableParameterUseRestrictions",
        };
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
             <{root} xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\" \
             xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"/>"
        );
        (self.key(), self.document_type(), xml)
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTablePropertyBagKey {
    AutoRefresh,
    AutoRefreshPeriod,
    Period,
    ChoiceFoldersAndItems,
    RowFilter,
    RestoreCurrentRow,
    UpdateOnDataChange,
    TopLevelParent,
    UserSettingsGroup,
    PicturePathString,
    AllowGettingCurrentRowUrl,
}

impl FormTablePropertyBagKey {
    pub fn empty_key(tag: &str) -> Option<&'static str> {
        match tag {
            "RowFilter" => Some(Self::RowFilter.key()),
            "TopLevelParent" => Some(FormTableRootPropertyBagKey::EMPTY_PARENT_KEY),
            _ => None,
        }
    }

    pub fn empty_xml(self, tab: &str) -> String {
        match self {
            Self::RowFilter => format!("{tab}\t<RowFilter/>\r\n"),
            Self::TopLevelParent => format!("{tab}<TopLevelParent/>\r\n"),
            _ => String::new(),
        }
    }

    pub const EMPTY_STRING: &'static str = r#"{"S",""}"#;
    /// The no-period representation written by native_table_property_bag.
    /// The explicit Custom period carries a separate type and date pair.
    pub const EMPTY_PERIOD: &'static str = r##"{"#",2fdc88ec-7c9b-43cd-8b0d-7d4dbbd0d1b3}"##;

    pub const fn key(self) -> &'static str {
        match self {
            Self::AutoRefresh => "5",
            Self::AutoRefreshPeriod => "6",
            Self::Period => "7",
            Self::ChoiceFoldersAndItems => "8",
            // `RowFilter` is key 13, not key 10.  Walking the counted bag of
            // all 4 543 native `Table` items of UT 11.5.27.75 (the walk reads
            // cleanly on every one of them): key 13 is present, and always as
            // the undefined marker `{"U"}`, on exactly the 1 986 tables whose
            // document carries `<RowFilter xsi:nil="true"/>` and absent on the
            // other 2 557.  Key 10 also holds `{"U"}` -- on 1 947 tables, none
            // of which writes a `<RowFilter>` -- so reading it as the filter
            // answered for a different member on every dynamic list.
            Self::RowFilter => "13",
            Self::RestoreCurrentRow => "9",
            Self::UpdateOnDataChange => "14",
            Self::TopLevelParent => "15",
            Self::UserSettingsGroup => "16",
            Self::PicturePathString => "19",
            Self::AllowGettingCurrentRowUrl => "20",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormTableOrdinaryTailKey {
    RowFilter,
}

impl FormTableOrdinaryTailKey {
    pub const fn key(self) -> &'static str {
        match self {
            Self::RowFilter => "13",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormInputFieldExtendedOptionSlot {
    ChoiceList,
    Width,
    Height,
    HorizontalStretch,
    VerticalStretch,
    Wrap,
    PasswordMode,
    MultiLine,
    ExtendedEdit,
    MarkNegatives,
    ChoiceListButton,
    ChoiceButton,
    ClearButton,
    SpinButton,
    OpenButton,
    MinValue,
    MaxValue,
    Mask,
    ListChoiceMode,
    ChoiceButtonPicture,
    ChoiceListHeight,
    DropListWidth,
    QuickChoice,
    ChoiceFoldersAndItems,
    ChoiceForm,
    ChoiceParameterLinks,
    ChoiceParameters,
    AutoChoiceIncomplete,
    AutoMarkIncomplete,
    ChooseType,
    IncompleteChoiceMode,
    AvailableTypes,
    Format,
    EditFormat,
    Font,
    TextEdit,
    TypeLink,
    EditTextUpdate,
    CreateButton,
    ChoiceButtonRepresentation,
    DropListButton,
    ChoiceHistoryOnInput,
    AutoMaxWidth,
    MaxWidth,
    AutoMaxHeight,
    MaxHeight,
    TypeDomainEnabled,
    HeightControlVariant,
    ChoiceParameterLinksDuplicate,
    ExtendedEditMultipleValues,
    AutoShowOpenButtonMode,
    AutoShowClearButtonMode,
    AutoCorrectionOnTextInput,
    SpellCheckingOnTextInput,
    SpecialTextInputMode,
    MultipleValuesOptions,
    AutoCapitalizationOnTextInput,
    OnScreenKeyboardReturnKeyText,
    AutofillHint,
}

impl FormInputFieldExtendedOptionSlot {
    pub const fn index(self) -> usize {
        match self {
            Self::ChoiceList => 1,
            Self::Width => 2,
            Self::Height => 3,
            Self::HorizontalStretch => 4,
            Self::VerticalStretch => 5,
            Self::Wrap => 6,
            Self::PasswordMode => 7,
            Self::MultiLine => 8,
            Self::ExtendedEdit => 9,
            // `1` writes `<MarkNegatives>true</MarkNegatives>` and `2` writes
            // nothing, on every one of the 46 850 `InputField` items of the
            // attributable native forms with no counter-example.
            Self::MarkNegatives => 10,
            Self::ChoiceListButton => 11,
            Self::ChoiceButton => 12,
            Self::ClearButton => 13,
            Self::SpinButton => 14,
            Self::OpenButton => 15,
            Self::MinValue => 16,
            Self::MaxValue => 17,
            Self::Mask => 18,
            Self::ListChoiceMode => 19,
            Self::ChoiceButtonPicture => 20,
            // A zero writes nothing; any other value is written verbatim. Holds on
            // all 46 850 attributable `InputField` items with no counter-example.
            Self::ChoiceListHeight => 21,
            Self::DropListWidth => 22,
            Self::QuickChoice => 23,
            Self::ChoiceFoldersAndItems => 24,
            // The slot immediately ahead of the mirrored link collections holds
            // the chosen selection form as a design-time object identifier. Over
            // all 49 916 `InputField` option tuples of the native UT 11.5.27.75
            // form bodies it takes 20 values and is a total function of the
            // platform's `<ChoiceForm>`: the nil identifier on 49 839 tuples,
            // none of whose items carries the element, and 19 non-nil
            // identifiers that map one-to-one onto the 19 distinct references
            // the platform writes, with no item missing on either side and no
            // identifier ever spelled two ways.
            Self::ChoiceForm => 25,
            Self::ChoiceParameterLinks => 26,
            Self::ChoiceParameters => 27,
            Self::AutoChoiceIncomplete => 28,
            Self::Format => 29,
            Self::EditFormat => 30,
            Self::AutoMarkIncomplete => 31,
            Self::ChooseType => 32,
            Self::IncompleteChoiceMode => 33,
            // The slot holds an ordinary serialized type pattern, and it is the
            // only slot of the tuple that does: sweeping every slot of every one
            // of the 49 951 `InputField` option tuples of the native UT
            // 11.5.27.75 forms, slot 34 parses as a type pattern on all 49 951
            // and no other slot parses on any. It is empty (`{"Pattern"}`) on
            // 49 937 of them and carries types on 14 - exactly, item for item,
            // the 14 `InputField` items across 13 forms on which the platform
            // writes an `<AvailableTypes>` block, with no item missing from
            // either side. The decoded type sequence equals the platform's own
            // `<v8:Type>` sequence on all 14, including the one item that lists
            // five types with three qualifier groups.
            Self::AvailableTypes => 34,
            Self::Font => 40,
            Self::TextEdit => 41,
            Self::TypeLink => 42,
            Self::EditTextUpdate => 43,
            Self::CreateButton => 45,
            Self::ChoiceButtonRepresentation => 46,
            Self::DropListButton => 47,
            Self::ChoiceHistoryOnInput => 48,
            Self::AutoMaxWidth => 49,
            Self::MaxWidth => 50,
            Self::AutoMaxHeight => 52,
            Self::MaxHeight => 53,
            // `0` writes `<TypeDomainEnabled>false</TypeDomainEnabled>`, `1`
            // writes nothing; no other code occurs on the attributable items.
            Self::TypeDomainEnabled => 35,
            // `2 -> UseContentHeight`, `1 -> UseHeightInFormRows`, `0 -> nothing`.
            Self::HeightControlVariant => 54,
            Self::ChoiceParameterLinksDuplicate => 64,
            Self::ExtendedEditMultipleValues => 65,
            // `1 -> Always`, `2 -> FilledOnly`, `0` writes nothing. Of the
            // 49 951 `InputField` option tuples the UT 11.5.27.75 form bodies
            // spell out, 49 936 hold `0` here and none of their items carries
            // an `<AutoShowOpenButtonMode>`; the 13 that hold `2` and the 2
            // that hold `1` are, item for item, exactly the eight items the
            // platform writes `FilledOnly` on and the two it writes `Always`
            // on -- no other code occurs and there is no miss on either side.
            Self::AutoShowOpenButtonMode => 56,
            // `2 -> FilledOnly`, `0` writes nothing.  Of the 50 065
            // `InputField` option tuples the UT 11.5.27.75 form bodies spell
            // out, 50 060 hold `0` here and none of their items carries an
            // `<AutoShowClearButtonMode>`; the 5 that hold `2` are, item for
            // item, exactly the 5 the platform writes `FilledOnly` on.  No
            // other code occurs in the slot.
            Self::AutoShowClearButtonMode => 55,
            // `2 -> DontUse`, `0` writes nothing: 50 064 tuples hold `0` and
            // write nothing, the one that holds `2` is the one item the
            // platform writes `<AutoCorrectionOnTextInput>DontUse</...>` on,
            // and no other code occurs.
            Self::AutoCorrectionOnTextInput => 57,
            // The same two codes one slot further on, and the same score:
            // 50 064 zeros with no element, one `2` on the one item that says
            // `<SpellCheckingOnTextInput>DontUse</...>`.
            Self::SpellCheckingOnTextInput => 58,
            // The XML 2.21 DigitsAndPunctuation field carries 2 in the same
            // slot as Email, PhoneNumber and Digits on 8.3.27.
            Self::SpecialTextInputMode => 60,
            // Three more single-code slots in the same run, each measured the
            // same way and each written by only one of the eight stand
            // corpora.  Of the 12 546 `InputField` option tuples the
            // Документооборот КОРП 3.0.21.3 form bodies spell out, slot 59
            // holds `0` on 12 544 and `3` on exactly the 2 items the platform
            // writes `<AutoCapitalizationOnTextInput>Sentences</...>` on; slot
            // 61 holds `0` on 12 545 and `7` on exactly the one that says
            // `<OnScreenKeyboardReturnKeyText>Done</...>`; slot 63 holds `0`
            // on 12 544 and `1` on exactly the one that says
            // `<AutofillHint>FullName</...>`.  БСП demo (5 138 tuples) and УТ
            // 11.5.27.75 (50 065) hold `0` in all three slots throughout and
            // write none of the three elements.  No other code occurs
            // anywhere, so a code these tables do not name writes nothing.
            Self::AutoCapitalizationOnTextInput => 59,
            Self::OnScreenKeyboardReturnKeyText => 61,
            Self::AutofillHint => 63,
            // The multiple-values sub-tuple.  It is the bare `{0}` on 50 058
            // of the 50 065 tuples, none of whose items carries either of the
            // two properties below, and a seven-member record on the other 7.
            Self::MultipleValuesOptions => 62,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormFieldTopLevelSlot {
    DefaultItem,
    AutoCellHeight,
    TitleTextColor,
    TitleFont,
    FooterTextColor,
    FooterFont,
}

impl FormFieldTopLevelSlot {
    /// Unspecified part of a newly created extended input header, up to the payload.
    pub const EXTENDED_HEADER: std::ops::Range<usize> = 25..FormFieldSchema::OPTIONS_BASE_SLOT;

    pub const fn index(self, top_level_offset: usize) -> usize {
        match self {
            Self::DefaultItem => 16 + top_level_offset,
            Self::AutoCellHeight => 28 + top_level_offset,
            // The title colour is the slot immediately ahead of the title font,
            // exactly as it is for the grouping controls (16 before 17) and for
            // `Table` (49 before 50). On the 90 000-odd field items of the
            // native UT 11.5.27.75 form dumps this slot holds the unset colour
            // on every item without a `<TitleTextColor>` and a readable colour
            // on every one of the 180 that carry it.
            Self::TitleTextColor => 31 + top_level_offset,
            Self::TitleFont => 32 + top_level_offset,
            // The footer's own colour and font sit two and four slots past the
            // title's. The colour slot holds the unset tuple on every native
            // field item without a `<FooterTextColor>` and a readable style
            // reference on all 6 that carry one; the font slot holds the empty
            // `AutoFont` default on every item without a `<FooterFont>` and a
            // font tuple on all 43 that carry one.
            Self::FooterTextColor => 34 + top_level_offset,
            Self::FooterFont => 36 + top_level_offset,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormLabelFieldOptionSlot {
    Width,
    Height,
    HorizontalStretch,
    VerticalStretch,
    MarkNegatives,
    Format,
    Hiperlink,
    TextColor,
    Font,
    AutoMaxWidth,
    MaxWidth,
    AutoMaxHeight,
    MaxHeight,
    PasswordMode,
}

impl FormLabelFieldOptionSlot {
    /// Slots of the 20-member `11`-discriminated `LabelField` option tuple.
    ///
    /// The geometry slots are the ones that reproduce every `<Width>`,
    /// `<Height>`, `<MaxWidth>`, `<MaxHeight>`, `<AutoMaxWidth>`,
    /// `<AutoMaxHeight>`, `<HorizontalStretch>` and `<VerticalStretch>` the
    /// platform writes on the 8 337 `LabelField` items of the native
    /// "1С:Управление торговлей 11.5.27.75" form dumps, with no misses and no
    /// false positives on the items that carry none of them.
    pub const fn index(self) -> usize {
        match self {
            Self::Width => 1,
            Self::Height => 2,
            Self::HorizontalStretch => 3,
            Self::VerticalStretch => 4,
            // `1` writes `<MarkNegatives>true</MarkNegatives>` and `2` writes
            // nothing, on every one of the 28 558 `LabelField` items of the
            // attributable native forms with no counter-example.
            Self::MarkNegatives => 5,
            Self::Format => 6,
            Self::Hiperlink => 7,
            Self::TextColor => 8,
            Self::Font => 10,
            // 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145: both bag revisions
            // encode false/true/absent as 0/1/2 (true measured synthetically).
            Self::PasswordMode => 11,
            Self::AutoMaxWidth => 15,
            Self::MaxWidth => 16,
            Self::AutoMaxHeight => 18,
            Self::MaxHeight => 19,
        }
    }
}

#[cfg(test)]
mod unemitted_property_tests {
    use super::*;

    /// A `Page` (discriminator `4`) carrying the conditional `UserVisible`
    /// prefix is a valid grouping layout; the discriminator whitelist used to
    /// drop it, and with it the whole page and its subtree.
    ///
    /// `CommandBar` (`0`), `Popup` (`1`) and `ButtonGroup` (`6`) were folded
    /// into the admitted set alongside `ColumnGroup`/`Pages`/`Page`/
    /// `UsualGroup` once real ERP УХ 3.2.12.6 bytes proved they carry the
    /// identical prefix tuple on the identical `31 + 2k` progression --
    /// see `docs/evidence` and this crate's
    /// `form-conditional-group-command-bar-popup-buttongroup` fixture.
    /// `ContextMenu`/`AutoCommandBar` (`8`/`9`) genuinely stay out *of this
    /// arm*: they carry the same tuple on a different, one-shorter `30 + 2k`
    /// floor (the arm below), so at these odd `31 + 2k` counts neither arm
    /// admits them.
    #[test]
    fn conditional_group_prefix_admits_pages() {
        for count in [31usize, 33, 35, 37] {
            for discriminator in ["0", "1", "2", "3", "4", "5", "6"] {
                assert!(
                    FormConditionalGroupSchema::from_raw_layout(
                        "22",
                        count,
                        Some(false),
                        Some(discriminator),
                    )
                    .is_some(),
                    "count {count} discriminator {discriminator}"
                );
            }
            // `ContextMenu`/`AutoCommandBar` carry the prefix on the
            // shorter `30 + 2k` floor (the arm below), never this one.
            for discriminator in ["8", "9"] {
                assert!(
                    FormConditionalGroupSchema::from_raw_layout(
                        "22",
                        count,
                        Some(false),
                        Some(discriminator),
                    )
                    .is_none(),
                    "count {count} discriminator {discriminator}"
                );
            }
        }
        // The length progression is unchanged: an even offset past 31 is required.
        assert!(
            FormConditionalGroupSchema::from_raw_layout("22", 34, Some(false), Some("4")).is_none()
        );
        // A page without the prefix marker is not a conditional layout.
        assert!(FormConditionalGroupSchema::from_raw_layout("22", 33, None, Some("4")).is_none());
    }

    /// A `UsualGroup` reads its tooltip representation at `field_count - 7`,
    /// like every other grouping control.  The old whitelist stopped at 36.
    #[test]
    fn usual_group_tooltip_representation_follows_the_length_progression() {
        for count in [30usize, 32, 34, 36, 38, 40, 52] {
            let schema = form_tooltip_representation_schema("22", count, "UsualGroup", Some("5"))
                .unwrap_or_else(|| panic!("field count {count}"));
            assert_eq!(schema.slot(), count - 7, "field count {count}");
        }
        // An odd count is not a member of the progression.
        assert!(form_tooltip_representation_schema("22", 37, "UsualGroup", Some("5")).is_none());
        // A discriminator that does not belong to `UsualGroup` still fails.
        assert!(form_tooltip_representation_schema("22", 38, "UsualGroup", Some("2")).is_none());
    }

    /// `Shape` (reverse offset 8) and `PictureLocation` (reverse offset 5) of a
    /// `Button`, at both observed field counts.
    #[test]
    fn button_shape_and_picture_location_read_the_fixed_tail() {
        for count in [52usize, 53] {
            let schema = FormButtonShapeSchema::from_raw_layout("31", count, "Button")
                .unwrap_or_else(|| panic!("field count {count}"));
            let mut fields = vec!["0"; count];
            assert_eq!(schema.shape(&fields), None);
            assert_eq!(schema.picture_location(&fields), None);
            fields[count - 8] = "1";
            fields[count - 5] = "1";
            assert_eq!(schema.shape(&fields), Some("Usual"));
            assert_eq!(schema.picture_location(&fields), Some("Left"));
            fields[count - 8] = "2";
            fields[count - 5] = "2";
            assert_eq!(schema.shape(&fields), Some("Oval"));
            assert_eq!(schema.picture_location(&fields), Some("Right"));
        }
        assert!(FormButtonShapeSchema::from_raw_layout("31", 51, "Button").is_none());
        assert!(FormButtonShapeSchema::from_raw_layout("22", 52, "Popup").is_none());
    }

    /// A `Popup` keeps its shape representation in member 6 of its nine-member
    /// option tuple, with the same code table `Button` uses.
    #[test]
    fn popup_shape_representation_reads_the_option_tuple() {
        let mut options = vec![
            "7",
            r#"{4,0,{0},"",-1,-1,1,0,""}"#,
            "{0}",
            "2",
            "3",
            "0",
            "0",
            "{3,4,{0}}",
            "{3,4,{0}}",
        ];
        let schema = FormPopupShapeRepresentationSchema::from_raw_layout("22", "Popup", &options)
            .expect("observed popup option tuple");
        assert_eq!(schema.shape_representation(&options), None);
        for (code, expected) in [("1", "Always"), ("2", "WhenActive"), ("3", "None")] {
            options[6] = code;
            assert_eq!(schema.shape_representation(&options), Some(expected));
        }
        // A tuple of another shape is not a popup option tuple.
        assert!(
            FormPopupShapeRepresentationSchema::from_raw_layout("22", "Popup", &options[..8])
                .is_none()
        );
        assert!(
            FormPopupShapeRepresentationSchema::from_raw_layout("22", "Pages", &options).is_none()
        );
    }

    /// The six `SearchStringAddition` properties, read off the observed
    /// eleven-member option tuple and the two top-level slots.
    #[test]
    fn search_string_addition_reads_its_geometry_and_alignment() {
        let mut options = vec![
            "1",
            "0",
            "2",
            "{3,4,{0}}",
            "{3,4,{0}}",
            "{3,4,{0}}",
            "{7,3,0,1,100}",
            "{0,1,0}",
            "1",
            "0",
            "0",
        ];
        let mut fields = vec!["0"; 24];
        fields[11] = "0";
        fields[21] = "3";
        let schema = FormSearchStringAdditionSchema::from_raw_layout(
            "5",
            24,
            "SearchStringAddition",
            &options,
        )
        .expect("observed addition layout");
        let quiet = schema.properties(&fields, &options);
        assert_eq!(quiet.width, None);
        assert_eq!(quiet.max_width, None);
        assert_eq!(quiet.horizontal_stretch, None);
        assert_eq!(quiet.auto_max_width, None);
        assert_eq!(quiet.group_horizontal_align, None);
        assert_eq!(quiet.tooltip_representation, None);

        options[1] = "40";
        options[2] = "0";
        options[8] = "0";
        options[9] = "26";
        fields[11] = "3";
        fields[21] = "2";
        let loud = schema.properties(&fields, &options);
        assert_eq!(loud.width.as_deref(), Some("40"));
        assert_eq!(loud.max_width.as_deref(), Some("26"));
        assert_eq!(loud.horizontal_stretch, Some(false));
        assert_eq!(loud.auto_max_width, Some(false));
        assert_eq!(loud.group_horizontal_align, Some("Right"));
        assert_eq!(loud.tooltip_representation, Some("Button"));

        assert!(
            FormSearchStringAdditionSchema::from_raw_layout(
                "5",
                24,
                "ViewStatusAddition",
                &options
            )
            .is_none()
        );
        assert!(
            FormSearchStringAdditionSchema::from_raw_layout(
                "5",
                26,
                "SearchStringAddition",
                &options
            )
            .is_none()
        );
    }
}

#[cfg(test)]
mod table_tail_property_tests {
    use super::*;

    /// A minimal `Table` record of the observed shape: wrapper `55`, first
    /// field `55`, 99 base fields plus an even-sized suffix, every slot the
    /// layout gate reads holding a code it accepts.
    fn table_fields(len: usize) -> Vec<&'static str> {
        assert!(len >= 99 && (len - 99).is_multiple_of(2));
        let mut fields = vec!["0"; len];
        fields[0] = "55";
        // FormTableSlot codes the gate insists on.
        for slot in [
            12usize, 14, 16, 17, 18, 22, 23, 24, 25, 26, 28, 30, 32, 33, 36, 37, 38, 39, 52, 53,
        ] {
            fields[slot] = "0";
        }
        fields[19] = "10"; // Width
        fields[20] = "10"; // Height
        fields[54] = "0"; // empty counted property bag
        // Fixed-tail scalars the gate parses.
        fields[len - 2] = "0"; // FileDragMode
        fields[len - 34] = "0"; // MultipleChoice
        fields[len - 30] = "0"; // SkipOnInput
        fields[len - 29] = "0"; // SearchOnInput
        fields[len - 5] = "0"; // CurrentRowUse
        fields[len - 15] = "1"; // AutoMaxWidth
        fields[len - 36] = "2"; // AutoAddIncomplete
        // The four properties under test, in their "writes nothing" codes.
        fields[len - 37] = "2"; // AutoMarkIncomplete
        fields[len - 8] = "0"; // HeightControlVariant
        fields[len - 7] = "1"; // AutoMaxRowsCount
        fields[len - 6] = "0"; // MaxRowsCount
        fields[7] = "0"; // TitleHeight
        fields[29] = "1"; // FooterHeight
        fields[40] = "0"; // Output
        fields
    }

    #[test]
    fn initial_admission_checks_every_counted_table_pair() {
        let mut fields = table_fields(103);
        fields[1] = "{1,1}";
        fields[54..61].copy_from_slice(&[
            "3",
            "13",
            r#"{"U"}"#,
            "19",
            r#"{"S",""}"#,
            "5",
            r#"{"B",0}"#,
        ]);
        fields[61..66].copy_from_slice(&["{0}", "{0}", "0", "0", "0"]);
        fields[70..73].copy_from_slice(&["{0}", r#""""#, r#""""#]);
        fields[76..87].copy_from_slice(&[
            "1", "{0}", "0", "0", "0", "1", "{0}", "1", "{0}", "1", "{0}",
        ]);
        let valid = |f: &[&str]| {
            FormControlFramingSchema::from_raw_layout(f, |slot| {
                use FormControlMemberKind::*;
                match f[slot].as_bytes().first() {
                    Some(b'{') => Record,
                    Some(b'"') => Quoted,
                    _ => Number,
                }
            })
            .is_some()
        };
        assert!(
            FormTableSchema::from_raw_layout("55", "Table", &fields).is_some(),
            "table"
        );
        assert!(valid(&fields));
        for (slot, invalid) in [(55, "bogus"), (57, "13"), (59, "05"), (56, "42")] {
            let mut bad = fields.clone();
            bad[slot] = invalid;
            assert!(!valid(&bad), "field {slot}");
        }
    }

    #[test]
    fn table_title_location_reads_all_sides_and_keeps_the_table_default() {
        for (raw, expected) in [
            ("0", None),
            ("1", Some("Auto")),
            ("2", Some("Left")),
            ("3", Some("Top")),
            ("4", Some("Right")),
            ("5", Some("Bottom")),
            ("6", None),
        ] {
            let mut fields = table_fields(99);
            fields[6] = raw;
            let schema = FormTableSchema::from_raw_layout("55", "Table", &fields).unwrap();
            assert_eq!(schema.title_location(&fields), expected, "code {raw}");
        }
    }

    #[test]
    fn table_tail_scalars_are_read_at_their_reverse_offsets() {
        for len in [99usize, 101, 141] {
            let mut fields = table_fields(len);
            let schema = FormTableSchema::from_raw_layout("55", "Table", &fields)
                .unwrap_or_else(|| panic!("field count {len}"));
            assert_eq!(schema.auto_mark_incomplete(&fields), None);
            assert_eq!(schema.height_control_variant(&fields), None);
            assert_eq!(schema.auto_max_rows_count(&fields), None);
            assert_eq!(schema.max_rows_count(&fields), None);
            assert_eq!(schema.title_height(&fields), None);
            assert_eq!(schema.footer_height(&fields), None);
            assert_eq!(schema.output(&fields), None);

            fields[len - 37] = "1";
            fields[len - 8] = "3";
            fields[len - 7] = "0";
            fields[len - 6] = "13";
            fields[7] = "5";
            fields[29] = "0";
            fields[40] = "2";
            let schema = FormTableSchema::from_raw_layout("55", "Table", &fields)
                .unwrap_or_else(|| panic!("field count {len}"));
            assert_eq!(schema.auto_mark_incomplete(&fields), Some(true));
            assert_eq!(
                schema.height_control_variant(&fields),
                Some("UseContentHeight")
            );
            assert_eq!(schema.auto_max_rows_count(&fields), Some(false));
            assert_eq!(schema.max_rows_count(&fields).as_deref(), Some("13"));
            assert_eq!(schema.title_height(&fields).as_deref(), Some("5"));
            assert_eq!(schema.footer_height(&fields).as_deref(), Some("0"));
            assert_eq!(schema.output(&fields), Some("Disable"));

            fields[len - 37] = "0";
            fields[len - 8] = "1";
            let schema = FormTableSchema::from_raw_layout("55", "Table", &fields).unwrap();
            assert_eq!(schema.auto_mark_incomplete(&fields), Some(false));
            assert_eq!(
                schema.height_control_variant(&fields),
                Some("UseHeightInFormRows")
            );
            fields[len - 8] = "2";
            let schema = FormTableSchema::from_raw_layout("55", "Table", &fields).unwrap();
            assert_eq!(
                schema.height_control_variant(&fields),
                Some("UseHeightInTableRows")
            );
        }
    }

    /// A code outside the observed table fails closed: the property is dropped,
    /// never guessed.
    #[test]
    fn unknown_tail_codes_write_nothing() {
        let len = 99usize;
        let mut fields = table_fields(len);
        fields[len - 8] = "9";
        fields[len - 37] = "7";
        fields[40] = "9";
        fields[len - 6] = "x";
        let schema = FormTableSchema::from_raw_layout("55", "Table", &fields).unwrap();
        assert_eq!(schema.height_control_variant(&fields), None);
        assert_eq!(schema.auto_mark_incomplete(&fields), None);
        assert_eq!(schema.output(&fields), None);
        assert_eq!(schema.max_rows_count(&fields), None);
    }

    #[test]
    fn table_row_input_mode_one_is_end_of_window() {
        let mut fields = table_fields(99);
        fields[FormTableSlot::RowInputMode.index()] = "1";
        let schema = FormTableSchema::from_raw_layout("55", "Table", &fields).unwrap();
        assert_eq!(schema.row_input_mode(&fields), Some("EndOfWindow"));
    }
}

#[cfg(test)]
mod track_bar_extent_tests {
    use super::*;

    #[test]
    fn native_src_special_fields_keep_height_limit_and_hidden_marks() {
        let gantt = [
            "3", "50", "10", "1", "1", "{0,1,0}", "0", "0", "0", "0", "0", "0", "0", "0", "2", "2",
        ];
        let schema =
            FormSpecialFieldSchema::from_raw_layout("37", 60, Some("12"), 0, &gantt, Some("1"))
                .unwrap();
        assert_eq!(schema.auto_max_width(&gantt), Some(false));
        assert_eq!(schema.auto_max_height(&gantt), Some(false));
        let track = [
            "2",
            "39",
            "1",
            "0",
            "0",
            "40",
            "200",
            "10",
            "0",
            "30",
            "5",
            "0",
            "{3,4,{0}}",
            "1",
            "0",
            "0",
            "1",
            "0",
        ];
        let schema =
            FormSpecialFieldSchema::from_raw_layout("37", 59, Some("10"), 0, &track, Some("2"))
                .unwrap();
        assert_eq!(schema.marking_appearance(&track), Some("DontShow"));
    }

    /// Evidence: `DataProcessors/СопоставлениеНоменклатурыБЭД/Forms/Форма`
    /// `ТочностьПоискаРегулирование` of 1C:Документооборот 3.0.17, whose option
    /// tuple is `{2,1,1,1,0,30,100,1,0,10,5,1,{3,4,{0}},0,20,0,1,0}` and whose
    /// native item writes `<MaxWidth>20</MaxWidth>`.
    #[test]
    fn a_track_bar_reads_its_max_width_from_member_14() {
        let options = [
            "2",
            "1",
            "1",
            "1",
            "0",
            "30",
            "100",
            "1",
            "0",
            "10",
            "5",
            "1",
            "{3,4,{0}}",
            "0",
            "20",
            "0",
            "1",
            "0",
        ];
        let schema =
            FormSpecialFieldSchema::from_raw_layout("37", 59, Some("10"), 0, &options, Some("2"))
                .unwrap();
        assert_eq!(schema.max_width(&options).as_deref(), Some("20"));
    }
}

/// List row operations belong to a main attribute even when the raw form
/// command set retains them on a form without one (LIMS selection forms).
pub fn form_list_row_command_requires_main_attribute(command: &str) -> bool {
    matches!(command, "Change" | "Choose" | "Copy" | "Create" | "Delete")
}

/// Font mask revisions 7 and 8 have the same member ordering. Revision 8
/// occurs in 8.3.27 forms and must retain the revision 7 interpretation.
pub struct FormFontMaskLayout;
impl FormFontMaskLayout {
    pub const AUTO_KIND: &'static str = "3";
    pub const EMPTY_MASK: &'static str = "0";

    pub fn recognizes_revision(revision: &str) -> bool {
        matches!(revision, "7" | "8")
    }

    /// The single-style AutoFont tuples measured on decorations and fields.
    pub fn is_auto_style([revision, kind, mask, value, tail, scale]: [&str; 6]) -> bool {
        Self::recognizes_revision(revision)
            && (kind, tail, scale) == (Self::AUTO_KIND, "1", "100")
            && matches!((mask, value), ("4", "700") | ("8", "1"))
    }
}

/// Percent scales serialize only when they differ from the 100% default.
pub fn form_nondefault_percent_scale(value: &str) -> Option<String> {
    (value != "100" && value.parse::<u32>().is_ok()).then(|| value.to_string())
}

/// A qualified query member cannot start a clause. Classifying the lexical
/// token keeps the binding walker independent of the query punctuation.
pub enum FormQueryLexeme {
    MemberSeparator,
    OpenParenthesis,
    CloseParenthesis,
    OpenBrace,
    CloseBrace,
    Other,
}
impl FormQueryLexeme {
    pub fn classify(token: &str) -> Self {
        match token {
            "." => Self::MemberSeparator,
            "(" => Self::OpenParenthesis,
            ")" => Self::CloseParenthesis,
            "{" => Self::OpenBrace,
            "}" => Self::CloseBrace,
            _ => Self::Other,
        }
    }
    pub fn is_member_separator(self) -> bool {
        matches!(self, Self::MemberSeparator)
    }
}

/// Only input fields own the multiple-value and metadata-member binding bag.
pub struct FormInputBindingLayout;
impl FormInputBindingLayout {
    pub fn applies_to(tag: &str) -> bool {
        tag == "InputField"
    }
}

/// The extended button trailer has a command uniqueness flag two members
/// before its end; compact button layouts have no such member.
pub struct FormButtonCommandUniquenessSchema;
impl FormButtonCommandUniquenessSchema {
    pub fn decode(tag: &str, extended: bool, fields: &[&str]) -> Option<bool> {
        (tag == "Button" && extended)
            .then(|| fields.len().checked_sub(2))
            .flatten()
            .and_then(|slot| fields.get(slot))
            .and_then(|field| (field.trim() == "0").then_some(false))
    }
}

/// Current-row ownership is stored in two distinct container option layouts.
/// Usual groups use member 25; the six-member revision 4 Pages bag uses member 3.
#[derive(Clone, Copy)]
pub enum FormContainerCurrentRowSchema {
    UsualGroup,
    Pages,
}
impl FormContainerCurrentRowSchema {
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "UsualGroup" => Some(Self::UsualGroup),
            "Pages" => Some(Self::Pages),
            _ => None,
        }
    }
    pub const fn options_slot(self) -> usize {
        20
    }
    pub const fn is_pages(self) -> bool {
        matches!(self, Self::Pages)
    }
    pub fn decode(self, members: &[&str]) -> Option<&'static str> {
        match self {
            Self::UsualGroup => match members.get(25)?.trim() {
                "0" => Some("Use"),
                "1" => Some("DontUse"),
                _ => None,
            },
            Self::Pages if members.len() == 6 && members[0].trim() == "4" => {
                match members.get(3)?.trim() {
                    "0" => Some("Use"),
                    "1" => Some("DontUse"),
                    _ => None,
                }
            }
            Self::Pages => None,
        }
    }
}

/// Built-in binding members have owner-specific physical markers. Period
/// stays physical when undeclared; Ref preserves the referenced owner type.
pub enum FormStandardBindingMember {
    Period,
    Reference,
}
impl FormStandardBindingMember {
    pub const fn marker(self) -> &'static str {
        match self {
            Self::Period => "-2",
            Self::Reference => "-5",
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::Period => "Period",
            Self::Reference => "Ref",
        }
    }
    pub fn retains_reference_type(name: &str) -> bool {
        name == Self::Reference.name()
    }
}

/// Planner standard commands are an item-scoped registry, independent of the
/// actual form name or item id. The dated planner corpus records Preview.
pub fn form_planner_standard_command_suffix(uuid: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_commands::form_planner_standard_command_suffix(uuid)
}

/// XML element for a chart or chart component border.
pub const FORM_CHART_BORDER_ELEMENT: &str = "border";

/// Explicit EDT chart settings omitted by the platform for their default
/// values. A property is only implicit in the scope that declares it.
#[derive(Clone, Copy)]
pub enum FormChartEdtDefaults {
    Chart,
    Series,
}

impl FormChartEdtDefaults {
    pub const SERIES_TEXT: &str = "d4p1:text";
    pub const SERIES_TEXT_CHANGED: &str = "d4p1:strIsChanged";

    pub fn is_series(name: &str) -> bool {
        matches!(name, "d4p1:realSeriesData" | "d4p1:realExSeriesData")
    }

    pub fn is_scale(self, name: &str) -> bool {
        matches!(self, Self::Chart)
            && matches!(
                name,
                "d4p1:pointsScale"
                    | "d4p1:valuesScale"
                    | "d4p1:seriesScale"
                    | "d4p1:additionalValuesScale"
            )
    }

    pub fn scalar(self, name: &str) -> Option<&'static str> {
        let name = name.strip_prefix("d4p1:")?;
        match self {
            Self::Chart => match name {
                "legendPlacement"
                | "plotAreaPlacement"
                | "titleAreaPlacement"
                | "nonnumericValuesUse"
                | "pointConnectionAcrossSkippedValues"
                | "valuesToolTipShowMode"
                | "valuesToolTipFillType"
                | "selectionMode"
                | "pointsDropLinesShowMode"
                | "valuesDropLinesShowMode"
                | "valuesEditMode" => Some("Auto"),
                "distributedKey" | "additionalValuesAxis" => Some(""),
                "innerRadiusDonutChart" => Some("60"),
                _ => None,
            },
            Self::Series => match name {
                "showGraphicalDataRepresentationInChartLegend"
                | "showGraphicalDataRepresentationInChart"
                | "visualType"
                | "addType"
                | "valuesAxisUsage"
                | "valuesEditMode" => Some("Auto"),
                "stackGroup" => Some(""),
                _ => None,
            },
        }
    }
}

/// Chart selection mode measured on the 8.5.1.1529 CovChartSelectionMode form.
pub struct FormChartSelectionMode;
impl FormChartSelectionMode {
    pub const SLOT: usize = 185;
    pub const CODES: &[(&str, &str)] = &[("None", "3")];

    pub fn name(code: &str) -> Option<Option<&'static str>> {
        if code.trim() == "0" {
            return Some(None);
        }
        Self::CODES
            .iter()
            .find_map(|&(name, value)| (code.trim() == value).then_some(Some(name)))
    }
}

pub const EMPTY_CHART_SETTINGS: &str = "{0,0}";

pub struct FormGanttTimeScale<'a> {
    pub levels: &'a [&'a str],
    pub back_color: &'a str,
    pub text_color: &'a str,
}

impl<'a> FormGanttTimeScale<'a> {
    pub fn read(fields: &'a [&'a str]) -> Option<Self> {
        let [
            rev,
            placement,
            count,
            levels @ ..,
            transparent,
            back_color,
            text_color,
            current,
        ] = fields
        else {
            return None;
        };
        if rev.trim() != "3"
            || placement.trim() != "0"
            || levels.is_empty()
            || count.trim().parse::<usize>().ok()? != levels.len()
            || transparent.trim() != "0"
            || current.trim() != "0"
        {
            return None;
        }
        Some(Self {
            levels,
            back_color,
            text_color,
        })
    }
}

/// Revision 8 of a Gantt time-scale level in a form attribute.
pub struct FormGanttLevel<'a> {
    pub measure: &'a str,
    pub line: &'a str,
    pub day_rule: &'static str,
    pub format: &'a str,
}

impl<'a> FormGanttLevel<'a> {
    pub const DAY_RULES: &'static [(&'static str, &'static str)] =
        &[("MonthDay", "1"), ("MonthDayWeekDay", "3")];

    pub fn emit(&self, xml: &mut String, inner: &str, measure: &str, line: &str, format: &str) {
        let leaf = format!("{inner}\t");
        let rule = self.day_rule;
        xml.push_str(&format!(
            "{inner}<d4p1:level>\r\n\
{leaf}<d4p1:measure>{measure}</d4p1:measure>\r\n\
{leaf}<d4p1:interval>1</d4p1:interval>\r\n\
{leaf}<d4p1:show>true</d4p1:show>\r\n"
        ));
        xml.push_str(line);
        xml.push_str(&format!(
            "{leaf}<d4p1:scaleColor>#C0C0C0</d4p1:scaleColor>\r\n\
{leaf}<d4p1:dayFormatRule>{rule}</d4p1:dayFormatRule>\r\n"
        ));
        if format.is_empty() {
            xml.push_str(&format!("{leaf}<d4p1:format/>\r\n"));
        } else {
            xml.push_str(format);
        }
        xml.push_str(&format!(
            "{leaf}<d4p1:labels>\r\n{leaf}\t<d4p1:ticks>0</d4p1:ticks>\r\n{leaf}</d4p1:labels>\r\n\
{leaf}<d4p1:backColor>auto</d4p1:backColor>\r\n\
{leaf}<d4p1:textColor>auto</d4p1:textColor>\r\n\
{leaf}<d4p1:showPereodicalLabels>true</d4p1:showPereodicalLabels>\r\n\
{inner}</d4p1:level>\r\n"
        ));
    }

    pub fn read(fields: &[&'a str], compact: fn(&str) -> String) -> Option<Self> {
        let [
            revision,
            measure,
            interval,
            show,
            line,
            color,
            rule,
            format,
            labels,
            back,
            text,
            periodic,
        ] = fields
        else {
            return None;
        };
        if revision.trim() != "8"
            || interval.trim() != "1"
            || show.trim() != "1"
            || compact(color) != "{3,0,{12632256}}"
            || compact(labels) != "{0,{1,0,0}}"
            || compact(back) != "{3,4,{0}}"
            || compact(text) != "{3,4,{0}}"
            || periodic.trim() != "1"
        {
            return None;
        }
        let day_rule = Self::DAY_RULES
            .iter()
            .find_map(|&(name, code)| (rule.trim() == code).then_some(name))?;
        Some(Self {
            measure,
            line,
            day_rule,
            format,
        })
    }
}

/// Chart revision 75 adds eight color tuples after the revision 74 payload.
pub struct FormChartColorTailLayout;
impl FormChartColorTailLayout {
    pub fn payload_end(fields: &[&str], compact: fn(&str) -> String) -> Option<usize> {
        let cut = fields.len().checked_sub(8)?;
        fields[cut..]
            .iter()
            .all(|member| compact(member).starts_with("{3,"))
            .then_some(cut)
    }
}

/// Canonical form scalars that have more than one physical placement.
/// Callers choose their measured order; this boundary owns their XML QName
/// and CRLF spelling. Values have already been escaped by the common writer.
pub enum FormScalarXmlProperty {
    Scale,
    CurrentRowUse,
    AutoCorrectionOnTextInput,
}
impl FormScalarXmlProperty {
    pub fn emit(self, xml: &mut String, tab: &str, escaped_value: &str) {
        let name = match self {
            Self::Scale => "Scale",
            Self::CurrentRowUse => "CurrentRowUse",
            Self::AutoCorrectionOnTextInput => "AutoCorrectionOnTextInput",
        };
        xml.push_str(&format!("{tab}<{name}>{escaped_value}</{name}>\r\n"));
    }
}

pub struct FormPlannerDatedLabel {
    pub key: String,
    pub line_color: String,
    pub text_color: String,
}

/// Dated labels carry empty, unformatted text and two independent colors.
/// The schema owns the versioned layout and the corresponding canonical XML;
/// physical adapters supply only decoded dates, colors and tick counts.
pub struct FormPlannerDatedLabelsSchema;
impl FormPlannerDatedLabelsSchema {
    pub fn recognizes_record(record: &[&str], count: usize, limit: usize) -> bool {
        record.first().is_some_and(|version| version.trim() == "1")
            && count <= limit
            && record.len() == 3 + 2 * count
    }
    pub fn recognizes_label(compact: &[String]) -> bool {
        compact.len() == 7
            && compact[0] == "5"
            && compact[1] == "{0}"
            && compact[2] == "{1,0}"
            && compact[3] == "{\"U\"}"
            && compact[6] == "{1,{1,0},0}"
    }
    pub fn emit(labels: &[FormPlannerDatedLabel], ticks: &str, indent: usize) -> String {
        let tab = "\t".repeat(indent);
        let mut xml = format!("{tab}<labels>\r\n");
        for label in labels {
            xml.push_str(&format!("{tab}\t<label>\r\n{tab}\t\t<key>{}</key>\r\n{tab}\t\t<text/>\r\n{tab}\t\t<textFormatted>false</textFormatted>\r\n{tab}\t\t<lineColor>{}</lineColor>\r\n{tab}\t\t<textColor>{}</textColor>\r\n{tab}\t</label>\r\n", label.key, label.line_color, label.text_color));
        }
        xml.push_str(&format!(
            "{tab}\t<ticks>{ticks}</ticks>\r\n{tab}</labels>\r\n"
        ));
        xml
    }
}

#[cfg(test)]
mod form_layout_policy_tests {
    use super::*;

    #[test]
    fn current_row_layouts_are_distinct_and_unknown_codes_are_omitted() {
        let pages = FormContainerCurrentRowSchema::from_tag("Pages").unwrap();
        assert_eq!(
            pages.decode(&["4", "0", "0", "1", "0", "0"]),
            Some("DontUse")
        );
        assert_eq!(pages.decode(&["4", "0", "0", "2", "0", "0"]), None);
        assert_eq!(pages.decode(&["3", "0", "0", "1", "0", "0"]), None);
        let mut usual = ["0"; 26];
        let group = FormContainerCurrentRowSchema::from_tag("UsualGroup").unwrap();
        assert_eq!(group.decode(&usual), Some("Use"));
        usual[25] = "1";
        assert_eq!(group.decode(&usual), Some("DontUse"));
        usual[25] = "2";
        assert_eq!(group.decode(&usual), None);
    }

    #[test]
    fn font_and_percent_scale_defaults_remain_exact() {
        assert!(FormFontMaskLayout::recognizes_revision("8"));
        assert!(!FormFontMaskLayout::recognizes_revision("9"));
        assert_eq!(form_nondefault_percent_scale("100"), None);
        assert_eq!(form_nondefault_percent_scale("0100"), Some("0100".into()));
        assert_eq!(form_nondefault_percent_scale("1,0"), None);
    }
}

/// Language settings measured on embedded spreadsheets without cells.
pub enum EmbeddedSpreadsheetLanguage {
    Empty,
    English { empty_description: bool },
    Russian,
    PlatformDefault,
}

impl EmbeddedSpreadsheetLanguage {
    /// A fresh cell-free import has no stored language or layout flags.
    pub fn fresh_record(self) -> String {
        match self {
            Self::Russian => r#"{"ru","ru",0,1,"ru","Русский","Русский",0}"#.into(),
            Self::PlatformDefault => {
                r##"{"#","",0,1,"#","Язык по умолчанию","Язык по умолчанию",0}"##.into()
            }
            other => other.stored_record(false),
        }
    }

    /// Encode the language member of a stored cell-free MOXCEL document.
    pub fn stored_record(self, has_layout: bool) -> String {
        let layout_flag = u8::from(has_layout);
        match self {
            Self::Empty => "{\"\",\"\",0,0,0}".into(),
            // Both native platforms store zero flags for English with or without a layout.
            Self::English { empty_description } => {
                let description = if empty_description { "" } else { "English" };
                format!("{{\"en\",\"en\",0,1,\"en\",\"English\",\"{description}\",0}}")
            }
            Self::Russian => {
                format!("{{\"ru\",\"ru\",1,1,\"ru\",\"Русский\",\"Русский\",{layout_flag}}}")
            }
            Self::PlatformDefault => format!(
                "{{\"#\",\"\",1,1,\"#\",\"Язык по умолчанию\",\"Язык по умолчанию\",{layout_flag}}}"
            ),
        }
    }
}

/// Recognize a normalized language settings record used by a cell-free spreadsheet.
pub fn embedded_spreadsheet_language_settings(body: &str) -> Option<EmbeddedSpreadsheetLanguage> {
    const RU: &str = "<currentLanguage>ru</currentLanguage><defaultLanguage>ru</defaultLanguage><languageInfo><id>ru</id><code>Русский</code><description>Русский</description></languageInfo>";
    const EN: &str = "<currentLanguage>en</currentLanguage><defaultLanguage>en</defaultLanguage><languageInfo><id>en</id><code>English</code><description>English</description></languageInfo>";
    const EN_NO_DESCRIPTION: &str = "<currentLanguage>en</currentLanguage><defaultLanguage>en</defaultLanguage><languageInfo><id>en</id><code>English</code><description/></languageInfo>";
    const EMPTY_LANGUAGES: &str = "<currentLanguage/><defaultLanguage/>";
    match body {
        RU => Some(EmbeddedSpreadsheetLanguage::Russian),
        EN => Some(EmbeddedSpreadsheetLanguage::English {
            empty_description: false,
        }),
        EN_NO_DESCRIPTION => Some(EmbeddedSpreadsheetLanguage::English {
            empty_description: true,
        }),
        EMPTY_LANGUAGES => Some(EmbeddedSpreadsheetLanguage::Empty),
        _ => None,
    }
}

#[cfg(test)]
mod formatted_document_user_visible_tests {
    use super::FormChildItemUserVisibleSchema;

    #[test]
    fn formatted_document_visibility_preserves_default_false_and_role_payloads() {
        for tag in ["FormattedDocumentField", "TextDocumentField", "InputField"] {
            for payload in [None, Some(false), Some(true)] {
                assert_eq!(
                    FormChildItemUserVisibleSchema::from_raw_layout(
                        "37",
                        60,
                        tag,
                        1,
                        Some("1"),
                        Some(payload)
                    ),
                    Some(payload),
                    "{tag}: {payload:?}"
                );
            }
        }
        let roles = Some((true, vec![("Role.Sample", false)]));
        assert_eq!(
            FormChildItemUserVisibleSchema::from_raw_layout(
                "37",
                60,
                "FormattedDocumentField",
                1,
                Some("1"),
                roles.clone()
            ),
            roles
        );
    }

    #[test]
    fn formatted_document_visibility_requires_the_complete_known_prefix_shape() {
        for (wrapper, count, offset, marker) in [
            ("48", 60, 1, Some("1")),
            ("37", 59, 1, Some("1")),
            ("37", 61, 1, Some("1")),
            ("37", 60, 0, Some("1")),
            ("37", 60, 1, Some("0")),
            ("37", 60, 1, None),
        ] {
            assert_eq!(
                FormChildItemUserVisibleSchema::from_raw_layout(
                    wrapper,
                    count,
                    "FormattedDocumentField",
                    offset,
                    marker,
                    Some(false)
                ),
                None
            );
        }
        assert_eq!(
            FormChildItemUserVisibleSchema::from_raw_layout(
                "37",
                60,
                "UnknownField",
                1,
                Some("1"),
                Some(false)
            ),
            None
        );
    }
}

#[cfg(test)]
mod vertical_scroll_use_tests {
    use super::{FormRootVerticalScroll, FormRootVerticalScrollSchema};

    #[test]
    fn native_85_overlay_requires_its_complete_core_and_appended_tail() {
        let mut trailer = vec!["0"; 36];
        trailer[0] = "\"\"";
        trailer[1] = "\"\"";
        trailer[22] = "{59,0}";
        let schema = FormRootVerticalScrollSchema::from_overlay_layout(
            Some("59"),
            &trailer,
            FormRootVerticalScroll::Use,
        )
        .unwrap();
        assert_eq!(
            schema.assignments(&trailer, FormRootVerticalScroll::Use),
            Some([(5, "1"), (15, "1")])
        );
        trailer[22] = "{60,0}";
        assert!(
            FormRootVerticalScrollSchema::from_overlay_layout(
                Some("59"),
                &trailer,
                FormRootVerticalScroll::Use
            )
            .is_none()
        );
        trailer[22] = "{59,0}";
        trailer.push("0");
        assert!(
            FormRootVerticalScrollSchema::from_overlay_layout(
                Some("59"),
                &trailer,
                FormRootVerticalScroll::Use
            )
            .is_none()
        );
    }

    #[test]
    fn historical_partial_overlay_retains_old_modes_but_refuses_new_use() {
        let mut trailer = vec!["0"; 17];
        trailer[0] = "\"\"";
        trailer[1] = "\"\"";
        let schema = FormRootVerticalScrollSchema::from_overlay_layout(
            Some("59"),
            &trailer,
            FormRootVerticalScroll::UseIfNecessary,
        )
        .unwrap();
        assert_eq!(
            schema.assignments(&trailer, FormRootVerticalScroll::UseIfNecessary),
            Some([(5, "2"), (15, "2")])
        );
        assert_eq!(
            schema.assignments(&trailer, FormRootVerticalScroll::UseWithoutStretch),
            Some([(5, "0"), (15, "3")])
        );
        assert_eq!(
            schema.assignments(&trailer, FormRootVerticalScroll::Use),
            None
        );
        trailer[5] = "1";
        trailer[15] = "1";
        assert_eq!(schema.vertical_scroll(&trailer), None);
        assert_eq!(
            schema.assignments(&trailer, FormRootVerticalScroll::UseIfNecessary),
            None
        );
        assert!(
            FormRootVerticalScrollSchema::from_overlay_layout(
                Some("59"),
                &trailer,
                FormRootVerticalScroll::Use
            )
            .is_none()
        );
    }

    #[test]
    fn native_use_pair_decodes_in_each_known_root_trailer() {
        for (root, count, length) in [("50", 0, 24), ("50", 1, 25), ("49", 1, 24)] {
            for (xml, qualifier, mode) in [
                ("use", "1", "1"),
                ("useIfNecessary", "2", "2"),
                ("useWithoutStretch", "0", "3"),
            ] {
                let mut trailer = vec!["0"; length];
                trailer[2] = if count == 0 { "0" } else { "1" };
                trailer[5 + count] = qualifier;
                trailer[15 + count] = mode;
                let schema =
                    FormRootVerticalScrollSchema::from_raw_layout(Some(root), &trailer).unwrap();
                assert_eq!(
                    schema.vertical_scroll(&trailer),
                    Some(xml),
                    "root {root}, count {count}"
                );
                assert_eq!(
                    schema.assignments(&trailer, FormRootVerticalScroll::from_xml(xml).unwrap()),
                    Some([(5 + count, qualifier), (15 + count, mode)])
                );
                trailer[5 + count] = "9";
                assert_eq!(schema.vertical_scroll(&trailer), None);
                assert_eq!(
                    schema.assignments(&trailer, FormRootVerticalScroll::Use),
                    None
                );
                assert!(
                    FormRootVerticalScrollSchema::from_raw_layout(Some("999"), &trailer).is_none()
                );
                trailer.pop();
                assert!(
                    FormRootVerticalScrollSchema::from_raw_layout(Some(root), &trailer).is_none()
                );
            }
        }
        assert_eq!(FormRootVerticalScroll::from_xml("unsupported"), None);
    }
}

/// Metadata selectors of the measured automatic dynamic-list queries.
pub mod automatic_list {
    pub const TYPED_VALUE_TAG: &str = "\"#\"";
    pub const COMMON_ATTRIBUTE: &str = "CommonAttribute";
    pub const CONTENT_ITEM: &str = "xr:Item";
    pub const JOURNAL_COLUMN: &str = "Column";
    pub const POINT_IN_TIME: &str = "PointInTime";
    pub const POINT_IN_TIME_RU: &str = "МоментВремени";
    pub const REGISTER: &str = "InformationRegister";
    pub const RUSSIAN_SCRIPT: &str = "Russian";
    pub const INDEPENDENT: &str = "Independent";
    pub const RECORDER_SUBORDINATE: &str = "RecorderSubordinate";
    pub const SECOND: &str = "Second";
    pub const SLICE_LAST: &str = "SliceLast";
    pub const STAR: &str = "*";
    pub const SECTION: &str = "TabularSection";
    pub const DIMENSION: &str = "Dimension";
    pub const OWNER: &str = "Owner";
    pub const PARENT: &str = "Parent";
    pub const IS_FOLDER: &str = "IsFolder";

    pub fn union_token(token: &str) -> bool {
        matches!(token.to_uppercase().as_str(), "ОБЪЕДИНИТЬ" | "UNION")
    }

    pub fn compound_token(token: &str) -> bool {
        matches!(token, "{" | ";") || union_token(token)
    }

    pub fn batch_separator(token: &str) -> bool {
        token == ";"
    }

    pub fn conditional_token(token: &str) -> bool {
        matches!(token.to_uppercase().as_str(), "ВЫБОР" | "CASE")
    }

    pub fn presentation_token(token: &str) -> bool {
        matches!(
            token.to_uppercase().as_str(),
            "ПРЕДСТАВЛЕНИЕ" | "PRESENTATION" | "ПРЕДСТАВЛЕНИЕССЫЛКИ" | "REFPRESENTATION"
        )
    }

    pub fn presentation_field(token: &str) -> bool {
        matches!(
            token.to_uppercase().as_str(),
            "ПРЕДСТАВЛЕНИЕ" | "PRESENTATION"
        )
    }

    pub fn table_member(kind: &str) -> bool {
        matches!(
            kind,
            "Attribute" | DIMENSION | "Resource" | "TabularSection"
        )
    }

    pub fn register_period(value: &str) -> Option<bool> {
        match value {
            "Nonperiodical" => Some(false),
            "Second" | "Day" | "Month" | "Quarter" | "Year" => Some(true),
            _ => None,
        }
    }

    pub fn explicit_use(value: &str) -> Option<bool> {
        match value {
            "Use" => Some(true),
            "DontUse" => Some(false),
            _ => None,
        }
    }

    /// Only the independent automatic separator is absent from the search.
    pub fn automatic_separator(auto: &str, separation: &str, usage: &str) -> Option<bool> {
        match (auto, separation, usage) {
            ("Use", "Separate", "Independently") => Some(true),
            ("DontUse", "DontUse", "Independently")
            | ("DontUse", "Separate", "IndependentlyAndSimultaneously") => Some(false),
            _ => None,
        }
    }
}

/// Named DynamicList query properties shared by settings decode and diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormDynamicListQueryProperty {
    ManualQuery,
    QueryText,
    Other,
}
impl FormDynamicListQueryProperty {
    pub fn classify(key: &str) -> Self {
        match key {
            "ManualQuery" => Self::ManualQuery,
            "QueryText" => Self::QueryText,
            _ => Self::Other,
        }
    }
}

/// The zero marker used by 1C record envelopes. This retains exact lexical
/// recognition: alternate integer spellings are not equivalent markers.
pub fn form_record_has_zero_marker(marker: &str) -> bool {
    marker.trim() == "0"
}

#[cfg(test)]
mod form_observer_shared_schema_tests {
    use super::*;
    #[test]
    fn pdf_selects_the_view_when_both_services_are_present_in_the_legacy_header() {
        for prefix in [false, true] {
            let mut fields = vec!["0"; FormFieldSchema::PDF_VIEW_COUNT];
            fields[0] = "37";
            fields[FormFieldSchema::KIND] = "20";
            if prefix {
                fields.insert(FormFieldSchema::KIND, "{0}");
            }
            for (tail, service) in [
                (&["1", "{5,0}", "1", "{55,0}"][..], "ViewStatusAddition"),
                (&["0", "1", "{55,0}"][..], "Table"),
            ] {
                let mut record = fields.clone();
                record.extend_from_slice(tail);
                let header = FormFieldSchema::header_without_table(&record);
                assert_eq!(header.len() + 1, record.len());
                assert_eq!(
                    FormFieldSchema::direct_services("PDFDocumentField", header, record.len()),
                    &["ContextMenu", service]
                );
            }
        }
    }

    #[test]
    fn query_properties_and_envelopes_preserve_exact_lexical_rules() {
        assert_eq!(
            FormDynamicListQueryProperty::classify("ManualQuery"),
            FormDynamicListQueryProperty::ManualQuery
        );
        assert_eq!(
            FormDynamicListQueryProperty::classify("QueryText"),
            FormDynamicListQueryProperty::QueryText
        );
        for key in ["manualquery", "QueryText ", "Unknown"] {
            assert_eq!(
                FormDynamicListQueryProperty::classify(key),
                FormDynamicListQueryProperty::Other
            );
        }
        assert!(form_record_has_zero_marker(" 0\r\n"));
        for marker in ["00", "+0", "0.0", "", "1"] {
            assert!(!form_record_has_zero_marker(marker));
        }
        assert!(matches!(
            FormQueryLexeme::classify("("),
            FormQueryLexeme::OpenParenthesis
        ));
        assert!(matches!(
            FormQueryLexeme::classify(")"),
            FormQueryLexeme::CloseParenthesis
        ));
        assert!(matches!(
            FormQueryLexeme::classify("{"),
            FormQueryLexeme::OpenBrace
        ));
        assert!(matches!(
            FormQueryLexeme::classify("}"),
            FormQueryLexeme::CloseBrace
        ));
        assert!(FormQueryLexeme::classify(".").is_member_separator());
        assert!(!FormQueryLexeme::classify("(").is_member_separator());
    }
}
