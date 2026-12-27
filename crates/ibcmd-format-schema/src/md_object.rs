//! Declarative metadata class model and `MdObject` header revisions.
//!
//! The class hierarchy follows the EDT `MdClass.xcore` model: `MdObject` is the
//! abstract base carrying the metadata header fields, and concrete kinds such
//! as `Style` inherit them without restating a flat property list.
//!
//! Header revisions are data, not code branches. A writer targets one revision
//! from [`MD_HEADER_REVISIONS`]; sections absent from that revision's `tail`
//! are omitted automatically, so a newer schema revision downgrades to an
//! older one by dropping properties.

use crate::{
    BaseObjectSchema, BraceSlot, EdtBinding, EdtListMode, EnumEntry, FieldId, FieldSpec,
    InlineChildCollectionSpec, ObjectKind, ProducedTypeSpec, ProfileDelta, ProfileId, RevisionSpec,
    SchemaRevision, SlotAccounting, ValueKind, ValueMap, XmlBinding, XmlEmptyStyle,
};

/// Wire revision of an `MdObject` metadata header (`{N,...}`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MdHeaderRevision(&'static str);

impl MdHeaderRevision {
    /// `{0,{0,0,<uuid>},Name,Synonym,Comment}` — first legacy revision.
    pub const V0: Self = Self("0");
    /// `{1,{0,0|1,0,<uuid>},Name,Synonym,Comment,belonging,N,(guid,state)*N}`.
    pub const V1: Self = Self("1");
    /// `{2,{1,0,<uuid>},Name,Synonym,Comment,belonging,N,(guid,state)*N,extended}`.
    pub const V2: Self = Self("2");
    /// `{3,{1,0,<uuid>},Name,Synonym,Comment,belonging,N,(guid,state)*N,extended,M,(guid,state,value)*M}`.
    pub const V3: Self = Self("3");
    /// `{4,{1,0,<uuid>},Name,Synonym,Comment,belonging,N,(guid,state)*N,extended,M,(guid,state,value)*M,K,(guid)*K,action}`.
    pub const V4: Self = Self("4");

    /// Every known header revision in ascending order.
    pub const ALL: &'static [MdHeaderRevision] =
        &[Self::V0, Self::V1, Self::V2, Self::V3, Self::V4];

    /// Header wire revision written for `profile`: 8.5.4 uses V4, earlier
    /// profiles keep canonical V3.
    pub const fn for_profile(profile: ProfileId) -> Self {
        match profile {
            ProfileId::V8_5_4 => Self::V4,
            ProfileId::V8_3_27 | ProfileId::V8_5_1 => Self::V3,
        }
    }

    /// Wire tag stored at header slot 0.
    pub const fn tag(self) -> &'static str {
        self.0
    }

    /// Looks up a known revision by its wire tag. Unknown tags fail closed.
    pub fn from_tag(tag: &str) -> Option<Self> {
        MD_HEADER_REVISIONS
            .iter()
            .find(|spec| spec.revision.tag() == tag)
            .map(|spec| spec.revision)
    }

    /// Whether a stored header identity's second member has the required
    /// literal zero (`{<identity_tag>,0,<uuid>}`).
    pub fn is_identity_zero(field: &str) -> bool {
        field == "0"
    }

    /// Declarative layout for this revision.
    pub fn spec(self) -> Option<&'static MdHeaderRevisionSpec> {
        MD_HEADER_REVISIONS
            .iter()
            .find(|spec| spec.revision == self)
    }
}

/// Allowed header identity tuple `{<tag>,0,<uuid>}` for a revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderIdentityPolicy {
    /// Only the legacy identity `{0,0,<uuid>}`.
    LegacyOnly,
    /// Either legacy `{0,0,<uuid>}` or current `{1,0,<uuid>}`.
    LegacyOrCurrent,
    /// Only the current identity `{1,0,<uuid>}`.
    CurrentOnly,
}

impl HeaderIdentityPolicy {
    pub const fn allows(self, tag: &str) -> bool {
        match self {
            Self::LegacyOnly => matches!(tag.as_bytes(), b"0"),
            Self::LegacyOrCurrent => matches!(tag.as_bytes(), b"0" | b"1"),
            Self::CurrentOnly => matches!(tag.as_bytes(), b"1"),
        }
    }
}

/// Ordered sections of the header tail following `name`, `synonym`, `comment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderSection {
    /// Literal atom verified on read.
    Const(&'static str),
    /// `belonging`: `0` native, `1` adopted; absent means native.
    ObjectBelonging,
    /// `N,(property guid,state)*N`. Kept for adopted objects; native
    /// objects validate and drop legacy pairs.
    PropertyStates,
    /// Extended object UUID (`NIL_UUID` means identity mapping).
    ExtendedObject,
    /// `M,(property guid,state,value)*M`.
    AddedValues,
    /// `K,(property guid)*K` — properties checked manually (`CheckedManual`).
    ManualCheckProperties,
    /// `ActionOnConfigurationObjectMissing` code (`0..=3`).
    ActionOnConfigurationObjectMissing,
}

/// Declarative description of one md-header wire revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MdHeaderRevisionSpec {
    pub revision: MdHeaderRevision,
    pub identity: HeaderIdentityPolicy,
    pub tail: &'static [HeaderSection],
    /// Whether writers may emit this revision. Legacy revisions V0/V1 are
    /// decode-only; canonical output is V2 or V3.
    pub writable: bool,
}

impl MdHeaderRevisionSpec {
    /// Tag, identity, name, synonym, comment and the tail with all counted lists empty.
    pub const fn fixed_arity(&self) -> usize {
        5 + self.tail.len()
    }
}

