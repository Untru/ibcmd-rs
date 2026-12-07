//! Persistent catalog admission for typed first-publication DDL.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{postgres::Renderer, schema::PhysicalTable};

use super::physical::query_on;
use crate::sql::{SqlParam, postgres::PgConnection};

pub(super) const PERSISTENT: &[&str] = &[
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

/// Logical publications may cover all tables or a schema without a direct
/// pg_publication_rel entry. Hold every governing catalog before observing
/// the ordinary local DDL/recovery admission.
pub(super) const PUBLICATION_CATALOGS: &[&str] = &[
    "pg_publication",
    "pg_publication_namespace",
    "pg_publication_rel",
];

fn require_zero_publications(counts: &[i64]) -> Result<()> {
    ensure!(
        counts == [0],
        "unrepresented PostgreSQL logical publication; resident Catalog DDL requires an ordinary local database"
    );
    Ok(())
}

pub(super) fn require_no_publications(
    transaction: &mut crate::snapshot::postgres::LockedSnapshot<'_>,
) -> Result<()> {
    transaction.require_catalog_lockset(PUBLICATION_CATALOGS)?;
    let mut counts = Vec::new();
    query_on(
        transaction.connection(),
        "SELECT count(*) FROM pg_catalog.pg_publication",
        &[],
        &mut |row| {
            counts.push(row.i64(0)?);
            Ok(())
        },
    )?;
    require_zero_publications(&counts)
}

pub(super) fn namespace(connection: &mut PgConnection) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    query_on(
        connection,
        "SELECT c.relname::pg_catalog.text FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public'",
        &[],
        &mut |mut row| {
            ensure!(
                names.insert(row.take_text(0)?),
                "duplicate PostgreSQL catalog relation"
            );
            Ok(())
        },
    )?;
    Ok(names)
}

