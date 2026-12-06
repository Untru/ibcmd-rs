//! A synthetic PostgreSQL wire peer exercises the actual held destructive
//! command owner. Core/typed catalog attestation is tested separately; this
//! peer cannot pretend to provide the measured physical catalog digest.

use super::*;
use crate::snapshot::{StoredRow, postgres::LockedSnapshot};
use crate::sql::postgres::PgTarget;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Populated,
    Preimage,
    Drop,
    Update,
    Postimage,
    Oid,
    Commit,
}

fn frame(socket: &mut TcpStream, tag: u8, body: &[u8]) {
    socket.write_all(&[tag]).unwrap();
    socket
        .write_all(&(body.len() as u32 + 4).to_be_bytes())
        .unwrap();
    socket.write_all(body).unwrap();
}
fn body(socket: &mut TcpStream) -> Vec<u8> {
    let mut length = [0; 4];
    socket.read_exact(&mut length).unwrap();
    let mut data = vec![0; u32::from_be_bytes(length) as usize - 4];
    socket.read_exact(&mut data).unwrap();
    data
}
fn receive(socket: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut tag = [0];
    match socket.read_exact(&mut tag) {
        Ok(()) => Some((tag[0], body(socket))),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            None
        }
        Err(e) => panic!("synthetic repair peer did not complete: {e}"),
    }
}
fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|b| *b == 0).next().unwrap()).unwrap()
}
fn describe(socket: &mut TcpStream, oids: &[u32]) {
    let mut data = (oids.len() as u16).to_be_bytes().to_vec();
    for oid in oids {
        data.extend_from_slice(b"col\0");
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&oid.to_be_bytes());
        data.extend_from_slice(&(-1i16).to_be_bytes());
        data.extend_from_slice(&(-1i32).to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
    }
    frame(socket, b'T', &data)
}
fn row(socket: &mut TcpStream, fields: &[String]) {
    let mut data = (fields.len() as u16).to_be_bytes().to_vec();
    for field in fields {
        data.extend_from_slice(&(field.len() as u32).to_be_bytes());
        data.extend_from_slice(field.as_bytes());
    }
    frame(socket, b'D', &data)
}
fn hex(bytes: &[u8]) -> String {
    format!("\\x{}", crate::mssql_config_apply::model::hex_lower(bytes))
}
fn timestamp(value: &StoredTimestamp) -> String {
    let StoredTimestamp::PostgreSql(text) = value else {
        panic!("foreign clock")
    };
    text.clone()
}
fn stored(row: &StoredRow) -> Vec<String> {
    vec![
        row.name.clone(),
        row.part.to_string(),
        timestamp(&row.creation),
        timestamp(&row.modified),
        row.attributes.to_string(),
        row.data_size.to_string(),
        hex(&row.bytes),
        row.bytes.len().to_string(),
    ]
}
fn strings(fields: &[&str]) -> Vec<String> {
    fields.iter().map(|s| s.to_string()).collect()
}

