//! Native-equivalent repair of measured settled and first-created generations.
//! A declared NG relation is not permission to erase data; the exact stage,
//! full relation inventory, definitions, dependencies and typed seed subset
//! must agree while the same exclusive transaction holds all affected locks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    extension::assert_structure,
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    schema::{DbSchema, PhysicalTable, SqlType, physical_tables},
    service_cache::DB_NAMES,
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapOptions, BootstrapProfile},
    storage,
};
use serde::Serialize;

use super::{
    first,
    model::{hex_upper, quote_ident, quote_string},
    sqlgen::code,
};
use crate::{
    mssql_platform_profile::{
        MssqlNativePlatformProfile, session_visibility_gate, verify_initial_mssql_storage_profile,
    },
    portable::{PublicationPlan, plan_first_with_empty_extension_store},
    snapshot::{
        self, ConfigurationSnapshot, StoredTimestamp, logical_stored_row,
        repair::{
            Disposition, classify,
            pending_files::{PendingFiles, project_pending_files},
            pending_seed::{
                is_default_activation, native_generated_identity, require_default_activation,
            },
            without_prepublication_clones,
        },
    },
    sql::{Dbms, ScriptVariables, SqlClient, SqlParam, SqlRow, SqlSession},
};

const NG_SUFFIX: &str = "NG";
const CREATE_REFERENCE: &str =
    include_str!("../../../../docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql");
const CORE_SCHEMA: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
const CORE_NAMES: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");

#[derive(Debug, Serialize)]
pub struct MssqlRepairReport {
    pub operation: &'static str,
    pub backend: &'static str,
    pub nothing_to_repair: bool,
    pub rolled_back_tables: usize,
}

fn core_names() -> Result<BTreeSet<String>> {
    let prefix = "create table dbo.";
    let mut names = BTreeSet::new();
    for line in CREATE_REFERENCE.lines() {
        let line = line.trim();
        if line.to_ascii_lowercase().starts_with(prefix) {
            let name = line[prefix.len()..]
                .split(|c: char| c == '(' || c.is_whitespace())
                .next()
                .context("empty core relation name")?;
            quote_ident(name)?;
            ensure!(
                !name.is_empty() && names.insert(name.to_owned()),
                "repeated native create relation"
            );
        }
    }
    ensure!(!names.is_empty(), "no native core relation census");
    Ok(names)
}

pub(super) fn require_core_schema(source: &ConfigurationSnapshot) -> Result<()> {
    let expected = DbSchema::parse(CORE_SCHEMA)?;
    let actual = DbSchema::parse(&source.published_schema)?;
    ensure!(
        actual.len() == expected.len(),
        "repair must start with the measured first core schema"
    );
    let mut names = BTreeSet::new();
    for index in 0..actual.len() {
        let actual = actual.view(index)?;
        let expected = expected.named(actual.name())?;
        ensure!(
            names.insert(actual.name())
                && actual.number()? == expected.number()?
                && actual.same_definition_except_number(&expected),
            "old published schema is not the measured core layout"
        );
    }
    let names = logical_stored_row("Params", &source.params, DB_NAMES)?
        .context("core DBNames is missing")?;
    ensure!(
        inflate_complete_row(&names)? == CORE_NAMES,
        "pending first publication changed the original DBNames mapping"
    );
    Ok(())
}

/// The independently retained create DDL fixes the complete ordinary
/// relation census. A resumed publication must not silently ignore a
/// remaining NG relation, extension table or user-added physical relation.
pub(super) fn settled_core_census_guard() -> Result<String> {
    let names = core_names()?;
    let expected = names
        .iter()
        .map(|n| format!("N'{}'", quote_string(n)))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        "IF (SELECT COUNT_BIG(*) FROM sys.tables)<>{} OR EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name<>N'dbo' OR t.name COLLATE Latin1_General_100_BIN2 NOT IN({expected})) THROW 57304,'unclassified first-publication physical table census',1;\n",
        names.len()
    ))
}

/// Digest of 750 complete normalized structural rows from the independent
/// 72-table native-create DDL, reproduced on both profiles before and after
/// their genuine Status 200 interruptions. Only native auto-PK name variants
/// and database-default collation are normalized; object IDs are not schema.
const CORE_CATALOG_SHA256: &str =
    "C343DD3BEF3DA7826D3C9F0A2C710604817EAB2920D234A2E65BE6F88FD09E9A";
const CORE_CATALOG_ROWS: usize = 750;

