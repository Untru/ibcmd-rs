//! Offline transaction ownership checks with one synthetic loopback session.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use ibcmd_config_apply::snapshot::postgres::LockedSnapshot;
use ibcmd_sql::sql::postgres::{PgConnection, PgTarget, TransactionStatus};

#[path = "../src/test_scratch.rs"]
mod test_scratch;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Complete,
    BadBegin,
    MissingLock,
    WrongLock,
    MissingCapability,
    MissingConfig,
    WrongConfigCount,
    IdleConfig,
    RowProtection,
    ExactIdentifier,
    Drift,
    CommitRolledBack,
    RollbackWrongTag,
    RowPanic,
    ApplyNoop,
    ApplyUnnamedStage,
    ApplyIncompleteInventory,
    ApplyBadCommit,
    RepairInterrupted,
    RepairRetainedDrift,
    RepairNonordinary,
    RepairOidChanged,
}

impl Case {
    fn apply_noop(self) -> bool {
        matches!(
            self,
            Self::ApplyNoop
                | Self::ApplyUnnamedStage
                | Self::ApplyIncompleteInventory
                | Self::ApplyBadCommit
                | Self::RepairInterrupted
                | Self::RepairRetainedDrift
                | Self::RepairNonordinary
                | Self::RepairOidChanged
        )
    }
}

const CORE: [&str; 6] = [
    "config",
    "configsave",
    "dbschema",
    "files",
    "params",
    "schemastorage",
];

fn frame(socket: &mut TcpStream, tag: u8, body: &[u8]) {
    socket.write_all(&[tag]).unwrap();
    socket
        .write_all(&(4 + body.len() as u32).to_be_bytes())
        .unwrap();
    socket.write_all(body).unwrap();
}

fn receive_body(socket: &mut TcpStream) -> Vec<u8> {
    let mut len = [0; 4];
    socket.read_exact(&mut len).unwrap();
    let mut body = vec![0; u32::from_be_bytes(len) as usize - 4];
    socket.read_exact(&mut body).unwrap();
    body
}

fn receive(socket: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut tag = [0];
    match socket.read_exact(&mut tag) {
        Ok(()) => Some((tag[0], receive_body(socket))),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            None
        }
        Err(error) => panic!("synthetic session did not complete: {error}"),
    }
}

fn send_row(socket: &mut TcpStream, fields: &[&str]) {
    let mut body = (fields.len() as u16).to_be_bytes().to_vec();
    for field in fields {
        body.extend_from_slice(&(field.len() as u32).to_be_bytes());
        body.extend_from_slice(field.as_bytes());
    }
    frame(socket, b'D', &body);
}

fn describe(socket: &mut TcpStream, oids: &[u32]) {
    let mut body = (oids.len() as u16).to_be_bytes().to_vec();
    for oid in oids {
        body.extend_from_slice(b"column\0");
        body.extend_from_slice(&0u32.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&oid.to_be_bytes());
        body.extend_from_slice(&(-1i16).to_be_bytes());
        body.extend_from_slice(&(-1i32).to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
    }
    frame(socket, b'T', &body);
}

fn cstring(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|byte| *byte == 0).next().unwrap()).unwrap()
}

