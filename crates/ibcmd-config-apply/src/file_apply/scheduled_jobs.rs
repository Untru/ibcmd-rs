//! Runtime census and one-row edits held by the same File write session.

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Mutation, Row, TableDefinition, WriteSession};
use ibcmd_restructure::{
    initial::{InitialDateTime, InitialValue},
    schema::{DbSchema, SqlType},
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;

use crate::{
    portable::{PublicationPlan, check_change, scheduled_jobs as jobs},
    snapshot::ConfigurationSnapshot,
};

fn typed(table: &jobs::Table, rows: &[Row]) -> Result<Vec<Vec<InitialValue>>> {
    use InitialValue as V;
    rows.iter()
        .map(|row| {
            ensure!(
                row.len() == table.definition.columns.len(),
                "incomplete File ScheduledJob row"
            );
            row.iter()
                .zip(&table.definition.columns)
                .map(|(cell, column)| {
                    Ok(match (cell, &column.sql_type) {
                        (Cell::Binary(value), SqlType::Binary(16)) => {
                            V::Binary16(value.as_slice().try_into()?)
                        }
                        (Cell::Binary(value), SqlType::VarBinaryMax) => V::Blob(value.clone()),
                        (Cell::String(value), SqlType::NVarChar(_)) => V::Text(value.clone()),
                        (Cell::Bool(value), SqlType::Boolean) => V::Boolean(*value),
                        (Cell::Number(value), SqlType::Numeric(_, 0)) => {
                            V::UnsignedDecimal(value.parse()?)
                        }
                        (Cell::DateTime(value), SqlType::DateTime2) if value.0 == [0; 7] => {
                            V::EmptyDateTime
                        }
                        (Cell::DateTime(value), SqlType::DateTime2) => {
                            V::DateTime(InitialDateTime::from_bcd(value.0)?)
                        }
                        _ => anyhow::bail!(
                            "File ScheduledJob field {} differs from its measured value type",
                            column.name
                        ),
                    })
                })
                .collect()
        })
        .collect()
}

fn rows(
    session: &mut WriteSession,
    schema: &DbSchema,
    table: &jobs::Table,
) -> Result<(String, Vec<Row>)> {
    let definition = super::tables::definition(schema, &table.definition)?;
    let names = session
        .tables()
        .filter(|actual| actual.name.eq_ignore_ascii_case(&definition.name))
        .map(|actual| actual.name.clone())
        .collect::<Vec<_>>();
    let [name] = names.as_slice() else {
        anyhow::bail!("File ScheduledJob relation is missing or ambiguous");
    };
    let actual = session
        .table(name)
        .context("File ScheduledJob relation vanished")?;
    ensure!(
        actual.fields == definition.fields && actual.indexes == definition.indexes,
        "File ScheduledJob relation differs from published physical definition"
    );
    session.verify_table_indexes(name)?;
    Ok((name.clone(), session.rows(name)?))
}

pub(super) fn read(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<jobs::Census>> {
    let verdict = check_change(source, profile)?;
    let Some(proof) = jobs::prove(source, profile, &verdict)? else {
        return Ok(None);
    };
    let tables = jobs::tables(source, &proof)?;
    let schema = DbSchema::parse(&source.published_schema)?;
    let names = session
        .tables()
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let census = jobs::Census::read(source, tables, names.iter().map(String::as_str), |table| {
        let (_, observed) = rows(session, &schema, table)?;
        typed(table, &observed)
    })?;
    Ok(Some(census))
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
) -> Result<JobMutations> {
    let transitions = plan.scheduled_job_transitions();
    if transitions.is_empty() {
        return Ok(JobMutations::default());
    }
    let schema = DbSchema::parse(&source.published_schema)?;
    let changed = jobs::definition_changes(source, transitions)?;
    let after_schema = DbSchema::parse(&plan.output().published_schema)?;
    ensure!(
        changed
            .as_ref()
            .map_or(&source.published_schema, |changes| &changes.schema)
            == &plan.output().published_schema,
        "ScheduledJob logical schema postimage differs"
    );
    let mut actual = session
        .tables()
        .filter(|table| jobs::is_job_relation(&table.name))
        .map(|table| table.name.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut expected = transitions
        .iter()
        .filter(|transition| !transition.table.created())
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect::<Vec<_>>();
    actual.sort();
    expected.sort();
    ensure!(
        actual == expected,
        "File ScheduledJob relation census changed"
    );
    let mut mutations = JobMutations::default();
    for transition in transitions {
        let table = &transition.table;
        if table.created() {
            let definition = super::tables::definition(&after_schema, &table.definition)?;
            let rows = super::tables::initial_records(&definition, transition.seed.as_ref())?;
            transition.require_preimage(Vec::new())?;
            transition.require_postimage(typed(table, &rows)?)?;
            mutations.created.push((definition, rows));
            continue;
        }
        let (name, mut original) = rows(session, &schema, table)?;
        let preimage = typed(table, &original)?;
        transition.require_preimage(preimage.clone())?;
        if table.dropped() {
            transition.require_postimage(Vec::new())?;
            mutations.dropped.push(name);
            continue;
        }
        if let Some(id) = transition.removed {
            let mut matching =
                preimage
                    .iter()
                    .enumerate()
                    .filter_map(|(index, row)| match table.id(row) {
                        Ok(value) if value == id => Some(Ok(index)),
                        Ok(_) => None,
                        Err(error) => Some(Err(error)),
                    });
            let index = matching
                .next()
                .transpose()?
                .context("File predefined instance disappeared")?;
            ensure!(
                matching.next().is_none(),
                "File predefined instance is ambiguous"
            );
            original.remove(index);
        }
        if let Some(seed) = &transition.seed {
            let definition = super::tables::definition(&schema, &table.definition)?;
            let inserted = super::tables::initial_records(&definition, Some(seed))?;
            ensure!(inserted.len() == 1, "File ScheduledJob seed is not one row");
            original.extend(inserted);
        }
        transition.require_postimage(typed(table, &original)?)?;
        if transition.changed() {
            mutations.retained.push((name, original));
        }
    }
    Ok(mutations)
}

#[derive(Default)]
pub(super) struct JobMutations {
    pub(super) created: Vec<(TableDefinition, Vec<Row>)>,
    retained: Vec<(String, Vec<Row>)>,
    dropped: Vec<String>,
}
impl JobMutations {
    pub(super) fn mutations(&self) -> Vec<Mutation<'_>> {
        self.created
            .iter()
            .map(|(definition, rows)| Mutation::Define { definition, rows })
            .chain(
                self.retained
                    .iter()
                    .map(|(table, rows)| Mutation::Rows { table, rows }),
            )
            .chain(self.dropped.iter().map(|table| Mutation::Drop { table }))
            .collect()
    }
}