pub const MD_HEADER_REVISIONS: &[MdHeaderRevisionSpec] = &[
    MdHeaderRevisionSpec {
        revision: MdHeaderRevision::V0,
        identity: HeaderIdentityPolicy::LegacyOnly,
        tail: &[],
        writable: false,
    },
    MdHeaderRevisionSpec {
        revision: MdHeaderRevision::V1,
        identity: HeaderIdentityPolicy::LegacyOrCurrent,
        tail: &[
            HeaderSection::ObjectBelonging,
            HeaderSection::PropertyStates,
        ],
        writable: false,
    },
    MdHeaderRevisionSpec {
        revision: MdHeaderRevision::V2,
        identity: HeaderIdentityPolicy::CurrentOnly,
        tail: &[
            HeaderSection::ObjectBelonging,
            HeaderSection::PropertyStates,
            HeaderSection::ExtendedObject,
        ],
        writable: true,
    },
    MdHeaderRevisionSpec {
        revision: MdHeaderRevision::V3,
        identity: HeaderIdentityPolicy::CurrentOnly,
        tail: &[
            HeaderSection::ObjectBelonging,
            HeaderSection::PropertyStates,
            HeaderSection::ExtendedObject,
            HeaderSection::AddedValues,
        ],
        writable: true,
    },
    MdHeaderRevisionSpec {
        revision: MdHeaderRevision::V4,
        identity: HeaderIdentityPolicy::CurrentOnly,
        tail: &[
            HeaderSection::ObjectBelonging,
            HeaderSection::PropertyStates,
            HeaderSection::ExtendedObject,
            HeaderSection::AddedValues,
            HeaderSection::ManualCheckProperties,
            HeaderSection::ActionOnConfigurationObjectMissing,
        ],
        writable: true,
    },
];

/// Fields inherited by every metadata class from EDT `MdObject`.
pub const F_UUID: FieldId = FieldId("MdObject.uuid");
pub const F_NAME: FieldId = FieldId("MdObject.name");
pub const F_SYNONYM: FieldId = FieldId("MdObject.synonym");
pub const F_COMMENT: FieldId = FieldId("MdObject.comment");
pub const F_OBJECT_BELONGING: FieldId = FieldId("MdObject.objectBelonging");
pub const F_EXTENDED_OBJECT: FieldId = FieldId("MdObject.extendedConfigurationObject");
pub const F_ACTION_ON_CONFIGURATION_OBJECT_MISSING: FieldId =
    FieldId("MdObject.actionOnConfigurationObjectMissing");
pub const F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR: FieldId =
    FieldId("BasicForm.actionOnConfigurationExtensionChangeError");

/// `ActionOnConfigurationObjectMissing` wire codes (`Error=0`, `Warning=1`,
/// `Ignore=2`, `Auto=3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionOnConfigurationObjectMissing {
    Error,
    Warning,
    Ignore,
    #[default]
    Auto,
}

