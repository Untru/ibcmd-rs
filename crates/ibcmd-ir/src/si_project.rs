//! Schema-driven `.si` service-cache projection from [`IrObject`].
//!
//! Reads [`SiProjection`] annotations directly off [`ResolvedSchema`] so
//! `ibcmd-restructure-engine` does not duplicate per-field knowledge.

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_format_schema::common_command as cmd;
use ibcmd_format_schema::{
    FieldSpec, ObjectKind, ProfileId, ResolvedSchema, SiProjection, ValueKind,
};
use ibcmd_restructure::brace::{Brace, parse_row};

use crate::ir::{IrObject, IrValue, LocalizedText, PictureIr, RefResolver};

/// Service-cache projection derived from one `Subsystem` [`IrObject`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubsystemSiProjection {
    /// `(flag0, flag1)` for `1a621f0f-5568-4183-bd9f-f6ef670e7090.si`.
    pub registry_flags: (u8, u8),
    /// Property ID + class UUID + Picture for `c4629235-4823-4320-b8b5-1d08f4c6d612.si`.
    pub help_picture: (&'static str, &'static str, PictureIr),
    /// Reversed content UUIDs for `c40aafd6-c889-4229-807a-851d0bc5bc97.si` list 1.
    pub content_uuids_reversed: Vec<String>,
    /// Whether this subsystem enters `c40aafd6` list 2 (`UseOneCommand=true`).
    pub use_one_command: bool,
    /// Localized explanation pairs for `facbfffe-feb2-4d30-8930-a557b185e5c4.si` section 7.
    pub explanation: Vec<(String, String)>,
}

/// Projects `Subsystem` `.si` service-cache inputs purely from `FieldSpec.si` metadata.
pub fn project_subsystem_si(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<SubsystemSiProjection> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Subsystem, profile);
    let mut flags = [0u8; 2];
    let mut help_picture = None;
    let mut content_uuids_reversed = Vec::new();
    let mut use_one_command = false;
    let mut explanation = Vec::new();

    for spec in &schema.fields {
        let Some(projection) = spec.si else {
            continue;
        };
        match projection {
            SiProjection::RegistryFlag { bit } => {
                let flag = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
                if let Some(slot) = flags.get_mut(bit as usize) {
                    *slot = u8::from(flag);
                }
            }
            SiProjection::HelpProperty { id, class_uuid } => {
                let pic = object
                    .get(spec.id)
                    .and_then(IrValue::as_picture)
                    .cloned()
                    .unwrap_or_default();
                help_picture = Some((id, class_uuid, pic));
            }
            SiProjection::SubsystemContentReversed => {
                if let Some(refs) = object.get(spec.id).and_then(IrValue::as_ref_list) {
                    content_uuids_reversed.reserve(refs.len());
                    for name in refs.iter().rev() {
                        let uuid = if let Some(found) = resolver.uuid_of(name) {
                            found.to_owned()
                        } else if let Some(raw) = name.strip_prefix("0:")
                            && is_uuid(raw)
                        {
                            raw.to_ascii_lowercase()
                        } else if is_uuid(name) {
                            name.to_ascii_lowercase()
                        } else {
                            bail!("Subsystem Content ref `{name}` unresolved");
                        };
                        content_uuids_reversed.push(uuid);
                    }
                }
            }
            SiProjection::SubsystemUseOneCommand => {
                use_one_command = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
            }
            SiProjection::SynonymsExplanation => {
                if let Some(pairs) = object.get(spec.id).and_then(IrValue::as_localized) {
                    explanation = pairs.to_vec();
                }
            }
            _ => {}
        }
    }

    let help_picture =
        help_picture.ok_or_else(|| anyhow!("Subsystem schema missing HelpProperty projection"))?;

    Ok(SubsystemSiProjection {
        registry_flags: (flags[0], flags[1]),
        help_picture,
        content_uuids_reversed,
        use_one_command,
        explanation,
    })
}

/// Service-cache inputs projected from one `CommonCommand` [`IrObject`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonCommandSiProjection {
    /// Resolved command-group UUID.
    pub group: String,
    pub tooltip: LocalizedText,
    pub picture: PictureIr,
    /// `{0,<key>,<modifiers>}`, `{0,0,0}` when none.
    pub shortcut: Brace,
    pub representation: i64,
    /// Canonical `{"Pattern",...}` command parameter type.
    pub parameter_type: Brace,
    pub parameter_use_mode: i64,
    pub modifies_data: bool,
    pub include_help_in_contents: bool,
}

/// Service-cache inputs projected from one `CommandGroup` [`IrObject`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandGroupSiProjection {
    pub picture: PictureIr,
    pub category: i64,
    pub representation: i64,
    pub tooltip: LocalizedText,
}

