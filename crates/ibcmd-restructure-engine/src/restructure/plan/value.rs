//! Native column-copy semantics. SQL text is a rendering, never the input model.

use anyhow::{Context, Result, bail, ensure};

use crate::restructure::schema::{Column, SqlType, TypeEntry, sql_type};

/// Measured empty value-storage payload, shared by typed backend lowerers.
pub use ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES;
const COMPOSITE_DISCRIMINATOR_COLUMN_SUFFIX: &str = "_TYPE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderMarker {
    Item,
    Folder,
}

impl FolderMarker {
    pub fn mssql(self) -> &'static str {
        match self {
            Self::Item => "0x01",
            Self::Folder => "0x00",
        }
    }
}

/// The owning table is explicit, including when the target is a tabular section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderCondition {
    pub table: String,
    pub marker: FolderMarker,
}

/// Logical defaults retain their native role. In particular EmptyDate is not
/// the SQL Server storage date: backend writers must supply its native encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeDefault {
    BooleanFalse,
    /// Undefined discriminator of the measured S1-G composite field.
    UndefinedDiscriminator,
    EmptyReference,
    EmptyTableKey,
    ZeroBinary(u32),
    UndefinedValueStorage,
    NumericZero {
        precision: u32,
        scale: u32,
    },
    IntegerZero,
    EmptyDate,
    EmptyString,
    FixedBlankString(u32),
}

impl NativeDefault {
    fn for_column(column: &Column, entry: Option<&TypeEntry>) -> Result<Self> {
        Ok(match column.sql_type {
            SqlType::Boolean => Self::BooleanFalse,
            SqlType::Reference => Self::EmptyReference,
            SqlType::TableKey => Self::EmptyTableKey,
            SqlType::Binary(1)
                if entry.is_some_and(|entry| entry.tag == super::COMPOSITE_DISCRIMINATOR_TAG)
                    && column.name.ends_with(COMPOSITE_DISCRIMINATOR_COLUMN_SUFFIX) =>
            {
                Self::UndefinedDiscriminator
            }
            SqlType::Binary(length) => Self::ZeroBinary(length),
            SqlType::VarBinaryMax => match entry {
                Some(entry)
                    if entry.a == 0x8000_0000
                        && sql_type(entry).is_ok_and(|kind| kind == SqlType::VarBinaryMax) =>
                {
                    Self::UndefinedValueStorage
                }
                _ => bail!(
                    "no default is verified for the binary column {}",
                    column.name
                ),
            },
            SqlType::Numeric(precision, scale) => Self::NumericZero { precision, scale },
            SqlType::Int | SqlType::BigInt => Self::IntegerZero,
            SqlType::DateTime2 => Self::EmptyDate,
            SqlType::NVarChar(_) | SqlType::NVarCharMax => Self::EmptyString,
            SqlType::NChar(length) => Self::FixedBlankString(length),
            ref other => bail!("no default is known for {other:?} ({})", column.name),
        })
    }

