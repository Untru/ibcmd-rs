//! Base-configuration ScheduledJob tables and predefined instance records.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, brace::Brace, common::Header, simple::export::scheduled_job_runtime_text,
    xml::MetadataXml,
};
use ibcmd_module_blob::v8_container::{V8Element, build_v8_container, make_v8_element_header};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue, reference_storage_bytes},
    scheduled_jobs::{JobLayout, default_activation_payload, table_entry},
    schema::{DbSchema, PhysicalTable, TableView, physical_tables},
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::restructure::names::DbNames;

pub(super) const KIND: &str = ibcmd_restructure::service_cache::SCHEDULED_JOB_KIND;
pub(super) const TABLE_KIND: &str = JobLayout::TABLE_KIND;

#[derive(Debug)]
pub(super) struct Job {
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
        !method.is_empty()
            && !method
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
            && compiler.index.objects.get(owner).is_some_and(|entry| {
                entry.kind == ibcmd_restructure::service_cache::COMMON_MODULE_KIND
            }),
        "scheduled job method must name a handler in a declared common module"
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
    fn records(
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
        schema.insert_rebuilt(entry);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_module_blob::v8_container::parse_v8_container;

    #[test]
    fn predefined_instance_binds_generation_and_preserves_measured_fields() {
        let mut job = Job {
            uuid: Uuid::from_u128(0x8340_0000_0000_4000_8000_0000_0000_0001).to_string(),
            predefined: true,
            description: "Проверка ".to_owned(),
            key: "ControlKey".to_owned(),
            enabled: false,
            restart_count: 7,
            restart_period: 25,
        };
        let entry = table_entry(53);
        let tables = physical_tables(&TableView::new(&entry).unwrap()).unwrap();
        let [definition] = tables.as_slice() else {
            panic!("expected a single ScheduledJob relation");
        };
        assert_eq!(definition.name, "_ScheduledJobs53");
        let generation = Uuid::from_u128(0x8340_0000_0000_4000_8000_0000_0000_0002);
        let next = Uuid::from_u128(0x8340_0000_0000_4000_8000_0000_0000_0003);
        let first = job.records(definition, generation).unwrap().unwrap();
        let replan = job.records(definition, generation).unwrap().unwrap();
        let later = job.records(definition, next).unwrap().unwrap();
        assert_eq!(first.rows(), replan.rows());
        let [row] = first.rows() else {
            panic!("expected one predefined row");
        };
        assert_ne!(row[0], later.rows()[0][0]);
        assert_eq!(row[1], InitialValue::Text(job.description.clone()));
        assert_eq!(row[2], InitialValue::Text(job.key.clone()));
        assert_eq!(row[8], InitialValue::Boolean(false));
        assert_eq!(row[9], InitialValue::UnsignedDecimal(7));
        assert_eq!(row[10], InitialValue::UnsignedDecimal(25));
        let InitialValue::Blob(activation) = &row[7] else {
            panic!("expected the complete activation container");
        };
        let elements = parse_v8_container(activation).unwrap();
        let [element] = elements.as_slice() else {
            panic!("expected one activation element");
        };
        assert_eq!(element.name, JobLayout::ACTIVATION_STREAM_NAME);
        assert_eq!(
            format!("{:x}", Sha256::digest(&element.data)),
            "4e603da63b7bd1e8c82abf986f4e9cd673e9d1aa6a9de4083a249591d40beca5"
        );
        job.predefined = false;
        assert!(job.records(definition, generation).unwrap().is_none());
    }
}
