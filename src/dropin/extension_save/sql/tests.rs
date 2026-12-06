use super::*;
use crate::{
    mssql_extensions::inventory::display_fixture,
    restructure::storage::{EMPTY_GENERATION, STATUS_IDLE},
    sql::{Dbms, ScriptVariables, SqlLogin, SqlRow, SqlTarget, SqlValue},
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as Registry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Prepared,
    Truncated,
    ChangedOid,
    Commit,
}

struct Fixture {
    packed: BTreeMap<CasHash, Vec<u8>>,
    blob: Vec<u8>,
    fault: Fault,
}
impl Fixture {
    fn new(format: u32, fault: Fault) -> (Self, BTreeMap<String, Vec<u8>>) {
        let (root, packed, expected) = super::super::tests::graph(format);
        let mut blob = display_fixture(false, "");
        blob[Registry::MAGIC.len()..Registry::PREFIX_BYTES].copy_from_slice(root.as_bytes());
        (
            Self {
                packed,
                blob,
                fault,
            },
            expected,
        )
    }
    fn parts(&self, name: &str) -> Result<Vec<CasPart>> {
        let hash = CasHash::parse_hex(name)?;
        let bytes = self
            .packed
            .get(&hash)
            .context("unexpected fixture CAS address")?;
        let split = bytes.len() / 2;
        Ok([&bytes[..split], &bytes[split..]]
            .into_iter()
            .enumerate()
            .map(|(part, bytes_part)| CasPart {
                name: name.into(),
                part: part as u32,
                total: bytes.len() as u64,
                attributes: 0,
                bytes: bytes_part.to_vec(),
            })
            .collect())
    }
}

impl SqlClient for Fixture {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        bail!("fixture must remain read-only")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        bail!("fixture must remain read-only")
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        bail!("fixture must remain read-only")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        bail!("unexpected JSON read")
    }
    fn read_rows(
        &self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        let row = |values| SqlRow {
            result_set: 0,
            values,
        };
        let text = |s: &str| SqlValue::Text(s.into());
        let number = SqlValue::Int;
        let binary = |s: &[u8]| SqlValue::Binary(s.to_vec());
        if query.starts_with("SELECT OBJECT_NAME") {
            if query.contains("dbo.ConfigCAS") {
                for table in MSSQL_STORAGE {
                    for (i, (name, kind, width, precision, scale)) in
                        L::MSSQL_STORAGE_COLUMNS.iter().enumerate()
                    {
                        each(row(vec![
                            text(table),
                            number((i + 1) as i64),
                            text(name),
                            text(kind),
                            number(*width),
                            number(*precision),
                            number(*scale),
                            number(1),
                        ]))?;
                    }
                }
            } else {
                for table in ["_ExtensionsInfo", "_ExtensionsInfoNGS"] {
                    for (i, (name, kind, width, precision, scale)) in
                        L::MSSQL_REGISTRY_COLUMNS.iter().enumerate()
                    {
                        each(row(vec![
                            text(table),
                            number((i + 1) as i64),
                            text(name),
                            text(kind),
                            number(*width),
                            number(*precision),
                            number(*scale),
                            number(1),
                        ]))?;
                    }
                }
            }
        } else if query.starts_with("SELECT COUNT_BIG(*)") && query.contains("dbo._ExtensionsInfo")
        {
            each(row(vec![
                number(1),
                number(2),
                number(self.blob.len() as i64),
                number((Registry::EMPTY_FILE_MASTER_NODE.len() * 2) as i64),
            ]))?;
        } else if query.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
            each(row(vec![
                binary(&[1; 16]),
                text("E"),
                number(1),
                number(1),
                number(1),
                binary(&[0]),
                binary(&self.blob),
                text(Registry::EMPTY_FILE_MASTER_NODE),
            ]))?;
        } else if query.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.") {
            // Empty main name census.
        } else if query.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
            each(row(vec![binary(EMPTY_GENERATION)]))?;
        } else if query.starts_with("SELECT CONVERT(bigint,SchemaID)") {
            each(row(vec![
                number(0),
                number(STATUS_IDLE),
                binary(EMPTY_GENERATION),
                binary(EMPTY_GENERATION),
                binary(EMPTY_GENERATION),
            ]))?;
        } else if query.starts_with("SELECT COUNT_BIG(*) FROM dbo.ConfigCAS") {
            let [SqlParam::Text(name)] = params else {
                bail!("missing CAS digest bind");
            };
            each(row(vec![number(self.parts(name)?.len() as i64)]))?;
        } else if query.starts_with("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo)")
        {
            let [SqlParam::Text(name)] = params else {
                bail!("missing CAS digest bind");
            };
            for part in self.parts(name)? {
                each(row(vec![
                    text(&part.name),
                    number(i64::from(part.part)),
                    number(part.total as i64),
                    number(0),
                    number(part.bytes.len() as i64 + i64::from(self.fault == Fault::Truncated)),
                    binary(&part.bytes),
                ]))?;
            }
        } else {
            bail!("unexpected fixture statement: {query}");
        }
        Ok(())
    }
}

