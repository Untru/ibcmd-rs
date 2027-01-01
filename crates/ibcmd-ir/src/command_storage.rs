//! Physical command fields before link validation or name projection.
//!
//! The owning row selects the field by schema. These records are self-describing
//! on both platform lines. Unlike the presentation codecs they retain the wire
//! revision and never prefer a name over a UUID, code or literal.

use crate::{IrObject, IrValue, PictureIr, RefResolver};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_format_schema::{ObjectKind, common_command as cmd, form_commands};
use ibcmd_format_schema::{picture, pictures};
use ibcmd_restructure::brace::NIL_UUID;
use ibcmd_restructure::{brace::Brace, brace_list};

use crate::wire::{as_atom, as_i64, as_list, as_str, is_uuid};

// Only accept decimal atoms that the writer can emit unchanged.
fn integer(node: &Brace, label: &str) -> Result<i64> {
    let value = as_i64(node, label)?;
    let atom = as_atom(node, label)?;
    ensure!(
        atom == "0" || !atom.starts_with(['+', '0']) && !atom.starts_with("-0"),
        "{label}: noncanonical picture integer {atom}"
    );
    Ok(value)
}

/// A zero source can also occur on a *present* picture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PictureSourceIr {
    Zero,
    Code(i64),
    Uuid(String),
    Literal(String),
}

impl PictureSourceIr {
    fn decode(source: &Brace, literal: &str, label: &str) -> Result<Self> {
        match as_list(source, label)? {
            [code] if as_atom(code, label)? == "0" => Ok(if literal.is_empty() {
                Self::Zero
            } else {
                Self::Literal(literal.to_owned())
            }),
            [code] if literal.is_empty() => {
                let code = integer(code, label)?;
                ensure!(
                    pictures::PICTURE_CODES
                        .iter()
                        .any(|&(_, known)| known == code),
                    "{label}: unknown picture code {code}"
                );
                Ok(Self::Code(code))
            }
            [zero, uuid] if literal.is_empty() && as_atom(zero, label)? == "0" => {
                let uuid = as_atom(uuid, label)?;
                ensure!(is_uuid(uuid), "{label}: bad picture uuid {uuid:?}");
                Ok(Self::Uuid(uuid.to_owned()))
            }
            _ => bail!("{label}: unsupported picture source"),
        }
    }

    fn encode(&self) -> (Brace, Brace) {
        match self {
            Self::Zero => (brace_list![Brace::num(0)], Brace::str("")),
            Self::Code(code) => (brace_list![Brace::num(*code)], Brace::str("")),
            Self::Uuid(uuid) => (
                brace_list![Brace::num(0), Brace::atom(uuid)],
                Brace::str(""),
            ),
            Self::Literal(text) => (brace_list![Brace::num(0)], Brace::str(text)),
        }
    }
}

/// Validated picture field. Its source and wrapper are kept together so that
/// writing this value cannot introduce an unvalidated code or UUID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredPicture {
    revision: &'static picture::PictureRevision,
    source: PictureSourceIr,
    pub present: bool,
    pub pixel: (i64, i64),
    pub load_transparent: bool,
}

impl StoredPicture {
    pub fn source(&self) -> &PictureSourceIr {
        &self.source
    }

    pub fn decode(node: &Brace, label: &str) -> Result<Self> {
        let items = as_list(node, label)?;
        let [
            tag,
            present,
            source,
            literal,
            x,
            y,
            transparent,
            reserved,
            tail @ ..,
        ] = items
        else {
            bail!("{label}: incomplete picture record");
        };
        let tag = as_atom(tag, label)?;
        let revision = picture::revision(tag)
            .filter(|rev| rev.members == items.len())
            .ok_or_else(|| anyhow::anyhow!("{label}: unsupported picture layout {tag}"))?;
        ensure!(
            as_atom(reserved, label)? == "0"
                && (tail.is_empty() || matches!(tail, [Brace::Str(s)] if s.is_empty())),
            "{label}: unsupported picture suffix"
        );
        let flag = |value: &Brace| match as_atom(value, label)? {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => bail!("{label}: expected a picture flag"),
        };
        Ok(Self {
            revision,
            source: PictureSourceIr::decode(source, as_str(literal, label)?, label)?,
            present: flag(present)?,
            pixel: (integer(x, label)?, integer(y, label)?),
            load_transparent: flag(transparent)?,
        })
    }

    pub fn encode(&self) -> Brace {
        self.encode_revision(self.revision)
    }

