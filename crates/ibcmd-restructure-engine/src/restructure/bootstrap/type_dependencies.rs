//! Initial ordinary member declared-type use and reverse-use cache.
//! The persisted dependencies name the alias, not its resolved field domain.

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::{
    TYPE_DEPENDANTS_PROPERTY, TYPE_DEPENDENCIES_PROPERTY, TYPE_PATTERN_CLASS,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::restructure::{
    caches::{facts::METADATA_REF, help_props::Entry, order::iteration_order},
    create::Created,
};

use super::{
    accumulation_registers::AccumulationRegister, constants::Constant, generated_types::Generated,
    information_registers::InformationRegister,
};

pub(super) struct Dependencies {
    uses: Vec<(String, Vec<String>)>,
    dependants: Vec<(String, Vec<String>)>,
}

fn direct_refs(pattern: &Brace, declared: &BTreeMap<Uuid, &str>) -> Result<Vec<String>> {
    let items = pattern
        .as_list()
        .context("type-use owner has no complete pattern")?;
    let Some((header, items)) = items.split_first() else {
        anyhow::bail!("type-use owner pattern is empty");
    };
    ensure!(
        header.as_str() == Some("Pattern"),
        "type-use owner pattern header differs"
    );
    let mut seen = BTreeSet::new();
    let mut refs = Vec::new();
    for item in items {
        if let Some(fields) = item.as_list()
            && fields.first().and_then(Brace::as_str) == Some("#")
        {
            let [_, value] = fields else {
                anyhow::bail!("unrepresented stored type reference field");
            };
            let id = value
                .as_atom()
                .context("stored type reference identity is not an atom")?;
            let identity = Uuid::parse_str(id).context("invalid stored type reference identity")?;
            let Some(canonical) = declared.get(&identity) else {
                continue;
            };
            ensure!(
                seen.insert(identity),
                "duplicate defined type reference in a stored pattern"
            );
            refs.try_reserve(1)?;
            refs.push((*canonical).to_owned());
        }
    }
    Ok(refs)
}

impl Dependencies {
    /// The measured native traversal is Catalog then Document in complete
    /// root collection order. Attribute, section and enclosing owner uses
    /// retain repeated occurrences across distinct members.
    pub(super) fn build(
        created: &[Created],
        constants: &[Constant],
        generated: &[Generated],
        registers: &[InformationRegister],
        accumulations: &[AccumulationRegister],
        plain_owners: &[super::nonpersistent::Owner],
        business_task: &[super::business_task::Owner],
    ) -> Result<Self> {
        let mut uses = Vec::<(String, Vec<String>)>::new();
        let mut dependants = Vec::<(String, Vec<String>)>::new();
        let mut declared = BTreeMap::new();
        for id in generated.iter().filter_map(Generated::defined_type_id) {
            ensure!(
                declared.insert(Uuid::parse_str(id)?, id).is_none(),
                "duplicate declared type identity"
            );
        }
        if declared.is_empty() {
            return Ok(Self { uses, dependants });
        }
        let mut use_positions = BTreeMap::<String, usize>::new();
        let mut reverse_positions = BTreeMap::<String, usize>::new();
        let mut add_use = |owners: &[&str], referenced: Vec<String>| -> Result<()> {
            if referenced.is_empty() {
                return Ok(());
            }
            for owner in owners {
                for id in &referenced {
                    let position = if let Some(pos) = reverse_positions.get(id) {
                        *pos
                    } else {
                        let pos = dependants.len();
                        dependants.try_reserve(1)?;
                        dependants.push((id.clone(), Vec::new()));
                        reverse_positions.insert(id.clone(), pos);
                        pos
                    };
                    dependants[position].1.try_reserve(1)?;
                    dependants[position].1.push((*owner).to_owned());
                }
                let position = if let Some(pos) = use_positions.get(*owner) {
                    *pos
                } else {
                    let pos = uses.len();
                    uses.try_reserve(1)?;
                    uses.push(((*owner).to_owned(), Vec::new()));
                    use_positions.insert((*owner).to_owned(), pos);
                    pos
                };
                uses[position].1.try_reserve(referenced.len())?;
                uses[position].1.extend(referenced.iter().cloned());
            }
            Ok(())
        };
        // Independent native dual-profile mixed controls put singleton
        // consumers first, then C/D members, then information registers.
        for constant in constants {
            add_use(
                &[&constant.uuid],
                direct_refs(constant.type_pattern(), &declared)?,
            )?;
        }
        let mut add_members =
            |owner: &str, members: &crate::restructure::caches::members::Members| -> Result<()> {
                for attribute in &members.attributes {
                    add_use(
                        &[&attribute.uuid, owner],
                        direct_refs(&attribute.pattern, &declared)?,
                    )?;
                }
                for section in &members.sections {
                    for attribute in &section.attributes {
                        add_use(
                            &[&attribute.uuid, &section.uuid, owner],
                            direct_refs(&attribute.pattern, &declared)?,
                        )?;
                    }
                }
                Ok(())
            };
        for item in created {
            add_members(&item.uuid, &item.members)?;
        }
        for owner in plain_owners {
            if let Some(members) = &owner.members {
                add_members(&owner.facts.uuid, members)?;
            }
        }
        for owner in business_task {
            if let Some(members) = &owner.members {
                add_members(&owner.facts.uuid, members)?;
            }
        }
        // Registers differ from C/D enclosing usage: visit each member,
        // then the owner once for each distinct declared alias identity.
        for register in registers {
            let mut owner_refs = Vec::new();
            let mut seen = BTreeSet::new();
            for member in &register.members {
                let refs = direct_refs(&member.pattern, &declared)?;
                for id in &refs {
                    if seen.insert(id.clone()) {
                        owner_refs.push(id.clone());
                    }
                }
                add_use(&[&member.header.uuid], refs)?;
            }
            add_use(&[&register.header.uuid], owner_refs)?;
        }
        for register in accumulations {
            for member in &register.members {
                ensure!(
                    direct_refs(&member.pattern, &declared)?.is_empty(),
                    "accumulation register defined-type dependency has no measured service contract"
                );
            }
        }
        // A declared-type property has just the member UUID, unlike a registry
        // record. Even one typed occurrence would attach it to both owners.
        let mut processor_attributes = BTreeSet::new();
        for members in plain_owners
            .iter()
            .filter_map(|owner| owner.members.as_ref())
        {
            for attribute in &members.attributes {
                ensure!(
                    processor_attributes.insert(&attribute.uuid)
                        || !use_positions.contains_key(&attribute.uuid),
                    "ambiguous processor attribute type dependency"
                );
            }
        }
        Ok(Self { uses, dependants })
    }

    /// The normal owner properties already occupy their native insertion
    /// slots. Then native inserts reverse keys in the dependency map's
    /// hash order, the nil global summary, and use owners in map order.
    pub(super) fn append(&self, insertion: &mut Vec<Entry>, mut global: Entry) -> Result<()> {
        ensure!(
            global.key == NIL_UUID,
            "missing initial global property owner"
        );
        if self.uses.is_empty() {
            insertion.push(global);
            return Ok(());
        }
        let mut occupied = insertion
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.key.clone(), index))
            .collect::<BTreeMap<_, _>>();
        ensure!(
            occupied.len() == insertion.len(),
            "duplicate initial property entry"
        );
        ensure!(
            !occupied.contains_key(&global.key),
            "duplicate initial global property owner"
        );
        let dependant_by_key = self
            .dependants
            .iter()
            .map(|(id, subjects)| (id.as_str(), subjects))
            .collect::<BTreeMap<_, _>>();
        let dependant_order = iteration_order(self.dependants.iter().map(|(id, _)| id.as_str()))?;
        insertion.try_reserve(dependant_order.len())?;
        for id in &dependant_order {
            ensure!(
                occupied.insert((*id).to_owned(), insertion.len()).is_none(),
                "type property key aliases an owner"
            );
            insertion.push(Entry {
                key: (*id).to_owned(),
                props: vec![(
                    TYPE_DEPENDANTS_PROPERTY.into(),
                    reference_list_property(dependant_by_key[id].iter().map(String::as_str))?,
                )],
            });
        }
        let [(dependants_id, dependants), (uses_id, uses)] = global.props.as_mut_slice() else {
            anyhow::bail!("unrepresented global type property inventory");
        };
        ensure!(
            dependants_id == TYPE_DEPENDANTS_PROPERTY && uses_id == TYPE_DEPENDENCIES_PROPERTY,
            "initial global type property order differs"
        );
        let use_order = iteration_order(self.uses.iter().map(|(id, _)| id.as_str()))?;
        let use_by_key = self
            .uses
            .iter()
            .map(|(id, types)| (id.as_str(), types))
            .collect::<BTreeMap<_, _>>();
        *dependants = reference_list_property(dependant_order.into_iter())?;
        *uses = reference_list_property(use_order.iter().copied())?;
        occupied.insert(global.key.clone(), insertion.len());
        insertion.try_reserve(
            use_order
                .len()
                .checked_add(1)
                .context("dependency key count overflow")?,
        )?;
        insertion.push(global);
        for id in use_order {
            let value = (
                TYPE_DEPENDENCIES_PROPERTY.into(),
                reference_list_property(use_by_key[id].iter().map(String::as_str))?,
            );
            if let Some(index) = occupied.get(id) {
                let existing = insertion
                    .get_mut(*index)
                    .context("missing existing type dependency owner")?;
                ensure!(
                    existing
                        .props
                        .iter()
                        .all(|(key, _)| key != TYPE_DEPENDENCIES_PROPERTY),
                    "duplicate type dependency property"
                );
                existing.props.try_reserve(1)?;
                existing.props.push(value);
            } else {
                occupied.insert(id.to_owned(), insertion.len());
                insertion.push(Entry {
                    key: id.to_owned(),
                    props: vec![value],
                });
            }
        }
        Ok(())
    }
}