impl ActionOnConfigurationObjectMissing {
    pub const fn brace_code(self) -> &'static str {
        match self {
            Self::Error => "0",
            Self::Warning => "1",
            Self::Ignore => "2",
            Self::Auto => "3",
        }
    }

    pub const fn xml_name(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Ignore => "Ignore",
            Self::Auto => "Auto",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "0" => Some(Self::Error),
            "1" => Some(Self::Warning),
            "2" => Some(Self::Ignore),
            "3" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn from_xml(name: &str) -> Option<Self> {
        match name.trim() {
            "Error" => Some(Self::Error),
            "Warning" => Some(Self::Warning),
            "Ignore" => Some(Self::Ignore),
            "Auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

/// `ActionOnConfigurationExtensionChangeError` wire codes (`Error=0`,
/// `Warning=1`, `Ignore=2`, `Auto=3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionOnConfigurationExtensionChangeError {
    Error,
    #[default]
    Warning,
    Ignore,
    Auto,
}

impl ActionOnConfigurationExtensionChangeError {
    pub const fn brace_code(self) -> &'static str {
        match self {
            Self::Error => "0",
            Self::Warning => "1",
            Self::Ignore => "2",
            Self::Auto => "3",
        }
    }

    pub const fn xml_name(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Ignore => "Ignore",
            Self::Auto => "Auto",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "0" => Some(Self::Error),
            "1" => Some(Self::Warning),
            "2" => Some(Self::Ignore),
            "3" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn from_xml(name: &str) -> Option<Self> {
        match name.trim() {
            "Error" => Some(Self::Error),
            "Warning" => Some(Self::Warning),
            "Ignore" => Some(Self::Ignore),
            "Auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

pub const ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Error"),
        edt: Some("Error"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Warning"),
        edt: Some("Warning"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Ignore"),
        edt: Some("Ignore"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
]);

pub const ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_VALUES: ValueMap = ValueMap::new(&[
    EnumEntry {
        brace: "0",
        xml: Some("Error"),
        edt: Some("Error"),
    },
    EnumEntry {
        brace: "1",
        xml: Some("Warning"),
        edt: Some("Warning"),
    },
    EnumEntry {
        brace: "2",
        xml: Some("Ignore"),
        edt: Some("Ignore"),
    },
    EnumEntry {
        brace: "3",
        xml: Some("Auto"),
        edt: Some("Auto"),
    },
]);

/// `ActionOnConfigurationObjectMissing` is a 8.5.4 `MdObject` property stored
/// only in the V4 header tail; XML 2.22 writes it for adopted objects.
pub const ACTION_ON_CONFIGURATION_OBJECT_MISSING_FIELD: FieldSpec = FieldSpec {
    id: F_ACTION_ON_CONFIGURATION_OBJECT_MISSING,
    property_id: None,
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES),
    min_profile: ProfileId::V8_5_4,
    brace: BraceSlot::HeaderActionOnConfigurationObjectMissing,
    xml: XmlBinding {
        tag: "ActionOnConfigurationObjectMissing",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: Some("Auto"),
    },
    edt: None,
    si: None,
};

/// `ActionOnConfigurationExtensionChangeError` is the trailing enum field of
/// `CommonTemplate` rev5 and `BasicForm` rev15 (8.5.4).
pub const ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_FIELD: FieldSpec = FieldSpec {
    id: F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR,
    property_id: None,
    since: SchemaRevision::V3,
    value_kind: ValueKind::Enum(&ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_VALUES),
    min_profile: ProfileId::V8_5_4,
    brace: BraceSlot::RecordField,
    xml: XmlBinding {
        tag: "ActionOnConfigurationExtensionChangeError",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: Some("Warning"),
    },
    edt: None,
    si: None,
};

pub const UUID_FIELD: FieldSpec = FieldSpec {
    id: F_UUID,
    property_id: None,
    since: SchemaRevision::V3,
    value_kind: ValueKind::Uuid,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::HeaderUuid,
    xml: XmlBinding {
        tag: "uuid",
        namespace: None,
        empty_style: XmlEmptyStyle::SelfClosing,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "uuid",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

pub const NAME_FIELD: FieldSpec = FieldSpec {
    id: F_NAME,
    property_id: Some("cf4abea2-37b2-11d4-940f-008048da11f9"),
    since: SchemaRevision::V3,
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
};

pub const SYNONYM_FIELD: FieldSpec = FieldSpec {
    id: F_SYNONYM,
    property_id: Some("cf4abea3-37b2-11d4-940f-008048da11f9"),
    since: SchemaRevision::V3,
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
};

pub const COMMENT_FIELD: FieldSpec = FieldSpec {
    id: F_COMMENT,
    property_id: Some("cf4abea4-37b2-11d4-940f-008048da11f9"),
    since: SchemaRevision::V3,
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
};

pub const OBJECT_BELONGING_FIELD: FieldSpec = FieldSpec {
    id: F_OBJECT_BELONGING,
    property_id: Some("19744814-daec-423b-8269-995b53ebe0ec"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Str,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::HeaderBelonging,
    xml: XmlBinding {
        tag: "ObjectBelonging",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenDefault,
        default_xml: Some("Native"),
    },
    edt: Some(EdtBinding {
        tag: "objectBelonging",
        implicit_default: Some("Native"),
        list_mode: EdtListMode::None,
    }),
    si: None,
};

pub const EXTENDED_OBJECT_FIELD: FieldSpec = FieldSpec {
    id: F_EXTENDED_OBJECT,
    property_id: Some("9595ddd6-e72c-47ad-a156-672db811628c"),
    since: SchemaRevision::V3,
    value_kind: ValueKind::Uuid,
    min_profile: ProfileId::V8_3_27,
    brace: BraceSlot::HeaderExtendedObject,
    xml: XmlBinding {
        tag: "ExtendedConfigurationObject",
        namespace: None,
        empty_style: XmlEmptyStyle::OmitWhenEmpty,
        default_xml: None,
    },
    edt: Some(EdtBinding {
        tag: "extendedConfigurationObject",
        implicit_default: None,
        list_mode: EdtListMode::None,
    }),
    si: None,
};

const MD_OBJECT_FIELDS: &[FieldSpec] = &[
    UUID_FIELD,
    NAME_FIELD,
    SYNONYM_FIELD,
    COMMENT_FIELD,
    OBJECT_BELONGING_FIELD,
    EXTENDED_OBJECT_FIELD,
];

/// Header binding of a metadata class.
#[derive(Clone, Copy, Debug)]
pub struct MdHeaderLayout {
    pub fields: &'static [FieldId],
    pub revisions: &'static [MdHeaderRevisionSpec],
}

/// EDT-visible `@ExternalProperty` or transient field: never persisted to CF
/// brace or Designer XML `<Properties>`.
#[derive(Clone, Copy, Debug)]
pub struct TransientField {
    pub id: FieldId,
    /// Stable `@MdProperty(^id = "...")` UUID from EDT `MdClass.xcore` when known.
    pub property_id: Option<&'static str>,
    pub edt_tag: &'static str,
    pub xml_tag: Option<&'static str>,
}

/// Class in the metadata metaclass hierarchy (EDT xcore model).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MdClass {
    MdObject,
    DataHistorySupport,
    AdditionalIndexesContainer,
    BasicDbObject,
    BasicFeature,
    DbObjectAttribute,
    HierarchicalDbObjectAttribute,
    TabularSectionAttribute,
    BasicTabularSection,
    DbObjectTabularSection,
    HierarchicalDbObjectTabularSection,
    BasicForm,
    BasicTemplate,
    Template,
    Style,
    Role,
    Language,
    CommonModule,
    CommonPicture,
    CommonTemplate,
    StyleItem,
    PaletteColor,
    Queue,
    QueueAttribute,
    QueueDimension,
    Interface,
    BasicCommand,
    CommonCommand,
    CommandGroup,
    Subsystem,
    XDTOPackage,
    WebService,
    WebServiceOperation,
    WebServiceParameter,
    HTTPService,
    URLTemplate,
    HTTPServiceMethod,
    WSReference,
    IntegrationService,
    IntegrationServiceChannel,
    Bot,
    WebSocketClient,
    Catalog,
    CatalogAttribute,
    CatalogTabularSection,
    CatalogCommand,
    CatalogForm,
    Document,
    DocumentAttribute,
    DocumentTabularSection,
    DocumentCommand,
    DocumentForm,
    Constant,
    DefinedType,
    SessionParameter,
    CommonAttribute,
    FunctionalOption,
    FunctionalOptionsParameter,
    EventSubscription,
    ScheduledJob,
    DocumentNumerator,
    Sequence,
    SequenceDimension,
    FilterCriterion,
    FilterCriterionCommand,
    SettingsStorage,
    ExchangePlan,
    ExchangePlanAttribute,
    ExchangePlanTabularSection,
    ExchangePlanCommand,
    ExchangePlanForm,
    ChartOfCharacteristicTypes,
    ChartOfCharacteristicTypesAttribute,
    ChartOfCharacteristicTypesTabularSection,
    ChartOfCharacteristicTypesCommand,
    ChartOfCharacteristicTypesForm,
    ChartOfAccounts,
    ChartOfAccountsAttribute,
    ChartOfAccountsTabularSection,
    AccountingFlag,
    ExtDimensionAccountingFlag,
    ChartOfAccountsCommand,
    ChartOfAccountsForm,
    ChartOfCalculationTypes,
    ChartOfCalculationTypesAttribute,
    ChartOfCalculationTypesTabularSection,
    ChartOfCalculationTypesCommand,
    ChartOfCalculationTypesForm,
    BusinessProcess,
    BusinessProcessAttribute,
    BusinessProcessTabularSection,
    BusinessProcessCommand,
    BusinessProcessForm,
    Task,
    TaskAttribute,
    TaskTabularSection,
    AddressingAttribute,
    TaskCommand,
    TaskForm,
    Enum,
    EnumValue,
    EnumCommand,
    EnumForm,
    DocumentJournal,
    DocumentJournalColumn,
    DocumentJournalCommand,
    DocumentJournalForm,
    Report,
    ReportAttribute,
    ReportTabularSection,
    ReportTabularSectionAttribute,
    ReportCommand,
    ReportForm,
    ExternalReport,
    DataProcessor,
    DataProcessorAttribute,
    DataProcessorTabularSection,
    DataProcessorTabularSectionAttribute,
    DataProcessorCommand,
    DataProcessorForm,
    ExternalDataProcessor,
    BasicRegister,
    RegisterAttribute,
    RegisterDimension,
    RegisterResource,
    InformationRegister,
    InformationRegisterResource,
    InformationRegisterAttribute,
    InformationRegisterDimension,
    AccumulationRegister,
    AccumulationRegisterResource,
    AccumulationRegisterAttribute,
    AccumulationRegisterDimension,
    AccountingRegister,
    AccountingRegisterDimension,
    AccountingRegisterResource,
    AccountingRegisterAttribute,
    CalculationRegister,
    CalculationRegisterResource,
    CalculationRegisterAttribute,
    CalculationRegisterDimension,
    Recalculation,
    RecalculationDimension,
    ExternalDataSource,
    ExternalDataSourceFunction,
    ExternalDataSourceTable,
    ExternalDataSourceField,
    ExternalDataSourceCube,
    ExternalDataSourceCubeDimension,
    ExternalDataSourceCubeResource,
    ExternalDataSourceCubeDimensionTable,
    InformationRegisterForm,
    AccumulationRegisterForm,
    AccountingRegisterForm,
    CalculationRegisterForm,
    ExternalDataSourceTableForm,
    ExternalDataSourceCubeForm,
    ExternalDataSourceDimensionTableForm,
    InformationRegisterCommand,
    AccumulationRegisterCommand,
    AccountingRegisterCommand,
    CalculationRegisterCommand,
    ExternalDataSourceTableCommand,
    ExternalDataSourceCubeCommand,
    ExternalDataSourceDimensionTableCommand,
    Configuration,
}

/// Declarative class schema mirroring EDT xcore inheritance.
#[derive(Clone, Copy, Debug)]
pub struct ClassSchema {
    pub class: MdClass,
    pub parents: &'static [MdClass],
    pub is_abstract: bool,
    /// `None` means the header is inherited from a parent class.
    pub header: Option<MdHeaderLayout>,
    pub fields: &'static [FieldSpec],
    pub transient: &'static [TransientField],
    /// Platform-generated types (`<InternalInfo>` / `<producedTypes>`).
    pub produced_types: &'static [ProducedTypeSpec],
    /// Inline nested child collections owned by this class.
    pub inline_children: &'static [InlineChildCollectionSpec],
    /// Optional explicit Designer XML property order across the inheritance
    /// chain; `None` follows the declarative field order.
    pub xml_order: Option<&'static [FieldId]>,
    /// Optional explicit EDT `.mdo` property order; `None` follows the
    /// declarative field order.
    pub edt_order: Option<&'static [FieldId]>,
}

/// Designer XML `<Properties>` header order: `<ObjectBelonging>` precedes
/// `<Name>`, while `<ExtendedConfigurationObject>` follows `<Comment>`.
const MD_OBJECT_XML_ORDER: &[FieldId] = &[
    F_OBJECT_BELONGING,
    F_NAME,
    F_SYNONYM,
    F_COMMENT,
    F_EXTENDED_OBJECT,
];

pub const MD_OBJECT: ClassSchema = ClassSchema {
    class: MdClass::MdObject,
    parents: &[],
    is_abstract: true,
    header: Some(MdHeaderLayout {
        fields: &[
            F_UUID,
            F_NAME,
            F_SYNONYM,
            F_COMMENT,
            F_OBJECT_BELONGING,
            F_EXTENDED_OBJECT,
        ],
        revisions: MD_HEADER_REVISIONS,
    }),
    fields: MD_OBJECT_FIELDS,
    transient: &[],
    produced_types: &[],
    inline_children: &[],
    xml_order: Some(MD_OBJECT_XML_ORDER),
    edt_order: None,
};

pub const F_STYLE_STYLE: FieldId = FieldId("Style.style");
pub const F_STYLE_SUPPRESS_OBJECT: FieldId = FieldId("Style.suppressObject");

/// `Style extends MdObject`: all persisted fields are inherited from
/// `MdObject`; `style` and `suppressObject` are transient `@ExternalProperty`
/// fields and are never serialized to CF brace or Designer XML.
pub const STYLE: ClassSchema = ClassSchema {
    class: MdClass::Style,
    parents: &[MdClass::MdObject],
    is_abstract: false,
    header: None,
    fields: &[],
    transient: &[
        TransientField {
            id: F_STYLE_STYLE,
            property_id: Some("78205e58-fa2b-4ba4-a423-2f91348e2c52"),
            edt_tag: "style",
            xml_tag: None,
        },
        TransientField {
            id: F_STYLE_SUPPRESS_OBJECT,
            property_id: Some("a6c2efd9-276c-43b4-b0bf-51f4c857f533"),
            edt_tag: "suppressObject",
            xml_tag: None,
        },
    ],
    produced_types: &[],
    inline_children: &[],
    xml_order: None,
    edt_order: None,
};

const STYLE_SLOTS: &[SlotAccounting] = &[SlotAccounting::RevisionTag, SlotAccounting::Header];

/// CF/XML/EDT wire schema for the `Style` pilot object.
pub const STYLE_BASE: BaseObjectSchema = BaseObjectSchema {
    kind: ObjectKind::Style,
    base_profile: ProfileId::V8_3_27,
    revision: RevisionSpec {
        revision_tag: "3",
        arity: 2,
        slots: STYLE_SLOTS,
    },
    // Fields come from the EDT class hierarchy in `ResolvedSchema::resolve`.
    fields: &[],
    child_collection_class: None,
    child_xml_tag: None,
    child_edt_tag: None,
};

pub const STYLE_DELTAS: &[ProfileDelta] = &[];

/// Lookup of a class schema by its `MdClass` identifier.
pub fn class_schema(class: MdClass) -> Option<&'static ClassSchema> {
    match class {
        MdClass::MdObject => Some(&MD_OBJECT),
        MdClass::Configuration => Some(&crate::configuration::CONFIGURATION),
        MdClass::DataHistorySupport => Some(&crate::basic_db_object::DATA_HISTORY_SUPPORT),
        MdClass::AdditionalIndexesContainer => {
            Some(&crate::basic_db_object::ADDITIONAL_INDEXES_CONTAINER)
        }
        MdClass::BasicDbObject => Some(&crate::basic_db_object::BASIC_DB_OBJECT),
        MdClass::BasicFeature => Some(&crate::basic_feature::BASIC_FEATURE),
        MdClass::DbObjectAttribute => Some(&crate::basic_feature::DB_OBJECT_ATTRIBUTE),
        MdClass::HierarchicalDbObjectAttribute => {
            Some(&crate::basic_feature::HIERARCHICAL_DB_OBJECT_ATTRIBUTE)
        }
        MdClass::TabularSectionAttribute => Some(&crate::basic_feature::TABULAR_SECTION_ATTRIBUTE),
        MdClass::BasicTabularSection => Some(&crate::basic_tabular_section::BASIC_TABULAR_SECTION),
        MdClass::DbObjectTabularSection => {
            Some(&crate::basic_tabular_section::DB_OBJECT_TABULAR_SECTION)
        }
        MdClass::HierarchicalDbObjectTabularSection => {
            Some(&crate::basic_tabular_section::HIERARCHICAL_DB_OBJECT_TABULAR_SECTION)
        }
        MdClass::BasicForm => Some(&crate::basic_form::BASIC_FORM),
        MdClass::BasicTemplate => Some(&crate::basic_template::BASIC_TEMPLATE),
        MdClass::Template => Some(&crate::basic_template::TEMPLATE),
        MdClass::Style => Some(&STYLE),
        MdClass::Role => Some(&crate::role::ROLE),
        MdClass::Language => Some(&crate::language::LANGUAGE),
        MdClass::CommonModule => Some(&crate::common_module::COMMON_MODULE),
        MdClass::CommonPicture => Some(&crate::common_picture::COMMON_PICTURE),
        MdClass::CommonTemplate => Some(&crate::common_template::COMMON_TEMPLATE),
        MdClass::StyleItem => Some(&crate::style_item::STYLE_ITEM),
        MdClass::PaletteColor => Some(&crate::palette_color::PALETTE_COLOR),
        MdClass::Queue => Some(&crate::queue::QUEUE),
        MdClass::QueueAttribute => Some(&crate::queue::QUEUE_ATTRIBUTE),
        MdClass::QueueDimension => Some(&crate::queue::QUEUE_DIMENSION),
        MdClass::Interface => Some(&crate::interface::INTERFACE),
        MdClass::BasicCommand => Some(&crate::common_command::BASIC_COMMAND),
        MdClass::CommonCommand => Some(&crate::common_command::COMMON_COMMAND),
        MdClass::CommandGroup => Some(&crate::command_group::COMMAND_GROUP),
        MdClass::Subsystem => Some(&crate::subsystem::SUBSYSTEM),
        MdClass::XDTOPackage => Some(&crate::xdto_package::XDTO_PACKAGE),
        MdClass::WebService => Some(&crate::web_service::WEB_SERVICE),
        MdClass::WebServiceOperation => Some(&crate::web_service::OPERATION),
        MdClass::WebServiceParameter => Some(&crate::web_service::PARAMETER),
        MdClass::HTTPService => Some(&crate::http_service::HTTP_SERVICE),
        MdClass::URLTemplate => Some(&crate::http_service::URL_TEMPLATE),
        MdClass::HTTPServiceMethod => Some(&crate::http_service::METHOD),
        MdClass::WSReference => Some(&crate::ws_reference::WS_REFERENCE),
        MdClass::IntegrationService => Some(&crate::integration_service::INTEGRATION_SERVICE),
        MdClass::IntegrationServiceChannel => {
            Some(&crate::integration_service::INTEGRATION_SERVICE_CHANNEL)
        }
        MdClass::Bot => Some(&crate::bot::BOT),
        MdClass::WebSocketClient => Some(&crate::websocket_client::WEB_SOCKET_CLIENT),
        MdClass::Catalog => Some(&crate::catalog::CATALOG),
        MdClass::CatalogAttribute => Some(&crate::basic_feature::CATALOG_ATTRIBUTE),
        MdClass::CatalogTabularSection => {
            Some(&crate::basic_tabular_section::CATALOG_TABULAR_SECTION)
        }
        MdClass::CatalogCommand => Some(&crate::common_command::CATALOG_COMMAND),
        MdClass::CatalogForm => Some(&crate::basic_form::CATALOG_FORM),
        MdClass::Document => Some(&crate::document::DOCUMENT),
        MdClass::DocumentAttribute => Some(&crate::basic_feature::DOCUMENT_ATTRIBUTE),
        MdClass::DocumentTabularSection => {
            Some(&crate::basic_tabular_section::DOCUMENT_TABULAR_SECTION)
        }
        MdClass::DocumentCommand => Some(&crate::common_command::DOCUMENT_COMMAND),
        MdClass::DocumentForm => Some(&crate::basic_form::DOCUMENT_FORM),
        MdClass::Constant => Some(&crate::constant::CONSTANT),
        MdClass::DefinedType => Some(&crate::defined_type::DEFINED_TYPE),
        MdClass::SessionParameter => Some(&crate::session_parameter::SESSION_PARAMETER),
        MdClass::CommonAttribute => Some(&crate::common_attribute::COMMON_ATTRIBUTE),
        MdClass::FunctionalOption => Some(&crate::functional_option::FUNCTIONAL_OPTION),
        MdClass::FunctionalOptionsParameter => {
            Some(&crate::functional_options_parameter::FUNCTIONAL_OPTIONS_PARAMETER)
        }
        MdClass::EventSubscription => Some(&crate::event_subscription::EVENT_SUBSCRIPTION),
        MdClass::ScheduledJob => Some(&crate::scheduled_job::SCHEDULED_JOB),
        MdClass::DocumentNumerator => Some(&crate::document_numerator::DOCUMENT_NUMERATOR),
        MdClass::Sequence => Some(&crate::sequence::SEQUENCE),
        MdClass::SequenceDimension => Some(&crate::sequence::SEQUENCE_DIMENSION),
        MdClass::FilterCriterion => Some(&crate::filter_criterion::FILTER_CRITERION),
        MdClass::FilterCriterionCommand => Some(&crate::common_command::FILTER_CRITERION_COMMAND),
        MdClass::SettingsStorage => Some(&crate::settings_storage::SETTINGS_STORAGE),
        MdClass::ExchangePlan => Some(&crate::exchange_plan::EXCHANGE_PLAN),
        MdClass::ExchangePlanAttribute => Some(&crate::basic_feature::EXCHANGE_PLAN_ATTRIBUTE),
        MdClass::ExchangePlanTabularSection => {
            Some(&crate::basic_tabular_section::EXCHANGE_PLAN_TABULAR_SECTION)
        }
        MdClass::ExchangePlanCommand => Some(&crate::common_command::EXCHANGE_PLAN_COMMAND),
        MdClass::ExchangePlanForm => Some(&crate::basic_form::EXCHANGE_PLAN_FORM),
        MdClass::ChartOfCharacteristicTypes => {
            Some(&crate::chart_of_characteristic_types::CHART_OF_CHARACTERISTIC_TYPES)
        }
        MdClass::ChartOfCharacteristicTypesAttribute => {
            Some(&crate::basic_feature::CHART_OF_CHARACTERISTIC_TYPES_ATTRIBUTE)
        }
        MdClass::ChartOfCharacteristicTypesTabularSection => {
            Some(&crate::basic_tabular_section::CHART_OF_CHARACTERISTIC_TYPES_TABULAR_SECTION)
        }
        MdClass::ChartOfCharacteristicTypesCommand => {
            Some(&crate::common_command::CHART_OF_CHARACTERISTIC_TYPES_COMMAND)
        }
        MdClass::ChartOfCharacteristicTypesForm => {
            Some(&crate::basic_form::CHART_OF_CHARACTERISTIC_TYPES_FORM)
        }
        MdClass::ChartOfAccounts => Some(&crate::chart_of_accounts::CHART_OF_ACCOUNTS),
        MdClass::ChartOfAccountsAttribute => {
            Some(&crate::basic_feature::CHART_OF_ACCOUNTS_ATTRIBUTE)
        }
        MdClass::ChartOfAccountsTabularSection => {
            Some(&crate::basic_tabular_section::CHART_OF_ACCOUNTS_TABULAR_SECTION)
        }
        MdClass::AccountingFlag => Some(&crate::basic_feature::ACCOUNTING_FLAG),
        MdClass::ExtDimensionAccountingFlag => {
            Some(&crate::basic_feature::EXT_DIMENSION_ACCOUNTING_FLAG)
        }
        MdClass::ChartOfAccountsCommand => Some(&crate::common_command::CHART_OF_ACCOUNTS_COMMAND),
        MdClass::ChartOfAccountsForm => Some(&crate::basic_form::CHART_OF_ACCOUNTS_FORM),
        MdClass::ChartOfCalculationTypes => {
            Some(&crate::chart_of_calculation_types::CHART_OF_CALCULATION_TYPES)
        }
        MdClass::ChartOfCalculationTypesAttribute => {
            Some(&crate::basic_feature::CHART_OF_CALCULATION_TYPES_ATTRIBUTE)
        }
        MdClass::ChartOfCalculationTypesTabularSection => {
            Some(&crate::basic_tabular_section::CHART_OF_CALCULATION_TYPES_TABULAR_SECTION)
        }
        MdClass::ChartOfCalculationTypesCommand => {
            Some(&crate::common_command::CHART_OF_CALCULATION_TYPES_COMMAND)
        }
        MdClass::ChartOfCalculationTypesForm => {
            Some(&crate::basic_form::CHART_OF_CALCULATION_TYPES_FORM)
        }
        MdClass::BusinessProcess => Some(&crate::business_process::BUSINESS_PROCESS),
        MdClass::BusinessProcessAttribute => {
            Some(&crate::basic_feature::BUSINESS_PROCESS_ATTRIBUTE)
        }
        MdClass::BusinessProcessTabularSection => {
            Some(&crate::basic_tabular_section::BUSINESS_PROCESS_TABULAR_SECTION)
        }
        MdClass::BusinessProcessCommand => Some(&crate::common_command::BUSINESS_PROCESS_COMMAND),
        MdClass::BusinessProcessForm => Some(&crate::basic_form::BUSINESS_PROCESS_FORM),
        MdClass::Task => Some(&crate::task::TASK),
        MdClass::TaskAttribute => Some(&crate::basic_feature::TASK_ATTRIBUTE),
        MdClass::TaskTabularSection => Some(&crate::basic_tabular_section::TASK_TABULAR_SECTION),
        MdClass::AddressingAttribute => Some(&crate::basic_feature::ADDRESSING_ATTRIBUTE),
        MdClass::TaskCommand => Some(&crate::common_command::TASK_COMMAND),
        MdClass::TaskForm => Some(&crate::basic_form::TASK_FORM),
        MdClass::Enum => Some(&crate::enum_object::ENUM),
        MdClass::EnumValue => Some(&crate::enum_object::ENUM_VALUE),
        MdClass::EnumCommand => Some(&crate::common_command::ENUM_COMMAND),
        MdClass::EnumForm => Some(&crate::basic_form::ENUM_FORM),
        MdClass::DocumentJournal => Some(&crate::document_journal::DOCUMENT_JOURNAL),
        MdClass::DocumentJournalColumn => Some(&crate::document_journal::DOCUMENT_JOURNAL_COLUMN),
        MdClass::DocumentJournalCommand => Some(&crate::common_command::DOCUMENT_JOURNAL_COMMAND),
        MdClass::DocumentJournalForm => Some(&crate::basic_form::DOCUMENT_JOURNAL_FORM),
        MdClass::Report => Some(&crate::report::REPORT),
        MdClass::ReportAttribute => Some(&crate::basic_feature::REPORT_ATTRIBUTE),
        MdClass::ReportTabularSection => {
            Some(&crate::basic_tabular_section::REPORT_TABULAR_SECTION)
        }
        MdClass::ReportTabularSectionAttribute => {
            Some(&crate::basic_feature::REPORT_TABULAR_SECTION_ATTRIBUTE)
        }
        MdClass::ReportCommand => Some(&crate::common_command::REPORT_COMMAND),
        MdClass::ReportForm => Some(&crate::basic_form::REPORT_FORM),
        MdClass::ExternalReport => Some(&crate::report::EXTERNAL_REPORT),
        MdClass::DataProcessor => Some(&crate::data_processor::DATA_PROCESSOR),
        MdClass::DataProcessorAttribute => Some(&crate::basic_feature::DATA_PROCESSOR_ATTRIBUTE),
        MdClass::DataProcessorTabularSection => {
            Some(&crate::basic_tabular_section::DATA_PROCESSOR_TABULAR_SECTION)
        }
        MdClass::DataProcessorTabularSectionAttribute => {
            Some(&crate::basic_feature::DATA_PROCESSOR_TABULAR_SECTION_ATTRIBUTE)
        }
        MdClass::DataProcessorCommand => Some(&crate::common_command::DATA_PROCESSOR_COMMAND),
        MdClass::DataProcessorForm => Some(&crate::basic_form::DATA_PROCESSOR_FORM),
        MdClass::ExternalDataProcessor => Some(&crate::data_processor::EXTERNAL_DATA_PROCESSOR),
        MdClass::BasicRegister => Some(&crate::basic_register::BASIC_REGISTER),
        MdClass::RegisterAttribute => Some(&crate::basic_register::REGISTER_ATTRIBUTE),
        MdClass::RegisterDimension => Some(&crate::basic_register::REGISTER_DIMENSION),
        MdClass::RegisterResource => Some(&crate::basic_register::REGISTER_RESOURCE),
        MdClass::InformationRegister => Some(&crate::information_register::INFORMATION_REGISTER),
        MdClass::InformationRegisterResource => {
            Some(&crate::information_register::INFORMATION_REGISTER_RESOURCE)
        }
        MdClass::InformationRegisterAttribute => {
            Some(&crate::information_register::INFORMATION_REGISTER_ATTRIBUTE)
        }
        MdClass::InformationRegisterDimension => {
            Some(&crate::information_register::INFORMATION_REGISTER_DIMENSION)
        }
        MdClass::AccumulationRegister => Some(&crate::accumulation_register::ACCUMULATION_REGISTER),
        MdClass::AccumulationRegisterResource => {
            Some(&crate::accumulation_register::ACCUMULATION_REGISTER_RESOURCE)
        }
        MdClass::AccumulationRegisterAttribute => {
            Some(&crate::accumulation_register::ACCUMULATION_REGISTER_ATTRIBUTE)
        }
        MdClass::AccumulationRegisterDimension => {
            Some(&crate::accumulation_register::ACCUMULATION_REGISTER_DIMENSION)
        }
        MdClass::AccountingRegister => Some(&crate::accounting_register::ACCOUNTING_REGISTER),
        MdClass::AccountingRegisterDimension => {
            Some(&crate::accounting_register::ACCOUNTING_REGISTER_DIMENSION)
        }
        MdClass::AccountingRegisterResource => {
            Some(&crate::accounting_register::ACCOUNTING_REGISTER_RESOURCE)
        }
        MdClass::AccountingRegisterAttribute => {
            Some(&crate::accounting_register::ACCOUNTING_REGISTER_ATTRIBUTE)
        }
        MdClass::CalculationRegister => Some(&crate::calculation_register::CALCULATION_REGISTER),
        MdClass::CalculationRegisterResource => {
            Some(&crate::calculation_register::CALCULATION_REGISTER_RESOURCE)
        }
        MdClass::CalculationRegisterAttribute => {
            Some(&crate::calculation_register::CALCULATION_REGISTER_ATTRIBUTE)
        }
        MdClass::CalculationRegisterDimension => {
            Some(&crate::calculation_register::CALCULATION_REGISTER_DIMENSION)
        }
        MdClass::Recalculation => Some(&crate::calculation_register::RECALCULATION),
        MdClass::RecalculationDimension => {
            Some(&crate::calculation_register::RECALCULATION_DIMENSION)
        }
        MdClass::ExternalDataSource => Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE),
        MdClass::ExternalDataSourceFunction => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_FUNCTION)
        }
        MdClass::ExternalDataSourceTable => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_TABLE)
        }
        MdClass::ExternalDataSourceField => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_FIELD)
        }
        MdClass::ExternalDataSourceCube => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_CUBE)
        }
        MdClass::ExternalDataSourceCubeDimension => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_CUBE_DIMENSION)
        }
        MdClass::ExternalDataSourceCubeResource => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_CUBE_RESOURCE)
        }
        MdClass::ExternalDataSourceCubeDimensionTable => {
            Some(&crate::external_data_source::EXTERNAL_DATA_SOURCE_CUBE_DIMENSION_TABLE)
        }
        MdClass::InformationRegisterForm => Some(&crate::basic_form::INFORMATION_REGISTER_FORM),
        MdClass::AccumulationRegisterForm => Some(&crate::basic_form::ACCUMULATION_REGISTER_FORM),
        MdClass::AccountingRegisterForm => Some(&crate::basic_form::ACCOUNTING_REGISTER_FORM),
        MdClass::CalculationRegisterForm => Some(&crate::basic_form::CALCULATION_REGISTER_FORM),
        MdClass::ExternalDataSourceTableForm => {
            Some(&crate::basic_form::EXTERNAL_DATA_SOURCE_TABLE_FORM)
        }
        MdClass::ExternalDataSourceCubeForm => {
            Some(&crate::basic_form::EXTERNAL_DATA_SOURCE_CUBE_FORM)
        }
        MdClass::ExternalDataSourceDimensionTableForm => {
            Some(&crate::basic_form::EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_FORM)
        }
        MdClass::InformationRegisterCommand => {
            Some(&crate::common_command::INFORMATION_REGISTER_COMMAND)
        }
        MdClass::AccumulationRegisterCommand => {
            Some(&crate::common_command::ACCUMULATION_REGISTER_COMMAND)
        }
        MdClass::AccountingRegisterCommand => {
            Some(&crate::common_command::ACCOUNTING_REGISTER_COMMAND)
        }
        MdClass::CalculationRegisterCommand => {
            Some(&crate::common_command::CALCULATION_REGISTER_COMMAND)
        }
        MdClass::ExternalDataSourceTableCommand => {
            Some(&crate::common_command::EXTERNAL_DATA_SOURCE_TABLE_COMMAND)
        }
        MdClass::ExternalDataSourceCubeCommand => {
            Some(&crate::common_command::EXTERNAL_DATA_SOURCE_CUBE_COMMAND)
        }
        MdClass::ExternalDataSourceDimensionTableCommand => {
            Some(&crate::common_command::EXTERNAL_DATA_SOURCE_DIMENSION_TABLE_COMMAND)
        }
    }
}

