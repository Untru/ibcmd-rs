//! In-memory PostgreSQL protocol witness for the selected stage command.
//! Only a synthetic loopback listener, never a real database service.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp};
use serde_json::{Value, json};

const CORE: [&str; 6] = [
    "config",
    "configsave",
    "params",
    "files",
    "dbschema",
    "schemastorage",
];
const CLOCK: &str = "2026-01-01T12:34:56.000000 AD";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Complete,
    UncountedNativeTail,
    InvalidInventory,
    ZeroVersionsCount,
    NilGeneration,
    SignedRoot,
    DynamicParamsAlias,
    InvalidRelation,
    Occupied,
    WrongCopiedCount,
    WrongPostimage,
    RolledBackCommit,
}

pub struct Receipt {
    pub queries: Vec<String>,
    pub copied: Vec<StoredRow>,
}

pub fn start(
    mut snapshot: ConfigurationSnapshot,
    case: Case,
) -> (String, std::thread::JoinHandle<Receipt>) {
    assert!(snapshot.staged.is_empty());
    if matches!(
        case,
        Case::UncountedNativeTail | Case::InvalidInventory | Case::ZeroVersionsCount
    ) {
        let row = snapshot
            .active
            .iter_mut()
            .find(|row| row.name == "versions")
            .unwrap();
        let plain = ibcmd_module_blob::inflate_raw(&row.bytes).unwrap();
        let mut text = String::from_utf8(plain).unwrap();
        let (start, end) = count_range(&text);
        let count: usize = text[start..end].parse().unwrap();
        let changed = match case {
            Case::UncountedNativeTail => count - 1,
            Case::ZeroVersionsCount => 0,
            _ => count + 1,
        };
        text.replace_range(start..end, &changed.to_string());
        row.bytes = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        row.data_size = row.bytes.len() as u64;
    }
    if case == Case::NilGeneration {
        let row = snapshot
            .active
            .iter_mut()
            .find(|row| row.name == "versions")
            .unwrap();
        let plain = ibcmd_module_blob::inflate_raw(&row.bytes).unwrap();
        let mut text = String::from_utf8(plain).unwrap();
        let start = text.find(",\"\",").unwrap() + 4;
        text.replace_range(start..start + 36, "00000000-0000-0000-0000-000000000000");
        row.bytes = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        row.data_size = row.bytes.len() as u64;
    }
    if case == Case::SignedRoot {
        let row = snapshot
            .active
            .iter_mut()
            .find(|row| row.name == "root")
            .unwrap();
        let plain = ibcmd_module_blob::inflate_raw(&row.bytes).unwrap();
        let root = ibcmd_restructure::configuration_service::parse_root_plain(&plain).unwrap();
        let signed = format!(
            "\u{feff}{{2,{},{{1,\"opaque-test\"}}}}",
            root.configuration_uuid
        );
        row.bytes = ibcmd_module_blob::deflate_raw(signed.as_bytes()).unwrap();
        row.data_size = row.bytes.len() as u64;
    }
    if case == Case::Occupied {
        snapshot.staged.push(StoredRow {
            name: "occupied".into(),
            part: 0,
            creation: StoredTimestamp::PostgreSql(CLOCK.into()),
            modified: StoredTimestamp::PostgreSql(CLOCK.into()),
            attributes: 0,
            data_size: 1,
            bytes: vec![42],
        });
    }
    if case == Case::DynamicParamsAlias {
        snapshot.params.push(StoredRow {
            name: "sample_DYNUPDATE_history".into(),
            part: 0,
            creation: StoredTimestamp::PostgreSql(CLOCK.into()),
            modified: StoredTimestamp::PostgreSql(CLOCK.into()),
            attributes: 0,
            data_size: 1,
            bytes: vec![42],
        });
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("synthetic selected-stage endpoint: {e}"),
            }
        };
        serve(stream, snapshot, case)
    });
    (address, worker)
}

fn count_range(text: &str) -> (usize, usize) {
    let start = text.find("{1,").unwrap() + 3;
    let end = start + text[start..].find(',').unwrap();
    (start, end)
}

pub fn versions_count(blob: &[u8]) -> usize {
    let plain = ibcmd_module_blob::inflate_raw(blob).unwrap();
    let text = std::str::from_utf8(&plain).unwrap();
    let (start, end) = count_range(text);
    text[start..end].parse().unwrap()
}

fn frame(socket: &mut TcpStream, tag: u8, body: &[u8]) {
    socket.write_all(&[tag]).unwrap();
    socket
        .write_all(&(4 + body.len() as u32).to_be_bytes())
        .unwrap();
    socket.write_all(body).unwrap();
}

