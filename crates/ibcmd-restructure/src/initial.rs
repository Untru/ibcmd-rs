//! Configuration-generated records for new tables and measured core relations.
//!
//! The values below are measured reference/ordinal and singleton defaults,
//! not SQL expressions. A new storage role requires its own native evidence.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

use crate::schema::{Column, PhysicalTable, SqlType};
use ibcmd_schema::websocket_client::WebSocketClientLayout as Wsc;

fn is_websocket_user_name(table: &PhysicalTable, column: &Column) -> bool {
    table.name == Wsc::PHYSICAL_CORE_TABLE
        && column.name == Wsc::USER_NAME_COLUMN
        && column.sql_type == SqlType::NVarChar(Wsc::USER_NAME_LENGTH)
}

/// The two measured first-publication profiles have one existing WSC
/// relation, without indexes. No application table may be substituted.
pub fn websocket_client_definition(schema: &crate::schema::DbSchema) -> Result<PhysicalTable> {
    let types = [
        (SqlType::Binary(16), false),
        (SqlType::NVarChar(Wsc::KEY_LENGTH), false),
        (SqlType::Binary(16), false),
        (SqlType::NVarChar(Wsc::URL_LENGTH), false),
        (SqlType::Boolean, false),
        (SqlType::VarBinaryMax, false),
        (SqlType::NVarChar(Wsc::USER_NAME_LENGTH), true),
        (SqlType::Boolean, false),
    ];
    let expected = PhysicalTable {
        name: Wsc::PHYSICAL_CORE_TABLE.into(),
        columns: Wsc::CORE_COLUMNS
            .into_iter()
            .zip(types)
            .map(|(name, (sql_type, nullable))| Column {
                name: name.into(),
                sql_type,
                nullable,
                identity: false,
            })
            .collect(),
        inline_pk: None,
        indexes: Vec::new(),
        implicit_prefix: 0,
    };
    let physical = crate::schema::physical_tables(&schema.named(Wsc::CORE_TABLE)?)?;
    ensure!(
        physical == [expected.clone()],
        "existing WebSocketClients definition differs from the measured core relation"
    );
    Ok(expected)
}

/// Existing core seeds are deliberately not admitted by the created-table
/// validator. A new existing-relation seed requires its own measured layout
/// and transactional preimage/recovery semantics.
pub fn validate_existing_initial_tables(schema: &[u8], groups: &[InitialTableRows]) -> Result<()> {
    if groups.is_empty() {
        return Ok(());
    }
    let [group] = groups else {
        anyhow::bail!("unmeasured existing core seed relations")
    };
    let definition = websocket_client_definition(&crate::schema::DbSchema::parse(schema)?)?;
    group.validate(&definition)?;
    ensure!(
        !group.rows().is_empty(),
        "empty existing WebSocketClients seed"
    );
    Ok(())
}

/// The measured singleton key is ASCII '1', not the type discriminator.
pub const CONSTANT_RECORD_KEY_BYTES: &[u8] = b"1";
/// Native value storage containing Undefined; byte-for-byte measured.
pub const UNDEFINED_VALUE_STORAGE_BYTES: &[u8] = &[
    0x01, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xEF, 0xBB, 0xBF, 0x7B, 0x22, 0x55,
    0x22, 0x7D,
];
pub const EMPTY_POSTGRES_DATETIME_PARAMETER: &str = "0001-01-01T00:00:00";
pub const EMPTY_POSTGRES_DATETIME_TEXT: &str = "0001-01-01T00:00:00.000000 AD";

/// The exact scale-preserving text of a typed PostgreSQL numeric zero.
pub fn postgres_zero_decimal(text: &str, scale: u32) -> bool {
    if scale == 0 {
        text == "0"
    } else {
        text.split_once('.').is_some_and(|(whole, fraction)| {
            whole == "0" && fraction.len() == scale as usize && fraction.bytes().all(|b| b == b'0')
        })
    }
}

