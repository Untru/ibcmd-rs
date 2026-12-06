//! Physical records and table mutations, independent of configuration semantics.

use std::collections::BTreeSet;

use crate::{
    Cell::*,
    Collation, Error, Field, FieldKind, IndexDefinition, Result, Table, TableDefinition, Timestamp,
    blob,
    error::corrupt,
    index,
    object::Object,
    pager::Pager,
    record::{decode_var_string, encode_var_string},
};

/// A native scalar value. Numbers are decimal text, without exponent notation.
/// Readers return canonical numbers and remove fixed-string padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Null,
    Binary(Vec<u8>),
    Bool(bool),
    Number(std::string::String),
    String(std::string::String),
    DateTime(Timestamp),
    RowVersion([u8; 16]),
}

pub type Row = Vec<Cell>;

/// Version of a record inserted into a newly defined File records object.
/// Both native eight-byte portions contain the first content generation and
/// zero-based live-record traversal ordinal (measured File 8.3.27 rebuilds).
/// The caller must enumerate physical live records, independently of indexes.
pub fn regenerated_row_version(ordinal: usize) -> Result<[u8; 16]> {
    let ordinal = u32::try_from(ordinal)
        .map_err(|_| refused("File record-version ordinal exceeds the native u32 wire field"))?;
    let mut version = [0; 16];
    for half in version.chunks_exact_mut(8) {
        let (generation, sequence) = half.split_at_mut(4);
        generation.copy_from_slice(&Object::first_written_counter().to_le_bytes());
        sequence.copy_from_slice(&ordinal.to_le_bytes());
    }
    Ok(version)
}

fn refused(message: impl Into<std::string::String>) -> Error {
    Error::Refused(message.into())
}

