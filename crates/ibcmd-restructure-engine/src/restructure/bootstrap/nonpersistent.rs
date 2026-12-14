//! Initial Report/DataProcessor owners have generated types but no relations.
//! Only complete descriptors with verified owned forms can enter this phase.
use crate::restructure::caches::{
    facts::ObjectFacts,
    help_props::{self, HelpProps},
    order::iteration_order,
    root::{Collection, class_of_kind, kind_of_class},
    synonyms::Synonyms,
    type_index::{Entry, Section, TypeSlot},
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::export::ObjectNames;
use ibcmd_metadata_model::metadata_model::types::builtin_type_qname;
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    service_cache::{DATA_PROCESSOR_KIND, REPORT_KIND, TYPE_SET_ORDER},
};
use std::collections::{BTreeMap, BTreeSet};

const KINDS: [&str; 2] = [REPORT_KIND, DATA_PROCESSOR_KIND];

pub(super) fn admitted(kind: &str) -> bool {
    KINDS.contains(&kind)
}

pub(super) struct Owner {
    pub facts: ObjectFacts,
    slots: Vec<TypeSlot>,
}

pub(super) fn decode(
    kind: &str,
    tree: &Brace,
    names: ObjectNames,
    forms: &super::owned_forms::InitialOwnedForms,
) -> Result<Owner> {
    let facts = ObjectFacts::parse(kind, tree)?;
    ensure!(
        facts.uuid == names.uuid
            && names.children.is_empty()
            && names.type_definition.is_none()
            && forms.matches_collection(&facts.uuid, tree)?,
        "unrepresented nested report or data processor descriptor"
    );
    for property in [
        "DefaultForm",
        "AuxiliaryForm",
        "DefaultSettingsForm",
        "AuxiliarySettingsForm",
        "DefaultVariantForm",
        "AuxiliaryVariantForm",
        "MainDataCompositionSchema",
        "VariantsStorage",
        "SettingsStorage",
    ] {
        if facts.names().any(|name| name == property) {
            ensure!(
                facts.slot(property)?.as_atom() == Some(NIL_UUID),
                "initial {kind} {property} needs an unrepresented reference"
            );
        }
    }
    ensure!(
        facts.generated.len() == 2 && names.types.len() == 2,
        "unexpected generated owner inventory"
    );
    let mut slots = Vec::new();
    let mut ids = BTreeSet::new();
    for (index, category) in ["Object", "Manager"].into_iter().enumerate() {
        let generated = facts.generated_type(category)?;
        ensure!(
            names.types.iter().any(
                |pair| pair.type_id == generated.type_id && pair.value_id == generated.value_id
            ),
            "generated type pair differs from descriptor inventory"
        );
        for id in [&generated.type_id, &generated.value_id] {
            let uuid = super::wire_uuid(id)?;
            let builtin = builtin_type_qname(&uuid.to_string()).is_some();
            ensure!(
                ids.insert(uuid)
                    && !builtin
                    && TYPE_SET_ORDER.iter().all(|r| !r.eq_ignore_ascii_case(id)),
                "aliased or reserved generated owner identity"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: u32::try_from(index)?,
        });
    }
    Ok(Owner { facts, slots })
}

pub(super) fn append_type_index(
    owners: &[Owner],
    collections: &[Collection],
    sections: &mut Vec<Section>,
) -> Result<()> {
    for kind in KINDS {
        let family: BTreeMap<_, _> = owners
            .iter()
            .filter(|owner| owner.facts.kind == kind)
            .map(|owner| (owner.facts.uuid.as_str(), owner))
            .collect();
        if family.is_empty() {
            continue;
        }
        let class = class_of_kind(kind).context("missing generated owner class")?;
        let collection = collections
            .iter()
            .find(|c| c.class == class)
            .context("missing generated owner collection")?;
        let order = iteration_order(collection.objects.iter().map(String::as_str))?;
        let mut entries = Vec::new();
        entries.try_reserve_exact(order.len())?;
        for id in order {
            let owner = family.get(id).context("missing verified owner")?;
            entries.push(Entry {
                object: id.to_owned(),
                types: owner.slots.clone(),
            });
        }
        ensure!(entries.len() == family.len(), "unused verified owner");
        sections.push(Section {
            class: class.to_owned(),
            entries,
        });
    }
    Ok(())
}

// The property map visits processors before reports, unlike TypeIndex.
pub(super) fn help(owners: &[Owner]) -> Result<Vec<help_props::Entry>> {
    KINDS
        .into_iter()
        .rev()
        .flat_map(|kind| owners.iter().filter(move |owner| owner.facts.kind == kind))
        .map(|owner| HelpProps::nonpersistent_entry(&owner.facts))
        .collect()
}

pub(super) fn presentations(
    owners: &[Owner],
    synonyms: &mut Synonyms,
    collections: &[Collection],
) -> Result<()> {
    for owner in owners {
        for property in ["ExtendedPresentation", "Explanation"] {
            let values = owner.facts.localized(property)?;
            if !values.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &owner.facts.uuid,
                    &values,
                    collections,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}
