//! Render a saved native DBSchema for inspection or a disposable PG transaction.
//! The second argument is the target server's `max_identifier_length`.
//! An optional prior DBSchema renders newly added tables through an NG
//! generation; changed existing tables are refused by this inspection example.
use anyhow::{Context, Result};
use ibcmd_restructure::{
    postgres::Renderer,
    schema::{DbSchema, physical_tables},
};
use std::collections::BTreeMap;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().context(
        "usage: postgres_schema <DBSchema file> <max_identifier_length> [prior DBSchema]",
    )?;
    let bound = args
        .next()
        .context("missing target max_identifier_length")?
        .parse()?;
    let prior = args.next();
    anyhow::ensure!(args.next().is_none(), "unexpected argument");
    let renderer = Renderer::new(bound)?;
    let schema = DbSchema::parse(&std::fs::read(path)?)?;
    let mut before = BTreeMap::new();
    if let Some(path) = &prior {
        let schema = DbSchema::parse(&std::fs::read(path)?)?;
        for position in 0..schema.len() {
            for table in physical_tables(&schema.view(position)?)? {
                before.insert(table.name.clone(), table);
            }
        }
    }
    let mut statements = Vec::new();
    for position in 0..schema.len() {
        for table in physical_tables(&schema.view(position)?)? {
            if let Some(old) = before.get(&table.name) {
                anyhow::ensure!(
                    old == &table,
                    "inspection example does not migrate existing table {}",
                    table.name
                );
            }
            if prior.is_some() && !before.contains_key(&table.name) {
                statements.extend(renderer.create_table(&table, "NG")?);
                statements.extend(renderer.publish_generation(&table, "NG")?);
            } else {
                statements.extend(renderer.create_table(&table, "")?);
            }
        }
    }
    println!("{}", statements.join("\n"));
    Ok(())
}
