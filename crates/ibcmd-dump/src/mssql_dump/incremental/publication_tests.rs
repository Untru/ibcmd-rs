//! Recovery uses pre-publication evidence even if the descriptor is already new.

use super::*;
use crate::test_scratch::TestScratch;

#[test]
fn sync_and_patch_refuse_an_interrupted_cf_overwrite_before_recovery() -> Result<()> {
    use ibcmd_xml::source_tree::OVERWRITE_PENDING;

    let dir = TestScratch::new("sync-overwrite");
    fs::write(dir.join(OVERWRITE_PENDING), b"pending")?;
    for sync in [true, false] {
        let base = dir.join(CONFIG_DUMP_INFO);
        let error = IncrementalExport::load(Some(&base), sync, &dir)
            .err()
            .context("expected overwrite refusal")?;
        assert!(error.to_string().contains(OVERWRITE_PENDING), "{error:#}");
    }
    assert_eq!(fs::read(dir.join(OVERWRITE_PENDING))?, b"pending");
    Ok(())
}

#[test]
fn retry_after_a_template_format_change_removes_only_the_previous_format() -> Result<()> {
    let dir = TestScratch::new("sync-template-format");
    let ext = dir.join("CommonTemplates/Sheet/Ext");
    fs::create_dir_all(&ext)?;
    let info = dir.join(CONFIG_DUMP_INFO);
    fs::write(
        &info,
        r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
           <Metadata name="CommonTemplate.Sheet" id="t" configVersion="old"/>
           <Metadata name="CommonTemplate.Sheet.Template" id="t.0" configVersion="old"/>
           </ConfigVersions></ConfigDumpInfo>"#,
    )?;
    let descriptor = dir.join("CommonTemplates/Sheet.xml");
    let xml = |kind: &str| {
        format!(
            "<MetaDataObject><CommonTemplate><Properties><TemplateType>{kind}</TemplateType></Properties></CommonTemplate></MetaDataObject>"
        )
    };
    fs::write(&descriptor, xml("TextDocument"))?;
    fs::write(ext.join("Template.txt"), b"old")?;
    fs::write(ext.join("Template.bin"), b"foreign")?;
    let mut first = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    assert!(info.is_file());
    let staged = dir.join("staged.xml");
    fs::write(&staged, xml("SpreadsheetDocument"))?;
    first.replace(&staged, &descriptor)?;
    assert!(!info.exists());
    let current = ext.join("Template.xml");
    fs::write(&current, b"new")?;
    drop(first);

    let mut retry = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    let removed = retry.publish_data(&[descriptor, current], |_| Ok(()))?;
    assert_eq!(removed, ["CommonTemplates/Sheet/Ext/Template.txt"]);
    assert_eq!(fs::read(ext.join("Template.bin"))?, b"foreign");
    assert_eq!(fs::read(ext.join("Template.xml"))?, b"new");
    assert!(!info.exists());
    let pending = dir.join(".ibcmd-sync-pending.json");
    assert!(pending.is_file());
    fs::write(
        &staged,
        b"<ConfigDumpInfo><ConfigVersions/></ConfigDumpInfo>",
    )?;
    retry.replace(&staged, &info)?;
    retry.finish()?;
    assert!(!pending.exists());
    Ok(())
}

#[test]
fn a_failed_first_replacement_restores_the_inventory() -> Result<()> {
    let dir = TestScratch::new("sync-first-rename");
    let info = dir.join(CONFIG_DUMP_INFO);
    let old = br#"<ConfigDumpInfo version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
    fs::write(&info, old)?;
    let target = dir.join("Configuration.xml");
    fs::write(&target, b"original")?;
    let mut publication = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    assert!(publication.replace(&dir.join("missing"), &target).is_err());
    assert_eq!(fs::read(info)?, old);
    assert_eq!(fs::read(target)?, b"original");
    assert!(!dir.join(".ibcmd-sync-pending.json").exists());
    Ok(())
}

#[test]
fn restart_after_inventory_rename_finishes_before_selection() -> Result<()> {
    for sync in [true, false] {
        let dir = TestScratch::new("sync-inventory-rename");
        let info = dir.join(CONFIG_DUMP_INFO);
        let pending = dir.join(".ibcmd-sync-pending.json");
        let old = br#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
        let new = br#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
            <Metadata name="Catalog.Items" id="items" configVersion="v2"/>
            </ConfigVersions></ConfigDumpInfo>"#;
        fs::write(&info, old)?;
        let mut publication = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
        let staged = dir.join("staged.xml");
        let catalog = dir.join("Catalogs/Items.xml");
        fs::create_dir(dir.join("Catalogs"))?;
        fs::write(&staged, b"current")?;
        publication.replace(&staged, &catalog)?;
        assert!(!info.exists());
        fs::write(&staged, new)?;
        publication.replace(&staged, &info)?;
        drop(publication); // Stop before finish().
        assert!(pending.is_file());
        assert_eq!(fs::read(&info)?, new);

        // Even a no-op must finish cleanup. A later sync must use the
        // published inventory, not the empty inventory in the backup.
        let plan = IncrementalExport::load(Some(&info), sync, &dir)?.unwrap();
        assert!(!pending.exists());
        assert_eq!(plan.base(), Some(&DumpInfo::parse(new)?));
        assert_eq!(fs::read(&info)?, new);
        assert_eq!(fs::read(&catalog)?, b"current");
        let mut next = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
        let removed = next.publish_data(&[], |_| Ok(()))?;
        assert_eq!(removed, ["Catalogs/Items.xml"]);
        assert!(!catalog.exists());
    }
    Ok(())
}

