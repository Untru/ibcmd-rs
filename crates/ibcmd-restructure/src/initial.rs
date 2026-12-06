//! Configuration-generated records for a newly created physical relation.
//!
//! These values describe measured native record shapes, not SQL expressions.
//! A new storage role requires its own native evidence.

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
    /// A zero value in a numeric field with its original declared scale.
    ZeroDecimal,
    /// A physical B(16) value, distinct from an R reference column.
    Binary16([u8; 16]),
    /// Fresh instance identity derived from the publication generation;
    /// recovery must bind the original generation rather than re-randomize.
    GeneratedBinary16([u8; 16]),
    ZeroReferenceType,
    Boolean(bool),
    EmptyString,
    /// Descriptor-bound variable-width Unicode text.
    Text(String),
    EmptyFixedString,
    /// Exact binary value produced by a measured typed seed encoder.
    Blob(Vec<u8>),
    UndefinedValueStorage,
    DateTime(InitialDateTime),
    /// Logical configuration date, not a pre-shifted publication clock.
    LogicalDateTime(InitialDateTime),
    /// Native empty date: zero packed File date, year 1 in PostgreSQL and
    /// year 1 plus the database's measured YearOffset in SQL Server.
    EmptyDateTime,
    /// The undefined discriminator of a composite field (E).
    UndefinedType,
    /// Native singleton constant record key is ASCII '1', not the
    /// composite type discriminator byte 01.
    ConstantRecordKey,
    /// File stores the initial 16-byte token; PostgreSQL stores integer 0.
    /// SQL Server assigns the token and must capture it before committing.
    InitialRowVersion,
}

/// Whole-second calendar value in the actual backend's calendar. An SQL
/// Server publication clock already has the configured year offset applied.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct InitialDateTime([u16; 6]);

impl InitialDateTime {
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

    pub fn from_bcd(bytes: [u8; 7]) -> Result<Self> {
        let mut pairs = [0u16; 7];
        for (out, byte) in pairs.iter_mut().zip(bytes) {
            let high = byte >> 4;
            let low = byte & 0xf;
            ensure!(high < 10 && low < 10, "invalid initial record BCD digit");
            *out = u16::from(high * 10 + low);
        }
        Self::new([
            pairs[0] * 100 + pairs[1],
            pairs[2],
            pairs[3],
            pairs[4],
            pairs[5],
            pairs[6],
        ])
    }

    /// Accept the two explicitly measured whole-second SQL clock formats.
    pub fn from_sql_clock(text: &str) -> Result<Self> {
        let text = text.strip_suffix(".000000 AD").unwrap_or(text);
        let bytes = text.as_bytes();
        ensure!(
            bytes.len() == 19
                && [4, 7, 10, 13, 16]
                    .iter()
                    .zip(b"--T::")
                    .all(|(&i, separator)| bytes[i] == *separator),
            "invalid initial record SQL clock"
        );
        let mut parts = [0u16; 6];
        for (part, range) in parts
            .iter_mut()
            .zip([0..4, 5..7, 8..10, 11..13, 14..16, 17..19])
        {
            let digits = &bytes[range];
            ensure!(
                digits.iter().all(u8::is_ascii_digit),
                "invalid initial record SQL clock digit"
            );
            *part = digits
                .iter()
                .fold(0, |value, digit| value * 10 + u16::from(digit - b'0'));
        }
        Self::new(parts)
    }

    pub fn sql_text(self) -> String {
        let [year, month, day, hour, minute, second] = self.0;
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
    }

