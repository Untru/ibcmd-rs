//! Version-agnostic semantic IR types, reference resolution, and fail-closed
//! cross-profile representability / compatibility validation.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::md_header::{ObjectBelonging, PropertyState};
use anyhow::{Result, bail};
use ibcmd_format_schema::{
    BraceSlot, CompatibilityRule, FieldId, FieldSpec, ObjectKind, ProfileId, ResolvedSchema,
    ValueKind, extension_properties,
};
use ibcmd_restructure::brace::Brace;

/// Invalid wire values must stay distinguishable from structural errors so a
/// descriptor with a broken reference cannot fall back to another exporter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidWireValue {
    Boolean(String),
    Enumeration(i64),
    NonNumericEnumeration(String),
    FieldReference { owner: String, target: String },
    UnresolvedPicture(String),
}

impl fmt::Display for InvalidWireValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean(value) => write!(f, "expected 0/1, got {value}"),
            Self::Enumeration(code) => write!(f, "code {code} is not mapped"),
            Self::NonNumericEnumeration(value) => {
                write!(f, "expected an integer enum code, got {value}")
            }
            Self::UnresolvedPicture(uuid) => write!(f, "unresolved CommonPicture reference {uuid}"),
            Self::FieldReference { owner, target } => {
                write!(f, "field {target} does not belong to {owner}")
            }
        }
    }
}

impl std::error::Error for InvalidWireValue {}

/// Canonical localized string entries `(language, content)`.
pub type LocalizedText = Vec<(String, String)>;

/// Target storage compatibility tier for heavy DB metadata objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbWriteCompat {
    /// Pre-8.3.27 compatibility (`Version8_3_24` and earlier): legacy owner tags,
    /// rev-5 attributes, rev-1 tabular sections, rev-13 standard-attribute bags.
    Legacy8_3_24,
    /// Modern `>= 8.3.27` compatibility (`Version8_3_27`, `Version8_5_1`, ...):
    /// modern owner tags, rev-6 attributes, rev-2 tabular sections with
    /// `LineNumberLength`, rev-14 standard-attribute bags with `TypeReductionMode`.
    Modern8_3_27,
}

impl DbWriteCompat {
    pub const fn is_modern(self) -> bool {
        matches!(self, Self::Modern8_3_27)
    }
}

/// Canonical picture reference (empty or standard/common picture ref).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PictureIr {
    #[default]
    Empty,
    /// `StdPicture.<Name>` or `CommonPicture.<Name>`.
    Ref {
        reference: String,
        load_transparent: bool,
        pixel: Option<(i64, i64)>,
    },
}

impl PictureIr {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// One entry of `WebService.XDTOPackages`: either a metadata `XDTOPackage`
/// reference or an external XML namespace string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XdtoPackageRef {
    /// Physical metadata target, distinct even from a UUID-shaped namespace.
    Uuid(String),
    Reference(String),
    Namespace(String),
}

/// Generated runtime type identity (`<xr:GeneratedType>` / `<producedTypes>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedTypeIr {
    pub category: String,
    pub type_id: String,
    pub value_id: String,
}

/// One externally stored owned child reference (`<Form>`, `<Template>`) in `<ChildObjects>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedChildRefIr {
    pub kind: ObjectKind,
    pub xml_tag: String,
    pub short_name: String,
    pub uuid: String,
}

/// Canonical typed value (`MinValue`, `MaxValue`, `FillValue`, `TypesFilterValue`,
/// `ChoiceParameters` item values, `FixedArray` items).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TypedValueIr {
    #[default]
    Undefined,
    String(String),
    Bool(bool),
    Decimal(String),
    DateTime(String),
    DesignTimeRef(String),
    /// A stored reference, including typed empty and nil/nil pairs.
    StoredDesignTimeRef {
        type_id: String,
        value_id: String,
    },
    MdObjectRef(String),
    StoredMdObjectRef(String),
    TypeDescription(Brace),
    AccountType(String),
    FixedArray(Vec<TypedValueIr>),
}

impl TypedValueIr {
    pub fn is_undefined(&self) -> bool {
        matches!(self, Self::Undefined)
    }
}

/// Canonical `<LinkByType>` entry (`xr:DataPath` + `xr:LinkItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkByTypeIr<Path = String> {
    pub data_path: Path,
    pub link_item: String,
}

/// Canonical `<xr:Link>` entry inside `<ChoiceParameterLinks>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceParameterLinkIr<Path = String> {
    pub name: String,
    pub data_path: Path,
    pub value_change: String,
}

/// Canonical `<app:item>` entry inside `<ChoiceParameters>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceParameterIr {
    pub name: String,
    pub value: TypedValueIr,
}

/// Predefined chart tabular section with its own standard attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardSectionIr {
    pub name: String,
    pub synonym: LocalizedText,
    pub comment: String,
    pub tool_tip: LocalizedText,
    pub fill_checking: String,
    pub attributes: Vec<StandardAttributeIr>,
}