/// The measured singleton seed domain is stricter than the general physical
/// field lowerer. In particular an unqualified BinaryData pattern and a
/// ValueStorage pattern can both lower to VarBinaryMax, but only the latter
/// was measured to contain the Undefined ValueStorage record. Check the
/// effective domain (after declared-type expansion) before lowering it.
pub fn validate_constant_pattern_items(items: &[&crate::brace::Brace]) -> Result<()> {
    ensure!(
        !items.is_empty(),
        "constant effective type pattern is empty"
    );
    for item in items {
        let tag = item
            .as_list()
            .and_then(|fields| fields.first())
            .and_then(crate::brace::Brace::as_str)
            .context("constant effective type has no tag")?;
        ensure!(
            matches!(tag, "B" | "S" | "N" | "D" | "#"),
            "unmeasured initial constant type {tag} (BinaryData is not ValueStorage)"
        );
    }
    Ok(())
}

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
    ZeroDecimal,
    Binary16([u8; 16]),
    /// The first File record's rowversion is bound to the new storage object.
    FileRowVersion,
    /// SQL Server assigns this token; the publisher binds the actual value.
    SqlServerRowVersion,
    /// The initial PostgreSQL row version is the renderer's zero integer.
    PostgresRowVersion,
    /// An instance identity derived from the original publication generation.
    GeneratedBinary16([u8; 16]),
    ZeroReferenceType,
    Boolean(bool),
    EmptyString,
    /// Descriptor-bound variable-width Unicode text.
    Text(String),
    EmptyFixedString,
    /// Exact binary value produced by a typed seed encoder.
    Blob(Vec<u8>),
    /// A predefined characteristic folder has no TypeDescription.
    NullBlob,
    UndefinedValueStorage,
    /// A measured logical configuration date, before a backend year offset.
    LogicalDateTime(InitialDateTime),
    EmptyDateTime,
    UndefinedType,
    ConstantRecordKey,
}

/// Whole-second logical calendar seed; deserialized values are revalidated
/// with the definition before any executor writes a record.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct InitialDateTime([u16; 6]);

impl InitialDateTime {
    pub fn from_bcd(bytes: [u8; 7]) -> Result<Self> {
        let mut parts = [0; 7];
        for (part, byte) in parts.iter_mut().zip(bytes) {
            let (high, low) = (byte >> 4, byte & 0xf);
            ensure!(high <= 9 && low <= 9, "invalid BCD initial record clock");
            *part = u16::from(high) * 10 + u16::from(low);
        }
        let [century, year, month, day, hour, minute, second] = parts;
        Self::new([century * 100 + year, month, day, hour, minute, second])
    }

    pub fn new(parts: [u16; 6]) -> Result<Self> {
        let value = Self(parts);
        ensure!(
            value.is_valid(),
            "invalid initial record calendar date/time"
        );
        Ok(value)
    }

    fn is_valid(self) -> bool {
        let [year, month, day, hour, minute, second] = self.0;
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        (1..=9999).contains(&year)
            && (1..=days).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60
    }

    pub fn with_year_offset(self, offset: i64) -> Result<Self> {
        ensure!(self.is_valid(), "invalid logical initial record date/time");
        let mut parts = self.0;
        let year = i64::from(parts[0])
            .checked_add(offset)
            .filter(|year| (1..=9999).contains(year))
            .context("logical date is outside the database calendar")?;
        parts[0] = year as u16;
        Self::new(parts)
    }

    pub fn sql_text(self) -> String {
        let [year, month, day, hour, minute, second] = self.0;
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
    }

    pub fn postgres_text(self) -> String {
        format!("{}.000000 AD", self.sql_text())
    }

    pub fn bcd(self) -> [u8; 7] {
        let [year, month, day, hour, minute, second] = self.0;
        [year / 100, year % 100, month, day, hour, minute, second]
            .map(|value| (((value / 10) << 4) | (value % 10)) as u8)
    }
}

impl InitialValue {
    pub fn reference(uuid: &[u8; 16]) -> Self {
        Self::Reference(reference_storage_bytes(uuid))
    }

    fn fits(&self, column: &Column) -> bool {
        match (self, &column.sql_type) {
            (Self::Reference(_), SqlType::Reference) => true,
            (Self::UnsignedDecimal(number), SqlType::Numeric(precision, 0)) => {
                number.checked_ilog10().map_or(1, |digits| digits + 1) <= *precision
            }
            (Self::ZeroDecimal, SqlType::Numeric(precision, scale)) => {
                *precision > 0 && *scale <= *precision
            }
            (Self::Binary16(_), SqlType::Binary(16)) => true,
            (
                Self::FileRowVersion | Self::SqlServerRowVersion | Self::PostgresRowVersion,
                SqlType::Timestamp,
            ) => column.name.eq_ignore_ascii_case("_Version"),
            (Self::GeneratedBinary16(bytes), SqlType::Binary(16)) => *bytes != [0; 16],
            (Self::ZeroReferenceType, SqlType::Binary(4)) => column.name.ends_with("_RTRef"),
            (Self::Boolean(_), SqlType::Boolean) => true,
            (Self::EmptyString, SqlType::NVarChar(1..) | SqlType::NVarCharMax) => true,
            (Self::Text(text), SqlType::NVarChar(width)) => {
                !text.contains('\0') && text.encode_utf16().count() <= *width as usize
            }
            (Self::Text(text), SqlType::NVarCharMax) => !text.contains('\0'),
            (Self::EmptyFixedString, SqlType::NChar(1..)) => true,
            (Self::Blob(bytes), SqlType::VarBinaryMax) => !column.nullable || !bytes.is_empty(),
            (Self::NullBlob, SqlType::VarBinaryMax) => column.nullable,
            (Self::UndefinedValueStorage, SqlType::VarBinaryMax) => true,
            (Self::LogicalDateTime(value), SqlType::DateTime2) => value.is_valid(),
            (Self::EmptyDateTime, SqlType::DateTime2) => true,
            (Self::UndefinedType, SqlType::Binary(1)) => column.name.ends_with("_TYPE"),
            (Self::ConstantRecordKey, SqlType::Binary(1)) => column.name == "_RecordKey",
            _ => false,
        }
    }
}

