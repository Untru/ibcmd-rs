//! Additive table and cache planning for a new Boolean constant or information register.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::extension::TableChange;

use crate::metadata_model::brace::{Brace, parse_row};
use crate::restructure::caches::plan::CacheRow;
use crate::restructure::caches::root::{class_of, collections, flat_order};
use crate::restructure::common::CommonAttribute;
use crate::restructure::create;
use crate::restructure::entry::{
    boolean_constant_entry, independent_register_change_entry, independent_register_entry,
};
use crate::restructure::extensions::{self, ChangedObject};
use crate::restructure::names::DbNames;
use crate::restructure::plan::{Inputs, configuration_uuid, row_bytes};
use crate::restructure::storage_caches::{self, Created};
use crate::restructure::storage_descriptor::{Descriptor, FUNCTIONAL_OPTION, Storage};
use crate::text::is_uuid_text;

pub struct Request<'a> {
    pub uuid: &'a str,
    pub kind: &'a str,
    pub name: &'a str,
}

const SUBSYSTEM: &str = "37f2fa9a-b276-11d4-9435-004095e12fc7";

pub struct Additions {
    pub changes: Vec<TableChange>,
    pub caches: Vec<CacheRow>,
    pub descriptions: Vec<String>,
}

/// The option itself has no table. The semantic inventory ignores it as
/// storage-independent, so match the addition against both configuration roots.
pub fn associated_options(
    inputs: &Inputs,
    constants: &BTreeSet<&str>,
) -> Result<Vec<(String, String)>> {
    if constants.is_empty() {
        return Ok(Vec::new());
    }
    let key = configuration_uuid(&inputs.root_row)?;
    let active = inputs
        .staged
        .old_descriptors
        .get(&key)
        .context("active configuration missing")?;
    let staged = inputs
        .staged
        .new_descriptors
        .get(&key)
        .context("staged configuration missing")?;
    let before = collections(&parse_row(&row_bytes(active))?);
    let after = collections(&parse_row(&row_bytes(staged))?);
    let known = class_of(&before);
    let mut options = Vec::new();
    for id in after
        .iter()
        .filter(|group| group.class == FUNCTIONAL_OPTION)
        .flat_map(|group| &group.objects)
    {
        if known.contains_key(id.as_str()) {
            continue;
        }
        let staged = inputs
            .staged
            .new_descriptors
            .get(id)
            .context("listed functional option is missing")?;
        let option = Descriptor::parse("FunctionalOption", &parse_row(&row_bytes(staged))?)?;
        if matches!(&option.storage, Storage::FunctionalOption { location }
            if option.uuid == *id && constants.contains(location.as_str()))
        {
            options.push((option.uuid, option.name));
        }
    }
    Ok(options)
}

fn reject_subsystem_references(
    inputs: &Inputs,
    staged: &[crate::restructure::caches::root::Collection],
    option: &str,
) -> Result<()> {
    // A new standalone option needs a registry entry only. Subsystem
    // membership would also require rebuilding its separate content cache.
    let mut subsystems = staged
        .iter()
        .filter(|group| group.class == SUBSYSTEM)
        .flat_map(|group| group.objects.iter().cloned())
        .collect::<Vec<_>>();
    let mut checked = BTreeSet::new();
    while let Some(id) = subsystems.pop() {
        if !checked.insert(id.clone()) {
            continue;
        }
        let Some(bytes) = inputs.staged.new_descriptors.get(&id) else {
            continue;
        };
        let contents = row_bytes(bytes);
        let text = std::str::from_utf8(&contents)?;
        ensure!(
            !text.to_ascii_lowercase().contains(option),
            "the option is scoped to a subsystem"
        );
        let tree = parse_row(&contents)?;
        subsystems.extend(
            collections(&tree)
                .into_iter()
                .filter(|group| group.class == SUBSYSTEM)
                .flat_map(|group| group.objects),
        );
    }
    Ok(())
}

