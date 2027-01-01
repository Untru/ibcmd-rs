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
    PreparedVerified,
    PreparedRetainedSize,
    PreparedRetainedChanged,
    PreparedWrongOwner,
    Truncated,
    ChangedOid,
    Commit,
    BaseHeader,
    BasePayload,
    BaseGraph,
    BaseTag,
    MissingPeer,
    BadEpoch,
    BadVersion,
    BadSelectedEpoch,
    BadSelectedVersion,
    UnknownCas,
    MissingSelected,
    WrongDialect,
}

struct Fixture {
    packed: BTreeMap<CasHash, Vec<u8>>,
    blob: Vec<u8>,
    peer: Option<Vec<u8>>,
    base: BTreeMap<String, Vec<u8>>,
    prepared: BTreeMap<String, Vec<u8>>,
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
                peer: None,
                base: BTreeMap::new(),
                prepared: BTreeMap::new(),
                fault,
            },
            expected,
        )
    }
    fn parts(&self, name: &str) -> Result<Vec<CasPart>> {
        let hash = CasHash::parse_hex(name)?;
        let Some(bytes) = self.packed.get(&hash) else {
            return Ok(Vec::new());
        };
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

    fn registry(&self) -> Vec<(&str, &[u8])> {
        let mut entries = Vec::new();
        if !self.blob.is_empty() {
            entries.push(("E", self.blob.as_slice()));
        }
        if let Some(peer) = &self.peer {
            entries.push(("F", peer.as_slice()));
        }
        entries
    }

    fn with_peer(mut self) -> Self {
        let mut peer = self.blob.clone();
        if self.fault == Fault::MissingPeer {
            peer[Registry::MAGIC.len()..Registry::PREFIX_BYTES].fill(0xab);
        }
        self.peer = Some(peer);
        self
    }

    fn peer_address(&self) -> Option<String> {
        self.peer
            .as_ref()
            .map(|bytes| hex(&bytes[Registry::MAGIC.len()..Registry::PREFIX_BYTES]))
    }

    fn base_parts(&self, descriptors_only: bool) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        for (name, bytes) in &self.base {
            if descriptors_only && name.contains('.') {
                continue;
            }
            let split = bytes.len() / 2;
            for (part, payload) in [&bytes[..split], &bytes[split..]].into_iter().enumerate() {
                let mut row = vec![
                    name.clone(),
                    part.to_string(),
                    bytes.len().to_string(),
                    "0".into(),
                    payload.len().to_string(),
                ];
                if descriptors_only {
                    let payload = if self.fault == Fault::BasePayload && rows.is_empty() {
                        &payload[..payload.len() - 1]
                    } else {
                        payload
                    };
                    row.push(hex(payload));
                }
                rows.push(row);
            }
        }
        if !descriptors_only && self.fault == Fault::BaseHeader {
            rows.pop();
        }
        rows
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
            let entries = self.registry();
            each(row(vec![
                number(entries.len() as i64),
                number(if entries.is_empty() { 0 } else { 2 }),
                number(
                    entries
                        .iter()
                        .map(|(_, blob)| blob.len())
                        .max()
                        .unwrap_or(0) as i64,
                ),
                number(if entries.is_empty() {
                    0
                } else {
                    (Registry::EMPTY_FILE_MASTER_NODE.len() * 2) as i64
                }),
            ]))?;
        } else if query.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
            for (i, (name, blob)) in self.registry().into_iter().enumerate() {
                each(row(vec![
                    binary(&[(i + 1) as u8; 16]),
                    text(name),
                    number((i + 1) as i64),
                    number(1),
                    number(1),
                    binary(&[0]),
                    binary(blob),
                    text(Registry::EMPTY_FILE_MASTER_NODE),
                ]))?;
            }
        } else if query.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.") {
            if query.contains("dbo.Config ") {
                for name in self.base.keys() {
                    for _ in 0..2 {
                        each(row(vec![text(name)]))?;
                    }
                }
            }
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
        } else if query.contains("FROM dbo.Config WHERE CHARINDEX")
            || query.ends_with("FROM dbo.Config OPTION (EXPAND VIEWS)")
        {
            let selected = query.contains("CHARINDEX");
            for fields in self.base_parts(selected) {
                let mut values = vec![
                    text(&fields[0]),
                    number(fields[1].parse()?),
                    number(fields[2].parse()?),
                    number(fields[3].parse()?),
                    number(fields[4].parse()?),
                ];
                if selected {
                    values.push(SqlValue::Binary(crate::sql::postgres::decode_bytea(
                        fields[5].as_bytes(),
                    )?));
                }
                each(row(values))?;
            }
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
    } else if query.starts_with("SELECT CASE WHEN\n EXISTS(SELECT 1 FROM pg_catalog.pg_class WHERE oid='public.configcassave'") {
        result.push(vec!["1".into()]);
    } else if query == "SELECT count(*) FROM ONLY public.config" {
        result.push(vec![(fixture.base.len() * 2).to_string()]);
    } else if query == "SELECT count(*) FROM ONLY public.configcas" {
        result.push(vec![
            (fixture.packed.len() * 2 + usize::from(fixture.fault == Fault::UnknownCas))
                .to_string(),
        ]);
    } else if (query.starts_with("SELECT count(*) FROM ONLY public.") || query.starts_with("SELECT count(*)::bigint FROM ONLY public.")) && !query.contains("WHERE") {
        result.push(vec![
            if query.ends_with(".configcassave") {
                (fixture.prepared.len() + usize::from(fixture.fault == Fault::Prepared)).to_string()
            } else {
                "0".into()
            },
        ]);
    } else if query.starts_with("SELECT count(*),coalesce") {
        let entries = fixture.registry();
        result.push(vec![
            entries.len().to_string(),
            usize::from(!entries.is_empty()).to_string(),
            entries
                .iter()
                .map(|(_, blob)| blob.len())
                .max()
                .unwrap_or(0)
                .to_string(),
            (if entries.is_empty() {
                0
            } else {
                Registry::EMPTY_FILE_MASTER_NODE.len()
            })
            .to_string(),
        ]);
    } else if query.starts_with("SELECT encode(_idrref") && query.ends_with("FROM ONLY public._extensionsinfongs") {
        // Empty next-generation registry.
    } else if query.starts_with("SELECT encode(_idrref") {
        for (i, (name, blob)) in fixture.registry().into_iter().enumerate() {
            let epoch = if (fixture.fault == Fault::BadEpoch && i == 1)
                || (fixture.fault == Fault::BadSelectedEpoch && i == 0)
            {
                "0"
            } else {
                "12"
            };
            if query.contains("_extensionorder::bigint,_extname::text") {
                // Complete retained postimage census for the stage writer.
                result.push(vec![hex(&[(i + 1) as u8; 16]), (i+1).to_string(), name.into(), "2026-12-06 12:00:00".into(), "1".into(), "1".into(), hex(blob), Registry::EMPTY_FILE_MASTER_NODE.into(), "f".into(), epoch.into()]);
                continue;
            }
            let mut fields = vec![
                hex(&[(i + 1) as u8; 16]),
                name.into(),
                (i + 1).to_string(),
                "1".into(),
                "1".into(),
                "f".into(),
                hex(blob),
                Registry::EMPTY_FILE_MASTER_NODE.into(),
            ];
            if query.contains("_version::bigint") {
                fields.push("2026-12-06 12:00:00".into());
                fields.push(epoch.into());
            }
            result.push(fields);
        }
    } else if query == "SELECT filename::text FROM ONLY public.config" {
        for name in fixture.base.keys() {
            result.extend([vec![name.clone()], vec![name.clone()]]);
        }
    } else if query.starts_with("SELECT filename::text FROM ONLY") {
        // Empty Params name census.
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
    } else if query == "SELECT filename::text,partno::bigint,creation::text,modified::text,attributes::bigint,datasize::bigint,octet_length(binarydata)::bigint FROM ONLY public.configcassave" {
        let clock = "2026-12-06 12:00:00";
        for (name, payload) in &fixture.prepared {
            let len = payload.len().to_string();
            result.push(vec![
                name.clone(), "0".into(), clock.into(), clock.into(), "0".into(), len.clone(), len,
            ]);
        }
    } else if query == "SELECT filename::text,encode(binarydata,'hex') FROM ONLY public.configcassave" {
        for (name, payload) in &fixture.prepared {
            result.push(vec![name.clone(), hex(payload)]);
        }
    } else if query.starts_with("SELECT filename::text,partno::bigint,creation::text,modified::text") {
        let mut add = |name: &str, part: usize, total: usize, payload: &[u8]| {
            result.push(vec![name.into(),part.to_string(),"2026-12-06 12:00:00".into(),"2026-12-06 12:00:00".into(),"0".into(),total.to_string(),hex(payload),payload.len().to_string()]);
        };
        if query.ends_with("FROM ONLY public.config") {
            for (name, bytes) in &fixture.base {
                let split = bytes.len() / 2;
                for (part, payload) in [&bytes[..split], &bytes[split..]].into_iter().enumerate() {
                    add(name, part, bytes.len(), payload);
                }
            }
        } else if query.ends_with("FROM ONLY public.configcas") {
            for (hash, bytes) in &fixture.packed {
                let name = hash.to_hex();
                let split = bytes.len() / 2;
                for (part, payload) in [&bytes[..split], &bytes[split..]].into_iter().enumerate() {
                    add(&name, part, bytes.len(), payload);
                }
            }
        } else {
            ensure!(query.ends_with("FROM ONLY public.configsave") || query.ends_with("FROM ONLY public.configcassave") || query.ends_with("FROM ONLY public.params"), "unexpected full stage census");
        }
    } else if query.contains("FROM ONLY public.config WHERE position(") {
        result = fixture.base_parts(true);
    } else if query.starts_with("SELECT filename::text,partno::bigint")
        && query.ends_with("FROM ONLY public.config")
    {
        result = fixture.base_parts(false);
    } else if query.contains("FROM ONLY public.configcas WHERE")
        || query.starts_with("SELECT encode(substring")
    {
        let name = fixture
            .packed
            .keys()
            .map(|hash| hash.to_hex())
            .find(|name| query.contains(&format!("'{name}'")))
            .or_else(|| {
                fixture
                    .peer_address()
                    .filter(|name| query.contains(&format!("'{name}'")))
            })
            .context("unknown fixture address")?;
        let parts = fixture.parts(&name)?;
        if query.starts_with("SELECT COALESCE(sum(octet_length(binarydata))") {
            let size: usize = parts.iter().map(|part| part.bytes.len()).sum();
            result.push(vec![
                (size + usize::from(fixture.fault == Fault::PreparedRetainedSize)).to_string(),
            ]);
        } else if query.starts_with("SELECT encode(substring") {
            for part in parts {
                for chunk in part.bytes.chunks(64 * 1024) {
                    let mut bytes = chunk.to_vec();
                    if fixture.fault == Fault::PreparedRetainedChanged {
                        bytes[0] ^= 1;
                    }
                    result.push(vec![hex(&bytes)]);
                }
            }
        } else if query.starts_with("SELECT count(*)") {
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
    } else if query.starts_with("SELECT filename::text,partno::bigint")
        && query.ends_with("FROM ONLY public.configcas")
    {
        for hash in fixture.packed.keys() {
            for part in fixture.parts(&hash.to_hex())? {
                result.push(vec![
                    part.name,
                    part.part.to_string(),
                    part.total.to_string(),
                    part.attributes.to_string(),
                    part.bytes.len().to_string(),
                ]);
            }
        }
        if fixture.fault == Fault::UnknownCas {
            result.push(vec![
                "unknown-cas".into(),
                "0".into(),
                "0".into(),
                "0".into(),
                "0".into(),
            ]);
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

fn with_pg_wire<T>(fixture: Fixture, read: impl FnOnce(&PgTarget) -> T) -> (T, Vec<String>) {
    with_pg_wire_wait(fixture, std::time::Duration::from_secs(8), read)
}

fn with_pg_wire_wait<T>(
    fixture: Fixture,
    accept_wait: std::time::Duration,
    read: impl FnOnce(&PgTarget) -> T,
) -> (T, Vec<String>) {
    use std::{
        io::{ErrorKind, Read},
        net::TcpListener,
        sync::mpsc,
        time::{Duration, Instant},
    };
    let fault = fixture.fault;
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
        let deadline = Instant::now() + accept_wait;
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
                if fault == Fault::BaseTag
                    && query.contains("FROM ONLY public.config WHERE position(")
                {
                    format!("SELECT {}", rows.len().saturating_sub(1))
                } else {
                    format!("SELECT {}", rows.len())
                }
            };
            message(&mut stream, b'C', format!("{tag}\0").as_bytes());
            message(&mut stream, b'Z', if tx { b"T" } else { b"I" });
        }
        if log.is_empty() {
            // An accepted connection that issued no SQL is not a
            // preconnection refusal.
            log.push("CONNECTED WITHOUT SQL".to_owned());
        }
        log
    });
    let result = read(&target);
    let _ = finished.send(());
    let log = server.join().unwrap();
    (result, log)
}