fn body(socket: &mut TcpStream) -> Vec<u8> {
    let mut size = [0; 4];
    socket.read_exact(&mut size).unwrap();
    let mut body = vec![0; u32::from_be_bytes(size) as usize - 4];
    socket.read_exact(&mut body).unwrap();
    body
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
        Err(e) => panic!("synthetic selected-stage session did not complete: {e}"),
    }
}

fn cstring(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|b| *b == 0).next().unwrap()).unwrap()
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

fn send_row(socket: &mut TcpStream, fields: &[String]) {
    let mut body = (fields.len() as u16).to_be_bytes().to_vec();
    for field in fields {
        body.extend_from_slice(&(field.len() as u32).to_be_bytes());
        body.extend_from_slice(field.as_bytes());
    }
    frame(socket, b'D', &body);
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut result = "\\x".to_owned();
    for byte in bytes {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    result
}

fn stored_rows(rows: &[StoredRow]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| {
            vec![
                row.name.clone(),
                row.part.to_string(),
                CLOCK.into(),
                CLOCK.into(),
                i32::from_le_bytes(row.attributes.to_le_bytes()).to_string(),
                row.data_size.to_string(),
                hex(&row.bytes),
                row.bytes.len().to_string(),
            ]
        })
        .collect()
}

fn definition(name: &str) -> String {
    let (columns, keys): (Vec<(&str, &str)>, Vec<&str>) = match name {
        "dbschema" => (vec![("serializeddata", "bytea")], vec![]),
        "schemastorage" => (
            vec![
                ("schemaid", "integer"),
                ("status", "integer"),
                ("currentschema", "bytea"),
                ("newgencreated", "bytea"),
                ("newgendropped", "bytea"),
            ],
            vec!["schemaid"],
        ),
        _ => (
            vec![
                ("filename", "mvarchar(128)"),
                ("creation", "timestamp without time zone"),
                ("modified", "timestamp without time zone"),
                ("attributes", "integer"),
                ("datasize", "bigint"),
                ("binarydata", "bytea"),
                ("partno", "integer"),
            ],
            vec!["filename", "partno"],
        ),
    };
    let columns = columns.into_iter().map(|(column, ty)| json!({"name": column,"ty":ty,"not_null":true,"default":null,"storage":"p","plain_storage":true,"identity":"","generated":""})).collect::<Vec<_>>();
    let mut indexes: Vec<Value> = Vec::new();
    let mut constraints: Vec<Value> = Vec::new();
    if !keys.is_empty() {
        indexes.push(json!({"name":format!("{name}_pkey"),"unique":true,"primary":true,"clustered":false,"valid":true,"predicate":false,"expression":false,"columns":keys,"definition":"synthetic primary index"}));
        constraints.push(json!({"name":format!("{name}_pkey"),"definition":"synthetic primary key","primary":true,"not_null":false,"validated":true}));
    }
    json!({"columns":columns,"indexes":indexes,"triggers":0,"rules":0,"foreign_keys":0,"row_security":false,"permanent":true,"constraints":constraints,"extra":{}}).to_string()
}

fn copied(socket: &mut TcpStream) -> Vec<StoredRow> {
    let mut desc = vec![0, 0, 7];
    desc.extend_from_slice(&[0; 14]);
    frame(socket, b'G', &desc);
    let mut data = Vec::new();
    loop {
        let (tag, body) = receive(socket).unwrap();
        match tag {
            b'd' => data.extend_from_slice(&body),
            b'c' => break,
            _ => panic!("unexpected selected-stage COPY frame {tag}"),
        }
    }
    std::str::from_utf8(&data)
        .unwrap()
        .lines()
        .map(|line| {
            let fields = line.split(',').collect::<Vec<_>>();
            assert_eq!(fields.len(), 7, "unexpected selected-stage COPY row");
            assert_eq!(fields[1], format!("\"{CLOCK}\""));
            assert_eq!(fields[2], format!("\"{CLOCK}\""));
            StoredRow {
                name: fields[0].trim_matches('"').into(),
                part: fields[6].parse().unwrap(),
                creation: StoredTimestamp::PostgreSql(CLOCK.into()),
                modified: StoredTimestamp::PostgreSql(CLOCK.into()),
                attributes: fields[3].parse().unwrap(),
                data_size: fields[4].parse().unwrap(),
                bytes: ibcmd_sql::sql::postgres::decode_bytea(fields[5].as_bytes()).unwrap(),
            }
        })
        .collect()
}

