//! The root object: the infobase locale and the table descriptions.
//!
//! The root object is a blob object (see [`crate::blob`]). Its chain starting
//! at block 1 holds a 32-byte locale name, a `u32` table count and one `u32`
//! per table: the first blob block of that table's description. A description
//! is UTF-8 text in the platform's brace format:
//!
//! ```text
//! {"CONFIG",0,
//! {"Fields",
//! {"FILENAME","NVC",0,128,0,"CI"},
//! ...},
//! {"Indexes",{"BYNAMENO_CONFIG",0,{"FILENAME",128},{"PARTNO",0}}},
//! {"Recordlock","0"},
//! {"Files",6,7,8}
//! }
//! ```
//!
//! `Files` names the header pages of the record, blob and index objects
//! (0 = absent).

use std::collections::BTreeMap;

use crate::blob;
use crate::error::{Result, corrupt};
use crate::object::Object;
use crate::pager::Pager;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    List(Vec<Value>),
    Text(String),
    Atom(String),
}

impl Value {
    fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(t) | Value::Atom(t) => Some(t),
            Value::List(_) => None,
        }
    }

    fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }
}

fn parse_braces_checked(text: &str, check: &dyn Fn() -> Result<()>) -> Result<Value> {
    check()?;
    let chars: Vec<char> = text
        .chars()
        .map(|ch| {
            check()?;
            Ok(ch)
        })
        .collect::<Result<_>>()?;
    let mut pos = 0usize;
    let value = parse_value(&chars, &mut pos, 0, check)?;
    Ok(value)
}

fn skip(chars: &[char], pos: &mut usize, check: &dyn Fn() -> Result<()>) -> Result<()> {
    while *pos < chars.len() && (chars[*pos].is_whitespace() || chars[*pos] == ',') {
        check()?;
        *pos += 1;
    }
    Ok(())
}

fn parse_value(
    chars: &[char],
    pos: &mut usize,
    depth: usize,
    check: &dyn Fn() -> Result<()>,
) -> Result<Value> {
    check()?;
    if depth > 32 {
        return Err(corrupt("Описание таблицы: слишком глубокая вложенность"));
    }
    skip(chars, pos, check)?;
    let Some(&c) = chars.get(*pos) else {
        return Err(corrupt("Описание таблицы обрывается"));
    };
    match c {
        '{' => {
            *pos += 1;
            let mut items = Vec::new();
            loop {
                skip(chars, pos, check)?;
                match chars.get(*pos) {
                    Some('}') => {
                        *pos += 1;
                        return Ok(Value::List(items));
                    }
                    Some(_) => items.push(parse_value(chars, pos, depth + 1, check)?),
                    None => return Err(corrupt("Описание таблицы: нет закрывающей скобки")),
                }
            }
        }
        '"' => {
            *pos += 1;
            let mut out = String::new();
            loop {
                check()?;
                match chars.get(*pos) {
                    Some('"') if chars.get(*pos + 1) == Some(&'"') => {
                        out.push('"');
                        *pos += 2;
                    }
                    Some('"') => {
                        *pos += 1;
                        return Ok(Value::Text(out));
                    }
                    Some(&ch) => {
                        out.push(ch);
                        *pos += 1;
                    }
                    None => return Err(corrupt("Описание таблицы: незакрытая строка")),
                }
            }
        }
        _ => {
            let start = *pos;
            while *pos < chars.len()
                && !matches!(chars[*pos], ',' | '}' | '{')
                && !chars[*pos].is_whitespace()
            {
                check()?;
                *pos += 1;
            }
            if start == *pos {
                return Err(corrupt("Описание таблицы: пустое значение"));
            }
            Ok(Value::Atom(chars[start..*pos].iter().collect()))
        }
    }
}

