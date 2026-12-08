//! Complete ordinary empty root declarations, with no external connections.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{export::ObjectNames, types::builtin_type_qname};
use ibcmd_restructure::{
    brace::NIL_UUID,
    schema::{self, DbSchema, PhysicalTable, external_data_source_layout as layout},
    service_cache::TYPE_SET_ORDER,
};
use uuid::Uuid;

use super::{ServiceRow, wire_uuid};
use crate::restructure::{
    caches::{
        order::iteration_order,
        root::{Collection, kind_of_class},
        type_index::{Entry, Section, TypeSlot},
    },
    names::{DbNames, deflate},
    plan::Running,
};

pub(super) struct Owner {
    id: String,
    slots: Vec<TypeSlot>,
}

impl Owner {
    pub(super) fn decode(names: ObjectNames) -> Result<Self> {
        ensure!(
            names.children.is_empty() && names.type_definition.is_none(),
            "empty external source has unrepresented children or type definition"
        );
        let name = names
            .full_name
            .strip_prefix(layout::FULL_NAME_PREFIX)
            .context("invalid external source qualified name")?;
        ensure!(
            names.types.len() == layout::GENERATED_CATEGORIES.len(),
            "external source must declare exactly its measured generated pairs"
        );
        let mut seen = BTreeSet::from([wire_uuid(&names.uuid)?]);
        let mut slots = Vec::new();
        slots.try_reserve_exact(names.types.len())?;
        for (index, (generated, category)) in names
            .types
            .iter()
            .zip(layout::GENERATED_CATEGORIES)
            .enumerate()
        {
            ensure!(
                generated.category == category.category
                    && generated.name == layout::generated_name(category, name),
                "unrepresented external source generated category or name"
            );
            for value in [&generated.type_id, &generated.value_id] {
                let id = wire_uuid(value)?;
                ensure!(
                    seen.insert(id),
                    "aliased external source generated identity"
                );
                let builtin = builtin_type_qname(&id.to_string()).is_some();
                ensure!(
                    !TYPE_SET_ORDER
                        .iter()
                        .any(|key| Uuid::parse_str(key).is_ok_and(|reserved| reserved == id))
                        && !builtin,
                    "external source generated identity aliases a platform type set or builtin"
                );
            }
            slots.push(TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: u32::try_from(index)?,
            });
        }
        Ok(Self {
            id: names.uuid,
            slots,
        })
    }
}

pub(super) fn append_index(
    owners: &[Owner],
    root: &[Collection],
    sections: &mut Vec<Section>,
) -> Result<()> {
    if owners.is_empty() {
        return Ok(());
    }
    let mut collections = root
        .iter()
        .filter(|c| kind_of_class(&c.class) == Some(layout::KIND));
    let collection = collections
        .next()
        .context("root lacks external source collection")?;
    ensure!(
        collections.next().is_none(),
        "duplicate external source collection"
    );
    let mut entries = BTreeMap::new();
    for owner in owners {
        ensure!(
            entries
                .insert(
                    owner.id.as_str(),
                    Entry {
                        object: owner.id.clone(),
                        types: owner.slots.clone()
                    }
                )
                .is_none(),
            "duplicate external source descriptor"
        );
    }
    let order = iteration_order(collection.objects.iter().map(String::as_str))?;
    let mut ordered = Vec::new();
    ordered.try_reserve_exact(order.len())?;
    for id in order {
        ordered.push(
            entries
                .remove(id)
                .context("missing verified external source owner")?,
        );
    }
    ensure!(
        entries.is_empty() && !sections.iter().any(|s| s.class == collection.class),
        "unused external source owner or duplicate type index section"
    );
    sections.try_reserve(1)?;
    sections.push(Section {
        class: collection.class.clone(),
        entries: ordered,
    });
    Ok(())
}

pub(super) fn allocate_parameters(running: &mut Running) -> Result<()> {
    running.allocate(NIL_UUID, layout::PARAMETERS_TABLE_KIND)?;
    Ok(())
}

