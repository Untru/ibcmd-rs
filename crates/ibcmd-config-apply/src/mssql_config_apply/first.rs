//! A genuine first publication, without inventing an active generation.
//!
//! Configuration semantics come from the portable planner. This adapter owns
//! SQL Server locks, physical DDL, publication, verification and recovery.

pub(super) mod catalog;
mod layout;
mod recovery;

use std::{borrow::Cow, collections::BTreeMap, fmt::Write as _, fs, io::Write as _, path::Path};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    extension::assert_structure,
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    schema::{
        PhysicalTable, SqlType, create_first_publication_table_sql, create_index_sql,
        mssql_publication::first_core_lock_transition_required,
    },
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use sha2::{Digest, Sha256};

use crate::{
    portable::{self, PublicationPlan},
    snapshot::{
        self, ConfigurationSnapshot, StoredRow, StoredTimestamp,
        repair::{
            Disposition, classify,
            pending_files::{PendingFiles, project_pending_files},
            without_prepublication_clones,
        },
    },
    sql::SqlClient,
};

use super::{
    ConfigApplyOptions, ConfigApplyPlan, ConfigApplyReport, Exclusivity, RecoveryBlobs,
    StageSummary,
    model::{self, RowMeta, hex_lower, hex_upper, quote_ident, quote_string},
    objects, registrations, removals,
    sqlgen::code,
};

pub(super) struct FirstPublication {
    source: ConfigurationSnapshot,
    publication: PublicationPlan,
    layout: layout::Layout,
    offset: Option<i64>,
}

/// Plan on the logical prepared image, but retain its exact physical raw
/// source for transaction guards and recovery. An all-.new name inventory
/// alone is never sufficient to identify a resumable generation.
fn project_resume(
    source: &ConfigurationSnapshot,
) -> Result<(Cow<'_, ConfigurationSnapshot>, Option<PendingFiles>)> {
    if source.active.is_empty() {
        return Ok((Cow::Borrowed(source), None));
    }
    let settled = matches!(classify(source)?, Disposition::Settled);
    ensure!(
        settled,
        "configuration must be repaired before continuation"
    );
    super::repair::require_core_schema(source)?;
    let mut projected = source.clone();
    projected.active = without_prepublication_clones(source)?;
    ensure!(
        projected.active.is_empty()
            && !projected.staged.is_empty()
            && source.active.len() == projected.staged.len(),
        "unclassified first-publication clones"
    );
    let pending = project_pending_files(source, &mut projected)?;
    Ok((Cow::Owned(projected), Some(pending)))
}

pub(super) fn plan(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    mut report: ConfigApplyReport,
    staged: Vec<RowMeta>,
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
) -> Result<ConfigApplyPlan> {
    layout::require_empty_extensions(client, &options.database)?;
    let source = snapshot::mssql::read(client, &options.database)?;
    let (projected, pending) = project_resume(&source)?;
    let db = quote_ident(&options.database)?;
    let offsets = client.query_rows(&format!("SELECT Offset FROM {db}.dbo._YearOffset"), &[])?;
    ensure!(offsets.len() <= 1, "_YearOffset contains more than one row");
    let offset = offsets.first().map(|r| r.i64(0)).transpose()?;
    let offset_value = offset.unwrap_or(0);
    let clock = client.query_rows(&format!("DECLARE @ibcmd817_clock datetime2(0)=CONVERT(datetime2(0), SYSDATETIME()); SELECT CONVERT(varchar(33), DATEADD(year, {offset_value}, @ibcmd817_clock),126), CONVERT(varchar(33), @ibcmd817_clock,126)"), &[])?;
    ensure!(clock.len() == 1, "publication clock did not return one row");
    let now = StoredTimestamp::SqlServer(clock[0].text(0)?.to_owned());
    let logical_clock = InitialDateTime::from_sql_clock(clock[0].text(1)?)?;
    let profile = match options.platform_profile {
        crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1150
        | crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1529 => {
            BootstrapProfile::Platform85
        }
        _ => BootstrapProfile::Platform83,
    };
    let publication = portable::plan_first_with_empty_extension_store(
        &projected,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        &now,
        Some(logical_clock),
    )?;
    publication.require_no_structural_operations()?;
    if let Some(pending) = pending {
        pending.require_plan(&publication)?;
    }
    drop(projected);
    let layout = layout::Layout::read(
        client,
        &options.database,
        storage,
        first_core_lock_transition_required(publication.created_tables().len()),
    )?;
    let script = render(&source, &publication, options, offset, &layout)?;
    let sha = hex_lower(&Sha256::digest(script.as_bytes()));
    report.script_sha256 = Some(sha.clone());
    report.recovery_token = Some(sha[..16].to_owned());
    report.new_generation = Some(publication.generation().to_string());
    let mut summary = StageSummary {
        rows: source.staged.len(),
        bytes: 0,
        descriptors: 0,
        bodies: 0,
        service_rows: 0,
        new_rows: 0,
        identical_rows: 0,
        replaced_rows: 0,
        replaced_parts_dropped: 0,
        consumed_rows: 0,
    };
    for row in &source.staged {
        summary.bytes = summary
            .bytes
            .checked_add(i64::try_from(row.bytes.len())?)
            .context("stage byte count overflow")?;
        if row.name.eq_ignore_ascii_case("deleted") {
            summary.consumed_rows += 1;
        } else {
            summary.new_rows += 1;
            match model::classify_name(&row.name) {
                model::RowName::Descriptor(_) => summary.descriptors += 1,
                model::RowName::Body { .. } => summary.bodies += 1,
                model::RowName::Service(_) => summary.service_rows += 1,
                model::RowName::Other => {}
            }
        }
    }
    report.stage = Some(summary);
    report.tables_touched = [
        "Config",
        "ConfigSave",
        "Params",
        "Files",
        "DBSchema",
        "SchemaStorage",
    ]
    .map(str::to_owned)
    .to_vec();
    report
        .tables_touched
        .extend(publication.created_tables().iter().map(|t| t.name.clone()));
    report.tables_touched.extend(
        publication
            .existing_initial_rows()
            .iter()
            .map(|group| group.table().to_owned()),
    );
    for table in layout.changed_core_tables() {
        if !report
            .tables_touched
            .iter()
            .any(|name| name.eq_ignore_ascii_case(table))
        {
            report.tables_touched.push(table.to_owned());
        }
    }
    report.not_written.extend(
        publication
            .preserved_platform_state()
            .iter()
            .map(|s| (*s).to_owned()),
    );
    Ok(ConfigApplyPlan {
        report,
        script: Some(script),
        inputs: None,
        staged,
        replaced: Vec::new(),
        mobile_versions_before: None,
        new: objects::NewObjects::default(),
        registration: registrations::RegistrationPlan::default(),
        removals: removals::Removals::default(),
        first: Some(FirstPublication {
            source,
            publication,
            layout,
            offset,
        }),
        bound_special_rows: None,
    })
}

