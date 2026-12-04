//! Retained generated enumeration ordinals, written in the same exclusive
//! transaction as configuration/cache publication and recovery.
use anyhow::{Result, ensure};
use ibcmd_restructure::{postgres::Renderer, schema::DbSchema};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use super::{PgConnection, context::PhysicalContext, physical, query_on};
use crate::{
    portable::{PublicationPlan, enum_reference},
    snapshot::ConfigurationSnapshot,
    sql::SqlParam,
};

pub(super) fn changed_names(changes: &[EnumOrderTransition]) -> Vec<String> {
    changes
        .iter()
        .map(|change| change.before.table().to_ascii_lowercase())
        .collect()
}

pub(super) fn has_reduction(changes: &[EnumOrderTransition]) -> Result<bool> {
    let mut reduced = false;
    for change in changes {
        reduced |= !change.removed_references()?.is_empty();
    }
    Ok(reduced)
}

pub(super) fn reference_tables(
    schema: &[u8],
    changes: &[EnumOrderTransition],
) -> Result<Vec<enum_reference::ReferenceTable>> {
    if !has_reduction(changes)? {
        return Ok(Vec::new());
    }
    enum_reference::plan(&DbSchema::parse(schema)?, changes)
}

pub(super) fn verify(
    connection: &mut PgConnection,
    changes: &[EnumOrderTransition],
    context: &PhysicalContext,
    renderer: &Renderer,
    postimage: bool,
) -> Result<()> {
    physical::verify_metadata(connection, &context.enum_order_preimages(changes)?)?;
    for change in changes {
        change.ordinal_maps()?;
        let group = if postimage {
            &change.after
        } else {
            &change.before
        };
        physical::verify_created_definition(connection, group.definition(), renderer)?;
        physical::verify_initial_records(connection, group, renderer)?;
    }
    Ok(())
}

pub(super) fn prepare(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    context: &PhysicalContext,
    renderer: &Renderer,
) -> Result<()> {
    let changes = plan.enum_order_transitions();
    if changes.is_empty() {
        return Ok(());
    }
    ensure!(
        source.published_schema == plan.output().published_schema
            && plan.structural_plan().is_none()
            && plan.created_tables().is_empty()
            && plan.initial_rows().is_empty()
            && plan.existing_initial_rows().is_empty()
            && plan.scheduled_job_transitions().is_empty()
            && plan
                .registration_transition()
                .is_none_or(|transition| !transition.changed()),
        "Enum order mixes an unrelated publication strategy"
    );
    verify(connection, changes, context, renderer, false)
}

/// The ByOrder uniqueness key includes the reference identity. Update only
/// the changed ordinal for that exact old reference/ordinal pair. Insert new
/// identities and remove only the proved missing ones. Dependent tables are
/// admitted and migrated before this executor; recovery validates both sides.
pub(super) fn execute(
    connection: &mut PgConnection,
    changes: &[EnumOrderTransition],
    renderer: &Renderer,
    reverse: bool,
) -> Result<()> {
    for change in changes {
        let (old, new) = change.ordinal_maps()?;
        let (before, after) = if reverse { (new, old) } else { (old, new) };
        let group = &change.before;
        let [id, order] = group.columns() else {
            anyhow::bail!("Enum order columns differ")
        };
        let relation = physical::qualified(&group.table().to_ascii_lowercase())?;
        let id = renderer.identifier(&id.name)?;
        let ordinal = renderer.identifier(&order.name)?;
        let ty = renderer.column_type(order)?;
        let sql = format!(
            "UPDATE {relation} SET {ordinal}=$1::{ty} WHERE {id}=$2 AND {ordinal}=$3::{ty} RETURNING {id}"
        );
        let delete =
            format!("DELETE FROM {relation} WHERE {id}=$1 AND {ordinal}=$2::{ty} RETURNING {id}");
        let insert =
            format!("INSERT INTO {relation} ({id},{ordinal}) VALUES ($1,$2::{ty}) RETURNING {id}");
        for (reference, old) in &before {
            let next = after.get(reference);
            if next == Some(old) {
                continue;
            }
            crate::cancel::check()?;
            let old = old.to_string();
            let next_text = next.map(u64::to_string);
            let mut count = 0;
            let (statement, params) = if let Some(next) = &next_text {
                (
                    sql.as_str(),
                    vec![
                        SqlParam::Text(next),
                        SqlParam::Binary(reference),
                        SqlParam::Text(&old),
                    ],
                )
            } else {
                (
                    delete.as_str(),
                    vec![SqlParam::Binary(reference), SqlParam::Text(&old)],
                )
            };
            query_on(connection, statement, &params, &mut |mut row| {
                ensure!(
                    row.take_binary(0)?.as_slice() == reference.as_slice(),
                    "Enum order update returned a different identity"
                );
                count += 1;
                Ok(())
            })?;
            ensure!(
                count == 1,
                "Enum order update did not match the complete bound row"
            );
        }
        for (reference, ordinal) in after.iter().filter(|(id, _)| !before.contains_key(*id)) {
            crate::cancel::check()?;
            let ordinal = ordinal.to_string();
            let mut count = 0;
            query_on(
                connection,
                &insert,
                &[SqlParam::Binary(reference), SqlParam::Text(&ordinal)],
                &mut |mut row| {
                    ensure!(
                        row.take_binary(0)?.as_slice() == reference.as_slice(),
                        "Enum insertion returned a different identity"
                    );
                    count += 1;
                    Ok(())
                },
            )?;
            ensure!(
                count == 1,
                "Enum insertion did not return the single new bound row"
            );
        }
    }
    Ok(())
}
