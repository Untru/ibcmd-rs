//! Native spelling of the strict offline ordinary configuration CF exporter.
use super::extension_bundle_import::source::SourceArchive;
use super::extension_output::{UnboundOutputTree, atomic_output_verified, seal_tree, verify_tree};
use super::{EXPORT, OutputReport, parse::FileExportRequest};
use crate::legacy_version::InfobaseConfigSourceVersion;
use anyhow::ensure;
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::source_policy::SourceOperationPolicy;
use std::path::Path;

pub(super) fn run(request: FileExportRequest) -> i32 {
    let report =
        match OutputReport::prepare(&request.output, request.common.report.as_deref(), true) {
            Ok(report) => report,
            Err(error) => return EXPORT.fail_with(&format!("{error:#}"), None),
        };
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    let version = match request.common.platform {
        Some(platform) => {
            crate::platform::note_export_platform(platform);
            platform.xml_version()
        }
        None => request
            .common
            .source_version
            .unwrap_or(InfobaseConfigSourceVersion::V2_20),
    };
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
            ensure!(
                !crate::extension::is_extension(&archive)
                    && crate::external::export::detect_in_archive(&archive)?.is_none(),
                "standalone config export --file requires an ordinary configuration CF"
            );
            Ok((source, archive))
        },
        |(source, archive), payload| {
            let (report, paths) =
                crate::mssql_dump::export_verified_cf_archive_to_source(archive, payload, version)?;
            ensure!(
                paths.contains(Path::new("Configuration.xml"))
                    && paths.contains(Path::new("ConfigDumpInfo.xml")),
                "CF source export omitted the root or dump inventory"
            );
            let witness = seal_tree(payload, Some(&paths), true)
                .map_err(|error| error.context(UnboundOutputTree))?;
            Ok((report, witness, source))
        },
        |(report, witness, source)| {
            verify_tree(&report.output_dir, witness, true)?;
            source.verify()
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