/// One column of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub kind: FieldKind,
    pub nullable: bool,
    pub length: u32,
    pub precision: u32,
    pub case_insensitive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// `B`: fixed binary of `length` bytes.
    Binary,
    /// `L`: boolean, one byte.
    Bool,
    /// `N`: packed decimal of `length` digits and a sign nibble.
    Numeric,
    /// `NC`: fixed UTF-16 string of `length` characters.
    FixedString,
    /// `NVC`: `u16` character count and `length` UTF-16 characters.
    VarString,
    /// `RV`: row version, 16 bytes.
    RowVersion,
    /// `NT`: UTF-16 text in the blob object, `u32` block and `u32` length.
    Text,
    /// `I`: binary in the blob object, `u32` block and `u32` length.
    Image,
    /// `DT`: packed `yyyyMMddhhmmss`, 7 bytes.
    DateTime,
}

impl Field {
    /// Bytes the field takes in a record, including the null flag.
    pub fn size(&self) -> usize {
        let data = match self.kind {
            FieldKind::Binary => self.length as usize,
            FieldKind::Bool => 1,
            FieldKind::Numeric => (self.length as usize + 2) / 2,
            FieldKind::FixedString => self.length as usize * 2,
            FieldKind::VarString => self.length as usize * 2 + 2,
            FieldKind::RowVersion => 16,
            FieldKind::Text | FieldKind::Image => 8,
            FieldKind::DateTime => 7,
        };
        data + usize::from(self.nullable)
    }
}

/// One table of the infobase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub fields: Vec<Field>,
    pub index_names: Vec<String>,
    pub indexes: Vec<IndexDefinition>,
    /// Header pages of the record, blob and index objects; 0 = absent.
    pub records_page: u32,
    pub blob_page: u32,
    pub index_page: u32,
}

/// A native index component and its declared prefix length (zero for scalar fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexField {
    pub name: String,
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDefinition {
    pub name: String,
    pub unique: bool,
    pub fields: Vec<IndexField>,
}

/// A physical table definition, without page addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDefinition {
    pub name: String,
    pub fields: Vec<Field>,
    pub indexes: Vec<IndexDefinition>,
}

impl Table {
    /// Bytes per record: the free flag plus the fields, at least 5 (a free
    /// record keeps the flag and the next free record number).
    pub fn record_size(&self) -> usize {
        (1 + self.fields.iter().map(Field::size).sum::<usize>()).max(5)
    }

    #[cfg(test)]
    pub(crate) fn field_offset(&self, name: &str) -> Option<(usize, &Field)> {
        let mut offset = 1usize;
        for field in &self.fields {
            if field.name == name {
                return Some((offset, field));
            }
            offset += field.size();
        }
        None
    }
}

#[cfg(test)]
fn parse_table(text: &str) -> Result<Table> {
    parse_table_checked(text, &|| Ok(()))
}
fn parse_table_checked(text: &str, check: &dyn Fn() -> Result<()>) -> Result<Table> {
    let value = parse_braces_checked(text, check)?;
    let items = value
        .as_list()
        .ok_or_else(|| corrupt("Описание таблицы не список"))?;
    let name = items
        .first()
        .and_then(Value::as_text)
        .ok_or_else(|| corrupt("Описание таблицы без имени"))?
        .to_string();
    let mut fields = Vec::new();
    let mut index_names = Vec::new();
    let mut indexes = Vec::new();
    let mut files: Option<[u32; 3]> = None;
    for part in items.iter().skip(2) {
        check()?;
        let Some(list) = part.as_list() else { continue };
        let Some(tag) = list.first().and_then(Value::as_text) else {
            continue;
        };
        match tag {
            "Fields" => {
                for f in &list[1..] {
                    fields.push(parse_field(&name, f)?);
                }
            }
            "Indexes" => {
                for i in &list[1..] {
                    let parts = i.as_list().ok_or_else(|| corrupt("index is not a list"))?;
                    let index_name = parts
                        .first()
                        .and_then(Value::as_text)
                        .ok_or_else(|| corrupt("index has no name"))?;
                    let unique = match parts.get(1).and_then(Value::as_text) {
                        Some("0") => false,
                        Some("1") => true,
                        _ => return Err(corrupt("invalid index uniqueness flag")),
                    };
                    let mut columns = Vec::new();
                    for field in &parts[2..] {
                        let field = field
                            .as_list()
                            .ok_or_else(|| corrupt("invalid index field"))?;
                        if field.len() != 2 {
                            return Err(corrupt("invalid index field width"));
                        }
                        columns.push(IndexField {
                            name: field[0]
                                .as_text()
                                .ok_or_else(|| corrupt("invalid index field name"))?
                                .to_owned(),
                            length: field[1]
                                .as_text()
                                .and_then(|n| n.parse().ok())
                                .ok_or_else(|| corrupt("invalid index field length"))?,
                        });
                    }
                    index_names.push(index_name.to_owned());
                    indexes.push(IndexDefinition {
                        name: index_name.to_owned(),
                        unique,
                        fields: columns,
                    });
                }
            }
            "Files" => {
                let numbers: Vec<u32> = list[1..]
                    .iter()
                    .map(|v| v.as_text().and_then(|t| t.parse().ok()))
                    .collect::<Option<_>>()
                    .ok_or_else(|| corrupt(format!("Таблица {name}: неверный раздел Files")))?;
                if numbers.len() != 3 {
                    return Err(corrupt(format!(
                        "Таблица {name}: в разделе Files не три страницы"
                    )));
                }
                files = Some([numbers[0], numbers[1], numbers[2]]);
            }
            _ => {}
        }
    }
    let [records_page, blob_page, index_page] =
        files.ok_or_else(|| corrupt(format!("Таблица {name}: нет раздела Files")))?;
    Ok(Table {
        name,
        fields,
        index_names,
        indexes,
        records_page,
        blob_page,
        index_page,
    })
}

