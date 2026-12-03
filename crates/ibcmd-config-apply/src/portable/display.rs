//! Prove and publish nonstructural metadata header display changes.
use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    common::validate_registry_identity,
    root::export::{
        configuration_descriptor_footer, configuration_service_facts, unsigned_configuration_footer,
    },
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    descriptor::{HeaderSpelling, MetadataHeaderLayout as Layout},
    names::deflate,
    service_cache::{CONFIGURATION_KIND, SI_VERSIONS},
};
use uuid::Uuid;

use super::check::Rows;
use crate::{
    apply_check::{ObjectOp, Verdict},
    mssql_config_apply::{
        si,
        synonyms::{SynonymChange, rewrite_registry},
    },
    restructure::caches::{facts::localized_pairs, registry::REGISTRY_ROW},
    snapshot::{ConfigurationSnapshot, StoredTimestamp},
};

type Pairs = Vec<(String, String)>;

/// An independently checked metadata header. All fields except the two
/// display fields must remain exactly equal; no unexplained raw changes
/// are admitted on the basis of decoded XML alone.
fn header(items: &[Brace]) -> Result<Option<(&str, Pairs)>> {
    let Some(version) = items.get(Layout::VERSION).and_then(Brace::as_atom) else {
        return Ok(None);
    };
    let Some(identity) = items.get(Layout::IDENTITY).and_then(Brace::as_list) else {
        return Ok(None);
    };
    let Some(identity_version) = identity
        .get(Layout::IDENTITY_VERSION)
        .and_then(Brace::as_atom)
    else {
        return Ok(None);
    };
    let Some(spelling) = HeaderSpelling::detect(version, identity_version) else {
        return Ok(None);
    };
    if items.len() != spelling.ordinary_fields()
        || identity.len() != Layout::IDENTITY_FIELDS
        || identity[Layout::IDENTITY_RESERVED].as_atom() != Some("0")
    {
        return Ok(None);
    }
    let Some(owner) = identity[Layout::IDENTITY_UUID]
        .as_atom()
        .filter(|id| Uuid::parse_str(id).is_ok_and(|uuid| !uuid.is_nil()))
    else {
        return Ok(None);
    };
    let Some(name) = items[Layout::NAME].as_str() else {
        return Ok(None);
    };
    if items[Layout::COMMENT].as_str().is_none() {
        return Ok(None);
    }
    let peers = localized_pairs(&items[Layout::SYNONYM])?;
    validate_registry_identity(name, &peers)?;
    Ok(Some((owner, peers)))
}

