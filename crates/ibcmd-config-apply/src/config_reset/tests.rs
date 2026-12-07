//! Synthetic ordinary reset admission and dedicated SQL session seam tests.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use super::*;
use crate::{
    mssql_config_apply::versions::deflate_row,
    snapshot::{SchemaState, StoredTimestamp},
    sql::{
        Dbms, ScriptVariables, SqlClient, SqlCommitReceipt, SqlParam, SqlRow, SqlSession, SqlValue,
    },
};

const OWNER: &str = "aaaaaaaa-2222-4222-8222-222222222222";
const BODY: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const G0: &str = "11111111-1111-4111-8111-111111111111";
const G1: &str = "33333333-3333-4333-8333-333333333333";

fn row(name: &str, plain: &str) -> StoredRow {
    let bytes = deflate_row(plain.as_bytes()).unwrap();
    let time = StoredTimestamp::SqlServer("4026-01-01T00:00:00".into());
    StoredRow {
        name: name.into(),
        part: 0,
        creation: time.clone(),
        modified: time,
        attributes: 5,
        data_size: bytes.len() as u64,
        bytes,
    }
}
fn versions(generation: &str) -> StoredRow {
    row(
        service::VERSIONS,
        &format!("{{1,2,\"\",{generation},\"{OWNER}\",{G0}}}"),
    )
}
fn ordinary(generation: &str) -> Vec<StoredRow> {
    vec![
        row(service::ROOT, &format!("{{2,{OWNER},}}")),
        row(service::VERSION, "{{216,0,{80327,0}}}"),
        row(OWNER, "{ordinary}"),
        versions(generation),
    ]
}
fn fixture(first: bool) -> ConfigurationSnapshot {
    let schema = ibcmd_restructure_engine::restructure::storage::EMPTY_GENERATION.to_vec();
    let active = if first { vec![] } else { ordinary(G0) };
    let staged = if first {
        ordinary(G1)
    } else {
        vec![versions(G1), row(OWNER, "{ordinary changed}")]
    };
    ConfigurationSnapshot {
        active,
        staged,
        params: vec![row("retained-param", "{synthetic}")],
        files: vec![row("retained-file", "{synthetic}")],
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

#[test]
fn complete_first_later_and_repeat_are_admitted_without_inventing_a_generation() {
    for first in [false, true] {
        let mut source = fixture(first);
        let before = source.clone();
        assert_eq!(admit(&source).unwrap(), source.staged.len());
        assert_eq!(source, before);
        source.staged.clear();
        assert_eq!(admit(&source).unwrap(), 0);
        require_retained(&before, &source).unwrap();
    }
}

#[test]
fn same_generation_complete_stage_is_discardable_but_not_an_apply_input() {
    let mut source = fixture(false);
    source.staged[0] = versions(G0);
    assert!(source.validate().is_err());
    assert_eq!(admit(&source).unwrap(), source.staged.len());
}

#[test]
fn cf_replacement_roster_requires_complete_ordinary_active_rows_and_keeps_native_tail() {
    let mut active = ordinary(G0);
    active[3] = row(
        service::VERSIONS,
        &format!("{{1,1,\"\",{G0},\"{OWNER}\",{G0},\"{BODY}\",{G1}}}"),
    );
    active.push(row(BODY, "{ordinary body}"));
    let names = ordinary_active_inventory(&active).unwrap();
    assert!(names.contains(BODY));
    assert!(names.contains(OWNER));
    assert!(ordinary_active_inventory(&[]).unwrap().is_empty());
    for marker in [
        "commit",
        "DYNAMICCOMMIT",
        "dbStruFinal",
        "ordinary.NEW",
        "DynamicallyUpdated",
        "ordinary_dynupdate_tail",
        "deleted",
    ] {
        let mut bad = active.clone();
        bad[3] = row(
            service::VERSIONS,
            &format!("{{1,1,\"\",{G0},\"{OWNER}\",{G0},\"{BODY}\",{G1},\"{marker}\",{G0}}}"),
        );
        bad.push(row(marker, "{synthetic marker}"));
        assert!(ordinary_active_inventory(&bad).is_err(), "{marker}");
    }
    let mut unbound = active.clone();
    unbound.pop();
    assert!(ordinary_active_inventory(&unbound).is_err());
    let mut unlisted = active.clone();
    unlisted.push(row("unlisted", "{ordinary}"));
    assert!(ordinary_active_inventory(&unlisted).is_err());
    let mut incomplete = active;
    incomplete[0].data_size += 1;
    assert!(ordinary_active_inventory(&incomplete).is_err());
}

#[test]
fn cf_context_preserves_settled_schema_and_refuses_unfinished_context() {
    let source = fixture(false);
    require_ordinary_stage_context(&source).unwrap();
    let mut dynamic = source.clone();
    dynamic
        .params
        .push(row("DynamicallyUpdated", "{ordinary test marker}"));
    assert!(require_ordinary_stage_context(&dynamic).is_err());
    let mut unsettled = source;
    unsettled.schema_storage[0].status = 101;
    assert!(require_ordinary_stage_context(&unsettled).is_err());
}

#[test]
fn native_counted_prefix_binds_all_active_and_prepared_pairs() {
    // Native database maps omit embedded service pairs, but may have a
    // one-/two-pair count deficit (measured in #390's database controls).
    let mut source = fixture(false);
    let map = |generation, count| {
        row(
            service::VERSIONS,
            &format!("{{1,{count},\"\",{generation},\"{OWNER}\",{G0},\"{BODY}\",{G1}}}"),
        )
    };
    source.active[3] = map(G0, 2);
    source.active.push(row(BODY, "{ordinary body}"));
    for generation in [G1, G0] {
        source.staged[0] = map(generation, 1);
        let before = source.clone();
        assert_eq!(admit(&source).unwrap(), source.staged.len());
        let mut after = source.clone();
        after.staged.clear();
        assert_eq!(admit(&after).unwrap(), 0);
        require_retained(&before, &after).unwrap();
    }
    // The native count-prefix semantics are independent of embedded service
    // entries. Retain/check such entries too against the complete inventory.
    let with_services = |generation| {
        row(
            service::VERSIONS,
            &format!(
                "{{1,2,\"\",{generation},\"{OWNER}\",{G0},\"root\",{G0},\"version\",{G0},\"versions\",{G0},\"{BODY}\",{G1}}}"
            ),
        )
    };
    let mut expanded = source.clone();
    expanded.active[3] = with_services(G0);
    expanded.staged[0] = with_services(G1);
    assert_eq!(admit(&expanded).unwrap(), expanded.staged.len());
    expanded.active.retain(|row| row.name != service::ROOT);
    assert!(admit(&expanded).is_err());

    // The tail is real inventory, never optional garbage past the count.
    let mut unbound = source.clone();
    unbound.active.pop();
    assert!(admit(&unbound).is_err());
    let mut missing_owner = source.clone();
    missing_owner.active.retain(|row| row.name != OWNER);
    assert!(admit(&missing_owner).is_err());
    let mut unlisted = source.clone();
    unlisted.staged.push(row("unlisted", "{unlisted}"));
    assert!(admit(&unlisted).is_err());
    for invalid in [
        format!("{{1,0,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\",{G1}}}"),
        format!("{{1,4,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\",{G1}}}"),
        format!("{{1,1,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\"}}"),
        format!("{{1,1,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\",bad}}"),
        format!(
            "{{1,1,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\",{G1},\"{}\",{G0}}}",
            BODY.to_uppercase()
        ),
        // Physically present object data is required for a non-nil entry.
        format!("{{1,1,\"\",{G1},\"{OWNER}\",{G0},\"{BODY}\",{G1},\"missing\",{G0}}}"),
    ] {
        let mut bad = source.clone();
        bad.staged[0] = row(service::VERSIONS, &invalid);
        assert!(admit(&bad).is_err(), "accepted {invalid}");
    }
}

#[test]
fn rejects_truncated_missing_unlisted_ambiguous_and_unfinished_inventory() {
    let mut source = fixture(false);
    source.staged[1].data_size += 1;
    assert!(admit(&source).is_err());
    let mut source = fixture(false);
    source.staged.retain(|row| row.name != service::VERSIONS);
    assert!(admit(&source).is_err());
    let mut source = fixture(false);
    source.staged.push(row("unlisted", "{row}"));
    assert!(admit(&source).is_err());
    let mut source = fixture(false);
    source.active.push(row("unclassified", "{row}"));
    assert!(admit(&source).is_err());
    let mut source = fixture(false);
    let original = source.staged.pop().unwrap();
    let split = original.bytes.len() / 2;
    let mut part0 = original.clone();
    part0.bytes.truncate(split);
    let mut part1 = original;
    part1.part = 1;
    part1.bytes = part1.bytes.split_off(split);
    // Same canonical physical identity with inconsistent part spelling.
    part1.name = part1.name.to_uppercase();
    source.staged.extend([part0, part1]);
    assert!(admit(&source).is_err());
    for marker in [
        "commit",
        "dynamicCommit",
        "dbStruFinal",
        "convertPhase",
        "erase_save",
        "ordinary.new",
        "DynamicallyUpdated",
    ] {
        let mut source = fixture(false);
        source.staged.push(row(marker, "0"));
        assert!(admit(&source).is_err(), "{marker}");
    }
    let mut source = fixture(false);
    source.staged.push(row(service::DELETED, "0"));
    assert!(admit(&source).is_ok());
    source.staged.pop();
    source.staged.push(row(service::DELETED, "1"));
    assert!(admit(&source).is_err());
}

#[test]
fn retained_postimage_checks_headers_services_schema_and_stage() {
    let before = fixture(false);
    let mut after = before.clone();
    after.staged.clear();
    require_retained(&before, &after).unwrap();
    after.params[0].attributes ^= 1;
    assert!(require_retained(&before, &after).is_err());
    after.params = before.params.clone();
    after.schema_storage[0].status = 101;
    assert!(require_retained(&before, &after).is_err());
}

fn int(v: i64) -> SqlValue {
    SqlValue::Int(v)
}
fn text(v: &str) -> SqlValue {
    SqlValue::Text(v.into())
}
fn binary(v: &[u8]) -> SqlValue {
    SqlValue::Binary(v.to_vec())
}
fn sqlrow(values: Vec<SqlValue>) -> SqlRow {
    SqlRow {
        result_set: 0,
        values,
    }
}
struct Session {
    empty: bool,
}
impl SqlSession for Session {
    fn read_rows(
        &mut self,
        query: &str,
        _: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        ensure!(
            query == "SELECT COUNT_BIG(*) FROM dbo.ConfigSave",
            "unexpected precommit read"
        );
        each(sqlrow(vec![int(if self.empty { 0 } else { 1 })]))
    }
}

struct Client {
    source: ConfigurationSnapshot,
    work: Mutex<Option<String>>,
    fail_post: bool,
    committed: AtomicBool,
}
impl SqlClient for Client {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        anyhow::bail!("ordinary script cannot own reset commit")
    }
    fn run_script_with_precommit(
        &self,
        work: &str,
        _: ScriptVariables,
        before_commit: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        *self.work.lock().unwrap() = Some(work.into());
        let mut session = Session {
            empty: !self.fail_post,
        };
        before_commit(&mut session)?;
        self.committed.store(true, Ordering::SeqCst);
        Ok(SqlCommitReceipt {
            session_id: 1,
            database_id: 2,
        })
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        anyhow::bail!("unexpected reset write")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        anyhow::bail!("unexpected reset JSON")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        anyhow::bail!("unexpected reset write")
    }
    fn read_rows(
        &self,
        query: &str,
        _: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        for (table, rows) in [
            ("Config", &self.source.active),
            ("ConfigSave", &self.source.staged),
            ("Params", &self.source.params),
            ("Files", &self.source.files),
        ] {
            if query.contains(&format!(".dbo.{table} ORDER BY")) {
                for row in rows {
                    let StoredTimestamp::SqlServer(creation) = &row.creation else {
                        panic!("synthetic SQL clock")
                    };
                    let StoredTimestamp::SqlServer(modified) = &row.modified else {
                        panic!("synthetic SQL clock")
                    };
                    each(sqlrow(vec![
                        text(&row.name),
                        int(i64::from(row.part)),
                        text(creation),
                        text(modified),
                        int(i64::from(row.attributes)),
                        int(row.data_size as i64),
                        binary(&row.bytes),
                        int(row.bytes.len() as i64),
                    ]))?;
                }
                return Ok(());
            }
        }
        if query.contains(".dbo.DBSchema") {
            return each(sqlrow(vec![binary(&self.source.published_schema)]));
        }
        if query.contains(".dbo.SchemaStorage") {
            for row in &self.source.schema_storage {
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
        anyhow::bail!("unexpected reset snapshot read {query}")
    }
}

#[test]
fn mssql_reset_binds_held_before_and_after_then_requires_precommit() {
    for (empty, fail_post) in [(false, false), (true, false), (false, true)] {
        let mut source = fixture(false);
        if empty {
            source.staged.clear();
        }
        let count = source.staged.len();
        let client = Client {
            source,
            work: Mutex::new(None),
            fail_post,
            committed: AtomicBool::new(false),
        };
        let result = mssql(&client, "synthetic");
        if fail_post {
            assert!(result.is_err());
            assert!(!client.committed.load(Ordering::SeqCst));
        } else {
            assert_eq!(result.unwrap(), count);
            assert!(client.committed.load(Ordering::SeqCst));
        }
        let work = client.work.lock().unwrap().clone().unwrap();
        assert_eq!(
            work.matches("snapshot guard requires a transaction")
                .count(),
            2
        );
        assert_eq!(
            work.matches("reset requires the measured ConfigSave column layout")
                .count(),
            2
        );
        for flag in [
            "t.is_ms_shipped=0",
            "t.is_memory_optimized=0",
            "t.is_external=0",
            "t.is_remote_data_archive_enabled=0",
        ] {
            assert_eq!(work.matches(flag).count(), 2);
        }
        assert_eq!(work.matches("OPTION (EXPAND VIEWS)").count(), 12);
        assert_eq!(work.contains("DELETE FROM dbo.ConfigSave;"), !empty);
        assert!(!work.contains("COMMIT TRANSACTION"));
        assert!(!work.contains("DELETE FROM dbo.Config;"));
        assert!(!work.contains("DELETE FROM dbo.Params"));
    }
    let mut source = fixture(false);
    source.staged[1].data_size += 1;
    let client = Client {
        source,
        work: Mutex::new(None),
        fail_post: false,
        committed: AtomicBool::new(false),
    };
    assert!(mssql(&client, "synthetic").is_err());
    assert!(client.work.lock().unwrap().is_none());
    assert!(!client.committed.load(Ordering::SeqCst));
}
