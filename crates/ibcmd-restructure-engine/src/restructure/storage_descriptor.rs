//! Stored descriptor facts for additive main-configuration storage.

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::descriptor::register::{
    ATTRIBUTES, DIMENSIONS, InformationRegister, RESOURCES,
};

use crate::metadata_model::brace::Brace;
use crate::restructure::caches::facts::localized_pairs;
use crate::restructure::caches::members::{Member, attribute_member};
use crate::restructure::caches::slots::md_base;
use crate::restructure::caches::type_index::TypeSlot;
use crate::restructure::entry::RegisterMembers;
use crate::text::is_uuid_text;

pub const CONSTANT: &str = "0195e80c-b157-11d4-9435-004095e12fc7";
pub const INFORMATION_REGISTER: &str = "13134201-f60b-11d5-a3c7-0050bae0a776";
pub const FUNCTIONAL_OPTION: &str = "af547940-3268-434f-a3e7-e47d6d2638c3";

pub enum Storage {
    BooleanConstant,
    FunctionalOption {
        location: String,
    },
    Register {
        members: RegisterMembers,
        filter_dimensions: Vec<Member>,
    },
}

pub struct Descriptor {
    pub uuid: String,
    pub name: String,
    pub synonyms: Vec<(String, String)>,
    pub generated: Vec<TypeSlot>,
    pub registry_flags: (u8, u8),
    pub storage: Storage,
}

impl Storage {
    pub fn class(&self) -> &'static str {
        match self {
            Self::BooleanConstant => CONSTANT,
            Self::FunctionalOption { .. } => FUNCTIONAL_OPTION,
            Self::Register { .. } => INFORMATION_REGISTER,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::BooleanConstant => "Constant",
            Self::FunctionalOption { .. } => "FunctionalOption",
            Self::Register { .. } => "InformationRegister",
        }
    }

    /// Child groups in configuration order. Field allocation uses dimensions first.
    pub fn registry_groups(&self) -> [(&'static str, &[Member]); 3] {
        match self {
            Self::BooleanConstant | Self::FunctionalOption { .. } => {
                [(RESOURCES, &[]), (DIMENSIONS, &[]), (ATTRIBUTES, &[])]
            }
            Self::Register { members, .. } => [
                (RESOURCES, &members.resources),
                (DIMENSIONS, &members.dimensions),
                (ATTRIBUTES, &members.attributes),
            ],
        }
    }
}

fn generated(record: &[Brace], positions: &[usize]) -> Result<Vec<TypeSlot>> {
    positions
        .iter()
        .enumerate()
        .map(|(index, &at)| {
            let id = |slot| {
                record
                    .get(slot)
                    .and_then(Brace::as_atom)
                    .filter(|value| is_uuid_text(value))
                    .map(str::to_ascii_lowercase)
                    .context("invalid generated-type uuid")
            };
            Ok(TypeSlot {
                type_id: id(at)?,
                value_id: id(at + 1)?,
                index: u32::try_from(index)?,
            })
        })
        .collect()
}

fn own_descriptor(
    header: &Brace,
    generated: Vec<TypeSlot>,
    registry_flags: (u8, u8),
    storage: Storage,
) -> Result<Descriptor> {
    let (uuid, name) = md_base(header)?;
    ensure!(
        is_uuid_text(&uuid)
            && !name.is_empty()
            && name.chars().all(|ch| ch == '_' || ch.is_alphanumeric())
            && header.at(&[5]).and_then(Brace::as_atom) == Some("0"),
        "the row must describe an owned metadata object with a valid name"
    );
    let synonyms = localized_pairs(header.at(&[3]).context("object synonyms missing")?)?;
    Ok(Descriptor {
        uuid,
        name,
        synonyms,
        generated,
        registry_flags,
        storage,
    })
}

fn functional_option(row: &Brace) -> Result<Descriptor> {
    let Some([revision, owner, trailer]) = row.as_list() else {
        anyhow::bail!("unmodeled functional option descriptor");
    };
    let Some([tag, header, location, content, privileged]) = owner.as_list() else {
        anyhow::bail!("unmodeled functional option owner record");
    };
    let location = location
        .as_atom()
        .filter(|id| is_uuid_text(id))
        .context("functional option location is not a uuid")?;
    ensure!(
        revision.as_atom() == Some("1")
            && trailer.as_atom() == Some("0")
            && tag.as_atom() == Some("2")
            && matches!(content.as_list(), Some([revision, count])
                if revision.as_atom() == Some("0") && count.as_atom() == Some("0")),
        "only an owned functional option with empty content is modeled"
    );
    flag(privileged)?;
    own_descriptor(
        header,
        Vec::new(),
        (0, 0),
        Storage::FunctionalOption {
            location: location.to_ascii_lowercase(),
        },
    )
}