pub(super) fn identifier(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 128
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !name.as_bytes()[0].is_ascii_digit(),
        "invalid generated SQL identifier {name:?}"
    );
    Ok(())
}

fn initial_value(sql: &mut String, value: &InitialValue, year_offset: i64) -> Result<()> {
    match value {
        InitialValue::Reference(bytes)
        | InitialValue::Binary16(bytes)
        | InitialValue::GeneratedBinary16(bytes) => write!(sql, "0x{}", hex_upper(bytes))?,
        InitialValue::UnsignedDecimal(number) => write!(sql, "{number}")?,
        InitialValue::ZeroDecimal => sql.push('0'),
        InitialValue::Boolean(value) => sql.push_str(if *value { "0x01" } else { "0x00" }),
        InitialValue::EmptyString | InitialValue::EmptyFixedString => sql.push_str("N''"),
        InitialValue::Text(value) => {
            let encoded = value
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            write!(sql, "CONVERT(nvarchar(max),0x{})", hex_upper(&encoded))?;
        }
        InitialValue::Blob(value) => write!(sql, "0x{}", hex_upper(value))?,
        InitialValue::ZeroReferenceType => sql.push_str("0x00000000"),
        InitialValue::UndefinedValueStorage => write!(
            sql,
            "0x{}",
            hex_upper(ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES)
        )?,
        InitialValue::DateTime(value) => {
            write!(sql, "CONVERT(datetime2(0),N'{}',126)", value.sql_text())?
        }
        InitialValue::LogicalDateTime(value) => write!(
            sql,
            "CONVERT(datetime2(0),N'{}',126)",
            value.with_year_offset(year_offset)?.sql_text()
        )?,
        InitialValue::EmptyDateTime => {
            let year = year_offset
                .checked_add(1)
                .filter(|year| (1..=9999).contains(year))
                .context("empty date is outside SQL Server calendar")?;
            write!(sql, "CONVERT(datetime2(0),N'{year:04}-01-01T00:00:00',126)")?;
        }
        InitialValue::UndefinedType => sql.push_str("0x01"),
        InitialValue::ConstantRecordKey => sql.push_str(&format!(
            "0x{}",
            hex_upper(ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES)
        )),
        InitialValue::InitialRowVersion => {
            anyhow::bail!("SQL Server initial rowversion must be assigned by the server")
        }
    }
    Ok(())
}

pub(super) fn insert_initial_records(
    sql: &mut String,
    group: &InitialTableRows,
    year_offset: i64,
) -> Result<()> {
    group.validate(group.definition())?;
    identifier(group.table())?;
    let explicit = group
        .columns()
        .iter()
        .enumerate()
        .filter(|(_, column)| column.sql_type != SqlType::Timestamp)
        .collect::<Vec<_>>();
    ensure!(
        !explicit.is_empty(),
        "initial record has no explicit columns"
    );
    let mut prefix = format!("INSERT INTO dbo.{} (", group.table());
    for (index, (_, column)) in explicit.iter().enumerate() {
        identifier(&column.name)?;
        if index != 0 {
            prefix.push(',');
        }
        prefix.push_str(&column.name);
    }
    prefix.push_str(") VALUES(");
    for row in group.rows() {
        crate::cancel::check()?;
        sql.push_str(&prefix);
        for (index, (position, _)) in explicit.iter().enumerate() {
            if index != 0 {
                sql.push(',');
            }
            initial_value(sql, &row[*position], year_offset)?;
        }
        sql.push_str(");\n");
    }
    Ok(())
}

