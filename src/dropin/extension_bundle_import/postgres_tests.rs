//! Synthetic PostgreSQL wire peer for the actual held publication owner.
//! The proposal is a tiny already-verified graph; File tests separately
//! exercise full authored-source and CFE planning against the real fixtures.
use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Success,
    Layout,
    Physical,
    Prepared,
    Oid,
    Receipt,
    Postimage,
    Retained,
    LateSource,
    Commit,
    Noop,
}

struct SyntheticProposal {
    plan: Option<StagePlan>,
    checks: usize,
    fault: Fault,
}
impl Proposal for SyntheticProposal {
    fn build(&mut self, _: &mut PostgresMetadataReader<'_>) -> Result<StagePlan> {
        self.plan.take().context("already compiled")
    }
    fn verify_source(&mut self) -> Result<()> {
        self.checks += 1;
        ensure!(
            self.fault != Fault::LateSource || self.checks < 2,
            "late source custody failure"
        );
        Ok(())
    }
}

const CLOCK: &str = "2026-12-06 12:00:00";
const STORAGE: &[&str] = &[
    "config",
    "configsave",
    "configcas",
    "configcassave",
    "params",
];

fn frame(s: &mut TcpStream, tag: u8, bytes: &[u8]) {
    s.write_all(&[tag]).unwrap();
    s.write_all(&(u32::try_from(bytes.len()).unwrap() + 4).to_be_bytes())
        .unwrap();
    s.write_all(bytes).unwrap()
}
fn receive(s: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut tag = [0];
    if s.read_exact(&mut tag).is_err() {
        return None;
    }
    let mut len = [0; 4];
    s.read_exact(&mut len).unwrap();
    let mut bytes = vec![0; u32::from_be_bytes(len) as usize - 4];
    s.read_exact(&mut bytes).unwrap();
    Some((tag[0], bytes))
}
fn string(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|b| *b == 0).next().unwrap()).unwrap()
}
fn row(s: &mut TcpStream, columns: &[String]) {
    let mut bytes = (columns.len() as u16).to_be_bytes().to_vec();
    for col in columns {
        bytes.extend((col.len() as u32).to_be_bytes());
        bytes.extend(col.as_bytes())
    }
    frame(s, b'D', &bytes)
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn bind(bytes: &[u8]) -> Vec<Vec<u8>> {
    assert_eq!(&bytes[..6], &[0, 0, 0, 1, 0, 1]);
    let count = u16::from_be_bytes(bytes[6..8].try_into().unwrap());
    let mut offset = 8;
    let mut values = Vec::new();
    for _ in 0..count {
        let len = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        values.push(bytes[offset..offset + len].to_vec());
        offset += len
    }
    assert_eq!(&bytes[offset..], &[0, 0]);
    values
}
fn physical(name: &str, bytes: &[u8]) -> Vec<String> {
    vec![
        name.into(),
        "0".into(),
        CLOCK.into(),
        CLOCK.into(),
        "0".into(),
        bytes.len().to_string(),
        hex(bytes),
        bytes.len().to_string(),
    ]
}

fn queries(
    query: &str,
    locked: bool,
    stage: &BTreeMap<String, Vec<u8>>,
    fault: Fault,
) -> Vec<Vec<String>> {
    use crate::restructure::storage::{EMPTY_GENERATION, STATUS_IDLE};
    if query.starts_with("SELECT c.relname::pg_catalog.text") {
        return Layout::POSTGRES_ACTIVE_RELATIONS
            .iter()
            .enumerate()
            .map(|(n, name)| {
                vec![
                    (*name).into(),
                    (10 + n
                        + usize::from(locked && fault == Fault::Oid && *name == "configcas") * 100)
                        .to_string(),
                    "t".into(),
                ]
            })
            .collect();
    }
    assert!(locked, "metadata query before lock: {query}");
    if query.starts_with("SELECT c.relname::text,a.attnum") {
        return STORAGE
            .iter()
            .flat_map(|table| {
                Layout::POSTGRES_STORAGE_COLUMNS.iter().enumerate().map(
                    move |(index, (name, namespace, kind, modifier))| {
                        vec![
                            (*table).into(),
                            (index + 1).to_string(),
                            (*name).into(),
                            (*namespace).into(),
                            (*kind).into(),
                            modifier.to_string(),
                            "1".into(),
                        ]
                    },
                )
            })
            .collect();
    }
    if query == STAGE_LAYOUT {
        return vec![vec![usize::from(fault != Fault::Layout).to_string()]];
    }
    if query == "SELECT LOCALTIMESTAMP(0)::text" {
        return vec![vec![CLOCK.into()]];
    }
    if query.starts_with("SELECT count(*)") {
        return vec![vec![
            usize::from(fault == Fault::Prepared && query.ends_with(".configcassave")).to_string(),
        ]];
    }
    if query.starts_with("SELECT filename::text FROM ONLY") {
        return if query.ends_with(".config") {
            vec![vec!["ordinary-control".into()]]
        } else {
            vec![]
        };
    }
    if query.starts_with("SELECT encode(serializeddata") {
        return vec![vec![hex(EMPTY_GENERATION)]];
    }
    if query.starts_with("SELECT schemaid::bigint") {
        return vec![vec![
            "0".into(),
            STATUS_IDLE.to_string(),
            hex(EMPTY_GENERATION),
            hex(EMPTY_GENERATION),
            hex(EMPTY_GENERATION),
        ]];
    }
    if query.starts_with("SELECT encode(_idrref") {
        return (1..=2)
            .map(|n| {
                vec![
                    hex(&[n; 16]),
                    n.to_string(),
                    format!("peer{n}"),
                    CLOCK.into(),
                    "2".into(),
                    "1".into(),
                    "01".into(),
                    "ordinary".into(),
                    "f".into(),
                    n.to_string(),
                ]
            })
            .collect();
    }
    if query.starts_with("SELECT filename::text,partno::bigint") {
        if query.ends_with(".configcassave") {
            let mut rows = stage
                .iter()
                .map(|(name, bytes)| physical(name, bytes))
                .collect::<Vec<_>>();
            if fault == Fault::Postimage && !rows.is_empty() {
                rows[0][6] = "00".into();
            }
            return rows;
        }
        if query.ends_with(".config") {
            return vec![physical(
                "ordinary-control",
                if !stage.is_empty() && fault == Fault::Retained {
                    b"B"
                } else {
                    b"A"
                },
            )];
        }
        if query.ends_with(".configcas") {
            let mut row = physical("0123456789abcdef0123456789abcdef01234567", b"packed");
            if fault == Fault::Physical {
                row[5] = "7".into();
            }
            return vec![row];
        }
        return vec![];
    }
    panic!("unknown synthetic postgres extension query {query}")
}

fn serve(
    mut socket: TcpStream,
    expected: BTreeMap<String, Vec<u8>>,
    fault: Fault,
) -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    socket
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    let mut length = [0; 4];
    socket.read_exact(&mut length).unwrap();
    let mut startup = vec![0; u32::from_be_bytes(length) as usize - 4];
    socket.read_exact(&mut startup).unwrap();
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut log = Vec::new();
    let mut pending = BTreeMap::new();
    let mut durable = BTreeMap::new();
    let mut locked = false;
    let mut tx = false;
    while let Some((kind, bytes)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        if kind == b'P' {
            let query = string(&bytes[1..]);
            log.push(query.to_owned());
            assert!(tx && locked && query.starts_with("INSERT INTO public.configcassave"));
            let (kind, body) = receive(&mut socket).unwrap();
            assert_eq!(kind, b'B');
            let values = bind(&body);
            assert_eq!(values.len(), 6);
            for tag in [b'D', b'E', b'H'] {
                assert_eq!(receive(&mut socket).unwrap().0, tag)
            }
            let name = std::str::from_utf8(&values[0]).unwrap();
            assert_eq!(values[1], CLOCK.as_bytes());
            assert_eq!(values[2], 0i32.to_be_bytes());
            assert_eq!(
                values[3],
                i64::try_from(values[4].len()).unwrap().to_be_bytes()
            );
            assert_eq!(&values[4], &expected[name]);
            assert_eq!(values[5], 0i32.to_be_bytes());
            assert!(pending.insert(name.into(), values[4].clone()).is_none());
            frame(
                &mut socket,
                b'C',
                if fault == Fault::Receipt && pending.len() == 2 {
                    b"INSERT 0 2\0"
                } else {
                    b"INSERT 0 1\0"
                },
            );
            assert_eq!(receive(&mut socket).unwrap().0, b'S');
            frame(&mut socket, b'Z', b"T");
            continue;
        }
        assert_eq!(kind, b'Q');
        let query = string(&bytes);
        log.push(query.to_owned());
        let tag = if query.starts_with("BEGIN") {
            assert_eq!(query, "BEGIN ISOLATION LEVEL REPEATABLE READ READ WRITE");
            tx = true;
            "BEGIN".to_owned()
        } else if query.starts_with("SET LOCAL") {
            assert!(tx);
            "SET".into()
        } else if query.starts_with("LOCK TABLE") {
            assert!(tx && query.ends_with("IN ACCESS EXCLUSIVE MODE NOWAIT"));
            for name in Layout::POSTGRES_ACTIVE_RELATIONS {
                assert!(query.contains(&format!("ONLY public.{name}")));
            }
            locked = true;
            "LOCK TABLE".into()
        } else if query == "ROLLBACK" {
            assert!(tx);
            pending.clear();
            tx = false;
            "ROLLBACK".into()
        } else if query == "COMMIT" {
            assert!(tx);
            tx = false;
            if fault == Fault::Commit {
                pending.clear();
                "ROLLBACK".into()
            } else {
                durable = pending.clone();
                "COMMIT".into()
            }
        } else {
            let rows = queries(query, locked, &pending, fault);
            for fields in &rows {
                row(&mut socket, fields)
            }
            format!("SELECT {}", rows.len())
        };
        frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
        frame(&mut socket, b'Z', if tx { b"T" } else { b"I" });
    }
    (durable, log)
}

