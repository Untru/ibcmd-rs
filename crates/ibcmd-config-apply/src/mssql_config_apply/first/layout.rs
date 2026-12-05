//! Bind physical storage definitions as well as configuration row preimages.

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    schema::mssql_publication::{
        FIRST_CORE_LOCK_ROLES, FirstCoreLockRole, IB_VERSION_TABLE, LockEscalation,
    },
    service_cache::WebSocketClientLayout as Wsc,
};
use std::fmt::Write as _;

use super::super::model::{quote_ident, quote_string};
use crate::{
    mssql_platform_profile::MssqlStorageVerification,
    sql::{SqlClient, SqlRow, SqlSession},
};

pub(super) struct Layout {
    digest: String,
    ib_version: i32,
    platform_version_req: i32,
    query: String,
    core_options: Vec<CoreOptionState>,
}

/// The recovery artifact is bound to the complete catalog after the known
/// core transitions, not to the original pre-publication catalog digest.
pub(super) struct Postimage {
    digest: String,
}

impl Postimage {
    pub(super) fn digest(&self) -> &str {
        &self.digest
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CoreOptionState {
    role: FirstCoreLockRole,
    escalation: LockEscalation,
    primary: Option<PrimaryOptionState>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PrimaryOptionState {
    name: String,
    page_locks: bool,
}

fn parse_core_options(rows: &[SqlRow]) -> Result<Vec<CoreOptionState>> {
    ensure!(
        rows.len() == FIRST_CORE_LOCK_ROLES.len(),
        "incomplete first-publication core lock inventory"
    );
    let mut states = Vec::with_capacity(rows.len());
    for role in FIRST_CORE_LOCK_ROLES {
        let mut matches = rows
            .iter()
            .filter(|row| row.text(0).is_ok_and(|name| name == role.table));
        let row = matches
            .next()
            .context("first-publication core lock role is absent")?;
        ensure!(
            matches.next().is_none(),
            "duplicate first-publication core lock role"
        );
        let primary = if let Some(primary) = role.primary {
            let name = row.text(2)?;
            ensure!(
                !name.is_empty()
                    && primary.name.is_none_or(|expected| expected == name)
                    && [0, 1].contains(&row.i64(3)?)
                    && row.i64(4)? == 1
                    && row.i64(5)? == 1
                    && row.text(6)? == primary.columns,
                "unmeasured core clustered primary key on {}",
                role.table
            );
            quote_ident(name)?;
            Some(PrimaryOptionState {
                name: name.to_owned(),
                page_locks: row.i64(3)? == 1,
            })
        } else {
            ensure!(
                row.text(2)?.is_empty()
                    && row.i64(3)? == -1
                    && row.i64(4)? == 0
                    && row.i64(5)? == 0
                    && row.text(6)?.is_empty(),
                "unexpected core primary key on {}",
                role.table
            );
            None
        };
        states.push(CoreOptionState {
            role: *role,
            escalation: LockEscalation::parse(row.text(1)?)
                .context("unrecognized SQL Server core table lock escalation")?,
            primary,
        });
    }
    Ok(states)
}

fn read_core_options(client: &dyn SqlClient, database: &str) -> Result<Vec<CoreOptionState>> {
    let names = FIRST_CORE_LOCK_ROLES
        .iter()
        .map(|role| format!("N'{}'", role.table))
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!(
        "USE {};SELECT t.name,t.lock_escalation_desc,COALESCE(i.name,N''),COALESCE(CONVERT(bigint,i.allow_page_locks),-1),COALESCE(CONVERT(bigint,i.type),0),COALESCE(CONVERT(bigint,i.is_unique),0),COALESCE((SELECT STRING_AGG(CONVERT(nvarchar(max),c.name),N',') WITHIN GROUP (ORDER BY ic.key_ordinal) FROM sys.index_columns ic JOIN sys.columns c ON c.object_id=ic.object_id AND c.column_id=ic.column_id WHERE ic.object_id=i.object_id AND ic.index_id=i.index_id AND ic.key_ordinal>0),N'') FROM sys.tables t LEFT JOIN sys.indexes i ON i.object_id=t.object_id AND i.is_primary_key=1 WHERE t.schema_id=SCHEMA_ID(N'dbo') AND t.name IN ({names}) ORDER BY t.name",
        quote_ident(database)?
    );
    parse_core_options(&client.query_rows(&sql, &[])?)
}

pub(super) const EXTENSION_TABLES: &[&str] = &[
    "ConfigCAS",
    "ConfigCASSave",
    "_ExtensionsInfo",
    "_ExtensionsInfoNGS",
    "_ExtensionsRestruct",
    "_ExtensionsRestructNGS",
];

pub(super) fn require_empty_extensions(client: &dyn SqlClient, database: &str) -> Result<()> {
    let db = quote_ident(database)?;
    for table in EXTENSION_TABLES {
        let object = quote_string(&format!("{db}.dbo.{table}"));
        let rows = client.query_rows(&format!("IF OBJECT_ID(N'{object}',N'U') IS NOT NULL SELECT COUNT_BIG(*) FROM {db}.dbo.{table}"), &[])?;
        ensure!(
            rows.len() == 1,
            "first publication has no unique physical extension-state census for {table}"
        );
        ensure!(
            rows[0].i64(0)? == 0,
            "first publication found existing extension state in {table}"
        );
    }
    Ok(())
}

/// The same locked row preconditions protect first publication and every
/// destructive recovery of that publication. Catalog identity alone does
/// not establish unchanged offset or empty later extension staging.
pub(super) fn assert_row_state(sql: &mut String, offset: Option<i64>) {
    sql.push_str("DECLARE @ibcmd817_offset_touch int;\nSELECT TOP (1) @ibcmd817_offset_touch=Offset FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK);\n");
    writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo._YearOffset)<>{}{} THROW 57304,'_YearOffset changed since the plan was made',1;",usize::from(offset.is_some()),offset.map(|n|format!(" OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset={n})")).unwrap_or_default()).unwrap();
    // An empty main Config cannot bootstrap against pre-existing extensions.
    // These dependencies are checked again while their locks are held.
    for table in EXTENSION_TABLES {
        writeln!(sql, "IF OBJECT_ID(N'dbo.{table}',N'U') IS NULL THROW 57304,'first publication extension-state table missing',1; SELECT TOP(1) @ibcmd817_offset_touch=NULL FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK); IF EXISTS(SELECT 1 FROM dbo.{table}) THROW 57304,'first publication found existing extension state',1;").unwrap();
    }
}

fn query(catalog: &super::catalog::Catalog, transition_core_options: bool) -> Result<String> {
    let mut names = [
        "Config",
        "ConfigSave",
        "Params",
        "Files",
        "DBSchema",
        "SchemaStorage",
        "IBVersion",
        "_YearOffset",
        "ConfigCAS",
        "ConfigCASSave",
        "_ExtensionsInfo",
        "_ExtensionsInfoNGS",
        "_ExtensionsRestruct",
        "_ExtensionsRestructNGS",
        Wsc::PHYSICAL_CORE_TABLE,
    ]
    .map(str::to_owned)
    .to_vec();
    if transition_core_options {
        for role in FIRST_CORE_LOCK_ROLES {
            if !names.iter().any(|name| name == role.table) {
                names.push(role.table.to_owned());
            }
        }
    }
    Ok(format!(
        "{}{}",
        super::catalog::callback_admission(&names)?,
        catalog.storage_query(&names)?
    ))
}

impl Layout {
    pub(super) fn read(
        client: &dyn SqlClient,
        database: &str,
        profile: &MssqlStorageVerification,
        transition_core_options: bool,
    ) -> Result<Self> {
        let catalog = super::catalog::Catalog::read(client, database)?;
        let query = query(&catalog, transition_core_options)?;
        let rows = client.query_rows(&format!("USE {};{}", quote_ident(database)?, query), &[])?;
        ensure!(
            rows.len() == 1 && rows[0].i64(1)? == 1,
            "physical storage observation has no unique IBVersion"
        );
        let digest = rows[0].text(0)?.to_owned();
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "physical storage digest is invalid"
        );
        ensure!(
            rows[0].i64(2)? == i64::from(profile.ib_version)
                && rows[0].i64(3)? == i64::from(profile.platform_version_req),
            "platform storage identity changed while planning"
        );
        Ok(Self {
            digest,
            ib_version: profile.ib_version,
            platform_version_req: profile.platform_version_req,
            query,
            core_options: if transition_core_options {
                read_core_options(client, database)?
            } else {
                Vec::new()
            },
        })
    }

