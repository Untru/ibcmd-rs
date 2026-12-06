//! Synthetic dedicated precommit callback, covering the exact adapter work
//! and durable-stage publication proof without any real database.
use super::*;
use crate::sql::{Dbms, SqlCommitReceipt};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Success,
    Masked,
    Column,
    Layout,
    Physical,
    Prepared,
    Stale,
    Receipt,
    Postimage,
    Retained,
    LateSource,
    Commit,
    Noop,
}

fn counts() -> BTreeMap<&'static str, u64> {
    Layout::MSSQL_STAGE_RELATIONS
        .iter()
        .map(|&name| {
            (
                name,
                match name {
                    "Config" | "ConfigCAS" | "Params" | "DBSchema" | "SchemaStorage"
                    | "_YearOffset" => 1,
                    "_ExtensionsInfo" => 2,
                    _ => 0,
                },
            )
        })
        .collect()
}
fn ids() -> Vec<i64> {
    (10..10 + Layout::MSSQL_STAGE_RELATIONS.len() as i64).collect()
}
fn value_row(values: Vec<SqlValue>) -> SqlRow {
    SqlRow {
        result_set: 0,
        values,
    }
}
fn number(n: i64) -> SqlValue {
    SqlValue::Int(n)
}
fn text(s: &str) -> SqlValue {
    SqlValue::Text(s.to_owned())
}
fn binary(b: &[u8]) -> SqlValue {
    SqlValue::Binary(b.to_vec())
}

