use super::*;
use crate::{
    dropin::parse::Common,
    mssql_extensions::update::RegistryPropertyUpdate,
    sql::{Dbms, SqlClient, SqlCommitReceipt, SqlLogin, SqlRow, SqlTarget, SqlValue},
};
use ibcmd_mssql_extensions::mssql_extension_stage::{
    ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn fixture(profile: u32, epoch: Epoch) -> (RegistryRows, BTreeMap<String, Vec<u8>>) {
    let configuration = uuid::Uuid::from_u128(902);
    let content = crate::module_blob::deflate_raw(b"synthetic complete child payload").unwrap();
    let manifest = generate_container_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: profile,
            configuration_id: configuration,
            descriptor: b"opaque fixture descriptor".to_vec(),
            features: Vec::new(),
        },
        &[ExtensionStageRow::new(
            configuration.to_string(),
            content.clone(),
        )],
    )
    .unwrap();
    let packed = crate::module_blob::deflate_raw(&manifest).unwrap();
    let root = CasHash::for_packed_bytes(&packed);
    let cas = [packed, content]
        .into_iter()
        .map(|bytes| (CasHash::for_packed_bytes(&bytes).to_hex(), bytes))
        .collect();
    let mut blob = L::MAGIC.to_vec();
    blob.extend(root.as_bytes());
    blob.extend(L::UNSAFE_ENABLED_HEADER);
    blob.extend(1u64.to_be_bytes());
    blob.extend([
        L::BOOL_TRUE,
        L::EMPTY_STRING_MARKER,
        L::UTF8_MARKER,
        1,
        b'x',
        L::EMPTY_STRING_MARKER,
        L::BOOL_TRUE,
        L::BOOL_TRUE,
        0x20,
    ]);
    let rows = [([1; 16], "E", 1), ([2; 16], "Other", 2)]
        .into_iter()
        .map(|(id, name, order)| {
            (
                id,
                RegistryRow {
                    id,
                    name: name.into(),
                    order,
                    purpose: 0,
                    scope: 1,
                    distributed: false,
                    blob: blob.clone(),
                    master: L::EMPTY_FILE_MASTER_NODE.into(),
                    update_time: "2026-01-02T03:04:05".into(),
                    epoch,
                },
            )
        })
        .collect();
    (rows, cas)
}
fn request() -> ExtensionUpdateRequest {
    ExtensionUpdateRequest {
        common: Common::default(),
        name: "E".into(),
        properties: RegistryPropertyUpdate {
            active: Some(false),
            safe_mode: Some(false),
            security_profile_name: Some("ТестПрофиль".into()),
            used_in_distributed_infobase: Some(true),
            ..Default::default()
        },
        scope: None,
    }
}
fn repeat() -> ExtensionUpdateRequest {
    ExtensionUpdateRequest {
        properties: RegistryPropertyUpdate {
            active: Some(true),
            ..Default::default()
        },
        ..request()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Pending,
    Layout,
    RelationDrift,
    Trigger,
    CorruptCas,
    ShortUpdate,
    PostimageDrift,
    CommitReceipt,
    LostTransaction,
}
fn sr(values: Vec<SqlValue>) -> SqlRow {
    SqlRow {
        result_set: 0,
        values,
    }
}
fn text(s: impl Into<String>) -> SqlValue {
    SqlValue::Text(s.into())
}
fn bin(s: impl AsRef<[u8]>) -> SqlValue {
    SqlValue::Binary(s.as_ref().to_vec())
}
fn profile(format: u32) -> Option<Version> {
    Some(if format == 80327 {
        Version::V2_20
    } else {
        Version::V2_21
    })
}
const MS_STORAGE: &[&str] = &[
    "Config",
    "ConfigSave",
    "ConfigCAS",
    "ConfigCASSave",
    "Params",
];
const PG_STORAGE: &[&str] = &[
    "config",
    "configsave",
    "configcas",
    "configcassave",
    "params",
];

struct MockMs {
    rows: RegistryRows,
    cas: BTreeMap<String, Vec<u8>>,
    fault: Fault,
    catalog_reads: usize,
    updated: bool,
    rolled_back: bool,
    committed: bool,
}
impl SqlSession for MockMs {
    fn read_rows(
        &mut self,
        q: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        use SqlValue::Int as I;
        if q.starts_with("DECLARE @ibcmd_trancount") {
            each(sr(vec![I(1), I(1)]))?;
        } else if q.starts_with("SELECT CONVERT(bigint,CASE WHEN DB_ID()") {
            self.catalog_reads += 1;
            let mut row = vec![I(1), I(1)];
            for (i, name) in S::MSSQL_PROPERTY_UPDATE_RELATIONS.iter().enumerate() {
                assert!(q.contains(&format!("t.name=N'{name}'")));
                let id = (i + 1) as i64
                    + if self.fault == Fault::RelationDrift && self.catalog_reads > 1 {
                        100
                    } else {
                        0
                    };
                row.push(I(id));
            }
            row.extend([I(0), I(0)]);
            each(sr(row))?;
        } else if q.contains(" WITH (TABLOCK") {
            let table = S::MSSQL_PROPERTY_UPDATE_RELATIONS
                .iter()
                .find(|name| q.contains(&format!(".dbo.[{name}]")))
                .unwrap();
            assert_eq!(q.contains("TABLOCKX"), *table == "_ExtensionsInfo");
            let count = match *table {
                "_ExtensionsInfo" => self.rows.len() as i64,
                "ConfigCAS" => self.cas.len() as i64,
                "DBSchema" | "SchemaStorage" | "_YearOffset" => 1,
                "ConfigCASSave" if self.fault == Fault::Pending => 1,
                _ => 0,
            };
            each(sr(vec![I(count)]))?;
        } else if q.starts_with("SELECT COUNT_BIG(*) FROM sys.triggers") {
            each(sr(vec![I(i64::from(self.fault == Fault::Trigger))]))?;
        } else if q.starts_with("SELECT COUNT_BIG(*) FROM sys.foreign_keys")
            || q.starts_with("SELECT COUNT_BIG(*) FROM sys.sql_expression_dependencies")
        {
            each(sr(vec![I(0)]))?;
        } else if q.starts_with("SELECT OBJECT_NAME(c.object_id)") {
            let (tables, cols): (&[&str], &[(&str, &str, i64, i64, i64)]) =
                if q.contains("dbo.ConfigCAS") {
                    (MS_STORAGE, S::MSSQL_STORAGE_COLUMNS)
                } else {
                    (
                        &["_ExtensionsInfo", "_ExtensionsInfoNGS"],
                        S::MSSQL_REGISTRY_COLUMNS,
                    )
                };
            for table in tables {
                for (i, (name, kind, width, precision, scale)) in cols.iter().enumerate() {
                    each(sr(vec![
                        text(*table),
                        I((i + 1) as i64),
                        text(*name),
                        text(*kind),
                        I(if self.fault == Fault::Layout {
                            width + 1
                        } else {
                            *width
                        }),
                        I(*precision),
                        I(*scale),
                        I(1),
                    ]))?;
                }
            }
        } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Config ")
            || q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Params ")
        {
            // Empty ordinary name inventories, bound by the locked census.
        } else if q.starts_with("SELECT CONVERT(bigint,SchemaID)") {
            let empty = crate::restructure::storage::EMPTY_GENERATION;
            each(sr(vec![
                I(0),
                I(crate::restructure::storage::STATUS_IDLE),
                bin(empty),
                bin(empty),
                bin(empty),
            ]))?;
        } else if q.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
            each(sr(vec![bin(crate::restructure::storage::EMPTY_GENERATION)]))?;
        } else if q.starts_with("SELECT CONVERT(bigint,Offset)") {
            each(sr(vec![I(2000)]))?;
        } else if q.starts_with("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName))") {
            each(sr(vec![I(self.rows.len() as i64), I(40), I(200), I(68)]))?;
        } else if q.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
            for row in self.rows.values() {
                let Epoch::Ms(epoch) = row.epoch else {
                    unreachable!()
                };
                each(sr(vec![
                    bin(row.id),
                    text(&row.name),
                    I(row.order),
                    I(row.purpose),
                    I(row.scope),
                    bin([u8::from(row.distributed)]),
                    bin(&row.blob),
                    text(&row.master),
                    text(&row.update_time),
                    bin(epoch),
                ]))?;
            }
        } else if q.starts_with("SELECT COUNT_BIG(*) FROM dbo.ConfigCAS WHERE LOWER(FileName)") {
            let [SqlParam::Text(name)] = params else {
                panic!("unbound CAS census")
            };
            each(sr(vec![I(i64::from(self.cas.contains_key(*name)))]))?;
        } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo)") {
            let [SqlParam::Text(name)] = params else {
                panic!("unbound CAS read")
            };
            if self.fault != Fault::CorruptCas {
                if let Some(bytes) = self.cas.get(*name) {
                    let len = bytes.len() as i64;
                    each(sr(vec![
                        text(*name),
                        I(0),
                        I(len),
                        I(0),
                        I(len),
                        bin(bytes),
                    ]))?;
                }
            }
        } else if q.starts_with("UPDATE dbo._ExtensionsInfo") {
            assert!(q.contains("WHERE _IDRRef=@P1 AND _Version=@P2"));
            let [
                SqlParam::Binary(id),
                SqlParam::Binary(version),
                SqlParam::Binary(blob),
                SqlParam::U8(distributed),
                SqlParam::Text(date),
            ] = params
            else {
                panic!("unbound registry mutation")
            };
            assert_eq!(*id, &[1; 16]);
            let row = self.rows.get_mut(&[1; 16]).unwrap();
            let Epoch::Ms(epoch) = row.epoch else {
                unreachable!()
            };
            assert_eq!(epoch, *version);
            assert_eq!(*date, "2001-01-01T00:00:00");
            let expected = plan(&request(), &row.blob, epoch, row.distributed)?;
            assert_eq!(expected.zipped_info, *blob);
            assert_eq!(
                *distributed,
                u8::from(expected.used_in_distributed_infobase)
            );
            self.updated = true;
            if self.fault != Fault::ShortUpdate {
                let next = 3u64.to_be_bytes();
                row.blob = blob.to_vec();
                row.distributed = *distributed == 1;
                row.update_time = (*date).into();
                row.epoch = Epoch::Ms(next);
                if self.fault == Fault::PostimageDrift {
                    self.rows.get_mut(&[2; 16]).unwrap().name = "Unexpected".into();
                }
                each(sr(vec![bin(next)]))?;
            }
        } else {
            panic!("unexpected synthetic MSSQL update query: {q}")
        }
        Ok(())
    }
}

