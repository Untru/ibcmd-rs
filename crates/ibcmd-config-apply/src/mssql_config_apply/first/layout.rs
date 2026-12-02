//! Bind physical storage definitions as well as configuration row preimages.

use anyhow::{Result, ensure};

use super::super::model::{quote_ident, quote_string};
use crate::{mssql_platform_profile::MssqlStorageVerification, sql::SqlClient};

pub(super) struct Layout {
    digest: String,
    ib_version: i32,
    platform_version_req: i32,
    query: String,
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
            rows.len() <= 1,
            "extension-state census returned multiple rows"
        );
        if let Some(row) = rows.first() {
            ensure!(
                row.i64(0)? == 0,
                "first publication found existing extension state in {table}"
            );
        }
    }
    Ok(())
}

fn query(catalog: &super::catalog::Catalog) -> Result<String> {
    let names = [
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
    ]
    .map(str::to_owned);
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
    ) -> Result<Self> {
        let catalog = super::catalog::Catalog::read(client, database)?;
        let query = query(&catalog)?;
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
        })
    }

    /// Call only after all row-set storage/offset/extension locks are held.
    /// IBVersion is locked here too, so identity cannot drift after validation.
    pub(super) fn guard_sql(&self) -> String {
        let mut body = String::from(
            "DECLARE @identity_touch int; SELECT TOP(1) @identity_touch=IBVersion FROM dbo.IBVersion WITH(TABLOCKX,HOLDLOCK);\n",
        );
        for table in std::iter::once("_YearOffset").chain(EXTENSION_TABLES.iter().copied()) {
            body.push_str(&format!("IF OBJECT_ID(N'dbo.{table}',N'U') IS NOT NULL SELECT TOP(1) @identity_touch=NULL FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK);\n"));
        }
        body.push_str(&crate::mssql_platform_profile::storage_column_precondition_sql());
        body.push_str(&format!("DECLARE @layout TABLE(Digest varchar(64),IdentityRows bigint,IBVersion int,PlatformVersionReq int);\nINSERT INTO @layout EXEC sys.sp_executesql N'{}';\nIF NOT EXISTS(SELECT 1 FROM @layout WHERE Digest='{}' AND IdentityRows=1 AND IBVersion={} AND PlatformVersionReq={}) THROW 57304,'physical storage layout or platform identity changed since planning',1;\n",quote_string(&self.query),self.digest,self.ib_version,self.platform_version_req));
        format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&body))
    }

    #[cfg(test)]
    pub(super) fn test_layout() -> Self {
        Self {
            digest: "0".repeat(64),
            ib_version: 1,
            platform_version_req: 1,
            query: "SELECT REPLICATE('0',64),1,1,1".into(),
        }
    }
}
