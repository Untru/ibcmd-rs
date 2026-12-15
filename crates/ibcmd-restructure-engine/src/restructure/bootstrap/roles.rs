//! Bind Role references to declared descriptors and actual inline children.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{Inventory, Layout, Target};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    xml::{Element, MetadataXml},
};

/// Build once from the same closed source inventory used by the descriptor
/// compiler. Child ownership is structural, never guessed by splitting a
/// logical name (stored metadata names may contain dots).
pub(super) fn inventory(
    compiler: &DescriptorContext,
    files: &[(PathBuf, Arc<Vec<u8>>)],
) -> Result<Inventory> {
    let mut inventory = Inventory::default();
    // The closed index permits repeated IDs only for direct attributes of
    // different processors. Neither occurrence is a UUID-only rights target.
    let mut seen = HashSet::new();
    let shared = compiler
        .index
        .children
        .values()
        .map(String::as_str)
        .filter(|id| !seen.insert(*id))
        .collect::<HashSet<_>>();
    for (_, xml) in files {
        let document = MetadataXml::parse(xml)?;
        let object = document.object()?;
        let uuid = object.attr("uuid").context("Role target descriptor UUID")?;
        let name = compiler
            .index
            .objects_by_uuid
            .get(uuid)
            .context("Role target descriptor absent from closed source index")?;
        collect(&mut inventory, compiler, object, name, None, &shared)?;
    }
    Ok(inventory)
}

fn collect(
    inventory: &mut Inventory,
    compiler: &DescriptorContext,
    element: &Element,
    full_name: &str,
    parent: Option<&str>,
    shared: &HashSet<&str>,
) -> Result<()> {
    let uuid = element.attr("uuid").context("Role target UUID")?;
    let properties = element.child("Properties");
    let name = properties
        .and_then(|p| p.child_text("Name"))
        .unwrap_or_default();
    if parent.is_some() {
        ensure!(
            compiler
                .index
                .children
                .get(full_name)
                .is_some_and(|id| id == uuid),
            "Role inline target differs from closed declared metadata child"
        );
        if shared.contains(uuid) {
            return Ok(());
        }
    }
    inventory.insert(
        uuid,
        Target {
            kind: element.name.clone(),
            name: name.to_owned(),
            full_name: full_name.to_owned(),
            parent: parent.map(str::to_owned),
            chart: properties
                .and_then(|p| p.child_text(Layout::XML_CHART))
                .map(str::to_owned),
            max_dimensions: properties
                .and_then(|p| p.child_text(Layout::XML_MAX_DIMENSIONS))
                .and_then(|value| value.parse().ok()),
        },
    )?;
    if let Some(children) = element.child("ChildObjects") {
        for child in &children.children {
            // Separate descriptors are visited through their own actual
            // source paths; only inline UUID-bearing metadata is nested here.
            if child.attr("uuid").is_none() {
                continue;
            }
            let name = child
                .path(&["Properties", "Name"])
                .map(|name| name.text.as_str())
                .unwrap_or_default();
            let full = format!("{full_name}.{}.{name}", child.name);
            collect(inventory, compiler, child, &full, Some(uuid), shared)?;
        }
    }
    Ok(())
}
