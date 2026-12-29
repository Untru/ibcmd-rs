//! Ordinary MSSQL exclusive existing-extension publication. Capture the
//! exact held active/peer graph, then rebind every physical preimage under
//! the dedicated checked transaction before its first DML.
use super::*;
use crate::{
    dropin::{
        extension_query::mssql_layout as registry_layout,
        extension_save::sql::mssql_settled_for_activation,
        extension_update::sql::{Epoch, RegistryRows, require_postimage, sql_rows},
        generation_id::protect_mssql_extension_activation,
    },
    mssql_extensions::update::{
        plan_existing_content_publication, require_existing_content_preimage,
        require_registry_epoch,
    },
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as RegistryLayout;
#[path = "mssql_first.rs"]
pub(crate) mod first;
#[cfg(test)]
#[path = "mssql_activation_tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
struct PhysicalRow {
    name: String,
    part: u32,
    creation: String,
    modified: String,
    attributes: u32,
    total: u64,
    bytes: std::sync::Arc<Vec<u8>>,
}

impl PhysicalRow {
    fn prepared(&self) -> activation::PreparedRow<'_> {
        activation::PreparedRow {
            name: &self.name,
            part: self.part,
            attributes: self.attributes,
            total: self.total,
            bytes: &self.bytes,
        }
    }
    fn immutable(name: &str, clock: &str, bytes: &[u8]) -> Result<Self> {
        Ok(Self {
            name: name.to_owned(),
            part: 0,
            creation: clock.to_owned(),
            modified: clock.to_owned(),
            attributes: 0,
            total: u64::try_from(bytes.len())?,
            bytes: std::sync::Arc::new(copy(bytes)?),
        })
    }
}
type Storage = BTreeMap<(String, u32), PhysicalRow>;
const RETAINED_EXCLUSIONS: &[&str] = &["ConfigCAS", "ConfigCASSave", "_ExtensionsInfo"];

fn physical(
    read: &mut impl ReadRows,
    active: bool,
    marker_names: &BTreeSet<String>,
    count: u64,
) -> Result<Storage> {
    let table = if active { "ConfigCAS" } else { "ConfigCASSave" };
    let mut rows = Storage::new();
    let mut census = super::super::physical_census::Census::default();
    read.read(
        &format!("SELECT {STORAGE_PROJECTION} FROM dbo.{table} OPTION (EXPAND VIEWS)"),
        &[],
        &mut |row| {
            crate::cancel::check()?;
            ensure!(
                row.values.len() == 8 && (rows.len() as u64) < count,
                "invalid held MSSQL extension physical receipt"
            );
            let physical = PhysicalRow {
                name: row.text(0)?.to_owned(),
                part: u32::try_from(row.i64(1)?)?,
                creation: row.text(2)?.to_owned(),
                modified: row.text(3)?.to_owned(),
                attributes: u32::from(u16::from_ne_bytes(
                    i16::try_from(row.i64(4)?)?.to_ne_bytes(),
                )),
                total: u64::try_from(row.i64(5)?)?,
                bytes: std::sync::Arc::new(copy(row.binary(6)?)?),
            };
            ensure!(
                u64::try_from(row.i64(7)?)? == physical.bytes.len() as u64,
                "held MSSQL extension payload length changed"
            );
            if active && marker_names.contains(&physical.name) {
                ensure!(
                    physical.part == 0
                        && physical.attributes == 0
                        && physical.total == 0
                        && physical.bytes.is_empty(),
                    "malformed measured MSSQL final marker"
                );
            } else {
                census.add(
                    active,
                    &physical.name,
                    physical.part,
                    physical.total,
                    physical.attributes,
                    Some(physical.bytes.len() as u64),
                )?;
            }
            ensure!(
                rows.insert((physical.name.clone(), physical.part), physical)
                    .is_none(),
                "duplicate held MSSQL physical extension row"
            );
            Ok(())
        },
    )?;
    census.finish()?;
    ensure!(
        rows.len() as u64 == count,
        "incomplete held MSSQL extension physical census"
    );
    Ok(rows)
}

