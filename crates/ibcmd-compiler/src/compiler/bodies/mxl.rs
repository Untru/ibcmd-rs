//! Spreadsheet writer and facade for the shared MOXCEL body reader.

pub(crate) use ibcmd_compiler_families::compiler::bodies::mxl::decode_evidenced_mxl;
pub use ibcmd_compiler_families::compiler::bodies::mxl::{
    MxlBody, MxlCodecError, MxlCodecProfile, decode_compatible_mxl,
    decode_compatible_mxl_with_policy, decode_inflated_compatible_mxl, decode_mxl,
};

use super::mxl_native::pack_moxel_spreadsheet_blob_for_configuration_xml_import;
use ibcmd_metadata_blob::{MetadataSourceContext, SpreadsheetNumberFormatHint};

pub fn compile_mxl(
    profile: &MxlCodecProfile,
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    number_format_hint: Option<&SpreadsheetNumberFormatHint>,
) -> Result<Vec<u8>, MxlCodecError> {
    let _ = profile;
    compile_evidenced_mxl(xml, source, number_format_hint)
}

pub(crate) fn compile_evidenced_mxl(
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    number_format_hint: Option<&SpreadsheetNumberFormatHint>,
) -> Result<Vec<u8>, MxlCodecError> {
    let packed =
        pack_moxel_spreadsheet_blob_for_configuration_xml_import(xml, source, number_format_hint)
            .map_err(|error| MxlCodecError::Source(error.to_string()))?;
    decode_evidenced_mxl(&packed.blob)?;
    Ok(packed.blob)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::compiler::families::native::{deflate_bytes, inflate};
    use ibcmd_compiler_families::compiler::bodies::mxl::MOXCEL_HEADER;

    const SIMPLE_SPREADSHEET: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns><size>3</size></columns>
	<rowsItem><index>0</index><row>
		<c><c><f>0</f><tl><v8:item><v8:lang>en</v8:lang><v8:content>Hello</v8:content></v8:item></tl></c></c>
		<c><i>2</i><c><f>0</f><parameter>Name</parameter></c></c>
	</row></rowsItem>
	<defaultFormatIndex>1</defaultFormatIndex>
	<format><width>72</width></format>
</document>"#;

    #[test]
    fn configuration_xml_import_clears_unpublished_moxel_language_flags() {
        use crate::compiler::families::native::{outline, required_list};

        // Actual fresh `ibcmd config import` on both 8.3.27.2214 and
        // 8.5.1.1529 writes zero for both opaque language-record flags,
        // even for several languages or an explicitly empty collection.
        let info_ru = "<languageInfo><id>ru</id><code>Russian</code><description>Russian</description></languageInfo>";
        let info_en = "<languageInfo><id>en</id><code>English</code><description>English</description></languageInfo>";
        let cases = [
            (String::new(), "#", "", 1),
            (
                "<languageSettings><currentLanguage/><defaultLanguage/></languageSettings>"
                    .to_owned(),
                "",
                "",
                0,
            ),
            (
                format!(
                    "<languageSettings><currentLanguage>ru</currentLanguage><defaultLanguage>ru</defaultLanguage>{info_ru}</languageSettings>"
                ),
                "ru",
                "ru",
                1,
            ),
            (
                format!(
                    "<languageSettings><currentLanguage>en</currentLanguage><defaultLanguage>ru</defaultLanguage>{info_ru}{info_en}</languageSettings>"
                ),
                "en",
                "ru",
                2,
            ),
        ];
        for (settings, current, default, count) in cases {
            let xml = std::str::from_utf8(SIMPLE_SPREADSHEET).unwrap().replacen(
                "<columns>",
                &format!("{settings}<columns>"),
                1,
            );
            let raw = compile_mxl(&MxlCodecProfile::fixture(), xml.as_bytes(), None, None).unwrap();
            let plain = inflate(&raw).unwrap();
            let root = outline(&plain[MOXCEL_HEADER.len()..], 4, 0).unwrap();
            let language = required_list(&root.head[3], "template language").unwrap();
            assert_eq!(language[0].as_text(), Some(current));
            assert_eq!(language[1].as_text(), Some(default));
            assert_eq!(language[2].as_token(), Some("0"), "{settings}");
            assert_eq!(
                language[3].as_token().unwrap().parse::<usize>().unwrap(),
                count
            );
            assert_eq!(language.last().unwrap().as_token(), Some("0"), "{settings}");

            // Raw stored-row reconstruction remains a distinct explicit
            // compatibility profile, while the public XML-to-blob packers
            // all agree with the fresh-import compiler.
            let historical =
                super::super::mxl_native::write_native_moxel_body(xml.as_bytes(), None).unwrap();
            let historical_plain = format!("\u{feff}{historical}");
            let historical_root = outline(historical_plain.as_bytes(), 4, 0).unwrap();
            let historical_language =
                required_list(&historical_root.head[3], "historical template language").unwrap();
            assert_eq!(historical_language[2].as_token(), Some("1"));
            assert_eq!(
                historical_language.last().unwrap().as_token(),
                Some(if count > 1 { "1" } else { "0" })
            );
            assert_eq!(
                super::super::mxl_native::pack_moxel_spreadsheet_blob_from_xml(xml.as_bytes())
                    .unwrap()
                    .blob,
                raw
            );
        }
    }

    /// Root revisions `6`, `8` and `9` store the language record without its closing `0`;
    /// the same record under revision `12` still has to carry it.
    #[test]
    fn revisions_6_8_and_9_read_the_short_language_record() {
        let profile = MxlCodecProfile::fixture();
        let compiled = compile_mxl(&profile, SIMPLE_SPREADSHEET, None, None).unwrap();
        let plain = String::from_utf8(inflate(&compiled).unwrap()).unwrap();
        let root = plain.find("{8,1,12,").unwrap();
        let record_start = root + plain[root + 1..].find('{').unwrap() + 1;
        let record_end = record_start + plain[record_start..].find('}').unwrap();
        let record = &plain[record_start..record_end];
        assert!(record.ends_with(",0"), "{record}");
        let short = &record[..record.len() - 2];
        let short_12 = format!(
            "{}{}{}",
            &plain[..record_start],
            short,
            &plain[record_end..]
        );
        assert!(decode_inflated_compatible_mxl(short_12.as_bytes()).is_err());
        for revision in ["6", "8", "9"] {
            let short = short_12.replacen("{8,1,12,", &format!("{{8,1,{revision},"), 1);
            let decoded = decode_inflated_compatible_mxl(short.as_bytes()).unwrap();
            assert!(
                decoded
                    .native_body_text()
                    .starts_with(&format!("{{8,1,{revision},"))
            );
        }
    }

    #[test]
    fn unknown_header_and_root_are_hard_blockers() {
        let profile = MxlCodecProfile::fixture();
        let unknown_header = deflate_bytes(
            b"MOXCEL\0\x09\0\x01\0\x0c\0\xef\xbb\xbf{8,1,0,{0,0,0,0,0,0,0,0},{0},{0},2,{0,1}}",
        )
        .unwrap();
        assert!(matches!(
            decode_mxl(&profile, &unknown_header),
            Err(MxlCodecError::UnsupportedLayout(_))
        ));

        let unknown_root = deflate_bytes(
            b"MOXCEL\0\x08\0\x01\0\x0c\0\xef\xbb\xbf{9,1,0,{0,0,0,0,0,0,0,0},{0},{0},2,{0,1}}",
        )
        .unwrap();
        assert!(decode_mxl(&profile, &unknown_root).is_err());
    }

    #[test]
    fn inflated_mxl_requires_exact_header_bom_and_complete_root() {
        let packed =
            compile_mxl(&MxlCodecProfile::fixture(), SIMPLE_SPREADSHEET, None, None).unwrap();
        let mut plain = Vec::new();
        flate2::read::DeflateDecoder::new(packed.as_slice())
            .read_to_end(&mut plain)
            .unwrap();
        assert!(decode_inflated_compatible_mxl(&plain).is_ok());

        let mut bad_header = plain.clone();
        bad_header[7] ^= 1;
        assert!(decode_inflated_compatible_mxl(&bad_header).is_err());

        let mut bad_bom = plain.clone();
        bad_bom[MOXCEL_HEADER.len()] = b'x';
        assert!(decode_inflated_compatible_mxl(&bad_bom).is_err());

        let mut trailing = plain;
        trailing.extend_from_slice(b"junk");
        assert!(decode_inflated_compatible_mxl(&trailing).is_err());
    }
}
