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

const FORM: &[u8] = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
    <AutoCommandBar name="FormCommandBar" id="-1"/>
</Form>"#;

#[test]
fn unchanged_export_skips_compilation_even_for_a_read_only_form() -> Result<()> {
    let stored = deflate_raw(b"{4,{50,0},\"old\",0}")?;
    let xml = br#"<Form version="2.20"><Unknown/></Form>"#;
    let kept = replace_form_body(&stored, xml, FormModule::Keep, None, None, false, |_| {
        Ok(xml.to_vec())
    })?;
    assert_eq!(kept.blob, stored);
    let changed = replace_form_body(
        &stored,
        xml,
        FormModule::Set(b"new\n"),
        None,
        None,
        false,
        |_| Ok(xml.to_vec()),
    )?;
    assert_eq!(
        inflate_raw(&changed.blob)?.as_slice(),
        b"{4,{50,0},\"new\n\",0}"
    );
    Ok(())
}

#[test]
fn replacement_checks_the_final_blob_and_names_a_lost_property() -> Result<()> {
    let stored = deflate_raw(b"{4,{50,0},\"raw\nmodule\",0}")?;
    let mut renders = 0;
    let failed = replace_form_body(&stored, FORM, FormModule::Keep, None, None, false, |blob| {
        renders += 1;
        if renders == 2 {
            assert_eq!(parse_form_body_blob(blob)?.module_text, "raw\nmodule");
        }
        Ok(std::str::from_utf8(FORM)?
            .replace("/>", "><Visible>false</Visible></AutoCommandBar>")
            .into_bytes())
    });
    assert_eq!(renders, 2);
    let reason = failed.err().context("accepted a changed bar")?.to_string();
    assert!(
        reason.contains("AutoCommandBar") && reason.contains("Visible"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn physical_line_breaks_compare_equally_and_the_writer_receives_the_original() -> Result<()> {
    for version in ["2.20", "2.21"] {
        let xml = format!(
            "\u{feff}<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"{version}\"><Title><v8:item><v8:lang>ru</v8:lang><v8:content>A\nB</v8:content></v8:item></Title><AutoCommandBar name=\"FormCommandBar\" id=\"-1\"/></Form>"
        );
        let crlf = xml.replace("A\nB", "A\r\nB");
        let stored = deflate_raw(b"{4,{50,0},\"\",0}")?;
        let kept = replace_form_body(
            &stored,
            xml.as_bytes(),
            FormModule::Keep,
            None,
            None,
            false,
            |blob| {
                assert_eq!(blob, stored);
                Ok(crlf.as_bytes().to_vec())
            },
        )?;
        assert_eq!(kept.blob, stored);
        let rebuilt = replace_form_body(
            &stored,
            xml.as_bytes(),
            FormModule::Keep,
            None,
            None,
            false,
            |blob| {
                if blob == stored {
                    return Ok(FORM.to_vec());
                }
                Ok(crlf.as_bytes().to_vec())
            },
        )?;
        let imported =
            pack_native_form_body_blob_options(xml.as_bytes(), None, None, None, None, false)?;
        assert_eq!(inflate_raw(&rebuilt.blob)?, inflate_raw(&imported.blob)?);
        let reference = xml.replace("A\nB", "A&#13;B");
        assert!(!overlay_form_xml_equal(
            reference.as_bytes(),
            crlf.as_bytes()
        ));
        let refused = replace_form_body(
            &stored,
            xml.as_bytes(),
            FormModule::Keep,
            None,
            None,
            false,
            |_| Ok(reference.as_bytes().to_vec()),
        );
        assert!(refused.is_err());
    }
    Ok(())
}