pub(super) fn append_parameters(
    names: &DbNames,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
) -> Result<()> {
    let number = names
        .number_of(NIL_UUID, layout::PARAMETERS_TABLE_KIND)
        .context("missing initial external parameter DBNames allocation")?;
    let entry = schema::external_data_source_parameters_entry(number)?;
    tables.extend(schema::physical_tables(&schema::TableView::new(&entry)?)?);
    schema.append_initial(entry)?;
    Ok(())
}

pub(super) fn is_registry_file(name: &str) -> bool {
    name.eq_ignore_ascii_case(layout::FILE_OWNER_VECTOR)
        || name
            .to_ascii_lowercase()
            .starts_with(&layout::FILE_OWNER_PREFIX.to_ascii_lowercase())
}

fn count_prefix(count: usize) -> Result<Vec<u8>> {
    use layout::owner_vector as wire;
    ensure!(count != 0, "empty external source collection has no vector");
    if count <= wire::SMALL_COUNT_MAX {
        return Ok(vec![wire::SMALL_COUNT_BASE + u8::try_from(count)?]);
    }
    if let Ok(count) = u8::try_from(count) {
        return Ok(vec![wire::BYTE_COUNT_TAG, count]);
    }
    if let Ok(count) = u16::try_from(count) {
        let mut bytes = vec![wire::WORD_COUNT_TAG];
        bytes.extend(count.to_le_bytes());
        return Ok(bytes);
    }
    let count = u32::try_from(count)
        .context("external source owner count exceeds the measured dword width")?;
    let mut bytes = vec![wire::DWORD_COUNT_TAG];
    bytes.extend(count.to_le_bytes());
    Ok(bytes)
}

fn append_uuid(bytes: &mut Vec<u8>, value: Uuid) {
    bytes.push(layout::owner_vector::UUID_TAG);
    bytes.extend(value.to_bytes_le());
}

/// Encode an ordinary generation's complete measured EDS change set.
#[doc(hidden)]
pub fn encode_eds_owner_vector(ids: &BTreeSet<Uuid>, generation: Uuid) -> Result<Vec<u8>> {
    use layout::owner_vector as wire;
    ensure!(
        !generation.is_nil() && !ids.contains(&Uuid::nil()),
        "nil EDS owner or generation"
    );
    let mut vector = count_prefix(ids.len())?;
    let tail = ids
        .len()
        .checked_mul(wire::UUID_TOKEN_LEN)
        .and_then(|bytes| bytes.checked_add(wire::TRAILER_LEN))
        .context("external source owner vector size overflow")?;
    vector.try_reserve_exact(tail)?;
    for &id in ids {
        append_uuid(&mut vector, id);
    }
    vector.push(wire::GENERATION_TAG);
    append_uuid(&mut vector, generation);
    vector.push(wire::END_TAG);
    Ok(vector)
}

/// Read a held generation-local EDS owner change set with its complete
/// canonical wire representation and non-nil generation.
#[doc(hidden)]
pub fn decode_eds_owner_vector(bytes: &[u8]) -> Result<(BTreeSet<Uuid>, Uuid)> {
    use layout::owner_vector as wire;
    let (tag, rest) = bytes.split_first().context("empty EDS owner vector")?;
    let (count, prefix_len) = match *tag {
        wire::BYTE_COUNT_TAG => (usize::from(*rest.first().context("missing byte count")?), 2),
        wire::WORD_COUNT_TAG => (
            usize::from(u16::from_le_bytes(
                rest.get(..2).context("missing word count")?.try_into()?,
            )),
            3,
        ),
        wire::DWORD_COUNT_TAG => (
            usize::try_from(u32::from_le_bytes(
                rest.get(..4).context("missing dword count")?.try_into()?,
            ))?,
            5,
        ),
        count
            if count > wire::SMALL_COUNT_BASE
                && usize::from(count - wire::SMALL_COUNT_BASE) <= wire::SMALL_COUNT_MAX =>
        {
            (usize::from(count - wire::SMALL_COUNT_BASE), 1)
        }
        _ => anyhow::bail!("unrepresented EDS owner vector count"),
    };
    let owner_bytes = count
        .checked_mul(wire::UUID_TOKEN_LEN)
        .context("EDS owner vector count overflow")?;
    let body = &bytes[prefix_len..];
    ensure!(
        owner_bytes.checked_add(wire::TRAILER_LEN) == Some(body.len()),
        "EDS owner vector size differs from count"
    );
    let (owners, trailer) = body.split_at(owner_bytes);
    ensure!(
        trailer[0] == wire::GENERATION_TAG && trailer[wire::TRAILER_LEN - 1] == wire::END_TAG,
        "unrepresented EDS owner vector trailer"
    );
    let uuid = |token: &[u8]| -> Result<Uuid> {
        ensure!(
            token[0] == wire::UUID_TAG,
            "unrepresented EDS owner vector UUID"
        );
        Ok(Uuid::from_bytes_le(token[1..].try_into()?))
    };
    let generation = uuid(&trailer[1..=wire::UUID_TOKEN_LEN])?;
    let ids = owners
        .chunks_exact(wire::UUID_TOKEN_LEN)
        .map(uuid)
        .collect::<Result<BTreeSet<_>>>()?;
    ensure!(
        encode_eds_owner_vector(&ids, generation)? == bytes,
        "noncanonical EDS owner vector"
    );
    Ok((ids, generation))
}

