//! Immutable exact preimages. Payloads stay binary in one pack; row names
//! never become filenames and database connection credentials are not stored.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::initial::{InitialDateTime, InitialTableRows, validate_initial_tables};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapOptions, BootstrapProfile, EnumOrderTransition, ExistingEnumOrderProjection,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::context::PhysicalContext;
use super::physical::TableState;
use super::{empty, populated};
use crate::{
    portable::PublicationPlan,
    snapshot::{
        ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp, logical_stored_row,
    },
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Blob {
    offset: u64,
    length: u64,
    sha256: [u8; 32],
}

struct Pack {
    file: File,
    offset: u64,
}
impl Pack {
    fn add(&mut self, bytes: &[u8]) -> Result<Blob> {
        let length = u64::try_from(bytes.len())?;
        let reference = Blob {
            offset: self.offset,
            length,
            sha256: Sha256::digest(bytes).into(),
        };
        self.offset = self
            .offset
            .checked_add(length)
            .context("recovery pack offset overflow")?;
        self.file.write_all(bytes)?;
        Ok(reference)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    name: String,
    part: u32,
    creation: String,
    modified: String,
    attributes: u32,
    data_size: u64,
    payload: Blob,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    id: i64,
    status: i64,
    current: Blob,
    created: Blob,
    dropped: Blob,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    published_schema: Blob,
    output_schema: Blob,
    schema_storage: Vec<Schema>,
    created: Vec<String>,
    preserved: Vec<TableState>,
    #[serde(default)]
    physical_context: Option<PhysicalContext>,
    #[serde(default)]
    physical_binding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    structural: Option<empty::Recovery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    populated: Option<populated::Recovery>,
    /// Present only in the new first-only seeded format. The descriptor
    /// stage and typed schema must reproduce this complete vector on load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_rows: Option<Vec<InitialTableRows>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    existing_initial_rows: Option<Vec<InitialTableRows>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scheduled_jobs: Option<Vec<super::scheduled_jobs::Preimage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    registration: Option<crate::portable::registrations::RecoveryRows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enum_order: Option<Vec<EnumOrderTransition>>,
    /// Clock and generation needed to replan the generated Node identities.
    /// Both are bound to the exact live configuration postimage at recovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node_seed_parameters: Option<NodeSeedParameters>,
}

const LEGACY_FIRST_FORMAT: &str = "ibcmd-postgres-first-recovery-v1";
const PUBLICATION_FORMAT: &str = "ibcmd-postgres-publication-recovery-v2";
const RESIDENT_FORMAT: &str = "ibcmd-postgres-retained-recovery-v3";
const SEEDED_FIRST_FORMAT: &str = "ibcmd-postgres-seeded-first-recovery-v1";
const NODE_SEEDED_FIRST_FORMAT: &str = "ibcmd-postgres-seeded-first-recovery-v2";
const CORE_SEEDED_FIRST_FORMAT: &str = "ibcmd-postgres-seeded-first-recovery-v3";
const SCHEDULED_JOBS_FORMAT: &str = "ibcmd-postgres-retained-jobs-recovery-v1";
const SCHEDULED_JOB_MEMBERSHIP_FORMAT: &str = "ibcmd-postgres-job-membership-recovery-v1";
const REGISTRATION_FORMAT: &str = "ibcmd-postgres-retained-registration-recovery-v1";
const ENUM_ORDER_FORMAT: &str = "ibcmd-postgres-retained-enum-order-recovery-v1";
const ENUM_REDUCTION_FORMAT: &str = "ibcmd-postgres-retained-enum-reduction-recovery-v1";
const ENUM_REDUCTION_RESIDENT_FORMAT: &str =
    "ibcmd-postgres-retained-enum-reduction-resident-recovery-v1";

fn require_enum_dependents(
    schema: &[u8],
    changes: &[EnumOrderTransition],
    resident: Option<&populated::Recovery>,
) -> Result<()> {
    if let Some(resident) = resident {
        let candidates = super::enum_order::reference_tables(schema, changes)?
            .into_iter()
            .map(|table| table.definition.name.to_ascii_lowercase())
            .collect::<std::collections::BTreeSet<_>>();
        let names = resident.names();
        ensure!(
            !names.is_empty()
                && resident.created.is_empty()
                && names.iter().all(|name| candidates.contains(name)),
            "retained Enum reduction recovery generation contains an unrelated table"
        );
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct NodeSeedParameters {
    generation: [u8; 16],
    clock: InitialDateTime,
}

impl NodeSeedParameters {
    fn from_snapshot(snapshot: &ConfigurationSnapshot) -> Result<Self> {
        let bytes = logical_stored_row(
            "Files",
            &snapshot.files,
            ibcmd_restructure::service_cache::MOBILE_VERSIONS,
        )?
        .context("generated node publication has no mobile generation")?;
        let root = ibcmd_restructure::brace::parse_row_strict(&bytes)?;
        let Some([marker, id]) = root.as_list() else {
            anyhow::bail!("invalid generated node publication identity");
        };
        ensure!(
            marker.as_atom() == Some("1"),
            "invalid mobile generation marker"
        );
        let generation = Uuid::parse_str(id.as_atom().context("mobile generation has no UUID")?)?;
        ensure!(
            !generation.is_nil(),
            "nil generated node publication identity"
        );
        let row = snapshot
            .active
            .first()
            .context("generated node publication has no active rows")?;
        let StoredTimestamp::PostgreSql(text) = &row.creation else {
            anyhow::bail!("generated node publication requires PostgreSQL clock");
        };
        let clock = InitialDateTime::from_sql_clock(text)?;
        // First publication stamps every active row with one exact clock.
        ensure!(
            snapshot
                .active
                .iter()
                .all(|candidate| candidate.creation == row.creation
                    && candidate.modified == row.creation),
            "first publication clocks differ"
        );
        Ok(Self {
            generation: *generation.as_bytes(),
            clock,
        })
    }
}

fn needs_node_parameters(groups: &[InitialTableRows]) -> bool {
    groups.iter().any(|group| {
        group
            .columns()
            .iter()
            .any(|column| column.sql_type == ibcmd_restructure::schema::SqlType::Timestamp)
            || group.rows().iter().flatten().any(|value| {
                matches!(
                    value,
                    ibcmd_restructure::initial::InitialValue::GeneratedBinary16(_)
                )
            })
    })
}

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    let StoredTimestamp::PostgreSql(text) = value else {
        anyhow::bail!("PostgreSQL recovery needs PostgreSQL timestamp representations")
    };
    Ok(text.clone())
}

fn rows(pack: &mut Pack, source: &[StoredRow]) -> Result<Vec<Row>> {
    source
        .iter()
        .map(|row| {
            Ok(Row {
                name: row.name.clone(),
                part: row.part,
                creation: timestamp(&row.creation)?,
                modified: timestamp(&row.modified)?,
                attributes: row.attributes,
                data_size: row.data_size,
                payload: pack.add(&row.bytes)?,
            })
        })
        .collect()
}

pub(super) fn save(
    root: &Path,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    preserved: &[TableState],
    context: &PhysicalContext,
    structural: Option<&empty::Prepared>,
    populated: Option<&populated::Prepared>,
) -> Result<PathBuf> {
    fs::create_dir_all(root).context("create PostgreSQL recovery parent")?;
    let dir = root.join(format!("postgres-publication-{}", Uuid::new_v4().simple()));
    fs::create_dir(&dir)?;
    let mut pack = Pack {
        file: OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("rows.pack"))?,
        offset: 0,
    };
    let active = rows(&mut pack, &source.active)?;
    let staged = rows(&mut pack, &source.staged)?;
    let params = rows(&mut pack, &source.params)?;
    let files = rows(&mut pack, &source.files)?;
    let published_schema = pack.add(&source.published_schema)?;
    let output_schema = pack.add(&plan.output().published_schema)?;
    let schema_storage = source
        .schema_storage
        .iter()
        .map(|row| {
            Ok(Schema {
                id: row.id,
                status: row.status,
                current: pack.add(&row.current_schema)?,
                created: pack.add(&row.new_generation_created)?,
                dropped: pack.add(&row.new_generation_dropped)?,
            })
        })
        .collect::<Result<_>>()?;
    pack.file.sync_all()?;
    let seeded = !plan.initial_rows().is_empty();
    let core_seeded = !plan.existing_initial_rows().is_empty();
    let scheduled_jobs = !plan.scheduled_job_transitions().is_empty();
    let registration = plan
        .registration_transition()
        .filter(|transition| transition.changed());
    let enum_order = !plan.enum_order_transitions().is_empty();
    let enum_reduction = super::enum_order::has_reduction(plan.enum_order_transitions())?;
    let preparation = super::repair::project_settled(source)?;
    let planning_source = super::repair::planning_source(source, &preparation);
    if let Some((_, pending)) = &preparation {
        pending.require_plan(plan)?;
    }
    let node_seed_parameters = (needs_node_parameters(plan.initial_rows()) || core_seeded)
        .then(|| NodeSeedParameters::from_snapshot(plan.output()))
        .transpose()?;
    ensure!(
        !(seeded || core_seeded)
            || (planning_source.validate()?.is_first_application()
                && structural.is_none()
                && populated.is_none()),
        "initial records require a first-only recovery plan"
    );
    ensure!(
        structural.is_none() || populated.is_none(),
        "multiple PostgreSQL physical publication strategies"
    );
    ensure!(
        !scheduled_jobs
            || (!planning_source.validate()?.is_first_application()
                && structural.is_none()
                && populated.is_none()
                && !seeded
                && !core_seeded
                && preparation.is_none()
                && plan.created_tables().is_empty()),
        "retained ScheduledJob recovery cannot mix a separate physical publication strategy"
    );
    ensure!(
        registration.is_none()
            || (!planning_source.validate()?.is_first_application()
                && structural.is_none()
                && populated.is_none()
                && !seeded
                && !core_seeded
                && !scheduled_jobs
                && preparation.is_none()
                && plan.created_tables().is_empty()
                && planning_source.published_schema == plan.output().published_schema),
        "retained registration recovery cannot mix an unrelated physical transition"
    );
    ensure!(
        !enum_order
            || (!planning_source.validate()?.is_first_application()
                && structural.is_none()
                && (populated.is_none() || enum_reduction)
                && !seeded
                && !core_seeded
                && !scheduled_jobs
                && registration.is_none()
                && preparation.is_none()
                && plan.created_tables().is_empty()
                && planning_source.published_schema == plan.output().published_schema),
        "retained Enum recovery cannot mix an unrelated physical transition"
    );
    if enum_order {
        require_enum_dependents(
            &planning_source.published_schema,
            plan.enum_order_transitions(),
            populated.map(|plan| &plan.recovery),
        )?;
    }
    let manifest = Manifest {
        format: if enum_reduction && populated.is_some() {
            ENUM_REDUCTION_RESIDENT_FORMAT
        } else if enum_reduction {
            ENUM_REDUCTION_FORMAT
        } else if enum_order {
            ENUM_ORDER_FORMAT
        } else if registration.is_some() {
            REGISTRATION_FORMAT
        } else if super::scheduled_jobs::has_membership(plan.scheduled_job_transitions()) {
            SCHEDULED_JOB_MEMBERSHIP_FORMAT
        } else if scheduled_jobs {
            SCHEDULED_JOBS_FORMAT
        } else if populated.is_some() {
            RESIDENT_FORMAT
        } else if core_seeded {
            CORE_SEEDED_FIRST_FORMAT
        } else if node_seed_parameters.is_some() {
            NODE_SEEDED_FIRST_FORMAT
        } else if seeded {
            SEEDED_FIRST_FORMAT
        } else {
            PUBLICATION_FORMAT
        }
        .into(),
        source_fingerprint: source.fingerprint()?,
        output_fingerprint: plan.output().fingerprint()?,
        active,
        staged,
        params,
        files,
        published_schema,
        output_schema,
        schema_storage,
        created: populated
            .map(|p| p.recovery.created.clone())
            .or_else(|| structural.map(|plan| plan.created.clone()))
            .unwrap_or_else(|| {
                plan.created_tables()
                    .iter()
                    .map(|t| t.name.to_ascii_lowercase())
                    .chain(super::scheduled_jobs::created_names(
                        plan.scheduled_job_transitions(),
                    ))
                    .collect()
            }),
        preserved: preserved.to_vec(),
        physical_context: Some(context.clone()),
        physical_binding: Some(context.binding(source)?),
        structural: structural.map(|plan| plan.recovery.clone()),
        populated: populated.map(|plan| plan.recovery.clone()),
        initial_rows: seeded.then(|| plan.initial_rows().to_vec()),
        existing_initial_rows: core_seeded.then(|| plan.existing_initial_rows().to_vec()),
        scheduled_jobs: scheduled_jobs
            .then(|| super::scheduled_jobs::preimages(plan.scheduled_job_transitions())),
        registration: registration
            .map(crate::portable::registrations::RecoveryRows::from_transition),
        enum_order: enum_order.then(|| plan.enum_order_transitions().to_vec()),
        node_seed_parameters,
    };
    // A recovery directory is complete only when this file exists and all
    // referenced binary ranges validate. No existing artifact is overwritten.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("manifest.json"))?;
    serde_json::to_writer(&mut file, &manifest)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(dir)
}

pub(super) struct Recovery {
    pub source: ConfigurationSnapshot,
    output_fingerprint: [u8; 32],
    pub created: Vec<String>,
    pub preserved: Vec<TableState>,
    pub created_states: Vec<TableState>,
    pub physical_context: Option<PhysicalContext>,
    pub output_schema: Vec<u8>,
    pub structural: Option<empty::Recovery>,
    pub populated: Option<populated::Recovery>,
    pub initial_rows: Vec<InitialTableRows>,
    pub existing_initial_rows: Vec<InitialTableRows>,
    pub scheduled_jobs: Vec<crate::portable::scheduled_jobs::Transition>,
    pub registration: Option<crate::portable::registrations::Transition>,
    pub enum_order: Option<ExistingEnumOrderProjection>,
    node_seed_parameters: Option<NodeSeedParameters>,
}

pub(super) fn seal(dir: &Path, created: &[TableState]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("postimage.json"))?;
    serde_json::to_writer(&mut file, created)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

impl Recovery {
    pub fn require_postimage(&self, current: &ConfigurationSnapshot) -> Result<()> {
        current.validate()?;
        ensure!(
            current.fingerprint()? == self.output_fingerprint,
            "PostgreSQL postimage changed since first apply; recovery would overwrite later work"
        );
        if let Some(parameters) = &self.node_seed_parameters {
            ensure!(
                &NodeSeedParameters::from_snapshot(current)? == parameters,
                "generated Node seed parameters differ from the live configuration postimage"
            );
        }
        if let Some(changes) =
            crate::portable::scheduled_jobs::definition_changes(&self.source, &self.scheduled_jobs)?
        {
            use ibcmd_restructure::service_cache::{DB_NAMES, DB_NAMES_VERSION};
            ensure!(
                current.published_schema == changes.schema,
                "ScheduledJob recovery live schema differs from derived membership"
            );
            for (name, expected) in [
                (DB_NAMES, changes.names.as_ref().map(|(names, _)| names)),
                (
                    DB_NAMES_VERSION,
                    changes.names.as_ref().map(|(_, version)| version),
                ),
            ] {
                let before =
                    crate::snapshot::logical_stored_row("Params", &self.source.params, name)?
                        .context("ScheduledJob recovery source ledger missing")?;
                ensure!(
                    crate::snapshot::logical_stored_row("Params", &current.params, name)?.as_ref()
                        == Some(expected.unwrap_or(&before)),
                    "ScheduledJob recovery live ledger differs from derived membership"
                );
            }
        }
        if let Some(transition) = &self.registration {
            let generation = self
                .source
                .validate()?
                .staged
                .context("registration recovery has no original staged generation")?
                .generation;
            let projected = transition
                .preimage
                .plan(&self.source, current, generation)?;
            ensure!(
                projected.after == transition.after,
                "PostgreSQL registration recovery postimage is not derived from the exact staged configuration"
            );
        }
        if let Some(proof) = &self.enum_order {
            ensure!(
                current.published_schema == self.source.published_schema,
                "Enum recovery live schema differs"
            );
            for service in &proof.params {
                ensure!(
                    logical_stored_row("Params", &current.params, &service.name)?.as_ref()
                        == Some(&service.bytes),
                    "Enum recovery live cache differs from derived projection"
                );
            }
        }
        Ok(())
    }
}

fn blob(file: &mut File, reference: &Blob) -> Result<Vec<u8>> {
    ensure!(
        reference
            .offset
            .checked_add(reference.length)
            .is_some_and(|end| end <= file.metadata().map(|m| m.len()).unwrap_or(0)),
        "recovery payload range exceeds its pack"
    );
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(usize::try_from(reference.length)?)?;
    bytes.resize(usize::try_from(reference.length)?, 0);
    file.seek(SeekFrom::Start(reference.offset))?;
    file.read_exact(&mut bytes)?;
    ensure!(
        <[u8; 32]>::from(Sha256::digest(&bytes)) == reference.sha256,
        "recovery payload digest differs"
    );
    Ok(bytes)
}

fn unpack_rows(file: &mut File, source: Vec<Row>) -> Result<Vec<StoredRow>> {
    source
        .into_iter()
        .map(|row| {
            Ok(StoredRow {
                name: row.name,
                part: row.part,
                creation: StoredTimestamp::PostgreSql(row.creation),
                modified: StoredTimestamp::PostgreSql(row.modified),
                attributes: row.attributes,
                data_size: row.data_size,
                bytes: blob(file, &row.payload)?,
            })
        })
        .collect()
}

pub(super) fn load(dir: &Path) -> Result<Recovery> {
    let manifest: Manifest = serde_json::from_reader(File::open(dir.join("manifest.json"))?)?;
    let legacy = manifest.format == LEGACY_FIRST_FORMAT;
    let enum_reduction_resident = manifest.format == ENUM_REDUCTION_RESIDENT_FORMAT;
    let resident = manifest.format == RESIDENT_FORMAT || enum_reduction_resident;
    let core_seeded = manifest.format == CORE_SEEDED_FIRST_FORMAT;
    let job_membership = manifest.format == SCHEDULED_JOB_MEMBERSHIP_FORMAT;
    let scheduled_jobs = manifest.format == SCHEDULED_JOBS_FORMAT || job_membership;
    let registration_format = manifest.format == REGISTRATION_FORMAT;
    let enum_reduction_format = manifest.format == ENUM_REDUCTION_FORMAT || enum_reduction_resident;
    let enum_order_format = manifest.format == ENUM_ORDER_FORMAT || enum_reduction_format;
    let node_seeded = manifest.format == NODE_SEEDED_FIRST_FORMAT || core_seeded;
    let seeded = if core_seeded {
        manifest.initial_rows.is_some()
    } else {
        manifest.format == SEEDED_FIRST_FORMAT || node_seeded
    };
    ensure!(
        legacy
            || resident
            || seeded
            || core_seeded
            || scheduled_jobs
            || registration_format
            || enum_order_format
            || manifest.format == PUBLICATION_FORMAT,
        "unsupported PostgreSQL recovery format"
    );
    ensure!(
        manifest.initial_rows.is_some() == seeded,
        "initial record proof does not match PostgreSQL recovery format"
    );
    ensure!(
        manifest.existing_initial_rows.is_some() == core_seeded,
        "existing core record proof does not match PostgreSQL recovery format"
    );
    ensure!(
        manifest.scheduled_jobs.is_some() == scheduled_jobs,
        "retained ScheduledJob preimages do not match PostgreSQL recovery format"
    );
    ensure!(
        manifest.registration.is_some() == registration_format,
        "registration recovery preimage does not match its format"
    );
    ensure!(
        manifest.enum_order.is_some() == enum_order_format,
        "Enum order recovery proof does not match its format"
    );
    ensure!(
        manifest.node_seed_parameters.is_some() == node_seeded,
        "Node seed parameters do not match PostgreSQL recovery format"
    );
    let mut file = File::open(dir.join("rows.pack"))?;
    let schema_storage = manifest
        .schema_storage
        .into_iter()
        .map(|state| {
            Ok(SchemaState {
                id: state.id,
                status: state.status,
                current_schema: blob(&mut file, &state.current)?,
                new_generation_created: blob(&mut file, &state.created)?,
                new_generation_dropped: blob(&mut file, &state.dropped)?,
            })
        })
        .collect::<Result<_>>()?;
    let source = ConfigurationSnapshot {
        active: unpack_rows(&mut file, manifest.active)?,
        staged: unpack_rows(&mut file, manifest.staged)?,
        params: unpack_rows(&mut file, manifest.params)?,
        files: unpack_rows(&mut file, manifest.files)?,
        published_schema: blob(&mut file, &manifest.published_schema)?,
        schema_storage,
    };
    ensure!(
        source.fingerprint()? == manifest.source_fingerprint,
        "recovery source fingerprint differs"
    );
    let preparation = super::repair::project_settled(&source)?;
    let planning_source = super::repair::planning_source(&source, &preparation);
    let source_state = planning_source.validate()?;
    if legacy {
        ensure!(
            preparation.is_none() && source_state.is_first_application(),
            "legacy recovery artifact cannot describe an existing publication"
        );
    } else {
        let context = manifest
            .physical_context
            .as_ref()
            .context("recovery artifact has no physical context")?;
        ensure!(
            manifest.physical_binding.as_deref() == Some(context.binding(&source)?.as_str()),
            "recovery physical source binding differs"
        );
    }
    let output_schema = blob(&mut file, &manifest.output_schema)?;
    ensure!(
        resident == manifest.populated.is_some()
            && !(manifest.populated.is_some() && manifest.structural.is_some())
            && !((seeded || core_seeded)
                && (manifest.populated.is_some() || manifest.structural.is_some())),
        "recovery physical strategy differs from format"
    );
    ensure!(
        preparation.is_none()
            || (source_state.is_first_application()
                && manifest.populated.is_none()
                && manifest.structural.is_none()),
        "pending PostgreSQL recovery requires the first-only strategy"
    );
    if let Some(populated) = &manifest.populated {
        populated.validate(
            &source,
            &output_schema,
            manifest.output_fingerprint,
            &manifest
                .physical_context
                .as_ref()
                .context("retained recovery lacks physical binding")?
                .binding(&source)?,
        )?;
    }
    let initial_rows = manifest.initial_rows.unwrap_or_default();
    let existing_initial_rows = manifest.existing_initial_rows.unwrap_or_default();
    let scheduled_jobs = if let Some(preimages) = manifest.scheduled_jobs {
        let context = manifest
            .physical_context
            .as_ref()
            .context("ScheduledJob recovery lacks its physical context")?;
        ensure!(
            !source_state.is_first_application()
                && preparation.is_none()
                && manifest.structural.is_none()
                && manifest.populated.is_none()
                && (job_membership
                    || manifest.created.is_empty() && source.published_schema == output_schema),
            "ScheduledJob recovery mixes an unrelated physical transition"
        );
        let transitions = super::scheduled_jobs::replan(
            &source,
            context.bootstrap_profile(),
            context.inventory(),
            &preimages,
        )?;
        ensure!(
            super::scheduled_jobs::has_membership(&transitions) == job_membership,
            "ScheduledJob recovery membership differs from format"
        );
        if job_membership {
            let changes =
                crate::portable::scheduled_jobs::definition_changes(&source, &transitions)?
                    .context("ScheduledJob recovery membership proof absent")?;
            ensure!(
                changes.schema == output_schema
                    && super::scheduled_jobs::created_names(&transitions)
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        == manifest.created.iter().collect(),
                "ScheduledJob recovery derived schema or creation census differs"
            );
        }
        transitions
    } else {
        Vec::new()
    };
    let registration = if let Some(preimage) = manifest.registration {
        let context = manifest
            .physical_context
            .as_ref()
            .context("registration recovery lacks physical context")?;
        ensure!(
            !source_state.is_first_application()
                && preparation.is_none()
                && manifest.structural.is_none()
                && manifest.populated.is_none()
                && manifest.created.is_empty()
                && source.published_schema == output_schema,
            "registration recovery mixes an unrelated physical transition"
        );
        let inventory = context.inventory().iter().cloned().collect::<Vec<_>>();
        Some(preimage.bind(&source, context.bootstrap_profile(), &inventory)?)
    } else {
        None
    };
    let enum_order = if let Some(expected) = manifest.enum_order {
        let context = manifest
            .physical_context
            .as_ref()
            .context("Enum recovery lacks physical context")?;
        ensure!(
            !source_state.is_first_application()
                && preparation.is_none()
                && manifest.structural.is_none()
                && (manifest.populated.is_none() || enum_reduction_resident)
                && manifest.created.is_empty()
                && source.published_schema == output_schema
                && !seeded
                && !core_seeded
                && scheduled_jobs.is_empty()
                && registration.is_none(),
            "Enum recovery mixes an unrelated physical transition"
        );
        let proof =
            crate::portable::replan_existing_enum_order(&source, context.bootstrap_profile())?
                .context("Enum recovery source has no projected permutation")?;
        ensure!(
            !expected.is_empty() && proof.tables == expected,
            "Enum recovery rows differ from original staged projection"
        );
        ensure!(
            super::enum_order::has_reduction(&proof.tables)? == enum_reduction_format,
            "Enum reduction recovery proof differs from its format"
        );
        require_enum_dependents(
            &source.published_schema,
            &proof.tables,
            manifest.populated.as_ref(),
        )?;
        ensure!(
            super::physical::enum_order_preimages(&manifest.preserved, &proof.tables)?
                == context.enum_order_preimages(&proof.tables)?,
            "Enum recovery physical preimages differ from bound context"
        );
        Some(proof)
    } else {
        None
    };
    ensure!(
        (needs_node_parameters(&initial_rows) || core_seeded) == node_seeded,
        "Node seed rows differ from recovery version"
    );
    ibcmd_restructure::initial::validate_existing_initial_tables(
        &source.published_schema,
        &existing_initial_rows,
    )?;
    ensure!(
        !core_seeded || !existing_initial_rows.is_empty(),
        "missing existing core seed proof"
    );
    super::physical::seed_preimages(&manifest.preserved, &existing_initial_rows)?;
    if source_state.is_first_application() {
        validate_first_record_proof(
            &source,
            &output_schema,
            manifest.physical_context.as_ref(),
            &initial_rows,
            seeded,
            core_seeded.then_some(existing_initial_rows.as_slice()),
            manifest.node_seed_parameters.as_ref(),
        )?;
    } else {
        ensure!(
            !seeded && !core_seeded && initial_rows.is_empty() && existing_initial_rows.is_empty(),
            "initial records require a first-only recovery source"
        );
    }
    if let Some(structural) = &manifest.structural {
        ensure!(!legacy, "legacy recovery has structural operations");
        structural.require_binding(
            &manifest
                .physical_context
                .as_ref()
                .context("structural recovery lacks physical binding")?
                .binding(&source)?,
        )?;
        structural.validate(&source, &output_schema)?;
    }

    let table_names = |bytes: &[u8]| -> Result<std::collections::BTreeSet<String>> {
        use crate::restructure::schema::{DbSchema, physical_tables};
        let schema = DbSchema::parse(bytes)?;
        let mut names = std::collections::BTreeSet::new();
        for position in 0..schema.len() {
            names.extend(
                physical_tables(&schema.view(position)?)?
                    .into_iter()
                    .map(|t| t.name.to_ascii_lowercase()),
            );
        }
        Ok(names)
    };
    let old = table_names(&source.published_schema)?;
    let new = table_names(&output_schema)?;
    ensure!(
        new.difference(&old)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            == manifest
                .created
                .iter()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>(),
        "recovery new-table inventory differs from schema transition"
    );
    if job_membership {
        ensure!(
            old.difference(&new)
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                == super::scheduled_jobs::dropped_names(&scheduled_jobs)
                    .into_iter()
                    .collect(),
            "ScheduledJob recovery removed-table inventory differs from schema transition"
        );
    }
    let created_states: Vec<TableState> =
        serde_json::from_reader(File::open(dir.join("postimage.json"))?)?;
    let expected = manifest
        .created
        .iter()
        .cloned()
        .chain(
            manifest
                .populated
                .as_ref()
                .map(|p| p.names())
                .or_else(|| {
                    manifest
                        .structural
                        .as_ref()
                        .map(|structural| structural.names())
                })
                .unwrap_or_default(),
        )
        .chain(super::scheduled_jobs::changed_names(&scheduled_jobs))
        .chain(super::registrations::changed_names(registration.as_ref()))
        .chain(super::enum_order::changed_names(
            enum_order
                .as_ref()
                .map(|proof| proof.tables.as_slice())
                .unwrap_or_default(),
        ))
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(
        created_states.len() == expected.len()
            && created_states
                .iter()
                .map(|state| state.name.clone())
                .collect::<std::collections::BTreeSet<_>>()
                == expected,
        "recovery physical table inventory differs"
    );
    Ok(Recovery {
        source,
        output_fingerprint: manifest.output_fingerprint,
        created: manifest.created,
        preserved: manifest.preserved,
        created_states,
        physical_context: manifest.physical_context,
        output_schema,
        structural: manifest.structural,
        populated: manifest.populated,
        initial_rows,
        existing_initial_rows,
        scheduled_jobs,
        registration,
        enum_order,
        node_seed_parameters: manifest.node_seed_parameters,
    })
}

/// The typed initial records are derived from the original staged image, not
/// from the recovery format label. Legacy empty first artifacts use the
/// layout already stored in their root, because they predate the profile
/// binding. Their schema/empty-table checks remain unchanged.
fn initial_profile(
    source: &ConfigurationSnapshot,
    context: Option<&PhysicalContext>,
) -> Result<BootstrapProfile> {
    if let Some(context) = context {
        return Ok(context.bootstrap_profile());
    }
    use ibcmd_metadata_model::metadata_model::root::{ConfigurationShape, export::stored_shape};
    use ibcmd_restructure::{
        configuration_service::{inflate_complete_row, parse_root_plain},
        service_cache::configuration_rows,
    };
    let pointer = logical_stored_row("ConfigSave", &source.staged, configuration_rows::ROOT)?
        .context("first recovery has no staged root")?;
    let identity = parse_root_plain(&inflate_complete_row(&pointer)?)?;
    let descriptor =
        logical_stored_row("ConfigSave", &source.staged, &identity.configuration_uuid)?
            .context("first recovery has no staged configuration descriptor")?;
    let root = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&descriptor)?)?;
    Ok(if stored_shape(&root)? == ConfigurationShape::V76 {
        BootstrapProfile::Platform85
    } else {
        BootstrapProfile::Platform83
    })
}