struct MockMsClient(Arc<Mutex<MockMs>>);
impl SqlClient for MockMsClient {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        bail!("write not through held precommit")
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        bail!("non-held update")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        bail!("non-held update")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        bail!("unexpected JSON path")
    }
    fn read_rows(
        &self,
        _: &str,
        _: &[SqlParam<'_>],
        _: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        bail!("non-held read")
    }
    fn run_script_with_precommit_guarded(
        &self,
        work: &str,
        _: ScriptVariables,
        check: &mut dyn FnMut() -> Result<()>,
        callback: &mut dyn FnMut(&mut dyn SqlSession) -> Result<()>,
    ) -> Result<SqlCommitReceipt> {
        assert!(
            work.contains("USE [synthetic]")
                && work.contains("BEGIN TRANSACTION")
                && work.contains("LOCK_TIMEOUT 0")
        );
        let mut session = self.0.lock().unwrap();
        let original = session.rows.clone();
        let result = callback(&mut *session).and_then(|_| check());
        if let Err(error) = result {
            session.rows = original;
            session.rolled_back = true;
            return Err(error.context("synthetic owner's rollback"));
        }
        if session.fault == Fault::CommitReceipt {
            session.rows = original;
            return Err(anyhow::anyhow!("synthetic unconfirmed COMMIT receipt"));
        }
        session.committed = true;
        Ok(SqlCommitReceipt {
            session_id: 7,
            database_id: 8,
        })
    }
}

