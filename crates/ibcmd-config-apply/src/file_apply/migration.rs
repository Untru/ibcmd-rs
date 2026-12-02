//! Typed application records prepared for the outer atomic File publication.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_filedb::{Cell, Mutation, Row, TableDefinition, Timestamp, WriteSession};

use crate::restructure::{
    plan::{
        ObjectPlan, TablePlan,
        value::{ColumnValue, FolderMarker, NativeDefault, UNDEFINED_VALUE_STORAGE_BYTES},
    },
    schema::{Column, DbSchema, PhysicalTable, SqlType, TableView, physical_tables},
};

pub(crate) struct OwnedTable {
    definition: TableDefinition,
    rows: Vec<Row>,
}

pub(crate) struct OwnedMutations {
    source: String,
    tables: Vec<OwnedTable>,
}

impl OwnedMutations {
    pub(crate) fn source_identity(&self) -> &str {
        &self.source
    }

    pub(crate) fn mutations(&self) -> Vec<Mutation<'_>> {
        self.tables
            .iter()
            .map(|table| Mutation::Define {
                definition: &table.definition,
                rows: &table.rows,
            })
            .collect()
    }
}

pub(crate) fn prepare(
    session: &mut WriteSession,
    old_schema: &[u8],
    new_schema: &[u8],
    objects: &[ObjectPlan],
) -> Result<OwnedMutations> {
    let source = session.snapshot()?;
    let before = DbSchema::parse(old_schema)?;
    let after = DbSchema::parse(new_schema)?;
    let mut names = BTreeSet::new();
    let mut tables = Vec::new();
    let mut generated_versions = None;
    for object in objects {
        for table in &object.tables {
            crate::cancel::check()?;
            ensure!(
                names.insert(table.table.name.to_uppercase()),
                "duplicate typed File table {}",
                table.table.name
            );
            let expected = physical(&after, &table.table.name)?;
            ensure!(
                expected == table.table,
                "typed target {} differs from the new lossless schema",
                table.table.name
            );
            let definition = super::tables::definition(&after, &expected)?;
            let rows = if table.create {
                ensure!(
                    physical_optional(&before, &definition.name)?.is_none(),
                    "created File table {} already belongs to the old schema",
                    definition.name
                );
                ensure!(
                    session
                        .tables()
                        .all(|actual| !actual.name.eq_ignore_ascii_case(&definition.name)),
                    "created File table {} already exists",
                    definition.name
                );
                ensure!(
                    table.old_columns.is_empty()
                        && table.insert_columns.is_empty()
                        && table.copy_values.is_empty(),
                    "created File table {} carries a source mapping",
                    definition.name
                );
                Vec::new()
            } else {
                let old = physical(&before, &table.table.name)?;
                ensure!(
                    old.columns == table.old_columns,
                    "typed source {} differs from the old lossless schema",
                    table.table.name
                );
                let old_definition = super::tables::definition(&before, &old)?;
                let actual = session
                    .table(&old.name)
                    .with_context(|| format!("missing source File table {}", old.name))?;
                ensure!(
                    actual.fields == old_definition.fields
                        && actual.indexes == old_definition.indexes,
                    "source File definition {} differs from the old lossless schema",
                    old.name
                );
                session.verify_table_indexes(&old.name)?;
                let values = values(table)?;
                let source_rows = session.rows(&old.name)?;
                if !source_rows.is_empty()
                    && values
                        .iter()
                        .any(|value| matches!(value, Value::GeneratedRowVersion))
                {
                    ensure!(
                        generated_versions.is_none(),
                        "File cross-table row-version assignment requires measured native batch ordering"
                    );
                    generated_versions = Some(old.name.clone());
                }
                source_rows
                    .into_iter()
                    .enumerate()
                    .map(|(ordinal, row)| {
                        crate::cancel::check()?;
                        ensure!(
                            row.len() == old.columns.len(),
                            "source File record has an invalid width"
                        );
                        values
                            .iter()
                            .map(|value| value.read(&row, ordinal))
                            .collect::<Result<Row>>()
                    })
                    .collect::<Result<Vec<_>>>()?
            };
            tables.push(OwnedTable { definition, rows });
        }
    }
    ensure!(
        session.snapshot()? == source,
        "File source changed while preparing record migration"
    );
    Ok(OwnedMutations { source, tables })
}

fn physical(schema: &DbSchema, name: &str) -> Result<PhysicalTable> {
    physical_optional(schema, name)?.with_context(|| format!("schema has no physical table {name}"))
}

fn physical_optional(schema: &DbSchema, name: &str) -> Result<Option<PhysicalTable>> {
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        let belongs = name == format!("_{}", owner.name())
            || owner
                .subtables()?
                .iter()
                .any(|sub| name == format!("_{}_{}", owner.name(), sub.name()));
        if belongs {
            return Ok(physical_tables(&owner)?
                .into_iter()
                .find(|table| table.name == name));
        }
    }
    Ok(None)
}

enum Value {
    Source(usize),
    GeneratedRowVersion,
    Default {
        value: Cell,
        when: Option<(usize, FolderMarker)>,
    },
}

