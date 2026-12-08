//! Exact-build existing Catalog numbering, using the stored ledger and schema.

use std::collections::BTreeSet;

use super::{FileCatalogReference, Inputs, Prepared, Running};
use crate::metadata_model::brace::NIL_UUID;
use crate::restructure::caches::names_tables::NamesTables;
use crate::restructure::catalog::{
    AttributeFacts, direct_reference_type, retained_catalog_table, type_entries,
};
use crate::restructure::names::{ATTRIBUTE_FIELD_KIND, DbNames, NameEntry};
use crate::restructure::object::{ObjectFacts, ObjectKind};
use crate::restructure::schema::{DbSchema, FieldEntry, SqlType, TableView, field_columns};
use anyhow::{Context, Result, ensure};

/// The exact 1529 Catalog-field transition uses the lowest available name
/// below the published header before advancing the counter. It does not
/// evict historical entries: only holes already present in the read ledger
/// are available. The distinct 27 and 1150 policy remains append-only.
pub(super) struct ReusableNames {
    occupied: BTreeSet<u64>,
    cursor: u64,
    ceiling: u64,
}

fn measured_file_reference(
    attribute: &AttributeFacts,
    reference: Option<&FileCatalogReference>,
    cache: Option<&NamesTables>,
    names: &DbNames,
    schema: &DbSchema,
) -> bool {
    let (Some(reference), Some(cache)) = (reference, cache) else {
        return false;
    };
    if attribute.uuid != reference.attribute {
        return false;
    }
    direct_reference_type(&attribute.pattern_node)
        .and_then(|type_id| retained_catalog_table(type_id, cache, names, schema).ok())
        .is_some_and(|(_, table)| table.sql == reference.table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::brace::parse_row;
    use crate::restructure::caches::names_tables::{Entry, TableRef};

    #[test]
    fn a_file_reference_hint_must_match_both_the_pattern_and_the_stored_table() {
        let owner = "00000000-0000-0000-0000-000000000001";
        let target_type = "00000000-0000-0000-0000-000000000002";
        let attribute_id = "00000000-0000-0000-0000-000000000003";
        let names = DbNames {
            max: 8,
            entries: vec![NameEntry {
                uuid: owner.into(),
                kind: ObjectKind::Catalog.table_kind().into(),
                number: 8,
            }],
        };
        let schema =
            DbSchema::parse(br#"{0,{1,{"Reference8","N",8,"",{0},{0},{0},1,"S",{0},{0},"",0,0}}}"#)
                .unwrap();
        let cache = NamesTables {
            entries: vec![Entry {
                object: owner.into(),
                name: "Catalog.Example".into(),
                russian_name: "Справочник.Example".into(),
                a: 1,
                b: 0,
                table: Some(TableRef {
                    sql: "Reference8".into(),
                    number: 8,
                    type_id: target_type.into(),
                }),
            }],
            rest: Vec::new(),
        };
        let attribute = |pattern: &str| AttributeFacts {
            uuid: attribute_id.into(),
            name: "Member".into(),
            pattern: pattern.into(),
            indexing: Some(0),
            usage: Some(0),
            pattern_node: parse_row(pattern.as_bytes()).unwrap(),
            synonyms: Vec::new(),
        };
        let mut hint = FileCatalogReference {
            attribute: attribute_id.into(),
            table: "Reference8".into(),
        };
        let matches = |attribute: &AttributeFacts, hint: &FileCatalogReference| {
            measured_file_reference(attribute, Some(hint), Some(&cache), &names, &schema)
        };
        let direct = attribute(&format!(r##"{{"Pattern",{{"#",{target_type}}}}}"##));
        assert!(matches(&direct, &hint));
        assert!(!matches(&attribute(r#"{"Pattern",{"B"}}"#), &hint));
        hint.table = "Reference9".into();
        assert!(!matches(&direct, &hint));
    }
}

impl ReusableNames {
    pub(super) fn measured_catalog_scope(
        inputs: &Inputs,
        schema: &DbSchema,
        names: &DbNames,
        prepared: &[Prepared],
        creates_objects: bool,
        cache: Option<&NamesTables>,
        file_catalog_reference: Option<&FileCatalogReference>,
    ) -> Result<Self> {
        let catalog_kind = ObjectKind::Catalog.table_kind();
        let measured_scope = !creates_objects
                && inputs.extension_names.is_empty()
                && inputs.extensions.registered == 0
                && inputs.extensions.tables.is_empty()
                && !prepared.is_empty()
                && prepared.iter().all(|item| {
                    matches!(&item.new, ObjectFacts::Catalog(facts) if !facts.hierarchical && facts.owners == 0 && facts.data_history == 0)
                        && item.old.sections().is_empty()
                        && item.new.sections().is_empty()
                        && !item.change.added.is_empty()
                        && item.change.removed.is_empty()
                        && item.change.retyped.is_empty()
                        && item.change.reindexed.is_empty()
                        && item.change.added.iter().all(|uuid| {
                            item.new.attributes().iter().any(|attribute| {
                                attribute.uuid == *uuid
                                    && attribute.indexing == Some(0)
                                    && attribute.usage == Some(0)
                                    && ((prepared.len() == 1 && item.change.added.len() == 1
                                        && measured_file_reference(attribute, file_catalog_reference, cache, names, schema))
                                        || type_entries(&attribute.pattern_node)
                                        .and_then(|entries| field_columns(&FieldEntry::new(ATTRIBUTE_FIELD_KIND, false, entries)))
                                        .is_ok_and(|columns| matches!(columns.as_slice(), [column] if matches!(column.sql_type, SqlType::NVarChar(_)))))
                            })
                        })
                });
        ensure!(
            measured_scope,
            "1529 reusable-name allocation requires an observed existing plain Catalog own variable-string attribute addition"
        );
        let occupied = names
            .structural_allocation_ledger()?
            .into_keys()
            .collect::<BTreeSet<_>>();
        let mut fields = BTreeSet::new();
        let mut catalog_numbers = BTreeSet::new();
        let mut first_catalog = names.max;
        for entry in &names.entries {
            if entry.uuid != NIL_UUID {
                ensure!(
                    entry.kind == catalog_kind || entry.kind == ATTRIBUTE_FIELD_KIND,
                    "1529 reusable-name allocation requires the measured Catalog ledger"
                );
                if entry.kind == catalog_kind {
                    first_catalog = first_catalog.min(entry.number);
                    catalog_numbers.insert(entry.number);
                } else {
                    fields.insert(entry.number);
                }
            }
        }
        // The measured system prefix is dense, and every observed free slot
        // is bounded by already assigned names. Do not treat an unobserved
        // trailing reservation or an incomplete system ledger as free space.
        ensure!(
            first_catalog > 0
                && occupied.range(..first_catalog).count() as u64 == first_catalog - 1
                && occupied.last() == Some(&names.max)
                && names.entries.iter().all(|entry| {
                    if entry.number < first_catalog {
                        entry.uuid == NIL_UUID
                    } else if entry.uuid == NIL_UUID {
                        entry.kind == ibcmd_restructure::service_cache::CONSTANTS_GROUP_KIND
                    } else {
                        true
                    }
                })
                && names
                    .number_of(
                        NIL_UUID,
                        ibcmd_restructure::service_cache::CONSTANTS_GROUP_KIND
                    )
                    .is_some()
                && prepared
                    .iter()
                    .try_fold(names.max, |last, item| last
                        .checked_add(item.change.added.len() as u64))
                    .is_some_and(|last| last <= i64::MAX as u64),
            "1529 DBNames has an unproven system-prefix or trailing allocation gap"
        );
        // Every physical application field must already have a ledger entry.
        // A missing name in the ledger cannot alone prove a physical hole.
        let mut physical_fields = BTreeSet::new();
        let mut physical_catalogs = BTreeSet::new();
        for position in 0..schema.len() {
            let view = schema.view(position)?;
            let number = view.number()?;
            ensure!(
                number == 0 || occupied.contains(&number),
                "1529 DBSchema has a table number absent from DBNames"
            );
            if catalog_numbers.contains(&number) {
                ensure!(
                    view.name() == format!("{catalog_kind}{number}")
                        && physical_catalogs.insert(number)
                        && view.subtables()?.is_empty(),
                    "1529 reusable-name allocation has an unmeasured Catalog table or subtable"
                );
            }
            Self::validate_fields(
                view,
                catalog_numbers.contains(&number),
                &fields,
                &mut physical_fields,
            )?;
        }
        // A stale historical entry is not just an unavailable number: native
        // 1529 may remove it in this apply. Until that cleanup is modelled, do
        // not publish a structural plan whose final DBNames can differ.
        ensure!(
            physical_fields == fields && physical_catalogs == catalog_numbers,
            "1529 historical DBNames cleanup requires a measured transition"
        );
        Ok(Self {
            occupied,
            cursor: first_catalog,
            ceiling: names.max,
        })
    }

    // System DBSchema legitimately contains nested unnumbered subtables.
    // Those are not the application's Catalog tabular-section transition.
    // Still inspect every field to prove no missing application number.
    fn validate_fields(
        view: TableView<'_>,
        application: bool,
        fields: &BTreeSet<u64>,
        physical_fields: &mut BTreeSet<u64>,
    ) -> Result<()> {
        for field in view.fields()? {
            if let Some(number) = field.name.strip_prefix(ATTRIBUTE_FIELD_KIND) {
                let number = number
                    .parse::<u64>()
                    .context("1529 DBSchema field number")?;
                ensure!(
                    application && fields.contains(&number) && physical_fields.insert(number),
                    "1529 DBSchema has an application field absent from DBNames"
                );
            }
        }
        for subtable in view.subtables()? {
            Self::validate_fields(subtable, false, fields, physical_fields)?;
        }
        Ok(())
    }

    pub(super) fn allocate(&mut self, running: &mut Running, uuid: &str) -> Result<u64> {
        while self.cursor <= self.ceiling && self.occupied.contains(&self.cursor) {
            self.cursor += 1;
        }
        if self.cursor > self.ceiling {
            return running.allocate(uuid, ATTRIBUTE_FIELD_KIND);
        }
        ensure!(
            running
                .names_after
                .number_of(uuid, ATTRIBUTE_FIELD_KIND)
                .is_none(),
            "{uuid} has an entry of kind Fld in DBNames already"
        );
        let number = self.cursor;
        self.cursor += 1;
        ensure!(
            !running
                .names_after
                .entries
                .iter()
                .any(|entry| entry.number == number),
            "1529 proposed a DBNames number already occupied during planning"
        );
        running.names_after.entries.push(NameEntry {
            uuid: uuid.to_ascii_lowercase(),
            kind: ATTRIBUTE_FIELD_KIND.into(),
            number,
        });
        Ok(number)
    }
}
