//! Recovery uses pre-publication evidence even if the descriptor is already new.

use super::*;
use crate::test_scratch::TestScratch;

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
    let first = SyncPublication::begin(&dir, true, &BTreeSet::new())?;
    assert!(!info.exists());
    fs::write(&descriptor, xml("SpreadsheetDocument"))?;
    let current = ext.join("Template.xml");
    fs::write(&current, b"new")?;
    drop(first);

    let retry = SyncPublication::begin(&dir, true, &BTreeSet::new())?;
    let removed = retry.cleanup(&[descriptor, current])?;
    assert_eq!(removed, ["CommonTemplates/Sheet/Ext/Template.txt"]);
    assert_eq!(fs::read(ext.join("Template.bin"))?, b"foreign");
    assert_eq!(fs::read(ext.join("Template.xml"))?, b"new");
    assert!(!info.exists());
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
    assert!(SyncPublication::begin(&dir, true, &BTreeSet::new()).is_err());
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
    let publication = SyncPublication::begin(&dir, true, &BTreeSet::new())?;
    fs::write(&index, "<Help><Page>en</Page></Help>")?;
    let removed = publication.cleanup(&[descriptor, index, pages.join("en.html")])?;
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
    let publication = SyncPublication::begin(&dir, true, &BTreeSet::new())?;
    assert!(publication.cleanup(&[xml])?.is_empty());
    assert_eq!(fs::read(&notes)?, b"mine");
    Ok(())
}