struct ExistingCapture {
    ids: Vec<i64>,
    counts: BTreeMap<&'static str, u64>,
    protected: [u8; 32],
    offset: i32,
    markers: BTreeSet<String>,
    cas: Storage,
    stage: Storage,
    registry: RegistryRows,
    selected: Option<activation::Selected>,
}

fn read_registry(session: &mut dyn SqlSession, count: u64) -> Result<RegistryRows> {
    let registry = sql_rows(session)?;
    ensure!(
        registry.len() as u64 == count,
        "MSSQL registry differs from held count"
    );
    for row in registry.values() {
        ensure!(
            row.master == RegistryLayout::EMPTY_FILE_MASTER_NODE,
            "unclassified extension master node"
        );
        require_registry_epoch(&row.blob, row.epoch.stamp()?)?;
    }
    Ok(registry)
}

fn capture_existing(
    sql: &SqlExec,
    counts: &BTreeMap<&'static str, u64>,
    database: &str,
    name: &str,
    version: Version,
    temporary: Option<&Path>,
) -> Result<ExistingCapture> {
    let client = sql
        .client()
        .context("ordinary extension apply requires held own SQL Server reader")?;
    let mut session = ClientReadSession(client);
    mssql_layout(&mut session)?;
    registry_layout(&mut session)?;
    mssql_settled_for_activation(&mut session, counts)?;
    let registry = read_registry(&mut session, counts["_ExtensionsInfo"])?;
    let native = registry
        .values()
        .map(|r| {
            Ok(
                crate::mssql_extensions::inventory::NativeRegistryEntry::from_fields(
                    r.id,
                    r.name.clone(),
                    r.order,
                    r.purpose,
                    r.scope,
                    r.distributed,
                    &r.blob,
                )?,
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let inventory = local_stage_members(&native)?;
    let markers = inventory
        .iter()
        .map(|(_, id, _)| activation::mssql_final_marker(*id))
        .collect::<BTreeSet<_>>();
    let mut read = ClientReader(client);
    let ids = catalog(&mut read, database)?;
    layout(&mut read)?;
    layout_for(&mut read, true)?;
    let offset = year_offset(&mut read)?;
    let protected = retained_except(&mut read, counts, RETAINED_EXCLUSIONS)?;
    let cas = physical(&mut read, true, &markers, counts["ConfigCAS"])?;
    let stage = physical(&mut read, false, &markers, counts["ConfigCASSave"])?;
    let mut members = Vec::new();
    members.try_reserve_exact(inventory.len())?;
    for (name, physical_id, root) in inventory {
        let active = Archive::from_active(read_archive(cas_digest(root)?, None, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, mssql_parts(&mut session, hash, counts["ConfigCAS"])?)))
                .collect()
        })?)?;
        members.push(Member {
            name,
            physical_id,
            active,
        });
    }
    let member = members
        .iter()
        .find(|m| m.name == name)
        .context("named existing extension missing")?;
    require_measured_selected_marker(version, member.physical_id, &cas)?;
    let row = registry
        .get(&member.physical_id)
        .context("selected MSSQL registry preimage missing")?;
    require_existing_content_preimage(
        &row.blob,
        row.epoch.stamp()?,
        sha1::Sha1::digest(&member.active.rows["configinfo"]).into(),
        &activation::identity_version(&member.active)?,
    )?;
    let base =
        crate::mssql_dump::extension::mssql_active_extension_base_provider(sql, counts["Config"])?;
    let selected = activation::prepare(
        name,
        version,
        members,
        stage.values().map(PhysicalRow::prepared),
        base,
        "storage:mssql-configcas",
        temporary,
    )?;
    Ok(ExistingCapture {
        ids,
        counts: counts.clone(),
        protected,
        offset,
        markers,
        cas,
        stage,
        registry,
        selected,
    })
}

