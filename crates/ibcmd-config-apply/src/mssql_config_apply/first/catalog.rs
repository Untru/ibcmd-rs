//! Named system-catalog projections shared by storage and generated postimages.
use super::super::model::{quote_ident, quote_string};
use crate::sql::{SqlClient, SqlRow, SqlSession};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

const VIEWS: &[&str] = &[
    "tables",
    "columns",
    "indexes",
    "index_columns",
    "partitions",
    "allocation_units",
    "objects",
    "triggers",
    "sql_modules",
    "default_constraints",
    "computed_columns",
    "identity_columns",
    "key_constraints",
    "check_constraints",
    "foreign_keys",
    "foreign_key_columns",
    "sql_expression_dependencies",
    "stats",
    "stats_columns",
    "security_predicates",
    "change_tracking_tables",
    "fulltext_indexes",
    "fulltext_index_columns",
    "database_permissions",
    "extended_properties",
    "types",
    "xml_schema_collections",
    "schemas",
    "database_principals",
];

const TABLE_CATALOG: &str = "tables";
const PARTITION_CATALOG: &str = "partitions";
const ALLOCATION_CATALOG: &str = "allocation_units";
const MODIFICATION_DATE: &str = "modify_date";

#[derive(Clone, Debug)]
struct Field {
    name: String,
    kind: String,
}
#[derive(Clone, Debug)]
pub(in crate::mssql_config_apply) struct Catalog {
    fields: BTreeMap<String, Vec<Field>>,
}

fn view_list() -> String {
    VIEWS
        .iter()
        .map(|v| format!("N'{v}'"))
        .collect::<Vec<_>>()
        .join(",")
}
fn schema_query() -> String {
    format!(
        "SELECT o.name,c.name,TYPE_NAME(c.system_type_id) FROM sys.all_objects o JOIN sys.all_columns c ON c.object_id=o.object_id WHERE o.schema_id=SCHEMA_ID(N'sys') AND o.name IN ({}) ORDER BY o.name,c.column_id",
        view_list()
    )
}

pub(super) fn visibility_sql() -> &'static str {
    "IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'ALTER ANY ROLE'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 57304,'complete catalog recovery proof requires database metadata and security visibility',1;\n"
}

fn names_xml<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    format!(
        "<names>{}</names>",
        names
            .into_iter()
            .map(|n| format!(
                "<n>{}</n>",
                n.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            ))
            .collect::<String>()
    )
}

/// Call only in a database whose complete core metadata is visible. No
/// callback is disabled or removed to manufacture an admissible environment.
pub(in crate::mssql_config_apply) fn callback_admission(names: &[String]) -> Result<String> {
    let xml = names_xml(names.iter().map(|n| n.as_str()));
    Ok(format!(
        "SET QUOTED_IDENTIFIER ON; IF ISNULL(HAS_PERMS_BY_NAME(NULL,NULL,N'VIEW ANY DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'SERVER') WHERE permission_name=N'VIEW ANY SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(NULL,NULL,N'VIEW ANY SECURITY DEFINITION'),0)<>1) THROW 57304,'first publication requires complete server callback metadata visibility',1; DECLARE @ibcmd_callback_names xml=N'{}'; IF EXISTS(SELECT 1 FROM sys.server_triggers) OR EXISTS(SELECT 1 FROM sys.triggers tr WHERE tr.parent_class=0 OR (tr.parent_class=1 AND EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE t.object_id=tr.parent_id AND s.name=N'dbo' AND EXISTS(SELECT 1 FROM @ibcmd_callback_names.nodes('/names/n') w(n) WHERE t.name=w.n.value('.','nvarchar(128)'))))) THROW 57304,'unrepresented core DML or global DDL callback prevents first publication or recovery',1;\n",
        quote_string(&xml)
    ))
}

/// A retained data-only switch changes the public allocation during apply
/// and the table modification timestamp even after an exact inverse.
/// These projections are deliberately scoped to the affected tables only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::mssql_config_apply) enum SwitchCatalog {
    Exact,
    Definition,
    Restored,
}