pub(super) fn core_catalog_guard_sql() -> Result<String> {
    let names = core_names()?;
    let expected = names
        .iter()
        .map(|n| format!("(N'{}')", quote_string(n)))
        .collect::<Vec<_>>()
        .join(",");
    let mut sql = first::repair_catalog_visibility_sql().to_owned();
    writeln!(sql,"DECLARE @ibcmd_core_names TABLE(name nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL PRIMARY KEY); INSERT INTO @ibcmd_core_names VALUES {expected};").unwrap();
    // Separate all physical catalogue roles. The `@native-pk` normalization
    // admits the named ru_RU constraint and measured native en_US auto PK,
    // not an arbitrary custom key name. SQL's database default collation is
    // matched as a role, not hard-coded to the RU locale.
    sql.push_str(r#"
DECLARE @ibcmd_core_lines TABLE(line nvarchar(max) NOT NULL);
INSERT INTO @ibcmd_core_lines
SELECT CONCAT(N'T|',s.name,N'|',t.name,N'|',t.lock_escalation,N'|',CONVERT(int,t.is_memory_optimized),N'|',t.temporal_type,N'|',CONVERT(int,t.is_external),N'|',CONVERT(int,t.is_filetable),N'|',CONVERT(int,t.is_tracked_by_cdc))
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name
UNION ALL SELECT CONCAT(N'C|',s.name,N'|',t.name,N'|',c.column_id,N'|',c.name,N'|',TYPE_NAME(c.user_type_id),N'|',c.system_type_id,N'|',c.max_length,N'|',c.precision,N'|',c.scale,N'|',CONVERT(int,c.is_nullable),N'|',CONVERT(int,c.is_identity),N'|',CONVERT(int,c.is_computed),N'|',CONVERT(int,c.is_sparse),N'|',CONVERT(int,c.is_column_set),N'|',CONVERT(int,c.is_rowguidcol),N'|',CONVERT(int,c.is_filestream),N'|',CONVERT(int,c.is_hidden),N'|',c.generated_always_type,N'|',c.default_object_id,N'|',c.rule_object_id,N'|',CASE WHEN c.collation_name=CONVERT(sysname,DATABASEPROPERTYEX(DB_NAME(),'Collation')) THEN N'@database' ELSE c.collation_name END)
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name JOIN sys.columns c ON c.object_id=t.object_id
UNION ALL SELECT CONCAT(N'I|',s.name,N'|',t.name,N'|',i.index_id,N'|',CASE WHEN i.is_primary_key=1 AND (LEFT(i.name,4)=N'PK__' OR i.name=N'ByNameNo_'+t.name) THEN N'@native-pk' ELSE i.name END,N'|',i.type,N'|',CONVERT(int,i.is_unique),N'|',CONVERT(int,i.is_primary_key),N'|',CONVERT(int,i.is_unique_constraint),N'|',CONVERT(int,i.is_disabled),N'|',CONVERT(int,i.is_hypothetical),N'|',CONVERT(int,i.has_filter),N'|',i.filter_definition,N'|',i.fill_factor,N'|',CONVERT(int,i.ignore_dup_key),N'|',CONVERT(int,i.is_padded),N'|',CONVERT(int,i.allow_row_locks),N'|',CONVERT(int,i.allow_page_locks),N'|',i.data_space_id)
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name JOIN sys.indexes i ON i.object_id=t.object_id
UNION ALL SELECT CONCAT(N'K|',s.name,N'|',t.name,N'|',ic.index_id,N'|',ic.index_column_id,N'|',ic.key_ordinal,N'|',ic.partition_ordinal,N'|',c.name,N'|',CONVERT(int,ic.is_descending_key),N'|',CONVERT(int,ic.is_included_column))
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name JOIN sys.index_columns ic ON ic.object_id=t.object_id LEFT JOIN sys.columns c ON ic.object_id=c.object_id AND ic.column_id=c.column_id
UNION ALL SELECT CONCAT(N'O|',s.name,N'|',t.name,N'|',CASE WHEN o.type=N'PK' AND (LEFT(o.name,4)=N'PK__' OR o.name=N'ByNameNo_'+t.name) THEN N'@native-pk' ELSE o.name END,N'|',RTRIM(o.type))
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name JOIN sys.objects o ON o.parent_object_id=t.object_id
UNION ALL SELECT CONCAT(N'R|',s.name,N'|',t.name,N'|',fk.name,N'|',SCHEMA_NAME(target.schema_id),N'|',target.name,N'|',CONVERT(int,fk.is_disabled),N'|',CONVERT(int,fk.is_not_trusted))
FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name JOIN sys.foreign_keys fk ON fk.parent_object_id=t.object_id JOIN sys.tables target ON target.object_id=fk.referenced_object_id;
DECLARE @ibcmd_core_digest varbinary(32)=(SELECT HASHBYTES('SHA2_256',CONVERT(varbinary(max),STRING_AGG(CONVERT(varchar(max),line),CHAR(10)) WITHIN GROUP (ORDER BY line COLLATE Latin1_General_100_BIN2)+CHAR(10))) FROM @ibcmd_core_lines);
"#);
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM @ibcmd_core_lines)<>{CORE_CATALOG_ROWS} OR ISNULL(@ibcmd_core_digest,0x)<>0x{CORE_CATALOG_SHA256} THROW 57304,'ordinary SQL Server native-create relation definitions differ from the measured core',1;").unwrap();
    sql.push_str(r#"
IF EXISTS(SELECT 1 FROM sys.tables t JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name WHERE t.principal_id IS NOT NULL)
OR EXISTS(SELECT 1 FROM sys.columns c JOIN sys.tables t ON t.object_id=c.object_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name WHERE c.user_type_id<>c.system_type_id)
OR EXISTS(SELECT 1 FROM sys.partitions p JOIN sys.tables t ON t.object_id=p.object_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name WHERE p.partition_number<>1 OR p.data_compression<>0)
OR EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN @ibcmd_core_names n ON t.name COLLATE Latin1_General_100_BIN2=n.name)
THROW 57304,'unclassified ordinary core ownership, physical feature or row filter',1;
"#);
    Ok(sql)
}

