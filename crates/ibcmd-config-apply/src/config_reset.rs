//! Discard a complete ordinary prepared main configuration, never apply or repair it.

mod mssql;
mod postgres;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::{
        ConfigurationVersions, inflate_complete_row, parse_native_database_versions_plain,
        parse_root_plain, parse_version_plain,
    },
    service_cache::configuration_rows as service,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use crate::{
    mssql_config_apply::sqlgen::UNFINISHED_NAMES,
    snapshot::{self, ConfigurationSnapshot, StoredRow},
};

pub use mssql::reset as mssql;
pub use postgres::reset as postgres;

// The bounded ordinary route does not attempt to interpret dynamic overlays.
const DYNAMIC_MARKER: &str = "dynamicallyupdated";
const DYNAMIC_ALIAS: &str = "_dynupdate_";
const NEW_SUFFIX: &str = ".new";

type Parts<'a> = BTreeMap<u32, &'a StoredRow>;

struct RowSet<'a> {
    rows: BTreeMap<String, Parts<'a>>,
}

impl<'a> RowSet<'a> {
    fn checked(table: &str, rows: &'a [StoredRow], staged: bool) -> Result<Self> {
        let mut result = BTreeMap::<String, Parts<'a>>::new();
        for row in rows {
            crate::cancel::check()?;
            // Match the physical snapshot's normalized part grouping,
            // including non-ASCII spellings (which must not split one row).
            let name = row.name.to_lowercase();
            ensure!(
                !name.is_empty()
                    && !name.contains('\0')
                    && !is_dynamic(&name)
                    && !name.ends_with(NEW_SUFFIX)
                    && !UNFINISHED_NAMES.iter().any(|marker| {
                        name.eq_ignore_ascii_case(marker)
                            && !(staged && marker.eq_ignore_ascii_case(service::DELETED))
                    }),
                "{table} has an unfinished or unclassified ordinary row {}",
                row.name
            );
            let parts = result.entry(name).or_default();
            ensure!(
                parts
                    .values()
                    .next()
                    .is_none_or(|first| first.name == row.name),
                "{table} has ambiguous physical row name {}",
                row.name
            );
            ensure!(
                parts.insert(row.part, row).is_none(),
                "{table} has a duplicate physical row part"
            );
        }
        // The snapshot's fingerprint has already proved lengths, continuity,
        // total DataSize and exact physical identities for every stored part.
        Ok(Self { rows: result })
    }

    fn logical(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(parts) = self.rows.get(name) else {
            return Ok(None);
        };
        let len = usize::try_from(parts.values().next().context("empty row group")?.data_size)?;
        let mut packed = Vec::new();
        packed
            .try_reserve_exact(len)
            .context("cannot allocate configuration service row")?;
        for part in parts.values() {
            for chunk in part.bytes.chunks(8192) {
                crate::cancel::check()?;
                packed.extend_from_slice(chunk);
            }
        }
        ensure!(
            packed.len() == len,
            "configuration service row size changed"
        );
        Ok(Some(packed))
    }

    fn versions(&self) -> Result<ConfigurationVersions> {
        let packed = self
            .logical(service::VERSIONS)?
            .context("incomplete configuration inventory without versions")?;
        // Reset checks the complete effective physical map below, including
        // any measured native uncounted tail. Never discard those pairs.
        parse_native_database_versions_plain(&inflate_complete_row(&packed)?)
    }
}

fn is_dynamic(name: &str) -> bool {
    name == DYNAMIC_MARKER || name.contains(DYNAMIC_ALIAS)
}

fn required_service(name: &str) -> bool {
    [service::ROOT, service::VERSION, service::VERSIONS].contains(&name)
}