impl Catalog {
    pub(in crate::mssql_config_apply) fn generated_admission(
        &self,
        names: &[String],
    ) -> Result<String> {
        let xml = names_xml(names.iter().map(|n| n.as_str()));
        let selected = "s.name=N'dbo' AND EXISTS(SELECT 1 FROM @ibcmd_generated_names.nodes('/names/n') w(n) WHERE t.name=w.n.value('.','nvarchar(128)'))";
        let ids = format!(
            "SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE {selected}"
        );
        let mut sql = format!(
            "SET QUOTED_IDENTIFIER ON; DECLARE @ibcmd_generated_names xml=N'{}';\n",
            quote_string(&xml)
        );
        for field in [
            "is_memory_optimized",
            "temporal_type",
            "is_filetable",
            "is_external",
            "is_remote_data_archive_enabled",
            "is_node",
            "is_edge",
            "ledger_type",
            "is_dropped_ledger_table",
        ] {
            if self
                .fields
                .get("tables")
                .is_some_and(|v| v.iter().any(|f| f.name == field))
            {
                sql.push_str(&format!("IF EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE {selected} AND ISNULL(t.{},0)<>0) THROW 57304,'unrepresented generated table storage feature',1;\n",quote_ident(field)?));
            }
        }
        for (view, predicate) in [
            ("triggers", format!("parent_id IN ({ids})")),
            ("check_constraints", format!("parent_object_id IN ({ids})")),
            (
                "foreign_keys",
                format!("parent_object_id IN ({ids}) OR referenced_object_id IN ({ids})"),
            ),
            (
                "security_predicates",
                format!("target_object_id IN ({ids})"),
            ),
            ("change_tracking_tables", format!("object_id IN ({ids})")),
            ("fulltext_indexes", format!("object_id IN ({ids})")),
            (
                "indexes",
                format!(
                    "object_id IN ({ids}) AND (type NOT IN(0,1,2) OR is_disabled=1 OR is_hypothetical=1 OR has_filter=1)"
                ),
            ),
        ] {
            if self.fields.contains_key(view) {
                sql.push_str(&format!("IF EXISTS(SELECT 1 FROM sys.{} WHERE {predicate}) THROW 57304,'unrepresented generated table dependency or physical feature',1;\n",quote_ident(view)?));
            }
        }
        sql.push_str(&format!("IF EXISTS(SELECT 1 FROM sys.sql_expression_dependencies d CROSS JOIN sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE (d.referenced_id=t.object_id OR (d.referenced_entity_name=t.name AND (d.referenced_schema_name IS NULL OR d.referenced_schema_name=s.name) AND (d.referenced_database_name IS NULL OR d.referenced_database_name=DB_NAME()))) AND {selected} AND d.referencing_id<>t.object_id AND NOT EXISTS(SELECT 1 FROM sys.objects own WHERE own.object_id=d.referencing_id AND own.parent_object_id=t.object_id)) THROW 57304,'unrepresented external generated table dependency',1;\n"));
        Ok(sql)
    }
    fn parse(rows: Vec<SqlRow>) -> Result<Self> {
        let mut fields: BTreeMap<String, Vec<Field>> = BTreeMap::new();
        for row in rows {
            let view = row.text(0)?.to_owned();
            ensure!(VIEWS.contains(&view.as_str()), "unexpected catalog view");
            fields.entry(view).or_default().push(Field {
                name: row.text(1)?.to_owned(),
                kind: row.text(2)?.to_owned(),
            });
        }
        for required in [
            "tables",
            "columns",
            "indexes",
            "index_columns",
            "partitions",
            "allocation_units",
            "objects",
            "database_permissions",
            "extended_properties",
            "sql_expression_dependencies",
        ] {
            ensure!(
                fields.contains_key(required),
                "required SQL Server catalog unavailable: {required}"
            );
        }
        Ok(Self { fields })
    }
    pub(in crate::mssql_config_apply) fn read(
        client: &dyn SqlClient,
        database: &str,
    ) -> Result<Self> {
        Self::parse(client.query_rows(
            &format!(
                "USE {};{}{}",
                quote_ident(database)?,
                visibility_sql(),
                schema_query()
            ),
            &[],
        )?)
    }
    pub(in crate::mssql_config_apply) fn read_session(
        session: &mut dyn SqlSession,
    ) -> Result<Self> {
        Self::parse(session.query_rows(&format!("{}{}", visibility_sql(), schema_query()), &[])?)
    }