#[test]
fn postgres_active_graph_is_one_held_snapshot_on_both_profiles() {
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
            let (read, log) = with_pg_wire(fixture, |target| capture_pg(target, "E", None));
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

fn named_export_fixture(format: u32, fault: Fault) -> Fixture {
    named_export_fixture_with(format, fault, |_, _| {})
}

fn ordinary_registry_fixture(format: u32, fault: Fault) -> Fixture {
    // Align the synthetic counted registry Version with the existing clean
    // CFE's empty root Version. This affects only the loopback fixture.
    let mut fixture = named_export_fixture(format, fault);
    let version_end = fixture.blob.len() - Registry::TRAILER_BYTES;
    assert_eq!(
        &fixture.blob[version_end - 5..version_end],
        &[Registry::UTF8_MARKER, 3, b'1', b'.', b'0']
    );
    fixture.blob.splice(
        version_end - 5..version_end,
        [Registry::EMPTY_STRING_MARKER],
    );
    let mut fixture = fixture.with_peer();
    if fault == Fault::BadVersion {
        let peer = fixture.peer.as_mut().unwrap();
        let index = peer.len() - Registry::TRAILER_BYTES - 1;
        peer.splice(index..=index, [Registry::UTF8_MARKER, 3, b'1', b'.', b'0']);
    }
    if fault == Fault::BadSelectedVersion {
        let index = fixture.blob.len() - Registry::TRAILER_BYTES - 1;
        fixture
            .blob
            .splice(index..=index, [Registry::UTF8_MARKER, 3, b'1', b'.', b'0']);
    }
    if matches!(
        fault,
        Fault::PreparedVerified
            | Fault::PreparedWrongOwner
            | Fault::PreparedRetainedSize
            | Fault::PreparedRetainedChanged
    ) {
        let root = CasHash::parse_hex(&hex(
            &fixture.blob[Registry::MAGIC.len()..Registry::PREFIX_BYTES]
        ))
        .unwrap();
        let active = read_archive(root, None, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, fixture.parts(&hash.to_hex())?)))
                .collect()
        })
        .unwrap();
        let owner = if fault == Fault::PreparedWrongOwner {
            [127u8; 16]
        } else {
            [1u8; 16]
        };
        let prefix =
            ibcmd_mssql_extensions::mssql_extension_stage::extension_namespace_prefix(owner);
        fixture.prepared = active
            .rows
            .into_iter()
            .map(|(name, bytes)| (format!("{prefix}__{name}"), bytes))
            .collect();
    }
    fixture
}

