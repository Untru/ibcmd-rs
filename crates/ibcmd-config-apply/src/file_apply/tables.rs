//! File descriptions rendered from typed columns and the lossless schema model.

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Field, FieldKind, IndexDefinition, IndexField, TableDefinition};

use crate::restructure::schema::{
    Column, DbSchema, FieldEntry, IndexDef, PhysicalTable, SqlType, TableView,
    declared_indexes_lossless, field_columns, implicit_indexes,
};

pub(super) fn definitions(schema: &[u8], tables: &[PhysicalTable]) -> Result<Vec<TableDefinition>> {
    let schema = DbSchema::parse(schema)?;
    tables
        .iter()
        .map(|table| definition(&schema, table))
        .collect()
}

fn source_fields(schema: &DbSchema, table: &str) -> Result<Vec<FieldEntry>> {
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        if table == format!("_{}", owner.name()) {
            return owner.fields();
        }
        for sub in owner.subtables()? {
            if table == format!("_{}_{}", owner.name(), sub.name()) {
                let mut fields = sub.fields()?;
                fields.extend(owner.fields()?);
                return Ok(fields);
            }
        }
    }
    anyhow::bail!("created table {table} has no lossless DBSchema entry")
}

fn integer_width(column: &Column, source: &[FieldEntry]) -> Result<(u32, u32)> {
    for field in source {
        if field_columns(field)?
            .iter()
            .any(|candidate| candidate.name == column.name)
        {
            let mut numbers = Vec::new();
            for entry in &field.types {
                let component = FieldEntry::new(&field.name, field.nullable, vec![entry.clone()]);
                if field_columns(&component)?
                    .iter()
                    .any(|column| matches!(column.sql_type, SqlType::Int | SqlType::BigInt))
                {
                    numbers.push(entry);
                }
            }
            let mut numbers = numbers.into_iter();
            let number = numbers
                .next()
                .context("integer column has no original numeric type")?;
            ensure!(
                numbers.next().is_none(),
                "integer column has ambiguous numeric type entries"
            );
            ensure!(number.b == 0, "integer column has a fractional source type");
            return Ok((u32::try_from(number.a)?, u32::try_from(number.b)?));
        }
    }
    anyhow::bail!(
        "integer column {} lost its native numeric precision",
        column.name
    )
}

fn field(column: &Column, source: &[FieldEntry]) -> Result<Field> {
    let (kind, length, precision, case_insensitive) = match column.sql_type {
        SqlType::Boolean => (FieldKind::Bool, 0, 0, false),
        SqlType::Reference => (FieldKind::Binary, 16, 0, false),
        SqlType::TableKey => (FieldKind::Binary, 4, 0, false),
        SqlType::Binary(length) => (FieldKind::Binary, length, 0, false),
        SqlType::Numeric(length, precision) => (FieldKind::Numeric, length, precision, false),
        SqlType::Int | SqlType::BigInt => {
            let (length, precision) = integer_width(column, source)?;
            (FieldKind::Numeric, length, precision, false)
        }
        SqlType::DateTime2 => (FieldKind::DateTime, 0, 0, false),
        SqlType::NChar(length) => (FieldKind::FixedString, length, 0, true),
        SqlType::NVarChar(length) => (FieldKind::VarString, length, 0, true),
        SqlType::NVarCharMax => (FieldKind::Text, 0, 0, true),
        SqlType::VarBinaryMax => (FieldKind::Image, 0, 0, false),
        SqlType::Timestamp => (FieldKind::RowVersion, 0, 0, false),
        SqlType::VarBinary(_) => {
            anyhow::bail!("bounded File variable-binary fields require their native VB codec")
        }
    };
    Ok(Field {
        name: column.name.to_uppercase(),
        kind,
        nullable: column.nullable,
        length,
        precision,
        case_insensitive,
    })
}

fn index_fields(fields: &[Field], columns: &[String]) -> Result<Vec<IndexField>> {
    columns
        .iter()
        .map(|name| {
            let name = name.to_uppercase();
            let field = fields
                .iter()
                .find(|field| field.name == name)
                .context("index names no physical field")?;
            let length = match field.kind {
                FieldKind::Binary | FieldKind::FixedString | FieldKind::VarString => field.length,
                _ => 0,
            };
            Ok(IndexField { name, length })
        })
        .collect()
}

