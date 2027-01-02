use super::*;

#[test]
fn module_splice_preserves_framing_and_uninterpreted_members() -> Result<()> {
    let prefix = "\u{feff}{4,\n {50,0}, \r\n ";
    let suffix = "\t, {0,\"old\"},0}\r\n";
    let original = format!("{prefix}\"old\"{suffix}");
    let stored = deflate_raw(original.as_bytes())?;
    let changed = replace_form_module(&stored, b"\xef\xbb\xbfnew\n\"quoted\"\r\n")?;
    let expected = format!("{prefix}\"new\n\"\"quoted\"\"\r\n\"{suffix}");
    assert_eq!(inflate_raw(&changed.blob)?, expected.as_bytes());
    assert_eq!(changed.plain_bytes, expected.len());
    assert_eq!(changed.output_sha256, hex_sha256(&changed.blob));
    Ok(())
}

#[test]
fn keep_splices_raw_token_including_empty_module() -> Result<()> {
    for token in ["\"\"", "\"one\n\"\"two\"\"\r\n\""] {
        let stored = format!("{{4,{{50,0}},{token},0}}");
        let candidate = deflate_raw(b"{4,{59,0},\"placeholder\",1}")?;
        let original = &stored[FormBodyContainer::parse(&stored)?.module_range];
        let result = splice(candidate, original)?;
        let expected = format!("{{4,{{59,0}},{token},1}}");
        assert_eq!(inflate_raw(&result.blob)?, expected.as_bytes());
    }
    Ok(())
}
