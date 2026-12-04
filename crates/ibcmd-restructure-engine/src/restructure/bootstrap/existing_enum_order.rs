//! Retained enumeration value order/addition and generated relation preimages. No backend I/O.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::export::names::root_class_kinds;
use ibcmd_restructure::{
    brace::Brace,
    configuration_service::inflate_complete_row,
    descriptor::{Coll, owner_collections},
    initial::{InitialTableRows, InitialValue, enumeration, reference_storage_bytes},
    names::DbNames,
    schema::{DbSchema, SqlType},
    service_cache::{DB_NAMES, ENUM_KIND, FORM_KIND, TEMPLATE_KIND, configuration_rows, rows},
};
use uuid::Uuid;

use super::{
    BootstrapProfile, ServiceRow,
    closed_descriptors::Graph,
    enumerations::{Enumeration, decode_verified},
    normalized, owned_form_root_footer_refresh,
};
use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            xdto_types::{InitialEnumeration, XdtoModel, enumeration_block},
        },
        names::deflate,
    },
    si::{self, RootMember},
};

#[derive(Clone, Copy)]
pub struct ExistingEnumOrderInput<'a> {
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    pub params: &'a BTreeMap<String, Vec<u8>>,
    pub schema: &'a DbSchema,
    pub profile: BootstrapProfile,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnumOrderTransition {
    pub owner: String,
    pub before: InitialTableRows,
    pub after: InitialTableRows,
}

type Ordinals = BTreeMap<[u8; 16], u64>;

fn ordinal_map(group: &InitialTableRows) -> Result<Ordinals> {
    group.validate(group.definition())?;
    let [id, order] = group.columns() else {
        anyhow::bail!("Enum order record width differs")
    };
    ensure!(
        id.sql_type == SqlType::Reference
            && order.sql_type == SqlType::Numeric(10, 0)
            && !id.nullable
            && !order.nullable,
        "Enum order typed columns differ"
    );
    let mut values = BTreeMap::new();
    for row in group.rows() {
        let [
            InitialValue::Reference(id),
            InitialValue::UnsignedDecimal(ordinal),
        ] = row.as_slice()
        else {
            anyhow::bail!("Enum order typed row differs")
        };
        ensure!(
            values.insert(*id, *ordinal).is_none(),
            "duplicate Enum reference"
        );
    }
    let mut order = values.values().copied().collect::<Vec<_>>();
    order.sort_unstable();
    ensure!(
        order.into_iter().eq(0..u64::try_from(values.len())?),
        "Enum ordinal census differs"
    );
    Ok(values)
}

impl EnumOrderTransition {
    /// Exact generated reference/ordinal maps for the locked backend DML.
    /// Membership may change, but a backend must additionally consume the
    /// reference-migration plan before publishing a reduction.
    pub fn ordinal_maps(&self) -> Result<(Ordinals, Ordinals)> {
        ensure!(
            self.before.definition() == self.after.definition(),
            "Enum transition changes physical schema"
        );
        let before = ordinal_map(&self.before)?;
        let after = ordinal_map(&self.after)?;
        ensure!(
            before != after,
            "Enum transition has identical identity/ordinal maps"
        );
        Ok((before, after))
    }

    pub fn removed_references(&self) -> Result<BTreeSet<[u8; 16]>> {
        let (before, after) = self.ordinal_maps()?;
        Ok(before
            .keys()
            .filter(|id| !after.contains_key(*id))
            .copied()
            .collect())
    }
}

#[derive(Debug)]
pub struct ExistingEnumOrderProjection {
    pub tables: Vec<EnumOrderTransition>,
    pub params: Vec<ServiceRow>,
}

fn decode(
    graph: &Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
    owner: &str,
) -> Result<(Brace, Enumeration)> {
    let tree = graph.exact_descriptor(stored, ENUM_KIND, owner)?;
    let count = |kind| {
        graph
            .owned_descriptors
            .iter()
            .filter(|node| node.owner == owner && node.kind == kind)
            .count()
    };
    let facts = ObjectFacts::parse(ENUM_KIND, &tree)?;
    ensure!(facts.uuid == owner, "retained Enum owner identity differs");
    let model = decode_verified(
        &tree,
        facts,
        &graph.export,
        count(TEMPLATE_KIND),
        count(FORM_KIND),
    )?;
    Ok((tree, model))
}

fn value_members<'a>(tree: &'a Brace, model: &Enumeration) -> Result<BTreeMap<String, &'a Brace>> {
    let collection = owner_collections(ENUM_KIND, tree)?
        .into_iter()
        .find(|(_, kind, _)| matches!(kind, Coll::EnumValues));
    let (class, _, members) = collection.context("EnumValues absent")?;
    ensure!(
        class == model.class && members.len() == model.values.len(),
        "EnumValues decoded/raw census differs"
    );
    let mut result = BTreeMap::new();
    for (member, header) in members.iter().zip(&model.values) {
        let id = Uuid::parse_str(&header.uuid)?;
        ensure!(
            !id.is_nil() && result.insert(id.to_string(), member).is_none(),
            "nil or duplicate EnumValue identity"
        );
    }
    Ok(result)
}

