//! Exact ordinal update of one retained generated Enum with no DDL.
use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::Renderer,
    schema::SqlType,
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use super::{PgConnection, physical};
use crate::{portable::PublicationPlan, snapshot::ConfigurationSnapshot, sql::SqlParam};

pub(super) struct Permutation<'a> {
    transition: &'a EnumOrderTransition,
    name: String,
    before: Ordinals,
    after: Ordinals,
}

type Ordinals = BTreeMap<[u8; 16], u64>;

fn ordinals(group: &InitialTableRows) -> Result<Ordinals> {
    group.validate(group.definition())?;
    let [id, order] = group.columns() else {
        bail!("Enum order record width differs");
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
            bail!("Enum order typed row differs");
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

impl<'a> Permutation<'a> {
    pub(super) fn from_plan(
        source: &ConfigurationSnapshot,
        plan: &'a PublicationPlan,
    ) -> Result<Option<Self>> {
        let Some(transition) = plan.enum_order() else {
            return Ok(None);
        };
        ensure!(
            source.published_schema == plan.output().published_schema
                && source.schema_storage == plan.output().schema_storage
                && plan.structural_plan().is_none()
                && plan.created_tables().is_empty()
                && plan.initial_rows().is_empty()
                && transition.before.definition() == transition.after.definition(),
            "PostgreSQL Enum permutation changes physical schema"
        );
        let before = ordinals(&transition.before)?;
        let after = ordinals(&transition.after)?;
        ensure!(
            before.keys().eq(after.keys()) && before != after,
            "PostgreSQL Enum order requires a retained permutation"
        );
        Ok(Some(Self {
            name: transition.before.table().to_ascii_lowercase(),
            transition,
            before,
            after,
        }))
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn verify(
        &self,
        connection: &mut PgConnection,
        renderer: &Renderer,
        postimage: bool,
    ) -> Result<()> {
        let group = if postimage {
            &self.transition.after
        } else {
            &self.transition.before
        };
        physical::verify_created(connection, group.definition(), renderer, Some(group))
            .with_context(|| format!("verify complete PostgreSQL Enum rows in {}", self.name))
    }

    pub(super) fn execute(
        &self,
        connection: &mut PgConnection,
        renderer: &Renderer,
        reverse: bool,
    ) -> Result<()> {
        let group = &self.transition.before;
        let [id, order] = group.columns() else {
            bail!("Enum order columns differ");
        };
        let relation = physical::qualified(&self.name)?;
        let id = renderer.identifier(&id.name)?;
        let ordinal = renderer.identifier(&order.name)?;
        let ty = renderer.column_type(order)?;
        let sql = format!(
            "UPDATE {relation} SET {ordinal}=$1::{ty} WHERE {id}=$2 AND {ordinal}=$3::{ty} RETURNING {id}"
        );
        let (before, after) = if reverse {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        // ByOrder includes the reference identity. Each row is matched by
        // both its identity and its old ordinal; no relation is replaced.
        for (reference, old) in before {
            let next = after[reference];
            if *old == next {
                continue;
            }
            crate::cancel::check()?;
            let old = old.to_string();
            let next = next.to_string();
            let mut matched = false;
            physical::query_on(
                connection,
                &sql,
                &[
                    SqlParam::Text(&next),
                    SqlParam::Binary(reference),
                    SqlParam::Text(&old),
                ],
                &mut |mut row| {
                    ensure!(
                        !matched && row.take_binary(0)?.as_slice() == reference,
                        "PostgreSQL Enum order update matched a different row"
                    );
                    matched = true;
                    Ok(())
                },
            )?;
            ensure!(matched, "PostgreSQL Enum order update lost the bound row");
        }
        Ok(())
    }
}
