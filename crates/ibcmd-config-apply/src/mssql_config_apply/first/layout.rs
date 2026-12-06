//! Bind physical storage definitions as well as configuration row preimages.

use anyhow::{Result, ensure};

use super::super::model::{quote_ident, quote_string};
use crate::{mssql_platform_profile::MssqlStorageVerification, sql::SqlClient};

pub(super) struct Layout {
    digest: String,
    ib_version: i32,
    platform_version_req: i32,
    physical_ddl: bool,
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
        let rows = client.query_rows(&format!("SELECT COUNT_BIG(*) FROM {db}.dbo.{table}"), &[])?;
        ensure!(
            rows.len() == 1 && rows[0].i64(0)? == 0,
            "first publication found missing or nonempty extension state in {table}"
        );
    }
    Ok(())
}

const STORAGE_TABLES: &str = "N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage',N'IBVersion',N'_YearOffset',N'ConfigCAS',N'ConfigCASSave',N'_ExtensionsInfo',N'_ExtensionsInfoNGS',N'_ExtensionsRestruct',N'_ExtensionsRestructNGS'";

/// Exact measured schema of the two service tables written by the initial
/// executor, and the four empty extension registries it must not touch.
/// Both admitted own-created platform profiles use
/// docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql.
fn service_column_signatures() -> Vec<String> {
    fn plain(
        table: &str,
        ordinal: i32,
        column: &str,
        ty: &str,
        width: i32,
        precision: i32,
    ) -> String {
        // Scale, nullable, identity, computed, rowguid, sparse, column set,
        // filestream, generated, hidden and default are all zero; the type
        // is the underlying system type, not an alias.
        format!("{table}|{ordinal}|{column}|{ty}|{width}|{precision}|0|0|0|0|0|0|0|0|0|0|0|1")
    }
    let mut result = [
        ("DBSchema", 1, "SerializedData", "varbinary", -1, 0),
        ("SchemaStorage", 1, "SchemaID", "int", 4, 10),
        ("SchemaStorage", 2, "Status", "int", 4, 10),
        ("SchemaStorage", 3, "CurrentSchema", "varbinary", -1, 0),
        ("SchemaStorage", 4, "NewGenCreated", "varbinary", -1, 0),
        ("SchemaStorage", 5, "NewGenDropped", "varbinary", -1, 0),
    ]
    .into_iter()
    .map(|(table, ordinal, column, ty, width, precision)| {
        plain(table, ordinal, column, ty, width, precision)
    })
    .collect::<Vec<_>>();
    for table in ["_ExtensionsInfo", "_ExtensionsInfoNGS"] {
        for (ordinal, column, ty, width, precision) in [
            (1, "_IDRRef", "binary", 16, 0),
            (2, "_ExtensionOrder", "numeric", 5, 9),
            (3, "_ExtName", "nvarchar", 510, 0),
            (4, "_UpdateTime", "datetime2", 6, 19),
            (5, "_ExtensionUsePurpose", "numeric", 5, 2),
            (6, "_ExtensionScope", "numeric", 5, 2),
            (7, "_ExtensionZippedInfo", "varbinary", -1, 0),
            (8, "_MasterNode", "nvarchar", -1, 0),
            (9, "_UsedInDistributedInfoBase", "binary", 1, 0),
            (10, "_Version", "timestamp", 8, 0),
        ] {
            result.push(plain(table, ordinal, column, ty, width, precision));
        }
    }
    for table in ["_ExtensionsRestruct", "_ExtensionsRestructNGS"] {
        for (ordinal, column, ty, width, precision) in [
            (1, "_ExtDataID", "binary", 16, 0),
            (2, "_RestructData", "varbinary", -1, 0),
            (3, "_RestructDataInt", "numeric", 5, 9),
            (4, "_RestructDataType", "numeric", 5, 9),
        ] {
            result.push(plain(table, ordinal, column, ty, width, precision));
        }
    }
    result
}

const SERVICE_TABLES: &str = "N'DBSchema',N'SchemaStorage',N'_ExtensionsInfo',N'_ExtensionsInfoNGS',N'_ExtensionsRestruct',N'_ExtensionsRestructNGS'";

