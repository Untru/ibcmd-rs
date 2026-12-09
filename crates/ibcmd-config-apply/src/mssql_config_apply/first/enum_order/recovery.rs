//! Sealed postimages and a typed reverse of one SQL Server Enum permutation.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fmt::Write as _,
    fs::{self, Metadata, OpenOptions},
    io::{self, BufReader, Read, Seek as _, SeekFrom, Write as _},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::ReadDirectory;
use ibcmd_restructure::initial::InitialTableRows;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::Publication;
use crate::{
    mssql_config_apply::{
        ConfigApplyOptions,
        first::{
            NO_REGISTRATION_OBJECTS, assert_exclusive, assert_snapshot, changed_names,
            existing_binding, finish, guard_layout, layout, services, transaction,
        },
        model::{hex_lower, quote_ident, quote_string},
        require_settled_storage,
    },
    mssql_platform_profile::{MssqlNativePlatformProfile, verify_initial_mssql_storage_profile},
    portable::{self, ExistingStructuralBuild},
    snapshot::{self, StoredRow, StoredTimestamp},
    sql::{Dbms, ScriptVariables, SqlClient, SqlRow, SqlSession},
};

const MANIFEST: &str = "manifest.json";
const PREIMAGES: &str = "changed-preimages.json";
const SEAL: &str = "enum-order-seal.json";
const CONFIRMED: &str = "enum-order-commit-confirmed.json";
const MAX_HEADER_BYTES: u64 = 2 * 1024 * 1024;
pub(in crate::mssql_config_apply::first) const KIND: &str =
    "sqlserver_portable_retained_enum_order_preimage";
const DATABASE_QUERY: &str = "SELECT CAST(database_id AS bigint), name, CONVERT(varchar(33),create_date,126), CONVERT(varchar(36),service_broker_guid) FROM sys.databases WHERE database_id=DB_ID();";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::mssql_config_apply::first) struct EnumPlanning {
    pub(in crate::mssql_config_apply::first) build: ExistingStructuralBuild,
    pub(in crate::mssql_config_apply::first) mobile_generation: [u8; 16],
    pub(in crate::mssql_config_apply::first) clock: String,
    pub(in crate::mssql_config_apply::first) offset: Option<i64>,
}

impl EnumPlanning {
    fn profiles(&self) -> (MssqlNativePlatformProfile, BootstrapProfile) {
        match self.build {
            ExistingStructuralBuild::Platform83_2214 => (
                MssqlNativePlatformProfile::Platform8_3_27_2214,
                BootstrapProfile::Platform83,
            ),
            ExistingStructuralBuild::Platform85_1529 => (
                MssqlNativePlatformProfile::Platform8_5_1_1529,
                BootstrapProfile::Platform85,
            ),
        }
    }
}

pub(in crate::mssql_config_apply::first) struct EnumSealInputs {
    pub(in crate::mssql_config_apply::first) planning: EnumPlanning,
    pub(in crate::mssql_config_apply::first) relation_id: i64,
}

pub(in crate::mssql_config_apply) struct PreimageReceipt {
    pub(in crate::mssql_config_apply::first) manifest: String,
    pub(in crate::mssql_config_apply::first) payload: Option<(String, u64)>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DatabaseIdentity {
    id: i64,
    name: String,
    created: String,
    broker: [u8; 16],
}

impl DatabaseIdentity {
    fn read(rows: &[SqlRow]) -> Result<Self> {
        let [row] = rows else {
            anyhow::bail!("retained Enum recovery requires exactly one visible SQL database");
        };
        let id = row.i64(0)?;
        ensure!(id > 0, "invalid retained Enum recovery database identity");
        Ok(Self {
            id,
            name: row.text(1)?.to_owned(),
            created: row.text(2)?.to_owned(),
            broker: Uuid::parse_str(row.text(3)?)?.into_bytes(),
        })
    }

