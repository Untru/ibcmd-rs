//! Held SQL capture and complete ConfigCASSave staging publication.
//!
//! The caller has already admitted and verified source/semantic transitions.
//! This adapter never creates or updates an active extension or registry row.

use super::CapturedBundle;
use crate::{
    dropin::{
        extension_query::{
            mssql_layout, pg_binary, pg_number, pg_text, require_pg_snapshot, with_pg_read_snapshot,
        },
        extension_update::{
            CasPart, read_active_cas_graph,
            sql::{
                Epoch, MSSQL_RELATIONS, PG_RELATIONS, RegistryRows, ms_cas,
                ms_settled_stage_evidence, mssql_stage_work, pg_cas, pg_rows,
                pg_settled_stage_evidence, protect_pg_stage, sql_rows,
            },
        },
        mssql_extension_bundle, postgres_extension_export,
    },
    sql::{
        ScriptVariables, SqlExec, SqlParam, SqlSession,
        postgres::{PgClient, PgConnection, PgTarget, TransactionStatus, query_on},
    },
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_mssql_extensions::{
    cas::CasHash,
    extension_bundle_stage::{
        BundleBackend, BundleCapture, BundleMemberCapture, BundleStagePlan, RegistryClock,
        RegistryEpoch,
    },
    mssql_extension_stage::ExtensionStageRow,
    registry::{NativeRegistryEntry, all_local_active_roots},
};
use ibcmd_schema::extension_registry::ExtensionCreationProfile as Profile;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
enum StorageTable {
    Main,
    ActiveCas,
    Stage,
}
impl StorageTable {
    fn pg(self) -> &'static str {
        match self {
            Self::Main => "config",
            Self::ActiveCas => "configcas",
            Self::Stage => "configcassave",
        }
    }
    fn mssql(self) -> &'static str {
        match self {
            Self::Main => "Config",
            Self::ActiveCas => "ConfigCAS",
            Self::Stage => "ConfigCASSave",
        }
    }
}

/// One exact physical file-storage row. Retain only this row's bytes during
/// the physical census; the selected logical CAS graphs are captured later.
#[derive(Clone, Debug, Eq, PartialEq)]
struct PhysicalPart {
    name: String,
    part: u32,
    creation: String,
    modified: String,
    attributes: u32,
    size: u64,
    bytes: Vec<u8>,
}

struct PartProof {
    bytes: u64,
    size: u64,
    attributes: u32,
    digest: [u8; 32],
}
struct LogicalProof {
    spelling: String,
    parts: BTreeMap<u32, PartProof>,
}

/// Order-independent exact physical preimage, without retaining a second
/// copy of all Config/CAS payloads. Each part is length framed and the
/// complete logical grouping/size is checked before the digest is admitted.
#[derive(Default)]
struct PhysicalCensus {
    groups: BTreeMap<String, LogicalProof>,
}

fn framed(hasher: &mut Sha256, bytes: &[u8]) -> Result<()> {
    hasher.update(u64::try_from(bytes.len())?.to_le_bytes());
    for chunk in bytes.chunks(8192) {
        crate::cancel::check()?;
        hasher.update(chunk);
    }
    Ok(())
}

impl PhysicalCensus {
    fn add(&mut self, row: PhysicalPart) -> Result<()> {
        crate::cancel::check()?;
        let folded = row.name.trim_end_matches(' ').to_lowercase();
        ensure!(
            !folded.is_empty()
                && !row.name.chars().any(char::is_control)
                && !row.creation.is_empty()
                && !row.modified.is_empty()
                && !row.creation.chars().any(char::is_control)
                && !row.modified.chars().any(char::is_control),
            "unclassified physical extension storage header"
        );
        let group = self.groups.entry(folded).or_insert_with(|| LogicalProof {
            spelling: row.name.clone(),
            parts: BTreeMap::new(),
        });
        ensure!(
            group.spelling == row.name,
            "ambiguous physical extension storage name"
        );
        let mut digest = Sha256::new();
        framed(&mut digest, row.name.as_bytes())?;
        digest.update(row.part.to_le_bytes());
        framed(&mut digest, row.creation.as_bytes())?;
        framed(&mut digest, row.modified.as_bytes())?;
        digest.update(row.attributes.to_le_bytes());
        digest.update(row.size.to_le_bytes());
        framed(&mut digest, &row.bytes)?;
        let previous = group.parts.insert(
            row.part,
            PartProof {
                bytes: u64::try_from(row.bytes.len())?,
                size: row.size,
                attributes: row.attributes,
                digest: digest.finalize().into(),
            },
        );
        ensure!(
            previous.is_none(),
            "duplicate physical extension storage part"
        );
        Ok(())
    }

