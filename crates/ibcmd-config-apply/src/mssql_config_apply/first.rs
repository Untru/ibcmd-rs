//! Portable SQL publication: genuine first and ordinary existing modules.
//!
//! Configuration semantics come from the portable planner. This adapter owns
//! SQL Server locks, physical DDL, publication, verification and recovery.

mod enum_order;
mod layout;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    io::Write as _,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    extension::{assert_new_structures, assert_structure},
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    schema::{Column, PhysicalTable, SqlType, create_index_sql, create_table_sql},
    service_cache::configuration_rows,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use enum_order::recovery::{EnumPlanning, EnumSealInputs, PreimageReceipt};

use crate::{
    portable::{self, ExistingStructuralBuild, PublicationPlan},
    snapshot::{self, ConfigurationSnapshot, StoredRow, StoredTimestamp},
    sql::SqlClient,
};

use super::{
    ConfigApplyOptions, ConfigApplyPlan, ConfigApplyReport, Exclusivity, RecoveryBlobs,
    StageSummary,
    model::{self, RowMeta, hex_lower, hex_upper, quote_ident, quote_string},
    objects, registrations, removals,
    sqlgen::code,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    First,
    ExistingModule,
    ExistingTemplateOmission,
    ExistingEnumOrder(ExistingStructuralBuild),
}

pub(super) struct PortablePublication {
    mode: Mode,
    source: ConfigurationSnapshot,
    publication: PublicationPlan,
    layout: layout::Layout,
    enum_seal: Option<EnumSealInputs>,
}

pub(super) fn plan(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    report: ConfigApplyReport,
    staged: Vec<RowMeta>,
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
) -> Result<ConfigApplyPlan> {
    plan_portable(client, options, report, staged, storage, Mode::First, None)
}

/// A refresh-only profile cannot enter the module writer with a body or
/// descriptor. The complete snapshot is rebound to this inventory before
/// the shared planner verifies the old and new version maps.
pub(super) fn admitted_portable_stage(
    profile: crate::mssql_platform_profile::MssqlNativePlatformProfile,
    staged: &[RowMeta],
) -> bool {
    use configuration_rows::{ROOT, VERSION, VERSIONS};
    let required = [ROOT, VERSION, VERSIONS];
    profile.require_portable_existing_module_supported().is_ok()
        || (profile.require_service_refresh_supported().is_ok()
            && staged.len() == required.len()
            && required
                .iter()
                .all(|name| staged.iter().any(|row| row.name == *name && row.part == 0)))
}

pub(super) fn plan_existing_module(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    report: ConfigApplyReport,
    staged: Vec<RowMeta>,
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
) -> Result<ConfigApplyPlan> {
    ensure!(
        admitted_portable_stage(options.platform_profile, &staged),
        "SQL Server profile does not admit this existing configuration inventory"
    );
    ensure!(
        options.exclusivity == Exclusivity::SqlSessions,
        "portable existing module requires direct exclusive SQL access"
    );
    plan_portable(
        client,
        options,
        report,
        staged,
        storage,
        Mode::ExistingModule,
        None,
    )
}

pub(super) fn plan_existing_enum_order(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    report: ConfigApplyReport,
    staged: Vec<RowMeta>,
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
    build: ExistingStructuralBuild,
) -> Result<ConfigApplyPlan> {
    ensure!(
        options.exclusivity == Exclusivity::SqlSessions,
        "retained Enum order requires direct exclusive SQL access"
    );
    ensure!(
        options.rehearse || options.dry_run || options.recovery_blobs == RecoveryBlobs::Changed,
        "retained Enum order requires preserving the previous ordinal rows"
    );
    plan_portable(
        client,
        options,
        report,
        staged,
        storage,
        Mode::ExistingEnumOrder(build),
        None,
    )
}

pub(super) fn try_plan_existing_template_omission(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    report: &ConfigApplyReport,
    staged: &[RowMeta],
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
) -> Result<Option<ConfigApplyPlan>> {
    use crate::mssql_platform_profile::MssqlNativePlatformProfile;

    let profile = match options.platform_profile {
        MssqlNativePlatformProfile::Platform8_3_27_2214 => BootstrapProfile::Platform83,
        MssqlNativePlatformProfile::Platform8_5_1_1529 => BootstrapProfile::Platform85,
        _ => return Ok(None),
    };
    if !staged
        .iter()
        .any(|row| row.name.eq_ignore_ascii_case(configuration_rows::DELETED))
    {
        return Ok(None);
    }
    let Some(marker) = super::read_blob(
        client,
        &options.database,
        "ConfigSave",
        configuration_rows::DELETED,
    )?
    .and_then(|blob| super::versions::inflate_row(&blob).ok()) else {
        return Ok(None);
    };
    if portable::candidate_template_body(&marker)
        .ok()
        .flatten()
        .is_none()
    {
        return Ok(None);
    }
    let source = snapshot::mssql::read(client, &options.database)?;
    require_row_inventory(&source.staged, staged)?;
    let Some(omission) = portable::retained_template_omission(&source, profile)? else {
        return Ok(None);
    };
    ensure!(
        options.exclusivity == Exclusivity::SqlSessions,
        "retained Catalog template omission requires direct exclusive SQL access"
    );
    ensure!(
        options.rehearse || options.dry_run || options.recovery_blobs == RecoveryBlobs::Changed,
        "retained Catalog template omission requires preserving the previous body"
    );
    plan_portable(
        client,
        options,
        report.clone(),
        staged.to_vec(),
        storage,
        Mode::ExistingTemplateOmission,
        Some((source, omission)),
    )
    .map(Some)
}

fn existing_binding(
    database: &str,
    platform: crate::mssql_platform_profile::MssqlNativePlatformProfile,
    layout: &layout::Layout,
    offset: Option<i64>,
) -> String {
    format!(
        "{}|{database}|{}|{offset:?}",
        platform.id(),
        layout.digest()
    )
}

// Both current-node registration relations must be ordinary, visible,
// empty tables. Recheck under table locks before DML and again afterwards.
const EMPTY_NODE_REGISTRATION: &str = concat!(
    "OBJECT_ID(N'dbo._ConfigChngR', N'U') IS NOT NULL AND OBJECT_ID(N'dbo._ConfigChngR_ExtProps', N'U') IS NOT NULL ",
    "AND NOT EXISTS (SELECT 1 FROM sys.security_predicates WHERE target_object_id IN (OBJECT_ID(N'dbo._ConfigChngR'),OBJECT_ID(N'dbo._ConfigChngR_ExtProps'))) ",
    "AND NOT EXISTS (SELECT 1 FROM dbo._ConfigChngR WITH (TABLOCKX, HOLDLOCK)) ",
    "AND NOT EXISTS (SELECT 1 FROM dbo._ConfigChngR_ExtProps WITH (TABLOCKX, HOLDLOCK))"
);

const NO_REGISTRATION_OBJECTS: &str =
    "OBJECT_ID(N'dbo._ConfigChngR') IS NULL AND OBJECT_ID(N'dbo._ConfigChngR_ExtProps') IS NULL";

fn registration_guard_for(class: Option<portable::ServiceRegistration>) -> &'static str {
    match class {
        Some(portable::ServiceRegistration::Distributed) => EMPTY_NODE_REGISTRATION,
        Some(portable::ServiceRegistration::Ordinary) | None => NO_REGISTRATION_OBJECTS,
    }
}