#[test]
fn actual_held_postgres_extension_publication_has_complete_receipts_and_rollbacks() {
    let _engine = ibcmd_cancel::engine();
    for version in [Version::V2_20, Version::V2_21] {
        for fault in [
            Fault::Success,
            Fault::Layout,
            Fault::Physical,
            Fault::Prepared,
            Fault::Oid,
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
            let server_expected = expected.clone();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = PgTarget::new(
                &listener.local_addr().unwrap().to_string(),
                "synthetic",
                None,
                None,
            )
            .unwrap();
            let server = std::thread::spawn(move || {
                serve(listener.accept().unwrap().0, server_expected, fault)
            });
            let result = stage_operation(
                &target,
                &mut SyntheticProposal {
                    plan: Some(plan),
                    checks: 0,
                    fault,
                },
            );
            let (durable, log) = server.join().unwrap();
            if matches!(fault, Fault::Success | Fault::Noop) {
                assert_eq!(result.unwrap().rows, expected);
                assert_eq!(durable, expected);
                assert_eq!(log.last().unwrap(), "COMMIT");
            } else {
                assert!(result.is_err(), "accepted {fault:?}");
                assert!(durable.is_empty());
                assert_eq!(
                    log.last().unwrap(),
                    if fault == Fault::Commit {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    }
                );
            }
            if matches!(
                fault,
                Fault::Layout | Fault::Physical | Fault::Prepared | Fault::Oid | Fault::Noop
            ) {
                assert!(log.iter().all(|s| !s.starts_with("INSERT")));
            }
        }
    }
}