    fn guard(&self, sql: &mut String) -> Result<()> {
        writeln!(
            sql,
            "IF NOT EXISTS(SELECT 1 FROM sys.databases WHERE database_id=DB_ID() AND database_id={} AND name COLLATE Latin1_General_100_BIN2=N'{}' AND CONVERT(varchar(33),create_date,126)='{}' AND service_broker_guid='{}') THROW 57304,'retained Enum recovery database identity changed',1;",
            self.id,
            quote_string(&self.name),
            quote_string(&self.created),
            Uuid::from_bytes(self.broker),
        )?;
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seal {
    version: u32,
    database: DatabaseIdentity,
    planning: EnumPlanning,
    relation: String,
    relation_id: i64,
    layout_sha256: String,
    source_sha256: [u8; 32],
    output_sha256: [u8; 32],
    post_ordinals_sha256: String,
    manifest_sha256: String,
    preimages_sha256: String,
    preimages_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    version: u32,
    session_id: i64,
    database_id: i64,
    seal_sha256: String,
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    kind: String,
    enum_relation: String,
    physical_layout_sha256: String,
    includes_preimage_bytes: bool,
    rehearsal: bool,
    changed_active_config: BTreeSet<String>,
    changed_params: BTreeSet<String>,
    changed_files: BTreeSet<String>,
    preimages_sha256: String,
    source_sha256: String,
    output_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageRow {
    name: String,
    part: u32,
    creation: String,
    modified: String,
    attributes: u32,
    data_size: u64,
    bytes_hex: String,
}

impl TryFrom<ImageRow> for StoredRow {
    type Error = anyhow::Error;

    fn try_from(row: ImageRow) -> Result<Self> {
        let hex = row.bytes_hex;
        ensure!(
            hex.is_ascii() && hex.len().is_multiple_of(2),
            "invalid retained Enum preimage bytes"
        );
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Self {
            name: row.name,
            part: row.part,
            creation: StoredTimestamp::SqlServer(row.creation),
            modified: StoredTimestamp::SqlServer(row.modified),
            attributes: row.attributes,
            data_size: row.data_size,
            bytes,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preimages {
    config_save: Vec<ImageRow>,
    active_config: Vec<ImageRow>,
    params: Vec<ImageRow>,
    files: Vec<ImageRow>,
    published_schema: Option<String>,
    schema_storage: Vec<serde_json::Value>,
    enum_ordinal_preimage: InitialTableRows,
}

fn replace(
    current: &mut Vec<StoredRow>,
    originals: Vec<ImageRow>,
    names: &BTreeSet<String>,
) -> Result<()> {
    current.retain(|row| !names.contains(&row.name.to_lowercase()));
    for row in originals {
        ensure!(
            names.contains(&row.name.to_lowercase()),
            "preimage includes an unrelated configuration row"
        );
        current.push(row.try_into()?);
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

fn ordinary(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT == 0
    }
    #[cfg(not(windows))]
    {
        !metadata.file_type().is_symlink()
    }
}

fn require_roster(dir: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    ensure!(
        metadata.is_dir() && ordinary(&metadata),
        "linked retained Enum recovery artifact"
    );
    let expected = [MANIFEST, PREIMAGES, SEAL, CONFIRMED, "README.txt"]
        .into_iter()
        .map(OsString::from)
        .collect::<BTreeSet<_>>();
    let mut actual = BTreeSet::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        ensure!(
            metadata.is_file() && ordinary(&metadata),
            "unclassified retained Enum recovery artifact member"
        );
        actual.insert(entry.file_name());
    }
    ensure!(
        actual == expected,
        "retained Enum recovery requires an exact committed artifact"
    );
    Ok(())
}

fn read_header(directory: &ReadDirectory, name: &str) -> Result<Vec<u8>> {
    let file = directory.open_file(name)?;
    let length = file.metadata()?.len();
    ensure!(
        length <= MAX_HEADER_BYTES,
        "retained Enum recovery header exceeds byte budget: {name}"
    );
    let mut bytes = Vec::new();
    file.take(MAX_HEADER_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        u64::try_from(bytes.len())? == length,
        "retained Enum recovery header changed extent: {name}"
    );
    Ok(bytes)
}

struct HashedRead<R> {
    reader: R,
    digest: Sha256,
    seen: u64,
}

impl<R> HashedRead<R> {
    fn new(reader: R) -> Self {
        Self {
            reader,
            digest: Sha256::new(),
            seen: 0,
        }
    }

    fn verify(self, expected_bytes: u64, expected_digest: &str) -> Result<()> {
        ensure!(
            self.seen == expected_bytes,
            "retained Enum preimage payload extent differs"
        );
        ensure!(
            hex_lower(&self.digest.finalize()) == expected_digest,
            "retained Enum preimage payload digest differs"
        );
        Ok(())
    }
}

impl<R: Read> Read for HashedRead<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        crate::cancel::check().map_err(io::Error::other)?;
        let count = self.reader.read(buffer)?;
        self.digest.update(&buffer[..count]);
        self.seen += count as u64;
        Ok(count)
    }
}

fn read_preimages(directory: &ReadDirectory, seal: &Seal) -> Result<Preimages> {
    let mut file = directory.open_file(PREIMAGES)?;
    let expected_bytes = seal.preimages_bytes;
    ensure!(
        expected_bytes > 0 && file.metadata()?.len() == expected_bytes,
        "retained Enum preimage payload extent differs"
    );
    let max = expected_bytes
        .checked_add(1)
        .context("retained Enum preimage payload extent overflows")?;
    let mut checked = HashedRead::new((&mut file).take(max));
    io::copy(&mut checked, &mut io::sink())?;
    checked.verify(expected_bytes, &seal.preimages_sha256)?;
    file.seek(SeekFrom::Start(0))?;
    // Decode only verified bytes and repeat the digest check on the same open file.
    // A concurrent change can neither redirect the read nor survive verification.
    let mut decoded = HashedRead::new(file.take(max));
    let preimages = serde_json::from_reader(BufReader::new(&mut decoded))?;
    decoded.verify(expected_bytes, &seal.preimages_sha256)?;
    Ok(preimages)
}

fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(name))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    #[cfg(unix)]
    {
        // The artifact and its parents may have been created for this commit.
        let absolute =
            fs::canonicalize(dir).context("resolve Enum recovery directory for flush")?;
        for directory in absolute.ancestors() {
            fs::File::open(directory)?.sync_all().with_context(|| {
                format!("flush Enum recovery directory {}", directory.display())
            })?;
        }
    }
    Ok(())
}

impl super::super::PortablePublication {
    pub(in crate::mssql_config_apply) fn commit_enum(
        &self,
        client: &dyn SqlClient,
        options: &ConfigApplyOptions,
        dir: &Path,
        written: PreimageReceipt,
        work: &str,
    ) -> Result<Option<String>> {
        let input = self
            .enum_seal
            .as_ref()
            .context("missing retained Enum seal inputs")?;
        let output = self.publication.output();
        let order = self
            .publication
            .enum_order()
            .context("missing planned Enum transition")?;
        let (preimages, preimages_bytes) = written
            .payload
            .context("missing retained Enum preimage payload")?;
        let mut sealed = None;
        let receipt = client.run_script_with_precommit_guarded(
            work,
            ScriptVariables::Refuse,
            &mut || Ok(crate::cancel::check()?),
            &mut |session: &mut dyn SqlSession| {
                crate::cancel::check()?;
                let actual = snapshot::mssql::read_session(session, &options.database)?;
                ensure!(
                    actual.fingerprint()? == output.fingerprint()?,
                    "held Enum publication postimage differs from its plan"
                );
                let database = DatabaseIdentity::read(&session.query_rows(DATABASE_QUERY, &[])?)?;
                let seal = Seal {
                    version: 1,
                    database,
                    planning: input.planning.clone(),
                    relation: order.before.table().to_owned(),
                    relation_id: input.relation_id,
                    layout_sha256: self.layout.digest().to_owned(),
                    source_sha256: self.source.fingerprint()?,
                    output_sha256: actual.fingerprint()?,
                    post_ordinals_sha256: digest(&serde_json::to_vec(&order.after)?),
                    manifest_sha256: written.manifest.clone(),
                    preimages_sha256: preimages.clone(),
                    preimages_bytes,
                };
                let bytes = serde_json::to_vec(&seal)?;
                write_new(dir, SEAL, &bytes)?;
                sealed = Some((seal.database.id, digest(&bytes)));
                Ok(())
            },
        )?;
        let confirmation = (|| -> Result<()> {
            let (database_id, seal_sha256) = sealed.context("Enum was committed without a seal")?;
            ensure!(
                database_id == receipt.database_id,
                "Enum commit receipt changed the sealed database identity"
            );
            write_new(
                dir,
                CONFIRMED,
                &serde_json::to_vec(&Confirmation {
                    version: 1,
                    session_id: receipt.session_id,
                    database_id,
                    seal_sha256,
                })?,
            )
        })();
        Ok(confirmation.err().map(|error| format!(
            "Retained Enum publication committed, but its recovery confirmation could not be written: {error:#}"
        )))
    }
}

pub(in crate::mssql_config_apply::first) fn recover(
    client: &dyn SqlClient,
    database: &str,
    dir: &Path,
) -> Result<()> {
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "retained Enum recovery requires SQL Server"
    );
    crate::cancel::check()?;
    let directory = ReadDirectory::open(dir)?;
    require_roster(dir)?;
    let seal_bytes = read_header(&directory, SEAL)?;
    let seal: Seal = serde_json::from_slice(&seal_bytes)?;
    let confirmation: Confirmation = serde_json::from_slice(&read_header(&directory, CONFIRMED)?)?;
    ensure!(
        seal.version == 1
            && seal.relation_id > 0
            && confirmation.version == 1
            && confirmation.session_id > 0
            && confirmation.database_id == seal.database.id
            && confirmation.seal_sha256 == digest(&seal_bytes),
        "retained Enum commit confirmation does not match its seal"
    );
    let manifest_bytes = read_header(&directory, MANIFEST)?;
    ensure!(
        digest(&manifest_bytes) == seal.manifest_sha256,
        "retained Enum manifest digest differs"
    );
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)?;
    ensure!(
        manifest.schema_version == 1
            && manifest.kind == KIND
            && manifest.includes_preimage_bytes
            && !manifest.rehearsal
            && manifest.enum_relation == seal.relation
            && manifest.physical_layout_sha256 == seal.layout_sha256
            && manifest.source_sha256 == hex_lower(&seal.source_sha256)
            && manifest.output_sha256 == hex_lower(&seal.output_sha256)
            && manifest.preimages_sha256 == seal.preimages_sha256,
        "retained Enum preimage manifest differs from its seal"
    );
    let preimages = read_preimages(&directory, &seal)?;
    drop(directory);
    ensure!(
        preimages.published_schema.is_none() && preimages.schema_storage.is_empty(),
        "retained Enum recovery contains a schema mutation"
    );