/// Canonical `<xr:StandardAttribute>` property bag entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardAttributeIr {
    pub name: String,
    pub link_by_type: Option<LinkByTypeIr>,
    pub fill_checking: String,
    pub multi_line: bool,
    pub fill_from_filling_value: bool,
    pub create_on_input: String,
    pub type_reduction_mode: Option<String>,
    pub max_value: TypedValueIr,
    pub tool_tip: LocalizedText,
    pub extended_edit: bool,
    pub format: LocalizedText,
    pub choice_form: String,
    pub quick_choice: String,
    pub choice_history_on_input: String,
    pub edit_format: LocalizedText,
    pub password_mode: bool,
    pub data_history: String,
    pub mark_negatives: bool,
    pub min_value: TypedValueIr,
    pub synonym: LocalizedText,
    pub comment: String,
    pub full_text_search: String,
    pub choice_parameter_links: Vec<ChoiceParameterLinkIr>,
    pub fill_value: TypedValueIr,
    pub mask: String,
    pub choice_parameters: Vec<ChoiceParameterIr>,
}

/// One authored EDT entry. Omission of `autoRecord` differs from explicit `Allow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangePlanContentItemIr {
    pub md_object: String,
    pub auto_record: Option<String>,
}

/// Canonical `<xr:Item>` entry inside `CommonAttribute.Content`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonAttributeContentItemIr {
    pub metadata: String,
    pub use_mode: String,
    pub conditional_separation: String,
}

/// Canonical `<xr:Characteristic>` entry inside `<Characteristics>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacteristicIr {
    pub types_from: String,
    pub key_field: String,
    pub types_filter_field: String,
    pub types_filter_value: TypedValueIr,
    pub data_path_field: String,
    pub multiple_values_use_field: String,
    pub values_from: String,
    pub object_field: String,
    pub type_field: String,
    pub value_field: String,
    pub multiple_values_key_field: String,
    pub multiple_values_order_field: String,
}

/// Canonical 1C UI color value across CF brace (`{3,...}` / `{4,...}`),
/// Designer XML (`#RRGGBB`, `auto`, `web:*`, `win:*`, `style:*`, `pal:*`),
/// and EDT `.mdo` (`core:ColorDef` / `core:ColorRef`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorIr {
    Auto,
    /// Preserve the alternate automatic color encoding on a stored-row round trip.
    AutoMinusOne,
    Rgb {
        r: u8,
        g: u8,
        b: u8,
    },
    Web(String),
    Windows(String),
    Style(String),
    StyleUuid(String),
    StyleCode(i32),
    WindowsCode(i32),
    WebCode(i32),
    PaletteIndex(u8),
    /// 1C:Enterprise 8.5.1+ palette color (`pal:<Name>` / `Palette.<Name>`).
    Palette(String),
}

/// Canonical font inheritance kind for `StyleItem.Value` (`v8ui:Font`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontKindIr {
    Absolute,
    WindowsFont,
    StyleItem,
    AutoFont,
}

/// Textual references originate in XML/EDT. Stored references never
/// need a name lookup to re-encode their slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontReference {
    Name(String),
    StyleUuid(String),
    StyleCode(i32),
    WindowsCode(i32),
}

/// Canonical 1C UI font value across CF brace (`{7,...}` / `{8,...}`),
/// Designer XML (`v8ui:Font`), and EDT `.mdo` (`core:FontDef` / `core:FontRef`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontIr {
    /// Explicit `lineHeight="0"` survives storage but is omitted by native XML.
    pub explicit_zero_line_height: bool,
    pub kind: FontKindIr,
    pub reference: Option<FontReference>,
    pub face_name: Option<String>,
    pub height: Option<i64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikeout: Option<bool>,
    pub scale: Option<i64>,
}

/// Canonical 1C control border value (`v8ui:Border` / `core:BorderDef`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BorderIr {
    pub style: String,
    pub width: i64,
}

/// Canonical typed value of `StyleItem.Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleValueIr {
    Color(ColorIr),
    Font(FontIr),
    Border(BorderIr),
}

/// Typed semantic value stored in [`IrObject::fields`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrValue {
    /// A reference-bearing slot waiting for the exporter's completed index.
    #[doc(hidden)]
    Pending(std::sync::Arc<crate::db_object_codec::PendingField>),
    Bool(bool),
    Int(i64),
    UInt(u64),
    Str(String),
    Localized(LocalizedText),
    Uuid(String),
    /// Empty string represents an unset optional reference.
    Ref(String),
    RefList(Vec<String>),
    /// Qualified XDTO type `(namespace, local_name)`. Both empty means unset.
    XdtoQName {
        namespace: String,
        name: String,
    },
    /// `WebService.XDTOPackages` references and namespace URIs.
    XdtoPackages(Vec<XdtoPackageRef>),
    /// Ordered `(key, value)` string list (e.g. `WebSocketClient.Headers`).
    KeyValueStrings(Vec<(String, String)>),
    /// `CommonAttribute.Content` items.
    CommonAttributeContent(Vec<CommonAttributeContentItemIr>),
    FieldRefList(Vec<String>),
    StandardAttributes(Vec<StandardAttributeIr>),
    StandardTabularSections(Vec<StandardSectionIr>),
    Characteristics(Vec<CharacteristicIr>),
    TypedValue(TypedValueIr),
    LinkByType(Option<LinkByTypeIr>),
    ChoiceParameterLinks(Vec<ChoiceParameterLinkIr>),
    ChoiceParameters(Vec<ChoiceParameterIr>),
    Picture(PictureIr),
    Handler {
        module: String,
        method: String,
    },
    /// Physical identities. Text projections bind names on demand.
    StoredList(crate::list_storage::StoredList),
    StoredPicture(crate::command_storage::StoredPicture),
    StoredCommandGroup(crate::command_storage::StoredCommandGroup),
    Color(ColorIr),
    StyleValue(StyleValueIr),
    /// Canonical `{"Pattern",...}` type description (e.g. `CommandParameterType`).
    TypePattern(Brace),
    /// Canonical XML/EDT enum or version token (e.g. `"Automatic"`, `"Top"`, `"Version8_3_27"`).
    /// `None` represents the omitted platform default for tri-state/optional form enums.
    Enum(Option<String>),
    /// List of enum tokens (e.g. `BasicForm.UsePurposes`).
    EnumList(Vec<String>),
}

