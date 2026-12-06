//! First-publication direct declared-type use and reverse-use service properties.
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::{
    TYPE_DEPENDANTS_PROPERTY, TYPE_DEPENDENCIES_PROPERTY, TYPE_PATTERN_CLASS,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::restructure::caches::{
    facts::{METADATA_REF, ObjectFacts},
    help_props::Entry,
    members::Members,
};

use super::{
    accumulation_registers::AccumulationRegister, constants::Constant, generated_types::Generated,
    information_registers::InformationRegister, nonpersistent::Nonpersistent, sequences::Sequence,
};

/// Maintains the native order of direct uses (descriptor traversal) and of
/// defined identities (first occurrence in those canonical stored patterns).
pub(super) struct Dependencies {
    uses: Vec<(String, Vec<String>)>,
    dependants: Vec<(String, Vec<String>)>,
}

fn direct_refs(items: &[Brace], declared: &BTreeMap<Uuid, &str>) -> Result<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut refs = Vec::new();
    for item in items {
        if let Some([tag, value]) = item.as_list()
            && tag.as_str() == Some("#")
            && let Some(id) = value.as_atom()
        {
            let identity = Uuid::parse_str(id).context("invalid stored type reference identity")?;
            let Some(canonical) = declared.get(&identity) else {
                continue;
            };
            ensure!(
                seen.insert(identity),
                "duplicate defined type reference in a stored pattern"
            );
            refs.push((*canonical).to_owned());
        }
    }
    Ok(refs)
}

/// Direct member occurrences populate both the member and each enclosing
/// owner. Repeated alias uses by distinct members are significant on both
/// the enclosing dependency and the reverse-dependency list.
fn add_member_uses(
    facts: &ObjectFacts,
    members: &Members,
    pattern_refs: &impl Fn(&Brace) -> Result<Vec<String>>,
    add_use: &mut impl FnMut(&str, Vec<String>),
) -> Result<()> {
    for attribute in &members.attributes {
        let refs = pattern_refs(&attribute.pattern)?;
        add_use(&attribute.uuid, refs.clone());
        add_use(&facts.uuid, refs);
    }
    for section in &members.sections {
        for attribute in &section.attributes {
            let refs = pattern_refs(&attribute.pattern)?;
            add_use(&attribute.uuid, refs.clone());
            add_use(&section.uuid, refs.clone());
            add_use(&facts.uuid, refs);
        }
    }
    Ok(())
}

fn pattern_refs(pattern: &Brace, declared: &BTreeMap<Uuid, &str>) -> Result<Vec<String>> {
    let pattern = pattern
        .as_list()
        .context("type-use owner has no complete pattern")?;
    let Some((header, items)) = pattern.split_first() else {
        anyhow::bail!("type-use owner pattern is empty");
    };
    ensure!(
        header.as_str() == Some("Pattern"),
        "type-use owner pattern header differs"
    );
    direct_refs(items, declared)
}

/// The exact ordinary owner property, including repeated uses by distinct
/// members, from the same initial declared-type projection. Retained Form
/// changes cannot alter these member patterns or their declared type IDs.
pub(super) fn member_owner_property(
    facts: &ObjectFacts,
    members: &Members,
    declared: &BTreeMap<Uuid, &str>,
) -> Result<Option<Brace>> {
    let mut refs = Vec::new();
    add_member_uses(
        facts,
        members,
        &|pattern| pattern_refs(pattern, declared),
        &mut |owner, uses| {
            if owner == facts.uuid {
                refs.extend(uses);
            }
        },
    )?;
    Ok((!refs.is_empty()).then(|| property(refs.iter().map(String::as_str))))
}

