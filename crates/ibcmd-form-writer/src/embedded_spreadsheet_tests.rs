use super::native_embedded_spreadsheet;

#[test]
fn embedded_spreadsheet_preserves_explicit_empty_language_settings() {
    let xml = r#"<Attribute name="Sheet"><Settings>
        <mxl:languageSettings><mxl:currentLanguage/><mxl:defaultLanguage/></mxl:languageSettings>
        <mxl:columns><mxl:size>2</mxl:size></mxl:columns>
        <mxl:rowsItem><mxl:index>0</mxl:index><mxl:row><mxl:empty>true</mxl:empty></mxl:row></mxl:rowsItem>
        <mxl:height>1</mxl:height><mxl:vgRows>1</mxl:vgRows>
    </Settings></Attribute>"#;
    let compiled = native_embedded_spreadsheet(xml, "Sheet").unwrap();
    let language_record = r#"{8,1,12,{"","",0,0,0},"#;
    assert!(compiled.contains(language_record));
}

#[test]
fn embedded_spreadsheet_without_cells_preserves_native_english_settings() {
    use ibcmd_form_body::layout_8_5_1::{Node, parse_node};

    let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
      <Attributes><Attribute name="Sheet">
      <Settings xmlns:mxl="http://v8.1c.ru/8.2/data/spreadsheet" xsi:type="mxl:SpreadsheetDocument">
        <mxl:languageSettings>
            <mxl:currentLanguage>en</mxl:currentLanguage>
            <mxl:defaultLanguage>en</mxl:defaultLanguage>
            <mxl:languageInfo><mxl:id>en</mxl:id><mxl:code>English</mxl:code><mxl:description>English</mxl:description></mxl:languageInfo>
        </mxl:languageSettings>
        <mxl:columns><mxl:size>0</mxl:size></mxl:columns>
        <mxl:rowsItem><mxl:index>0</mxl:index><mxl:row><mxl:empty>true</mxl:empty></mxl:row></mxl:rowsItem>
        <mxl:vgRows>0</mxl:vgRows>
      </Settings></Attribute></Attributes></Form>"#;
    let layout = xml
        .replace("<mxl:size>0", "<mxl:size>2")
        .replace(
            "<mxl:vgRows>0</mxl:vgRows>",
            r#"<mxl:templateMode>true</mxl:templateMode><mxl:defaultFormatIndex>1</mxl:defaultFormatIndex>
               <mxl:height>1</mxl:height><mxl:vgRows>1</mxl:vgRows>
               <mxl:merge><mxl:r>0</mxl:r><mxl:c>0</mxl:c><mxl:w>1</mxl:w></mxl:merge>
               <mxl:format><mxl:width>600</mxl:width></mxl:format>"#,
        );
    let named = layout
        .replace("<mxl:size>2", "<mxl:size>3")
        .replace("<mxl:height>1", "<mxl:height>3")
        .replace("<mxl:vgRows>1", "<mxl:vgRows>3")
        .replace(
            "<mxl:format>",
            r#"<mxl:namedItem xsi:type="mxl:NamedItemCells">
                 <mxl:name>CoverageArea</mxl:name>
                 <mxl:area><mxl:type>Rectangle</mxl:type>
                   <mxl:beginRow>1</mxl:beginRow><mxl:endRow>2</mxl:endRow>
                   <mxl:beginColumn>1</mxl:beginColumn><mxl:endColumn>2</mxl:endColumn>
                 </mxl:area>
               </mxl:namedItem><mxl:format>"#,
        );
    let protected_layout = xml
        .replace("<mxl:description>English</mxl:description>", "<mxl:description/>")
        .replace(
            "<mxl:vgRows>0</mxl:vgRows>",
            "<mxl:templateMode>true</mxl:templateMode><mxl:defaultFormatIndex>1</mxl:defaultFormatIndex>\
             <mxl:vgRows>0</mxl:vgRows><mxl:format><mxl:width>72</mxl:width>\
             <mxl:protection>false</mxl:protection></mxl:format>",
        );
    let compiled = native_embedded_spreadsheet(&protected_layout, "Sheet").unwrap();
    assert!(compiled.contains(r#"{8,1,12,{"en","en",0,1,"en","English","",0},{65664,72,1}"#));
    for form in [xml, layout.as_str(), named.as_str()] {
        let compiled = native_embedded_spreadsheet(form, "Sheet").unwrap();
        let record = r#"{8,1,12,{"en","en",0,1,"en","English","English",0},"#;
        assert!(compiled.contains(record));
        let Node::List(outer) = parse_node(&compiled).unwrap() else {
            panic!("expected a MOXCEL wrapper");
        };
        let Node::List(tagged) = &outer[3] else {
            panic!("expected a tagged MOXCEL value");
        };
        let Node::List(fields) = &tagged[2] else {
            panic!("expected the native MOXCEL record");
        };
        assert_eq!(fields.len(), 68);
        assert_eq!(fields[40].as_leaf(), Some("0"));
    }
    for invalid in [
        layout.replace(
            "</mxl:languageSettings>",
            "</mxl:languageSettings><mxl:languageSettings><mxl:currentLanguage/><mxl:defaultLanguage/></mxl:languageSettings>",
        ),
        layout.replace("<mxl:height>1", "<mxl:height>5</mxl:height><mxl:height>1"),
        layout.replace("</mxl:merge>", "<mxl:unknown>1</mxl:unknown></mxl:merge>"),
        layout.replace("<mxl:format>", r#"<mxl:format xmlns:mxl="urn:wrong">"#),
        named.replace("mxl:NamedItemCells", "mxl:OtherNamedItemCells"),
    ] {
        assert!(native_embedded_spreadsheet(&invalid, "Sheet").is_err());
    }
}
