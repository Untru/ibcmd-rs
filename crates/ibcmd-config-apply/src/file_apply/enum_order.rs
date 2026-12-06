//! Consume the verified Enum ordinal transition in the same private File
//! generation as CONFIG and service rows.
use crate::{
    portable::{PublicationPlan, enum_reference},
    snapshot::ConfigurationSnapshot,
};
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, WriteSession};
use ibcmd_restructure::schema::{
    Column, DbSchema, REFERENCE_DISCRIMINATOR, SqlType, UNDEFINED_DISCRIMINATOR,
};
use std::collections::BTreeMap;

fn keyed(rows: Vec<Row>) -> Result<BTreeMap<Vec<u8>, Row>> {
    let mut keyed = BTreeMap::new();
    for row in rows {
        let Some(Cell::Binary(id)) = row.first() else {
            anyhow::bail!("File Enum row has no reference identity")
        };
        ensure!(
            id.len() == 16 && keyed.insert(id.clone(), row).is_none(),
            "duplicate or malformed File Enum identity"
        );
    }
    Ok(keyed)
}

fn fixed<const N: usize>(row: &Row, at: usize, column: &Column) -> Result<Option<[u8; N]>> {
    match row.get(at) {
        Some(Cell::Binary(value)) => Ok(Some(value.as_slice().try_into().with_context(|| {
            format!(
                "File Enum dependent component {} has a wrong binary width",
                column.name
            )
        })?)),
        Some(Cell::Null) if column.nullable => Ok(None),
        _ => anyhow::bail!(
            "File Enum dependent component {} is not a valid binary value",
            column.name
        ),
    }
}

fn inactive_empty(cell: &Cell, column: &Column) -> bool {
    match (cell, &column.sql_type) {
        (Cell::Null, _) => column.nullable,
        (Cell::Binary(value), SqlType::Binary(size)) => {
            value.len() == *size as usize && value.iter().all(|byte| *byte == 0)
        }
        (Cell::Binary(value), SqlType::VarBinary(_) | SqlType::VarBinaryMax) => value.is_empty(),
        (Cell::Bool(value), SqlType::Boolean) => !*value,
        (Cell::Number(value), SqlType::Numeric(..) | SqlType::Int | SqlType::BigInt) => {
            value.contains('0') && value.bytes().all(|byte| matches!(byte, b'0' | b'.' | b'-'))
        }
        (Cell::String(value), SqlType::NChar(_) | SqlType::NVarChar(_) | SqlType::NVarCharMax) => {
            value.is_empty()
        }
        (Cell::DateTime(value), SqlType::DateTime2) => value.0 == [0; 7],
        _ => false,
    }
}

struct BoundField<'a> {
    field: &'a enum_reference::ReferenceField,
    id: usize,
    type_ref: Option<usize>,
    discriminator: Option<usize>,
    inactive: Vec<(usize, &'a Column)>,
}

impl<'a> BoundField<'a> {
    fn bind(field: &'a enum_reference::ReferenceField, columns: &[Column]) -> Result<Self> {
        let index = |column: &Column| {
            columns
                .iter()
                .position(|candidate| candidate == column)
                .with_context(|| format!("missing bound Enum dependent column {}", column.name))
        };
        let layout = &field.layout;
        Ok(Self {
            field,
            id: index(&layout.id)?,
            type_ref: layout.table_type.as_ref().map(index).transpose()?,
            discriminator: layout.discriminator.as_ref().map(index).transpose()?,
            inactive: layout
                .inactive
                .iter()
                .map(|column| Ok((index(column)?, column)))
                .collect::<Result<_>>()?,
        })
    }
    fn migrate(&self, row: &mut Row) -> Result<bool> {
        let layout = &self.field.layout;
        if let Some(at) = self.discriminator
            && fixed::<1>(row, at, layout.discriminator.as_ref().unwrap())?
                != Some(REFERENCE_DISCRIMINATOR)
        {
            return Ok(false);
        }
        let Some(id) = fixed::<16>(row, self.id, &layout.id)? else {
            return Ok(false);
        };
        let ty = if let Some(at) = self.type_ref {
            fixed::<4>(row, at, layout.table_type.as_ref().unwrap())?
        } else {
            None
        };
        if !self.field.matches(&id, ty.as_ref()) {
            return Ok(false);
        };
        ensure!(
            self.type_ref.is_none() || self.discriminator.is_some(),
            "untyped reference matching removed Enum value has no union discriminator"
        );
        ensure!(
            self.inactive
                .iter()
                .all(|(at, column)| inactive_empty(&row[*at], column)),
            "active Enum reference has non-default inactive union components"
        );
        row[self.id] = Cell::Binary(vec![0; 16]);
        if let Some(at) = self.type_ref {
            row[at] = Cell::Binary(vec![0; 4]);
        }
        if let Some(at) = self.discriminator {
            row[at] = Cell::Binary(UNDEFINED_DISCRIMINATOR.to_vec());
        }
        Ok(true)
    }
}