pub(super) fn files(owners: &[Owner], generation: &str) -> Result<Vec<ServiceRow>> {
    if owners.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids = BTreeSet::new();
    for owner in owners {
        ensure!(
            ids.insert(wire_uuid(&owner.id)?),
            "duplicate external source owner"
        );
    }
    let generation = wire_uuid(generation).context("external source configuration generation")?;
    let vector = encode_eds_owner_vector(&ids, generation)?;
    let owner_state = deflate(layout::INITIAL_OWNER_STATE.as_bytes())?;
    let mut files = Vec::new();
    files.try_reserve_exact(
        ids.len()
            .checked_add(1)
            .context("external source row count overflow")?,
    )?;
    for owner in ids {
        files.push(ServiceRow {
            name: format!("{}{owner}_{}", layout::FILE_OWNER_PREFIX, Uuid::nil()),
            bytes: owner_state.clone(),
        });
    }
    files.push(ServiceRow {
        name: layout::FILE_OWNER_VECTOR.into(),
        bytes: vector,
    });
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_owner_vector_count_widths() {
        for (count, expected) in [
            (1, vec![0x42]),
            (9, vec![0x4a]),
            (10, vec![0x4b, 10]),
            (127, vec![0x4b, 127]),
            (128, vec![0x4b, 128]),
            (255, vec![0x4b, 255]),
            (256, vec![0x4d, 0, 1]),
            (65535, vec![0x4d, 0xff, 0xff]),
            (65536, vec![0x4f, 0, 0, 1, 0]),
            (u32::MAX as usize, vec![0x4f, 0xff, 0xff, 0xff, 0xff]),
        ] {
            assert_eq!(count_prefix(count).unwrap(), expected);
        }
        assert!(count_prefix(0).is_err());
    }

    #[test]
    fn existing_owner_vector_binds_the_complete_canonical_change_set() {
        use layout::owner_vector as wire;
        let owners = BTreeSet::from([Uuid::from_u128(1), Uuid::from_u128(2)]);
        let generation = Uuid::from_u128(3);
        let vector = encode_eds_owner_vector(&owners, generation).unwrap();
        assert_eq!(
            decode_eds_owner_vector(&vector).unwrap(),
            (owners, generation)
        );
        assert!(decode_eds_owner_vector(&vector[..vector.len() - 1]).is_err());
        let mut alternative_width = vec![wire::BYTE_COUNT_TAG, 2];
        alternative_width.extend(&vector[1..]);
        assert!(decode_eds_owner_vector(&alternative_width).is_err());
        let mut reversed = vector.clone();
        let (left, right) =
            reversed[1..1 + 2 * wire::UUID_TOKEN_LEN].split_at_mut(wire::UUID_TOKEN_LEN);
        left.swap_with_slice(right);
        assert!(decode_eds_owner_vector(&reversed).is_err());
    }
}