#[test]
fn postgres_bundle_and_named_stage_require_complete_registry_preimage() {
    // The stage renders the active extension to diff it: one process-wide export.
    let _export = crate::test_scratch::extension_export_lock();
    for (format, platform, expected) in [
        (80327, "8.3.27.2214", "external/test_extension/expected"),
        (80501, "8.5.1.1529", "external/v85_extension/test_extension"),
    ] {
        for named in [true, false] {
            for fault in [
                Fault::BadEpoch,
                Fault::BadVersion,
                Fault::BadSelectedEpoch,
                Fault::BadSelectedVersion,
                Fault::None,
            ] {
                let scratch = crate::test_scratch::TestScratch::new("pg-stage-held-registry");
                let settings = scratch.join("settings.json");
                std::fs::write(&settings, "{}").unwrap();
                let fixture = ordinary_registry_fixture(format, fault);
                let file = if named {
                    let root = CasHash::parse_hex(&hex(
                        &fixture.blob[Registry::MAGIC.len()..Registry::PREFIX_BYTES]
                    ))
                    .unwrap();
                    let source = super::super::read_archive(root, None, |hashes| {
                        hashes
                            .iter()
                            .map(|&hash| Ok((hash, fixture.parts(&hash.to_hex())?)))
                            .collect()
                    })
                    .unwrap();
                    let file = scratch.join("source.cfe");
                    super::super::write_test_cfe(source.rows, &file).unwrap();
                    file
                } else {
                    let tree = scratch.join("source");
                    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/fixtures")
                        .join(expected);
                    let files = exact_source_tree(&source);
                    for name in ["E", "F"] {
                        for (path, bytes) in &files {
                            let dest = tree.join(name).join(path);
                            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
                            std::fs::write(dest, bytes).unwrap();
                        }
                    }
                    if fault != Fault::None {
                        // Attempt a real ordinary root Version change. An
                        // invalid held peer must refuse before any write even
                        // when the input is not an exact replay.
                        let path = tree.join("E/Configuration.xml");
                        let old = std::fs::read_to_string(&path).unwrap();
                        let new = old.replacen("<Version/>", "<Version>1.0.1</Version>", 1);
                        assert_ne!(old, new);
                        std::fs::write(path, new).unwrap();
                    }
                    tree
                };
                let (code, log) =
                    with_pg_wire_wait(fixture, std::time::Duration::from_secs(60), |target| {
                        let mut args = vec!["config".into()];
                        if named {
                            args.extend(["load".into(), "--extension=E".into()]);
                        } else {
                            args.extend(["import".into(), "all-extensions".into()]);
                        }
                        args.extend([
                            "--dbms=PostgreSQL".into(),
                            format!("--db-server={}:{}", target.host, target.port),
                            "--db-name=synthetic_cfe".into(),
                            format!("--platform={platform}"),
                            format!("--settings={}", settings.display()),
                            file.display().to_string(),
                        ]);
                        crate::dropin::run_infobase(
                            &args
                                .into_iter()
                                .map(std::ffi::OsString::from)
                                .collect::<Vec<_>>(),
                        )
                    });
                if fault == Fault::None {
                    assert_eq!(code, 0, "{platform} named={named}");
                    assert_eq!(log.last().map(String::as_str), Some("COMMIT"));
                } else {
                    assert_ne!(code, 0, "accepted stale {platform} named={named} {fault:?}");
                    assert_eq!(log.last().map(String::as_str), Some("ROLLBACK"));
                    assert!(
                        log.iter().any(
                            |q| q.contains("_version::bigint FROM ONLY public._extensionsinfo")
                        )
                    );
                    assert!(log.iter().all(|q| !q.starts_with(
                        "SELECT filename::text,partno::bigint,creation::text,modified::text"
                    )));
                }
                assert!(log.iter().all(|q| !q.starts_with("INSERT")
                    && !q.starts_with("UPDATE")
                    && !q.starts_with("DELETE")));
            }
        }
    }
}

