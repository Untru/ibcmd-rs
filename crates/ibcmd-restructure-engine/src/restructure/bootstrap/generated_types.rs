//! Single-slot generated owners. Only DefinedType declares a type pattern.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{export::ObjectNames, types::builtin_type_qname};
use ibcmd_restructure::{
    brace::Brace,
    schema::service_relations::INTEGRATION_SERVICE_KIND,
    service_cache::{
        ALL_REFERENCE_TYPE_SET, DEFINED_TYPE_KIND, MANAGER_CATEGORY, SETTINGS_STORAGE_KIND,
        TYPE_SET_ORDER, WS_REFERENCE_KIND,
    },
};
use uuid::Uuid;

use crate::restructure::{
    caches::{
        order::iteration_order,
        root::{Collection, kind_of_class},
        type_index::{Entry, Section, TypeSlot},
        type_sets::TypeSets,
    },
    entry::{RefTables, pattern_types},
};

// The measured insertion order precedes the final TypeIndex hash traversal.
const ORDER: &[&str] = &[
    INTEGRATION_SERVICE_KIND,
    WS_REFERENCE_KIND,
    SETTINGS_STORAGE_KIND,
    DEFINED_TYPE_KIND,
];

pub(super) struct Generated {
    kind: &'static str,
    owner: String,
    slot: TypeSlot,
    pattern: Option<Brace>,
}

impl Generated {
    pub(super) fn admitted(kind: &str) -> bool {
        ORDER.contains(&kind)
    }

    pub(super) fn defined_type_id(&self) -> Option<&str> {
        self.pattern.as_ref().map(|_| self.slot.type_id.as_str())
    }

    pub(super) fn reserves_constants(&self) -> bool {
        matches!(self.kind, SETTINGS_STORAGE_KIND | DEFINED_TYPE_KIND)
    }

    /// Use the schema-backed descriptor index; its source compiler separately
    /// proves the complete AST, immutable context and exact generated UUIDs.
    pub(super) fn decode(kind: &str, names: ObjectNames) -> Result<Self> {
        let kind = ORDER
            .iter()
            .copied()
            .find(|&candidate| candidate == kind)
            .context("unsupported generated owner")?;
        ensure!(
            names.children.is_empty(),
            "generated type owner has unrepresented children"
        );
        let [generated] = names.types.as_slice() else {
            anyhow::bail!("{kind} must declare exactly one generated pair");
        };
        if kind == DEFINED_TYPE_KIND {
            ensure!(
                generated.category == DEFINED_TYPE_KIND && generated.name == names.full_name,
                "unrepresented generated type category or name"
            );
            let items = names
                .type_definition
                .as_ref()
                .context("DefinedType has no declared pattern")?
                .as_list()
                .context("DefinedType pattern is not a list")?;
            ensure!(
                items.first().and_then(Brace::as_str) == Some("Pattern")
                    && items.len() > 1
                    && items[1..].iter().all(|item| item.as_list().is_some()),
                "DefinedType has an invalid or empty declared pattern"
            );
        } else {
            let (_, name) = names
                .full_name
                .split_once('.')
                .context("unqualified manager owner")?;
            ensure!(
                generated.category == MANAGER_CATEGORY
                    && generated.name == format!("{kind}{MANAGER_CATEGORY}.{name}")
                    && names.type_definition.is_none(),
                "invalid generated manager declaration"
            );
        }
        let type_uuid = super::wire_uuid(&generated.type_id)?;
        let value_uuid = super::wire_uuid(&generated.value_id)?;
        ensure!(type_uuid != value_uuid, "aliased generated identity");
        for id in [type_uuid, value_uuid] {
            let builtin = builtin_type_qname(&id.to_string()).is_some();
            ensure!(
                !TYPE_SET_ORDER
                    .iter()
                    .any(|key| Uuid::parse_str(key).is_ok_and(|reserved| reserved == id))
                    && !builtin,
                "generated identity aliases a reserved platform type-set or builtin identity"
            );
        }
        Ok(Self {
            kind,
            owner: names.uuid,
            slot: TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: 0,
            },
            pattern: names.type_definition,
        })
    }

    /// Definitions, unlike consumers, have the direct native initial domain.
    /// Use the existing field type lowerer against reference tables only: no
    /// alias definitions are installed yet. This validates even unconsumed
    /// patterns and rejects unresolved or nested defined-type references.
    pub(super) fn validate_direct_domain(&self, reference_tables: &RefTables) -> Result<()> {
        if let Some(pattern) = &self.pattern {
            pattern_types(pattern, reference_tables).with_context(|| {
                format!("unrepresented initial DefinedType domain of {}", self.owner)
            })?;
        }
        Ok(())
    }
}

/// DefinedType section insertion follows the physical reference families.
/// TypeIndex entries use the platform map iteration order; TypeSets uses
/// the root's native owner order, not the TypeIndex hash order.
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
            "duplicate generated owner"
        );
    }
    for &kind in ORDER {
        let mut collections = root
            .iter()
            .filter(|c| kind_of_class(&c.class) == Some(kind));
        let Some(collection) = collections.next() else {
            continue;
        };
        ensure!(
            collections.next().is_none(),
            "duplicated generated root collection"
        );
        let mut entries = HashMap::new();
        entries.try_reserve(collection.objects.len())?;
        for object in &collection.objects {
            let generated = by_owner
                .remove(object)
                .context("root lacks verified generated owner")?;
            ensure!(generated.kind == kind, "generated owner family differs");
            if let Some(pattern) = generated.pattern {
                let Brace::List(mut items) = pattern else {
                    anyhow::bail!("missing verified type pattern")
                };
                items.remove(0);
                patterns.push((generated.slot.type_id.clone(), items));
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
        for id in order {
            ordered.push(
                entries
                    .remove(id)
                    .context("missing generated index entry")?,
            );
        }
        ensure!(
            entries.is_empty() && !sections.iter().any(|s| s.class == collection.class),
            "duplicated generated index section"
        );
        sections.try_reserve(1)?;
        sections.push(Section {
            class: collection.class.clone(),
            entries: ordered,
        });
    }
    ensure!(by_owner.is_empty(), "unused verified generated owner");
    if patterns.is_empty() {
        return Ok(());
    }

    let at = sets
        .sets
        .iter()
        .position(|(key, _)| key == ALL_REFERENCE_TYPE_SET)
        .context("initial TypeSets has no all-reference set")?
        + 1;
    let total = sets
        .sets
        .len()
        .checked_add(patterns.len())
        .context("initial type set count overflow")?;
    let mut keys = HashSet::new();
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
