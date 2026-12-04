//! Source-bound retained ScheduledJob runtime instance transitions. This is
//! deliberately not a first-publication seed or a registry-only leaf.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ChangeOp, ObjectOp, Reason, ReasonClass, RuleId, Verdict};
use ibcmd_module_blob::v8_container::{make_v8_element_header, parse_v8_container};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::inflate_complete_row,
    initial::{InitialTableRows, InitialValue, reference_storage_bytes},
    names::DbNames,
    scheduled_jobs::{
        DescriptorLayout, JobLayout, default_activation_payload, table_entry,
        validate_schedule_record,
    },
    schema::{DbSchema, PhysicalTable, TableView, physical_tables},
    service_cache::{
        CONFIGURATION_KIND, DB_NAMES, DB_NAMES_EXTENSION_PREFIX, SCHEDULED_JOB_KIND,
        configuration_rows,
    },
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, RootLeafService, ScheduledJobDefaults,
};
use uuid::Uuid;

use super::{RootRegistryStageProjection, check::Rows, project_root_registry_stage};
use crate::snapshot::ConfigurationSnapshot;

pub(crate) fn candidate(verdict: &Verdict) -> bool {
    let changed = || verdict.objects.iter().filter(|o| o.changes != 0);
    let membership = changed().any(|o| o.kind == SCHEDULED_JOB_KIND && o.op != ObjectOp::Changed);
    let removal = changed().any(|o| o.kind == SCHEDULED_JOB_KIND && o.op == ObjectOp::Removed);
    !verdict.incomplete
        && verdict.needs_restructuring != verdict.reasons.is_empty()
        && verdict.reasons.iter().all(|reason| {
            runtime_reason(reason)
                || membership && membership_reason(reason)
                || removal && deletion_reason(reason)
        })
        && verdict.stats.unreadable == 0
        && verdict.stats.format_upgrades == 0
        && verdict.stats.eds_service_changes == 0
        && (membership || verdict.stats.added_files == 0 && verdict.stats.removed_files == 0)
        && changed().any(|o| o.kind == SCHEDULED_JOB_KIND)
        && changed().all(|o| {
            o.kind == SCHEDULED_JOB_KIND
                || membership && o.kind == CONFIGURATION_KIND && o.op == ObjectOp::Changed
        })
}

