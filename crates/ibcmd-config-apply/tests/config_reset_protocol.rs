//! Local synthetic PostgreSQL session receipts for the ordinary reset route.
//! No actual server or application database is opened.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use ibcmd_config_apply::{
    config_reset,
    mssql_config_apply::{model::hex_lower, versions::deflate_row},
};
use ibcmd_sql::sql::postgres::{PgClient, PgTarget};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    First,
    Later,
    Empty,
    Incomplete,
    Layout,
    DeleteCount,
    RetainedDrift,
    CommitRolledBack,
}

const OWNER: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const ACTIVE: &str = "11111111-1111-4111-8111-111111111111";
const STAGED: &str = "22222222-2222-4222-8222-222222222222";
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
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            None
        }
        Err(e) => panic!("local synthetic session incomplete: {e}"),
    }
}
fn cstring(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|b| *b == 0).next().unwrap()).unwrap()
}
fn row(socket: &mut TcpStream, fields: &[String]) {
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
fn complete(socket: &mut TcpStream, tag: &str, state: u8) {
    frame(socket, b'C', format!("{tag}\0").as_bytes());
    frame(socket, b'Z', &[state]);
}
fn binary(bytes: &[u8]) -> String {
    format!("\\x{}", hex_lower(bytes))
}
fn values(name: &str, plain: &str, attributes: &str) -> Vec<String> {
    let packed = deflate_row(plain.as_bytes()).unwrap();
    vec![
        name.into(),
        "0".into(),
        "2026-01-01T00:00:00.123456 AD".into(),
        "2026-01-01T00:00:00.123456 AD".into(),
        attributes.into(),
        packed.len().to_string(),
        binary(&packed),
        packed.len().to_string(),
    ]
}
fn versions(generation: &str) -> Vec<String> {
    values(
        "versions",
        &format!("{{1,2,\"\",{generation},\"{OWNER}\",{ACTIVE}}}"),
        "0",
    )
}
fn ordinary(generation: &str) -> Vec<Vec<String>> {
    vec![
        values("root", &format!("{{2,{OWNER},}}"), "0"),
        values("version", "{{216,0,{80327,0}}}", "0"),
        values(OWNER, "{synthetic}", "0"),
        versions(generation),
    ]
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
    let mut deleted = false;
    let mut stage = match case {
        Case::First => ordinary(STAGED),
        Case::Empty => vec![],
        _ => vec![values(OWNER, "{changed}", "0"), versions(STAGED)],
    };
    if case == Case::Incomplete {
        stage[0][5] = "999".into();
    }
    let schema = b"\xef\xbb\xbf{0,\r\n{0}\r\n}";
    let empty = b"\xef\xbb\xbf{0,\r\n{0}\r\n}";
    while let Some((kind, body)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = cstring(if kind == b'P' { &body[1..] } else { &body });
        log.push(sql.into());
        if kind == b'Q' {
            if sql.starts_with("BEGIN") {
                state = b'T';
                complete(&mut socket, "BEGIN", state);
            } else if sql.starts_with("LOCK TABLE") {
                assert!(sql.contains("ONLY public.\"configsave\""));
                complete(&mut socket, "LOCK TABLE", state);
            } else if sql == "SET LOCAL search_path=pg_catalog,public" {
                complete(&mut socket, "SET", state);
            } else if sql == "DELETE FROM ONLY public.configsave" {
                assert!(!deleted);
                deleted = true;
                let n = if case == Case::DeleteCount {
                    stage.len() + 1
                } else {
                    stage.len()
                };
                complete(&mut socket, &format!("DELETE {n}"), state);
            } else if sql == "COMMIT" {
                state = b'I';
                complete(
                    &mut socket,
                    if case == Case::CommitRolledBack {
                        "ROLLBACK"
                    } else {
                        "COMMIT"
                    },
                    state,
                );
            } else if sql == "ROLLBACK" {
                state = b'I';
                complete(&mut socket, "ROLLBACK", state);
            } else {
                panic!("unexpected simple reset statement {sql}");
            }
            continue;
        }
        assert_eq!(kind, b'P');
        for expected in b"BDEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        let (oids, rows): (&[u32], Vec<Vec<String>>) = if sql.contains("current_setting") {
            (&[25], vec![vec!["63".into()]])
        } else if sql.contains("WITH expected(num, name, ns, ty, rendered)") {
            (
                &[16],
                vec![vec![if case == Case::Layout { "f" } else { "t" }.into()]],
            )
        } else if sql.contains("FROM pg_catalog.pg_class") {
            (
                &[25, 16, 16, 16],
                CORE.iter()
                    .map(|name| vec![(*name).into(), "t".into(), "t".into(), "f".into()])
                    .collect(),
            )
        } else if sql.contains("FROM public.dbschema") {
            (&[17], vec![vec![binary(schema)]])
        } else if sql.contains("FROM public.schemastorage") {
            (
                &[23, 23, 17, 17, 17],
                vec![vec![
                    "0".into(),
                    "100".into(),
                    binary(schema),
                    binary(empty),
                    binary(empty),
                ]],
            )
        } else {
            let rows = if sql.contains("FROM public.config ") {
                if case == Case::First {
                    vec![]
                } else {
                    ordinary(ACTIVE)
                }
            } else if sql.contains("FROM public.configsave ") {
                if deleted { vec![] } else { stage.clone() }
            } else if sql.contains("FROM public.params ") {
                vec![values(
                    "retained-param",
                    "{synthetic}",
                    if deleted && case == Case::RetainedDrift {
                        "1"
                    } else {
                        "0"
                    },
                )]
            } else if sql.contains("FROM public.files ") {
                vec![values("retained-file", "{synthetic}", "0")]
            } else {
                panic!("unknown held reset read {sql}")
            };
            (&[25, 23, 25, 25, 23, 20, 17, 23], rows)
        };
        describe(&mut socket, oids);
        for fields in &rows {
            row(&mut socket, fields);
        }
        frame(
            &mut socket,
            b'C',
            format!("SELECT {}\0", rows.len()).as_bytes(),
        );
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        frame(&mut socket, b'Z', &[state]);
    }
    log
}
fn run(case: Case) -> (anyhow::Result<usize>, Vec<String>) {
    let _engine = ibcmd_cancel::engine();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = listener.local_addr().unwrap().to_string();
    let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case));
    let target = PgTarget::new(&server, "synthetic", None, None).unwrap();
    let result = config_reset::postgres(&PgClient::new(target));
    (result, worker.join().unwrap())
}

