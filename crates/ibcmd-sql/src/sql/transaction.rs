//! A dedicated, still-locked transaction observation before an explicit commit.
use super::{SqlParam, SqlRow};
use anyhow::Result;

/// Trusted staging DDL and parameter rows for one dedicated SQL Server
/// session's local temporary table. It is never published to other sessions.
pub struct LocalStage<'a> {
    pub create: &'a str,
    pub table: &'a str,
    pub columns: &'a [&'a str],
    pub rows: &'a [Vec<SqlParam<'a>>],
}

/// The callback borrows the transaction's own connection, never a pool.
pub trait SqlSession {
    fn read_rows(
        &mut self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()>;

    fn query_rows(&mut self, query: &str, params: &[SqlParam<'_>]) -> Result<Vec<SqlRow>> {
        let mut rows = Vec::new();
        self.read_rows(query, params, &mut |row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(rows)
    }
}

/// A complete server response established that COMMIT finished on this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SqlCommitReceipt {
    pub session_id: i64,
    pub database_id: i64,
}

/// After an attempted COMMIT or an unexpected transaction-state change, a
/// transport/error response cannot prove that the database stayed unchanged.
#[derive(Debug)]
pub struct CommitOutcomeUnknown(pub(crate) anyhow::Error);

impl std::fmt::Display for CommitOutcomeUnknown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SQL Server transaction outcome is unknown: {}", self.0)
    }
}
impl std::error::Error for CommitOutcomeUnknown {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_client_never_executes_work_or_calls_observer() {
        let sql = crate::sql::SqlExec::detached("contract-only client");
        let mut called = false;
        let error = sql
            .client()
            .unwrap()
            .run_script_with_precommit(
                "must not run",
                crate::sql::ScriptVariables::Refuse,
                &mut |_| {
                    called = true;
                    Ok(())
                },
            )
            .unwrap_err();
        assert!(!called);
        assert!(format!("{error:#}").contains("no script was executed"));
        let error = sql
            .client()
            .unwrap()
            .run_script_with_precommit_guarded(
                "must not run",
                crate::sql::ScriptVariables::Refuse,
                &mut || panic!("unsupported client must not check cancellation"),
                &mut |_| {
                    called = true;
                    Ok(())
                },
            )
            .unwrap_err();
        assert!(!called);
        assert!(format!("{error:#}").contains("no script was executed"));
        let stage = LocalStage {
            create: "must not run",
            table: "#stage",
            columns: &["Name"],
            rows: &[],
        };
        let error = sql
            .client()
            .unwrap()
            .run_local_stage_with_precommit(
                &stage,
                "must not run",
                crate::sql::ScriptVariables::Refuse,
                &mut || panic!("unsupported client must not reach cancellation callback"),
                &mut |_| {
                    called = true;
                    Ok(())
                },
            )
            .unwrap_err();
        assert!(!called);
        assert!(format!("{error:#}").contains("no script was executed"));
    }
    #[test]
    fn unknown_completion_does_not_claim_rollback() {
        let error = CommitOutcomeUnknown(anyhow::anyhow!("response unavailable"));
        assert!(error.to_string().contains("outcome is unknown"));
        assert!(!error.to_string().contains("unchanged"));
    }
}
