use super::*;
use crate::dropin::extension_update::sql::pg_stage_locks;
use ibcmd_mssql_extensions::{
    cas::{CasHash, CasStorageRow},
    extension_bundle_stage::{
        BundleChild, BundleMemberCapture, BundlePreflight, RegistryClock, RegistryEpoch,
    },
    mssql_extension_stage::{ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest},
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
use uuid::Uuid;

fn packed(bytes: &[u8]) -> Vec<u8> {
    ibcmd_module_blob::deflate_raw(bytes).unwrap()
}

fn envelope(root: CasHash) -> Vec<u8> {
    // Synthetic, read-only test envelope. The adapter must retain the exact
    // original bytes; it does not encode registry rows.
    let mut blob = L::MAGIC.to_vec();
    blob.extend(root.as_bytes());
    let mut body = vec![0; L::MIN_BODY_HEADER_BYTES];
    body[..L::UNSAFE_ENABLED_HEADER.len()].copy_from_slice(&L::UNSAFE_ENABLED_HEADER);
    body[L::SAFE_MODE] = 0x82;
    body[L::SECURITY_PROFILE] = L::EMPTY_STRING_MARKER;
    body[L::SECURITY_PROFILE + 1] = L::UTF8_MARKER;
    body[L::SECURITY_PROFILE + 2] = 1;
    blob.extend(body);
    blob.extend(b"x");
    blob.extend([L::EMPTY_STRING_MARKER, 0x82, 0x81, 0x20]);
    blob
}

fn test_plan(backend: BundleBackend, profile: Profile, changed: bool) -> BundleStagePlan {
    let mut members = Vec::new();
    let mut children = Vec::new();
    for (i, name) in [(1u8, "First"), (2, "Second")] {
        let id = Uuid::from_u128(u128::from(i));
        let rows = vec![ExtensionStageRow::new(id.to_string(), packed(&[i]))];
        let identity = ConfigInfoIdentity {
            storage_format: profile.storage_format(),
            configuration_id: id,
            descriptor: Vec::new(),
        };
        let manifest = packed(&generate_configinfo_manifest(&identity, &rows).unwrap());
        let root = CasHash::for_packed_bytes(&manifest);
        let (epoch, clock) = match backend {
            BundleBackend::Postgres => (
                RegistryEpoch::Postgres(2),
                RegistryClock::Postgres("0001-01-01 00:00:00".into()),
            ),
            BundleBackend::Mssql => (
                RegistryEpoch::Mssql(2u64.to_be_bytes()),
                RegistryClock::Mssql("2001-01-01T00:00:00".into()),
            ),
            _ => unreachable!(),
        };
        members.push(BundleMemberCapture {
            physical_id: [i; 16],
            name: name.into(),
            order: i64::from(i),
            purpose: 0,
            scope: 1,
            distributed: false,
            epoch,
            update_time: clock,
            master_node: L::EMPTY_FILE_MASTER_NODE.into(),
            zipped_info: envelope(root),
            active_rows: vec![
                CasStorageRow::new(root, manifest),
                CasStorageRow::new(
                    CasHash::for_packed_bytes(&rows[0].binary_data),
                    rows[0].binary_data.clone(),
                ),
            ],
        });
        let mut content_rows = rows;
        if changed {
            content_rows[0].binary_data = packed(&[i, 0]);
        }
        children.push(BundleChild {
            name: name.into(),
            content_rows,
        });
    }
    BundlePreflight::new(
        BundleCapture {
            backend,
            profile,
            target_generation: [1; 32],
            base_generation: [2; 32],
            staged_rows: 0,
            members,
        },
        children.iter().map(|c| c.name.clone()),
    )
    .unwrap()
    .finish(children)
    .unwrap()
}

struct MockHeld {
    captured: BundleCapture,
    stage: Vec<PhysicalPart>,
    calls: Vec<&'static str>,
    fail_insert: Option<usize>,
    corrupt_readback: bool,
    retained_drift: bool,
}

impl MockHeld {
    fn new(plan: &BundleStagePlan) -> Self {
        Self {
            captured: plan.preimage().clone(),
            stage: Vec::new(),
            calls: Vec::new(),
            fail_insert: None,
            corrupt_readback: false,
            retained_drift: false,
        }
    }
}

impl HeldStage for MockHeld {
    fn capture(&mut self, profile: Profile, empty: bool) -> Result<BundleCapture> {
        self.calls.push(if empty { "before" } else { "after" });
        assert_eq!(profile, self.captured.profile);
        if empty {
            ensure!(self.stage.is_empty(), "dirty stage");
        }
        let mut observed = self.captured.clone();
        observed.staged_rows = self.stage.len();
        if !empty && self.retained_drift {
            observed.base_generation[0] ^= 1;
        }
        Ok(observed)
    }
    fn clock(&mut self) -> Result<String> {
        self.calls.push("clock");
        Ok(match self.captured.backend {
            BundleBackend::Postgres => "2026-12-05 12:34:56",
            BundleBackend::Mssql => "4026-12-05T12:34:56",
            _ => unreachable!(),
        }
        .into())
    }
    fn insert(&mut self, name: &str, clock: &str, row: &ExtensionStageRow) -> Result<()> {
        self.calls.push("insert");
        ensure!(
            self.fail_insert != Some(self.stage.len()),
            "injected later write failure"
        );
        self.stage.push(PhysicalPart {
            name: name.into(),
            part: u32::try_from(row.part_no)?,
            creation: clock.into(),
            modified: clock.into(),
            attributes: u32::try_from(row.attributes)?,
            size: row.data_size(),
            bytes: row.binary_data.clone(),
        });
        Ok(())
    }
    fn read_stage(&mut self, each: &mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()> {
        self.calls.push("stage-readback");
        for mut row in self.stage.iter().rev().cloned() {
            if self.corrupt_readback {
                row.modified.push('X');
            }
            each(row)?;
        }
        Ok(())
    }
}

#[test]
fn complete_sql_stage_checks_source_and_exact_preimage_then_writes_all_rows_and_rechecks() {
    for backend in [BundleBackend::Postgres, BundleBackend::Mssql] {
        for profile in Profile::ALL {
            let plan = test_plan(backend, profile, true);
            let mut mock = MockHeld::new(&plan);
            let mut checks = 0;
            publish_held(&mut mock, &plan, &mut || {
                checks += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(checks, 2);
            assert_eq!(mock.stage.len(), plan.physical_rows().len());
            assert_eq!(
                mock.calls,
                [
                    "before",
                    "clock",
                    "insert",
                    "insert",
                    "insert",
                    "insert",
                    "stage-readback",
                    "after"
                ]
            );
            for desired in plan.physical_rows() {
                let actual = mock
                    .stage
                    .iter()
                    .find(|r| r.name == desired.file_name)
                    .unwrap();
                assert_eq!(actual.bytes, desired.row.binary_data);
                assert_eq!(actual.size, desired.row.data_size());
                assert_eq!(actual.attributes, 0);
                assert_eq!(actual.part, 0);
                assert_eq!(actual.creation, actual.modified);
            }
        }
    }
}

#[test]
fn no_stage_or_stale_sources_are_noops_and_failures_never_return_success() {
    let unchanged = test_plan(BundleBackend::Mssql, Profile::V8327, false);
    let mut mock = MockHeld::new(&unchanged);
    publish_held(&mut mock, &unchanged, &mut || Ok(())).unwrap();
    assert_eq!(mock.calls, ["before"]);
    assert!(mock.stage.is_empty());
    let plan = test_plan(BundleBackend::Postgres, Profile::V851529, true);
    for mode in 0..6 {
        let mut mock = MockHeld::new(&plan);
        match mode {
            0 => mock.captured.target_generation[0] ^= 1,
            1 => mock.captured.members[1].zipped_info.push(0),
            2 => (),
            3 => mock.fail_insert = Some(2),
            4 => mock.corrupt_readback = true,
            _ => mock.retained_drift = true,
        }
        let result = publish_held(&mut mock, &plan, &mut || {
            ensure!(mode != 2, "stale source");
            Ok(())
        });
        assert!(result.is_err(), "mode {mode}");
        if mode <= 2 {
            assert!(mock.stage.is_empty());
            assert!(!mock.calls.contains(&"insert"));
        }
    }
    let mut mock = MockHeld::new(&plan);
    let mut checks = 0;
    assert!(
        publish_held(&mut mock, &plan, &mut || {
            checks += 1;
            ensure!(checks == 1, "late source drift");
            Ok(())
        })
        .is_err()
    );
    assert_eq!(checks, 2);
}

fn part(name: &str, part: u32, total: u64, bytes: &[u8]) -> PhysicalPart {
    PhysicalPart {
        name: name.into(),
        part,
        creation: "2026-12-05 12:34:56".into(),
        modified: "2026-12-05 12:34:56".into(),
        attributes: 0,
        size: total,
        bytes: bytes.to_vec(),
    }
}

#[test]
fn complete_physical_census_binds_every_header_and_byte_without_row_order() {
    let rows = [part("Root", 0, 3, b"ab"), part("Root", 1, 3, b"c")];
    let make = |rows: Vec<PhysicalPart>| -> Result<[u8; 32]> {
        let mut census = PhysicalCensus::default();
        for row in rows {
            census.add(row)?;
        }
        census.finish()
    };
    let expected = make(rows.to_vec()).unwrap();
    assert_eq!(
        expected,
        make(rows.iter().rev().cloned().collect()).unwrap()
    );
    let mut changed = rows.clone();
    changed[0].modified.push('0');
    assert_ne!(expected, make(changed.to_vec()).unwrap());
    let mut changed = rows.clone();
    changed[1].bytes[0] ^= 1;
    assert_ne!(expected, make(changed.to_vec()).unwrap());
    assert!(make(vec![rows[0].clone()]).is_err());
    assert!(make(vec![rows[0].clone(), rows[0].clone()]).is_err());
    assert!(make(vec![rows[0].clone(), part("ROOT ", 1, 3, b"c")]).is_err());
    assert!(make(vec![rows[0].clone(), part("Root", 2, 3, b"c")]).is_err());
}

#[test]
fn stage_only_write_lock_preserves_existing_read_lock_coverage() {
    let script = mssql_stage_work("synthetic", true).unwrap();
    assert!(script.contains("BEGIN TRANSACTION"));
    assert!(script.contains("dbo.[ConfigCASSave] WITH (TABLOCKX,HOLDLOCK)"));
    for table in [
        "_ExtensionsInfo",
        "Config",
        "ConfigCAS",
        "Params",
        "_YearOffset",
    ] {
        assert!(script.contains(&format!("dbo.[{table}] WITH (TABLOCK,HOLDLOCK)")));
    }
    assert!(
        script.contains("sys.security_predicates")
            && script.contains("dbo.ConfigCASSave")
            && script.contains("sys.triggers")
    );
    assert_eq!(script.matches("TABLOCKX").count(), 1);
    let locks = pg_stage_locks(true);
    assert!(
        locks
            .iter()
            .any(|q| *q == "LOCK TABLE ONLY public.configcassave IN ACCESS EXCLUSIVE MODE NOWAIT")
    );
    assert!(
        locks
            .iter()
            .any(|q| q.contains("public.configcas,") && q.contains("IN SHARE MODE NOWAIT"))
    );
    assert_eq!(
        locks
            .iter()
            .filter(|q| q.contains("ACCESS EXCLUSIVE"))
            .count(),
        1
    );
}

#[test]
fn sql_server_stage_insert_binds_values_and_requires_exact_one_row_receipt() {
    use crate::sql::{SqlRow, SqlValue};
    struct InsertSession {
        name: String,
        fail: bool,
        calls: usize,
    }
    impl SqlSession for InsertSession {
        fn read_rows(
            &mut self,
            query: &str,
            parameters: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            self.calls += 1;
            assert!(query.starts_with("INSERT INTO dbo.ConfigCASSave "));
            assert!(query.contains("OUTPUT CONVERT(varbinary(256),inserted.FileName)"));
            assert_eq!(
                parameters,
                &[
                    SqlParam::Text(&self.name),
                    SqlParam::Text("4026-12-05T12:34:56"),
                    SqlParam::I32(0),
                    SqlParam::I64(3),
                    SqlParam::Binary(b"abc"),
                    SqlParam::I32(0)
                ]
            );
            let provided = if self.fail { "unrelated" } else { &self.name };
            let bytes = provided.encode_utf16().flat_map(u16::to_le_bytes).collect();
            each(SqlRow {
                result_set: 0,
                values: vec![SqlValue::Binary(bytes)],
            })
        }
    }
    let name = "namespace__синтетический";
    for fail in [false, true] {
        let mut session = InsertSession {
            name: name.into(),
            fail,
            calls: 0,
        };
        let mut held = MsHeld {
            session: &mut session,
            server: "synthetic",
            database: "synthetic",
            offset: Some(2000),
        };
        let result = held.insert(
            name,
            "4026-12-05T12:34:56",
            &ExtensionStageRow::new("synthetic", b"abc".to_vec()),
        );
        assert_eq!(result.is_err(), fail);
        assert_eq!(session.calls, 1);
    }
    assert!(ms_name(&[0]).is_err());
    assert!(validate_pg_stored_clock("2026-12-05 12:34:56.123456").is_ok());
    assert!(validate_pg_stored_clock("infinity").is_err());
    assert!(validate_pg_stored_clock("2026-12-05 12:34:56.1234567").is_err());
}

#[test]
fn postgres_stage_transaction_requires_complete_commit_or_confirmed_rollback() {
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        time::{Duration, Instant},
    };
    fn send(stream: &mut TcpStream, tag: u8, body: &[u8]) {
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&u32::try_from(body.len() + 4).unwrap().to_be_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }
    fn complete(stream: &mut TcpStream, tag: &str, state: u8) {
        let mut body = tag.as_bytes().to_vec();
        body.push(0);
        send(stream, b'C', &body);
        send(stream, b'Z', &[state]);
    }
    for mode in 0..5 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = listener.local_addr().unwrap().to_string();
        let worker = std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < end =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("mock PostgreSQL stage accept: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut header = [0; 4];
            stream.read_exact(&mut header).unwrap();
            let mut startup = vec![0; u32::from_be_bytes(header) as usize - 4];
            stream.read_exact(&mut startup).unwrap();
            send(&mut stream, b'R', &0u32.to_be_bytes());
            send(&mut stream, b'Z', b"I");
            let mut queries = Vec::new();
            loop {
                let mut header = [0; 5];
                match stream.read_exact(&mut header) {
                    Ok(()) => (),
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                    Err(e) => panic!("mock PostgreSQL stage read: {e}"),
                }
                let mut body =
                    vec![0; u32::from_be_bytes(header[1..].try_into().unwrap()) as usize - 4];
                stream.read_exact(&mut body).unwrap();
                if header[0] == b'X' {
                    break;
                }
                assert_eq!(header[0], b'Q');
                let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
                match query.as_str() {
                    "BEGIN ISOLATION LEVEL REPEATABLE READ" => {
                        complete(&mut stream, if mode == 2 { "SET" } else { "BEGIN" }, b'T')
                    }
                    "COMMIT" => complete(
                        &mut stream,
                        if mode == 3 { "ROLLBACK" } else { "COMMIT" },
                        if mode == 4 { b'T' } else { b'I' },
                    ),
                    "ROLLBACK" => complete(&mut stream, "ROLLBACK", b'I'),
                    other => panic!("unexpected transaction query {other}"),
                }
                queries.push(query);
            }
            queries
        });
        let target = PgTarget::new(&endpoint, "synthetic", Some("synthetic"), None).unwrap();
        let mut entered = false;
        let result = with_pg_stage_transaction(&target, |connection| {
            require_pg_snapshot(connection)?;
            entered = true;
            ensure!(mode != 1, "late capture/readback error");
            Ok(())
        });
        let observed = worker.join().unwrap();
        assert_eq!(result.is_ok(), mode == 0, "{mode}: {result:?}");
        assert_eq!(entered, mode != 2);
        assert_eq!(observed[0], "BEGIN ISOLATION LEVEL REPEATABLE READ");
        assert_eq!(
            observed.last().unwrap(),
            if matches!(mode, 1 | 2 | 4) {
                "ROLLBACK"
            } else {
                "COMMIT"
            }
        );
    }
}