fn parse_field(table: &str, value: &Value) -> Result<Field> {
    let bad = || corrupt(format!("Таблица {table}: неверное описание поля"));
    let list = value.as_list().ok_or_else(bad)?;
    if list.len() != 6 {
        return Err(bad());
    }
    let text = |i: usize| list[i].as_text().ok_or_else(bad);
    let number = |i: usize| -> Result<u32> { text(i)?.parse().map_err(|_| bad()) };
    let kind = match text(1)? {
        "B" => FieldKind::Binary,
        "L" => FieldKind::Bool,
        "N" => FieldKind::Numeric,
        "NC" => FieldKind::FixedString,
        "NVC" => FieldKind::VarString,
        "RV" => FieldKind::RowVersion,
        "NT" => FieldKind::Text,
        "I" => FieldKind::Image,
        "DT" => FieldKind::DateTime,
        other => {
            return Err(corrupt(format!(
                "Таблица {table}: неизвестный тип поля {other}"
            )));
        }
    };
    Ok(Field {
        name: text(0)?.to_string(),
        kind,
        nullable: number(2)? != 0,
        length: number(3)?,
        precision: number(4)?,
        case_insensitive: text(5)? == "CI",
    })
}

fn read_metadata_chain(data: &[u8], start: u32, pager: &mut Pager<'_>) -> Result<Vec<u8>> {
    let mut copied = 0u64;
    let bounded = pager.read_is_bounded();
    blob::read_chain_accounted(data, start, None, &mut |bytes| {
        copied = copied
            .checked_add(bytes)
            .ok_or_else(|| corrupt("metadata size overflow"))?;
        if bounded && copied > 1024 * 1024 {
            return Err(corrupt("table metadata exceeds 1 MiB"));
        }
        pager.materialize_object(bytes)
    })
}

/// Reads the locale and every table description from the root object.
pub(crate) fn read_tables(pager: &mut Pager<'_>) -> Result<(String, BTreeMap<String, Table>)> {
    read_tables_checked(pager, &std::collections::BTreeSet::new())
}

/// General writes interpret existing descriptors; the read-only parser keeps
/// its historical compatibility, but a targeted write must not lose meaning.
pub(crate) fn check_mutation_definitions(
    pager: &mut Pager<'_>,
    names: &std::collections::BTreeSet<&str>,
) -> Result<(String, BTreeMap<String, Table>)> {
    read_tables_checked(pager, names)
}

