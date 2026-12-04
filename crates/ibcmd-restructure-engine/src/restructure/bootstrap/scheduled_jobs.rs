//! Base-configuration ScheduledJob tables and predefined instance records.

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::services::valid_identifier_segment;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, brace::Brace, common::Header, simple::export::scheduled_job_runtime_text,
    xml::MetadataXml,
};
use ibcmd_module_blob::v8_container::{V8Element, build_v8_container, make_v8_element_header};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue, reference_storage_bytes},
    scheduled_jobs::{JobLayout, default_activation_payload, table_entry},
    schema::{DbSchema, PhysicalTable, TableView, physical_tables},
    service_cache::{COMMON_MODULE_KIND, SCHEDULED_JOB_KIND},
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::restructure::names::DbNames;

pub(super) const KIND: &str = SCHEDULED_JOB_KIND;
pub(super) const TABLE_KIND: &str = JobLayout::TABLE_KIND;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub uuid: String,
    predefined: bool,
    description: String,
    key: String,
    enabled: bool,
    restart_count: u64,
    restart_period: u64,
}

/// The caller has independently proved exact reconstruction of the entire
/// descriptor in the closed compiler context, including its method owner.
pub(super) fn decode(
    row: &Brace,
    xml: &[u8],
    header: &Header,
    compiler: &DescriptorContext,
) -> Result<Job> {
    let doc = MetadataXml::parse(xml)?;
    let props = doc
        .object()?
        .child("Properties")
        .context("scheduled job properties")?;
    let text = |name| {
        props
            .child_text(name)
            .with_context(|| format!("missing scheduled job {name}"))
    };
    // Use the schema-owned projection of the exact stored string rather
    // than the XML DOM, whose parsing can normalize an additional CRLF.
    let (description, key) = scheduled_job_runtime_text(row)?;
    ensure!(
        [&description, &key]
            .iter()
            .all(|value| !value.contains('\0') && value.encode_utf16().count() <= 128),
        "scheduled job text exceeds its native field width"
    );
    let restart_count = text("RestartCountOnFailure")?.parse::<u64>()?;
    let restart_period = text("RestartIntervalOnFailure")?.parse::<u64>()?;
    ensure!(
        restart_count <= 999_999_999 && restart_period <= 999_999_999,
        "scheduled job retry values exceed native width"
    );
    let (owner, method) = text("MethodName")?
        .rsplit_once('.')
        .context("scheduled job has no declared method owner")?;
    ensure!(
        valid_identifier_segment(method)
            && compiler
                .index
                .objects
                .get(owner)
                .is_some_and(|entry| entry.kind == COMMON_MODULE_KIND),
        "scheduled job method is not bound to a declared common module and valid handler"
    );
    Ok(Job {
        uuid: header.uuid.clone(),
        predefined: text("Predefined")?.parse::<bool>()?,
        description,
        key,
        enabled: text("Use")?.parse::<bool>()?,
        restart_count,
        restart_period,
    })
}

fn activation() -> Result<Vec<u8>> {
    // Logical stream and schema-owned defaults are stable. The writer
    // canonicalizes container padding and never copies native instance data.
    build_v8_container(&[V8Element {
        name: JobLayout::ACTIVATION_STREAM_NAME.to_owned(),
        header: make_v8_element_header(JobLayout::ACTIVATION_STREAM_NAME),
        data: default_activation_payload(),
    }])
}

impl Job {
    pub fn predefined(&self) -> bool {
        self.predefined
    }