impl IrValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_uint(&self) -> Option<u64> {
        match self {
            Self::UInt(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(v) | Self::Uuid(v) | Self::Ref(v) => Some(v.as_str()),
            Self::Enum(Some(v)) => Some(v.as_str()),
            _ => None,
        }
    }

    pub fn as_localized(&self) -> Option<&[(String, String)]> {
        match self {
            Self::Localized(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_ref_list(&self) -> Option<&[String]> {
        match self {
            Self::RefList(v) | Self::FieldRefList(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_xdto_qname(&self) -> Option<(&str, &str)> {
        match self {
            Self::XdtoQName { namespace, name } => Some((namespace.as_str(), name.as_str())),
            _ => None,
        }
    }

    pub fn as_xdto_packages(&self) -> Option<&[XdtoPackageRef]> {
        match self {
            Self::XdtoPackages(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_key_value_strings(&self) -> Option<&[(String, String)]> {
        match self {
            Self::KeyValueStrings(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_picture(&self) -> Option<&PictureIr> {
        match self {
            Self::Picture(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<&ColorIr> {
        match self {
            Self::Color(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_style_value(&self) -> Option<&StyleValueIr> {
        match self {
            Self::StyleValue(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_type_pattern(&self) -> Option<&Brace> {
        match self {
            Self::TypePattern(v) => Some(v),
            _ => None,
        }
    }

    /// Returns whether this value matches an explicit XML/EDT default string.
    pub fn matches_default(&self, default_text: Option<&str>) -> bool {
        match (self, default_text) {
            (Self::Enum(None), None) => true,
            (Self::Enum(Some(v)), Some(d)) => v == d,
            (Self::Bool(v), Some(d)) => (*v && d == "true") || (!*v && d == "false"),
            (Self::Int(v), Some(d)) => d.parse::<i64>().is_ok_and(|parsed| parsed == *v),
            (Self::UInt(v), Some(d)) => d.parse::<u64>().is_ok_and(|parsed| parsed == *v),
            (Self::Str(v) | Self::Ref(v), Some(d)) => v == d,
            (Self::Str(v) | Self::Ref(v), None) => v.is_empty(),
            (Self::Localized(v), None) => v.is_empty(),
            (Self::RefList(v) | Self::FieldRefList(v) | Self::EnumList(v), None) => v.is_empty(),
            (Self::XdtoQName { namespace, name }, None) => namespace.is_empty() && name.is_empty(),
            (Self::Handler { module, method }, None) => {
                module == ibcmd_restructure::brace::NIL_UUID && method.is_empty()
            }
            (Self::XdtoPackages(v), None) => v.is_empty(),
            (Self::KeyValueStrings(v), None) => v.is_empty(),
            (Self::CommonAttributeContent(v), None) => v.is_empty(),
            (Self::StandardTabularSections(v), None) => v.is_empty(),
            (Self::StandardAttributes(v), None) => v.is_empty(),
            (Self::Characteristics(v), None) => v.is_empty(),
            (Self::TypedValue(v), None) => v.is_undefined(),
            (Self::LinkByType(v), None) => v.is_none(),
            (Self::ChoiceParameterLinks(v), None) => v.is_empty(),
            (Self::ChoiceParameters(v), None) => v.is_empty(),
            (Self::Picture(p), None) => p.is_empty(),
            (Self::TypePattern(p), None) => crate::type_pattern::is_empty_pattern(p),
            _ => false,
        }
    }

    /// Parses a textual representation according to [`ValueKind`].
    pub fn parse_text(kind: ValueKind, text: Option<&str>) -> Result<Self> {
        match kind {
            ValueKind::Bool => match text.unwrap_or("").trim() {
                "true" => Ok(Self::Bool(true)),
                "false" => Ok(Self::Bool(false)),
                other => bail!("invalid boolean value `{other}`"),
            },
            ValueKind::Int => {
                let raw = text.unwrap_or("").trim();
                let value = raw
                    .parse::<i64>()
                    .map_err(|_| anyhow::anyhow!("invalid integer value `{raw}`"))?;
                Ok(Self::Int(value))
            }
            ValueKind::UInt => {
                let raw = text.unwrap_or("").trim();
                let value = raw
                    .parse::<u64>()
                    .map_err(|_| anyhow::anyhow!("invalid unsigned integer value `{raw}`"))?;
                Ok(Self::UInt(value))
            }
            ValueKind::Str
            | ValueKind::EnumValueColor
            | ValueKind::WrappedStr { .. }
            | ValueKind::Handler
            | ValueKind::EventName => Ok(Self::Str(text.unwrap_or("").to_owned())),
            ValueKind::Uuid => Ok(Self::Uuid(text.unwrap_or("").trim().to_ascii_lowercase())),
            ValueKind::DesignTimeRef { expected_kind }
            | ValueKind::WrappedDesignTimeRef { expected_kind } => {
                let trimmed = text.unwrap_or("").trim();
                if !trimmed.is_empty()
                    && let Some(expected) = expected_kind
                    && !trimmed.starts_with(&format!("{expected}."))
                {
                    bail!("expected `{expected}.*` reference, got `{trimmed}`");
                }
                Ok(Self::Ref(trimmed.to_owned()))
            }
            ValueKind::VersionToken => {
                let trimmed = text.unwrap_or("").trim();
                if trimmed.is_empty() {
                    bail!("empty version token");
                }
                Ok(Self::Enum(Some(trimmed.to_owned())))
            }
            ValueKind::Enum(map) => {
                let trimmed = text.map(str::trim).filter(|s| !s.is_empty());
                let entry = map
                    .from_xml(trimmed)
                    .or_else(|| map.from_edt(trimmed))
                    .ok_or_else(|| anyhow::anyhow!("unsupported enum value"))?;
                Ok(Self::Enum(entry.xml.map(str::to_owned)))
            }
            ValueKind::Localized
            | ValueKind::DesignTimeRefList { .. }
            | ValueKind::CompactDesignTimeRefList { .. }
            | ValueKind::FunctionalOptionContent
            | ValueKind::CommonAttributeContent
            | ValueKind::XdtoQName { .. }
            | ValueKind::XdtoPackageList
            | ValueKind::KeyValueStringList
            | ValueKind::FieldRefList
            | ValueKind::StandardTabularSections
            | ValueKind::StandardAttributes
            | ValueKind::Characteristics
            | ValueKind::TypedValue
            | ValueKind::LinkByType
            | ValueKind::ChoiceParameterLinks
            | ValueKind::ChoiceParameters
            | ValueKind::Picture
            | ValueKind::EnumList(_)
            | ValueKind::Color
            | ValueKind::StyleValue
            | ValueKind::TypeDescription => {
                bail!("structured value kind {kind:?} cannot be parsed from plain text")
            }
            ValueKind::Shortcut => Ok(Self::Str(text.unwrap_or("").trim().to_owned())),
            ValueKind::CommandGroup => Ok(Self::Ref(text.unwrap_or("").trim().to_owned())),
        }
    }
}

/// Canonical representation of one 1C metadata object or form control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrObject {
    pub kind: ObjectKind,
    pub uuid: String,
    pub fields: BTreeMap<FieldId, IrValue>,
    /// Canonical metadata header state when the object was decoded from or is
    /// destined for a metadata descriptor row. `None` for form controls and
    /// synthetic objects built only for XML/EDT codecs.
    pub header: Option<crate::md_header::MdObjectHeader>,
    /// Generated runtime types (`<InternalInfo><xr:GeneratedType>` / `<producedTypes>`).
    pub generated_types: Vec<GeneratedTypeIr>,
    /// Exchange-plan node identity (Designer InternalInfo, EDT root attribute).
    pub this_node: Option<String>,
    /// Ordered EDT content. In storage this belongs to a separate asset.
    pub exchange_plan_content: Vec<ExchangePlanContentItemIr>,
    /// A raw adopted section used 0 for an inherited line length. Sparse
    /// XML/EDT lacks this storage detail and writes the platform default 9.
    pub inherited_line_length_zero: bool,
    /// Inline nested child objects stored inside the parent row
    /// (e.g. `Attribute`, `TabularSection`, `Command`, `Operation` -> `Parameter`,
    /// `URLTemplate` -> `Method`, `IntegrationServiceChannel`).
    pub children: Vec<IrObject>,
    /// External owned child references (`Form`, `Template`) in document order.
    pub owned_refs: Vec<OwnedChildRefIr>,
    /// Direct child object short names (e.g. nested `<Subsystem>` names in `<ChildObjects>`).
    pub child_names: Vec<String>,
    /// Direct child object UUIDs in document order (used by brace encode/decode).
    pub child_uuids: Vec<String>,
}

/// Identity, comments and Document.RegisterRecords are present independently
/// of the controls in an adopted header (see the CFE writer).
pub(crate) fn db_control_id(kind: ObjectKind, field: &FieldSpec) -> Option<&'static str> {
    if matches!(
        field.brace,
        BraceSlot::HeaderUuid
            | BraceSlot::HeaderName
            | BraceSlot::HeaderComment
            | BraceSlot::HeaderBelonging
            | BraceSlot::HeaderActionOnConfigurationObjectMissing
    ) || extension_properties::always_printed_properties(kind.xml_name())
        .contains(&field.xml.tag)
        || extension_properties::adopted_omitted_properties(kind.xml_name())
            .contains(&field.xml.tag)
    {
        return None;
    }
    field.property_id
}

/// Builds the canonical md-header from an object whose XML/EDT fields have
/// already been decoded (or from a synthetic object in tests).
pub(crate) fn header_from_fields(
    object: &IrObject,
    schema: &ResolvedSchema,
    uuid: &str,
) -> crate::md_header::MdObjectHeader {
    let slot_value = |slot: BraceSlot| {
        schema
            .fields
            .iter()
            .find(|field| field.brace == slot)
            .and_then(|field| object.get(field.id))
    };
    let name = slot_value(BraceSlot::HeaderName)
        .and_then(IrValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let synonym = slot_value(BraceSlot::HeaderSynonym)
        .and_then(IrValue::as_localized)
        .map(|pairs| pairs.to_vec())
        .unwrap_or_default();
    let comment = slot_value(BraceSlot::HeaderComment)
        .and_then(IrValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut header = crate::md_header::MdObjectHeader::native(uuid, name, synonym, comment);
    if object.is_adopted() {
        header.belonging = crate::md_header::ObjectBelonging::Adopted;
    }
    if let Some(value) = slot_value(BraceSlot::HeaderExtendedObject).and_then(IrValue::as_str)
        && !value.is_empty()
        && !value.eq_ignore_ascii_case("00000000-0000-0000-0000-000000000000")
    {
        header.extended_configuration_object = Some(value.to_ascii_lowercase());
    }
    if let Some(value) =
        slot_value(BraceSlot::HeaderActionOnConfigurationObjectMissing).and_then(IrValue::as_str)
    {
        header.action_on_configuration_object_missing =
            crate::md_header::ActionOnConfigurationObjectMissing::from_xml(value)
                .unwrap_or_default();
    }
    if object.adopted_db_extension().is_some() {
        // In Designer XML a checked scalar is the property itself. State 0
        // and a missing control produce identical XML. Never invent zero
        // entries for the unlisted fields or infer controls from brace defaults.
        for field in schema.xml_fields_iter() {
            if object.get(field.id).is_some()
                && let Some(guid) = db_control_id(object.kind, field)
            {
                let state = if matches!(object.kind, ObjectKind::Enum | ObjectKind::EnumValue)
                    && field.id == ibcmd_format_schema::md_object::F_SYNONYM
                {
                    PropertyState::Extended
                } else {
                    PropertyState::Recorded
                };
                header.property_states.push((guid.into(), state));
            }
        }
    }
    header
}

impl IrObject {
    pub fn new(kind: ObjectKind, uuid: impl Into<String>) -> Self {
        Self {
            kind,
            uuid: uuid.into().to_ascii_lowercase(),
            fields: BTreeMap::new(),
            header: None,
            generated_types: Vec::new(),
            this_node: None,
            exchange_plan_content: Vec::new(),
            children: Vec::new(),
            owned_refs: Vec::new(),
            inherited_line_length_zero: false,
            child_names: Vec::new(),
            child_uuids: Vec::new(),
        }
    }

    pub fn generated_type(&self, category: &str) -> Option<&GeneratedTypeIr> {
        self.generated_types
            .iter()
            .find(|gt| gt.category == category)
    }

    pub fn set_generated_type(
        &mut self,
        category: impl Into<String>,
        type_id: impl Into<String>,
        value_id: impl Into<String>,
    ) -> &mut Self {
        let category = category.into();
        let entry = GeneratedTypeIr {
            category: category.clone(),
            type_id: type_id.into().to_ascii_lowercase(),
            value_id: value_id.into().to_ascii_lowercase(),
        };
        if let Some(existing) = self
            .generated_types
            .iter_mut()
            .find(|gt| gt.category == category)
        {
            *existing = entry;
        } else {
            self.generated_types.push(entry);
        }
        self
    }

    pub fn set(&mut self, id: FieldId, value: IrValue) -> &mut Self {
        self.fields.insert(id, value);
        self
    }

    pub fn get(&self, id: FieldId) -> Option<&IrValue> {
        self.fields.get(&id)
    }

    pub fn name(&self) -> &str {
        self.get(FieldId("MdObject.name"))
            .or_else(|| self.get(FieldId("Name")))
            .and_then(IrValue::as_str)
            .or_else(|| self.header.as_ref().map(|header| header.name.as_str()))
            .unwrap_or("")
    }

    pub fn is_adopted(&self) -> bool {
        if let Some(value) = self.get(ibcmd_format_schema::md_object::F_OBJECT_BELONGING) {
            return matches!(value.as_str(), Some("1" | "Adopted" | "adopted"));
        }
        self.header
            .as_ref()
            .is_some_and(|h| h.belonging == crate::md_header::ObjectBelonging::Adopted)
    }

    pub(crate) fn adopted_db_extension(&self) -> Option<&'static str> {
        let class = match self.kind {
            ObjectKind::InformationRegister => "InformationRegisterExtension",
            ObjectKind::AccumulationRegister => "AccumulationRegisterExtension",
            ObjectKind::AccountingRegister => "AccountingRegisterExtension",
            ObjectKind::CalculationRegister => "CalculationRegisterExtension",
            ObjectKind::Enum => "EnumExtension",
            ObjectKind::EnumValue => "MdObjectExtension",
            ObjectKind::Catalog => "CatalogExtension",
            ObjectKind::Document => "DocumentExtension",
            ObjectKind::InformationRegisterDimension
            | ObjectKind::InformationRegisterResource
            | ObjectKind::InformationRegisterAttribute
            | ObjectKind::AccumulationRegisterDimension
            | ObjectKind::AccumulationRegisterResource
            | ObjectKind::AccumulationRegisterAttribute
            | ObjectKind::AccountingRegisterDimension
            | ObjectKind::AccountingRegisterResource
            | ObjectKind::AccountingRegisterAttribute
            | ObjectKind::CalculationRegisterDimension
            | ObjectKind::CalculationRegisterResource
            | ObjectKind::CalculationRegisterAttribute
            | ObjectKind::CatalogAttribute
            | ObjectKind::DocumentAttribute
            | ObjectKind::TabularSectionAttribute => "BasicFeatureExtension",
            ObjectKind::CatalogTabularSection | ObjectKind::DocumentTabularSection => {
                "MdObjectExtension"
            }
            _ => return None,
        };
        self.is_adopted().then_some(class)
    }

    pub(crate) fn enum_manager_extended(&self) -> bool {
        self.kind == ObjectKind::Enum
            && self.is_adopted()
            && self.header.as_ref().is_some_and(|header| {
                header.property_states.iter().any(|(id, state)| {
                    *state == PropertyState::Extended
                        && Some(id.as_str())
                            == extension_properties::guid_for("Enum", "ManagerModule")
                })
            })
    }

    /// The direct codecs project ordinary checked fields. The CFE wrappers
    /// handle modules and widened values after normalizing the row header.
    pub(crate) fn checked_db_extension(
        &self,
        schema: &ResolvedSchema,
    ) -> Result<Option<&'static str>> {
        let extension = self.adopted_db_extension();
        if extension.is_some()
            && let Some(header) = &self.header
        {
            if !header.added_values.is_empty() || !header.manual_check_properties.is_empty() {
                bail!(
                    "{:?}: added values and manual checks require the CFE projection",
                    self.kind
                );
            }
            for (guid, state) in &header.property_states {
                if *state == PropertyState::Extended
                    && ((matches!(self.kind, ObjectKind::Enum | ObjectKind::EnumValue)
                        && guid == extension_properties::SYNONYM_PROPERTY)
                        || (self.kind == ObjectKind::Enum
                            && Some(guid.as_str())
                                == extension_properties::guid_for("Enum", "ManagerModule")))
                {
                    continue;
                }
                if *state != PropertyState::NotControlled
                    && (*state != PropertyState::Recorded
                        || schema.field_by_property_id(guid).is_none())
                {
                    bail!(
                        "{:?}: {state:?} property {guid} requires the CFE projection",
                        self.kind
                    );
                }
            }
        }
        Ok(extension)
    }

    pub(crate) fn inherited_db_field(&self, field: &FieldSpec) -> bool {
        if extension_properties::adopted_omitted_properties(self.kind.xml_name())
            .contains(&field.xml.tag)
        {
            return true;
        }
        let Some(guid) = db_control_id(self.kind, field) else {
            return false;
        };
        match &self.header {
            Some(header) if header.belonging == ObjectBelonging::Adopted => {
                !header.property_states.iter().any(|(id, state)| {
                    id.eq_ignore_ascii_case(guid) && *state != PropertyState::NotControlled
                })
            }
            _ => self.get(field.id).is_none(),
        }
    }
}

/// Canonical representation of a managed form root plus typed child controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormIr {
    pub root: IrObject,
    pub controls: Vec<IrObject>,
}

impl FormIr {
    pub fn new(root: IrObject) -> Self {
        Self {
            root,
            controls: Vec::new(),
        }
    }
}

/// Bidirectional metadata reference resolver (`UUID <-> FullName`).
pub trait RefResolver {
    /// Palette names are supplied by the metadata vocabulary at the adapter boundary.
    fn palette_name(&self, _index: u8) -> Option<String> {
        None
    }
    fn palette_index(&self, _name: &str) -> Option<u8> {
        None
    }

    fn uuid_of(&self, full_name: &str) -> Option<&str>;
    fn name_of(&self, uuid: &str) -> Option<&str>;

    /// Membership in the configuration being built, including inline children.
    /// Standalone codecs and stored identities have no such binding context.
    fn configuration_contains_uuid(&self, _uuid: &str) -> Option<bool> {
        None
    }

    /// Standalone text conversion can carry qualified command names until
    /// an indexed writer binds them. A supplied index must resolve them now.
    fn defer_command_names(&self) -> bool {
        false
    }

    /// Only a stored picture UUID needs lookup. Legacy literal references
    /// keep their spelling even if they look like a raw UUID reference.
    fn picture_name_of(&self, uuid: &str) -> Option<&str> {
        self.name_of(uuid)
    }

    /// Keep list members as physical identities through the name pass.
    fn retain_reference_lists(&self) -> bool {
        false
    }

    /// Prepare database descriptors for a later resolve_indexed_fields call.
    /// Direct codecs resolve each field immediately.
    fn defer_indexed_fields(&self) -> bool {
        false
    }

    /// A names-first decoder may retain a structured attribute field until the
    /// name and type indexes are ready. Returning true commits the caller to
    /// decoding it with `finish_attribute_fields` before emitting the object.
    fn defer_attribute_field(&self, _id: FieldId, _node: &Brace) -> bool {
        false
    }

    /// Generated type id for `CatalogRef.X`, `DefinedType.Y`, etc.
    fn type_id_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    /// Generated type name for a type id.
    fn type_name_of(&self, _type_id: &str) -> Option<&str> {
        None
    }

    /// Prefer the owner's enum value when a child UUID has multiple names.
    /// Keep other local hits available to diagnose a wrong owner.
    fn design_time_value_name(&self, _owner: &str, uuid: &str) -> Option<&str> {
        self.name_of(uuid)
    }

    /// Explicit QName override for a type id (e.g. `cfg:AnyRef`).
    fn type_qname_of(&self, _type_id: &str) -> Option<&str> {
        None
    }

    /// Whether unresolved design-time references (e.g. `Subsystem.Content`,
    /// `WebService.XDTOPackages`, DB object references) may fall back to their
    /// raw UUID text on decode.
    fn allow_raw_unresolved_refs(&self) -> bool {
        false
    }

    /// Database object properties can require resolved names even where
    /// other lists (for example Subsystem.Content) preserve missing UUIDs.
    fn allow_raw_unresolved_db_refs(&self) -> bool {
        self.allow_raw_unresolved_refs()
    }

    /// After a name lookup misses, can a full export prove the lowercase
    /// UUID absent? None keeps the caller's existing reference policy.
    fn absent_object(&self, _uuid: &str) -> Option<bool> {
        None
    }

    /// Whether the configuration provably has no type with this type id. The
    /// default resolver proves nothing, so an unknown type stays an error.
    fn absent_type(&self, _type_id: &str) -> bool {
        false
    }

    /// After an owner lookup misses, was this owner's list proven complete?
    fn absent_value(&self, _owner: &str, _value: &str) -> bool {
        false
    }

    /// Explain why a missing value cannot be treated as deleted.
    fn value_diagnostic(&self, _owner: &str) -> String {
        self.name_pass_diagnostic()
    }

    /// Extra context only for refusals under an incomplete full-export index.
    fn name_pass_diagnostic(&self) -> String {
        String::new()
    }

    /// Whether an adopted tabular section inherits `LineNumberLength` when stored as `0`.
    fn inherits_tabular_line_length(&self, _ts_uuid: &str) -> bool {
        false
    }

    /// Resolves a predefined item name on `kind.name` to its UUID (compile direction).
    fn predefined_item_id(&self, _kind: &str, _name: &str, _item: &str) -> Result<Option<String>> {
        Ok(None)
    }

    /// Resolves a predefined item UUID to its short name (export direction).
    fn predefined_item_name(&self, _uuid: &str) -> Option<&str> {
        None
    }

    /// A predefined item belongs to one metadata owner.
    fn predefined_item_in(&self, _owner: &str, uuid: &str) -> Option<&str> {
        self.predefined_item_name(uuid)
    }

    /// Resolves a base-configuration design-time owner (`Enum.X`, `Catalog.Y`) for an adopted type id.
    fn base_design_time_owner(&self, _type_id: &str) -> Option<&str> {
        None
    }

    /// Resolves a base-configuration enum value UUID for an adopted enum ref type.
    fn resolve_base_enum_value(
        &self,
        _type_id: &str,
        _owner: &str,
        _value_uuid: &str,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    /// Returns `Some(true)` when a declared `Type` pattern is known to exclude `xs:string`
    /// (used to normalize empty-string `FillValue` to `<FillValue xsi:nil="true"/>`).
    fn type_excludes_string(&self, _pattern: &Brace) -> Option<bool> {
        None
    }

    /// Returns the inherited `Type` pattern of an extended `Constant` when an
    /// adopted `Constant` omits `<Type>` in its XML.
    fn external_constant_pattern(&self, _base_id: &str) -> Option<Brace> {
        None
    }
}

/// Simple in-memory [`RefResolver`] for tests and standalone conversions.
#[derive(Clone, Debug, Default)]
pub struct MapResolver {
    name_to_uuid: HashMap<String, String>,
    uuid_to_name: HashMap<String, String>,
    type_name_to_id: HashMap<String, String>,
    type_id_to_name: HashMap<String, String>,
}

impl MapResolver {
    pub fn insert_type(&mut self, full_name: impl Into<String>, type_id: impl Into<String>) {
        let full_name = full_name.into();
        let type_id = type_id.into().to_ascii_lowercase();
        if let Some(old_id) = self
            .type_name_to_id
            .insert(full_name.clone(), type_id.clone())
            && old_id != type_id
        {
            self.type_id_to_name.remove(&old_id);
        }
        self.type_id_to_name.insert(type_id, full_name);
    }

    pub fn insert(&mut self, full_name: impl Into<String>, uuid: impl Into<String>) {
        let full_name = full_name.into();
        let uuid = uuid.into().to_ascii_lowercase();
        if let Some(old_uuid) = self.name_to_uuid.insert(full_name.clone(), uuid.clone())
            && old_uuid != uuid
        {
            self.uuid_to_name.remove(&old_uuid);
        }
        if let Some(old_name) = self.uuid_to_name.insert(uuid, full_name.clone())
            && old_name != full_name
        {
            self.name_to_uuid.remove(&old_name);
        }
    }
}

impl RefResolver for MapResolver {
    fn uuid_of(&self, full_name: &str) -> Option<&str> {
        self.name_to_uuid.get(full_name).map(String::as_str)
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        self.uuid_to_name
            .get(&uuid.to_ascii_lowercase())
            .map(String::as_str)
    }

    fn type_id_of(&self, full_name: &str) -> Option<&str> {
        self.type_name_to_id.get(full_name).map(String::as_str)
    }

    fn type_name_of(&self, type_id: &str) -> Option<&str> {
        self.type_id_to_name
            .get(&type_id.to_ascii_lowercase())
            .map(String::as_str)
    }
}

fn check_palette_representability(object: &IrObject, target_profile: ProfileId) -> Result<()> {
    if matches!(
        object.kind,
        ObjectKind::Queue | ObjectKind::QueueAttribute | ObjectKind::QueueDimension
    ) && target_profile < ProfileId::V8_5_4
    {
        bail!(
            "{:?} requires profile V8_5_4+, cannot be represented in target profile {target_profile:?} (loss_policy=error)",
            object.kind
        );
    }
    if target_profile >= ProfileId::V8_5_1 {
        return Ok(());
    }
    if object.kind == ObjectKind::PaletteColor {
        bail!(
            "PaletteColor requires profile V8_5_1+, cannot be represented in target profile {target_profile:?} (loss_policy=error)"
        );
    }
    for (&field_id, value) in &object.fields {
        if matches!(
            value,
            IrValue::Color(ColorIr::Palette(_) | ColorIr::PaletteIndex(_))
                | IrValue::StyleValue(StyleValueIr::Color(
                    ColorIr::Palette(_) | ColorIr::PaletteIndex(_)
                ))
        ) {
            bail!(
                "{:?}.{}: palette color cannot be represented in target profile {:?} (loss_policy=error)",
                object.kind,
                field_id.0,
                target_profile
            );
        }
    }
    Ok(())
}

/// Fail-closed check: verifies every non-default property stored in `object`
/// can be losslessly represented in `target_profile`.
pub fn check_profile_representability(object: &IrObject, target_profile: ProfileId) -> Result<()> {
    use ibcmd_format_schema::enum_object::ENUM_VALUE_COLOR_FIELD;

    check_palette_representability(object, target_profile)?;
    let target_schema = ResolvedSchema::resolve_cached(object.kind, target_profile);
    for (&field_id, value) in &object.fields {
        if let Some(target_spec) = target_schema.field(field_id) {
            if target_profile < target_spec.min_profile {
                bail!(
                    "{:?}.{}: requires profile {:?}, cannot be represented in target profile {:?} (loss_policy=error)",
                    object.kind,
                    field_id.0,
                    target_spec.min_profile,
                    target_profile
                );
            }
            if let (ValueKind::Enum(map), IrValue::Enum(enum_val)) = (target_spec.value_kind, value)
                && map.from_xml(enum_val.as_deref()).is_none()
            {
                bail!(
                    "{:?}.{}: enum value {:?} cannot be represented in target profile {:?} (loss_policy=error)",
                    object.kind,
                    field_id.0,
                    enum_val,
                    target_profile
                );
            }
            continue;
        }
        // XML 2.20 has no EnumValue.Color. Only the implicit automatic
        // colour can be omitted without losing a palette selection.
        if object.kind == ObjectKind::EnumValue
            && field_id == ENUM_VALUE_COLOR_FIELD.id
            && value.as_str() == ENUM_VALUE_COLOR_FIELD.xml.default_xml
        {
            continue;
        }
        let is_empty_default = matches!(value, IrValue::Enum(None))
            || matches!(value, IrValue::Localized(v) if v.is_empty())
            || matches!(value, IrValue::Str(s) | IrValue::Ref(s) if s.is_empty())
            || matches!(
                value,
                IrValue::RefList(v) | IrValue::FieldRefList(v) | IrValue::EnumList(v) if v.is_empty()
            )
            || matches!(
                value,
                IrValue::XdtoQName { namespace, name } if namespace.is_empty() && name.is_empty()
            )
            || matches!(value, IrValue::XdtoPackages(v) if v.is_empty())
            || matches!(value, IrValue::KeyValueStrings(v) if v.is_empty())
            || matches!(value, IrValue::CommonAttributeContent(v) if v.is_empty())
            || matches!(value, IrValue::StandardAttributes(v) if v.is_empty())
            || matches!(value, IrValue::Characteristics(v) if v.is_empty())
            || matches!(value, IrValue::TypedValue(v) if v.is_undefined())
            || matches!(value, IrValue::LinkByType(None))
            || matches!(value, IrValue::ChoiceParameterLinks(v) if v.is_empty())
            || matches!(value, IrValue::ChoiceParameters(v) if v.is_empty())
            || matches!(value, IrValue::Picture(p) if p.is_empty())
            || matches!(value, IrValue::TypePattern(p) if crate::type_pattern::is_empty_pattern(p));
        if !is_empty_default {
            bail!(
                "{:?}.{}: value {:?} cannot be represented in target profile {:?} (loss_policy=error)",
                object.kind,
                field_id.0,
                value,
                target_profile
            );
        }
    }
    for child in &object.children {
        check_profile_representability(child, target_profile)?;
    }
    Ok(())
}

/// Fail-closed check against an already-resolved target schema.
pub fn check_schema_representability(
    object: &IrObject,
    target_schema: &ResolvedSchema,
) -> Result<()> {
    check_palette_representability(object, target_schema.profile)?;
    for (&field_id, value) in &object.fields {
        let Some(target_spec) = target_schema.field(field_id) else {
            continue;
        };
        if let (ValueKind::Enum(map), IrValue::Enum(enum_val)) = (target_spec.value_kind, value)
            && map.from_xml(enum_val.as_deref()).is_none()
        {
            bail!(
                "{:?}.{}: enum value {:?} cannot be represented in target schema {:?} (loss_policy=error)",
                object.kind,
                field_id.0,
                enum_val,
                target_schema.profile
            );
        }
    }
    for child in &object.children {
        let child_schema = ResolvedSchema::resolve_cached(child.kind, target_schema.profile);
        check_schema_representability(child, child_schema)?;
    }
    Ok(())
}

/// Validates profile-specific compatibility rules (e.g. `V8_5_4` forbidding
/// `Configuration.CompatibilityMode = Version8_1`).
pub fn validate_profile_compatibility(object: &IrObject, target_profile: ProfileId) -> Result<()> {
    let schema = ResolvedSchema::resolve_cached(object.kind, target_profile);
    for rule in &schema.compatibility_rules {
        match rule {
            CompatibilityRule::ForbidFieldValue {
                field,
                forbidden_value,
                reason,
            } => {
                if let Some(value) = object.get(*field)
                    && value.as_str() == Some(*forbidden_value)
                {
                    bail!(
                        "{:?}.{}: value `{forbidden_value}` refused in profile {:?}: {reason}",
                        object.kind,
                        field.0,
                        target_profile
                    );
                }
            }
        }
    }
    for child in &object.children {
        validate_profile_compatibility(child, target_profile)?;
    }
    Ok(())
}
