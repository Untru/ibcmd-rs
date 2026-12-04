//! Read retained distributed registration scope under PostgreSQL table locks.
use super::{PgConnection, Renderer, physical, query_on};
use crate::{
    portable::registrations::{self as reg, EmptyScope, Layout, NodeRow},
    snapshot::ConfigurationSnapshot,
};
use anyhow::{Context, Result};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn read(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    inventory: &BTreeSet<String>,
) -> Result<Option<EmptyScope>> {
    let inventory = inventory.iter().cloned().collect::<Vec<_>>();
    let Some(layout) = Layout::bind(source, profile, &inventory)? else {
        return Ok(None);
    };
    let renderer = Renderer::new(physical::identifier_bound(connection)?)?;
    let mut nodes = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for node in &layout.nodes {
        physical::verify_created_definition(connection, &node.definition, &renderer)?;
        let relation = physical::qualified(&node.definition.name.to_ascii_lowercase())?;
        let mut observed = Vec::new();
        let fields = [reg::NODE_ID, reg::NODE_PREDEFINED, reg::NODE_MARKED]
            .map(|field| renderer.identifier(field))
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        query_on(
            connection,
            &format!(
                "SELECT {},{},{}::text FROM {relation}",
                fields[0], fields[1], fields[2]
            ),
            &[],
            &mut |mut row| {
                observed.push(NodeRow {
                    id: row.take_binary(0)?.as_slice().try_into()?,
                    predefined: row.take_binary(1)?.as_slice().try_into()?,
                    marked: row.take_text(2)?.parse()?,
                });
                Ok(())
            },
        )?;
        nodes.insert(node.definition.name.clone(), observed);
    }
    for table in &layout.register {
        physical::verify_created_definition(connection, table, &renderer)?;
        counts.insert(
            table.name.clone(),
            physical::row_count(connection, &table.name.to_ascii_lowercase())?,
        );
    }
    EmptyScope::read(
        &layout,
        |table| {
            nodes
                .remove(&table.name)
                .context("PostgreSQL retained node census missing")
        },
        |table| {
            counts
                .remove(&table.name)
                .context("PostgreSQL retained register census missing")
        },
    )
}
