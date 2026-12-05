use super::*;
use crate::dropin::parse::Common;
use crate::sql::{SqlRow, SqlValue};
use ibcmd_mssql_extensions::{
    mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    },
    registry::RegistryPropertyUpdate,
};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

fn fixture(profile: u32, epoch: Epoch) -> (RegistryRows, BTreeMap<String, Vec<CasPart>>) {
    let configuration = uuid::Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
    let content = crate::module_blob::deflate_raw(b"synthetic complete child payload").unwrap();
    let manifest = generate_container_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: profile,
            configuration_id: configuration,
            descriptor: b"opaque fixture descriptor".to_vec(),
        },
        &[ExtensionStageRow::new(
            configuration.to_string(),
            content.clone(),
        )],
    )
    .unwrap();
    let packed = crate::module_blob::deflate_raw(&manifest).unwrap();
    let root = CasHash::for_packed_bytes(&packed);
    let mut cas = BTreeMap::new();
    for bytes in [packed, content] {
        let name = CasHash::for_packed_bytes(&bytes).to_hex();
        cas.insert(
            name.clone(),
            vec![CasPart {
                name,
                part: 0,
                size: bytes.len() as u64,
                attributes: 0,
                bytes,
            }],
        );
    }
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
    let rows = [([1; 16], "CoverageProbe", 1), ([2; 16], "OtherProbe", 2)]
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
        name: "CoverageProbe".into(),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Valid,
    Pending,
    Catalog,
    CorruptCas,
    PostimageDrift,
    ShortUpdate,
    StorageCatalog,
    BundleDistinct,
    BundleMixedDialect,
    BundleLateMissing,
    BundleNonlocal,
    BundleEmpty,
    BundleCommitRollback,
    BundleBadBase,
}