    crate::cancel::check()?;
    let database_name = quote_ident(database)?;
    let actual_db = DatabaseIdentity::read(
        &client.query_rows(&format!("USE {database_name}; {DATABASE_QUERY}"), &[])?,
    )?;
    ensure!(
        actual_db == seal.database,
        "retained Enum recovery database identity differs"
    );
    let (platform, profile) = seal.planning.profiles();
    let storage = verify_initial_mssql_storage_profile(platform, client, database)?;
    let layout = layout::Layout::read(client, database, &storage, false)?;
    ensure!(
        layout.digest() == seal.layout_sha256,
        "retained Enum recovery physical layout differs"
    );
    require_settled_storage(client, &database_name)?;
    let current = snapshot::mssql::read(client, database)?;
    ensure!(
        current.staged.is_empty() && current.fingerprint()? == seal.output_sha256,
        "retained Enum recovery requires the exact committed configuration postimage"
    );
    let mut original = current.clone();
    replace(
        &mut original.active,
        preimages.active_config,
        &manifest.changed_active_config,
    )?;
    replace(
        &mut original.params,
        preimages.params,
        &manifest.changed_params,
    )?;
    replace(
        &mut original.files,
        preimages.files,
        &manifest.changed_files,
    )?;
    original.staged = preimages
        .config_save
        .into_iter()
        .map(StoredRow::try_from)
        .collect::<Result<_>>()?;
    original.validate_for_portable_apply()?;
    ensure!(
        original.fingerprint()? == seal.source_sha256
            && changed_names(&original.active, &current.active) == manifest.changed_active_config
            && changed_names(&original.params, &current.params) == manifest.changed_params
            && changed_names(&original.files, &current.files) == manifest.changed_files,
        "retained Enum recovery preimages do not reconstruct the original changed rows"
    );

