//! Source-bound retained ScheduledJob runtime instance transitions. This is
//! deliberately not a first-publication seed or a registry-only leaf.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ChangeOp, ObjectOp, Reason, ReasonClass, RuleId, Verdict};
use ibcmd_module_blob::v8_container::{make_v8_element_header, parse_v8_container};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::inflate_complete_row,
    initial::{InitialDateTime, InitialTableRows, InitialValue, reference_storage_bytes},
    names::DbNames,
    scheduled_jobs::{DescriptorLayout, JobLayout, default_activation_payload, table_entry},
    schema::{DbSchema, PhysicalTable, TableView, physical_tables},
    service_cache::{DB_NAMES, DB_NAMES_EXTENSION_PREFIX, SCHEDULED_JOB_KIND, configuration_rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, RootLeafService, ScheduledJobDefaults,
};
use uuid::Uuid;

use super::{RootRegistryStageProjection, check::Rows, project_root_registry_stage};
use crate::snapshot::ConfigurationSnapshot;

pub(crate) fn candidate(verdict: &Verdict) -> bool {
    !verdict.incomplete
        && verdict.needs_restructuring
        && runtime_reasons(&verdict.reasons)
        && verdict.stats.unreadable == 0
        && verdict.stats.format_upgrades == 0
        && verdict.stats.eds_service_changes == 0
        && verdict.stats.added_files == 0
        && verdict.stats.removed_files == 0
        && verdict
            .objects
            .iter()
            .filter(|o| o.changes != 0)
            .all(|o| o.op == ObjectOp::Changed && o.kind == SCHEDULED_JOB_KIND)
}

/// Only the measured typed property path, not a generic data-class reason.
/// The raw descriptor and complete runtime proof remain a separate obligation.
pub(crate) fn runtime_reason(reason: &Reason) -> bool {
    let path = reason.path_names();
    reason.class == ReasonClass::Data
        && reason.rule == RuleId::ScheduledJobStored
        && reason.kind == SCHEDULED_JOB_KIND
        && matches!(reason.op, Some(ChangeOp::Modified { .. }))
        && reason.path.iter().all(|segment| segment.label.is_none())
        && (matches!(path.as_slice(),[DescriptorLayout::PROPERTY_ROOT,property] if DescriptorLayout::MUTABLE_PROPERTY_NAMES.contains(property))
            || disabled_use_reason(reason))
}

fn property_transition(reason: &Reason, property: &str, old: &str, new: &str) -> bool {
    reason.path_names() == [DescriptorLayout::PROPERTY_ROOT, property]
        && matches!(&reason.op,Some(ChangeOp::Modified{old:before,new:after}) if before==old && after==new)
}

fn disabled_use_reason(reason: &Reason) -> bool {
    property_transition(
        reason,
        DescriptorLayout::USE_PROPERTY,
        DescriptorLayout::XML_TRUE,
        DescriptorLayout::XML_FALSE,
    )
}

pub(crate) fn runtime_reasons(reasons: &[Reason]) -> bool {
    !reasons.is_empty()
        && reasons.iter().all(runtime_reason)
        && reasons
            .iter()
            .filter(|reason| disabled_use_reason(reason))
            .all(|use_reason| {
                reasons.iter().any(|reason| {
                    reason.file_name.eq_ignore_ascii_case(&use_reason.file_name)
                        && property_transition(
                            reason,
                            DescriptorLayout::PREDEFINED_PROPERTY,
                            DescriptorLayout::XML_FALSE,
                            DescriptorLayout::XML_TRUE,
                        )
                })
            })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    pub(crate) definition: PhysicalTable,
    metadata: [u8; 16],
    before: ScheduledJobDefaults,
    after: ScheduledJobDefaults,
}

pub(crate) fn is_job_relation(name: &str) -> bool {
    name.to_ascii_lowercase()
        .strip_prefix(&format!("_{}", JobLayout::TABLE_KIND.to_ascii_lowercase()))
        .is_some_and(|tail| tail.as_bytes().first().is_some_and(u8::is_ascii_digit))
}

