//! Shared proof of prospective mobile and external-source Files records.
//! Only the logical planning view is changed; backends retain the raw
//! physical preimage and publish or roll back under their original locks.

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::brace::parse_row_strict;
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure::schema::external_data_source_layout as eds;
use ibcmd_restructure::service_cache::MOBILE_VERSIONS;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::portable::PublicationPlan;
use crate::snapshot::{ConfigurationSnapshot, StoredTimestamp, logical_stored_row};

const FILE_PREPUBLICATION_SUFFIX: &str = "NEW";

fn mobile_generation(bytes: &[u8]) -> Result<Uuid> {
    let root = parse_row_strict(bytes)?;
    let [count, generation] = root
        .as_list()
        .context("invalid pending mobile generation")?
    else {
        anyhow::bail!("invalid pending mobile generation shape");
    };
    ensure!(
        count.as_atom() == Some("1"),
        "invalid first mobile generation count"
    );
    let generation = Uuid::parse_str(
        generation
            .as_atom()
            .context("mobile generation is not a UUID")?,
    )?;
    ensure!(!generation.is_nil(), "nil first mobile generation");
    Ok(generation)
}

pub(crate) struct PendingFiles {
    mobile_generation: Uuid,
    mobile_clock: StoredTimestamp,
    owners_and_vector: BTreeMap<String, Vec<u8>>,
}

impl PendingFiles {
    pub(crate) fn mobile_clock(&self) -> &StoredTimestamp {
        &self.mobile_clock
    }
    /// Native repair leaves the temporary records intact; native continuation
    /// regenerates the owner records and chooses a fresh mobile UUID.
    pub(crate) fn require_plan(&self, plan: &PublicationPlan) -> Result<()> {
        let rows = &plan.output().files;
        let selected = rows
            .iter()
            .filter(|row| {
                row.name.starts_with(eds::FILE_OWNER_PREFIX) || row.name == eds::FILE_OWNER_VECTOR
            })
            .map(|row| row.name.clone())
            .collect::<BTreeSet<_>>();
        ensure!(
            selected == self.owners_and_vector.keys().cloned().collect(),
            "prepared external-source registry does not match the planned owner census"
        );
        for (name, bytes) in &self.owners_and_vector {
            let prospective = logical_stored_row("Files", rows, name)?
                .context("planned external-source record vanished")?;
            let same = if name == eds::FILE_OWNER_VECTOR {
                &prospective == bytes
            } else {
                inflate_complete_row(&prospective)? == inflate_complete_row(bytes)?
            };
            ensure!(
                same,
                "prepared external-source record {name} differs from the planned generation"
            );
        }
        let mobile = logical_stored_row("Files", rows, MOBILE_VERSIONS)?
            .context("planned mobile generation is absent")?;
        ensure!(
            mobile_generation(&mobile)? != self.mobile_generation,
            "continuation did not allocate a fresh mobile generation"
        );
        Ok(())
    }
}

/// Remove only fully classified temporary records from the projected first
/// publication. A backend must call require_plan before any physical write.
pub(crate) fn project_pending_files(
    source: &ConfigurationSnapshot,
    projected: &mut ConfigurationSnapshot,
) -> Result<PendingFiles> {
    let generation = projected
        .validate()?
        .staged
        .context("prepared generation is absent")?
        .generation;
    ensure!(!generation.is_nil(), "nil prepared generation");
    let mobile_name = format!("{MOBILE_VERSIONS}{FILE_PREPUBLICATION_SUFFIX}");
    let mut pending_names = BTreeSet::new();
    let mut owners_and_vector = BTreeMap::new();
    let mut pending_mobile = None;
    let names = source
        .files
        .iter()
        .map(|row| row.name.clone())
        .collect::<BTreeSet<_>>();
    for name in names {
        let lower = name.to_ascii_lowercase();
        let registry = lower.starts_with(&eds::FILE_OWNER_PREFIX.to_ascii_lowercase());
        let vector = name.eq_ignore_ascii_case(eds::FILE_OWNER_VECTOR);
        if name == mobile_name || registry || vector {
            let parts = source
                .files
                .iter()
                .filter(|row| row.name == name)
                .collect::<Vec<_>>();
            ensure!(
                parts.len() == 1 && parts[0].part == 0 && parts[0].attributes == 0,
                "unclassified temporary Files record {name}"
            );
            let bytes = logical_stored_row("Files", &source.files, &name)?
                .context("missing temporary Files record")?;
            if name == mobile_name {
                ensure!(
                    parts[0].creation == parts[0].modified,
                    "pending mobile generation has unequal initial clocks"
                );
                pending_mobile = Some((mobile_generation(&bytes)?, parts[0].modified.clone()));
            } else if vector {
                ensure!(
                    name == eds::FILE_OWNER_VECTOR,
                    "noncanonical external-source vector name"
                );
                owners_and_vector.insert(name.clone(), bytes);
            } else {
                let owner_and_generation = name
                    .strip_prefix(eds::FILE_OWNER_PREFIX)
                    .and_then(|name| name.strip_suffix(FILE_PREPUBLICATION_SUFFIX))
                    .context("unclassified external-source pending owner name")?;
                let (owner, pending_generation) = owner_and_generation
                    .split_once('_')
                    .context("incomplete external-source pending owner name")?;
                let owner = Uuid::parse_str(owner)?;
                ensure!(
                    !owner.is_nil() && pending_generation == generation.to_string(),
                    "external-source pending owner has the wrong generation"
                );
                let final_name = format!("{}{owner}_{}", eds::FILE_OWNER_PREFIX, Uuid::nil());
                ensure!(
                    owners_and_vector.insert(final_name, bytes).is_none(),
                    "duplicate pending external-source owner"
                );
            }
            pending_names.insert(name);
        } else {
            ensure!(
                !name.eq_ignore_ascii_case(MOBILE_VERSIONS)
                    && !lower.ends_with(&FILE_PREPUBLICATION_SUFFIX.to_ascii_lowercase()),
                "unclassified pending Files state {name}"
            );
        }
    }
    projected
        .files
        .retain(|row| !pending_names.contains(&row.name));
    let (mobile_generation, mobile_clock) =
        pending_mobile.context("first publication has no pending mobile generation")?;
    Ok(PendingFiles {
        mobile_generation,
        mobile_clock,
        owners_and_vector,
    })
}
