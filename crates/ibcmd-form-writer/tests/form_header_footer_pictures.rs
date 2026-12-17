use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use ibcmd_form_body::form_body::{
    FormParseContext, extract_form_body_xml_from_body_timed, extract_form_item_assets_from_text,
};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;

#[test]
fn embedded_header_and_footer_pictures_extract_and_round_trip() -> anyhow::Result<()> {
    let fixture_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/form-header-footer-pictures");
    let form_xml = fs::read(fixture_root.join("form.xml"))?;
    let items_root = fixture_root.join("Items");

    let compiled = compile_native_form_body_through(&form_xml, None, None, Some(&items_root))?;
    let parsed = parse_form_body_plain(&compiled)?;

    // Exporting Form.xml emits all five <xr:Abs> references.
    let exported_xml = extract_form_body_xml_from_body_timed(
        &parsed,
        &FormParseContext::new(
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        ),
        None,
    )
    .ok_or_else(|| anyhow::anyhow!("expected compiled form body to export cleanly"))?;
    assert!(exported_xml.contains("<xr:Abs>HeaderPicture.png</xr:Abs>"));
    assert!(exported_xml.contains("<xr:Abs>FooterPicture.png</xr:Abs>"));

    // Extracting embedded assets must recover every referenced PNG file on disk.
    let assets = extract_form_item_assets_from_text(&compiled);
    let extracted: BTreeMap<(String, String), Vec<u8>> = assets
        .into_iter()
        .map(|asset| ((asset.item_name, asset.file_name), asset.content))
        .collect();

    let expected_png = fs::read(items_root.join("ColInput/HeaderPicture.png"))?;
    for (item, file) in [
        ("ColGroup", "HeaderPicture.png"),
        ("ColInput", "HeaderPicture.png"),
        ("ColInput", "FooterPicture.png"),
        ("ColLabel", "HeaderPicture.png"),
        ("ColCheck", "HeaderPicture.png"),
    ] {
        let got = extracted
            .get(&(item.to_string(), file.to_string()))
            .unwrap_or_else(|| panic!("missing extracted asset {item}/{file}"));
        assert_eq!(got, &expected_png, "content mismatch for {item}/{file}");
    }
    assert_eq!(extracted.len(), 5);

    // Re-compiling from a fresh directory populated solely by the exported XML
    // and extracted assets must succeed without missing-file errors.
    let round_trip_root = std::env::temp_dir().join(format!(
        "ibcmd-rs-hdrpic-rt-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let round_trip_items = round_trip_root.join("Items");
    for ((item, file), content) in &extracted {
        let path = round_trip_items.join(item).join(file);
        fs::create_dir_all(path.parent().expect("asset parent dir"))?;
        fs::write(&path, content)?;
    }
    let result = compile_native_form_body_through(
        exported_xml.as_bytes(),
        None,
        None,
        Some(&round_trip_items),
    );
    let _ = fs::remove_dir_all(&round_trip_root);
    result?;
    Ok(())
}