fn serve(mut socket: TcpStream, case: Case) -> Vec<String> {
    socket.set_nodelay(true).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    receive_body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut log = Vec::new();
    let mut state = b'I';
    let mut config_reads = 0;
    let mut oid_reads = 0;
    while let Some((kind, body)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = cstring(if kind == b'P' { &body[1..] } else { &body });
        log.push(sql.to_owned());
        if kind == b'Q' {
            if case == Case::RowPanic && sql == "SELECT synthetic_row" {
                send_row(&mut socket, &["1"]);
                // A callback unwound before the command was drained. Close,
                // rather than issuing ROLLBACK into the unfinished response.
                assert!(receive(&mut socket).is_none());
                break;
            }
            let tag = if sql.starts_with("BEGIN") {
                state = b'T';
                if case == Case::BadBegin {
                    None
                } else {
                    Some("BEGIN")
                }
            } else if sql.starts_with("LOCK TABLE") {
                match case {
                    Case::MissingLock => None,
                    Case::WrongLock => Some("SET"),
                    _ => Some("LOCK TABLE"),
                }
            } else if sql == "COMMIT AND CHAIN" {
                state = b'T';
                Some("COMMIT")
            } else if sql == "ROLLBACK AND CHAIN" {
                state = b'T';
                Some("ROLLBACK")
            } else if sql == "COMMIT" {
                state = b'I';
                Some(
                    if case == Case::CommitRolledBack || case == Case::ApplyBadCommit {
                        "ROLLBACK"
                    } else {
                        "COMMIT"
                    },
                )
            } else if sql == "ROLLBACK" {
                state = b'I';
                Some(if case == Case::RollbackWrongTag {
                    "SET"
                } else {
                    "ROLLBACK"
                })
            } else {
                Some("SELECT 0")
            };
            if let Some(tag) = tag {
                frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
            } else if case == Case::BadBegin {
                frame(&mut socket, b'C', b"BEGIN");
                // The client must close the undrained session.
                while let Some((kind, body)) = receive(&mut socket) {
                    if kind == b'X' {
                        break;
                    }
                    log.push(cstring(&body).to_owned());
                    frame(&mut socket, b'Z', b"T");
                }
                break;
            }
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        assert_eq!(kind, b'P');
        for expected in b"BDEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        let mut rows = Vec::new();
        let oids: &[u32] = if sql.contains("current_setting") {
            rows.push(vec!["63"]);
            state = b'I';
            &[25]
        } else if sql.contains("c.oid::pg_catalog.text") {
            oid_reads += 1;
            for (name, oid) in CORE
                .into_iter()
                .zip(["101", "102", "103", "104", "105", "106"])
            {
                rows.push(vec![
                    name,
                    if case == Case::RepairOidChanged && oid_reads > 1 && name == "config" {
                        "201"
                    } else {
                        oid
                    },
                    if case == Case::RepairNonordinary && name == "config" {
                        "f"
                    } else {
                        "t"
                    },
                ]);
            }
            &[25, 25, 16]
        } else if case.apply_noop() && sql.contains("ORDER BY c.relname") {
            for name in CORE {
                rows.push(vec![name]);
            }
            &[25]
        } else if sql.contains("FROM pg_class") || sql.contains("FROM pg_catalog.pg_class") {
            for name in CORE {
                rows.push(vec![
                    name,
                    if case == Case::RepairNonordinary && name == "config" {
                        "f"
                    } else {
                        "t"
                    },
                    "t",
                    if case == Case::RowProtection && name == "config" {
                        "t"
                    } else {
                        "f"
                    },
                ]);
            }
            if case == Case::ExactIdentifier {
                rows.push(vec!["_MiXeD", "t", "t", "f"]);
            }
            &[25, 16, 16, 16]
        } else if sql.contains("FROM public.dbschema") {
            rows.push(vec![if case.apply_noop() {
                "\\xefbbbf7b302c0d0a7b307d0d0a7d"
            } else {
                "\\x7b7d"
            }]);
            &[17]
        } else if sql.contains("FROM public.schemastorage") {
            if case.apply_noop() {
                let empty = "\\xefbbbf7b302c0d0a7b307d0d0a7d";
                let status = if case == Case::RepairInterrupted {
                    "200"
                } else {
                    "100"
                };
                rows.push(vec!["0", status, empty, empty, empty]);
            } else {
                rows.push(vec!["0", "0", "\\x7b7d", "\\x", "\\x"]);
            }
            &[23, 23, 17, 17, 17]
        } else {
            if sql.contains("FROM public.configsave ") && case == Case::ApplyUnnamedStage {
                rows.push(vec![
                    "root",
                    "0",
                    "2026-01-01T00:00:00.000000 AD",
                    "2026-01-01T00:00:00.000000 AD",
                    "0",
                    "1",
                    "\\x01",
                    "1",
                ]);
            }
            if sql.contains("FROM public.config ") && !case.apply_noop() {
                config_reads += 1;
                rows.push(vec![
                    "synthetic",
                    "0",
                    "2026-01-01T00:00:00.123456 AD",
                    "0001-01-01T00:00:00.000001 BC",
                    if case == Case::Drift && config_reads >= 2 {
                        "65535"
                    } else {
                        "-1"
                    },
                    "1",
                    "\\x01",
                    "1",
                ]);
                if case == Case::IdleConfig {
                    state = b'I';
                }
            }
            if sql.contains("FROM public.config ") && case == Case::RepairRetainedDrift {
                config_reads += 1;
                if config_reads >= 2 {
                    rows.push(vec![
                        "unexpected",
                        "0",
                        "2026-01-01T00:00:00.000000 AD",
                        "2026-01-01T00:00:00.000000 AD",
                        "0",
                        "1",
                        "\\x01",
                        "1",
                    ]);
                }
            }
            &[25, 23, 25, 25, 23, 20, 17, 23]
        };
        describe(&mut socket, oids);
        for row in &rows {
            send_row(&mut socket, row);
        }
        let missing = (case == Case::ApplyIncompleteInventory
            && sql.contains("ORDER BY c.relname"))
            || (case == Case::MissingCapability && sql.contains("current_setting"))
            || (case == Case::MissingConfig && sql.contains("FROM public.config "));
        if missing {
            frame(&mut socket, b'I', b"");
        } else {
            let count = rows.len()
                + usize::from(
                    case == Case::WrongConfigCount && sql.contains("FROM public.config "),
                );
            frame(&mut socket, b'C', format!("SELECT {count}\0").as_bytes());
        }
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        // BEGIN establishes the transaction; the sole capability SELECT is
        // outside it. Remaining SELECTs should retain that state.
        frame(&mut socket, b'Z', &[state]);
    }
    log
}

#[test]
fn apply_noop_requires_complete_inventory_and_commit_without_writes() {
    use ibcmd_config_apply::postgres_apply::{Options, apply};
    use ibcmd_sql::sql::postgres::PgClient;

    let _engine = ibcmd_cancel::engine();
    let scratch = test_scratch::TestScratch::adopt(
        std::env::temp_dir().join(format!("ibcmd-pg-noop-{}", uuid::Uuid::new_v4().simple())),
    );
    for case in [
        Case::ApplyNoop,
        Case::ApplyIncompleteInventory,
        Case::ApplyBadCommit,
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case));
        let target = PgTarget::new(&address, "synthetic", None, None).unwrap();
        let result = apply(
            &PgClient::new(target),
            &Options {
                bootstrap: Default::default(),
                recovery_root: scratch.join("preimages"),
                rehearse: false,
            },
        );
        let log = worker.join().unwrap();
        if case == Case::ApplyNoop {
            let report = result.unwrap();
            assert!(report.nothing_to_apply && !report.executed);
            assert!(report.recovery_dir.is_none());
            assert_eq!(log.last().unwrap(), "COMMIT");
        } else {
            assert!(result.is_err());
            if case == Case::ApplyIncompleteInventory {
                assert_eq!(log.len(), 1);
            }
        }
        assert!(log.iter().all(|query| {
            ["SELECT", "BEGIN", "LOCK TABLE", "COMMIT"]
                .iter()
                .any(|prefix| query.starts_with(prefix))
        }));
        assert!(!scratch.exists());
    }
}

