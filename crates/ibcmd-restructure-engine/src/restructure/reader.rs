//! The database side of the plan's input: `SchemaStorage`, the `DBNames` rows, the file lists and the
//! descriptor rows of `Config` and `ConfigSave`.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};

use crate::mssql_config_apply::model::quote_ident;
use crate::restructure::plan::{Inputs, StagedImage, configuration_uuid};
use crate::restructure::storage::SchemaStorageRow;
use crate::sql::mssql::{TdsConnection, sql_row};
use crate::sql::{SqlClient, SqlRow};

/// Where the plan's input is read from: a dedicated connection of the research command, or the client
/// of the own apply (the structural gate reads through the apply's handle).
pub trait RowSource {
    fn rows(&mut self, query: &str, each: &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()>;
}

impl RowSource for TdsConnection {
    fn rows(&mut self, query: &str, each: &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()> {
        self.query_each(query, &[], |row| each(sql_row(row)))
    }
}

/// The apply's SQL client on one database (`USE` in front of every query: the client is server-level).
pub struct ClientSource<'a> {
    pub client: &'a dyn SqlClient,
    pub database: &'a str,
}

impl RowSource for ClientSource<'_> {
    fn rows(&mut self, query: &str, each: &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()> {
        let database = quote_ident(self.database)?;
        self.client
            .read_rows(&format!("USE {database}; {query}"), &[], each)
    }
}

pub fn rows(
    source: &mut dyn RowSource,
    query: &str,
    mut each: impl FnMut(SqlRow) -> Result<()>,
) -> Result<()> {
    source.rows(query, &mut each)
}

/// Reads everything a plan needs, and the `SchemaStorage` rows.
pub fn read_inputs(connection: &mut dyn RowSource) -> Result<(Inputs, Vec<SchemaStorageRow>)> {
    let mut storage = Vec::new();
    rows(
        connection,
        "SELECT SchemaID, Status, CurrentSchema, NewGenCreated, NewGenDropped FROM dbo.SchemaStorage ORDER BY SchemaID",
        |mut row| {
            storage.push(SchemaStorageRow {
                schema_id: row.i64(0)?,
                status: row.i64(1)?,
                current_schema: row.take_binary(2)?,
                new_gen_created: row.take_binary(3)?,
                new_gen_dropped: row.take_binary(4)?,
            });
            Ok(())
        },
    )
    .context("SchemaStorage")?;
    let main = storage
        .iter()
        .find(|row| row.schema_id == 0)
        .context("SchemaStorage has no row for the main configuration")?;

    let mut inputs = Inputs {
        schema: main.current_schema.clone(),
        ..Inputs::default()
    };
    let mut have_main_names = false;
    rows(
        connection,
        "SELECT FileName, BinaryData FROM dbo.Params WHERE PartNo = 0 AND (FileName = N'DBNames' OR FileName LIKE N'DBNames-Ext-%')",
        |mut row| {
            let name = row.take_text(0)?;
            let data = row.take_binary(1)?;
            if name == "DBNames" {
                inputs.main_names = data;
                have_main_names = true;
            } else {
                inputs.extension_names.push((name, data));
            }
            Ok(())
        },
    )
    .context("Params DBNames")?;
    if !have_main_names {
        bail!("Params has no DBNames row");
    }
    rows(
        connection,
        "SELECT t.name FROM sys.tables t JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1)          WHERE t.name LIKE N'[_]RefSInf%' GROUP BY t.name HAVING SUM(p.rows) > 0",
        |mut row| {
            let name = row.take_text(0)?;
            inputs
                .predefined_tables
                .insert(name.trim_start_matches('_').to_owned());
            Ok(())
        },
    )
    .context("RefSInf tables")?;
    rows(
        connection,
        "SELECT FileName, BinaryData, CONVERT(bigint, DataSize) FROM dbo.Params WHERE PartNo = 0 AND (FileName LIKE N'%.si' OR FileName = N'siVersions')",
        |mut row| {
            let name = row.take_text(0)?;
            let size = row.i64(2)?;
            inputs.cache_sizes.insert(name.clone(), size);
            inputs.cache_rows.push((name, row.take_binary(1)?));
            Ok(())
        },
    )
    .context("Params *.si")?;
    rows(
        connection,
        "SELECT BinaryData FROM dbo.Config WHERE FileName = N'root' AND PartNo = 0",
        |mut row| {
            inputs.root_row = row.take_binary(0)?;
            Ok(())
        },
    )
    .context("Config root")?;
    inputs.staged = read_staged(connection)?;
    if !crate::restructure::create::new_descriptor_names(&inputs.staged).is_empty() {
        inputs.objects = read_objects(&inputs.root_row, &inputs.staged)?;
    }
    inputs.extensions = crate::restructure::extensions::read_state(connection, &storage)
        .context("the extensions")?;
    Ok((inputs, storage))
}

/// ConfigSave can contain only the changed descriptors. Read the entire active
/// descriptor inventory so a retained reference target, including a separately
/// stored owned object, can be bound against both effective generations.
fn read_staged(connection: &mut dyn RowSource) -> Result<StagedImage> {
    let mut image = StagedImage::default();
    for (table, files, descriptors) in [
        ("Config", &mut image.old_files, &mut image.old_descriptors),
        (
            "ConfigSave",
            &mut image.new_files,
            &mut image.new_descriptors,
        ),
    ] {
        collect_files(connection, table, files)?;
        collect_descriptors(connection, table, descriptors)?;
    }
    rows(
        connection,
        "SELECT BinaryData FROM dbo.ConfigSave WHERE FileName = N'deleted' AND PartNo = 0",
        |mut row| {
            image.deleted = Some(row.take_binary(0)?);
            Ok(())
        },
    )
    .context("ConfigSave deleted")?;
    Ok(image)
}

/// The stored descriptors a created object's plan reads (see [`Inputs::objects`]).
fn read_objects(root_row: &[u8], staged: &StagedImage) -> Result<BTreeMap<String, Vec<u8>>> {
    let uuid = configuration_uuid(root_row)?;
    let configuration = staged
        .old_descriptors
        .get(&uuid)
        .context("the stored configuration's descriptor was not read")?;
    Ok(crate::restructure::create::context_uuids(configuration)?
        .into_iter()
        .map(|uuid| uuid.to_ascii_lowercase())
        .filter_map(|uuid| {
            staged
                .old_descriptors
                .get(&uuid)
                .map(|bytes| (uuid, bytes.clone()))
        })
        .collect())
}

fn collect_files(
    connection: &mut dyn RowSource,
    table: &str,
    files: &mut BTreeSet<String>,
) -> Result<()> {
    rows(
        connection,
        &format!("SELECT FileName FROM dbo.{table}"),
        |mut row| {
            files.insert(row.take_text(0)?);
            Ok(())
        },
    )
    .with_context(|| format!("{table} file names"))
}

/// The logical rows named by a bare uuid, including every contiguous part.
fn collect_descriptors(
    connection: &mut dyn RowSource,
    table: &str,
    descriptors: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let mut next_part = BTreeMap::<String, i64>::new();
    rows(
        connection,
        &format!(
            "SELECT FileName, PartNo, BinaryData FROM dbo.{table} WHERE LEN(FileName) = 36 AND FileName NOT LIKE N'%.%' ORDER BY FileName, PartNo"
        ),
        |mut row| {
            let name = row.take_text(0)?;
            let part = row.i64(1)?;
            let expected = next_part.entry(name.clone()).or_default();
            ensure!(part == *expected, "non-contiguous descriptor parts in {table}: {name}");
            *expected = expected.checked_add(1).context("descriptor part overflow")?;
            let bytes = row.take_binary(2)?;
            descriptors.entry(name).or_default().extend(bytes);
            Ok(())
        },
    )
    .with_context(|| format!("{table} descriptors"))
}

/// Other user sessions in the current database (an exclusive restructure wants none).
pub fn other_sessions(connection: &mut TdsConnection) -> Result<i64> {
    let mut count = 0;
    rows(
        connection,
        "SELECT COUNT(*) FROM sys.dm_exec_sessions WHERE database_id = DB_ID() AND session_id <> @@SPID AND is_user_process = 1",
        |row| {
            count = row.i64(0)?;
            Ok(())
        },
    )
    .context("cannot count the sessions of the database (VIEW SERVER STATE?)")?;
    Ok(count)
}

/// The current database's name.
pub fn database_name(connection: &mut TdsConnection) -> Result<String> {
    let mut name = String::new();
    rows(connection, "SELECT DB_NAME()", |mut row| {
        name = row.take_text(0)?;
        Ok(())
    })?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;

    const ROOT: &str = "10000000-0000-0000-0000-000000000001";
    const HOST: &str = "10000000-0000-0000-0000-000000000002";
    const TARGET: &str = "10000000-0000-0000-0000-000000000003";

    struct SparseStage {
        target_last_part: i64,
    }

    impl RowSource for SparseStage {
        fn rows(&mut self, query: &str, each: &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()> {
            let old = [
                (ROOT, 0, b"{}".as_slice()),
                (HOST, 0, b"before"),
                (TARGET, 0, b"first"),
                (TARGET, self.target_last_part, b"second"),
            ];
            let new = [(HOST, 0, b"after".as_slice())];
            if query.contains("FileName = N'deleted'") {
                return Ok(());
            }
            let records = if query.contains("FROM dbo.ConfigSave")
                && !query.contains("FROM dbo.Config WHERE")
            {
                new.as_slice()
            } else {
                old.as_slice()
            };
            for (name, part, bytes) in records {
                if query.contains("PartNo = 0") && *part != 0 {
                    continue;
                }
                if query.contains("FileName IN (SELECT FileName FROM dbo.ConfigSave)")
                    && *name == TARGET
                {
                    continue;
                }
                let mut values = vec![SqlValue::Text((*name).into())];
                if query.contains("PartNo, BinaryData") {
                    values.push(SqlValue::Int(*part));
                }
                if query.contains("BinaryData") {
                    values.push(SqlValue::Binary(bytes.to_vec()));
                }
                each(SqlRow {
                    result_set: 0,
                    values,
                })?;
            }
            Ok(())
        }
    }

    #[test]
    fn sparse_stage_retains_complete_multipart_reference_descriptors() -> Result<()> {
        let image = read_staged(&mut SparseStage {
            target_last_part: 1,
        })?;
        assert_eq!(
            image.old_descriptors.get(TARGET).map(Vec::as_slice),
            Some(b"firstsecond".as_slice())
        );
        assert_eq!(image.old_descriptors.len(), 3);
        assert_eq!(image.new_descriptors.len(), 1);
        assert_eq!(
            image.new_descriptors.get(HOST).map(Vec::as_slice),
            Some(b"after".as_slice())
        );
        Ok(())
    }

    #[test]
    fn sparse_stage_rejects_duplicate_or_missing_descriptor_part() {
        for target_last_part in [0, 2] {
            let error = read_staged(&mut SparseStage { target_last_part }).unwrap_err();
            assert!(format!("{error:#}").contains("non-contiguous descriptor parts"));
        }
    }
}