/// Task process links and declared-type dependencies store the same HelpProps
/// list. Preserve UUID spelling and traversal order, including repeated uses.
pub(super) fn reference_list_property<'a>(
    identities: impl Iterator<Item = &'a str>,
) -> Result<Brace> {
    let mut values = vec![Brace::num(0), Brace::num(0)];
    for id in identities {
        values.try_reserve(1)?;
        values.push(Brace::List(vec![
            Brace::str("#"),
            Brace::atom(METADATA_REF),
            Brace::List(vec![Brace::num(1), Brace::atom(id)]),
        ]));
    }
    values[1] = Brace::atom(values.len() - 2);
    Ok(Brace::List(vec![
        Brace::str("#"),
        Brace::atom(TYPE_PATTERN_CLASS),
        Brace::List(values),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::types::METADATA_OBJECT_REF_TYPE;
    use ibcmd_restructure::brace::parse_row_strict;

    #[test]
    fn help_reference_lists_keep_order_repeats_and_uuid_spelling() -> Result<()> {
        let first = "FFaa0000-0000-4000-8000-000000000001";
        let second = "11000000-0000-4000-8000-000000000002";
        let reference = |id: &str| format!(r##"{{"#",{METADATA_OBJECT_REF_TYPE},{{1,{id}}}}}"##);
        let expected = format!(
            r##"{{"#",{TYPE_PATTERN_CLASS},{{0,3,{0},{1},{0}}}}}"##,
            reference(first),
            reference(second)
        );
        assert_eq!(
            reference_list_property([first, second, first].into_iter())?,
            parse_row_strict(expected.as_bytes())?
        );
        Ok(())
    }
}