#[test]
fn settled_postgres_repair_requires_retained_preimage_and_commit_receipt() {
    use ibcmd_config_apply::config_repair;
    use ibcmd_sql::sql::postgres::PgClient;
    let _engine = ibcmd_cancel::engine();
    for case in [
        Case::ApplyNoop,
        Case::ApplyBadCommit,
        Case::RepairInterrupted,
        Case::RepairRetainedDrift,
        Case::RepairNonordinary,
        Case::RepairOidChanged,
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = PgTarget::new(
            &listener.local_addr().unwrap().to_string(),
            "synthetic",
            None,
            None,
        )
        .unwrap();
        let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case));
        let result = config_repair::postgres(&PgClient::new(target));
        let log = worker.join().unwrap();
        if case == Case::ApplyNoop {
            let report = result.unwrap();
            assert!(report.nothing_to_repair && report.rolled_back_tables == 0);
            assert_eq!(log.last().map(String::as_str), Some("COMMIT"));
        } else {
            assert!(result.is_err());
            if case == Case::RepairNonordinary {
                assert!(
                    !log.iter().any(|query| query.starts_with("LOCK TABLE")),
                    "repair touched a nonordinary relation before admission"
                );
            } else if case != Case::ApplyBadCommit {
                assert_eq!(log.last().map(String::as_str), Some("ROLLBACK"));
                if case == Case::RepairOidChanged {
                    assert!(
                        !log.iter()
                            .any(|query| query.contains("FROM public.config ")),
                        "repair read payload before OID binding"
                    );
                }
            }
        }
        assert!(log.iter().all(|query| {
            ["SELECT", "BEGIN", "LOCK TABLE", "COMMIT", "ROLLBACK"]
                .iter()
                .any(|prefix| query.starts_with(prefix))
        }));
    }
}

