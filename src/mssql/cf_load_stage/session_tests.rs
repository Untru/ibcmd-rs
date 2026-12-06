//! Synthetic held SQL Server session; no actual server/database is opened.
use super::*;
use crate::sql::{
    Dbms, LocalStage, ScriptVariables, SqlClient, SqlCommitReceipt, SqlParam, SqlRow, SqlSession,
    SqlValue,
};
use ibcmd_config_apply::snapshot::{
    ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp,
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
const CLOCK: &str = "4026-01-01T00:00:00";
const EXTRA: &str = "aaaaaaaa-1111-4111-8111-111111111111.0";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Valid,
    DeletedDrift,
    RetainedDrift,
    Cancel,
    Layout,
    Incomplete,
    NonordinaryRelation,
    ChangedIdentity,
    ActiveAlias,
    DynamicParams,
    UnsettledSchema,
    OffsetZero,
    OffsetOther,
    OffsetMissing,
    OffsetDuplicate,
    OffsetMalformed,
    OffsetOverflow,
    OffsetLayout,
    OffsetChangedBeforeWrite,
    OffsetChangedAfterWrite,
    ClockMissing,
    ClockMismatch,
}

impl Case {
    fn offset(self) -> i64 {
        match self {
            Self::OffsetZero => 0,
            Self::OffsetOther => 123,
            Self::OffsetOverflow => i64::MAX,
            _ => 2000,
        }
    }

    fn offsets(self, written: bool) -> Vec<SqlValue> {
        match self {
            Self::OffsetMissing => vec![],
            Self::OffsetDuplicate => vec![int(2000), int(2000)],
            Self::OffsetMalformed => vec![SqlValue::Null],
            Self::OffsetChangedAfterWrite if written => vec![int(0)],
            _ => vec![int(self.offset())],
        }
    }