    /// Exact preimage options are durably recorded so recovery restores
    /// what this database actually had, including already canonical states.
    pub(super) fn core_options_preimage(&self) -> Vec<serde_json::Value> {
        self.core_options.iter().map(|state| serde_json::json!({"table":state.role.table,"changes_lock_escalation":state.role.disable_escalation,"lock_escalation":state.escalation.sql(),"primary_index":state.primary.as_ref().map(|primary|&primary.name),"allow_page_locks":state.primary.as_ref().map(|primary|primary.page_locks)})).collect()
    }

    pub(super) fn source_digest(&self) -> &str {
        &self.digest
    }

    pub(super) fn has_core_transition(&self) -> bool {
        !self.core_options.is_empty()
    }

    pub(super) fn changed_core_tables(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.core_options
            .iter()
            .filter(|state| {
                (state.role.disable_escalation && state.escalation != LockEscalation::Disable)
                    || state
                        .primary
                        .as_ref()
                        .is_some_and(|primary| primary.page_locks)
            })
            .map(|state| state.role.table)
    }

    fn option_assertions(&self, published: bool) -> String {
        let mut sql = String::new();
        for state in &self.core_options {
            let table = state.role.table;
            let escalation = if published && state.role.disable_escalation {
                LockEscalation::Disable
            } else {
                state.escalation
            };
            writeln!(sql,"IF NOT EXISTS(SELECT 1 FROM sys.tables WHERE object_id=OBJECT_ID(N'dbo.{table}',N'U') AND lock_escalation_desc=N'{}') THROW 57304,'core table lock escalation differs from first publication plan',1;",escalation.sql()).unwrap();
            if let Some(primary) = &state.primary {
                let page = !published && primary.page_locks;
                writeln!(sql,"IF NOT EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{table}',N'U') AND name=N'{}' AND is_primary_key=1 AND type=1 AND is_unique=1 AND allow_page_locks={}) THROW 57304,'core primary index page lock option differs from first publication plan',1;",quote_string(&primary.name),u8::from(page)).unwrap();
            }
        }
        sql
    }

