//! Exact-build existing Catalog numbering, using the stored ledger and schema.

use std::collections::{BTreeMap, BTreeSet};

use super::{Inputs, Prepared, Running, references::References};
use crate::metadata_model::brace::NIL_UUID;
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

impl ReusableNames {
    pub(super) fn measured_catalog_scope(
        inputs: &Inputs,
        schema: &DbSchema,
        names: &DbNames,
        prepared: &[Prepared],
        creates_objects: bool,
        references: &References<'_>,
    ) -> Result<Self> {
        let catalog_kind = ObjectKind::Catalog.table_kind();
        ensure!(
            !creates_objects
                && inputs.extension_names.is_empty()
                && inputs.extensions.registered == 0
                && inputs.extensions.tables.is_empty()
                && !prepared.is_empty()
                && prepared.iter().all(|item| {
                    (match &item.new {
                        ObjectFacts::Catalog(facts) => {
                            !facts.hierarchical && facts.owners == 0 && facts.data_history == 0
                        }
                        ObjectFacts::Document(facts) => facts.data_history == 0,
                        ObjectFacts::ExchangePlan(_) => true,
                    }) && item.old.sections().is_empty()
                        && item.new.sections().is_empty()
                        && !item.change.added.is_empty()
                        && item.change.removed.is_empty()
                        && item.change.retyped.is_empty()
                        && item.change.reindexed.is_empty()
                }),
            "1529 reusable-name allocation requires an existing ordinary reference-owner own attribute addition"
        );
        let mut full_reference_ledger = false;
        for item in prepared {
            for uuid in &item.change.added {
                let attribute = item
                    .new
                    .attributes()
                    .iter()
                    .find(|attribute| attribute.uuid == *uuid)
                    .context("1529 additive Catalog attribute identity absent")?;
                let usage = if item.new.kind() == ObjectKind::Catalog {
                    Some(0)
                } else {
                    None
                };
                ensure!(
                    attribute.indexing == Some(0) && attribute.usage == usage,
                    "1529 reusable-name allocation requires an unindexed own reference-owner field"
                );
                let columns = field_columns(&FieldEntry::new(
                    ATTRIBUTE_FIELD_KIND,
                    false,
                    references.types(attribute)?,
                ))?;
                match columns.as_slice() {
                    [column] if matches!(column.sql_type, SqlType::NVarChar(_)) => {}
                    [column] if column.sql_type == SqlType::Reference => {
                        full_reference_ledger = true
                    }
                    _ => anyhow::bail!(
                        "1529 reusable-name allocation requires a bound direct reference or variable-string addition"
                    ),
                }
            }
        }
        full_reference_ledger |= names.entries.iter().any(|entry| {
            entry.uuid != NIL_UUID
                && entry.kind != catalog_kind
                && entry.kind != ATTRIBUTE_FIELD_KIND
        });
        let reference_ledger = full_reference_ledger
            .then(|| references.reference_ledger())
            .transpose()?;
        let mut occupied = BTreeSet::new();
        let mut identities = BTreeSet::new();
        let mut fields = BTreeSet::new();
        let mut application_tables = BTreeMap::new();
        let mut first_application = names.max;
        for entry in &names.entries {
            ensure!(
                entry.number > 0
                    && entry.number <= names.max
                    && occupied.insert(entry.number)
                    && identities.insert((entry.uuid.to_ascii_lowercase(), entry.kind.as_str())),
                "1529 DBNames contains a conflicting allocation"
            );
            if entry.uuid != NIL_UUID {
                if entry.kind == ATTRIBUTE_FIELD_KIND {
                    ensure!(
                        reference_ledger
                            .as_ref()
                            .is_none_or(|ledger| ledger.fields.contains_key(&entry.number)),
                        "1529 historical DBNames cleanup requires a measured transition"
                    );
                    fields.insert(entry.number);
                } else {
                    let sql = format!("{}{}", entry.kind, entry.number);
                    ensure!(
                        if let Some(ledger) = &reference_ledger {
                            ledger.tables.get(&entry.number) == Some(&sql)
                        } else {
                            entry.kind == catalog_kind
                        },
                        "1529 reusable-name allocation has an unbound application allocation"
                    );
                    first_application = first_application.min(entry.number);
                    application_tables.insert(entry.number, sql);
                }
            }
        }
        if let Some(ledger) = &reference_ledger {
            ensure!(
                application_tables == ledger.tables
                    && fields == ledger.fields.keys().copied().collect(),
                "1529 retained reference ledger is incomplete"
            );
        }
        let constants = names
            .number_of(
                NIL_UUID,
                ibcmd_restructure::service_cache::CONSTANTS_GROUP_KIND,
            )
            .context("1529 DBNames has no constants-group reservation")?;
        let known_trailing = reference_ledger.as_ref().is_some_and(|ledger| {
            ledger.post_constants_reservations != 0
                && constants.checked_add(ledger.post_constants_reservations) == Some(names.max)
                && occupied.last().is_some_and(|last| *last >= constants)
                && ledger.tables.keys().all(|number| *number < constants)
        });
        // The measured system prefix is dense. Internal holes are bounded by
        // assigned names; trailing holes must be the exact known native
        // post-Consts chart reservations, not arbitrary header slack.
        ensure!(
            first_application > 0
                && occupied.range(..first_application).count() as u64 == first_application - 1
                && (occupied.last() == Some(&names.max) || known_trailing)
                && names.entries.iter().all(|entry| {
                    if entry.number < first_application {
                        entry.uuid == NIL_UUID
                    } else if entry.uuid == NIL_UUID {
                        entry.kind == ibcmd_restructure::service_cache::CONSTANTS_GROUP_KIND
                    } else {
                        true
                    }
                })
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
        let mut physical_application = BTreeSet::new();
        for position in 0..schema.len() {
            let view = schema.view(position)?;
            let number = view.number()?;
            ensure!(
                number == 0 || occupied.contains(&number),
                "1529 DBSchema has a table number absent from DBNames"
            );
            if let Some(sql) = application_tables.get(&number) {
                ensure!(
                    view.name() == sql
                        && physical_application.insert(number)
                        && (reference_ledger.is_some() || view.subtables()?.is_empty()),
                    "1529 reusable-name allocation has an unbound application table or subtable"
                );
            }
            Self::validate_fields(
                view,
                application_tables.contains_key(&number).then_some(number),
                &fields,
                &mut physical_fields,
                reference_ledger.as_ref().map(|ledger| &ledger.fields),
                &occupied,
            )?;
        }
        // A stale historical entry is not just an unavailable number: native
        // 1529 may remove it in this apply. Until that cleanup is modelled, do
        // not publish a structural plan whose final DBNames can differ.
        ensure!(
            physical_fields == fields
                && physical_application == application_tables.keys().copied().collect(),
            "1529 historical DBNames cleanup requires a measured transition"
        );
        Ok(Self {
            occupied,
            cursor: first_application,
            ceiling: names.max,
        })
    }

    // System DBSchema legitimately contains nested unnumbered subtables.
    // Those are not the application's Catalog tabular-section transition.
    // Still inspect every field to prove no missing application number.
    fn validate_fields(
        view: TableView<'_>,
        application: Option<u64>,
        fields: &BTreeSet<u64>,
        physical_fields: &mut BTreeSet<u64>,
        expected_owners: Option<&BTreeMap<u64, u64>>,
        occupied: &BTreeSet<u64>,
    ) -> Result<()> {
        if expected_owners.is_some() {
            let number = view.number()?;
            ensure!(
                number == 0 || occupied.contains(&number),
                "1529 DBSchema has an unallocated subtable number"
            );
        }
        for field in view.fields()? {
            if let Some(number) = field.name.strip_prefix(ATTRIBUTE_FIELD_KIND) {
                let number = number
                    .parse::<u64>()
                    .context("1529 DBSchema field number")?;
                ensure!(
                    application.is_some()
                        && fields.contains(&number)
                        && physical_fields.insert(number)
                        && expected_owners
                            .is_none_or(|owners| owners.get(&number).copied() == application),
                    "1529 DBSchema has an application field absent from DBNames"
                );
            }
        }
        for subtable in view.subtables()? {
            Self::validate_fields(
                subtable,
                None,
                fields,
                physical_fields,
                expected_owners,
                occupied,
            )?;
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