#[test]
fn restart_rejects_an_inventory_changed_after_publication() -> Result<()> {
    let dir = TestScratch::new("sync-edited-inventory");
    let info = dir.join(CONFIG_DUMP_INFO);
    let pending = dir.join(".ibcmd-sync-pending.json");
    let old = br#"<ConfigDumpInfo version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
    let new = br#"<ConfigDumpInfo version="2.21"><ConfigVersions/></ConfigDumpInfo>"#;
    fs::write(&info, old)?;
    let mut publication = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    let staged = dir.join("staged.xml");
    fs::write(&staged, b"replacement")?;
    publication.replace(&staged, &dir.join("Configuration.xml"))?;
    fs::write(&staged, new)?;
    publication.replace(&staged, &info)?;
    drop(publication);
    let saved = fs::read(&pending)?;
    // Even the old inventory is unsafe once the data has been replaced.
    fs::write(&info, old)?;
    assert!(IncrementalExport::load(Some(&info), true, &dir).is_err());
    assert!(SyncPublication::check_patch_target(&dir).is_err());
    assert_eq!(fs::read(info)?, old);
    assert_eq!(fs::read(pending)?, saved);
    Ok(())
}

#[test]
fn a_replaced_inventory_conflicts_with_the_backup_and_names_the_remedy() -> Result<()> {
    let dir = TestScratch::new("sync-replaced-inventory");
    let info = dir.join(CONFIG_DUMP_INFO);
    let old = br#"<ConfigDumpInfo version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
    let new = br#"<ConfigDumpInfo version="2.21"><ConfigVersions/></ConfigDumpInfo>"#;
    fs::write(&info, old)?;
    let mut first = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    let staged = dir.join("staged.xml");
    fs::write(&staged, b"replacement")?;
    first.replace(&staged, &dir.join("Configuration.xml"))?;
    fs::write(&info, new)?;
    let error = SyncPublication::prepare(&dir, true, &BTreeSet::new())
        .err()
        .context("a conflicting inventory was accepted")?;
    assert!(error.to_string().contains("full export"));
    assert_eq!(fs::read(info)?, new);
    assert!(dir.join(".ibcmd-sync-pending.json").is_file());
    Ok(())
}

#[test]
fn a_foreign_file_at_the_backup_path_blocks_publication_without_data_loss() -> Result<()> {
    let dir = TestScratch::new("sync-backup-conflict");
    let info = dir.join(CONFIG_DUMP_INFO);
    let foreign = dir.join(".ibcmd-sync-pending.json");
    let bytes = br#"<ConfigDumpInfo version="2.20"><ConfigVersions/></ConfigDumpInfo>"#;
    fs::write(&info, bytes)?;
    fs::write(&foreign, b"mine")?;
    assert!(SyncPublication::prepare(&dir, true, &BTreeSet::new()).is_err());
    assert_eq!(fs::read(info)?, bytes);
    assert_eq!(fs::read(foreign)?, b"mine");
    Ok(())
}

#[test]
fn html_template_cleanup_uses_only_previously_listed_pages() -> Result<()> {
    let dir = TestScratch::new("sync-html-template");
    let ext = dir.join("CommonTemplates/Pages/Ext");
    let pages = ext.join("Template");
    fs::create_dir_all(&pages)?;
    fs::write(
        dir.join(CONFIG_DUMP_INFO),
        r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
           <Metadata name="CommonTemplate.Pages" id="t" configVersion="old"/>
           <Metadata name="CommonTemplate.Pages.Template" id="t.0" configVersion="old"/>
           </ConfigVersions></ConfigDumpInfo>"#,
    )?;
    let descriptor = dir.join("CommonTemplates/Pages.xml");
    fs::write(
        &descriptor,
        "<MetaDataObject><CommonTemplate><Properties><TemplateType>HTMLDocument</TemplateType></Properties></CommonTemplate></MetaDataObject>",
    )?;
    let index = ext.join("Template.xml");
    fs::write(&index, "<Help><Page>ru</Page><Page>en</Page></Help>")?;
    for name in ["ru.html", "en.html", "notes.html"] {
        fs::write(pages.join(name), name)?;
    }
    let mut publication = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    let staged = dir.join("staged.xml");
    fs::write(&staged, "<Help><Page>en</Page></Help>")?;
    let removed = publication.publish_data(
        &[descriptor, index.clone(), pages.join("en.html")],
        |publication| publication.replace(&staged, &index),
    )?;
    assert_eq!(removed, ["CommonTemplates/Pages/Ext/Template/ru.html"]);
    assert_eq!(fs::read(pages.join("en.html"))?, b"en.html");
    assert_eq!(fs::read(pages.join("notes.html"))?, b"notes.html");
    Ok(())
}

#[test]
fn an_edited_picture_descriptor_cannot_claim_an_arbitrary_file() -> Result<()> {
    let dir = TestScratch::new("sync-picture-edit");
    let pictures = dir.join("CommonPictures/Icon/Ext/Picture");
    fs::create_dir_all(&pictures)?;
    fs::write(
        dir.join(CONFIG_DUMP_INFO),
        r#"<ConfigDumpInfo format="Hierarchical" version="2.20"><ConfigVersions>
           <Metadata name="CommonPicture.Icon.Picture" id="p.0" configVersion="v1"/>
           </ConfigVersions></ConfigDumpInfo>"#,
    )?;
    let xml = pictures.with_extension("xml");
    fs::write(
        &xml,
        "<ExtPicture><Picture><Abs>notes.md</Abs></Picture></ExtPicture>",
    )?;
    let notes = pictures.join("notes.md");
    fs::write(&notes, b"mine")?;
    let mut publication = SyncPublication::prepare(&dir, true, &BTreeSet::new())?;
    assert!(publication.publish_data(&[xml], |_| Ok(()))?.is_empty());
    assert_eq!(fs::read(&notes)?, b"mine");
    Ok(())
}