    fn clock(self) -> &'static str {
        match self {
            Self::OffsetZero => "2026-01-01T00:00:00",
            Self::OffsetOther => "2149-01-01T00:00:00",
            _ => CLOCK,
        }
    }
}
fn stored(name: &str, bytes: &[u8]) -> StoredRow {
    let clock = StoredTimestamp::SqlServer(CLOCK.into());
    StoredRow {
        name: name.into(),
        part: 0,
        creation: clock.clone(),
        modified: clock,
        attributes: 0,
        data_size: bytes.len() as u64,
        bytes: bytes.to_vec(),
    }
}
fn fixture(entries: &[CfStageRow]) -> ConfigurationSnapshot {
    let mut active = entries
        .iter()
        .map(|row| stored(&row.file_name, &row.blob))
        .collect::<Vec<_>>();
    active.push(stored(
        EXTRA,
        &ibcmd_module_blob::deflate_raw(b"{old-object-part}").unwrap(),
    ));
    let version = active
        .iter_mut()
        .find(|row| row.name == "versions")
        .unwrap();
    let patched = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
        &version.bytes,
        &[EXTRA.into()],
        false,
    )
    .unwrap();
    version.bytes = patched.blob;
    version.data_size = version.bytes.len() as u64;
    active.sort_by(|a, b| a.name.cmp(&b.name));
    let schema = b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec();
    ConfigurationSnapshot {
        active,
        staged: vec![stored("old-stage", b"old")],
        params: vec![stored("retained-param", b"data")],
        files: vec![stored("retained-file", b"ordinary")],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: 100,
            current_schema: schema.clone(),
            new_generation_created: schema.clone(),
            new_generation_dropped: schema,
        }],
    }
}
fn sqlrow(values: Vec<SqlValue>) -> SqlRow {
    SqlRow {
        result_set: 0,
        values,
    }
}
fn text(value: &str) -> SqlValue {
    SqlValue::Text(value.into())
}
fn int(value: i64) -> SqlValue {
    SqlValue::Int(value)
}
fn binary(value: &[u8]) -> SqlValue {
    SqlValue::Binary(value.to_vec())
}
fn read(
    source: &ConfigurationSnapshot,
    query: &str,
    each: &mut dyn FnMut(SqlRow) -> Result<()>,
) -> Result<()> {
    if query == CORE_OBJECT_SELECT {
        for (i, name) in CORE_TABLES.iter().enumerate() {
            each(sqlrow(vec![text(name), int(i as i64 + 1)]))?;
        }
        return Ok(());
    }
    for (table, rows) in [
        ("Config", &source.active),
        ("ConfigSave", &source.staged),
        ("Params", &source.params),
        ("Files", &source.files),
    ] {
        if query.contains(&format!(".dbo.{table} ORDER BY")) {
            for row in rows {
                let StoredTimestamp::SqlServer(creation) = &row.creation else {
                    panic!("SQL clock");
                };
                let StoredTimestamp::SqlServer(modified) = &row.modified else {
                    panic!("SQL clock");
                };
                each(sqlrow(vec![
                    text(&row.name),
                    int(i64::from(row.part)),
                    text(creation),
                    text(modified),
                    int(i64::from(row.attributes)),
                    int(i64::try_from(row.data_size)?),
                    binary(&row.bytes),
                    int(row.bytes.len() as i64),
                ]))?;
            }
            return Ok(());
        }
    }
    if query.contains(".dbo.DBSchema") {
        return each(sqlrow(vec![binary(&source.published_schema)]));
    }
    if query.contains(".dbo.SchemaStorage") {
        for row in &source.schema_storage {
            each(sqlrow(vec![
                int(row.id),
                int(row.status),
                binary(&row.current_schema),
                binary(&row.new_generation_created),
                binary(&row.new_generation_dropped),
            ]))?;
        }
        return Ok(());
    }
    bail!("unexpected CF snapshot observation")
}
struct Session(ConfigurationSnapshot, Vec<SqlValue>, Vec<SqlValue>);
impl SqlSession for Session {
    fn read_rows(
        &mut self,
        query: &str,
        _: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        if query == YEAR_OFFSET_SELECT || query == STAGE_CLOCK_SELECT {
            let values = if query == YEAR_OFFSET_SELECT {
                &self.1
            } else {
                &self.2
            };
            for value in values {
                each(sqlrow(vec![value.clone()]))?;
            }
            return Ok(());
        }
        read(&self.0, query, each)
    }
}
struct Client {
    source: ConfigurationSnapshot,
    case: Case,
    durable: Mutex<ConfigurationSnapshot>,
    late: AtomicBool,
    used: AtomicBool,
}
impl SqlClient for Client {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        bail!("legacy work is not permitted")
    }
    fn run_script_with_precommit(
        &self,
        work: &str,
        _: ScriptVariables,
        observe: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        let first = work
            .find("ordinary core storage tables")
            .expect("preflight before locks");
        let lock = work.find("TABLOCK").expect("read lock");
        let recheck = work
            .find("CF core relation identity changed")
            .expect("identity after locks");
        assert!(first < lock && lock < recheck);
        assert!(
            work.contains("CF stage requires visible ordinary _YearOffset layout")
                && work.contains("FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK)")
        );
        assert!(!work.contains("DELETE FROM") && !work.contains("INSERT INTO dbo."));
        if matches!(
            self.case,
            Case::NonordinaryRelation | Case::ChangedIdentity | Case::OffsetLayout
        ) {
            bail!("synthetic catalog refusal")
        }
        observe(&mut Session(
            self.source.clone(),
            self.case.offsets(false),
            vec![],
        ))?;
        Ok(SqlCommitReceipt {
            session_id: 1,
            database_id: 2,
        })
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        bail!("legacy execute is not permitted")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        bail!("legacy JSON is not permitted")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        bail!("pooled stage is not permitted")
    }
    fn read_rows(
        &self,
        _: &str,
        _: &[SqlParam<'_>],
        _: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        bail!("ordinary CF load must not read through a pooled session")
    }
    fn run_local_stage_with_precommit(
        &self,
        stage: &LocalStage<'_>,
        work: &str,
        variables: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
        observe: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        self.used.store(true, Ordering::SeqCst);
        assert_eq!(variables, ScriptVariables::Refuse);
        assert_eq!(stage.table, "#ibcmd_cf_load");
        assert!(stage.create.starts_with("CREATE TABLE #ibcmd_cf_load"));
        assert_eq!(
            stage.columns,
            ["FileName", "DataSize", "PartNo", "BinaryData"]
        );
        assert!(work.contains("BEGIN TRANSACTION") && !work.contains("COMMIT TRANSACTION"));
        assert!(
            work.contains("sp_getapplock") && work.contains("ConfigSave snapshot preimage changed")
        );
        assert!(
            work.contains("CF source relation identity changed")
                && work.contains("CF core relation identity changed")
        );
        assert!(
            work.contains("Config snapshot preimage changed")
                && work.contains("Files snapshot preimage changed")
        );
        assert!(work.contains("DBSchema snapshot changed") && work.contains("SchemaStorage"));
        assert!(
            work.contains("ConfigSave key layout")
                && work.contains("unclassified INSERT constraints")
        );
        assert!(work.contains(&format!("IF ROWCOUNT_BIG()<>{}", self.source.staged.len())));
        assert!(work.contains(&format!("IF ROWCOUNT_BIG()<>{}", stage.rows.len())));
        assert!(work.contains("Creation<>@cf_stamp OR Modified<>@cf_stamp"));
        let guard = work.find("_YearOffset changed since planning").unwrap();
        let stamp = work
            .find(&format!(
                "DATEADD(year,{},SYSUTCDATETIME())",
                self.case.offset()
            ))
            .unwrap();
        let deletion = work.find("DELETE FROM dbo.ConfigSave").unwrap();
        assert!(guard < stamp && stamp < deletion);
        assert!(work.contains(&format!(
            "FROM dbo._YearOffset WHERE Offset={}",
            self.case.offset()
        )));
        assert!(work.contains("CF stage clock receipt differs"));
        assert!(
            !work.contains("DELETE FROM dbo.Config;") && !work.contains("DELETE FROM dbo.Params")
        );
        assert!(!work.contains("tempdb.dbo."));
        if matches!(self.case, Case::Layout | Case::OffsetChangedBeforeWrite) {
            bail!("simulated layout refusal before DML");
        }
        let mut actual = self.source.clone();
        actual.staged.clear();
        for values in stage.rows {
            check()?;
            let [
                SqlParam::Text(name),
                SqlParam::I64(size),
                SqlParam::I32(part),
                SqlParam::Binary(bytes),
            ] = values.as_slice()
            else {
                panic!("expected typed stage params")
            };
            let mut row = stored(name, bytes);
            let row_clock = if self.case == Case::ClockMismatch {
                StoredTimestamp::SqlServer("4026-01-02T00:00:00".into())
            } else {
                StoredTimestamp::SqlServer(self.case.clock().into())
            };
            row.creation = row_clock.clone();
            row.modified = row_clock;
            row.data_size = u64::try_from(*size)?;
            row.part = u32::try_from(*part)?;
            if self.case == Case::DeletedDrift && *name == "deleted" {
                row.bytes[0] ^= 1;
            }
            actual.staged.push(row);
        }
        actual
            .staged
            .sort_by(|a, b| (&a.name, a.part).cmp(&(&b.name, b.part)));
        if self.case == Case::RetainedDrift {
            actual.params[0].attributes ^= 1;
        }
        let clocks = if self.case == Case::ClockMissing {
            vec![]
        } else {
            vec![text(self.case.clock())]
        };
        let mut session = Session(actual, self.case.offsets(true), clocks);
        observe(&mut session)?;
        self.late.store(true, Ordering::SeqCst);
        check()?; // real dedicated adapter checks again after held state observation
        *self.durable.lock().unwrap() = session.0;
        Ok(SqlCommitReceipt {
            session_id: 1,
            database_id: 2,
        })
    }
}