#[test]
fn nonempty_stage_requires_named_target_profile_before_planning() {
    use ibcmd_config_apply::postgres_apply::{Options, apply};
    use ibcmd_sql::sql::postgres::PgClient;
    let _engine = ibcmd_cancel::engine();
    let scratch = test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
        "ibcmd-pg-no-profile-{}",
        uuid::Uuid::new_v4().simple()
    )));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let target = PgTarget::new(
        &listener.local_addr().unwrap().to_string(),
        "synthetic",
        None,
        None,
    )
    .unwrap();
    let worker =
        std::thread::spawn(move || serve(listener.accept().unwrap().0, Case::ApplyUnnamedStage));
    let error = apply(
        &PgClient::new(target),
        &Options {
            bootstrap: Default::default(),
            recovery_root: scratch.join("preimages"),
            rehearse: false,
        },
    )
    .unwrap_err();
    let log = worker.join().unwrap();
    assert!(
        format!("{error:#}").contains("explicit target platform"),
        "{error:#}"
    );
    assert_eq!(log.last().map(String::as_str), Some("ROLLBACK"));
    assert!(log.iter().all(|query| {
        ["SELECT", "BEGIN", "LOCK TABLE", "ROLLBACK"]
            .iter()
            .any(|prefix| query.starts_with(prefix))
    }));
    assert!(!scratch.exists());
}

#[test]
fn combined_postgres_apply_refuses_lost_or_substituted_expected_stage_under_lock() {
    use ibcmd_config_apply::{
        postgres_apply::{Options, apply_with_expected_stage},
        snapshot::StageIdentity,
    };
    use ibcmd_sql::sql::postgres::PgClient;
    let _engine = ibcmd_cancel::engine();
    let scratch = test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
        "ibcmd-pg-expected-stage-{}",
        uuid::Uuid::new_v4().simple()
    )));
    // The synthetic substitute returns the same name/header but another
    // BinaryData value; the expected proof is from the staging input alone.
    let expected = StageIdentity::from_parts([("root", 0, 0, 1, &[2][..])]).unwrap();
    for (case, expected, reason) in [
        (Case::ApplyNoop, expected, "created stage no longer matches"),
        (
            Case::ApplyUnnamedStage,
            expected,
            "created stage no longer matches",
        ),
        (
            Case::ApplyUnnamedStage,
            StageIdentity::from_parts([("root", 0, 0, 1, &[1][..])]).unwrap(),
            "explicit target platform",
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = PgTarget::new(
            &listener.local_addr().unwrap().to_string(),
            "synthetic",
            None,
            None,
        )
        .unwrap();
        let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case));
        let error = apply_with_expected_stage(
            &PgClient::new(target),
            &Options {
                bootstrap: Default::default(),
                recovery_root: scratch.join("preimages"),
                rehearse: false,
            },
            Some(expected),
        )
        .unwrap_err();
        let log = worker.join().unwrap();
        assert!(format!("{error:#}").contains(reason), "{error:#}");
        assert_eq!(log.last().map(String::as_str), Some("ROLLBACK"));
        assert!(log.iter().all(|query| {
            ["SELECT", "BEGIN", "LOCK TABLE", "ROLLBACK"]
                .iter()
                .any(|prefix| query.starts_with(prefix))
        }));
        assert!(!scratch.exists());
    }
}

