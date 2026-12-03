//! First-apply continuation from a physically bound native File preparation.

use anyhow::{Result, ensure};
use ibcmd_restructure::schema::DbSchema;
use ibcmd_restructure::service_cache::configuration_rows as service;

use crate::snapshot::{
    ConfigurationSnapshot,
    file::FileSnapshot,
    repair::{
        Disposition, classify,
        pending_files::{PendingFiles, project_pending_files},
        without_prepublication_clones,
    },
};

pub(super) fn project(raw: FileSnapshot) -> Result<(FileSnapshot, Option<PendingFiles>)> {
    if !raw.configuration.active.iter().any(|row| {
        row.name
            .to_ascii_lowercase()
            .ends_with(service::PREPUBLICATION_SUFFIX)
    }) {
        raw.configuration.validate()?;
        return Ok((raw, None));
    }
    project_from(&raw, &raw.configuration)
}

/// A repair planner may present its own proposed idle schema state while
/// retaining the actual (status=200) physical identity for mutation.
pub(super) fn project_from(
    raw: &FileSnapshot,
    source: &ConfigurationSnapshot,
) -> Result<(FileSnapshot, Option<PendingFiles>)> {
    let settled = matches!(classify(source)?, Disposition::Settled);
    ensure!(
        settled,
        "configuration must be repaired before continuation"
    );
    super::repair::require_first_core_schema(&DbSchema::parse(&source.published_schema)?)?;
    let mut projected = source.clone();
    projected.active = without_prepublication_clones(source)?;
    ensure!(
        projected.active.is_empty()
            && !projected.staged.is_empty()
            && source.active.len() == projected.staged.len(),
        "unclassified prepublication configuration copies"
    );
    let pending = project_pending_files(source, &mut projected)?;
    Ok((raw.project(projected)?, Some(pending)))
}