#[test]
fn stage_clock_uses_the_held_typed_year_offset_and_requires_the_exact_receipt() {
    let _engine = ibcmd_cancel::engine();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
    for case in [
        Case::OffsetZero,
        Case::OffsetOther,
        Case::OffsetMissing,
        Case::OffsetDuplicate,
        Case::OffsetMalformed,
        Case::OffsetOverflow,
        Case::OffsetLayout,
        Case::OffsetChangedBeforeWrite,
        Case::OffsetChangedAfterWrite,
        Case::ClockMissing,
        Case::ClockMismatch,
    ] {
        let rows = cf_load_rows(&input).unwrap();
        let source = fixture(&rows);
        let client = Client {
            source: source.clone(),
            case,
            durable: Mutex::new(source.clone()),
            late: AtomicBool::new(false),
            used: AtomicBool::new(false),
        };
        let result = load_with_client(&client, "synthetic", rows, &mut || Ok(()));
        let durable = client.durable.lock().unwrap();
        if matches!(case, Case::OffsetZero | Case::OffsetOther) {
            result.unwrap();
            let clock = StoredTimestamp::SqlServer(case.clock().into());
            assert!(
                durable
                    .staged
                    .iter()
                    .all(|row| row.creation == clock && row.modified == clock)
            );
            assert_ne!(durable.staged, source.staged);
        } else {
            assert!(result.is_err(), "{case:?} must refuse");
            assert_eq!(*durable, source, "{case:?} changed the durable preimage");
        }
        assert_eq!(
            client.used.load(Ordering::SeqCst),
            !matches!(
                case,
                Case::OffsetMissing
                    | Case::OffsetDuplicate
                    | Case::OffsetMalformed
                    | Case::OffsetOverflow
                    | Case::OffsetLayout
            )
        );
    }
}

#[test]
fn selected_planner_refusal_cannot_start_a_durable_stage() {
    let _engine = ibcmd_cancel::engine();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
    let rows = cf_load_rows(&input).unwrap();
    let source = fixture(&rows);
    let client = Client {
        source: source.clone(),
        case: Case::Valid,
        durable: Mutex::new(source.clone()),
        late: AtomicBool::new(false),
        used: AtomicBool::new(false),
    };
    let result = stage_with_client::<()>(
        &client,
        "synthetic",
        |held| {
            assert_eq!(held, &source);
            bail!("selected stage cannot replace an existing preparation")
        },
        &mut || Ok(()),
        &mut || Ok(()),
    );
    assert!(result.is_err());
    assert!(!client.used.load(Ordering::SeqCst));
    assert_eq!(*client.durable.lock().unwrap(), source);
}