fn session<T>(case: Case, action: impl FnOnce(&mut PgConnection) -> T) -> (T, Vec<String>) {
    // The cancellation flag is process-wide, so serialize these local cases.
    let _engine = ibcmd_cancel::engine();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = listener.local_addr().unwrap().to_string();
    let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case));
    let target = PgTarget::new(&server, "synthetic", None, None).unwrap();
    let mut connection = PgConnection::connect(&target).unwrap();
    let result = action(&mut connection);
    drop(connection);
    (result, worker.join().unwrap())
}

fn rejected_snapshot(case: Case) -> Vec<String> {
    let (rejected, log) = session(case, |connection| {
        LockedSnapshot::begin(connection).is_err()
    });
    assert!(
        rejected,
        "unconfirmed snapshot must not establish transaction ownership"
    );
    log
}

#[test]
fn refuses_missing_lock_completion() {
    let log = rejected_snapshot(Case::MissingLock);
    assert_eq!(log.len(), 4);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
}

#[test]
fn refuses_wrong_lock_completion() {
    let log = rejected_snapshot(Case::WrongLock);
    assert_eq!(log.len(), 4);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
}

#[test]
fn refuses_unconfirmed_identifier_bound_before_begin() {
    let log = rejected_snapshot(Case::MissingCapability);
    assert_eq!(log.len(), 1);
}

#[test]
fn refuses_missing_snapshot_select_completion() {
    let log = rejected_snapshot(Case::MissingConfig);
    assert_eq!(log.len(), 6);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
}

#[test]
fn refuses_incorrect_snapshot_select_count() {
    let log = rejected_snapshot(Case::WrongConfigCount);
    assert_eq!(log.len(), 6);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
}

#[test]
fn refuses_row_protected_locked_table_before_snapshot() {
    let log = rejected_snapshot(Case::RowProtection);
    assert_eq!(log.len(), 5);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
}

#[test]
fn stops_when_transaction_is_lost_during_snapshot() {
    let log = rejected_snapshot(Case::IdleConfig);
    assert_eq!(log.len(), 5, "must cease reading on lost transaction");
}

#[test]
fn malformed_begin_closes_undrained_session() {
    let ((rejected, disconnected), log) = session(Case::BadBegin, |connection| {
        let rejected = LockedSnapshot::begin(connection).is_err();
        let disconnected = connection.query("SELECT 1", &mut |_| Ok(())).is_err();
        (rejected, disconnected)
    });
    assert!(rejected && disconnected);
    assert_eq!(log.len(), 2);
}

#[test]
fn physical_catalog_names_are_not_case_folded() {
    let (result, log) = session(Case::ExactIdentifier, |connection| {
        let transaction = LockedSnapshot::begin_with_lockset(connection, &["_MiXeD"])?;
        transaction.require_locked("_MiXeD")?;
        assert!(transaction.require_locked("_mixed").is_err());
        transaction.commit(|_, _| Ok(()))
    });
    result.unwrap();
    assert!(log[2].contains("public.\"_MiXeD\""));
    assert_eq!(log.last().unwrap(), "COMMIT");
}