fn serve(
    mut socket: TcpStream,
    mut raw: ConfigurationSnapshot,
    mut ids: BTreeMap<String, u32>,
    fault: Fault,
) -> Vec<String> {
    socket.set_nodelay(true).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut state = b'I';
    let mut log = Vec::new();
    let mut reads = 0;
    let mut updated = false;
    while let Some((kind, data)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = text(if kind == b'P' { &data[1..] } else { &data }).to_owned();
        log.push(sql.clone());
        if kind == b'Q' {
            let tag = if sql.starts_with("BEGIN") {
                state = b'T';
                "BEGIN"
            } else if sql.starts_with("LOCK TABLE") {
                "LOCK TABLE"
            } else if let Some(name) = sql
                .strip_prefix("DROP TABLE public.\"")
                .and_then(|s| s.strip_suffix('"'))
            {
                assert!(name.ends_with("ng") && ids.contains_key(name));
                if fault == Fault::Drop {
                    "SET"
                } else {
                    ids.remove(name);
                    "DROP TABLE"
                }
            } else if sql == "COMMIT" {
                state = b'I';
                if fault == Fault::Commit {
                    "ROLLBACK"
                } else {
                    "COMMIT"
                }
            } else if sql == "ROLLBACK" {
                state = b'I';
                "ROLLBACK"
            } else {
                panic!("unexpected simple query {sql}")
            };
            frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        assert_eq!(kind, b'P');
        for expected in b"BDEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        if sql.starts_with("UPDATE public.schemastorage SET status=$1,newgencreated=$2 WHERE schemaid=$3 AND status=$4 AND currentschema=$5 AND newgencreated=$6 AND newgendropped=$7"){
            frame(&mut socket,b'n',b"");
            if fault==Fault::Update{frame(&mut socket,b'C',b"UPDATE 0\0");}else{
                raw.schema_storage[0].status=storage::STATUS_IDLE;raw.schema_storage[0].new_generation_created=storage::EMPTY_GENERATION.to_vec();updated=true;frame(&mut socket,b'C',b"UPDATE 1\0");
            }
        }else{
            let mut rows=Vec::new();
            let oids:&[u32]=if sql.contains("current_setting"){rows.push(strings(&["63"]));&[25]}
            else if sql.starts_with("SELECT count(*) FROM public."){
                assert_eq!(fault,Fault::Populated);rows.push(strings(&["1"]));&[20]
            }
            else if sql.contains("c.oid::pg_catalog.text"){
                for (name,id) in &ids {rows.push(vec![name.clone(),if fault==Fault::Oid&&updated&&name=="config"{(id+1000).to_string()}else{id.to_string()},"t".into()]);}&[25,25,16]
            }else if sql.contains("FROM pg_catalog.pg_class"){
                for name in ids.keys(){rows.push(vec![name.clone(),"t".into(),"t".into(),"f".into()]);}&[25,16,16,16]
            }else if sql.contains("FROM public.dbschema"){rows.push(vec![hex(&raw.published_schema)]);&[17]}
            else if sql.contains("FROM public.schemastorage"){let s=&raw.schema_storage[0];rows.push(vec![s.id.to_string(),s.status.to_string(),hex(&s.current_schema),hex(&s.new_generation_created),hex(&s.new_generation_dropped)]);&[23,23,17,17,17]}
            else{
                let source=if sql.contains("FROM public.config "){reads+=1;&raw.active}else if sql.contains("FROM public.configsave "){&raw.staged}else if sql.contains("FROM public.params "){&raw.params}else if sql.contains("FROM public.files "){&raw.files}else{panic!("unexpected repair query {sql}")};
                rows.extend(source.iter().map(stored));
                if (fault==Fault::Preimage&&reads>=2&&sql.contains("FROM public.config "))||(fault==Fault::Postimage&&updated&&sql.contains("FROM public.files ")){rows.push(strings(&["unclassified-substitution","0","2026-12-01T22:30:00.000000 AD","2026-12-01T22:30:00.000000 AD","0","1","\\x01","1"]));}
                &[25,23,25,25,23,20,17,23]
            };
            describe(&mut socket,oids);for fields in &rows{row(&mut socket,fields);}frame(&mut socket,b'C',format!("SELECT {}\0",rows.len()).as_bytes());
        }
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        frame(&mut socket, b'Z', &[state]);
    }
    log
}

#[test]
fn held_pending_drop_and_marker_receipts_fail_closed() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for fault in [
            Fault::None,
            Fault::Populated,
            Fault::Preimage,
            Fault::Drop,
            Fault::Update,
            Fault::Postimage,
            Fault::Oid,
            Fault::Commit,
        ] {
            let (raw, options, clock) = tests::interrupted(profile);
            let prepared = prepare(&raw, &options, &clock).unwrap();
            let ids: BTreeMap<String, u32> = physical::CORE
                .into_iter()
                .map(str::to_owned)
                .chain(prepared.models.keys().cloned())
                .enumerate()
                .map(|(i, name)| (name, 100 + i as u32))
                .collect();
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = server.local_addr().unwrap().to_string();
            let peer_ids = ids.clone();
            let peer_raw = raw.clone();
            let worker = std::thread::spawn(move || {
                serve(server.accept().unwrap().0, peer_raw, peer_ids, fault)
            });
            let target = PgTarget::new(&address, "synthetic", None, None).unwrap();
            let mut connection = PgConnection::connect(&target).unwrap();
            let mut tx = LockedSnapshot::begin_with_bound_catalog_lockset(
                &mut connection,
                &ids,
                &catalog_lockset(),
            )
            .unwrap();
            let result = if fault == Fault::Populated {
                let table = prepared.models.values().next().unwrap();
                let error = physical::verify_pending_empty(
                    tx.connection(),
                    table,
                    &Renderer::new(63).unwrap(),
                )
                .unwrap_err();
                assert!(format!("{error:#}").contains("not empty"));
                drop(tx);
                Err(error)
            } else {
                commit_pending(tx, raw, prepared, &ids, |_| Ok(()))
            };
            drop(connection);
            let log = worker.join().unwrap();
            if fault == Fault::None {
                assert!(result.unwrap().rolled_back_tables > 0);
                assert_eq!(log.last().map(String::as_str), Some("COMMIT"));
            } else {
                assert!(result.is_err(), "{profile:?}/{fault:?}");
                assert_eq!(
                    log.last().map(String::as_str),
                    Some(if fault == Fault::Commit {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    }),
                    "{fault:?} {result:?}"
                );
            }
            if matches!(fault, Fault::Preimage | Fault::Populated) {
                assert!(!log.iter().any(|q| q.starts_with("DROP TABLE")));
            }
            if fault == Fault::Drop {
                assert!(!log.iter().any(|q| q.starts_with("UPDATE")));
            }
            assert!(
                !log.iter()
                    .any(|q| q.contains("CASCADE") || q.starts_with("DELETE FROM"))
            );
        }
    }
}
