//! Verify and consume the exact generated Enum row change in File.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, WriteSession};
use ibcmd_restructure::schema::DbSchema;
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use crate::snapshot::ConfigurationSnapshot;

fn keyed(rows: Vec<Row>) -> Result<BTreeMap<Vec<u8>, Row>> {
    let mut keyed = BTreeMap::new();
    for row in rows {
        let Some(Cell::Binary(id)) = row.first() else {
            anyhow::bail!("File Enum row has no reference identity");
        };
        ensure!(
            id.len() == 16 && keyed.insert(id.clone(), row).is_none(),
            "duplicate or malformed File Enum identity"
        );
    }
    Ok(keyed)
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    order: &EnumOrderTransition,
) -> Result<(String, Vec<Row>)> {
    ensure!(
        order.before.definition() == order.after.definition(),
        "File Enum order changes the typed relation definition"
    );
    let schema = DbSchema::parse(&source.published_schema)?;
    let expected = super::tables::definition(&schema, order.before.definition())?;
    let names = session
        .tables()
        .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let [name] = names.as_slice() else {
        anyhow::bail!("File Enum order relation is missing or ambiguous");
    };
    let actual = session
        .table(name)
        .context("File Enum order relation vanished")?;
    ensure!(
        actual.fields == expected.fields && actual.indexes == expected.indexes,
        "File Enum order relation definition differs"
    );
    session.verify_table_indexes(name)?;
    let before = super::tables::initial_records(&expected, Some(&order.before))?;
    ensure!(
        keyed(session.rows(name)?)? == keyed(before)?,
        "File Enum generated order rows differ from the complete active preimage"
    );
    let after = super::tables::initial_records(&expected, Some(&order.after))?;
    Ok((name.clone(), after))
}
