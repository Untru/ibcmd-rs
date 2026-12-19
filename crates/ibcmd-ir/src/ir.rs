//! Version-agnostic semantic IR types, reference resolution, and fail-closed
//! cross-profile representability / compatibility validation.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, bail};
use ibcmd_format_schema::{
    BraceSlot, CompatibilityRule, FieldId, ObjectKind, ProfileId, ResolvedSchema, ValueKind,
};
use ibcmd_restructure::brace::Brace;

/// Canonical localized string entries `(language, content)`.
pub type LocalizedText = Vec<(String, String)>;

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

/// Canonical 1C UI color value across CF brace (`{3,...}` / `{4,...}`),
/// Designer XML (`#RRGGBB`, `auto`, `web:*`, `win:*`, `style:*`, `pal:*`),
/// and EDT `.mdo` (`core:ColorDef` / `core:ColorRef`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorIr {
    Auto,
    Rgb {
        r: u8,
        g: u8,
        b: u8,
    },
    Web(String),
    Windows(String),
    Style(String),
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

/// Canonical 1C UI font value across CF brace (`{7,...}` / `{8,...}`),
/// Designer XML (`v8ui:Font`), and EDT `.mdo` (`core:FontDef` / `core:FontRef`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontIr {
    pub kind: FontKindIr,
    pub reference: Option<String>,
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
    Picture(PictureIr),
    Color(ColorIr),
    StyleValue(StyleValueIr),
    /// Canonical `{"Pattern",...}` type description (e.g. `CommandParameterType`).
    TypePattern(Brace),
    /// Canonical XML/EDT enum or version token (e.g. `"Automatic"`, `"Top"`, `"Version8_3_27"`).
    /// `None` represents the omitted platform default for tri-state/optional form enums.
    Enum(Option<String>),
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
            Self::RefList(v) => Some(v.as_slice()),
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
            (Self::RefList(v), None) => v.is_empty(),
            (Self::XdtoQName { namespace, name }, None) => namespace.is_empty() && name.is_empty(),
            (Self::XdtoPackages(v), None) => v.is_empty(),
            (Self::KeyValueStrings(v), None) => v.is_empty(),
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
            ValueKind::Str | ValueKind::WrappedStr { .. } => {
                Ok(Self::Str(text.unwrap_or("").to_owned()))
            }
            ValueKind::Uuid => Ok(Self::Uuid(text.unwrap_or("").trim().to_ascii_lowercase())),
            ValueKind::DesignTimeRef { expected_kind } => {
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
                    .ok_or_else(|| {
                        anyhow::anyhow!("unsupported enum value `{}`", trimmed.unwrap_or("<empty>"))
                    })?;
                Ok(Self::Enum(entry.xml.map(str::to_owned)))
            }
            ValueKind::Localized
            | ValueKind::DesignTimeRefList { .. }
            | ValueKind::XdtoQName { .. }
            | ValueKind::XdtoPackageList
            | ValueKind::KeyValueStringList
            | ValueKind::Picture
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
    /// Direct child object short names (e.g. nested `<Subsystem>` names in `<ChildObjects>`).
    pub child_names: Vec<String>,
    /// Direct child object UUIDs in document order (used by brace encode/decode).
    pub child_uuids: Vec<String>,
    /// Generated runtime types (`<InternalInfo><xr:GeneratedType>` / `<producedTypes>`).
    pub generated_types: Vec<GeneratedTypeIr>,
    /// Inline nested child objects stored inside the parent row
    /// (e.g. `Operation` -> `Parameter`, `URLTemplate` -> `Method`, `IntegrationServiceChannel`).
    pub children: Vec<IrObject>,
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
    if let Some(value) = slot_value(BraceSlot::HeaderBelonging).and_then(IrValue::as_str)
        && value.eq_ignore_ascii_case("Adopted")
    {
        header.belonging = crate::md_header::ObjectBelonging::Adopted;
    }
    if let Some(value) = slot_value(BraceSlot::HeaderExtendedObject).and_then(IrValue::as_str)
        && !value.is_empty()
        && !value.eq_ignore_ascii_case("00000000-0000-0000-0000-000000000000")
    {
        header.extended_configuration_object = Some(value.to_ascii_lowercase());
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
            child_names: Vec::new(),
            child_uuids: Vec::new(),
            generated_types: Vec::new(),
            children: Vec::new(),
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
    fn uuid_of(&self, full_name: &str) -> Option<&str>;
    fn name_of(&self, uuid: &str) -> Option<&str>;

    /// Generated type id for `CatalogRef.X`, `DefinedType.Y`, etc.
    fn type_id_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    /// Generated type name for a type id.
    fn type_name_of(&self, _type_id: &str) -> Option<&str> {
        None
    }

    /// Explicit QName override for a type id (e.g. `cfg:AnyRef`).
    fn type_qname_of(&self, _type_id: &str) -> Option<&str> {
        None
    }

    /// Whether unresolved design-time references (e.g. `Subsystem.Content`,
    /// `WebService.XDTOPackages`) may fall back to their raw UUID text on decode.
    fn allow_raw_unresolved_refs(&self) -> bool {
        false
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
            IrValue::Color(ColorIr::Palette(_))
                | IrValue::StyleValue(StyleValueIr::Color(ColorIr::Palette(_)))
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
///
/// If an object carries a `V8_5_1`-only property (such as
/// `Form.ChildItemsTitleLocation = Top`, `Table.MarkRequiredComplete = false`,
/// or `Configuration.Caption`) with an explicit non-default value and the
/// caller targets `V8_3_27`, this returns an error before any bytes are emitted.
pub fn check_profile_representability(object: &IrObject, target_profile: ProfileId) -> Result<()> {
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
        // Field is not present in `target_profile`. Only an omitted/empty
        // default can be dropped without loss; any explicit value fails closed.
        let is_empty_default = matches!(value, IrValue::Enum(None))
            || matches!(value, IrValue::Localized(v) if v.is_empty())
            || matches!(value, IrValue::Str(s) | IrValue::Ref(s) if s.is_empty())
            || matches!(value, IrValue::RefList(v) if v.is_empty())
            || matches!(
                value,
                IrValue::XdtoQName { namespace, name } if namespace.is_empty() && name.is_empty()
            )
            || matches!(value, IrValue::XdtoPackages(v) if v.is_empty())
            || matches!(value, IrValue::KeyValueStrings(v) if v.is_empty())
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
///
/// Fields absent from `target_schema` are intentionally dropped: a writer
/// targeting an older schema revision omits newer properties instead of
/// refusing the downgrade.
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