impl Value {
    fn read(&self, row: &Row, ordinal: usize) -> Result<Cell> {
        Ok(match self {
            Self::Source(slot) => row
                .get(*slot)
                .context("copy source value is absent")?
                .clone(),
            Self::GeneratedRowVersion => {
                Cell::RowVersion(ibcmd_filedb::regenerated_row_version(ordinal)?)
            }
            Self::Default { value, when } => {
                if let Some((slot, marker)) = when {
                    let Cell::Bool(item) = row.get(*slot).context("folder value is absent")? else {
                        bail!("folder predicate does not read a File boolean");
                    };
                    if *item != (*marker == FolderMarker::Item) {
                        return Ok(Cell::Null);
                    }
                }
                value.clone()
            }
        })
    }
}

fn values(table: &TablePlan) -> Result<Vec<Value>> {
    ensure!(
        table.insert_columns.len() == table.copy_values.len(),
        "typed File copy lists have different lengths"
    );
    let mut mapped = BTreeMap::new();
    for (name, value) in table.insert_columns.iter().zip(&table.copy_values) {
        ensure!(
            mapped.insert(name.as_str(), value).is_none(),
            "duplicate File target column {name}"
        );
    }
    ensure!(
        mapped.keys().all(|name| table
            .table
            .columns
            .iter()
            .any(|column| column.name == **name)),
        "typed File mapping names an unknown target column"
    );
    table
        .table
        .columns
        .iter()
        .map(|column| {
            ensure!(
                !column.identity,
                "File migration of an identity column needs its native sequence transition"
            );
            if !mapped.contains_key(column.name.as_str()) && column.sql_type == SqlType::Timestamp {
                return Ok(Value::GeneratedRowVersion);
            }
            let value = mapped
                .get(column.name.as_str())
                .with_context(|| format!("File column {} has no typed mapping", column.name))?;
            match value {
                ColumnValue::Source {
                    table: source,
                    column: source_column,
                } => {
                    ensure!(
                        source == &table.table.name,
                        "File copy source {source} needs an explicit typed join"
                    );
                    let (slot, before) = table
                        .old_columns
                        .iter()
                        .enumerate()
                        .find(|(_, column)| column.name == *source_column)
                        .with_context(|| format!("unknown File source column {source_column}"))?;
                    ensure!(
                        compatible(before, column),
                        "unsupported File copy conversion {} to {}",
                        source_column,
                        column.name
                    );
                    Ok(Value::Source(slot))
                }
                ColumnValue::Default {
                    value,
                    column_type,
                    when,
                } => {
                    ensure!(
                        column_type == &column.sql_type,
                        "File default type differs from its target column"
                    );
                    ensure!(
                        column.nullable == when.is_some(),
                        "nullable File defaults require an explicit folder predicate"
                    );
                    let when = when
                        .as_ref()
                        .map(|condition| {
                            ensure!(
                                condition.table == table.table.name,
                                "File folder predicate needs an explicit typed join"
                            );
                            let (slot, field) = table
                                .old_columns
                                .iter()
                                .enumerate()
                                .find(|(_, column)| column.name == "_Folder")
                                .context("File folder predicate has no source field")?;
                            ensure!(
                                field.sql_type == SqlType::Boolean && !field.nullable,
                                "File folder predicate has an invalid physical type"
                            );
                            Ok::<_, anyhow::Error>((slot, condition.marker))
                        })
                        .transpose()?;
                    Ok(Value::Default {
                        value: default(value, column_type)?,
                        when,
                    })
                }
            }
        })
        .collect()
}

fn compatible(before: &Column, after: &Column) -> bool {
    before.nullable == after.nullable
        && (before.sql_type == after.sql_type
            || matches!(
                (&before.sql_type, &after.sql_type),
                (SqlType::NVarChar(from), SqlType::NVarChar(to)) if to >= from
            ))
}

fn default(value: &NativeDefault, kind: &SqlType) -> Result<Cell> {
    Ok(match (value, kind) {
        (NativeDefault::BooleanFalse, SqlType::Boolean) => Cell::Bool(false),
        (NativeDefault::EmptyReference, SqlType::Reference) => Cell::Binary(vec![0; 16]),
        (NativeDefault::EmptyTableKey, SqlType::TableKey) => Cell::Binary(vec![0; 4]),
        (NativeDefault::ZeroBinary(length), SqlType::Binary(width)) if length == width => {
            Cell::Binary(vec![0; *length as usize])
        }
        (NativeDefault::UndefinedValueStorage, SqlType::VarBinaryMax) => {
            Cell::Binary(UNDEFINED_VALUE_STORAGE_BYTES.to_vec())
        }
        (NativeDefault::NumericZero { precision, scale }, SqlType::Numeric(width, fraction))
            if precision == width && scale == fraction =>
        {
            Cell::Number("0".into())
        }
        (NativeDefault::IntegerZero, SqlType::Int | SqlType::BigInt) => Cell::Number("0".into()),
        (NativeDefault::EmptyString, SqlType::NVarChar(_) | SqlType::NVarCharMax) => {
            Cell::String(String::new())
        }
        (NativeDefault::FixedBlankString(length), SqlType::NChar(width)) if length == width => {
            Cell::String(String::new())
        }
        (NativeDefault::EmptyDate, SqlType::DateTime2) => Cell::DateTime(Timestamp([0; 7])),
        _ => bail!("File default {value:?} is incompatible with {kind:?}"),
    })
}

#[cfg(test)]
mod tests;