/// Cheap routing hint when the active ledger has never allocated jobs.
/// The full typed checker/projection, never the hint, admits membership.
pub(crate) fn may_add_definition(source: &ConfigurationSnapshot) -> bool {
    let active = source
        .active
        .iter()
        .filter(|row| row.part == 0)
        .map(|row| row.name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    source.staged.iter().any(|row| {
        row.part == 0
            && Uuid::parse_str(&row.name).is_ok()
            && !active.contains(&row.name.to_ascii_lowercase())
    })
}

pub(crate) fn deletion_reason(reason: &Reason) -> bool {
    reason.rule == RuleId::DeletedRowNotEmpty
        && reason
            .file_name
            .eq_ignore_ascii_case(configuration_rows::DELETED)
}

pub(crate) fn membership_reason(reason: &Reason) -> bool {
    reason.class == ReasonClass::Structure
        && reason.rule == RuleId::ObjectWithStorageAddedOrDropped
        && ((reason.kind == SCHEDULED_JOB_KIND
            && reason.path.is_empty()
            && matches!(reason.op, Some(ChangeOp::Added | ChangeOp::Removed)))
            || (reason.kind == CONFIGURATION_KIND
                && reason.path_names() == [DescriptorLayout::MEMBERSHIP_ROOT, SCHEDULED_JOB_KIND]
                && reason
                    .path
                    .first()
                    .is_some_and(|segment| segment.label.is_none())
                && reason.path.last().is_some_and(|segment| {
                    segment.label.as_ref().is_none_or(|label| !label.is_empty())
                })
                && matches!(
                    reason.op,
                    Some(ChangeOp::Added | ChangeOp::Removed | ChangeOp::Modified { .. })
                )))
}

/// Only a typed closed descriptor property path, not a generic data-class reason.
/// The raw descriptor and complete runtime proof remain a separate obligation.
pub(crate) fn runtime_reason(reason: &Reason) -> bool {
    let path = reason.path_names();
    reason.class == ReasonClass::Data
        && reason.rule == RuleId::ScheduledJobStored
        && reason.kind == SCHEDULED_JOB_KIND
        && matches!(reason.op, Some(ChangeOp::Modified { .. }))
        && reason.path.iter().all(|segment| segment.label.is_none())
        && (matches!(path.as_slice(),[DescriptorLayout::PROPERTY_ROOT,property] if DescriptorLayout::MUTABLE_PROPERTY_NAMES.contains(property))
            || [
                DescriptorLayout::USE_PROPERTY,
                DescriptorLayout::PREDEFINED_PROPERTY,
            ]
            .into_iter()
            .any(|property| {
                property_transition(
                    reason,
                    property,
                    DescriptorLayout::XML_TRUE,
                    DescriptorLayout::XML_FALSE,
                ) || property_transition(
                    reason,
                    property,
                    DescriptorLayout::XML_FALSE,
                    DescriptorLayout::XML_TRUE,
                )
            }))
}

fn property_transition(reason: &Reason, property: &str, old: &str, new: &str) -> bool {
    reason.path_names() == [DescriptorLayout::PROPERTY_ROOT, property]
        && matches!(&reason.op,Some(ChangeOp::Modified{old:before,new:after}) if before==old && after==new)
}

pub(crate) fn runtime_reasons(reasons: &[Reason]) -> bool {
    reasons
        .iter()
        .all(|reason| runtime_reason(reason) || membership_reason(reason))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    pub(crate) definition: PhysicalTable,
    metadata: [u8; 16],
    number: u64,
    before: Option<ScheduledJobDefaults>,
    after: Option<ScheduledJobDefaults>,
}

pub(crate) fn is_job_relation(name: &str) -> bool {
    name.to_ascii_lowercase()
        .strip_prefix(&format!("_{}", JobLayout::TABLE_KIND.to_ascii_lowercase()))
        .is_some_and(|tail| tail.as_bytes().first().is_some_and(u8::is_ascii_digit))
}

impl Table {
    pub(crate) fn created(&self) -> bool {
        self.before.is_none()
    }
    pub(crate) fn dropped(&self) -> bool {
        self.after.is_none()
    }
    pub(crate) fn schedule_removed(&self) -> bool {
        self.before
            .as_ref()
            .is_some_and(ScheduledJobDefaults::has_schedule)
            && !self
                .after
                .as_ref()
                .is_some_and(ScheduledJobDefaults::has_schedule)
    }
    /// Exact retiring Config rows of this already bound definition. The body
    /// can retire independently of the descriptor; no other suffix is owned.
    pub(crate) fn removed_config_rows(&self) -> Vec<String> {
        let Some(before) = &self.before else {
            return Vec::new();
        };
        let owner = before.uuid.to_ascii_lowercase();
        let mut rows = Vec::new();
        if self.dropped() {
            rows.push(owner.clone());
        }
        if self.schedule_removed() {
            rows.push(format!("{owner}{}", JobLayout::SCHEDULE_STORAGE_SUFFIX));
        }
        rows
    }
    fn new(
        number: u64,
        before: Option<ScheduledJobDefaults>,
        after: Option<ScheduledJobDefaults>,
    ) -> Result<Self> {
        let owner = &before
            .as_ref()
            .or(after.as_ref())
            .context("missing ScheduledJob owner")?
            .uuid;
        let id = Uuid::parse_str(owner)?;
        ensure!(
            !id.is_nil()
                && before
                    .as_ref()
                    .zip(after.as_ref())
                    .is_none_or(|(before, after)| before.uuid == after.uuid),
            "ScheduledJob definition identity changed"
        );
        let mut physical = physical_tables(&TableView::new(&table_entry(number))?)?;
        ensure!(
            physical.len() == 1,
            "ScheduledJob must have exactly one relation"
        );
        Ok(Self {
            definition: physical.remove(0),
            metadata: reference_storage_bytes(id.as_bytes()),
            number,
            before,
            after,
        })
    }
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
    validate_schedule_record(expected_values)?;
    validate_schedule_record(actual_values)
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
    let mut names = DbNames::parse(&names_plain)?;
    parse_row_strict(&source.published_schema)?;
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut result = Vec::new();
    let mut allocated = BTreeSet::new();
    let mut allocations = BTreeMap::new();
    for entry in names
        .entries
        .iter()
        .filter(|entry| entry.kind == JobLayout::TABLE_KIND)
    {
        ensure!(
            Uuid::parse_str(&entry.uuid).is_ok_and(|id| !id.is_nil())
                && entry.number > 0
                && entry.number <= names.max
                && allocated.insert(entry.number)
                && allocations
                    .insert(entry.uuid.to_ascii_lowercase(), entry.number)
                    .is_none()
                && names
                    .entries
                    .iter()
                    .filter(|other| other.number == entry.number)
                    .count()
                    == 1,
            "ambiguous ScheduledJob DBNames allocation"
        );
    }
    let mut expected_schema = BTreeSet::new();
    for before in &proof.registry.scheduled_jobs {
        let number = *allocations
            .get(&before.uuid)
            .context("ScheduledJob DBNames owner allocation absent")?;
        let logical = format!("{}{number}", JobLayout::TABLE_KIND);
        let expected = table_entry(number);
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
        let retained = !proof
            .registry
            .removed
            .iter()
            .any(|change| change.uuid == before.uuid);
        result.push(Table::new(
            number,
            Some(before.clone()),
            retained.then(|| after.clone()),
        )?);
    }
    let observed_schema = (0..schema.len())
        .map(|position| schema.name_at(position))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|name| is_job_relation(&format!("_{name}")))
        .map(str::to_ascii_lowercase)
        .collect::<BTreeSet<_>>();
    ensure!(
        expected_schema == observed_schema && result.len() == expected_schema.len(),
        "ScheduledJob published relation census differs from retained metadata"
    );
    // DBNames is a monotonic identity ledger: removed owners keep their
    // allocation but must have no physical/schema relation. A reintroduced
    // same UUID resumes its own allocation, never another retired number.
    for change in &proof.registry.added {
        let RootLeafService::ScheduledJobRuntime { defaults } = &change.service else {
            anyhow::bail!("added ScheduledJob defaults absent")
        };
        let number = if let Some(number) = allocations.get(&defaults.uuid) {
            *number
        } else {
            ensure!(
                names.entries_of(&defaults.uuid).next().is_none(),
                "new ScheduledJob aliases allocated metadata identity"
            );
            let next = names
                .max
                .checked_add(1)
                .filter(|number| *number <= i64::MAX as u64)
                .context("ScheduledJob allocation exhausted")?;
            names.append(&defaults.uuid, JobLayout::TABLE_KIND, next)?;
            next
        };
        result.push(Table::new(number, None, Some(defaults.as_ref().clone()))?);
    }
    ensure!(
        !result.is_empty(),
        "ScheduledJob proof has no definition cohort"
    );
    Ok(result)
}

