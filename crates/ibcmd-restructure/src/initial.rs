//! Configuration-generated records for a newly created physical relation.
//!
//! The values below are the initially measured reference/ordinal shape, not
//! SQL expressions. A new storage role requires its own native evidence.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

use crate::schema::{Column, PhysicalTable, SqlType};

/// Convert RFC UUID octets into the platform's reference storage order.
/// This representation is identical in the File, PostgreSQL and MSSQL
/// enumeration row observations.
pub fn reference_storage_bytes(uuid: &[u8; 16]) -> [u8; 16] {
    let mut result = [0; 16];
    result[..8].copy_from_slice(&uuid[8..]);
    result[8..10].copy_from_slice(&uuid[6..8]);
    result[10..12].copy_from_slice(&uuid[4..6]);
    result[12..].copy_from_slice(&uuid[..4]);
    result
}

/// An owned, already typed cell. The initial plan keeps the native
/// reference bytes and the numeric value, not a backend-specific literal.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", content = "value", deny_unknown_fields)]
pub enum InitialValue {
    Reference([u8; 16]),
    UnsignedDecimal(u64),
}

impl InitialValue {
    pub fn reference(uuid: &[u8; 16]) -> Self {
        Self::Reference(reference_storage_bytes(uuid))
    }

    fn fits(&self, ty: &SqlType) -> bool {
        match (self, ty) {
            (Self::Reference(_), SqlType::Reference) => true,
            (Self::UnsignedDecimal(number), SqlType::Numeric(precision, 0)) => {
                number.checked_ilog10().map_or(1, |digits| digits + 1) <= *precision
            }
            _ => false,
        }
    }
}

/// A complete set of rows for one newly created relation, in descriptor
/// order. The complete typed definition prevents a changed column, key or
/// substituted physical relation from reinterpreting the cells.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InitialTableRows {
    definition: PhysicalTable,
    rows: Vec<Vec<InitialValue>>,
}

impl InitialTableRows {
    pub fn new(definition: &PhysicalTable, rows: Vec<Vec<InitialValue>>) -> Result<Self> {
        let value = Self {
            definition: definition.clone(),
            rows,
        };
        value.validate(definition)?;
        Ok(value)
    }

    pub fn table(&self) -> &str {
        &self.definition.name
    }

    pub fn definition(&self) -> &PhysicalTable {
        &self.definition
    }

    pub fn columns(&self) -> &[Column] {
        &self.definition.columns
    }

    pub fn rows(&self) -> &[Vec<InitialValue>] {
        &self.rows
    }

    /// Validate a constructed or deserialized group against the bound
    /// physical definition before any schema or record write.
    pub fn validate(&self, definition: &PhysicalTable) -> Result<()> {
        ensure!(
            &self.definition == definition && !self.table().is_empty(),
            "initial record relation or shape differs from physical definition"
        );
        ensure!(
            !self.columns().is_empty(),
            "{}: initial record columns are empty",
            self.table()
        );
        for (index, column) in definition.columns.iter().enumerate() {
            ensure!(
                !column.name.is_empty()
                    && !self.columns()[..index]
                        .iter()
                        .any(|field| field.name.eq_ignore_ascii_case(&column.name)),
                "{}: duplicate or empty initial record column",
                self.table()
            );
            ensure!(
                !column.identity
                    && !column.nullable
                    && (column.sql_type == SqlType::Reference
                        || matches!(column.sql_type, SqlType::Numeric(1.., 0))),
                "{}: unmeasured initial record column {}",
                self.table(),
                column.name
            );
        }
        for row in &self.rows {
            ensure!(
                row.len() == self.columns().len(),
                "{}: incomplete initial record",
                self.table()
            );
            for (value, column) in row.iter().zip(&definition.columns) {
                ensure!(
                    value.fits(&column.sql_type),
                    "{}: initial record value cannot be represented in {}",
                    self.table(),
                    column.name
                );
            }
        }
        if let Some(primary) = &definition.inline_pk {
            self.validate_unique(std::slice::from_ref(primary))?;
        }
        for index in definition.indexes.iter().filter(|index| index.unique) {
            self.validate_unique(&index.columns)?;
        }
        Ok(())
    }

    fn validate_unique(&self, fields: &[String]) -> Result<()> {
        ensure!(
            !fields.is_empty(),
            "{}: empty initial unique key",
            self.table()
        );
        let mut positions = Vec::new();
        positions.try_reserve_exact(fields.len())?;
        for name in fields {
            let index = self
                .columns()
                .iter()
                .position(|field| &field.name == name)
                .with_context(|| {
                    format!("{}: initial key column {name} is absent", self.table())
                })?;
            ensure!(
                !positions.contains(&index),
                "{}: duplicate initial key component",
                self.table()
            );
            positions.push(index);
        }
        // Sort borrowed rows without copying values or allocating a second
        // per-record key. The original native record sequence is preserved.
        let mut sorted = Vec::new();
        sorted.try_reserve_exact(self.rows.len())?;
        sorted.extend(self.rows.iter());
        let compare = |left: &&Vec<InitialValue>, right: &&Vec<InitialValue>| {
            positions
                .iter()
                .map(|index| &left[*index])
                .cmp(positions.iter().map(|index| &right[*index]))
        };
        sorted.sort_unstable_by(compare);
        ensure!(
            sorted
                .windows(2)
                .all(|pair| compare(&pair[0], &pair[1]) != Ordering::Equal),
            "{}: duplicate initial unique key",
            self.table()
        );
        Ok(())
    }
}