pub(super) fn require_ddl_admission(
    transaction: &mut crate::snapshot::postgres::LockedSnapshot<'_>,
    catalogs: &[&str],
) -> Result<()> {
    ensure!(
        PERSISTENT.iter().all(|catalog| catalogs.contains(catalog)),
        "incomplete persistent PostgreSQL catalog protection"
    );
    transaction.require_catalog_lockset(catalogs)?;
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

/// This bounded structural route replaces exactly one existing model and
/// preserves the declared index names. Reserve every transient relation
/// before writing; existing final names belong only to that held model.
pub(super) fn reserve_rebuild(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
) -> Result<BTreeSet<String>> {
    let mut existing = namespace(connection)?;
    let mut final_names = vec![table.name.to_ascii_lowercase()];
    final_names.extend(
        table
            .indexes
            .iter()
            .map(|index| index.name.to_ascii_lowercase()),
    );
    let (previous_primary, next_primary) = super::physical::rebuild_primary(connection, table)?;
    renderer.identifier(&previous_primary)?;
    renderer.identifier(&next_primary)?;
    ensure!(
        existing.contains(&previous_primary) && !existing.contains(&next_primary),
        "owned Catalog primary generation reservation differs"
    );
    let mut pending = BTreeSet::new();
    for name in final_names {
        ensure!(
            existing.contains(&name),
            "typed PostgreSQL final relation is absent: {name}"
        );
        let proposed = format!("{name}ng");
        renderer.identifier(&proposed)?;
        ensure!(
            !existing.contains(&proposed) && pending.insert(proposed),
            "occupied or colliding PostgreSQL generation relation"
        );
    }
    ensure!(
        pending.insert(next_primary.clone()),
        "colliding Catalog generated primary and declared relation"
    );
    renderer.create_table(table, "NG")?;
    renderer.publish_generation(table, "NG")?;
    reserve_types(
        connection,
        std::slice::from_ref(table),
        &[table.name.to_ascii_lowercase()],
        true,
    )?;
    ensure!(
        existing.remove(&previous_primary) && existing.insert(next_primary),
        "Catalog final primary namespace differs"
    );
    Ok(existing)
}

pub(super) fn reserve_probe(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
) -> Result<()> {
    let existing = namespace(connection)?;
    if table.inline_pk.is_some() {
        let pk = format!("{}_pkey", table.name.to_ascii_lowercase());
        renderer.identifier(&pk)?;
        ensure!(
            !existing.contains(&pk),
            "occupied PostgreSQL witness primary name"
        );
    }
    reserve_relations(std::slice::from_ref(table), &existing, renderer)?;
    reserve_types(connection, std::slice::from_ref(table), &[], false)
}

/// Reserve all names (including transient generation names) globally,
/// not merely within one renderer table. A first publication replaces none.
fn reserve_relations(
    tables: &[PhysicalTable],
    existing: &BTreeSet<String>,
    renderer: &Renderer,
) -> Result<()> {
    let mut reserved = existing.clone();
    let mut add = |name: String| -> Result<()> {
        renderer.identifier(&name)?;
        ensure!(
            reserved.insert(name.to_ascii_lowercase()),
            "PostgreSQL generation relation name is occupied: {name}"
        );
        Ok(())
    };
    for table in tables {
        renderer.create_table(table, "NG")?;
        renderer.publish_generation(table, "NG")?;
        add(table.name.clone())?;
        add(format!("{}NG", table.name))?;
        if table.inline_pk.is_some() {
            add(format!("{}NG_pkey", table.name))?;
        }
        for column in &table.columns {
            // No admitted first-publication evidence establishes sequence
            // readback here; the renderer remains available for later plans.
            ensure!(
                !column.identity,
                "identity sequence is outside first-publication proof"
            );
        }
        for index in &table.indexes {
            add(index.name.clone())?;
            add(format!("{}NG", index.name))?;
        }
    }
    Ok(())
}

pub(super) fn require(
    connection: &mut PgConnection,
    tables: &[PhysicalTable],
    renderer: &Renderer,
) -> Result<BTreeSet<String>> {
    let mut counts = Vec::new();
    query_on(
        connection,
        "SELECT count(*) FROM pg_catalog.pg_event_trigger",
        &[],
        &mut |row| {
            counts.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(counts == [0], "unrepresented PostgreSQL DDL event trigger");
    let mut relations = namespace(connection)?;
    reserve_relations(tables, &relations, renderer)?;

    // The 1C PostgreSQL writer also creates row/array types for explicit
    // unique indexes. Reserve both generations through PG's own name typmod.
    let mut candidates = BTreeSet::new();
    for table in tables {
        for name in std::iter::once(&table.name).chain(
            table
                .indexes
                .iter()
                .filter(|index| index.unique)
                .map(|index| &index.name),
        ) {
            let name = name.to_ascii_lowercase();
            ensure!(
                candidates.insert(name.clone()) && candidates.insert(format!("{name}ng")),
                "duplicate PostgreSQL type reservation"
            );
        }
    }
    let mut types = BTreeSet::new();
    query_on(
        connection,
        "SELECT t.typname::pg_catalog.text FROM pg_catalog.pg_type t JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname='public'",
        &[],
        &mut |mut row| {
            ensure!(
                types.insert(row.take_text(0)?),
                "duplicate PostgreSQL catalog type"
            );
            Ok(())
        },
    )?;
    let encoded = serde_json::to_string(&candidates)?;
    let mut reserved = BTreeSet::new();
    let mut projected = BTreeSet::new();
    query_on(
        connection,
        "SELECT value, ('_'||value)::pg_catalog.name::pg_catalog.text FROM pg_catalog.json_array_elements_text($1::pg_catalog.json) projected(value)",
        &[SqlParam::Text(&encoded)],
        &mut |mut row| {
            let name = row.take_text(0)?;
            ensure!(
                candidates.contains(&name) && projected.insert(name.clone()),
                "unexpected PostgreSQL type reservation projection"
            );
            let array = row.take_text(1)?;
            for name in [name, array] {
                ensure!(
                    !types.contains(&name) && reserved.insert(name.clone()),
                    "PostgreSQL type name is occupied: {name}"
                );
            }
            Ok(())
        },
    )?;
    ensure!(
        projected == candidates,
        "incomplete PostgreSQL type reservation projection"
    );
    for table in tables {
        relations.insert(table.name.to_ascii_lowercase());
        if table.inline_pk.is_some() {
            relations.insert(format!("{}ng_pkey", table.name.to_ascii_lowercase()));
        }
        relations.extend(
            table
                .indexes
                .iter()
                .map(|index| index.name.to_ascii_lowercase()),
        );
    }
    Ok(relations)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resident_ddl_admits_only_complete_empty_logical_publication_census() {
        assert!(require_zero_publications(&[0]).is_ok());
        for counts in [&[][..], &[1][..], &[0, 0][..], &[-1][..]] {
            assert!(require_zero_publications(counts).is_err());
        }
        let locks = super::super::populated::catalog_lockset();
        assert!(
            PUBLICATION_CATALOGS
                .iter()
                .all(|catalog| locks.contains(catalog))
        );
    }

    #[test]
    fn namespace_reservation_refuses_existing_and_cross_table_generation_names() {
        use ibcmd_restructure::schema::{Column, SqlType};
        let table = |name: &str| PhysicalTable {
            name: name.into(),
            columns: vec![Column {
                name: "a".into(),
                sql_type: SqlType::Int,
                nullable: false,
                identity: false,
            }],
            inline_pk: None,
            indexes: vec![],
            implicit_prefix: 0,
        };
        let renderer = Renderer::new(63).unwrap();
        assert!(
            reserve_relations(
                &[table("A")],
                &BTreeSet::from(["aNG".to_ascii_lowercase()]),
                &renderer
            )
            .is_err()
        );
        assert!(
            reserve_relations(&[table("A"), table("ANG")], &BTreeSet::new(), &renderer).is_err()
        );
        assert!(reserve_relations(&[table("A"), table("B")], &BTreeSet::new(), &renderer).is_ok());
    }
}
