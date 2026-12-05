//! Persistent definition catalogs needed by destructive/type-mutating DDL.
use super::physical;
use crate::sql::{
    SqlParam,
    postgres::{PgConnection, query_on},
};
use crate::{portable::PublicationPlan, snapshot::postgres::LockedSnapshot};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::PhysicalTable;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

// Direct persistent dependencies of shape/physical definition witnesses.
// pg_statistic_ext holds CREATE STATISTICS definitions; derived ANALYZE
// payloads in pg_statistic/pg_statistic_ext_data are deliberately absent.
pub(crate) const PERSISTENT: &[&str] = &[
    "pg_attrdef",
    "pg_attribute",
    "pg_class",
    "pg_constraint",
    "pg_depend",
    "pg_description",
    "pg_event_trigger",
    "pg_index",
    "pg_inherits",
    "pg_namespace",
    "pg_policy",
    "pg_publication_rel",
    "pg_rewrite",
    "pg_seclabel",
    "pg_statistic_ext",
    "pg_trigger",
    "pg_type",
];

pub(super) fn required(plan: &PublicationPlan) -> bool {
    !plan.created_tables().is_empty()
        || super::scheduled_jobs::has_membership(plan.scheduled_job_transitions())
        || plan.structural_plan().is_some_and(|structure| {
            structure.tables().next().is_some()
                || structure
                    .objects
                    .iter()
                    .any(|object| !object.alter.is_empty())
        })
}

/// Physical DDL requires a protected, freshly observed event-trigger catalog.
/// No platform model represents database-wide DDL callbacks; their presence
/// cannot be assumed harmless for an exact publication or recovery.
pub(super) fn require_ddl_admission(
    transaction: &mut LockedSnapshot<'_>,
    expected: &[&str],
) -> Result<()> {
    ensure!(
        PERSISTENT.iter().all(|catalog| expected.contains(catalog)),
        "incomplete physical PostgreSQL catalog lockset"
    );
    transaction.require_catalog_lockset(expected)?;
    let mut counts = Vec::new();
    query_on(
        transaction.connection(),
        "SELECT count(*) FROM pg_catalog.pg_event_trigger",
        &[],
        &mut |row| {
            counts.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(counts == [0], "unrepresented PostgreSQL DDL event trigger");
    Ok(())
}

pub(super) fn inventory_binding(
    transaction: &mut LockedSnapshot<'_>,
    discovered: &std::collections::BTreeSet<String>,
) -> Result<()> {
    anyhow::ensure!(
        physical::relations(transaction.connection())? == *discovered,
        "PostgreSQL relation inventory changed before apply"
    );
    Ok(())
}

/// Reserve both generations' row/array identities against the real protected
/// namespace. PostgreSQL would otherwise move an unrelated automatic array.
/// One JSON parameter projects all names through the native identifier type,
/// without a server-parameter-count or locally invented clipping limit.
pub(super) fn reserve_types(
    connection: &mut PgConnection,
    tables: &[PhysicalTable],
    replaced: &[String],
    generation: bool,
) -> Result<()> {
    let mut existing = BTreeMap::new();
    query_on(
        connection,
        "SELECT t.typname::text,t.oid::bigint FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname='public'",
        &[],
        &mut |mut row| {
            existing.insert(row.take_text(0)?, row.i64(1)?);
            Ok(())
        },
    )?;
    let mut source = BTreeMap::new();
    query_on(
        connection,
        "SELECT c.relname::text,c.reltype::bigint,r.typarray::bigint,CASE WHEN c.relkind='r' THEN c.relname ELSE p.relname END::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_type r ON r.oid=c.reltype LEFT JOIN pg_index i ON i.indexrelid=c.oid LEFT JOIN pg_class p ON p.oid=i.indrelid WHERE n.nspname='public' AND c.relkind IN('r','i')",
        &[],
        &mut |mut row| {
            source.insert(
                row.take_text(0)?,
                ((row.i64(1)?, row.i64(2)?), row.take_text(3)?),
            );
            Ok(())
        },
    )?;
    let replaced = replaced.iter().map(String::as_str).collect::<BTreeSet<_>>();
    let mut candidates = BTreeMap::new();
    for table in tables {
        let name = table.name.to_ascii_lowercase();
        let allowed = if replaced.contains(name.as_str()) {
            Some(source.get(&name).context("reserved source type missing")?.0)
        } else {
            None
        };
        ensure!(
            candidates.insert(name.clone(), allowed).is_none(),
            "duplicate PostgreSQL type reservation"
        );
        if generation {
            ensure!(
                candidates.insert(format!("{name}ng"), None).is_none(),
                "colliding PostgreSQL generation type reservation"
            );
        }
        // The installed 1C PostgreSQL writer creates composite/array types
        // for explicit UNIQUE indexes, unlike primary-key and plain indexes.
        // These are typed model roles, not application object names.
        for index in table.indexes.iter().filter(|index| index.unique) {
            let index_name = index.name.to_ascii_lowercase();
            let allowed = source
                .get(&index_name)
                .filter(|(_, owner)| replaced.contains(owner.as_str()))
                .map(|(ids, _)| *ids);
            ensure!(
                candidates.insert(index_name.clone(), allowed).is_none(),
                "colliding PostgreSQL index type reservation"
            );
            if generation {
                ensure!(
                    candidates.insert(format!("{index_name}ng"), None).is_none(),
                    "colliding PostgreSQL generation index type reservation"
                );
            }
        }
    }
    let names = serde_json::to_string(&candidates.keys().collect::<Vec<_>>())?;
    let mut reserved = BTreeSet::new();
    query_on(
        connection,
        "SELECT value, ('_'||value)::name::text FROM json_array_elements_text($1::json) projected(value)",
        &[SqlParam::Text(&names)],
        &mut |mut row| {
            let name = row.take_text(0)?;
            let array = row.take_text(1)?;
            let allowed = candidates
                .get(&name)
                .context("unexpected type reservation result")?;
            for (name, allowed) in [
                (&name, allowed.map(|ids| ids.0)),
                (&array, allowed.map(|ids| ids.1)),
            ] {
                ensure!(
                    reserved.insert(name.clone()),
                    "planned PostgreSQL type identities collide: {name}"
                );
                if let Some(actual) = existing.get(name) {
                    ensure!(
                        Some(*actual) == allowed,
                        "reserved PostgreSQL type identity belongs to an unrelated object: {name}"
                    );
                }
            }
            Ok(())
        },
    )?;
    ensure!(
        reserved.len()
            == candidates
                .len()
                .checked_mul(2)
                .context("type reservation count overflow")?,
        "incomplete PostgreSQL type reservation projection"
    );
    Ok(())
}
