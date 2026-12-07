//! Ordinary selected-file ConfigSave staging, not configuration apply.

use std::collections::BTreeMap;

use anyhow::{Result, ensure};

use crate::snapshot::{
    ConfigurationSnapshot, StoredRow, StoredTimestamp,
    postgres::{LockedSnapshot, read},
    validate_parts,
};
use crate::sql::postgres::{PgClient, PgConnection, TransactionStatus};

use super::{clock, physical};

/// Pre-admit ordinary local relations before a name-based LOCK can resolve
/// a view or inherited relation. Compare the same catalog OIDs under locks.
/// Like the snapshot reader, this cannot lock an absent/replaced relation
/// by OID; concurrent DDL that changes an identity is refused before DML.
fn core_identities(connection: &mut PgConnection) -> Result<BTreeMap<String, u32>> {
    let names = physical::CORE.join("','");
    let query = format!(
        "SELECT c.relname::pg_catalog.text, c.oid::pg_catalog.text, (c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhparent=c.oid OR i.inhrelid=c.oid)) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relname IN ('{names}') ORDER BY c.relname"
    );
    let mut identities = BTreeMap::new();
    physical::query_on(connection, &query, &[], &mut |mut row| {
        ensure!(
            row.values.len() == 3 && row.i64(2)? == 1,
            "nonordinary PostgreSQL selected-stage relation"
        );
        let name = row.take_text(0)?;
        let oid: u32 = row.take_text(1)?.parse()?;
        ensure!(
            oid != 0
                && physical::CORE.contains(&name.as_str())
                && identities.insert(name, oid).is_none(),
            "invalid PostgreSQL selected-stage relation identity"
        );
        Ok(())
    })?;
    ensure!(
        identities.len() == physical::CORE.len(),
        "incomplete PostgreSQL selected-stage relation inventory"
    );
    Ok(identities)
}

/// The owner of the read/write transaction accepts only rows to insert into
/// its previously empty ConfigSave. The planner has no connection handle.
/// Its final source-custody callback runs after the complete postimage check
/// and before a positively acknowledged COMMIT.
pub fn stage_selected<T>(
    client: &PgClient,
    plan: impl FnOnce(&ConfigurationSnapshot, &StoredTimestamp) -> Result<(Vec<StoredRow>, T)>,
    check_source: impl Fn() -> Result<()>,
) -> Result<T> {
    client.with_session(|connection| {
        crate::cancel::check()?;
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL selected-stage session not idle"
        );
        let identities = core_identities(connection)?;
        let mut transaction = LockedSnapshot::begin(connection)?;
        ensure!(
            core_identities(transaction.connection())? == identities,
            "PostgreSQL selected-stage relation identities changed"
        );
        transaction.snapshot().validate_selected_storage()?;
        physical::canonical_output(transaction.connection())?;
        let core = physical::require_core_layout(transaction.connection())?;
        let timestamp = clock(transaction.connection())?;
        let (rows, report) = plan(transaction.snapshot(), &timestamp)?;
        ensure!(
            transaction.snapshot().staged.is_empty() && !rows.is_empty(),
            "selected import must insert a nonempty delta into an empty ConfigSave"
        );
        validate_parts("ConfigSave", &rows)?;
        // Planning may take time. Bind the complete physical preimage and
        // ordinary schema again, not merely the selected row names.
        let (source, connection) = transaction.source_and_connection()?;
        ensure!(
            read(connection)?.fingerprint()? == source.fingerprint()?,
            "PostgreSQL selected-stage preimage changed"
        );
        ensure!(
            physical::require_core_layout(connection)? == core,
            "PostgreSQL selected-stage definitions changed"
        );
        check_source()?;
        physical::copy_selected_stage(connection, &rows)?;
        transaction.commit(|connection, source| {
            verify_postimage(source, read(connection)?, &rows)?;
            ensure!(
                physical::require_core_layout(connection)? == core,
                "PostgreSQL selected-stage definitions changed"
            );
            ensure!(
                core_identities(connection)? == identities,
                "PostgreSQL selected-stage relation identities changed"
            );
            check_source()
        })?;
        Ok(report)
    })
}

fn verify_postimage(
    source: &ConfigurationSnapshot,
    mut actual: ConfigurationSnapshot,
    expected: &[StoredRow],
) -> Result<()> {
    validate_parts("ConfigSave", &actual.staged)?;
    let mut stored = std::mem::take(&mut actual.staged);
    stored.sort_by(|a, b| (&a.name, a.part).cmp(&(&b.name, b.part)));
    let mut expected = expected.iter().collect::<Vec<_>>();
    expected.sort_by(|a, b| (&a.name, a.part).cmp(&(&b.name, b.part)));
    ensure!(
        stored.iter().eq(expected),
        "PostgreSQL selected-stage differs from exact planned physical rows"
    );
    ensure!(
        source.fingerprint()? == actual.fingerprint()?,
        "PostgreSQL selected-stage changed a preserved physical preimage"
    );
    Ok(())
}