struct FakeSession {
    fault: Fault,
    offset: i32,
    expected: BTreeMap<String, Vec<u8>>,
    pending: BTreeMap<String, Vec<u8>>,
    log: Vec<String>,
}
impl FakeSession {
    fn new(fault: Fault, offset: i32, expected: BTreeMap<String, Vec<u8>>) -> Self {
        Self {
            fault,
            offset,
            expected,
            pending: BTreeMap::new(),
            log: vec![],
        }
    }
    fn clock(&self) -> &str {
        if self.offset == 2000 {
            "4026-12-06T12:00:00"
        } else {
            "2026-12-06T12:00:00"
        }
    }
    fn physical(&self, name: &str, bytes: &[u8]) -> SqlRow {
        value_row(vec![
            text(name),
            number(0),
            text(self.clock()),
            text(self.clock()),
            number(0),
            number(bytes.len() as i64),
            binary(bytes),
            number(bytes.len() as i64),
        ])
    }
    fn result(&mut self, query: &str, params: &[SqlParam<'_>]) -> Vec<SqlRow> {
        use crate::restructure::storage::{EMPTY_GENERATION, STATUS_IDLE};
        self.log.push(query.to_owned());
        if query == mssql_extension_stage_admission() {
            assert_eq!(params, [SqlParam::Text("synthetic")]);
            let mut row = vec![number(1), number(1)];
            row.extend(ids().into_iter().map(number));
            row.push(number(0));
            row.push(number(i64::from(self.fault == Fault::Masked)));
            return vec![value_row(row)];
        }
        if query.contains("WITH(TABLOCKX,HOLDLOCK)") {
            let table = Layout::MSSQL_STAGE_RELATIONS
                .iter()
                .find(|table| query.contains(&format!(".dbo.[{table}]")))
                .unwrap();
            return vec![value_row(vec![number(
                counts()[table] as i64
                    + i64::from(self.fault == Fault::Prepared && *table == "ConfigCASSave"),
            )])];
        }
        if query == TARGET_COLUMNS {
            return Layout::MSSQL_STORAGE_COLUMNS
                .iter()
                .enumerate()
                .filter(|(i, _)| self.fault != Fault::Column || *i > 0)
                .map(|(i, (name, ty, width, precision, scale))| {
                    value_row(vec![
                        number((i + 1) as i64),
                        text(name),
                        text(ty),
                        number(*width),
                        number(*precision),
                        number(*scale),
                        number(1),
                    ])
                })
                .collect();
        }
        if query == TARGET_INDEX {
            return vec![value_row(vec![number(i64::from(
                self.fault != Fault::Layout,
            ))])];
        }
        if query.contains("DATEADD(year,@P1,SYSUTCDATETIME())") {
            assert_eq!(params, [SqlParam::I32(self.offset)]);
            return vec![value_row(vec![text(self.clock())])];
        }
        if query.starts_with("INSERT INTO dbo.ConfigCASSave") {
            let [
                SqlParam::Text(name),
                SqlParam::Text(clock),
                SqlParam::I32(0),
                SqlParam::I64(size),
                SqlParam::Binary(bytes),
                SqlParam::I32(0),
            ] = params
            else {
                panic!("wrong typed SQL stage parameters")
            };
            assert_eq!(*clock, self.clock());
            assert_eq!(*size, bytes.len() as i64);
            assert_eq!(*bytes, self.expected[*name]);
            assert!(
                self.pending
                    .insert((*name).into(), bytes.to_vec())
                    .is_none()
            );
            let mut receipt = name
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            if self.fault == Fault::Receipt && self.pending.len() == 2 {
                receipt[0] ^= 1;
            }
            return vec![value_row(vec![binary(&receipt)])];
        }
        if query.starts_with(&format!("SELECT {STORAGE_PROJECTION}")) {
            if query.contains("FROM dbo.ConfigCASSave ") {
                let mut rows = self
                    .pending
                    .iter()
                    .map(|(n, b)| self.physical(n, b))
                    .collect::<Vec<_>>();
                if self.fault == Fault::Postimage && !rows.is_empty() {
                    rows[0].values[6] = binary(b"wrong");
                }
                return rows;
            }
            if query.contains("FROM dbo.Config ") {
                let changed = self.fault == Fault::Stale
                    || (self.fault == Fault::Retained && !self.pending.is_empty());
                return vec![self.physical("ordinary-control", if changed { b"B" } else { b"A" })];
            }
            if query.contains("FROM dbo.ConfigCAS ") {
                let mut row = self.physical("0123456789abcdef0123456789abcdef01234567", b"packed");
                if self.fault == Fault::Physical {
                    row.values[5] = number(7);
                }
                return vec![row];
            }
            if query.contains("FROM dbo.Params ") {
                return vec![self.physical("ordinary-param", b"control")];
            }
            return vec![];
        }
        if query.starts_with(&format!("SELECT {REGISTRY_PROJECTION}")) {
            if query.contains("FROM dbo._ExtensionsInfo ") {
                return (1..=2)
                    .map(|n| {
                        value_row(vec![
                            binary(&[n; 16]),
                            number(n as i64),
                            text(&format!("peer{n}")),
                            text(self.clock()),
                            number(2),
                            number(1),
                            binary(&[0x12, n]),
                            text("ordinary"),
                            binary(&[0]),
                            binary(&[n; 8]),
                        ])
                    })
                    .collect();
            }
            return vec![];
        }
        if query.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
            return vec![value_row(vec![binary(EMPTY_GENERATION)])];
        }
        if query.starts_with("SELECT CONVERT(bigint,SchemaID)") {
            return vec![value_row(vec![
                number(0),
                number(STATUS_IDLE),
                binary(EMPTY_GENERATION),
                binary(EMPTY_GENERATION),
                binary(EMPTY_GENERATION),
            ])];
        }
        if query.starts_with("SELECT CONVERT(bigint,Offset)") {
            return vec![value_row(vec![number(self.offset as i64)])];
        }
        if query.starts_with("SELECT COUNT_BIG(*) FROM dbo._ExtensionsRestruct") {
            return vec![value_row(vec![number(0)])];
        }
        panic!("unknown synthetic TDS extension query {query}")
    }
}
impl SqlSession for FakeSession {
    fn read_rows(
        &mut self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        for row in self.result(query, params) {
            each(row)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Outcome {
    attempts: usize,
    commits: usize,
    rollbacks: usize,
    rows: BTreeMap<String, Vec<u8>>,
    log: Vec<String>,
}
struct Mock {
    fault: Fault,
    offset: i32,
    expected: BTreeMap<String, Vec<u8>>,
    outcome: Mutex<Outcome>,
}
impl SqlClient for Mock {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        anyhow::bail!("monolithic script not supported")
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        anyhow::bail!("unguarded stage write")
    }
    fn read_rows(
        &self,
        _: &str,
        _: &[SqlParam<'_>],
        _: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        anyhow::bail!("out-of-transaction stage read")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        anyhow::bail!("unexpected stage JSON query")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        anyhow::bail!("unguarded bulk stage write")
    }
    fn run_script_with_precommit(
        &self,
        script: &str,
        _: ScriptVariables,
        callback: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        assert!(
            script.contains("USE [synthetic]")
                && script.contains("SERIALIZABLE; BEGIN TRANSACTION;")
                && !script.contains("INSERT")
                && !script.contains("COMMIT")
        );
        let mut session = FakeSession::new(self.fault, self.offset, self.expected.clone());
        let mut outcome = self.outcome.lock().unwrap();
        outcome.attempts += 1;
        let result = callback(&mut session);
        outcome.log = session.log;
        if let Err(error) = result {
            outcome.rollbacks += 1;
            return Err(error);
        }
        if self.fault == Fault::Commit {
            return Err(anyhow::anyhow!("dedicated commit receipt not confirmed"));
        }
        outcome.commits += 1;
        outcome.rows = session.pending;
        Ok(SqlCommitReceipt {
            session_id: 1,
            database_id: 2,
        })
    }
}

#[test]
fn complete_mssql_stage_uses_only_one_guarded_precommit_transaction() {
    let _engine = ibcmd_cancel::engine();
    for (version, offset) in [(Version::V2_20, 0), (Version::V2_21, 2000)] {
        for fault in [
            Fault::Success,
            Fault::Masked,
            Fault::Column,
            Fault::Layout,
            Fault::Physical,
            Fault::Prepared,
            Fault::Stale,
            Fault::Receipt,
            Fault::Postimage,
            Fault::Retained,
            Fault::LateSource,
            Fault::Commit,
            Fault::Noop,
        ] {
            let plan = if fault == Fault::Noop {
                StagePlan::default()
            } else {
                super::super::tests::synthetic_plan(version)
            };
            let expected = plan.rows.clone();
            let capture = Capture {
                ids: ids(),
                counts: counts(),
                hash: retained(
                    &mut SessionReader(&mut FakeSession::new(
                        Fault::Success,
                        offset,
                        expected.clone(),
                    )),
                    &counts(),
                )
                .unwrap(),
                offset,
                plan,
            };
            let mock = Mock {
                fault,
                offset,
                expected: expected.clone(),
                outcome: Mutex::new(Outcome::default()),
            };
            let mut checks = 0;
            let result = publish_capture(&mock, "synthetic", &capture, &mut || {
                checks += 1;
                ensure!(
                    fault != Fault::LateSource || checks < 2,
                    "late source drift"
                );
                Ok(())
            });
            let outcome = mock.outcome.into_inner().unwrap();
            if fault == Fault::Noop {
                assert!(result.is_ok());
                assert_eq!(outcome.attempts, 0);
                continue;
            }
            assert_eq!(outcome.attempts, 1);
            if fault == Fault::Success {
                assert!(result.is_ok());
                assert_eq!(outcome.commits, 1);
                assert_eq!(outcome.rows, expected);
                assert_eq!(checks, 2);
            } else {
                assert!(result.is_err(), "accepted {fault:?}");
                assert_eq!(outcome.commits, 0);
                assert!(outcome.rows.is_empty());
                assert_eq!(outcome.rollbacks, usize::from(fault != Fault::Commit));
            }
            if matches!(
                fault,
                Fault::Masked
                    | Fault::Column
                    | Fault::Layout
                    | Fault::Physical
                    | Fault::Prepared
                    | Fault::Stale
            ) {
                assert!(outcome.log.iter().all(|s| !s.starts_with("INSERT")));
            }
        }
    }
}