    pub(crate) fn encode_current(&self) -> Brace {
        self.encode_revision(current_revision())
    }

    fn encode_revision(&self, revision: &picture::PictureRevision) -> Brace {
        let (source, literal) = self.source.encode();
        let mut items = vec![
            Brace::atom(revision.tag),
            Brace::flag(self.present),
            source,
            literal,
            Brace::num(self.pixel.0),
            Brace::num(self.pixel.1),
            Brace::flag(self.load_transparent),
            Brace::num(0),
        ];
        if items.len() < revision.members {
            items.push(Brace::str(""));
        }
        Brace::List(items)
    }
}

/// Command group identity, including nil, builtin and user-defined UUIDs.
/// Only the projection distinguishes builtin names from object names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredCommandGroup(String);

impl StoredCommandGroup {
    pub fn uuid(&self) -> &str {
        &self.0
    }

    pub fn decode(node: &Brace, label: &str) -> Result<Self> {
        let [tag, uuid] = as_list(node, label)? else {
            bail!("{label}: command group must be a 1,uuid pair");
        };
        ensure!(
            as_atom(tag, label)? == "1",
            "{label}: unsupported command group wrapper"
        );
        let uuid = as_atom(uuid, label)?;
        ensure!(is_uuid(uuid), "{label}: bad command group uuid {uuid:?}");
        Ok(Self(uuid.to_owned()))
    }

    pub fn encode(&self) -> Brace {
        brace_list![Brace::num(1), Brace::atom(self.uuid())]
    }
}

fn current_revision() -> &'static picture::PictureRevision {
    picture::revision(picture::CURRENT_REVISION_TAG).expect("current picture revision")
}

impl StoredCommandGroup {
    pub(crate) fn from_reference(reference: &str, resolver: &dyn RefResolver) -> Result<Self> {
        let reference = reference.trim();
        let uuid = if reference.is_empty() {
            NIL_UUID
        } else if let Some(uuid) = form_commands::common_command_group_uuid(reference) {
            uuid
        } else if crate::typed_value::explicit_unbound_uuid(reference, resolver) {
            reference
        } else if let Some(uuid) = reference.strip_prefix(cmd::EXPLICIT_UUID_REFERENCE_PREFIX) {
            uuid
        } else {
            ensure!(
                top_level_target(reference, cmd::COMMAND_GROUP_REFERENCE_PREFIX),
                "unsupported command group {reference:?}"
            );
            resolver
                .uuid_of(reference)
                .with_context(|| format!("unknown command group {reference:?}"))?
        };
        ensure!(is_uuid(uuid), "invalid command group UUID {uuid}");
        Ok(Self(uuid.to_ascii_lowercase()))
    }

    pub(crate) fn reference(&self, resolver: &dyn RefResolver) -> Result<String> {
        let uuid = self.uuid().to_ascii_lowercase();
        if uuid == NIL_UUID {
            return Ok(String::new());
        }
        if let Some((_, name)) = form_commands::COMMON_COMMAND_GROUPS
            .iter()
            .find(|(id, _)| *id == uuid)
        {
            return Ok((*name).to_owned());
        }
        if resolver.absent_object(&uuid) == Some(true) {
            return Ok(uuid);
        }
        named_reference(
            &uuid,
            resolver.name_of(&uuid),
            cmd::COMMAND_GROUP_REFERENCE_PREFIX,
            resolver.allow_raw_unresolved_refs(),
        )
    }
}

fn top_level_target(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|target| {
        !target.is_empty() && target.trim() == target && !target.contains('.')
    })
}

pub(crate) fn named_reference(
    uuid: &str,
    name: Option<&str>,
    prefix: &str,
    allow_raw: bool,
) -> Result<String> {
    let kind = prefix.trim_end_matches('.');
    match name {
        Some(name) if top_level_target(name, prefix) => Ok(name.to_owned()),
        Some(name) => bail!("expected a {kind} reference for {uuid}, got {name}"),
        None if allow_raw => Ok(format!("{}{uuid}", cmd::EXPLICIT_UUID_REFERENCE_PREFIX)),
        None => bail!("unresolved {kind} reference {uuid}"),
    }
}