fn service_columns_query(prefix: &str) -> String {
    format!(
        "SELECT CONCAT(t.name,N'|',c.column_id,N'|',c.name,N'|',TYPE_NAME(c.user_type_id),N'|',c.max_length,N'|',c.precision,N'|',c.scale,N'|',CONVERT(int,c.is_nullable),N'|',CONVERT(int,c.is_identity),N'|',CONVERT(int,c.is_computed),N'|',CONVERT(int,c.is_rowguidcol),N'|',CONVERT(int,c.is_sparse),N'|',CONVERT(int,c.is_column_set),N'|',CONVERT(int,c.is_filestream),N'|',c.generated_always_type,N'|',CONVERT(int,c.is_hidden),N'|',c.default_object_id,N'|',CASE WHEN c.system_type_id=c.user_type_id THEN 1 ELSE 0 END) AS service_column FROM {prefix}sys.tables t JOIN {prefix}sys.schemas s ON s.schema_id=t.schema_id JOIN {prefix}sys.columns c ON c.object_id=t.object_id WHERE s.name=N'dbo' AND t.name IN({SERVICE_TABLES})"
    )
}

fn require_service_columns(mut actual: Vec<String>) -> Result<()> {
    let mut expected = service_column_signatures();
    expected.sort_unstable();
    actual.sort_unstable();
    ensure!(
        actual == expected,
        "first publication schema service or extension registry columns differ from the measured DDL"
    );
    Ok(())
}

fn service_columns_guard_sql() -> String {
    let expected = service_column_signatures();
    let values = expected
        .iter()
        .map(|line| format!("(N'{}')", quote_string(line)))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        "IF @@TRANCOUNT=0 THROW 57304,'schema service guard requires a transaction',1;\nDECLARE @expected TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @expected VALUES {values};\nDECLARE @actual TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @actual {};\nIF (SELECT COUNT_BIG(*) FROM @actual)<>{} OR EXISTS(SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected) OR EXISTS(SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual) THROW 57304,'first publication schema service or extension registry columns differ from the measured DDL',1;\n",
        service_columns_query(""),
        expected.len()
    );
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&body))
}

/// Compare measured ordinary keys, not server-assigned primary key names.
/// The physical digest additionally binds the actual index names and IDs.
fn service_key_signatures() -> Vec<String> {
    let mut keys = [
        ("SchemaStorage", "SchemaID"),
        ("_ExtensionsInfo", "_IDRRef"),
        ("_ExtensionsInfoNGS", "_IDRRef"),
    ]
    .into_iter()
    .map(|(table, column)| format!("{table}|PRIMARY|1|1|1|0|0|0|1|{column}|0|0"))
    .collect::<Vec<_>>();
    for table in ["_ExtensionsRestruct", "_ExtensionsRestructNGS"] {
        keys.push(format!("{table}|{table}_1|2|0|0|0|0|0|1|_ExtDataID|0|0"));
        keys.push(format!("{table}|{table}_2|2|0|0|0|0|0|1|_ExtDataID|0|0"));
        keys.push(format!(
            "{table}|{table}_2|2|0|0|0|0|0|2|_RestructDataType|0|0"
        ));
    }
    keys
}

fn service_keys_query(prefix: &str) -> String {
    format!(
        "SELECT CONCAT(t.name,N'|',CASE WHEN i.is_primary_key=1 THEN N'PRIMARY' ELSE i.name END,N'|',i.type,N'|',CONVERT(int,i.is_unique),N'|',CONVERT(int,i.is_primary_key),N'|',CONVERT(int,i.is_disabled),N'|',CONVERT(int,i.is_hypothetical),N'|',CONVERT(int,i.has_filter),N'|',k.key_ordinal,N'|',COALESCE(c.name,N'<unclassified>'),N'|',CONVERT(int,k.is_descending_key),N'|',CONVERT(int,k.is_included_column)) AS service_key FROM {prefix}sys.tables t JOIN {prefix}sys.schemas s ON s.schema_id=t.schema_id JOIN {prefix}sys.indexes i ON i.object_id=t.object_id LEFT JOIN {prefix}sys.index_columns k ON k.object_id=i.object_id AND k.index_id=i.index_id LEFT JOIN {prefix}sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id WHERE s.name=N'dbo' AND t.name IN({SERVICE_TABLES}) AND i.index_id>0"
    )
}

fn require_service_keys(mut actual: Vec<String>) -> Result<()> {
    let mut expected = service_key_signatures();
    actual.sort_unstable();
    expected.sort_unstable();
    ensure!(
        actual == expected,
        "first publication schema service or extension registry keys differ from measured DDL"
    );
    Ok(())
}

