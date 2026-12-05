//! Classify persisted recovery state without interpreting the application graph.
//! Backends must prove the physical relation preimages before execution.

use super::*;
use crate::mssql_config_apply::sqlgen::UNFINISHED_NAMES;
use crate::restructure::schema::DbSchema;
use ibcmd_restructure::configuration_service::{
    parse_version_plain, parse_versions_plain as parse_service_versions,
};
use ibcmd_restructure::service_cache::configuration_rows as service;

pub(crate) mod pending_files;
pub(crate) mod pending_seed;

pub(crate) enum Disposition {
    Settled,
    /// The old generation is still authoritative. Only these declared
    /// relations may be rolled back, and only after catalog validation.
    RollbackCreated(DbSchema),
}

fn validate_service_rows(groups: &RowGroups<'_>, table: &str, staged: bool) -> Result<()> {
    if let Some(bytes) = logical_row(groups, service::DELETED) {
        for (_, flag) in ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&bytes)?)? {
            ibcmd_module_blob::DeletedEntryKind::from_wire(flag)
                .with_context(|| format!("{table}: unclassified deletion flag {flag}"))?;
        }
    }
    for name in groups.keys() {
        ensure!(
            !UNFINISHED_NAMES
                .iter()
                .any(|marker| name.eq_ignore_ascii_case(marker)
                    && !(staged && name.eq_ignore_ascii_case(service::DELETED))),
            "{table}: unclassified recovery marker {name}"
        );
    }
    Ok(())
}

/// A physically equal clone includes every part's header, timestamps and
/// payload, not just the selected logical bytes. Return the projected active
/// table without the clones; never change the original snapshot.
pub(crate) fn without_prepublication_clones(
    source: &ConfigurationSnapshot,
) -> Result<Vec<StoredRow>> {
    let active = group_rows("Config", &source.active)?;
    let staged = group_rows("ConfigSave", &source.staged)?;
    let mut names = BTreeSet::new();
    for name in active
        .keys()
        .filter(|name| name.ends_with(service::PREPUBLICATION_SUFFIX))
    {
        let prepared = name.strip_suffix(service::PREPUBLICATION_SUFFIX).unwrap();
        let origin = staged
            .get(prepared)
            .with_context(|| format!("no stage for {name}"))?;
        let cloned = &active[name];
        ensure!(
            cloned.len() == origin.len(),
            "incomplete prepublication copy {name}"
        );
        for (part, copied) in cloned {
            let original = origin
                .get(part)
                .with_context(|| format!("no prepared part {part} for {name}"))?;
            let mut expected = (**original).clone();
            expected.name.push_str(service::PREPUBLICATION_SUFFIX);
            ensure!(
                **copied == expected,
                "prepublication physical copy differs: {name} ({part})"
            );
        }
        names.insert(name.clone());
    }
    if !names.is_empty() {
        ensure!(
            staged.contains_key(service::VERSIONS),
            "prepublication copies have no prepared versions"
        );
    }
    Ok(source
        .active
        .iter()
        .filter(|row| !names.contains(&row.name.to_lowercase()))
        .cloned()
        .collect())
}

pub(crate) fn classify(source: &ConfigurationSnapshot) -> Result<Disposition> {
    // Also validates all four houses' physical part census and sizes.
    source.fingerprint()?;
    let active_without_clones = without_prepublication_clones(source)?;
    let active = group_rows("Config", &active_without_clones)?;
    let stage = group_rows("ConfigSave", &source.staged)?;
    let params = group_rows("Params", &source.params)?;
    validate_service_rows(&active, "Config", false)?;
    validate_service_rows(&stage, "ConfigSave", true)?;
    ensure!(
        !stage
            .keys()
            .any(|name| name.ends_with(service::PREPUBLICATION_SUFFIX)),
        "unclassified ConfigSave alias"
    );
    let config_marker = logical_row(&active, "dynamicallyupdated");
    let params_marker = logical_row(&params, "dynamicallyupdated");
    parse_dynamic_history(config_marker.as_deref(), params_marker.as_deref())?;
    if source
        .schema_storage
        .iter()
        .all(|row| row.status == storage::STATUS_IDLE)
    {
        source.validate_schema()?;
        return Ok(Disposition::Settled);
    }

    let [main] = source.schema_storage.as_slice() else {
        bail!("unclassified non-main schema recovery state");
    };
    ensure!(
        main.id == 0 && main.status == storage::STATUS_CREATED,
        "unclassified recovery status {} (schema {})",
        main.status,
        main.id
    );
    ensure!(
        main.current_schema == source.published_schema
            && main.new_generation_dropped == storage::EMPTY_GENERATION,
        "old schema generation already differs or has dropped relations"
    );
    ensure!(
        active.is_empty() && !stage.is_empty() && source.active.len() == source.staged.len(),
        "created-generation recovery is not a first complete preparation"
    );
    ensure!(
        config_marker.is_none() && params_marker.is_none(),
        "first publication carries dynamic history"
    );
    let versions = logical_row(&stage, service::VERSIONS).context("missing prepared versions")?;
    let versions = parse_service_versions(&inflate_complete_row(&versions)?)?;
    let names = stage
        .keys()
        .filter(|name| name.as_str() != service::DELETED)
        .cloned()
        .collect();
    versions.validate_initial_inventory(&names)?;
    let version = logical_row(&stage, service::VERSION).context("missing prepared version")?;
    parse_version_plain(&inflate_complete_row(&version)?)?;
    // Validate the selected first preparation and old schema using the same
    // planner admission. It is only a projection of the interrupted image.
    let mut projected = source.clone();
    projected.active = active_without_clones;
    projected.schema_storage[0].status = storage::STATUS_IDLE;
    projected.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    projected.validate()?;
    let pending = storage::parse_new_gen_created(&main.new_generation_created)?;
    ensure!(
        !pending.is_empty(),
        "created-generation recovery has no declared pending tables"
    );
    Ok(Disposition::RollbackCreated(pending))
}