fn enum_code(object: &IrObject, spec: &FieldSpec, owner: &str, what: &str) -> Result<i64> {
    let Some(IrValue::Enum(Some(value))) = object.get(spec.id) else {
        bail!("{owner} {what} is missing");
    };
    let ValueKind::Enum(map) = spec.value_kind else {
        bail!("{owner} {what} is not an enum field");
    };
    let entry = map
        .from_xml(Some(value))
        .with_context(|| format!("unsupported {what} `{value}`"))?;
    entry
        .brace
        .parse::<i64>()
        .map_err(|_| anyhow!("unsupported {what} code `{}`", entry.brace))
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn command_group_reference(reference: &str, resolver: &dyn RefResolver) -> Result<String> {
    if let Some(uuid) = ibcmd_format_schema::form_commands::common_command_group_uuid(reference) {
        return Ok(uuid.to_owned());
    }
    if reference.starts_with(cmd::COMMAND_GROUP_REFERENCE_PREFIX) {
        return resolver
            .uuid_of(reference)
            .map(|uuid| uuid.to_ascii_lowercase())
            .with_context(|| format!("unknown command group {reference:?}"));
    }
    if let Some(uuid) = reference.strip_prefix(cmd::EXPLICIT_UUID_REFERENCE_PREFIX) {
        let uuid = uuid.to_ascii_lowercase();
        ensure!(is_uuid(&uuid), "invalid explicit command group UUID");
        return Ok(uuid);
    }
    bail!("unsupported command group {reference:?}")
}

/// Projects `CommonCommand` `.si` service-cache inputs from `FieldSpec.si`
/// annotations and the shared command enum/format tables.
pub fn project_common_command_si(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<CommonCommandSiProjection> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommonCommand, profile);
    let mut group = None;
    let mut tooltip = Vec::new();
    let mut picture = PictureIr::Empty;
    let mut shortcut = Brace::List(vec![Brace::num(0), Brace::num(0), Brace::num(0)]);
    let mut representation = None;
    let mut parameter_type = Brace::List(vec![Brace::str("Pattern")]);
    let mut parameter_use_mode = None;
    let mut modifies_data = false;
    let mut include_help_in_contents = false;

    for spec in &schema.fields {
        let Some(projection) = spec.si else {
            continue;
        };
        match projection {
            SiProjection::CommandGroupReference => {
                let Some(IrValue::Ref(reference)) = object.get(spec.id) else {
                    bail!("common command group is missing");
                };
                group = Some(command_group_reference(reference.trim(), resolver)?);
            }
            SiProjection::Representation => {
                representation = Some(enum_code(object, spec, "common command", "Representation")?);
            }
            SiProjection::ToolTip => {
                if let Some(pairs) = object.get(spec.id).and_then(IrValue::as_localized) {
                    tooltip = pairs.to_vec();
                }
            }
            SiProjection::Picture => {
                if let Some(value) = object.get(spec.id).and_then(IrValue::as_picture) {
                    picture = value.clone();
                }
            }
            SiProjection::Shortcut => {
                if let Some(IrValue::Str(text)) = object.get(spec.id)
                    && !text.trim().is_empty()
                {
                    let raw = ibcmd_format_schema::form::format_shortcut_value(text.trim())
                        .with_context(|| format!("unsupported shortcut {text:?}"))?;
                    shortcut = parse_row(raw.as_bytes())?;
                }
            }
            SiProjection::ParameterUseMode => {
                parameter_use_mode = Some(enum_code(
                    object,
                    spec,
                    "common command",
                    "ParameterUseMode",
                )?);
            }
            SiProjection::ModifiesData => {
                modifies_data = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
            }
            SiProjection::IncludeHelpInContents => {
                include_help_in_contents = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
            }
            SiProjection::ParameterType => {
                if let Some(IrValue::TypePattern(pattern)) = object.get(spec.id) {
                    parameter_type = pattern.clone();
                }
            }
            _ => {}
        }
    }

    Ok(CommonCommandSiProjection {
        group: group.ok_or_else(|| anyhow!("common command group is missing"))?,
        tooltip,
        picture,
        shortcut,
        representation: representation
            .ok_or_else(|| anyhow!("common command Representation is missing"))?,
        parameter_type,
        parameter_use_mode: parameter_use_mode
            .ok_or_else(|| anyhow!("common command ParameterUseMode is missing"))?,
        modifies_data,
        include_help_in_contents,
    })
}

/// Projects `CommandGroup` `.si` service-cache inputs from `FieldSpec.si`
/// annotations and the shared command enum tables.
pub fn project_command_group_si(
    object: &IrObject,
    profile: ProfileId,
    _resolver: &dyn RefResolver,
) -> Result<CommandGroupSiProjection> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::CommandGroup, profile);
    let mut picture = PictureIr::Empty;
    let mut category = None;
    let mut representation = None;
    let mut tooltip = Vec::new();

    for spec in &schema.fields {
        let Some(projection) = spec.si else {
            continue;
        };
        match projection {
            SiProjection::Picture => {
                if let Some(value) = object.get(spec.id).and_then(IrValue::as_picture) {
                    picture = value.clone();
                }
            }
            SiProjection::Category => {
                category = Some(enum_code(object, spec, "command group", "Category")?);
            }
            SiProjection::Representation => {
                representation = Some(enum_code(object, spec, "command group", "Representation")?);
            }
            SiProjection::ToolTip => {
                if let Some(pairs) = object.get(spec.id).and_then(IrValue::as_localized) {
                    tooltip = pairs.to_vec();
                }
            }
            _ => {}
        }
    }

    Ok(CommandGroupSiProjection {
        picture,
        category: category.ok_or_else(|| anyhow!("command group Category is missing"))?,
        representation: representation
            .ok_or_else(|| anyhow!("command group Representation is missing"))?,
        tooltip,
    })
}