    fn projection(&self, view: &str, alias: &str) -> Result<String> {
        self.projection_mode(view, alias, SwitchCatalog::Exact)
    }

    fn projection_mode(&self, view: &str, alias: &str, mode: SwitchCatalog) -> Result<String> {
        let fields = self
            .fields
            .get(view)
            .context("catalog projection view absent")?;
        let mut out = Vec::new();
        for field in fields {
            if mode != SwitchCatalog::Exact
                && view == TABLE_CATALOG
                && field.name == MODIFICATION_DATE
            {
                continue;
            }
            // Approximate counts/page use and identity/ANALYZE-style data
            // progress are not persistent structural definitions.
            let volatile = match view {
                "partitions" => field.name == "rows",
                "allocation_units" => matches!(
                    field.name.as_str(),
                    "total_pages" | "used_pages" | "data_pages"
                ),
                "identity_columns" => field.name == "last_value",
                "stats" => matches!(
                    field.name.as_str(),
                    "stats_generation_method" | "stats_generation_method_desc"
                ),
                _ => false,
            };
            if volatile {
                continue;
            }
            let name = quote_ident(&field.name)?;
            let value = format!("{alias}.{name}");
            if field.kind == "sql_variant" {
                out.push(format!("CONVERT(varbinary(max),{value}) AS {name}"));
                for property in ["BaseType", "Precision", "Scale", "MaxLength", "Collation"] {
                    out.push(format!(
                        "CONVERT(nvarchar(128),SQL_VARIANT_PROPERTY({value},N'{property}')) AS {}",
                        quote_ident(&format!("{}_{}", field.name, property))?
                    ));
                }
            } else if matches!(
                field.kind.as_str(),
                "char" | "varchar" | "nchar" | "nvarchar" | "text" | "ntext" | "sysname"
            ) {
                // Binary text preserves exact definition bytes, including
                // characters XML itself cannot represent as text nodes.
                out.push(format!("CONVERT(varbinary(max),{value}) AS {name}"));
            } else {
                out.push(value)
            }
        }
        ensure!(!out.is_empty(), "empty catalog projection");
        Ok(out.join(","))
    }
    fn rows(
        &self,
        view: &str,
        alias: &str,
        predicate: &str,
        order: &str,
        element: &str,
    ) -> Result<String> {
        if !self.fields.contains_key(view) {
            return Ok("CAST(NULL AS xml)".into());
        }
        Ok(format!(
            "(SELECT {} FROM sys.{} {alias} WHERE {predicate} ORDER BY {order} FOR XML PATH('{element}'),ELEMENTS XSINIL,TYPE)",
            self.projection(view, alias)?,
            quote_ident(view)?
        ))
    }
    pub(super) fn query(&self, names: &[String]) -> Result<String> {
        self.query_columns(names, "dbo", false, SwitchCatalog::Exact)
    }
    pub(in crate::mssql_config_apply) fn storage_query(&self, names: &[String]) -> Result<String> {
        self.query_columns(names, "dbo", true, SwitchCatalog::Exact)
    }
    pub(in crate::mssql_config_apply) fn switch_query(
        &self,
        names: &[String],
        schema: &str,
        mode: SwitchCatalog,
    ) -> Result<String> {
        self.query_columns(names, schema, false, mode)
    }
    fn query_columns(
        &self,
        names: &[String],
        schema: &str,
        identity: bool,
        mode: SwitchCatalog,
    ) -> Result<String> {
        quote_ident(schema)?;
        let schema = quote_string(schema);
        let names = names.iter().collect::<BTreeSet<_>>();
        let xml = names_xml(names.iter().map(|n| n.as_str()));
        let mut nested = Vec::new();
        for (view, alias, predicate, order, element) in [
            (
                "columns",
                "c",
                "c.object_id=t.object_id",
                "c.column_id",
                "column",
            ),
            (
                "default_constraints",
                "dc",
                "dc.parent_object_id=t.object_id",
                "dc.object_id",
                "default",
            ),
            (
                "computed_columns",
                "cc",
                "cc.object_id=t.object_id",
                "cc.column_id",
                "computed",
            ),
            (
                "identity_columns",
                "ic",
                "ic.object_id=t.object_id",
                "ic.column_id",
                "identity",
            ),
            (
                "objects",
                "o",
                "o.parent_object_id=t.object_id",
                "o.object_id",
                "owned_object",
            ),
            (
                "key_constraints",
                "kc",
                "kc.parent_object_id=t.object_id",
                "kc.object_id",
                "key_constraint",
            ),
            (
                "check_constraints",
                "ck",
                "ck.parent_object_id=t.object_id",
                "ck.object_id",
                "check_constraint",
            ),
            (
                "foreign_keys",
                "fk",
                "fk.parent_object_id=t.object_id OR fk.referenced_object_id=t.object_id",
                "fk.object_id",
                "foreign_key",
            ),
            (
                "foreign_key_columns",
                "fc",
                "fc.parent_object_id=t.object_id OR fc.referenced_object_id=t.object_id",
                "fc.constraint_object_id,fc.constraint_column_id",
                "foreign_key_column",
            ),
            (
                "triggers",
                "tr",
                "tr.parent_id=t.object_id",
                "tr.object_id",
                "trigger",
            ),
            (
                "sql_modules",
                "sm",
                "EXISTS(SELECT 1 FROM sys.objects owned WHERE owned.object_id=sm.object_id AND owned.parent_object_id=t.object_id)",
                "sm.object_id",
                "module",
            ),
            (
                "index_columns",
                "ik",
                "ik.object_id=t.object_id",
                "ik.index_id,ik.index_column_id",
                "index_column",
            ),
            (
                "indexes",
                "ix",
                "ix.object_id=t.object_id",
                "ix.index_id",
                "index",
            ),
            (
                "partitions",
                "p",
                "p.object_id=t.object_id",
                "p.index_id,p.partition_number",
                "partition",
            ),
            (
                "allocation_units",
                "au",
                "EXISTS(SELECT 1 FROM sys.partitions p WHERE p.object_id=t.object_id AND ((au.type IN(1,3) AND au.container_id=p.hobt_id) OR (au.type=2 AND au.container_id=p.partition_id)))",
                "au.allocation_unit_id",
                "allocation",
            ),
            (
                "stats",
                "st",
                "st.object_id=t.object_id AND st.user_created=1",
                "st.stats_id",
                "user_statistic",
            ),
            (
                "stats_columns",
                "sc",
                "sc.object_id=t.object_id AND EXISTS(SELECT 1 FROM sys.stats st WHERE st.object_id=sc.object_id AND st.stats_id=sc.stats_id AND st.user_created=1)",
                "sc.stats_id,sc.stats_column_id",
                "user_statistic_column",
            ),
            (
                "database_permissions",
                "dp",
                "dp.class=1 AND (dp.major_id=t.object_id OR EXISTS(SELECT 1 FROM sys.objects owned WHERE owned.object_id=dp.major_id AND owned.parent_object_id=t.object_id))",
                "dp.class,dp.major_id,dp.minor_id,dp.grantee_principal_id,dp.grantor_principal_id,dp.type",
                "permission",
            ),
            (
                "extended_properties",
                "ep",
                "(ep.class=1 AND (ep.major_id=t.object_id OR EXISTS(SELECT 1 FROM sys.objects owned WHERE owned.object_id=ep.major_id AND owned.parent_object_id=t.object_id))) OR (ep.class=7 AND ep.major_id=t.object_id)",
                "ep.class,ep.major_id,ep.minor_id,ep.name",
                "extended_property",
            ),
            (
                "sql_expression_dependencies",
                "dep",
                "dep.referencing_id=t.object_id OR dep.referenced_id=t.object_id OR (dep.referenced_entity_name=t.name AND (dep.referenced_schema_name IS NULL OR dep.referenced_schema_name=s.name) AND (dep.referenced_database_name IS NULL OR dep.referenced_database_name=DB_NAME()))",
                "dep.referencing_id,dep.referencing_minor_id,dep.referenced_class,dep.referenced_id,dep.referenced_minor_id,dep.referenced_server_name,dep.referenced_database_name,dep.referenced_schema_name,dep.referenced_entity_name",
                "dependency",
            ),
            (
                "types",
                "ty",
                "EXISTS(SELECT 1 FROM sys.columns c WHERE c.object_id=t.object_id AND c.user_type_id=ty.user_type_id)",
                "ty.user_type_id",
                "type",
            ),
            (
                "xml_schema_collections",
                "xs",
                "EXISTS(SELECT 1 FROM sys.columns c WHERE c.object_id=t.object_id AND c.xml_collection_id=xs.xml_collection_id)",
                "xs.xml_collection_id",
                "xml_collection",
            ),
            (
                "database_principals",
                "pr",
                "pr.principal_id=COALESCE(t.principal_id,s.principal_id)",
                "pr.principal_id",
                "owner",
            ),
            (
                "security_predicates",
                "sp",
                "sp.target_object_id=t.object_id",
                "sp.object_id,sp.security_predicate_id",
                "security_predicate",
            ),
            (
                "fulltext_indexes",
                "fi",
                "fi.object_id=t.object_id",
                "fi.object_id",
                "fulltext_index",
            ),
            (
                "fulltext_index_columns",
                "fic",
                "fic.object_id=t.object_id",
                "fic.column_id",
                "fulltext_column",
            ),
            (
                "change_tracking_tables",
                "ct",
                "ct.object_id=t.object_id",
                "ct.object_id",
                "change_tracking",
            ),
        ] {
            // While the original allocation is held elsewhere, its page and
            // partition identities are independently bound. The normalized
            // restored proof below includes both views in full again.
            if mode == SwitchCatalog::Definition
                && [PARTITION_CATALOG, ALLOCATION_CATALOG].contains(&view)
            {
                continue;
            }
            nested.push(format!(
                "{} AS {}",
                self.rows(view, alias, predicate, order, element)?,
                quote_ident(view)?
            ));
        }
        let census = format!(
            "(SELECT o.name,c.column_id,c.name,c.system_type_id,c.user_type_id,c.max_length,c.precision,c.scale,c.is_nullable FROM sys.all_objects o JOIN sys.all_columns c ON c.object_id=o.object_id WHERE o.schema_id=SCHEMA_ID(N'sys') AND o.name IN ({}) ORDER BY o.name,c.column_id FOR XML PATH('field'),ROOT('catalog_schema'),ELEMENTS XSINIL,TYPE)",
            view_list()
        );
        let result_columns = if identity {
            "(SELECT COUNT_BIG(*) FROM dbo.IBVersion),(SELECT MIN(IBVersion) FROM dbo.IBVersion),(SELECT MIN(PlatformVersionReq) FROM dbo.IBVersion)".to_owned()
        } else {
            format!(
                "(SELECT COUNT_BIG(*) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'{schema}' AND EXISTS(SELECT 1 FROM @ibcmd_catalog_names.nodes('/names/n') w(n) WHERE t.name=w.n.value('.','nvarchar(128)')))"
            )
        };
        Ok(format!(
            "SET QUOTED_IDENTIFIER ON; {}DECLARE @ibcmd_catalog_names xml=N'{}';\nIF EXISTS(SELECT 1 FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'{schema}' AND EXISTS(SELECT 1 FROM @ibcmd_catalog_names.nodes('/names/n') w(n) WHERE t.name=w.n.value('.','nvarchar(128)')) AND ISNULL(HAS_PERMS_BY_NAME(QUOTENAME(s.name)+N'.'+QUOTENAME(t.name),N'OBJECT',N'VIEW DEFINITION'),0)<>1) THROW 57304,'generated table metadata is not fully visible',1;\nSELECT CONVERT(varchar(64),HASHBYTES('SHA2_256',CONVERT(varbinary(max),CONVERT(nvarchar(max),(SELECT DB_ID() AS database_id,d.create_date AS database_create_date,d.service_broker_guid,{census} AS catalog_schema,(SELECT {},s.name AS schema_name,s.principal_id AS schema_owner,{} FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'{schema}' AND EXISTS(SELECT 1 FROM @ibcmd_catalog_names.nodes('/names/n') w(n) WHERE t.name=w.n.value('.','nvarchar(128)')) ORDER BY t.name FOR XML PATH('table'),ROOT('tables'),ELEMENTS XSINIL,TYPE) AS objects FROM sys.databases d WHERE d.database_id=DB_ID() FOR XML PATH('physical_catalog'),ELEMENTS XSINIL,TYPE)))),2),{result_columns};",
            visibility_sql(),
            quote_string(&xml),
            self.projection_mode("tables", "t", mode)?,
            nested.join(",")
        ))
    }
}