fn pending_tables(
    pending: &DbSchema,
    plan: &PublicationPlan,
) -> Result<BTreeMap<String, PhysicalTable>> {
    let final_schema = DbSchema::parse(&plan.output().published_schema)?;
    let planned: BTreeMap<_, _> = plan
        .created_tables()
        .iter()
        .map(|t| (t.name.as_str(), t))
        .collect();
    let mut out = BTreeMap::new();
    for index in 0..pending.len() {
        let entry = pending.view(index)?;
        let intended = final_schema.named(entry.name())?;
        ensure!(
            entry.number()? == intended.number()? && entry.same_definition_except_number(&intended),
            "pending schema is not the declared stage output: {}",
            entry.name()
        );
        for table in physical_tables(&entry)? {
            first::identifier(&table.name)?;
            for column in &table.columns {
                first::identifier(&column.name)?;
            }
            for index in &table.indexes {
                first::identifier(&index.name)?;
                for column in &index.columns {
                    first::identifier(column)?;
                }
            }
            let intended = planned
                .get(table.name.as_str())
                .context("pending relation is not a planned first creation")?;
            ensure!(
                table.columns == intended.columns
                    && table.inline_pk == intended.inline_pk
                    && table.indexes == intended.indexes,
                "pending relation differs from first publication plan"
            );
            let name = format!("{}{NG_SUFFIX}", table.name);
            first::identifier(&name)?;
            ensure!(
                out.insert(name, table).is_none(),
                "ambiguous pending relation"
            );
        }
    }
    ensure!(
        !out.is_empty() && out.len() == planned.len(),
        "incomplete or extra first-created physical generation"
    );
    Ok(out)
}

/// IBVersion/PlatformVersionReq is 7/80313 for both measured builds. Requested
/// compatibility is not the writer build. Without an explicit profile, use
/// the complete staged and pending schema proof to choose a profile, or
/// admit only equivalent viable typed plans; otherwise refuse ambiguity.
fn select_plan(
    source: &ConfigurationSnapshot,
    pending: &DbSchema,
    prospective: &PendingFiles,
    requested: Option<BootstrapProfile>,
    now: &StoredTimestamp,
    logical: InitialDateTime,
) -> Result<(
    BootstrapProfile,
    PublicationPlan,
    BTreeMap<String, PhysicalTable>,
)> {
    let base = BootstrapOptions::default();
    let attempt = |profile| -> Result<(
        BootstrapProfile,
        PublicationPlan,
        BTreeMap<String, PhysicalTable>,
    )> {
        crate::cancel::check()?;
        let plan = plan_first_with_empty_extension_store(
            source,
            &BootstrapOptions {
                profile,
                ..base.clone()
            },
            now,
            Some(logical),
        )?;
        plan.require_no_structural_operations()?;
        prospective.require_plan(&plan)?;
        let tables = pending_tables(pending, &plan)?;
        Ok((profile, plan, tables))
    };
    if let Some(profile) = requested {
        return attempt(profile);
    }
    let a = attempt(BootstrapProfile::Platform83);
    crate::cancel::check()?;
    let b = attempt(BootstrapProfile::Platform85);
    crate::cancel::check()?;
    match (a, b) {
        (Ok(a), Err(_)) | (Err(_), Ok(a)) => Ok(a),
        (Ok(a), Ok(b)) => {
            ensure!(
                a.2 == b.2
                    && a.1.initial_rows() == b.1.initial_rows()
                    && a.1.existing_initial_rows() == b.1.existing_initial_rows()
                    && a.1.output().published_schema == b.1.output().published_schema,
                "ambiguous pending generation profile; specify exact platform"
            );
            Ok(a)
        }
        (Err(a), Err(b)) => anyhow::bail!(
            "neither supported profile proves the pending generation: 8.3: {a:#}; 8.5: {b:#}"
        ),
    }
}

