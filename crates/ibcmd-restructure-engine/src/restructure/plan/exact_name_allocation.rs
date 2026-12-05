//! Exact-build retained own-field numbering, using the stored ledger and schema.

use std::collections::{BTreeMap, BTreeSet};

use super::{Inputs, Prepared, Running, references::References};
use crate::metadata_model::brace::NIL_UUID;
use crate::restructure::names::{ATTRIBUTE_FIELD_KIND, DbNames, NameEntry};
use crate::restructure::object::{ObjectFacts, ObjectKind};
use crate::restructure::schema::{DbSchema, FieldEntry, SqlType, TableView, field_columns};
use anyhow::{Context, Result, ensure};

/// Native physical names carry the schema-owned field kind and its decimal
/// allocation before any storage-specific suffix. Keep the whole number so
/// that Fld55 never matches Fld550 or another field's column.
pub(super) fn physical_field_number(column: &str) -> Option<u64> {
    let folded = column.to_ascii_lowercase();
    let prefix = format!("_{}", ATTRIBUTE_FIELD_KIND.to_ascii_lowercase());
    let suffix = folded.strip_prefix(&prefix)?;
    let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
    suffix.get(..digits)?.parse().ok()
}

/// Exact 1529 uses the lowest available number below the published header
/// before advancing the counter. Previously retired entries are still
/// occupied during allocation; the measured subsequent allocation removes
/// them only when publishing the new ledger. 27 and 1150 stay append-only.
pub(super) struct ReusableNames {
    occupied: BTreeSet<u64>,
    previously_retired: BTreeSet<u64>,
    allocated: bool,
    cursor: u64,
    ceiling: u64,
    known_trailing: bool,
}