#[test]
fn late_selected_source_custody_refusal_rolls_back_complete_stage() {
    let _engine = ibcmd_cancel::engine();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
    let rows = cf_load_rows(&input).unwrap();
    let source = fixture(&rows);
    let client = Client {
        source: source.clone(),
        case: Case::Valid,
        durable: Mutex::new(source.clone()),
        late: AtomicBool::new(false),
        used: AtomicBool::new(false),
    };
    let entries = rows
        .into_iter()
        .map(|row| (row.file_name, row.blob))
        .collect();
    let mut receipts = 0;
    let result = stage_with_client(
        &client,
        "synthetic",
        |held| crate::file_infobase::plan_cf_stage_entries(&held.active, entries),
        &mut || Ok(()),
        &mut || {
            receipts += 1;
            ensure!(receipts == 1, "held source changed before commit");
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(receipts, 2);
    assert!(client.used.load(Ordering::SeqCst));
    assert_eq!(*client.durable.lock().unwrap(), source);
}

#[test]
fn cf_load_refuses_nonordinary_replaced_core_and_active_dynamic_alias_before_write() {
    let _engine = ibcmd_cancel::engine();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
    for case in [
        Case::NonordinaryRelation,
        Case::ChangedIdentity,
        Case::ActiveAlias,
        Case::DynamicParams,
        Case::UnsettledSchema,
    ] {
        let rows = cf_load_rows(&input).unwrap();
        let mut source = fixture(&rows);
        if case == Case::ActiveAlias {
            let name = "ordinary_dynupdate_tail";
            source.active.push(stored(name, &[0]));
            let version = source
                .active
                .iter_mut()
                .find(|row| row.name == "versions")
                .unwrap();
            let patched = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
                &version.bytes,
                &[name.into()],
                false,
            )
            .unwrap();
            version.data_size = patched.blob.len() as u64;
            version.bytes = patched.blob;
            source.active.sort_by(|a, b| a.name.cmp(&b.name));
        }
        if case == Case::DynamicParams {
            source
                .params
                .push(stored("DynamicallyUpdated", b"ordinary test marker"));
        }
        if case == Case::UnsettledSchema {
            source.schema_storage[0].status = 101;
        }
        let client = Client {
            source: source.clone(),
            case,
            durable: Mutex::new(source.clone()),
            late: AtomicBool::new(false),
            used: AtomicBool::new(false),
        };
        let result = load_with_client(&client, "synthetic", rows, &mut || Ok(()));
        assert!(result.is_err(), "{case:?} unexpectedly published");
        assert!(!client.used.load(Ordering::SeqCst));
        assert_eq!(*client.durable.lock().unwrap(), source);
    }
}
#[test]
fn cf_load_uses_held_local_stage_and_refuses_changed_deleted_or_retained_rows() {
    let _engine = ibcmd_cancel::engine();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
    for case in [
        Case::Valid,
        Case::DeletedDrift,
        Case::RetainedDrift,
        Case::Cancel,
        Case::Layout,
        Case::Incomplete,
    ] {
        let rows = cf_load_rows(&input).unwrap();
        let mut source = fixture(&rows);
        if case == Case::Incomplete {
            source.staged[0].data_size += 1;
        }
        let client = Client {
            source: source.clone(),
            case,
            durable: Mutex::new(source.clone()),
            late: AtomicBool::new(false),
            used: AtomicBool::new(false),
        };
        let result = load_with_client(&client, "synthetic", rows, &mut || {
            if case == Case::Cancel && client.late.load(Ordering::SeqCst) {
                return Err(ibcmd_cancel::Cancelled.into());
            }
            Ok(())
        });
        let durable = client.durable.lock().unwrap();
        if case == Case::Valid {
            let report = result.unwrap();
            assert_eq!(report.config_save_rows_before, 1);
            assert_eq!(report.config_save_rows_after, durable.staged.len() as i64);
            assert_eq!(report.deleted, 1);
            let deleted = durable.staged.iter().find(|r| r.name == "deleted").unwrap();
            let plain =
                ibcmd_restructure::configuration_service::inflate_complete_row(&deleted.bytes)
                    .unwrap();
            assert!(std::str::from_utf8(&plain).unwrap().contains(EXTRA));
        } else {
            let error = result.unwrap_err();
            assert_eq!(*durable, source, "{case:?}: {error:#}");
            if case == Case::Cancel {
                assert!(error.downcast_ref::<ibcmd_cancel::Cancelled>().is_some());
            }
        }
        assert_eq!(client.used.load(Ordering::SeqCst), case != Case::Incomplete);
    }
}