#[test]
fn reset_first_later_and_empty_require_exact_transaction_receipts() {
    for (case, count) in [(Case::First, 4), (Case::Later, 2), (Case::Empty, 0)] {
        let (result, log) = run(case);
        assert_eq!(result.unwrap(), count);
        assert_eq!(
            log.iter()
                .filter(|q| q.as_str() == "DELETE FROM ONLY public.configsave")
                .count(),
            usize::from(count > 0)
        );
        assert_eq!(log.last().unwrap(), "COMMIT");
        assert_eq!(
            log.iter()
                .filter(|q| q.contains("WITH expected(num, name, ns, ty, rendered)"))
                .count(),
            2
        );
        assert!(
            !log.iter().any(|q| q.starts_with("UPDATE")
                || q.starts_with("INSERT")
                || q.starts_with("ALTER"))
        );
    }
}

#[test]
fn reset_refuses_incomplete_layout_and_unconfirmed_postimage_or_commit() {
    for (case, deleted) in [
        (Case::Incomplete, false),
        (Case::Layout, false),
        (Case::DeleteCount, true),
        (Case::RetainedDrift, true),
    ] {
        let (result, log) = run(case);
        assert!(result.is_err(), "{log:?}");
        assert_eq!(
            log.iter()
                .any(|q| q == "DELETE FROM ONLY public.configsave"),
            deleted
        );
        assert_eq!(log.last().unwrap(), "ROLLBACK");
        assert!(!log.iter().any(|q| q == "COMMIT"));
    }
    let (result, log) = run(Case::CommitRolledBack);
    assert!(result.is_err());
    assert_eq!(log.last().unwrap(), "COMMIT");
}