#[test]
fn authoritative_snapshot_uses_explicit_system_catalog_and_builtins() {
    let (result, log) = session(Case::Complete, |connection| {
        LockedSnapshot::begin(connection)?.commit(|_, _| Ok(()))
    });
    result.unwrap();
    assert!(log[0].contains("pg_catalog.current_setting("));
    assert!(log[3].contains("FROM pg_catalog.pg_class"));
    assert!(log[3].contains("FROM pg_catalog.pg_inherits"));
    assert!(log[3].contains("JOIN pg_catalog.pg_namespace"));
    assert!(log[4].contains("pg_catalog.to_char("));
    assert!(log[4].contains("pg_catalog.isfinite("));
    assert!(log[4].contains("pg_catalog.octet_length("));
}

#[test]
fn full_inventory_is_compared_before_reading_snapshot() {
    let (rejected, log) = session(Case::ExactIdentifier, |connection| {
        LockedSnapshot::begin_with_full_inventory(connection, &[]).is_err()
    });
    assert!(rejected);
    assert_eq!(log.len(), 5);
    assert_eq!(log.last().unwrap(), "ROLLBACK");
    let (result, log) = session(Case::ExactIdentifier, |connection| {
        LockedSnapshot::begin_with_full_inventory(connection, &["_MiXeD"])?.commit(|_, _| Ok(()))
    });
    result.unwrap();
    assert_eq!(log.last().unwrap(), "COMMIT");
}

#[test]
fn snapshot_preserves_headers_and_checks_preimage_and_commit_receipt() {
    let (result, log) = session(Case::Drift, |connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        assert_eq!(transaction.snapshot().active[0].attributes, u32::MAX);
        let original = transaction.snapshot().clone();
        assert!(transaction.require_preimage(&original).is_err());
        assert!(
            transaction
                .commit(|_, _| panic!("stale preimage must never reach verification"))
                .is_err()
        );
        assert_eq!(
            connection.transaction_status(),
            Some(TransactionStatus::Idle)
        );
        Ok::<_, anyhow::Error>(())
    });
    result.unwrap();
    assert_eq!(log.last().unwrap(), "ROLLBACK");
    let (result, log) = session(Case::Complete, |connection| {
        LockedSnapshot::begin(connection)?.commit(|_, _| Ok(()))
    });
    result.unwrap();
    assert_eq!(log.last().unwrap(), "COMMIT");
    let (result, log) = session(Case::CommitRolledBack, |connection| {
        LockedSnapshot::begin(connection)?.commit(|_, _| Ok(()))
    });
    assert!(result.is_err());
    assert!(log.iter().any(|sql| sql == "COMMIT"));
}

#[test]
fn nested_owner_leaves_callers_transaction_untouched() {
    let (result, log) = session(Case::Complete, |connection| {
        connection.query("BEGIN", &mut |_| Ok(()))?;
        assert!(LockedSnapshot::begin(connection).is_err());
        assert_eq!(
            connection.transaction_status(),
            Some(TransactionStatus::InTransaction)
        );
        connection.query("ROLLBACK", &mut |_| Ok(()))
    });
    result.unwrap();
    assert_eq!(log, ["BEGIN", "ROLLBACK"]);
}

#[test]
fn owner_continuity_refuses_a_restarted_transaction_after_verification() {
    // A normal caller error can finish its original transaction and start
    // another. Active status alone must not renew the original snapshot.
    let ((refused, status), log) = session(Case::Complete, |connection| {
        let transaction = LockedSnapshot::begin(connection).unwrap();
        let refused = transaction
            .commit(|connection, _| {
                connection.query("ROLLBACK", &mut |_| Ok(()))?;
                connection.query("BEGIN", &mut |_| Ok(()))
            })
            .is_err();
        (refused, connection.transaction_status())
    });
    assert!(refused);
    assert_eq!(status, None);
    assert_eq!(&log[log.len() - 2..], ["ROLLBACK", "BEGIN"]);
}

