//! Spreadsheet XML writer and shared MOXCEL reader.
use super::mxl_native::pack_moxel_spreadsheet_blob_from_xml_with_source_and_hint;
use ibcmd_metadata_blob::{MetadataSourceContext, SpreadsheetNumberFormatHint};

pub(crate) use ibcmd_compiler_families::compiler::bodies::mxl::decode_evidenced_mxl;
pub use ibcmd_compiler_families::compiler::bodies::mxl::{
    MxlBody, MxlCodecError, MxlCodecProfile, decode_compatible_mxl, decode_inflated_compatible_mxl,
    decode_mxl,
};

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
        pack_moxel_spreadsheet_blob_from_xml_with_source_and_hint(xml, source, number_format_hint)
            .map_err(|error| MxlCodecError::Source(error.to_string()))?;
    decode_evidenced_mxl(&packed.blob)?;
    Ok(packed.blob)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::compiler::families::native::{deflate_bytes, inflate};
    use ibcmd_compiler_families::compiler::bodies::mxl::SpreadsheetTemplate;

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
        for revision in ["1", "6", "8", "9"] {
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
    fn publication_checks_the_whole_document() {
        use ibcmd_compiler_families::compiler::bodies::mxl::verify_publication;
        let compiled =
            compile_mxl(&MxlCodecProfile::fixture(), SIMPLE_SPREADSHEET, None, None).unwrap();
        let bytes = inflate(&compiled).unwrap();
        verify_publication(bytes.clone()).unwrap();
        let plain = String::from_utf8(bytes).unwrap();
        let root = plain.find("{8,1,12,").unwrap();
        let early = plain[root..].find('}').unwrap() + root + 1;
        let mut errors = vec![];
        for (key, doc) in [
            ("empty", format!("{},0,0,1,0,0,0}}", &plain[..early])),
            (
                "opaque",
                format!("{},garbage,0,0,1,0,0,0}}", &plain[..early]),
            ),
            (
                "row count",
                plain.replacen(",0,2,1,0,0,2,0,", ",0,2,2,0,0,2,0,", 1),
            ),
            (
                "cell count",
                plain.replacen(",0,2,1,0,0,2,0,", ",0,2,1,0,0,18446744073709551615,0,", 1),
            ),
            ("prefix", plain.replacen("{8,1,12,", "{ 8,1,12,", 1)),
        ] {
            assert_ne!(doc, plain);
            if verify_publication(doc.into_bytes()).is_ok() {
                errors.push(key);
            }
        }
        assert!(errors.is_empty(), "accepted {errors:?}");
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
        bad_bom[SpreadsheetTemplate::HEADER.len()] = b'x';
        assert!(decode_inflated_compatible_mxl(&bad_bom).is_err());

        let mut trailing = plain;
        trailing.extend_from_slice(b"junk");
        assert!(decode_inflated_compatible_mxl(&trailing).is_err());
    }
}
