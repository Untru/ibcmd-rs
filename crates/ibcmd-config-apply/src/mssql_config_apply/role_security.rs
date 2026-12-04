//! Bind and verify retained user-security state entirely inside the SQL
//! Server publication transaction. Row values and their digests are never
//! returned to the client or embedded in a recovery artifact.
use std::fmt::Write as _;

use anyhow::Result;

use super::{
    enum_membership_recovery::{RowDigest, typed_digest_body},
    existing_registry_leaf::role_definition_mismatch,
    first::catalog::{Catalog, SwitchCatalog},
    model::{quote_ident, quote_string},
};
use crate::{portable::ROLE_SECURITY_RELATIONS, sql::SqlClient};

pub(super) struct Preservation {
    pub(super) before: String,
    pub(super) after: String,
}

fn capture(sql: &mut String, variable: &str, query: &str, expected: Option<usize>) -> Result<()> {
    writeln!(
        sql,
        "DECLARE {variable} TABLE(Digest varchar(64) NOT NULL,Census bigint NOT NULL); INSERT INTO {variable} EXEC sys.sp_executesql N'{}';",
        quote_string(query)
    )?;
    let census = expected.map_or_else(|| "Census<0".to_owned(), |n| format!("Census<>{n}"));
    writeln!(
        sql,
        "IF (SELECT COUNT_BIG(*) FROM {variable})<>1 OR EXISTS(SELECT 1 FROM {variable} WHERE LEN(Digest)<>64 OR {census}) THROW 57316,'incomplete retained Role security proof',1;"
    )?;
    Ok(())
}

fn compare(sql: &mut String, before: &str, after: &str) -> Result<()> {
    writeln!(
        sql,
        "IF EXISTS(SELECT Digest,Census FROM {before} EXCEPT SELECT Digest,Census FROM {after}) THROW 57316,'retained Role security state changed during publication',1;"
    )?;
    Ok(())
}

pub(super) fn bind(client: &dyn SqlClient, database: &str) -> Result<Preservation> {
    let catalog = Catalog::read(client, database)?;
    let names = ROLE_SECURITY_RELATIONS
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect::<Vec<_>>();
    let mut behavior = names.clone();
    behavior.extend(["Config", "ConfigSave", "Params", "Files"].map(str::to_owned));
    let admission = catalog.generated_admission(&behavior)?;
    let mut before = format!("EXEC sys.sp_executesql N'{}';\n", quote_string(&admission));
    let mut after = before.clone();
    // The per-relation row queries acquire table locks before the catalog
    // digest is captured. They are retained until transaction commit.
    for (index, (name, columns)) in ROLE_SECURITY_RELATIONS.iter().enumerate() {
        let mismatch = role_definition_mismatch("", name, columns);
        let relation = quote_ident(name)?;
        let identity = quote_string(&format!("dbo.{relation}"));
        let definition = format!(
            "IF {mismatch} OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id=OBJECT_ID(N'{identity}',N'U') AND is_masked=1) OR EXISTS(SELECT 1 FROM sys.computed_columns WHERE object_id=OBJECT_ID(N'{identity}',N'U')) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id=OBJECT_ID(N'{identity}',N'U') AND (system_type_id=TYPE_ID(N'sql_variant') OR encryption_type IS NOT NULL)) THROW 57316,'unrepresented retained Role security relation',1;\n"
        );
        before.push_str(&definition);
        after.push_str(&definition);
        let expressions = columns
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Result<Vec<_>>>()?;
        let query = RowDigest::query(&typed_digest_body("dbo", name, &expressions)?);
        let original = format!("@ibcmd_role_before_{index}");
        let resulting = format!("@ibcmd_role_after_{index}");
        capture(&mut before, &original, &query, None)?;
        capture(&mut after, &resulting, &query, None)?;
        compare(&mut after, &original, &resulting)?;
    }
    // The selected catalog query returns exactly (digest, table census).
    // The first-boot storage proof has a different result contract: it
    // appends the three IBVersion identity fields.
    let query = catalog.switch_query(&names, "dbo", SwitchCatalog::Exact)?;
    capture(
        &mut before,
        "@ibcmd_role_catalog_before",
        &query,
        Some(names.len()),
    )?;
    capture(
        &mut after,
        "@ibcmd_role_catalog_after",
        &query,
        Some(names.len()),
    )?;
    compare(
        &mut after,
        "@ibcmd_role_catalog_before",
        "@ibcmd_role_catalog_after",
    )?;
    Ok(Preservation { before, after })
}