fn boolean_constant(row: &Brace) -> Result<Descriptor> {
    let Some([revision, owner, trailing]) = row.as_list() else {
        anyhow::bail!("unmodeled constant descriptor");
    };
    let record = owner.as_list().context("constant has no owner record")?;
    ensure!(
        revision.as_atom() == Some("1")
            && trailing.as_atom() == Some("0")
            && record.len() == 17
            && record[0].as_atom() == Some("16")
            && [11, 12, 15, 16]
                .into_iter()
                .all(|slot| record[slot].as_atom() == Some("0")),
        "unsupported constant history or layout"
    );
    let body = &record[1];
    let header = body.at(&[1, 1]).context("constant header missing")?;
    let pattern = body
        .at(&[1, 2])
        .and_then(Brace::as_list)
        .context("constant type missing")?;
    ensure!(
        matches!(pattern, [tag, value] if tag.as_str() == Some("Pattern")
            && matches!(value.as_list(), Some([kind]) if kind.as_str() == Some("B"))),
        "the constant must have the Boolean type"
    );
    for position in [8, 9] {
        ensure!(
            localized_pairs(&record[position])?.is_empty(),
            "constant presentation cache is not modeled"
        );
    }
    own_descriptor(
        header,
        generated(record, &[2, 4, 13])?,
        (0, flag(&record[7])?),
        Storage::BooleanConstant,
    )
}

fn flag(value: &Brace) -> Result<u8> {
    match value.as_atom() {
        Some("0") => Ok(0),
        Some("1") => Ok(1),
        _ => anyhow::bail!("invalid Boolean descriptor flag"),
    }
}

fn register(row: &Brace) -> Result<Descriptor> {
    let info = InformationRegister::parse(row).context("unmodeled information register")?;
    ensure!(
        info.simple_independent(),
        "only simple independent registers are modeled"
    );
    let owner = row
        .at(&[1])
        .and_then(Brace::as_list)
        .context("register owner missing")?;
    let no_default_forms = [16, 17, 27, 28]
        .into_iter()
        .all(|slot| owner[slot].as_atom() == Some(ibcmd_restructure::brace::NIL_UUID));
    ensure!(
        no_default_forms,
        "register default or auxiliary forms are not modeled"
    );
    ensure!(
        [5, 6, 8]
            .into_iter()
            .all(|slot| { row.at(&[slot, 1]).and_then(Brace::as_atom) == Some("0") }),
        "register child forms, templates and commands are not modeled"
    );
    ensure!(
        info.attributes.is_empty(),
        "new register attributes are not modeled"
    );
    for presentation in &owner[29..=33] {
        ensure!(
            localized_pairs(presentation)?.is_empty(),
            "register presentation cache is not modeled"
        );
    }

    let mut members = RegisterMembers::default();
    let mut filter_dimensions = Vec::new();
    for item in info.dimensions {
        let Some([record, outer_flag]) = item.as_list() else {
            anyhow::bail!("invalid dimension wrapper");
        };
        let Some(
            [
                tag,
                _,
                master,
                deny_empty,
                indexing,
                main_filter,
                search,
                history,
                reduce,
            ],
        ) = record.as_list()
        else {
            anyhow::bail!("unsupported dimension layout");
        };
        ensure!(
            tag.as_atom() == Some("10")
                && [
                    outer_flag, master, deny_empty, indexing, search, history, reduce
                ]
                .into_iter()
                .all(|value| value.as_atom() == Some("0")),
            "unsupported dimension flags"
        );
        let member = attribute_member(item)?;
        if flag(main_filter)? == 1 {
            filter_dimensions.push(member.clone());
        }
        members.dimensions.push(member);
    }
    for item in info.resources {
        let Some([record, outer_flag]) = item.as_list() else {
            anyhow::bail!("invalid resource wrapper");
        };
        let Some([tag, _, indexing, search, history, storage, location]) = record.as_list() else {
            anyhow::bail!("unsupported resource layout");
        };
        ensure!(
            tag.as_atom() == Some("8")
                && [outer_flag, search, history, storage]
                    .into_iter()
                    .all(|value| value.as_atom() == Some("0"))
                && location.at(&[0]).and_then(Brace::as_atom) == Some("1")
                && location.at(&[1]).and_then(Brace::as_atom)
                    == Some(ibcmd_restructure::brace::NIL_UUID),
            "unsupported resource flags"
        );
        flag(indexing)?;
        members.resources.push(attribute_member(item)?);
    }

    own_descriptor(
        info.owner_header().context("register header missing")?,
        generated(owner, &[1, 3, 5, 7, 9, 11, 13])?,
        (flag(&owner[22])?, flag(&owner[21])?),
        Storage::Register {
            members,
            filter_dimensions,
        },
    )
}

impl Descriptor {
    pub fn parse(kind: &str, row: &Brace) -> Result<Self> {
        match kind {
            "Constant" => boolean_constant(row),
            "FunctionalOption" => functional_option(row),
            "InformationRegister" => register(row),
            _ => anyhow::bail!("unsupported new storage kind {kind}"),
        }
    }
}
