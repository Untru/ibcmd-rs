//! PostgreSQL lowering of the shared typed table-copy model.
use super::super::physical;
use crate::{
    portable::enum_reference::{ReferenceField, ReferenceTable},
    snapshot::postgres::RelationName,
    sql::postgres::{PgConnection, query_on},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    postgres::{Renderer, Value},
    schema::{Column, PhysicalTable, REFERENCE_DISCRIMINATOR, SqlType, UNDEFINED_DISCRIMINATOR},
};
use ibcmd_restructure_engine::restructure::plan::{
    TablePlan,
    value::{ColumnValue, NativeDefault},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Copy {
    insert: Vec<(String, String)>,
    projection: Vec<(String, String)>,
    reduction: Option<ReductionGuard>,
}

struct ReductionGuard {
    matched: String,
    invalid: String,
}

fn source_column(renderer: &Renderer, column: &Column) -> Result<String> {
    Ok(format!("source.{}", renderer.identifier(&column.name)?))
}

/// Compare an inactive component to its typed empty value. NULL is admissible
/// only where the published field layout actually permits it.
fn inactive_default(renderer: &Renderer, column: &Column) -> Result<String> {
    let value = match column.sql_type {
        SqlType::Binary(size) => renderer.value(column, Value::Binary(&vec![0; size as usize]))?,
        SqlType::VarBinary(_) | SqlType::VarBinaryMax => {
            renderer.value(column, Value::Binary(&[]))?
        }
        SqlType::Boolean => renderer.value(column, Value::Boolean(false))?,
        SqlType::Numeric(..) | SqlType::Int | SqlType::BigInt => {
            renderer.value(column, Value::Integer(0))?
        }
        SqlType::NChar(_) | SqlType::NVarChar(_) | SqlType::NVarCharMax => {
            renderer.value(column, Value::Text(""))?
        }
        SqlType::DateTime2 => renderer.value(
            column,
            Value::DateTime {
                year: 1,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
                year_offset: 0,
            },
        )?,
        _ => bail!(
            "unsupported inactive Enum reference component {}",
            column.name
        ),
    };
    let read = source_column(renderer, column)?;
    let equal = format!("{read} IS NOT DISTINCT FROM {value}");
    Ok(if column.nullable {
        format!("({read} IS NULL OR {equal})")
    } else {
        format!("({equal})")
    })
}

fn reference_predicate(renderer: &Renderer, field: &ReferenceField) -> Result<String> {
    let layout = &field.layout;
    let id = source_column(renderer, &layout.id)?;
    let mut groups = Vec::new();
    for (number, removed) in &field.removed {
        ensure!(!removed.is_empty(), "empty Enum reference match group");
        let ids = removed
            .iter()
            .map(|value| renderer.value(&layout.id, Value::Binary(value)))
            .collect::<Result<Vec<_>>>()?
            .join(",");
        let predicate = format!("{id} IN ({ids})");
        groups.push(if let Some(table) = &layout.table_type {
            let read = source_column(renderer, table)?;
            let value = renderer.value(table, Value::Binary(number))?;
            format!("({read}={value} AND {predicate})")
        } else {
            ensure!(layout.target.is_some(), "unbound Enum reference type");
            format!("({predicate})")
        });
    }
    ensure!(!groups.is_empty(), "empty Enum reference predicate");
    let matches = groups.join(" OR ");
    Ok(if let Some(discriminator) = &layout.discriminator {
        let read = source_column(renderer, discriminator)?;
        let value = renderer.value(discriminator, Value::Binary(&REFERENCE_DISCRIMINATOR))?;
        format!("({read}={value} AND ({matches}))")
    } else {
        format!("({matches})")
    })
}

impl Copy {
    pub(super) fn new(
        operation: &TablePlan,
        old: &PhysicalTable,
        new: &PhysicalTable,
        renderer: &Renderer,
    ) -> Result<Self> {
        ensure!(
            !operation.create
                && operation.old_columns == old.columns
                && operation.table.columns == new.columns
                && operation.table.inline_pk == new.inline_pk
                && operation.table.implicit_prefix == new.implicit_prefix,
            "PostgreSQL copy differs from its shared typed table plan"
        );
        ensure!(
            operation.insert_columns.len() == operation.copy_values.len(),
            "incomplete typed copy value list"
        );
        let mut values = BTreeMap::new();
        for (name, value) in operation.insert_columns.iter().zip(&operation.copy_values) {
            ensure!(
                values.insert(name.as_str(), value).is_none(),
                "duplicate PostgreSQL typed copy column"
            );
        }
        let expected = new
            .columns
            .iter()
            .filter(|c| c.sql_type != SqlType::Timestamp)
            .map(|c| c.name.as_str())
            .collect::<BTreeSet<_>>();
        ensure!(
            values.keys().copied().collect::<BTreeSet<_>>() == expected,
            "unconsumed typed PostgreSQL copy column"
        );
        let mut projection = Vec::new();
        let mut expressions = BTreeMap::new();
        for column in &new.columns {
            ensure!(
                !column.identity,
                "populated identity state requires a measured PostgreSQL policy"
            );
            let expression = if column.sql_type == SqlType::Timestamp {
                // Native27/85 NG rebuild omits this physical column and uses
                // its measured integer DEFAULT0. It does not copy old xmin.
                renderer.value(column, Value::Integer(0))?
            } else {
                match values
                    .get(column.name.as_str())
                    .context("typed copy column missing")?
                {
                    ColumnValue::Source {
                        table,
                        column: source,
                    } => {
                        ensure!(
                            table == &old.name,
                            "cross-owner PostgreSQL copy mapping requires a measured relation binding"
                        );
                        let before = old
                            .columns
                            .iter()
                            .find(|c| &c.name == source)
                            .context("source copy column absent")?;
                        ensure!(
                            before.nullable == column.nullable,
                            "unmeasured PostgreSQL nullability transition"
                        );
                        let read = format!("source.{}", renderer.identifier(source)?);
                        if before.sql_type == column.sql_type {
                            read
                        } else {
                            ensure!(
                                matches!((&before.sql_type,&column.sql_type),(SqlType::NVarChar(a),SqlType::NVarChar(b)) if b>a),
                                "unmeasured PostgreSQL copy type transition"
                            );
                            format!("CAST({read} AS {})", renderer.column_type(column)?)
                        }
                    }
                    ColumnValue::Default {
                        value,
                        column_type,
                        when,
                    } => {
                        ensure!(
                            column_type == &column.sql_type,
                            "typed default column type differs"
                        );
                        ensure!(
                            when.is_none(),
                            "PostgreSQL item/folder default needs its native predicate measurement"
                        );
                        match value {
                            NativeDefault::BooleanFalse => {
                                renderer.value(column, Value::Boolean(false))?
                            }
                            NativeDefault::EmptyReference => {
                                renderer.value(column, Value::Binary(&[0; 16]))?
                            }
                            NativeDefault::NumericZero { precision, scale } => {
                                ensure!(
                                    column.sql_type == SqlType::Numeric(*precision, *scale),
                                    "typed numeric default qualifiers differ"
                                );
                                format!(
                                    "CAST({} AS {})",
                                    renderer.value(column, Value::Integer(0))?,
                                    renderer.column_type(column)?
                                )
                            }
                            NativeDefault::EmptyDate => renderer.value(
                                column,
                                Value::DateTime {
                                    year: 1,
                                    month: 1,
                                    day: 1,
                                    hour: 0,
                                    minute: 0,
                                    second: 0,
                                    year_offset: 0,
                                },
                            )?,
                            NativeDefault::EmptyString
                                if matches!(
                                    column.sql_type,
                                    SqlType::NVarChar(_) | SqlType::NVarCharMax
                                ) =>
                            {
                                renderer.value(column, Value::Text(""))?
                            }
                            _ => bail!("unmeasured PostgreSQL native default for {}", column.name),
                        }
                    }
                }
            };
            expressions.insert(column.name.clone(), expression.clone());
            projection.push((renderer.identifier(&column.name)?, expression));
        }
        let insert = operation
            .insert_columns
            .iter()
            .map(|name| {
                Ok((
                    renderer.identifier(name)?,
                    expressions
                        .get(name)
                        .context("copy expression absent")?
                        .clone(),
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            insert,
            projection,
            reduction: None,
        })
    }

    /// Data-only copy: same canonical physical definition, with changes
    /// confined to the exact active reference's tuple. Unlike ordinary NG
    /// schema conversion, this preserves even the stored version column.
    pub(super) fn reference_reduction(
        table: &ReferenceTable,
        model: &PhysicalTable,
        renderer: &Renderer,
    ) -> Result<Self> {
        ensure!(
            table.definition.name == model.name
                && table.definition.columns == model.columns
                && table.definition.inline_pk == model.inline_pk
                && table.definition.implicit_prefix == model.implicit_prefix,
            "Enum dependent relation differs from canonical PostgreSQL schema"
        );
        let mut assignments = BTreeMap::new();
        let mut matched = Vec::new();
        let mut invalid = Vec::new();
        for field in &table.fields {
            let layout = &field.layout;
            let predicate = reference_predicate(renderer, field)?;
            matched.push(predicate.clone());
            if layout.table_type.is_some() && layout.discriminator.is_none() {
                invalid.push(predicate.clone());
            } else if !layout.inactive.is_empty() {
                let defaults = layout
                    .inactive
                    .iter()
                    .map(|column| inactive_default(renderer, column))
                    .collect::<Result<Vec<_>>>()?
                    .join(" AND ");
                invalid.push(format!("({predicate} AND NOT ({defaults}))"));
            }
            let mut changes = vec![(
                &layout.id,
                renderer.value(&layout.id, Value::Binary(&[0; 16]))?,
            )];
            if let Some(table) = &layout.table_type {
                changes.push((table, renderer.value(table, Value::Binary(&[0; 4]))?));
            }
            if let Some(tag) = &layout.discriminator {
                changes.push((
                    tag,
                    renderer.value(tag, Value::Binary(&UNDEFINED_DISCRIMINATOR))?,
                ));
            }
            for (column, value) in changes {
                let read = source_column(renderer, column)?;
                ensure!(
                    assignments
                        .insert(
                            column.name.clone(),
                            format!("CASE WHEN {predicate} THEN {value} ELSE {read} END")
                        )
                        .is_none(),
                    "overlapping Enum dependent reference components"
                );
            }
        }
        ensure!(!matched.is_empty(), "empty PostgreSQL Enum reduction table");
        let projection = model
            .columns
            .iter()
            .map(|column| {
                Ok((
                    renderer.identifier(&column.name)?,
                    assignments
                        .remove(&column.name)
                        .unwrap_or(source_column(renderer, column)?),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            assignments.is_empty(),
            "unbound PostgreSQL Enum reduction components"
        );
        Ok(Self {
            insert: projection.clone(),
            projection,
            reduction: Some(ReductionGuard {
                matched: matched.join(" OR "),
                invalid: if invalid.is_empty() {
                    "FALSE".into()
                } else {
                    invalid.join(" OR ")
                },
            }),
        })
    }

    pub(super) fn has_reference_matches(
        &self,
        connection: &mut PgConnection,
        source: &RelationName,
    ) -> Result<bool> {
        let guard = self
            .reduction
            .as_ref()
            .context("missing Enum reference reduction guard")?;
        let mut counts = Vec::new();
        query_on(
            connection,
            &format!(
                "SELECT count(*) FILTER (WHERE {}),count(*) FILTER (WHERE {}) FROM {} source",
                guard.matched,
                guard.invalid,
                source.quoted()?
            ),
            &[],
            &mut |row| {
                counts.push((row.i64(0)?, row.i64(1)?));
                Ok(())
            },
        )?;
        let [(matched, invalid)] = counts.as_slice() else {
            bail!("missing PostgreSQL Enum reference match census");
        };
        ensure!(
            *invalid == 0,
            "active Enum reference has invalid inactive union components or lacks a discriminator"
        );
        Ok(*matched > 0)
    }

    pub(super) fn expected(
        &self,
        connection: &mut PgConnection,
        source: &RelationName,
    ) -> Result<(u64, [u8; 32])> {
        let fields = self
            .projection
            .iter()
            .map(|(name, value)| format!("{value} AS {name}"))
            .collect::<Vec<_>>()
            .join(",");
        physical::row_digest(
            connection,
            &format!(
                "SELECT row_to_json(projected)::text FROM (SELECT {fields} FROM {} source) projected",
                source.quoted()?
            ),
            &[],
        )
    }

    pub(super) fn execute(
        &self,
        connection: &mut PgConnection,
        source: &RelationName,
        target: &RelationName,
    ) -> Result<()> {
        let columns = self
            .insert
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let values = self
            .insert
            .iter()
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
            .join(",");
        crate::cancel::check()?;
        connection.query(
            &format!(
                "INSERT INTO {} ({columns}) SELECT {values} FROM {} source",
                target.quoted()?,
                source.quoted()?
            ),
            &mut |_| Ok(()),
        )?;
        let mut incorrect = Vec::new();
        query_on(
            connection,
            &format!(
                "SELECT count(*) FROM {} WHERE xmin<>pg_current_xact_id()::xid",
                target.quoted()?
            ),
            &[],
            &mut |row| {
                incorrect.push(row.i64(0)?);
                Ok(())
            },
        )?;
        ensure!(
            incorrect == [0],
            "PostgreSQL copy did not create the expected transaction-owned MVCC generation"
        );
        Ok(())
    }
}
