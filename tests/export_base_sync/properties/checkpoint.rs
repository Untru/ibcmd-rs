//! The files on disk and ConfigDumpInfo must describe the same export.

use super::*;

#[test]
fn sync_needs_no_diagnostic_manifest() -> Result<()> {
    let dir = common::temp_dir("sync-no-manifest");
    change_code_length(&dir)?;
    let report = compare(&dir, &[LIST], |tree| {
        fs::rename(tree.join("manifest.json"), dir.join("previous-manifest"))?;
        Ok(())
    })?;
    assert_eq!(report["mode"], "incremental", "{report}");
    Ok(())
}

#[test]
fn full_fallback_keeps_unowned_files_inside_the_changed_object() -> Result<()> {
    let dir = common::temp_dir("sync-foreign");
    change_code_length(&dir)?;
    let report = compare(&dir, &[LIST], |tree| {
        let expected = dir.join("expected");
        fs::copy(expected.join(CATALOG_XML), tree.join(CATALOG_XML))?;
        for folder in [tree, expected.as_path()] {
            let ext = folder.join(LIST).parent().unwrap().to_owned();
            fs::write(ext.parent().unwrap().join("notes.md"), b"mine")?;
            fs::write(ext.join("Predefined.xml.orig"), b"backup")?;
            fs::write(ext.join("Predefined.md"), b"mine")?;
        }
        Ok(())
    })?;
    assert_eq!(report["mode"], "full", "{report}");
    assert_eq!(report["removed_files"], serde_json::json!([]));
    Ok(())
}

#[test]
fn a_list_edited_to_the_new_name_cannot_hide_a_stale_fill_value() -> Result<()> {
    let dir = common::temp_dir("sync-edited-item");
    let mut rows = Rows::load(&dir);
    let (id, catalog, _) = reference_catalog(&dir)?;
    rows.roster("Catalog", &[&id])?;
    rows.insert(&id, &catalog)?;
    let body = format!("{id}.1c");
    let list = String::from_utf8(super::super::reference_list(&dir, ITEM)?)?;
    rows.insert(&body, list.as_bytes())?;
    rows.pair(&dir, &body, list.replace("First", "Renamed").as_bytes())?;
    let report = compare(&dir, &[CATALOG_XML], |tree| {
        fs::copy(dir.join("expected").join(LIST), tree.join(LIST))?;
        Ok(())
    })?;
    assert_eq!(report["mode"], "full", "{report}");
    assert!(report["reason"].as_str().unwrap().contains(LIST));
    Ok(())
}

#[test]
fn a_descriptor_edited_to_the_new_length_cannot_hide_a_change() -> Result<()> {
    let dir = common::temp_dir("sync-edited-length");
    change_code_length(&dir)?;
    let report = compare(&dir, &[LIST], |tree| {
        fs::copy(
            dir.join("expected").join(CATALOG_XML),
            tree.join(CATALOG_XML),
        )?;
        Ok(())
    })?;
    assert_eq!(report["mode"], "full", "{report}");
    assert!(report["reason"].as_str().unwrap().contains(CATALOG_XML));
    Ok(())
}

#[test]
fn retry_after_publishing_the_catalog_but_failing_to_write_its_list() -> Result<()> {
    let dir = common::temp_dir("sync-retry-list");
    change_code_length(&dir)?;
    let report = compare(&dir, &[LIST], |tree| {
        let base = tree.join("ConfigDumpInfo.xml");
        let list = tree.join(LIST);
        let saved = dir.join("saved-list");
        fs::rename(&list, &saved)?;
        fs::create_dir(&list)?;
        // Rows are fetched by name. One worker and inline writes put the
        // catalog before its .1c body, with no queued writes on failure.
        let failed = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("IBCMD_RS_WORKERS", "1")
            .env("IBCMD_RS_OUTPUT_WRITERS", "0")
            .args(["mssql-dump-config", "--rows-dir"])
            .arg(dir.join("new"))
            .args([
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform=8.3.27",
                "--sync",
                "--base",
            ])
            .arg(&base)
            .arg("-o")
            .arg(tree)
            .output()?;
        assert!(!failed.status.success(), "{failed:?}");
        assert!(String::from_utf8_lossy(&failed.stderr).contains("Predefined.xml"));
        assert!(!base.exists());
        assert_eq!(
            fs::read(tree.join(CATALOG_XML))?,
            fs::read(dir.join("expected").join(CATALOG_XML))?
        );
        fs::rename(&list, dir.join("blocked"))?;
        fs::rename(saved, &list)?;
        assert_ne!(fs::read(list)?, fs::read(dir.join("expected").join(LIST))?);
        Ok(())
    })?;
    assert_eq!(report["mode"], "full", "{report}");
    assert!(
        report["reason"]
            .as_str()
            .unwrap()
            .contains("ConfigDumpInfo.xml")
    );
    Ok(())
}

#[test]
fn missing_previous_code_length_requires_a_reported_full_export() -> Result<()> {
    let dir = common::temp_dir("sync-no-previous-length");
    change_code_length(&dir)?;
    let report = compare(&dir, &[LIST], |tree| {
        let path = tree.join(CATALOG_XML);
        let old = fs::read_to_string(&path)?;
        fs::write(path, old.replace("<CodeLength>9</CodeLength>", ""))?;
        Ok(())
    })?;
    assert_eq!(report["mode"], "full", "{report}");
    assert!(
        report["reason"].as_str().unwrap().contains(CATALOG_XML),
        "{report}"
    );
    Ok(())
}