fn plan_portable(
    client: &dyn SqlClient,
    options: &ConfigApplyOptions,
    mut report: ConfigApplyReport,
    staged: Vec<RowMeta>,
    storage: &crate::mssql_platform_profile::MssqlStorageVerification,
    mode: Mode,
    template: Option<(ConfigurationSnapshot, portable::RetainedTemplateOmission)>,
) -> Result<ConfigApplyPlan> {
    layout::require_empty_extensions(client, &options.database)?;
    let (source, omission) = match template {
        Some((source, omission)) => (source, Some(omission)),
        None => (snapshot::mssql::read(client, &options.database)?, None),
    };
    if let Some(expected) = options.expected_stage {
        expected.require_first(&source)?;
    }
    let db = quote_ident(&options.database)?;
    super::require_settled_storage(client, &db)?;
    require_row_inventory(&source.staged, &staged)
        .context("first publication stage changed since inventory")?;
    let offsets = client.query_rows(&format!("SELECT Offset FROM {db}.dbo._YearOffset"), &[])?;
    ensure!(offsets.len() <= 1, "_YearOffset contains more than one row");
    let offset = offsets.first().map(|r| r.i64(0)).transpose()?;
    let offset_value = offset.unwrap_or(0);
    let clock = client.query_rows(&format!("SELECT CONVERT(varchar(33), DATEADD(year, {offset_value}, CONVERT(datetime2(0), SYSDATETIME())),126)"), &[])?;
    ensure!(clock.len() == 1, "publication clock did not return one row");
    let now = StoredTimestamp::SqlServer(clock[0].text(0)?.to_owned());
    let profile = match options.platform_profile {
        crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1150
        | crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1529 => {
            BootstrapProfile::Platform85
        }
        _ => BootstrapProfile::Platform83,
    };
    let enum_planning = if let Mode::ExistingEnumOrder(build) = mode {
        Some(EnumPlanning {
            build,
            mobile_generation: Uuid::new_v4().into_bytes(),
            clock: sql_clock(&now)?.to_owned(),
            offset,
        })
    } else {
        None
    };
    let mut service_registration = None;
    let (publication, layout) = match mode {
        Mode::First => {
            let bootstrap = BootstrapOptions {
                profile,
                ..Default::default()
            };
            use crate::mssql_platform_profile::MssqlNativePlatformProfile as Platform;
            let publication = if matches!(
                options.platform_profile,
                Platform::Platform8_3_27_2214
                    | Platform::Platform8_3_27_2342
                    | Platform::Platform8_5_1_1529
                    | Platform::Platform8_5_1_1150
            ) {
                portable::plan_first_mssql_exchange(
                    &source,
                    &bootstrap,
                    &now,
                    logical_seed_clock(&now, offset_value)?,
                    matches!(
                        options.platform_profile,
                        Platform::Platform8_3_27_2214 | Platform::Platform8_5_1_1529
                    ),
                )?
            } else {
                portable::plan_first(&source, &bootstrap, &now)?
            };
            let layout = layout::Layout::read(
                client,
                &options.database,
                storage,
                !publication.created_tables().is_empty()
                    || !publication.existing_initial_rows().is_empty(),
            )?;
            (publication, layout)
        }
        Mode::ExistingModule | Mode::ExistingTemplateOmission | Mode::ExistingEnumOrder(_) => {
            let has_nodes = portable::registration_work(&source)?;
            if mode == Mode::ExistingModule
                && options
                    .platform_profile
                    .require_service_refresh_supported()
                    .is_ok()
            {
                service_registration = portable::service_registration(&source)?;
            }
            let predicate = registration_guard_for(service_registration);
            let registration = client.query_rows(
                &format!(
                    "USE {db}; SELECT CAST(CASE WHEN {predicate} THEN 1 ELSE 0 END AS bigint);"
                ),
                &[],
            )?;
            ensure!(
                registration.len() == 1 && registration[0].i64(0)? == 1,
                "portable existing module has unclassified registration relations"
            );
            let layout = layout::Layout::read(client, &options.database, storage, false)?;
            let mut context = portable::ChangeContext::verified(
                &source,
                existing_binding(&options.database, options.platform_profile, &layout, offset),
                profile,
                has_nodes && service_registration.is_none(),
            )?;
            if mode == Mode::ExistingModule && !has_nodes {
                context = context.with_mssql_module_flag(options.platform_profile);
            }
            if mode == Mode::ExistingModule
                && options
                    .platform_profile
                    .require_service_refresh_supported()
                    .is_ok()
            {
                context = context.with_mssql_service_refresh();
            }
            if let Some(omission) = omission {
                context = context.with_retained_template_omission(omission);
            }
            if let Some(planning) = &enum_planning {
                context = context.with_mssql_enum_order(
                    planning.build,
                    Uuid::from_bytes(planning.mobile_generation),
                );
            }
            let publication = portable::plan_change(&source, &context, &now)?;
            (publication, layout)
        }
    };
    let ordinal_publication = if matches!(mode, Mode::ExistingEnumOrder(_)) {
        let order = publication
            .enum_order()
            .context("held snapshot has no retained Enum permutation")?;
        Some(enum_order::Publication::bind(
            client,
            &options.database,
            order,
        )?)
    } else {
        None
    };
    let enum_seal = enum_planning
        .zip(ordinal_publication.as_ref())
        .map(|(planning, ordinals)| EnumSealInputs {
            planning,
            relation_id: ordinals.object_id,
        });
    let script = match mode {
        Mode::First => render(&source, &publication, options, offset, &layout)?,
        Mode::ExistingModule | Mode::ExistingTemplateOmission | Mode::ExistingEnumOrder(_) => {
            render_existing_module(
                &source,
                &publication,
                options,
                offset,
                &layout,
                ordinal_publication.as_ref(),
                service_registration,
            )?
        }
    };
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
        if row.name.eq_ignore_ascii_case(configuration_rows::DELETED) {
            summary.consumed_rows += 1;
        } else {
            if source
                .active
                .iter()
                .any(|r| r.name.eq_ignore_ascii_case(&row.name))
            {
                summary.replaced_rows += 1;
                if source
                    .active
                    .iter()
                    .any(|r| r.name == row.name && r.part == row.part && r.bytes == row.bytes)
                {
                    summary.identical_rows += 1;
                }
            } else {
                summary.new_rows += 1;
            }
            match model::classify_name(&row.name) {
                model::RowName::Descriptor(_) => summary.descriptors += 1,
                model::RowName::Body { .. } => summary.bodies += 1,
                model::RowName::Service(_) => summary.service_rows += 1,
                model::RowName::Other => {}
            }
        }
    }
    report.stage = Some(summary);
    report.tables_touched = ["Config", "ConfigSave"].map(str::to_owned).to_vec();
    if mode == Mode::First || source.params != publication.output().params {
        report.tables_touched.push("Params".into());
    }
    if mode == Mode::First || source.files != publication.output().files {
        report.tables_touched.push("Files".into());
    }
    if source.published_schema != publication.output().published_schema {
        report.tables_touched.push("DBSchema".into());
    }
    if source.schema_storage != publication.output().schema_storage {
        report.tables_touched.push("SchemaStorage".into());
    }
    report
        .tables_touched
        .extend(publication.created_tables().iter().map(|t| t.name.clone()));
    report.tables_touched.extend(
        publication
            .existing_initial_rows()
            .iter()
            .map(|group| group.table().to_owned()),
    );
    if let Some(order) = publication.enum_order() {
        report.tables_touched.push(order.before.table().to_owned());
    }
    report.not_written.extend(
        publication
            .preserved_platform_state()
            .iter()
            .map(|s| (*s).to_owned()),
    );
    report
        .warnings
        .extend(publication.warnings().iter().cloned());
    report.warnings.push(match mode {
        Mode::First => "First-publication recovery retains only changed preimages; executable post-commit inverse is not supported. Keep an explicit database backup when post-commit recovery is required.",
        Mode::ExistingEnumOrder(_) => "A committed Enum permutation can be restored with mssql-config-recover when its artifact has a verified commit confirmation.",
        _ => "Portable existing-module recovery retains changed active and staged preimages; executable post-commit inverse is not supported. Keep an explicit database backup when post-commit recovery is required.",
    }.into());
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
        portable: Some(PortablePublication {
            mode,
            source,
            publication,
            layout,
            enum_seal,
        }),
    })
}

