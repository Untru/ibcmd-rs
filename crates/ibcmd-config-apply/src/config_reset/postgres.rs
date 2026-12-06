//! The shared held PostgreSQL snapshot owns the reset transaction.
use anyhow::{Context, Result, bail, ensure};

use crate::{
    snapshot::postgres::{self, LockedSnapshot, require_configsave_layout},
    sql::postgres::{PgClient, PgConnection, TransactionStatus},
};

fn checked_query(
    connection: &mut PgConnection,
    statement: &str,
    expected: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "reset requires a held PostgreSQL transaction"
    );
    let marker = connection
        .transaction_marker()
        .context("reset transaction identity missing")?;
    let tags = connection.query_with_tags(statement, each)?;
    ensure!(
        tags == [expected]
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL reset statement completion not confirmed ({expected})"
    );
    Ok(())
}

pub fn reset(client: &PgClient) -> Result<usize> {
    client.with_session(reset_connection)
}

fn reset_connection(connection: &mut PgConnection) -> Result<usize> {
    let mut transaction = LockedSnapshot::begin(connection)?;
    let count = super::admit(transaction.snapshot())?;
    // The shared snapshot locked all six core tables before its first read.
    // It excludes filtered and inherited relations; this admission verifies
    // the complete physical shape of the only relation that can be deleted.
    checked_query(
        transaction.connection(),
        "SET LOCAL search_path=pg_catalog,public",
        "SET",
        &mut |_| bail!("unexpected reset search-path row"),
    )?;
    require_configsave_layout(transaction.connection())?;
    crate::cancel::check()?;
    if count != 0 {
        checked_query(
            transaction.connection(),
            "DELETE FROM ONLY public.configsave",
            &format!("DELETE {count}"),
            &mut |_| bail!("unexpected reset DELETE result row"),
        )?;
    }
    transaction.commit(|connection, before| {
        let after = postgres::read(connection)?;
        super::require_retained(before, &after)?;
        require_configsave_layout(connection)
    })?;
    Ok(count)
}