fn service_keys_guard_sql() -> String {
    let expected = service_key_signatures();
    let values = expected
        .iter()
        .map(|line| format!("(N'{}')", quote_string(line)))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        "IF @@TRANCOUNT=0 THROW 57304,'schema keys guard requires a transaction',1;\nDECLARE @expected TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @expected VALUES {values};\nDECLARE @actual TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @actual {};\nIF (SELECT COUNT_BIG(*) FROM @actual)<>{} OR EXISTS(SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected) OR EXISTS(SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual) THROW 57304,'first publication schema service or extension registry keys differ from measured DDL',1;\n",
        service_keys_query(""),
        expected.len()
    );
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&body))
}

/// Refuse unclassified callbacks and filtering before publication. This is
/// read-only admission, never a change to server/DB permissions or triggers.
fn environment_sql(ddl: bool) -> String {
    let mut sql = format!(
        "IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 THROW 57304,'first publication requires visible storage definitions',1;\nDECLARE @ibcmd_storage_ids TABLE(Id int PRIMARY KEY); INSERT INTO @ibcmd_storage_ids SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN({STORAGE_TABLES});\nIF (SELECT COUNT(*) FROM @ibcmd_storage_ids)<>14 THROW 57304,'first publication lacks required storage tables',1;\nIF EXISTS(SELECT 1 FROM sys.triggers WHERE is_disabled=0 AND parent_id IN(SELECT Id FROM @ibcmd_storage_ids)) THROW 57304,'first publication has unclassified storage callbacks',1;\nIF EXISTS(SELECT 1 FROM sys.foreign_keys WHERE is_disabled=0 AND (parent_object_id IN(SELECT Id FROM @ibcmd_storage_ids) OR referenced_object_id IN(SELECT Id FROM @ibcmd_storage_ids))) THROW 57304,'first publication has unclassified storage dependencies',1;\nIF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id IN(SELECT Id FROM @ibcmd_storage_ids)) THROW 57304,'first publication cannot prove complete unfiltered storage visibility',1;\n"
    );
    if ddl {
        sql.push_str("IF ISNULL(HAS_PERMS_BY_NAME(NULL,NULL,N'VIEW ANY DEFINITION'),0)<>1 THROW 57304,'first DDL publication requires callback metadata visibility',1; IF EXISTS(SELECT 1 FROM sys.server_triggers WHERE is_disabled=0) OR EXISTS(SELECT 1 FROM sys.triggers WHERE parent_class=0 AND is_disabled=0) THROW 57304,'first DDL publication has unclassified DDL callbacks',1;\n");
    }
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&sql))
}

