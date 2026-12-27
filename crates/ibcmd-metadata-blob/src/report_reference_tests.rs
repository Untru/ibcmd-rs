use std::{path::PathBuf, sync::Arc};

use anyhow::Result;
use ibcmd_format_schema::report::FORMS_COLLECTION_CLASS;
use ibcmd_ir::md_header::MdObjectHeader;
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure::brace::{NIL_UUID, serialize};

use crate::{
    MetadataSourceContext, patch_metadata_header_blob, patch_report_storage_references,
    xml::MetadataXml,
};

const REPORT: &str = "11111111-1111-4111-8111-111111111111";
const VARIANTS: &str = "22222222-2222-4222-8222-222222222222";
const SETTINGS: &str = "33333333-3333-4333-8333-333333333333";

fn source(version: &str) -> MetadataSourceContext {
    let root = PathBuf::from(uuid::Uuid::new_v4().to_string());
    let files = [
        ("SettingsStorage", "Variants", VARIANTS),
        ("SettingsStorage", "Settings", SETTINGS),
        (
            "Catalog",
            "Settings",
            "44444444-4444-4444-8444-444444444444",
        ),
    ]
    .into_iter()
    .map(|(kind, name, id)| {
        let path = root.join(format!("{kind}s/{name}.xml"));
        let xml = format!(
            r#"<MetaDataObject version="{version}"><{kind} uuid="{id}">
            <Properties><Name>{name}</Name></Properties></{kind}></MetaDataObject>"#
        );
        (path, Arc::new(xml.into_bytes()))
    })
    .collect();
    MetadataSourceContext::with_preloaded(root, Arc::new(files))
}

// The second revision adds a trailing AuxiliaryVariantForm. Compare the entire
// inflated row, including generated type identities and a child collection.
fn row(revision: u8, variants: &str, settings: &str) -> Result<String> {
    let header = serialize(&MdObjectHeader::native(REPORT, "Sales", vec![], "").encode()?);
    let extra = if revision == 20 {
        format!(",{NIL_UUID}")
    } else {
        String::new()
    };
    Ok(format!(
        "{{1,{{{revision},55555555-5555-4555-8555-555555555555,66666666-6666-4666-8666-666666666666,\
         {{0,{header}}},{NIL_UUID},{NIL_UUID},{NIL_UUID},1,{variants},{settings},{NIL_UUID},0,\
         77777777-7777-4777-8777-777777777777,88888888-8888-4888-8888-888888888888,\
         {NIL_UUID},{{0}},{{0}},{NIL_UUID}{extra}}},1,{{{FORMS_COLLECTION_CLASS},0}}}}"
    ))
}

fn edit(base: &[u8], version: &str, fields: &str) -> Result<(MetadataXml, Vec<u8>)> {
    let xml = format!(
        r#"<MetaDataObject version="{version}"><Report uuid="{REPORT}"><Properties>
        <Name>Sales</Name><UseStandardCommands>true</UseStandardCommands>{fields}
        </Properties></Report></MetaDataObject>"#
    );
    let doc = MetadataXml::parse(xml.as_bytes())?;
    let packed = patch_metadata_header_blob(base, xml.as_bytes())?;
    Ok((doc, packed.blob))
}

#[test]
fn set_both_storages_then_clear_only_the_explicit_one() -> Result<()> {
    for (version, revision) in [("2.20", 19), ("2.21", 20)] {
        let source = source(version);
        let mut blob = deflate_raw(row(revision, NIL_UUID, NIL_UUID)?.as_bytes())?;
        let empty = ("<VariantsStorage/><SettingsStorage/>", NIL_UUID, NIL_UUID);
        for (fields, variants, settings) in [
            (
                "<VariantsStorage>SettingsStorage.Variants</VariantsStorage><SettingsStorage/>",
                VARIANTS,
                NIL_UUID,
            ),
            empty,
            (
                "<VariantsStorage/><SettingsStorage>SettingsStorage.Settings</SettingsStorage>",
                NIL_UUID,
                SETTINGS,
            ),
            empty,
            (
                "<VariantsStorage>SettingsStorage.Variants</VariantsStorage>\
                 <SettingsStorage>SettingsStorage.Settings</SettingsStorage>",
                VARIANTS,
                SETTINGS,
            ),
            ("<SettingsStorage/>", VARIANTS, NIL_UUID),
            (
                "<SettingsStorage>SettingsStorage.Settings</SettingsStorage>",
                VARIANTS,
                SETTINGS,
            ),
            ("<VariantsStorage/>", NIL_UUID, SETTINGS),
            ("<SettingsStorage/>", NIL_UUID, NIL_UUID),
        ] {
            let (doc, mut patched) = edit(&blob, version, fields)?;
            patch_report_storage_references(&doc, &mut patched, &source)?;
            assert_eq!(
                String::from_utf8(inflate_raw(&patched)?)?,
                row(revision, variants, settings)?,
                "revision {revision}, {fields}"
            );
            blob = patched.clone();
            patch_report_storage_references(&doc, &mut patched, &source)?;
            assert_eq!(
                patched, blob,
                "repeated edit, revision {revision}, {fields}"
            );
        }
    }
    Ok(())
}

#[test]
fn invalid_storage_leaves_the_original_blob_intact() -> Result<()> {
    for (version, revision) in [("2.20", 19), ("2.21", 20)] {
        let source = source(version);
        let empty = deflate_raw(row(revision, NIL_UUID, NIL_UUID)?.as_bytes())?;
        let filled = deflate_raw(row(revision, VARIANTS, SETTINGS)?.as_bytes())?;
        for invalid in ["Catalog.Settings", "SettingsStorage.Missing"] {
            for (base, field, variants, settings) in [
                (
                    &empty,
                    "Report.SettingsStorage",
                    "SettingsStorage.Variants",
                    invalid,
                ),
                (&filled, "Report.VariantsStorage", invalid, ""),
                (&filled, "Report.SettingsStorage", "", invalid),
            ] {
                let fields = format!(
                    "<VariantsStorage>{variants}</VariantsStorage>\
                     <SettingsStorage>{settings}</SettingsStorage>"
                );
                let (doc, mut blob) = edit(base, version, &fields)?;
                let original = blob.clone();
                let error = patch_report_storage_references(&doc, &mut blob, &source).unwrap_err();
                assert_eq!(blob, original, "revision {revision}, {field}, {invalid}");
                let message = format!("{error:#}");
                assert!(message.contains(field), "{message}");
                assert!(message.contains(invalid), "{message}");
            }
        }
    }
    Ok(())
}
