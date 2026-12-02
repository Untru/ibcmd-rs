//! Dedicated TDS transaction completion with a fallible precommit observer.
use super::{TdsConnection, TdsPool, split_batches, sql_row};
use crate::sql::{
    CommitOutcomeUnknown, ScriptVariables, SqlCommitReceipt, SqlParam, SqlRow, SqlSession,
};
use anyhow::{Context, Result, anyhow, ensure};

impl SqlSession for TdsConnection {
    fn read_rows(
        &mut self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        self.query_each(query, params, |row| each(sql_row(row)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    transaction: i64,
    count: i64,
    session: i64,
    database: i64,
}
fn state(c: &mut TdsConnection) -> Result<State> {
    // Capture outside SELECT: on SQL Server 17 an autocommit SELECT itself
    // has XACT_STATE()=1 while @@TRANCOUNT=0. DECLARE observes the state of
    // the caller between statements, including after COMMIT/ROLLBACK.
    let rows = c.batch_rows("DECLARE @ibcmd_xact_state int=XACT_STATE(),@ibcmd_trancount int=@@TRANCOUNT; SELECT @ibcmd_xact_state,@ibcmd_trancount,@@SPID,DB_ID()")?;
    ensure!(rows.len() == 1, "transaction state response is not unique");
    Ok(State {
        transaction: rows[0].i64(0)?,
        count: rows[0].i64(1)?,
        session: rows[0].i64(2)?,
        database: rows[0].i64(3)?,
    })
}
impl State {
    fn active(self) -> bool {
        self.transaction == 1 && self.count == 1
    }
    fn idle(self) -> bool {
        self.transaction == 0 && self.count == 0
    }
}

struct Guard {
    connection: TdsConnection,
    complete: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.complete {
            let _ = self
                .connection
                .run_batch("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;");
        }
        // A dedicated connection is always closed, including an undrained
        // callback error or panic; it never returns to a reusable pool.
    }
}
impl Guard {
    fn abort(&mut self, error: anyhow::Error) -> anyhow::Error {
        let active = state(&mut self.connection).is_ok_and(|s| s.count == 1 && s.transaction != 0);
        if !active {
            return CommitOutcomeUnknown(error.context("failure after the dedicated transaction became unobservable; no unchanged-database claim is possible")).into();
        }
        let rollback = self
            .connection
            .run_batch("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;")
            .and_then(|_| state(&mut self.connection))
            .and_then(|s| {
                ensure!(s.idle(), "rollback did not return to idle");
                Ok(())
            });
        if rollback.is_ok() {
            self.complete = true;
            error.context("transaction rolled back before COMMIT")
        } else {
            CommitOutcomeUnknown(
                error.context("rollback could not be confirmed; dedicated connection closed"),
            )
            .into()
        }
    }
}

impl TdsPool {
    pub fn run_script_with_precommit(
        &self,
        work: &str,
        variables: ScriptVariables,
        before_commit: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        let batches = split_batches(work, variables)?;
        ensure!(!batches.is_empty(), "empty transaction work");
        let mut guard = Guard {
            connection: self.dedicated()?,
            complete: false,
        };
        let initial = state(&mut guard.connection)?;
        ensure!(
            initial.idle(),
            "dedicated connection initial transaction state: {initial:?}"
        );
        for batch in batches {
            if let Err(error) = guard.connection.run_batch(&batch.text) {
                return Err(guard.abort(error));
            }
        }
        let prior = match state(&mut guard.connection) {
            Ok(s) if s.active() => s,
            Ok(_) => {
                return Err(CommitOutcomeUnknown(anyhow!(
                    "work did not retain exactly one committable transaction"
                ))
                .into());
            }
            Err(e) => return Err(guard.abort(e)),
        };
        if let Err(error) = before_commit(&mut guard.connection) {
            return Err(guard.abort(error));
        }
        match state(&mut guard.connection) {
            Ok(s) if s == prior => {}
            Ok(_) => {
                return Err(CommitOutcomeUnknown(anyhow!(
                    "precommit callback changed the transaction, session or database"
                ))
                .into());
            }
            Err(e) => return Err(guard.abort(e)),
        }
        let receipt=guard.connection.batch_rows("IF XACT_STATE()<>1 OR @@TRANCOUNT<>1 THROW 57304,'precommit transaction state changed',1; COMMIT TRANSACTION; DECLARE @ibcmd_xact_state int=XACT_STATE(),@ibcmd_trancount int=@@TRANCOUNT; SELECT @ibcmd_xact_state,@ibcmd_trancount,@@SPID,DB_ID();").map_err(CommitOutcomeUnknown)?;
        let row = receipt
            .first()
            .context("COMMIT response has no receipt")
            .map_err(CommitOutcomeUnknown)?;
        let confirmed = (|| -> Result<bool> {
            Ok(receipt.len() == 1
                && row.i64(0)? == 0
                && row.i64(1)? == 0
                && row.i64(2)? == prior.session
                && row.i64(3)? == prior.database)
        })();
        ensure!(
            confirmed.map_err(CommitOutcomeUnknown)?,
            CommitOutcomeUnknown(anyhow!(
                "COMMIT receipt does not match the dedicated transaction"
            ))
        );
        guard.complete = true;
        Ok(SqlCommitReceipt {
            session_id: prior.session,
            database_id: prior.database,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_state_requires_one_committable_transaction_or_idle() {
        let s = State {
            transaction: 1,
            count: 1,
            session: 1,
            database: 1,
        };
        assert!(s.active());
        assert!(!s.idle());
        for (transaction, count) in [(-1, 1), (1, 2), (0, 1), (1, 0)] {
            let x = State {
                transaction,
                count,
                ..s
            };
            assert!(!x.active());
            assert!(!x.idle());
        }
        assert!(
            State {
                transaction: 0,
                count: 0,
                ..s
            }
            .idle()
        );
    }
    #[cfg(feature = "mssql-live-tests")]
    #[test]
    fn real_unscoped_state_and_commit_receipt_are_consistent() {
        let sql = crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
            trust_server_certificate: true,
            ..crate::sql::SqlOptions::integrated("localhost", None)
        })
        .unwrap();
        let mut seen = None;
        let receipt = sql
            .client()
            .unwrap()
            .run_script_with_precommit("BEGIN TRANSACTION;", ScriptVariables::Refuse, &mut |s| {
                let rows = s.query_rows("DECLARE @ibcmd_xact_state int=XACT_STATE(),@ibcmd_trancount int=@@TRANCOUNT; SELECT @ibcmd_xact_state,@ibcmd_trancount,@@SPID,DB_ID()", &[])?;
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].i64(0)?, 1);
                assert_eq!(rows[0].i64(1)?, 1);
                seen = Some((rows[0].i64(2)?, rows[0].i64(3)?));
                Ok(())
            })
            .unwrap();
        assert_eq!(seen, Some((receipt.session_id, receipt.database_id)));
    }
}