fn identifier_order(a: &str, b: &str) -> Ordering {
    a.bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()))
}

/// A seed group can name only a unique created table of this plan. Existing
/// application relations and aliases are not inputs to initial publication.
pub fn validate_initial_tables(
    definitions: &[PhysicalTable],
    groups: &[InitialTableRows],
) -> Result<()> {
    let mut tables = Vec::new();
    tables.try_reserve_exact(definitions.len())?;
    tables.extend(definitions.iter());
    tables.sort_unstable_by(|a, b| identifier_order(&a.name, &b.name));
    ensure!(
        tables
            .windows(2)
            .all(|pair| identifier_order(&pair[0].name, &pair[1].name) != Ordering::Equal),
        "initial created relation names are not unique"
    );
    let mut bindings = Vec::new();
    bindings.try_reserve_exact(groups.len())?;
    bindings.extend(groups.iter());
    bindings.sort_unstable_by(|a, b| identifier_order(a.table(), b.table()));
    ensure!(
        bindings
            .windows(2)
            .all(|pair| identifier_order(pair[0].table(), pair[1].table()) != Ordering::Equal),
        "duplicate initial record relation"
    );
    for group in bindings {
        let index = tables
            .binary_search_by(|table| identifier_order(&table.name, group.table()))
            .map_err(|_| {
                anyhow::anyhow!(
                    "initial records name a relation not created by this plan: {}",
                    group.table()
                )
            })?;
        group.validate(tables[index])?;
    }
    Ok(())
}

/// Exact native schema entry and initial records for an enumeration. The
/// caller owns descriptor validation and supplies its value UUIDs in the
/// schema-declared collection order. No backend invents a data row.
pub struct InitialEnumTable {
    pub schema_entry: crate::brace::Brace,
    pub records: InitialTableRows,
}

