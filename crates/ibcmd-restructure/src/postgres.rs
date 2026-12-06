//! PostgreSQL statements from the typed native storage model.
//!
//! Storage choices are backed by the empty-infobase schema/DDL pair in
//! `docs/apply/evidence/native-create-8.3.27`: logical booleans are not binary
//! discriminators, `V` is an integer with default zero, strings use 1C's
//! `mchar` extension, and fixed binary fields use PLAIN storage. No statement
//! or value is translated from SQL Server SQL.

use std::collections::BTreeSet;

use anyhow::{Result, bail, ensure};

use crate::schema::{Column, PhysicalTable, SqlType};

/// An explicit migration value, independent of database SQL syntax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Null,
    Boolean(bool),
    Integer(i64),
    /// A decimal number with an optional leading minus and decimal point.
    Decimal(&'a str),
    Binary(&'a [u8]),
    Text(&'a str),
    /// A 1C calendar date plus the offset of the target storage profile.
    DateTime {
        year: u16,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        year_offset: u32,
    },
}

/// A renderer bound to the connected server's `max_identifier_length`.
#[derive(Clone, Copy, Debug)]
pub struct Renderer {
    max_identifier_bytes: usize,
}

impl Renderer {
    pub fn new(max_identifier_bytes: usize) -> Result<Self> {
        ensure!(
            max_identifier_bytes > 0,
            "empty PostgreSQL identifier bound"
        );
        Ok(Self {
            max_identifier_bytes,
        })
    }

    /// Quote a single native physical identifier after ASCII case folding.
    /// Schema and object names must be passed separately.
    pub fn identifier(&self, name: &str) -> Result<String> {
        ensure!(!name.is_empty(), "empty PostgreSQL identifier");
        ensure!(!name.contains('\0'), "PostgreSQL identifier contains NUL");
        ensure!(
            name.len() <= self.max_identifier_bytes,
            "PostgreSQL identifier {name:?} exceeds the server's {}-byte bound",
            self.max_identifier_bytes
        );
        Ok(format!(
            "\"{}\"",
            name.to_ascii_lowercase().replace('"', "\"\"")
        ))
    }

    fn relation(&self, name: &str) -> Result<String> {
        Ok(format!("public.{}", self.identifier(name)?))
    }

    /// The exact PostgreSQL type used by 1C for a model column.
    pub fn column_type(&self, column: &Column) -> Result<String> {
        self.validate_type(column)?;
        Ok(match column.sql_type {
            SqlType::Boolean => "boolean".into(),
            SqlType::Binary(_)
            | SqlType::VarBinary(_)
            | SqlType::VarBinaryMax
            | SqlType::Reference
            | SqlType::TableKey => "bytea".into(),
            SqlType::Numeric(p, s) => format!("numeric({p},{s})"),
            SqlType::Int | SqlType::Timestamp => "integer".into(),
            SqlType::BigInt => "bigint".into(),
            SqlType::DateTime2 => "timestamp without time zone".into(),
            SqlType::NVarChar(n) => format!("public.mvarchar({n})"),
            SqlType::NVarCharMax => "public.mvarchar".into(),
            SqlType::NChar(n) => format!("public.mchar({n})"),
        })
    }

    fn validate_type(&self, column: &Column) -> Result<()> {
        match column.sql_type {
            SqlType::Binary(0)
            | SqlType::VarBinary(0)
            | SqlType::NVarChar(0)
            | SqlType::NChar(0) => bail!("{} has a zero-sized bounded type", column.name),
            SqlType::NVarChar(n) | SqlType::NChar(n) => {
                // Integer typmod inputs are parsed as signed int32 in
                // PostgreSQL, not as the schema model's unsigned width.
                ensure!(
                    i32::try_from(n).is_ok(),
                    "{} has a string length outside PostgreSQL's integer typmod range",
                    column.name
                );
            }
            SqlType::Numeric(p, s) => {
                ensure!(p > 0 && p <= 1000 && s <= p, "invalid numeric({p},{s})");
            }
            _ => {}
        }
        if column.identity {
            ensure!(
                matches!(column.sql_type, SqlType::Int | SqlType::BigInt) && !column.nullable,
                "{} has an identity outside a non-null integer column",
                column.name
            );
        }
        Ok(())
    }

    /// Create a complete table generation: table, sequences, storage, indexes
    /// and index clustering preference. The result is returned only after the
    /// whole model passes validation. The caller owns the transaction.
    pub fn create_table(&self, table: &PhysicalTable, suffix: &str) -> Result<Vec<String>> {
        let (statements, _) = self.create_generation(table, suffix)?;
        Ok(statements)
    }

    /// Return the validated statements and the occupied relation namespace
    /// of this table generation, including relations kept by publication.
    fn create_generation(
        &self,
        table: &PhysicalTable,
        suffix: &str,
    ) -> Result<(Vec<String>, BTreeSet<String>)> {
        ensure!(!table.columns.is_empty(), "{} has no columns", table.name);
        let name = format!("{}{suffix}", table.name);
        let relation = self.relation(&name)?;
        let mut names = BTreeSet::new();
        let mut object_names = BTreeSet::from([name.to_ascii_lowercase()]);
        if table.inline_pk.is_some() {
            let primary_name = format!("{name}_pkey");
            self.identifier(&primary_name)?;
            object_names.insert(primary_name.to_ascii_lowercase());
        }
        let mut definitions = Vec::new();
        let mut trailing = Vec::new();
        for column in &table.columns {
            let folded = column.name.to_ascii_lowercase();
            ensure!(
                names.insert(folded),
                "duplicate PostgreSQL column {}",
                column.name
            );
            let quoted = self.identifier(&column.name)?;
            let ty = self.column_type(column)?;
            let default = if column.sql_type == SqlType::Timestamp {
                " DEFAULT 0"
            } else {
                ""
            };
            let nullability = if column.nullable { "" } else { " NOT NULL" };
            let primary = if table.inline_pk.as_deref() == Some(&column.name) {
                ensure!(!column.nullable, "primary key {} is nullable", column.name);
                " PRIMARY KEY"
            } else {
                ""
            };
            definitions.push(format!("{quoted} {ty}{default}{nullability}{primary}"));
            if matches!(column.sql_type, SqlType::Binary(_)) {
                trailing.push(format!(
                    "ALTER TABLE ONLY {relation} ALTER COLUMN {quoted} SET STORAGE PLAIN;"
                ));
            }
            if column.identity {
                let sequence_name = format!("{name}_{}_seq", column.name);
                ensure!(
                    object_names.insert(sequence_name.to_ascii_lowercase()),
                    "duplicate PostgreSQL relation {sequence_name}"
                );
                let sequence = self.relation(&sequence_name)?;
                trailing.push(format!(
                    "CREATE SEQUENCE {sequence} AS {ty} START WITH 1 INCREMENT BY 1 NO MINVALUE NO MAXVALUE CACHE 1 CYCLE;"
                ));
                trailing.push(format!(
                    "ALTER SEQUENCE {sequence} OWNED BY {relation}.{quoted};"
                ));
                trailing.push(format!(
                    "ALTER TABLE ONLY {relation} ALTER COLUMN {quoted} SET DEFAULT nextval({}::regclass);",
                    literal(&sequence)?
                ));
            }
        }
        if let Some(pk) = &table.inline_pk {
            ensure!(
                table.columns.iter().any(|c| c.name == *pk),
                "primary key names absent column {pk}"
            );
        }
        let mut index_names = BTreeSet::new();
        let mut clustered = table.inline_pk.is_some();
        for index in &table.indexes {
            let index_name = format!("{}{suffix}", index.name);
            ensure!(
                index_names.insert(index_name.to_ascii_lowercase()),
                "duplicate PostgreSQL index {index_name}"
            );
            let quoted = self.identifier(&index_name)?;
            ensure!(
                object_names.insert(index_name.to_ascii_lowercase()),
                "index {index_name} conflicts with another PostgreSQL relation"
            );
            ensure!(
                !index.columns.is_empty(),
                "index {index_name} has no columns"
            );
            let mut index_columns = BTreeSet::new();
            let columns = index
                .columns
                .iter()
                .map(|column| {
                    let folded = column.to_ascii_lowercase();
                    ensure!(
                        names.contains(&folded),
                        "index {index_name} names absent column {column}"
                    );
                    ensure!(
                        index_columns.insert(folded),
                        "index {index_name} repeats column {column}"
                    );
                    self.identifier(column)
                })
                .collect::<Result<Vec<_>>>()?
                .join(", ");
            trailing.push(format!(
                "CREATE {}INDEX {quoted} ON {relation} USING btree ({columns});",
                if index.unique { "UNIQUE " } else { "" }
            ));
            if index.clustered {
                ensure!(!clustered, "{} has multiple clustered indexes", table.name);
                clustered = true;
                trailing.push(format!("ALTER TABLE {relation} CLUSTER ON {quoted};"));
            }
        }
        let mut statements = vec![format!(
            "CREATE TABLE {relation} (\n{}\n);",
            definitions.join(",\n")
        )];
        statements.extend(trailing);
        Ok((statements, object_names))
    }

    /// Publish an already verified new-generation table. The caller drops the
    /// replaced table first, in the same transaction. Primary-key constraint
    /// names retain the generation suffix, matching native PostgreSQL apply;
    /// owned sequences also remain named as created. Separately declared
    /// indexes receive their final names. The caller must separately check
    /// unrelated catalog names.
    pub fn publish_generation(&self, table: &PhysicalTable, suffix: &str) -> Result<Vec<String>> {
        ensure!(!suffix.is_empty(), "empty PostgreSQL generation suffix");
        // Validate the complete model and its generated names before returning
        // any executable publication statements.
        let (_, mut occupied) = self.create_generation(table, suffix)?;
        // Execute the namespace transition in the exact statement order.
        // Every destination must be unoccupied when its rename would run,
        // including names of retained primary keys and identity sequences.
        let mut rename = |kind: &str, name: &str| -> Result<String> {
            let from = format!("{name}{suffix}");
            let source = self.relation(&from)?;
            let destination = self.identifier(name)?;
            ensure!(
                occupied.remove(&from.to_ascii_lowercase()),
                "PostgreSQL generation relation {from} is absent"
            );
            ensure!(
                occupied.insert(name.to_ascii_lowercase()),
                "cannot rename PostgreSQL generation relation {from} to occupied name {name}"
            );
            Ok(format!("ALTER {kind} {source} RENAME TO {destination};"))
        };
        let mut statements = vec![rename("TABLE", &table.name)?];
        for index in &table.indexes {
            statements.push(rename("INDEX", &index.name)?);
        }
        Ok(statements)
    }

    /// A safe expression for an explicitly supplied, typed migration value.
    /// An empty binary value is not substituted for a 1C value-storage payload.
    pub fn value(&self, column: &Column, value: Value<'_>) -> Result<String> {
        self.validate_type(column)?;
        if value == Value::Null {
            ensure!(column.nullable, "NULL for non-null column {}", column.name);
            return Ok(format!("NULL::{}", self.column_type(column)?));
        }
        let expression = match (&column.sql_type, value) {
            (SqlType::Boolean, Value::Boolean(value)) => {
                if value { "TRUE" } else { "FALSE" }.into()
            }
            (SqlType::Int | SqlType::Timestamp, Value::Integer(value)) => {
                i32::try_from(value)?;
                value.to_string()
            }
            (SqlType::BigInt, Value::Integer(value)) => value.to_string(),
            (SqlType::Numeric(p, s), Value::Integer(value)) => decimal(&value.to_string(), *p, *s)?,
            (SqlType::Numeric(p, s), Value::Decimal(value)) => decimal(value, *p, *s)?,
            (SqlType::Binary(n), Value::Binary(value)) => {
                ensure!(value.len() == *n as usize, "fixed binary length mismatch");
                binary(value)
            }
            (SqlType::Reference, Value::Binary(value)) => {
                ensure!(value.len() == 16, "reference length mismatch");
                binary(value)
            }
            (SqlType::TableKey, Value::Binary(value)) => {
                ensure!(value.len() == 4, "table key length mismatch");
                binary(value)
            }
            (SqlType::VarBinary(n), Value::Binary(value)) => {
                ensure!(
                    value.len() <= *n as usize,
                    "variable binary exceeds its bound"
                );
                binary(value)
            }
            (SqlType::VarBinaryMax, Value::Binary(value)) => binary(value),
            (SqlType::NChar(n) | SqlType::NVarChar(n), Value::Text(value)) => {
                ensure!(
                    value.chars().count() <= *n as usize,
                    "text exceeds its bound"
                );
                format!("{}::{}", literal(value)?, self.column_type(column)?)
            }
            (SqlType::NVarCharMax, Value::Text(value)) => {
                format!("{}::public.mvarchar", literal(value)?)
            }
            (
                SqlType::DateTime2,
                Value::DateTime {
                    year,
                    month,
                    day,
                    hour,
                    minute,
                    second,
                    year_offset,
                },
            ) => {
                let leap = year.is_multiple_of(4)
                    && (!year.is_multiple_of(100) || year.is_multiple_of(400));
                let days = match month {
                    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                    4 | 6 | 9 | 11 => 30,
                    2 if leap => 29,
                    2 => 28,
                    _ => 0,
                };
                ensure!(
                    year > 0
                        && year <= 9999
                        && day > 0
                        && day <= days
                        && hour < 24
                        && minute < 60
                        && second < 60,
                    "invalid 1C calendar value"
                );
                let stored_year = u32::from(year)
                    .checked_add(year_offset)
                    .filter(|y| *y <= 294276)
                    .ok_or_else(|| {
                        anyhow::anyhow!("timestamp year offset exceeds PostgreSQL range")
                    })?;
                let stored_leap = stored_year.is_multiple_of(4)
                    && (!stored_year.is_multiple_of(100) || stored_year.is_multiple_of(400));
                ensure!(
                    month != 2 || day != 29 || stored_leap,
                    "year offset makes the stored calendar date invalid"
                );
                format!(
                    "TIMESTAMP '{stored_year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}'"
                )
            }
            _ => bail!(
                "default value does not match column {} ({:?})",
                column.name,
                column.sql_type
            ),
        };
        Ok(expression)
    }
}

fn literal(text: &str) -> Result<String> {
    ensure!(!text.contains('\0'), "PostgreSQL text contains NUL");
    // E strings make the value independent of standard_conforming_strings.
    Ok(format!(
        "E'{}'",
        text.replace('\\', "\\\\").replace('\'', "''")
    ))
}

fn binary(bytes: &[u8]) -> String {
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!("decode('{hex}', 'hex')")
}

fn decimal(text: &str, precision: u32, scale: u32) -> Result<String> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let mut parts = unsigned.split('.');
    let integer = parts.next().unwrap_or("");
    let fractional = parts.next();
    ensure!(
        parts.next().is_none()
            && !integer.is_empty()
            && integer.bytes().all(|c| c.is_ascii_digit()),
        "invalid decimal value"
    );
    let fractional = fractional.unwrap_or("");
    ensure!(
        fractional.bytes().all(|c| c.is_ascii_digit()),
        "invalid decimal value"
    );
    ensure!(!text.ends_with('.'), "decimal point has no digits");
    ensure!(
        integer.trim_start_matches('0').len() <= (precision - scale) as usize
            && fractional.len() <= scale as usize,
        "decimal value exceeds numeric({precision},{scale})"
    );
    Ok(format!("{text}::numeric({precision},{scale})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        DbSchema, FieldEntry, IndexDef, TypeEntry, field_columns, physical_tables,
    };

    const NATIVE_SCHEMA: &[u8] =
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
    const NATIVE_PG: &str =
        include_str!("../../../docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql");

    fn renderer() -> Renderer {
        Renderer::new(63).unwrap()
    }

    fn column(ty: SqlType) -> Column {
        Column {
            name: "_Fld1".into(),
            sql_type: ty,
            nullable: false,
            identity: false,
        }
    }

    fn table() -> PhysicalTable {
        PhysicalTable {
            name: "_Reference1".into(),
            columns: vec![
                column(SqlType::Binary(16)),
                Column {
                    name: "_Enabled".into(),
                    ..column(SqlType::Boolean)
                },
            ],
            inline_pk: None,
            indexes: vec![IndexDef {
                name: "_Reference1_1".into(),
                unique: true,
                clustered: true,
                columns: vec!["_Fld1".into()],
            }],
            implicit_prefix: 0,
        }
    }

    fn normalized(sql: &str) -> String {
        sql.replace('"', "")
            .split_whitespace()
            .collect::<String>()
            .to_ascii_lowercase()
    }

    #[test]
    fn every_native_schema_owned_table_matches_the_recorded_postgresql_structure() {
        let schema = DbSchema::parse(NATIVE_SCHEMA).unwrap();
        let native = NATIVE_PG.replace('\r', "");
        let mut count = 0;
        let mut columns = 0;
        let mut indexes = 0;
        for position in 0..schema.len() {
            for table in physical_tables(&schema.view(position).unwrap()).unwrap() {
                count += 1;
                let statements = renderer().create_table(&table, "").unwrap();
                let native_name = table.name.to_ascii_lowercase();
                let prefix = format!("CREATE TABLE public.{native_name} (\n");
                let body = native
                    .split_once(&prefix)
                    .unwrap_or_else(|| panic!("missing native table {native_name}"))
                    .1
                    .split_once("\n);")
                    .unwrap()
                    .0;
                let generated = statements[0]
                    .split_once("(\n")
                    .unwrap()
                    .1
                    .split_once("\n);")
                    .unwrap()
                    .0;
                let native_columns: Vec<_> = body
                    .lines()
                    .map(|line| normalized(line.trim_end_matches(',')))
                    .collect();
                let generated_columns: Vec<_> = generated
                    .lines()
                    .map(|line| normalized(line.trim_end_matches(',')).replace("primarykey", ""))
                    .collect();
                assert_eq!(
                    generated_columns, native_columns,
                    "columns of {native_name}"
                );
                columns += table.columns.len();
                for column in &table.columns {
                    let storage = format!(
                        "ALTER TABLE ONLY public.{native_name} ALTER COLUMN {} SET STORAGE PLAIN;",
                        column.name.to_ascii_lowercase()
                    );
                    assert_eq!(
                        NATIVE_PG.contains(&storage),
                        statements
                            .iter()
                            .any(|s| normalized(s) == normalized(&storage)),
                        "storage {native_name}.{}",
                        column.name
                    );
                }
                for index in &table.indexes {
                    indexes += 1;
                    let native_index = format!(
                        "CREATE {}INDEX {} ON public.{native_name} USING btree ({});",
                        if index.unique { "UNIQUE " } else { "" },
                        index.name.to_ascii_lowercase(),
                        index
                            .columns
                            .iter()
                            .map(|n| n.to_ascii_lowercase())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    assert!(
                        NATIVE_PG.contains(&native_index),
                        "native index: {native_index}"
                    );
                    assert!(
                        statements
                            .iter()
                            .any(|s| normalized(s) == normalized(&native_index))
                    );
                    let cluster = format!(
                        "ALTER TABLE public.{native_name} CLUSTER ON {};",
                        index.name.to_ascii_lowercase()
                    );
                    assert_eq!(
                        NATIVE_PG.contains(&cluster),
                        index.clustered,
                        "native clustering: {cluster}"
                    );
                    assert_eq!(
                        statements
                            .iter()
                            .any(|s| normalized(s) == normalized(&cluster)),
                        index.clustered
                    );
                }
                if let Some(pk) = &table.inline_pk {
                    let constraint = format!(
                        "ADD CONSTRAINT {native_name}_pkey PRIMARY KEY ({});",
                        pk.to_ascii_lowercase()
                    );
                    assert!(
                        NATIVE_PG.contains(&constraint),
                        "native primary key: {constraint}"
                    );
                }
                for column in table.columns.iter().filter(|c| c.identity) {
                    let seq = format!("{native_name}_{}_seq", column.name.to_ascii_lowercase());
                    assert!(native.contains(&format!("CREATE SEQUENCE public.{seq}\n")));
                    assert!(NATIVE_PG.contains(&format!(
                        "ALTER SEQUENCE public.{seq} OWNED BY public.{native_name}.{};",
                        column.name.to_ascii_lowercase()
                    )));
                }
            }
        }
        // 49 top-level entries and STTModelsDesc's three tabular sections.
        assert_eq!(count, 52);
        eprintln!(
            "native schema comparison: {count} tables, {columns} columns, {indexes} secondary indexes"
        );
    }

    #[test]
    fn boolean_discriminators_references_and_row_versions_have_distinct_postgresql_types() {
        let fields = [
            (
                "Logical",
                vec![TypeEntry::new("L", 0, 0, "", 0)],
                vec!["boolean"],
            ),
            (
                "Binary",
                vec![TypeEntry::new("B", 1, 0, "", 0)],
                vec!["bytea"],
            ),
            (
                "Reference",
                vec![TypeEntry::new("R", 0, 0, "", 0)],
                vec!["bytea", "bytea"],
            ),
            (
                "Version",
                vec![TypeEntry::new("V", 0, 0, "", 0)],
                vec!["integer"],
            ),
        ];
        for (name, types, expected) in fields {
            let field = FieldEntry {
                name: name.into(),
                nullable: false,
                types,
            };
            assert_eq!(
                field_columns(&field)
                    .unwrap()
                    .iter()
                    .map(|c| renderer().column_type(c).unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for (ty, expected) in [
            (SqlType::VarBinary(50), "bytea"),
            (SqlType::VarBinaryMax, "bytea"),
            (SqlType::Numeric(15, 3), "numeric(15,3)"),
            (SqlType::Int, "integer"),
            (SqlType::BigInt, "bigint"),
            (SqlType::DateTime2, "timestamp without time zone"),
            (SqlType::NVarChar(128), "public.mvarchar(128)"),
            (SqlType::NVarCharMax, "public.mvarchar"),
            (SqlType::NChar(50), "public.mchar(50)"),
        ] {
            assert_eq!(renderer().column_type(&column(ty)).unwrap(), expected);
        }
    }

    #[test]
    fn generation_suffixes_and_quoted_identifiers_do_not_change_sql_structure() {
        let statements = renderer().create_table(&table(), "NG").unwrap();
        assert!(statements[0].starts_with("CREATE TABLE public.\"_reference1ng\""));
        assert!(statements.iter().any(|s| {
            s.starts_with("CREATE UNIQUE INDEX \"_reference1_1ng\" ON public.\"_reference1ng\"")
        }));
        assert_eq!(
            renderer().publish_generation(&table(), "NG").unwrap(),
            vec![
                "ALTER TABLE public.\"_reference1ng\" RENAME TO \"_reference1\";",
                "ALTER INDEX public.\"_reference1_1ng\" RENAME TO \"_reference1_1\";",
            ]
        );
        assert!(renderer().publish_generation(&table(), "").is_err());
        assert_eq!(
            renderer().identifier("A\";drop table x;--").unwrap(),
            "\"a\"\";drop table x;--\""
        );
        assert!(renderer().identifier("abc\0def").is_err());
        assert!(renderer().identifier("").is_err());
        assert!(renderer().identifier(&"a".repeat(64)).is_err());
        assert!(
            Renderer::new(100)
                .unwrap()
                .identifier(&"a".repeat(64))
                .is_ok()
        );
    }

    #[test]
    fn review_publication_refuses_retained_primary_key_relation() {
        let mut model = table();
        model.inline_pk = Some(model.columns[0].name.clone());
        model.indexes[0].clustered = false;
        model.indexes[0].name = "_REFERENCE1Ng_PKEY".into();
        assert!(renderer().create_table(&model, "NG").is_ok());
        assert!(renderer().publish_generation(&model, "NG").is_err());
    }

    #[test]
    fn review_publication_refuses_retained_identity_sequence_relation() {
        let mut model = table();
        model.columns[0].sql_type = SqlType::Int;
        model.columns[0].identity = true;
        model.indexes[0].name = "_REFERENCE1ng__FLD1_SEQ".into();
        assert!(renderer().create_table(&model, "NG").is_ok());
        assert!(renderer().publish_generation(&model, "NG").is_err());
    }

    #[test]
    fn review_publication_refuses_a_table_target_occupied_by_an_ng_index() {
        let mut model = table();
        model.name.push_str("nG");
        model.indexes[0].name = "_REFERENCE1".into();
        assert!(renderer().create_table(&model, "NG").is_ok());
        assert!(renderer().publish_generation(&model, "NG").is_err());
    }

    #[test]
    fn review_publication_refuses_early_index_target_occupied_by_a_later_ng_index() {
        let mut model = table();
        let original = model.indexes[0].name.clone();
        model.indexes[0].name.push_str("nG");
        model.indexes.push(IndexDef {
            name: original,
            clustered: false,
            ..model.indexes[0].clone()
        });
        assert!(renderer().create_table(&model, "NG").is_ok());
        assert!(renderer().publish_generation(&model, "NG").is_err());

        // The same names in valid rename order can use a vacated relation
        // name, so checking the union of source/target names would be wrong.
        model.indexes.reverse();
        assert!(renderer().publish_generation(&model, "NG").is_ok());
    }

    #[test]
    fn review_publication_can_use_the_vacated_generation_table_name() {
        let mut model = table();
        model.indexes[0].name = "_REFERENCE1Ng".into();
        assert_eq!(
            renderer().publish_generation(&model, "NG").unwrap(),
            [
                "ALTER TABLE public.\"_reference1ng\" RENAME TO \"_reference1\";",
                "ALTER INDEX public.\"_reference1ngng\" RENAME TO \"_reference1ng\";",
            ]
        );
    }

    #[test]
    fn review_publication_preserves_unconflicted_primary_key_and_sequence_names() {
        let mut model = table();
        model.columns[0].sql_type = SqlType::Int;
        model.columns[0].identity = true;
        model.inline_pk = Some(model.columns[0].name.clone());
        model.indexes[0].clustered = false;
        assert_eq!(
            renderer().publish_generation(&model, "NG").unwrap(),
            [
                "ALTER TABLE public.\"_reference1ng\" RENAME TO \"_reference1\";",
                "ALTER INDEX public.\"_reference1_1ng\" RENAME TO \"_reference1_1\";",
            ]
        );
    }

    #[test]
    fn review_fixed_string_typmod_requires_signed_representation() {
        for bound in [i32::MAX as u32 + 1, u32::MAX] {
            let mut model = table();
            model.columns[1].sql_type = SqlType::NChar(bound);
            assert!(renderer().column_type(&model.columns[1]).is_err());
            assert!(renderer().create_table(&model, "NG").is_err());
            assert!(
                renderer()
                    .value(&model.columns[1], Value::Text("x"))
                    .is_err()
            );
        }
    }

    #[test]
    fn review_variable_string_typmod_requires_signed_representation() {
        for bound in [i32::MAX as u32 + 1, u32::MAX] {
            let mut model = table();
            model.columns[1].sql_type = SqlType::NVarChar(bound);
            assert!(renderer().column_type(&model.columns[1]).is_err());
            assert!(renderer().create_table(&model, "NG").is_err());
            assert!(
                renderer()
                    .value(&model.columns[1], Value::Text("x"))
                    .is_err()
            );
        }
    }

    #[test]
    fn invalid_structure_refuses_without_a_partial_script() {
        let mut invalid = table();
        invalid.indexes[0].name = invalid.name.clone();
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.columns.push(Column {
            name: "_FLD1".into(),
            ..column(SqlType::Int)
        });
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.indexes[0].columns.push("_Missing".into());
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.indexes[0].columns.push("_FLD1".into());
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.indexes.push(invalid.indexes[0].clone());
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.inline_pk = Some("_Missing".into());
        assert!(renderer().create_table(&invalid, "").is_err());
        let mut invalid = table();
        invalid.columns[0].identity = true;
        assert!(renderer().create_table(&invalid, "").is_err());
        for ty in [
            SqlType::Binary(0),
            SqlType::VarBinary(0),
            SqlType::NChar(0),
            SqlType::NVarChar(0),
            SqlType::Numeric(0, 0),
            SqlType::Numeric(1001, 0),
            SqlType::Numeric(3, 4),
        ] {
            assert!(renderer().column_type(&column(ty)).is_err());
        }
    }

    #[test]
    fn typed_defaults_preserve_binary_text_boolean_numeric_and_date_values() {
        assert_eq!(
            renderer()
                .value(&column(SqlType::Boolean), Value::Boolean(false))
                .unwrap(),
            "FALSE"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::Binary(1)), Value::Binary(&[0]))
                .unwrap(),
            "decode('00', 'hex')"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::VarBinaryMax), Value::Binary(&[1, 2, 3]))
                .unwrap(),
            "decode('010203', 'hex')"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::NVarChar(10)), Value::Text("'\\"))
                .unwrap(),
            "E'''\\\\'::public.mvarchar(10)"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::NChar(1)), Value::Text("я"))
                .unwrap(),
            "E'я'::public.mchar(1)"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::Numeric(5, 2)), Value::Decimal("-123.45"))
                .unwrap(),
            "-123.45::numeric(5,2)"
        );
        assert_eq!(
            renderer()
                .value(&column(SqlType::Timestamp), Value::Integer(0))
                .unwrap(),
            "0"
        );
        for (offset, expected) in [(0, "0001"), (2000, "2001")] {
            assert_eq!(
                renderer()
                    .value(
                        &column(SqlType::DateTime2),
                        Value::DateTime {
                            year: 1,
                            month: 1,
                            day: 1,
                            hour: 0,
                            minute: 0,
                            second: 0,
                            year_offset: offset
                        }
                    )
                    .unwrap(),
                format!("TIMESTAMP '{expected}-01-01 00:00:00'")
            );
        }
        let nullable = Column {
            nullable: true,
            ..column(SqlType::Boolean)
        };
        assert_eq!(
            renderer().value(&nullable, Value::Null).unwrap(),
            "NULL::boolean"
        );
    }

    #[test]
    fn unsafe_or_mismatched_defaults_are_rejected_before_sql_publication() {
        for value in [
            "1;DROP TABLE x",
            "NaN",
            "Infinity",
            "+1",
            "1e3",
            "1.0.0",
            "1.",
            "",
            "1000.00",
            "1.001",
        ] {
            assert!(
                renderer()
                    .value(&column(SqlType::Numeric(5, 2)), Value::Decimal(value))
                    .is_err(),
                "{value}"
            );
        }
        assert!(
            renderer()
                .value(&column(SqlType::Int), Value::Integer(i64::MAX))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::Boolean), Value::Binary(&[0]))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::Binary(16)), Value::Binary(&[]))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::VarBinary(2)), Value::Binary(&[1, 2, 3]))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::NVarChar(2)), Value::Text("123"))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::NVarCharMax), Value::Text("a\0b"))
                .is_err()
        );
        assert!(
            renderer()
                .value(&column(SqlType::Boolean), Value::Null)
                .is_err()
        );
        assert!(
            renderer()
                .value(
                    &column(SqlType::DateTime2),
                    Value::DateTime {
                        year: 1900,
                        month: 2,
                        day: 29,
                        hour: 0,
                        minute: 0,
                        second: 0,
                        year_offset: 0
                    }
                )
                .is_err()
        );
    }

    #[test]
    fn text_bounds_count_postgresql_characters_and_prevent_explicit_cast_loss() {
        // The 1C mchar extension counts Unicode scalars, not UTF-16 units:
        // a supplementary character fits a one-character PostgreSQL field.
        for ty in [SqlType::NChar(1), SqlType::NVarChar(1)] {
            assert!(
                renderer()
                    .value(&column(ty.clone()), Value::Text("😀"))
                    .is_ok()
            );
            for text in ["😀a", "e\u{301}", "ab", "a "] {
                assert!(
                    renderer()
                        .value(&column(ty.clone()), Value::Text(text))
                        .is_err()
                );
            }
        }
        for ty in [SqlType::NChar(2), SqlType::NVarChar(2)] {
            assert!(
                renderer()
                    .value(&column(ty.clone()), Value::Text("😀a"))
                    .is_ok()
            );
            assert!(
                renderer()
                    .value(&column(ty), Value::Text("e\u{301}"))
                    .is_ok()
            );
        }
    }
}
