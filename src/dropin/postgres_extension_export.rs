//! Own named PostgreSQL source export of one settled active extension.
use super::{
    extension_output::{atomic_output_verified, certify_report, verify_tree},
    extension_save::capture_pg_export,
};
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::StorageImageSourceExportReport, sql::postgres::PgTarget,
};
use anyhow::{Result, ensure};
use std::path::Path;

pub(crate) fn export(
    target: &PgTarget,
    name: &str,
    output: &Path,
    requested: Option<Version>,
) -> Result<(StorageImageSourceExportReport, Version)> {
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none()
            && std::env::var_os("IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT").is_none(),
        "protected extension export cannot use research row overrides"
    );
    let (mut report, version, _) = atomic_output_verified(
        output,
        || capture_pg_export(target, name, requested),
        |(archive, base), payload| {
            let version = archive.version;
            let report = crate::mssql_dump::extension::export_active_extension_rows_to_source(
                archive.rows,
                payload,
                version,
                base,
                "storage:postgres-configcas",
            )?;
            let witness = certify_report(&report, payload)?;
            Ok((report, version, witness))
        },
        |(report, _, witness)| verify_tree(&report.output_dir, witness, true),
    )?;
    report.output_dir = output.to_owned();
    Ok((report, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dropin::extension_output::{UnboundOutputTree, seal_tree};
    use std::{collections::BTreeSet, fs, path::PathBuf};

    #[test]
    fn complete_tree_witness_refuses_equal_length_content_drift() {
        let _engine = ibcmd_cancel::engine();
        let scratch = crate::test_scratch::TestScratch::new("named-extension-source-witness");
        let output = scratch.join("out");
        let result = atomic_output_verified(
            &output,
            || Ok(()),
            |(), payload| {
                fs::write(payload.join("Configuration.xml"), b"root")?;
                fs::write(payload.join("ConfigDumpInfo.xml"), b"dump")?;
                let expected = BTreeSet::from([
                    PathBuf::from("Configuration.xml"),
                    PathBuf::from("ConfigDumpInfo.xml"),
                ]);
                Ok((
                    payload.to_owned(),
                    seal_tree(payload, Some(&expected), true)?,
                ))
            },
            |(payload, witness)| {
                fs::write(payload.join("Configuration.xml"), b"risk")?;
                let actual = seal_tree(payload, None, true)?;
                ensure!(&actual == witness, UnboundOutputTree);
                Ok(())
            },
        );
        assert!(result.is_err());
        assert!(!output.exists());
        // The changed staging path is deliberately not treated as owned
        // by the publisher. The outer test owns this entire scratch root.
        assert!(fs::read_dir(scratch.as_ref()).unwrap().next().is_some());
    }
}