pub(super) fn compare(
    before: &Brace,
    after: &Brace,
    changed: &mut BTreeMap<String, Pairs>,
) -> Result<bool> {
    if before == after {
        return Ok(true);
    }
    let (Some(before), Some(after)) = (before.as_list(), after.as_list()) else {
        return Ok(false);
    };
    if before.len() != after.len() {
        return Ok(false);
    }
    match (header(before)?, header(after)?) {
        (Some((previous, old)), Some((owner, new))) => {
            if previous != owner
                || !before
                    .iter()
                    .zip(after)
                    .enumerate()
                    .all(|(at, (left, right))| {
                        at == Layout::SYNONYM || at == Layout::COMMENT || left == right
                    })
            {
                return Ok(false);
            }
            if old != new
                && let Some(prior) = changed.insert(owner.to_ascii_lowercase(), new.clone())
            {
                ensure!(
                    prior == new,
                    "staged headers disagree on display text for {owner}"
                );
            }
        }
        (None, None) => {
            for (left, right) in before.iter().zip(after) {
                if !compare(left, right, changed)? {
                    return Ok(false);
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// No fixed note/report limit is used for admission. Every changed owner
/// is individually proved against its raw descriptor.
pub(crate) fn admit(
    source: &ConfigurationSnapshot,
    verdict: &Verdict,
) -> Result<Option<Vec<SynonymChange>>> {
    if verdict.needs_restructuring || !verdict.is_conclusive() {
        return Ok(None);
    }
    let active = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    let mut changed = BTreeMap::new();
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        if object.op != ObjectOp::Changed || object.class.is_some() {
            return Ok(None);
        }
        let before = parse_row_strict(&inflate_complete_row(
            &active
                .stored(&object.file_name)
                .context("changed active descriptor absent")?,
        )?)?;
        let after = parse_row_strict(&inflate_complete_row(
            &staged
                .stored(&object.file_name)
                .context("changed staged descriptor absent")?,
        )?)?;
        let mut local = BTreeMap::new();
        let same_display_only = if object.kind == CONFIGURATION_KIND {
            if let (Some((previous, old_footer)), Some((next, new_footer))) = (
                configuration_descriptor_footer(&before),
                configuration_descriptor_footer(&after),
            ) {
                if old_footer == new_footer
                    || (unsigned_configuration_footer(old_footer).is_some()
                        && unsigned_configuration_footer(new_footer).is_some())
                {
                    compare(
                        &Brace::list(previous.to_vec()),
                        &Brace::list(next.to_vec()),
                        &mut local,
                    )?
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            compare(&before, &after, &mut local)?
        };
        if !same_display_only {
            return Ok(None);
        }
        if object.kind == CONFIGURATION_KIND && !local.is_empty() {
            let facts = configuration_service_facts(&after)?;
            // The Configuration header owns its module-group identity;
            // the registry record instead belongs to the root descriptor.
            if let Some(pairs) = local.remove(&facts.module_group_uuid) {
                ensure!(
                    local.insert(facts.uuid, pairs).is_none(),
                    "configuration header identity conflicts with its registry root"
                );
            }
        }
        for (owner, pairs) in local {
            if let Some(previous) = changed.insert(owner.clone(), pairs.clone()) {
                ensure!(
                    previous == pairs,
                    "staged descriptors disagree on synonyms for {owner}"
                );
            }
        }
    }
    Ok(Some(
        changed
            .into_iter()
            .map(|(uuid, synonyms)| SynonymChange { uuid, synonyms })
            .collect(),
    ))
}

pub(super) fn publish(
    output: &mut ConfigurationSnapshot,
    changes: &[SynonymChange],
    now: &StoredTimestamp,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let params = Rows::new(&output.params);
    let registry = inflate_complete_row(
        &params
            .stored(REGISTRY_ROW)
            .context("metadata registry missing")?,
    )?;
    let (registry, count) = rewrite_registry(&registry, changes)?;
    if count == 0 {
        return Ok(());
    }
    let versions = si::set_si_version(
        &params
            .stored(SI_VERSIONS)
            .context("service version map missing")?,
        REGISTRY_ROW,
        Uuid::new_v4(),
    )?;
    super::structural::replace(
        &mut output.params,
        REGISTRY_ROW,
        &deflate(&registry)?,
        true,
        now,
    )?;
    super::structural::replace(&mut output.params, SI_VERSIONS, &versions, false, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    fn header_text(synonym: &str, comment: &str, flag: u8) -> Brace {
        parse_row_strict(format!("{{3,{{1,0,{ID}}},\"Owner\",{{1,\"en\",\"{synonym}\"}},\"{comment}\",{flag},0,00000000-0000-0000-0000-000000000000,0}}").as_bytes()).unwrap()
    }

    #[test]
    fn only_localized_header_display_fields_can_differ() {
        let before = header_text("previous", "comment", 0);
        let new = header_text("new", "new comment", 0);
        let mut changes = BTreeMap::new();
        assert!(compare(&before, &new, &mut changes).unwrap());
        assert_eq!(changes[ID], vec![("en".into(), "new".into())]);
        assert!(
            !compare(
                &before,
                &header_text("new", "new comment", 1),
                &mut BTreeMap::new()
            )
            .unwrap()
        );
        let mut invalid = new.clone();
        invalid.as_list_mut().unwrap()[Layout::SYNONYM] =
            Brace::list(vec![Brace::atom(usize::MAX)]);
        assert!(compare(&before, &invalid, &mut BTreeMap::new()).is_err());
        let duplicate = Brace::list(vec![new, header_text("conflicting", "", 0)]);
        assert!(
            compare(
                &Brace::list(vec![before.clone(), before]),
                &duplicate,
                &mut BTreeMap::new()
            )
            .is_err()
        );
    }
}