    pub(super) fn apply_core_options(&self, sql: &mut String) -> Result<()> {
        for state in &self.core_options {
            let table = state.role.table;
            if state.role.disable_escalation && state.escalation != LockEscalation::Disable {
                writeln!(
                    sql,
                    "ALTER TABLE dbo.[{table}] SET (LOCK_ESCALATION = DISABLE);"
                )
                .unwrap();
            }
            if let Some(primary) = &state.primary
                && primary.page_locks
            {
                writeln!(
                    sql,
                    "ALTER INDEX {} ON dbo.[{table}] SET (ALLOW_PAGE_LOCKS = OFF);",
                    quote_ident(&primary.name)?
                )
                .unwrap();
            }
        }
        sql.push_str(&self.option_assertions(true));
        Ok(())
    }

    pub(super) fn restore_core_options(&self, sql: &mut String) -> Result<()> {
        for state in self.core_options.iter().rev() {
            let table = state.role.table;
            if let Some(primary) = &state.primary
                && primary.page_locks
            {
                writeln!(
                    sql,
                    "ALTER INDEX {} ON dbo.[{table}] SET (ALLOW_PAGE_LOCKS = ON);",
                    quote_ident(&primary.name)?
                )
                .unwrap();
            }
            if state.role.disable_escalation && state.escalation != LockEscalation::Disable {
                writeln!(
                    sql,
                    "ALTER TABLE dbo.[{table}] SET (LOCK_ESCALATION = {});",
                    state.escalation.sql()
                )
                .unwrap();
            }
        }
        sql.push_str(&self.option_assertions(false));
        Ok(())
    }