    fn finish(self) -> Result<[u8; 32]> {
        let mut hash = Sha256::new();
        framed(&mut hash, b"ibcmd-extension-stage-physical-census-v1")?;
        hash.update(u64::try_from(self.groups.len())?.to_le_bytes());
        for group in self.groups.into_values() {
            crate::cancel::check()?;
            let first = group
                .parts
                .get(&0)
                .context("physical extension storage group missing first part")?;
            let mut total = 0u64;
            framed(&mut hash, group.spelling.as_bytes())?;
            hash.update(u64::try_from(group.parts.len())?.to_le_bytes());
            for (expected, (&part, row)) in group.parts.iter().enumerate() {
                ensure!(
                    part == u32::try_from(expected)?
                        && row.size == first.size
                        && row.attributes == first.attributes,
                    "inconsistent physical extension storage multipart framing"
                );
                total = total
                    .checked_add(row.bytes)
                    .context("physical extension size overflow")?;
                hash.update(row.digest);
            }
            ensure!(
                total == first.size,
                "incomplete physical extension storage payload"
            );
        }
        Ok(hash.finalize().into())
    }
}

fn physical_digest(
    table: StorageTable,
    read: impl FnOnce(&mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()>,
) -> Result<[u8; 32]> {
    let mut proof = PhysicalCensus::default();
    read(&mut |part| {
        if matches!(table, StorageTable::ActiveCas) {
            ensure!(
                CasHash::parse_hex(&part.name)?.to_hex() == part.name && part.attributes == 0,
                "unclassified active CAS physical name or attributes"
            );
        }
        proof.add(part)
    })?;
    proof.finish()
}

fn read_pg_parts(
    connection: &mut PgConnection,
    table: StorageTable,
    each: &mut dyn FnMut(PhysicalPart) -> Result<()>,
) -> Result<()> {
    require_pg_snapshot(connection)?;
    let sql = format!(
        "SELECT filename::text,partno::bigint,creation::text,modified::text,attributes::bigint,datasize::bigint,encode(binarydata,'hex'),octet_length(binarydata)::bigint FROM ONLY public.{}",
        table.pg()
    );
    connection.query(&sql, &mut |row| {
        crate::cancel::check()?;
        ensure!(
            row.len() == 8,
            "invalid PostgreSQL physical stage/capture row width"
        );
        let bytes = pg_binary(&row, 6)?;
        ensure!(
            u64::try_from(bytes.len())? == u64::try_from(pg_number(&row, 7)?)?,
            "PostgreSQL binary length differs from physical row"
        );
        let creation = pg_text(&row, 2)?;
        let modified = pg_text(&row, 3)?;
        validate_pg_stored_clock(creation)?;
        validate_pg_stored_clock(modified)?;
        each(PhysicalPart {
            name: pg_text(&row, 0)?.into(),
            part: u32::try_from(pg_number(&row, 1)?)?,
            creation: creation.into(),
            modified: modified.into(),
            attributes: u32::from_ne_bytes(i32::try_from(pg_number(&row, 4)?)?.to_ne_bytes()),
            size: u64::try_from(pg_number(&row, 5)?)?,
            bytes,
        })
    })?;
    require_pg_snapshot(connection)
}

fn ms_name(raw: &[u8]) -> Result<String> {
    ensure!(raw.len().is_multiple_of(2) && raw.len()<=2*ibcmd_schema::extension_registry::SqlExtensionStorageLayout::FILE_NAME_UTF16_UNITS,"invalid SQL Server physical name width");
    let units: Vec<_> = raw
        .chunks_exact(2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .collect();
    Ok(String::from_utf16(&units)?)
}

fn read_ms_parts(
    session: &mut dyn SqlSession,
    table: StorageTable,
    each: &mut dyn FnMut(PhysicalPart) -> Result<()>,
) -> Result<()> {
    let sql = format!(
        "SELECT CONVERT(varbinary(256),FileName),CONVERT(bigint,PartNo),CONVERT(nvarchar(19),Creation,126),CONVERT(nvarchar(19),Modified,126),CONVERT(bigint,Attributes),CONVERT(bigint,DataSize),CONVERT(varbinary(max),BinaryData),CONVERT(bigint,DATALENGTH(BinaryData)) FROM dbo.{}",
        table.mssql()
    );
    session.read_rows(&sql, &[], &mut |mut row| {
        crate::cancel::check()?;
        ensure!(
            row.values.len() == 8,
            "invalid SQL Server physical stage/capture row width"
        );
        let bytes = row.take_binary(6)?;
        ensure!(
            u64::try_from(bytes.len())? == u64::try_from(row.i64(7)?)?,
            "SQL Server binary length differs from physical row"
        );
        let creation = row.take_text(2)?;
        let modified = row.take_text(3)?;
        validate_stage_clock(&creation, b'T')?;
        validate_stage_clock(&modified, b'T')?;
        each(PhysicalPart {
            name: ms_name(row.binary(0)?)?,
            part: u32::try_from(row.i64(1)?)?,
            creation,
            modified,
            attributes: u32::from(u16::from_ne_bytes(
                i16::try_from(row.i64(4)?)?.to_ne_bytes(),
            )),
            size: u64::try_from(row.i64(5)?)?,
            bytes,
        })
    })
}

fn typed_registry(
    rows: RegistryRows,
    profile: Profile,
    mut fetch: impl FnMut(CasHash) -> Result<Vec<CasPart>>,
) -> Result<Vec<BundleMemberCapture>> {
    let mut typed = Vec::new();
    typed.try_reserve_exact(rows.len())?;
    for member in rows.values() {
        crate::cancel::check()?;
        typed.push(NativeRegistryEntry::from_fields(
            member.id,
            member.name.clone(),
            member.order,
            member.purpose,
            member.scope,
            member.distributed,
            &member.blob,
        )?);
    }
    let roots = all_local_active_roots(&typed)?;
    let mut captured = Vec::new();
    captured.try_reserve_exact(rows.len())?;
    for (row, (name, root)) in rows.into_values().zip(roots) {
        ensure!(
            row.name == name,
            "registry graph owner differs from capture"
        );
        let (format, active_rows) = read_active_cas_graph(root, &mut fetch)?;
        ensure!(
            Profile::from_storage_format(format) == Some(profile),
            "extension active graph differs from selected profile"
        );
        let (epoch, update_time) = match row.epoch {
            Epoch::Pg(n) => (
                RegistryEpoch::Postgres(n),
                RegistryClock::Postgres(row.update_time),
            ),
            Epoch::Ms(n) => (
                RegistryEpoch::Mssql(n),
                RegistryClock::Mssql(row.update_time),
            ),
        };
        captured.push(BundleMemberCapture {
            physical_id: row.id,
            name: row.name,
            order: row.order,
            purpose: row.purpose,
            scope: row.scope,
            distributed: row.distributed,
            epoch,
            update_time,
            master_node: row.master,
            zipped_info: row.blob,
            active_rows,
        });
    }
    Ok(captured)
}

fn pg_result(connection: &mut PgConnection, sql: &str, width: usize) -> Result<Vec<String>> {
    require_pg_snapshot(connection)?;
    let mut found = None;
    connection.query(sql, &mut |row| {
        ensure!(
            row.len() == width && found.is_none(),
            "unclassified PostgreSQL stage scalar projection"
        );
        let fields = (0..width)
            .map(|i| Ok(pg_text(&row, i)?.to_owned()))
            .collect::<Result<Vec<_>>>()?;
        found = Some(fields);
        Ok(())
    })?;
    require_pg_snapshot(connection)?;
    found.context("missing PostgreSQL stage scalar projection")
}

fn pg_identity(connection: &mut PgConnection, target: &PgTarget) -> Result<[u8; 32]> {
    let fields = pg_result(
        connection,
        "SELECT current_database()::text,oid::text,inet_server_addr()::text,inet_server_port()::text FROM pg_catalog.pg_database WHERE datname=current_database()",
        4,
    )?;
    ensure!(
        fields[0] == target.database
            && fields[1].parse::<u32>()? > 0
            && fields[3].parse::<u16>()? > 0
            && !fields[2].is_empty(),
        "PostgreSQL stage target identity differs"
    );
    let mut hash = Sha256::new();
    framed(&mut hash, b"ibcmd-extension-stage-pg-target-v1")?;
    framed(&mut hash, target.host.as_bytes())?;
    hash.update(target.port.to_le_bytes());
    for field in fields {
        framed(&mut hash, field.as_bytes())?;
    }
    let mut relations = BTreeMap::new();
    connection.query(&format!("SELECT relname::text,oid::text,relfilenode::text FROM pg_catalog.pg_class WHERE oid IN ({PG_RELATIONS})"),&mut |row| {
        ensure!(row.len()==3,"invalid PostgreSQL physical relation projection");
        let name=pg_text(&row,0)?.to_owned(); let oid=pg_text(&row,1)?.parse::<u32>()?;let node=pg_text(&row,2)?.parse::<u32>()?;
        ensure!(MSSQL_RELATIONS.iter().any(|candidate|candidate.to_ascii_lowercase()==name) && oid>0 && node>0 && relations.insert(name,(oid,node)).is_none(),"ambiguous PostgreSQL relation identity");Ok(())
    })?;
    require_pg_snapshot(connection)?;
    ensure!(
        relations.len() == MSSQL_RELATIONS.len(),
        "incomplete PostgreSQL protected relation identity"
    );
    for (name, (oid, node)) in relations {
        framed(&mut hash, name.as_bytes())?;
        hash.update(oid.to_le_bytes());
        hash.update(node.to_le_bytes());
    }
    Ok(hash.finalize().into())
}

fn ms_identity(session: &mut dyn SqlSession, server: &str, database: &str) -> Result<[u8; 32]> {
    let facts=session.query_rows("SELECT CONVERT(nvarchar(128),SERVERPROPERTY(N'ServerName')),CONVERT(nvarchar(128),DB_NAME()),CONVERT(bigint,DB_ID()),CONVERT(nvarchar(33),create_date,126) FROM sys.databases WHERE database_id=DB_ID()",&[])?;
    let [fact] = facts.as_slice() else {
        bail!("missing SQL Server stage target identity")
    };
    ensure!(
        fact.values.len() == 4
            && fact.i64(2)? > 0
            && !fact.text(0)?.is_empty()
            && !fact.text(1)?.is_empty()
            && !fact.text(3)?.is_empty(),
        "invalid SQL Server stage target identity"
    );
    let mut hash = Sha256::new();
    framed(&mut hash, b"ibcmd-extension-stage-mssql-target-v1")?;
    for value in [
        server,
        database,
        fact.text(0)?,
        fact.text(1)?,
        fact.text(3)?,
    ] {
        framed(&mut hash, value.as_bytes())?;
    }
    hash.update(fact.i64(2)?.to_le_bytes());
    let ids = MSSQL_RELATIONS
        .iter()
        .map(|name| format!("OBJECT_ID(N'dbo.{name}',N'U')"))
        .collect::<Vec<_>>()
        .join(",");
    let mut seen = BTreeMap::new();
    session.read_rows(&format!("SELECT name,CONVERT(bigint,object_id),CONVERT(nvarchar(33),create_date,126),CONVERT(nvarchar(33),modify_date,126) FROM sys.tables WHERE object_id IN ({ids})"),&[],&mut |row|{
        ensure!(row.values.len()==4,"invalid SQL Server physical relation projection");let name=row.text(0)?.to_owned();let id=row.i64(1)?;
        ensure!(MSSQL_RELATIONS.contains(&name.as_str()) && id>0 && seen.insert(name,(id,row.text(2)?.to_owned(),row.text(3)?.to_owned())).is_none(),"ambiguous SQL Server relation identity");Ok(())
    })?;
    ensure!(
        seen.len() == MSSQL_RELATIONS.len(),
        "incomplete SQL Server protected relation identity"
    );
    for (name, (id, created, modified)) in seen {
        framed(&mut hash, name.as_bytes())?;
        hash.update(id.to_le_bytes());
        framed(&mut hash, created.as_bytes())?;
        framed(&mut hash, modified.as_bytes())?;
    }
    Ok(hash.finalize().into())
}

fn target_generation(
    identity: [u8; 32],
    schema: &[u8],
    offset: i64,
    cas: [u8; 32],
) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    framed(&mut hash, b"ibcmd-extension-stage-target-preimage-v1")?;
    hash.update(identity);
    framed(&mut hash, schema)?;
    hash.update(offset.to_le_bytes());
    hash.update(cas);
    Ok(hash.finalize().into())
}

trait HeldStage {
    fn capture(&mut self, profile: Profile, empty: bool) -> Result<BundleCapture>;
    fn clock(&mut self) -> Result<String>;
    fn insert(&mut self, name: &str, clock: &str, row: &ExtensionStageRow) -> Result<()>;
    fn read_stage(&mut self, each: &mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()>;
}

struct PgHeld<'a> {
    connection: &'a mut PgConnection,
    target: &'a PgTarget,
}
impl HeldStage for PgHeld<'_> {
    fn capture(&mut self, profile: Profile, empty: bool) -> Result<BundleCapture> {
        let c = &mut *self.connection;
        let schema = pg_settled_stage_evidence(c, empty)?;
        let staged_rows = pg_result(c, "SELECT count(*)::text FROM ONLY public.configcassave", 1)?
            [0]
        .parse::<usize>()?;
        ensure!(
            !empty || staged_rows == 0,
            "PostgreSQL stage changed before capture"
        );
        let identity = pg_identity(c, self.target)?;
        let base_generation = physical_digest(StorageTable::Main, |each| {
            read_pg_parts(c, StorageTable::Main, each)
        })?;
        let cas = physical_digest(StorageTable::ActiveCas, |each| {
            read_pg_parts(c, StorageTable::ActiveCas, each)
        })?;
        let target_generation = target_generation(identity, &schema, 0, cas)?;
        let raw = pg_rows(c)?;
        let members = typed_registry(raw, profile, |hash| {
            require_pg_snapshot(c)?;
            let rows = pg_cas(c, hash)?;
            require_pg_snapshot(c)?;
            Ok(rows)
        })?;
        require_pg_snapshot(c)?;
        Ok(BundleCapture {
            backend: BundleBackend::Postgres,
            profile,
            target_generation,
            base_generation,
            staged_rows,
            members,
        })
    }
    fn clock(&mut self) -> Result<String> {
        // The ordinary ConfigSave family uses local timestamp at second
        // precision. The settled validator requires the PG offset absent.
        let values = pg_result(self.connection, "SELECT LOCALTIMESTAMP(0)::text", 1)?;
        let clock = values.into_iter().next().unwrap();
        validate_stage_clock(&clock, b' ')?;
        Ok(clock)
    }
    fn insert(&mut self, name: &str, clock: &str, row: &ExtensionStageRow) -> Result<()> {
        require_pg_snapshot(self.connection)?;
        let affected = query_on(
            self.connection,
            "INSERT INTO public.configcassave (filename,creation,modified,attributes,datasize,binarydata,partno) VALUES (CAST($1 AS public.mvarchar),CAST($2 AS timestamp without time zone),CAST($2 AS timestamp without time zone),$3,$4,$5,$6)",
            &[
                SqlParam::Text(name),
                SqlParam::Text(clock),
                SqlParam::I32(i32::from(row.attributes)),
                SqlParam::I64(i64::try_from(row.data_size())?),
                SqlParam::Binary(&row.binary_data),
                SqlParam::I32(row.part_no),
            ],
            &mut |_| bail!("unexpected PostgreSQL stage INSERT result row"),
        )?;
        ensure!(
            affected == 1,
            "PostgreSQL stage INSERT affected other than one row"
        );
        require_pg_snapshot(self.connection)
    }
    fn read_stage(&mut self, each: &mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()> {
        read_pg_parts(self.connection, StorageTable::Stage, each)
    }
}

struct MsHeld<'a> {
    session: &'a mut dyn SqlSession,
    server: &'a str,
    database: &'a str,
    offset: Option<i64>,
}
impl HeldStage for MsHeld<'_> {
    fn capture(&mut self, profile: Profile, empty: bool) -> Result<BundleCapture> {
        let s = &mut *self.session;
        let (offset, schema) = ms_settled_stage_evidence(s, empty)?;
        if let Some(previous) = self.offset {
            ensure!(previous == offset, "SQL Server stage date offset changed");
        } else {
            self.offset = Some(offset);
        }
        let rows = s.query_rows("SELECT COUNT_BIG(*) FROM dbo.ConfigCASSave", &[])?;
        let [row] = rows.as_slice() else {
            bail!("invalid SQL Server stage census")
        };
        ensure!(
            row.values.len() == 1,
            "invalid SQL Server stage census width"
        );
        let staged_rows = usize::try_from(row.i64(0)?)?;
        ensure!(
            !empty || staged_rows == 0,
            "SQL Server stage changed before capture"
        );
        let identity = ms_identity(s, self.server, self.database)?;
        let base_generation = physical_digest(StorageTable::Main, |each| {
            read_ms_parts(s, StorageTable::Main, each)
        })?;
        let cas = physical_digest(StorageTable::ActiveCas, |each| {
            read_ms_parts(s, StorageTable::ActiveCas, each)
        })?;
        let target_generation = target_generation(identity, &schema, offset, cas)?;
        let raw = sql_rows(s)?;
        let members = typed_registry(raw, profile, |hash| ms_cas(s, hash))?;
        Ok(BundleCapture {
            backend: BundleBackend::Mssql,
            profile,
            target_generation,
            base_generation,
            staged_rows,
            members,
        })
    }
    fn clock(&mut self) -> Result<String> {
        let offset = i32::try_from(
            self.offset
                .context("SQL Server stage date offset not captured")?,
        )?;
        let rows=self.session.query_rows("SELECT CONVERT(nvarchar(19),CONVERT(datetime2(0),DATEADD(year,@P1,SYSUTCDATETIME())),126)",&[SqlParam::I32(offset)])?;
        let [row] = rows.as_slice() else {
            bail!("invalid SQL Server stage clock census")
        };
        ensure!(
            row.values.len() == 1,
            "invalid SQL Server stage clock width"
        );
        let clock = row.text(0)?.to_owned();
        validate_stage_clock(&clock, b'T')?;
        Ok(clock)
    }
    fn insert(&mut self, name: &str, clock: &str, row: &ExtensionStageRow) -> Result<()> {
        let returned=self.session.query_rows("INSERT INTO dbo.ConfigCASSave (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) OUTPUT CONVERT(varbinary(256),inserted.FileName) VALUES (@P1,CONVERT(datetime2(0),@P2,126),CONVERT(datetime2(0),@P2,126),@P3,@P4,@P5,@P6)",&[SqlParam::Text(name),SqlParam::Text(clock),SqlParam::I32(i32::from(row.attributes)),SqlParam::I64(i64::try_from(row.data_size())?),SqlParam::Binary(&row.binary_data),SqlParam::I32(row.part_no)])?;
        let [receipt] = returned.as_slice() else {
            bail!("SQL Server stage INSERT did not affect exactly one row")
        };
        ensure!(
            receipt.values.len() == 1 && ms_name(receipt.binary(0)?)? == name,
            "SQL Server stage INSERT receipt differs"
        );
        Ok(())
    }
    fn read_stage(&mut self, each: &mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()> {
        read_ms_parts(self.session, StorageTable::Stage, each)
    }
}

