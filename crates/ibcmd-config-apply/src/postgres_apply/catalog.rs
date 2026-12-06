//! Persistent catalog admission for typed first-publication DDL.
use std::collections::BTreeSet;

use anyhow::{Result, ensure};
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

#[cfg(test)]
mod tests {
    use super::*;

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