/// Keep exact physical definitions and complete row postimages under the
/// same transaction-held lock, including the empty legacy first plan.
pub(super) fn assert_initial_records(
    sql: &mut String,
    table: &PhysicalTable,
    group: Option<&InitialTableRows>,
    recovery: bool,
    captured_version: Option<&[u8; 8]>,
    year_offset: i64,
) -> Result<()> {
    identifier(&table.name)?;
    if let Some(group) = group {
        group.validate(table)?;
    }
    let expects_version = group.is_some_and(|group| {
        group
            .columns()
            .iter()
            .any(|column| column.sql_type == SqlType::Timestamp)
    });
    ensure!(
        captured_version.is_some() == (recovery && expects_version),
        "initial rowversion recovery proof is missing or unexpected"
    );
    let count = group.map_or(0, |group| group.rows().len());
    let mismatch = if recovery {
        "recovery would discard changed application records"
    } else {
        "first publication table differs from initial records"
    };
    // Acquire the table lock before reading the catalog and keep it until
    // commit. No service/configuration recovery writes precede these checks.
    writeln!(
        sql,
        "IF (SELECT COUNT_BIG(*) FROM dbo.{} WITH(TABLOCKX,HOLDLOCK))<>{count} THROW 57304,'{mismatch}',1;",
        table.name
    )?;
    assert_structure(sql, table, "");
    if table.inline_pk.is_some() {
        writeln!(
            sql,
            "IF NOT EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{}',N'U') AND is_primary_key=1 AND type=1 AND is_unique=1 AND allow_page_locks=0 AND allow_row_locks=1) THROW 57304,'generated clustered primary index lock options differ from native first publication',1;",
            table.name
        )?;
    }
    if let Some(group) = group {
        let mut ordered = Vec::new();
        ordered.try_reserve_exact(group.rows().len())?;
        ordered.extend(group.rows());
        ordered.sort_unstable();
        for identical in ordered.chunk_by(|left, right| left == right) {
            crate::cancel::check()?;
            let row = identical[0];
            write!(
                sql,
                "IF (SELECT COUNT_BIG(*) FROM dbo.{} WHERE ",
                table.name
            )?;
            for (index, (column, value)) in group.columns().iter().zip(row).enumerate() {
                identifier(&column.name)?;
                if index != 0 {
                    sql.push_str(" AND ");
                }
                match value {
                    InitialValue::InitialRowVersion if recovery => {
                        write!(
                            sql,
                            "{}=0x{}",
                            column.name,
                            hex_upper(
                                captured_version.context("missing exact initial rowversion")?
                            )
                        )?;
                    }
                    InitialValue::InitialRowVersion => {
                        // The assigned token is captured by the transaction's
                        // precommit callback; executable recovery uses it exactly.
                        write!(sql, "{}<>0x0000000000000000", column.name)?;
                    }
                    InitialValue::EmptyString => {
                        // SQL Server pads comparison operands; an all-space
                        // string must not pass the empty-string postcondition.
                        write!(sql, "DATALENGTH({})=0", column.name)?;
                    }
                    InitialValue::Text(value) => {
                        let encoded = value
                            .encode_utf16()
                            .flat_map(u16::to_le_bytes)
                            .collect::<Vec<_>>();
                        write!(
                            sql,
                            "DATALENGTH({})={} AND CONVERT(varbinary(max),{})=0x{}",
                            column.name,
                            encoded.len(),
                            column.name,
                            hex_upper(&encoded)
                        )?;
                    }
                    InitialValue::Blob(value) => {
                        write!(
                            sql,
                            "DATALENGTH({})={} AND CONVERT(varbinary(max),{})=0x{}",
                            column.name,
                            value.len(),
                            column.name,
                            hex_upper(value)
                        )?;
                    }
                    InitialValue::EmptyFixedString => {
                        let SqlType::NChar(width) = column.sql_type else {
                            anyhow::bail!("fixed string seed shape changed");
                        };
                        write!(
                            sql,
                            "CONVERT(varbinary(max),{})=CONVERT(varbinary(max),REPLICATE(CONVERT(nvarchar(max),N' '),{width}))",
                            column.name
                        )?;
                    }
                    _ => {
                        write!(sql, "{}=", column.name)?;
                        initial_value(sql, value, year_offset)?;
                    }
                }
            }
            writeln!(sql, ")<>{} THROW 57304,'{mismatch}',1;", identical.len())?;
        }
    }
    Ok(())
}

/// Capture the assigned database token after the complete row postcondition
/// has acquired the relation lock, on the same precommit SQL session.
fn capture_initial_versions(
    session: &mut dyn crate::sql::SqlSession,
    plan: &PublicationPlan,
) -> Result<BTreeMap<String, [u8; 8]>> {
    let mut versions = BTreeMap::new();
    for group in plan.initial_rows() {
        group.validate(group.definition())?;
        let Some(column) = group
            .columns()
            .iter()
            .find(|column| column.sql_type == SqlType::Timestamp)
        else {
            continue;
        };
        let rows = session.query_rows(
            &format!(
                "SELECT CONVERT(binary(8),{}) FROM dbo.{} WITH(TABLOCKX,HOLDLOCK)",
                quote_ident(&column.name)?,
                quote_ident(group.table())?
            ),
            &[],
        )?;
        ensure!(
            rows.len() == 1,
            "initial rowversion proof has wrong cardinality"
        );
        let token: [u8; 8] = rows[0]
            .binary(0)?
            .try_into()
            .context("initial rowversion proof has wrong width")?;
        ensure!(token != [0; 8], "empty initial rowversion token");
        ensure!(
            versions.insert(group.table().to_owned(), token).is_none(),
            "duplicate initial rowversion proof"
        );
    }
    Ok(versions)
}

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    let StoredTimestamp::SqlServer(value) = value else {
        anyhow::bail!("SQL Server publication requires SQL Server timestamps")
    };
    ensure!(
        value.len() <= 33 && !value.contains('\0'),
        "invalid SQL timestamp"
    );
    Ok(format!(
        "CONVERT(datetime2(0),N'{}',126)",
        quote_string(value)
    ))
}

fn insert_rows(sql: &mut String, table: &str, rows: &[StoredRow]) -> Result<()> {
    for row in rows {
        let attr = i16::from_le_bytes(u16::try_from(row.attributes)?.to_le_bytes());
        let part = i32::try_from(row.part)?;
        let size = i64::try_from(row.data_size)?;
        writeln!(sql, "INSERT INTO dbo.{table} (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) VALUES (N'{}',{},{},{attr},{size},0x{},{part});", quote_string(&row.name), timestamp(&row.creation)?, timestamp(&row.modified)?, hex_upper(&row.bytes)).unwrap();
    }
    Ok(())
}