pub(crate) fn validate(definition: &TableDefinition) -> Result<()> {
    if definition.name.is_empty() || definition.name.contains('\0') || definition.fields.is_empty()
    {
        return Err(refused("table name and fields must be nonempty"));
    }
    let mut names = BTreeSet::new();
    for field in &definition.fields {
        if field.name.is_empty()
            || field.name.contains('\0')
            || !names.insert(field.name.to_uppercase())
        {
            return Err(refused(format!(
                "{}: invalid or duplicate field {}",
                definition.name, field.name
            )));
        }
        match field.kind {
            FieldKind::Numeric if field.length == 0 || field.precision > field.length => {
                return Err(refused(format!(
                    "{}: invalid decimal width/precision",
                    field.name
                )));
            }
            FieldKind::Binary | FieldKind::FixedString | FieldKind::VarString
                if field.length == 0 =>
            {
                return Err(refused(format!("{}: zero field width", field.name)));
            }
            FieldKind::VarString if field.length > u16::MAX as u32 => {
                return Err(refused(format!(
                    "{}: native string count exceeds u16",
                    field.name
                )));
            }
            _ => {}
        }
        if field.kind != FieldKind::Numeric && field.precision != 0 {
            return Err(refused(format!(
                "{}: precision on a nonnumeric field",
                field.name
            )));
        }
    }
    let mut index_names = BTreeSet::new();
    for index in &definition.indexes {
        if index.name.is_empty()
            || index.name.contains('\0')
            || !index_names.insert(index.name.to_uppercase())
            || index.fields.is_empty()
        {
            return Err(refused("invalid or duplicate index definition"));
        }
        for column in &index.fields {
            let field = definition
                .fields
                .iter()
                .find(|f| f.name == column.name)
                .ok_or_else(|| {
                    refused(format!(
                        "{}: unknown index field {}",
                        index.name, column.name
                    ))
                })?;
            validate_index_length(field, column)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_table(table: &Table) -> Result<()> {
    validate(&TableDefinition {
        name: table.name.clone(),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    })
}

fn validate_index_length(field: &Field, component: &crate::IndexField) -> Result<()> {
    let supported = match field.kind {
        FieldKind::FixedString | FieldKind::VarString => component.length <= field.length,
        FieldKind::Binary => component.length == 0 || component.length == field.length,
        _ => component.length == 0,
    };
    if !supported {
        return Err(refused(format!(
            "{}: unsupported index component length {}",
            field.name, component.length
        )));
    }
    Ok(())
}

/// RV columns precede the schema's remaining columns in physical records.
fn layout(table: &Table) -> Vec<(usize, usize)> {
    let mut result = vec![(0, 0); table.fields.len()];
    let mut offset = 1;
    for versions in [true, false] {
        for (i, field) in table.fields.iter().enumerate() {
            if (field.kind == FieldKind::RowVersion) == versions {
                result[i] = (offset, field.size());
                offset += field.size();
            }
        }
    }
    result
}

fn decimal_bytes(value: &str, field: &Field) -> Result<Vec<u8>> {
    let (negative, value) = value
        .strip_prefix('-')
        .map_or((false, value), |n| (true, n));
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > field.precision as usize
    {
        return Err(refused(format!("{}: invalid decimal value", field.name)));
    }
    let whole = whole.trim_start_matches('0');
    if whole.len() > (field.length - field.precision) as usize {
        return Err(refused(format!("{}: decimal does not fit", field.name)));
    }
    let mut digits = std::string::String::with_capacity(field.length as usize);
    digits.extend(std::iter::repeat_n(
        '0',
        (field.length - field.precision) as usize - whole.len(),
    ));
    digits.push_str(whole);
    digits.push_str(fraction);
    digits.extend(std::iter::repeat_n(
        '0',
        field.precision as usize - fraction.len(),
    ));
    let negative = negative && digits.bytes().any(|b| b != b'0');
    let mut nibbles = vec![u8::from(!negative)];
    nibbles.extend(digits.bytes().map(|b| b - b'0'));
    if nibbles.len() % 2 == 1 {
        nibbles.push(0);
    }
    Ok(nibbles.chunks_exact(2).map(|n| n[0] * 16 + n[1]).collect())
}

fn decimal_text(data: &[u8], field: &Field) -> Result<std::string::String> {
    let sign = data[0] >> 4;
    if sign > 1 {
        return Err(corrupt(format!("{}: invalid decimal sign", field.name)));
    }
    if field.length.is_multiple_of(2) && data.last().is_some_and(|b| b & 15 != 0) {
        return Err(corrupt(format!("{}: invalid decimal padding", field.name)));
    }
    let mut digits = std::string::String::new();
    for n in 1..=field.length as usize {
        let byte = data[n / 2];
        let digit = if n % 2 == 0 { byte >> 4 } else { byte & 15 };
        if digit > 9 {
            return Err(corrupt(format!("{}: invalid decimal digit", field.name)));
        }
        digits.push(char::from(b'0' + digit));
    }
    let split = (field.length - field.precision) as usize;
    let whole = digits[..split].trim_start_matches('0');
    let fraction = digits[split..].trim_end_matches('0');
    let mut text = if whole.is_empty() {
        "0".to_owned()
    } else {
        whole.to_owned()
    };
    if !fraction.is_empty() {
        text.push('.');
        text.push_str(fraction);
    }
    if sign == 0 && text != "0" {
        text.insert(0, '-');
    }
    Ok(text)
}

fn utf16(data: &[u8]) -> Result<std::string::String> {
    if !data.len().is_multiple_of(2) {
        return Err(corrupt("odd UTF-16 byte count"));
    }
    let units: Vec<_> = data
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    std::string::String::from_utf16(&units).map_err(|_| corrupt("invalid UTF-16 field"))
}

fn valid_timestamp(bytes: &[u8; 7]) -> bool {
    if bytes == &[0; 7] {
        return true;
    }
    if bytes.iter().any(|b| b >> 4 > 9 || b & 15 > 9) {
        return false;
    }
    let values = bytes.map(|b| u32::from(b >> 4) * 10 + u32::from(b & 15));
    let year = values[0] * 100 + values[1];
    let month = values[2];
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    year > 0
        && (1..=days).contains(&values[3])
        && values[4] < 24
        && values[5] < 60
        && values[6] < 60
}

fn decode(field: &Field, bytes: &[u8], blobs: &[u8], pager: &mut Pager<'_>) -> Result<Cell> {
    let bytes = if field.nullable {
        match bytes[0] {
            0 => return Ok(Null),
            1 => &bytes[1..],
            _ => return Err(corrupt(format!("{}: invalid null flag", field.name))),
        }
    } else {
        bytes
    };
    Ok(match field.kind {
        FieldKind::Binary => Binary(bytes.to_vec()),
        FieldKind::Bool => match bytes[0] {
            0 => Bool(false),
            1 => Bool(true),
            _ => return Err(corrupt("invalid boolean byte")),
        },
        FieldKind::Numeric => Number(decimal_text(bytes, field)?),
        FieldKind::FixedString => String(utf16(bytes)?.trim_end_matches(' ').to_owned()),
        FieldKind::VarString => String(decode_var_string(bytes, field.length as usize)?),
        FieldKind::RowVersion => RowVersion(
            bytes
                .try_into()
                .map_err(|_| corrupt("invalid row-version width"))?,
        ),
        FieldKind::DateTime => {
            let value: [u8; 7] = bytes
                .try_into()
                .map_err(|_| corrupt("invalid timestamp width"))?;
            if !valid_timestamp(&value) {
                return Err(corrupt("invalid packed timestamp"));
            }
            DateTime(Timestamp(value))
        }
        FieldKind::Image | FieldKind::Text => {
            let start = u32::from_le_bytes(bytes[..4].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[4..].try_into().unwrap());
            let bytes = blob::read_chain_checked(blobs, start, Some(u64::from(size)), &|| {
                pager.check_read()
            })?;
            if field.kind == FieldKind::Image {
                Binary(bytes)
            } else {
                String(utf16(&bytes)?)
            }
        }
    })
}

pub(crate) fn read(pager: &mut Pager<'_>, table: &Table) -> Result<Vec<Row>> {
    Ok(read_numbered(pager, table)?
        .into_iter()
        .map(|(_, row)| row)
        .collect())
}

/// Counts records without materializing any blob values or decoded cells.
pub(crate) fn count(pager: &mut Pager<'_>, table: &Table) -> Result<usize> {
    let object = Object::open(pager, table.records_page)?;
    let size = table.record_size();
    if !object.len.is_multiple_of(size as u64) {
        return Err(corrupt("record object ends inside a record"));
    }
    let mut count = 0;
    let mut flag = [0];
    for offset in (size as u64..object.len).step_by(size) {
        object.read_at(pager, offset, &mut flag)?;
        match flag[0] {
            0 => {
                pager.materialize_record(0)?;
                count += 1;
            }
            1 => {}
            _ => return Err(corrupt("invalid record free flag")),
        }
    }
    Ok(count)
}

fn read_numbered(pager: &mut Pager<'_>, table: &Table) -> Result<Vec<(u32, Row)>> {
    validate_table(table)?;
    if table.records_page == 0 {
        return Err(corrupt("table has no record object"));
    }
    let object = Object::open(pager, table.records_page)?;
    let data = object.read_all(pager)?;
    let size = table.record_size();
    if !data.len().is_multiple_of(size) {
        return Err(corrupt(format!(
            "{}: incomplete physical record",
            table.name
        )));
    }
    if data.is_empty() {
        return Ok(Vec::new());
    }
    if data[0] != 1 {
        return Err(corrupt("invalid record-zero free flag"));
    }
    let blobs = if table.blob_page != 0 {
        Object::open(pager, table.blob_page)?.read_all(pager)?
    } else {
        Vec::new()
    };
    let offsets = layout(table);
    let mut rows = Vec::new();
    for (number, record) in data.chunks_exact(size).enumerate().skip(1) {
        pager.check_read()?;
        match record[0] {
            1 => continue,
            0 => {}
            _ => return Err(corrupt("invalid record free flag")),
        }
        let binary_bytes = table
            .fields
            .iter()
            .zip(&offsets)
            .filter(|(field, _)| matches!(field.kind, FieldKind::Image | FieldKind::Text))
            .try_fold(0u64, |sum, (field, &(at, _))| {
                if field.nullable && record[at] == 0 {
                    return Ok(sum);
                }
                let at = at + usize::from(field.nullable);
                sum.checked_add(u64::from(u32::from_le_bytes(
                    record[at + 4..at + 8].try_into().unwrap(),
                )))
                .ok_or_else(|| corrupt("binary length overflow"))
            })?;
        pager.materialize_record(binary_bytes)?;
        let row = table
            .fields
            .iter()
            .zip(&offsets)
            .map(|(field, &(at, n))| decode(field, &record[at..at + n], &blobs, pager))
            .collect::<Result<_>>()?;
        rows.push((
            u32::try_from(number).map_err(|_| corrupt("record number exceeds native width"))?,
            row,
        ));
    }
    Ok(rows)
}

fn encode(
    field: &Field,
    cell: &Cell,
    target: &mut [u8],
    values: &mut Vec<Vec<u8>>,
    refs: &mut Vec<usize>,
) -> Result<()> {
    target.fill(0);
    let target = if field.nullable {
        if cell == &Null {
            return Ok(());
        }
        target[0] = 1;
        &mut target[1..]
    } else if cell == &Null {
        return Err(refused(format!(
            "{}: NULL in nonnullable field",
            field.name
        )));
    } else {
        target
    };
    match (field.kind, cell) {
        (FieldKind::Binary, Binary(value)) if value.len() == target.len() => {
            target.copy_from_slice(value)
        }
        (FieldKind::Bool, Bool(value)) => target[0] = u8::from(*value),
        (FieldKind::Numeric, Number(value)) => {
            target.copy_from_slice(&decimal_bytes(value, field)?)
        }
        (FieldKind::FixedString, String(value)) => {
            let units: Vec<_> = value.encode_utf16().collect();
            if units.len() > field.length as usize {
                return Err(refused(format!("{}: string does not fit", field.name)));
            }
            for (i, unit) in units
                .into_iter()
                .chain(std::iter::repeat(0x20))
                .take(field.length as usize)
                .enumerate()
            {
                target[i * 2..i * 2 + 2].copy_from_slice(&unit.to_le_bytes());
            }
        }
        (FieldKind::VarString, String(value)) => {
            encode_var_string(value, field.length as usize, target)?
        }
        (FieldKind::RowVersion, RowVersion(value)) => target.copy_from_slice(value),
        (FieldKind::DateTime, DateTime(value)) => {
            if !valid_timestamp(&value.0) {
                return Err(refused(format!("{}: invalid timestamp", field.name)));
            }
            target.copy_from_slice(&value.0)
        }
        (FieldKind::Image, Binary(value)) => {
            refs.push(values.len());
            values.push(value.clone());
        }
        (FieldKind::Text, String(value)) => {
            refs.push(values.len());
            values.push(value.encode_utf16().flat_map(u16::to_le_bytes).collect());
        }
        _ => {
            return Err(refused(format!(
                "{}: value does not match field {:?} and width {}",
                field.name, field.kind, field.length
            )));
        }
    }
    Ok(())
}

fn canonical(rows: &[Row], table: &Table) -> Result<Vec<Row>> {
    rows.iter()
        .map(|row| {
            if row.len() != table.fields.len() {
                return Err(refused(format!(
                    "{}: record width differs from fields",
                    table.name
                )));
            }
            row.iter()
                .zip(&table.fields)
                .map(|(cell, field)| {
                    Ok(match cell {
                        Number(value) if field.kind == FieldKind::Numeric => {
                            Number(decimal_text(&decimal_bytes(value, field)?, field)?)
                        }
                        String(value) if field.kind == FieldKind::FixedString => {
                            String(value.trim_end_matches(' ').to_owned())
                        }
                        other => other.clone(),
                    })
                })
                .collect()
        })
        .collect()
}

fn key(table: &Table, index: &IndexDefinition, row: &Row, collation: Collation) -> Result<Vec<u8>> {
    let mut key = Vec::new();
    let mut capacity = 0usize;
    for component in &index.fields {
        let at = table
            .fields
            .iter()
            .position(|field| field.name == component.name)
            .ok_or_else(|| corrupt("unknown index field"))?;
        let field = &table.fields[at];
        let cell = row
            .get(at)
            .ok_or_else(|| refused("index record has too few fields"))?;
        if field.nullable {
            // The two exact runtime profiles independently establish the
            // nullable numeric registration component, the collated variable
            // text component (including NULL), and non-null boolean values.
            // A NULL boolean or another layout still needs its own evidence.
            let numeric =
                field.kind == FieldKind::Numeric && field.length == 10 && field.precision == 0;
            let variable_text = field.kind == FieldKind::VarString && field.case_insensitive;
            let boolean = field.kind == FieldKind::Bool && cell != &Null;
            if !(numeric || variable_text || boolean) {
                return Err(refused(format!(
                    "{}: nullable index encoding needs native evidence",
                    index.name
                )));
            }
            capacity += 1;
            if cell == &Null {
                key.push(0);
                if numeric {
                    // A full signed numeric zero payload follows the marker.
                    let payload_width = field.size() - 1;
                    key.push(1);
                    key.resize(key.len() + payload_width - 1, 0);
                    capacity += payload_width;
                } else {
                    // NULL text is followed by an empty collated key, not
                    // per-component zero-padding. Later key components retain
                    // their original placement and only the full key pads.
                    let length = if component.length == 0 {
                        field.length
                    } else {
                        component.length.min(field.length)
                    };
                    index::append_text_key(collation, "", &mut key)?;
                    capacity += length as usize * 3 + 2;
                }
                continue;
            }
            key.push(1);
        }
        match (field.kind, cell) {
            (FieldKind::Binary, Binary(bytes)) => {
                capacity += bytes.len();
                key.extend_from_slice(bytes);
            }
            (FieldKind::Bool, Bool(value)) => {
                capacity += 1;
                key.push(u8::from(*value));
            }
            (FieldKind::DateTime, DateTime(value)) => {
                capacity += 7;
                key.extend_from_slice(&value.0);
            }
            (FieldKind::Numeric, Number(value)) => {
                let mut bytes = decimal_bytes(value, field)?;
                if bytes[0] >> 4 == 0 {
                    // A signed magnitude record becomes a ten's-complement sort value.
                    let mut carry = 1;
                    for n in (1..=field.length as usize).rev() {
                        let digit = if n % 2 == 0 {
                            bytes[n / 2] >> 4
                        } else {
                            bytes[n / 2] & 15
                        };
                        let value = 9 - digit + carry;
                        carry = u8::from(value >= 10);
                        if n % 2 == 0 {
                            bytes[n / 2] = (bytes[n / 2] & 15) | ((value % 10) << 4);
                        } else {
                            bytes[n / 2] = (bytes[n / 2] & 0xf0) | (value % 10);
                        }
                    }
                }
                capacity += bytes.len();
                key.extend(bytes);
            }
            (FieldKind::FixedString | FieldKind::VarString, String(value))
                if field.case_insensitive =>
            {
                let length = if component.length == 0 {
                    field.length
                } else {
                    component.length.min(field.length)
                };
                let text: std::string::String = value.chars().take(length as usize).collect();
                index::append_text_key(collation, &text, &mut key)?;
                capacity += length as usize * 3 + 2;
            }
            _ => {
                return Err(refused(format!(
                    "{}: unsupported index field {}",
                    index.name, field.name
                )));
            }
        }
    }
    if key.len() > capacity {
        return Err(refused("encoded index key exceeds declared width"));
    }
    key.resize(capacity, 0);
    Ok(key)
}

fn trees(
    table: &Table,
    rows: impl IntoIterator<Item = (u32, Row)>,
    collation: Collation,
) -> Result<Vec<index::Tree>> {
    let rows: Vec<_> = rows.into_iter().collect();
    table
        .indexes
        .iter()
        .map(|definition| {
            let mut entries = Vec::new();
            let mut key_len = None;
            for (record, row) in &rows {
                let key = key(table, definition, row, collation)?;
                key_len = Some(key.len());
                entries.push((*record, key));
            }
            let key_len = if let Some(len) = key_len {
                len
            } else {
                index_width(table, definition)?
            };
            Ok(index::Tree {
                key_len,
                unique: definition.unique,
                entries,
            })
        })
        .collect()
}

fn index_width(table: &Table, index: &IndexDefinition) -> Result<usize> {
    index.fields.iter().try_fold(0usize, |total, component| {
        let field = table
            .fields
            .iter()
            .find(|field| field.name == component.name)
            .ok_or_else(|| corrupt("unknown index field"))?;
        validate_index_length(field, component)?;
        let size = match field.kind {
            FieldKind::Binary | FieldKind::Numeric | FieldKind::Bool | FieldKind::DateTime => {
                field.size() - usize::from(field.nullable)
            }
            FieldKind::FixedString | FieldKind::VarString if field.case_insensitive => {
                let length = if component.length == 0 {
                    field.length
                } else {
                    component.length.min(field.length)
                };
                length as usize * 3 + 2
            }
            _ => {
                return Err(refused(format!(
                    "{}: unsupported index field {}",
                    index.name, field.name
                )));
            }
        };
        total
            .checked_add(size + usize::from(field.nullable))
            .ok_or_else(|| refused("index width overflow"))
    })
}

pub(crate) fn verify(pager: &mut Pager<'_>, table: &Table, collation: Collation) -> Result<usize> {
    if table.indexes.is_empty() {
        if table.index_page != 0 {
            return Err(corrupt("unexpected index object for unindexed table"));
        }
        return Ok(0);
    }
    let rows = read_numbered(pager, table)?;
    let object = Object::open(pager, table.index_page)?.read_all(pager)?;
    let mut count = 0;
    let mut pages = BTreeSet::from([0]);
    for (n, definition) in table.indexes.iter().enumerate() {
        // Validate the description even when no live record produces a key.
        let key_len = index_width(table, definition)?;
        let mut expected = rows
            .iter()
            .map(|(n, row)| Ok((*n, key(table, definition, row, collation)?)))
            .collect::<Result<Vec<_>>>()?;
        expected.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        if definition.unique && expected.windows(2).any(|pair| pair[0].1 == pair[1].1) {
            return Err(corrupt(format!(
                "{}: duplicate unique index key in {}",
                table.name, definition.name
            )));
        }
        let entries = index::read_index_checked(
            &object,
            pager.page_size(),
            n,
            Some(index::IndexExpectation {
                key_len,
                pages: &mut pages,
            }),
            &mut |_| pager.check_read(),
        )?;
        if entries != expected {
            return Err(corrupt(format!(
                "{}: index {} differs from live records",
                table.name, table.indexes[n].name
            )));
        }
        count += entries.len();
    }
    Ok(count)
}

pub(crate) fn replace(
    pager: &mut Pager<'_>,
    table: &Table,
    rows: &[Row],
    collation: Collation,
) -> Result<BTreeSet<u32>> {
    let rows = canonical(rows, table)?;
    let size = table.record_size();
    let offsets = layout(table);
    let mut records = Object::open(pager, table.records_page)?;
    let unwritten = records.len == 0 && rows.is_empty();
    let count = if unwritten {
        0
    } else {
        (rows.len() + 1).max(
            usize::try_from(records.len)
                .map_err(|_| refused("record object exceeds address space"))?
                / size,
        )
    };
    u32::try_from(count).map_err(|_| refused("record count exceeds native width"))?;
    let mut content = vec![
        0;
        count
            .checked_mul(size)
            .ok_or_else(|| refused("record object size overflow"))?
    ];
    let mut values = Vec::new();
    let mut pointers = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        for (i, (cell, field)) in row.iter().zip(&table.fields).enumerate() {
            let (offset, width) = offsets[i];
            let at = (n + 1) * size + offset;
            let mut refs = Vec::new();
            encode(
                field,
                cell,
                &mut content[at..at + width],
                &mut values,
                &mut refs,
            )?;
            if let Some(value) = refs.first() {
                pointers.push((at + usize::from(field.nullable), *value));
            }
        }
    }
    let first = if rows.len() + 1 < count {
        rows.len() as u32 + 1
    } else {
        0
    };
    if !unwritten {
        content[0] = 1;
        content[1..5].copy_from_slice(&first.to_le_bytes());
    }
    for n in rows.len() + 1..count {
        let at = n * size;
        content[at] = 1;
        let next = if n + 1 < count { n as u32 + 1 } else { 0 };
        content[at + 1..at + 5].copy_from_slice(&next.to_le_bytes());
    }
    let mut blobs = if table.blob_page != 0 {
        Some(Object::open(pager, table.blob_page)?)
    } else {
        None
    };
    if blobs.is_none() && !values.is_empty() {
        return Err(corrupt("blob fields without blob object"));
    }
    let mut blob_content = None;
    if let Some(blobs) = &blobs {
        let refs: Vec<_> = values.iter().map(Vec::as_slice).collect();
        let (data, locations) = blob::build(&refs, blobs.len as usize / blob::BLOCK)?;
        for (at, value) in pointers {
            content[at..at + 4].copy_from_slice(&locations[value].0.to_le_bytes());
            content[at + 4..at + 8].copy_from_slice(&locations[value].1.to_le_bytes());
        }
        blob_content = Some(data);
    }
    let mut indexes = if table.index_page != 0 {
        Some(Object::open(pager, table.index_page)?)
    } else {
        None
    };
    let index_content = if let Some(index) = &indexes {
        Some(index::build_trees(
            index.len as usize,
            pager.page_size(),
            trees(
                table,
                rows.iter()
                    .cloned()
                    .enumerate()
                    .map(|(n, r)| (n as u32 + 1, r)),
                collation,
            )?,
        )?)
    } else {
        None
    };
    let mut pages = BTreeSet::new();
    if !unwritten {
        records.rewrite(pager, &content)?;
    }
    pages.extend(records.owned_pages());
    if let (Some(object), Some(data)) = (&mut blobs, blob_content) {
        object.rewrite(pager, &data)?;
        pages.extend(object.owned_pages());
    }
    if let (Some(object), Some(data)) = (&mut indexes, index_content) {
        object.rewrite(pager, &data)?;
        pages.extend(object.owned_pages());
    }
    pager.flush_header()?;
    Ok(pages)
}

pub(crate) fn create(pager: &mut Pager<'_>, definition: &TableDefinition) -> Result<Table> {
    validate(definition)?;
    let records = Object::allocate(pager)?;
    let blob = if definition
        .fields
        .iter()
        .any(|f| matches!(f.kind, FieldKind::Image | FieldKind::Text))
    {
        Object::allocate(pager)?.header_page
    } else {
        0
    };
    let index = if definition.indexes.is_empty() {
        0
    } else {
        Object::allocate(pager)?.header_page
    };
    Ok(Table {
        name: definition.name.clone(),
        fields: definition.fields.clone(),
        index_names: definition.indexes.iter().map(|i| i.name.clone()).collect(),
        indexes: definition.indexes.clone(),
        records_page: records.header_page,
        blob_page: blob,
        index_page: index,
    })
}

pub(crate) fn equivalent(actual: &[Row], requested: &[Row], table: &Table) -> Result<bool> {
    Ok(actual == canonical(requested, table)?)
}

pub(crate) fn binary_bytes(rows: &[Row]) -> u64 {
    rows.iter()
        .flatten()
        .map(|cell| match cell {
            Binary(bytes) => bytes.len() as u64,
            String(s) => s.len() as u64,
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IndexField;

    #[test]
    fn nullable_registration_message_index_matches_both_runtime_profiles() {
        let field = |name: &str, kind, length, nullable| Field {
            name: name.into(),
            kind,
            nullable,
            length,
            precision: 0,
            case_insensitive: false,
        };
        let binary = |name, length| field(name, FieldKind::Binary, length, false);
        let definition = IndexDefinition {
            name: "BYNODEMESSAGE".into(),
            unique: true,
            fields: [
                ("NODETYPE", 4),
                ("NODE", 16),
                ("MESSAGE", 0),
                ("OBJECT", 16),
            ]
            .into_iter()
            .map(|(name, length)| IndexField {
                name: name.into(),
                length,
            })
            .collect(),
        };
        let table = Table {
            name: "REGISTRATION".into(),
            fields: vec![
                binary("NODETYPE", 4),
                binary("NODE", 16),
                field("MESSAGE", FieldKind::Numeric, 10, true),
                binary("OBJECT", 16),
            ],
            index_names: vec![definition.name.clone()],
            indexes: vec![definition],
            records_page: 0,
            blob_page: 0,
            index_page: 0,
        };
        let definition = &table.indexes[0];
        // Independent 8.3.27.2214 and 8.5.1.1529 native runtime data
        // registration indexes: the same seven-byte MessageNo component,
        // between NodeRRef and the registered object's sixteen bytes.
        let prefix = vec![0, 0, 0, 53]
            .into_iter()
            .chain([0x42; 16])
            .collect::<Vec<_>>();
        let suffix = [0x71; 16];
        let witness = [
            (Null, [0, 1, 0, 0, 0, 0, 0]),
            (Number("7".into()), [1, 0x10, 0, 0, 0, 0, 0x70]),
        ];
        for (message, component) in witness {
            let row = vec![
                Binary(vec![0, 0, 0, 53]),
                Binary(vec![0x42; 16]),
                message,
                Binary(suffix.to_vec()),
            ];
            let expected = prefix
                .iter()
                .copied()
                .chain(component)
                .chain(suffix)
                .collect::<Vec<_>>();
            assert_eq!(index_width(&table, definition).unwrap(), expected.len());
            assert_eq!(
                key(&table, definition, &row, Collation::Russian).unwrap(),
                expected
            );
        }
    }

    fn indexed_text(length: u32, kind: FieldKind) -> Table {
        let definition = IndexDefinition {
            name: "BYTEXT".into(),
            unique: true,
            fields: vec![
                IndexField {
                    name: "VALUE".into(),
                    length,
                },
                IndexField {
                    name: "ID".into(),
                    length: 16,
                },
            ],
        };
        Table {
            name: "TESTDATA".into(),
            fields: vec![
                Field {
                    name: "VALUE".into(),
                    kind,
                    nullable: false,
                    length,
                    precision: 0,
                    case_insensitive: true,
                },
                Field {
                    name: "ID".into(),
                    kind: FieldKind::Binary,
                    nullable: false,
                    length: 16,
                    precision: 0,
                    case_insensitive: false,
                },
            ],
            index_names: vec![definition.name.clone()],
            indexes: vec![definition],
            records_page: 0,
            blob_page: 0,
            index_page: 0,
        }
    }

    #[test]
    fn empty_indexed_text_preserves_the_next_component() {
        // Native exchange-plan self-node CODE/DESCRIPTION keys contain 01 00,
        // immediately followed by the record identity, then zero padding.
        for kind in [FieldKind::FixedString, FieldKind::VarString] {
            for length in [9, 25] {
                let table = indexed_text(length, kind);
                let row = vec![String("".into()), Binary(vec![0x42; 16])];
                let mut expected = vec![1, 0];
                expected.extend_from_slice(&[0x42; 16]);
                expected.resize(length as usize * 3 + 2 + 16, 0);
                for collation in [Collation::Posix, Collation::Russian] {
                    assert_eq!(
                        key(&table, &table.indexes[0], &row, collation).unwrap(),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn indexed_text_preserves_all_secondary_runs_and_field_capacity() {
        // The same measured secondary compression as CONFIG names, but an
        // ordinary string field is not limited to the FILENAME field width.
        for (length, secondary) in [(65, &[0x45, 0x05][..]), (130, &[0x45, 0x45, 0x06][..])] {
            let table = indexed_text(length, FieldKind::VarString);
            let row = vec![String("A".repeat(length as usize)), Binary(vec![0x42; 16])];
            let mut expected = [0x28, 0x25].repeat(length as usize);
            expected.push(1);
            expected.extend_from_slice(secondary);
            expected.push(0);
            expected.extend_from_slice(&[0x42; 16]);
            expected.resize(length as usize * 3 + 2 + 16, 0);
            assert_eq!(
                key(&table, &table.indexes[0], &row, Collation::Posix).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn nullable_variable_text_preserves_following_components() {
        // Independently observed on both exact File runtime fixture profiles:
        // NULL has a null marker and an empty collated text value. The next
        // component follows that value, not the field's maximum capacity.
        let mut table = indexed_text(128, FieldKind::VarString);
        table.fields[0].nullable = true;
        for (value, prefix) in [(Null, vec![0, 1, 0]), (String("".into()), vec![1, 1, 0])] {
            let row = vec![value, Binary(vec![0x42; 16])];
            let mut expected = prefix;
            expected.extend([0x42; 16]);
            expected.resize(1 + 128 * 3 + 2 + 16, 0);
            assert_eq!(
                key(&table, &table.indexes[0], &row, Collation::Russian).unwrap(),
                expected
            );
            assert_eq!(
                index_width(&table, &table.indexes[0]).unwrap(),
                expected.len()
            );
        }
    }

    #[test]
    fn nullable_boolean_nonnull_key_keeps_its_presence_marker() {
        let mut table = indexed_text(0, FieldKind::Bool);
        table.fields[0].nullable = true;
        table.fields[0].case_insensitive = false;
        for flag in [false, true] {
            let row = vec![Bool(flag), Binary(vec![0x42; 16])];
            let mut expected = vec![1, u8::from(flag)];
            expected.extend([0x42; 16]);
            assert_eq!(
                key(&table, &table.indexes[0], &row, Collation::Russian).unwrap(),
                expected
            );
            assert_eq!(
                index_width(&table, &table.indexes[0]).unwrap(),
                expected.len()
            );
        }
        // No NULL boolean key was produced by either runtime control.
        assert!(
            key(
                &table,
                &table.indexes[0],
                &vec![Null, Binary(vec![0x42; 16])],
                Collation::Russian
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod general_verifier_tests {
    use super::*;
    use crate::{FileDb, IndexField, Mutation, open_for_write, test_scratch::TestScratch};
    use std::{
        fs,
        io::Read,
        sync::atomic::{AtomicU64, Ordering},
    };

    fn fixture() -> TestScratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ibcmd-general-verifier-{}-{sequence}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        let scratch = TestScratch::adopt(path);
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/tiny.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(scratch.join("1Cv8.1CD"), bytes).unwrap();
        scratch
    }

    #[test]
    fn verification_refuses_duplicate_keys_in_a_declared_unique_index() {
        let scratch = fixture();
        let definition = TableDefinition {
            name: "TESTKEYS".into(),
            fields: vec![Field {
                name: "KEY".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 4,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "BYKEY".into(),
                unique: false,
                fields: vec![IndexField {
                    name: "KEY".into(),
                    length: 4,
                }],
            }],
        };
        let rows = vec![vec![Binary(vec![1, 2, 3, 4])]; 2];
        open_for_write(&scratch)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &rows,
            }])
            .unwrap();
        let mut db = FileDb::open(&scratch).unwrap();
        assert_eq!(db.verify_table_indexes(&definition.name).unwrap(), 2);
        // The bytes and tree agree; a corrupt unique declaration cannot be
        // considered verified merely because its key/record pairs match.
        // Alter only the in-memory definition, not the disposable file.
        let mut declared = db.tables[&definition.name].clone();
        declared.indexes[0].unique = true;
        let collation = crate::known_collation(&db.locale).unwrap();
        let error = verify(&mut db.pager, &declared, collation).unwrap_err();
        assert!(error.to_string().contains("duplicate unique index key"));
    }

    fn empty_indexed_table(scratch: &TestScratch) -> TableDefinition {
        let field = |name: &str, length| Field {
            name: name.into(),
            kind: FieldKind::Binary,
            nullable: false,
            length,
            precision: 0,
            case_insensitive: false,
        };
        let index = |name: &str| IndexDefinition {
            name: name.into(),
            unique: false,
            fields: vec![IndexField {
                name: "SHORTKEY".into(),
                length: 4,
            }],
        };
        let definition = TableDefinition {
            name: "TESTEMPTY".into(),
            fields: vec![field("SHORTKEY", 4), field("LONGKEY", 5)],
            indexes: vec![index("BYSHORT"), index("BYSHORT2")],
        };
        open_for_write(scratch)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &[],
            }])
            .unwrap();
        definition
    }

    #[test]
    fn verification_refuses_empty_tree_with_different_declared_width() {
        let scratch = fixture();
        let definition = empty_indexed_table(&scratch);
        let mut db = FileDb::open(&scratch).unwrap();
        assert_eq!(db.verify_table_indexes(&definition.name).unwrap(), 0);
        let mut declared = db.tables[&definition.name].clone();
        declared.indexes[0].fields[0] = IndexField {
            name: "LONGKEY".into(),
            length: 5,
        };
        let collation = crate::known_collation(&db.locale).unwrap();
        assert!(
            verify(&mut db.pager, &declared, collation)
                .unwrap_err()
                .to_string()
                .contains("key width")
        );
    }

    #[test]
    fn verification_refuses_aliased_empty_index_pages() {
        for shared_descriptor in [true, false] {
            let scratch = fixture();
            let definition = empty_indexed_table(&scratch);
            let mut db = FileDb::open(&scratch).unwrap();
            assert_eq!(db.verify_table_indexes(&definition.name).unwrap(), 0);
            let page = db.tables[&definition.name].index_page;
            drop(db);
            // Corrupt only the tiny disposable fixture's own index object.
            let path = crate::data_file(&scratch);
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .unwrap();
            let mut pager = Pager::new(&file).unwrap();
            let mut object = Object::open(&mut pager, page).unwrap();
            let mut content = object.read_all(&mut pager).unwrap();
            if shared_descriptor {
                content.copy_within(4..8, 8);
            } else {
                let first = u32::from_le_bytes(content[4..8].try_into().unwrap()) as usize
                    * pager.page_size();
                let second = u32::from_le_bytes(content[8..12].try_into().unwrap()) as usize
                    * pager.page_size();
                content.copy_within(first..first + 4, second);
            }
            object.rewrite(&mut pager, &content).unwrap();
            pager.sync().unwrap();
            drop(pager);
            drop(file);
            let mut db = FileDb::open(&scratch).unwrap();
            assert!(
                db.verify_table_indexes(&definition.name)
                    .unwrap_err()
                    .to_string()
                    .contains("shared index page")
            );
        }
    }

    #[test]
    fn rows_mutation_refuses_invalid_stored_decimal_before_copy() {
        let scratch = fixture();
        let definition = TableDefinition {
            name: "TESTDECIMAL".into(),
            fields: vec![Field {
                name: "VALUE".into(),
                kind: FieldKind::Numeric,
                length: 10,
                precision: 2,
                nullable: false,
                case_insensitive: false,
            }],
            indexes: vec![],
        };
        open_for_write(&scratch)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &[],
            }])
            .unwrap();
        let path = crate::data_file(&scratch);
        let db = FileDb::open(&scratch).unwrap();
        let mut invalid = db.tables[&definition.name].clone();
        drop(db);
        invalid.fields[0].precision = 11;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let mut pager = Pager::new(&file).unwrap();
        crate::descr::change_tables(&mut pager, &[(definition.name.clone(), Some(invalid))])
            .unwrap();
        pager.sync().unwrap();
        drop(pager);
        drop(file);
        let before = fs::read(&path).unwrap();
        let backup = crate::backup_file(&scratch);
        let before_backup = fs::read(&backup).unwrap();
        let work = super::super::sibling(&path, super::super::WORK_SUFFIX);
        let error = open_for_write(&scratch)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &definition.name,
                rows: &[vec![Number("1".into())]],
            }])
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("invalid decimal width/precision")
        );
        assert!(!work.exists());
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(fs::read(backup).unwrap(), before_backup);
    }
}