    /// Native cache marker calendar, in 1/10,000 second ticks from
    /// 0001-01-01 in the logical (unshifted) local calendar.
    pub fn native_local_ticks(self) -> Result<u64> {
        ensure!(self.is_valid(), "invalid local cache marker calendar");
        let [year, month, day, hour, minute, second] = self.0;
        let previous = u64::from(year - 1);
        let days_before_month = [0u64, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = 365 * previous + previous / 4 - previous / 100
            + previous / 400
            + days_before_month[usize::from(month - 1)]
            + u64::from(leap && month > 2)
            + u64::from(day - 1);
        Ok(
            (days * 86_400 + u64::from(hour) * 3600 + u64::from(minute) * 60 + u64::from(second))
                * 10_000,
        )
    }

    pub fn with_year_offset(self, offset: i64) -> Result<Self> {
        let mut parts = self.0;
        let year = i64::from(parts[0])
            .checked_add(offset)
            .filter(|year| (1..=9999).contains(year))
            .context("logical date is outside the database calendar")?;
        parts[0] = year as u16;
        Self::new(parts)
    }

    pub fn bcd(self) -> [u8; 7] {
        let [year, month, day, hour, minute, second] = self.0;
        [year / 100, year % 100, month, day, hour, minute, second]
            .map(|value| (((value / 10) << 4) | (value % 10)) as u8)
    }
}

/// The first File row in an initially empty native Node relation has both
/// version components set to one. Never use it for a pre-existing relation.
pub const FIRST_FILE_ROW_VERSION: [u8; 16] = [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];

/// The singleton RecordKey shared by all storage adapters.
pub const CONSTANT_RECORD_KEY_BYTES: &[u8] = b"1";

/// Platform value storage containing the undefined value. The same payload
/// is used by structural migrations and configuration-generated rows.
pub const UNDEFINED_VALUE_STORAGE_BYTES: &[u8] = &[
    0x01, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xEF, 0xBB, 0xBF, 0x7B, 0x22, 0x55,
    0x22, 0x7D,
];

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
            (Self::ZeroDecimal, SqlType::Numeric(precision, scale)) => {
                *precision > 0 && scale <= precision
            }
            (Self::Binary16(_), SqlType::Binary(16)) => true,
            (Self::GeneratedBinary16(bytes), SqlType::Binary(16)) => *bytes != [0; 16],
            (Self::ZeroReferenceType, SqlType::Binary(4)) => true,
            (Self::Boolean(_), SqlType::Boolean) => true,
            (Self::EmptyString, SqlType::NVarChar(1..) | SqlType::NVarCharMax) => true,
            (Self::Text(text), SqlType::NVarChar(width)) => {
                !text.contains('\0') && text.encode_utf16().count() <= *width as usize
            }
            (Self::Text(text), SqlType::NVarCharMax) => !text.contains('\0'),
            (Self::EmptyFixedString, SqlType::NChar(1..)) => true,
            (Self::Blob(_), SqlType::VarBinaryMax) => true,
            (Self::UndefinedValueStorage, SqlType::VarBinaryMax) => true,
            (Self::DateTime(value) | Self::LogicalDateTime(value), SqlType::DateTime2) => {
                value.is_valid()
            }
            (Self::EmptyDateTime, SqlType::DateTime2) => true,
            (Self::UndefinedType, SqlType::Binary(1)) => true,
            (Self::ConstantRecordKey, SqlType::Binary(1)) => true,
            (Self::InitialRowVersion, SqlType::Timestamp) => true,
            _ => false,
        }
    }
}

