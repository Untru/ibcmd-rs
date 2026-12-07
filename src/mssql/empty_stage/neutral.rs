//! A live full-tree import may retain the target's representation of the same
//! root or business-process flowchart. Compilation itself still uses only XML.

use anyhow::{Context, Result, ensure};

use super::{EmptyStage, EmptyStageRow, SqlExec, inflate_raw};
use crate::mssql::{ensure_online, quote_ident, quote_string};
use crate::mssql_effective_row::alias_pattern;
use crate::sql::SqlParam;

fn counter(plain: &[u8]) -> Option<(&[u8], u32)> {
    let body = plain.strip_suffix(b"}")?;
    let comma = body.iter().rposition(|&byte| byte == b',')?;
    let digits = &body[comma + 1..];
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some((
        &body[..comma],
        std::str::from_utf8(digits).ok()?.parse().ok()?,
    ))
}

// A stored row is eligible only when the entire raw DEFLATE stream accounts
// for its bytes. The source provides an upper bound on the decoded size.
fn stored_plain(blob: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut plain = Vec::with_capacity(limit.checked_add(1)?);
    let mut decoder = flate2::Decompress::new(false);
    let status = decoder
        .decompress_vec(blob, &mut plain, flate2::FlushDecompress::Finish)
        .ok()?;
    (status == flate2::Status::StreamEnd
        && decoder.total_in() == blob.len() as u64
        && plain.len() <= limit)
        .then_some(plain)
}

fn same_flowchart(compiled: &[u8], stored: &[u8]) -> bool {
    compiled == stored
        || matches!((counter(compiled), counter(stored)),
        (Some((left, items)), Some((right, high_water))) if left == right && items <= high_water)
}

fn retain_row(
    sql: &SqlExec,
    database: &str,
    row: &mut EmptyStageRow,
    flowchart: bool,
) -> Result<bool> {
    // This route always has the direct prepared SQL client. Read the row's
    // actual attribute header, rather than inferring it from its payload.
    ensure_online("run a query")?;
    let client = sql
        .client()
        .context("neutral retention requires the prepared SQL client")?;
    let query = format!(
        "SELECT FileName, DataSize, BinaryData, Attributes FROM {}.dbo.Config \
         WHERE PartNo = 0 AND (FileName = @P1 OR FileName LIKE @P2 ESCAPE N'\\')",
        quote_ident(database),
    );
    let pattern = alias_pattern(&row.file_name);
    let mut candidates = Vec::new();
    client.read_rows(
        &query,
        &[SqlParam::Text(&row.file_name), SqlParam::Text(&pattern)],
        &mut |mut result| {
            ensure!(
                result.result_set == 0 && result.values.len() == 4,
                "invalid retained header projection"
            );
            candidates.push((
                result.take_text(0)?,
                result.i64(1)?,
                result.take_binary(2)?,
                result.i64(3)?,
            ));
            Ok(())
        },
    )?;
    let Some((name, size, blob, attributes)) = candidates.pop() else {
        return Ok(false);
    };
    // An alias or multipart body needs its generation/assembly context.
    if !candidates.is_empty()
        || !name.eq_ignore_ascii_case(&row.file_name)
        || blob.len() > crate::mssql::CONFIG_ROW_PART_BYTES
        || usize::try_from(size).ok() != Some(blob.len())
    {
        return Ok(false);
    }
    let compiled = inflate_raw(&row.blob)?;
    // A u32 counter can grow from one digit to ten.
    let limit = compiled.len() + if flowchart { 9 } else { 0 };
    let Some(active) = stored_plain(&blob, limit) else {
        return Ok(false);
    };
    let equivalent = if flowchart {
        same_flowchart(&compiled, &active)
    } else {
        compiled == active
    };
    if !equivalent {
        return Ok(false);
    }
    // The measured ordinary base-free header and its StageIdentity carry
    // zero attributes and the exact canonical file name. Do not retain a
    // byte-equivalent payload under an unsupported header or spelling.
    ensure!(
        name == row.file_name && attributes == 0,
        "unsupported retained root or flowchart name/attributes: the prepared stage requires an exact name and zero attributes"
    );
    row.blob = blob;
    row.plain = Some(active);
    Ok(true)
}