/// A body-only Schedule addition/removal/replacement may have no changed
/// descriptor in the checker object list. Select it from the active typed
/// root's exact owner identities and actual stage/version delta.
fn schedule_body_hint(source: &ConfigurationSnapshot) -> Result<bool> {
    let old = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    if !source.staged.iter().any(|row| {
        row.name.ends_with(JobLayout::SCHEDULE_STORAGE_SUFFIX)
            || row.name.eq_ignore_ascii_case(configuration_rows::DELETED)
    }) {
        return Ok(false);
    }
    let root = ibcmd_restructure::configuration_service::parse_root_plain(
        &old.complete_content(configuration_rows::ROOT)?
            .context("ScheduledJob root missing")?,
    )?
    .configuration_uuid;
    let tree = parse_row_strict(
        &old.complete_content(&root)?
            .context("ScheduledJob root descriptor missing")?,
    )?;
    let kinds = ibcmd_metadata_model::metadata_model::export::names::root_kinds(&tree);
    let versions = source
        .validate()?
        .staged
        .context("ScheduledJob stage missing")?;
    let effective = versions
        .entries
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    Ok(kinds
        .iter()
        .filter(|(_, kind)| **kind == SCHEDULED_JOB_KIND)
        .any(|(owner, _)| {
            let body = format!("{}{}", owner, JobLayout::SCHEDULE_STORAGE_SUFFIX);
            (staged.contains(&body) && !old.same_payload(&staged, &body))
                || (old.contains(&body) && !effective.contains(&body))
        }))
}