fn require_retained_values(
    before: &Brace,
    after: &Brace,
    old: &Enumeration,
    new: &Enumeration,
) -> Result<()> {
    ensure!(
        old.class == new.class && old.facts.uuid == new.facts.uuid,
        "retained Enum class or owner differs"
    );
    let old_members = value_members(before, old)?;
    let new_members = value_members(after, new)?;
    ensure!(
        old_members.iter().all(|(id, member)| new_members
            .get(id)
            .is_none_or(|retained| retained == member)),
        "Enum transition changes retained value metadata"
    );
    let previous = before.as_list().context("invalid old Enum")?;
    let next = after.as_list().context("invalid new Enum")?;
    let class = |item: &Brace| {
        item.as_list()
            .and_then(|fields| fields.first())
            .and_then(Brace::as_atom)
            .is_some_and(|name| name == old.class)
    };
    ensure!(
        previous.len() == next.len()
            && previous
                .iter()
                .zip(next)
                .all(|(a, b)| (class(a) && class(b)) || a == b),
        "Enum permutation changes a non-value descriptor token"
    );
    ensure!(
        old.values
            .iter()
            .map(|h| &h.uuid)
            .ne(new.values.iter().map(|h| &h.uuid)),
        "Enum value order is unchanged"
    );
    Ok(())
}

fn relation(
    input: &ExistingEnumOrderInput<'_>,
    names: &DbNames,
    owner: &str,
    model: &Enumeration,
) -> Result<InitialTableRows> {
    let allocations = names
        .entries
        .iter()
        .filter(|entry| entry.kind == ENUM_KIND && entry.uuid.eq_ignore_ascii_case(owner))
        .collect::<Vec<_>>();
    let [allocation] = allocations.as_slice() else {
        anyhow::bail!("retained Enum has missing or ambiguous DBNames allocation")
    };
    let number = allocation.number;
    ensure!(
        number > 0
            && number <= names.max
            && names
                .numbers_of(ENUM_KIND)
                .filter(|value| *value == number)
                .count()
                == 1,
        "retained Enum physical allocation is ambiguous"
    );
    let values = model
        .values
        .iter()
        .map(|h| Ok(*Uuid::parse_str(&h.uuid)?.as_bytes()))
        .collect::<Result<Vec<_>>>()?;
    let expected = enumeration(number, &values)?;
    let logical = format!("{ENUM_KIND}{number}");
    let positions = (0..input.schema.len())
        .filter(|at| input.schema.name_at(*at).is_ok_and(|name| name == logical))
        .collect::<Vec<_>>();
    let [at] = positions.as_slice() else {
        anyhow::bail!("retained Enum schema entry missing or ambiguous")
    };
    ensure!(
        input.schema.tables()[*at] == expected.schema_entry,
        "retained Enum schema differs from measured definition"
    );
    Ok(expected.records)
}

