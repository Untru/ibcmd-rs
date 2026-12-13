use super::*;
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{
        CompressionKind, OpaqueStorageMetadata, StorageName, StorageOrigin, StoragePatchOutcome,
        StoragePayloads, StorageProvenance,
    },
};

#[test]
fn versioned_active_role_update() -> Result<()> {
    const CHILD: &str = "IBCMD_RS_ACTIVE_ROLE_TEST_PLATFORM";
    let Ok(platform) = std::env::var(CHILD) else {
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let output = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "mssql_extension_tree_load::versioned::versioned_active_role_update",
                    "--nocapture",
                ])
                .env(CHILD, platform)
                .output()?;
            ensure!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout)
                        .contains("test result: ok. 1 passed;"),
                "{platform}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        return Ok(());
    };
    let version = match platform.as_str() {
        "8.3.27.2214" => InfobaseConfigSourceVersion::V2_20,
        "8.5.1.1150" => InfobaseConfigSourceVersion::V2_21,
        _ => bail!("unexpected platform"),
    };
    let work = Scratch::new("versions");
    let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args([
            "-B",
            "tests/fixtures/1c-fixtures/tools/coverage/extension_transitions.py",
            &platform,
        ])
        .arg(&work.0)
        .status()?;
    ensure!(status.success(), "input generation failed");
    let base = work.0.join("base");
    let main = crate::extension::base_context::read(&base, version)?;
    let compilation = crate::extension::build::patch_with_context(
        &work.0.join("before"),
        version,
        Some(&base),
        None,
        None,
        None,
    )?;
    // The installed CAS image stores the content entries without the CFE manifest.
    let mut entries = Vec::new();
    for patch in compilation.patch.into_entries() {
        let (target, outcome) = patch.into_parts();
        let key = target.key().as_str();
        if key == "configinfo" {
            continue;
        }
        let StoragePatchOutcome::Compiled(payload) = outcome else {
            bail!("incomplete row {key}");
        };
        let bytes = payload.into_bytes();
        let unpacked = crate::module_blob::inflate_raw(&bytes)?;
        entries.push(StorageEntry::new(
            StorageName::new(key)?,
            target.key().clone(),
            target.multipart(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::new(bytes, unpacked)?,
            CompressionKind::raw_deflate(),
            StorageOrigin::new(
                StorageProfileId::parse("mssql-extension-8.3.27")?,
                StorageProvenance::new("generated extension baseline")?,
            ),
        )?);
    }
    let active = StorageImage::new(entries)?;
    let export = work.0.join("active");
    let provider = || {
        let context = main.clone();
        std::sync::Arc::new(move || Some(context.clone()))
            as crate::mssql_dump::extension::BaseIndexProvider
    };
    let report = crate::mssql_dump::extension::export_extension_image_to_source(
        &active,
        &export,
        version,
        Some(provider()),
    )?;
    assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
    let edit = compile_tree_edit_from_export(
        &work.0.join("report"),
        &active,
        &[],
        &export,
        keys_by_output(&report),
        Some(&main),
        |image, expected| verify_export(image, expected, version, Some(provider()), Some(&main)),
    )?
    .context("empty edit")?;
    for path in [
        "Roles/Cov_Access/Ext/Rights.xml",
        "CommonTemplates/Cov_Schema/Ext/Template.xml",
        "CommonForms/Cov_Report/Ext/Form.xml",
    ] {
        assert!(
            edit.changed_files.iter().any(|file| file == path),
            "{path}: {:?}",
            edit.changed_files
        );
    }
    Ok(())
}