/// A map of the complete effective ordinary configuration (not a write plan).
/// Retired active rows, if a stage omits their versions, are not promoted.
fn inventory(
    versions: &ConfigurationVersions,
    active: &RowSet<'_>,
    staged: Option<&RowSet<'_>>,
) -> Result<()> {
    let listed = &versions.entries;
    for name in [service::ROOT, service::VERSION, service::VERSIONS] {
        ensure!(
            active.rows.contains_key(name)
                || staged.is_some_and(|stage| stage.rows.contains_key(name)),
            "incomplete ordinary configuration lacks {name}"
        );
    }
    for name in active.rows.keys() {
        // Active rows are all accounted for by their own ordinary inventory.
        // For the staged map, omitted active objects are retired, not missing.
        if staged.is_none() {
            ensure!(
                required_service(name) || listed.contains_key(name),
                "active configuration has an unclassified physical row {name}"
            );
        }
    }
    if let Some(stage) = staged {
        for name in stage.rows.keys() {
            ensure!(
                required_service(name) || name == service::DELETED || listed.contains_key(name),
                "incomplete prepared configuration has an unlisted row {name}"
            );
        }
    }
    for (name, version) in listed {
        crate::cancel::check()?;
        ensure!(
            active.rows.contains_key(name)
                || staged.is_some_and(|stage|stage.rows.contains_key(name))
                // Native maps may include a nil version for nothing stored.
                || uuid::Uuid::parse_str(version)?.is_nil(),
            "incomplete configuration inventory names no physical row {name}"
        );
    }
    let effective = |name: &str| -> Result<Vec<u8>> {
        match staged
            .map(|stage| stage.logical(name))
            .transpose()?
            .flatten()
        {
            Some(bytes) => Ok(bytes),
            None => active
                .logical(name)?
                .with_context(|| format!("missing configuration service {name}")),
        }
    };
    let root = parse_root_plain(&inflate_complete_row(&effective(service::ROOT)?)?)?;
    parse_version_plain(&inflate_complete_row(&effective(service::VERSION)?)?)?;
    let owner = root.configuration_uuid;
    ensure!(
        listed.contains_key(&owner)
            && (active.rows.contains_key(&owner)
                || staged.is_some_and(|stage| stage.rows.contains_key(&owner))),
        "incomplete ordinary configuration lacks its root descriptor"
    );
    Ok(())
}

/// The removal list is discarded, not interpreted. Validate its complete
/// framing so a truncated/import-interrupted marker is not erased as ordinary.
fn validate_removal_marker(stage: &RowSet<'_>) -> Result<()> {
    let Some(packed) = stage.logical(service::DELETED)? else {
        return Ok(());
    };
    let plain = inflate_complete_row(&packed)?;
    let text = std::str::from_utf8(&plain)?
        .trim_start_matches('\u{feff}')
        .trim();
    let mut fields = text.split(',').map(str::trim);
    let count = fields
        .next()
        .context("empty staged removal marker")?
        .parse::<usize>()?;
    let mut observed = 0usize;
    while let Some(name) = fields.next() {
        crate::cancel::check()?;
        ensure!(
            name.strip_prefix('"')
                .and_then(|name| name.strip_suffix('"'))
                .is_some_and(|name| !name.is_empty()),
            "invalid staged removal marker name"
        );
        ensure!(
            fields
                .next()
                .is_some_and(|flag| flag.parse::<u32>().is_ok()),
            "incomplete staged removal marker pair"
        );
        observed = observed
            .checked_add(1)
            .context("removal marker count overflow")?;
    }
    ensure!(observed == count, "incomplete staged removal marker");
    Ok(())
}

/// Admit only the measured complete ordinary state. All physical row groups,
/// schema generation and both version maps must be coherent. No object bodies
/// or opaque platform state are decoded or rewritten.
pub fn admit(source: &ConfigurationSnapshot) -> Result<usize> {
    admit_ordinary_maps(source)?;
    Ok(source.staged.len())
}

/// The complete ordinary database maps, including native counted-prefix
/// tails. Reset and the existing-module apply's native admission share this
/// physical inventory proof, but apply separately checks generation freshness,
/// actual root/descriptor/version identity and its module-only transition.
pub(crate) fn admit_ordinary_maps(
    source: &ConfigurationSnapshot,
) -> Result<(Option<ConfigurationVersions>, Option<ConfigurationVersions>)> {
    crate::cancel::check()?;
    // Reset can discard a coherent stage without the byte-equality proof
    // needed to publish a reimport under the active generation.
    // The independent admission below validates both native inventories.
    source
        .fingerprint()
        .context("reset refuses incomplete physical configuration preimage")?;
    require_ordinary_stage_context(source)?;
    let active = RowSet::checked("Config", &source.active, false)?;
    let stage = RowSet::checked("ConfigSave", &source.staged, true)?;
    let active_versions = if active.rows.is_empty() {
        None
    } else {
        let versions = active.versions()?;
        inventory(&versions, &active, None)?;
        Some(versions)
    };
    let staged_versions = if stage.rows.is_empty() {
        None
    } else {
        let versions = stage.versions()?;
        validate_removal_marker(&stage)?;
        inventory(&versions, &active, Some(&stage))?;
        Some(versions)
    };
    crate::cancel::check()?;
    Ok((active_versions, staged_versions))
}

