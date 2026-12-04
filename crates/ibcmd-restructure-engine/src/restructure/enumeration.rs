//! Append values to an existing main-configuration enumeration.

use std::collections::BTreeSet;
use std::fmt::Write;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::descriptor::{ENUM_VALUE_CLASS, enum_value_header, enum_value_records};
use ibcmd_restructure::extension::assert_structure;
use uuid::Uuid;

use crate::metadata_model::brace::{Brace, parse_row};
use crate::restructure::catalog::{md_base, md_synonyms, number_at, record_positions};
use crate::restructure::extensions::{self, ChangedObject};
use crate::restructure::names::DbNames;
use crate::restructure::plan::{Inputs, row_bytes};
use crate::restructure::schema::{DbSchema, PhysicalTable, SqlType, physical_tables};
use crate::si::{self, Insertion, NewRecord};
use crate::text::hex_upper;

#[derive(Debug)]
struct Value {
    uuid: String,
    name: String,
    synonyms: Vec<(String, String)>,
    reference: String,
}

fn read_values(bytes: &[u8], owner: &str, name: &str) -> Result<Vec<Value>> {
    let tree = parse_row(&row_bytes(bytes))?;
    let values = enum_value_records(&tree).context("unmodeled enum descriptor envelope")?;
    let record = tree
        .at(&[1])
        .and_then(Brace::as_list)
        .context("enum owner record")?;
    let tag = number_at(record, 0, "enum record tag")?;
    let (_, header_slot) = record_positions("Enum", tag)?;
    let header = record
        .get(header_slot)
        .and_then(|part| part.at(&[1]))
        .context("enum owner header")?;
    let identity = md_base(header)?;
    ensure!(
        identity.0 == owner && identity.1 == name,
        "enum descriptor identity differs"
    );

    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    values
        .iter()
        .map(|node| {
            let header = enum_value_header(node).context("unmodeled enum value")?;
            let (uuid, name) = md_base(header)?;
            let id = Uuid::parse_str(&uuid)?;
            ensure!(
                !id.is_nil() && ids.insert(id),
                "duplicate or empty enum value id"
            );
            ensure!(
                !name.is_empty()
                    && name.chars().all(|c| c.is_alphanumeric() || c == '_')
                    && names.insert(name.to_lowercase()),
                "duplicate or empty enum value name"
            );
            let synonyms = md_synonyms(header);
            let labels = header
                .at(&[3])
                .and_then(Brace::as_list)
                .context("enum value synonyms")?;
            ensure!(
                labels.len() == 1 + 2 * synonyms.len()
                    && labels[0].as_atom().and_then(|count| count.parse().ok())
                        == Some(synonyms.len())
                    && synonyms
                        .iter()
                        .map(|(language, _)| language)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == synonyms.len(),
                "unmodeled enum value synonyms"
            );
            Ok(Value {
                uuid,
                name,
                synonyms,
                reference: reference_hex(id),
            })
        })
        .collect()
}

/// SQL Server's binary reference encoding for an enum value.
pub fn reference_hex(id: Uuid) -> String {
    let bytes = id.as_bytes();
    hex_upper(&[&bytes[8..], &bytes[6..8], &bytes[4..6], &bytes[..4]].concat())
}

fn appended_values<'a>(old: &[Value], new: &'a [Value]) -> Result<&'a [Value]> {
    let appended = new.get(old.len()..).context("enum values were removed")?;
    ensure!(
        !appended.is_empty()
            && old
                .iter()
                .zip(new)
                .all(|(a, b)| a.uuid == b.uuid && a.name == b.name),
        "enum values must append after the unchanged identity and order of every existing value"
    );
    Ok(appended)
}

#[derive(Debug)]
pub struct Append {
    owner: String,
    name: String,
    table: PhysicalTable,
    retained: usize,
    values: Vec<Value>,
}

