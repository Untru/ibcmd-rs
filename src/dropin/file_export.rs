//! Native spelling of strict offline CF and measured standalone CFE export.
use super::extension_bundle_import::{Archive, source::SourceArchive};
use super::extension_output::{
    TreeWitness, UnboundOutputTree, atomic_output_verified, seal_tree, verify_tree,
};
use super::protected_report::{ProtectedReport, require_disjoint};
use super::{EXPORT, OutputReport, parse::FileExportRequest};
use crate::legacy_version::InfobaseConfigSourceVersion;
use anyhow::{Result, ensure};
use ibcmd_cf::archive::PackedCfArchive;
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::source_policy::SourceOperationPolicy;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

enum PreparedArchive {
    Cf(PackedCfArchive),
    Cfe {
        archive: Archive,
        paths: BTreeSet<PathBuf>,
    },
}

fn render_cfe(
    archive: Archive,
    expected: BTreeSet<PathBuf>,
    payload: &Path,
) -> Result<(
    crate::mssql_dump::StorageImageSourceExportReport,
    TreeWitness,
)> {
    let id = archive.manifest.identity().configuration_id;
    let version = archive.version;
    let logical = archive
        .rows
        .keys()
        .filter(|name| *name != "configinfo")
        .cloned()
        .collect::<BTreeSet<_>>();
    let report = crate::mssql_dump::extension::export_extension_entries_to_source(
        "storage:cfe-file-export",
        archive.rows.into_iter().collect(),
        payload,
        false,
        version,
    )?;
    ensure!(
        report.complete_source_paths()? == &expected,
        "standalone CFE writer differs from the preflight source path census"
    );
    ensure!(
        expected.contains(Path::new("Configuration.xml"))
            && !expected.contains(Path::new("ConfigDumpInfo.xml")),
        "standalone CFE source receipt has the wrong root/inventory contract"
    );
    let witness = seal_tree(payload, Some(&expected), true)
        .map_err(|error| error.context(UnboundOutputTree))?;
    witness.require_complete_source_paths()?;
    // No supplied or captured base: the ordinary compiler must account for
    // every retained descriptor/body solely from the exported source tree.
    // This is read-only source verification, not registration or activation.
    let stage = crate::mssql::empty_stage::prepare_empty_stage(payload, Some(version.as_str()))?;
    ensure!(
        stage.context.extension && uuid::Uuid::parse_str(&stage.context.facts.uuid)? == id,
        "standalone CFE source identity differs from configinfo"
    );
    if let Some(failure) = stage.failures().next() {
        anyhow::bail!(
            "standalone CFE needs an unavailable base or unsupported source context: {}",
            failure.error
        );
    }
    let mut compiled = BTreeSet::new();
    for row in stage.rows().filter(|row| row.family != "service") {
        ensure!(
            compiled.insert(row.file_name.clone()),
            "ambiguous standalone CFE source row"
        );
    }
    ensure!(
        compiled == logical,
        "standalone CFE base-free source graph differs from its manifest"
    );
    verify_tree(payload, &witness, true)?;
    Ok((report, witness))
}

pub(super) fn run(request: FileExportRequest) -> i32 {
    let report =
        match require_disjoint(&request.input, &request.output).and_then(|()| {
            match request.common.report.as_deref() {
                None => Ok(OutputReport::None),
                Some(path) => ProtectedReport::prepare_with_sources(
                    &request.output,
                    path,
                    vec![request.input.clone()],
                )
                .map(OutputReport::Protected),
            }
        }) {
            Ok(report) => report,
            Err(error) => return EXPORT.fail_with(&format!("{error:#}"), None),
        };
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    let requested = match request.common.platform {
        Some(platform) => {
            crate::platform::note_export_platform(platform);
            Some(platform.xml_version())
        }
        None => request.common.source_version,
    };
    let version = requested.unwrap_or(InfobaseConfigSourceVersion::V2_20);
    EXPORT.start();
    let _engine = ibcmd_cancel::engine();
    let result = atomic_output_verified(
        &request.output,
        || {
            let mut source = SourceArchive::open(&request.input)?;
            let archive = source.decode_packed_profile(
                StorageProfileId::parse("storage:cf-cli")?,
                crate::commands::cf::memory_budget_override().map_err(anyhow::Error::msg)?,
                SourceOperationPolicy::Bounded,
            )?;
            if crate::extension::is_extension(&archive) {
                for variable in [
                    "IBCMD_RS_BASE_FREE_ALLOW_FAILURES",
                    "IBCMD_RS_BASE_ROWS_DIR",
                    "IBCMD_RS_PROFILE_NATIVE_INVENTORY",
                ] {
                    ensure!(
                        std::env::var_os(variable).is_none(),
                        "standalone CFE export cannot use a research override {variable}"
                    );
                }
                let (_, _, entries) = archive.into_parts();
                let archive = Archive::admit_requested(
                    entries.into_iter().map(|entry| entry.into_parts()),
                    requested,
                )?;
                let paths = crate::mssql_dump::extension::standalone_local_cfe_paths(
                    &archive.rows,
                    archive.manifest.identity().configuration_id,
                    archive.manifest.identity().storage_format,
                    super::extension_bundle::validate_name,
                )?;
                Ok((source, PreparedArchive::Cfe { archive, paths }))
            } else {
                ensure!(
                    crate::external::export::detect_in_archive(&archive)?.is_none(),
                    "standalone config export --file requires an ordinary configuration CF or admitted self-contained CFE"
                );
                Ok((source, PreparedArchive::Cf(archive)))
            }
        },
        |(source, archive), payload| {
            let (report, witness) = match archive {
                PreparedArchive::Cf(archive) => {
                    let (report, paths) = crate::mssql_dump::export_verified_cf_archive_to_source(
                        archive, payload, version,
                    )?;
                    ensure!(
                        paths.contains(Path::new("Configuration.xml"))
                            && paths.contains(Path::new("ConfigDumpInfo.xml")),
                        "CF source export omitted the root or dump inventory"
                    );
                    let witness = seal_tree(payload, Some(&paths), true)
                        .map_err(|error| error.context(UnboundOutputTree))?;
                    (report, witness)
                }
                PreparedArchive::Cfe { archive, paths } => render_cfe(archive, paths, payload)?,
            };
            Ok((report, witness, source))
        },
        |(value, witness, source)| {
            verify_tree(&value.output_dir, witness, true)?;
            source.verify()?;
            if let OutputReport::Protected(report) = &report {
                report.verify()?;
            }
            Ok(())
        },
    );
    match result {
        Ok((mut value, _, _)) => {
            value.output_dir = request.output;
            report.succeed(EXPORT, &value)
        }
        Err(error) => report.fail(EXPORT, &format!("{error:#}")),
    }
}