fn reorder_registry(
    text: &[u8],
    graph: &Graph,
    old: &Enumeration,
    new: &Enumeration,
) -> Result<Vec<u8>> {
    let main = si::parse(text)?;
    let owner = &old.facts.uuid;
    let root = &graph.facts.uuid;
    let root_class = root_class_kinds()
        .iter()
        .find(|(_, kind)| *kind == ENUM_KIND)
        .context("Enum root class missing")?
        .0;
    let mut classes = main.classes.clone();
    let records = old.records(&mut classes, root, root_class)?;
    ensure!(
        classes == main.classes,
        "retained Enum registry classes differ"
    );
    for expected in &records {
        let at = main
            .index_of(&expected.uuid)
            .context("Enum or value missing from Registry")?;
        let actual = &main.records[at];
        ensure!(
            &text[actual.start..actual.end] == expected.render(main.eol).as_bytes(),
            "retained Enum registry record differs from declared metadata"
        );
    }
    let index = main.index_of(owner).context("Enum owner missing")?;
    let direct = main.records[index + 1..main.subtree_end(index)]
        .iter()
        .filter(|record| record.parent == *owner)
        .map(|record| RootMember {
            uuid: record.uuid.clone(),
            class: main.classes[record.kind].clone(),
        })
        .collect::<Vec<_>>();
    let values = direct
        .iter()
        .filter(|entry| entry.class == old.class)
        .map(|entry| entry.uuid.as_str())
        .collect::<Vec<_>>();
    ensure!(
        values
            == old
                .values
                .iter()
                .map(|h| h.uuid.as_str())
                .collect::<Vec<_>>(),
        "retained Enum registry order differs"
    );
    let others = direct
        .iter()
        .filter(|entry| entry.class != old.class)
        .map(|entry| (entry.uuid.as_str(), entry.class.as_str()))
        .collect::<BTreeSet<_>>();
    let declared = graph
        .owned_descriptors
        .iter()
        .filter(|node| node.owner == *owner)
        .map(|node| (node.id.as_str(), node.class))
        .collect::<BTreeSet<_>>();
    ensure!(
        others == declared && direct.len() == values.len() + others.len(),
        "retained Enum owned registry census differs"
    );
    let old_ids = old
        .values
        .iter()
        .map(|header| header.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let new_ids = new
        .values
        .iter()
        .map(|header| header.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let mut intermediate = direct
        .iter()
        .filter(|member| member.class != old.class || new_ids.contains(member.uuid.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let new_records = new.records(&mut classes, root, root_class)?;
    let added = new_records
        .into_iter()
        .skip(1)
        .filter(|record| !old_ids.contains(record.uuid.as_str()))
        .map(|record| si::RootLeafAddition {
            member: RootMember {
                uuid: record.uuid,
                class: old.class.to_owned(),
            },
            name: record.name,
            synonyms: record.synonyms,
            flags: record.flags,
        })
        .collect::<Vec<_>>();
    let text = if added.is_empty() && intermediate == direct {
        text.to_vec()
    } else {
        // Value leaves precede owned forms/templates in native owner preorder.
        // Append fresh leaves to that family before reordering the final set;
        // the membership editor requires every retained sibling to keep its
        // relative order and validates/canonicalizes the shared class table.
        ensure!(
            direct
                .iter()
                .take(values.len())
                .all(|member| member.class == old.class),
            "Enum value registry family is not the measured owner prefix"
        );
        let prefix = intermediate
            .iter()
            .take_while(|member| member.class == old.class)
            .count();
        intermediate.splice(prefix..prefix, added.iter().map(|leaf| leaf.member.clone()));
        si::transition_owned_leaves(text, root, owner, &direct, &intermediate, &added)?
    };
    let mut next = intermediate.clone();
    let mut ids = new.values.iter();
    for member in next.iter_mut().filter(|member| member.class == old.class) {
        member.uuid = ids
            .next()
            .context("Enum value permutation census differs")?
            .uuid
            .clone();
    }
    ensure!(
        ids.next().is_none(),
        "Enum value permutation census differs"
    );
    if intermediate == next {
        Ok(text)
    } else {
        si::reorder_owned_leaf_family(&text, root, owner, &intermediate, &next, old.class)
    }
}

/// The removed inline identities must not remain in the effective metadata.
/// Ordinary configuration bodies are stored as complete compressed rows too;
/// inspect their decoded bytes, including binary reference encodings.
fn require_no_removed_metadata_references(
    effective: &BTreeMap<String, &Vec<u8>>,
    removed: &BTreeSet<Uuid>,
    control: &[&str],
) -> Result<()> {
    if removed.is_empty() {
        return Ok(());
    }
    for (name, packed) in effective {
        if control.contains(&name.as_str()) {
            continue;
        }
        let plain = inflate_complete_row(packed).with_context(|| {
            format!("cannot inspect retained Enum-dependent metadata row {name}")
        })?;
        for uuid in removed {
            let text = uuid.to_string();
            let wire = reference_storage_bytes(uuid.as_bytes());
            let little = uuid.to_bytes_le();
            ensure!(
                !plain
                    .windows(text.len())
                    .any(|window| window.eq_ignore_ascii_case(text.as_bytes()))
                    && !plain.windows(16).any(|window| window == uuid.as_bytes()
                        || window == wire
                        || window == little),
                "retained metadata row {name} references a removed EnumValue {uuid}"
            );
        }
    }
    Ok(())
}

pub fn project_existing_enum_order(
    input: &ExistingEnumOrderInput<'_>,
) -> Result<ExistingEnumOrderProjection> {
    let before = normalized("active Enum", input.before)?;
    let after = normalized("effective Enum", input.effective)?;
    let old = Graph::bind(input.before, input.profile)?;
    let new = Graph::bind(input.effective, input.profile)?;
    ensure!(
        old.facts.uuid == new.facts.uuid && old.facts.children == new.facts.children,
        "Enum permutation changes root membership"
    );
    let root = &old.facts.uuid;
    ensure!(
        old.root == new.root || owned_form_root_footer_refresh(before[root], after[root])?,
        "Enum permutation changes Configuration descriptor"
    );
    let control = [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
        configuration_rows::DELETED,
    ];
    let enum_ids = old
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == ENUM_KIND)
        .flat_map(|(_, ids)| ids.iter())
        .collect::<BTreeSet<_>>();
    let mut changed = Vec::new();
    for name in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        if control.contains(&name.as_str()) || name == root || before.get(name) == after.get(name) {
            continue;
        }
        ensure!(
            enum_ids.contains(name),
            "Enum permutation changes unrelated row {name}"
        );
        changed.push(name.clone());
    }
    ensure!(!changed.is_empty(), "no retained Enum permutation found");
    let params = normalized("Enum Params", input.params)?;
    let names = DbNames::parse_row(
        params
            .get(&DB_NAMES.to_ascii_lowercase())
            .context("Enum DBNames missing")?,
    )?;
    let mut registry = inflate_complete_row(
        params
            .get(rows::REGISTRY)
            .context("Enum Registry missing")?,
    )?;
    let raw_xdto = inflate_complete_row(params.get(rows::XDTO).context("Enum XDTO missing")?)?;
    let mut xdto = XdtoModel::parse(&raw_xdto)?;
    ensure!(xdto.render() == raw_xdto, "noncanonical enum XDTO envelope");
    let mut tables = Vec::new();
    let mut added_identities = BTreeSet::new();
    let mut removed_identities = BTreeSet::new();
    for owner in changed {
        let (a, old_enum) = decode(&old, &before, &owner)?;
        let (b, new_enum) = decode(&new, &after, &owner)?;
        require_retained_values(&a, &b, &old_enum, &new_enum)?;
        let retained = old_enum
            .values
            .iter()
            .map(|header| header.uuid.as_str())
            .collect::<BTreeSet<_>>();
        let effective = new_enum
            .values
            .iter()
            .map(|header| header.uuid.as_str())
            .collect::<BTreeSet<_>>();
        for value in old_enum
            .values
            .iter()
            .filter(|header| !effective.contains(header.uuid.as_str()))
        {
            ensure!(
                !new.secondary_ids.contains(&value.uuid)
                    && !new.descriptor_ids().any(|id| id == value.uuid),
                "removed EnumValue aliases retained metadata"
            );
            ensure!(
                removed_identities.insert(Uuid::parse_str(&value.uuid)?),
                "duplicate removed EnumValue identity"
            );
        }
        for value in new_enum
            .values
            .iter()
            .filter(|header| !retained.contains(header.uuid.as_str()))
        {
            let id = Uuid::parse_str(&value.uuid)?.to_string();
            ensure!(
                id == value.uuid
                    && id != *root
                    && !old.secondary_ids.contains(&id)
                    && !old.descriptor_ids().any(|other| other == id)
                    && added_identities.insert(id),
                "fresh EnumValue aliases an existing or newly declared identity"
            );
        }
        let previous = relation(input, &names, &owner, &old_enum)?;
        let next = relation(input, &names, &owner, &new_enum)?;
        registry = reorder_registry(&registry, &old, &old_enum, &new_enum)?;
        let block = |model: &Enumeration| {
            enumeration_block(&InitialEnumeration {
                name: &model.facts.name,
                values: &model
                    .values
                    .iter()
                    .map(|h| h.name.clone())
                    .collect::<Vec<_>>(),
            })
        };
        let old_block = block(&old_enum)?;
        let new_block = block(&new_enum)?;
        let mut matches = xdto.xml.match_indices(&old_block);
        let at = matches
            .next()
            .context("retained Enum XDTO group differs")?
            .0;
        ensure!(
            matches.next().is_none(),
            "ambiguous retained Enum XDTO group"
        );
        xdto.xml.replace_range(at..at + old_block.len(), &new_block);
        tables.push(EnumOrderTransition {
            owner,
            before: previous,
            after: next,
        });
    }
    require_no_removed_metadata_references(&after, &removed_identities, &control)?;
    Ok(ExistingEnumOrderProjection {
        tables,
        params: vec![
            ServiceRow {
                name: rows::REGISTRY.into(),
                bytes: deflate(&registry)?,
            },
            ServiceRow {
                name: rows::XDTO.into(),
                bytes: deflate(&xdto.render())?,
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_metadata_reference_census_checks_text_and_wire_encodings() {
        let id = Uuid::from_u128(0x3fa9c011_8c83_471f_b542_db12badd119a);
        let removed = BTreeSet::from([id]);
        let clean = deflate(b"unrelated body").unwrap();
        let rows = BTreeMap::from([("body".into(), &clean)]);
        assert!(require_no_removed_metadata_references(&rows, &removed, &[]).is_ok());
        for payload in [
            id.to_string().to_uppercase().into_bytes(),
            id.as_bytes().to_vec(),
            id.to_bytes_le().to_vec(),
            reference_storage_bytes(id.as_bytes()).to_vec(),
        ] {
            let stored = deflate(&payload).unwrap();
            let rows = BTreeMap::from([("body".into(), &stored)]);
            assert!(require_no_removed_metadata_references(&rows, &removed, &[]).is_err());
        }
    }
}