impl StoredPicture {
    pub(crate) fn from_picture(value: &PictureIr, resolver: &dyn RefResolver) -> Result<Self> {
        let mut picture = Self {
            revision: current_revision(),
            source: PictureSourceIr::Zero,
            present: false,
            pixel: (-1, -1),
            load_transparent: true,
        };
        if let PictureIr::Ref {
            reference,
            load_transparent,
            pixel,
        } = value
        {
            picture.present = true;
            picture.load_transparent = *load_transparent;
            picture.pixel = pixel.unwrap_or((-1, -1));
            picture.source = if reference == pictures::EMPTY_PICTURE_REFERENCE {
                PictureSourceIr::Zero
            } else if let Some(code) = pictures::picture_code(reference) {
                PictureSourceIr::Code(code)
            } else {
                let uuid = if let Some(uuid) = pictures::standard_picture_uuid(reference) {
                    uuid
                } else if let Some(uuid) =
                    reference.strip_prefix(cmd::EXPLICIT_UUID_REFERENCE_PREFIX)
                {
                    uuid
                } else {
                    ensure!(
                        top_level_target(reference, pictures::COMMON_PICTURE_PREFIX),
                        "unsupported picture {reference:?}"
                    );
                    resolver
                        .uuid_of(reference)
                        .with_context(|| format!("unknown picture {reference:?}"))?
                };
                ensure!(is_uuid(uuid), "invalid picture UUID {uuid}");
                PictureSourceIr::Uuid(uuid.to_ascii_lowercase())
            };
        }
        Ok(picture)
    }

    /// The service cache consumes UUIDs directly. Only text needs an index.
    pub(crate) fn project(&self, names: Option<&dyn RefResolver>) -> Result<PictureIr> {
        if !self.present {
            return Ok(PictureIr::Empty);
        }
        let reference = match &self.source {
            PictureSourceIr::Zero => pictures::EMPTY_PICTURE_REFERENCE.to_owned(),
            PictureSourceIr::Literal(value) => value.clone(),
            PictureSourceIr::Code(code) => format!(
                "StdPicture.{}",
                pictures::picture_name(*code).context("unknown picture code")?
            ),
            PictureSourceIr::Uuid(uuid) => {
                let uuid = uuid.to_ascii_lowercase();
                if let Some(resolver) = names {
                    if let Some(name) = pictures::standard_picture_name(&uuid) {
                        name.to_owned()
                    } else {
                        named_reference(
                            &uuid,
                            resolver.picture_name_of(&uuid),
                            pictures::COMMON_PICTURE_PREFIX,
                            resolver
                                .absent_object(&uuid)
                                .unwrap_or_else(|| resolver.allow_raw_unresolved_refs()),
                        )?
                    }
                } else {
                    format!("{}{uuid}", cmd::EXPLICIT_UUID_REFERENCE_PREFIX)
                }
            }
        };
        Ok(PictureIr::Ref {
            reference,
            load_transparent: self.load_transparent,
            pixel: (self.pixel != (-1, -1)).then_some(self.pixel),
        })
    }
}

/// A text-only reader has no project index. An explicitly supplied empty
/// index is different: it must reject unknown names.
pub(crate) struct StandaloneText;

impl RefResolver for StandaloneText {
    fn uuid_of(&self, _: &str) -> Option<&str> {
        None
    }
    fn name_of(&self, _: &str) -> Option<&str> {
        None
    }
    fn defer_command_names(&self) -> bool {
        true
    }
}

/// Convert the two named fields once, after text defaults have been applied.
pub(crate) fn bind_command(object: &mut IrObject, resolver: &dyn RefResolver) -> Result<()> {
    if object.kind == ObjectKind::CommonCommand
        && let Some(IrValue::Ref(reference)) = object.get(cmd::F_GROUP)
        && !(resolver.defer_command_names()
            && top_level_target(reference, cmd::COMMAND_GROUP_REFERENCE_PREFIX))
    {
        let group = StoredCommandGroup::from_reference(reference, resolver)?;
        object.set(cmd::F_GROUP, IrValue::StoredCommandGroup(group));
    }
    if matches!(object.kind, ObjectKind::CommonCommand | ObjectKind::Bot) {
        let field = if object.kind == ObjectKind::Bot {
            ibcmd_format_schema::bot::F_PICTURE
        } else {
            cmd::F_PICTURE
        };
        if let Some(IrValue::Picture(value)) = object.get(field)
            && !(resolver.defer_command_names()
                && matches!(value, PictureIr::Ref { reference, .. } if top_level_target(reference, pictures::COMMON_PICTURE_PREFIX)))
        {
            let picture = StoredPicture::from_picture(value, resolver)?;
            object.set(field, IrValue::StoredPicture(picture));
        }
    }
    Ok(())
}