fn native_indexes(schema: &DbSchema, name: &str) -> Result<Vec<IndexDef>> {
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        if name == format!("_{}", owner.name()) {
            let mut indexes = declared_indexes_lossless(&owner, None)?;
            indexes.extend(implicit_indexes(&owner, None)?);
            return Ok(indexes);
        }
        for sub in owner.subtables()? {
            if name == format!("_{}_{}", owner.name(), sub.name()) {
                let mut indexes = implicit_indexes(&sub, Some(&owner))?;
                indexes.extend(declared_indexes_lossless(&sub, Some(&owner))?);
                return Ok(indexes);
            }
        }
    }
    anyhow::bail!("File table {name} has no lossless index source")
}

pub(super) fn definition(schema: &DbSchema, table: &PhysicalTable) -> Result<TableDefinition> {
    let source = source_fields(schema, &table.name)?;
    let fields = table
        .columns
        .iter()
        .map(|column| field(column, &source))
        .collect::<Result<Vec<_>>>()?;
    let mut indexes = Vec::new();
    if let Some(primary) = &table.inline_pk {
        indexes.push(IndexDefinition {
            name: format!("{}IDX", primary.to_uppercase()),
            unique: true,
            fields: index_fields(&fields, std::slice::from_ref(primary))?,
        });
    }
    for index in native_indexes(schema, &table.name)?
        .iter()
        .filter(|index| !index.name.is_empty())
    {
        indexes.push(IndexDefinition {
            name: index.name.to_uppercase(),
            unique: index.unique,
            fields: index_fields(&fields, &index.columns)?,
        });
    }
    Ok(TableDefinition {
        name: table.name.clone(),
        fields,
        indexes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restructure::schema::TypeEntry;

    #[test]
    fn integer_and_logical_roles_keep_native_file_widths() {
        let source = vec![FieldEntry {
            name: "Counter".into(),
            nullable: false,
            types: vec![TypeEntry {
                tag: "N".into(),
                a: 18,
                b: 0,
                reference: String::new(),
                k: 0,
                six: Some(1),
            }],
        }];
        let column = |name: &str, sql_type| Column {
            name: name.into(),
            sql_type,
            nullable: false,
            identity: false,
        };
        assert_eq!(
            field(&column("_Counter", SqlType::BigInt), &source)
                .unwrap()
                .length,
            18
        );
        assert!(field(&column("_Missing", SqlType::Int), &source).is_err());
        assert_eq!(
            field(&column("_Ref", SqlType::Reference), &[])
                .unwrap()
                .kind,
            FieldKind::Binary
        );
        assert_eq!(
            field(&column("_Ref", SqlType::Reference), &[])
                .unwrap()
                .length,
            16
        );
        assert_eq!(
            field(&column("_Key", SqlType::TableKey), &[])
                .unwrap()
                .length,
            4
        );
        assert_eq!(
            field(&column("_Bool", SqlType::Boolean), &[]).unwrap().kind,
            FieldKind::Bool
        );
        assert_eq!(
            field(&column("_Version", SqlType::Timestamp), &[])
                .unwrap()
                .kind,
            FieldKind::RowVersion
        );
    }

    #[test]
    fn native_catalog_names_roles_and_primary_index_order_are_retained() {
        use crate::restructure::schema::{IndexEntry, physical_tables};
        use ibcmd_metadata_model::metadata_model::brace::Brace;
        let fields = [
            FieldEntry::new(
                "ID",
                false,
                vec![TypeEntry::new("R", 0, 0, "Reference53", 2)],
            ),
            FieldEntry::new("Version", false, vec![TypeEntry::new("V", 0, 0, "", 0)]),
            FieldEntry::new("Marked", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
            FieldEntry::new(
                "PredefinedID",
                false,
                vec![TypeEntry::new("B", 16, 0, "", 0)],
            ),
            FieldEntry::new(
                "Code",
                false,
                vec![TypeEntry::new("S", 0x8000_0009, 0, "", 0)],
            ),
            FieldEntry::new(
                "Description",
                false,
                vec![TypeEntry::new("S", 0x8000_0019, 0, "", 0)],
            ),
        ];
        let index = |name: &str, unique, columns: &[&str]| IndexEntry {
            name: name.into(),
            unique,
            fields: columns.iter().map(|s| s.to_string()).collect(),
            clustered: false,
        };
        let indexes = [
            index("ByPredefinedID", false, &["PredefinedID"]),
            index("ByCode", true, &["Code", "ID"]),
            index("ByDescription", true, &["Description", "ID"]),
        ];
        let mut field_nodes = vec![Brace::atom(fields.len())];
        field_nodes.extend(fields.iter().map(FieldEntry::to_brace));
        let mut index_nodes = vec![Brace::atom(indexes.len())];
        index_nodes.extend(indexes.iter().map(IndexEntry::to_brace));
        let node = crate::brace_list![
            Brace::str("Reference53"),
            Brace::str("N"),
            Brace::num(53),
            Brace::str(""),
            Brace::List(field_nodes),
            crate::brace_list![Brace::num(0)],
            Brace::List(index_nodes),
            Brace::num(1),
            Brace::str("R"),
            crate::brace_list![Brace::num(0)],
            crate::brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(0),
            Brace::num(0)
        ];
        let schema = DbSchema::from_tables(vec![node]);
        let tables = physical_tables(&schema.view(0).unwrap()).unwrap();
        let definition = definition(&schema, tables.first().unwrap()).unwrap();
        assert_eq!(definition.name, "_Reference53");
        assert_eq!(
            definition
                .fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            [
                "_IDRREF",
                "_VERSION",
                "_MARKED",
                "_PREDEFINEDID",
                "_CODE",
                "_DESCRIPTION"
            ]
        );
        assert_eq!(
            definition.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
            [
                FieldKind::Binary,
                FieldKind::RowVersion,
                FieldKind::Bool,
                FieldKind::Binary,
                FieldKind::VarString,
                FieldKind::VarString
            ]
        );
        assert_eq!(
            definition
                .indexes
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
            [
                "_IDRREFIDX",
                "_REFERENCE53_1",
                "_REFERENCE53_2",
                "_REFERENCE53_3"
            ]
        );
        assert_eq!(
            definition
                .indexes
                .iter()
                .map(|i| i.unique)
                .collect::<Vec<_>>(),
            [true, false, true, true]
        );
    }

    #[test]
    fn file_definition_does_not_inherit_sql_key_count_lowering() {
        use crate::restructure::schema::{IndexEntry, physical_tables};
        use ibcmd_metadata_model::metadata_model::brace::Brace;
        let mut fields = vec![FieldEntry::new(
            "ID",
            false,
            vec![TypeEntry::new("R", 0, 0, "Reference53", 2)],
        )];
        let names: Vec<_> = (0..18).map(|i| format!("Field{i}")).collect();
        fields.extend(
            names
                .iter()
                .map(|name| FieldEntry::new(name, false, vec![TypeEntry::new("N", 10, 0, "", 0)])),
        );
        let index = IndexEntry {
            name: "ByFields".into(),
            unique: true,
            clustered: false,
            fields: names,
        };
        let mut field_nodes = vec![Brace::atom(fields.len())];
        field_nodes.extend(fields.iter().map(FieldEntry::to_brace));
        let node = crate::brace_list![
            Brace::str("Reference53"),
            Brace::str("N"),
            Brace::num(53),
            Brace::str(""),
            Brace::List(field_nodes),
            crate::brace_list![Brace::num(0)],
            crate::brace_list![Brace::num(1), index.to_brace()],
            Brace::num(1),
            Brace::str("R"),
            crate::brace_list![Brace::num(0)],
            crate::brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(0),
            Brace::num(0)
        ];
        let schema = DbSchema::from_tables(vec![node]);
        let tables = physical_tables(&schema.view(0).unwrap()).unwrap();
        let table = tables.first().unwrap();
        assert_eq!(table.indexes[0].columns.len(), 16);
        assert!(!table.indexes[0].unique);
        let native = definition(&schema, table).unwrap();
        assert_eq!(native.indexes[1].fields.len(), 18);
        assert!(native.indexes[1].unique);
    }
}