impl Table {
    pub(crate) fn column(&self, logical: &str) -> Result<usize> {
        let physical = format!("_{logical}");
        self.definition
            .columns
            .iter()
            .position(|column| column.name.eq_ignore_ascii_case(&physical))
            .context("ScheduledJob definition lacks required runtime column")
    }

    pub(crate) fn id(&self, row: &[InitialValue]) -> Result<[u8; 16]> {
        let Some(InitialValue::Binary16(id)) = row.get(self.column(JobLayout::ID)?) else {
            anyhow::bail!("ScheduledJob runtime row lacks typed identity");
        };
        ensure!(*id != [0; 16], "ScheduledJob instance identity is nil");
        Ok(*id)
    }

    fn predefined(&self, row: &[InitialValue]) -> Result<bool> {
        let Some(InitialValue::Boolean(value)) = row.get(self.column(JobLayout::PREDEFINED)?)
        else {
            anyhow::bail!("ScheduledJob runtime row lacks typed Predefined flag");
        };
        Ok(*value)
    }

    fn validate_rows(&self, rows: &[Vec<InitialValue>], predefined: bool) -> Result<()> {
        let mut identities = BTreeSet::new();
        let mut designated = 0;
        let metadata = self.column(JobLayout::METADATA_ID)?;
        let activation = self.column(JobLayout::ACTIVATION_CONDITION)?;
        // Reuse the schema-owned scalar shape and widths, not the initial
        // defaults. Existing instance values are independent from metadata.
        if !rows.is_empty() {
            InitialTableRows::new(&self.definition, rows.to_vec())?;
        }
        for row in rows {
            ensure!(
                identities.insert(self.id(row)?),
                "duplicate ScheduledJob instance identity"
            );
            ensure!(
                row[metadata] == InitialValue::Binary16(self.metadata),
                "ScheduledJob runtime record belongs to a different metadata identity"
            );
            designated += usize::from(self.predefined(row)?);
            let InitialValue::Blob(bytes) = &row[activation] else {
                anyhow::bail!("ScheduledJob activation condition is not a binary container");
            };
            require_activation(bytes)?;
        }
        ensure!(
            designated == usize::from(predefined),
            "ScheduledJob predefined-instance census differs from the active descriptor"
        );
        Ok(())
    }
}

/// Validate the measured schedule envelope and field shape; never replace its
/// packed bytes. A new schedule layout needs a separately measured decoder.
fn require_activation(bytes: &[u8]) -> Result<()> {
    let elements = parse_v8_container(bytes)?;
    let [element] = elements.as_slice() else {
        anyhow::bail!("ScheduledJob activation has an unexpected stream census");
    };
    let header = make_v8_element_header(JobLayout::ACTIVATION_STREAM_NAME);
    let clocks = 2 * size_of::<u64>();
    ensure!(
        element.name == JobLayout::ACTIVATION_STREAM_NAME
            && element.header.get(clocks..) == header.get(clocks..),
        "ScheduledJob activation stream header differs"
    );
    let observed = parse_row_strict(&element.data)?;
    let template = parse_row_strict(&default_activation_payload())?;
    let (Some(actual), Some(expected)) = (observed.as_list(), template.as_list()) else {
        anyhow::bail!("ScheduledJob activation schedule is not typed brace data");
    };
    let (Some((actual_values, actual_prefix)), Some((expected_values, expected_prefix))) =
        (actual.split_last(), expected.split_last())
    else {
        anyhow::bail!("ScheduledJob activation schedule is empty");
    };
    ensure!(
        actual_prefix == expected_prefix,
        "unrecognized ScheduledJob activation type"
    );
    let (Some(values), Some(sample)) = (actual_values.as_list(), expected_values.as_list()) else {
        anyhow::bail!("ScheduledJob activation body is not a schedule");
    };
    ensure!(
        values.len() == JobLayout::ACTIVATION_FIELD_COUNT
            && sample.len() == JobLayout::ACTIVATION_FIELD_COUNT,
        "unrecognized ScheduledJob activation field census"
    );
    for (slot, value) in values.iter().enumerate() {
        let value = value
            .as_atom()
            .context("ScheduledJob activation field is not an atom")?;
        let date = slot < JobLayout::ACTIVATION_DATE_FIELDS;
        if date {
            ensure!(
                value.len() == 14 && value.bytes().all(|b| b.is_ascii_digit()),
                "invalid ScheduledJob activation date"
            );
            let mut packed = [0u8; 7];
            for (cell, pair) in packed.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
                *cell = ((pair[0] - b'0') << 4) | (pair[1] - b'0');
            }
            InitialDateTime::from_bcd(packed)?;
        } else {
            value
                .parse::<u64>()
                .context("invalid ScheduledJob activation numeric field")?;
        }
    }
    Ok(())
}