#[derive(Debug)]
pub(in crate::mssql_config_apply) struct GeneratedProof {
    pub digest: String,
    pub names: Vec<String>,
    pub query: String,
}
impl GeneratedProof {
    pub(super) fn capture(session: &mut dyn SqlSession, names: Vec<String>) -> Result<Self> {
        let catalog = Catalog::read_session(session)?;
        let query = format!(
            "{}{}",
            catalog.generated_admission(&names)?,
            catalog.query(&names)?
        );
        Self::capture_query(session, names, query)
    }

    /// Retained relation identities, including already existing core tables.
    /// The caller supplies their own behavioral and exact row assertions.
    pub(in crate::mssql_config_apply) fn capture_retained(
        session: &mut dyn SqlSession,
        names: Vec<String>,
    ) -> Result<Self> {
        let catalog = Catalog::read_session(session)?;
        let query = catalog.query(&names)?;
        Self::capture_query(session, names, query)
    }

    /// Read-only preflight with a complete caller-supplied lock/row proof.
    /// The same catalog identity is rechecked in the publication transaction.
    pub(in crate::mssql_config_apply) fn retained_preflight(
        client: &dyn SqlClient,
        database: &str,
        names: Vec<String>,
        guard: &str,
    ) -> Result<Self> {
        let catalog = Catalog::read(client, database)?;
        let query = catalog.query(&names)?;
        Self::preflight_query(client, database, names, guard, query)
    }