#[test]
fn postgres_named_apply_settled_noop_requires_complete_held_ordinary_graph() {
    let _export = crate::test_scratch::extension_export_lock();
    for (format, platform) in [(80327, "8.3.27.2214"), (80501, "8.5.1.1529")] {
        for fault in [
            Fault::None,
            Fault::Prepared,
            Fault::PreparedVerified,
            Fault::PreparedRetainedSize,
            Fault::PreparedRetainedChanged,
            Fault::PreparedWrongOwner,
            Fault::BadEpoch,
            Fault::BadVersion,
            Fault::UnknownCas,
            Fault::MissingPeer,
            Fault::MissingSelected,
            Fault::WrongDialect,
            Fault::BaseGraph,
            Fault::Truncated,
            Fault::ChangedOid,
            Fault::Commit,
        ] {
            let mut fixture = ordinary_registry_fixture(format, fault);
            if fault == Fault::MissingSelected {
                fixture.blob.clear();
            }
            let requested_platform = if fault == Fault::WrongDialect {
                if format == 80327 {
                    "8.5.1.1529"
                } else {
                    "8.3.27.2214"
                }
            } else {
                platform
            };
            let scratch = crate::test_scratch::TestScratch::new("pg-ordinary-apply-noop");
            let settings = scratch.join("settings.json");
            let report = scratch.join("report.json");
            std::fs::write(&settings, "{}").unwrap();
            // The public apply route owns its engine mutex. The fixture may
            // wait for another root unit test holding that same global gate.
            let (code, log) =
                with_pg_wire_wait(fixture, std::time::Duration::from_secs(60), |target| {
                    let args = [
                        "config".into(),
                        "apply".into(),
                        "--extension=E".into(),
                        "--dbms=PostgreSQL".into(),
                        format!("--db-server={}:{}", target.host, target.port),
                        "--db-name=synthetic_cfe".into(),
                        format!("--platform={requested_platform}"),
                        format!("--settings={}", settings.display()),
                        format!("--report={}", report.display()),
                    ];
                    crate::dropin::run_infobase(
                        &args
                            .into_iter()
                            .map(std::ffi::OsString::from)
                            .collect::<Vec<_>>(),
                    )
                });
            let value: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
            if fault == Fault::None {
                assert_eq!(code, 0, "{platform} {value}");
                assert_eq!(value["extension"], "E");
                assert_eq!(value["no_op"], true);
                assert_eq!(value["applied"], false);
                assert_eq!(value["consumed_staged_rows"], 0);
                assert_eq!(value["new_cas_rows"], 0);
                assert_eq!(log.last().unwrap(), "COMMIT");
            } else {
                assert_ne!(code, 0, "accepted {platform} {fault:?}");
                assert_eq!(value["ok"], false);
                if fault == Fault::Prepared {
                    assert!(
                        value["error"]
                            .as_str()
                            .unwrap()
                            .contains("incomplete held PostgreSQL prepared stage census")
                    );
                }
                if fault == Fault::PreparedWrongOwner {
                    assert!(
                        value["error"]
                            .as_str()
                            .unwrap()
                            .contains("unclassified existing extension stage row"),
                        "{platform} {value}"
                    );
                }
                if fault == Fault::PreparedRetainedSize {
                    assert!(
                        value["error"]
                            .as_str()
                            .unwrap()
                            .contains("immutable retained PostgreSQL CAS size differs"),
                        "{platform} {value}"
                    );
                    assert!(
                        !log.iter()
                            .any(|query| query.starts_with("SELECT encode(substring"))
                    );
                }
                if fault == Fault::PreparedRetainedChanged {
                    assert!(
                        value["error"]
                            .as_str()
                            .unwrap()
                            .contains("immutable retained PostgreSQL CAS content collision"),
                        "{platform} {value}"
                    );
                }
                if fault == Fault::PreparedVerified {
                    assert!(
                        value["error"]
                            .as_str()
                            .unwrap()
                            .contains("independent lifecycle storage evidence"),
                        "{platform} {value}"
                    );
                    assert_eq!(log.last().unwrap(), "COMMIT");
                } else if fault != Fault::Commit {
                    assert_eq!(log.last().unwrap(), "ROLLBACK");
                }
            }
            assert!(
                log.iter()
                    .any(|query| query == "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            );
            assert!(log.iter().all(|query| !query.starts_with("INSERT")
                && !query.starts_with("UPDATE")
                && !query.starts_with("DELETE")));
        }
    }
}

#[test]
fn postgres_named_apply_refuses_unmeasured_or_managed_requests_before_connecting() {
    for (platform, option) in [
        ("8.3.27.2214", "--user=example"),
        (
            "8.3.27.2214",
            "--cluster-id=00000000-0000-0000-0000-000000000001",
        ),
        (
            "8.3.27.2214",
            "--infobase-id=00000000-0000-0000-0000-000000000001",
        ),
        ("8.3.27.2214", "--rac=unused"),
        ("8.3.27.2214", "--sqlcmd=unused"),
        ("8.3.27.2214", "--db-path=unused"),
        ("8.3.27.2214", "--ras-endpoint=unused"),
        ("8.3.27.2214", "--dynamic=force"),
        ("8.3.27.2214", "--session-terminate=force"),
        ("8.3.27.2214", "--exclusivity=assumed"),
        ("8.5.1.1150", "--dynamic=disable"),
    ] {
        let scratch = crate::test_scratch::TestScratch::new("pg-ordinary-apply-direct-only");
        let settings = scratch.join("settings.json");
        std::fs::write(&settings, "{}").unwrap();
        let (code, log) = with_pg_wire_wait(
            named_export_fixture(80327, Fault::None),
            std::time::Duration::from_secs(60),
            |target| {
                let args = [
                    "config".into(),
                    "apply".into(),
                    "--extension=E".into(),
                    "--dbms=PostgreSQL".into(),
                    format!("--db-server={}:{}", target.host, target.port),
                    "--db-name=synthetic_cfe".into(),
                    format!("--platform={platform}"),
                    format!("--settings={}", settings.display()),
                    option.to_owned(),
                ];
                crate::dropin::run_infobase(
                    &args
                        .into_iter()
                        .map(std::ffi::OsString::from)
                        .collect::<Vec<_>>(),
                )
            },
        );
        assert_ne!(code, 0, "accepted {platform} {option}");
        assert!(log.is_empty(), "opened database for {platform} {option}");
    }
}

#[test]
fn postgres_apply_refuses_unsupported_session_message_and_backup_before_connecting() {
    for named in [true, false] {
        for (option, diagnostic) in [
            (
                "--session-terminate-message=x",
                "завершение чужих сеансов не поддерживается",
            ),
            ("--recovery-backup=file", "PostgreSQL --recovery-backup"),
        ] {
            let scratch = crate::test_scratch::TestScratch::new("pg-ordinary-apply-options");
            let settings = scratch.join("settings.json");
            let report = scratch.join("report.json");
            std::fs::write(&settings, "{}").unwrap();
            let (code, log) = with_pg_wire_wait(
                named_export_fixture(80327, Fault::None),
                std::time::Duration::from_secs(60),
                |target| {
                    let mut args = vec![
                        "config".into(),
                        "apply".into(),
                        "--dbms=PostgreSQL".into(),
                        format!("--db-server={}:{}", target.host, target.port),
                        "--db-name=synthetic_cfe".into(),
                        "--platform=8.3.27.2214".into(),
                        format!("--settings={}", settings.display()),
                        format!("--report={}", report.display()),
                        "--session-terminate=disable".into(),
                        option.to_owned(),
                    ];
                    if named {
                        args.push("--extension=E".into());
                    }
                    crate::dropin::run_infobase(
                        &args
                            .into_iter()
                            .map(std::ffi::OsString::from)
                            .collect::<Vec<_>>(),
                    )
                },
            );
            assert_ne!(code, 0, "accepted named={named} {option}");
            assert!(log.is_empty(), "opened database for named={named} {option}");
            let value: serde_json::Value =
                serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
            assert_eq!(value["ok"], false);
            assert!(value["error"].as_str().unwrap().contains(diagnostic));
        }
    }
}

#[test]
fn postgres_named_apply_refuses_rebound_storage_backend() {
    use crate::dropin::{
        extension_bundle_import::activation,
        parse::{Invocation, parse_infobase},
    };
    let scratch = crate::test_scratch::TestScratch::new("pg-ordinary-apply-backend-binding");
    let settings = scratch.join("settings.json");
    let report = scratch.join("report.json");
    std::fs::write(&settings, "{}").unwrap();
    let (code, log) = with_pg_wire(named_export_fixture(80327, Fault::None), |target| {
        let args = [
            "config".into(),
            "apply".into(),
            "--extension=E".into(),
            "--dbms=MSSQLServer".into(),
            format!("--db-server={}:{}", target.host, target.port),
            "--db-name=synthetic_cfe".into(),
            "--platform=8.3.27.2214".into(),
            format!("--settings={}", settings.display()),
            format!("--report={}", report.display()),
        ];
        let Invocation::Apply(request) = parse_infobase(
            &args
                .into_iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>(),
        )
        .unwrap() else {
            panic!("expected apply request")
        };
        activation::run_cli(&request, true)
    });
    assert_ne!(code, 0);
    assert!(log.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("resolved another storage backend")
    );
}

#[test]
fn first_install_inventory_uses_held_read_only_sql_evidence_on_both_profiles() {
    use super::super::super::extension_first_install::{mssql_registry, postgres_registry};
    let _engine = ibcmd_cancel::engine();
    for (format, version) in [(80327, Version::V2_20), (80501, Version::V2_21)] {
        for (empty, fault) in [
            (true, Fault::None),
            (false, Fault::None),
            (true, Fault::Prepared),
            (false, Fault::Truncated),
            (false, Fault::ChangedOid),
            (false, Fault::Commit),
        ] {
            let mut pg = named_export_fixture(format, fault);
            if empty {
                pg.blob.clear();
                pg.packed.clear();
            }
            let (result, log) = with_pg_wire(pg, |target| postgres_registry(target, version));
            if fault == Fault::None {
                assert_eq!(result.unwrap().len(), usize::from(!empty));
                assert_eq!(log.last().unwrap(), "COMMIT");
            } else {
                assert!(result.is_err());
                if fault != Fault::Commit {
                    assert_eq!(log.last().unwrap(), "ROLLBACK");
                }
            }
            assert!(
                log.iter()
                    .any(|query| query == "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            );
            assert!(!log.iter().any(|query| query.starts_with("INSERT")
                || query.starts_with("UPDATE")
                || query.starts_with("DELETE")));
            if matches!(fault, Fault::ChangedOid | Fault::Commit) {
                continue;
            }
            let mut ms = named_export_fixture(format, fault);
            if empty {
                ms.blob.clear();
                ms.packed.clear();
            }
            let counts = BTreeMap::from([
                ("Config", (ms.base.len() * 2) as u64),
                ("ConfigSave", 0),
                ("ConfigCAS", (ms.packed.len() * 2) as u64),
                ("ConfigCASSave", u64::from(fault == Fault::Prepared)),
                ("Params", 0),
                ("DBSchema", 1),
                ("SchemaStorage", 1),
                ("_ExtensionsInfo", u64::from(!empty)),
                ("_ExtensionsInfoNGS", 0),
                ("_ExtensionsRestruct", 0),
                ("_ExtensionsRestructNGS", 0),
                ("_YearOffset", 1),
            ]);
            let sql = SqlExec::with_client(
                SqlTarget {
                    server: "synthetic".into(),
                    database: Some("fixture".into()),
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(ms),
            );
            let result = mssql_registry(&sql, &counts, version);
            if fault == Fault::None {
                assert_eq!(result.unwrap().len(), usize::from(!empty));
            } else {
                assert!(result.is_err());
            }
        }
    }
}

fn named_export_fixture_with(
    format: u32,
    fault: Fault,
    modify: impl FnOnce(&str, &mut BTreeMap<String, Vec<u8>>),
) -> Fixture {
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/test_extension/input.cfe");
    let file = std::fs::File::open(path).unwrap();
    let archive = ibcmd_cf::archive::decode_packed_archive(
        file,
        ResourceLimits::default(),
        StorageProfileId::parse("storage:fixture-cfe").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    let mut logical = entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect::<BTreeMap<_, _>>();
    let manifest =
        super::super::CasManifest::decode_source(&logical.remove("configinfo").unwrap()).unwrap();
    let identity = ConfigInfoIdentity {
        storage_format: format,
        configuration_id: manifest.identity().configuration_id,
        descriptor: manifest.identity().descriptor.clone(),
        features: manifest.identity().features.clone(),
    };
    modify(&identity.configuration_id.to_string(), &mut logical);
    let rows = logical
        .iter()
        .map(|(name, bytes)| ExtensionStageRow::new(name, bytes.clone()))
        .collect::<Vec<_>>();
    let packed_root = crate::module_blob::deflate_raw(
        &generate_container_configinfo_manifest(&identity, &rows).unwrap(),
    )
    .unwrap();
    let root = CasHash::for_packed_bytes(&packed_root);
    let mut packed = BTreeMap::from([(root, packed_root)]);
    for bytes in logical.into_values() {
        packed.insert(CasHash::for_packed_bytes(&bytes), bytes);
    }
    let mut blob = display_fixture(false, "");
    blob[Registry::MAGIC.len()..Registry::PREFIX_BYTES].copy_from_slice(root.as_bytes());
    let mut base = named_export_base(format);
    if fault == Fault::BaseGraph {
        base.insert(
            "root".into(),
            crate::module_blob::deflate_raw(b"incomplete base root").unwrap(),
        );
    }
    Fixture {
        packed,
        blob,
        peer: None,
        base,
        prepared: BTreeMap::new(),
        fault,
    }
}

fn exact_source_tree(root: &std::path::Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            (
                entry.path().strip_prefix(root).unwrap().to_owned(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn postgres_complete_bundle_keeps_one_snapshot_and_never_publishes_a_prefix() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    for (format, expected) in [
        (80327, "external/test_extension/expected"),
        (80501, "external/v85_extension/test_extension"),
    ] {
        let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(expected);
        for fault in [
            Fault::None,
            Fault::MissingPeer,
            Fault::Commit,
            Fault::BaseTag,
            Fault::Prepared,
        ] {
            let scratch = crate::test_scratch::TestScratch::new("postgres-extension-bundle");
            let output = scratch.join("nested/bundle");
            let fixture = named_export_fixture(format, fault).with_peer();
            let (result, queries) = with_pg_wire(fixture, |target| {
                super::super::export_all_pg(target, &output, None)
            });
            assert_eq!(queries.iter().filter(|q| q.starts_with("BEGIN")).count(), 1);
            assert_eq!(
                queries
                    .iter()
                    .filter(|q| q.starts_with("LOCK TABLE"))
                    .count(),
                1
            );
            if fault == Fault::None {
                let report = result.unwrap();
                assert_eq!(
                    report
                        .extensions
                        .iter()
                        .map(|entry| entry.name.as_str())
                        .collect::<Vec<_>>(),
                    ["E", "F"]
                );
                for name in ["E", "F"] {
                    assert_eq!(
                        exact_source_tree(&output.join(name)),
                        exact_source_tree(&expected)
                    );
                }
                assert_eq!(queries.last().unwrap(), "COMMIT");
                assert_eq!(
                    queries
                        .iter()
                        .filter(|q| q.contains("FROM ONLY public.config WHERE position("))
                        .count(),
                    1
                );
            } else {
                assert!(result.is_err(), "{fault:?}");
                assert!(!output.parent().unwrap().exists());
                assert_eq!(
                    queries.last().unwrap(),
                    if fault == Fault::Commit {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    }
                );
            }
        }
    }
}

#[test]
fn mssql_complete_bundle_uses_exact_held_base_and_refuses_late_failure() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    for (format, expected) in [
        (80327, "external/test_extension/expected"),
        (80501, "external/v85_extension/test_extension"),
    ] {
        let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(expected);
        for fault in [
            Fault::None,
            Fault::MissingPeer,
            Fault::BaseHeader,
            Fault::BasePayload,
            Fault::Commit,
            Fault::Prepared,
        ] {
            let fixture = named_export_fixture(format, fault).with_peer();
            let counts = BTreeMap::from([
                ("Config", (fixture.base.len() * 2) as u64),
                ("ConfigSave", 0),
                ("ConfigCAS", (fixture.packed.len() * 2) as u64),
                ("ConfigCASSave", u64::from(fault == Fault::Prepared)),
                ("Params", 0),
                ("DBSchema", 1),
                ("SchemaStorage", 1),
                ("_ExtensionsInfo", 2),
                ("_ExtensionsInfoNGS", 0),
                ("_ExtensionsRestruct", 0),
                ("_ExtensionsRestructNGS", 0),
            ]);
            let sql = SqlExec::with_client(
                SqlTarget {
                    server: "synthetic".into(),
                    database: Some("fixture".into()),
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(fixture),
            );
            let scratch = crate::test_scratch::TestScratch::new("mssql-extension-bundle");
            let output = scratch.join("nested/bundle");
            let result = crate::dropin::extension_bundle::write_bundle(&output, |writer| {
                read_mssql_bundle(&sql, &counts, None, writer)?;
                // The real dedicated owner confirms rollback before its
                // callback returns. Model the owner's late refusal here.
                ensure!(fault != Fault::Commit, "held read rollback receipt refused");
                Ok(())
            });
            if fault == Fault::None {
                assert_eq!(result.unwrap().extensions.len(), 2);
                for name in ["E", "F"] {
                    assert_eq!(
                        exact_source_tree(&output.join(name)),
                        exact_source_tree(&expected)
                    );
                }
            } else {
                assert!(result.is_err(), "{fault:?}");
                assert!(!output.parent().unwrap().exists());
            }
        }
    }
}

// Independent small main configuration, with the public saved extension's
// adopted language bound to an actual main descriptor rather than inferred
// from the extension's own XML. No installed platform is used.
fn named_export_base(format: u32) -> BTreeMap<String, Vec<u8>> {
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_restructure::service_cache::configuration_rows as service;
    let (fixture, dialect, old_id) = if format == 80327 {
        (
            "empty-xml-8.3.27",
            "2.20",
            "a6538854-b6da-4e1b-b3f1-15d24cfa84f2",
        )
    } else {
        (
            "empty-xml-8.5.1",
            "2.21",
            "b462cb69-0b01-489d-b065-16344f4ee704",
        )
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/file-infobase")
        .join(fixture);
    let configuration = std::fs::read(dir.join("Configuration.xml")).unwrap();
    let lang_path = dir.join("Languages/Русский.xml");
    let language = std::fs::read_to_string(&lang_path)
        .unwrap()
        .replace(old_id, "00000000-0000-0000-0000-000000000001");
    let files = vec![
        (
            dir.join("Configuration.xml"),
            std::sync::Arc::new(configuration.clone()),
        ),
        (lang_path, std::sync::Arc::new(language.into_bytes())),
    ];
    let context = DescriptorContext::with_files(&dir, dialect, &files).unwrap();
    let facts = root::configuration_facts(&configuration).unwrap();
    let pack = |plain: &[u8]| crate::module_blob::deflate_raw(plain).unwrap();
    let mut rows = BTreeMap::from([
        (service::ROOT.into(), pack(&root::root_row(&facts))),
        (
            service::VERSION.into(),
            pack(&root::version_row(&facts).unwrap()),
        ),
    ]);
    for entry in context.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        rows.insert(
            entry.uuid.clone(),
            pack(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()),
        );
    }
    let names = rows.keys().cloned().collect::<Vec<_>>();
    let mut generation = 0x1000u128;
    rows.insert(
        service::VERSIONS.into(),
        pack(&root::versions_row(&names, || {
            generation += 1;
            uuid::Uuid::from_u128(generation).to_string()
        })),
    );
    rows
}

fn named_export_args(
    target: &PgTarget,
    output: &std::path::Path,
    version: Option<Version>,
) -> crate::cli::InfobaseConfigExportArgs {
    crate::cli::InfobaseConfigExportArgs {
        chart_series_names: crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored,
        db_path: None,
        settings: None,
        native_config: None,
        format: None,
        platform: None,
        source_version: version,
        dbms: Some("PostgreSQL".into()),
        db_server: Some(format!("{}:{}", target.host, target.port)),
        db_name: Some("synthetic_cfe".into()),
        db_user: None,
        db_pwd: None,
        db_pwd_env: "IBCMD_RS_TEST_NO_SUCH_PSW".into(),
        user: None,
        password: None,
        password_env: "IBCMD_USER_PSW".into(),
        sqlcmd: None,
        trust_server_certificate: false,
        extension: Some("E".into()),
        overwrite: false,
        count_files: true,
        output_dir: output.to_owned(),
        base: None,
        sync: false,
    }
}

fn add_root_child(
    logical: &mut BTreeMap<String, Vec<u8>>,
    root: &str,
    collection: &str,
    uuid: &str,
) {
    let packed = logical.get_mut(root).unwrap();
    let plain = String::from_utf8(crate::module_blob::inflate_raw(packed).unwrap()).unwrap();
    let empty = format!("{{{collection},0}}");
    assert_eq!(plain.matches(&empty).count(), 1);
    let with_child = format!("{{{collection},1,{uuid}}}");
    *packed =
        crate::module_blob::deflate_raw(plain.replace(&empty, &with_child).as_bytes()).unwrap();
}

#[test]
fn postgres_named_extension_exports_complete_multifile_picture() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    const PICTURE: &str = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let pack = |plain: &[u8]| crate::module_blob::deflate_raw(plain).unwrap();
    for (format, version) in [(80327, Version::V2_20), (80501, Version::V2_21)] {
        // Existing clean-room CFE root, the ordinary CommonPicture descriptor
        // and measured two-output body form used by the dump regression.
        let fixture = named_export_fixture_with(format, Fault::None, |root, logical| {
            add_root_child(
                logical,
                root,
                "7dcd43d9-aca5-4926-b549-1842e6a4e8cf",
                PICTURE,
            );
            let metadata = format!(
                "{{1,\r\n{{4,\r\n{{3,\r\n{{1,0,{PICTURE}}},\"Logo\",{{1,\"en\",\"Logo\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0}},0}}"
            );
            logical.insert(PICTURE.into(), pack(metadata.as_bytes()));
            logical.insert(
                format!("{PICTURE}.0"),
                pack(b"{1,{1,0,10,7},{{#base64:iVBORw0KGgo=}}}"),
            );
        });
        let scratch = crate::test_scratch::TestScratch::new("pg-named-multifile-picture");
        let output = scratch.join("nested/out");
        let (result, calls) = with_pg_wire(fixture, |target| {
            let settings = scratch.join("settings.json");
            std::fs::write(&settings, "{}").unwrap();
            let mut args = named_export_args(target, &output, Some(version));
            args.settings = Some(settings);
            crate::infobase::export_config(&args)
        });
        let report = result.unwrap();
        assert_eq!(report.source_version, version.as_str());
        assert_eq!(calls.last().unwrap(), "COMMIT");
        assert_eq!(calls.iter().filter(|q| q.starts_with("BEGIN")).count(), 1);
        let paths = walkdir::WalkDir::new(&output)
            .into_iter()
            .map(Result::unwrap)
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| entry.path().strip_prefix(&output).unwrap().to_owned())
            .collect::<BTreeSet<_>>();
        assert_eq!(paths.len(), 8);
        for path in [
            "CommonPictures/Logo.xml",
            "CommonPictures/Logo/Ext/Picture.xml",
            "CommonPictures/Logo/Ext/Picture/Picture.png",
            "Configuration.xml",
            "ConfigDumpInfo.xml",
        ] {
            assert!(paths.contains(std::path::Path::new(path)), "{path}");
        }
        assert_eq!(
            std::fs::read(output.join("CommonPictures/Logo/Ext/Picture/Picture.png")).unwrap(),
            b"\x89PNG\r\n\x1a\n"
        );
        let xml =
            std::fs::read_to_string(output.join("CommonPictures/Logo/Ext/Picture.xml")).unwrap();
        assert!(xml.contains("<xr:LoadTransparent>true</xr:LoadTransparent>"));
        assert!(xml.contains(r#"<xr:TransparentPixel x="10" y="7"/>"#));
    }
}

#[test]
fn postgres_named_extension_refuses_withheld_form_asset() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    const CATALOG: &str = "a4d6ccbb-a666-4217-ad1a-174221faba2b";
    const FORM: &str = "c099c30b-8a08-45b0-be7d-9594366e78a5";
    let pack = |plain: &[u8]| crate::module_blob::deflate_raw(plain).unwrap();
    for (format, version) in [(80327, Version::V2_20), (80501, Version::V2_21)] {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
        use std::{path::PathBuf, sync::Arc};
        let owner_root = PathBuf::from(format!("clean-room-opaque-owner-{format}"));
        let owner_path = owner_root.join("Catalogs/CorpusList.xml");
        let form_path = owner_root.join("Catalogs/CorpusList/Forms/ListForm.xml");
        // Use the independently retained clean-room, complete Catalog owner
        // rather than the abbreviated owner from the old form-body unit test.
        let seed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/seed",
        );
        let xml = |name: &str| {
            Arc::new(
                std::fs::read_to_string(seed.join(name))
                    .unwrap()
                    .replace(
                        "version=\"2.20\"",
                        &format!("version=\"{}\"", version.as_str()),
                    )
                    .into_bytes(),
            )
        };
        let owner = xml("Catalogs/CorpusList.xml");
        let form_xml = xml("Catalogs/CorpusList/Forms/ListForm.xml");
        let context = DescriptorContext::with_files(
            &owner_root,
            version.as_str(),
            &[
                (owner_path.clone(), owner.clone()),
                (form_path.clone(), form_xml.clone()),
            ],
        )
        .unwrap();
        let metadata = compile_descriptor("Catalog", &owner_path, &owner, &context).unwrap();
        let form_metadata = compile_descriptor("Form", &form_path, &form_xml, &context).unwrap();
        let fixture = named_export_fixture_with(format, Fault::None, |root, logical| {
            add_root_child(
                logical,
                root,
                "cf4abea6-37b2-11d4-940f-008048da11f9",
                CATALOG,
            );
            let opaque_radio = r#"{37,{38,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"OpaqueRadio",1,0,{1,0},{1,0},{0},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{8,{9,2}}}"#;
            let body = format!(
                "{{4,{{50,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{opaque_radio}}},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{0}}}}"
            );
            logical.insert(CATALOG.into(), pack(&metadata));
            logical.insert(FORM.into(), pack(&form_metadata));
            logical.insert(format!("{FORM}.0"), pack(body.as_bytes()));
        });
        let scratch = crate::test_scratch::TestScratch::new("pg-named-withheld-form");
        let output = scratch.join("nested/out");
        let (result, _) = with_pg_wire(fixture, |target| {
            let settings = scratch.join("settings.json");
            std::fs::write(&settings, "{}").unwrap();
            let mut args = named_export_args(target, &output, Some(version));
            args.settings = Some(settings);
            crate::infobase::export_config(&args)
        });
        let error = format!("{:#}", result.unwrap_err());
        assert!(
            error.contains("source asset extraction is partial: 1 opaque properties")
                && error.contains("Form.xml"),
            "{error}"
        );
        assert!(!output.exists());
    }
}

#[test]
fn postgres_named_extension_exports_complete_saved_cfe_tree() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    for (format, version, expected) in [
        (80327, Version::V2_20, "external/test_extension/expected"),
        (
            80501,
            Version::V2_21,
            "external/v85_extension/test_extension",
        ),
    ] {
        let tree = |root: &std::path::Path| {
            walkdir::WalkDir::new(root)
                .into_iter()
                .map(|entry| entry.unwrap())
                .filter(|entry| entry.file_type().is_file())
                .map(|entry| {
                    (
                        entry.path().strip_prefix(root).unwrap().to_owned(),
                        std::fs::read(entry.path()).unwrap(),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(expected);
        for infer in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-xml-export");
            let output = scratch.join("nested/out");
            if infer {
                std::fs::create_dir_all(&output).unwrap();
            }
            let settings = scratch.join("settings.json");
            std::fs::write(&settings, "{}").unwrap();
            let fixture = named_export_fixture(format, Fault::None);
            let (result, calls) = with_pg_wire(fixture, |target| {
                let mut args = named_export_args(target, &output, (!infer).then_some(version));
                args.settings = Some(settings);
                crate::infobase::export_config(&args)
            });
            let report = result.unwrap();
            assert_eq!(report.backend, "postgres-extension-direct");
            assert_eq!(report.source_version, version.as_str());
            assert_eq!(calls.last().unwrap(), "COMMIT");
            assert_eq!(
                calls
                    .iter()
                    .filter(|query| query.starts_with("BEGIN"))
                    .count(),
                1
            );
            assert_eq!(
                calls
                    .iter()
                    .filter(|query| query.starts_with("LOCK TABLE"))
                    .count(),
                1
            );
            assert!(
                calls
                    .iter()
                    .any(|query| query.contains("FROM ONLY public.config WHERE position("))
            );
            assert_eq!(tree(&output), tree(&expected));
        }
    }
}

#[test]
fn postgres_named_extension_refuses_incomplete_capture_before_publication() {
    let _export = crate::test_scratch::extension_export_lock();
    let _engine = ibcmd_cancel::engine();
    for format in [80327, 80501] {
        for fault in [
            Fault::Prepared,
            Fault::Truncated,
            Fault::ChangedOid,
            Fault::Commit,
            Fault::BaseHeader,
            Fault::BasePayload,
            Fault::BaseGraph,
            Fault::BaseTag,
        ] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-xml-refusal");
            let output = scratch.join("not-created/out");
            let fixture = named_export_fixture(format, fault);
            let (result, calls) = with_pg_wire(fixture, |target| {
                crate::infobase::export_config(&named_export_args(
                    target,
                    &output,
                    Some(if format == 80327 {
                        Version::V2_20
                    } else {
                        Version::V2_21
                    }),
                ))
            });
            assert!(result.is_err(), "{fault:?}");
            assert!(!output.parent().unwrap().exists());
            assert_eq!(
                calls.last().unwrap(),
                if fault == Fault::Commit {
                    "COMMIT"
                } else {
                    "ROLLBACK"
                }
            );
        }
    }
    let scratch = crate::test_scratch::TestScratch::new("pg-named-xml-no-clobber");
    let output = scratch.join("out");
    std::fs::create_dir(&output).unwrap();
    std::fs::write(output.join("sentinel"), b"remain").unwrap();
    let (result, calls) = with_pg_wire(named_export_fixture(80327, Fault::None), |target| {
        crate::infobase::export_config(&named_export_args(target, &output, Some(Version::V2_20)))
    });
    assert!(
        result
            .unwrap_err()
            .downcast_ref::<crate::infobase::OutputDirectoryNotEmpty>()
            .is_some()
    );
    assert!(calls.is_empty());
    assert_eq!(std::fs::read(output.join("sentinel")).unwrap(), b"remain");
    let output = scratch.join("wrong-dialect");
    let (result, calls) = with_pg_wire(named_export_fixture(80327, Fault::None), |target| {
        crate::infobase::export_config(&named_export_args(target, &output, Some(Version::V2_21)))
    });
    assert!(result.is_err());
    assert_eq!(calls.last().unwrap(), "ROLLBACK");
    assert!(!output.exists());

    let output = scratch.join("missing-extension");
    let (result, calls) = with_pg_wire(named_export_fixture(80327, Fault::None), |target| {
        let mut args = named_export_args(target, &output, Some(Version::V2_20));
        args.extension = Some("missing".into());
        crate::infobase::export_config(&args)
    });
    assert!(
        result
            .unwrap_err()
            .downcast_ref::<crate::file_extension_export::MissingExtension>()
            .is_some()
    );
    assert_eq!(calls.last().unwrap(), "ROLLBACK");
    assert!(!output.exists());

    let output = scratch.join("empty-before-failure");
    std::fs::create_dir(&output).unwrap();
    let identity = crate::source_oracle::file_identity(
        &crate::source_oracle::open_parent_guard(&output).unwrap(),
    )
    .unwrap();
    let (result, calls) = with_pg_wire(named_export_fixture(80327, Fault::Commit), |target| {
        crate::infobase::export_config(&named_export_args(target, &output, Some(Version::V2_20)))
    });
    assert!(result.is_err());
    assert_eq!(calls.last().unwrap(), "COMMIT");
    assert_eq!(
        crate::source_oracle::file_identity(
            &crate::source_oracle::open_parent_guard(&output).unwrap()
        )
        .unwrap(),
        identity
    );
    assert!(std::fs::read_dir(&output).unwrap().next().is_none());
}