#[test]
fn mssql_guarded_receipt_exact_postimage_and_faults() {
    for format in [80327, 80501] {
        for fault in [
            Fault::None,
            Fault::Pending,
            Fault::Layout,
            Fault::RelationDrift,
            Fault::Trigger,
            Fault::CorruptCas,
            Fault::ShortUpdate,
            Fault::PostimageDrift,
            Fault::CommitReceipt,
        ] {
            let (rows, cas) = fixture(format, Epoch::Ms(2u64.to_be_bytes()));
            let original = rows.clone();
            let session = Arc::new(Mutex::new(MockMs {
                rows,
                cas: cas.clone(),
                fault,
                catalog_reads: 0,
                updated: false,
                rolled_back: false,
                committed: false,
            }));
            let exec = SqlExec::with_client(
                SqlTarget {
                    server: "synthetic".into(),
                    database: Some("synthetic".into()),
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(MockMsClient(session.clone())),
            );
            let result = mssql(&exec, "synthetic", &request(), profile(format));
            let session = session.lock().unwrap();
            assert_eq!(
                result.is_ok(),
                fault == Fault::None,
                "{format}/{fault:?}: {result:?}"
            );
            assert_eq!(
                session.updated,
                matches!(
                    fault,
                    Fault::None | Fault::ShortUpdate | Fault::PostimageDrift | Fault::CommitReceipt
                )
            );
            assert_eq!(session.cas, cas);
            if fault == Fault::None {
                assert!(session.committed);
                assert_eq!(session.rows[&[2; 16]], original[&[2; 16]]);
                assert_eq!(session.rows[&[1; 16]].epoch, Epoch::Ms(3u64.to_be_bytes()));
            } else {
                assert!(!session.committed);
                assert_eq!(session.rows, original);
                assert_eq!(session.rolled_back, fault != Fault::CommitReceipt);
            }
        }
        let (rows, cas) = fixture(format, Epoch::Ms(2u64.to_be_bytes()));
        let before = rows.clone();
        let mut session = MockMs {
            rows,
            cas,
            fault: Fault::None,
            catalog_reads: 0,
            updated: false,
            rolled_back: false,
            committed: false,
        };
        ms_change(&mut session, "synthetic", &repeat(), profile(format)).unwrap();
        assert!(!session.updated);
        assert_eq!(session.rows, before);
    }
}

fn send(stream: &mut TcpStream, tag: u8, body: &[u8]) {
    stream.write_all(&[tag]).unwrap();
    stream
        .write_all(&((body.len() + 4) as u32).to_be_bytes())
        .unwrap();
    stream.write_all(body).unwrap();
}
fn wire_row(stream: &mut TcpStream, values: &[String]) {
    let mut body = (values.len() as u16).to_be_bytes().to_vec();
    for value in values {
        body.extend_from_slice(&(value.len() as u32).to_be_bytes());
        body.extend_from_slice(value.as_bytes());
    }
    send(stream, b'D', &body);
}
fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}
fn mock_pg(listener: TcpListener, format: u32, fault: Fault) -> (Vec<String>, RegistryRows) {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => panic!("synthetic PG listener: {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut start = [0; 4];
    stream.read_exact(&mut start).unwrap();
    let mut startup = vec![0; u32::from_be_bytes(start) as usize - 4];
    stream.read_exact(&mut startup).unwrap();
    send(&mut stream, b'R', &0u32.to_be_bytes());
    send(&mut stream, b'Z', b"I");
    let (mut rows, cas) = fixture(format, Epoch::Pg(2));
    let original = rows.clone();
    let mut queries = Vec::new();
    let mut held = false;
    let mut catalog = 0;
    loop {
        let mut head = [0; 5];
        match stream.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => panic!("synthetic wire read: {e}"),
        };
        let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize - 4];
        stream.read_exact(&mut body).unwrap();
        if head[0] == b'X' {
            break;
        }
        assert_eq!(head[0], b'Q');
        let q = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
        let mut delivered = Vec::<Vec<String>>::new();
        let mut tag = None::<String>;
        if q.starts_with("SELECT c.relname::pg_catalog.text") {
            catalog += 1;
            for (i, name) in S::POSTGRES_ACTIVE_RELATIONS.iter().enumerate() {
                let oid = (i + 10)
                    + (if fault == Fault::RelationDrift && catalog > 1 {
                        100
                    } else {
                        0
                    });
                delivered.push(vec![name.to_string(), oid.to_string(), "t".into()]);
            }
        } else if q == "BEGIN ISOLATION LEVEL REPEATABLE READ" {
            held = true;
            tag = Some("BEGIN".into());
        } else if q.starts_with("SET LOCAL") {
            assert!(held);
            tag = Some("SET".into());
        } else if q.starts_with("LOCK TABLE") {
            assert!(held && q.contains("ACCESS EXCLUSIVE MODE NOWAIT"));
            for name in S::POSTGRES_ACTIVE_RELATIONS {
                assert!(q.contains(&format!("ONLY public.{name}")));
            }
            tag = Some("LOCK TABLE".into());
        } else if q.starts_with("SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger") {
            delivered.push(strings(&[if fault == Fault::Trigger { "f" } else { "t" }]));
        } else if q.starts_with("SELECT c.relname::text,a.attnum") {
            let (tables, cols): (&[&str], &[(&str, &str, &str, i64)]) = if q.contains("configcas") {
                (PG_STORAGE, S::POSTGRES_STORAGE_COLUMNS)
            } else {
                (
                    &["_extensionsinfo", "_extensionsinfongs"],
                    S::POSTGRES_REGISTRY_COLUMNS,
                )
            };
            for table in tables {
                for (i, (name, ns, kind, width)) in cols.iter().enumerate() {
                    delivered.push(vec![
                        table.to_string(),
                        (i + 1).to_string(),
                        name.to_string(),
                        ns.to_string(),
                        kind.to_string(),
                        (if fault == Fault::Layout {
                            width + 1
                        } else {
                            *width
                        })
                        .to_string(),
                        "1".into(),
                    ]);
                }
            }
        } else if q.starts_with("SELECT count(*) FROM ONLY public.configcas WHERE lower") {
            let name = q.split("='").nth(1).unwrap().split('\'').next().unwrap();
            delivered.push(vec![usize::from(cas.contains_key(name)).to_string()]);
        } else if q.starts_with("SELECT count(*) FROM ONLY public.") {
            delivered.push(strings(&[
                if fault == Fault::Pending && q.contains("configcassave") {
                    "1"
                } else {
                    "0"
                },
            ]));
        } else if q == "SELECT filename::text FROM ONLY public.config"
            || q == "SELECT filename::text FROM ONLY public.params"
        {
            // Empty ordinary name inventory.
        } else if q.starts_with("SELECT encode(serializeddata,'hex')") {
            delivered.push(vec![hex(crate::restructure::storage::EMPTY_GENERATION)]);
        } else if q.starts_with("SELECT schemaid::bigint") {
            let empty = hex(crate::restructure::storage::EMPTY_GENERATION);
            delivered.push(vec![
                "0".into(),
                crate::restructure::storage::STATUS_IDLE.to_string(),
                empty.clone(),
                empty.clone(),
                empty,
            ]);
        } else if q.starts_with("SELECT count(*),coalesce(max(octet_length") {
            delivered.push(strings(&["2", "32", "200", "34"]));
        } else if q.starts_with("SELECT encode(_idrref,'hex')") {
            for row in rows.values() {
                let Epoch::Pg(epoch) = row.epoch else {
                    unreachable!()
                };
                delivered.push(vec![
                    hex(&row.id),
                    row.name.clone(),
                    row.order.to_string(),
                    row.purpose.to_string(),
                    row.scope.to_string(),
                    if row.distributed {
                        "t".into()
                    } else {
                        "f".into()
                    },
                    hex(&row.blob),
                    row.master.clone(),
                    row.update_time.clone(),
                    epoch.to_string(),
                ]);
            }
        } else if q.starts_with("SELECT filename::text,partno::bigint") {
            let name = q.split("='").nth(1).unwrap().split('\'').next().unwrap();
            if fault != Fault::CorruptCas {
                if let Some(bytes) = cas.get(name) {
                    let n = bytes.len().to_string();
                    delivered.push(vec![
                        name.into(),
                        "0".into(),
                        n.clone(),
                        "0".into(),
                        n,
                        hex(bytes),
                    ]);
                }
            }
        } else if q.starts_with("UPDATE ONLY public._extensionsinfo") {
            assert!(held);
            let selected = rows.get_mut(&[1; 16]).unwrap();
            let expected = plan(&request(), &selected.blob, 2u64.to_be_bytes(), false).unwrap();
            assert!(q.contains(&format!("decode('{}','hex')", hex(&expected.zipped_info))));
            assert!(q.contains(&format!(
                "WHERE _idrref=decode('{}','hex') AND _version=2",
                hex(&[1; 16])
            )));
            assert!(q.contains("_version=3"));
            if fault == Fault::ShortUpdate {
                tag = Some("UPDATE 0".into());
            } else {
                tag = Some("UPDATE 1".into());
                selected.blob = expected.zipped_info;
                selected.distributed = true;
                selected.update_time = "0001-01-01 00:00:00".into();
                selected.epoch = Epoch::Pg(3);
                if fault == Fault::PostimageDrift {
                    rows.get_mut(&[2; 16]).unwrap().name = "Unexpected".into();
                }
                if fault == Fault::LostTransaction {
                    held = false;
                    rows = original.clone();
                }
            }
        } else if q == "ROLLBACK" {
            assert!(held);
            held = false;
            rows = original.clone();
            tag = Some("ROLLBACK".into());
        } else if q == "COMMIT" {
            assert!(held);
            held = false;
            if fault == Fault::CommitReceipt {
                rows = original.clone();
                tag = Some("ROLLBACK".into());
            } else {
                tag = Some("COMMIT".into());
            }
        } else {
            panic!("unexpected synthetic PostgreSQL update query: {q}")
        }
        for data in &delivered {
            wire_row(&mut stream, data);
        }
        let completion = tag.unwrap_or_else(|| format!("SELECT {}", delivered.len()));
        send(&mut stream, b'C', format!("{completion}\0").as_bytes());
        send(&mut stream, b'Z', if held { b"T" } else { b"I" });
        queries.push(q);
    }
    (queries, rows)
}