fn serve(mut socket: TcpStream, snapshot: ConfigurationSnapshot, case: Case) -> Receipt {
    socket.set_nonblocking(false).unwrap();
    socket.set_nodelay(true).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut receipt = Receipt {
        queries: Vec::new(),
        copied: Vec::new(),
    };
    let mut state = b'I';
    let mut definition_index = 0;
    while let Some((kind, body)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = cstring(if kind == b'P' { &body[1..] } else { &body });
        receipt.queries.push(sql.into());
        if kind == b'Q' {
            let tag = if sql.starts_with("BEGIN ") {
                state = b'T';
                "BEGIN".to_owned()
            } else if sql.starts_with("LOCK TABLE ") {
                assert!(sql.contains("ONLY public.\"configsave\""));
                assert!(sql.contains("ACCESS EXCLUSIVE MODE NOWAIT"));
                "LOCK TABLE".into()
            } else if sql.starts_with("SET LOCAL ") {
                "SET".into()
            } else if sql.starts_with("COPY public.\"configsave\" ") {
                assert!(receipt.copied.is_empty());
                receipt.copied = copied(&mut socket);
                format!(
                    "COPY {}",
                    receipt.copied.len() - usize::from(case == Case::WrongCopiedCount)
                )
            } else if sql == "COMMIT" {
                state = b'I';
                if case == Case::RolledBackCommit {
                    "ROLLBACK"
                } else {
                    "COMMIT"
                }
                .into()
            } else if sql == "ROLLBACK" {
                state = b'I';
                "ROLLBACK".into()
            } else {
                panic!("unexpected selected-stage simple query {sql}")
            };
            frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        assert_eq!(kind, b'P');
        let (bind_kind, bind) = receive(&mut socket).unwrap();
        assert_eq!(bind_kind, b'B');
        for expected in b"DEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        let mut rows = Vec::new();
        let oids: &[u32] = if sql.contains("max_identifier_length") {
            rows.push(vec!["63".into()]);
            &[25]
        } else if sql.starts_with("SELECT c.relname::pg_catalog.text, c.oid::pg_catalog.text") {
            for (index, name) in CORE.iter().enumerate() {
                rows.push(vec![
                    (*name).into(),
                    (100 + index).to_string(),
                    if case == Case::InvalidRelation && *name == "configsave" {
                        "f"
                    } else {
                        "t"
                    }
                    .into(),
                ]);
            }
            &[25, 25, 16]
        } else if sql.starts_with("SELECT c.relname::pg_catalog.text, (c.relkind") {
            for name in CORE {
                rows.push(vec![name.into(), "t".into(), "t".into(), "f".into()]);
            }
            &[25, 16, 16, 16]
        } else if sql.starts_with("SELECT json_build_object(") {
            let name = CORE[definition_index % CORE.len()];
            // The typed RelationName::public now quotes both segments.
            // Keep the exact parameter and definition order assertion.
            let qualified = format!("\"public\".\"{name}\"");
            assert!(
                bind.windows(qualified.len())
                    .any(|window| window == qualified.as_bytes())
            );
            definition_index += 1;
            rows.push(vec![definition(name)]);
            &[25]
        } else if sql.starts_with("SELECT pg_catalog.to_char(LOCALTIMESTAMP(0)") {
            rows.push(vec![CLOCK.into()]);
            &[25]
        } else if sql.contains("FROM public.dbschema") {
            rows.push(vec![hex(&snapshot.published_schema)]);
            &[17]
        } else if sql.contains("FROM public.schemastorage") {
            for row in &snapshot.schema_storage {
                rows.push(vec![
                    row.id.to_string(),
                    row.status.to_string(),
                    hex(&row.current_schema),
                    hex(&row.new_generation_created),
                    hex(&row.new_generation_dropped),
                ]);
            }
            &[23, 23, 17, 17, 17]
        } else {
            let selected: &[StoredRow] = if sql.contains("FROM public.configsave ") {
                if receipt.copied.is_empty() {
                    &snapshot.staged
                } else {
                    &receipt.copied
                }
            } else if sql.contains("FROM public.config ") {
                &snapshot.active
            } else if sql.contains("FROM public.params ") {
                &snapshot.params
            } else if sql.contains("FROM public.files ") {
                &snapshot.files
            } else {
                panic!("unexpected selected-stage extended query {sql}")
            };
            rows = stored_rows(selected);
            if case == Case::WrongPostimage
                && sql.contains("FROM public.configsave ")
                && !receipt.copied.is_empty()
            {
                rows[0][4] = "1".into();
            }
            &[25, 23, 25, 25, 23, 20, 17, 23]
        };
        describe(&mut socket, oids);
        for row in &rows {
            send_row(&mut socket, row);
        }
        frame(
            &mut socket,
            b'C',
            format!("SELECT {}\0", rows.len()).as_bytes(),
        );
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        frame(&mut socket, b'Z', &[state]);
    }
    receipt
}
