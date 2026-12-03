//! Descriptor-only generated types and their initial service-cache entries.
//!
//! The matched native 27/85 cohort changes only the registry, TypeIndex and
//! TypeSets. Manager roots own one slot, and each DefinedType contributes its
//! actual declared pattern in native collection order, not a sorted/flattened
//! approximation. No application table or new HelpProps row is synthesized.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::export::ObjectNames;
use ibcmd_restructure::{
    brace::Brace,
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
}

impl Family {
    // Measured standalone native insertion order after physical reference
    // families. In mixed configurations DefinedType collides with Catalog's
    // hash bucket and appears earlier in the serialized iteration order.
    const ORDER: [Self; 3] = [Self::Ws, Self::Settings, Self::Defined];

    pub(super) fn of_kind(kind: &str) -> Option<Self> {
        Some(match kind {
            "DefinedType" => Self::Defined,
            "WSReference" => Self::Ws,
            "SettingsStorage" => Self::Settings,
            _ => return None,
        })
    }

    fn category(self) -> &'static str {
        match self {
            Self::Defined => "DefinedType",
            Self::Ws | Self::Settings => "Manager",
        }
    }
}

pub(super) struct Generated {
    pub owner: String,
    family: Family,
    pub slot: TypeSlot,
    pattern: Option<Vec<Brace>>,
}

impl Generated {
    /// Independent native standalone controls reserve this global name for
    /// DefinedType and SettingsStorage, but not for WSReference alone.
    pub(super) fn needs_constants_name(&self) -> bool {
        matches!(self.family, Family::Defined | Family::Settings)
    }
    pub(super) fn defined_pattern(&self) -> Option<&[Brace]> {
        self.pattern.as_deref()
    }
}

/// Consume the schema-owned name index result instead of re-reading numeric
/// descriptor slots. The caller still independently round-trips the complete
/// stored descriptor through the closed source compiler.
pub(super) fn decode(family: Family, names: ObjectNames) -> Result<Generated> {
    ensure!(
        names.children.is_empty(),
        "generated type owner has unrepresented children"
    );
    let [generated] = names.types.as_slice() else {
        anyhow::bail!("descriptor-only generated owner must declare exactly one type");
    };
    ensure!(
        generated.category == family.category(),
        "unrepresented generated type category"
    );
    let type_id = &generated.type_id;
    let value_id = &generated.value_id;
    ensure!(
        crate::text::is_uuid_text(type_id) && crate::text::is_uuid_text(value_id),
        "invalid generated identity spelling"
    );
    let type_uuid = Uuid::parse_str(type_id)?;
    let value_uuid = Uuid::parse_str(value_id)?;
    ensure!(
        !type_uuid.is_nil() && !value_uuid.is_nil() && type_uuid != value_uuid,
        "invalid or aliased generated identity"
    );
    // Global native TypeSets keys are themselves reserved type identities.
    // Both halves of every generated pair must be disjoint from them, not
    // just the explicit DefinedType pattern keys inserted later.
    ensure!(
        TYPE_SET_ORDER
            .iter()
            .all(|reserved| !reserved.eq_ignore_ascii_case(type_id)
                && !reserved.eq_ignore_ascii_case(value_id)),
        "generated identity aliases a reserved native type set"
    );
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
        (Family::Ws | Family::Settings, None) => None,
        _ => anyhow::bail!("unrepresented generated type pattern"),
    };
    Ok(Generated {
        owner: names.uuid,
        family,
        slot: TypeSlot {
            type_id: type_id.clone(),
            value_id: value_id.clone(),
            index: 0,
        },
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
            let entry = Entry {
                object: generated.owner,
                types: vec![generated.slot],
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