#[test]
fn postgres_wire_exact_commit_and_rollback_receipts_on_both_profiles() {
    for format in [80327, 80501] {
        for fault in [
            Fault::None,
            Fault::Pending,
            Fault::Layout,
            Fault::RelationDrift,
            Fault::Trigger,
            Fault::CorruptCas,
            Fault::ShortUpdate,
            Fault::PostimageDrift,
            Fault::CommitReceipt,
            Fault::LostTransaction,
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let worker = thread::spawn(move || mock_pg(listener, format, fault));
            let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
            let result = postgres(&target, &request(), profile(format));
            let (queries, rows) = worker.join().unwrap();
            assert_eq!(
                result.is_ok(),
                fault == Fault::None,
                "{format}/{fault:?}: {result:?}"
            );
            assert!(queries[0].starts_with("SELECT c.relname::pg_catalog.text"));
            let lock = queries
                .iter()
                .position(|q| q.starts_with("LOCK TABLE"))
                .unwrap();
            let data = queries
                .iter()
                .position(|q| q.starts_with("SELECT count(*),coalesce(max(octet_length"));
            assert!(data.is_none_or(|data| lock < data));
            let (original, _) = fixture(format, Epoch::Pg(2));
            if fault == Fault::None {
                assert_eq!(queries.last().unwrap(), "COMMIT");
                assert_eq!(rows[&[2; 16]], original[&[2; 16]]);
                assert_eq!(rows[&[1; 16]].epoch, Epoch::Pg(3));
            } else {
                if fault == Fault::LostTransaction {
                    assert!(queries.last().unwrap().starts_with("UPDATE ONLY"));
                    assert!(format!("{:#}", result.unwrap_err()).contains("outcome unknown"));
                    assert_eq!(rows, original);
                    continue;
                }
                assert_eq!(
                    queries.last().unwrap(),
                    if fault == Fault::CommitReceipt {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    }
                );
                assert_eq!(rows, original);
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let worker = thread::spawn(move || mock_pg(listener, format, Fault::None));
        let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
        postgres(&target, &repeat(), profile(format)).unwrap();
        let (queries, rows) = worker.join().unwrap();
        assert!(!queries.iter().any(|q| q.starts_with("UPDATE")));
        assert_eq!(queries.last().unwrap(), "COMMIT");
        assert_eq!(rows, fixture(format, Epoch::Pg(2)).0);
    }
}
