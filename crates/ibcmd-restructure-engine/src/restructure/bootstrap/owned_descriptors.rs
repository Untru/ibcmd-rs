//! Complete separately stored descriptor name graph. Naming an owner does
//! not admit its physical tables, registry/service effects, or any assets.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use crate::{metadata_model::brace::parse_row_strict, restructure::plan::row_bytes};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    common::validate_registry_identity,
    export::{ExportContext, names::owned_objects_strict, owned_object_names},
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
};

pub(super) struct OwnedDescriptor {
    pub kind: &'static str,
    pub id: String,
    pub path: PathBuf,
}

fn folder(kind: &str) -> Result<&'static str> {
    ROOT_COLLECTIONS
        .iter()
        .chain(NESTED_COLLECTIONS)
        .find_map(|(folder, candidate)| (*candidate == kind).then_some(*folder))
        .with_context(|| format!("no source collection for {kind}"))
}

/// Walk the declarative owned-collection classes already used by the
/// incremental reference graph. Existing admitted forms and subsystem trees
/// must agree with their earlier service-specific bindings; other children
/// are named only, and still require explicit admission before publication.
pub(super) fn bind(
    children: &[(String, Vec<String>)],
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &mut ExportContext,
    declared: &mut BTreeSet<String>,
) -> Result<Vec<OwnedDescriptor>> {
    let mut seen = BTreeSet::new();
    let mut pending = Vec::new();
    for (kind, ids) in children {
        for id in ids {
            ensure!(
                seen.insert(id.clone()),
                "duplicate top-level descriptor {id}"
            );
            let scoped = context
                .names
                .name(id)
                .context("root descriptor has no scoped name")?
                .to_owned();
            let prefix = format!("{kind}.");
            let short = scoped
                .strip_prefix(&prefix)
                .context("root descriptor name differs from family")?;
            validate_registry_identity(short, &[])?;
            let path = PathBuf::from(folder(kind)?).join(format!("{short}.xml"));
            pending.push((id.clone(), scoped, path));
        }
    }
    let mut result = Vec::new();
    pending.reverse();
    while let Some((owner, scope, owner_path)) = pending.pop() {
        let row = staged
            .get(&owner)
            .context("owner descriptor missing from staged inventory")?;
        let tree = parse_row_strict(&row_bytes(row))?;
        let children = owned_objects_strict(&tree)
            .with_context(|| format!("invalid owned descriptor collection {owner}"))?;
        for (kind, id) in children {
            ensure!(
                seen.insert(id.clone()),
                "owned descriptor {id} has duplicate ownership or a cycle"
            );
            let row = staged
                .get(&id)
                .with_context(|| format!("owner {owner} lists missing {kind} descriptor {id}"))?;
            let tree = parse_row_strict(&row_bytes(row))?;
            let names = owned_object_names(kind, &tree, &scope)?;
            ensure!(
                names.uuid == id,
                "owned descriptor identity differs from declaration"
            );
            let prefix = format!("{scope}.{kind}.");
            let short = names
                .full_name
                .strip_prefix(&prefix)
                .context("owned descriptor name is outside its owner's scope")?;
            validate_registry_identity(short, &[])?;
            let path = owner_path
                .with_extension("")
                .join(folder(kind)?)
                .join(format!("{short}.xml"));
            if !declared.insert(id.clone()) {
                ensure!(
                    context.names.name(&id) == Some(names.full_name.as_str()),
                    "owned descriptor has competing service and reference bindings"
                );
            } else {
                ensure!(
                    context.names.name(&id).is_none(),
                    "owned descriptor aliases an inline metadata identity"
                );
                context.names.add(&names);
            }
            pending.push((id.clone(), names.full_name, path.clone()));
            result.push(OwnedDescriptor { kind, id, path });
        }
    }
    Ok(result)
}