fn validate_stage_clock(clock: &str, separator: u8) -> Result<()> {
    let bytes = clock.as_bytes();
    ensure!(
        bytes.len() == 19
            && bytes.iter().enumerate().all(|(i, b)| match i {
                4 | 7 => *b == b'-',
                10 => *b == separator,
                13 | 16 => *b == b':',
                _ => b.is_ascii_digit(),
            }),
        "unclassified SQL stage timestamp projection"
    );
    Ok(())
}

fn validate_pg_stored_clock(clock: &str) -> Result<()> {
    let base = clock
        .get(..19)
        .context("unclassified PostgreSQL stored clock")?;
    validate_stage_clock(base, b' ')?;
    let fraction = &clock[19..];
    ensure!(
        fraction.is_empty()
            || fraction
                .strip_prefix('.')
                .is_some_and(|digits| !digits.is_empty()
                    && digits.len() <= 6
                    && digits.bytes().all(|byte| byte.is_ascii_digit())),
        "unclassified PostgreSQL stored clock precision"
    );
    Ok(())
}

fn verify_stage(held: &mut dyn HeldStage, plan: &BundleStagePlan, clock: &str) -> Result<()> {
    let expected = plan
        .physical_rows()
        .map(|row| (row.file_name, row.row))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        expected.len() == plan.physical_rows().len(),
        "duplicate proposed stage row key"
    );
    let mut seen = BTreeSet::new();
    held.read_stage(&mut |row| {
        crate::cancel::check()?;
        let desired = expected
            .get(row.name.as_str())
            .context("unexpected physical stage row on readback")?;
        ensure!(
            seen.insert(row.name)
                && row.part == u32::try_from(desired.part_no)?
                && row.attributes == u32::try_from(desired.attributes)?
                && row.creation == clock
                && row.modified == clock
                && row.size == desired.data_size()
                && row.bytes == desired.binary_data,
            "physical stage readback differs from the complete proposal"
        );
        Ok(())
    })?;
    ensure!(
        seen.len() == expected.len(),
        "physical stage readback omitted proposed rows"
    );
    Ok(())
}

