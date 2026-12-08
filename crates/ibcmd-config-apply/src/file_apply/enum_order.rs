//! Verify and consume the exact generated Enum row change in File.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, WriteSession};
use ibcmd_restructure::{
    initial::reference_storage_bytes,
    schema::{
        Column, DbSchema, FieldEntry, REFERENCE_DISCRIMINATOR, ReferenceColumnLayout, SqlType,
        TableView, UNDEFINED_DISCRIMINATOR, constant_main_entry, physical_tables,
        reference_column_layout,
    },
    service_cache::{CONSTANT_TABLE_KIND, ENUM_KIND},
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;
use uuid::Uuid;

use crate::snapshot::ConfigurationSnapshot;

fn keyed(rows: Vec<Row>) -> Result<BTreeMap<Vec<u8>, Row>> {
    let mut keyed = BTreeMap::new();
    for row in rows {
        let Some(Cell::Binary(id)) = row.first() else {
            anyhow::bail!("File Enum row has no reference identity");
        };
        ensure!(
            id.len() == 16 && keyed.insert(id.clone(), row).is_none(),
            "duplicate or malformed File Enum identity"
        );
    }
    Ok(keyed)
}

struct RemovedValue {
    relation: String,
    number: [u8; 4],
    id: [u8; 16],
}

fn dependent_fields(
    fields: &[FieldEntry],
    removed: &RemovedValue,
) -> Result<Vec<ReferenceColumnLayout>> {
    let mut dependent = Vec::new();
    for field in fields {
        if let Some(layout) = reference_column_layout(field)?
            && layout
                .target
                .as_ref()
                .is_none_or(|target| target.eq_ignore_ascii_case(&removed.relation))
        {
            dependent.push(layout);
        }
    }
    Ok(dependent)
}

fn binary<const N: usize>(row: &Row, index: usize, column: &Column) -> Result<Option<[u8; N]>> {
    match row.get(index) {
        Some(Cell::Binary(bytes)) => Ok(Some(bytes.as_slice().try_into().with_context(|| {
            format!(
                "File Enum dependent column {} has a wrong width",
                column.name
            )
        })?)),
        Some(Cell::Null) if column.nullable => Ok(None),
        _ => anyhow::bail!("File Enum dependent column {} is not binary", column.name),
    }
}

struct BoundField<'a> {
    id: (usize, &'a Column),
    table_type: Option<(usize, &'a Column)>,
    discriminator: Option<(usize, &'a Column)>,
    inactive: Vec<(usize, &'a Column)>,
}

impl<'a> BoundField<'a> {
    fn bind(layout: &'a ReferenceColumnLayout, columns: &[Column]) -> Result<Self> {
        let bind = |column: &'a Column| {
            let mut matches = columns
                .iter()
                .enumerate()
                .filter(|(_, candidate)| *candidate == column);
            let (at, _) = matches
                .next()
                .with_context(|| format!("missing Enum reference column {}", column.name))?;
            ensure!(
                matches.next().is_none(),
                "ambiguous Enum reference column {}",
                column.name
            );
            Ok((at, column))
        };
        Ok(Self {
            id: bind(&layout.id)?,
            table_type: layout.table_type.as_ref().map(bind).transpose()?,
            discriminator: layout.discriminator.as_ref().map(bind).transpose()?,
            inactive: layout.inactive.iter().map(bind).collect::<Result<_>>()?,
        })
    }

    fn migrate(&self, row: &mut Row, removed: &RemovedValue, constant: bool) -> Result<bool> {
        if let Some((at, column)) = self.discriminator
            && binary(row, at, column)? != Some(REFERENCE_DISCRIMINATOR)
        {
            return Ok(false);
        }
        let (id_at, id_column) = self.id;
        if binary(row, id_at, id_column)? != Some(removed.id) {
            return Ok(false);
        }
        if let Some((at, column)) = self.table_type
            && binary(row, at, column)? != Some(removed.number)
        {
            return Ok(false);
        }
        ensure!(
            constant
                && (self.table_type.is_none() || self.discriminator.is_some())
                && self.inactive.len() <= 1
                && self
                    .inactive
                    .iter()
                    .all(|(_, column)| column.sql_type == SqlType::Boolean),
            "removed EnumValue has an unsupported dependent reference layout"
        );
        ensure!(
            self.inactive.iter().all(|(at, column)| {
                matches!(row.get(*at), Some(Cell::Bool(false)))
                    || column.nullable && matches!(row.get(*at), Some(Cell::Null))
            }),
            "active Enum reference has non-default inactive components"
        );
        row[id_at] = Cell::Binary(vec![0; removed.id.len()]);
        if let Some((at, _)) = self.table_type {
            row[at] = Cell::Binary(vec![0; removed.number.len()]);
        }
        if let Some((at, _)) = self.discriminator {
            row[at] = Cell::Binary(UNDEFINED_DISCRIMINATOR.to_vec());
        }
        Ok(true)
    }
}

fn prepare_references(
    session: &mut WriteSession,
    schema: &DbSchema,
    order: &EnumOrderTransition,
    removed: Uuid,
) -> Result<Vec<(String, Vec<Row>)>> {
    super::structural::require_relation_inventory(session, schema)?;
    let relation = order
        .before
        .table()
        .strip_prefix('_')
        .context("missing retained Enum relation prefix")?;
    let number = relation
        .strip_prefix(ENUM_KIND)
        .context("invalid retained Enum allocation family")?
        .parse::<u32>()?;
    ensure!(
        number != 0 && schema.named(relation)?.number()? == u64::from(number),
        "retained Enum allocation differs from the published schema"
    );
    let removed = RemovedValue {
        relation: relation.to_owned(),
        number: number.to_be_bytes(),
        id: reference_storage_bytes(removed.as_bytes()),
    };
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for descriptor in schema.tables() {
        crate::cancel::check()?;
        let owner = TableView::new(descriptor)?;
        let allocation = owner.number()?;
        ensure!(
            allocation != u64::from(number) || owner.name() == removed.relation,
            "removed Enum allocation aliases a different physical relation"
        );
        let declared = owner.fields()?;
        let measured_constant = if owner.name() == format!("{CONSTANT_TABLE_KIND}{allocation}") {
            let [value, _] = declared.as_slice() else {
                anyhow::bail!("unexpected dependent Constant field census");
            };
            allocation
                .checked_add(1)
                .and_then(|field| constant_main_entry(allocation, field, value.types.clone()).ok())
                .as_ref()
                == Some(descriptor)
        } else {
            false
        };
        let mut dependent = Vec::new();
        let fields = dependent_fields(&declared, &removed)?;
        if !fields.is_empty() {
            dependent.push((format!("_{}", owner.name()), fields));
        }
        for child in owner.subtables()? {
            let mut fields = child.fields()?;
            for separator in owner.separators_b()? {
                let field = declared
                    .iter()
                    .find(|field| field.name == separator)
                    .context("dependent relation lacks its declared separator field")?;
                fields.push(field.clone());
            }
            let fields = dependent_fields(&fields, &removed)?;
            if !fields.is_empty() {
                dependent.push((format!("_{}_{}", owner.name(), child.name()), fields));
            }
        }
        if dependent.is_empty() {
            continue;
        }
        let tables = physical_tables(&owner)?;
        for (name, fields) in dependent {
            ensure!(
                seen.insert(name.to_ascii_lowercase()),
                "duplicate Enum dependent relation {name}"
            );
            let physical = tables
                .iter()
                .find(|table| table.name == name)
                .context("dependent relation missing from the physical schema")?;
            let expected = super::tables::definition(schema, physical)?;
            let actual = session
                .tables()
                .find(|table| table.name.eq_ignore_ascii_case(&expected.name))
                .context("Enum dependent File relation missing")?;
            ensure!(
                actual.fields == expected.fields && actual.indexes == expected.indexes,
                "File Enum dependent relation {name} differs from the published schema"
            );
            let name = actual.name.clone();
            let fields = fields
                .iter()
                .map(|field| BoundField::bind(field, &physical.columns))
                .collect::<Result<Vec<_>>>()?;
            session.verify_table_indexes(&name)?;
            let mut rows = session.rows(&name)?;
            let constant = measured_constant
                && name.eq_ignore_ascii_case(&format!("_{CONSTANT_TABLE_KIND}{allocation}"))
                && rows.len() == 1;
            let mut changed = false;
            for row in &mut rows {
                crate::cancel::check()?;
                ensure!(
                    row.len() == expected.fields.len(),
                    "File Enum dependent record width differs in {name}"
                );
                for field in &fields {
                    changed |= field.migrate(row, &removed, constant)?;
                }
            }
            if changed {
                result.push((name, rows));
            }
        }
    }
    Ok(result)
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    order: &EnumOrderTransition,
) -> Result<Vec<(String, Vec<Row>)>> {
    ensure!(
        order.before.definition() == order.after.definition(),
        "File Enum order changes the typed relation definition"
    );
    let schema = DbSchema::parse(&source.published_schema)?;
    let expected = super::tables::definition(&schema, order.before.definition())?;
    let names = session
        .tables()
        .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let [name] = names.as_slice() else {
        anyhow::bail!("File Enum order relation is missing or ambiguous");
    };
    let actual = session
        .table(name)
        .context("File Enum order relation vanished")?;
    ensure!(
        actual.fields == expected.fields && actual.indexes == expected.indexes,
        "File Enum order relation definition differs"
    );
    session.verify_table_indexes(name)?;
    let before = super::tables::initial_records(&expected, Some(&order.before))?;
    ensure!(
        keyed(session.rows(name)?)? == keyed(before)?,
        "File Enum generated order rows differ from the complete active preimage"
    );
    let after = super::tables::initial_records(&expected, Some(&order.after))?;
    let mut updates = vec![(name.clone(), after)];
    if let Some(removed) = order.removed {
        let dependencies = prepare_references(session, &schema, order, removed)?;
        ensure!(
            dependencies
                .iter()
                .all(|(table, _)| !table.eq_ignore_ascii_case(name)),
            "File Enum dependent relation aliases generated ordinals"
        );
        updates.extend(dependencies);
    }
    Ok(updates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::schema::{TypeEntry, field_columns};

    #[test]
    fn removed_enum_reference_requires_the_bound_type_and_default_inactive_columns() {
        let field = FieldEntry::new(
            "Fld10",
            false,
            vec![
                TypeEntry::new("E", 0, 0, "", 0),
                TypeEntry::new("L", 0, 0, "", 0),
                TypeEntry::new("R", 0, 0, "", 4),
            ],
        );
        let layout = reference_column_layout(&field).unwrap().unwrap();
        let columns = field_columns(&field).unwrap();
        let bound = BoundField::bind(&layout, &columns).unwrap();
        let removed = RemovedValue {
            relation: "Enum53".into(),
            number: 53u32.to_be_bytes(),
            id: [0x75; 16],
        };
        let seed = vec![
            Cell::Binary(REFERENCE_DISCRIMINATOR.to_vec()),
            Cell::Bool(false),
            Cell::Binary(removed.number.to_vec()),
            Cell::Binary(removed.id.to_vec()),
        ];
        let mut other = seed.clone();
        other[2] = Cell::Binary(70u32.to_be_bytes().to_vec());
        let previous = other.clone();
        assert!(!bound.migrate(&mut other, &removed, true).unwrap());
        assert_eq!(other, previous);

        let mut opaque = seed.clone();
        assert!(bound.migrate(&mut opaque, &removed, false).is_err());
        assert_eq!(opaque, seed);

        let mut conflicting = seed;
        conflicting[1] = Cell::Bool(true);
        let previous = conflicting.clone();
        assert!(bound.migrate(&mut conflicting, &removed, true).is_err());
        assert_eq!(conflicting, previous);
    }
}