/// Replan the original staged descriptors. Enumeration records do not depend
/// on runtime facts. A Node seed uses the exact publication identity and
/// clock, which recovery also binds to the actual output snapshot.
fn validate_first_record_proof(
    source: &ConfigurationSnapshot,
    output_schema: &[u8],
    context: Option<&PhysicalContext>,
    rows: &[InitialTableRows],
    seeded: bool,
    existing_rows: Option<&[InitialTableRows]>,
    node_parameters: Option<&NodeSeedParameters>,
) -> Result<()> {
    let preparation = super::repair::project_settled(source)?;
    let source = super::repair::planning_source(source, &preparation);
    let mut options = BootstrapOptions {
        profile: initial_profile(source, context)?,
        ..Default::default()
    };
    let staged_clock = &source
        .staged
        .first()
        .context("seeded first stage is absent")?
        .creation;
    let current_clock = node_parameters.map(|parameters| {
        options.mobile_generation = Uuid::from_bytes(parameters.generation);
        StoredTimestamp::PostgreSql(format!("{}.000000 AD", parameters.clock.sql_text()))
    });
    let now = current_clock.as_ref().unwrap_or(staged_clock);
    let plan = crate::portable::plan_first(source, &options, now)?;
    if let Some((_, pending)) = &preparation {
        pending.require_plan(&plan)?;
        ensure!(
            plan.output().published_schema == output_schema,
            "continued PostgreSQL recovery schema differs from staged preparation"
        );
    }
    require_record_proof(plan.initial_rows(), rows, seeded)?;
    // A downgraded or historical recovery format that omits a seed now
    // known to be required is not a complete proof of this first stage.
    // Treat an absent core proof exactly like an absent new-table proof.
    require_record_proof(
        plan.existing_initial_rows(),
        existing_rows.unwrap_or(&[]),
        existing_rows.is_some(),
    )?;
    if let Some(existing_rows) = existing_rows {
        ibcmd_restructure::initial::validate_existing_initial_tables(output_schema, existing_rows)?;
    }
    if seeded || existing_rows.is_some() {
        validate_initial_tables(plan.created_tables(), rows)?;
        ensure!(
            plan.output().published_schema == output_schema,
            "seeded PostgreSQL recovery records or schema differ from original staged descriptors"
        );
    }
    Ok(())
}

