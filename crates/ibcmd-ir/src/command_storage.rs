//! Physical command fields before link validation or name projection.
//!
//! The owning row selects the field by schema. These records are self-describing
//! on both platform lines. Unlike the presentation codecs they retain the wire
//! revision and never prefer a name over a UUID, code or literal.

use anyhow::{Result, bail, ensure};
use ibcmd_format_schema::{picture, pictures};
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
        let (source, literal) = self.source.encode();
        let mut items = vec![
            Brace::atom(self.revision.tag),
            Brace::flag(self.present),
            source,
            literal,
            Brace::num(self.pixel.0),
            Brace::num(self.pixel.1),
            Brace::flag(self.load_transparent),
            Brace::num(0),
        ];
        if items.len() < self.revision.members {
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