pub(super) fn require_row_inventory<'a>(
    rows: impl IntoIterator<Item = &'a StoredRow>,
    prior: &[RowMeta],
) -> Result<()> {
    let mut actual = rows
        .into_iter()
        .map(|row| -> Result<RowMeta> {
            let StoredTimestamp::SqlServer(creation) = &row.creation else {
                anyhow::bail!("SQL Server first stage timestamp required")
            };
            let StoredTimestamp::SqlServer(modified) = &row.modified else {
                anyhow::bail!("SQL Server first stage timestamp required")
            };
            Ok(RowMeta {
                name: row.name.clone(),
                part: i32::try_from(row.part)?,
                data_size: i64::try_from(row.data_size)?,
                byte_len: i64::try_from(row.bytes.len())?,
                attributes: i16::from_le_bytes(u16::try_from(row.attributes)?.to_le_bytes()),
                creation: creation.replace('T', " "),
                modified: modified.replace('T', " "),
                sha256: hex_lower(&Sha256::digest(&row.bytes)),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut expected = prior.to_vec();
    actual.sort_by_key(RowMeta::key);
    expected.sort_by_key(RowMeta::key);
    ensure!(
        actual == expected,
        "configuration rows changed since the inventory was read"
    );
    Ok(())
}

fn identifier(name: &str) -> Result<()> {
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
        InitialValue::PostgresRowVersion => {
            anyhow::bail!("PostgreSQL rowversion in SQL Server seed")
        }
        InitialValue::FileRowVersion => anyhow::bail!("File rowversion in SQL Server seed"),
        InitialValue::SqlServerRowVersion => {
            anyhow::bail!("SQL Server rowversion must be assigned by the server")
        }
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
        InitialValue::NullBlob => sql.push_str("NULL"),
        InitialValue::ZeroReferenceType => sql.push_str("0x00000000"),
        InitialValue::UndefinedValueStorage => write!(
            sql,
            "0x{}",
            hex_upper(ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES)
        )?,
        InitialValue::EmptyDateTime => {
            let year = year_offset
                .checked_add(1)
                .filter(|year| (1..=9999).contains(year))
                .context("empty date is outside SQL Server calendar")?;
            write!(sql, "CONVERT(datetime2(0),N'{year:04}-01-01T00:00:00',126)")?;
        }
        InitialValue::LogicalDateTime(value) => write!(
            sql,
            "CONVERT(datetime2(0),N'{}',126)",
            value.with_year_offset(year_offset)?.sql_text()
        )?,
        InitialValue::UndefinedType => sql.push_str("0x01"),
        InitialValue::ConstantRecordKey => write!(
            sql,
            "0x{}",
            hex_upper(ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES)
        )?,
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct SeedVersion<'a> {
    column: usize,
    key: Option<&'a str>,
}

fn seed_version(group: &InitialTableRows) -> Result<Option<SeedVersion<'_>>> {
    let Some(column) = group
        .columns()
        .iter()
        .position(|c| c.sql_type == SqlType::Timestamp)
    else {
        return Ok(None);
    };
    for row in group.rows() {
        match row[column] {
            InitialValue::SqlServerRowVersion => {}
            InitialValue::FileRowVersion => anyhow::bail!("File rowversion in SQL Server seed"),
            InitialValue::PostgresRowVersion => {
                anyhow::bail!("PostgreSQL rowversion in SQL Server seed")
            }
            _ => anyhow::bail!("invalid SQL Server seed rowversion"),
        }
    }
    let key = if group.rows().len() > 1 {
        let key = group
            .definition()
            .inline_pk
            .as_deref()
            .context("multiple seed versions require a primary key")?;
        identifier(key)?;
        ensure!(
            group
                .columns()
                .iter()
                .any(|c| c.name == key && c.sql_type == SqlType::Reference),
            "seed rowversion key must be a reference"
        );
        Some(key)
    } else {
        None
    };
    Ok(Some(SeedVersion { column, key }))
}

fn insert_initial_records(
    sql: &mut String,
    group: &InitialTableRows,
    year_offset: i64,
) -> Result<()> {
    group.validate(group.definition())?;
    identifier(group.table())?;
    let version = seed_version(group)?;
    let rowversion = version.map(|v| v.column);
    let columns = group
        .columns()
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != rowversion)
        .map(|(_, column)| {
            identifier(&column.name)?;
            Ok(column.name.as_str())
        })
        .collect::<Result<Vec<_>>>()?;
    let mut prefix = format!("INSERT INTO dbo.{} ({})", group.table(), columns.join(","));
    if let Some(version) = version {
        let column = &group.columns()[version.column].name;
        identifier(column)?;
        let relation = group.table();
        if let Some(key) = version.key {
            writeln!(
                sql,
                "DECLARE @initial_rowversion{relation} TABLE (row_id binary(16) NOT NULL PRIMARY KEY,token binary(8) NOT NULL);"
            )?;
            write!(
                prefix,
                " OUTPUT inserted.{key},CONVERT(binary(8),inserted.{column}) INTO @initial_rowversion{relation}(row_id,token)"
            )?;
        } else {
            writeln!(
                sql,
                "DECLARE @initial_rowversion{relation} TABLE (token binary(8) NOT NULL);"
            )?;
            write!(
                prefix,
                " OUTPUT CONVERT(binary(8),inserted.{column}) INTO @initial_rowversion{relation}(token)"
            )?;
        }
    }
    prefix.push_str(" VALUES(");
    for row in group.rows() {
        crate::cancel::check()?;
        sql.push_str(&prefix);
        let values = row
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != rowversion);
        for (index, (_, value)) in values.enumerate() {
            if index != 0 {
                sql.push(',');
            }
            initial_value(sql, value, year_offset)?;
        }
        sql.push_str(");\n");
    }
    Ok(())
}

fn initial_predicate(
    sql: &mut String,
    column: &Column,
    value: &InitialValue,
    year_offset: i64,
) -> Result<()> {
    // SQL Server collation compares trailing whitespace as equal. Prove
    // native fixed padding and zero-length variable values by bytes, not
    // the collation's equality. Likewise bind the whole variable blob.
    let name = &column.name;
    match value {
        InitialValue::SqlServerRowVersion => {
            write!(sql, "CONVERT(binary(8),{name})=@seed_version")?
        }
        InitialValue::EmptyString => write!(sql, "DATALENGTH({name})=0")?,
        InitialValue::NullBlob => write!(sql, "{name} IS NULL")?,
        InitialValue::Text(value) => {
            let encoded = value
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            write!(
                sql,
                "DATALENGTH({name})={} AND CONVERT(varbinary(max),{name})=0x{}",
                encoded.len(),
                hex_upper(&encoded)
            )?;
        }
        InitialValue::Blob(value) => {
            write!(
                sql,
                "DATALENGTH({name})={} AND CONVERT(varbinary(max),{name})=0x{}",
                value.len(),
                hex_upper(value)
            )?;
        }
        InitialValue::EmptyFixedString => {
            let SqlType::NChar(width) = column.sql_type else {
                anyhow::bail!("fixed seed column differs")
            };
            write!(
                sql,
                "DATALENGTH({name})={} AND CONVERT(varbinary(max),{name})=CONVERT(varbinary(max),CONVERT(nchar({width}),N''))",
                u64::from(width) * 2
            )?;
        }
        InitialValue::UndefinedValueStorage => {
            write!(
                sql,
                "DATALENGTH({name})={} AND {name}=",
                ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES.len()
            )?;
            initial_value(sql, value, year_offset)?;
        }
        _ => {
            write!(sql, "{name}=")?;
            initial_value(sql, value, year_offset)?;
        }
    }
    Ok(())
}

/// DDL triggers or unexpected storage semantics may not reinterpret typed
/// values. The existing layout/applock and the created table's transaction
/// locks persist through this check, DML and complete postimage validation.
fn assert_seed_target(sql: &mut String, table: &PhysicalTable) -> Result<()> {
    identifier(&table.name)?;
    let object = format!("OBJECT_ID(N'dbo.{}',N'U')", table.name);
    writeln!(
        sql,
        "IF NOT EXISTS(SELECT 1 FROM sys.tables WHERE object_id={object} AND is_ms_shipped=0 AND is_external=0 AND is_memory_optimized=0 AND is_remote_data_archive_enabled=0) OR EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id={object}) OR EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id={object}) OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id={object} AND is_masked=1) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id={object} AND (is_computed=1 OR is_identity=1)) THROW 57304,'initial record target is not ordinary visible storage',1;"
    )?;
    assert_structure(sql, table, "");
    Ok(())
}

/// Count and compare all typed values in the same held transaction. Using
/// a real aggregate receipt with EXPAND VIEWS prevents an indexed-view
/// substitution from bypassing the actual relation lock.
fn assert_initial_records(
    sql: &mut String,
    table: &PhysicalTable,
    group: Option<&InitialTableRows>,
    year_offset: i64,
) -> Result<()> {
    assert_record_values(sql, table, group, year_offset)?;
    if group.is_some() {
        assert_seed_target(sql, table)?;
    } else {
        assert_structure(sql, table, "");
    }
    Ok(())
}

fn assert_record_values(
    sql: &mut String,
    table: &PhysicalTable,
    group: Option<&InitialTableRows>,
    year_offset: i64,
) -> Result<()> {
    identifier(&table.name)?;
    if let Some(group) = group {
        group.validate(table)?;
    }
    let count = group.map_or(0, |group| group.rows().len());
    let version = group.map(seed_version).transpose()?.flatten();
    let mismatch = if group.is_some() {
        "first publication table differs from initial records"
    } else {
        "first publication table is not empty"
    };
    let mut proof = String::from("DECLARE @seed_count bigint;\n");
    writeln!(
        proof,
        "SELECT @seed_count=COUNT_BIG(*) FROM dbo.{} WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS);\nIF @seed_count<>{count} THROW 57304,'{mismatch}',1;",
        table.name
    )?;
    if let Some(group) = group {
        // Both total row count and exact per-value multiplicities are required.
        let mut ordered = Vec::new();
        ordered.try_reserve_exact(group.rows().len())?;
        ordered.extend(group.rows());
        ordered.sort_unstable();
        for identical in ordered.chunk_by(|left, right| left == right) {
            crate::cancel::check()?;
            let row = identical.first().context("empty initial record group")?;
            write!(
                proof,
                "SELECT @seed_count=COUNT_BIG(*) FROM dbo.{} WHERE ",
                table.name
            )?;
            let predicates = group.columns().iter().zip(*row).filter(|(_, value)| {
                count == 1 || !matches!(value, InitialValue::SqlServerRowVersion)
            });
            for (index, (column, value)) in predicates.enumerate() {
                identifier(&column.name)?;
                if index != 0 {
                    proof.push_str(" AND ");
                }
                initial_predicate(&mut proof, column, value, year_offset)?;
            }
            writeln!(
                proof,
                " OPTION (EXPAND VIEWS);\nIF @seed_count<>{} THROW 57304,'{mismatch}',1;",
                identical.len()
            )?;
        }
    }
    if let Some(SeedVersion {
        column,
        key: Some(key),
    }) = version
    {
        // The receipt lives in the outer batch. Match its keys against the
        // held table after checking all typed values in the dynamic batch.
        let relation = &table.name;
        let column = &table.columns[column].name;
        identifier(column)?;
        writeln!(sql, "EXEC sys.sp_executesql N'{}';", quote_string(&proof))?;
        writeln!(
            sql,
            "IF (SELECT COUNT_BIG(*) FROM @initial_rowversion{relation})<>{count} OR EXISTS(SELECT 1 FROM @initial_rowversion{relation} AS expected WHERE expected.token=0x0000000000000000 OR NOT EXISTS(SELECT 1 FROM dbo.{relation} AS actual WHERE actual.{key}=expected.row_id AND CONVERT(binary(8),actual.{column})=expected.token)) THROW 57304,'missing or changed generated seed rowversion',1;"
        )?;
    } else if version.is_some() {
        let relation = &table.name;
        writeln!(
            sql,
            "IF (SELECT COUNT_BIG(*) FROM @initial_rowversion{relation})<>1 OR EXISTS(SELECT 1 FROM @initial_rowversion{relation} WHERE token=0x0000000000000000) THROW 57304,'missing generated seed rowversion',1;\nDECLARE @expected_seed_version{relation} binary(8)=(SELECT token FROM @initial_rowversion{relation});",
        )?;
        writeln!(
            sql,
            "EXEC sys.sp_executesql N'{}',N'@seed_version binary(8)',@seed_version=@expected_seed_version{relation};",
            quote_string(&proof)
        )?;
    } else {
        writeln!(sql, "EXEC sys.sp_executesql N'{}';", quote_string(&proof))?;
    }
    Ok(())
}

fn sql_clock(value: &StoredTimestamp) -> Result<&str> {
    let StoredTimestamp::SqlServer(value) = value else {
        anyhow::bail!("SQL Server publication requires SQL Server timestamps")
    };
    ensure!(
        value.len() <= 33 && !value.contains('\0'),
        "invalid SQL timestamp"
    );
    Ok(value)
}

fn logical_seed_clock(value: &StoredTimestamp, year_offset: i64) -> Result<InitialDateTime> {
    let text = sql_clock(value)?;
    let mut fields = text.split(['-', 'T', ':']);
    let mut parts = [0; 6];
    for part in &mut parts {
        *part = fields
            .next()
            .context("incomplete SQL publication clock")?
            .parse()?;
    }
    let stored = InitialDateTime::new(parts)?;
    ensure!(
        fields.next().is_none() && stored.sql_text() == text,
        "noncanonical SQL publication clock"
    );
    // Date-like seed values receive the offset when rendered, so the
    // typed seed must carry the corresponding logical date.
    stored.with_year_offset(
        year_offset
            .checked_neg()
            .context("invalid SQL year offset")?,
    )
}

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    Ok(format!(
        "CONVERT(datetime2(0),N'{}',126)",
        quote_string(sql_clock(value)?)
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

fn services(
    sql: &mut String,
    table: &str,
    before: &[StoredRow],
    after: &[StoredRow],
) -> Result<()> {
    for name in changed_names(before, after) {
        // A newly generated name must never delete an unrelated row that a
        // permissive database collation compares equal. Only actual bound
        // physical preimage keys are removed.
        for row in before.iter().filter(|row| row.name.to_lowercase() == name) {
            writeln!(
                sql,
                "DELETE FROM dbo.{table} WHERE {} AND PartNo={};",
                exact_name(&row.name),
                row.part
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

fn changed_names(before: &[StoredRow], after: &[StoredRow]) -> BTreeSet<String> {
    fn by_key(rows: &[StoredRow]) -> BTreeMap<(String, u32), &StoredRow> {
        rows.iter()
            .map(|row| ((row.name.to_lowercase(), row.part), row))
            .collect()
    }
    let before = by_key(before);
    let after = by_key(after);
    let keys = before
        .keys()
        .chain(after.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .filter(|key| before.get(key) != after.get(key))
        .map(|key| key.0)
        .collect()
}

fn exact_name(name: &str) -> String {
    let bytes = name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    format!(
        "FileName=N'{}' AND DATALENGTH(FileName)={} AND HASHBYTES('SHA2_256',CONVERT(varbinary(max),FileName))=0x{}",
        quote_string(name),
        bytes.len(),
        hex_upper(&Sha256::digest(&bytes))
    )
}

fn schema(sql: &mut String, before: &ConfigurationSnapshot, value: &ConfigurationSnapshot) {
    if before.published_schema != value.published_schema {
        writeln!(
            sql,
            "UPDATE dbo.DBSchema SET SerializedData=0x{};",
            hex_upper(&value.published_schema)
        )
        .unwrap();
    }
    for state in value
        .schema_storage
        .iter()
        .filter(|state| !before.schema_storage.contains(state))
    {
        writeln!(sql, "UPDATE dbo.SchemaStorage SET Status={},CurrentSchema=0x{},NewGenCreated=0x{},NewGenDropped=0x{} WHERE SchemaID={};", state.status, hex_upper(&state.current_schema), hex_upper(&state.new_generation_created), hex_upper(&state.new_generation_dropped), state.id).unwrap();
    }
}

fn assert_snapshot(sql: &mut String, value: &ConfigurationSnapshot) -> Result<()> {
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

fn transaction(database: &str) -> Result<String> {
    Ok(format!(
        "SET NOCOUNT ON;\nSET XACT_ABORT ON;\nSET LOCK_TIMEOUT 30000;\nUSE {};\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRY\nBEGIN TRANSACTION;\nDECLARE @ibcmd817_lock int;\nEXEC @ibcmd817_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @ibcmd817_lock<0 THROW {},'the config apply application lock is busy',1;\n",
        quote_ident(database)?,
        code::LOCK_BUSY
    ))
}

fn finish(sql: &mut String, rehearse: bool, held: bool) {
    if rehearse {
        sql.push_str("ROLLBACK TRANSACTION;\n");
    } else if !held {
        sql.push_str("COMMIT TRANSACTION;\n");
    }
    sql.push_str(
        "END TRY\nBEGIN CATCH\nIF @@TRANCOUNT>0 ROLLBACK TRANSACTION;\nTHROW;\nEND CATCH;\n",
    );
}

fn assert_exclusive(
    sql: &mut String,
    own_ras_processes: &[crate::mssql_platform_profile::OwnRasProcess],
) {
    sql.push_str(&crate::mssql_platform_profile::session_visibility_gate(
        code::NO_VIEW_SERVER_STATE,
    ));
    writeln!(sql, "IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID() AND ISNULL(host_process_id,-1)<>{}{}) THROW {},'another session is connected to the database',1;",std::process::id(),crate::mssql_platform_profile::session_exemption(own_ras_processes),code::OTHER_SESSIONS).unwrap();
}

fn guarded_begin(
    source: &ConfigurationSnapshot,
    options: &ConfigApplyOptions,
    offset: Option<i64>,
    layout: &layout::Layout,
) -> Result<String> {
    let mut sql = transaction(&options.database)?;
    assert_snapshot(&mut sql, source)?;
    if let Some(original) = &options.source_preimages {
        sql.push_str(&original.precondition_sql(&options.database)?);
    }
    if options.exclusivity == Exclusivity::SqlSessions {
        assert_exclusive(&mut sql, &options.own_ras_processes);
    }
    guard_layout(&mut sql, offset, layout);
    Ok(sql)
}

fn guard_layout(sql: &mut String, offset: Option<i64>, layout: &layout::Layout) {
    sql.push_str("DECLARE @ibcmd817_offset_touch int;\nSELECT TOP (1) @ibcmd817_offset_touch=Offset FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK);\n");
    writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo._YearOffset)<>{}{} THROW 57304,'_YearOffset changed since the plan was made',1;",usize::from(offset.is_some()),offset.map(|n|format!(" OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset={n})")).unwrap_or_default()).unwrap();
    // An empty main Config cannot bootstrap against pre-existing extensions.
    // These dependencies are checked again while their locks are held.
    for table in layout::EXTENSION_TABLES {
        writeln!(sql, "IF OBJECT_ID(N'dbo.{table}',N'U') IS NULL THROW 57304,'first publication lacks an extension storage table',1; IF (SELECT COUNT_BIG(*) FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK))<>0 THROW 57304,'first publication found existing extension state',1;").unwrap();
    }
    sql.push_str(&layout.guard_sql());
}

fn staged_filter(source: &ConfigurationSnapshot) -> String {
    let marker = source
        .staged
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(configuration_rows::DELETED))
        .map(|row| exact_name(&row.name))
        .collect::<BTreeSet<_>>();
    if marker.is_empty() {
        String::new()
    } else {
        format!(
            " WHERE NOT ({})",
            marker
                .into_iter()
                .map(|key| format!("({key})"))
                .collect::<Vec<_>>()
                .join(" OR ")
        )
    }
}

fn render(
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    options: &ConfigApplyOptions,
    offset: Option<i64>,
    layout: &layout::Layout,
) -> Result<String> {
    plan.require_source(source)?;
    ensure!(
        source.active.is_empty(),
        "first publication has an active configuration"
    );
    let mut sql = guarded_begin(source, options, offset, layout)?;
    // Take the same exclusive transaction lock used for the postimage before
    // any DDL or data changes, then prove that the retained target is empty.
    for group in plan.existing_initial_rows() {
        assert_initial_records(&mut sql, group.definition(), None, offset.unwrap_or(0))?;
        assert_seed_target(&mut sql, group.definition())?;
    }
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
        sql.push_str(&create_table_sql(table, ""));
        sql.push('\n');
        for index in &table.indexes {
            sql.push_str(&create_index_sql(&table.name, index, ""));
            sql.push('\n');
        }
        if let Some(group) = plan.initial_rows_for(&table.name) {
            group.validate(table)?;
            assert_seed_target(&mut sql, table)?;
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
    let filter = staged_filter(source);
    writeln!(sql, "INSERT INTO dbo.Config (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,{},{},Attributes,DataSize,BinaryData,PartNo FROM dbo.ConfigSave{filter};\nDELETE FROM dbo.ConfigSave;",timestamp(&now.creation)?, timestamp(&now.modified)?).unwrap();
    services(&mut sql, "Params", &source.params, &output.params)?;
    services(&mut sql, "Files", &source.files, &output.files)?;
    schema(&mut sql, source, output);
    // Acquire the original per-table locks and check the row counts
    // before sharing catalog scans across the new empty tables. Seeded
    // and retained tables keep their individual storage barriers.
    let mut empty = Vec::new();
    for table in plan.created_tables() {
        if let Some(group) = plan.initial_rows_for(&table.name) {
            assert_initial_records(&mut sql, table, Some(group), offset.unwrap_or(0))?;
        } else {
            assert_record_values(&mut sql, table, None, offset.unwrap_or(0))?;
            empty.push(table);
        }
    }
    assert_new_structures(&mut sql, &empty);
    for group in plan.existing_initial_rows() {
        assert_initial_records(
            &mut sql,
            group.definition(),
            Some(group),
            offset.unwrap_or(0),
        )?;
    }
    assert_snapshot(&mut sql, output)?;
    sql.push_str(&layout.guard_sql());
    finish(&mut sql, options.rehearse, false);
    Ok(sql)
}

/// Use the SAME held SQL snapshot/physical/transaction proof as the first
/// executor, but copy the exact ordinary stage over its actual active byte
/// identities. The retained Enum route supplies its bound ordinal work here.
fn render_existing_module(
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    options: &ConfigApplyOptions,
    offset: Option<i64>,
    layout: &layout::Layout,
    ordinal_publication: Option<&enum_order::Publication<'_>>,
    service_registration: Option<portable::ServiceRegistration>,
) -> Result<String> {
    plan.require_source(source)?;
    plan.require_context_binding(&existing_binding(
        &options.database,
        options.platform_profile,
        layout,
        offset,
    ))?;
    let output = plan.output();
    ensure!(
        !source.active.is_empty()
            && !source.staged.is_empty()
            && output.staged.is_empty()
            && (ordinal_publication.is_some() || source.params == output.params)
            && source.published_schema == output.published_schema
            && source.schema_storage == output.schema_storage
            && plan.created_tables().is_empty()
            && plan.initial_rows().is_empty()
            && plan.existing_initial_rows().is_empty()
            && plan.structural_plan().is_none(),
        "ordinary existing module plan contains an unclassified structural/service change"
    );
    let mut sql = guarded_begin(source, options, offset, layout)?;
    if service_registration.is_some() {
        ensure!(
            ordinal_publication.is_none()
                && options
                    .platform_profile
                    .require_service_refresh_supported()
                    .is_ok()
                && portable::registration_work(source)?
                && portable::service_registration(source)? == service_registration,
            "registration guard requires an unchanged exchange plan service stage"
        );
    }
    let registration_guard = registration_guard_for(service_registration);
    writeln!(sql, "IF NOT ({registration_guard}) THROW 57304,'portable existing module has registration relations',1;").unwrap();
    if let Some(ordinals) = ordinal_publication {
        ordinals.append(&mut sql)?;
        services(&mut sql, "Params", &source.params, &output.params)?;
    }
    let staged_names = source
        .staged
        .iter()
        .map(|row| row.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    let output_keys = output
        .active
        .iter()
        .map(|row| (row.name.to_lowercase(), row.part))
        .collect::<BTreeSet<_>>();
    for row in &source.active {
        let name = row.name.to_lowercase();
        if staged_names.contains(&name) || !output_keys.contains(&(name, row.part)) {
            writeln!(
                sql,
                "DELETE FROM dbo.Config WHERE {} AND PartNo={};",
                exact_name(&row.name),
                row.part
            )
            .unwrap();
        }
    }
    let filter = staged_filter(source);
    writeln!(sql, "INSERT INTO dbo.Config (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo FROM dbo.ConfigSave{filter};\nDELETE FROM dbo.ConfigSave;").unwrap();
    services(&mut sql, "Files", &source.files, &output.files)?;
    assert_snapshot(&mut sql, output)?;
    sql.push_str(&layout.guard_sql());
    writeln!(sql, "IF NOT ({registration_guard}) THROW 57304,'portable existing module registration preimage changed',1;").unwrap();
    finish(&mut sql, options.rehearse, ordinal_publication.is_some());
    Ok(sql)
}

impl PortablePublication {
    pub(super) fn seals_enum_commit(&self) -> bool {
        self.enum_seal.is_some()
    }

    pub(super) fn write_recovery(
        &self,
        options: &ConfigApplyOptions,
        dir: &Path,
        token: &str,
    ) -> Result<PreimageReceipt> {
        // Never replace an earlier successful run's preimages.
        fs::create_dir_all(dir.parent().context("recovery directory has no parent")?)?;
        fs::create_dir(dir)
            .with_context(|| format!("cannot create new recovery artifact {}", dir.display()))?;
        let write = |name: &str, bytes: &[u8]| -> Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(name))?;
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        };
        let keeps_blobs = !options.rehearse && options.recovery_blobs == RecoveryBlobs::Changed;
        let output = self.publication.output();
        let active = changed_names(&self.source.active, &output.active);
        let params = changed_names(&self.source.params, &output.params);
        let files = changed_names(&self.source.files, &output.files);
        let preimages = if keeps_blobs {
            // Bind complete stage bytes and only the service rows that will
            // be overwritten. Unchanged opaque platform rows never enter
            // this artifact, and no executable destructive inverse is emitted.
            let encode = |r: &StoredRow| -> Result<serde_json::Value> {
                Ok(
                    serde_json::json!({"name":r.name,"part":r.part,"creation":sql_clock(&r.creation)?,"modified":sql_clock(&r.modified)?,"attributes":r.attributes,"data_size":r.data_size,"bytes_hex":hex_lower(&r.bytes)}),
                )
            };
            let encode_changed =
                |rows: &[StoredRow], names: &BTreeSet<String>| -> Result<Vec<serde_json::Value>> {
                    rows.iter()
                        .filter(|r| names.contains(&r.name.to_lowercase()))
                        .map(encode)
                        .collect()
                };
            let mut payload = serde_json::json!({
                "config_save": self.source.staged.iter().map(encode).collect::<Result<Vec<_>>>()?,
                "params": encode_changed(&self.source.params, &params)?,
                "files": encode_changed(&self.source.files, &files)?,
                "published_schema": (self.source.published_schema != output.published_schema).then(|| hex_lower(&self.source.published_schema)),
                "schema_storage": self.source.schema_storage.iter().filter(|row| !output.schema_storage.contains(row)).map(|row| serde_json::json!({"id":row.id,"status":row.status,"current_schema":hex_lower(&row.current_schema),"new_generation_created":hex_lower(&row.new_generation_created),"new_generation_dropped":hex_lower(&row.new_generation_dropped)})).collect::<Vec<_>>()
            });
            if self.mode != Mode::First {
                payload["active_config"] =
                    serde_json::to_value(encode_changed(&self.source.active, &active)?)?;
            }
            if let Some(order) = self.publication.enum_order() {
                payload["enum_ordinal_preimage"] = serde_json::to_value(&order.before)?;
            }
            let bytes = serde_json::to_vec(&payload)?;
            write("changed-preimages.json", &bytes)?;
            Some((
                hex_lower(&Sha256::digest(&bytes)),
                u64::try_from(bytes.len())?,
            ))
        } else {
            None
        };
        let mut manifest = serde_json::json!({"schema_version":1,"kind":"sqlserver_first_publication_preimage","database":options.database,"token":token,"source_sha256":hex_lower(&self.source.fingerprint()?),"output_sha256":hex_lower(&output.fingerprint()?),"physical_layout_sha256":self.layout.digest(),"preimages_sha256":preimages.as_ref().map(|(digest, _)| digest),"changed_params":params,"changed_files":files,"created_tables":self.publication.created_tables().iter().map(|t|&t.name).collect::<Vec<_>>(),"includes_preimage_bytes":keeps_blobs,"rehearsal":options.rehearse,"post_commit_inverse":"unsupported pending precommit ownership proof"});
        if self.mode != Mode::First {
            manifest["kind"] = serde_json::json!(match self.mode {
                Mode::ExistingTemplateOmission =>
                    "sqlserver_portable_retained_template_omission_preimage",
                Mode::ExistingEnumOrder(_) => "sqlserver_portable_retained_enum_order_preimage",
                _ => "sqlserver_portable_existing_module_preimage",
            });
            manifest["changed_active_config"] = serde_json::to_value(&active)?;
        }
        if let Some(order) = self.publication.enum_order() {
            manifest["enum_relation"] = serde_json::json!(order.before.table());
            if keeps_blobs {
                manifest["post_commit_inverse"] =
                    serde_json::json!("requires verified Enum commit confirmation");
            }
        }
        if !self.publication.initial_rows().is_empty() {
            manifest["schema_version"] = serde_json::json!(2);
            manifest["initial_rows"] = serde_json::to_value(self.publication.initial_rows())?;
        }
        if !self.publication.existing_initial_rows().is_empty() {
            manifest["schema_version"] = serde_json::json!(3);
            // Connection payloads can include credentials. Record only the
            // proven empty preimage and the exact postimage fingerprint.
            manifest["empty_core_tables"] = serde_json::to_value(
                self.publication
                    .existing_initial_rows()
                    .iter()
                    .map(|group| group.table())
                    .collect::<Vec<_>>(),
            )?;
            manifest["core_rows_sha256"] = serde_json::json!(hex_lower(&Sha256::digest(
                serde_json::to_vec(self.publication.existing_initial_rows())?
            )));
        }
        write(
            "README.txt",
            if self.mode == Mode::First {
                b"First-publication preimage evidence only. Transaction rollback leaves the database unchanged. An executable post-commit inverse is not emitted because generated table ownership must be proved independently. Retain an explicit SQL backup for post-commit recovery. This artifact intentionally excludes unchanged platform state.\n".as_slice()
            } else if self.seals_enum_commit() {
                b"Retained Enum permutation preimages. Run ibcmd-rs mssql-config-recover with the confirmed artifact and the original SQL Server target. Recovery requires the exact committed database postimage.\n".as_slice()
            } else {
                b"Portable existing-module preimage evidence. The held transaction verifies the full postimage; only an independently confirmed rollback establishes unchanged state. An executable post-commit inverse is not currently emitted. Retain an explicit SQL backup for post-commit recovery.\n".as_slice()
            },
        )?;
        let manifest = serde_json::to_vec_pretty(&manifest)?;
        write("manifest.json", &manifest)?;
        Ok(PreimageReceipt {
            manifest: hex_lower(&Sha256::digest(&manifest)),
            payload: preimages,
        })
    }
}

pub(super) fn recover_retained_enum_order(
    client: &dyn SqlClient,
    database: &str,
    artifact: &Path,
) -> Result<()> {
    enum_order::recovery::recover(client, database, artifact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mssql_main_activation::{MainActivationRowSource, MainStorageRow},
        sql::SqlExec,
        test_scratch::TestScratch,
    };
    use std::collections::BTreeSet;

    #[test]
    fn logical_split_seed_date_uses_checked_database_year_offset_once() {
        let date =
            ibcmd_restructure::initial::InitialDateTime::new([3999, 11, 1, 0, 0, 0]).unwrap();
        let mut sql = String::new();
        initial_value(&mut sql, &InitialValue::LogicalDateTime(date), 0).unwrap();
        assert_eq!(sql, "CONVERT(datetime2(0),N'3999-11-01T00:00:00',126)");
        sql.clear();
        initial_value(&mut sql, &InitialValue::LogicalDateTime(date), 2000).unwrap();
        assert_eq!(sql, "CONVERT(datetime2(0),N'5999-11-01T00:00:00',126)");
        sql.clear();
        assert!(initial_value(&mut sql, &InitialValue::LogicalDateTime(date), 6001).is_err());
        assert!(sql.is_empty());
    }

    #[test]
    fn characteristic_seed_binds_each_rowversion_to_its_reference() -> Result<()> {
        use ibcmd_restructure::schema::{TableView, characteristic_chart_entry, physical_tables};

        let chart = characteristic_chart_entry(53, true, 9, false, 25, vec![])?;
        let tables = physical_tables(&TableView::new(&chart)?)?;
        let [table] = tables.as_slice() else {
            anyhow::bail!("expected one characteristic chart relation");
        };
        let row = |id: u128| {
            let folder = id <= 2;
            vec![
                InitialValue::Reference(id.to_be_bytes()),
                InitialValue::SqlServerRowVersion,
                InitialValue::Boolean(false),
                InitialValue::Binary16((id + 1000).to_be_bytes()),
                InitialValue::Reference((id.min(3) - 1).to_be_bytes()),
                InitialValue::Boolean(!folder),
                InitialValue::Text(id.to_string()),
                InitialValue::Text(format!("Item{id}")),
                if folder {
                    InitialValue::NullBlob
                } else {
                    InitialValue::Blob(vec![1, 1, 2])
                },
            ]
        };
        // Verification sorts rows, so insertion order cannot identify a token.
        let group = InitialTableRows::new(table, (1..=275).rev().map(row).collect())?;
        let mut sql = String::new();
        insert_initial_records(&mut sql, &group, 2000)?;
        assert_eq!(
            sql.matches("OUTPUT inserted._IDRRef,CONVERT(binary(8),inserted._Version)")
                .count(),
            275
        );
        assert!(!sql.contains("(_IDRRef,_Version,"));
        assert_eq!(sql.matches(",NULL);").count(), 2);
        assert_initial_records(&mut sql, table, Some(&group), 2000)?;
        assert!(sql.contains("COUNT_BIG(*) FROM @initial_rowversion_Chrc53)<>275"));
        assert!(sql.contains("token=0x0000000000000000"));
        assert!(sql.contains("actual._IDRRef=expected.row_id"));
        assert!(sql.contains("CONVERT(binary(8),actual._Version)=expected.token"));
        assert!(!sql.contains("@seed_version"));
        assert_eq!(sql.matches("_Type IS NULL").count(), 2);
        assert_eq!(
            sql.matches("DATALENGTH(_Type)=3 AND CONVERT(varbinary(max),_Type)=0x010102")
                .count(),
            273
        );

        let mut other = row(2);
        other[1] = InitialValue::FileRowVersion;
        let mixed = InitialTableRows::new(table, vec![row(1), other])?;
        let mut sql = String::new();
        assert!(insert_initial_records(&mut sql, &mixed, 2000).is_err());
        assert!(sql.is_empty());
        Ok(())
    }

    #[test]
    fn empty_exchange_seed_binds_the_server_assigned_rowversion() -> Result<()> {
        use ibcmd_restructure::schema::{TableView, empty_exchange_node_entry, physical_tables};

        let node = empty_exchange_node_entry(53)?;
        let tables = physical_tables(&TableView::new(&node)?)?;
        let [table] = tables.as_slice() else {
            anyhow::bail!("expected one typed ExchangePlan Node relation");
        };
        let stored_clock = StoredTimestamp::SqlServer("4026-12-03T10:30:00".into());
        let logical = logical_seed_clock(&stored_clock, 2000)?;
        assert_eq!(logical.sql_text(), "2026-12-03T10:30:00");
        assert!(
            logical_seed_clock(
                &StoredTimestamp::SqlServer("4026-12-03T10:30:00.000".into()),
                2000
            )
            .is_err()
        );
        let row = vec![
            InitialValue::reference(&[1; 16]),
            InitialValue::SqlServerRowVersion,
            InitialValue::Boolean(false),
            InitialValue::EmptyString,
            InitialValue::EmptyString,
            InitialValue::ZeroDecimal,
            InitialValue::ZeroDecimal,
            InitialValue::Binary16([2; 16]),
            InitialValue::LogicalDateTime(logical),
        ];
        let group = InitialTableRows::new(table, vec![row.clone()])?;
        let mut sql = String::new();
        insert_initial_records(&mut sql, &group, 2000)?;
        assert!(sql.contains(
            "(_IDRRef,_Marked,_Code,_Description,_SentNo,_ReceivedNo,_PredefinedID,_LastUpdate)"
        ));
        assert!(sql.contains(
            "OUTPUT CONVERT(binary(8),inserted._Version) INTO @initial_rowversion_Node53(token)"
        ));
        assert!(sql.contains("CONVERT(datetime2(0),N'4026-12-03T10:30:00',126)"));
        assert_initial_records(&mut sql, table, Some(&group), 2000)?;
        assert!(sql.contains("CONVERT(binary(8),_Version)=@seed_version"));
        assert!(sql.contains("@seed_version=@expected_seed_version_Node53"));
        let another = empty_exchange_node_entry(54)?;
        let other = physical_tables(&TableView::new(&another)?)?;
        let second = InitialTableRows::new(&other[0], vec![row.clone()])?;
        insert_initial_records(&mut sql, &second, 2000)?;
        assert_initial_records(&mut sql, &other[0], Some(&second), 2000)?;
        for table in ["_Node53", "_Node54"] {
            assert_eq!(
                sql.matches(&format!("DECLARE @initial_rowversion{table} TABLE"))
                    .count(),
                1
            );
            assert_eq!(sql.matches(&format!("@expected_seed_version{table} binary(8)=(SELECT token FROM @initial_rowversion{table})")).count(), 1);
            assert_eq!(
                sql.matches(&format!("@seed_version=@expected_seed_version{table};"))
                    .count(),
                1
            );
        }

        assert!(InitialTableRows::new(table, vec![row.clone(), row.clone()]).is_err());
        let mut file_row = row;
        file_row[1] = InitialValue::FileRowVersion;
        let file = InitialTableRows::new(table, vec![file_row])?;
        assert!(
            insert_initial_records(&mut String::new(), &file, 2000)
                .unwrap_err()
                .to_string()
                .contains("File rowversion in SQL Server seed")
        );
        Ok(())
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

    fn fixture() -> (PortablePublication, ConfigApplyOptions, TestScratch) {
        let dir = TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-first-sql-{}", uuid::Uuid::new_v4())),
        );
        fs::create_dir(&dir).unwrap();
        let mut source = super::super::first_route_tests::stage();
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
        let publication = portable::plan_first(
            &source,
            &BootstrapOptions {
                profile: BootstrapProfile::Platform83,
                ..Default::default()
            },
            &now,
        )
        .unwrap();
        let options = ConfigApplyOptions::new(
            "ibcmd_first_test",
            crate::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_3_27_2214,
            |_, _| anyhow::bail!("unused adoption reader"),
            &UnusedActivation,
        );
        (
            PortablePublication {
                mode: Mode::First,
                source,
                publication,
                layout: layout::Layout::test_layout(),
                enum_seal: None,
            },
            options,
            dir,
        )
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
        let preimage = fs::read(directory.join("changed-preimages.json")).unwrap();
        let manifest = fs::read(directory.join("manifest.json")).unwrap();
        assert!(
            first
                .write_recovery(&options, &directory, "second-test")
                .is_err()
        );
        assert_eq!(
            fs::read(directory.join("changed-preimages.json")).unwrap(),
            preimage
        );
        assert_eq!(fs::read(directory.join("manifest.json")).unwrap(), manifest);
        let data: serde_json::Value = serde_json::from_slice(&preimage).unwrap();
        assert_eq!(
            data["config_save"].as_array().unwrap().len(),
            first.source.staged.len()
        );
        assert!(
            !String::from_utf8(preimage)
                .unwrap()
                .contains("unrelated-param")
        );
        assert!(!directory.join("restore.sql").exists());
        options.recovery_blobs = RecoveryBlobs::None;
        let manifest_only = scratch.join("manifest-only");
        first
            .write_recovery(&options, &manifest_only, "no-bytes")
            .unwrap();
        assert!(!manifest_only.join("changed-preimages.json").exists());
        assert!(manifest_only.join("manifest.json").is_file());
    }

    #[test]
    fn initial_enum_artifact_retains_exact_typed_groups_without_executable_inverse() {
        let (_, options, scratch) = fixture();
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let source = super::super::first_route_tests::enum_stage_profile(
                profile == BootstrapProfile::Platform85,
            );
            let publication = portable::plan_first(
                &source,
                &BootstrapOptions {
                    profile,
                    ..Default::default()
                },
                &StoredTimestamp::SqlServer("4026-12-01T23:00:00".into()),
            )
            .unwrap();
            let first = PortablePublication {
                mode: Mode::First,
                source,
                publication,
                layout: layout::Layout::test_layout(),
                enum_seal: None,
            };
            let directory = scratch.join(format!("enum-{profile:?}"));
            first
                .write_recovery(&options, &directory, "enum-first")
                .unwrap();
            let manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(directory.join("manifest.json")).unwrap())
                    .unwrap();
            assert_eq!(manifest["schema_version"], 2);
            assert_eq!(
                manifest["initial_rows"],
                serde_json::to_value(first.publication.initial_rows()).unwrap()
            );
            assert_eq!(first.publication.initial_rows().len(), 2);
            assert!(!directory.join("restore.sql").exists());
            let seed = first.publication.initial_rows_for("_Enum54").unwrap();
            let mut changed = seed.definition().clone();
            changed.indexes[0].columns.reverse();
            let mut sql = String::new();
            assert!(assert_initial_records(&mut sql, &changed, Some(seed), 0).is_err());
            assert!(sql.is_empty());
        }
    }
}