impl Append {
    /// Cross-check the staged descriptor with the semantic check's named additions.
    pub fn plan(
        inputs: &Inputs,
        owner: &str,
        name: &str,
        additions: &BTreeSet<String>,
    ) -> Result<Self> {
        let old = read_values(
            inputs
                .staged
                .old_descriptors
                .get(owner)
                .context("active enum descriptor")?,
            owner,
            name,
        )?;
        let values = read_values(
            inputs
                .staged
                .new_descriptors
                .get(owner)
                .context("staged enum descriptor")?,
            owner,
            name,
        )?;
        let appended = appended_values(&old, &values)?;
        ensure!(
            appended
                .iter()
                .map(|value| value.name.clone())
                .collect::<BTreeSet<_>>()
                == *additions,
            "the staged enum tail and the semantic check disagree"
        );
        let names = DbNames::parse_row(&inputs.main_names)?;
        let number = names
            .number_of(owner, "Enum")
            .context("enum table missing in DBNames")?;
        let logical = format!("Enum{number}");
        fn identities(set: &[Value]) -> Vec<(&str, &str)> {
            set.iter()
                .map(|value| (value.uuid.as_str(), value.name.as_str()))
                .collect()
        }
        extensions::check_enum_append(
            &inputs.extensions,
            ChangedObject {
                kind: "Enum",
                name,
                uuid: owner,
                table: &logical,
            },
            &identities(&old),
            &identities(&values),
        )?;
        let schema = DbSchema::parse(&inputs.schema)?;
        let tables = physical_tables(&schema.named(&logical)?)?;
        let [table] = tables.as_slice() else {
            anyhow::bail!("enum must have one physical table");
        };
        let [id, order] = table.columns.as_slice() else {
            anyhow::bail!("enum must have exactly two columns");
        };
        ensure!(
            id.name == "_IDRRef"
                && id.sql_type == SqlType::Binary(16)
                && !id.nullable
                && !id.identity
                && order.name == "_EnumOrder"
                && order.sql_type == SqlType::Numeric(10, 0)
                && !order.nullable
                && !order.identity,
            "unsupported enum table layout for {logical}"
        );
        Ok(Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
            table: table.clone(),
            retained: old.len(),
            values,
        })
    }

    pub fn description(&self) -> String {
        format!(
            "Enum {}: append {} value(s) in {}",
            self.name,
            self.values.len() - self.retained,
            self.table.name
        )
    }

    /// Guard every retained value and its ordinal both before and after the append.
    pub fn write_sql(&self, sql: &mut String) {
        let table = &self.table.name;
        assert_structure(sql, &self.table, "");
        writeln!(sql, "IF EXISTS (SELECT 1 FROM sys.triggers WHERE parent_id = OBJECT_ID(N'dbo.{table}')) THROW 57507, 'Unmodeled trigger on enum table', 1;").unwrap();
        self.guard_rows(sql, &self.values[..self.retained]);
        for (order, value) in self.values.iter().enumerate().skip(self.retained) {
            writeln!(
                sql,
                "INSERT dbo.{table}(_IDRRef, _EnumOrder) VALUES (0x{}, {order});",
                value.reference
            )
            .unwrap();
        }
        self.guard_rows(sql, &self.values);
    }

    fn guard_rows(&self, sql: &mut String, expected: &[Value]) {
        let table = &self.table.name;
        writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK)) <> {} THROW 57506, 'Enum count differs from the configuration', 1;", expected.len()).unwrap();
        if !expected.is_empty() {
            let rows = expected
                .iter()
                .enumerate()
                .map(|(order, value)| format!("(0x{}, {order})", value.reference))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(sql, "IF EXISTS (SELECT v.id, v.ordinal FROM (VALUES {rows}) v(id, ordinal) EXCEPT SELECT _IDRRef, _EnumOrder FROM dbo.{table}) THROW 57506, 'Enum identities or order differ from the configuration', 1;").unwrap();
        }
    }
}