/// All persisted fields of `class`, inherited fields first in parent order.
/// The `MdObject` UUID field is header identity, not an XML property, and is
/// omitted from the property field list.
///
/// # Panics
/// A repeated field ID is a conflicting schema declaration, including
/// when the first declaration comes from a parent.
pub fn class_fields(class: MdClass) -> Vec<FieldSpec> {
    let mut out = Vec::new();
    if let Some(schema) = class_schema(class) {
        collect_fields(schema, &mut out);
        out.retain(|field| field.id != F_UUID);
    }
    out
}

fn collect_fields(schema: &ClassSchema, out: &mut Vec<FieldSpec>) {
    for parent in schema.parents {
        if let Some(parent) = class_schema(*parent) {
            collect_fields(parent, out);
        }
    }
    for field in schema.fields {
        assert!(
            !out.iter().any(|existing| existing.id == field.id),
            "{:?}: duplicate FieldId {}",
            schema.class,
            field.id.0
        );
        out.push(*field);
    }
}

/// Designer XML property emission order for `class`.
///
/// If `class` defines an explicit `xml_order`, that slice is used verbatim.
/// Otherwise inherited parent `xml_order` prefixes (such as `MdObject` putting
/// `ObjectBelonging` before `Name`) are preserved and followed by own fields.
pub fn class_xml_order(class: MdClass) -> Vec<FieldId> {
    fn walk(class: MdClass, out: &mut Vec<FieldId>) {
        let Some(schema) = class_schema(class) else {
            return;
        };
        if let Some(explicit) = schema.xml_order {
            for &id in explicit {
                if id != F_UUID && !out.contains(&id) {
                    out.push(id);
                }
            }
            return;
        }
        for parent in schema.parents {
            walk(*parent, out);
        }
        for field in schema.fields {
            if field.id != F_UUID && !out.contains(&field.id) {
                out.push(field.id);
            }
        }
    }
    let mut out = Vec::new();
    walk(class, &mut out);
    out
}