/// A complete ordinary ConfigSave replacement must not race an unfinished
/// schema publication or unresolved dynamic configuration generation in
/// Params. This checks existing state only; it does not generate it.
pub fn require_ordinary_stage_context(source: &ConfigurationSnapshot) -> Result<()> {
    source.validate_schema()?;
    require_ordinary_params(source)
}

pub(crate) fn require_ordinary_params(source: &ConfigurationSnapshot) -> Result<()> {
    ensure!(
        !source
            .params
            .iter()
            .any(|row| is_dynamic(&row.name.to_ascii_lowercase())),
        "ordinary stage operation refuses unresolved dynamic configuration service state"
    );
    Ok(())
}

/// Ordinary replacement (CF load) needs the complete physical active roster,
/// not just the logical export of rows visible through an overlay. Reuse the
/// native database counted-prefix parser and its full owner/inventory proof;
/// unfinished and dynamic rows cannot become ordinary planned removals.
pub fn ordinary_active_inventory(rows: &[StoredRow]) -> Result<BTreeSet<String>> {
    snapshot::validate_parts("Config", rows)?;
    let active = RowSet::checked("Config", rows, false)?;
    if !active.rows.is_empty() {
        inventory(&active.versions()?, &active, None)?;
    }
    Ok(active
        .rows
        .values()
        .map(|parts| parts[&0].name.clone())
        .collect())
}

/// Reset one classic stage or one generation reference under the same
/// descriptor, schema and physical snapshot guards.
pub fn file(path: &Path) -> Result<usize> {
    use ibcmd_filedb::Mutation;
    let mut session = ibcmd_filedb::open_for_write(path)?;
    if session.configuration_storage()? == ibcmd_filedb::ConfigStorage::Objects {
        let identity = session.snapshot()?;
        let reset = session.object_reset().context(
            "Не удалось проверить подготовленную конфигурацию в хранилище 8.5.4. Используйте штатный ibcmd.",
        )?;
        if !matches!(reset, ibcmd_filedb::ObjectReset::Classic) {
            let source = snapshot::file::read_services(
                &mut session,
                ibcmd_filedb::ConfigStorage::Objects,
                identity,
                Vec::new(),
                Vec::new(),
            )?;
            require_ordinary_stage_context(&source.configuration)?;
            let ibcmd_filedb::ObjectReset::Prepared(refs) = reset else {
                return Ok(0);
            };
            session.mutate_at_snapshot_guarded(
                source.source_identity(),
                &[refs.mutation()],
                reset_check,
            )?;
            return Ok(1);
        }
    }
    let source = snapshot::file::read_physical(&mut session)
        .context("reset refuses incomplete or inconsistent File preimage")?;
    let count = admit(&source.configuration)?;
    source.require_current(&session)?;
    if count != 0 {
        session.mutate_at_snapshot_guarded(
            source.source_identity(),
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &[],
            }],
            reset_check,
        )?;
    }
    Ok(count)
}

fn reset_check(_: &std::fs::Metadata) -> ibcmd_filedb::Result<()> {
    crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
}

/// Verify a retained SQL snapshot without cloning arbitrary application rows.
/// These readers return stable table order under the same locks.
fn require_retained(before: &ConfigurationSnapshot, after: &ConfigurationSnapshot) -> Result<()> {
    ensure!(
        after.staged.is_empty(),
        "reset did not clear the complete stage"
    );
    ensure!(
        before.active == after.active
            && before.params == after.params
            && before.files == after.files
            && before.published_schema == after.published_schema
            && before.schema_storage == after.schema_storage,
        "reset changed retained configuration or schema preimages"
    );
    after.fingerprint()?;
    Ok(())
}

#[cfg(test)]
mod tests;