    /// Called in the same transaction, after every core mutation and row
    /// postcondition. This is the exact persistent catalog recovery must
    /// see before attempting the inverse option transition.
    pub(super) fn capture_postimage(&self, session: &mut dyn SqlSession) -> Result<Postimage> {
        let query = format!("{}{}", self.option_assertions(true), self.query);
        let rows = session.query_rows(&query, &[])?;
        ensure!(
            rows.len() == 1
                && rows[0].i64(1)? == 1
                && rows[0].i64(2)? == i64::from(self.ib_version)
                && rows[0].i64(3)? == i64::from(self.platform_version_req),
            "core publication catalog or platform identity changed"
        );
        let digest = rows[0].text(0)?.to_owned();
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid core postimage catalog digest"
        );
        Ok(Postimage { digest })
    }

    /// Call only after all row-set storage/offset/extension locks are held.
    /// IBVersion is locked here too, so identity cannot drift after validation.
    pub(super) fn guard_sql(&self) -> String {
        self.guard_sql_for(&self.digest, false)
    }

    pub(super) fn recovery_guard_sql(&self, postimage: &Postimage) -> String {
        self.guard_sql_for(&postimage.digest, true)
    }

    fn guard_sql_for(&self, digest: &str, published: bool) -> String {
        let mut body = String::from(
            "DECLARE @identity_touch int; SELECT TOP(1) @identity_touch=IBVersion FROM dbo.IBVersion WITH(TABLOCKX,HOLDLOCK);\n",
        );
        let locked = self
            .core_options
            .iter()
            .map(|state| state.role.table)
            .chain(std::iter::once("_YearOffset"))
            .chain(EXTENSION_TABLES.iter().copied())
            .chain(std::iter::once(Wsc::PHYSICAL_CORE_TABLE))
            .filter(|table| *table != IB_VERSION_TABLE)
            .collect::<std::collections::BTreeSet<_>>();
        for table in locked {
            body.push_str(&format!("IF OBJECT_ID(N'dbo.{table}',N'U') IS NOT NULL SELECT TOP(1) @identity_touch=NULL FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK);\n"));
        }
        body.push_str(&crate::mssql_platform_profile::storage_column_precondition_sql());
        body.push_str(&format!("DECLARE @layout TABLE(Digest varchar(64),IdentityRows bigint,IBVersion int,PlatformVersionReq int);\nINSERT INTO @layout EXEC sys.sp_executesql N'{}';\nIF NOT EXISTS(SELECT 1 FROM @layout WHERE Digest='{}' AND IdentityRows=1 AND IBVersion={} AND PlatformVersionReq={}) THROW 57304,'physical storage layout or platform identity changed since planning',1;\n",quote_string(&self.query),digest,self.ib_version,self.platform_version_req));
        body.push_str(&self.option_assertions(published));
        format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&body))
    }

    #[cfg(test)]
    pub(super) fn test_layout() -> Self {
        Self {
            digest: "0".repeat(64),
            ib_version: 1,
            platform_version_req: 1,
            query: "SELECT REPLICATE('0',64),1,1,1".into(),
            core_options: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn test_layout_with_core_transition() -> Self {
        let mut layout = Self::test_layout();
        layout.core_options = FIRST_CORE_LOCK_ROLES
            .iter()
            .map(|role| CoreOptionState {
                role: *role,
                escalation: LockEscalation::Table,
                primary: role.primary.map(|primary| PrimaryOptionState {
                    name: primary
                        .name
                        .map_or_else(|| format!("PK_test_{}", role.table), str::to_owned),
                    page_locks: true,
                }),
            })
            .collect();
        layout
    }

    #[cfg(test)]
    pub(super) fn test_postimage(&self) -> Postimage {
        Postimage {
            digest: "b".repeat(64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;

    fn rows() -> Vec<SqlRow> {
        FIRST_CORE_LOCK_ROLES
            .iter()
            .map(|role| SqlRow {
                result_set: 0,
                values: vec![
                    SqlValue::Text(role.table.into()),
                    SqlValue::Text("TABLE".into()),
                    SqlValue::Text(role.primary.map_or_else(String::new, |primary| {
                        primary
                            .name
                            .map_or_else(|| format!("PK_test_{}", role.table), str::to_owned)
                    })),
                    SqlValue::Int(if role.primary.is_some() { 1 } else { -1 }),
                    SqlValue::Int(i64::from(u8::from(role.primary.is_some()))),
                    SqlValue::Int(i64::from(u8::from(role.primary.is_some()))),
                    SqlValue::Text(role.primary.map_or("", |primary| primary.columns).into()),
                ],
            })
            .collect()
    }

    #[test]
    fn core_option_roles_reject_incomplete_or_non_native_primary_keys() {
        let original = rows();
        assert_eq!(
            parse_core_options(&original).unwrap().len(),
            FIRST_CORE_LOCK_ROLES.len()
        );
        let mut altered = original.clone();
        altered.pop();
        assert!(parse_core_options(&altered).is_err());
        let mut altered = original.clone();
        altered[0] = altered[1].clone();
        assert!(parse_core_options(&altered).is_err());
        let mut altered = original.clone();
        let key = altered.iter_mut().find(|r| r.i64(3).unwrap() == 1).unwrap();
        key.values[6] = SqlValue::Text("PartNo,FileName".into());
        assert!(parse_core_options(&altered).is_err());
        let mut altered = original.clone();
        let key = altered
            .iter_mut()
            .find(|r| r.text(0).unwrap() == "Config")
            .unwrap();
        key.values[2] = SqlValue::Text("arbitrary_named_primary".into());
        assert!(parse_core_options(&altered).is_err());
        let mut altered = original;
        let key = altered.iter_mut().find(|r| r.i64(3).unwrap() == 1).unwrap();
        key.values[4] = SqlValue::Int(2);
        assert!(parse_core_options(&altered).is_err());
    }

    #[test]
    fn core_option_inverse_preserves_actual_preimage_without_rewriting_canonical_roles() {
        let mut original = rows();
        let core = original
            .iter_mut()
            .find(|r| r.text(0).unwrap() == "Config")
            .unwrap();
        core.values[1] = SqlValue::Text("DISABLE".into());
        core.values[3] = SqlValue::Int(0);
        let core = original
            .iter_mut()
            .find(|r| r.text(0).unwrap() == "Files")
            .unwrap();
        core.values[1] = SqlValue::Text("AUTO".into());
        // An actual system-assigned index name is bound, quoted and restored.
        let core = original
            .iter_mut()
            .find(|r| r.text(0).unwrap() == "SchemaStorage")
            .unwrap();
        core.values[2] = SqlValue::Text("PK_actual]quoted'key".into());
        let mut layout = Layout::test_layout();
        layout.core_options = parse_core_options(&original).unwrap();
        let mut publish = String::new();
        layout.apply_core_options(&mut publish).unwrap();
        assert!(!publish.contains("ALTER TABLE dbo.[Config]"));
        assert!(!publish.contains("ALTER INDEX [ByNameNo_Config]"));
        assert!(publish.contains("ALTER TABLE dbo.[Files] SET (LOCK_ESCALATION = DISABLE)"));
        assert!(publish.contains("ALTER INDEX [PK_actual]]quoted'key] ON dbo.[SchemaStorage] SET (ALLOW_PAGE_LOCKS = OFF)"));
        assert!(publish.contains("name=N'PK_actual]quoted''key'"));
        assert!(!publish.contains("ALTER TABLE dbo.[SchemaStorage] SET (LOCK_ESCALATION"));
        let mut restore = String::new();
        layout.restore_core_options(&mut restore).unwrap();
        assert!(!restore.contains("ALTER TABLE dbo.[Config]"));
        assert!(!restore.contains("ALTER INDEX [ByNameNo_Config]"));
        assert!(restore.contains("ALTER TABLE dbo.[Files] SET (LOCK_ESCALATION = AUTO)"));
        assert!(
            restore.contains(
                "ALTER INDEX [ByNameNo_Files] ON dbo.[Files] SET (ALLOW_PAGE_LOCKS = ON)"
            )
        );
    }
}