fn query(prefix: &str) -> String {
    // One catalog observation includes definitions and their physical IDs.
    // Names are fixed storage tables, not names from application metadata.
    // Nested XML avoids ambiguous concatenation of nullable catalog values.
    format!(
        r#"SELECT CONVERT(varchar(64),HASHBYTES('SHA2_256',CONVERT(varbinary(max),CONVERT(nvarchar(max),(
 SELECT t.object_id,t.name,t.lock_escalation,
 (SELECT c.column_id,c.name,c.system_type_id,c.user_type_id,c.max_length,c.precision,c.scale,c.collation_name,c.is_nullable,c.is_ansi_padded,c.is_rowguidcol,c.is_identity,c.is_computed,c.is_sparse,
 d.definition AS default_definition,cc.definition AS computed_definition,cc.is_persisted,
 CONVERT(nvarchar(100),ic.seed_value) AS seed_value,CONVERT(nvarchar(100),ic.increment_value) AS increment_value,ic.is_not_for_replication
 FROM {prefix}sys.columns c
 LEFT JOIN {prefix}sys.default_constraints d ON d.object_id=c.default_object_id
 LEFT JOIN {prefix}sys.computed_columns cc ON cc.object_id=c.object_id AND cc.column_id=c.column_id
 LEFT JOIN {prefix}sys.identity_columns ic ON ic.object_id=c.object_id AND ic.column_id=c.column_id
 WHERE c.object_id=t.object_id ORDER BY c.column_id FOR XML PATH('column'),TYPE) AS columns,
 (SELECT i.index_id,i.name,i.type,i.is_unique,i.is_primary_key,i.is_unique_constraint,i.is_disabled,i.is_hypothetical,i.has_filter,i.filter_definition,i.data_space_id,i.fill_factor,i.ignore_dup_key,i.allow_row_locks,i.allow_page_locks,
 (SELECT k.index_column_id,k.column_id,k.key_ordinal,k.is_descending_key,k.is_included_column,k.partition_ordinal FROM {prefix}sys.index_columns k WHERE k.object_id=i.object_id AND k.index_id=i.index_id ORDER BY k.index_column_id FOR XML PATH('key'),TYPE) AS keys
 FROM {prefix}sys.indexes i WHERE i.object_id=t.object_id ORDER BY i.index_id FOR XML PATH('index'),TYPE) AS indexes,
 (SELECT tr.object_id,tr.name,tr.is_disabled,tr.is_instead_of_trigger,o.modify_date,m.definition
 FROM {prefix}sys.triggers tr JOIN {prefix}sys.objects o ON o.object_id=tr.object_id LEFT JOIN {prefix}sys.sql_modules m ON m.object_id=tr.object_id
 WHERE tr.parent_id=t.object_id ORDER BY tr.object_id FOR XML PATH('trigger'),TYPE) AS triggers,
 (SELECT ck.object_id,ck.name,ck.definition,ck.is_disabled,ck.is_not_trusted FROM {prefix}sys.check_constraints ck WHERE ck.parent_object_id=t.object_id ORDER BY ck.object_id FOR XML PATH('check'),TYPE) AS checks,
 (SELECT fk.object_id,fk.name,fk.referenced_object_id,fk.is_disabled,fk.is_not_trusted,fk.delete_referential_action,fk.update_referential_action,
 (SELECT fc.constraint_column_id,fc.parent_column_id,fc.referenced_column_id FROM {prefix}sys.foreign_key_columns fc WHERE fc.constraint_object_id=fk.object_id ORDER BY fc.constraint_column_id FOR XML PATH('column'),TYPE) AS columns
 FROM {prefix}sys.foreign_keys fk WHERE fk.parent_object_id=t.object_id OR fk.referenced_object_id=t.object_id ORDER BY fk.object_id FOR XML PATH('foreign_key'),TYPE) AS foreign_keys
 FROM {prefix}sys.tables t JOIN {prefix}sys.schemas s ON s.schema_id=t.schema_id
 WHERE s.name=N'dbo' AND t.name IN({STORAGE_TABLES})
 ORDER BY t.name FOR XML PATH('table'),ROOT('storage'),TYPE
)))),2),
 (SELECT COUNT_BIG(*) FROM {prefix}dbo.IBVersion),
 (SELECT MIN(IBVersion) FROM {prefix}dbo.IBVersion),
 (SELECT MIN(PlatformVersionReq) FROM {prefix}dbo.IBVersion)"#
    )
}

