//! Synthetic dedicated SQL transport proof. The logical overlay itself is
//! exercised by real File controls; this is not a native registry seed or
//! a live database test.
use super::*;
use crate::dropin::extension_update::sql::RegistryRow;
use crate::sql::{Dbms, SqlCommitReceipt};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Session,
    Stale,
    Masked,
    Layout,
    InsertReceipt,
    RegistryReceipt,
    DeleteReceipt,
    Postimage,
    Commit,
}

fn ids() -> Vec<i64> {
    (10..10 + Layout::MSSQL_STAGE_RELATIONS.len() as i64).collect()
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
fn row(values: Vec<SqlValue>) -> SqlRow {
    SqlRow {
        result_set: 0,
        values,
    }
}
fn one(n: i64) -> Vec<SqlRow> {
    vec![row(vec![number(n)])]
}
fn clock() -> &'static str {
    "4026-12-06T12:00:00"
}
fn previous_clock() -> &'static str {
    "4026-12-01T00:00:00"
}
fn hex(value: &str) -> Vec<u8> {
    value
        .trim()
        .as_bytes()
        .chunks_exact(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect()
}

fn counts(cas: &Storage, stage: &Storage, registry: &RegistryRows) -> BTreeMap<&'static str, u64> {
    Layout::MSSQL_STAGE_RELATIONS
        .iter()
        .map(|&table| {
            (
                table,
                match table {
                    "ConfigCAS" => cas.len() as u64,
                    "ConfigCASSave" => stage.len() as u64,
                    "_ExtensionsInfo" => registry.len() as u64,
                    "DBSchema" | "SchemaStorage" | "_YearOffset" => 1,
                    _ => 0,
                },
            )
        })
        .collect()
}

fn fixture(version: Version, marker: bool) -> ExistingCapture {
    // Independently retained *envelope* witness, not a fabricated
    // installed SQL database. The physical transport graph is synthetic.
    let (snapshot, before) = if version == Version::V2_20 {
        (
            include_str!(
                "../../../tests/fixtures/native-evidence/extension-apply-83272214/registry-snapshot.json"
            ),
            include_str!(
                "../../../tests/fixtures/native-evidence/extension-apply-83272214/registry-before.hex"
            ),
        )
    } else {
        (
            include_str!(
                "../../../tests/fixtures/native-evidence/extension-apply-851150/registry-snapshot.json"
            ),
            include_str!(
                "../../../tests/fixtures/native-evidence/extension-apply-851150/registry-before.hex"
            ),
        )
    };
    let snapshot: serde_json::Value = serde_json::from_str(snapshot).unwrap();
    let epoch: [u8; 8] = snapshot["version"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap() as u8)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let before = hex(before);
    let info = crate::mssql_extensions::decode_extension_zipped_info(&before).unwrap();
    let old_digest = hex(&info.active_cas_root).try_into().unwrap();
    let mut registry = RegistryRows::new();
    for (id, name, order) in [([1; 16], "One", 1), ([2; 16], "Peer", 2)] {
        registry.insert(
            id,
            RegistryRow {
                id,
                name: name.into(),
                order,
                purpose: 1,
                scope: 1,
                distributed: false,
                blob: before.clone(),
                master: RegistryLayout::EMPTY_FILE_MASTER_NODE.into(),
                update_time: previous_clock().into(),
                epoch: Epoch::Ms(epoch),
            },
        );
    }
    let content = b"synthetic verified transport content".to_vec();
    let new_digest: [u8; 20] = sha1::Sha1::digest(&content).into();
    let hash = format!("{:x}", sha1::Sha1::digest(&content));
    let selected_name = format!("{}__configinfo", extension_namespace_prefix([1; 16]));
    let peer_name = format!("{}__configinfo", extension_namespace_prefix([2; 16]));
    let mut stage = Storage::new();
    for (name, bytes) in [
        (&selected_name, content.as_slice()),
        (&peer_name, &b"peer untouched"[..]),
    ] {
        stage.insert(
            (name.clone(), 0),
            PhysicalRow::immutable(name, previous_clock(), bytes).unwrap(),
        );
    }
    let mut cas = Storage::new();
    let old_hash = format!("{:x}", sha1::Sha1::digest(b"independent existing content"));
    cas.insert(
        (old_hash.clone(), 0),
        PhysicalRow::immutable(&old_hash, previous_clock(), b"independent existing content")
            .unwrap(),
    );
    if marker {
        let name = activation::mssql_final_marker([1; 16]);
        cas.insert(
            (name.clone(), 0),
            PhysicalRow::immutable(&name, previous_clock(), &[]).unwrap(),
        );
    }
    let markers = registry
        .keys()
        .map(|id| activation::mssql_final_marker(*id))
        .collect();
    let mut captured = ExistingCapture {
        ids: ids(),
        counts: counts(&cas, &stage, &registry),
        protected: [0; 32],
        offset: 2000,
        markers,
        cas,
        stage,
        registry,
        selected: Some(activation::Selected {
            register: None,
            id: [1; 16],
            old_digest,
            new_digest,
            old_version: info.version,
            new_version: "1.0.909".into(),
            physical_names: BTreeSet::from([selected_name]),
            cas: BTreeMap::from([(hash, content)]),
        }),
    };
    let mut session = FakeSession::new(&captured, Fault::None);
    captured.protected = retained_except(
        &mut SessionReader(&mut session),
        &captured.counts,
        RETAINED_EXCLUSIONS,
    )
    .unwrap();
    captured
}