/// A complete set of rows for one initial relation, in descriptor
/// order. Existing core relations have a separate admission and executor
/// contract. The complete typed definition prevents a changed column, key or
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
                    && (!column.nullable || is_websocket_user_name(definition, column))
                    && matches!(
                        column.sql_type,
                        SqlType::Reference
                            | SqlType::Numeric(1.., _)
                            | SqlType::Binary(1 | 4)
                            | SqlType::Binary(16)
                            | SqlType::Boolean
                            | SqlType::NVarChar(1..)
                            | SqlType::NVarCharMax
                            | SqlType::NChar(1..)
                            | SqlType::VarBinaryMax
                            | SqlType::DateTime2
                            | SqlType::Timestamp
                    ),
                "{}: unmeasured initial record column {}",
                self.table(),
                column.name
            );
        }
        // The measured server-generated rowversion contract is a single
        // current-node row, never an arbitrary multi-row version assignment.
        let versions = self
            .columns()
            .iter()
            .filter(|column| column.sql_type == SqlType::Timestamp)
            .count();
        ensure!(
            versions == 0 || (versions == 1 && self.rows.len() == 1),
            "{}: unmeasured initial rowversion cardinality",
            self.table()
        );
        for row in &self.rows {
            ensure!(
                row.len() == self.columns().len(),
                "{}: incomplete initial record",
                self.table()
            );
            for (value, column) in row.iter().zip(&definition.columns) {
                ensure!(
                    value.fits(&column.sql_type)
                        && (!column.nullable || matches!(value, InitialValue::EmptyString)),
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

/// Exact native schema entry and initial records for a generated relation.
/// No backend invents a data row.
pub struct InitialRelation {
    pub schema_entry: crate::brace::Brace,
    pub records: InitialTableRows,
}

pub fn enumeration(number: u64, values: &[[u8; 16]]) -> Result<InitialRelation> {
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
    Ok(InitialRelation {
        schema_entry,
        records: InitialTableRows::new(definition, rows)?,
    })
}

/// The current-node record for an ExchangePlan, bound to its descriptor's
/// ThisNode identity and a newly generated instance identity. A caller owns
/// the one publication clock; execution must not regenerate these values.
pub fn exchange_node(
    number: u64,
    code_length: u32,
    description_length: u32,
    record_id: &[u8; 16],
    predefined_id: &[u8; 16],
    clock: InitialDateTime,
) -> Result<InitialRelation> {
    let schema_entry = crate::schema::node_main_entry(number, code_length, description_length)?;
    let records = exchange_node_records(
        &schema_entry,
        &schema_entry,
        record_id,
        predefined_id,
        clock,
    )?;
    Ok(InitialRelation {
        schema_entry,
        records,
    })
}

/// Generate the current row of a complete Node schema. Extra measured
/// attribute fields receive native empty defaults; the owner table's
/// tabular sections remain empty, never seeded with a phantom row.
pub fn exchange_node_records(
    base_entry: &crate::brace::Brace,
    schema_entry: &crate::brace::Brace,
    record_id: &[u8; 16],
    predefined_id: &[u8; 16],
    clock: InitialDateTime,
) -> Result<InitialTableRows> {
    use crate::schema::{TableView, physical_tables};
    ensure!(
        *record_id != [0; 16] && *predefined_id != [0; 16] && record_id != predefined_id,
        "invalid exchange node identities"
    );
    let base_tables = physical_tables(&TableView::new(base_entry)?)?;
    let [base_definition] = base_tables.as_slice() else {
        anyhow::bail!("exchange node base is not a single relation");
    };
    let tables = physical_tables(&TableView::new(schema_entry)?)?;
    let definition = tables
        .first()
        .context("exchange node schema has no main relation")?;
    ensure!(
        base_definition.name == definition.name
            && definition.columns.starts_with(&base_definition.columns),
        "exchange node schema changed the measured standard fields"
    );
    let mut values =
        vec![
            InitialValue::reference(record_id),
            InitialValue::InitialRowVersion,
            InitialValue::Boolean(false),
            if base_definition.columns.iter().any(|column| {
                column.name == "_Code" && matches!(column.sql_type, SqlType::NChar(_))
            }) {
                InitialValue::EmptyFixedString
            } else {
                InitialValue::EmptyString
            },
            InitialValue::EmptyString,
            InitialValue::UnsignedDecimal(0),
            InitialValue::UnsignedDecimal(0),
            InitialValue::Binary16(reference_storage_bytes(predefined_id)),
            InitialValue::DateTime(clock),
        ];
    ensure!(
        values.len() == base_definition.columns.len(),
        "exchange node standard field count differs"
    );
    for column in &definition.columns[base_definition.columns.len()..] {
        values.push(default_attribute_value(column)?);
    }
    InitialTableRows::new(definition, vec![values])
}

/// The measured empty components of a lowered ordinary metadata attribute.
/// Reference, scalar and composite fields have identical initial defaults in
/// Node rows and the native Constant singleton relation.
fn default_attribute_value(column: &Column) -> Result<InitialValue> {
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

/// Native singleton constant table and exactly one typed default record.
pub fn constant(
    number: u64,
    field_number: u64,
    types: Vec<crate::schema::TypeEntry>,
) -> Result<InitialRelation> {
    use crate::schema::{TableView, physical_tables};
    let schema_entry = crate::schema::constant_main_entry(number, field_number, types)?;
    let tables = physical_tables(&TableView::new(&schema_entry)?)?;
    let [definition] = tables.as_slice() else {
        anyhow::bail!("constant schema must lower to one singleton relation");
    };
    let (key, columns) = definition
        .columns
        .split_last()
        .context("constant has no record key")?;
    ensure!(
        key.name == format!("_{}", crate::service_cache::CONSTANT_RECORD_KEY_FIELD)
            && key.sql_type == SqlType::Binary(1)
            && !columns.is_empty(),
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

    #[test]
    fn measured_current_node_values_validate_against_exact_storage_roles() {
        let mut table = relation("_Node53");
        for (name, ty) in [
            ("_Version", SqlType::Timestamp),
            ("_Marked", SqlType::Boolean),
            ("_Code", SqlType::NVarChar(9)),
            ("_PredefinedID", SqlType::Binary(16)),
            ("_LastUpdate", SqlType::DateTime2),
        ] {
            table.columns.push(Column {
                name: name.into(),
                sql_type: ty,
                nullable: false,
                identity: false,
            });
        }
        let mut seed = row(1, 0);
        seed.extend([
            InitialValue::InitialRowVersion,
            InitialValue::Boolean(false),
            InitialValue::EmptyString,
            InitialValue::Binary16([1; 16]),
            InitialValue::DateTime(InitialDateTime::new([2026, 12, 2, 12, 30, 0]).unwrap()),
        ]);
        assert!(InitialTableRows::new(&table, vec![seed.clone()]).is_ok());
        let mut second = seed.clone();
        second[0] = InitialValue::Reference([2; 16]);
        assert!(InitialTableRows::new(&table, vec![seed.clone(), second]).is_err());
        let mut invalid = seed.clone();
        invalid[5] = InitialValue::Reference([3; 16]);
        assert!(InitialTableRows::new(&table, vec![invalid]).is_err());
        let mut invalid = seed;
        invalid[6] = InitialValue::DateTime(InitialDateTime([2026, 2, 29, 0, 0, 0]));
        assert!(InitialTableRows::new(&table, vec![invalid]).is_err());
    }

    #[test]
    fn measured_clock_forms_preserve_backend_calendar_and_refuse_bad_dates() {
        let date = InitialDateTime::new([2026, 12, 2, 12, 30, 0]).unwrap();
        assert_eq!(date.bcd(), [0x20, 0x26, 0x12, 0x02, 0x12, 0x30, 0x00]);
        assert_eq!(InitialDateTime::from_bcd(date.bcd()).unwrap(), date);
        assert_eq!(
            InitialDateTime::from_sql_clock("2026-12-02T12:30:00.000000 AD").unwrap(),
            date
        );
        assert_eq!(
            InitialDateTime::from_sql_clock("4026-12-02T12:30:00")
                .unwrap()
                .sql_text(),
            "4026-12-02T12:30:00"
        );
        assert!(InitialDateTime::from_sql_clock("2026-02-29T12:30:00").is_err());
        assert!(InitialDateTime::from_sql_clock("2026-02-28T12:30:00.000001 AD").is_err());
        assert!(InitialDateTime::from_bcd([0x20, 0x2a, 0x12, 0x02, 0x12, 0x30, 0x00]).is_err());
    }

    #[test]
    fn native_local_marker_calendar_matches_the_measured_bytes() {
        let time = InitialDateTime::new([2026, 12, 3, 11, 43, 15]).unwrap();
        assert_eq!(time.native_local_ticks().unwrap(), 639318949950000);
        assert_eq!(
            time.native_local_ticks().unwrap().to_le_bytes(),
            [0x30, 0xf2, 0xe8, 0x0a, 0x75, 0x45, 0x02, 0x00]
        );
        assert_eq!(
            InitialDateTime::new([1, 1, 1, 0, 0, 0])
                .unwrap()
                .native_local_ticks()
                .unwrap(),
            0
        );
        assert_eq!(
            InitialDateTime::new([2000, 3, 1, 0, 0, 0])
                .unwrap()
                .native_local_ticks()
                .unwrap()
                - InitialDateTime::new([2000, 2, 28, 0, 0, 0])
                    .unwrap()
                    .native_local_ticks()
                    .unwrap(),
            2 * 86400 * 10000
        );
        assert_eq!(
            InitialDateTime::new([1900, 3, 1, 0, 0, 0])
                .unwrap()
                .native_local_ticks()
                .unwrap()
                - InitialDateTime::new([1900, 2, 28, 0, 0, 0])
                    .unwrap()
                    .native_local_ticks()
                    .unwrap(),
            86400 * 10000
        );
    }

    #[test]
    fn exchange_current_node_native_shape_and_values() {
        let time = InitialDateTime::new([2026, 12, 2, 10, 30, 0]).unwrap();
        let value = exchange_node(53, 9, 25, &[1; 16], &[2; 16], time).unwrap();
        let actual = crate::brace::serialize(&value.schema_entry);
        let compact = actual.replace("\r\n", "");
        assert_eq!(
            compact,
            concat!(
                "{\"Node53\",\"N\",53,\"\",{9,",
                "{\"ID\",0,{1,{\"R\",0,0,\"Node53\",2}},\"\",0},",
                "{\"Version\",0,{1,{\"V\",0,0,\"\",0}},\"\",0},",
                "{\"Marked\",0,{1,{\"L\",0,0,\"\",0}},\"\",0},",
                "{\"Code\",0,{1,{\"S\",2147483657,0,\"\",0}},\"\",0},",
                "{\"Description\",0,{1,{\"S\",2147483673,0,\"\",0}},\"\",0},",
                "{\"SentNo\",0,{1,{\"N\",10,0,\"\",0}},\"\",0},",
                "{\"ReceivedNo\",0,{1,{\"N\",10,0,\"\",0}},\"\",0},",
                "{\"PredefinedID\",0,{1,{\"B\",16,0,\"\",0}},\"\",0},",
                "{\"LastUpdate\",0,{1,{\"T\",0,0,\"\",0}},\"\",0}},",
                "{0},{3,{\"PredefinedID\",0,{1,\"PredefinedID\"},0,0,0,{0},0,0},",
                "{\"Code\",1,{2,\"Code\",\"ID\"},0,0,0,{0},0,0},",
                "{\"Descr\",1,{2,\"Description\",\"ID\"},0,0,0,{0},0,0}},1,\"R\",{0},{0},\"\",0,0}"
            )
        );
        assert_eq!(value.records.table(), "_Node53");
        assert_eq!(
            value.records.rows()[0],
            [
                InitialValue::Reference([1; 16]),
                InitialValue::InitialRowVersion,
                InitialValue::Boolean(false),
                InitialValue::EmptyString,
                InitialValue::EmptyString,
                InitialValue::UnsignedDecimal(0),
                InitialValue::UnsignedDecimal(0),
                InitialValue::Binary16([2; 16]),
                InitialValue::DateTime(time)
            ]
        );
        assert!(exchange_node(53, 9, 25, &[0; 16], &[2; 16], time).is_err());
        assert!(exchange_node(53, 9, 25, &[1; 16], &[1; 16], time).is_err());
    }
}