    /// Allocated identity and default instance are both bound by the
    /// caller's retained relation proof, not inferred from runtime values.
    pub fn records(
        &self,
        definition: &PhysicalTable,
        generation: Uuid,
    ) -> Result<Option<InitialTableRows>> {
        if !self.predefined {
            return Ok(None);
        }
        ensure!(
            !generation.is_nil(),
            "predefined job requires a fresh publication identity"
        );
        let metadata = Uuid::parse_str(&self.uuid)?;
        ensure!(!metadata.is_nil(), "nil scheduled job identity");
        let mut digest = Sha256::new();
        digest.update(b"ibcmd-rs/initial-predefined-job/v1");
        digest.update(generation.as_bytes());
        digest.update(metadata.as_bytes());
        let bytes: [u8; 16] = digest.finalize()[..16].try_into().expect("SHA-256 prefix");
        let identity = uuid::Builder::from_random_bytes(bytes).into_uuid();
        use InitialValue as V;
        let row = vec![
            V::GeneratedBinary16(reference_storage_bytes(identity.as_bytes())),
            V::Text(self.description.clone()),
            V::Text(self.key.clone()),
            V::Binary16(reference_storage_bytes(metadata.as_bytes())),
            V::Boolean(true),
            V::Blob(JobLayout::EMPTY_PARAMETERS.to_vec()),
            V::EmptyString,
            V::Blob(activation()?),
            V::Boolean(self.enabled),
            V::UnsignedDecimal(self.restart_count),
            V::UnsignedDecimal(self.restart_period),
            V::UnsignedDecimal(0),
            V::UnsignedDecimal(0),
            V::EmptyDateTime,
            V::EmptyDateTime,
            V::UnsignedDecimal(1),
        ];
        Ok(Some(InitialTableRows::new(definition, vec![row])?))
    }
}

/// The caller has independently reconstructed both complete descriptors.
/// Match every remaining stored field exactly after projecting only the
/// measured mutable defaults; decoded XML equality alone is insufficient.
pub(super) fn require_retained_defaults_only(before: &Brace, after: &Brace) -> Result<()> {
    use ibcmd_restructure::scheduled_jobs::DescriptorLayout as L;
    let mut effective = after.clone();
    let old_fields = before
        .as_list()
        .and_then(|items| items.get(L::PAYLOAD))
        .and_then(Brace::as_list)
        .context("active ScheduledJob payload absent")?;
    let new_fields = effective
        .as_list_mut()
        .and_then(|items| items.get_mut(L::PAYLOAD))
        .and_then(Brace::as_list_mut)
        .context("effective ScheduledJob payload absent")?;
    // Both exact historical profiles instantiate the new disabled
    // predefined job while changing Use true→false and Predefined
    // false→true together. No retained existing instance's Use may be
    // rewritten on the strength of this seed-only observation.
    let measured_disable = old_fields.get(L::PREDEFINED).and_then(Brace::as_atom)
        == Some(L::STORED_FALSE)
        && new_fields.get(L::PREDEFINED).and_then(Brace::as_atom) == Some(L::STORED_TRUE)
        && old_fields.get(L::USE).and_then(Brace::as_atom) == Some(L::STORED_TRUE)
        && new_fields.get(L::USE).and_then(Brace::as_atom) == Some(L::STORED_FALSE);
    if measured_disable {
        *new_fields
            .get_mut(L::USE)
            .context("effective ScheduledJob Use absent")? = old_fields
            .get(L::USE)
            .context("active ScheduledJob Use absent")?
            .clone();
    }
    for slot in L::MUTABLE_DEFAULTS {
        *new_fields
            .get_mut(*slot)
            .context("effective ScheduledJob default absent")? = old_fields
            .get(*slot)
            .context("active ScheduledJob default absent")?
            .clone();
    }
    ensure!(
        &effective == before,
        "retained ScheduledJob changes a field outside the measured defaults"
    );
    Ok(())
}

pub(super) fn append_tables(
    jobs: &[Job],
    names: &DbNames,
    generation: Uuid,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
    initial_rows: &mut Vec<InitialTableRows>,
) -> Result<()> {
    for job in jobs {
        let number = names
            .number_of(&job.uuid, TABLE_KIND)
            .context("scheduled job DBNames allocation missing")?;
        let entry = table_entry(number);
        let definition = physical_tables(&TableView::new(&entry)?)?;
        let [definition] = definition.as_slice() else {
            anyhow::bail!("scheduled job must lower to one physical relation");
        };
        if let Some(records) = job.records(definition, generation)? {
            initial_rows.push(records);
        }
        tables.push(definition.clone());
        schema.append_initial(entry)?;
    }
    Ok(())
}
