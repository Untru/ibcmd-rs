//! Declared metadata separator names, not tenant values or application rows.
use super::config_dump_info;
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    root::{ConfigurationShape, export as root, validate_service_version_plain},
    simple::export::common_attribute_separator_identity,
};
use ibcmd_restructure::{
    configuration_service::{
        inflate_complete_row, parse_native_database_versions_plain, parse_root_plain,
    },
    service_cache::configuration_rows as service,
};
use std::collections::{BTreeMap, BTreeSet};

fn canonical_uuid(value: &str) -> Result<String> {
    let id = uuid::Uuid::parse_str(value)?;
    ensure!(
        !id.is_nil() && id.to_string() == value,
        "invalid declared metadata identity"
    );
    Ok(id.to_string())
}

fn selected(
    names: &BTreeSet<String>,
    fetch: &mut impl FnMut(&BTreeSet<String>) -> Result<BTreeMap<String, Vec<u8>>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let rows = fetch(names)?;
    ensure!(
        rows.keys().eq(names.iter()),
        "selected metadata payload differs from held inventory"
    );
    Ok(rows)
}

fn descriptor(rows: &BTreeMap<String, Vec<u8>>, name: &str) -> Result<Brace> {
    let bytes = rows
        .get(name)
        .context("missing declared metadata descriptor")?;
    parse_row_strict(&inflate_complete_row(bytes)?)
}

/// `inventory` is the physical, checked, settled active metadata, captured by
/// the shared configuration readers. Fetch only the declared descriptors
/// from that generation; no tenant data, session context or native tool.
pub(super) fn collect_names(
    inventory: &BTreeSet<String>,
    mut fetch: impl FnMut(&BTreeSet<String>) -> Result<BTreeMap<String, Vec<u8>>>,
) -> Result<Vec<String>> {
    if inventory.is_empty() {
        return Ok(Vec::new());
    }
    let service_names = [service::ROOT, service::VERSION, service::VERSIONS]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let rows = selected(&service_names, &mut fetch)?;
    let versions = &rows[service::VERSIONS];
    config_dump_info::read_effective_generation(versions, inventory)?;
    // Native database counters may cover a measured prefix. Parse all physical
    // pairs, not an arbitrary number inferred from the native prefix count.
    parse_native_database_versions_plain(&inflate_complete_row(versions)?)?;
    let version = inflate_complete_row(&rows[service::VERSION])?;
    let id = canonical_uuid(
        &parse_root_plain(&inflate_complete_row(&rows[service::ROOT])?)?.configuration_uuid,
    )?;
    let root_rows = selected(&BTreeSet::from([id.clone()]), &mut fetch)?;
    let configuration = descriptor(&root_rows, &id)?;
    let facts = root::configuration_service_facts(&configuration)?;
    ensure!(
        facts.uuid == id,
        "Configuration descriptor differs from its root identity"
    );
    let profile = if root::stored_shape(&configuration)? == ConfigurationShape::V76 {
        "2.21"
    } else {
        "2.20"
    };
    validate_service_version_plain(&version, facts.compatibility, profile)?;
    let mut seen = BTreeSet::from([id]);
    let mut members = Vec::new();
    for (kind, ids) in facts.children {
        for id in ids {
            crate::cancel::check()?;
            let id = canonical_uuid(&id)?;
            ensure!(
                seen.insert(id.clone()) && inventory.contains(&id),
                "duplicate or absent declared metadata identity"
            );
            if kind == ibcmd_schema::common_attribute::KIND {
                members.try_reserve(1)?;
                members.push(id);
            }
        }
    }
    if members.is_empty() {
        return Ok(Vec::new());
    }
    let rows = selected(&members.iter().cloned().collect(), &mut fetch)?;
    let mut output = Vec::new();
    let mut declared = BTreeSet::new();
    for id in members {
        crate::cancel::check()?;
        let (actual, name, separates) =
            common_attribute_separator_identity(&descriptor(&rows, &id)?)?;
        ensure!(
            canonical_uuid(&actual)? == id,
            "CommonAttribute descriptor differs from its declared identity"
        );
        ensure!(
            !name.is_empty()
                && !name.chars().any(|ch| ch.is_control() || ch.is_whitespace())
                && declared.insert(name.to_lowercase()),
            "invalid or duplicate CommonAttribute name"
        );
        if separates {
            output.try_reserve(1)?;
            output.push(name);
        }
    }
    Ok(output)
}

#[cfg(test)]
pub(super) mod tests;