impl Dependencies {
    pub(super) fn build(
        constants: &[Constant],
        physical_objects: &[(String, ObjectFacts, Members)],
        sequences: &[Sequence],
        nonpersistent: &[Nonpersistent],
        information_registers: &[InformationRegister],
        accumulation_registers: &[AccumulationRegister],
        generated: &[Generated],
    ) -> Result<Self> {
        let declared = generated
            .iter()
            .filter(|owner| owner.defined_pattern().is_some())
            .map(|owner| {
                Ok((
                    Uuid::parse_str(&owner.slot.type_id)?,
                    owner.slot.type_id.as_str(),
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        // Native import refuses a DefinedType whose definition itself
        // names a DefinedType; two-profile nested-alias controls confirm.
        for owner in generated {
            if let Some(pattern) = owner.defined_pattern() {
                ensure!(
                    direct_refs(pattern, &declared)?.is_empty(),
                    "an initial DefinedType cannot contain another DefinedType"
                );
            }
        }
        let mut uses = Vec::<(String, Vec<String>)>::new();
        let mut use_positions = BTreeMap::<String, usize>::new();
        let mut positions = BTreeMap::<String, usize>::new();
        let mut dependants = Vec::<(String, Vec<String>)>::new();
        let pattern_refs = |pattern: &Brace| pattern_refs(pattern, &declared);
        let mut add_use = |owner: &str, referenced: Vec<String>| {
            if referenced.is_empty() {
                return;
            }
            for id in &referenced {
                let index = *positions.entry(id.clone()).or_insert_with(|| {
                    let at = dependants.len();
                    dependants.push((id.clone(), Vec::new()));
                    at
                });
                dependants[index].1.push(owner.to_owned());
            }
            if let Some(index) = use_positions.get(owner) {
                uses[*index].1.extend(referenced);
            } else {
                use_positions.insert(owner.to_owned(), uses.len());
                uses.push((owner.to_owned(), referenced));
            }
        };
        for constant in constants {
            add_use(&constant.uuid, pattern_refs(constant.type_pattern())?);
        }
        // Native dual-profile mixed controls place Catalog and Document
        // members after constants, before sequence, Report/DataProcessor
        // and information-register uses, regardless of the hash buckets.
        for (_, facts, members) in physical_objects {
            add_member_uses(facts, members, &pattern_refs, &mut add_use)?;
        }
        for sequence in sequences {
            let mut owner_refs = Vec::new();
            let mut seen = BTreeSet::new();
            for dimension in &sequence.dimensions {
                let refs = pattern_refs(&dimension.pattern)?;
                for id in &refs {
                    if seen.insert(id.clone()) {
                        owner_refs.push(id.clone());
                    }
                }
                add_use(&dimension.header.uuid, refs);
            }
            add_use(&sequence.header.uuid, owner_refs);
        }
        for owner in nonpersistent {
            add_member_uses(&owner.facts, &owner.members, &pattern_refs, &mut add_use)?;
        }
        for register in information_registers {
            let mut owner_refs = Vec::new();
            let mut seen = BTreeSet::new();
            for member in &register.members {
                let refs = pattern_refs(&member.pattern)?;
                for id in &refs {
                    if seen.insert(id.clone()) {
                        owner_refs.push(id.clone());
                    }
                }
                add_use(&member.header.uuid, refs);
            }
            add_use(&register.header.uuid, owner_refs);
        }
        for register in accumulation_registers {
            for member in &register.members {
                ensure!(
                    pattern_refs(&member.pattern)?.is_empty(),
                    "accumulation register defined-type dependency has no measured service contract"
                );
            }
        }
        Ok(Self { uses, dependants })
    }

    /// Native visits the ordinary property makers, then the referenced
    /// type-set identities, the nil global summary, and the use owners.
    /// The caller hashes the combined insertion sequence exactly once.
    pub(super) fn append(&self, insertion: &mut Vec<Entry>, mut global: Entry) -> Result<()> {
        ensure!(
            global.key == NIL_UUID,
            "missing initial global property owner"
        );
        if self.uses.is_empty() {
            insertion.push(global);
            return Ok(());
        }
        use crate::restructure::caches::order::iteration_order;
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
            occupied.insert(global.key.clone(), usize::MAX).is_none(),
            "duplicate initial global property owner"
        );
        // The platform fills the global properties from the iteration
        // order of its dependency maps, and inserts the new HelpProps keys
        // in that same order. Colliding 27/85 member controls distinguish
        // this from the chronological occurrence order of reverse lists.
        let dependant_by_key = self
            .dependants
            .iter()
            .map(|(id, subjects)| (id.as_str(), subjects))
            .collect::<BTreeMap<_, _>>();
        let dependant_order = iteration_order(self.dependants.iter().map(|(id, _)| id.as_str()))?;
        for id in &dependant_order {
            let subjects = dependant_by_key[id];
            ensure!(
                occupied.insert((*id).to_owned(), insertion.len()).is_none(),
                "type property key aliases an owner"
            );
            insertion.push(Entry {
                key: (*id).to_owned(),
                props: vec![(
                    TYPE_DEPENDANTS_PROPERTY.into(),
                    property(subjects.iter().map(String::as_str)),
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
        *dependants = property(dependant_order.into_iter());
        *uses = property(use_order.iter().copied());
        occupied.insert(global.key.clone(), insertion.len());
        insertion.push(global);
        for id in use_order {
            let types = use_by_key[id];
            let value = (
                TYPE_DEPENDENCIES_PROPERTY.into(),
                property(types.iter().map(String::as_str)),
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
                existing.props.push(value);
                continue;
            }
            occupied.insert(id.to_owned(), insertion.len());
            insertion.push(Entry {
                key: id.to_owned(),
                props: vec![value],
            });
        }
        Ok(())
    }
}

/// Typed native metadata-reference sequence inside a type-pattern value.
fn property<'a>(identities: impl Iterator<Item = &'a str>) -> Brace {
    let identities = identities.collect::<Vec<_>>();
    let mut values = vec![Brace::num(0), Brace::atom(identities.len())];
    values.extend(identities.into_iter().map(|id| {
        Brace::List(vec![
            Brace::str("#"),
            Brace::atom(METADATA_REF),
            Brace::List(vec![Brace::num(1), Brace::atom(id)]),
        ])
    }));
    Brace::List(vec![
        Brace::str("#"),
        Brace::atom(TYPE_PATTERN_CLASS),
        Brace::List(values),
    ])
}

/// The global properties preserve the exact insertion order of the two
/// dependency maps. An existing service projection can consume that order
/// without inferring unrelated type semantics or changing any type values.
pub(super) fn global_property_ids(value: &Brace) -> Result<Vec<String>> {
    let [_, _, body] = value.as_list().context("type property envelope")? else {
        anyhow::bail!("type property envelope differs");
    };
    let [_, _, references @ ..] = body.as_list().context("type property list")? else {
        anyhow::bail!("type property list differs");
    };
    let mut ids = Vec::with_capacity(references.len());
    let mut seen = BTreeSet::new();
    for reference in references {
        let [_, _, identity] = reference.as_list().context("type property reference")? else {
            anyhow::bail!("type property reference differs");
        };
        let [_, id] = identity.as_list().context("type property identity")? else {
            anyhow::bail!("type property identity differs");
        };
        let id = id
            .as_atom()
            .context("type property identity is not an atom")?;
        ensure!(
            Uuid::parse_str(id)?.to_string() == id && seen.insert(id),
            "duplicate or noncanonical global type property key"
        );
        ids.push(id.to_owned());
    }
    ensure!(
        property(ids.iter().map(String::as_str)) == *value,
        "unrepresented global type property encoding"
    );
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::export::{GeneratedTypeName, ObjectNames};
    fn defined(index: u128, pattern: Brace) -> Generated {
        let id = |offset| Uuid::from_u128(index + offset).to_string();
        super::super::generated_types::decode(
            super::super::generated_types::Family::Defined,
            ObjectNames {
                uuid: id(0),
                full_name: format!("DefinedType.Test{index}"),
                types: vec![GeneratedTypeName {
                    name: format!("DefinedType.Test{index}"),
                    category: "DefinedType".into(),
                    type_id: id(1),
                    value_id: id(2),
                }],
                type_definition: Some(Brace::List(vec![Brace::str("Pattern"), pattern])),
                ..Default::default()
            },
        )
        .unwrap()
    }
    #[test]
    fn nested_defined_type_is_refused_like_native_import() {
        let base = defined(0x817a10, Brace::List(vec![Brace::str("B")]));
        let alias = defined(
            0x817a20,
            Brace::List(vec![Brace::str("#"), Brace::atom(&base.slot.type_id)]),
        );
        assert!(Dependencies::build(&[], &[], &[], &[], &[], &[], &[base, alias]).is_err());
    }
    #[test]
    fn type_refs_resolve_uuid_identity_without_aliasing_duplicate_spelling() {
        let key = "451f7b5a-dd97-5bf1-acb6-5cf2b7baa7d2";
        let refs = BTreeMap::from([(Uuid::parse_str(key).unwrap(), key)]);
        let item = |id: &str| Brace::List(vec![Brace::str("#"), Brace::atom(id)]);
        assert_eq!(
            direct_refs(&[item(&key.to_ascii_uppercase())], &refs).unwrap(),
            [key]
        );
        assert!(direct_refs(&[item(key), item(&key.to_ascii_uppercase())], &refs).is_err());
    }
}
