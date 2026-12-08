//! Exact ordinal update of one retained generated Enum with no DDL.
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::Renderer,
    schema::SqlType,
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;
use uuid::Uuid;

use super::{PgConnection, context, physical, populated, recovery};
use crate::{
    portable::{self, PublicationPlan},
    snapshot::{
        ConfigurationSnapshot, StoredTimestamp,
        postgres::{LockedSnapshot, ordinary_public_relation_ids, read},
    },
    sql::{
        SqlParam,
        postgres::{PgClient, TransactionStatus},
    },
};

pub(super) struct Permutation<'a> {
    transition: &'a EnumOrderTransition,
    name: String,
    before: Ordinals,
    after: Ordinals,
}

pub(super) fn recover(client: &PgClient, artifact: &Path) -> Result<()> {
    let saved = recovery::load_enum(artifact)?;
    client.with_session(|connection| {
        saved.context.require_database(connection)?;
        let admitted = ordinary_public_relation_ids(connection, TransactionStatus::Idle)?;
        ensure!(
            admitted == saved.admission.relations,
            "PostgreSQL Enum recovery relation identities changed"
        );
        let mut transaction = LockedSnapshot::begin_with_bound_inventory(connection, &admitted)?;
        let (current, connection) = transaction.source_and_connection()?;
        saved.context.require_database(connection)?;
        physical::canonical_output(connection)?;
        physical::require_initial_extensions(connection)?;
        populated::require_resolved_generation(connection)?;
        ensure!(
            physical::require_core_layout(connection)? == saved.context.core,
            "PostgreSQL Enum recovery core layout changed"
        );
        let context = context::PhysicalContext::read(
            connection,
            saved.context.profile(),
            &saved.context.inventory,
            &saved.context.core,
            &saved.context.preserved,
        )?
        .with_build(saved.context.build())?;
        let change = context
            .change(connection, &saved.source)?
            .with_structural_build(Some(saved.context.build()))
            .with_postgres_enum_order(Uuid::from_bytes(saved.admission.mobile_generation));
        let clock = StoredTimestamp::PostgreSql(saved.admission.clock);
        let plan = portable::plan_change(&saved.source, &change, &clock)?;
        plan.require_context_binding(&saved.context.binding(&saved.source)?)?;
        ensure!(
            plan.output().fingerprint()? == saved.output_fingerprint
                && current.fingerprint()? == saved.output_fingerprint,
            "PostgreSQL Enum recovery configuration postimage changed"
        );
        let permutation = Permutation::from_plan(&saved.source, &plan)?
            .context("PostgreSQL Enum artifact has no retained permutation")?;
        let mut expected = saved.context.preserved.clone();
        let projected = expected
            .iter_mut()
            .find(|table| table.name == permutation.name())
            .context("PostgreSQL Enum artifact is missing the preserved table")?;
        projected.require_same_layout(&saved.postimage)?;
        *projected = saved.postimage;
        ensure!(
            physical::preserved(connection, &saved.context.inventory)? == expected,
            "PostgreSQL Enum recovery physical postimage changed"
        );
        let renderer = Renderer::new(physical::identifier_bound(connection)?)?;
        permutation.verify(connection, &renderer, true)?;
        physical::validate_write(current, &saved.source)?;
        permutation.execute(connection, &renderer, true)?;
        physical::write(connection, current, &saved.source)?;
        transaction.commit(|connection, _| {
            ensure!(
                read(connection)? == saved.source,
                "PostgreSQL Enum recovery differs from the exact staged preimage"
            );
            saved.context.require_database(connection)?;
            ensure!(
                physical::require_core_layout(connection)? == saved.context.core
                    && ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)?
                        == admitted,
                "PostgreSQL Enum recovery changed physical layout or relation identities"
            );
            physical::verify_preserved(connection, &saved.context.preserved)?;
            permutation.verify(connection, &renderer, false)
        })
    })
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
            "UPDATE {relation} SET {ordinal}=$1::{ty} WHERE {id}=$2 AND {ordinal}=$3::{ty}"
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
            physical::write_command(
                connection,
                &sql,
                &[
                    SqlParam::Text(&next),
                    SqlParam::Binary(reference),
                    SqlParam::Text(&old),
                ],
                "UPDATE 1",
            )?;
        }
        Ok(())
    }
}