pub(super) fn retain(stage: &mut EmptyStage, sql: &SqlExec, database: &str) -> Result<Vec<String>> {
    let mut retained = Vec::new();
    let Some(root) = stage.service.iter_mut().find(|row| row.file_name == "root") else {
        return Ok(retained);
    };
    if !retain_row(sql, database, root, false)? {
        return Ok(retained);
    }
    retained.push(root.file_name.clone());
    let Some(suffix) = crate::metadata_model::bodies_rows::body_row_suffix("BusinessProcess")
    else {
        return Ok(retained);
    };
    for object in stage
        .objects
        .iter_mut()
        .filter(|object| object.kind == "BusinessProcess")
    {
        let name = format!("{}.{suffix}", object.uuid);
        if let Some(row) = object.rows.iter_mut().find(|row| row.file_name == name)
            && retain_row(sql, database, row, true)?
        {
            retained.push(name);
        }
    }
    Ok(retained)
}

/// Recheck every borrowed value inside the ConfigSave transaction, before
/// replacing the previous stage. Range locks also cover absent aliases/parts.
pub(super) fn guard_sql(names: &[String], stage: &str) -> String {
    if names.is_empty() {
        return String::new();
    }
    let rows = names
        .iter()
        .map(|name| {
            format!(
                "(N'{}',N'{}')",
                quote_string(name),
                quote_string(&alias_pattern(name))
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "DECLARE @retained TABLE (name nvarchar(128) PRIMARY KEY, alias_pattern nvarchar(200));
        INSERT INTO @retained (name,alias_pattern) SELECT name,pattern FROM (VALUES {rows}) v(name,pattern);
        IF EXISTS (SELECT 1 FROM @retained n
        LEFT JOIN {stage} s ON s.FileName = n.name COLLATE DATABASE_DEFAULT AND s.PartNo = 0
        LEFT JOIN dbo.Config c WITH (UPDLOCK,HOLDLOCK) ON c.FileName = n.name COLLATE DATABASE_DEFAULT AND c.PartNo = 0
        WHERE c.FileName IS NULL OR s.FileName IS NULL OR c.BinaryData IS NULL
           OR c.Attributes IS NULL OR c.Attributes <> 0
           OR DATALENGTH(c.FileName) <> DATALENGTH(s.FileName)
           OR CONVERT(varbinary(max), c.FileName) <> CONVERT(varbinary(max), s.FileName)
           OR c.DataSize IS NULL OR c.DataSize <> s.DataSize
           OR DATALENGTH(c.BinaryData) <> s.DataSize OR c.BinaryData <> s.BinaryData
           OR EXISTS (SELECT 1 FROM dbo.Config a WITH (UPDLOCK,HOLDLOCK)
               WHERE a.FileName LIKE n.alias_pattern COLLATE DATABASE_DEFAULT ESCAPE N'\\'
                  OR (a.FileName = n.name COLLATE DATABASE_DEFAULT AND a.PartNo <> 0)))
        THROW 55006, 'An active root or flowchart changed during import. Retry the import.', 1;\n"
    )
}

/// Check every column of the borrowed rows before completing the inner
/// staging transaction. The protected outer transaction additionally binds
/// the whole prepared payload roster and the unchanged source snapshot.
pub(super) fn postimage_sql(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let projection = |table: &str, alias: &str| {
        format!(
            "SELECT CONVERT(varbinary(max), {alias}.FileName), DATALENGTH({alias}.FileName), \
        {alias}.PartNo, {alias}.Creation, {alias}.Modified, {alias}.Attributes, {alias}.DataSize, \
        CONVERT(varbinary(max), {alias}.BinaryData), DATALENGTH({alias}.BinaryData) \
        FROM dbo.{table} {alias} JOIN @retained n ON n.name COLLATE DATABASE_DEFAULT = {alias}.FileName \
        WHERE {alias}.PartNo = 0"
        )
    };
    let source = projection("Config", "c");
    let staged = projection("ConfigSave", "s");
    format!(
        "IF EXISTS (SELECT 1 FROM @retained n
            LEFT JOIN dbo.ConfigSave s ON s.FileName = n.name COLLATE DATABASE_DEFAULT AND s.PartNo = 0
            WHERE s.FileName IS NULL OR s.Attributes IS NULL OR s.Attributes <> 0
               OR DATALENGTH(s.FileName) <> DATALENGTH(n.name)
               OR CONVERT(varbinary(max), s.FileName) <> CONVERT(varbinary(max), n.name))
            OR EXISTS ({source} EXCEPT {staged}) OR EXISTS ({staged} EXCEPT {source}) \
        THROW 55007, 'A retained root or flowchart header or payload changed in ConfigSave', 1;\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{
        Dbms, ScriptVariables, SqlClient, SqlLogin, SqlParam, SqlRow, SqlTarget, SqlValue,
    };
    use anyhow::bail;

    struct RetentionProbe {
        name: String,
        attributes: SqlValue,
        blob: Vec<u8>,
    }

    impl SqlClient for RetentionProbe {
        fn dbms(&self) -> Dbms {
            Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
            bail!("unexpected write")
        }
        fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
            bail!("unexpected write")
        }
        fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
            bail!("unexpected write")
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            bail!("unexpected server JSON")
        }
        fn read_rows(
            &self,
            query: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            assert!(query.contains("SELECT FileName, DataSize, BinaryData"));
            let mut values = vec![
                SqlValue::Text(self.name.clone()),
                SqlValue::Int(self.blob.len() as i64),
                SqlValue::Binary(self.blob.clone()),
            ];
            if query.contains("Attributes") {
                values.push(self.attributes.clone());
            }
            each(SqlRow {
                result_set: 0,
                values,
            })
        }
    }

    #[test]
    fn retention_binds_exact_name_and_zero_attribute_header_to_prepared_receipt() -> Result<()> {
        let blob = crate::module_blob::deflate_raw(b"native root")?;
        for (name, attributes, admitted) in [
            ("root", SqlValue::Int(0), true),
            ("root", SqlValue::Int(1), false),
            ("root", SqlValue::Null, false),
            ("ROOT", SqlValue::Int(0), false),
        ] {
            let sql = SqlExec::with_client(
                SqlTarget {
                    server: "must-not-connect".into(),
                    database: None,
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(RetentionProbe {
                    name: name.into(),
                    attributes,
                    blob: blob.clone(),
                }),
            );
            let mut row = EmptyStageRow {
                file_name: "root".into(),
                family: "service".into(),
                source: "Configuration.xml".into(),
                blob: blob.clone(),
                plain: None,
            };
            let retained = retain_row(&sql, "db", &mut row, false);
            if admitted {
                assert!(retained?);
                let expected =
                    crate::mssql::base_free_stage_identity(&[crate::mssql::BulkStageRow {
                        file_name: &row.file_name,
                        requires_config_row: false,
                        blob: &row.blob,
                    }])?;
                let actual = ibcmd_config_apply::snapshot::StageIdentity::from_parts([(
                    "root",
                    0,
                    0,
                    blob.len() as u64,
                    blob.as_slice(),
                )])?;
                assert_eq!(expected, actual);
            } else {
                assert!(
                    retained.is_err(),
                    "unsupported retained name/header was admitted: {name}"
                );
                assert_eq!(row.blob, blob);
                assert!(row.plain.is_none());
            }
        }
        let guard = guard_sql(&["root".into()], "#stage");
        assert!(guard.contains("c.Attributes IS NULL") && guard.contains("c.Attributes <> 0"));
        assert!(
            guard.contains("CONVERT(varbinary(max), c.FileName)")
                && guard.contains("DATALENGTH(c.FileName)")
        );
        let postimage = postimage_sql(&["root".into()]);
        assert_eq!(postimage.matches(" EXCEPT ").count(), 2);
        assert!(
            postimage.contains("s.Attributes IS NULL") && postimage.contains("s.Attributes <> 0")
        );
        assert!(postimage.contains("DATALENGTH(n.name)"));
        for field in [
            "FileName",
            "PartNo",
            "Creation",
            "Modified",
            "Attributes",
            "DataSize",
            "BinaryData",
        ] {
            assert!(
                postimage.contains(&format!("c.{field}"))
                    && postimage.contains(&format!("s.{field}"))
            );
        }
        assert!(postimage_sql(&[]).is_empty());
        Ok(())
    }

    #[test]
    fn reuse_requires_a_complete_bounded_stream() {
        let plain = b"native row";
        let mut blob = crate::module_blob::deflate_raw(plain).unwrap();
        assert_eq!(stored_plain(&blob, plain.len()).unwrap(), plain);
        assert!(stored_plain(&blob, plain.len() - 1).is_none());
        assert!(stored_plain(&blob[..blob.len() - 1], plain.len()).is_none());
        blob.push(0);
        assert!(stored_plain(&blob, plain.len()).is_none());
    }

    #[test]
    fn only_a_non_decreasing_hidden_counter_can_be_retained() {
        let generated = b"{5,{1},2,1,{10},2,{20},2}";
        assert!(same_flowchart(generated, b"{5,{1},2,1,{10},2,{20},8}"));
        assert!(!same_flowchart(generated, b"{5,{1},2,1,{11},2,{20},8}"));
        assert!(!same_flowchart(generated, b"{5,{1},2,1,{10},2,{20},1}"));
        assert!(!same_flowchart(generated, b"{5,{1},2,1,{10},2,{20},8,2}"));
        assert!(!same_flowchart(generated, b"{5,{1},2,1,{10},2,{20},x}"));
    }
}
