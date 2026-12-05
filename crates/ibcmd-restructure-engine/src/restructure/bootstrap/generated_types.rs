//! Descriptor-only generated types and their initial service-cache entries.
//!
//! The matched native 27/85 cohort changes only the registry, TypeIndex and
//! TypeSets. Ordinary manager roots own one slot, empty external-source
//! roots own three, and each DefinedType contributes its
//! actual declared pattern in native collection order, not a sorted/flattened
//! approximation. Physical relations for empty external and integration
//! services are allocated separately; no new HelpProps row is synthesized.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::export::ObjectNames;
use ibcmd_restructure::{
    brace::Brace,
    schema::{external_data_source_layout, integration_service_layout},
    service_cache::{ALL_REFERENCE_TYPE_SET, TYPE_SET_ORDER},
};
use uuid::Uuid;

use crate::restructure::caches::{
    order::iteration_order,
    root::{Collection, kind_of_class},
    type_index::{Entry, Section, TypeSlot},
    type_sets::TypeSets,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    Defined,
    Ws,
    Settings,
    External,
    Integration,
}

impl Family {
    // Measured standalone native insertion order after physical reference
    // families. In mixed configurations DefinedType collides with Catalog's
    // hash bucket and appears earlier in the serialized iteration order.
    const ORDER: [Self; 5] = [
        Self::Integration,
        Self::Ws,
        Self::Settings,
        Self::Defined,
        Self::External,
    ];

    pub(super) fn of_kind(kind: &str) -> Option<Self> {
        if kind == external_data_source_layout::KIND {
            return Some(Self::External);
        }
        if kind == integration_service_layout::KIND {
            return Some(Self::Integration);
        }
        Some(match kind {
            "DefinedType" => Self::Defined,
            "WSReference" => Self::Ws,
            "SettingsStorage" => Self::Settings,
            _ => return None,
        })
    }

    fn category(self, index: usize) -> Option<&'static str> {
        match self {
            Self::Defined => (index == 0).then_some("DefinedType"),
            Self::Ws | Self::Settings => (index == 0).then_some("Manager"),
            Self::Integration => {
                (index == 0).then_some(integration_service_layout::MANAGER_CATEGORY)
            }
            Self::External => external_data_source_layout::GENERATED_CATEGORIES
                .get(index)
                .map(|category| category.category),
        }
    }
    fn slot_count(self) -> usize {
        if self == Self::External {
            external_data_source_layout::GENERATED_CATEGORIES.len()
        } else {
            1
        }
    }
}

pub(super) struct Generated {
    pub owner: String,
    family: Family,
    pub slot: TypeSlot,
    additional_slots: Vec<TypeSlot>,
    pattern: Option<Vec<Brace>>,
}

impl Generated {
    /// Independent native standalone controls reserve this global name for
    /// DefinedType, SettingsStorage and ExternalDataSource, but not for WSReference alone.
    pub(super) fn needs_constants_name(&self) -> bool {
        matches!(
            self.family,
            Family::Defined | Family::Settings | Family::External
        )
    }
    pub(super) fn needs_external_parameters(&self) -> bool {
        self.family == Family::External
    }
    pub(super) fn defined_pattern(&self) -> Option<&[Brace]> {
        self.pattern.as_deref()
    }
    pub(super) fn slots(&self) -> impl Iterator<Item = &TypeSlot> {
        std::iter::once(&self.slot).chain(&self.additional_slots)
    }
}