/// Apply the same append in the object registry, preserving all other records.
pub fn update_registry(text: &[u8], appends: &[Append]) -> Result<Vec<u8>> {
    let main = si::parse(text)?;
    let kind = main
        .kind_of_class(ENUM_VALUE_CLASS)
        .context("the registry has no enum-value class")?;
    let mut insertions = Vec::new();
    let mut synonyms = Vec::new();
    for append in appends {
        let index = main
            .index_of(&append.owner)
            .context("the registry has no enum owner")?;
        let children = main
            .children(index)
            .into_iter()
            .filter(|i| main.records[*i].kind == kind)
            .collect::<Vec<_>>();
        let (retained, tail) = append.values.split_at(append.retained);
        ensure!(
            children.len() == retained.len(),
            "the registry lists a different enum prefix"
        );
        for (&index, value) in children.iter().zip(retained) {
            let record = &main.records[index];
            ensure!(
                record.uuid == value.uuid && record.name == value.name,
                "the registry enum prefix differs"
            );
            synonyms.push((index, value.synonyms.clone()));
        }
        let at = main.place(
            &append.owner,
            kind,
            retained.last().map(|value| value.uuid.as_str()),
            None,
        )?;
        let records = tail
            .iter()
            .map(|value| NewRecord {
                uuid: value.uuid.clone(),
                parent: append.owner.clone(),
                kind,
                name: value.name.clone(),
                synonyms: value.synonyms.clone(),
                flags: (0, 0),
            })
            .collect();
        insertions.push(Insertion { at, records });
    }
    let (localized, _) = si::set_synonyms(text, &main, &synonyms)?;
    si::insert_records(&localized, &si::parse(&localized)?, &insertions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brace_list;
    use crate::metadata_model::brace::serialize_row;
    use crate::restructure::extensions::Adoption;
    use crate::restructure::plan::StagedImage;
    use ibcmd_restructure::descriptor::{AdoptedObject, EnumAlias};
    use ibcmd_restructure::descriptor::{Coll, layout};
    use std::collections::BTreeMap;

    const ROOT: &str = "60000000-0000-4000-8000-000000000001";
    const ENUM: &str = "60000000-0000-4000-8000-000000000002";
    const OLD: &str = "01234567-89ab-4cde-8f00-112233445566";
    const NEW: &str = "60000000-0000-4000-8000-000000000004";

    fn descriptor(values: &[(&str, &str, &str)]) -> Vec<u8> {
        let header = |id: &str, name: &str, text: &str| {
            brace_list![
                Brace::num(3),
                brace_list![Brace::num(1), Brace::num(0), Brace::atom(id)],
                Brace::str(name),
                brace_list![Brace::num(1), Brace::str("en"), Brace::str(text)],
            ]
        };
        let spec = layout("Enum").unwrap();
        let (_, header_slot) = record_positions("Enum", 20).unwrap();
        let mut record = vec![Brace::num(0); 21];
        record[0] = Brace::num(20);
        record[header_slot] = brace_list![Brace::num(0), header(ENUM, "Status", "Status")];
        let mut root = vec![
            Brace::num(1),
            Brace::list(record),
            Brace::atom(spec.collections.len()),
        ];
        root.extend(spec.collections.iter().map(|(id, kind)| {
            let mut collection = vec![Brace::atom(id)];
            if matches!(kind, Coll::EnumValues) {
                collection.push(Brace::atom(values.len()));
                collection.extend(values.iter().map(|(uuid, name, text)| {
                    brace_list![
                        brace_list![Brace::num(0), header(uuid, name, text)],
                        Brace::num(0),
                    ]
                }));
            } else {
                collection.push(Brace::num(0));
            }
            Brace::list(collection)
        }));
        serialize_row(&Brace::list(root))
    }

    fn inputs(values: &[(&str, &str, &str)]) -> Inputs {
        let mut names = DbNames {
            max: 0,
            entries: vec![],
        };
        names.append(ENUM, "Enum", 71).unwrap();
        let schema = br#"{0,{1,{"Enum71","N",71,"",{2,{"ID",0,{1,{"R",0,0,"Enum71",2}},"",0},{"EnumOrder",0,{1,{"N",10,0,"",0}},"",0}},{0},{1,{"ByOrder",1,{2,"EnumOrder","ID"},0,0,0,{0},0,0}},1,"R",{0},{0},"",0,0}}}"#;
        Inputs {
            schema: schema.to_vec(),
            main_names: names.to_row().unwrap(),
            staged: StagedImage {
                old_descriptors: BTreeMap::from([(
                    ENUM.into(),
                    descriptor(&[(OLD, "Open", "Open")]),
                )]),
                new_descriptors: BTreeMap::from([(ENUM.into(), descriptor(values))]),
                ..StagedImage::default()
            },
            ..Inputs::default()
        }
    }

    #[test]
    fn the_same_tail_is_written_to_sql_and_the_search_registry() {
        let appended = Append::plan(
            &inputs(&[(OLD, "Open", "Now open"), (NEW, "Closed", "Closed")]),
            ENUM,
            "Status",
            &BTreeSet::from(["Closed".into()]),
        )
        .unwrap();
        let mut sql = String::new();
        appended.write_sql(&mut sql);
        assert!(sql.contains("_Enum71") && sql.contains("TABLOCKX") && sql.contains("EXCEPT"));
        assert!(sql.contains("(0x8F001122334455664CDE89AB01234567, 0)"));
        assert!(sql.contains(
            "INSERT dbo._Enum71(_IDRRef, _EnumOrder) VALUES (0x80000000000000044000000060000000, 1)"
        ));
        assert_eq!(sql.matches("INSERT dbo._Enum71").count(), 1);

        let registry = format!(
            "{{4,\n{{3,cf4abeab-37b2-11d4-940f-008048da11f9,0c89c792-16c3-11d5-b1a2-0050bae0a776,{}}},\n{{3,\n{ROOT},00000000-0000-0000-0000-000000000000,0,\"Root\",{{1,0}},0,0,\n{ENUM},{ROOT},1,\"Status\",{{1,0}},0,0,\n{OLD},{ENUM},2,\"Open\",{{1,1,{{\"en\",\"Open\"}}}},0,0}}\n}}",
            ENUM_VALUE_CLASS
        );
        let updated = update_registry(registry.as_bytes(), &[appended]).unwrap();
        let records = si::parse(&updated).unwrap().records;
        assert_eq!(
            records
                .iter()
                .map(|item| item.uuid.as_str())
                .collect::<Vec<_>>(),
            [ROOT, ENUM, OLD, NEW]
        );
        assert_eq!(records[3].parent, ENUM);
        assert!(String::from_utf8(updated).unwrap().contains("Now open"));
    }

    #[test]
    fn order_and_identity_changes_refuse_the_entire_append() {
        let additions = BTreeSet::from(["Closed".into()]);
        for values in [
            [(NEW, "Closed", "Closed"), (OLD, "Open", "Open")],
            [(NEW, "Open", "Open"), (OLD, "Closed", "Closed")],
            [(OLD, "Open", "Open"), (OLD, "Closed", "Closed")],
        ] {
            assert!(Append::plan(&inputs(&values), ENUM, "Status", &additions).is_err());
        }
        assert!(
            Append::plan(
                &inputs(&[(OLD, "Open", "Open"), (NEW, "Closed", "Closed")]),
                ENUM,
                "Status",
                &BTreeSet::from(["Different".into()]),
            )
            .is_err()
        );
    }

    #[test]
    fn a_borrowed_enum_does_not_own_its_main_table_or_values() {
        let mut inputs = inputs(&[(OLD, "Open", "Open"), (NEW, "Closed", "Closed")]);
        inputs.extensions.registered = 1;
        inputs.extensions.adoptions_read = true;
        inputs.extensions.adoptions.push(Adoption {
            extension: "TestExtension".into(),
            image: "active",
            object: AdoptedObject {
                uuid: ROOT.into(),
                row: ROOT.into(),
                name: "Status".into(),
                extends: Some(ENUM.into()),
                enum_aliases: Some(vec![EnumAlias {
                    base_uuid: OLD.into(),
                    name: "Open".into(),
                }]),
                register_aliases: None,
            },
        });
        let additions = BTreeSet::from(["Closed".into()]);
        assert!(Append::plan(&inputs, ENUM, "Status", &additions).is_ok());
        inputs.extensions.tables.insert("Enum71".into());
        assert!(Append::plan(&inputs, ENUM, "Status", &additions).is_err());
        inputs.extensions.tables.clear();
        inputs.extensions.adoptions[0]
            .object
            .enum_aliases
            .as_mut()
            .unwrap()[0]
            .base_uuid = NEW.into();
        assert!(Append::plan(&inputs, ENUM, "Status", &additions).is_err());
        inputs.extensions.adoptions[0].image = "staged";
        inputs.extensions.adoptions[0]
            .object
            .enum_aliases
            .as_mut()
            .unwrap()[0]
            .name = "Closed".into();
        assert!(Append::plan(&inputs, ENUM, "Status", &additions).is_ok());
    }
}