impl ReusableNames {
    pub(super) fn measured_owner_scope(
        inputs: &Inputs,
        schema: &DbSchema,
        names: &DbNames,
        prepared: &[Prepared],
        creates_objects: bool,
        references: &References<'_>,
    ) -> Result<Self> {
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
                        ObjectFacts::RetainedPhysical(facts) => !facts.has_folder(),
                        ObjectFacts::RetainedInformationRegister(_) => true,
                    }) && item.old.sections().is_empty()
                        && item.new.sections().is_empty()
                        && (!item.change.added.is_empty() || !item.change.removed.is_empty())
                        && item.change.retyped.is_empty()
                        && item.change.reindexed.is_empty()
                }),
            "1529 reusable-name allocation requires an existing ordinary reference-owner own field membership change"
        );
        for item in prepared {
            for (uuid, owner) in item
                .change
                .added
                .iter()
                .map(|uuid| (uuid, &item.new))
                .chain(item.change.removed.iter().map(|uuid| (uuid, &item.old)))
            {
                let attribute = owner
                    .attributes()
                    .iter()
                    .find(|attribute| attribute.uuid == *uuid)
                    .context("1529 own attribute identity absent")?;
                let usage = if matches!(
                    owner.kind(),
                    ObjectKind::Catalog | ObjectKind::CharacteristicChart
                ) {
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
                    [column] if column.sql_type == SqlType::Reference => {}
                    _ => anyhow::bail!(
                        "1529 reusable-name allocation requires a bound direct reference or variable-string field"
                    ),
                }
            }
        }
        // Historical retirement needs the complete metadata graph even for
        // a plain Catalog whose changed field is a primitive string.
        // A newly measured register-target edit does not extend the
        // admission of an unrelated reference-owner stage. Those stages
        // retain their existing complete reference-family ledger contract.
        let register_scope = prepared
            .iter()
            .any(|item| item.old.kind() == ObjectKind::InformationRegister);
        let reference_ledger = references.reference_ledger(register_scope)?;
        let mut occupied = BTreeSet::new();
        let mut previously_retired = BTreeSet::new();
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
                    if reference_ledger.fields.contains_key(&entry.number) {
                        fields.insert(entry.number);
                    } else {
                        let id = uuid::Uuid::parse_str(&entry.uuid)?;
                        ensure!(
                            !id.is_nil()
                                && !reference_ledger.active_or_staged_identities.contains(&id),
                            "1529 historical DBNames identity still belongs to the active or staged metadata graph"
                        );
                        previously_retired.insert(entry.number);
                    }
                } else {
                    let sql = format!("{}{}", entry.kind, entry.number);
                    ensure!(
                        reference_ledger.tables.get(&entry.number) == Some(&sql),
                        "1529 reusable-name allocation has an unbound application allocation"
                    );
                    first_application = first_application.min(entry.number);
                    application_tables.insert(entry.number, sql);
                }
            }
        }
        ensure!(
            application_tables == reference_ledger.tables
                && fields == reference_ledger.fields.keys().copied().collect(),
            "1529 retained reference ledger is incomplete"
        );
        // The direct-reference retirement sequence does not establish the
        // delayed historical eviction policy of an independent register.
        // Accept only an initially live ledger for a register membership
        // operation until the exact subsequent native sequence is measured.
        ensure!(
            previously_retired.is_empty() || !reference_ledger.has_information_register,
            "1529 retained register historical name lifetime requires independent measurement"
        );
        let constants = names
            .number_of(
                NIL_UUID,
                ibcmd_restructure::service_cache::CONSTANTS_GROUP_KIND,
            )
            .context("1529 DBNames has no constants-group reservation")?;
        let known_trailing = reference_ledger.post_constants_reservations != 0
            && constants.checked_add(reference_ledger.post_constants_reservations)
                == Some(names.max)
            && occupied.last().is_some_and(|last| *last >= constants)
            && reference_ledger
                .tables
                .keys()
                .all(|number| *number < constants);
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
        // Historical names remain occupied for allocation, but cannot name
        // a physical table, subtable or current field.
        let physical_allocations = occupied
            .difference(&previously_retired)
            .copied()
            .collect::<BTreeSet<_>>();
        for position in 0..schema.len() {
            let view = schema.view(position)?;
            let number = view.number()?;
            ensure!(
                number == 0 || physical_allocations.contains(&number),
                "1529 DBSchema has a table number absent from DBNames"
            );
            if let Some(sql) = application_tables.get(&number) {
                ensure!(
                    view.name() == sql && physical_application.insert(number),
                    "1529 reusable-name allocation has an unbound application table or subtable"
                );
            }
            Self::validate_fields(
                view,
                application_tables.contains_key(&number).then_some(number),
                &fields,
                &mut physical_fields,
                &reference_ledger.fields,
                &physical_allocations,
            )?;
        }
        ensure!(
            physical_fields == fields
                && physical_application == application_tables.keys().copied().collect(),
            "1529 active DBNames and physical allocation census differs"
        );
        Ok(Self {
            occupied,
            previously_retired,
            allocated: false,
            cursor: first_application,
            ceiling: names.max,
            known_trailing,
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
        expected_owners: &BTreeMap<u64, u64>,
        occupied: &BTreeSet<u64>,
    ) -> Result<()> {
        let number = view.number()?;
        ensure!(
            number == 0 || occupied.contains(&number),
            "1529 DBSchema has an unallocated subtable number"
        );
        for field in view.fields()? {
            if let Some(number) = field.name.strip_prefix(ATTRIBUTE_FIELD_KIND) {
                let number = number
                    .parse::<u64>()
                    .context("1529 DBSchema field number")?;
                ensure!(
                    application.is_some()
                        && fields.contains(&number)
                        && physical_fields.insert(number)
                        && expected_owners.get(&number).copied() == application,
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
        self.allocated = true;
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

    /// Only the names proved retired at the start of this apply are cleaned
    /// after a subsequent allocation. Current removals remain in the ledger.
    pub(super) fn finish(&self, running: &mut Running) -> Result<BTreeSet<u64>> {
        if !self.allocated || self.previously_retired.is_empty() {
            // Although the names remain allocated, their physical columns
            // must still be absent before publishing another generation.
            return Ok(self.previously_retired.clone());
        }
        let before = running.names_after.entries.len();
        running.names_after.entries.retain(|entry| {
            !(entry.kind == ATTRIBUTE_FIELD_KIND && self.previously_retired.contains(&entry.number))
        });
        ensure!(
            before - running.names_after.entries.len() == self.previously_retired.len(),
            "1529 retired name census changed during allocation"
        );
        // Evicting a historical allocation at the upper bound while using
        // a lower free number must not publish new, unmeasured header slack.
        // The only admitted trailing reservation is the same measured chart
        // reservation that was already proved on the preimage.
        ensure!(
            running
                .names_after
                .entries
                .iter()
                .map(|entry| entry.number)
                .max()
                == Some(running.names_after.max)
                || (self.known_trailing && running.names_after.max == self.ceiling),
            "1529 historical eviction would create an unproven trailing allocation gap"
        );
        Ok(self.previously_retired.clone())
    }
}