fn encoded_name(name: &str) -> Vec<u8> {
    name.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
fn exact_filename(row: &SqlRow, name: &str) -> Result<()> {
    ensure!(
        row.values.len() == 1 && row.binary(0)? == encoded_name(name),
        "MSSQL existing extension physical publication receipt differs"
    );
    Ok(())
}

fn insert_cas(read: &mut impl ReadRows, row: &PhysicalRow) -> Result<()> {
    let receipt = read.single("INSERT INTO dbo.ConfigCAS (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) OUTPUT CONVERT(varbinary(256),inserted.FileName) VALUES (@P1,CONVERT(datetime2(0),@P2,126),CONVERT(datetime2(0),@P2,126),@P3,@P4,@P5,@P6)",
        &[SqlParam::Text(&row.name), SqlParam::Text(&row.creation), SqlParam::I32(0),
          SqlParam::I64(i64::try_from(row.total)?), SqlParam::Binary(&row.bytes), SqlParam::I32(0)], 1)?;
    exact_filename(&receipt, &row.name)
}

/// Only SQL Server has the independent 27 service marker witness. Modern
/// 1529 evidence has no new marker; a selected legacy marker in that exact
/// build is not substituted with a conjectured refresh.
fn require_measured_selected_marker(version: Version, id: [u8; 16], cas: &Storage) -> Result<()> {
    ensure!(
        version != Version::V2_21 || !cas.contains_key(&(activation::mssql_final_marker(id), 0)),
        "selected legacy marker on exact 1529 is not independently measured"
    );
    Ok(())
}

fn expected_postimage(
    capture: &ExistingCapture,
    selected: &activation::Selected,
    version: Version,
    clock: &str,
) -> Result<(Storage, Storage)> {
    require_measured_selected_marker(version, selected.id, &capture.cas)?;
    let mut cas = capture.cas.clone();
    let mut stage = capture.stage.clone();
    for name in &selected.physical_names {
        ensure!(
            stage.remove(&(name.clone(), 0)).is_some(),
            "selected staged row missing from held preimage"
        );
    }
    if selected.changed() {
        let missing = activation::missing_cas(
            selected,
            capture
                .cas
                .values()
                .filter(|r| !capture.markers.contains(&r.name))
                .map(PhysicalRow::prepared),
        )?;
        for (name, bytes) in missing {
            ensure!(
                cas.insert(
                    (name.clone(), 0),
                    PhysicalRow::immutable(&name, clock, &bytes)?
                )
                .is_none(),
                "immutable selected CAS alias"
            );
        }
        let marker = activation::mssql_final_marker(selected.id);
        match version {
            Version::V2_20 => {
                if let Some(row) = cas.get_mut(&(marker.clone(), 0)) {
                    row.modified = clock.to_owned();
                } else {
                    cas.insert(
                        (marker.clone(), 0),
                        PhysicalRow::immutable(&marker, clock, &[])?,
                    );
                }
            }
            Version::V2_21 => {}
            Version::V2_22 => anyhow::bail!("no measured SQL extension activation for XML 2.22"),
        }
    }
    Ok((cas, stage))
}

fn apply_held(
    session: &mut dyn SqlSession,
    database: &str,
    capture: &ExistingCapture,
    name: &str,
    version: Version,
) -> Result<activation::Report> {
    let selected = capture
        .selected
        .as_ref()
        .context("missing selected held stage")?;
    // The exact measured direct SQL session gate has no RAS exemptions.
    let gate = crate::mssql_platform_profile::exclusive_session_gate(
        57239,
        "exclusive existing extension publication requires no other target SQL sessions",
        &[],
    );
    ensure!(
        session.query_rows(&gate, &[])?.is_empty(),
        "unexpected exclusive session gate receipt"
    );
    let counts = protect_mssql_extension_activation(session, database)?;
    ensure!(
        counts == capture.counts,
        "MSSQL existing extension physical count changed"
    );
    mssql_layout(session)?;
    registry_layout(session)?;
    mssql_settled_for_activation(session, &counts)?;
    ensure!(
        read_registry(session, counts["_ExtensionsInfo"])? == capture.registry,
        "MSSQL active registry preimage changed"
    );
    {
        let mut read = SessionReader(session);
        ensure!(
            catalog(&mut read, database)? == capture.ids
                && year_offset(&mut read)? == capture.offset,
            "MSSQL existing extension relation or date identity changed"
        );
        layout(&mut read)?;
        layout_for(&mut read, true)?;
        ensure!(
            retained_except(&mut read, &counts, RETAINED_EXCLUSIONS)? == capture.protected
                && physical(&mut read, true, &capture.markers, counts["ConfigCAS"])? == capture.cas
                && physical(&mut read, false, &capture.markers, counts["ConfigCASSave"])?
                    == capture.stage,
            "MSSQL existing extension complete physical preimage changed"
        );
    }
    crate::cancel::check()?;
    let clock = if selected.changed() {
        let value = SessionReader(session).single("SELECT CONVERT(nvarchar(19),CONVERT(datetime2(0),DATEADD(year,@P1,SYSUTCDATETIME())),126)",
            &[SqlParam::I32(capture.offset)],1)?.text(0)?.to_owned();
        super::super::sql::validate_clock(&value, b'T')?;
        value
    } else {
        String::new()
    };
    let (expected_cas, expected_stage) = expected_postimage(capture, selected, version, &clock)?;
    let mut expected_registry = capture.registry.clone();
    let mut new_cas = 0usize;
    if selected.changed() {
        let before = capture
            .registry
            .get(&selected.id)
            .context("selected registry row missing")?;
        let Epoch::Ms(previous) = before.epoch else {
            anyhow::bail!("unclassified MSSQL registry epoch")
        };
        let blob = plan_existing_content_publication(
            &before.blob,
            previous,
            selected.old_digest,
            selected.new_digest,
            &selected.old_version,
            &selected.new_version,
        )?;
        let marker = activation::mssql_final_marker(selected.id);
        {
            let mut read = SessionReader(session);
            for (key, row) in &expected_cas {
                crate::cancel::check()?;
                if let Some(old) = capture.cas.get(key) {
                    if old != row {
                        ensure!(
                            row.name == marker && row.part == 0 && row.bytes.is_empty(),
                            "unclassified retained CAS change"
                        );
                        let receipt = read.single("UPDATE dbo.ConfigCAS SET Modified=CONVERT(datetime2(0),@P2,126) OUTPUT CONVERT(varbinary(256),inserted.FileName) WHERE CONVERT(varbinary(256),FileName)=@P1 AND PartNo=0 AND Attributes=0 AND DataSize=0 AND DATALENGTH(BinaryData)=0",
                            &[SqlParam::Binary(&encoded_name(&marker)),SqlParam::Text(&clock)],1)?;
                        exact_filename(&receipt, &marker)?;
                    }
                } else {
                    insert_cas(&mut read, row)?;
                    if row.name != marker {
                        new_cas += 1;
                    }
                }
            }
        }
        let returned=session.query_rows("UPDATE dbo._ExtensionsInfo SET _ExtensionZippedInfo=@P3,_UpdateTime=CONVERT(datetime2(0),@P5,126) OUTPUT CONVERT(varbinary(max),inserted._Version) WHERE _IDRRef=@P1 AND _Version=@P2 AND DATALENGTH(_ExtensionZippedInfo)=DATALENGTH(@P4) AND _ExtensionZippedInfo=@P4",
            &[SqlParam::Binary(&selected.id),SqlParam::Binary(&previous),SqlParam::Binary(&blob),SqlParam::Binary(&before.blob),SqlParam::Text(&clock)])?;
        let [receipt] = returned.as_slice() else {
            anyhow::bail!("MSSQL registry publication did not return one row")
        };
        ensure!(
            receipt.values.len() == 1,
            "invalid MSSQL registry publication receipt"
        );
        let next: [u8; 8] = receipt
            .binary(0)?
            .try_into()
            .context("invalid MSSQL registry post-publication epoch")?;
        ensure!(
            next > previous,
            "MSSQL registry publication epoch did not advance"
        );
        let row = expected_registry
            .get_mut(&selected.id)
            .context("selected registry postimage missing")?;
        row.blob = blob;
        row.epoch = Epoch::Ms(next);
        row.update_time = clock.clone();
        require_postimage(&capture.registry, &sql_rows(session)?, row.clone())?;
    }
    {
        let mut read = SessionReader(session);
        for name in &selected.physical_names {
            crate::cancel::check()?;
            let receipt = read.single("DELETE dbo.ConfigCASSave OUTPUT CONVERT(varbinary(256),deleted.FileName) WHERE CONVERT(varbinary(256),FileName)=@P1 AND PartNo=0",
                &[SqlParam::Binary(&encoded_name(name))],1)?;
            exact_filename(&receipt, name)?;
        }
        layout(&mut read)?;
        layout_for(&mut read, true)?;
        ensure!(
            catalog(&mut read, database)? == capture.ids
                && year_offset(&mut read)? == capture.offset
                && retained_except(&mut read, &counts, RETAINED_EXCLUSIONS)? == capture.protected
                && physical(&mut read, true, &capture.markers, expected_cas.len() as u64)?
                    == expected_cas
                && physical(
                    &mut read,
                    false,
                    &capture.markers,
                    expected_stage.len() as u64
                )? == expected_stage,
            "MSSQL existing extension complete physical postimage differs"
        );
    }
    ensure!(
        sql_rows(session)? == expected_registry,
        "MSSQL existing extension registry postimage differs"
    );
    let mut post_counts = counts.clone();
    post_counts.insert("ConfigCAS", expected_cas.len() as u64);
    post_counts.insert("ConfigCASSave", expected_stage.len() as u64);
    mssql_settled_for_activation(session, &post_counts)?;
    ensure!(
        session.query_rows(&gate, &[])?.is_empty(),
        "unexpected final exclusive session gate receipt"
    );
    crate::cancel::check()?;
    Ok(activation::Report::published(
        name,
        selected.changed(),
        selected.physical_names.len(),
        new_cas,
        None,
    ))
}

pub(in crate::dropin::extension_bundle_import) fn apply_existing(
    common: &Common,
    config: &ConnectionConfig,
    name: &str,
    version: Version,
    temporary: Option<&Path>,
) -> Result<activation::Report> {
    let database = &config.db_name;
    let captured = with_mssql_extension_stage_reader(common, config, |sql, counts| {
        capture_existing(sql, counts, database, name, version, temporary)
    })?;
    if captured.selected.is_none() {
        return Ok(activation::Report::no_op(name));
    }
    let server = crate::dropin::sql_server_name(&config.db_server);
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        trust_server_certificate: common.trust_server_certificate
            || config.trust_server_certificate,
    })?;
    let client = sql
        .client()
        .context("ordinary extension apply requires own built-in SQL Server client")?;
    publish_existing(client, database, &captured, name, version)
}

fn publish_existing(
    client: &dyn SqlClient,
    database: &str,
    captured: &ExistingCapture,
    name: &str,
    version: Version,
) -> Result<activation::Report> {
    let quoted = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    let work = format!(
        "USE {quoted}; SET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; BEGIN TRANSACTION;"
    );
    let mut report = None;
    client.run_script_with_precommit_guarded(
        &work,
        ScriptVariables::Refuse,
        &mut || crate::cancel::check().map_err(Into::into),
        &mut |session| {
            report = Some(apply_held(session, database, captured, name, version)?);
            Ok(())
        },
    )?;
    report.context("missing confirmed MSSQL existing extension publication receipt")
}