fn read_tables_checked(
    pager: &mut Pager<'_>,
    mutation_names: &std::collections::BTreeSet<&str>,
) -> Result<(String, BTreeMap<String, Table>)> {
    let root = Object::open(pager, 2)?;
    let data = root.read_all(pager)?;
    let head = read_metadata_chain(&data, 1, pager)?;
    if head.len() < 36 {
        return Err(corrupt("Корневой объект короче заголовка"));
    }
    let locale = String::from_utf8_lossy(&head[..32])
        .trim_end_matches('\0')
        .to_string();
    let count = u32::from_le_bytes(head[32..36].try_into().unwrap()) as usize;
    let end = count
        .checked_mul(4)
        .and_then(|bytes| bytes.checked_add(36))
        .ok_or_else(|| corrupt("table count overflow"))?;
    if head.len() < end {
        return Err(corrupt("Корневой объект: список таблиц обрывается"));
    }
    let mut tables = BTreeMap::new();
    for i in 0..count {
        pager.materialize_record(0)?;
        let block = u32::from_le_bytes(head[36 + i * 4..40 + i * 4].try_into().unwrap());
        let text_bytes = read_metadata_chain(&data, block, pager)?;
        let text =
            String::from_utf8(text_bytes).map_err(|_| corrupt("Описание таблицы не в UTF-8"))?;
        let table = parse_table_checked(&text, &|| pager.check_read())?;
        if mutation_names.contains(table.name.as_str()) {
            if tables.contains_key(&table.name) {
                return Err(corrupt("duplicate table definition in mutation target"));
            }
            require_known_replacement(&text, &|| pager.check_read())?;
        }
        tables.insert(table.name.clone(), table);
    }
    Ok((locale, tables))
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn definition_text(table: &Table) -> String {
    let fields = table
        .fields
        .iter()
        .map(|field| {
            let kind = match field.kind {
                FieldKind::Binary => "B",
                FieldKind::Bool => "L",
                FieldKind::Numeric => "N",
                FieldKind::FixedString => "NC",
                FieldKind::VarString => "NVC",
                FieldKind::RowVersion => "RV",
                FieldKind::Text => "NT",
                FieldKind::Image => "I",
                FieldKind::DateTime => "DT",
            };
            format!(
                "{{{},{},{},{},{},{}}}",
                quoted(&field.name),
                quoted(kind),
                u8::from(field.nullable),
                field.length,
                field.precision,
                quoted(if field.case_insensitive { "CI" } else { "CS" })
            )
        })
        .collect::<Vec<_>>()
        .join(",\r\n");
    let indexes = table
        .indexes
        .iter()
        .map(|index| {
            let fields = index
                .fields
                .iter()
                .map(|field| format!("{{{},{}}}", quoted(&field.name), field.length))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{{},{},{fields}}}",
                quoted(&index.name),
                u8::from(index.unique)
            )
        })
        .collect::<Vec<_>>()
        .join(",\r\n");
    format!(
        "{{{},0,\r\n{{\"Fields\",\r\n{fields}}},\r\n{{\"Indexes\"{}}},\r\n{{\"Recordlock\",\"0\"}},\r\n{{\"Files\",{},{},{}}}\r\n}}",
        quoted(&table.name),
        if indexes.is_empty() {
            String::new()
        } else {
            format!(",\r\n{indexes}")
        },
        table.records_page,
        table.blob_page,
        table.index_page
    )
}

