//! First-publication catalog AdditionalIndexes body and schema consequences.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    configuration_service::inflate_complete_row,
    schema::{
        InitialAdditionalIndex, append_initial_additional_indexes,
        metadata_child_storage_facts::{
            ADDITIONAL_INDEX_CLASS, ADDITIONAL_INDEX_FIELD_CLASS, ADDITIONAL_INDEX_FIELD_KIND,
            ADDITIONAL_INDEX_MEMBER_REFERENCE, ADDITIONAL_INDEX_TAG, ADDITIONAL_INDEX_VERSION,
            AdditionalIndexStandardFieldFamily, additional_indexes_body_suffix,
            catalog_additional_index_field_name,
        },
    },
    service_cache::CATALOG_KIND,
};
use uuid::Uuid;

use crate::restructure::{create::Created, names::DbNames, object::ObjectKind};

pub(super) fn handles(kind: &str, suffix: &str) -> bool {
    kind == CATALOG_KIND && additional_indexes_body_suffix(kind) == Some(suffix)
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Standard(String),
    Member(String),
}

struct AdditionalIndex {
    keys: Vec<Key>,
    included: Vec<Key>,
}

fn counted(value: &Brace) -> Result<&[Brace]> {
    let list = value
        .as_list()
        .context("additional-index field list is not a list")?;
    let (count, rest) = list
        .split_first()
        .context("additional-index count is absent")?;
    ensure!(
        count
            .as_atom()
            .and_then(|count| count.parse::<usize>().ok())
            == Some(rest.len()),
        "additional-index count disagrees with records"
    );
    Ok(rest)
}

fn identity(value: &Brace) -> Result<Uuid> {
    let id = value
        .as_atom()
        .context("additional-index identity is not an atom")?;
    let id = Uuid::parse_str(id)?;
    ensure!(!id.is_nil(), "additional-index identity is nil");
    Ok(id)
}

fn key(value: &Brace) -> Result<Key> {
    let [tag, class, payload] = value
        .as_list()
        .context("additional-index field is not a list")?
    else {
        bail!("unclassified additional-index field layout")
    };
    ensure!(
        tag.as_str() == Some(ADDITIONAL_INDEX_TAG)
            && class.as_atom() == Some(ADDITIONAL_INDEX_FIELD_CLASS),
        "additional-index field class mismatch"
    );
    let [marker, slot] = payload
        .as_list()
        .context("additional-index field payload missing")?
    else {
        bail!("unclassified additional-index field payload")
    };
    ensure!(
        marker.as_atom() == Some(ADDITIONAL_INDEX_VERSION),
        "additional-index field marker mismatch"
    );
    match slot
        .as_list()
        .context("additional-index field identity missing")?
    {
        [code] => {
            let name = AdditionalIndexStandardFieldFamily::for_owner(CATALOG_KIND)
                .field_name(
                    code.as_atom()
                        .context("additional-index standard marker is not an atom")?,
                )
                .context("unclassified catalog additional-index standard field")?;
            Ok(Key::Standard(
                catalog_additional_index_field_name(name).to_owned(),
            ))
        }
        [marker, id] if marker.as_atom() == Some(ADDITIONAL_INDEX_MEMBER_REFERENCE) => {
            Ok(Key::Member(identity(id)?.to_string()))
        }
        _ => bail!("unclassified additional-index field identity"),
    }
}

fn decode(owner: &str, stored: &[u8]) -> Result<Vec<AdditionalIndex>> {
    let root = parse_row_strict(&inflate_complete_row(stored)?)?;
    let [version, body] = root
        .as_list()
        .context("additional-index body is not a list")?
    else {
        bail!("unclassified additional-index body layout")
    };
    ensure!(
        version.as_atom() == Some(ADDITIONAL_INDEX_VERSION),
        "invalid additional-index body version"
    );
    let mut identifiers = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut indexes = Vec::new();
    for record in counted(body)? {
        let [tag, class, payload] = record
            .as_list()
            .context("additional-index record is not a list")?
        else {
            bail!("unclassified additional-index record")
        };
        ensure!(
            tag.as_str() == Some(ADDITIONAL_INDEX_TAG)
                && class.as_atom() == Some(ADDITIONAL_INDEX_CLASS),
            "additional-index class mismatch"
        );
        let [
            marker,
            id,
            indexed,
            additional,
            label,
            table,
            state,
            reserved,
        ] = payload
            .as_list()
            .context("additional-index payload is not a list")?
        else {
            bail!("unclassified additional-index payload")
        };
        ensure!(
            marker.as_atom() == Some(ADDITIONAL_INDEX_VERSION)
                && state.as_atom() == Some(ADDITIONAL_INDEX_VERSION)
                && reserved
                    .as_atom()
                    .is_some_and(|id| Uuid::parse_str(id).is_ok_and(|id| id.is_nil())),
            "unclassified additional-index state"
        );
        ensure!(
            identifiers.insert(identity(id)?),
            "duplicate additional-index identity"
        );
        let name = label
            .as_str()
            .filter(|name| !name.is_empty())
            .context("additional-index name missing")?;
        ensure!(names.insert(name), "duplicate additional-index name");
        let [table_marker, id] = table
            .as_list()
            .context("additional-index table reference is not a list")?
        else {
            bail!("unclassified additional-index table reference")
        };
        ensure!(
            table_marker.as_atom() == Some(ADDITIONAL_INDEX_MEMBER_REFERENCE)
                && identity(id)? == Uuid::parse_str(owner)?,
            "additional-index table is not the catalog's own table"
        );
        let keys = counted(indexed)?
            .iter()
            .map(key)
            .collect::<Result<Vec<_>>>()?;
        let included = counted(additional)?
            .iter()
            .map(key)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            !keys.is_empty()
                && keys.iter().chain(&included).collect::<BTreeSet<_>>().len()
                    == keys.len() + included.len(),
            "additional-index fields missing or duplicate"
        );
        indexes.push(AdditionalIndex { keys, included });
    }
    Ok(indexes)
}

pub(super) fn validate(owner: &str, stored: &[u8]) -> Result<()> {
    decode(owner, stored)?;
    Ok(())
}

pub(super) fn append(
    staged: &BTreeMap<String, &Vec<u8>>,
    names: &DbNames,
    item: &Created,
    entry: &mut Brace,
) -> Result<()> {
    if item.kind != ObjectKind::Catalog {
        return Ok(());
    }
    let suffix = additional_indexes_body_suffix(CATALOG_KIND)
        .context("catalog additional-index route missing")?;
    let Some(stored) = staged.get(&format!("{}.{suffix}", item.uuid)) else {
        return Ok(());
    };
    let indexes = decode(&item.uuid, stored)?;
    let resolve = |fields: Vec<Key>| {
        fields
            .into_iter()
            .map(|field| match field {
                Key::Standard(name) => Ok(name),
                Key::Member(id) => {
                    ensure!(
                        item.members
                            .attributes
                            .iter()
                            .any(|member| member.uuid == id),
                        "additional-index field is not a catalog member"
                    );
                    let number = names
                        .number_of(&id, ADDITIONAL_INDEX_FIELD_KIND)
                        .context("additional-index field allocation missing")?;
                    Ok(format!("Fld{number}"))
                }
            })
            .collect::<Result<Vec<_>>>()
    };
    let fields = indexes
        .into_iter()
        .map(|index| {
            Ok(InitialAdditionalIndex {
                keys: resolve(index.keys)?,
                included: resolve(index.included)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    append_initial_additional_indexes(entry, &fields)
}
