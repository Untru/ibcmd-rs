//! Existing HelpSearch master index invalidation from the effective versions.
use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict, root::export::configuration_service_facts,
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    help_search::{self, HelpSearchIndex},
    names::deflate,
    service_cache::{self as protocol, configuration_rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ServiceRow, help_search_language_codes,
};
use uuid::Uuid;

use super::check::Rows;
use crate::{mssql_config_apply::versions::VersionsRow, snapshot::ConfigurationSnapshot};

pub(super) fn plan_master_invalidation(
    source: &ConfigurationSnapshot,
    active: &VersionsRow,
    effective: &VersionsRow,
    profile: BootstrapProfile,
) -> Result<Vec<ServiceRow>> {
    // Per-shard Files are not the master index. Read master names only for
    // languages declared by the active configuration.
    if !source.files.iter().any(|row| {
        protocol::HELP_SEARCH_FILE_PREFIXES.iter().any(|prefix| {
            row.name
                .to_ascii_lowercase()
                .starts_with(&format!("{}_", prefix.to_ascii_lowercase()))
        })
    }) {
        return Ok(Vec::new());
    }
    let config = Rows::new(&source.active);
    let root = parse_root_plain(&inflate_complete_row(
        &config
            .stored(configuration_rows::ROOT)
            .context("active configuration root is missing")?,
    )?)?;
    let descriptor = config
        .stored(&root.configuration_uuid)
        .context("active configuration descriptor is missing")?;
    let facts =
        configuration_service_facts(&parse_row_strict(&inflate_complete_row(&descriptor)?)?)?;
    let languages = help_search_language_codes(&facts, profile, |id| {
        config
            .stored(id)
            .context("active language descriptor is missing")
    })?;
    let files = Rows::new(&source.files);
    let mut active_by_version = BTreeMap::<Uuid, Vec<&str>>::new();
    for (name, version) in &active.entries {
        active_by_version.entry(*version).or_default().push(name);
    }
    let effective_by_name = effective
        .entries
        .iter()
        .map(|(name, version)| (name.to_ascii_lowercase(), *version))
        .collect::<BTreeMap<_, _>>();
    let mut result = Vec::new();
    for language in languages {
        let names = protocol::help_search_file_names(&language).collect::<Vec<_>>();
        let [docs, posts, vocabulary] = names.as_slice() else {
            unreachable!("three native master streams")
        };
        let [documents, postings, vocabulary_bytes] = [
            files.stored(docs),
            files.stored(posts),
            files.stored(vocabulary),
        ];
        if documents.is_none() && postings.is_none() && vocabulary_bytes.is_none() {
            continue;
        }
        let index = HelpSearchIndex {
            documents: inflate_complete_row(
                &documents.context("HelpSearch document stream missing")?,
            )?,
            postings: inflate_complete_row(
                &postings.context("HelpSearch posting stream missing")?,
            )?,
            vocabulary: inflate_complete_row(
                &vocabulary_bytes.context("HelpSearch vocabulary stream missing")?,
            )?,
        };
        let replacement = help_search::retain_documents(&index, |doc| {
            let owner = protocol::help_search_document_owner(&doc.url)
                .context("unclassified HelpSearch document URL")?;
            let stored_owner = if owner.eq_ignore_ascii_case(&facts.uuid) {
                facts.module_group_uuid.as_str()
            } else {
                owner
            };
            let fingerprint = Uuid::from_bytes_le(doc.version_le);
            let mut candidates = active_by_version
                .get(&fingerprint)
                .into_iter()
                .flatten()
                .filter(|name| {
                    name.split_once('.')
                        .is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case(stored_owner))
                });
            let Some(name) = candidates.next() else {
                // Already stale master entries can also be removed when the
                // real configuration's effective versions no longer bind them.
                return Ok(false);
            };
            ensure!(
                candidates.next().is_none(),
                "ambiguous HelpSearch asset version for {owner}"
            );
            Ok(effective_by_name.get(&name.to_ascii_lowercase()) == Some(&fingerprint))
        })?;
        if let Some(index) = replacement {
            for (name, payload) in
                names
                    .into_iter()
                    .zip([index.documents, index.postings, index.vocabulary])
            {
                result.push(ServiceRow {
                    name,
                    bytes: deflate(&payload)?,
                });
            }
        }
    }
    Ok(result)
}
