//! Pure shared planning over an explicitly selected retained synthetic PG clone.
use super::*;
use crate::portable::{ChangeContext, plan_change};
use crate::sql::postgres::PgTarget;
use ibcmd_restructure::service_cache::rows as service_rows;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;

mod index_legacy;

#[test]
#[ignore = "requires an explicitly selected owned native-reference clone with a genuine S1 stage"]
fn shared_structural_plan_binds_native_inputs_and_complete_cache_header_policy() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target);
    let before = client.with_session(read)?.fingerprint()?;
    client.with_session(|connection| {
        let discovered = physical::relations(connection)?;
        let names = discovered.iter().map(String::as_str).collect::<Vec<_>>();
        let mut transaction = LockedSnapshot::begin_with_full_inventory(connection, &names)?;
        physical::require_core_layout(transaction.connection())?;
        physical::require_initial_extensions(transaction.connection())?;
        let preserved = physical::preserved(transaction.connection(), &discovered)?;
        let profile = if std::env::var("IBCMD_RS_PG_TEST_PROFILE")? == "83" {
            BootstrapProfile::Platform83
        } else {
            BootstrapProfile::Platform85
        };
        let physical =
            PhysicalContext::read(transaction.connection(), profile, &discovered, &preserved)?;
        let now = clock(transaction.connection())?;
        let (source, connection) = transaction.snapshot_connection();
        let context = physical.change(connection, source)?;
        let binding = physical.binding(source)?;
        let plan = plan_change(source, &context, &now)?;
        let structure = plan
            .structural_plan()
            .expect("the complete original engine Plan must remain inspectable");
        ensure!(!structure.objects.is_empty() && structure.tables().next().is_some());
        ensure!(
            structure
                .objects
                .iter()
                .any(|object| !object.additions.is_empty())
        );
        ensure!(
            structure
                .caches
                .iter()
                .any(|row| row.row_name == service_rows::REGISTRY)
        );
        ensure!(
            structure
                .caches
                .iter()
                .any(|row| row.row_name == service_rows::XDTO)
        );
        ensure!(plan.output().published_schema == structure.new_schema);
        let main = plan
            .output()
            .schema_storage
            .iter()
            .find(|r| r.id == 0)
            .unwrap();
        ensure!(
            main.current_schema == structure.new_schema
                && main.status == crate::restructure::storage::STATUS_IDLE
        );
        ensure!(plan.output().staged.is_empty());
        for staged in source
            .staged
            .iter()
            .filter(|r| !r.name.eq_ignore_ascii_case("deleted"))
        {
            ensure!(
                plan.output().active.contains(staged),
                "stage header or payload was changed"
            );
        }
        for (name, bytes, recreate) in [
            ("DBNames", &structure.new_names_row, false),
            (
                "DBNamesVersion-DBNames",
                &structure.names_version_row,
                false,
            ),
        ]
        .into_iter()
        .chain(
            structure
                .caches
                .iter()
                .map(|cache| (cache.row_name.as_str(), &cache.row, cache.set_creation)),
        ) {
            let old = source
                .params
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(name) && r.part == 0)
                .unwrap();
            let updated = plan
                .output()
                .params
                .iter()
                .filter(|r| r.name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            ensure!(
                updated
                    .iter()
                    .flat_map(|r| r.bytes.iter().copied())
                    .collect::<Vec<_>>()
                    == *bytes
            );
            ensure!(
                updated[0].creation
                    == if recreate {
                        now.clone()
                    } else {
                        old.creation.clone()
                    }
            );
            ensure!(updated[0].modified == now && updated[0].attributes == old.attributes);
        }
        plan.require_source(source)?;
        plan.require_context_binding(&binding)?;
        ensure!(
            plan.require_context_binding("a different physical publication identity")
                .is_err()
        );
        ensure!(plan.require_no_structural_operations().is_err());
        let missing = ChangeContext::verified(source, binding, profile, false)?;
        ensure!(plan_change(source, &missing, &now).is_err());
        let mut stale = source.clone();
        stale.params[0].attributes ^= 0x10000;
        ensure!(plan.require_source(&stale).is_err());
        ensure!(plan_change(&stale, &context, &now).is_err());
        let mut stale_schema = source.clone();
        stale_schema.published_schema.push(b' ');
        stale_schema
            .schema_storage
            .iter_mut()
            .find(|r| r.id == 0)
            .unwrap()
            .current_schema
            .push(b' ');
        ensure!(plan.require_source(&stale_schema).is_err());
        // This test deliberately publishes nothing; RAII rolls back the read
        // transaction and the public backend guard separately refuses this Plan.
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    Ok(())
}