/// Exact deferred-totals option row of an initial splitting balance
/// register. `register_id` is the descriptor's RFC UUID, not a reference
/// field; the measured relation stores its GUID in little-endian order.
pub fn accumulation_split_option_seed(
    number: u64,
    register_id: uuid::Uuid,
) -> Result<InitialTableRows> {
    ensure!(!register_id.is_nil(), "nil accumulation register identity");
    let entry = crate::schema::accumulation_option_entry(number)?;
    let tables = crate::schema::physical_tables(&crate::schema::TableView::new(&entry)?)?;
    let [table] = tables.as_slice() else {
        anyhow::bail!("accumulation option is not one physical table")
    };
    let values = vec![
        InitialValue::Binary16(register_id.to_bytes_le()),
        InitialValue::EmptyDateTime,
        InitialValue::Boolean(true),
        InitialValue::UnsignedDecimal(9),
        InitialValue::UnsignedDecimal(1),
        InitialValue::UnsignedDecimal(0),
        InitialValue::LogicalDateTime(InitialDateTime::new(
            crate::schema::accumulation_register_layout::SPLIT_MIN_PERIOD,
        )?),
        InitialValue::Boolean(true),
        InitialValue::EmptyDateTime,
    ];
    InitialTableRows::new(table, vec![values])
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

/// Reconstruct the measured chart definition before admitting nullable
/// type descriptions and more than one generated row version.
fn is_seeded_chart(table: &PhysicalTable) -> Result<bool> {
    use crate::schema::{
        TableView, characteristic_chart_entry, characteristic_chart_layout, physical_tables,
    };
    let Some(number) = table
        .name
        .strip_prefix('_')
        .and_then(|name| name.strip_prefix(characteristic_chart_layout::TABLE_KIND))
        .and_then(|number| number.parse::<u64>().ok())
    else {
        return Ok(false);
    };
    let width = |name: &str| {
        table
            .columns
            .iter()
            .find(|column| column.name == name)
            .and_then(|column| match column.sql_type {
                SqlType::NVarChar(width) => Some(width),
                _ => None,
            })
    };
    let (Some(code), Some(description)) = (width("_Code"), width("_Description")) else {
        return Ok(false);
    };
    let entry = characteristic_chart_entry(number, true, code, false, description, Vec::new())?;
    let expected = physical_tables(&TableView::new(&entry)?)?;
    Ok(expected.as_slice() == std::slice::from_ref(table))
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
        let characteristic = is_seeded_chart(definition)?;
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
                    && (!column.nullable
                        || is_websocket_user_name(definition, column)
                        || characteristic && column.name == "_Type")
                    && (matches!(
                        column.sql_type,
                        SqlType::Reference
                            | SqlType::Binary(1 | 4 | 16)
                            | SqlType::Numeric(1.., _)
                            | SqlType::Boolean
                            | SqlType::NVarChar(1..)
                            | SqlType::NVarCharMax
                            | SqlType::NChar(1..)
                            | SqlType::DateTime2
                            | SqlType::VarBinaryMax
                    ) || column.sql_type == SqlType::Timestamp
                        && (self.rows.len() == 1 || characteristic && !self.rows.is_empty())),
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
                    value.fits(column)
                        && (!column.nullable
                            || match value {
                                InitialValue::EmptyString =>
                                    is_websocket_user_name(definition, column),
                                InitialValue::Blob(_) | InitialValue::NullBlob => characteristic,
                                _ => false,
                            }),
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
    ensure!(
        tables
            .iter()
            .all(|table| !table.name.eq_ignore_ascii_case(Wsc::PHYSICAL_CORE_TABLE)),
        "existing WebSocketClients table cannot be created"
    );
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
pub struct InitialRelation {
    pub schema_entry: crate::brace::Brace,
    pub records: InitialTableRows,
}

pub type InitialEnumTable = InitialRelation;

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

/// Exact native singleton schema and its only initial record.
pub fn constant(
    number: u64,
    field_number: u64,
    types: Vec<crate::schema::TypeEntry>,
) -> Result<InitialRelation> {
    use crate::schema::{TableView, constant_main_entry, physical_tables};
    let schema_entry = constant_main_entry(number, field_number, types)?;
    let tables = physical_tables(&TableView::new(&schema_entry)?)?;
    let [definition] = tables.as_slice() else {
        anyhow::bail!("constant schema must lower to one singleton relation");
    };
    let (key, columns) = definition
        .columns
        .split_last()
        .context("constant has no record key")?;
    ensure!(
        key.name == "_RecordKey" && key.sql_type == SqlType::Binary(1) && !columns.is_empty(),
        "constant singleton key or value shape differs"
    );
    let mut values = columns
        .iter()
        .map(default_attribute_value)
        .collect::<Result<Vec<_>>>()?;
    values.push(InitialValue::ConstantRecordKey);
    Ok(InitialRelation {
        schema_entry,
        records: InitialTableRows::new(definition, vec![values])?,
    })
}

pub fn default_attribute_value(column: &Column) -> Result<InitialValue> {
    Ok(match column.sql_type {
        SqlType::NVarChar(_) | SqlType::NVarCharMax => InitialValue::EmptyString,
        SqlType::NChar(_) => InitialValue::EmptyFixedString,
        SqlType::Boolean => InitialValue::Boolean(false),
        SqlType::Numeric(_, 0) => InitialValue::UnsignedDecimal(0),
        SqlType::Numeric(_, _) => InitialValue::ZeroDecimal,
        SqlType::DateTime2 => InitialValue::EmptyDateTime,
        SqlType::Reference => InitialValue::Reference([0; 16]),
        SqlType::Binary(16) => InitialValue::Binary16([0; 16]),
        SqlType::Binary(4) if column.name.ends_with("_RTRef") => InitialValue::ZeroReferenceType,
        SqlType::VarBinaryMax => InitialValue::UndefinedValueStorage,
        SqlType::Binary(1) if column.name.ends_with("_TYPE") => InitialValue::UndefinedType,
        _ => anyhow::bail!("unmeasured initial attribute default for {}", column.name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Column, IndexDef};

    #[test]
    fn accumulation_split_seed_has_exact_logical_date_and_rejects_invalid_calendar() {
        let id = uuid::Uuid::from_u128(0x01020304050607080910111213141516);
        let group = accumulation_split_option_seed(55, id).unwrap();
        assert_eq!(group.table(), "_AccumRgOpt55");
        assert_eq!(group.rows()[0][0], InitialValue::Binary16(id.to_bytes_le()));
        let InitialValue::LogicalDateTime(date) = group.rows()[0][6] else {
            panic!("measured logical date")
        };
        assert_eq!(date.bcd(), [0x39, 0x99, 0x11, 0x01, 0, 0, 0]);
        assert_eq!(date.sql_text(), "3999-11-01T00:00:00");
        assert_eq!(date.postgres_text(), "3999-11-01T00:00:00.000000 AD");
        assert_eq!(
            date.with_year_offset(2000).unwrap().sql_text(),
            "5999-11-01T00:00:00"
        );
        assert!(date.with_year_offset(6001).is_err());
        assert!(date.with_year_offset(i64::MAX).is_err());
        let mut invalid = group.clone();
        invalid.rows[0][6] = InitialValue::LogicalDateTime(InitialDateTime([3999, 2, 29, 0, 0, 0]));
        assert!(invalid.validate(group.definition()).is_err());
        assert!(accumulation_split_option_seed(55, uuid::Uuid::nil()).is_err());
    }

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
    fn constant_singleton_refuses_key_and_discriminator_substitution() {
        use crate::schema::TypeEntry;
        let types = vec![
            TypeEntry::new("E", 0, 0, "", 0),
            TypeEntry::new("L", 0, 0, "", 0),
        ];
        let generated = constant(53, 54, types.clone()).unwrap();
        let group = &generated.records;
        assert_eq!(
            group.rows(),
            [vec![
                InitialValue::UndefinedType,
                InitialValue::Boolean(false),
                InitialValue::ConstantRecordKey
            ]]
        );
        assert_eq!(
            group
                .columns()
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            ["_Fld54_TYPE", "_Fld54_L", "_RecordKey"]
        );
        let mut swapped = group.rows()[0].clone();
        swapped.swap(0, 2);
        assert!(InitialTableRows::new(group.definition(), vec![swapped]).is_err());
        assert!(
            InitialTableRows::new(
                group.definition(),
                vec![group.rows()[0].clone(), group.rows()[0].clone()]
            )
            .is_err()
        );
        let mut changed = group.definition().clone();
        changed.indexes[0].unique = false;
        assert!(group.validate(&changed).is_err());
        assert!(constant(53, 55, types).is_err());
        assert!(postgres_zero_decimal("0.00", 2));
        for invalid in ["0", "0.0", "0.000", "0.01", "-0.00", "NaN", "000.00"] {
            assert!(!postgres_zero_decimal(invalid, 2), "{invalid}");
        }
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
