//! Read the complete retained registration scope through the File write lock.
use crate::{
    portable::registrations::{self as reg, EmptyScope, Layout, NodeRow},
    snapshot::ConfigurationSnapshot,
};
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, WriteSession};
use ibcmd_restructure::schema::{DbSchema, PhysicalTable};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::collections::BTreeMap;

fn verified_rows(
    session: &mut WriteSession,
    schema: &DbSchema,
    definition: &PhysicalTable,
) -> Result<Vec<Row>> {
    let expected = super::tables::definition(schema, definition)?;
    let actual = session
        .tables()
        .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let [name] = actual.as_slice() else {
        anyhow::bail!("File retained registration relation is missing or ambiguous")
    };
    let actual = session
        .table(name)
        .context("File retained registration relation vanished")?;
    ensure!(
        actual.fields == expected.fields && actual.indexes == expected.indexes,
        "File retained registration definition differs"
    );
    session.verify_table_indexes(name)?;
    Ok(session.rows(name)?)
}

pub(super) fn read(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<EmptyScope>> {
    let inventory = session
        .tables()
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let Some(layout) = Layout::bind(source, profile, &inventory)? else {
        return Ok(None);
    };
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut nodes = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for node in &layout.nodes {
        let rows = verified_rows(session, &schema, &node.definition)?;
        let column = |name: &str| {
            node.definition
                .columns
                .iter()
                .position(|column| column.name.eq_ignore_ascii_case(name))
                .context("File retained node key column absent")
        };
        let (id, predefined, marked) = (
            column(reg::NODE_ID)?,
            column(reg::NODE_PREDEFINED)?,
            column(reg::NODE_MARKED)?,
        );
        let mut observed = Vec::new();
        for row in rows {
            ensure!(
                row.len() == node.definition.columns.len(),
                "File retained node row is incomplete"
            );
            let (Cell::Binary(id), Cell::Binary(predefined), Cell::Bool(marked)) =
                (&row[id], &row[predefined], &row[marked])
            else {
                anyhow::bail!("File retained node key types differ")
            };
            observed.push(NodeRow {
                id: id.as_slice().try_into()?,
                predefined: predefined.as_slice().try_into()?,
                marked: *marked,
            });
        }
        nodes.insert(node.definition.name.clone(), observed);
    }
    for table in &layout.register {
        counts.insert(
            table.name.clone(),
            verified_rows(session, &schema, table)?.len() as u64,
        );
    }
    EmptyScope::read(
        &layout,
        |table| {
            nodes
                .remove(&table.name)
                .context("File retained node census missing")
        },
        |table| {
            counts
                .remove(&table.name)
                .context("File retained register census missing")
        },
    )
}
