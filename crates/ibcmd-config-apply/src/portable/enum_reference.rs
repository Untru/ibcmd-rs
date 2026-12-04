//! Schema-derived migration of live references to removed EnumValue records.
//! No physical table/column is selected by an application object name.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    schema::{
        DbSchema, FieldEntry, PhysicalTable, ReferenceColumnLayout, TableView, physical_tables,
        reference_column_layout,
    },
    service_cache::ENUM_KIND,
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

type RemovedValues = BTreeSet<[u8; 16]>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReferenceField {
    pub layout: ReferenceColumnLayout,
    pub removed: BTreeMap<[u8; 4], RemovedValues>,
}

impl ReferenceField {
    pub fn matches(&self, id: &[u8; 16], table_type: Option<&[u8; 4]>) -> bool {
        if self.layout.target.is_some() {
            self.removed.values().any(|ids| ids.contains(id))
        } else {
            table_type
                .and_then(|number| self.removed.get(number))
                .is_some_and(|ids| ids.contains(id))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReferenceTable {
    pub definition: PhysicalTable,
    pub fields: Vec<ReferenceField>,
}

fn fields(
    fields: &[FieldEntry],
    removed: &BTreeMap<String, ([u8; 4], RemovedValues)>,
) -> Result<Vec<ReferenceField>> {
    let mut result = Vec::new();
    for field in fields {
        let Some(layout) = reference_column_layout(field)? else {
            continue;
        };
        let targets = match &layout.target {
            Some(target) => removed
                .get(target)
                .into_iter()
                .map(|(number, ids)| (*number, ids.clone()))
                .collect::<BTreeMap<_, _>>(),
            None => removed
                .values()
                .map(|(number, ids)| (*number, ids.clone()))
                .collect(),
        };
        if !targets.is_empty() {
            result.push(ReferenceField {
                layout,
                removed: targets,
            });
        }
    }
    Ok(result)
}

pub(crate) fn plan(
    schema: &DbSchema,
    changes: &[EnumOrderTransition],
) -> Result<Vec<ReferenceTable>> {
    let mut removed = BTreeMap::new();
    for change in changes {
        let values = change.removed_references()?;
        if values.is_empty() {
            continue;
        }
        let logical = change
            .before
            .table()
            .strip_prefix('_')
            .context("Enum generated relation name")?;
        let number = logical
            .strip_prefix(ENUM_KIND)
            .context("Enum generated allocation family")?
            .parse::<u32>()?;
        ensure!(
            number > 0
                && schema.named(logical)?.number()? == u64::from(number)
                && removed
                    .insert(logical.to_owned(), (number.to_be_bytes(), values))
                    .is_none(),
            "ambiguous removed Enum storage identity"
        );
    }
    if removed.is_empty() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        let allocation = owner.number()?;
        ensure!(
            removed.iter().all(
                |(logical, (number, _))| u64::from(u32::from_be_bytes(*number)) != allocation
                    || logical == owner.name()
            ),
            "removed Enum table number aliases another physical allocation"
        );
        let owner_fields = owner.fields()?;
        let main = fields(&owner_fields, &removed)?;
        let mut selected = Vec::new();
        if !main.is_empty() {
            selected.push((format!("_{}", owner.name()), main));
        }
        for sub in owner.subtables()? {
            let mut declared = sub.fields()?;
            for name in owner.separators_b()? {
                let field = owner_fields
                    .iter()
                    .find(|field| field.name == name)
                    .context("missing owner separator field")?;
                declared.push(field.clone());
            }
            let candidates = fields(&declared, &removed)?;
            if !candidates.is_empty() {
                selected.push((format!("_{}_{}", owner.name(), sub.name()), candidates));
            }
        }
        if selected.is_empty() {
            continue;
        }
        let definitions = physical_tables(&owner)?;
        for (name, fields) in selected {
            ensure!(
                seen.insert(name.to_ascii_lowercase()),
                "duplicate Enum dependent physical relation"
            );
            let definition = definitions
                .iter()
                .find(|table| table.name == name)
                .context("dependent relation absent from physical schema")?
                .clone();
            for field in &fields {
                let layout = &field.layout;
                for column in std::iter::once(&layout.id)
                    .chain(layout.table_type.iter())
                    .chain(layout.discriminator.iter())
                    .chain(&layout.inactive)
                {
                    ensure!(
                        definition
                            .columns
                            .iter()
                            .filter(|actual| *actual == column)
                            .count()
                            == 1,
                        "Enum dependent field differs from physical schema"
                    );
                }
            }
            result.push(ReferenceTable { definition, fields });
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::{
        initial::{enumeration, reference_storage_bytes},
        schema::{TypeEntry, constant_main_entry, enum_main_entry},
    };

    #[test]
    fn plan_selects_typed_and_generic_references_but_not_record_identities() {
        let id = [0x25; 16];
        let prior = enumeration(53, &[id]).unwrap();
        let change = EnumOrderTransition {
            owner: "test".into(),
            before: prior.records,
            after: enumeration(53, &[]).unwrap().records,
        };
        let r =
            |target: &str| TypeEntry::new("R", 0, 0, target, if target.is_empty() { 4 } else { 3 });
        let discriminator = || TypeEntry::new("E", 0, 0, "", 0);
        let schema = DbSchema::from_tables(vec![
            prior.schema_entry,
            enum_main_entry(70).unwrap(),
            constant_main_entry(54, 55, vec![r("Enum53")]).unwrap(),
            constant_main_entry(
                56,
                57,
                vec![
                    discriminator(),
                    TypeEntry::new("L", 0, 0, "", 0),
                    r("Enum53"),
                ],
            )
            .unwrap(),
            constant_main_entry(58, 59, vec![discriminator(), r("")]).unwrap(),
            constant_main_entry(60, 61, vec![r("Enum70")]).unwrap(),
        ]);
        let tables = plan(&schema, &[change]).unwrap();
        assert_eq!(tables.len(), 3);
        let wire = reference_storage_bytes(&id);
        let simple = &tables[0].fields[0];
        assert!(simple.layout.discriminator.is_none() && simple.matches(&wire, None));
        let union = &tables[1].fields[0];
        assert!(
            union.layout.discriminator.is_some()
                && union.layout.table_type.is_none()
                && union.layout.inactive.len() == 1
                && union.matches(&wire, None)
        );
        let generic = &tables[2].fields[0];
        assert!(generic.layout.discriminator.is_some() && generic.layout.table_type.is_some());
        assert!(generic.matches(&wire, Some(&53u32.to_be_bytes())));
        assert!(
            !generic.matches(&wire, Some(&70u32.to_be_bytes())) && !generic.matches(&wire, None)
        );
    }
}