fn require_record_proof(
    expected: &[InitialTableRows],
    records: &[InitialTableRows],
    seeded: bool,
) -> Result<()> {
    ensure!(
        seeded != records.is_empty(),
        "initial records do not match first recovery strategy"
    );
    ensure!(
        expected == records,
        "first recovery initial record proof differs from staged descriptors"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_record_proof_is_required_even_for_a_generated_empty_table() {
        let group = ibcmd_restructure::initial::enumeration(53, &[])
            .unwrap()
            .records;
        let expected = [group];
        assert!(expected[0].rows().is_empty());
        assert!(require_record_proof(&[], &[], false).is_ok());
        assert!(require_record_proof(&expected, &expected, true).is_ok());
        assert!(require_record_proof(&expected, &[], false).is_err());
        assert!(require_record_proof(&expected, &[], true).is_err());
    }

    #[test]
    #[ignore = "requires a retained, explicitly selected PostgreSQL recovery artifact"]
    fn read_only_historical_recovery_artifact_validation() -> Result<()> {
        let path = std::env::var_os("IBCMD_RS_PG_RECOVERY_READ_ONLY_ARTIFACT")
            .context("provide the retained recovery artifact directory")?;
        // Intentionally no connection or recovery executor. This exercises
        // the complete immutable pack, format and typed initial-plan checks.
        let artifact = load(Path::new(&path))?;
        let preparation = crate::postgres_apply::repair::project_settled(&artifact.source)?;
        crate::postgres_apply::repair::planning_source(&artifact.source, &preparation)
            .validate()?;
        Ok(())
    }
}