#[test]
fn owner_continuity_refuses_a_restarted_transaction_before_preimage() {
    let ((locked_refused, preimage_refused, commit_refused), log) =
        session(Case::Complete, |connection| {
            let mut transaction = LockedSnapshot::begin(connection).unwrap();
            let original = transaction.snapshot().clone();
            transaction
                .connection()
                .query("ROLLBACK", &mut |_| Ok(()))
                .unwrap();
            transaction
                .connection()
                .query("BEGIN", &mut |_| Ok(()))
                .unwrap();
            let locked_refused = transaction.require_locked("config").is_err();
            let preimage_refused = transaction.require_preimage(&original).is_err();
            let commit_refused = transaction.commit(|_, _| Ok(())).is_err();
            (locked_refused, preimage_refused, commit_refused)
        });
    assert!(locked_refused && preimage_refused && commit_refused);
    assert_eq!(&log[log.len() - 2..], ["ROLLBACK", "BEGIN"]);
}

#[test]
fn owner_continuity_refuses_chained_transaction_completion() {
    for boundary in ["COMMIT AND CHAIN", "ROLLBACK AND CHAIN"] {
        let ((refused, status), log) = session(Case::Complete, |connection| {
            let transaction = LockedSnapshot::begin(connection).unwrap();
            let refused = transaction
                .commit(|connection, _| connection.query(boundary, &mut |_| Ok(())))
                .is_err();
            (refused, connection.transaction_status())
        });
        assert!(refused, "the chained transaction is not the original owner");
        assert_eq!(status, None);
        assert_eq!(log.last().unwrap(), boundary);
    }
}

#[test]
fn owner_continuity_allows_normal_preimage_and_verification_reads() {
    let (result, log) = session(Case::Complete, |connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        let original = transaction.snapshot().clone();
        transaction.require_preimage(&original)?;
        transaction.commit(|connection, expected| {
            let current = ibcmd_config_apply::snapshot::postgres::read(connection)?;
            anyhow::ensure!(current.fingerprint()? == expected.fingerprint()?);
            Ok(())
        })
    });
    result.unwrap();
    assert_eq!(log.last().unwrap(), "COMMIT");
}

#[test]
fn verification_refusal_cancellation_and_panic_roll_back() {
    use std::sync::{Arc, atomic::AtomicBool};
    for mode in 0..3 {
        let ((), log) = session(Case::Complete, |connection| {
            let transaction = LockedSnapshot::begin(connection).unwrap();
            match mode {
                0 => assert!(
                    transaction
                        .commit(|_, _| anyhow::bail!("postcondition refused"))
                        .is_err()
                ),
                1 => {
                    let _scope = ibcmd_cancel::scope(Arc::new(AtomicBool::new(true)));
                    assert!(
                        transaction
                            .commit(|_, _| panic!("cancel must prevent verification"))
                            .is_err()
                    );
                }
                _ => assert!(
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                        || transaction.commit(|_, _| panic!("verification panicked"))
                    ))
                    .is_err()
                ),
            }
            assert_eq!(
                connection.transaction_status(),
                Some(TransactionStatus::Idle)
            );
        });
        assert_eq!(log.last().unwrap(), "ROLLBACK");
        assert!(!log.iter().any(|sql| sql == "COMMIT"));
    }
}

#[test]
fn unconfirmed_rollback_and_undrained_callback_close_session() {
    let ((), log) = session(Case::RollbackWrongTag, |connection| {
        drop(LockedSnapshot::begin(connection).unwrap());
        assert_eq!(connection.transaction_status(), None);
        assert!(connection.query("SELECT 1", &mut |_| Ok(())).is_err());
    });
    assert_eq!(log.last().unwrap(), "ROLLBACK");
    let ((), log) = session(Case::RowPanic, |connection| {
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut transaction = LockedSnapshot::begin(connection).unwrap();
            let _ = transaction
                .connection()
                .query("SELECT synthetic_row", &mut |_| {
                    panic!("row callback panicked")
                });
        }));
        assert!(unwind.is_err());
        assert_eq!(connection.transaction_status(), None);
        assert!(connection.query("SELECT 1", &mut |_| Ok(())).is_err());
    });
    assert_eq!(log.last().unwrap(), "SELECT synthetic_row");
}
