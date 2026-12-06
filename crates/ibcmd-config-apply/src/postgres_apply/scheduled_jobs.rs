//! Ordinary retained job rows are read and mutated in the publication
//! transaction, with complete row and physical relation postconditions.

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    scheduled_jobs::JobLayout,
    schema::SqlType,
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::{Deserialize, Serialize};

use super::{PgConnection, Renderer, physical, query_on};
use crate::{
    portable::{check_change, scheduled_jobs as jobs},
    snapshot::ConfigurationSnapshot,
    sql::SqlParam,
};

pub(super) fn rows(
    connection: &mut PgConnection,
    table: &jobs::Table,
    renderer: &Renderer,
) -> Result<Vec<Vec<InitialValue>>> {
    physical::verify_created_definition(connection, &table.definition, renderer)?;
    let names = table
        .definition
        .columns
        .iter()
        .map(|column| {
            let name = renderer.identifier(&column.name)?;
            Ok(match column.sql_type {
                SqlType::Binary(16) | SqlType::VarBinaryMax => name,
                SqlType::Boolean | SqlType::Numeric(_, 0) | SqlType::NVarChar(_) => {
                    format!("{name}::text")
                }
                SqlType::DateTime2 => format!("to_char({name}, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')"),
                _ => anyhow::bail!("unmeasured PostgreSQL ScheduledJob column type"),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let relation = physical::qualified(&table.definition.name.to_ascii_lowercase())?;
    let mut rows = Vec::new();
    query_on(
        connection,
        &format!("SELECT {} FROM {relation}", names.join(",")),
        &[],
        &mut |mut row| {
            crate::cancel::check()?;
            use InitialValue as V;
            let values = table
                .definition
                .columns
                .iter()
                .enumerate()
                .map(|(index, column)| {
                    Ok(match column.sql_type {
                        SqlType::Binary(16) => {
                            V::Binary16(row.take_binary(index)?.as_slice().try_into()?)
                        }
                        SqlType::VarBinaryMax => V::Blob(row.take_binary(index)?),
                        SqlType::NVarChar(_) => V::Text(row.take_text(index)?),
                        SqlType::Boolean => V::Boolean(row.take_text(index)?.parse()?),
                        SqlType::Numeric(_, 0) => {
                            V::UnsignedDecimal(row.take_text(index)?.parse()?)
                        }
                        SqlType::DateTime2 => {
                            let date = InitialDateTime::from_sql_clock(&row.take_text(index)?)?;
                            if date == InitialDateTime::new([1, 1, 1, 0, 0, 0])? {
                                V::EmptyDateTime
                            } else {
                                V::DateTime(date)
                            }
                        }
                        _ => anyhow::bail!("unmeasured PostgreSQL ScheduledJob column type"),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            rows.push(values);
            Ok(())
        },
    )?;
    Ok(rows)
}

pub(super) fn read(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    inventory: &std::collections::BTreeSet<String>,
) -> Result<Option<jobs::Census>> {
    let verdict = check_change(source, profile)?;
    let Some(proof) = jobs::prove(source, profile, &verdict)? else {
        return Ok(None);
    };
    let tables = jobs::tables(source, &proof)?;
    let renderer = Renderer::new(physical::identifier_bound(connection)?)?;
    Ok(Some(jobs::Census::read(
        source,
        tables,
        inventory.iter().map(String::as_str),
        |table| rows(connection, table, &renderer),
    )?))
}

pub(super) fn changed_names(transitions: &[jobs::Transition]) -> Vec<String> {
    transitions
        .iter()
        .filter(|transition| transition.changed() && !transition.table.dropped())
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect()
}

pub(super) fn retained_changed_names(transitions: &[jobs::Transition]) -> Vec<String> {
    transitions
        .iter()
        .filter(|transition| {
            transition.changed() && !transition.table.created() && !transition.table.dropped()
        })
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect()
}
pub(super) fn created_names(transitions: &[jobs::Transition]) -> Vec<String> {
    transitions
        .iter()
        .filter(|transition| transition.table.created())
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect()
}
pub(super) fn dropped_names(transitions: &[jobs::Transition]) -> Vec<String> {
    transitions
        .iter()
        .filter(|transition| transition.table.dropped())
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect()
}
pub(super) fn has_membership(transitions: &[jobs::Transition]) -> bool {
    transitions
        .iter()
        .any(|transition| transition.table.created() || transition.table.dropped())
}

/// Before destructive publication, prove the exact live relation can be
/// reconstructed by the same typed DDL used during recovery. Do not drop an
/// unrepresented custom catalog property merely because rows are typed.
pub(super) fn witness_dropped(
    connection: &mut PgConnection,
    transitions: &[jobs::Transition],
    renderer: &Renderer,
) -> Result<()> {
    for transition in transitions
        .iter()
        .filter(|transition| transition.table.dropped())
    {
        let definition = &transition.table.definition;
        let facts = super::shape::read(connection, definition)?;
        super::shape::witness_created(connection, definition, &facts, renderer)?;
    }
    Ok(())
}

fn create(
    connection: &mut PgConnection,
    table: &jobs::Table,
    records: Option<&InitialTableRows>,
    renderer: &Renderer,
) -> Result<()> {
    for statement in renderer.create_table(&table.definition, "NG")? {
        connection.query(&statement, &mut |_| Ok(()))?;
    }
    if let Some(records) = records {
        physical::insert_initial_records(connection, records, renderer, "NG")?;
    }
    for statement in renderer.publish_generation(&table.definition, "NG")? {
        connection.query(&statement, &mut |_| Ok(()))?;
    }
    Ok(())
}
fn drop_table(connection: &mut PgConnection, table: &jobs::Table) -> Result<()> {
    connection.query(
        &format!(
            "DROP TABLE {}",
            physical::qualified(&table.definition.name.to_ascii_lowercase())?
        ),
        &mut |_| Ok(()),
    )
}

fn delete(
    connection: &mut PgConnection,
    table: &jobs::Table,
    id: &[u8; 16],
    renderer: &Renderer,
) -> Result<()> {
    let relation = physical::qualified(&table.definition.name.to_ascii_lowercase())?;
    let column =
        renderer.identifier(&table.definition.columns[table.column(JobLayout::ID)?].name)?;
    let mut count = 0;
    query_on(
        connection,
        &format!("DELETE FROM {relation} WHERE {column}=$1::bytea RETURNING {column}"),
        &[SqlParam::Binary(id)],
        &mut |mut row| {
            ensure!(
                row.take_binary(0)?.as_slice() == id,
                "PostgreSQL ScheduledJob delete changed identity"
            );
            count += 1;
            Ok(())
        },
    )?;
    ensure!(
        count == 1,
        "PostgreSQL ScheduledJob delete did not target exactly one runtime instance"
    );
    Ok(())
}

pub(super) fn execute(
    connection: &mut PgConnection,
    transitions: &[jobs::Transition],
    renderer: &Renderer,
) -> Result<()> {
    for transition in transitions {
        if transition.table.created() {
            ensure!(
                !physical::relations(connection)?
                    .contains(&transition.table.definition.name.to_ascii_lowercase()),
                "new ScheduledJob relation already exists"
            );
            transition.require_preimage(Vec::new())?;
        } else {
            transition.require_preimage(rows(connection, &transition.table, renderer)?)?;
        }
    }
    for transition in transitions {
        if transition.table.created() {
            create(
                connection,
                &transition.table,
                transition.seed.as_ref(),
                renderer,
            )?;
            continue;
        }
        if transition.table.dropped() {
            drop_table(connection, &transition.table)?;
            continue;
        }
        if let Some(id) = transition.removed {
            delete(connection, &transition.table, &id, renderer)?;
        }
        if let Some(seed) = &transition.seed {
            physical::insert_initial_records(connection, seed, renderer, "")?;
        }
    }
    verify(connection, transitions, renderer)
}

pub(super) fn verify(
    connection: &mut PgConnection,
    transitions: &[jobs::Transition],
    renderer: &Renderer,
) -> Result<()> {
    for transition in transitions {
        if transition.table.dropped() {
            ensure!(
                !physical::relations(connection)?
                    .contains(&transition.table.definition.name.to_ascii_lowercase()),
                "removed ScheduledJob relation remains"
            );
            transition.require_postimage(Vec::new())?;
        } else {
            transition.require_postimage(rows(connection, &transition.table, renderer)?)?;
        }
    }
    Ok(())
}

pub(super) fn restore(
    connection: &mut PgConnection,
    transitions: &[jobs::Transition],
    renderer: &Renderer,
) -> Result<()> {
    verify(connection, transitions, renderer)?;
    for transition in transitions {
        if transition.table.created() {
            drop_table(connection, &transition.table)?;
            transition.require_preimage(Vec::new())?;
            continue;
        }
        if transition.table.dropped() {
            let records = if transition.before.is_empty() {
                None
            } else {
                Some(InitialTableRows::new(
                    &transition.table.definition,
                    transition.before.clone(),
                )?)
            };
            create(connection, &transition.table, records.as_ref(), renderer)?;
            transition.require_preimage(rows(connection, &transition.table, renderer)?)?;
            continue;
        }
        if transition.seed.is_some() {
            let new = transition
                .after
                .iter()
                .filter(|row| !transition.before.contains(row))
                .collect::<Vec<_>>();
            let [row] = new.as_slice() else {
                anyhow::bail!("PostgreSQL ScheduledJob recovery seed census differs");
            };
            delete(
                connection,
                &transition.table,
                &transition.table.id(row)?,
                renderer,
            )?;
        }
        if transition.removed.is_some() {
            let old = transition
                .before
                .iter()
                .filter(|row| !transition.after.contains(row))
                .collect::<Vec<_>>();
            let [row] = old.as_slice() else {
                anyhow::bail!("PostgreSQL ScheduledJob recovery removal census differs");
            };
            let records =
                InitialTableRows::new(&transition.table.definition, vec![(*row).clone()])?;
            physical::insert_initial_records(connection, &records, renderer, "")?;
        }
        transition.require_preimage(rows(connection, &transition.table, renderer)?)?;
    }
    Ok(())
}

/// Artifact carries exact old scalar values, but the configuration stage
/// independently reconstructs owner/schema/desired membership and seed.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Preimage {
    table: String,
    rows: Vec<Vec<InitialValue>>,
}

pub(super) fn preimages(transitions: &[jobs::Transition]) -> Vec<Preimage> {
    transitions
        .iter()
        .map(|transition| Preimage {
            table: transition.table.definition.name.to_ascii_lowercase(),
            rows: transition.before.clone(),
        })
        .collect()
}

pub(super) fn replan(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    inventory: &std::collections::BTreeSet<String>,
    preimages: &[Preimage],
) -> Result<Vec<jobs::Transition>> {
    let verdict = check_change(source, profile)?;
    let proof = jobs::prove(source, profile, &verdict)?
        .context("recovery source is not a retained ScheduledJob transition")?;
    let tables = jobs::tables(source, &proof)?;
    ensure!(
        preimages.len() == tables.len(),
        "ScheduledJob recovery table census differs"
    );
    for table in &tables {
        let matching = preimages
            .iter()
            .filter(|entry| entry.table == table.definition.name.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let [entry] = matching.as_slice() else {
            anyhow::bail!("ScheduledJob recovery table preimage missing or ambiguous")
        };
        ensure!(
            !table.created() || entry.rows.is_empty(),
            "new ScheduledJob recovery has unexpected preimage rows"
        );
    }
    let census = jobs::Census::read(
        source,
        tables,
        inventory.iter().map(String::as_str),
        |table| {
            let matching = preimages
                .iter()
                .filter(|before| before.table == table.definition.name.to_ascii_lowercase())
                .collect::<Vec<_>>();
            let [before] = matching.as_slice() else {
                anyhow::bail!("ScheduledJob recovery preimage missing or duplicated");
            };
            Ok(before.rows.clone())
        },
    )?;
    let generation = source
        .validate()?
        .staged
        .context("ScheduledJob recovery stage missing")?
        .generation;
    census.plan(source, &proof, generation)
}

#[cfg(test)]
pub(crate) fn prove_recovery_roundtrip(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    transitions: &[jobs::Transition],
) -> Result<()> {
    let inventory = transitions
        .iter()
        .filter(|transition| !transition.table.created())
        .map(|transition| transition.table.definition.name.to_ascii_lowercase())
        .collect();
    let packed = serde_json::to_vec(&preimages(transitions))?;
    let decoded = serde_json::from_slice::<Vec<Preimage>>(&packed)?;
    let replay = replan(source, profile, &inventory, &decoded)?;
    ensure!(
        transitions.len() == replay.len(),
        "ScheduledJob recovery census cardinality drifted"
    );
    for (before, after) in transitions.iter().zip(&replay) {
        ensure!(
            before.table == after.table
                && before.before == after.before
                && before.after == after.after
                && before.seed == after.seed
                && before.removed == after.removed,
            "ScheduledJob recovery did not reproduce exact typed transition"
        );
    }
    let mut missing = decoded.clone();
    missing.pop();
    ensure!(
        replan(source, profile, &inventory, &missing).is_err(),
        "recovery accepted incomplete ScheduledJob preimage"
    );
    Ok(())
}
