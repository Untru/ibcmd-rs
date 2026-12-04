//! Retained generated enumeration ordinals, written in the same exclusive
//! transaction as configuration/cache publication and recovery.
use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::Renderer,
    schema::SqlType,
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use super::{PgConnection, context::PhysicalContext, physical, query_on};
use crate::{portable::PublicationPlan, snapshot::ConfigurationSnapshot, sql::SqlParam};

pub(super) fn changed_names(changes: &[EnumOrderTransition]) -> Vec<String> {
    changes
        .iter()
        .map(|change| change.before.table().to_ascii_lowercase())
        .collect()
}

type Ordinals = BTreeMap<[u8; 16], u64>;

fn ordinals(group: &InitialTableRows) -> Result<Ordinals> {
    group.validate(group.definition())?;
    let [id, order] = group.columns() else {
        anyhow::bail!("Enum order record width differs")
    };
    ensure!(
        id.sql_type == SqlType::Reference
            && order.sql_type == SqlType::Numeric(10, 0)
            && !id.nullable
            && !order.nullable,
        "Enum order typed columns differ"
    );
    let mut values = BTreeMap::new();
    for row in group.rows() {
        let [
            InitialValue::Reference(id),
            InitialValue::UnsignedDecimal(ordinal),
        ] = row.as_slice()
        else {
            anyhow::bail!("Enum order typed row differs")
        };
        ensure!(
            values.insert(*id, *ordinal).is_none(),
            "duplicate Enum reference"
        );
    }
    let mut order = values.values().copied().collect::<Vec<_>>();
    order.sort_unstable();
    ensure!(
        order.into_iter().eq(0..u64::try_from(values.len())?),
        "Enum ordinal census differs"
    );
    Ok(values)
}

fn bind(change: &EnumOrderTransition) -> Result<(Ordinals, Ordinals)> {
    ensure!(
        change.before.definition() == change.after.definition(),
        "Enum transition changes physical schema"
    );
    let before = ordinals(&change.before)?;
    let after = ordinals(&change.after)?;
    ensure!(
        before.keys().eq(after.keys()) && before != after,
        "Enum transition is not a retained permutation"
    );
    Ok((before, after))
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
        bind(change)?;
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
/// the changed ordinal for that exact old reference/ordinal pair. Do not
/// replace, delete or introduce any application records or relation objects.
pub(super) fn execute(
    connection: &mut PgConnection,
    changes: &[EnumOrderTransition],
    renderer: &Renderer,
    reverse: bool,
) -> Result<()> {
    for change in changes {
        let (old, new) = bind(change)?;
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
        for (reference, old) in before {
            let next = after[&reference];
            if old == next {
                continue;
            }
            crate::cancel::check()?;
            let old = old.to_string();
            let next = next.to_string();
            let mut count = 0;
            query_on(
                connection,
                &sql,
                &[
                    SqlParam::Text(&next),
                    SqlParam::Binary(&reference),
                    SqlParam::Text(&old),
                ],
                &mut |mut row| {
                    ensure!(
                        row.take_binary(0)?.as_slice() == reference,
                        "Enum order update returned a different identity"
                    );
                    count += 1;
                    Ok(())
                },
            )?;
            ensure!(
                count == 1,
                "Enum order update did not match the complete bound row"
            );
        }
    }
    Ok(())
}