pub(crate) fn prove(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &Verdict,
) -> Result<Option<RootRegistryStageProjection>> {
    let descriptor_candidate = candidate(verdict);
    let schedule_hint = (verdict
        .stats
        .body_rows_by_role
        .contains_key(JobLayout::SCHEDULE_ROLE)
        || verdict.stats.removed_files != 0
        || verdict.stats.added_files != 0)
        && schedule_body_hint(source)?;
    if schedule_hint {
        ensure!(
            descriptor_candidate
                || (!verdict.incomplete
                    && verdict.needs_restructuring != verdict.reasons.is_empty()
                    && verdict.stats.unreadable == 0
                    && verdict.stats.format_upgrades == 0
                    && verdict.stats.eds_service_changes == 0
                    && verdict
                        .objects
                        .iter()
                        .filter(|object| object.changes != 0)
                        .all(|object| object.kind == SCHEDULED_JOB_KIND
                            && object.op == ObjectOp::Changed)
                    && verdict
                        .reasons
                        .iter()
                        .all(|reason| runtime_reason(reason) || deletion_reason(reason))),
            "ScheduledJob schedule change mixes an independent unresolved lifecycle"
        );
    } else if !descriptor_candidate {
        return Ok(None);
    }
    let proof = project_root_registry_stage(source, profile)?;
    let membership = !(proof.registry.added.is_empty() && proof.registry.removed.is_empty());
    let mut projected = BTreeMap::new();
    let mut expected_added = BTreeSet::new();
    let mut expected_removed = BTreeSet::new();
    for (changes, op, rows) in [
        (&proof.registry.added, ObjectOp::Added, &mut expected_added),
        (
            &proof.registry.removed,
            ObjectOp::Removed,
            &mut expected_removed,
        ),
    ] {
        for change in changes {
            ensure!(
                change.kind == SCHEDULED_JOB_KIND
                    && matches!(&change.service, RootLeafService::ScheduledJobRuntime { .. })
                    && projected
                        .insert(change.uuid.clone(), (SCHEDULED_JOB_KIND, op))
                        .is_none(),
                "ScheduledJob membership mixes another lifecycle"
            );
            ensure!(
                rows.insert(change.uuid.clone()),
                "duplicate job definition row"
            );
            if let Some((suffix, true)) = change.service.optional_body() {
                ensure!(
                    rows.insert(format!("{}.{suffix}", change.uuid)),
                    "duplicate job schedule row"
                );
            }
        }
    }
    if membership {
        let root = ibcmd_restructure::configuration_service::parse_root_plain(
            &Rows::new(&source.active)
                .complete_content(configuration_rows::ROOT)?
                .context("ScheduledJob root missing")?,
        )?
        .configuration_uuid
        .to_ascii_lowercase();
        ensure!(
            projected
                .insert(root, (CONFIGURATION_KIND, ObjectOp::Changed))
                .is_none(),
            "ScheduledJob root aliases job"
        );
    }
    ensure!(
        proof.registry.default_roles.is_none() && !proof.registry.root_nonmembership_changed,
        "ScheduledJob edit mixes a Configuration property transition"
    );
    for change in &proof.registry.modified {
        ensure!(
            change.before.kind == SCHEDULED_JOB_KIND
                && change.before.uuid == change.after.uuid
                && (change.descriptor_changed || change.body_changed)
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
        if change.descriptor_changed {
            ensure!(
                projected
                    .insert(
                        change.before.uuid.clone(),
                        (SCHEDULED_JOB_KIND, ObjectOp::Changed)
                    )
                    .is_none(),
                "duplicate changed ScheduledJob identity"
            );
        }
        let before = change
            .before
            .service
            .optional_body()
            .context("ScheduledJob schedule state missing")?;
        let after = change
            .after
            .service
            .optional_body()
            .context("effective ScheduledJob schedule state missing")?;
        ensure!(before.0 == after.0, "ScheduledJob body role changed");
        if before.1 != after.1 {
            let target = if after.1 {
                &mut expected_added
            } else {
                &mut expected_removed
            };
            ensure!(
                target.insert(format!("{}.{}", change.before.uuid, before.0)),
                "duplicate retained Schedule row lifecycle"
            );
        }
    }
    ensure!(
        proof.added_rows == expected_added && proof.removed_rows == expected_removed,
        "ScheduledJob definition/schedule membership has unproved source rows"
    );
    let expected = projected.clone();
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        ensure!(
            projected.remove(&object.file_name.to_ascii_lowercase())
                == Some((object.kind.as_str(), object.op)),
            "ScheduledJob checker names an unproved object"
        );
    }
    ensure!(
        (!expected.is_empty()
            || proof
                .registry
                .modified
                .iter()
                .any(|change| change.body_changed))
            && projected.is_empty(),
        "ScheduledJob checker and raw projection inventories differ"
    );
    for reason in &verdict.reasons {
        if deletion_reason(reason) {
            ensure!(
                !proof.removed_rows.is_empty(),
                "unproved ScheduledJob deletion marker"
            );
            continue;
        }
        let (kind, op) = expected
            .get(&reason.file_name.to_ascii_lowercase())
            .context("unproved ScheduledJob checker reason owner")?;
        let operation_matches = runtime_reason(reason) && *op == ObjectOp::Changed
            || membership_reason(reason)
                && (*kind == CONFIGURATION_KIND
                    && membership
                    && root_membership_reason_bound(&proof, reason)
                    || matches!(
                        (op, &reason.op),
                        (ObjectOp::Added, Some(ChangeOp::Added))
                            | (ObjectOp::Removed, Some(ChangeOp::Removed))
                    ));
        ensure!(
            *kind == reason.kind && operation_matches,
            "unproved ScheduledJob checker reason operation"
        );
    }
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

fn root_membership_reason_bound(proof: &RootRegistryStageProjection, reason: &Reason) -> bool {
    let contains =
        |changes: &[ibcmd_restructure_engine::restructure::bootstrap::RootLeafChange],
         label: Option<&str>| {
            changes.iter().any(|change|matches!(&change.service,RootLeafService::ScheduledJobRuntime{defaults} if label.is_none_or(|label|label==defaults.name())))
        };
    let label = reason
        .path
        .last()
        .and_then(|segment| segment.label.as_deref());
    match &reason.op {
        Some(ChangeOp::Added) => contains(&proof.registry.added, label),
        Some(ChangeOp::Removed) => contains(&proof.registry.removed, label),
        Some(ChangeOp::Modified { old, new }) => {
            label.is_none()
                && contains(&proof.registry.removed, Some(old))
                && contains(&proof.registry.added, Some(new))
        }
        _ => false,
    }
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
            .filter(|table| !table.created())
            .map(|table| table.definition.name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            expected == actual,
            "physical ScheduledJob relation census differs from published schema"
        );
        let mut all_ids = BTreeSet::new();
        let mut result = Vec::new();
        for table in tables {
            let mut rows = if let Some(before) = &table.before {
                let rows = read(&table)?;
                table.validate_rows(&rows, before.predefined())?;
                rows
            } else {
                Vec::new()
            };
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
            let before_flag = table
                .before
                .as_ref()
                .is_some_and(ScheduledJobDefaults::predefined);
            let after_flag = table
                .after
                .as_ref()
                .is_some_and(ScheduledJobDefaults::predefined);
            if table.dropped() {
                // All rows belong to the removed metadata identity (proved
                // at census). A definition removal owns that entire relation.
                after.clear();
            } else {
                match (before_flag, after_flag) {
                    (false, true) => {
                        let group = table
                            .after
                            .as_ref()
                            .context("missing effective ScheduledJob definition")?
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
            }
            table.validate_rows(&after, after_flag)?;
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
        self.table.created()
            || self.table.dropped()
            || self.seed.is_some()
            || self.removed.is_some()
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

/// Shared definition-membership postimage. All adapters consume exactly
/// these schema/ledger changes in the same atomic generation as the rows.
pub(crate) struct DefinitionChanges {
    pub(crate) schema: Vec<u8>,
    pub(crate) names: Option<(Vec<u8>, Vec<u8>)>,
}

pub(crate) fn definition_changes(
    source: &ConfigurationSnapshot,
    transitions: &[Transition],
) -> Result<Option<DefinitionChanges>> {
    if !transitions
        .iter()
        .any(|transition| transition.table.created() || transition.table.dropped())
    {
        return Ok(None);
    }
    use ibcmd_restructure::{
        brace::NIL_UUID, names::version_row, service_cache::CONSTANTS_GROUP_KIND,
    };
    let mut schema = DbSchema::parse(&source.published_schema)?;
    let mut names = DbNames::parse_row(
        &Rows::new(&source.params)
            .stored(DB_NAMES)
            .context("ScheduledJob ledger missing")?,
    )?;
    let original_names = names.clone();
    for transition in transitions
        .iter()
        .filter(|transition| transition.table.dropped())
    {
        let logical = format!("{}{}", JobLayout::TABLE_KIND, transition.table.number);
        ensure!(
            schema.remove(&logical)? == table_entry(transition.table.number),
            "removed ScheduledJob logical relation differs"
        );
    }
    let created = transitions
        .iter()
        .filter(|transition| transition.table.created())
        .collect::<Vec<_>>();
    for transition in created {
        let table = &transition.table;
        let owner = &table
            .after
            .as_ref()
            .context("new job definition absent")?
            .uuid;
        if let Some(number) = names.number_of(owner, JobLayout::TABLE_KIND) {
            ensure!(
                number == table.number,
                "reintroduced ScheduledJob allocation differs"
            );
        } else {
            ensure!(
                names.max.checked_add(1) == Some(table.number),
                "ScheduledJob allocation is not the next ledger number"
            );
            names.append(owner, JobLayout::TABLE_KIND, table.number)?;
        }
        let entry = table_entry(table.number);
        ensure!(
            schema.position(TableView::new(&entry)?.name()).is_none(),
            "new ScheduledJob relation already exists in schema"
        );
        schema.insert_rebuilt(entry);
    }
    if transitions
        .iter()
        .any(|transition| transition.table.created())
        && names.number_of(NIL_UUID, CONSTANTS_GROUP_KIND).is_none()
    {
        let next = names
            .max
            .checked_add(1)
            .filter(|number| *number <= i64::MAX as u64)
            .context("constants singleton allocation exhausted")?;
        names.append(NIL_UUID, CONSTANTS_GROUP_KIND, next)?;
    }
    let names = if names != original_names {
        let generation = source
            .validate()?
            .staged
            .context("ScheduledJob definition stage missing")?
            .generation;
        Some((names.to_row()?, version_row(&generation.to_string())))
    } else {
        None
    };
    Ok(Some(DefinitionChanges {
        schema: schema.to_text(),
        names,
    }))
}

pub(crate) fn publish_definitions(
    output: &mut ConfigurationSnapshot,
    changes: &DefinitionChanges,
    now: &crate::snapshot::StoredTimestamp,
) -> Result<()> {
    use ibcmd_restructure::service_cache::DB_NAMES_VERSION;
    if let Some((names, version)) = &changes.names {
        super::structural::replace(&mut output.params, DB_NAMES, names, false, now)?;
        super::structural::replace(&mut output.params, DB_NAMES_VERSION, version, false, now)?;
    }
    output.published_schema = changes.schema.clone();
    output
        .schema_storage
        .iter_mut()
        .find(|row| row.id == 0)
        .context("ScheduledJob main schema missing")?
        .current_schema = changes.schema.clone();
    Ok(())
}