    pub fn mssql(&self) -> String {
        match self {
            Self::BooleanFalse => "0x00".into(),
            Self::UndefinedDiscriminator => format!(
                "0x{}",
                crate::text::hex_upper(&ibcmd_restructure::schema::UNDEFINED_DISCRIMINATOR)
            ),
            Self::EmptyReference => format!("0x{}", "00".repeat(16)),
            Self::EmptyTableKey => format!("0x{}", "00".repeat(4)),
            Self::ZeroBinary(length) => format!("0x{}", "00".repeat(*length as usize)),
            Self::UndefinedValueStorage => format!(
                "0x{}",
                crate::text::hex_upper(UNDEFINED_VALUE_STORAGE_BYTES)
            ),
            Self::NumericZero { precision, scale } => {
                format!("CAST(0 AS NUMERIC({precision}, {scale}))")
            }
            Self::IntegerZero => "0".into(),
            Self::EmptyDate => "CAST('2001-01-01T00:00:00' AS DATETIME2(0))".into(),
            Self::EmptyString => "N''".into(),
            Self::FixedBlankString(length) => {
                format!(
                    "CAST(N'{}' AS NCHAR({length}))",
                    " ".repeat(*length as usize)
                )
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnValue {
    Source {
        table: String,
        column: String,
    },
    Default {
        value: NativeDefault,
        column_type: SqlType,
        when: Option<FolderCondition>,
    },
}

impl ColumnValue {
    pub(super) fn default_for(
        column: &Column,
        owner: &str,
        folder: Option<FolderMarker>,
        entry: Option<&TypeEntry>,
    ) -> Result<Self> {
        let when = if column.nullable {
            Some(FolderCondition {
                table: owner.into(),
                marker: folder.with_context(|| {
                    format!(
                        "no default is verified for the nullable column {}",
                        column.name
                    )
                })?,
            })
        } else {
            None
        };
        Ok(Self::Default {
            value: NativeDefault::for_column(column, entry)?,
            column_type: column.sql_type.clone(),
            when,
        })
    }

    /// `tables` is the object's physical input order, not a SQL expression.
    pub fn mssql(&self, tables: &[&str]) -> Result<String> {
        let alias = |name: &str| -> Result<String> {
            let mut matches = tables
                .iter()
                .enumerate()
                .filter(|(_, table)| **table == name);
            let (position, _) = matches
                .next()
                .with_context(|| format!("copy source table {name} is not bound"))?;
            ensure!(
                matches.next().is_none(),
                "copy source table {name} is bound more than once"
            );
            Ok(format!("T{}", position + 1))
        };
        match self {
            Self::Source { table, column } => Ok(format!("{}.{}", alias(table)?, column)),
            Self::Default {
                value,
                column_type,
                when,
            } => {
                let value = value.mssql();
                if let Some(condition) = when {
                    return Ok(format!(
                        "CAST(CASE WHEN {}._Folder = {} THEN {value} END AS {})",
                        alias(&condition.table)?,
                        condition.marker.mssql(),
                        cast_type(column_type)?
                    ));
                }
                Ok(value)
            }
        }
    }
}

fn cast_type(sql_type: &SqlType) -> Result<String> {
    Ok(match sql_type {
        SqlType::Boolean => "BINARY(1)".into(),
        SqlType::Reference => "BINARY(16)".into(),
        SqlType::TableKey => "BINARY(4)".into(),
        SqlType::Binary(n) => format!("BINARY({n})"),
        SqlType::VarBinary(n) => format!("VARBINARY({n})"),
        SqlType::VarBinaryMax => "VARBINARY(MAX)".into(),
        SqlType::Numeric(p, s) => format!("NUMERIC({p}, {s})"),
        SqlType::Int => "INT".into(),
        SqlType::BigInt => "BIGINT".into(),
        SqlType::DateTime2 => "DATETIME2(0)".into(),
        SqlType::NVarChar(n) => format!("NVARCHAR({n})"),
        SqlType::NVarCharMax => "NVARCHAR(MAX)".into(),
        SqlType::NChar(n) => format!("NCHAR({n})"),
        SqlType::Timestamp => bail!("a timestamp column has no default"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(sql_type: SqlType, nullable: bool) -> Column {
        Column {
            name: "_Fld10".into(),
            sql_type,
            nullable,
            identity: false,
        }
    }

    #[test]
    fn migration_defaults_preserve_logical_roles_and_date_semantics() {
        for (kind, expected) in [
            (SqlType::Boolean, NativeDefault::BooleanFalse),
            (SqlType::Reference, NativeDefault::EmptyReference),
            (SqlType::TableKey, NativeDefault::EmptyTableKey),
            (SqlType::Binary(16), NativeDefault::ZeroBinary(16)),
            (
                SqlType::Numeric(30, 5),
                NativeDefault::NumericZero {
                    precision: 30,
                    scale: 5,
                },
            ),
            (SqlType::BigInt, NativeDefault::IntegerZero),
            (SqlType::DateTime2, NativeDefault::EmptyDate),
            (SqlType::NVarChar(50), NativeDefault::EmptyString),
            (SqlType::NChar(5), NativeDefault::FixedBlankString(5)),
        ] {
            let value =
                ColumnValue::default_for(&column(kind.clone(), false), "_Reference20", None, None)
                    .unwrap();
            assert_eq!(
                value,
                ColumnValue::Default {
                    value: expected,
                    column_type: kind,
                    when: None
                }
            );
        }
        assert_eq!(
            NativeDefault::EmptyDate.mssql(),
            "CAST('2001-01-01T00:00:00' AS DATETIME2(0))"
        );
    }

    #[test]
    fn measured_composite_discriminator_is_typed_undefined_not_zero() {
        let composite = TypeEntry::new("E", 0, 0, "", 0);
        let mut discriminator = column(SqlType::Binary(1), false);
        discriminator.name = "_Fld10_TYPE".into();
        let value =
            ColumnValue::default_for(&discriminator, "_Reference20", None, Some(&composite))
                .unwrap();
        assert_eq!(
            value,
            ColumnValue::Default {
                value: NativeDefault::UndefinedDiscriminator,
                column_type: SqlType::Binary(1),
                when: None,
            }
        );
        assert_eq!(value.mssql(&["_Reference20"]).unwrap(), "0x01");
        assert_eq!(
            ColumnValue::default_for(&discriminator, "_Reference20", None, None)
                .unwrap()
                .mssql(&["_Reference20"])
                .unwrap(),
            "0x00"
        );
    }

    #[test]
    fn a_conditional_default_binds_the_owner_and_copy_binds_the_section() {
        let sources = ["_Reference20", "_Reference20_VT30"];
        let value = ColumnValue::default_for(
            &column(SqlType::Boolean, true),
            sources[0],
            Some(FolderMarker::Folder),
            None,
        )
        .unwrap();
        assert_eq!(
            value.mssql(&sources).unwrap(),
            "CAST(CASE WHEN T1._Folder = 0x00 THEN 0x00 END AS BINARY(1))"
        );
        let copied = ColumnValue::Source {
            table: sources[1].into(),
            column: "_Fld11".into(),
        };
        assert_eq!(copied.mssql(&sources).unwrap(), "T2._Fld11");
        assert!(copied.mssql(&sources[..1]).is_err());
        assert!(copied.mssql(&[sources[1], sources[1]]).is_err());
        assert!(value.mssql(&sources[1..]).is_err());
    }

    #[test]
    fn unsupported_defaults_are_not_fabricated() {
        assert!(
            ColumnValue::default_for(&column(SqlType::Boolean, true), "_Reference20", None, None)
                .is_err()
        );
        for kind in [
            SqlType::Timestamp,
            SqlType::VarBinary(10),
            SqlType::VarBinaryMax,
        ] {
            assert!(
                ColumnValue::default_for(&column(kind, false), "_Reference20", None, None).is_err()
            );
        }
        let entry = TypeEntry::new("B", 0x8000_0000, 0, "", 0);
        let stored = ColumnValue::default_for(
            &column(SqlType::VarBinaryMax, false),
            "_Reference20",
            None,
            Some(&entry),
        )
        .unwrap();
        assert_eq!(
            stored,
            ColumnValue::Default {
                value: NativeDefault::UndefinedValueStorage,
                column_type: SqlType::VarBinaryMax,
                when: None
            }
        );
    }
}