/// Runtime table definitions are obtained only from the complete retained
/// descriptor projection, the actual main DBNames, and published DBSchema.
pub(crate) fn tables(
    source: &ConfigurationSnapshot,
    proof: &RootRegistryStageProjection,
) -> Result<Vec<Table>> {
    ensure!(
        proof.source_fingerprint() == source.fingerprint()?,
        "ScheduledJob descriptor proof is stale"
    );
    ensure!(
        !proof.registry.scheduled_jobs.is_empty(),
        "retained ScheduledJob proof has no active cohort"
    );
    ensure!(
        source.params.iter().all(|row| !row
            .name
            .to_ascii_lowercase()
            .starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())),
        "retained ScheduledJob requires a separate extension-bound transition"
    );
    let stored = Rows::new(&source.params)
        .stored(DB_NAMES)
        .context("ScheduledJob DBNames absent")?;
    let names_plain = inflate_complete_row(&stored)?;
    parse_row_strict(&names_plain)?;
    let names = DbNames::parse(&names_plain)?;
    parse_row_strict(&source.published_schema)?;
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut result = Vec::new();
    let mut allocated = BTreeSet::new();
    let mut expected_schema = BTreeSet::new();
    for before in &proof.registry.scheduled_jobs {
        let mut entries = names
            .entries
            .iter()
            .filter(|entry| entry.kind == JobLayout::TABLE_KIND && entry.uuid == before.uuid);
        let entry = entries
            .next()
            .context("ScheduledJob DBNames owner allocation absent")?;
        ensure!(
            entries.next().is_none()
                && entry.number > 0
                && entry.number <= names.max
                && allocated.insert(entry.number)
                && names
                    .entries
                    .iter()
                    .filter(|other| other.number == entry.number)
                    .count()
                    == 1,
            "ambiguous ScheduledJob DBNames allocation"
        );
        let logical = format!("{}{number}", JobLayout::TABLE_KIND, number = entry.number);
        let expected = table_entry(entry.number);
        let mut positions = (0..schema.len()).filter(|&index| {
            schema
                .name_at(index)
                .is_ok_and(|name| name.eq_ignore_ascii_case(&logical))
        });
        let position = positions
            .next()
            .context("ScheduledJob DBSchema relation absent")?;
        ensure!(
            positions.next().is_none()
                && schema.tables()[position] == expected
                && expected_schema.insert(logical.to_ascii_lowercase()),
            "ScheduledJob DBSchema definition differs from measured relation"
        );
        let mut physical = physical_tables(&TableView::new(&expected)?)?;
        ensure!(
            physical.len() == 1,
            "ScheduledJob must have exactly one relation"
        );
        let after = proof
            .registry
            .modified
            .iter()
            .find(|change| change.before.uuid == before.uuid)
            .map(|change| match &change.after.service {
                RootLeafService::ScheduledJobRuntime { defaults } => Ok(defaults.as_ref()),
                _ => anyhow::bail!("retained ScheduledJob service changed"),
            })
            .transpose()?
            .unwrap_or(before);
        let metadata = Uuid::parse_str(&before.uuid)?;
        ensure!(
            !metadata.is_nil() && after.uuid == before.uuid,
            "ScheduledJob metadata identity changed"
        );
        result.push(Table {
            definition: physical.remove(0),
            metadata: reference_storage_bytes(metadata.as_bytes()),
            before: before.clone(),
            after: after.clone(),
        });
    }
    let observed_schema = (0..schema.len())
        .map(|position| schema.name_at(position))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|name| is_job_relation(&format!("_{name}")))
        .map(str::to_ascii_lowercase)
        .collect::<BTreeSet<_>>();
    ensure!(
        expected_schema == observed_schema,
        "ScheduledJob published relation census differs from retained metadata"
    );
    Ok(result)
}