/// Consume the schema-owned name index result instead of re-reading numeric
/// descriptor slots. The caller still independently round-trips the complete
/// stored descriptor through the closed source compiler.
pub(super) fn decode(family: Family, names: ObjectNames) -> Result<Generated> {
    ensure!(
        names.children.is_empty()
            || (family == Family::External
                && names
                    .children
                    .iter()
                    .all(|(name, _)| name.starts_with(&format!("{}.Function.", names.full_name)))),
        "generated type owner has unrepresented children"
    );
    ensure!(
        names.types.len() == family.slot_count(),
        "descriptor-only generated owner type count differs"
    );
    let mut all_ids = HashSet::new();
    let mut slots = Vec::new();
    slots.try_reserve_exact(names.types.len())?;
    for (index, generated) in names.types.iter().enumerate() {
        ensure!(
            family.category(index) == Some(generated.category.as_str()),
            "unrepresented generated type category"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid generated identity spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil() && all_ids.insert(id),
                "invalid or aliased generated identity"
            );
            // Every half of every pair is disjoint from reserved native sets.
            ensure!(
                TYPE_SET_ORDER
                    .iter()
                    .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "generated identity aliases a reserved native type set"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: u32::try_from(index)?,
        });
    }
    let pattern = match (family, names.type_definition) {
        (Family::Defined, Some(Brace::List(mut items))) => {
            ensure!(
                items.first().and_then(Brace::as_str) == Some("Pattern"),
                "defined type has no declared pattern"
            );
            items.remove(0);
            ensure!(
                items.iter().all(|item| item.as_list().is_some()),
                "defined type has an invalid pattern member"
            );
            Some(items)
        }
        (Family::Ws | Family::Settings | Family::Integration, None) => None,
        (Family::External, None) => None,
        _ => anyhow::bail!("unrepresented generated type pattern"),
    };
    let mut slots = slots.into_iter();
    Ok(Generated {
        owner: names.uuid,
        family,
        slot: slots
            .next()
            .context("generated owner has no primary type")?,
        additional_slots: slots.collect(),
        pattern,
    })
}

fn insert_patterns(sets: &mut TypeSets, patterns: Vec<(String, Vec<Brace>)>) -> Result<()> {
    if patterns.is_empty() {
        return Ok(());
    }
    let at = sets
        .sets
        .iter()
        .position(|(key, _)| key == ALL_REFERENCE_TYPE_SET)
        .context("initial TypeSets has no all-reference set")?
        + 1;
    let mut keys = HashSet::new();
    let total = sets
        .sets
        .len()
        .checked_add(patterns.len())
        .context("initial type set count is not representable")?;
    keys.try_reserve(total)?;
    for (key, _) in sets.sets.iter().chain(&patterns) {
        ensure!(
            keys.insert(Uuid::parse_str(key)?),
            "initial type set identity is duplicated"
        );
    }
    sets.sets.try_reserve(patterns.len())?;
    sets.sets.splice(at..at, patterns);
    Ok(())
}

pub(super) fn append(
    owners: Vec<Generated>,
    root: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
) -> Result<()> {
    if owners.is_empty() {
        return Ok(());
    }
    let mut by_owner = HashMap::new();
    by_owner.try_reserve(owners.len())?;
    let mut patterns = Vec::new();
    patterns.try_reserve(owners.len())?;
    for owner in owners {
        ensure!(
            by_owner.insert(owner.owner.clone(), owner).is_none(),
            "duplicated generated owner"
        );
    }
    for family in Family::ORDER {
        let mut collections = root.iter().filter(|collection| {
            kind_of_class(&collection.class).and_then(Family::of_kind) == Some(family)
        });
        let Some(collection) = collections.next() else {
            continue;
        };
        ensure!(
            collections.next().is_none(),
            "duplicated generated type root collection"
        );
        let mut entries = HashMap::new();
        entries.try_reserve(collection.objects.len())?;
        for object in &collection.objects {
            let generated = by_owner
                .remove(object)
                .context("root lacks verified generated type owner")?;
            ensure!(
                generated.family == family,
                "generated descriptor family differs from root collection"
            );
            if let Some(pattern) = generated.pattern {
                patterns.push((generated.slot.type_id.clone(), pattern));
            }
            let mut types = vec![generated.slot];
            types.extend(generated.additional_slots);
            let entry = Entry {
                object: generated.owner,
                types,
            };
            ensure!(
                entries.insert(object.as_str(), entry).is_none(),
                "duplicated generated index entry"
            );
        }
        let order = iteration_order(collection.objects.iter().map(String::as_str))?;
        let mut ordered = Vec::new();
        ordered.try_reserve(order.len())?;
        for object in order {
            ordered.push(
                entries
                    .remove(object)
                    .context("missing generated index entry")?,
            );
        }
        ensure!(
            entries.is_empty()
                && !sections
                    .iter()
                    .any(|section| section.class == collection.class),
            "duplicated generated index section"
        );
        sections.try_reserve(1)?;
        sections.push(Section {
            class: collection.class.clone(),
            entries: ordered,
        });
    }
    ensure!(by_owner.is_empty(), "unused generated type owner");
    insert_patterns(sets, patterns)
}
