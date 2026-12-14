//! Read-only replay of sealed PostgreSQL first-publication artifacts.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::root::{ConfigurationShape, export::stored_shape};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    schema::{DbSchema, physical_tables},
    service_cache::configuration_rows,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use serde::Deserialize;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

use super::{Blob, Reader, Row, Schema, require_roster};
use crate::snapshot::{ConfigurationSnapshot, repair::logical_stored_row};

const FIRST_V1: &str = "ibcmd-postgres-first-recovery-v1";
const PUBLICATION_V2: &str = "ibcmd-postgres-publication-recovery-v2";
const RELATION_POSTIMAGE: &str = "recovery physical table inventory differs";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstManifest {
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
    preserved: Vec<Relation>,
    physical_context: Option<Box<RawValue>>,
    physical_binding: Option<String>,
}

#[derive(Deserialize)]
struct Relation {
    name: String,
    rows: u64,
}

#[derive(Deserialize)]
struct PhysicalScope {
    profile: Profile,
    inventory: BTreeSet<String>,
    preserved: Vec<Relation>,
}

#[derive(Deserialize)]
enum Profile {
    Platform83,
    Platform85,
}

impl Profile {
    fn bootstrap(&self) -> BootstrapProfile {
        match self {
            Self::Platform83 => BootstrapProfile::Platform83,
            Self::Platform85 => BootstrapProfile::Platform85,
        }
    }
}

fn stored_profile(source: &ConfigurationSnapshot) -> Result<BootstrapProfile> {
    let root = logical_stored_row("ConfigSave", &source.staged, configuration_rows::ROOT)?
        .context("first recovery has no staged root")?;
    let identity = parse_root_plain(&inflate_complete_row(&root)?)?;
    let descriptor =
        logical_stored_row("ConfigSave", &source.staged, &identity.configuration_uuid)?
            .context("first recovery has no Configuration descriptor")?;
    let data = ibcmd_restructure::brace::parse_row_strict(&inflate_complete_row(&descriptor)?)?;
    Ok(match stored_shape(&data)? {
        ConfigurationShape::V76 => BootstrapProfile::Platform85,
        _ => BootstrapProfile::Platform83,
    })
}

fn relation_names(data: &[u8]) -> Result<BTreeSet<String>> {
    let schema = DbSchema::parse(data)?;
    let mut names = BTreeSet::new();
    for position in 0..schema.len() {
        for table in physical_tables(&schema.view(position)?)? {
            names.insert(table.name.to_ascii_lowercase());
        }
    }
    Ok(names)
}