pub(crate) fn prove(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &Verdict,
) -> Result<Option<RootRegistryStageProjection>> {
    if !candidate(verdict) {
        return Ok(None);
    }
    let proof = project_root_registry_stage(source, profile)?;
    ensure!(
        proof.added_rows.is_empty()
            && proof.removed_rows.is_empty()
            && proof.deleted_entries.is_empty()
            && proof.registry.added.is_empty()
            && proof.registry.removed.is_empty()
            && proof.registry.default_roles.is_none()
            && !proof.registry.root_nonmembership_changed,
        "ScheduledJob edit requires a separate membership transition"
    );
    let checked = verdict
        .objects
        .iter()
        .filter(|o| o.changes != 0)
        .map(|o| o.file_name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let owners = proof
        .registry
        .modified
        .iter()
        .map(|change| {
            ensure!(
                change.before.kind == SCHEDULED_JOB_KIND
                    && change.before.uuid == change.after.uuid
                    && change.descriptor_changed
                    && !change.body_changed
                    && !change.registry_header_changed
                    && matches!(
                        change.before.service,
                        RootLeafService::ScheduledJobRuntime { .. }
                    )
                    && matches!(
                        change.after.service,
                        RootLeafService::ScheduledJobRuntime { .. }
                    ),
                "unmeasured ScheduledJob lifecycle"
            );
            Ok(change.before.uuid.clone())
        })
        .collect::<Result<BTreeSet<_>>>()?;
    ensure!(
        !checked.is_empty() && checked == owners,
        "ScheduledJob checker and raw projection inventories differ"
    );
    let old = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    for name in [configuration_rows::ROOT, configuration_rows::VERSION] {
        ensure!(
            !staged.contains(name) || old.same_payload(&staged, name),
            "ScheduledJob edit changes configuration header"
        );
    }
    Ok(Some(proof))
}

#[derive(Clone, Debug)]
pub(crate) struct Census {
    source: [u8; 32],
    tables: Vec<(Table, Vec<Vec<InitialValue>>)>,
}

impl Census {
    pub(crate) fn read<'a>(
        source: &ConfigurationSnapshot,
        tables: Vec<Table>,
        physical: impl IntoIterator<Item = &'a str>,
        mut read: impl FnMut(&Table) -> Result<Vec<Vec<InitialValue>>>,
    ) -> Result<Self> {
        let mut actual = BTreeSet::new();
        for name in physical.into_iter().filter(|name| is_job_relation(name)) {
            ensure!(
                actual.insert(name.to_ascii_lowercase()),
                "ambiguous physical ScheduledJob relation"
            );
        }
        let expected = tables
            .iter()
            .map(|table| table.definition.name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            expected == actual,
            "physical ScheduledJob relation census differs from published schema"
        );
        let mut all_ids = BTreeSet::new();
        let mut result = Vec::new();
        for table in tables {
            let mut rows = read(&table)?;
            table.validate_rows(&rows, table.before.predefined())?;
            for row in &rows {
                ensure!(
                    all_ids.insert(table.id(row)?),
                    "ambiguous ScheduledJob runtime identity across relations"
                );
            }
            rows.sort();
            result.push((table, rows));
        }
        Ok(Self {
            source: source.fingerprint()?,
            tables: result,
        })
    }

    pub(crate) fn plan(
        &self,
        source: &ConfigurationSnapshot,
        proof: &RootRegistryStageProjection,
        generation: Uuid,
    ) -> Result<Vec<Transition>> {
        ensure!(
            source.fingerprint()? == self.source,
            "ScheduledJob runtime census is stale"
        );
        let expected = tables(source, proof)?;
        ensure!(
            self.tables
                .iter()
                .map(|(table, _)| table)
                .eq(expected.iter()),
            "ScheduledJob runtime census belongs to another projection"
        );
        let mut transitions = Vec::new();
        ensure!(
            source
                .validate()?
                .staged
                .is_some_and(|stage| stage.generation == generation),
            "ScheduledJob generated identity belongs to a different stage"
        );
        let preimage_ids = self
            .tables
            .iter()
            .flat_map(|(table, rows)| rows.iter().map(|row| table.id(row)))
            .collect::<Result<BTreeSet<_>>>()?;
        let mut all_ids = BTreeSet::new();
        for (table, before) in &self.tables {
            let mut after = before.clone();
            let mut seed = None;
            let mut removed = None;
            match (table.before.predefined(), table.after.predefined()) {
                (false, true) => {
                    let group = table
                        .after
                        .records(&table.definition, generation)?
                        .context("missing ScheduledJob predefined seed")?;
                    let [row] = group.rows() else {
                        anyhow::bail!("ScheduledJob predefined seed must be exactly one row");
                    };
                    let mut row = row.clone();
                    normalize_seed(&mut row);
                    ensure!(
                        !preimage_ids.contains(&table.id(&row)?),
                        "new predefined ScheduledJob identity already exists in the held preimage"
                    );
                    after.push(row);
                    seed = Some(group);
                }
                (true, false) => {
                    let index = before
                        .iter()
                        .enumerate()
                        .find_map(|(index, row)| match table.predefined(row) {
                            Ok(true) => Some(Ok(index)),
                            Ok(false) => None,
                            Err(error) => Some(Err(error)),
                        })
                        .transpose()?
                        .context("missing designated ScheduledJob predefined instance")?;
                    removed = Some(table.id(&after.remove(index))?);
                }
                _ => {}
            }
            table.validate_rows(&after, table.after.predefined())?;
            for row in &after {
                ensure!(
                    all_ids.insert(table.id(row)?),
                    "ScheduledJob seed identity collides with existing runtime instance"
                );
            }
            after.sort();
            transitions.push(Transition {
                table: table.clone(),
                before: before.clone(),
                after,
                seed,
                removed,
            });
        }
        Ok(transitions)
    }
}

fn normalize_seed(row: &mut [InitialValue]) {
    for value in row {
        match value {
            InitialValue::GeneratedBinary16(bytes) => *value = InitialValue::Binary16(*bytes),
            InitialValue::EmptyString => *value = InitialValue::Text(String::new()),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Transition {
    pub(crate) table: Table,
    pub(crate) before: Vec<Vec<InitialValue>>,
    pub(crate) after: Vec<Vec<InitialValue>>,
    pub(crate) seed: Option<InitialTableRows>,
    pub(crate) removed: Option<[u8; 16]>,
}

impl Transition {
    pub(crate) fn changed(&self) -> bool {
        self.seed.is_some() || self.removed.is_some()
    }
    pub(crate) fn require_preimage(&self, mut rows: Vec<Vec<InitialValue>>) -> Result<()> {
        rows.sort();
        ensure!(
            rows == self.before,
            "ScheduledJob complete runtime preimage changed"
        );
        Ok(())
    }
    pub(crate) fn require_postimage(&self, mut rows: Vec<Vec<InitialValue>>) -> Result<()> {
        rows.sort();
        ensure!(
            rows == self.after,
            "ScheduledJob complete runtime postimage differs"
        );
        Ok(())
    }
}