/// Target metadata schema revision and header wire revision for writers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteTarget {
    pub schema: SchemaRevision,
    pub header: MdHeaderRevision,
}

impl WriteTarget {
    /// Current baseline: schema revision 3, header wire revision 3.
    pub const V3: Self = Self {
        schema: SchemaRevision::V3,
        header: MdHeaderRevision::V3,
    };

    /// Next metadata schema revision. The header wire layout remains V3 until
    /// a distinct V4 header revision is added to the revision table.
    pub const V4: Self = Self {
        schema: SchemaRevision::V4,
        header: MdHeaderRevision::V4,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "Style: duplicate FieldId MdObject.name")]
    fn class_rejects_redeclaring_an_inherited_field() {
        let invalid = ClassSchema {
            fields: &[NAME_FIELD],
            ..STYLE
        };
        collect_fields(&invalid, &mut Vec::new());
    }

    #[test]
    #[should_panic(expected = "MdObject: duplicate FieldId MdObject.name")]
    fn class_rejects_duplicate_own_fields() {
        let invalid = ClassSchema {
            fields: &[NAME_FIELD, NAME_FIELD],
            ..MD_OBJECT
        };
        collect_fields(&invalid, &mut Vec::new());
    }

    #[test]
    fn revision_table_covers_v0_through_v4_without_duplicate_tags() {
        assert_eq!(MdHeaderRevision::ALL.len(), 5);
        for revision in MdHeaderRevision::ALL {
            assert!(revision.spec().is_some(), "missing spec for {revision:?}");
            assert_eq!(MdHeaderRevision::from_tag(revision.tag()), Some(*revision));
        }
        assert_eq!(MdHeaderRevision::from_tag("4"), Some(MdHeaderRevision::V4));
        assert_eq!(MdHeaderRevision::from_tag("5"), None);
    }

    #[test]
    fn style_inherits_md_object_and_marks_edt_fields_transient() {
        assert_eq!(STYLE.parents, &[MdClass::MdObject]);
        assert!(STYLE.fields.is_empty());
        assert!(STYLE.header.is_none());
        let transient: Vec<&str> = STYLE.transient.iter().map(|f| f.edt_tag).collect();
        assert_eq!(transient, vec!["style", "suppressObject"]);
        assert!(STYLE.transient.iter().all(|f| f.xml_tag.is_none()));
        assert_eq!(MD_OBJECT.header.unwrap().revisions.len(), 5);
    }

    #[test]
    fn schema_projection_drops_fields_newer_than_target() {
        let base = crate::ResolvedSchema::resolve(crate::ObjectKind::Language, ProfileId::V8_3_27);
        let mut v4 = base.clone();
        let mut future = v4
            .fields
            .iter()
            .find(|f| f.id == crate::language::F_LANGUAGE_CODE)
            .copied()
            .expect("LanguageCode field");
        future.id = FieldId("Language.FutureV4Field");
        future.since = SchemaRevision::V4;
        future.xml.tag = "FutureV4Field";
        future.edt = Some(EdtBinding {
            tag: "futureV4Field",
            implicit_default: None,
            list_mode: EdtListMode::None,
        });
        v4.fields.push(future);
        v4.xml_order.push(future.id);
        v4.edt_order.push(future.id);

        let projected_v3 = v4.for_target(SchemaRevision::V3);
        assert!(projected_v3.field(future.id).is_none());
        assert!(!projected_v3.xml_order.contains(&future.id));
        assert!(!projected_v3.edt_order.contains(&future.id));

        let projected_v4 = v4.for_target(SchemaRevision::V4);
        assert!(projected_v4.field(future.id).is_some());
        assert!(projected_v4.xml_order.contains(&future.id));
        assert!(projected_v4.edt_order.contains(&future.id));
    }
}