pub(super) fn services(
    sql: &mut String,
    table: &str,
    before: &[StoredRow],
    after: &[StoredRow],
) -> Result<()> {
    let names: std::collections::BTreeSet<_> = after
        .iter()
        .filter(|r| !before.contains(r))
        .chain(before.iter().filter(|r| !after.contains(r)))
        .map(|r| r.name.to_lowercase())
        .collect();
    for name in names {
        // The raw preimage guard binds every physical part, including exact
        // spelling. Delete only names present in that preimage. The reverse
        // diff is needed for native temporary Files aliases with no postimage.
        let old_names = before
            .iter()
            .filter(|r| r.name.to_lowercase() == name)
            .map(|r| r.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        for old_name in old_names {
            writeln!(
                sql,
                "DELETE FROM dbo.{table} WHERE FileName COLLATE Latin1_General_100_BIN2=N'{}';",
                quote_string(old_name)
            )
            .unwrap();
        }
        let rows = after
            .iter()
            .filter(|r| r.name.to_lowercase() == name)
            .cloned()
            .collect::<Vec<_>>();
        insert_rows(sql, table, &rows)?;
    }
    Ok(())
}

fn schema(sql: &mut String, value: &ConfigurationSnapshot) {
    writeln!(
        sql,
        "UPDATE dbo.DBSchema SET SerializedData=0x{};",
        hex_upper(&value.published_schema)
    )
    .unwrap();
    for state in &value.schema_storage {
        writeln!(sql, "UPDATE dbo.SchemaStorage SET Status={},CurrentSchema=0x{},NewGenCreated=0x{},NewGenDropped=0x{} WHERE SchemaID={};", state.status, hex_upper(&state.current_schema), hex_upper(&state.new_generation_created), hex_upper(&state.new_generation_dropped), state.id).unwrap();
    }
}

pub(super) fn assert_snapshot(sql: &mut String, value: &ConfigurationSnapshot) -> Result<()> {
    // Its declarations have their own scope; the transaction/locks remain
    // the caller's, including postconditions before COMMIT or ROLLBACK.
    writeln!(
        sql,
        "EXEC sys.sp_executesql N'{}';",
        quote_string(&snapshot::mssql::guard_sql(value)?)
    )
    .unwrap();
    Ok(())
}

/// Repair uses the same full persistent-catalog projection and callback
/// admission as first publication, before touching a pending generation.
pub(super) fn repair_catalog_proof(
    session: &mut dyn crate::sql::SqlSession,
    all: &[String],
    pending: &[String],
    core: &[String],
) -> Result<String> {
    session.query_rows(&catalog::callback_admission(all)?, &[])?;
    if !pending.is_empty() {
        catalog::GeneratedProof::capture(session, pending.to_vec())?;
    }
    let catalog = catalog::Catalog::read_session(session)?;
    let rows = session.query_rows(&catalog.query(core)?, &[])?;
    ensure!(
        rows.len() == 1 && rows[0].i64(1)? == i64::try_from(core.len())?,
        "incomplete ordinary catalog proof"
    );
    Ok(rows[0].text(0)?.to_owned())
}

/// A filtered or partially visible service table cannot prove a settled
/// state. Reuse the complete metadata/RLS/callback admission without
/// requiring a structural change or application graph.
pub(super) fn repair_storage_admission(
    session: &mut dyn crate::sql::SqlSession,
    names: &[String],
) -> Result<()> {
    session.query_rows(&catalog::callback_admission(names)?, &[])?;
    let catalog = catalog::Catalog::read_session(session)?;
    session.query_rows(&catalog.generated_admission(names)?, &[])?;
    let rows = session.query_rows(&catalog.query(names)?, &[])?;
    ensure!(
        rows.len() == 1 && rows[0].i64(1)? == i64::try_from(names.len())?,
        "configuration repair storage metadata is incomplete"
    );
    Ok(())
}

pub(super) fn repair_catalog_visibility_sql() -> &'static str {
    catalog::visibility_sql()
}

pub(super) fn repair_empty_extension_guard(sql: &mut String, offset: i64) {
    layout::assert_row_state(sql, Some(offset));
}

pub(super) fn transaction(database: &str) -> Result<String> {
    Ok(format!(
        "SET NOCOUNT ON;\nSET XACT_ABORT ON;\nSET LOCK_TIMEOUT 30000;\nUSE {};\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRY\nBEGIN TRANSACTION;\nDECLARE @ibcmd817_lock int;\nEXEC @ibcmd817_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @ibcmd817_lock<0 THROW {},'the config apply application lock is busy',1;\n",
        quote_ident(database)?,
        code::LOCK_BUSY
    ))
}

pub(super) fn finish(sql: &mut String, rehearse: bool) {
    sql.push_str(if rehearse {
        "ROLLBACK TRANSACTION;\n"
    } else {
        "COMMIT TRANSACTION;\n"
    });
    sql.push_str(
        "END TRY\nBEGIN CATCH\nIF @@TRANCOUNT>0 ROLLBACK TRANSACTION;\nTHROW;\nEND CATCH;\n",
    );
}

fn assert_exclusive(sql: &mut String, options: &ConfigApplyOptions) {
    if options.exclusivity == Exclusivity::SqlSessions {
        sql.push_str(&crate::mssql_platform_profile::session_visibility_gate(
            code::NO_VIEW_SERVER_STATE,
        ));
        writeln!(sql, "IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID() AND ISNULL(host_process_id,-1)<>{}{}) THROW {},'another session is connected to the database',1;",std::process::id(),crate::mssql_platform_profile::session_exemption(&options.own_ras_processes),code::OTHER_SESSIONS).unwrap();
    }
}

fn render(
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    options: &ConfigApplyOptions,
    offset: Option<i64>,
    layout: &layout::Layout,
) -> Result<String> {
    render_mode(source, plan, options, offset, layout, false)
}

fn initial_table_sql(table: &PhysicalTable) -> String {
    create_first_publication_table_sql(table, "")
}