#[test]
fn mssql_active_graph_reader_checks_locked_counts_and_all_parts_on_both_profiles() {
    let _engine = ibcmd_cancel::engine();
    for format in [80327, 80501] {
        for fault in [Fault::None, Fault::Prepared, Fault::Truncated] {
            let (fixture, expected) = Fixture::new(format, fault);
            let mut counts = BTreeMap::from([
                ("Config", 0),
                ("ConfigSave", 0),
                ("ConfigCAS", 4),
                ("ConfigCASSave", 0),
                ("Params", 0),
                ("DBSchema", 1),
                ("SchemaStorage", 1),
                ("_ExtensionsInfo", 1),
                ("_ExtensionsInfoNGS", 0),
                ("_ExtensionsRestruct", 0),
                ("_ExtensionsRestructNGS", 0),
            ]);
            if fault == Fault::Prepared {
                counts.insert("ConfigCASSave", 1);
            }
            let sql = SqlExec::with_client(
                SqlTarget {
                    server: "synthetic".into(),
                    database: Some("fixture".into()),
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(fixture),
            );
            let result = read_mssql(&sql, &counts, "E", None);
            if fault == Fault::None {
                assert_eq!(result.unwrap().rows, expected);
            } else {
                assert!(result.is_err(), "{fault:?}");
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

const RELATIONS: &[&str] = &[
    "config",
    "configsave",
    "configcas",
    "configcassave",
    "params",
    "dbschema",
    "schemastorage",
    "_extensionsinfo",
    "_extensionsinfongs",
    "_extensionsrestruct",
    "_extensionsrestructngs",
    "_yearoffset",
];

fn pg_rows(fixture: &Fixture, query: &str, locked: bool) -> Result<Vec<Vec<String>>> {
    let mut result = Vec::new();
    if query.starts_with("SELECT c.relname::pg_catalog.text") {
        for (i, name) in RELATIONS.iter().enumerate() {
            let offset =
                usize::from(locked && fixture.fault == Fault::ChangedOid && *name == "configcas")
                    * 100;
            result.push(vec![
                (*name).into(),
                (10 + i + offset).to_string(),
                "t".into(),
            ]);
        }
    } else if query.starts_with("SELECT c.relname::text,a.attnum") {
        let (tables, columns): (&[&str], &[(&str, &str, &str, i64)]) =
            if query.contains("public.configcas") {
                (PG_STORAGE, L::POSTGRES_STORAGE_COLUMNS)
            } else {
                (
                    &["_extensionsinfo", "_extensionsinfongs"],
                    L::POSTGRES_REGISTRY_COLUMNS,
                )
            };
        for table in tables {
            for (i, (name, namespace, kind, modifier)) in columns.iter().enumerate() {
                result.push(vec![
                    (*table).into(),
                    (i + 1).to_string(),
                    (*name).into(),
                    (*namespace).into(),
                    (*kind).into(),
                    modifier.to_string(),
                    "1".into(),
                ]);
            }
        }
    } else if query.starts_with("SELECT count(*) FROM ONLY public.") && !query.contains("WHERE") {
        result.push(vec![
            usize::from(fixture.fault == Fault::Prepared && query.ends_with(".configcassave"))
                .to_string(),
        ]);
    } else if query.starts_with("SELECT count(*),coalesce") {
        result.push(vec![
            "1".into(),
            "1".into(),
            fixture.blob.len().to_string(),
            Registry::EMPTY_FILE_MASTER_NODE.len().to_string(),
        ]);
    } else if query.starts_with("SELECT encode(_idrref") {
        result.push(vec![
            hex(&[1; 16]),
            "E".into(),
            "1".into(),
            "1".into(),
            "1".into(),
            "f".into(),
            hex(&fixture.blob),
            Registry::EMPTY_FILE_MASTER_NODE.into(),
        ]);
    } else if query.starts_with("SELECT filename::text FROM ONLY") {
        // Empty main name census.
    } else if query.starts_with("SELECT encode(serializeddata") {
        result.push(vec![hex(EMPTY_GENERATION)]);
    } else if query.starts_with("SELECT schemaid::bigint") {
        result.push(vec![
            "0".into(),
            STATUS_IDLE.to_string(),
            hex(EMPTY_GENERATION),
            hex(EMPTY_GENERATION),
            hex(EMPTY_GENERATION),
        ]);
    } else if query.contains("FROM ONLY public.configcas WHERE") {
        let name = fixture
            .packed
            .keys()
            .map(|hash| hash.to_hex())
            .find(|name| query.contains(&format!("'{name}'")))
            .context("unknown fixture address")?;
        let parts = fixture.parts(&name)?;
        if query.starts_with("SELECT count(*)") {
            result.push(vec![parts.len().to_string()]);
        } else {
            for part in parts {
                result.push(vec![
                    part.name,
                    part.part.to_string(),
                    part.total.to_string(),
                    "0".into(),
                    (part.bytes.len() + usize::from(fixture.fault == Fault::Truncated)).to_string(),
                    hex(&part.bytes),
                ]);
            }
        }
    } else {
        bail!("unknown PostgreSQL fixture query {query}");
    }
    Ok(result)
}

fn message(stream: &mut std::net::TcpStream, kind: u8, payload: &[u8]) {
    use std::io::Write;
    stream.write_all(&[kind]).unwrap();
    stream
        .write_all(&((payload.len() + 4) as u32).to_be_bytes())
        .unwrap();
    stream.write_all(payload).unwrap();
}
fn row(stream: &mut std::net::TcpStream, fields: &[String]) {
    let mut bytes = (fields.len() as u16).to_be_bytes().to_vec();
    for field in fields {
        bytes.extend((field.len() as u32).to_be_bytes());
        bytes.extend(field.as_bytes());
    }
    message(stream, b'D', &bytes);
}

#[test]
fn postgres_active_graph_is_one_held_snapshot_on_both_profiles() {
    use std::{
        io::{ErrorKind, Read},
        net::TcpListener,
        sync::mpsc,
        time::{Duration, Instant},
    };
    let _engine = ibcmd_cancel::engine();
    for format in [80327, 80501] {
        for fault in [
            Fault::None,
            Fault::Prepared,
            Fault::Truncated,
            Fault::ChangedOid,
            Fault::Commit,
        ] {
            let (fixture, expected) = Fixture::new(format, fault);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let target = PgTarget::new(
                &listener.local_addr().unwrap().to_string(),
                "synthetic_cfe",
                None,
                None,
            )
            .unwrap();
            let (finished, done) = mpsc::channel();
            let server = std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(8);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(connection) => break connection,
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            if done.recv_timeout(Duration::from_millis(10)).is_ok() {
                                return Vec::new();
                            }
                            assert!(
                                Instant::now() < deadline,
                                "fixture did not receive connection"
                            );
                        }
                        Err(error) => panic!("fixture accept {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(8)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(8)))
                    .unwrap();
                let mut length = [0; 4];
                stream.read_exact(&mut length).unwrap();
                let mut pending = vec![0; u32::from_be_bytes(length) as usize - 4];
                stream.read_exact(&mut pending).unwrap();
                message(&mut stream, b'R', &[0; 4]);
                message(&mut stream, b'Z', b"I");
                let mut log = Vec::new();
                let mut tx = false;
                let mut locked = false;
                while stream.read_exact(&mut length[..1]).is_ok() {
                    let kind = length[0];
                    stream.read_exact(&mut length).unwrap();
                    let mut body = vec![0; u32::from_be_bytes(length) as usize - 4];
                    stream.read_exact(&mut body).unwrap();
                    if kind == b'X' {
                        break;
                    }
                    assert_eq!(kind, b'Q');
                    let query = std::str::from_utf8(body.strip_suffix(&[0]).unwrap()).unwrap();
                    log.push(query.to_owned());
                    let tag = if query.starts_with("BEGIN") {
                        tx = true;
                        "BEGIN".into()
                    } else if query.starts_with("SET LOCAL") {
                        "SET".into()
                    } else if query.starts_with("LOCK TABLE") {
                        for name in RELATIONS {
                            assert!(query.contains(&format!("ONLY public.{name}")));
                        }
                        locked = true;
                        "LOCK TABLE".into()
                    } else if matches!(query, "COMMIT" | "ROLLBACK") {
                        tx = false;
                        if query == "COMMIT" && fault == Fault::Commit {
                            "ROLLBACK".into()
                        } else {
                            query.to_owned()
                        }
                    } else {
                        if !query.starts_with("SELECT c.relname::pg_catalog.text") {
                            assert!(locked);
                        }
                        let rows = pg_rows(&fixture, query, locked).unwrap();
                        for values in &rows {
                            row(&mut stream, values);
                        }
                        format!("SELECT {}", rows.len())
                    };
                    message(&mut stream, b'C', format!("{tag}\0").as_bytes());
                    message(&mut stream, b'Z', if tx { b"T" } else { b"I" });
                }
                log
            });
            let read = capture_pg(&target, "E", None);
            let _ = finished.send(());
            let log = server.join().unwrap();
            if fault == Fault::None {
                assert_eq!(read.unwrap().rows, expected);
                assert_eq!(log.last().unwrap(), "COMMIT");
            } else {
                assert!(read.is_err(), "{fault:?}");
                if fault != Fault::Commit {
                    assert_eq!(log.last().unwrap(), "ROLLBACK");
                }
            }
            assert_eq!(
                log.iter()
                    .filter(|query| query.starts_with("BEGIN"))
                    .count(),
                1
            );
            assert_eq!(
                log.iter()
                    .filter(|query| query.starts_with("LOCK TABLE"))
                    .count(),
                1
            );
        }
    }
}
