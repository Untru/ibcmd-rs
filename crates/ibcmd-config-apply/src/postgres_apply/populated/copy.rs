//! PostgreSQL lowering of the shared typed table-copy model.
use super::super::physical;
use crate::{
    snapshot::postgres::RelationName,
    sql::postgres::{PgConnection, query_on},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    postgres::{Renderer, Value},
    schema::{PhysicalTable, SqlType},
};
use ibcmd_restructure_engine::restructure::plan::{
    TablePlan,
    value::{ColumnValue, NativeDefault},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Copy {
    insert: Vec<(String, String)>,
    projection: Vec<(String, String)>,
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
        Ok(Self { insert, projection })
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