pub fn plan(
    inputs: &Inputs,
    requests: &[Request<'_>],
    new_exchange_members: &BTreeSet<String>,
    names: &mut DbNames,
    number: &mut u64,
) -> Result<Additions> {
    let configuration = configuration_uuid(&inputs.root_row)?;
    let context = create::context(inputs)?;
    let active_root = inputs
        .staged
        .old_descriptors
        .get(&configuration)
        .context("the active configuration descriptor is unavailable")?;
    let active = collections(&parse_row(&row_bytes(active_root))?);
    let staged = collections(&context.configuration);
    let previous = class_of(&active);
    let order = flat_order(&staged)
        .into_iter()
        .enumerate()
        .map(|(position, (_, id))| (id, position))
        .collect::<BTreeMap<_, _>>();
    let staged_kinds = class_of(&staged);
    for attribute in &context.common.attributes {
        let original = inputs
            .objects
            .get(&attribute.uuid)
            .or_else(|| inputs.staged.old_descriptors.get(&attribute.uuid))
            .context("the active common attribute descriptor is unavailable")?;
        let parsed = CommonAttribute::parse(&parse_row(&row_bytes(original))?)?;
        ensure!(
            &parsed == attribute,
            "a common attribute changed its storage or applicability"
        );
    }
    let mut descriptors = Vec::with_capacity(requests.len());
    let mut unique = BTreeSet::new();
    for request in requests {
        let uuid = request.uuid;
        ensure!(
            is_uuid_text(uuid)
                && unique.insert(uuid)
                && !previous.contains_key(uuid)
                && !inputs.staged.old_files.contains(uuid),
            "new storage metadata must have a fresh identity"
        );
        ensure!(
            !inputs.staged.new_files.iter().any(|entry| {
                entry
                    .get(..uuid.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(uuid))
                    && entry.as_bytes().get(uuid.len()) == Some(&b'.')
            }),
            "the new storage object has a module, help or another auxiliary record"
        );
        let staged = inputs
            .staged
            .new_descriptors
            .get(uuid)
            .context("new storage descriptor missing")?;
        let descriptor = Descriptor::parse(request.kind, &parse_row(&row_bytes(staged))?)?;
        ensure!(
            descriptor.uuid == uuid
                && descriptor.name == request.name
                && staged_kinds.get(uuid).copied() == Some(descriptor.storage.class()),
            "the root, semantic check and descriptor describe different new storage"
        );
        descriptors.push(descriptor);
    }
    descriptors.sort_by_key(|object| order[object.uuid.as_str()]);
    let mut changes = Vec::new();
    let mut descriptions = Vec::new();
    let mut created = Vec::new();
    let constants = descriptors
        .iter()
        .filter(|object| matches!(&object.storage, Storage::BooleanConstant))
        .map(|object| object.uuid.as_str())
        .collect::<BTreeSet<_>>();
    for object in &descriptors {
        if let Storage::FunctionalOption { location } = &object.storage {
            ensure!(
                constants.contains(location.as_str()),
                "the option must refer to a newly created Boolean constant"
            );
            reject_subsystem_references(inputs, &staged, &object.uuid)?;
            extensions::check(
                &inputs.extensions,
                &[ChangedObject {
                    uuid: &object.uuid,
                    kind: "FunctionalOption",
                    name: &object.name,
                    table: "",
                }],
            )?;
            created.push(Created {
                descriptor: object,
                table_number: None,
            });
            descriptions.push(format!("created FunctionalOption.{}", object.name));
            continue;
        }
        let (kind, table_number, entries) =
            build_object(object, new_exchange_members, names, number, &context)?;
        let table = format!("{kind}{table_number}");
        extensions::check(
            &inputs.extensions,
            &[ChangedObject {
                uuid: &object.uuid,
                kind: object.storage.kind(),
                name: &object.name,
                table: &table,
            }],
        )?;
        changes.extend(entries.into_iter().map(|after| TableChange {
            before: None,
            after,
        }));
        created.push(Created {
            descriptor: object,
            table_number: Some(table_number),
        });
        descriptions.push(format!(
            "created {}.{} ({kind}{table_number})",
            object.storage.kind(),
            object.name
        ));
    }
    let load = |cache: &str| {
        inputs
            .cache_rows
            .iter()
            .find(|(name, _)| name == cache)
            .map(|(_, stored)| row_bytes(stored))
    };
    let caches = storage_caches::add(&context.configuration, &created, &load)?;
    Ok(Additions {
        changes,
        caches,
        descriptions,
    })
}

fn build_object(
    object: &Descriptor,
    new_exchange_members: &BTreeSet<String>,
    names: &mut DbNames,
    number: &mut u64,
    context: &create::Context,
) -> Result<(&'static str, u64, Vec<Brace>)> {
    let uuid = &object.uuid;
    let kind = match &object.storage {
        Storage::BooleanConstant => "Const",
        Storage::Register { .. } => "InfoRg",
        Storage::FunctionalOption { .. } => anyhow::bail!("a functional option has no table"),
    };
    let table_number = allocate_new(names, number, uuid, kind)?;
    match &object.storage {
        Storage::FunctionalOption { .. } => unreachable!("the option has no table"),
        Storage::BooleanConstant => {
            ensure!(
                !new_exchange_members.contains(uuid),
                "constant change registration is not modeled"
            );
            allocate(names, number, uuid, "Fld")?;
            let entry = boolean_constant_entry(uuid, names, &context.common)?;
            Ok((kind, table_number, vec![entry]))
        }
        Storage::Register {
            members,
            filter_dimensions,
        } => {
            for member in members
                .dimensions
                .iter()
                .chain(&members.resources)
                .chain(&members.attributes)
            {
                allocate_new(names, number, &member.uuid, "Fld")?;
            }
            for member in &members.resources {
                if member.indexing == Some(1) {
                    allocate(names, number, &member.uuid, "ByResource")?;
                }
            }
            let entry =
                independent_register_entry(uuid, members, names, &context.refs, &context.common)?;
            let mut entries = vec![entry];
            if new_exchange_members.contains(uuid) {
                allocate(names, number, uuid, "InfoRgChngR")?;
                entries.push(independent_register_change_entry(
                    uuid,
                    filter_dimensions,
                    names,
                    &context.refs,
                    &context.common,
                )?);
            }
            Ok((kind, table_number, entries))
        }
    }
}

fn allocate_new(names: &mut DbNames, number: &mut u64, uuid: &str, kind: &str) -> Result<u64> {
    ensure!(
        is_uuid_text(uuid) && names.entries_of(uuid).next().is_none(),
        "metadata identity is already in DBNames or invalid"
    );
    allocate(names, number, uuid, kind)
}

fn allocate(names: &mut DbNames, number: &mut u64, uuid: &str, kind: &str) -> Result<u64> {
    ensure!(
        names.number_of(uuid, kind).is_none(),
        "DBNames already contains {kind} for the new metadata"
    );
    let slot = *number;
    *number = number.checked_add(1).context("DBNames counter overflow")?;
    names.append(uuid, kind, slot)?;
    Ok(slot)
}