fn prepare_references(
    session: &mut WriteSession,
    schema: &DbSchema,
    plan: &PublicationPlan,
) -> Result<Vec<(String, Vec<Row>)>> {
    let mut result = Vec::new();
    for relation in enum_reference::plan(schema, plan.enum_order_transitions())? {
        crate::cancel::check()?;
        let expected = super::tables::definition(schema, &relation.definition)?;
        let names = session
            .tables()
            .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
            .map(|table| table.name.clone())
            .collect::<Vec<_>>();
        let [name] = names.as_slice() else {
            anyhow::bail!(
                "File Enum dependent relation {} missing or ambiguous",
                expected.name
            )
        };
        let actual = session
            .table(name)
            .context("File Enum dependent relation vanished")?;
        ensure!(
            actual.fields == expected.fields && actual.indexes == expected.indexes,
            "File Enum dependent relation definition differs"
        );
        session.verify_table_indexes(name)?;
        let bound = relation
            .fields
            .iter()
            .map(|field| BoundField::bind(field, &relation.definition.columns))
            .collect::<Result<Vec<_>>>()?;
        let mut data = session.rows(name)?;
        let mut changed = false;
        for row in &mut data {
            crate::cancel::check()?;
            ensure!(
                row.len() == expected.fields.len(),
                "File Enum dependent record width differs"
            );
            for field in &bound {
                changed |= field.migrate(row)?;
            }
        }
        if changed {
            result.push((name.clone(), data));
        }
    }
    Ok(result)
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
) -> Result<Vec<(String, Vec<Row>)>> {
    if plan.enum_order_transitions().is_empty() {
        return Ok(Vec::new());
    }
    ensure!(
        source.published_schema == plan.output().published_schema,
        "Enum order unexpectedly changes logical schema"
    );
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut result = Vec::new();
    for change in plan.enum_order_transitions() {
        change.ordinal_maps()?;
        ensure!(
            change.before.definition() == change.after.definition(),
            "Enum order changes typed relation definition"
        );
        let expected = super::tables::definition(&schema, change.before.definition())?;
        let names = session
            .tables()
            .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
            .map(|table| table.name.clone())
            .collect::<Vec<_>>();
        let [name] = names.as_slice() else {
            anyhow::bail!("File Enum order relation missing or ambiguous")
        };
        let actual = session
            .table(name)
            .context("File Enum order relation vanished")?;
        ensure!(
            actual.fields == expected.fields && actual.indexes == expected.indexes,
            "File Enum order relation definition differs"
        );
        session.verify_table_indexes(name)?;
        let before = super::tables::initial_records(&expected, Some(&change.before))?;
        ensure!(
            keyed(session.rows(name)?)? == keyed(before)?,
            "File Enum generated order rows differ from the complete active preimage"
        );
        let after = super::tables::initial_records(&expected, Some(&change.after))?;
        result.push((name.clone(), after));
    }
    // The same private File generation contains the dependent records and
    // generated Enum rows; the whole original backup is the inverse.
    let references = prepare_references(session, &schema, plan)?;
    ensure!(
        references.iter().all(|(name, _)| !result
            .iter()
            .any(|(table, _)| table.eq_ignore_ascii_case(name))),
        "Enum dependent migration aliases generated relation"
    );
    result.extend(references);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::schema::{
        FieldEntry, TypeEntry, field_columns, reference_column_layout,
    };
    use std::collections::BTreeSet;

    #[test]
    fn active_reference_requires_empty_inactive_storage_and_does_not_change_other_types() {
        let declared = FieldEntry::new(
            "Value",
            false,
            vec![
                TypeEntry::new("E", 0, 0, "", 0),
                TypeEntry::new("L", 0, 0, "", 0),
                TypeEntry::new("R", 0, 0, "Enum53", 3),
            ],
        );
        let column_layout = reference_column_layout(&declared).unwrap().unwrap();
        let removed = [0x72; 16];
        let field = enum_reference::ReferenceField {
            layout: column_layout,
            removed: BTreeMap::from([(53u32.to_be_bytes(), BTreeSet::from([removed]))]),
        };
        let bound = BoundField::bind(&field, &field_columns(&declared).unwrap()).unwrap();
        let mut row = vec![
            Cell::Binary(REFERENCE_DISCRIMINATOR.to_vec()),
            Cell::Bool(true),
            Cell::Binary(removed.to_vec()),
        ];
        let previous = row.clone();
        assert!(bound.migrate(&mut row).is_err());
        assert_eq!(row, previous);
        row[0] = Cell::Binary(vec![2]);
        let previous = row.clone();
        assert!(!bound.migrate(&mut row).unwrap());
        assert_eq!(row, previous);
        row[0] = Cell::Binary(REFERENCE_DISCRIMINATOR.to_vec());
        row[1] = Cell::Bool(false);
        assert!(bound.migrate(&mut row).unwrap());
        assert_eq!(
            row,
            vec![
                Cell::Binary(UNDEFINED_DISCRIMINATOR.to_vec()),
                Cell::Bool(false),
                Cell::Binary(vec![0; 16])
            ]
        );
    }
}