pub fn enumeration(number: u64, values: &[[u8; 16]]) -> Result<InitialEnumTable> {
    use crate::schema::{TableView, enum_main_entry, physical_tables};

    let schema_entry = enum_main_entry(number)?;
    let tables = physical_tables(&TableView::new(&schema_entry)?)?;
    let [definition] = tables.as_slice() else {
        anyhow::bail!("enumeration schema does not describe a single table");
    };
    let mut rows = Vec::new();
    rows.try_reserve_exact(values.len())?;
    for (ordinal, uuid) in values.iter().enumerate() {
        ensure!(*uuid != [0; 16], "nil enumeration value identity");
        let mut row = Vec::new();
        row.try_reserve_exact(2)?;
        row.extend([
            InitialValue::reference(uuid),
            InitialValue::UnsignedDecimal(u64::try_from(ordinal)?),
        ]);
        rows.push(row);
    }
    Ok(InitialEnumTable {
        schema_entry,
        records: InitialTableRows::new(definition, rows)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Column, IndexDef};

    fn relation(name: &str) -> PhysicalTable {
        PhysicalTable {
            name: name.into(),
            columns: vec![
                Column {
                    name: "_IDRRef".into(),
                    sql_type: SqlType::Reference,
                    nullable: false,
                    identity: false,
                },
                Column {
                    name: "_EnumOrder".into(),
                    sql_type: SqlType::Numeric(10, 0),
                    nullable: false,
                    identity: false,
                },
            ],
            inline_pk: Some("_IDRRef".into()),
            indexes: vec![IndexDef {
                name: "Order".into(),
                unique: true,
                clustered: false,
                columns: vec!["_EnumOrder".into(), "_IDRRef".into()],
            }],
            implicit_prefix: 0,
        }
    }

    fn row(id: u8, ordinal: u64) -> Vec<InitialValue> {
        vec![
            InitialValue::reference(&[id; 16]),
            InitialValue::UnsignedDecimal(ordinal),
        ]
    }

    #[test]
    fn native_reference_uses_field_order_not_endianness() {
        assert_eq!(
            reference_storage_bytes(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
            [8, 9, 10, 11, 12, 13, 14, 15, 6, 7, 4, 5, 0, 1, 2, 3]
        );
    }

    #[test]
    fn enum_entry_and_physical_shape_match_the_measured_native_wire() {
        use crate::schema::{TableView, enum_main_entry, physical_tables};
        for number in [53, 56] {
            let entry = enum_main_entry(number).unwrap();
            let expected = format!(
                concat!(
                    "{{\"Enum{0}\",\"N\",{0},\"\",\r\n",
                    "{{2,\r\n{{\"ID\",0,\r\n{{1,\r\n{{\"R\",0,0,\"Enum{0}\",2}}\r\n}},\"\",0}},\r\n",
                    "{{\"EnumOrder\",0,\r\n{{1,\r\n{{\"N\",10,0,\"\",0}}\r\n}},\"\",0}}\r\n}},\r\n",
                    "{{0}},\r\n{{1,\r\n{{\"ByOrder\",1,\r\n{{2,\"EnumOrder\",\"ID\"}},0,0,0,\r\n{{0}},0,0}}\r\n}},1,\"R\",\r\n",
                    "{{0}},\r\n{{0}},\"\",0,0}}"
                ),
                number
            );
            assert_eq!(crate::brace::serialize(&entry), expected);
            let tables = physical_tables(&TableView::new(&entry).unwrap()).unwrap();
            let mut expected_table = relation(&format!("_Enum{number}"));
            expected_table.indexes[0].name = format!("_Enum{number}_1");
            assert_eq!(tables, [expected_table]);
        }
    }

    #[test]
    fn enumeration_values_become_native_rows_in_descriptor_order() {
        let first = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let second = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
        let result = enumeration(54, &[first, second]).unwrap();
        assert_eq!(result.records.table(), "_Enum54");
        assert_eq!(
            result.records.rows(),
            [
                vec![
                    InitialValue::Reference([8, 9, 10, 11, 12, 13, 14, 15, 6, 7, 4, 5, 0, 1, 2, 3]),
                    InitialValue::UnsignedDecimal(0)
                ],
                vec![
                    InitialValue::Reference([7, 6, 5, 4, 3, 2, 1, 0, 9, 8, 11, 10, 15, 14, 13, 12]),
                    InitialValue::UnsignedDecimal(1)
                ]
            ]
        );
        assert!(enumeration(53, &[]).unwrap().records.rows().is_empty());
        assert!(enumeration(0, &[]).is_err());
        assert!(enumeration(54, &[[0; 16]]).is_err());
        assert!(enumeration(54, &[first, first]).is_err());
    }

    #[test]
    fn typed_initial_rows_keep_native_sequence_and_physical_numeric_capacity() {
        let table = relation("_Enum53");
        let rows = vec![row(3, 0), row(1, 1), row(2, 9_999_999_999)];
        let group = InitialTableRows::new(&table, rows.clone()).unwrap();
        assert_eq!(group.rows(), rows);
        assert_eq!(group.columns(), table.columns);
        assert_eq!(group.definition(), &table);
        assert!(InitialTableRows::new(&table, vec![row(1, 10_000_000_000)]).is_err());
        validate_initial_tables(&[table], &[group]).unwrap();
    }

    #[test]
    fn seed_bindings_refuse_duplicate_keys_wrong_shapes_and_noncreated_targets() {
        let table = relation("_Enum53");
        assert!(InitialTableRows::new(&table, vec![row(1, 0), row(1, 1)]).is_err());
        assert!(
            InitialTableRows::new(&table, vec![vec![InitialValue::UnsignedDecimal(1)]]).is_err()
        );
        let group = InitialTableRows::new(&table, vec![row(1, 0)]).unwrap();
        let wrong = relation("_Enum54");
        assert!(validate_initial_tables(&[wrong], std::slice::from_ref(&group)).is_err());
        let alias = relation("_enum53");
        assert!(validate_initial_tables(&[alias], std::slice::from_ref(&group)).is_err());
        assert!(
            validate_initial_tables(
                std::slice::from_ref(&table),
                &[group.clone(), group.clone()]
            )
            .is_err()
        );
        let mut reordered = table.clone();
        reordered.columns.swap(0, 1);
        assert!(group.validate(&reordered).is_err());
        let mut changed = table.clone();
        changed.columns[0].sql_type = SqlType::Binary(16);
        assert!(group.validate(&changed).is_err());
        let mut changed = table.clone();
        changed.columns[1].nullable = true;
        assert!(group.validate(&changed).is_err());
        let mut missing = table;
        missing.indexes[0].columns.push("Missing".into());
        assert!(group.validate(&missing).is_err());
    }

    #[test]
    fn seed_group_is_bound_to_exact_physical_definition_not_just_column_names() {
        let table = relation("_Enum53");
        let group = InitialTableRows::new(&table, vec![row(1, 0)]).unwrap();
        let mut widened = table.clone();
        widened.columns[1].sql_type = SqlType::Numeric(11, 0);
        assert!(group.validate(&widened).is_err(), "numeric width drift");
        let mut weakened = table.clone();
        weakened.indexes[0].unique = false;
        assert!(group.validate(&weakened).is_err(), "unique index drift");
        let mut replaced_pk = table.clone();
        replaced_pk.inline_pk = Some("_EnumOrder".into());
        assert!(
            group.validate(&replaced_pk).is_err(),
            "primary identity drift"
        );
    }
}