fn snapshot_tables() -> Vec<String> {
    [
        "Config",
        "ConfigSave",
        "Params",
        "Files",
        "DBSchema",
        "SchemaStorage",
    ]
    .map(str::to_owned)
    .to_vec()
}

pub(super) fn lock_core_tables_sql() -> Result<String> {
    let mut sql = String::from("DECLARE @ibcmd_core_touch int;\n");
    for name in core_names()? {
        writeln!(
            sql,
            "SELECT TOP(1) @ibcmd_core_touch=NULL FROM dbo.{} WITH(TABLOCKX,HOLDLOCK);",
            quote_ident(&name)?
        )
        .unwrap();
    }
    Ok(sql)
}

fn observed_names(session: &mut dyn SqlSession) -> Result<BTreeSet<String>> {
    let rows=session.query_rows("SELECT CONVERT(bigint,CASE WHEN s.name=N'dbo' THEN 1 ELSE 0 END),t.name FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id ORDER BY s.name,t.name", &[])?;
    let mut names = BTreeSet::new();
    for row in rows {
        ensure!(row.i64(0)? == 1, "unclassified non-dbo table during repair");
        ensure!(
            names.insert(row.text(1)?.to_owned()),
            "ambiguous physical relation census"
        );
    }
    Ok(names)
}

/// Native Status 200 may be recorded while a relation's secondary indexes
/// are being built. Accept only the exact planned index prefix; an extra,
/// replaced or reordered index is not publication-owned.
fn index_prefix(table: &PhysicalTable, rows: &[SqlRow]) -> Result<usize> {
    let mut primary = 0;
    let mut indexes = BTreeSet::new();
    for row in rows {
        let is_pk = row.i64(1)? != 0;
        ensure!(
            row.i64(2)? == 1 && row.i64(3)? == i64::from(is_pk),
            "unmeasured pending index lock options"
        );
        if is_pk {
            primary += 1;
        } else {
            ensure!(
                indexes.insert(row.text(0)?.to_owned()),
                "duplicate pending index"
            );
        }
    }
    ensure!(
        primary == usize::from(table.inline_pk.is_some()),
        "pending primary key differs from stage"
    );
    let prefix = indexes.len();
    ensure!(
        prefix <= table.indexes.len() && (table.indexes.is_empty() || primary == 1 || prefix > 0),
        "unclassified missing pending index set"
    );
    let expected = table.indexes[..prefix]
        .iter()
        .map(|i| format!("{}{NG_SUFFIX}", i.name))
        .collect::<BTreeSet<_>>();
    ensure!(
        indexes == expected,
        "pending indexes are not an exact prefix of planned indexes"
    );
    Ok(prefix)
}

