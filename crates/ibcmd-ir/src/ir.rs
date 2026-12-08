//! Version-agnostic semantic IR types, reference resolution, and fail-closed
//! cross-profile representability / compatibility validation.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, bail};
use ibcmd_format_schema::{
    CompatibilityRule, FieldId, ObjectKind, ProfileId, ResolvedSchema, ValueKind,
};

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
    },
}

impl PictureIr {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// Typed semantic value stored in [`IrObject::fields`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrValue {
    Bool(bool),
    Int(i64),
    Str(String),
    Localized(LocalizedText),
    Uuid(String),
    /// Empty string represents an unset optional reference.
    Ref(String),
    RefList(Vec<String>),
    Picture(PictureIr),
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

    pub fn as_picture(&self) -> Option<&PictureIr> {
        match self {
            Self::Picture(v) => Some(v),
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
            (Self::Str(v) | Self::Ref(v), Some(d)) => v == d,
            (Self::Str(v) | Self::Ref(v), None) => v.is_empty(),
            (Self::Localized(v), None) => v.is_empty(),
            (Self::RefList(v), None) => v.is_empty(),
            (Self::Picture(p), None) => p.is_empty(),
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
            ValueKind::Str => Ok(Self::Str(text.unwrap_or("").to_owned())),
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
            ValueKind::Localized | ValueKind::DesignTimeRefList { .. } | ValueKind::Picture => {
                bail!("structured value kind {kind:?} cannot be parsed from plain text")
            }
        }
    }
}

/// Canonical representation of one 1C metadata object or form control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrObject {
    pub kind: ObjectKind,
    pub uuid: String,
    pub fields: BTreeMap<FieldId, IrValue>,
    /// Direct child object short names (e.g. nested `<Subsystem>` names in `<ChildObjects>`).
    pub child_names: Vec<String>,
    /// Direct child object UUIDs in document order (used by brace encode/decode).
    pub child_uuids: Vec<String>,
}

impl IrObject {
    pub fn new(kind: ObjectKind, uuid: impl Into<String>) -> Self {
        Self {
            kind,
            uuid: uuid.into().to_ascii_lowercase(),
            fields: BTreeMap::new(),
            child_names: Vec::new(),
            child_uuids: Vec::new(),
        }
    }

    pub fn set(&mut self, id: FieldId, value: IrValue) -> &mut Self {
        self.fields.insert(id, value);
        self
    }

    pub fn get(&self, id: FieldId) -> Option<&IrValue> {
        self.fields.get(&id)
    }

    pub fn name(&self) -> &str {
        self.get(FieldId("Name"))
            .and_then(IrValue::as_str)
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
}

/// Simple in-memory [`RefResolver`] for tests and standalone conversions.
#[derive(Clone, Debug, Default)]
pub struct MapResolver {
    name_to_uuid: HashMap<String, String>,
    uuid_to_name: HashMap<String, String>,
}

impl MapResolver {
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
}

/// Fail-closed check: verifies every non-default property stored in `object`
/// can be losslessly represented in `target_profile`.
///
/// If an object carries a `V8_5_1`-only property (such as
/// `Form.ChildItemsTitleLocation = Top`, `Table.MarkRequiredComplete = false`,
/// or `Configuration.Caption`) with an explicit non-default value and the
/// caller targets `V8_3_27`, this returns an error before any bytes are emitted.
pub fn check_profile_representability(object: &IrObject, target_profile: ProfileId) -> Result<()> {
    let target_schema = ResolvedSchema::resolve(object.kind, target_profile);
    for (&field_id, value) in &object.fields {
        if let Some(target_spec) = target_schema.field(field_id) {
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
            || matches!(value, IrValue::Picture(p) if p.is_empty());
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
    Ok(())
}

/// Validates profile-specific compatibility rules (e.g. `V8_5_4` forbidding
/// `Configuration.CompatibilityMode = Version8_1`).
pub fn validate_profile_compatibility(object: &IrObject, target_profile: ProfileId) -> Result<()> {
    let schema = ResolvedSchema::resolve(object.kind, target_profile);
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
    Ok(())
}
