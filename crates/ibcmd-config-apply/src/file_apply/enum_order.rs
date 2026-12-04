//! Consume the verified Enum ordinal transition in the same private File
//! generation as CONFIG and service rows.
use crate::{portable::PublicationPlan, snapshot::ConfigurationSnapshot};
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, WriteSession};
use ibcmd_restructure::schema::DbSchema;
use std::collections::BTreeMap;

fn keyed(rows: Vec<Row>) -> Result<BTreeMap<Vec<u8>, Row>> {
    let mut keyed = BTreeMap::new();
    for row in rows {
        let Some(Cell::Binary(id)) = row.first() else {
            anyhow::bail!("File Enum row has no reference identity")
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
    plan: &PublicationPlan,
) -> Result<Vec<(String, Vec<Row>)>> {
    if plan.enum_order_transitions().is_empty() {
        return Ok(Vec::new());
    }
    ensure!(
        source.published_schema == plan.output().published_schema,
        "Enum order unexpectedly changes logical schema"
    );
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut result = Vec::new();
    for change in plan.enum_order_transitions() {
        change.ordinal_maps()?;
        ensure!(
            change.before.definition() == change.after.definition(),
            "Enum order changes typed relation definition"
        );
        let expected = super::tables::definition(&schema, change.before.definition())?;
        let names = session
            .tables()
            .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
            .map(|table| table.name.clone())
            .collect::<Vec<_>>();
        let [name] = names.as_slice() else {
            anyhow::bail!("File Enum order relation missing or ambiguous")
        };
        let actual = session
            .table(name)
            .context("File Enum order relation vanished")?;
        ensure!(
            actual.fields == expected.fields && actual.indexes == expected.indexes,
            "File Enum order relation definition differs"
        );
        session.verify_table_indexes(name)?;
        let before = super::tables::initial_records(&expected, Some(&change.before))?;
        ensure!(
            keyed(session.rows(name)?)? == keyed(before)?,
            "File Enum generated order rows differ from the complete active preimage"
        );
        let after = super::tables::initial_records(&expected, Some(&change.after))?;
        result.push((name.clone(), after));
    }
    Ok(result)
}