fn require_structure(
    session: &mut dyn SqlSession,
    name: &str,
    table: &PhysicalTable,
) -> Result<()> {
    let object = format!("dbo.{name}");
    let rows=session.query_rows("SELECT CASE WHEN is_primary_key=1 THEN N'' ELSE name END, CONVERT(bigint,is_primary_key),CONVERT(bigint,allow_row_locks),CONVERT(bigint,allow_page_locks) FROM sys.indexes WHERE object_id=OBJECT_ID(@P1,N'U') AND type IN(1,2) ORDER BY index_id",&[SqlParam::Text(&object)])?;
    let prefix = index_prefix(table, &rows)?;
    let mut measured = table.clone();
    measured.indexes.truncate(prefix);
    let mut sql = String::new();
    assert_structure(&mut sql, &measured, NG_SUFFIX);
    let object = quote_string(&object);
    writeln!(sql,"DECLARE @target int=OBJECT_ID(N'{object}',N'U'); IF @target IS NULL OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=@target AND (lock_escalation<>1 OR is_tracked_by_cdc=1)) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id=@target AND (is_identity=1 OR is_computed=1 OR is_sparse=1 OR is_column_set=1 OR is_rowguidcol=1 OR is_filestream=1 OR is_hidden=1 OR generated_always_type<>0 OR default_object_id<>0 OR rule_object_id<>0 OR (collation_name IS NOT NULL AND collation_name<>CONVERT(sysname,DATABASEPROPERTYEX(DB_NAME(),'Collation'))))) OR EXISTS(SELECT 1 FROM sys.index_columns WHERE object_id=@target AND (is_descending_key=1 OR is_included_column=1 OR partition_ordinal<>0)) OR EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=@target AND type IN(1,2) AND (is_unique_constraint=1 OR fill_factor<>0 OR ignore_dup_key=1 OR is_padded=1 OR data_space_id<>1)) OR EXISTS(SELECT 1 FROM sys.stats WHERE object_id=@target AND user_created=1) OR EXISTS(SELECT 1 FROM sys.extended_properties WHERE class IN(1,7) AND major_id=@target) OR EXISTS(SELECT 1 FROM sys.database_permissions WHERE class=1 AND major_id=@target) THROW 57304,'unrepresented pending relation metadata',1;").unwrap();
    sql.push_str("IF EXISTS(SELECT 1 FROM sys.tables WHERE object_id=@target AND principal_id IS NOT NULL) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id=@target AND user_type_id<>system_type_id) OR EXISTS(SELECT 1 FROM sys.objects WHERE parent_object_id=@target AND type<>N'PK') OR EXISTS(SELECT 1 FROM sys.partitions WHERE object_id=@target AND (partition_number<>1 OR data_compression<>0)) OR EXISTS(SELECT 1 FROM sys.extended_properties WHERE class=1 AND major_id IN(SELECT object_id FROM sys.objects WHERE parent_object_id=@target)) OR EXISTS(SELECT 1 FROM sys.database_permissions WHERE class=1 AND major_id IN(SELECT object_id FROM sys.objects WHERE parent_object_id=@target)) THROW 57304,'unrepresented pending relation ownership or definition',1;\n");
    session.query_rows(&sql, &[])?;
    Ok(())
}

fn decimal_eq(value: &str, expected: u64) -> bool {
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    whole == expected.to_string() && frac.bytes().all(|c| c == b'0')
}

fn variable_node(group: &InitialTableRows) -> bool {
    group
        .rows()
        .iter()
        .flatten()
        .any(|v| matches!(v, InitialValue::Reference(_)) && native_generated_identity(group, v))
}