fn render_mode(
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    options: &ConfigApplyOptions,
    offset: Option<i64>,
    layout: &layout::Layout,
    await_proof: bool,
) -> Result<String> {
    plan.require_no_structural_operations()?;
    let (projected, pending) = project_resume(source)?;
    plan.require_source(&projected)?;
    if let Some(pending) = &pending {
        pending.require_plan(plan)?;
    }
    ensure!(
        layout.has_core_transition()
            == first_core_lock_transition_required(plan.created_tables().len()),
        "core lock transition does not match the first physical relation inventory"
    );
    ensure!(
        projected.active.is_empty(),
        "first publication has an active configuration"
    );
    let mut sql = transaction(&options.database)?;
    assert_snapshot(&mut sql, source)?;
    if let Some(original) = &options.source_preimages {
        sql.push_str(&original.precondition_sql(&options.database)?);
    }
    assert_exclusive(&mut sql, options);
    layout::assert_row_state(&mut sql, offset);
    sql.push_str(&layout.guard_sql());
    if pending.is_some() {
        // A status-100 preparation must have no unpublished physical NG
        // tables or unrelated relations; this check precedes any DDL.
        sql.push_str(&super::repair::settled_core_census_guard()?);
        sql.push_str(&super::repair::lock_core_tables_sql()?);
        sql.push_str(&super::repair::core_catalog_guard_sql()?);
    }
    // Existing core seed targets have a different mutation contract from
    // generated relations. Lock and prove their empty preimage before DDL.
    for group in plan.existing_initial_rows() {
        assert_initial_records(
            &mut sql,
            group.definition(),
            None,
            false,
            None,
            offset.unwrap_or(0),
        )?;
    }
    layout.apply_core_options(&mut sql)?;
    for table in plan.created_tables() {
        identifier(&table.name)?;
        for column in &table.columns {
            identifier(&column.name)?;
            ensure!(
                !column.identity,
                "first publication cannot discard identity semantics"
            );
        }
        for index in &table.indexes {
            identifier(&index.name)?;
            for column in &index.columns {
                identifier(column)?;
            }
        }
        writeln!(sql, "IF OBJECT_ID(N'dbo.{}') IS NOT NULL THROW 57304,'first publication table already exists',1;", table.name).unwrap();
        sql.push_str(&initial_table_sql(table));
        sql.push('\n');
        for index in &table.indexes {
            sql.push_str(&create_index_sql(&table.name, index, ""));
            sql.push('\n');
        }
        if let Some(group) = plan.initial_rows_for(&table.name) {
            group.validate(table)?;
            insert_initial_records(&mut sql, group, offset.unwrap_or(0))?;
        }
    }
    for group in plan.existing_initial_rows() {
        insert_initial_records(&mut sql, group, offset.unwrap_or(0))?;
    }
    let output = plan.output();
    let now = output
        .active
        .first()
        .context("first publication has no configuration rows")?;
    if pending.is_some() {
        let suffix = ibcmd_restructure::service_cache::configuration_rows::PREPUBLICATION_SUFFIX;
        writeln!(sql,"DELETE dbo.Config WHERE RIGHT(FileName,{})=N'{}'; IF @@ROWCOUNT<>{} THROW 57304,'first prepublication clone census changed',1;",suffix.len(),quote_string(suffix),source.active.len()).unwrap();
    }
    writeln!(sql, "INSERT INTO dbo.Config (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,{},{},Attributes,DataSize,BinaryData,PartNo FROM dbo.ConfigSave WHERE FileName<>N'deleted';\nDELETE FROM dbo.ConfigSave;",timestamp(&now.creation)?, timestamp(&now.modified)?).unwrap();
    services(&mut sql, "Params", &source.params, &output.params)?;
    services(&mut sql, "Files", &source.files, &output.files)?;
    schema(&mut sql, output);
    for table in plan.created_tables() {
        assert_initial_records(
            &mut sql,
            table,
            plan.initial_rows_for(&table.name),
            false,
            None,
            offset.unwrap_or(0),
        )?;
    }
    for group in plan.existing_initial_rows() {
        assert_initial_records(
            &mut sql,
            group.definition(),
            Some(group),
            false,
            None,
            offset.unwrap_or(0),
        )?;
    }
    assert_snapshot(&mut sql, output)?;
    if await_proof {
        sql.push_str(
            "END TRY\nBEGIN CATCH\nIF @@TRANCOUNT>0 ROLLBACK TRANSACTION;\nTHROW;\nEND CATCH;\n",
        );
    } else {
        finish(&mut sql, options.rehearse);
    }
    Ok(sql)
}