    pub(in crate::mssql_config_apply) fn preflight_query(
        client: &dyn SqlClient,
        database: &str,
        names: Vec<String>,
        guard: &str,
        query: String,
    ) -> Result<Self> {
        let sql = format!(
            "USE {}; SET XACT_ABORT ON; SET LOCK_TIMEOUT 30000; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; BEGIN TRY BEGIN TRANSACTION;\n{guard}\n{query}\nROLLBACK TRANSACTION; END TRY BEGIN CATCH IF @@TRANCOUNT>0 ROLLBACK TRANSACTION; THROW; END CATCH;",
            quote_ident(database)?
        );
        Self::from_rows(names, query, client.query_rows(&sql, &[])?)
    }

    pub(in crate::mssql_config_apply) fn capture_query(
        session: &mut dyn SqlSession,
        names: Vec<String>,
        query: String,
    ) -> Result<Self> {
        let rows = session.query_rows(&query, &[])?;
        Self::from_rows(names, query, rows)
    }

    fn from_rows(names: Vec<String>, query: String, rows: Vec<SqlRow>) -> Result<Self> {
        ensure!(
            rows.len() == 1 && rows[0].i64(1)? == i64::try_from(names.len())?,
            "generated relation inventory differs under transaction locks"
        );
        let digest = rows[0].text(0)?.to_owned();
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid generated catalog digest"
        );
        Ok(Self {
            digest,
            names,
            query,
        })
    }
    pub(in crate::mssql_config_apply) fn guard_sql(&self) -> String {
        format!(
            "DECLARE @ibcmd_generated_proof TABLE(Digest varchar(64),Tables bigint); INSERT INTO @ibcmd_generated_proof EXEC sys.sp_executesql N'{}'; IF NOT EXISTS(SELECT 1 FROM @ibcmd_generated_proof WHERE Digest='{}' AND Tables={}) THROW 57304,'generated physical generation or complete catalog definition changed',1;\n",
            quote_string(&self.query),
            self.digest,
            self.names.len()
        )
    }
}

#[cfg(test)]
mod live;

#[cfg(test)]
mod regression;