fn load_and_validate(directory: &Path, expected_format: &str) -> Result<()> {
    require_roster(directory, &["postimage.json"])?;
    let manifest: FirstManifest =
        serde_json::from_reader(File::open(directory.join("manifest.json"))?)?;
    ensure!(
        manifest.format == expected_format,
        "archive format mismatch"
    );
    let mut reader = Reader::open(directory)?;
    let active = reader.rows(manifest.active)?;
    let staged = reader.rows(manifest.staged)?;
    let params = reader.rows(manifest.params)?;
    let files = reader.rows(manifest.files)?;
    let published_schema = reader.blob(&manifest.published_schema)?;
    let output_schema = reader.blob(&manifest.output_schema)?;
    let schema_storage = manifest
        .schema_storage
        .into_iter()
        .map(|state| state.unpack(&mut reader))
        .collect::<Result<_>>()?;
    ensure!(
        reader.offset == reader.length,
        "trailing first-recovery pack bytes"
    );
    let source = ConfigurationSnapshot {
        active,
        staged,
        params,
        files,
        published_schema,
        schema_storage,
    };
    ensure!(
        source.fingerprint()? == manifest.source_fingerprint
            && manifest.output_fingerprint.iter().any(|byte| *byte != 0)
            && source.validate()?.is_first_application(),
        "first recovery source fingerprint or state differs"
    );
    let profile = match (
        manifest.format.as_str(),
        manifest.physical_context,
        manifest.physical_binding,
    ) {
        (FIRST_V1, None, None) => stored_profile(&source)?,
        (PUBLICATION_V2, Some(context), Some(binding)) => {
            let mut hash = Sha256::new();
            hash.update(manifest.source_fingerprint);
            hash.update(context.get().as_bytes());
            ensure!(
                format!("{:x}", hash.finalize()) == binding,
                "first recovery physical scope binding differs"
            );
            let scope: PhysicalScope = serde_json::from_str(context.get())?;
            ensure!(
                scope
                    .preserved
                    .iter()
                    .map(|table| (&table.name, table.rows))
                    .eq(manifest
                        .preserved
                        .iter()
                        .map(|table| (&table.name, table.rows)))
                    && manifest
                        .created
                        .iter()
                        .all(|name| !scope.inventory.contains(name)),
                "archived first-recovery relation ownership differs"
            );
            scope.profile.bootstrap()
        }
        _ => anyhow::bail!("unsupported archived PostgreSQL first-recovery format"),
    };
    let clock = &source
        .staged
        .first()
        .context("file has no original stage")?
        .creation;
    let options = BootstrapOptions {
        profile,
        ..Default::default()
    };
    let typed = crate::portable::plan_first(&source, &options, clock)?;
    ensure!(
        typed.initial_rows().is_empty() && typed.existing_initial_rows().is_empty(),
        "archive has unproved initial table records"
    );
    let old = relation_names(&source.published_schema)?;
    let new = relation_names(&output_schema)?;
    let created: BTreeSet<_> = manifest.created.iter().cloned().collect();
    ensure!(
        created.len() == manifest.created.len()
            && old.is_subset(&new)
            && new.difference(&old).eq(created.iter()),
        "recovery new-table inventory differs from schema transition"
    );
    let saved: Vec<Relation> =
        serde_json::from_reader(File::open(directory.join("postimage.json"))?)?;
    ensure!(
        saved.len() == created.len()
            && saved
                .into_iter()
                .map(|state| {
                    ensure!(
                        state.rows == 0,
                        "archived first-recovery table is populated"
                    );
                    Ok(state.name)
                })
                .collect::<Result<BTreeSet<_>>>()?
                == created,
        "{RELATION_POSTIMAGE}"
    );
    Ok(())
}

#[derive(Deserialize)]
struct Census {
    cases: Vec<Probe>,
}

#[derive(Deserialize)]
struct Probe {
    directory: PathBuf,
    format: String,
    passed: bool,
    pack_sha256: String,
}

#[test]
#[ignore = "requires the retained PostgreSQL recovery artifact census"]
fn replay_historical_first_recovery_artifacts() -> Result<()> {
    let path = std::env::var_os("IBCMD_RS_PG_FIRST_RECOVERY_CENSUS")
        .context("provide the retained PostgreSQL artifact census")?;
    let census: Census = serde_json::from_reader(File::open(path)?)?;
    ensure!(!census.cases.is_empty(), "artifact census is empty");
    let mut observations = Vec::new();
    let mut accepted = 0;
    let mut rejected = 0;
    for probe in census.cases {
        let pack = probe.directory.join("rows.pack");
        let before = format!("{:X}", Sha256::digest(fs::read(&pack)?));
        ensure!(
            before == probe.pack_sha256,
            "first-recovery pack differs from census"
        );
        let result = load_and_validate(&probe.directory, &probe.format);
        let matches = if probe.passed {
            result.is_ok()
        } else {
            result
                .as_ref()
                .is_err_and(|failure| failure.to_string() == RELATION_POSTIMAGE)
        };
        ensure!(
            format!("{:X}", Sha256::digest(fs::read(&pack)?)) == before,
            "read-only validation changed the archive"
        );
        if !matches {
            observations.push(format!("{}: {result:?}", probe.directory.display()));
        } else if probe.passed {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    ensure!(observations.is_empty(), "{}", observations.join("\n"));
    println!("{accepted} archives validated and {rejected} original refusals reproduced");
    Ok(())
}