fn matching_seed(
    row: &SqlRow,
    expected: &[InitialValue],
    group: &InitialTableRows,
    offset: i64,
) -> Result<bool> {
    use InitialValue as V;
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let date = |v: InitialDateTime| v.sql_text();
    ensure!(
        row.values.len() == expected.len(),
        "unexpected pending seed column count"
    );
    let node = variable_node(group);
    for (i, (column, value)) in group.columns().iter().zip(expected).enumerate() {
        if row.value(i)?.is_null() {
            return Ok(false);
        }
        let equal = match value {
            V::Reference(bytes) if node && *bytes != [0; 16] => {
                let actual = row.binary(i)?;
                actual.len() == 16
                    && actual != [0; 16]
                    && !expected
                        .iter()
                        .any(|v| matches!(v,V::Binary16(b) if actual==b))
            }
            V::Reference(bytes) | V::Binary16(bytes) => row.binary(i)? == bytes,
            V::GeneratedBinary16(_) => row.binary(i)?.len() == 16 && row.binary(i)? != [0; 16],
            V::InitialRowVersion => node && row.binary(i)?.len() == 8 && row.binary(i)? != [0; 8],
            V::UnsignedDecimal(n) => decimal_eq(row.text(i)?, *n),
            V::ZeroDecimal => decimal_eq(row.text(i)?, 0),
            V::Boolean(v) => row.binary(i)? == [u8::from(*v)],
            V::EmptyString => row.binary(i)?.is_empty(),
            V::Text(s) => row.binary(i)? == utf16(s),
            V::EmptyFixedString => {
                let SqlType::NChar(width) = column.sql_type else {
                    return Ok(false);
                };
                row.binary(i)? == utf16(&" ".repeat(usize::try_from(width)?))
            }
            V::Blob(bytes) => {
                let actual = row.binary(i)?;
                if is_default_activation(bytes) {
                    require_default_activation(bytes, actual).is_ok()
                } else {
                    actual == bytes
                }
            }
            V::ZeroReferenceType => row.binary(i)? == [0; 4],
            V::UndefinedValueStorage => {
                row.binary(i)? == ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES
            }
            V::DateTime(v) => row.text(i)? == date(*v),
            V::LogicalDateTime(v) => row.text(i)? == date(v.with_year_offset(offset)?),
            V::EmptyDateTime => {
                row.text(i)?
                    == format!(
                        "{:04}-01-01T00:00:00",
                        offset.checked_add(1).context("invalid year offset")?
                    )
            }
            V::UndefinedType => row.binary(i)? == [1],
            V::ConstantRecordKey => {
                row.binary(i)? == ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES
            }
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

fn require_seeds(
    session: &mut dyn SqlSession,
    name: &str,
    table: &PhysicalTable,
    group: Option<&InitialTableRows>,
    offset: i64,
    generated: &mut BTreeSet<Vec<u8>>,
) -> Result<()> {
    let relation = format!("dbo.{}", quote_ident(name)?);
    let Some(group) = group else {
        ensure!(
            session
                .query_rows(
                    &format!("SELECT TOP(1) 1 FROM {relation} WITH(TABLOCKX,HOLDLOCK)"),
                    &[]
                )?
                .is_empty(),
            "pending relation {name} contains non-seed records"
        );
        return Ok(());
    };
    group.validate(table)?;
    let select = group
        .columns()
        .iter()
        .map(|c| -> Result<String> {
            let id = quote_ident(&c.name)?;
            Ok(match c.sql_type.mssql_storage_type() {
                SqlType::Numeric(..) | SqlType::Int | SqlType::BigInt => {
                    format!("CONVERT(varchar(128),{id})")
                }
                SqlType::DateTime2 => format!("CONVERT(varchar(33),{id},126)"),
                _ => format!("CONVERT(varbinary(max),{id})"),
            })
        })
        .collect::<Result<Vec<_>>>()?
        .join(",");
    let bound = group
        .rows()
        .len()
        .checked_add(1)
        .context("seed row limit overflow")?;
    let rows = session.query_rows(
        &format!("SELECT TOP({bound}) {select} FROM {relation} WITH(TABLOCKX,HOLDLOCK)"),
        &[],
    )?;
    ensure!(
        rows.len() < bound,
        "pending relation {name} exceeds planned seed cardinality"
    );
    let mut consumed = BTreeSet::new();
    for row in &rows {
        let mut match_index = None;
        for (index, expected) in group.rows().iter().enumerate() {
            if !consumed.contains(&index) && matching_seed(row, expected, group, offset)? {
                match_index = Some(index);
                break;
            }
        }
        let index = match_index.with_context(|| {
            format!("pending relation {name} contains an unclassified seed row")
        })?;
        consumed.insert(index);
        for (i, v) in group.rows()[index].iter().enumerate() {
            if native_generated_identity(group, v) {
                ensure!(
                    generated.insert(row.binary(i)?.to_vec()),
                    "duplicate generated pending instance identity"
                );
            }
        }
    }
    Ok(())
}

fn transaction(database: &str, source: &ConfigurationSnapshot) -> Result<String> {
    let mut sql = format!(
        "SET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 30000; USE {}; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; BEGIN TRANSACTION; DECLARE @lock int; EXEC @lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0; IF @lock<0 THROW {},'the config apply application lock is busy',1;\n",
        quote_ident(database)?,
        code::LOCK_BUSY
    );
    sql.push_str(&session_visibility_gate(code::NO_VIEW_SERVER_STATE));
    writeln!(sql,"IF EXISTS(SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID() AND NOT(ISNULL(host_process_id,-1)={} AND status=N'sleeping' AND open_transaction_count=0)) THROW {},'another session is connected to the database',1;",std::process::id(),code::OTHER_SESSIONS).unwrap();
    sql.push_str(&snapshot::mssql::guard_sql(source)?);
    Ok(sql)
}

/// All four native flags have the same measured outcome for these recovery
/// classes. Unmeasured publication states fail before executing a mutation.
pub fn repair(
    client: &dyn SqlClient,
    database: &str,
    profile: Option<BootstrapProfile>,
) -> Result<MssqlRepairReport> {
    crate::cancel::check()?;
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "SQL Server repair needs its own SQL client"
    );
    let source = snapshot::mssql::read(client, database)?;
    let disposition = classify(&source)?;
    let mut report = MssqlRepairReport {
        operation: "infobase config repair",
        backend: "mssql-own-repair",
        nothing_to_repair: true,
        rolled_back_tables: 0,
    };
    let mut work = transaction(database, &source)?;
    let Disposition::RollbackCreated(pending) = disposition else {
        let ordinary = without_prepublication_clones(&source)?;
        if ordinary.len() != source.active.len() {
            require_core_schema(&source)?;
            ensure!(
                ordinary.is_empty()
                    && !source.staged.is_empty()
                    && source.active.len() == source.staged.len(),
                "unclassified first-preparation clones"
            );
            let mut projected = source.clone();
            projected.active = ordinary;
            project_pending_files(&source, &mut projected)?;
            work.push_str(&settled_core_census_guard()?);
            work.push_str(&lock_core_tables_sql()?);
            work.push_str(&core_catalog_guard_sql()?);
        }
        client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
            first::repair_storage_admission(session, &snapshot_tables())?;
            crate::cancel::check()?;
            Ok(())
        })?;
        return Ok(report);
    };
    require_core_schema(&source)?;
    let core = core_names()?;
    let mut output = source.clone();
    output.schema_storage[0].status = storage::STATUS_IDLE;
    output.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    let output_settled = matches!(classify(&output)?, Disposition::Settled);
    ensure!(output_settled, "repair output is not settled");
    let mut projected = output.clone();
    projected.active = without_prepublication_clones(&source)?;
    let prospective = project_pending_files(&source, &mut projected)?;
    let offsets = client.query_rows(
        &format!(
            "SELECT Offset FROM {}.dbo._YearOffset",
            quote_ident(database)?
        ),
        &[],
    )?;
    ensure!(offsets.len() == 1, "missing or ambiguous YearOffset");
    let offset = offsets[0].i64(0)?;
    let registry = source
        .params
        .iter()
        .filter(|r| r.name == DB_NAMES)
        .collect::<Vec<_>>();
    let [row] = registry.as_slice() else {
        anyhow::bail!("missing core registry clock")
    };
    ensure!(
        &row.modified == prospective.mobile_clock(),
        "pending mobile and DBNames clocks differ"
    );
    let StoredTimestamp::SqlServer(stamp) = &row.modified else {
        anyhow::bail!("invalid SQL Server registry clock")
    };
    // Both genuine interrupted native phases have the Node seed clock one
    // second after the physical DBNames.Modified timestamp.
    let clock=client.query_rows("SELECT CONVERT(varchar(33),DATEADD(second,1,CONVERT(datetime2(0),@P1,126)),126),CONVERT(varchar(33),DATEADD(year,-@P2,DATEADD(second,1,CONVERT(datetime2(0),@P1,126))),126)",&[SqlParam::Text(stamp),SqlParam::I32(i32::try_from(offset)?)])?;
    ensure!(
        clock.len() == 1,
        "missing measured pending generation clock"
    );
    let now = StoredTimestamp::SqlServer(clock[0].text(0)?.to_owned());
    let logical = InitialDateTime::from_sql_clock(clock[0].text(1)?)?;
    let (profile, plan, pending) =
        select_plan(&projected, &pending, &prospective, profile, &now, logical)?;
    let native_profile = match profile {
        BootstrapProfile::Platform83 => MssqlNativePlatformProfile::Platform8_3_27_2214,
        BootstrapProfile::Platform85 => MssqlNativePlatformProfile::Platform8_5_1_1529,
    };
    let storage_identity = verify_initial_mssql_storage_profile(native_profile, client, database)?;
    ensure!(
        pending.keys().all(|n| !core.contains(n)),
        "pending generation overlaps core schema"
    );
    first::repair_empty_extension_guard(&mut work, offset);
    let all = core
        .iter()
        .cloned()
        .chain(pending.keys().cloned())
        .collect::<BTreeSet<_>>();
    // Establish complete table locks before the catalogue and seed proof.
    work.push_str("DECLARE @repair_touch int;\n");
    for name in &all {
        let id = quote_ident(name)?;
        writeln!(
            work,
            "SELECT TOP(1) @repair_touch=NULL FROM dbo.{id} WITH(TABLOCKX,HOLDLOCK);"
        )
        .unwrap();
    }
    work.push_str(&core_catalog_guard_sql()?);
    let all_vec = all.iter().cloned().collect::<Vec<_>>();
    let core_vec = core.iter().cloned().collect::<Vec<_>>();
    let pending_vec = pending.keys().cloned().collect::<Vec<_>>();
    let mut before_commit = |session: &mut dyn SqlSession| -> Result<()> {
        ensure!(
            observed_names(session)? == all,
            "unclassified physical table census in pending generation"
        );
        first::repair_storage_admission(session, &snapshot_tables())?;
        let identity = session.query_rows(
            "SELECT IBVersion,PlatformVersionReq FROM dbo.IBVersion WITH(TABLOCKX,HOLDLOCK)",
            &[],
        )?;
        ensure!(
            identity.len() == 1
                && identity[0].i64(0)? == i64::from(storage_identity.ib_version)
                && identity[0].i64(1)? == i64::from(storage_identity.platform_version_req),
            "storage profile identity changed before repair"
        );
        let core_digest = first::repair_catalog_proof(session, &all_vec, &pending_vec, &core_vec)?;
        let mut generated = BTreeSet::new();
        for (name, table) in &pending {
            crate::cancel::check()?;
            require_structure(session, name, table)?;
            require_seeds(
                session,
                name,
                table,
                plan.initial_rows_for(&table.name),
                offset,
                &mut generated,
            )?;
        }
        // No DDL or persistent write precedes the complete, locked proof.
        crate::cancel::check()?;
        let mut sql = String::new();
        for name in &pending_vec {
            writeln!(sql, "DROP TABLE dbo.{};", quote_ident(name)?).unwrap();
        }
        writeln!(sql,"UPDATE dbo.SchemaStorage SET Status={},NewGenCreated=0x{} WHERE SchemaID=0 AND Status={}; IF @@ROWCOUNT<>1 THROW 57304,'pending SchemaStorage generation changed',1;",storage::STATUS_IDLE,hex_upper(storage::EMPTY_GENERATION),storage::STATUS_CREATED).unwrap();
        session.query_rows(&sql, &[])?;
        ensure!(
            observed_names(session)? == core,
            "unclassified physical table census after repair"
        );
        ensure!(
            first::repair_catalog_proof(session, &core_vec, &[], &core_vec)? == core_digest,
            "repair changed the ordinary physical catalogue"
        );
        session.query_rows(&snapshot::mssql::guard_sql(&output)?, &[])?;
        crate::cancel::check()?;
        Ok(())
    };
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut before_commit)?;
    report.nothing_to_repair = false;
    report.rolled_back_tables = pending.len();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;
    use ibcmd_restructure::schema::IndexDef;

    #[test]
    fn pending_index_inventory_is_exact_prefix_not_arbitrary_subset() {
        let table = PhysicalTable {
            name: "_Test1".into(),
            columns: vec![],
            inline_pk: Some("_Id".into()),
            implicit_prefix: 0,
            indexes: vec![
                IndexDef {
                    name: "_Test1_1".into(),
                    unique: false,
                    clustered: false,
                    columns: vec![],
                },
                IndexDef {
                    name: "_Test1_2".into(),
                    unique: true,
                    clustered: false,
                    columns: vec![],
                },
            ],
        };
        let row = |n: &str, pk: i64, pl: i64| SqlRow {
            result_set: 0,
            values: vec![
                SqlValue::Text(n.into()),
                SqlValue::Int(pk),
                SqlValue::Int(1),
                SqlValue::Int(pl),
            ],
        };
        assert_eq!(index_prefix(&table, &[row("", 1, 1)]).unwrap(), 0);
        assert_eq!(
            index_prefix(&table, &[row("", 1, 1), row("_Test1_1NG", 0, 0)]).unwrap(),
            1
        );
        assert!(index_prefix(&table, &[row("", 1, 1), row("_Test1_2NG", 0, 0)]).is_err());
        assert!(index_prefix(&table, &[row("", 1, 0)]).is_err());
        assert!(index_prefix(&table, &[row("", 1, 1), row("wrongNG", 0, 0)]).is_err());
    }
    #[test]
    fn exact_seed_decimal_rejects_nonzero_fraction_and_noncanonical_numbers() {
        assert!(decimal_eq("0.000", 0));
        assert!(decimal_eq("12", 12));
        assert!(!decimal_eq("0.001", 0));
        assert!(!decimal_eq("012", 12));
        assert!(!decimal_eq("12.3", 12));
    }
    #[test]
    fn complete_core_relation_inventory_is_bound_to_native_create_ddl() {
        let names = core_names().unwrap();
        assert_eq!(names.len(), 72);
        assert!(names.contains("SchemaStorage"));
        assert!(names.contains("ConfigSave"));
        assert!(names.contains("_YearOffset"));
    }
}