    let context = portable::ChangeContext::verified(
        &original,
        existing_binding(database, platform, &layout, seal.planning.offset),
        profile,
        portable::registration_work(&original)?,
    )?
    .with_mssql_enum_order(
        seal.planning.build,
        Uuid::from_bytes(seal.planning.mobile_generation),
    );
    let plan = portable::plan_change(
        &original,
        &context,
        &StoredTimestamp::SqlServer(seal.planning.clock.clone()),
    )?;
    let order = plan
        .enum_order()
        .context("reconstructed stage has no retained Enum permutation")?;
    ensure!(
        plan.output().fingerprint()? == seal.output_sha256
            && order.before == preimages.enum_ordinal_preimage
            && order.before.table() == seal.relation
            && digest(&serde_json::to_vec(&order.after)?) == seal.post_ordinals_sha256,
        "reconstructed retained Enum transition differs from the committed seal"
    );
    let order = order.clone();
    drop(plan);
    let ordinals = Publication {
        order: &order,
        object_id: seal.relation_id,
    };
    let mut work = transaction(database)?;
    seal.database.guard(&mut work)?;
    assert_snapshot(&mut work, &current)?;
    assert_exclusive(&mut work, &[]);
    guard_layout(&mut work, seal.planning.offset, &layout);
    writeln!(
        work,
        "IF NOT ({NO_REGISTRATION_OBJECTS}) THROW 57304,'retained Enum recovery has registration relations',1;"
    )?;
    ordinals.append_direction(&mut work, true)?;
    for (table, current, original) in [
        ("Config", &current.active, &original.active),
        ("ConfigSave", &current.staged, &original.staged),
        ("Params", &current.params, &original.params),
        ("Files", &current.files, &original.files),
    ] {
        services(&mut work, table, current, original)?;
    }
    assert_snapshot(&mut work, &original)?;
    work.push_str(&layout.guard_sql());
    writeln!(
        work,
        "IF NOT ({NO_REGISTRATION_OBJECTS}) THROW 57304,'retained Enum recovery registration preimage changed',1;"
    )?;
    seal.database.guard(&mut work)?;
    finish(&mut work, false, true);
    crate::cancel::check()?;
    client.run_script_with_precommit_guarded(
        &work,
        ScriptVariables::Refuse,
        &mut || Ok(crate::cancel::check()?),
        &mut |session| {
            let actual = snapshot::mssql::read_session(session, database)?;
            ensure!(
                actual.fingerprint()? == seal.source_sha256,
                "held retained Enum recovery postimage differs"
            );
            Ok(())
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scratch::TestScratch;

    #[test]
    fn retained_enum_recovery_refuses_oversized_header_before_decode() {
        let scratch = TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-enum-recovery-{}", Uuid::new_v4())),
        );
        fs::create_dir(&scratch).unwrap();
        let header = scratch.join(SEAL);
        fs::write(&header, b"{}").unwrap();
        let directory = ReadDirectory::open(&scratch).unwrap();
        assert_eq!(read_header(&directory, SEAL).unwrap(), b"{}");

        OpenOptions::new()
            .write(true)
            .open(header)
            .unwrap()
            .set_len(MAX_HEADER_BYTES + 1)
            .unwrap();
        let error = read_header(&directory, SEAL).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("recovery header exceeds byte budget")
        );
    }
}