struct FakeSession {
    cas: Storage,
    stage: Storage,
    registry: RegistryRows,
    fault: Fault,
    writes: usize,
    gate: usize,
}
impl FakeSession {
    fn new(c: &ExistingCapture, fault: Fault) -> Self {
        Self {
            cas: c.cas.clone(),
            stage: c.stage.clone(),
            registry: c.registry.clone(),
            fault,
            writes: 0,
            gate: 0,
        }
    }
    fn physical(r: &PhysicalRow) -> SqlRow {
        row(vec![
            text(&r.name),
            number(r.part as i64),
            text(&r.creation),
            text(&r.modified),
            number(r.attributes as i64),
            number(r.total as i64),
            binary(&r.bytes),
            number(r.bytes.len() as i64),
        ])
    }
    fn result(&mut self, q: &str, p: &[SqlParam<'_>]) -> Result<Vec<SqlRow>> {
        let empty = crate::restructure::storage::EMPTY_GENERATION;
        if q.contains("sys.dm_exec_sessions") {
            self.gate += 1;
            ensure!(self.fault != Fault::Session, "synthetic foreign session");
            return Ok(vec![]);
        }
        if q.starts_with("DECLARE @ibcmd_trancount ") {
            return Ok(vec![row(vec![number(1), number(1)])]);
        }
        if q == mssql_extension_stage_admission() {
            let mut values = vec![number(1), number(1)];
            values.extend(ids().into_iter().map(number));
            values.extend([number(0), number(i64::from(self.fault == Fault::Masked))]);
            return Ok(vec![row(values)]);
        }
        if q.contains("WITH (TABLOCK") {
            let table = Layout::MSSQL_STAGE_RELATIONS
                .iter()
                .find(|table| q.contains(&format!(".dbo.[{table}]")))
                .unwrap();
            assert_eq!(
                q.contains("TABLOCKX"),
                matches!(*table, "_ExtensionsInfo" | "ConfigCAS" | "ConfigCASSave")
            );
            return Ok(one(
                counts(&self.cas, &self.stage, &self.registry)[*table] as i64
            ));
        }
        if q.starts_with("SELECT COUNT_BIG(*) FROM sys.triggers")
            || q.starts_with("SELECT COUNT_BIG(*) FROM sys.foreign_keys")
            || q.starts_with("SELECT COUNT_BIG(*) FROM sys.sql_expression_dependencies")
        {
            return Ok(one(0));
        }
        if q.starts_with("SELECT OBJECT_NAME(c.object_id)") {
            let (tables, columns): (&[&str], &[(&str, &str, i64, i64, i64)]) =
                if q.contains("dbo.ConfigCAS") {
                    (
                        &[
                            "Config",
                            "ConfigSave",
                            "ConfigCAS",
                            "ConfigCASSave",
                            "Params",
                        ],
                        Layout::MSSQL_STORAGE_COLUMNS,
                    )
                } else {
                    (
                        &["_ExtensionsInfo", "_ExtensionsInfoNGS"],
                        Layout::MSSQL_REGISTRY_COLUMNS,
                    )
                };
            let mut rows = Vec::new();
            for table in tables {
                for (i, (name, kind, width, precision, scale)) in columns.iter().enumerate() {
                    rows.push(row(vec![
                        text(table),
                        number((i + 1) as i64),
                        text(name),
                        text(kind),
                        number(*width),
                        number(*precision),
                        number(*scale),
                        number(1),
                    ]));
                }
            }
            return Ok(rows);
        }
        if q.starts_with("SELECT CONVERT(bigint,c.column_id)") {
            return Ok(Layout::MSSQL_STORAGE_COLUMNS
                .iter()
                .enumerate()
                .map(|(i, (name, kind, width, precision, scale))| {
                    row(vec![
                        number((i + 1) as i64),
                        text(name),
                        text(kind),
                        number(*width),
                        number(*precision),
                        number(*scale),
                        number(1),
                    ])
                })
                .collect());
        }
        if q == TARGET_INDEX || q == TARGET_INDEX.replace("ConfigCASSave", "ConfigCAS") {
            return Ok(one(i64::from(self.fault != Fault::Layout)));
        }
        if q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Config ")
            || q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Params ")
        {
            return Ok(vec![]);
        }
        if q.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
            return Ok(vec![row(vec![binary(empty)])]);
        }
        if q.starts_with("SELECT CONVERT(bigint,SchemaID)") {
            return Ok(vec![row(vec![
                number(0),
                number(crate::restructure::storage::STATUS_IDLE),
                binary(empty),
                binary(empty),
                binary(empty),
            ])]);
        }
        if q.starts_with("SELECT CONVERT(bigint,Offset)") {
            return Ok(one(2000));
        }
        if q.starts_with("SELECT COUNT_BIG(*) FROM dbo._ExtensionsRestruct") {
            return Ok(one(0));
        }
        if q.starts_with("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName))") {
            return Ok(vec![row(vec![
                number(self.registry.len() as i64),
                number(20),
                number(300),
                number(68),
            ])]);
        }
        if q.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
            if q.contains("FROM dbo._ExtensionsInfoNGS") {
                return Ok(vec![]);
            }
            return Ok(self
                .registry
                .values()
                .map(|r| {
                    let Epoch::Ms(epoch) = r.epoch else {
                        panic!("wrong epoch")
                    };
                    row(vec![
                        binary(&r.id),
                        text(&r.name),
                        number(r.order),
                        number(r.purpose),
                        number(r.scope),
                        binary(&[u8::from(r.distributed)]),
                        binary(&r.blob),
                        text(&r.master),
                        text(&r.update_time),
                        binary(&epoch),
                    ])
                })
                .collect());
        }
        if q.starts_with(&format!("SELECT {STORAGE_PROJECTION}")) {
            let store = if q.contains("FROM dbo.ConfigCAS ") {
                Some(&self.cas)
            } else if q.contains("FROM dbo.ConfigCASSave ") {
                Some(&self.stage)
            } else {
                None
            };
            let Some(store) = store else {
                return Ok(vec![]);
            };
            let mut rows = store.values().map(Self::physical).collect::<Vec<_>>();
            if q.contains("FROM dbo.ConfigCAS ")
                && ((self.fault == Fault::Stale && self.writes == 0)
                    || (self.fault == Fault::Postimage && self.writes > 0))
                && !rows.is_empty()
            {
                rows[0].values[3] = text("4026-12-05T00:00:00");
            }
            return Ok(rows);
        }
        if q.starts_with("SELECT CONVERT(nvarchar(19),CONVERT(datetime2(0),DATEADD") {
            assert_eq!(p, [SqlParam::I32(2000)]);
            return Ok(vec![row(vec![text(clock())])]);
        }
        if q.starts_with("INSERT INTO dbo.ConfigCAS ") {
            let [
                SqlParam::Text(name),
                SqlParam::Text(time),
                SqlParam::I32(0),
                SqlParam::I64(size),
                SqlParam::Binary(bytes),
                SqlParam::I32(0),
            ] = p
            else {
                panic!("bad CAS insertion receipt")
            };
            assert_eq!(*size, bytes.len() as i64);
            assert!(
                self.cas
                    .insert(
                        (name.to_string(), 0),
                        PhysicalRow::immutable(name, time, bytes).unwrap()
                    )
                    .is_none()
            );
            self.writes += 1;
            return Ok(vec![row(vec![binary(&encoded_name(
                if self.fault == Fault::InsertReceipt {
                    "not selected"
                } else {
                    name
                },
            ))])]);
        }
        if q.starts_with("UPDATE dbo.ConfigCAS SET Modified") {
            let [SqlParam::Binary(name), SqlParam::Text(time)] = p else {
                panic!("wrong marker update")
            };
            let name = String::from_utf16(
                &name
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            self.cas.get_mut(&(name.clone(), 0)).unwrap().modified = time.to_string();
            self.writes += 1;
            return Ok(vec![row(vec![binary(&encoded_name(&name))])]);
        }
        if q.starts_with("UPDATE dbo._ExtensionsInfo SET _ExtensionZippedInfo") {
            let [
                SqlParam::Binary(id),
                SqlParam::Binary(previous),
                SqlParam::Binary(blob),
                SqlParam::Binary(prior),
                SqlParam::Text(time),
            ] = p
            else {
                panic!("wrong registry publication")
            };
            let id: [u8; 16] = (*id).try_into().unwrap();
            let r = self.registry.get_mut(&id).unwrap();
            assert_eq!(r.blob.as_slice(), *prior);
            let Epoch::Ms(old) = r.epoch else { panic!() };
            assert_eq!(old.as_slice(), *previous);
            let next = (u64::from_be_bytes(old) + 1).to_be_bytes();
            r.blob = blob.to_vec();
            r.epoch = Epoch::Ms(next);
            r.update_time = time.to_string();
            self.writes += 1;
            return Ok(if self.fault == Fault::RegistryReceipt {
                vec![]
            } else {
                vec![row(vec![binary(&next)])]
            });
        }
        if q.starts_with("DELETE dbo.ConfigCASSave OUTPUT") {
            let [SqlParam::Binary(name)] = p else {
                panic!("wrong stage consumption")
            };
            let name = String::from_utf16(
                &name
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            assert!(self.stage.remove(&(name.clone(), 0)).is_some());
            self.writes += 1;
            return Ok(if self.fault == Fault::DeleteReceipt {
                vec![]
            } else {
                vec![row(vec![binary(&encoded_name(&name))])]
            });
        }
        anyhow::bail!("unexpected synthetic SQL publication operation: {q}")
    }
}
impl SqlSession for FakeSession {
    fn read_rows(
        &mut self,
        q: &str,
        p: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        for r in self.result(q, p)? {
            each(r)?;
        }
        Ok(())
    }
}
struct Mock {
    captured: ExistingCapture,
    fault: Fault,
    outcome: Mutex<Option<(Storage, Storage, RegistryRows)>>,
    attempts: Mutex<(usize, usize, usize)>,
}
impl SqlClient for Mock {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        anyhow::bail!("unguarded script")
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        anyhow::bail!("unguarded mutation")
    }
    fn read_rows(
        &self,
        _: &str,
        _: &[SqlParam<'_>],
        _: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        anyhow::bail!("unbound read")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        anyhow::bail!("unexpected JSON query")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        anyhow::bail!("unguarded bulk mutation")
    }
    fn run_script_with_precommit_guarded(
        &self,
        script: &str,
        _: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
        callback: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        assert!(
            script.contains("USE [synthetic]")
                && script.contains("SERIALIZABLE; BEGIN TRANSACTION;")
                && !script.contains("COMMIT")
        );
        let mut session = FakeSession::new(&self.captured, self.fault);
        let result = check()
            .and_then(|()| callback(&mut session))
            .and_then(|()| check());
        let mut attempts = self.attempts.lock().unwrap();
        attempts.0 += 1;
        attempts.1 += session.writes;
        if let Err(error) = result {
            attempts.2 += 1;
            return Err(error);
        }
        if self.fault == Fault::Commit {
            anyhow::bail!("synthetic COMMIT acknowledgement not confirmed")
        }
        assert_eq!(session.gate, 2);
        *self.outcome.lock().unwrap() = Some((session.cas, session.stage, session.registry));
        Ok(SqlCommitReceipt {
            session_id: 1,
            database_id: 2,
        })
    }
}

#[test]
fn measured_mssql_existing_extension_publication_is_atomic_and_profile_bound() {
    let _engine = ibcmd_cancel::engine();
    for (version, marker) in [
        (Version::V2_20, false),
        (Version::V2_20, true),
        (Version::V2_21, false),
        (Version::V2_21, true),
    ] {
        for fault in [
            Fault::None,
            Fault::Session,
            Fault::Stale,
            Fault::Masked,
            Fault::Layout,
            Fault::InsertReceipt,
            Fault::RegistryReceipt,
            Fault::DeleteReceipt,
            Fault::Postimage,
            Fault::Commit,
        ] {
            let captured = fixture(version, marker);
            let mock = Mock {
                captured: fixture(version, marker),
                fault,
                outcome: Mutex::new(None),
                attempts: Mutex::new((0, 0, 0)),
            };
            let result = publish_existing(&mock, "synthetic", &captured, "One", version);
            let success = fault == Fault::None && !(version == Version::V2_21 && marker);
            assert_eq!(
                result.is_ok(),
                success,
                "{version:?}/{marker}/{fault:?}: {:?}",
                result.err()
            );
            let outcome = mock.outcome.lock().unwrap();
            let attempts = *mock.attempts.lock().unwrap();
            assert_eq!(attempts.0, 1);
            if success {
                let (cas, stage, registry) = outcome.as_ref().unwrap();
                let selected = captured.selected.as_ref().unwrap();
                let expected = expected_postimage(&captured, selected, version, clock()).unwrap();
                assert_eq!((cas, stage), (&expected.0, &expected.1));
                assert_eq!(registry[&[2; 16]], captured.registry[&[2; 16]]);
                assert!(attempts.1 > 0);
                assert_eq!(attempts.2, 0);
                let marker_name = activation::mssql_final_marker([1; 16]);
                assert_eq!(
                    cas.contains_key(&(marker_name, 0)),
                    version == Version::V2_20
                );
            } else {
                assert!(outcome.is_none());
                if fault != Fault::Commit {
                    assert_eq!(attempts.2, 1)
                }
                if matches!(
                    fault,
                    Fault::Session | Fault::Stale | Fault::Masked | Fault::Layout
                ) || version == Version::V2_21 && marker
                {
                    assert_eq!(attempts.1, 0)
                }
            }
        }
    }
}

#[test]
fn measured_mssql_existing_stage_rechecks_marker_ownership_and_cas_collision() {
    let _engine = ibcmd_cancel::engine();
    let captured = fixture(Version::V2_20, true);
    let mut session = FakeSession::new(&captured, Fault::None);
    // The existing #903 staging reader must accept only the exact empty
    // marker of a known registry owner after a successful 27 apply.
    retained(&mut SessionReader(&mut session), &captured.counts).unwrap();
    let unowned = activation::mssql_final_marker([9; 16]);
    session.cas.insert(
        (unowned.clone(), 0),
        PhysicalRow::immutable(&unowned, previous_clock(), &[]).unwrap(),
    );
    let updated = counts(&session.cas, &session.stage, &session.registry);
    assert!(retained(&mut SessionReader(&mut session), &updated).is_err());
    assert!(
        physical(
            &mut SessionReader(&mut session),
            true,
            &captured.markers,
            updated["ConfigCAS"]
        )
        .is_err()
    );
    let mut collision = fixture(Version::V2_20, false);
    let key = collision
        .selected
        .as_ref()
        .unwrap()
        .cas
        .keys()
        .next()
        .unwrap()
        .clone();
    collision.cas.insert(
        (key.clone(), 0),
        PhysicalRow::immutable(&key, previous_clock(), b"other immutable bytes").unwrap(),
    );
    collision.counts = counts(&collision.cas, &collision.stage, &collision.registry);
    let mut session = FakeSession::new(&collision, Fault::None);
    assert!(apply_held(&mut session, "synthetic", &collision, "One", Version::V2_20).is_err());
    assert_eq!(session.writes, 0);
}

#[test]
fn measured_mssql_identical_selected_preparation_only_consumes_its_namespace() {
    let _engine = ibcmd_cancel::engine();
    for version in [Version::V2_20, Version::V2_21] {
        let mut captured = fixture(version, false);
        let selected = captured.selected.as_mut().unwrap();
        selected.new_digest = selected.old_digest;
        let consumed = selected.physical_names.len();
        let mut session = FakeSession::new(&captured, Fault::None);
        apply_held(&mut session, "synthetic", &captured, "One", version).unwrap();
        assert_eq!(session.writes, consumed);
        assert_eq!(session.cas, captured.cas);
        assert_eq!(session.registry, captured.registry);
        assert_eq!(session.stage.len(), captured.stage.len() - consumed);
        assert_eq!(session.gate, 2);
    }
}

#[test]
fn exact_1529_identical_preparation_with_legacy_marker_refuses_without_writes() {
    let _engine = ibcmd_cancel::engine();
    let mut captured = fixture(Version::V2_21, true);
    let selected = captured.selected.as_mut().unwrap();
    selected.new_digest = selected.old_digest;
    let mut session = FakeSession::new(&captured, Fault::None);
    assert!(apply_held(&mut session, "synthetic", &captured, "One", Version::V2_21).is_err());
    assert_eq!(session.writes, 0);
    assert_eq!(session.cas, captured.cas);
    assert_eq!(session.registry, captured.registry);
    assert_eq!(session.stage, captured.stage);
    // The held read-only admission uses the same guard even with no stage.
    captured.selected = None;
    assert!(require_measured_selected_marker(Version::V2_21, [1; 16], &captured.cas).is_err());
    assert!(require_measured_selected_marker(Version::V2_20, [1; 16], &captured.cas).is_ok());
}
