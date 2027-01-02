//! Synthetic wire server: tests the actual CF staging command and transaction
//! without opening any real database. Only ordinary metadata rows are used.
use super::*;
use ibcmd_config_apply::mssql_config_apply::{model::hex_lower, versions::deflate_row};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
const CORE: [&str; 6] = [
    "config",
    "configsave",
    "dbschema",
    "files",
    "params",
    "schemastorage",
];
const CLOCK: &str = "2026-01-01T00:00:00.000000 AD";
const EXTRA: &str = "aaaaaaaa-1111-4111-8111-111111111111.0";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Copy,
    Insert,
    WrongDelete,
    WrongCopy,
    WrongInsert,
    WrongFallback,
    DeletedDrift,
    Drift,
    Cancel,
    CancelFallback,
    BadCommit,
    Layout,
    NonordinaryRelation,
    ChangedIdentity,
    DynamicParams,
    UnsettledSchema,
}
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

fn field_list(bytes: &[u8], offset: usize) -> Vec<Vec<u8>> {
    let mut at = offset;
    let count = u16::from_be_bytes(bytes[at..at + 2].try_into().unwrap());
    at += 2;
    (0..count)
        .map(|_| {
            let n = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            at += 4;
            let result = bytes[at..at + n].to_vec();
            at += n;
            result
        })
        .collect()
}
fn uploaded(fields: Vec<Vec<u8>>) -> Vec<String> {
    assert_eq!(fields.len(), 5);
    let name = String::from_utf8(fields[0].clone()).unwrap();
    let attr = i32::from_be_bytes(fields[1].as_slice().try_into().unwrap());
    let size = i64::from_be_bytes(fields[2].as_slice().try_into().unwrap());
    let part = i32::from_be_bytes(fields[4].as_slice().try_into().unwrap());
    vec![
        name,
        part.to_string(),
        CLOCK.into(),
        CLOCK.into(),
        attr.to_string(),
        size.to_string(),
        binary(&fields[3]),
        fields[3].len().to_string(),
    ]
}
fn serve(
    mut socket: TcpStream,
    case: Case,
    late: Arc<AtomicBool>,
) -> (Vec<String>, Vec<Vec<String>>, Vec<Vec<String>>) {
    socket.set_nodelay(true).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    receive_body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut log = Vec::new();
    let mut state = b'I';
    let old = vec![values("old-stage", "{old}", "0")];
    let mut durable = old.clone();
    let mut stage = old.clone();
    let mut copied = Vec::new();
    let mut deleted = false;
    let mut admission_reads = 0;
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/file-infobase/tiny.cf");
    let mut active = crate::mssql::cf_load_stage::cf_load_rows(&input)
        .unwrap()
        .into_iter()
        .map(|row| {
            let size = row.blob.len().to_string();
            vec![
                row.file_name,
                "0".into(),
                CLOCK.into(),
                CLOCK.into(),
                "0".into(),
                size.clone(),
                binary(&row.blob),
                size,
            ]
        })
        .collect::<Vec<_>>();
    active.push(values(EXTRA, "{old-object-part}", "0"));
    let version = active.iter_mut().find(|row| row[0] == "versions").unwrap();
    let bytes = decode_bytea(version[6].as_bytes()).unwrap();
    let patched = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
        &bytes,
        &[EXTRA.into()],
        false,
    )
    .unwrap();
    version[5] = patched.blob.len().to_string();
    version[6] = binary(&patched.blob);
    version[7] = version[5].clone();
    active.sort_by(|a, b| a[0].cmp(&b[0]));
    let schema = b"\xef\xbb\xbf{0,\r\n{0}\r\n}";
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
                for name in CORE {
                    assert!(sql.contains(&format!("ONLY public.\"{name}\"")));
                }
                complete(&mut socket, "LOCK TABLE", state);
            } else if sql.starts_with("SET LOCAL search_path") {
                complete(&mut socket, "SET", state);
            } else if sql == "DELETE FROM ONLY public.configsave" {
                assert!(!deleted);
                deleted = true;
                let n = stage.len() + usize::from(case == Case::WrongDelete);
                stage.clear();
                complete(&mut socket, &format!("DELETE {n}"), state);
            } else if sql.starts_with("CREATE TEMP TABLE") {
                assert!(sql.contains("ON COMMIT DROP"));
                complete(&mut socket, "CREATE TABLE", state);
            } else if sql.starts_with("COPY ") {
                frame(&mut socket, b'G', &[1, 0, 5, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1]);
                let mut data = Vec::new();
                loop {
                    let (tag, bytes) = receive(&mut socket).unwrap();
                    if tag == b'c' {
                        break;
                    }
                    assert_eq!(tag, b'd');
                    data.extend_from_slice(&bytes);
                }
                assert_eq!(&data[..11], b"PGCOPY\n\xff\r\n\0");
                let mut at = 19;
                while &data[at..at + 2] != b"\xff\xff" {
                    let fields = field_list(&data, at);
                    at += 2 + fields.iter().map(|f| 4 + f.len()).sum::<usize>();
                    copied.push(uploaded(fields));
                }
                assert_eq!(at + 2, data.len());
                let n = copied.len() - usize::from(case == Case::WrongCopy);
                complete(&mut socket, &format!("COPY {n}"), state);
            } else if sql.starts_with("INSERT INTO public.configsave") {
                stage = std::mem::take(&mut copied);
                if case == Case::DeletedDrift {
                    let row = stage.iter_mut().find(|row| row[0] == "deleted").unwrap();
                    let mut bytes = decode_bytea(row[6].as_bytes()).unwrap();
                    bytes[0] ^= 1;
                    row[6] = binary(&bytes);
                }
                let n = stage.len() - usize::from(case == Case::WrongInsert);
                late.store(true, Ordering::SeqCst);
                complete(&mut socket, &format!("INSERT 0 {n}"), state);
            } else if sql == "COMMIT" {
                state = b'I';
                if case == Case::BadCommit {
                    complete(&mut socket, "ROLLBACK", state);
                } else {
                    durable = stage.clone();
                    complete(&mut socket, "COMMIT", state);
                }
            } else if sql == "ROLLBACK" {
                state = b'I';
                stage = old.clone();
                complete(&mut socket, "ROLLBACK", state);
            } else {
                panic!("unexpected CF stage command {sql}");
            }
            continue;
        }
        assert_eq!(kind, b'P');
        let (kind, bind) = receive(&mut socket).unwrap();
        assert_eq!(kind, b'B');
        for expected in b"DEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        if sql.starts_with("INSERT INTO public.configsave") {
            assert!(sql.contains("CAST($1 AS public.mvarchar)") && sql.contains("$2, $3, $4, $5"));
            stage.push(uploaded(field_list(&bind, 6)));
            frame(
                &mut socket,
                b'C',
                if case == Case::WrongFallback {
                    b"INSERT 0 0\0"
                } else {
                    b"INSERT 0 1\0"
                },
            );
            assert_eq!(receive(&mut socket).unwrap().0, b'S');
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        let (oids, rows): (&[u32], Vec<Vec<String>>) = if sql.contains("current_setting") {
            (&[25], vec![vec!["63".into()]])
        } else if sql.contains("c.oid::pg_catalog.text") {
            admission_reads += 1;
            (
                &[25, 25, 16],
                CORE.iter()
                    .enumerate()
                    .map(|(i, name)| {
                        vec![
                            (*name).into(),
                            (i + 1
                                + usize::from(
                                    case == Case::ChangedIdentity && admission_reads > 1,
                                ))
                            .to_string(),
                            if case == Case::NonordinaryRelation && i == 0 {
                                "f"
                            } else {
                                "t"
                            }
                            .into(),
                        ]
                    })
                    .collect(),
            )
        } else if sql.contains("WITH expected(num, name, ns, ty, rendered)") {
            (
                &[16],
                vec![vec![if case == Case::Layout { "f" } else { "t" }.into()]],
            )
        } else if sql.contains("FROM pg_catalog.pg_constraint") {
            (&[16], vec![vec!["t".into()]])
        } else if sql.contains("has_database_privilege") {
            (
                &[16, 25],
                vec![vec![
                    if matches!(
                        case,
                        Case::Insert | Case::CancelFallback | Case::WrongFallback
                    ) {
                        "f"
                    } else {
                        "t"
                    }
                    .into(),
                    CLOCK.into(),
                ]],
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
                    if case == Case::UnsettledSchema {
                        "101"
                    } else {
                        "100"
                    }
                    .into(),
                    binary(schema),
                    binary(schema),
                    binary(schema),
                ]],
            )
        } else {
            let rows = if sql.contains("FROM public.config ") {
                active.clone()
            } else if sql.contains("FROM public.configsave ") {
                if deleted && case == Case::CancelFallback {
                    late.store(true, Ordering::SeqCst);
                }
                let mut result = stage.clone();
                result.sort_by(|a, b| a[0].cmp(&b[0]));
                result
            } else if sql.contains("FROM public.params ") {
                vec![values(
                    if case == Case::DynamicParams {
                        "DynamicallyUpdated"
                    } else {
                        "retained-param"
                    },
                    "{ordinary}",
                    if deleted && case == Case::Drift {
                        "1"
                    } else {
                        "0"
                    },
                )]
            } else if sql.contains("FROM public.files ") {
                vec![values("retained-file", "{ordinary}", "0")]
            } else {
                panic!("unexpected held CF read {sql}")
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
    (log, old, durable)
}
fn run(
    case: Case,
) -> (
    Result<InfobaseConfigImportReport>,
    Vec<String>,
    Vec<Vec<String>>,
    Vec<Vec<String>>,
) {
    let _engine = ibcmd_cancel::engine();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let late = Arc::new(AtomicBool::new(false));
    let worker_late = late.clone();
    let worker = std::thread::spawn(move || serve(listener.accept().unwrap().0, case, worker_late));
    let version = crate::cli::InfobaseConfigSourceVersion::V2_21;
    let config = ConnectionConfig {
        dbms: "PostgreSQL".into(),
        db_server: address,
        db_name: "synthetic".into(),
        db_user: None,
        db_pwd: None,
        password_source: None,
        native_config: None,
        format: crate::cli::InfobaseConfigFormat::Xml,
        legacy_adapter: crate::adapters::mssql_legacy::MssqlLegacyAdapter::from_legacy_selector(
            version,
        ),
        xml_version_given: true,
        file_infobase: None,
        file_platform: None,
        staging_platform: None,
        postgres_snapshot: None,
        trust_server_certificate: false,
    };
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/file-infobase/tiny.cf");
    let result = load_cf_with_check(&config, &input, &mut || {
        if matches!(case, Case::Cancel | Case::CancelFallback) && late.load(Ordering::SeqCst) {
            return Err(ibcmd_cancel::Cancelled.into());
        }
        Ok(())
    });
    let (log, old, durable) = worker.join().unwrap();
    (result, log, old, durable)
}
#[test]
fn actual_cf_load_locks_and_replaces_with_exact_copy_or_parameterized_insert() {
    for case in [Case::Copy, Case::Insert] {
        let (result, log, old, durable) = run(case);
        let report = result.unwrap();
        assert_eq!(report.operation, "infobase config load");
        assert_eq!(report.format, "cf");
        assert_ne!(old, durable);
        assert_eq!(log.last().unwrap(), "COMMIT");
        let first = log
            .iter()
            .position(|q| q.contains("c.oid::pg_catalog.text"))
            .unwrap();
        let begin = log.iter().position(|q| q.starts_with("BEGIN")).unwrap();
        let lock = log
            .iter()
            .position(|q| q.starts_with("LOCK TABLE"))
            .unwrap();
        assert!(first < begin && begin < lock);
        assert_eq!(
            log.iter().any(|sql| sql.starts_with("COPY ")),
            case == Case::Copy
        );
        let row = durable.iter().find(|r| r[0] == "deleted").unwrap();
        let bytes = decode_bytea(row[6].as_bytes()).unwrap();
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(&bytes).unwrap();
        assert!(std::str::from_utf8(&plain).unwrap().contains(EXTRA));
        let row = durable.iter().find(|r| r[0] == "versions").unwrap();
        let bytes = decode_bytea(row[6].as_bytes()).unwrap();
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(&bytes).unwrap();
        let versions =
            ibcmd_restructure::configuration_service::parse_versions_plain(&plain).unwrap();
        let inventory = durable
            .iter()
            .filter(|r| r[0] != "deleted")
            .map(|r| r[0].clone())
            .collect();
        versions.validate_exact_inventory(&inventory).unwrap();
    }
}
#[test]
fn actual_cf_load_rejects_wrong_receipts_drift_and_late_cancellation() {
    for case in [
        Case::WrongDelete,
        Case::WrongCopy,
        Case::WrongInsert,
        Case::WrongFallback,
        Case::DeletedDrift,
        Case::Drift,
        Case::Cancel,
        Case::CancelFallback,
        Case::Layout,
        Case::BadCommit,
    ] {
        let (result, log, old, durable) = run(case);
        let error = result.unwrap_err();
        assert_eq!(old, durable, "{case:?}: {error:#}");
        if matches!(case, Case::Cancel | Case::CancelFallback) {
            assert!(
                error.downcast_ref::<ibcmd_cancel::Cancelled>().is_some(),
                "{error:#}"
            );
        }
        assert_eq!(
            log.last().unwrap(),
            if case == Case::BadCommit {
                "COMMIT"
            } else {
                "ROLLBACK"
            }
        );
    }
}
#[test]
fn fallback_uses_raw_typed_parameters_even_for_quoted_name_and_binary_bytes() {
    let mut row = ConfigRow {
        file_name: r"a\'b".into(),
        part_no: 1,
        creation: Timestamp::now_utc(),
        modified: Timestamp::now_utc(),
        attributes: 0,
        data_size: 2,
        binary: vec![0, 0xab],
    };
    let params = stage_params(&row)
        .into_iter()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    assert!(matches!(params[0],SqlParam::Text(text) if text==row.file_name));
    assert!(matches!(params[3],SqlParam::Binary(bytes) if bytes==[0,0xab]));
    row.part_no = u32::MAX;
    assert!(stage_params(&row)[4].is_err());
}

#[test]
fn cf_stage_preflight_refuses_nonordinary_or_replaced_relations() {
    for case in [
        Case::NonordinaryRelation,
        Case::ChangedIdentity,
        Case::DynamicParams,
        Case::UnsettledSchema,
    ] {
        let (result, log, old, durable) = run(case);
        assert!(result.is_err(), "{case:?} unexpectedly published");
        assert_eq!(old, durable);
        assert!(!log.iter().any(|q| q.starts_with("DELETE FROM")));
        if case == Case::NonordinaryRelation {
            assert!(
                !log.iter()
                    .any(|q| q.starts_with("LOCK TABLE") || q.contains("FROM public.config "))
            );
        }
    }
}
