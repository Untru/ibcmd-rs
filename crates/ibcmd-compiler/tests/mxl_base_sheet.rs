use std::collections::BTreeMap;

use ibcmd_compiler::compiler::bodies::mxl::{MxlCodecProfile, decode_compatible_mxl, decode_mxl};
use ibcmd_compiler::compiler::bodies::mxl_native::{
    pack_moxel_spreadsheet_blob_from_xml, write_native_moxel_body,
};
use ibcmd_moxel::{
    MoxelExtensionMethod, format_moxel_spreadsheet_xml, try_parse_moxel_spreadsheet_text,
};

fn no_builtin(_: &str) -> Option<&'static str> {
    None
}

#[test]
fn mxl_base_sheet_merge_and_replace_round_trip() -> anyhow::Result<()> {
    for (fixture, expected_method) in [
        (
            include_bytes!("fixtures/mxl-base-sheet/merge.xml").as_slice(),
            MoxelExtensionMethod::Merge,
        ),
        (
            include_bytes!("fixtures/mxl-base-sheet/replace.xml").as_slice(),
            MoxelExtensionMethod::Replace,
        ),
    ] {
        let packed = pack_moxel_spreadsheet_blob_from_xml(fixture)?;
        // Must pass strict MOXCEL trailer and full document_sections validation.
        let _ = decode_mxl(&MxlCodecProfile::fixture(), &packed.blob)?;
        let decoded_body = decode_compatible_mxl(&packed.blob)?;
        let body_text = decoded_body.native_body_text();

        let parsed = try_parse_moxel_spreadsheet_text(body_text, &BTreeMap::new(), no_builtin)
            .map_err(|err| anyhow::anyhow!("moxel decode failed: {err:?}"))?
            .ok_or_else(|| anyhow::anyhow!("expected MOXCEL body to parse"))?;
        assert!(parsed.base_sheet.is_some(), "baseSheet must be decoded");
        assert_eq!(parsed.extension_method, Some(expected_method));

        let exported_xml = format_moxel_spreadsheet_xml(&parsed)
            .map_err(|err| anyhow::anyhow!("moxel format failed: {err:?}"))?;
        let normalized_expected = std::str::from_utf8(fixture)?
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n");
        let normalized_exported = exported_xml
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .trim_end_matches('\n')
            .to_string();
        assert_eq!(
            normalized_exported,
            normalized_expected.trim_end_matches('\n')
        );
    }
    Ok(())
}

#[test]
fn mxl_base_sheet_rejects_nested_and_unknown_extension_method() {
    let nested = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
	<columns><size>1</size></columns>
	<vgRows>0</vgRows>
	<baseSheet>
		<columns><size>1</size></columns>
		<vgRows>0</vgRows>
		<baseSheet><columns><size>1</size></columns><vgRows>0</vgRows></baseSheet>
	</baseSheet>
</document>"#;
    let err = write_native_moxel_body(nested, None).unwrap_err();
    assert!(
        err.to_string().contains("nested baseSheet"),
        "unexpected error: {err:#}"
    );

    let bad_method = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
	<columns><size>1</size></columns>
	<vgRows>0</vgRows>
	<extensionMethod>InvalidMode</extensionMethod>
</document>"#;
    let err = write_native_moxel_body(bad_method, None).unwrap_err();
    assert!(
        err.to_string().contains("extensionMethod InvalidMode"),
        "unexpected error: {err:#}"
    );
}
