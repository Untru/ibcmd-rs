//! Typed lease names; catalog decoding remains with the neutral adapter.
use super::super::index_types::{self as catalog, IndexIdentity};
use super::super::physical::{command, query_on};
use crate::{
    snapshot::postgres::RelationName,
    sql::{SqlParam, postgres::PgConnection},
};
use anyhow::{Result, ensure};
use ibcmd_restructure::{postgres::Renderer, schema::PhysicalTable};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) type IndexType = IndexIdentity;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Rename {
    pub index: i64,
    pub from: String,
    pub to: String,
}

pub(super) fn read(c: &mut PgConnection, relation: &RelationName) -> Result<Vec<IndexType>> {
    catalog::read(c, &relation.quoted()?)
}

pub(super) fn expected(
    originals: &[IndexType],
    model: &PhysicalTable,
    generation: Uuid,
    renderer: &Renderer,
) -> Result<Vec<Rename>> {
    let result = derive(originals, model, generation)?;
    for rename in &result {
        renderer.identifier(&rename.to)?;
        renderer.identifier(&format!("_{}", rename.to))?;
    }
    Ok(result)
}

pub(super) fn derive(
    originals: &[IndexType],
    model: &PhysicalTable,
    generation: Uuid,
) -> Result<Vec<Rename>> {
    let mut result = Vec::new();
    for index in originals.iter().filter(|i| i.reltype != 0) {
        index.semantic("retained-source")?;
        ensure!(
            !index.primary
                && model
                    .indexes
                    .iter()
                    .any(|i| i.name.eq_ignore_ascii_case(&index.name)),
            "unrepresented constraint-coupled PostgreSQL index type"
        );
        let to = format!("i817_{}_{}", generation.simple(), index.oid);
        result.push(Rename {
            index: index.oid,
            from: index.name.clone(),
            to,
        });
    }
    Ok(result)
}
pub(super) fn plan(
    c: &mut PgConnection,
    originals: &[IndexType],
    model: &PhysicalTable,
    generation: Uuid,
    renderer: &Renderer,
) -> Result<Vec<Rename>> {
    let result = expected(originals, model, generation, renderer)?;
    reserve(c, &result)?;
    Ok(result)
}
fn reserve(c: &mut PgConnection, renames: &[Rename]) -> Result<()> {
    let names = renames
        .iter()
        .flat_map(|r| [r.to.clone(), format!("_{}", r.to)])
        .collect::<BTreeSet<_>>();
    ensure!(
        names.len() == renames.len() * 2,
        "duplicate retained index lease name"
    );
    let encoded = serde_json::to_string(&names)?;
    let mut conflicts = Vec::new();
    query_on(
        c,
        "WITH names AS(SELECT value FROM json_array_elements_text($1::json)) SELECT (SELECT count(*) FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace JOIN names v ON t.typname=v.value WHERE n.nspname='public')+(SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN names v ON c.relname=v.value WHERE n.nspname='public')",
        &[SqlParam::Text(&encoded)],
        &mut |r| {
            conflicts.push(r.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(
        conflicts == [0],
        "retained PostgreSQL index/type/array lease name collision"
    );
    Ok(())
}
pub(super) fn renamed_model(model: &PhysicalTable, renames: &[Rename]) -> PhysicalTable {
    let mut result = model.clone();
    for index in &mut result.indexes {
        if let Some(r) = renames
            .iter()
            .find(|r| r.from.eq_ignore_ascii_case(&index.name))
        {
            index.name.clone_from(&r.to);
        }
    }
    result
}
pub(super) fn names(renames: &[Rename]) -> BTreeMap<String, String> {
    renames
        .iter()
        .map(|r| (r.from.clone(), r.to.clone()))
        .collect()
}
pub(super) fn for_types(renames: &[Rename], types: &[IndexType]) -> Vec<Rename> {
    renames
        .iter()
        .filter(|r| types.iter().any(|i| i.oid == r.index))
        .cloned()
        .collect()
}

pub(super) fn execute(
    c: &mut PgConnection,
    relation: &RelationName,
    renames: &[Rename],
    reverse: bool,
) -> Result<()> {
    for r in renames {
        crate::cancel::check()?;
        let (from, to) = if reverse {
            (&r.to, &r.from)
        } else {
            (&r.from, &r.to)
        };
        ensure!(
            !to.is_empty() && !to.contains('\0'),
            "invalid index rename identifier"
        );
        let name = RelationName::new(relation.schema(), from)?;
        command(
            c,
            &format!(
                "ALTER INDEX {} RENAME TO \"{}\"",
                name.quoted()?,
                to.replace('"', "\"\"")
            ),
            "ALTER INDEX",
        )?;
    }
    Ok(())
}
pub(super) fn require_removed(c: &mut PgConnection, renames: &[Rename]) -> Result<()> {
    reserve(c, renames)
}
