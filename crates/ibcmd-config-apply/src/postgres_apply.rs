//! Own PostgreSQL first publication. Configuration semantics come only from
//! `portable`; this adapter owns physical locks, writes and postconditions.

mod physical;
mod recovery;

use std::path::PathBuf;

use anyhow::{Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;
use serde::Serialize;

use crate::portable;
use crate::snapshot::{
    StoredTimestamp,
    postgres::{LockedSnapshot, read},
};
use crate::sql::postgres::{PgClient, PgConnection, query_on};

#[derive(Clone, Debug)]
pub struct Options {
    pub bootstrap: BootstrapOptions,
    /// Parent for a new immutable recovery directory, not a database dump.
    pub recovery_root: PathBuf,
    pub rehearse: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub backend: &'static str,
    pub executed: bool,
    pub rehearsal: bool,
    pub nothing_to_apply: bool,
    pub generation: Option<String>,
    pub active_rows: usize,
    pub params_rows: usize,
    pub files_rows: usize,
    pub created_tables: usize,
    pub recovery_dir: Option<PathBuf>,
}

pub fn apply(client: &PgClient, options: &Options) -> Result<Report> {
    client.with_session(|connection| {
        // Discovery precedes BEGIN. The transaction locks every existing
        // public table before its first SELECT and binds its actual inventory.
        let discovered = physical::relations(connection)?;
        let names = discovered.iter().map(String::as_str).collect::<Vec<_>>();
        let mut transaction = LockedSnapshot::begin_with_full_inventory(connection, &names)?;
        ensure!(
            physical::relations(transaction.connection())? == discovered,
            "PostgreSQL relation inventory changed before apply"
        );
        transaction.snapshot().validate()?;
        let mut report = Report {
            backend: "postgres-own-first-apply",
            executed: false,
            rehearsal: options.rehearse,
            nothing_to_apply: transaction.snapshot().staged.is_empty(),
            generation: None,
            active_rows: transaction.snapshot().active.len(),
            params_rows: transaction.snapshot().params.len(),
            files_rows: transaction.snapshot().files.len(),
            created_tables: 0,
            recovery_dir: None,
        };
        if report.nothing_to_apply {
            transaction.commit(|_, _| Ok(()))?;
            return Ok(report);
        }
        physical::require_initial_extensions(transaction.connection())?;
        physical::require_core_layout(transaction.connection())?;
        let preserved = physical::preserved(transaction.connection(), &discovered)?;
        let clock = clock(transaction.connection())?;
        let plan = portable::plan_first(transaction.snapshot(), &options.bootstrap, &clock)?;
        plan.require_source(transaction.snapshot())?;
        let bound = physical::identifier_bound(transaction.connection())?;
        let renderer = Renderer::new(bound)?;
        for table in plan.created_tables() {
            ensure!(
                !discovered.contains(&table.name.to_ascii_lowercase()),
                "planned PostgreSQL table already exists: {}",
                table.name
            );
            renderer.create_table(table, "NG")?;
        }
        // This complete artifact is durable before DDL or row publication.
        let recovery = recovery::save(
            &options.recovery_root,
            transaction.snapshot(),
            &plan,
            &preserved,
        )?;
        report.recovery_dir = Some(recovery.clone());
        report.generation = Some(plan.generation().to_string());
        report.created_tables = plan.created_tables().len();
        for table in plan.created_tables() {
            crate::cancel::check()?;
            for statement in renderer
                .create_table(table, "NG")?
                .into_iter()
                .chain(renderer.publish_generation(table, "NG")?)
            {
                transaction
                    .connection()
                    .query(&statement, &mut |_| Ok(()))?;
            }
        }
        physical::write(transaction.connection(), plan.output())?;
        verify(transaction.connection(), &plan, &preserved, &renderer)?;
        let created = plan
            .created_tables()
            .iter()
            .map(|t| physical::state(transaction.connection(), &t.name.to_ascii_lowercase()))
            .collect::<Result<Vec<_>>>()?;
        recovery::seal(&recovery, &created)?;
        report.active_rows = plan.output().active.len();
        report.params_rows = plan.output().params.len();
        report.files_rows = plan.output().files.len();
        if options.rehearse {
            drop(transaction);
        } else {
            transaction.commit(|connection, _| verify(connection, &plan, &preserved, &renderer))?;
            report.executed = true;
        }
        Ok(report)
    })
}

fn clock(connection: &mut PgConnection) -> Result<StoredTimestamp> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT to_char(LOCALTIMESTAMP(0), 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')",
        &[],
        &mut |mut row| {
            values.push(row.take_text(0)?);
            Ok(())
        },
    )?;
    ensure!(
        values.len() == 1,
        "PostgreSQL publication clock returned no value"
    );
    Ok(StoredTimestamp::PostgreSql(values.remove(0)))
}

fn verify(
    connection: &mut PgConnection,
    plan: &portable::PublicationPlan,
    preserved: &[physical::TableState],
    renderer: &Renderer,
) -> Result<()> {
    crate::cancel::check()?;
    let actual = read(connection)?;
    actual.validate()?;
    ensure!(
        actual.fingerprint()? == plan.output().fingerprint()?,
        "PostgreSQL publication differs from the complete planned postimage"
    );
    physical::verify_preserved(connection, preserved)?;
    for table in plan.created_tables() {
        physical::verify_created(connection, table, renderer)?;
    }
    Ok(())
}

/// Undo only this first publication. Current postimages and new-table data
/// are checked under the complete lock set before any recovery write.
pub fn recover(client: &PgClient, artifact: &std::path::Path) -> Result<()> {
    let recovery = recovery::load(artifact)?;
    client.with_session(|connection| {
        let names = physical::relations(connection)?;
        let refs = names.iter().map(String::as_str).collect::<Vec<_>>();
        let mut transaction = LockedSnapshot::begin_with_full_inventory(connection, &refs)?;
        ensure!(
            physical::relations(transaction.connection())? == names,
            "PostgreSQL relation inventory changed before recovery"
        );
        physical::canonical_output(transaction.connection())?;
        recovery.require_postimage(transaction.snapshot())?;
        physical::require_core_layout(transaction.connection())?;
        physical::verify_preserved(transaction.connection(), &recovery.preserved)?;
        physical::verify_preserved(transaction.connection(), &recovery.created_states)?;
        for table in &recovery.created {
            ensure!(
                physical::row_count(transaction.connection(), table)? == 0,
                "new application data prevents first-apply recovery"
            );
        }
        for table in &recovery.created {
            transaction.connection().query(
                &format!("DROP TABLE {}", physical::qualified(table)?),
                &mut |_| Ok(()),
            )?;
        }
        physical::write(transaction.connection(), &recovery.source)?;
        transaction.commit(|connection, _| {
            let current = read(connection)?;
            ensure!(
                current.fingerprint()? == recovery.source.fingerprint()?,
                "PostgreSQL recovery did not restore exact preimages"
            );
            physical::verify_preserved(connection, &recovery.preserved)
        })
    })
}
