//! Prove the postimage of newly created, empty tables as one set.
//! Call only after the caller has locked and counted every relation.
use super::{COLUMN_AGGREGATE, PhysicalTable, column_signature, quote};
use std::fmt::Write as _;

const KEY_FIELDS: &str = "oid int NOT NULL, key_name sysname NOT NULL, kind tinyint NOT NULL, \
    unique_flag bit NOT NULL, key_columns nvarchar(max) NOT NULL, PRIMARY KEY(oid, key_name)";

/// Each expected relation and index has exactly one identity. A missing
/// object, duplicate object or key with no visible columns cannot silently
/// disappear in the catalog joins (NOT NULL and primary key constraints).
pub fn assert_new_structures(sql: &mut String, tables: &[&PhysicalTable]) {
    if tables.is_empty() {
        return;
    }
    writeln!(sql, "DECLARE @new_tables TABLE (oid int NOT NULL PRIMARY KEY, signature nvarchar(max) NOT NULL);
DECLARE @new_expected_keys TABLE ({KEY_FIELDS});
DECLARE @new_actual_keys TABLE ({KEY_FIELDS});").unwrap();

    let mut keys = Vec::new();
    for batch in tables.chunks(128) {
        sql.push_str("INSERT INTO @new_tables VALUES\n");
        let mut sep = "";
        for table in batch {
            let oid = format!("OBJECT_ID(N'dbo.{}',N'U')", quote(&table.name));
            let columns = table
                .columns
                .iter()
                .map(column_signature)
                .collect::<Vec<_>>()
                .join(";");
            write!(sql, "{sep}({oid},N'{}')", quote(&columns)).unwrap();
            sep = ",\n";
            for index in &table.indexes {
                keys.push(format!(
                    "({oid},N'{}',{},{},N'{}')",
                    quote(&index.name),
                    if index.clustered { 1 } else { 2 },
                    u8::from(index.unique),
                    quote(&index.columns.join(","))
                ));
            }
            if let Some(pk) = &table.inline_pk {
                keys.push(format!("({oid},N'',1,1,N'{}')", quote(pk)));
            }
        }
        sql.push_str(";\n");
    }
    for batch in keys.chunks(128) {
        writeln!(
            sql,
            "INSERT INTO @new_expected_keys VALUES\n{};",
            batch.join(",\n")
        )
        .unwrap();
    }

    // Column signatures use the same type, width, precision, scale,
    // nullability and ordering as the individual structure guard.
    writeln!(
        sql,
        "IF EXISTS (SELECT oid, signature FROM @new_tables EXCEPT
SELECT c.object_id, {COLUMN_AGGREGATE}
FROM @new_tables x JOIN sys.columns c ON c.object_id=x.oid
JOIN sys.types t ON t.user_type_id=c.user_type_id
GROUP BY c.object_id)
THROW 57504,'new table columns differ from the model',1;"
    )
    .unwrap();

    // LEFT JOIN retains even an unexpected index without a visible key.
    // The primary keys make the two EXCEPTs check multiplicity as well.
    sql.push_str("INSERT INTO @new_actual_keys
SELECT i.object_id, CASE WHEN i.is_primary_key=1 THEN N'' ELSE i.name END,
    i.type, i.is_unique, CASE WHEN COUNT_BIG(*)=COUNT_BIG(c.name) THEN STRING_AGG(CONVERT(nvarchar(max),c.name),N',') WITHIN GROUP (ORDER BY ic.key_ordinal) END
FROM @new_tables x JOIN sys.indexes i ON i.object_id=x.oid
LEFT JOIN sys.index_columns ic ON ic.object_id=i.object_id AND ic.index_id=i.index_id AND ic.key_ordinal>0
LEFT JOIN sys.columns c ON c.object_id=ic.object_id AND c.column_id=ic.column_id
WHERE i.type IN (1, 2)
GROUP BY i.object_id, i.index_id, i.is_primary_key, i.name, i.type, i.is_unique;
IF EXISTS (SELECT * FROM @new_expected_keys EXCEPT SELECT * FROM @new_actual_keys)
OR EXISTS (SELECT * FROM @new_actual_keys EXCEPT SELECT * FROM @new_expected_keys)
THROW 57504,'new table indexes differ from the model',1;
");
}
