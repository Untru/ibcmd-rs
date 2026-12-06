//! Dedicated TDS transaction completion with a fallible precommit observer.
use super::{TdsConnection, TdsPool, insert_chunks, insert_statement, split_batches, sql_row};
use crate::sql::{
    CommitOutcomeUnknown, LocalStage, ScriptVariables, SqlCommitReceipt, SqlParam, SqlRow,
    SqlSession,
};
use anyhow::{Result, anyhow, ensure};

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
    decode_state(&rows)
}
fn decode_state(rows: &[SqlRow]) -> Result<State> {
    ensure!(
        rows.len() == 1 && rows[0].values.len() == 4,
        "transaction state response is not one complete receipt"
    );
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
        self.run_precommit(None, work, variables, &mut || Ok(()), before_commit)
    }

    pub fn run_script_with_precommit_guarded(
        &self,
        work: &str,
        variables: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
        before_commit: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        self.run_precommit(None, work, variables, check, before_commit)
    }

    pub fn run_local_stage_with_precommit(
        &self,
        stage: &LocalStage<'_>,
        work: &str,
        variables: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
        before_commit: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        self.run_precommit(Some(stage), work, variables, check, before_commit)
    }

    fn run_precommit(
        &self,
        stage: Option<&LocalStage<'_>>,
        work: &str,
        variables: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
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
        if let Some(stage) = stage {
            validate_local_stage(stage)?;
            check()?;
            guard.connection.run_batch(stage.create)?;
            for chunk in insert_chunks(stage.rows, stage.columns.len()) {
                check()?;
                let slice = &stage.rows[chunk];
                let statement = insert_statement(stage.table, stage.columns, slice.len());
                let params = slice.iter().flatten().copied().collect::<Vec<_>>();
                ensure!(
                    guard.connection.execute(&statement, &params)? == u64::try_from(slice.len())?,
                    "local temporary stage INSERT count differs"
                );
            }
            ensure!(
                state(&mut guard.connection)? == initial,
                "local stage changed the dedicated session state"
            );
            check()?;
            // Any failure above closes the dedicated connection; no durable
            // work has started and its local temporary table cannot survive.
        }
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
        if let Err(error) = check() {
            return Err(guard.abort(error));
        }
        let receipt=guard.connection.batch_rows("IF XACT_STATE()<>1 OR @@TRANCOUNT<>1 THROW 57304,'precommit transaction state changed',1; COMMIT TRANSACTION; DECLARE @ibcmd_xact_state int=XACT_STATE(),@ibcmd_trancount int=@@TRANCOUNT; SELECT @ibcmd_xact_state,@ibcmd_trancount,@@SPID,DB_ID();").map_err(CommitOutcomeUnknown)?;
        let confirmed = decode_state(&receipt).map(|receipt| {
            receipt.idle() && receipt.session == prior.session && receipt.database == prior.database
        });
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

fn validate_local_stage(stage: &LocalStage<'_>) -> Result<()> {
    let identifier = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    };
    ensure!(
        stage.table.strip_prefix('#').is_some_and(identifier),
        "stage must be a local temporary table"
    );
    ensure!(
        !stage.columns.is_empty() && stage.columns.iter().all(|name| identifier(name)),
        "invalid local stage columns"
    );
    ensure!(
        stage
            .rows
            .iter()
            .all(|row| row.len() == stage.columns.len()),
        "invalid local stage row width"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_stage_admits_only_single_session_identifiers_and_complete_typed_rows() {
        let rows = vec![vec![SqlParam::Text("ordinary")]];
        let mut stage = LocalStage {
            create: "CREATE TABLE #stage (Name nvarchar(128))",
            table: "#stage",
            columns: &["Name"],
            rows: &rows,
        };
        validate_local_stage(&stage).unwrap();
        for name in ["stage", "##stage", "tempdb.dbo.stage", "#", "#two names"] {
            stage.table = name;
            assert!(validate_local_stage(&stage).is_err());
        }
        stage.table = "#stage";
        stage.columns = &["Name", "Value"];
        assert!(validate_local_stage(&stage).is_err());
        stage.columns = &["Two Words"];
        assert!(validate_local_stage(&stage).is_err());
    }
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
    #[test]
    fn completion_receipt_has_exactly_one_complete_state_record() {
        use crate::sql::SqlValue;
        let complete = SqlRow {
            result_set: 0,
            values: vec![
                SqlValue::Int(0),
                SqlValue::Int(0),
                SqlValue::Int(1),
                SqlValue::Int(2),
            ],
        };
        assert!(
            decode_state(std::slice::from_ref(&complete))
                .unwrap()
                .idle()
        );
        assert!(decode_state(&[]).is_err());
        assert!(decode_state(&[complete.clone(), complete.clone()]).is_err());
        let mut incomplete = complete.clone();
        incomplete.values.pop();
        assert!(decode_state(&[incomplete]).is_err());
        let mut extra = complete;
        extra.values.push(SqlValue::Int(0));
        assert!(decode_state(&[extra]).is_err());
    }
}