fn bundle_fixture(
    profile: u32,
    scenario: Scenario,
) -> (RegistryRows, BTreeMap<String, Vec<CasPart>>) {
    let (mut rows, mut cas) = fixture(profile, Epoch::Pg(2));
    if scenario == Scenario::BundleEmpty {
        rows.clear();
        return (rows, cas);
    }
    if !matches!(
        scenario,
        Scenario::BundleDistinct
            | Scenario::BundleMixedDialect
            | Scenario::BundleLateMissing
            | Scenario::BundleNonlocal
            | Scenario::BundleCommitRollback
    ) {
        return (rows, cas);
    }
    let configuration = uuid::Uuid::parse_str("00000000-0000-4000-8000-000000000002").unwrap();
    let content = crate::module_blob::deflate_raw(b"distinct second bundle child").unwrap();
    let manifest = generate_container_configinfo_manifest(
        &ConfigInfoIdentity {
            storage_format: if scenario == Scenario::BundleMixedDialect {
                if profile == 80327 { 80501 } else { 80327 }
            } else {
                profile
            },
            configuration_id: configuration,
            descriptor: b"other independent fixture descriptor".to_vec(),
        },
        &[ExtensionStageRow::new(
            configuration.to_string(),
            content.clone(),
        )],
    )
    .unwrap();
    let packed = crate::module_blob::deflate_raw(&manifest).unwrap();
    let root = CasHash::for_packed_bytes(&packed);
    for (is_root, bytes) in [(true, packed), (false, content)] {
        if !is_root && scenario == Scenario::BundleLateMissing {
            continue;
        }
        let name = CasHash::for_packed_bytes(&bytes).to_hex();
        let size = bytes.len() as u64;
        // The distinct peer also proves complete physical multipart reads.
        cas.insert(
            name.clone(),
            bytes
                .chunks(bytes.len().div_ceil(2))
                .enumerate()
                .map(|(part, bytes)| CasPart {
                    name: name.clone(),
                    part: part as u32,
                    size,
                    attributes: 0,
                    bytes: bytes.to_vec(),
                })
                .collect(),
        );
    }
    let peer = rows.get_mut(&[2; 16]).unwrap();
    peer.blob[L::MAGIC.len()..L::PREFIX_BYTES].copy_from_slice(root.as_bytes());
    let active = peer.blob.len() - L::TRAILER_BYTES + L::TRAILER_ACTIVE;
    peer.blob[active] = L::BOOL_FALSE;
    peer.purpose = 1;
    peer.distributed = scenario == Scenario::BundleNonlocal;
    assert!(!decode_extension_zipped_info(&peer.blob).unwrap().active);
    (rows, cas)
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
fn binary(s: impl AsRef<[u8]>) -> SqlValue {
    SqlValue::Binary(s.as_ref().to_vec())
}

struct MockMssql {
    rows: RegistryRows,
    cas: BTreeMap<String, Vec<CasPart>>,
    scenario: Scenario,
    updated: bool,
}
impl SqlSession for MockMssql {
    fn read_rows(
        &mut self,
        q: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        use SqlValue::Int as I;
        if q.starts_with("SELECT OBJECT_NAME(c.object_id)") {
            for table in ["_ExtensionsInfo", "_ExtensionsInfoNGS"] {
                for (n, (name, kind, width, precision, scale)) in
                    S::MSSQL_REGISTRY_COLUMNS.iter().enumerate()
                {
                    each(sr(vec![
                        text(table),
                        I((n + 1) as i64),
                        text(*name),
                        text(*kind),
                        I(if self.scenario == Scenario::Catalog {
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
        } else if q.starts_with("SELECT CONVERT(bigint,CASE WHEN NOT EXISTS") {
            each(sr(vec![I(i64::from(self.scenario != Scenario::Pending))]))?;
        } else if q.starts_with("SELECT CONVERT(bigint,SchemaID)") {
            each(sr(vec![
                I(0),
                I(crate::restructure::storage::STATUS_IDLE),
                binary(crate::restructure::storage::EMPTY_GENERATION),
                binary(crate::restructure::storage::EMPTY_GENERATION),
                binary(crate::restructure::storage::EMPTY_GENERATION),
            ]))?;
        } else if q.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
            each(sr(vec![binary(
                crate::restructure::storage::EMPTY_GENERATION,
            )]))?;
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
                    binary(row.id),
                    text(&row.name),
                    I(row.order),
                    I(row.purpose),
                    I(row.scope),
                    binary([u8::from(row.distributed)]),
                    binary(&row.blob),
                    text(&row.master),
                    text(&row.update_time),
                    binary(epoch),
                ]))?;
            }
        } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName)") {
            let [SqlParam::Text(name)] = params else {
                panic!("unbound CAS lookup")
            };
            if self.scenario != Scenario::CorruptCas {
                for row in self.cas.get(*name).into_iter().flatten() {
                    each(sr(vec![
                        text(&row.name),
                        I(i64::from(row.part)),
                        I(row.size as i64),
                        I(i64::from(row.attributes)),
                        binary(&row.bytes),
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
                panic!("unbound registry update")
            };
            let row = self
                .rows
                .get_mut(&<[u8; 16]>::try_from(*id).unwrap())
                .unwrap();
            let Epoch::Ms(epoch) = row.epoch else {
                unreachable!()
            };
            assert_eq!(epoch, *version);
            assert_eq!(*date, "2001-01-01T00:00:00");
            let expected = plan(&request(), &row.blob, epoch, row.distributed)?;
            assert_eq!(expected.zipped_info, *blob);
            assert_eq!(
                u8::from(expected.used_in_distributed_infobase),
                *distributed
            );
            self.updated = true;
            if self.scenario != Scenario::ShortUpdate {
                let next = 3u64.to_be_bytes();
                row.blob = blob.to_vec();
                row.distributed = *distributed == 1;
                row.update_time = (*date).into();
                row.epoch = Epoch::Ms(next);
                if self.scenario == Scenario::PostimageDrift {
                    self.rows.get_mut(&[2; 16]).unwrap().name = "Unexpected".into();
                }
                each(sr(vec![binary(next)]))?;
            }
        } else {
            panic!("unexpected SQL Server extension update query: {q}")
        }
        Ok(())
    }
}

#[test]
fn mssql_precommit_rejects_drift_and_only_accepts_exact_postimage() {
    let work = mssql_work("synthetic_test", true).unwrap();
    for relation in MSSQL_RELATIONS {
        assert!(work.contains(&format!("dbo.[{relation}]")));
    }
    assert!(work.contains("dbo.[_ExtensionsInfo] WITH (TABLOCKX,HOLDLOCK)"));
    assert!(work.contains("sys.security_predicates") && work.contains("sys.triggers"));
    for profile in [80327, 80501] {
        for scenario in [
            Scenario::Valid,
            Scenario::Pending,
            Scenario::Catalog,
            Scenario::CorruptCas,
            Scenario::PostimageDrift,
            Scenario::ShortUpdate,
        ] {
            let (rows, cas) = fixture(profile, Epoch::Ms(2u64.to_be_bytes()));
            let before = rows.clone();
            let mut session = MockMssql {
                rows,
                cas,
                scenario,
                updated: false,
            };
            let result = ms_change(&mut session, &request());
            assert_eq!(
                result.is_ok(),
                scenario == Scenario::Valid,
                "{profile}/{scenario:?}: {result:?}"
            );
            assert_eq!(
                session.updated,
                matches!(
                    scenario,
                    Scenario::Valid | Scenario::PostimageDrift | Scenario::ShortUpdate
                )
            );
            if scenario == Scenario::Valid {
                assert_eq!(session.rows[&[2; 16]], before[&[2; 16]]);
                assert_eq!(session.rows[&[1; 16]].epoch, Epoch::Ms(3u64.to_be_bytes()));
            }
        }
    }
}

// Reuse the measured update mock's settled schema and CAS part reader, but
// the bundle's registry and base reads are a separate, strictly read-only
// contract. Unexpected queries, including any write, fail the mock.
struct MockBundleMssql {
    inner: MockMssql,
    queries: Vec<String>,
}
impl SqlSession for MockBundleMssql {
    fn read_rows(
        &mut self,
        q: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        use SqlValue::Int as I;
        self.queries.push(q.to_owned());
        assert!(
            q.starts_with("SELECT"),
            "unexpected MSSQL bundle mutation: {q}"
        );
        if q.starts_with("SELECT OBJECT_NAME(c.object_id)") && q.contains("'dbo.ConfigCAS'") {
            for table in [
                "Config",
                "ConfigSave",
                "ConfigCAS",
                "ConfigCASSave",
                "Params",
            ] {
                for (n, (name, kind, width, precision, scale)) in
                    S::MSSQL_STORAGE_COLUMNS.iter().enumerate()
                {
                    each(sr(vec![
                        text(table),
                        I((n + 1) as i64),
                        text(*name),
                        text(*kind),
                        I(
                            if self.inner.scenario == Scenario::StorageCatalog
                                && table == "ConfigCAS"
                            {
                                width + 1
                            } else {
                                *width
                            },
                        ),
                        I(*precision),
                        I(*scale),
                        I(1),
                    ]))?;
                }
            }
        } else if q.starts_with("SELECT DISTINCT CONVERT(varbinary(256),FileName)") {
            if self.inner.scenario == Scenario::BundleBadBase {
                each(sr(vec![binary(
                    "root"
                        .encode_utf16()
                        .flat_map(u16::to_le_bytes)
                        .collect::<Vec<_>>(),
                )]))?;
            }
        } else if q.starts_with("SELECT CONVERT(varbinary(256),FileName)") {
            // The bad base advertises a descriptor row but has no matching
            // physical parts. The complete census must not become empty.
            assert_eq!(self.inner.scenario, Scenario::BundleBadBase);
        } else if q.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
            assert!(!q.contains("_UpdateTime") && !q.contains("_Version"));
            for row in self.inner.rows.values() {
                each(sr(vec![
                    binary(row.id),
                    text(&row.name),
                    I(row.order),
                    I(row.purpose),
                    I(row.scope),
                    binary([u8::from(row.distributed)]),
                    binary(&row.blob),
                    text(&row.master),
                ]))?;
            }
        } else if q.starts_with("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName))")
            || q.starts_with("SELECT COUNT_BIG(*), COALESCE(MAX(DATALENGTH(_ExtName))")
        {
            each(sr(vec![
                I(self.inner.rows.len() as i64),
                I(40),
                I(200),
                I(68),
            ]))?;
        } else {
            self.inner.read_rows(q, params, each)?;
        }
        Ok(())
    }
}

#[test]
fn mssql_bundle_uses_only_one_held_read_session_and_all_local_peers() {
    use crate::dropin::mssql_extension_bundle::read_bundle_for_test;
    use crate::legacy_version::InfobaseConfigSourceVersion as V;
    let work = mssql_work("synthetic_test", false).unwrap();
    assert!(
        work.contains("BEGIN TRANSACTION")
            && work.contains("VIEW DEFINITION")
            && work.contains("sys.security_predicates")
    );
    assert!(!work.contains("TABLOCKX") && !work.contains("UPDATE dbo."));
    for relation in MSSQL_RELATIONS {
        assert!(work.contains(&format!("dbo.[{relation}] WITH (TABLOCK,HOLDLOCK)")));
    }
    for (profile, version, other_version) in
        [(80327, V::V2_20, V::V2_21), (80501, V::V2_21, V::V2_20)]
    {
        for (scenario, requested, valid, registered_count, image_count, cas_reads, base_reads) in [
            (Scenario::BundleDistinct, Some(version), true, 2, 2, 4, 1),
            (Scenario::BundleMixedDialect, None, true, 2, 2, 4, 1),
            (
                Scenario::BundleMixedDialect,
                Some(version),
                false,
                2,
                1,
                4,
                1,
            ),
            (Scenario::BundleLateMissing, None, false, 2, 1, 4, 1),
            (Scenario::BundleNonlocal, None, false, 0, 0, 0, 0),
            (Scenario::BundleEmpty, None, true, 0, 0, 0, 0),
            (Scenario::BundleBadBase, None, false, 2, 0, 0, 1),
            (Scenario::StorageCatalog, None, false, 0, 0, 0, 0),
            (Scenario::Pending, None, false, 0, 0, 0, 0),
        ] {
            let (mut rows, cas) = bundle_fixture(profile, scenario);
            for row in rows.values_mut() {
                row.epoch = Epoch::Ms(2u64.to_be_bytes());
            }
            let before = rows.clone();
            let mut session = MockBundleMssql {
                inner: MockMssql {
                    rows,
                    cas,
                    scenario,
                    updated: false,
                },
                queries: Vec::new(),
            };
            let mut registered = Vec::new();
            let mut images = Vec::new();
            let result =
                read_bundle_for_test(&mut session, requested, &mut registered, &mut images);
            assert_eq!(result.is_ok(), valid, "{profile}/{scenario:?}: {result:?}");
            assert_eq!(registered.len(), registered_count);
            if registered_count != 0 {
                assert_eq!(registered, ["CoverageProbe", "OtherProbe"]);
            }
            assert_eq!(images.len(), image_count);
            if image_count != 0 {
                assert_eq!(images[0], ("CoverageProbe".to_owned(), version, 1));
            }
            if image_count == 2 {
                assert_eq!(
                    images[1],
                    (
                        "OtherProbe".to_owned(),
                        if scenario == Scenario::BundleMixedDialect {
                            other_version
                        } else {
                            version
                        },
                        1
                    )
                );
            }
            assert_eq!(session.inner.rows, before);
            assert!(!session.inner.updated);
            assert_eq!(
                session
                    .queries
                    .iter()
                    .filter(|q| q.starts_with("SELECT CONVERT(nvarchar(max),FileName)"))
                    .count(),
                cas_reads
            );
            assert_eq!(
                session
                    .queries
                    .iter()
                    .filter(|q| q.starts_with("SELECT DISTINCT CONVERT(varbinary(256),FileName)"))
                    .count(),
                base_reads
            );
            assert!(
                session
                    .queries
                    .iter()
                    .filter(|q| q.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)"))
                    .count()
                    <= 1
            );
        }
    }
}

#[test]
fn mssql_same_value_update_does_not_allocate_a_rowversion() {
    let (rows, cas) = fixture(80327, Epoch::Ms(2u64.to_be_bytes()));
    let before = rows.clone();
    let mut session = MockMssql {
        rows,
        cas,
        scenario: Scenario::Valid,
        updated: false,
    };
    let mut req = request();
    req.properties = RegistryPropertyUpdate {
        active: Some(true),
        ..Default::default()
    };
    ms_change(&mut session, &req).unwrap();
    assert!(!session.updated);
    assert_eq!(session.rows, before);
}

fn send(stream: &mut TcpStream, tag: u8, body: &[u8]) {
    stream.write_all(&[tag]).unwrap();
    stream
        .write_all(&((body.len() + 4) as u32).to_be_bytes())
        .unwrap();
    stream.write_all(body).unwrap();
}
fn wire_row(stream: &mut TcpStream, values: &[&str]) {
    let mut body = (values.len() as u16).to_be_bytes().to_vec();
    for value in values {
        body.extend_from_slice(&(value.len() as u32).to_be_bytes());
        body.extend_from_slice(value.as_bytes());
    }
    send(stream, b'D', &body);
}

fn mock_pg(listener: TcpListener, profile: u32, scenario: Scenario) -> (Vec<String>, RegistryRows) {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => panic!("extension PG listener: {e}"),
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
    let (mut rows, mut cas) = bundle_fixture(profile, scenario);
    // The selected manifest does not reach this intentionally invalid
    // compressed row. A named export must never scan the whole CAS store.
    let unrelated = b"unrelated opaque CAS row".to_vec();
    let unrelated_hash = CasHash::for_packed_bytes(&unrelated).to_hex();
    cas.insert(
        unrelated_hash.clone(),
        vec![CasPart {
            name: unrelated_hash,
            part: 0,
            size: unrelated.len() as u64,
            attributes: 0,
            bytes: unrelated,
        }],
    );
    let original = rows.clone();
    let mut queries = Vec::new();
    let mut read_only = false;
    loop {
        let mut head = [0; 5];
        match stream.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => panic!("extension PG wire read: {e}"),
        };
        let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize - 4];
        stream.read_exact(&mut body).unwrap();
        if head[0] == b'X' {
            break;
        }
        assert_eq!(head[0], b'Q');
        let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
        let mut tag = "SELECT 1";
        if query == "BEGIN ISOLATION LEVEL REPEATABLE READ"
            || query == "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
        {
            read_only = query.ends_with("READ ONLY");
            tag = "BEGIN";
        } else if query.starts_with("SET LOCAL") {
            tag = "SET";
        } else if query.starts_with("LOCK TABLE") {
            tag = "LOCK TABLE";
        } else if query.starts_with("SELECT count(*)=12") {
            wire_row(
                &mut stream,
                &[if scenario == Scenario::Catalog {
                    "f"
                } else {
                    "t"
                }],
            );
        } else if query.starts_with("SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger")
            || query.starts_with("SELECT count(*)=2 AND NOT EXISTS")
        {
            wire_row(&mut stream, &["t"]);
        } else if query.starts_with("SELECT c.relname::text,a.attnum")
            && query.contains("'public.configcas'::regclass")
        {
            for table in [
                "config",
                "configsave",
                "configcas",
                "configcassave",
                "params",
            ] {
                for (n, (name, ns, kind, width)) in S::POSTGRES_STORAGE_COLUMNS.iter().enumerate() {
                    wire_row(
                        &mut stream,
                        &[
                            table,
                            &(n + 1).to_string(),
                            name,
                            ns,
                            kind,
                            &width.to_string(),
                            if scenario == Scenario::StorageCatalog
                                && table == "configcas"
                                && *name == "binarydata"
                            {
                                "0"
                            } else {
                                "1"
                            },
                        ],
                    );
                }
            }
        } else if query.starts_with("SELECT c.relname::text,a.attnum") {
            for table in ["_extensionsinfo", "_extensionsinfongs"] {
                for (n, (name, ns, kind, width)) in S::POSTGRES_REGISTRY_COLUMNS.iter().enumerate()
                {
                    wire_row(
                        &mut stream,
                        &[
                            table,
                            &(n + 1).to_string(),
                            name,
                            ns,
                            kind,
                            &width.to_string(),
                            "1",
                        ],
                    );
                }
            }
        } else if query
            .starts_with("SELECT NOT EXISTS(SELECT 1 FROM ONLY public._extensionsinfongs")
        {
            wire_row(
                &mut stream,
                &[if scenario == Scenario::Pending {
                    "f"
                } else {
                    "t"
                }],
            );
        } else if query.starts_with("SELECT schemaid::bigint") {
            let empty = hex(crate::restructure::storage::EMPTY_GENERATION);
            wire_row(&mut stream, &["0", "100", &empty, &empty, &empty]);
        } else if query.starts_with("SELECT encode(serializeddata,'hex')") {
            wire_row(
                &mut stream,
                &[&hex(crate::restructure::storage::EMPTY_GENERATION)],
            );
        } else if query.starts_with("SELECT count(*),coalesce(max(octet_length") {
            if rows.is_empty() {
                wire_row(&mut stream, &["0", "0", "0", "0"]);
            } else {
                wire_row(&mut stream, &[&rows.len().to_string(), "32", "200", "34"]);
            }
        } else if query == "SELECT count(*) FROM ONLY public._extensionsinfongs" {
            wire_row(&mut stream, &["0"]);
        } else if query.starts_with("SELECT encode(_idrref,'hex')") {
            for row in rows.values() {
                let Epoch::Pg(epoch) = row.epoch else {
                    unreachable!()
                };
                let order = row.order.to_string();
                let purpose = row.purpose.to_string();
                let scope = row.scope.to_string();
                let row_id = hex(&row.id);
                let blob = hex(&row.blob);
                let epoch = epoch.to_string();
                let mut fields = vec![
                    row_id.as_str(),
                    &row.name,
                    &order,
                    &purpose,
                    &scope,
                    if row.distributed { "t" } else { "f" },
                    &blob,
                    &row.master,
                ];
                if !read_only {
                    fields.extend([row.update_time.as_str(), epoch.as_str()]);
                }
                wire_row(&mut stream, &fields);
            }
        } else if query.starts_with("SELECT filename::text,partno::bigint") {
            let name = query
                .split("WHERE filename='")
                .nth(1)
                .unwrap()
                .split('\'')
                .next()
                .unwrap();
            if scenario != Scenario::CorruptCas {
                for row in cas.get(name).into_iter().flatten() {
                    wire_row(
                        &mut stream,
                        &[
                            &row.name,
                            &row.part.to_string(),
                            &row.size.to_string(),
                            &row.attributes.to_string(),
                            &hex(&row.bytes),
                        ],
                    );
                }
            }
        } else if query == "SELECT DISTINCT filename::text COLLATE \"C\" FROM ONLY public.config" {
            assert!(read_only, "only named export reads the empty base census");
            // A genuine empty main configuration: no descriptor payload read.
        } else if query.starts_with("UPDATE ONLY public._extensionsinfo") {
            assert!(!read_only, "read-only extension export attempted an update");
            let selected = rows.get_mut(&[1; 16]).unwrap();
            let expected = plan(&request(), &selected.blob, 2u64.to_be_bytes(), false).unwrap();
            assert!(query.contains(&format!("decode('{}','hex')", hex(&expected.zipped_info))));
            assert!(query.contains(&format!(
                "WHERE _idrref=decode('{}','hex') AND _version=2",
                hex(&[1; 16])
            )));
            assert!(query.contains("_version=3"));
            if scenario == Scenario::ShortUpdate {
                tag = "UPDATE 0";
            } else {
                tag = "UPDATE 1";
                selected.blob = expected.zipped_info;
                selected.distributed = true;
                selected.update_time = "0001-01-01 00:00:00".into();
                selected.epoch = Epoch::Pg(3);
                if scenario == Scenario::PostimageDrift {
                    rows.get_mut(&[2; 16]).unwrap().name = "Unexpected".into();
                }
            }
        } else if query == "COMMIT" {
            tag = if scenario == Scenario::BundleCommitRollback {
                "ROLLBACK"
            } else {
                "COMMIT"
            };
        } else if query == "ROLLBACK" {
            tag = "ROLLBACK";
            rows = original.clone();
        } else {
            panic!("unexpected PostgreSQL extension update query: {query}");
        }
        let mut completion = tag.as_bytes().to_vec();
        completion.push(0);
        send(&mut stream, b'C', &completion);
        send(
            &mut stream,
            b'Z',
            if matches!(query.as_str(), "COMMIT" | "ROLLBACK") {
                b"I"
            } else {
                b"T"
            },
        );
        queries.push(query);
    }
    (queries, rows)
}

#[test]
fn postgres_wire_commits_exact_postimage_and_rolls_back_invalid_state() {
    for profile in [80327, 80501] {
        for scenario in [
            Scenario::Valid,
            Scenario::Pending,
            Scenario::Catalog,
            Scenario::CorruptCas,
            Scenario::PostimageDrift,
            Scenario::ShortUpdate,
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let worker = thread::spawn(move || mock_pg(listener, profile, scenario));
            let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
            let result = postgres(&target, &request());
            let (queries, rows) = worker.join().unwrap();
            assert_eq!(
                result.is_ok(),
                scenario == Scenario::Valid,
                "{profile}/{scenario:?}: {result:?}"
            );
            assert!(queries[0].starts_with("BEGIN ISOLATION LEVEL REPEATABLE READ"));
            assert!(queries[1].contains("row_security=off"));
            assert!(queries[2].contains("ACCESS EXCLUSIVE MODE NOWAIT"));
            let (original, _) = fixture(profile, Epoch::Pg(2));
            if scenario == Scenario::Valid {
                assert_eq!(queries.last().unwrap(), "COMMIT");
                assert_eq!(rows[&[2; 16]], original[&[2; 16]]);
                assert_eq!(rows[&[1; 16]].epoch, Epoch::Pg(3));
            } else {
                assert_eq!(queries.last().unwrap(), "ROLLBACK");
                assert_eq!(rows, original);
            }
        }
    }
}

#[test]
fn postgres_same_value_update_does_not_execute_update() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let worker = thread::spawn(move || mock_pg(listener, 80501, Scenario::Valid));
    let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
    let mut req = request();
    req.properties = RegistryPropertyUpdate {
        active: Some(true),
        ..Default::default()
    };
    postgres(&target, &req).unwrap();
    let (queries, rows) = worker.join().unwrap();
    assert!(!queries.iter().any(|q| q.starts_with("UPDATE")));
    assert_eq!(queries.last().unwrap(), "COMMIT");
    assert_eq!(rows, fixture(80501, Epoch::Pg(2)).0);
}

#[test]
fn postgres_named_extension_protected_wire_snapshot_only_reads_selected_graph() {
    use crate::dropin::postgres_extension_export::read_snapshot_for_wire_test;
    use crate::legacy_version::InfobaseConfigSourceVersion as V;
    for (profile, version) in [(80327, V::V2_20), (80501, V::V2_21)] {
        for (scenario, name) in [
            (Scenario::Valid, "CoverageProbe"),
            (Scenario::Valid, "MissingProbe"),
            (Scenario::Pending, "CoverageProbe"),
            (Scenario::Catalog, "CoverageProbe"),
            (Scenario::StorageCatalog, "CoverageProbe"),
            (Scenario::CorruptCas, "CoverageProbe"),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let worker = thread::spawn(move || mock_pg(listener, profile, scenario));
            let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
            let result = read_snapshot_for_wire_test(&target, name, None);
            let (queries, rows) = worker.join().unwrap();
            let valid = scenario == Scenario::Valid && name == "CoverageProbe";
            assert_eq!(
                result.is_ok(),
                valid,
                "{profile}/{scenario:?}/{name}: {result:?}"
            );
            assert_eq!(
                queries[0],
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
            );
            assert!(queries[1].contains("row_security=off"));
            assert!(
                queries[2].starts_with("LOCK TABLE")
                    && queries[2].contains("public.configcas")
                    && queries[2].contains("public.config")
                    && queries[2].contains("ACCESS SHARE MODE NOWAIT")
            );
            assert!(!queries.iter().any(|query| query.starts_with("UPDATE")
                || query.starts_with("INSERT")
                || query.starts_with("DELETE")));
            assert_eq!(rows, fixture(profile, Epoch::Pg(2)).0);
            if valid {
                assert_eq!(result.unwrap(), (version, 1));
                assert_eq!(queries.last().unwrap(), "COMMIT");
                assert_eq!(
                    queries
                        .iter()
                        .filter(|q| q.starts_with("SELECT filename::text,partno::bigint"))
                        .count(),
                    2
                );
                assert!(
                    queries.iter().any(|q| q
                        == "SELECT DISTINCT filename::text COLLATE \"C\" FROM ONLY public.config")
                );
            } else {
                assert_eq!(queries.last().unwrap(), "ROLLBACK");
                if name == "MissingProbe" {
                    assert!(
                        result
                            .unwrap_err()
                            .downcast_ref::<crate::file_extension_export::MissingExtension>()
                            .is_some()
                    );
                    assert!(
                        !queries
                            .iter()
                            .any(|q| q.starts_with("SELECT filename::text,partno::bigint"))
                    );
                }
            }
        }
    }
}

#[test]
fn postgres_bundle_reads_every_local_peer_in_one_held_snapshot_or_refuses() {
    use crate::dropin::postgres_extension_export::read_bundle_for_wire_test;
    use crate::legacy_version::InfobaseConfigSourceVersion as V;
    for (profile, version, other_version) in
        [(80327, V::V2_20, V::V2_21), (80501, V::V2_21, V::V2_20)]
    {
        for (
            scenario,
            requested,
            valid,
            registered_count,
            image_count,
            cas_reads,
            base_reads,
            completion,
        ) in [
            (
                Scenario::BundleDistinct,
                Some(version),
                true,
                2,
                2,
                4,
                1,
                "COMMIT",
            ),
            (
                Scenario::BundleMixedDialect,
                None,
                true,
                2,
                2,
                4,
                1,
                "COMMIT",
            ),
            (
                Scenario::BundleMixedDialect,
                Some(version),
                false,
                2,
                1,
                4,
                1,
                "ROLLBACK",
            ),
            (
                Scenario::BundleLateMissing,
                None,
                false,
                2,
                1,
                4,
                1,
                "ROLLBACK",
            ),
            (
                Scenario::BundleNonlocal,
                None,
                false,
                0,
                0,
                0,
                0,
                "ROLLBACK",
            ),
            (Scenario::BundleEmpty, None, true, 0, 0, 0, 0, "COMMIT"),
            (
                Scenario::BundleCommitRollback,
                None,
                false,
                2,
                2,
                4,
                1,
                "COMMIT",
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let worker = thread::spawn(move || mock_pg(listener, profile, scenario));
            let target = PgTarget::new(&addr, "synthetic", Some("synthetic"), None).unwrap();
            let mut registered = Vec::new();
            let mut images = Vec::new();
            let result =
                read_bundle_for_wire_test(&target, requested, &mut registered, &mut images);
            let (queries, rows) = worker.join().unwrap();
            assert_eq!(result.is_ok(), valid, "{profile}/{scenario:?}: {result:?}");
            assert_eq!(registered.len(), registered_count);
            if registered_count != 0 {
                assert_eq!(registered, ["CoverageProbe", "OtherProbe"]);
            }
            assert_eq!(images.len(), image_count);
            if image_count != 0 {
                assert_eq!(images[0], ("CoverageProbe".to_owned(), version, 1));
            }
            if image_count == 2 {
                assert_eq!(
                    images[1],
                    (
                        "OtherProbe".to_owned(),
                        if scenario == Scenario::BundleMixedDialect {
                            other_version
                        } else {
                            version
                        },
                        1
                    )
                );
            }
            assert_eq!(rows, bundle_fixture(profile, scenario).0);
            assert_eq!(
                queries[0],
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
            );
            assert_eq!(queries.iter().filter(|q| q.starts_with("BEGIN")).count(), 1);
            assert_eq!(
                queries
                    .iter()
                    .filter(|q| q.starts_with("LOCK TABLE"))
                    .count(),
                1
            );
            assert_eq!(
                queries
                    .iter()
                    .filter(|q| q.starts_with("SELECT encode(_idrref,'hex')"))
                    .count(),
                1
            );
            assert_eq!(
                queries
                    .iter()
                    .filter(|q| q.starts_with("SELECT filename::text,partno::bigint"))
                    .count(),
                cas_reads
            );
            assert_eq!(
                queries
                    .iter()
                    .filter(|q| q.as_str()
                        == "SELECT DISTINCT filename::text COLLATE \"C\" FROM ONLY public.config")
                    .count(),
                base_reads
            );
            assert!(queries[2].contains("ACCESS SHARE MODE NOWAIT"));
            assert!(!queries.iter().any(|q| q.starts_with("UPDATE")
                || q.starts_with("INSERT")
                || q.starts_with("DELETE")));
            assert_eq!(queries.last().unwrap(), completion);
        }
    }
}