impl Layout {
    pub(super) fn read(
        client: &dyn SqlClient,
        database: &str,
        profile: &MssqlStorageVerification,
        physical_ddl: bool,
    ) -> Result<Self> {
        let env = format!(
            "USE {};\n{}SELECT CAST(1 AS bigint);",
            quote_ident(database)?,
            environment_sql(physical_ddl)
        );
        let rows = client.query_rows(&env, &[])?;
        ensure!(
            rows.len() == 1 && rows[0].i64(0)? == 1,
            "first publication storage admission returned no receipt"
        );
        let service_rows = client.query_rows(
            &service_columns_query(&format!("{}.", quote_ident(database)?)),
            &[],
        )?;
        require_service_columns(
            service_rows
                .iter()
                .map(|row| Ok(row.text(0)?.to_owned()))
                .collect::<Result<Vec<_>>>()?,
        )?;
        let key_rows = client.query_rows(
            &service_keys_query(&format!("{}.", quote_ident(database)?)),
            &[],
        )?;
        require_service_keys(
            key_rows
                .iter()
                .map(|row| Ok(row.text(0)?.to_owned()))
                .collect::<Result<Vec<_>>>()?,
        )?;
        let rows = client.query_rows(&query(&format!("{}.", quote_ident(database)?)), &[])?;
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
            physical_ddl,
        })
    }

    pub(super) fn digest(&self) -> &str {
        &self.digest
    }

    /// Call only after all row-set storage/offset/extension locks are held.
    /// IBVersion is locked here too, so identity cannot drift after validation.
    pub(super) fn guard_sql(&self) -> String {
        let mut body = String::from(
            "DECLARE @identity_touch int; SELECT TOP(1) @identity_touch=IBVersion FROM dbo.IBVersion WITH(TABLOCKX,HOLDLOCK);\n",
        );
        for table in std::iter::once("_YearOffset").chain(EXTENSION_TABLES.iter().copied()) {
            body.push_str(&format!(
                "SELECT TOP(1) @identity_touch=NULL FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK);\n"
            ));
        }
        body.push_str(&environment_sql(self.physical_ddl));
        body.push_str(&crate::mssql_platform_profile::storage_column_precondition_sql());
        body.push_str(&service_columns_guard_sql());
        body.push_str(&service_keys_guard_sql());
        body.push_str(&format!("DECLARE @layout TABLE(Digest varchar(64),IdentityRows bigint,IBVersion int,PlatformVersionReq int);\nINSERT INTO @layout EXEC sys.sp_executesql N'{}';\nIF NOT EXISTS(SELECT 1 FROM @layout WHERE Digest='{}' AND IdentityRows=1 AND IBVersion={} AND PlatformVersionReq={}) THROW 57304,'physical storage layout or platform identity changed since planning',1;\n",quote_string(&query("")),self.digest,self.ib_version,self.platform_version_req));
        format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&body))
    }

    #[cfg(test)]
    pub(super) fn test_layout() -> Self {
        Self {
            digest: "0".repeat(64),
            ib_version: 1,
            platform_version_req: 1,
            physical_ddl: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_service_columns_require_exact_plain_measured_shape() {
        let mut expected = service_column_signatures();
        expected.reverse();
        require_service_columns(expected.clone()).unwrap();
        let mut extra = expected.clone();
        extra.push("DBSchema|2|Unexpected|timestamp|8|0|0|0|0|0|0|0|0|0|0|0|0|1".into());
        assert!(require_service_columns(extra).is_err());
        assert!(require_service_columns(expected[1..].to_vec()).is_err());
        for (slot, value) in [
            (2, "Unclassified"),
            (3, "binary"),
            (4, "8"),
            (7, "1"),
            (8, "1"),
            (9, "1"),
            (14, "1"),
            (15, "1"),
            (17, "0"),
        ] {
            let mut changed = expected.clone();
            let mut fields = changed[0].split('|').collect::<Vec<_>>();
            fields[slot] = value;
            changed[0] = fields.join("|");
            assert!(
                require_service_columns(changed).is_err(),
                "changed field {slot}"
            );
        }
    }

    #[test]
    fn service_precondition_uses_the_same_exact_bidirectional_schema_check() {
        let sql = service_columns_guard_sql();
        for signature in service_column_signatures() {
            assert!(sql.contains(&signature));
        }
        assert!(sql.contains("schema service guard requires a transaction"));
        assert!(sql.contains("SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected"));
        assert!(sql.contains("SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual"));
        assert!(sql.contains("c.is_identity"));
        assert!(sql.contains("c.is_computed"));
        assert!(sql.contains("c.generated_always_type"));
    }

    #[test]
    fn empty_registry_layout_does_not_admit_unmeasured_columns_or_keys() {
        let columns = service_column_signatures();
        assert_eq!(columns.len(), 34);
        let without = columns
            .iter()
            .filter(|line| !line.starts_with("_ExtensionsInfoNGS|10|"))
            .cloned()
            .collect::<Vec<_>>();
        assert!(require_service_columns(without).is_err());
        let wrong = columns
            .iter()
            .map(|line| {
                line.replace(
                    "_RestructDataType|numeric|5|9",
                    "_RestructDataType|int|4|10",
                )
            })
            .collect();
        assert!(require_service_columns(wrong).is_err());
        let keys = service_key_signatures();
        assert_eq!(keys.len(), 9);
        require_service_keys(keys.clone()).unwrap();
        assert!(require_service_keys(keys[..8].to_vec()).is_err());
        let wrong_key = keys
            .iter()
            .map(|line| line.replace("|2|_RestructDataType|0|0", "|2|_RestructDataInt|0|0"))
            .collect();
        assert!(require_service_keys(wrong_key).is_err());
        assert!(
            service_keys_guard_sql()
                .contains("SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual")
        );
    }
}
