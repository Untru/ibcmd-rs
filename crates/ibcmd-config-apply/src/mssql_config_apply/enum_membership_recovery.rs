//! Transaction-sealed application data postimages for addition recovery.
//! The generated relation is checked separately; all other dbo table rows
//! are bound by a complete order-independent multiset digest. No application
//! row payload leaves SQL Server or appears in the recovery artifact.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use anyhow::{Result, ensure};

use super::{
    first::catalog::GeneratedProof,
    model::{quote_ident, quote_string},
};
use crate::sql::SqlSession;

const INVENTORY: &str = "FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.is_ms_shipped=0";

fn digest_body(table: &str, columns: &[(String, bool)]) -> Result<String> {
    ensure!(!columns.is_empty(), "empty application table column census");
    let mut fields = Vec::new();
    let tagged_hash = |expression: &str| {
        format!(
            "CASE WHEN {expression} IS NULL THEN 0x00 ELSE 0x01+HASHBYTES('SHA2_256',CONVERT(varbinary(max),{expression})) END"
        )
    };
    for (column, is_variant) in columns {
        let name = quote_ident(column)?;
        // Hash the exact binary representation of each non-null value. The
        // tag and fixed-length hash distinguish NULL and zero-length values
        // and remove field-boundary ambiguity without a large-row concat.
        fields.push(tagged_hash(&name));
        if *is_variant {
            // A variant can change its declared type without changing the
            // bytes of the contained scalar. Include its type properties.
            for property in ["BaseType", "Precision", "Scale", "MaxLength", "Collation"] {
                fields.push(tagged_hash(&format!(
                    "CONVERT(nvarchar(128),SQL_VARIANT_PROPERTY({name},N'{property}'))"
                )));
            }
        }
    }
    let table = quote_ident(table)?;
    Ok(format!(
        "SET NOCOUNT ON; DECLARE @ibcmd_digest varbinary(32)=0x0000000000000000000000000000000000000000000000000000000000000000, @ibcmd_row varbinary(32), @ibcmd_count bigint=0; DECLARE ibcmd_rows CURSOR LOCAL FAST_FORWARD FOR SELECT HASHBYTES('SHA2_256',CONVERT(varbinary(max),0x)+{}) AS RowDigest FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK) ORDER BY RowDigest; OPEN ibcmd_rows; FETCH NEXT FROM ibcmd_rows INTO @ibcmd_row; WHILE @@FETCH_STATUS=0 BEGIN IF @ibcmd_row IS NULL THROW 57304,'unable to hash complete application row',1; SET @ibcmd_digest=HASHBYTES('SHA2_256',@ibcmd_digest+@ibcmd_row); SET @ibcmd_count=@ibcmd_count+1; FETCH NEXT FROM ibcmd_rows INTO @ibcmd_row; END; IF @@FETCH_STATUS<>-1 THROW 57304,'incomplete application row digest traversal',1; CLOSE ibcmd_rows; DEALLOCATE ibcmd_rows; IF @ibcmd_count<>(SELECT COUNT_BIG(*) FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK)) THROW 57304,'incomplete application row digest census',1;\n",
        fields.join("+")
    ))
}

pub(super) fn capture(session: &mut dyn SqlSession, excluded: &BTreeSet<&str>) -> Result<String> {
    // A row filter or masked projection could hide a later reference from
    // the digest. Do not claim a complete row census in that environment.
    let visibility = "IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id WHERE t.schema_id=SCHEMA_ID(N'dbo')) OR EXISTS(SELECT 1 FROM sys.masked_columns m JOIN sys.tables t ON t.object_id=m.object_id WHERE t.schema_id=SCHEMA_ID(N'dbo') AND m.is_masked=1) THROW 57304,'Enum membership recovery requires unfiltered unmasked application row visibility',1;\n";
    let columns = session.query_rows(&format!("{visibility} SELECT t.name,c.name,CASE WHEN c.system_type_id=TYPE_ID(N'sql_variant') THEN CONVERT(bigint,1) ELSE CONVERT(bigint,0) END FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id JOIN sys.columns c ON c.object_id=t.object_id WHERE s.name=N'dbo' AND t.is_ms_shipped=0 ORDER BY t.name,c.column_id"), &[])?;
    let mut tables = BTreeMap::<String, Vec<(String, bool)>>::new();
    for row in columns {
        tables
            .entry(row.text(0)?.to_owned())
            .or_default()
            .push((row.text(1)?.to_owned(), row.i64(2)? == 1));
    }
    ensure!(
        excluded
            .iter()
            .all(|name| tables.keys().any(|table| table.eq_ignore_ascii_case(name))),
        "Enum recovery core relation absent from complete inventory"
    );
    let names = tables.keys().cloned().collect::<Vec<_>>();
    let catalog = GeneratedProof::capture_retained(session, names.clone())?;
    let literals = names
        .iter()
        .map(|name| format!("N'{}'", quote_string(name)))
        .collect::<Vec<_>>()
        .join(",");
    let mut guard = format!(
        "IF (SELECT COUNT_BIG(*) {INVENTORY})<>{} OR EXISTS(SELECT 1 {INVENTORY} AND t.name COLLATE Latin1_General_100_BIN2 NOT IN({literals})) THROW 57304,'Enum membership recovery application table inventory changed',1;\n",
        names.len()
    );
    guard.push_str(visibility);
    // Scope declarations separately from the retained core catalog guard.
    writeln!(
        guard,
        "EXEC sys.sp_executesql N'{}';",
        quote_string(&catalog.guard_sql())
    )?;
    for (table, columns) in tables {
        if excluded.iter().any(|name| table.eq_ignore_ascii_case(name)) {
            continue;
        }
        crate::cancel::check()?;
        let body = digest_body(&table, &columns)?;
        let rows = session.query_rows(
            &format!("{body} SELECT CONVERT(varchar(64),@ibcmd_digest,2),@ibcmd_count;"),
            &[],
        )?;
        let [row] = rows.as_slice() else {
            anyhow::bail!("application digest query returned an invalid census")
        };
        let digest = row.text(0)?;
        let count = row.i64(1)?;
        ensure!(
            count >= 0 && digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "invalid application data postimage"
        );
        let verify = format!(
            "{body} IF @ibcmd_count<>{count} OR @ibcmd_digest<>0x{digest} THROW 57304,'Enum membership recovery application data changed',1;"
        );
        writeln!(
            guard,
            "EXEC sys.sp_executesql N'{}';",
            quote_string(&verify)
        )?;
    }
    Ok(guard)
}

#[cfg(test)]
mod tests {
    #[test]
    fn digest_binds_nulls_complete_census_and_variant_type() {
        let body = super::digest_body(
            "table]name",
            &[("ref]col".into(), false), ("value".into(), true)],
        )
        .unwrap();
        assert!(body.contains("FROM dbo.[table]]name] WITH(TABLOCKX,HOLDLOCK)"));
        assert!(body.contains("CASE WHEN [ref]]col] IS NULL THEN 0x00 ELSE 0x01+HASHBYTES"));
        assert!(body.contains("SQL_VARIANT_PROPERTY([value],N'BaseType')"));
        assert!(
            body.contains("@@FETCH_STATUS<>-1")
                && body.contains("@ibcmd_count<>(SELECT COUNT_BIG(*)")
        );
    }
}