fn publish_held(
    held: &mut dyn HeldStage,
    plan: &BundleStagePlan,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    let profile = plan.preimage().profile;
    plan.verify_preimage(held.capture(profile, true)?)?;
    check_source()?;
    crate::cancel::check()?;
    if plan.physical_rows().len() == 0 {
        return Ok(());
    }
    let clock = held.clock()?;
    for row in plan.physical_rows() {
        crate::cancel::check()?;
        held.insert(row.file_name, &clock, row.row)?;
    }
    verify_stage(held, plan, &clock)?;
    let mut after = held.capture(profile, false)?;
    ensure!(
        after.staged_rows == plan.physical_rows().len(),
        "complete physical stage row count differs after publication"
    );
    // The stage was just verified in full; this is the one allowed delta.
    after.staged_rows = 0;
    plan.verify_preimage(after)?;
    check_source()?;
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn capture_postgres(target: &PgTarget, profile: Profile) -> Result<CapturedBundle> {
    with_pg_read_snapshot(target, |connection| {
        protect_pg_stage(connection, false)?;
        postgres_extension_export::storage_layout(connection)?;
        let capture = PgHeld { connection, target }.capture(profile, true)?;
        let base = crate::mssql_dump::postgres_extension_base_provider(connection)?;
        require_pg_snapshot(connection)?;
        Ok(CapturedBundle { capture, base })
    })
}

pub(super) fn capture_mssql(
    sql: &SqlExec,
    database: &str,
    profile: Profile,
) -> Result<CapturedBundle> {
    let client = sql
        .client()
        .context("complete extension staging requires built-in SQL Server client")?;
    let mut result = None;
    client.run_script_with_precommit(
        &mssql_stage_work(database, false)?,
        ScriptVariables::Refuse,
        &mut |session| {
            mssql_layout(session)?;
            mssql_extension_bundle::storage_layout(session)?;
            let capture = MsHeld {
                session,
                server: sql.server(),
                database,
                offset: None,
            }
            .capture(profile, true)?;
            let base = crate::mssql_dump::extension::mssql_extension_base_provider(session)?;
            result = Some(CapturedBundle { capture, base });
            crate::cancel::check()?;
            Ok(())
        },
    )?;
    result.context("SQL Server complete extension stage capture not observed")
}

fn pg_command(
    connection: &mut PgConnection,
    sql: &str,
    tag: &str,
    status: TransactionStatus,
) -> Result<()> {
    let tags = connection.query_with_tags(sql, &mut |_| {
        bail!("unexpected PostgreSQL stage transaction command row")
    })?;
    ensure!(
        tags == [tag] && connection.transaction_status() == Some(status),
        "PostgreSQL did not confirm stage transaction {tag}"
    );
    Ok(())
}

fn pg_abort(connection: &mut PgConnection, error: anyhow::Error) -> anyhow::Error {
    match connection.transaction_status() {
        Some(TransactionStatus::Idle) => error,
        Some(TransactionStatus::InTransaction | TransactionStatus::FailedTransaction) => {
            match pg_command(connection, "ROLLBACK", "ROLLBACK", TransactionStatus::Idle) {
                Ok(()) => error.context("PostgreSQL extension stage rolled back"),
                Err(rollback) => {
                    connection.disconnect();
                    error.context(format!(
                        "PostgreSQL stage rollback unconfirmed; session closed: {rollback:#}"
                    ))
                }
            }
        }
        None => {
            connection.disconnect();
            error.context("PostgreSQL stage transaction state unknown; session closed")
        }
    }
}

fn with_pg_stage_transaction(
    target: &PgTarget,
    work: impl FnOnce(&mut PgConnection) -> Result<()>,
) -> Result<()> {
    PgClient::new(target.clone()).with_session(|connection| {
        let result = (|| {
            ensure!(
                connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL stage session not initially idle"
            );
            pg_command(
                connection,
                "BEGIN ISOLATION LEVEL REPEATABLE READ",
                "BEGIN",
                TransactionStatus::InTransaction,
            )?;
            work(connection)?;
            require_pg_snapshot(connection)?;
            crate::cancel::check()?;
            pg_command(connection, "COMMIT", "COMMIT", TransactionStatus::Idle)
                .context("PostgreSQL extension stage COMMIT outcome is unknown")
        })();
        result.map_err(|error| pg_abort(connection, error))
    })
}

pub(super) fn publish_postgres(
    target: &PgTarget,
    plan: &BundleStagePlan,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    ensure!(
        plan.preimage().backend == BundleBackend::Postgres,
        "extension stage plan backend differs"
    );
    with_pg_stage_transaction(target, |connection| {
        protect_pg_stage(connection, true)?;
        postgres_extension_export::storage_layout(connection)?;
        publish_held(&mut PgHeld { connection, target }, plan, check_source)
    })
}

pub(super) fn publish_mssql(
    sql: &SqlExec,
    database: &str,
    plan: &BundleStagePlan,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    ensure!(
        plan.preimage().backend == BundleBackend::Mssql,
        "extension stage plan backend differs"
    );
    let client = sql
        .client()
        .context("complete extension staging requires built-in SQL Server client")?;
    client.run_script_with_precommit(
        &mssql_stage_work(database, true)?,
        ScriptVariables::Refuse,
        &mut |session| {
            mssql_layout(session)?;
            mssql_extension_bundle::storage_layout(session)?;
            publish_held(
                &mut MsHeld {
                    session,
                    server: sql.server(),
                    database,
                    offset: None,
                },
                plan,
                check_source,
            )
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