impl FirstPublication {
    pub(super) fn write_recovery(
        &self,
        options: &ConfigApplyOptions,
        dir: &Path,
        token: &str,
    ) -> Result<()> {
        recovery::prepare(self, options, dir, token)
    }
    pub(super) fn execute(
        &self,
        client: &dyn SqlClient,
        options: &ConfigApplyOptions,
        dir: &Path,
        token: &str,
    ) -> Result<Option<String>> {
        let work = render_mode(
            &self.source,
            &self.publication,
            options,
            self.offset,
            &self.layout,
            true,
        )?;
        let mut before_commit = |session: &mut dyn crate::sql::SqlSession| -> Result<()> {
            crate::cancel::check()?;
            let names = self
                .publication
                .created_tables()
                .iter()
                .map(|t| t.name.clone())
                .collect();
            let proof = catalog::GeneratedProof::capture(session, names)?;
            let versions = capture_initial_versions(session, &self.publication)?;
            let core_postimage = self.layout.capture_postimage(session)?;
            recovery::seal(
                self,
                options,
                dir,
                token,
                &proof,
                &versions,
                &core_postimage,
            )?;
            crate::cancel::check()?;
            Ok(())
        };
        let receipt = client.run_script_with_precommit(
            &work,
            crate::sql::ScriptVariables::Refuse,
            &mut before_commit,
        )?;
        Ok(recovery::confirm(dir,&receipt).err().map(|e|format!("SQL transaction committed with a verified receipt, but writing its confirmation file failed: {e:#}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mssql_main_activation::{MainActivationRowSource, MainStorageRow},
        sql::SqlExec,
        test_scratch::TestScratch,
    };
    use std::{collections::BTreeSet, io::Read, path::PathBuf};

    #[test]
    fn logical_seed_date_uses_exact_database_year_offset_once() {
        let date =
            ibcmd_restructure::initial::InitialDateTime::new([3999, 11, 1, 0, 0, 0]).unwrap();
        let mut sql = String::new();
        initial_value(&mut sql, &InitialValue::LogicalDateTime(date), 2000).unwrap();
        assert_eq!(sql, "CONVERT(datetime2(0),N'5999-11-01T00:00:00',126)");
        sql.clear();
        initial_value(&mut sql, &InitialValue::DateTime(date), 2000).unwrap();
        assert_eq!(sql, "CONVERT(datetime2(0),N'3999-11-01T00:00:00',126)");
        sql.clear();
        assert!(initial_value(&mut sql, &InitialValue::LogicalDateTime(date), 6001).is_err());
        assert!(sql.is_empty());
    }

    #[derive(Debug)]
    struct UnusedActivation;
    impl MainActivationRowSource for UnusedActivation {
        fn fetch_rows(
            &self,
            _: &SqlExec,
            _: &str,
            _: &str,
            _: &BTreeSet<String>,
        ) -> Result<Vec<MainStorageRow>> {
            anyhow::bail!("first publication must not read an existing activation")
        }
    }

    fn fixture() -> (FirstPublication, ConfigApplyOptions, TestScratch) {
        let dir = TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-first-sql-{}", uuid::Uuid::new_v4())),
        );
        fs::create_dir(&dir).unwrap();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(dir.join("1Cv8.1CD"), bytes).unwrap();
        let mut session = ibcmd_filedb::open_for_write(&dir).unwrap();
        let mut source = snapshot::file::read(&mut session).unwrap().configuration;
        drop(session);
        source.staged = std::mem::take(&mut source.active);
        source
            .params
            .retain(|r| !r.name.ends_with(".si") && !r.name.eq_ignore_ascii_case("siVersions"));
        source
            .files
            .retain(|r| !r.name.eq_ignore_ascii_case("MobileVersions.dat"));
        let now = StoredTimestamp::SqlServer("4026-12-01T23:00:00".into());
        for row in source
            .staged
            .iter_mut()
            .chain(&mut source.params)
            .chain(&mut source.files)
        {
            row.creation = now.clone();
            row.modified = now.clone();
        }
        let publication =
            portable::plan_first(&source, &BootstrapOptions::default(), &now).unwrap();
        let options = ConfigApplyOptions::new(
            "ibcmd_first_test",
            crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1150,
            |_, _| anyhow::bail!("unused adoption reader"),
            &UnusedActivation,
        );
        (
            FirstPublication {
                source,
                publication,
                layout: layout::Layout::test_layout(),
                offset: Some(2000),
            },
            options,
            dir,
        )
    }

    #[test]
    fn resumed_first_publication_binds_clones_and_removes_only_proved_aliases() {
        use ibcmd_restructure::service_cache::{
            MOBILE_VERSIONS, configuration_rows::PREPUBLICATION_SUFFIX,
        };
        let (first, options, _scratch) = fixture();
        let mut base = first.source.clone();
        let schema =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
        let names =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
        base.published_schema = schema.to_vec();
        assert_eq!(base.schema_storage.len(), 1);
        base.schema_storage[0].current_schema = schema.to_vec();
        let registry = base
            .params
            .iter_mut()
            .find(|r| {
                r.name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::DB_NAMES)
            })
            .unwrap();
        registry.bytes = ibcmd_restructure::names::deflate(names).unwrap();
        registry.data_size = registry.bytes.len() as u64;
        let now = StoredTimestamp::SqlServer("4026-12-02T00:00:00".into());
        let native_preparation =
            portable::plan_first(&base, &BootstrapOptions::default(), &now).unwrap();
        let mut raw = base.clone();
        raw.active = raw
            .staged
            .iter()
            .cloned()
            .map(|mut r| {
                r.name.push_str(PREPUBLICATION_SUFFIX);
                r
            })
            .collect();
        let mut mobile = native_preparation
            .output()
            .files
            .iter()
            .find(|r| r.name == MOBILE_VERSIONS)
            .unwrap()
            .clone();
        mobile.name.push_str("NEW");
        raw.files.push(mobile.clone());
        let (projected, pending) = project_resume(&raw).unwrap();
        assert!(pending.is_some());
        assert_eq!(*projected, base);
        let planned = portable::plan_first(&projected, &BootstrapOptions::default(), &now).unwrap();
        let script = render(&raw, &planned, &options, first.offset, &first.layout).unwrap();
        let guard = script
            .find("snapshot guard requires a transaction")
            .unwrap();
        let census = script
            .find("unclassified first-publication physical table census")
            .unwrap();
        let delete = script
            .find("DELETE dbo.Config WHERE RIGHT(FileName")
            .unwrap();
        assert!(guard < census && census < delete);
        assert!(script.contains(&format!(
            "DELETE FROM dbo.Files WHERE FileName COLLATE Latin1_General_100_BIN2=N'{}'",
            mobile.name
        )));
        let mut corrupt = raw.clone();
        corrupt.active[0].attributes ^= 1;
        assert!(render(&corrupt, &planned, &options, first.offset, &first.layout).is_err());
        corrupt = raw.clone();
        corrupt.files.retain(|r| r.name != mobile.name);
        assert!(render(&corrupt, &planned, &options, first.offset, &first.layout).is_err());
        corrupt = raw;
        corrupt.schema_storage[0].status = 200;
        assert!(render(&corrupt, &planned, &options, first.offset, &first.layout).is_err());
    }

    #[test]
    fn first_publication_matches_native_core_and_inline_primary_lock_options() {
        let (first, options, _scratch) = fixture();
        let rendered = render(
            &first.source,
            &first.publication,
            &options,
            first.offset,
            &first.layout,
        )
        .unwrap();
        assert!(first.publication.created_tables().is_empty());
        assert!(!first_core_lock_transition_required(0));
        assert!(first_core_lock_transition_required(1));
        assert!(!rendered.contains("SET (LOCK_ESCALATION = DISABLE)"));
        assert!(!rendered.contains("SET (ALLOW_PAGE_LOCKS = OFF)"));
        let transition = layout::Layout::test_layout_with_core_transition();
        // A descriptor-only publication cannot be given a physical lock
        // transition even by the caller; it must follow the actual relation
        // inventory of the complete portable plan.
        assert!(
            render(
                &first.source,
                &first.publication,
                &options,
                first.offset,
                &transition
            )
            .is_err()
        );
        let mut rendered = String::new();
        transition.apply_core_options(&mut rendered).unwrap();
        // Native first application changes ten existing core tables, with
        // seven named clustered FileName/PartNo primary keys. Empty create
        // and staging retain the original options.
        for table in [
            "_YearOffset",
            "Config",
            "ConfigCAS",
            "ConfigCASSave",
            "ConfigSave",
            "DBSchema",
            "DepotFiles",
            "Files",
            "IBVersion",
            "Params",
        ] {
            assert!(
                rendered.contains(&format!(
                    "ALTER TABLE dbo.[{table}] SET (LOCK_ESCALATION = DISABLE)"
                )),
                "missing native first core lock escalation transition for {table}"
            );
        }
        for table in [
            "Config",
            "ConfigCAS",
            "ConfigCASSave",
            "ConfigSave",
            "DepotFiles",
            "Files",
            "Params",
        ] {
            assert!(
                rendered.contains(&format!(
                    "ALTER INDEX [ByNameNo_{table}] ON dbo.[{table}] SET (ALLOW_PAGE_LOCKS = OFF)"
                )),
                "missing native core primary index option for {table}"
            );
        }
        assert_eq!(
            rendered.matches("SET (LOCK_ESCALATION = DISABLE)").count(),
            10
        );
        assert_eq!(rendered.matches("SET (ALLOW_PAGE_LOCKS = OFF)").count(), 14);
        assert!(rendered.contains("ALTER INDEX [PK_test_SchemaStorage] ON dbo.[SchemaStorage] SET (ALLOW_PAGE_LOCKS = OFF)"));
        assert!(!rendered.contains("ALTER TABLE dbo.[SchemaStorage] SET (LOCK_ESCALATION"));
        let relation = ibcmd_restructure::initial::enumeration(53, &[[1; 16]]).unwrap();
        assert!(
            initial_table_sql(relation.records.definition())
                .contains("primary key WITH (ALLOW_PAGE_LOCKS = OFF, ALLOW_ROW_LOCKS = ON)"),
            "new inline PK must use measured native final options"
        );
        let mut restored = String::new();
        transition.restore_core_options(&mut restored).unwrap();
        assert_eq!(
            restored.matches("SET (LOCK_ESCALATION = TABLE)").count(),
            10
        );
        assert_eq!(restored.matches("SET (ALLOW_PAGE_LOCKS = ON)").count(), 14);
        let post = transition.test_postimage();
        let guard = transition.recovery_guard_sql(&post);
        assert!(guard.contains(post.digest()));
        // The source digest is not the recovery postcondition, even when
        // the physical structure rather than row data alone changed.
        assert!(guard.contains(&format!("Digest=''{}''", post.digest())));
    }

    #[test]
    fn recovery_without_transaction_held_catalog_proof_is_not_executable() {
        let (first, options, scratch) = fixture();
        let directory = scratch.join("unverified-recovery");
        first
            .write_recovery(&options, &directory, "unverified-first")
            .unwrap();
        assert!(
            !directory.join("restore.sql").exists(),
            "an executable recovery was published without transaction-held physical generation proof"
        );
    }

    #[test]
    fn recovery_rechecks_locked_offset_and_empty_extension_rows_before_any_write() {
        let (mut first, options, scratch) = fixture();
        for (offset, name, expected) in [
            (
                Some(2000),
                "present",
                "IF (SELECT COUNT_BIG(*) FROM dbo._YearOffset)<>1 OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset=2000)",
            ),
            (
                None,
                "absent",
                "IF (SELECT COUNT_BIG(*) FROM dbo._YearOffset)<>0",
            ),
        ] {
            first.offset = offset;
            let dir = scratch.join(name);
            first
                .write_recovery(&options, &dir, "row-state-contract")
                .unwrap();
            let proof = catalog::GeneratedProof {
                digest: "a".repeat(64),
                names: first
                    .publication
                    .created_tables()
                    .iter()
                    .map(|t| t.name.clone())
                    .collect(),
                query: "SELECT REPLICATE('a',64),0".into(),
            };
            recovery::seal(
                &first,
                &options,
                &dir,
                "row-state-contract",
                &proof,
                &BTreeMap::new(),
                &first.layout.test_postimage(),
            )
            .unwrap();
            let restore = fs::read_to_string(dir.join("restore.sql")).unwrap();
            let first_write = restore.find("DELETE FROM dbo.Config;").unwrap();
            let check = restore.find(expected).expect(
                "destructive recovery lacks the exact transaction-held YearOffset row-state guard",
            );
            assert!(check < first_write);
            assert!(
                restore[..check].contains("Offset FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK)")
            );
            for table in layout::EXTENSION_TABLES {
                let absence = format!("IF OBJECT_ID(N'dbo.{table}',N'U') IS NULL THROW 57304");
                assert!(
                    restore.find(&absence).is_some_and(|at| at < first_write),
                    "missing physical CAS preimage existence check: {table}"
                );
                let expected = format!(
                    "IF EXISTS(SELECT 1 FROM dbo.{table}) THROW 57304,'first publication found existing extension state'"
                );
                assert!(
                    restore.find(&expected).is_some_and(|at| at < first_write),
                    "missing locked empty extension precondition: {table}"
                );
            }
        }
    }

    #[test]
    fn generated_records_have_complete_transaction_held_postconditions() {
        let ids = [[0x22; 16], [0x11; 16]];
        let rows = ibcmd_restructure::initial::enumeration(53, &ids)
            .unwrap()
            .records;
        let mut insert = String::new();
        insert_initial_records(&mut insert, &rows, 0).unwrap();
        assert_eq!(
            insert,
            concat!(
                "INSERT INTO dbo._Enum53 (_IDRRef,_EnumOrder) VALUES(0x22222222222222222222222222222222,0);\n",
                "INSERT INTO dbo._Enum53 (_IDRRef,_EnumOrder) VALUES(0x11111111111111111111111111111111,1);\n"
            )
        );
        let mut restore = String::new();
        assert_initial_records(&mut restore, rows.definition(), Some(&rows), true, None, 0)
            .unwrap();
        assert!(
            restore.starts_with(
                "IF (SELECT COUNT_BIG(*) FROM dbo._Enum53 WITH(TABLOCKX,HOLDLOCK))<>2"
            )
        );
        assert!(
            restore
                .contains("WHERE _IDRRef=0x22222222222222222222222222222222 AND _EnumOrder=0)<>1")
        );
        assert!(
            restore
                .contains("WHERE _IDRRef=0x11111111111111111111111111111111 AND _EnumOrder=1)<>1")
        );
        let mut empty = String::new();
        assert_initial_records(&mut empty, rows.definition(), None, true, None, 0).unwrap();
        assert!(
            empty.starts_with(
                "IF (SELECT COUNT_BIG(*) FROM dbo._Enum53 WITH(TABLOCKX,HOLDLOCK))<>0"
            )
        );
        assert!(!empty.contains("WHERE _IDRRef="));
        let mut drift = rows.definition().clone();
        drift.name.push_str("NG");
        assert!(
            assert_initial_records(&mut String::new(), &drift, Some(&rows), true, None, 0).is_err()
        );
    }

    #[test]
    fn source_drift_refuses_rendering_and_rehearsal_keeps_postconditions() {
        let (first, mut options, _scratch) = fixture();
        let mut changed = first.source.clone();
        changed.staged[0].attributes ^= 1;
        assert!(
            render(
                &changed,
                &first.publication,
                &options,
                Some(2000),
                &first.layout
            )
            .is_err()
        );
        options.rehearse = true;
        let script = render(
            &first.source,
            &first.publication,
            &options,
            Some(2000),
            &first.layout,
        )
        .unwrap();
        assert_eq!(
            script
                .matches("snapshot guard requires a transaction")
                .count(),
            2
        );
        assert!(script.contains("_YearOffset changed since the plan was made"));
        assert!(script.contains("first publication found existing extension state"));
        assert!(!script.contains("COMMIT TRANSACTION"));
        assert!(script.contains("DELETE FROM dbo.ConfigSave;"));
        assert!(script.contains("ROLLBACK TRANSACTION;\nEND TRY"));
    }

    #[test]
    fn recovery_preimages_are_complete_and_never_overwrite_an_earlier_artifact() {
        let (first, mut options, scratch) = fixture();
        let directory = scratch.join("recovery");
        first
            .write_recovery(&options, &directory, "first-test")
            .unwrap();
        let proof = catalog::GeneratedProof {
            digest: "a".repeat(64),
            names: first
                .publication
                .created_tables()
                .iter()
                .map(|t| t.name.clone())
                .collect(),
            query: "SELECT REPLICATE('a',64),0".into(),
        };
        recovery::seal(
            &first,
            &options,
            &directory,
            "first-test",
            &proof,
            &BTreeMap::new(),
            &first.layout.test_postimage(),
        )
        .unwrap();
        let restore = fs::read(directory.join("restore.sql")).unwrap();
        let manifest = fs::read(directory.join("manifest.json")).unwrap();
        assert!(
            first
                .write_recovery(&options, &directory, "second-test")
                .is_err()
        );
        assert_eq!(fs::read(directory.join("restore.sql")).unwrap(), restore);
        assert_eq!(fs::read(directory.join("manifest.json")).unwrap(), manifest);
        let script = String::from_utf8(restore).unwrap();
        assert_eq!(
            script.matches("INSERT INTO dbo.ConfigSave ").count(),
            first.source.staged.len()
        );
        assert!(script.contains("COMMIT TRANSACTION;"));
        options.recovery_blobs = RecoveryBlobs::None;
        let manifest_only = scratch.join("manifest-only");
        first
            .write_recovery(&options, &manifest_only, "no-bytes")
            .unwrap();
        assert!(!manifest_only.join("restore.sql").exists());
        assert!(manifest_only.join("pending.json").is_file());
        recovery::seal(
            &first,
            &options,
            &manifest_only,
            "no-bytes",
            &proof,
            &BTreeMap::new(),
            &first.layout.test_postimage(),
        )
        .unwrap();
        assert!(manifest_only.join("manifest.json").is_file());
        assert!(!manifest_only.join("restore.sql").exists());
    }

    #[test]
    fn current_node_insert_omits_server_version_and_recovery_requires_exact_postimage() {
        let group = ibcmd_restructure::initial::exchange_node(
            53,
            9,
            25,
            &[1; 16],
            &[2; 16],
            ibcmd_restructure::initial::InitialDateTime::new([4026, 12, 2, 10, 30, 0]).unwrap(),
        )
        .unwrap()
        .records;
        let mut sql = String::new();
        insert_initial_records(&mut sql, &group, 2000).unwrap();
        assert!(!sql.contains("_Version"));
        assert!(sql.contains("_Marked,_Code,_Description"));
        assert!(sql.contains("0x00,N'',N'',0,0,0x02020202020202020202020202020202,CONVERT(datetime2(0),N'4026-12-02T10:30:00',126)"));
        assert!(
            assert_initial_records(
                &mut String::new(),
                group.definition(),
                Some(&group),
                true,
                None,
                2000
            )
            .is_err()
        );
        let mut restore = String::new();
        assert_initial_records(
            &mut restore,
            group.definition(),
            Some(&group),
            true,
            Some(&[1, 2, 3, 4, 5, 6, 7, 8]),
            2000,
        )
        .unwrap();
        assert!(restore.contains("_Version=0x0102030405060708"));
        assert!(restore.contains("DATALENGTH(_Code)=0 AND DATALENGTH(_Description)=0"));
        assert!(!restore.contains("_Version<>0x0000000000000000"));
    }
}