fn require_known_replacement(text: &str, check: &dyn Fn() -> Result<()>) -> Result<()> {
    let value = parse_braces_checked(text, check)?;
    let items = value
        .as_list()
        .ok_or_else(|| corrupt("table description is not a list"))?;
    if items.get(1).and_then(Value::as_text) != Some("0") {
        return Err(crate::Error::Refused(
            "table description has an unknown header".into(),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for part in items.iter().skip(2) {
        check()?;
        let list = part
            .as_list()
            .ok_or_else(|| crate::Error::Refused("unclassified table description member".into()))?;
        let tag = list.first().and_then(Value::as_text);
        if !seen.insert(tag) {
            return Err(crate::Error::Refused(
                "duplicate table description section".into(),
            ));
        }
        match tag {
            Some("Fields") => {
                for field in &list[1..] {
                    check()?;
                    if !field.as_list().is_some_and(|parts| {
                        parts.len() == 6
                            && matches!(parts[2].as_text(), Some("0" | "1"))
                            && matches!(parts[5].as_text(), Some("CI" | "CS"))
                    }) {
                        return Err(crate::Error::Refused(
                            "unclassified field description flags".into(),
                        ));
                    }
                }
            }
            Some("Indexes" | "Files") => {}
            Some("Recordlock") if list.len() == 2 && list[1].as_text() == Some("0") => {}
            _ => {
                return Err(crate::Error::Refused(
                    "unclassified table description section or record-lock mode".into(),
                ));
            }
        }
    }
    if !seen.contains(&Some("Fields")) || !seen.contains(&Some("Files")) {
        return Err(crate::Error::Refused(
            "missing table description section".into(),
        ));
    }
    Ok(())
}

/// Changes only requested table descriptions, retaining all other descriptions verbatim.
pub(crate) fn change_tables(
    pager: &mut Pager<'_>,
    changes: &[(String, Option<Table>)],
) -> Result<Vec<u32>> {
    let mut root = Object::open(pager, 2)?;
    let bytes = root.read_all(pager)?;
    let head = read_metadata_chain(&bytes, 1, pager)?;
    if head.len() < 36 {
        return Err(corrupt("root metadata is truncated"));
    }
    let count = u32::from_le_bytes(head[32..36].try_into().unwrap()) as usize;
    let end = count
        .checked_mul(4)
        .and_then(|n| n.checked_add(36))
        .filter(|n| *n <= head.len())
        .ok_or_else(|| corrupt("root table count exceeds list"))?;
    if head.len() != end {
        return Err(crate::Error::Refused(
            "root table list contains unclassified trailing bytes".into(),
        ));
    }
    let mut descriptions = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for number in head[36..end].chunks_exact(4) {
        let text = read_metadata_chain(
            &bytes,
            u32::from_le_bytes(number.try_into().unwrap()),
            pager,
        )?;
        let table = parse_table_checked(
            std::str::from_utf8(&text).map_err(|_| corrupt("table description is not UTF-8"))?,
            &|| pager.check_read(),
        )?;
        if let Some((name, replacement)) = changes.iter().find(|(name, _)| *name == table.name) {
            seen.insert(name.clone());
            if let Some(replacement) = replacement {
                require_known_replacement(
                    std::str::from_utf8(&text)
                        .map_err(|_| corrupt("table description is not UTF-8"))?,
                    &|| pager.check_read(),
                )?;
                descriptions.push(definition_text(replacement).into_bytes());
            }
        } else {
            descriptions.push(text);
        }
    }
    for (name, table) in changes {
        if !seen.contains(name)
            && let Some(table) = table
        {
            descriptions.push(definition_text(table).into_bytes());
        }
    }
    // The first value is the root table list. Its size determines the stable
    // consecutive block addresses of every description in the new blob image.
    let mut new_head = head[..32].to_vec();
    new_head.extend_from_slice(
        &u32::try_from(descriptions.len())
            .map_err(|_| corrupt("table count exceeds native width"))?
            .to_le_bytes(),
    );
    let head_size = 36 + descriptions.len() * 4;
    let mut block = 1 + head_size.div_ceil(blob::DATA);
    for text in &descriptions {
        new_head.extend_from_slice(
            &u32::try_from(block)
                .map_err(|_| corrupt("metadata exceeds native block count"))?
                .to_le_bytes(),
        );
        block += text.len().div_ceil(blob::DATA);
    }
    let mut values = vec![new_head.as_slice()];
    values.extend(descriptions.iter().map(Vec::as_slice));
    let (content, _) = blob::build(&values, root.len as usize / blob::BLOCK)?;
    root.rewrite(pager, &content)?;
    pager.flush_header()?;
    Ok(root.owned_pages().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "{\"CONFIG\",0,\n{\"Fields\",\n{\"FILENAME\",\"NVC\",0,128,0,\"CI\"},\n{\"CREATION\",\"DT\",0,0,0,\"CS\"},\n{\"MODIFIED\",\"DT\",0,0,0,\"CS\"},\n{\"ATTRIBUTES\",\"N\",0,5,0,\"CS\"},\n{\"DATASIZE\",\"N\",0,20,0,\"CS\"},\n{\"BINARYDATA\",\"I\",0,0,0,\"CS\"},\n{\"PARTNO\",\"N\",0,10,0,\"CS\"}\n},\n{\"Indexes\",\n{\"BYNAMENO_CONFIG\",0,\n{\"FILENAME\",128},\n{\"PARTNO\",0}\n}\n},\n{\"Recordlock\",\"0\"},\n{\"Files\",6,7,8}\n}";

    #[test]
    fn config_description_gives_the_native_record_size() {
        let table = parse_table(CONFIG).unwrap();
        assert_eq!(table.name, "CONFIG");
        assert_eq!(table.fields.len(), 7);
        assert_eq!(table.record_size(), 301);
        assert_eq!(
            (table.records_page, table.blob_page, table.index_page),
            (6, 7, 8)
        );
        assert_eq!(table.index_names, ["BYNAMENO_CONFIG"]);
        assert_eq!(
            table.field_offset("PARTNO").unwrap().0,
            1 + 258 + 7 + 7 + 3 + 11 + 8
        );
    }

    #[test]
    fn physical_table_descriptions_have_complete_value_equality() {
        let first = parse_table(CONFIG).unwrap();
        let second = parse_table(CONFIG).unwrap();
        assert_eq!(first, second);
        let mut different_order = second.clone();
        different_order.fields.reverse();
        assert_ne!(first, different_order);
        let mut different_pages = second.clone();
        different_pages.records_page += 1;
        assert_ne!(first, different_pages);
        let mut different_index = second;
        different_index.indexes[0].unique = true;
        assert_ne!(first, different_index);
    }

    #[test]
    fn malformed_descriptions_fail_closed() {
        for text in [
            "",
            "{",
            "{\"T\",0,{\"Fields\",{\"A\",\"ZZ\",0,1,0,\"CS\"}},{\"Files\",1,2,3}}",
            "{\"T\",0}",
            "{\"T\",0,{\"Files\",1,2}}",
        ] {
            assert!(parse_table(text).is_err(), "{text}");
        }
    }

    #[test]
    fn replacing_a_definition_never_discards_unknown_description_state() {
        require_known_replacement(CONFIG, &|| Ok(())).unwrap();
        assert!(
            require_known_replacement(
                &CONFIG.replace("\"Recordlock\",\"0\"", "\"Recordlock\",\"1\""),
                &|| Ok(())
            )
            .is_err()
        );
        assert!(
            require_known_replacement(
                &CONFIG.replace("\"Recordlock\",\"0\"", "\"Unknown\",\"opaque\""),
                &|| Ok(())
            )
            .is_err()
        );
    }

    #[test]
    fn mutating_known_definitions_refuses_unknown_flags_or_duplicate_sections() {
        for valid in [
            "{\"T\",0,{\"Fields\",{\"A\",\"B\",0,1,0,\"CS\"}},{\"Files\",1,2,0}}",
            "{\"T\",0,{\"Fields\",{\"A\",\"B\",1,1,0,\"CS\"}},{\"Indexes\"},{\"Recordlock\",\"0\"},{\"Files\",1,2,0}}",
        ] {
            require_known_replacement(valid, &|| Ok(())).unwrap();
        }
        for invalid in [
            CONFIG.replace("\"NVC\",0,128", "\"NVC\",2,128"),
            CONFIG.replace("128,0,\"CI\"", "128,0,\"UNKNOWN\""),
            CONFIG.replace("{\"Files\",6,7,8}", "{\"Files\",9,7,8},{\"Files\",6,7,8}"),
        ] {
            // Historical read path intentionally tolerates these spellings.
            assert!(parse_table(&invalid).is_ok());
            assert!(
                require_known_replacement(&invalid, &|| Ok(())).is_err(),
                "{invalid}"
            );
        }
    }
}

#[cfg(test)]
mod budget_cancellation_tests {
    use super::*;
    #[test]
    fn metadata_parser_observes_cancellation() {
        let calls = std::cell::Cell::new(0);
        let error = parse_braces_checked(&format!("{{\"{}\"}}", "x".repeat(10000)), &|| {
            calls.set(calls.get() + 1);
            if calls.get() >= 100 {
                Err(crate::Error::Refused("cancelled".into()))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert_eq!(calls.get(), 100);
    }
}
