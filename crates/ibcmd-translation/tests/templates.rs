use ibcmd_edt::TranslationSourceFormat::{self, DesignerXml, Edt};
use ibcmd_translation::{
    DictionaryProject, Domain, KeyCase, PreviewOptions, PreviewStatus, Storage,
    apply_xml_translations, preview,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use std::{collections::BTreeMap, fs, path::Path};

const CELL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
 <languageSettings><currentLanguage>en</currentLanguage><defaultLanguage>en</defaultLanguage>
  <languageInfo><id>en</id><code>English</code><description>English</description></languageInfo>
 </languageSettings>
 <rowsItem><index>4</index><row>
  <c><i>3</i><c><f>1</f><tl><v8:item><v8:lang>en</v8:lang><v8:content>Static</v8:content></v8:item></tl></c></c>
  <c><c><f>2</f><parameter>SameName</parameter></c></c>
 </row></rowsItem>
</document>"#;
const COMPOSITION: &str = r#"<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings">
 <dataSet><name>Rows</name><field><dataPath>NameAlias</dataPath><field>Name</field><title><v8:item><v8:lang>en</v8:lang><v8:content>SameName</v8:content></v8:item></title></field><query><![CDATA[SELECT Name FROM Catalog.Items]]></query></dataSet>
 <parameter><name>Caption</name><title><v8:item><v8:lang>en</v8:lang><v8:content>SameName</v8:content></v8:item><v8:item><v8:lang>ru</v8:lang><v8:content>Подпись</v8:content></v8:item></title><expression>Sum(Amount)</expression></parameter>
 <settingsVariant><dcsset:name>Main</dcsset:name><dcsset:presentation><v8:item><v8:lang>en</v8:lang><v8:content>Main</v8:content></v8:item></dcsset:presentation></settingsVariant>
</DataCompositionSchema>"#;

fn entry(path: &str, text: &str) -> SourceEntry {
    SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
}

fn source(format: TranslationSourceFormat, cell: &str) -> SourceTree {
    source_with_templates(format, cell, COMPOSITION)
}

fn source_with_templates(
    format: TranslationSourceFormat,
    cell: &str,
    composition: &str,
) -> SourceTree {
    let files = match format {
        Edt => vec![
            entry(
                "src/Configuration/Configuration.mdo",
                "<Configuration><languages><name>Romanian</name><languageCode>ro</languageCode></languages></Configuration>",
            ),
            entry("src/CommonTemplates/Sheet/Template.mxlx", cell),
            entry(
                "src/Reports/Report/Report.mdo",
                "<Report><name>Report</name><templates><name>Schema</name><synonym><key>en</key><value>Schema</value></synonym></templates></Report>",
            ),
            entry(
                "src/Reports/Report/Templates/Schema/Template.dcs",
                composition,
            ),
            entry(
                "src/CommonTemplates/Notes/Template.html",
                "<html>Unchanged</html>",
            ),
        ],
        DesignerXml => vec![
            entry(
                "Configuration.xml",
                "<MetaDataObject><Configuration><Properties/><ChildObjects><Language>Romanian</Language></ChildObjects></Configuration></MetaDataObject>",
            ),
            entry(
                "Languages/Romanian.xml",
                "<MetaDataObject><Language><Properties><LanguageCode>ro</LanguageCode></Properties></Language></MetaDataObject>",
            ),
            entry("CommonTemplates/Sheet/Ext/Template.xml", cell),
            entry(
                "Reports/Report/Templates/Schema.xml",
                r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Template><Properties><Name>Schema</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Schema</v8:content></v8:item></Synonym></Properties></Template></MetaDataObject>"#,
            ),
            entry(
                "Reports/Report/Templates/Schema/Ext/Template.xml",
                composition,
            ),
            entry(
                "CommonTemplates/Notes/Ext/Template.html",
                "<html>Unchanged</html>",
            ),
        ],
    };
    SourceTree::new(files).unwrap()
}

fn dictionary(root: &Path) -> DictionaryProject {
    for (path, contents) in [
        (
            "src/CommonTemplates/Sheet/Template_ro.lstr",
            "Row.4.Cell.3.Content=Text fix\nFormats.1.Content=13\nFormats.2.Content=Localized format\n",
        ),
        (
            "src/Reports/Report/Templates/Schema/Template_ro.lstr",
            "DataSet.Rows.Field.Name.Title.Content=Nume\nDataSet.Rows.Folder.Name.Title.Content=Dosar\nCalc.Amount.Title.Content=Sumă\nParameter.Caption.Title.Content=Legendă\nVariant.Main.Presentation.Content=Principal\n",
        ),
        (
            "src/Reports/Report/Report_ro.lstr",
            "Template.Schema.Synonym=Schemă\n",
        ),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    DictionaryProject::read(root, "Main").unwrap()
}

fn options(format: TranslationSourceFormat) -> PreviewOptions<'static> {
    PreviewOptions {
        format,
        owners: &["Main"],
        domain: Domain::Interface,
        source_language: "en",
        target_languages: &["ro"],
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
        placeholder_policy: Default::default(),
        scopes: &[],
        fill_empty_from_source: false,
    }
}

#[test]
fn edt_adds_another_language_to_a_format_without_source_text() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(temp.path());
    let mut opts = options(Edt);
    opts.fill_empty_from_source = true;
    let sheet = CELL.replace(
        "</document>",
        "<format/><format><format/></format></document>",
    );
    let first = apply_xml_translations(&source(Edt, &sheet), None, &[project], &opts).unwrap();
    let mut files = first.tree.entries().to_vec();
    let config = files
        .iter_mut()
        .find(|f| f.path().as_str().ends_with("/Configuration.mdo"))
        .unwrap();
    *config = entry(config.path().as_str(), &std::str::from_utf8(config.bytes()).unwrap().replace("</Configuration>", "<languages><name>Russian</name><languageCode>ru</languageCode></languages></Configuration>"));
    let tree = SourceTree::new(files).unwrap();
    fs::write(
        temp.path()
            .join("src/CommonTemplates/Sheet/Template_ru.lstr"),
        "Formats.2.Content=Second format\n",
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    opts.target_languages = &["ru"];
    let result = apply_xml_translations(&tree, None, &dictionaries, &opts).unwrap();
    let file = result
        .tree
        .entries()
        .iter()
        .find(|f| f.path().as_str().ends_with(".mxlx"))
        .unwrap();
    let xml = std::str::from_utf8(file.bytes()).unwrap();
    assert!(xml.contains("<v8:lang>ro</v8:lang><v8:content>Localized format</v8:content>"));
    assert!(xml.contains("<v8:lang>ru</v8:lang><v8:content>Second format</v8:content>"));
}

#[test]
fn repeated_dcs_source_fill_preserves_an_existing_translation() {
    let xml = COMPOSITION.replace(
        "Sum(Amount)",
        r#"NStr("en = 'year'") + NStr("en = 'year'; ro = 'existing'")"#,
    );
    let tree = source_with_templates(Edt, CELL, &xml);
    let mut opts = options(Edt);
    opts.fill_empty_from_source = true;
    let temp = tempfile::tempdir().unwrap();
    let without_source = dictionary(temp.path());
    fs::write(
        temp.path()
            .join("src/Reports/Report/Templates/Schema/Template_en.lstr"),
        "Parameter.Caption.Expr.Expression.NStr.year.Value=year\n",
    )
    .unwrap();
    let with_source = DictionaryProject::read(temp.path(), "Main").unwrap();
    for project in [without_source, with_source] {
        let result = apply_xml_translations(&tree, None, &[project], &opts).unwrap();
        let file = result
            .tree
            .entries()
            .iter()
            .find(|f| f.path().as_str().ends_with(".dcs"))
            .unwrap();
        let output = std::str::from_utf8(file.bytes())
            .unwrap()
            .replace("&quot;", "\"");
        assert!(
            output.contains(
                r#"NStr("en = 'year'; ro = 'year'") + NStr("en = 'year'; ro = 'existing'")"#
            ),
            "{output}"
        );
    }
}

#[test]
fn dcs_validates_format_arguments_before_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp
        .path()
        .join("src/Reports/Report/Templates/Schema/Template_ro.lstr");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let xml = COMPOSITION.replace("Sum(Amount)", r#"NStr("en = 'Order %1'")"#);
    let tree = source_with_templates(Edt, CELL, &xml);
    let mut opts = options(Edt);
    let project = |value: &str| {
        fs::write(
            &path,
            format!("Parameter.Caption.Expr.Expression.NStr.Order\\ %1.Value={value}\n"),
        )
        .unwrap();
        [DictionaryProject::read(temp.path(), "Main").unwrap()]
    };
    let changed = project("Order %2");
    assert!(apply_xml_translations(&tree, None, &changed, &opts).is_err());
    opts.placeholder_policy = ibcmd_translation::NstrPlaceholderPolicy::LanguageTool;
    let result = apply_xml_translations(&tree, None, &changed, &opts).unwrap();
    let edit = result
        .inventory
        .entries
        .iter()
        .find(|item| item.source.as_deref() == Some("Order %1"))
        .unwrap();
    assert_eq!(edit.value.as_deref(), Some("Order %2"));
    assert!(
        edit.detail
            .as_deref()
            .unwrap()
            .contains("Template_ro.lstr:1")
    );
    assert!(apply_xml_translations(&tree, None, &project("Order %(1"), &opts).is_err());
}

#[test]
fn dcs_expression_nstr_uses_its_own_key_and_keeps_the_surrounding_expression() {
    let xml = COMPOSITION
        .replace("</title></field>", r#"</title><presentationExpression>NStr("en = 'year'") + NStr("en = 'year'; ro = 'an'")</presentationExpression></field>"#)
        .replace("Sum(Amount)", r#"NStr("en = 'year'")"#)
        .replace("</DataCompositionSchema>", r#"<calculatedField><dataPath>Period</dataPath><expression>Format(Date, NStr("en = 'DF=''q ""quarter""'''"))</expression></calculatedField></DataCompositionSchema>"#);
    let temp = tempfile::tempdir().unwrap();
    let path = temp
        .path()
        .join("src/Reports/Report/Templates/Schema/Template_ro.lstr");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        r#"DataSet.Rows.Field.Name.Expr.PresentationExpression.NStr.year.Value=an
Parameter.Caption.Expr.Expression.NStr.year.Value=anul
Calc.Period.Expr.Expression.NStr.DF\='q\ "quarter"'.Value=DF='q "trimestru"'
"#,
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let tree = source_with_templates(Edt, CELL, &xml);
    let result = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    let file = result
        .tree
        .entries()
        .iter()
        .find(|f| f.path().as_str().ends_with(".dcs"))
        .unwrap();
    let output = std::str::from_utf8(file.bytes())
        .unwrap()
        .replace("&quot;", "\"");
    assert!(
        output.contains(r#"NStr("en = 'year'; ro = 'an'") + NStr("en = 'year'; ro = 'an'")"#),
        "{output}"
    );
    assert!(output.contains(r#"<expression>NStr("en = 'year'; ro = 'anul'")</expression>"#));
    assert!(output.contains(
        r#"Format(Date, NStr("en = 'DF=''q ""quarter""'''; ro = 'DF=''q ""trimestru""'''"))"#
    ));
}

#[test]
fn spreadsheet_parameter_editor_text_is_not_a_translation_field() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp
        .path()
        .join("src/CommonTemplates/Sheet/Template_ro.lstr");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        "#Translations for: interface\nRow.4.Cell.4.Content=Do not publish this\n",
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let text = CELL.replace(
        "<parameter>SameName</parameter>",
        "<tl><v8:item><v8:lang>en</v8:lang><v8:content>....</v8:content></v8:item></tl><parameter>SameName</parameter>",
    ).replace("</document>", "<format/><format><fillType>Parameter</fillType></format></document>");
    let result =
        apply_xml_translations(&source(Edt, &text), None, &dictionaries, &options(Edt)).unwrap();
    assert!(result.changed.is_empty());
    assert!(
        !result
            .inventory
            .entries
            .iter()
            .any(|entry| entry.location.key.as_deref() == Some("Row.4.Cell.4.Content"))
    );
}

#[test]
fn spreadsheet_localizes_format_and_edit_format_without_changing_cell_links() {
    let value = "<v8:item><v8:lang>en</v8:lang><v8:content>Source format</v8:content></v8:item>";
    let cell = CELL.replace(
        "</document>",
        &format!(
            "<format><width>12</width><mask><v8:item><v8:lang>en</v8:lang><v8:content>13</v8:content></v8:item></mask></format><format><format>{value}</format><editFormat>{value}</editFormat></format></document>"
        ),
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];

    for format in [Edt, DesignerXml] {
        let tree = source(format, &cell);
        let translated =
            apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let sheet = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().contains("/Sheet/"))
            .unwrap();
        let content = std::str::from_utf8(sheet.bytes()).unwrap();
        assert_eq!(
            content
                .matches("<v8:content>Localized format</v8:content>")
                .count(),
            2
        );
        assert!(content.contains("<width>12</width>"));
        assert!(content.contains("<v8:lang>ro</v8:lang><v8:content>13</v8:content>"));
        assert!(content.contains("<f>2</f><parameter>SameName</parameter>"));
    }
}

#[test]
fn spreadsheet_fills_declared_empty_formats_from_context_without_an_english_entry() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    let sheet = CELL.replace(
        "</document>",
        concat!(
            "<format/><format><format/></format>",
            "<format><format><v8:item><v8:lang>en</v8:lang><v8:content>NF=2</v8:content></v8:item></format>",
            "<editFormat/></format></document>",
        ),
    );
    let tree = source(Edt, &sheet);
    let mut opts = options(Edt);
    opts.fill_empty_from_source = true;
    let result = apply_xml_translations(&tree, None, &dictionaries, &opts).unwrap();
    let sheet = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str().ends_with("Sheet/Template.mxlx"))
        .unwrap();
    let xml = std::str::from_utf8(sheet.bytes()).unwrap();
    assert!(xml.contains(concat!(
        "<format><v8:item><v8:lang>ro</v8:lang>",
        "<v8:content>Localized format</v8:content></v8:item></format>"
    )));
    assert!(xml.contains("<v8:lang>ro</v8:lang><v8:content>NF=2</v8:content>"));
    assert!(xml.contains("<editFormat/>"));
    assert!(!xml.contains("<v8:content>13</v8:content>"));
}

#[test]
fn composition_localized_values_follow_named_and_indexed_contexts() {
    let composition = r#"<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema"
        xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
        xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core" xmlns:s="http://v8.1c.ru/8.1/data-composition-system/settings">
        <dataSet><name>Rows</name><field><dataPath>Alias</dataPath><field>Amount</field><appearance>
            <c:item><c:parameter>Width</c:parameter><c:value>3</c:value></c:item>
            <c:item><c:parameter>Format</c:parameter><c:value xsi:type="v8:LocalStringType"><v8:item><v8:lang>en</v8:lang><v8:content>NFD=2</v8:content></v8:item></c:value></c:item>
            <c:item><c:parameter>EditFormat</c:parameter><c:value xsi:type="v8:LocalStringType"><v8:item><v8:lang>en</v8:lang><v8:content>NFD=4</v8:content></v8:item></c:value></c:item>
            <c:item><c:parameter>Text</c:parameter><c:value xsi:type="v8:LocalStringType"><v8:item><v8:lang>en</v8:lang><v8:content>Label</v8:content></v8:item></c:value></c:item>
        </appearance></field></dataSet>
        <template xmlns:a="http://v8.1c.ru/8.1/data-composition-system/area-template">
            <name>Header</name>
            <template xsi:type="a:AreaTemplate">
                <a:item xsi:type="a:TableRow"><a:tableCell><a:item xsi:type="a:Field">
                    <a:value xsi:type="v8:LocalStringType"><v8:item><v8:lang>en</v8:lang><v8:content>Amount</v8:content></v8:item></a:value>
                </a:item></a:tableCell></a:item>
            </template>
            <parameter xsi:type="a:ExpressionAreaTemplateParameter">
                <a:name>Mode</a:name><a:expression>&amp;Mode</a:expression>
            </parameter>
        </template>
        <parameter><name>Mode</name><availableValue><presentation><v8:item><v8:lang>en</v8:lang><v8:content>Low</v8:content></v8:item></presentation></availableValue></parameter>
        <settingsVariant><s:name>View</s:name><s:settings><s:selection>
            <s:item xsi:type="s:SelectedItemFolder"><s:item xsi:type="s:SelectedItemField"><s:field>Amount</s:field>
                <s:lwsTitle><v8:item><v8:lang>en</v8:lang><v8:content>Price</v8:content></v8:item></s:lwsTitle>
            </s:item></s:item>
        </s:selection></s:settings></settingsVariant>
    </DataCompositionSchema>"#;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("src/Reports/Report/Templates/Schema");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Template_ro.lstr"),
        concat!(
            "DataSet.Rows.Field.Amount.Appearance.Items.1.Content=ЧДЦ\\=3\n",
            "DataSet.Rows.Field.Amount.Appearance.Items.2.Content=ЧДЦ\\=5\n",
            "DataSet.Rows.Field.Amount.Appearance.Items.3.Content=ЧДЦ\\=7\n",
            "Template.Header.Template.Items.0.Cells.0.Item.0.Content=Sumă\n",
            "Parameter.Mode.AvailableValues.0.Presentation.Content=Mic\n",
            "Variant.View.Settings.Selection.Items.0.Items.0.Title.Content=Preț\n",
        ),
    )
    .unwrap();
    let projects = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, CELL, composition);
        let translated = apply_xml_translations(&tree, None, &projects, &options(format)).unwrap();
        let schema = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().contains("Templates/Schema/"))
            .unwrap();
        let text = std::str::from_utf8(schema.bytes()).unwrap();
        let expected = if format == Edt { "NFD=3" } else { "ЧДЦ=3" };
        let edit = if format == Edt { "NFD=5" } else { "ЧДЦ=5" };
        for value in [expected, edit, "ЧДЦ=7", "Mic", "Preț", "Sumă"] {
            assert!(text.contains(&format!("<v8:content>{value}</v8:content>")));
        }
        assert!(text.contains("<c:value>3</c:value>"));
        assert!(text.contains("<a:expression>&amp;Mode</a:expression>"));
    }
}

#[test]
fn composition_folder_title_uses_its_type_and_data_path() {
    let folder = r#"<field xmlns:schemaType="http://www.w3.org/2001/XMLSchema-instance"
        xmlns:dcs="http://v8.1c.ru/8.1/data-composition-system/schema"
        schemaType:type="dcs:DataSetFieldFolder">
        <dataPath>Name</dataPath><title><v8:item><v8:lang>en</v8:lang><v8:content>Group</v8:content></v8:item></title>
    </field>"#;
    let composition = COMPOSITION.replace("</field><query>", &format!("</field>{folder}<query>"));
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];

    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, CELL, &composition);
        let translated =
            apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let schema = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().contains("Templates/Schema/"))
            .unwrap();
        let content = std::str::from_utf8(schema.bytes()).unwrap();
        assert_eq!(content.matches("<v8:content>Dosar</v8:content>").count(), 1);
        assert_eq!(content.matches("<v8:content>Nume</v8:content>").count(), 1);
    }
}

#[test]
fn calculated_composition_field_title_uses_calc_dictionary_address() {
    let composition = COMPOSITION.replace(
        "</DataCompositionSchema>",
        "<calculatedField><dataPath>Amount</dataPath><expression>Price * Count</expression><title><v8:item><v8:lang>en</v8:lang><v8:content>Amount</v8:content></v8:item></title></calculatedField></DataCompositionSchema>",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];

    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, CELL, &composition);
        let translated =
            apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let schema = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().contains("Templates/Schema/"))
            .unwrap();
        let content = std::str::from_utf8(schema.bytes()).unwrap();
        assert!(content.contains("<v8:content>Sumă</v8:content>"));
        assert!(content.contains("<expression>Price * Count</expression>"));
    }
}

#[test]
fn identical_composition_field_keys_translate_every_title() {
    let first = COMPOSITION.find("<field>").unwrap();
    let end = COMPOSITION.find("</field><query>").unwrap() + "</field>".len();
    let field = &COMPOSITION[first..end];
    let composition = COMPOSITION.replace("</field><query>", &format!("</field>{field}<query>"));
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];

    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, CELL, &composition);
        let translated =
            apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let schema = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().contains("Templates/Schema/"))
            .unwrap();
        let content = std::str::from_utf8(schema.bytes()).unwrap();
        assert_eq!(content.matches("<v8:content>Nume</v8:content>").count(), 2);
        let again = apply_xml_translations(&translated.tree, None, &dictionaries, &options(format))
            .unwrap();
        assert!(again.changed.is_empty());

        let conflicting_field = field.replace("SameName", "Other title");
        let conflicting = COMPOSITION.replace(
            "</field><query>",
            &format!("</field>{conflicting_field}<query>"),
        );
        let tree = source_with_templates(format, CELL, &conflicting);
        assert!(apply_xml_translations(&tree, None, &dictionaries, &options(format)).is_err());
    }
}

#[test]
fn language_tool_preferences_fill_empty_template_translations_from_source() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    let cell = CELL.replace(
        "<c><c><f>2</f><parameter>SameName</parameter></c></c>",
        "<c><c><f>2</f><tl><v8:item><v8:lang>en</v8:lang><v8:content>Other</v8:content></v8:item></tl></c></c>",
    );
    let prefs = ".settings/com.e1c.langtool.v8.dt.prefs";
    let tree = SourceTree::new(
        source(Edt, &cell)
            .entries()
            .iter()
            .cloned()
            .chain([entry(
                prefs,
                "eclipse.preferences.version=1\ntranslationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
            )])
            .collect(),
    )
    .unwrap();
    let translated = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    let sheet = translated
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str().ends_with("Template.mxlx"))
        .unwrap();
    let content = std::str::from_utf8(sheet.bytes()).unwrap();
    assert!(content.contains("<v8:lang>ro</v8:lang><v8:content>Text fix</v8:content>"));
    assert!(content.contains("<v8:lang>ro</v8:lang><v8:content>Other</v8:content>"));
    let report = translated
        .inventory
        .entries
        .iter()
        .find(|entry| entry.location.key.as_deref() == Some("Row.4.Cell.4.Content"))
        .unwrap();
    assert_eq!(report.value.as_deref(), Some("Other"));
    assert!(report.dictionary.is_empty());
    assert!(
        apply_xml_translations(&translated.tree, None, &dictionaries, &options(Edt))
            .unwrap()
            .changed
            .is_empty()
    );
}

#[test]
fn malformed_localized_template_pairs_block_preview_and_apply() {
    let cell = CELL.replace(
        "<v8:content>Static</v8:content>",
        "<v8:content>Static</v8:content><v8:content>Duplicate</v8:content>",
    );
    let composition = COMPOSITION.replacen(
        "<v8:lang>en</v8:lang>",
        "<foreign:lang xmlns:foreign=\"urn:foreign\">en</foreign:lang>",
        1,
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, &cell, &composition);
        let before = tree.clone();
        let options = options(format);
        let report = preview(&tree, &dictionaries, &options).unwrap();
        let template_entries: Vec<_> = report
            .entries
            .iter()
            .filter(|item| {
                let path = &item.location.source_path;
                path.contains("Sheet/") || path.contains("Templates/Schema/")
            })
            .map(|item| &item.status)
            .collect();
        assert_eq!(
            template_entries,
            [&PreviewStatus::ReadError, &PreviewStatus::ReadError],
            "{format:?}"
        );
        let error = apply_xml_translations(&tree, None, &dictionaries, &options)
            .err()
            .expect("malformed template pairs must block apply");
        assert!(error.contains("ReadError"), "{format:?}: {error}");
        assert_eq!(tree, before);
    }
}

#[test]
fn templates_resolve_inherited_prefixes_and_leave_foreign_fields_alone() {
    const FOREIGN_CELL: &str = r#"<foreign:tl xmlns:foreign="urn:foreign"><loc:item><loc:lang>en</loc:lang><loc:content>Foreign cell</loc:content></loc:item></foreign:tl>"#;
    const FOREIGN_TITLE: &str = r#"<foreign:title xmlns:foreign="urn:foreign"><loc:item><loc:lang>en</loc:lang><loc:content>Foreign title</loc:content></loc:item></foreign:title>"#;
    const FOREIGN_SETTINGS: &str = r#"<foreign:languageSettings xmlns:foreign="urn:foreign"/>"#;
    let cell = CELL
        .replace(
            "<languageSettings>",
            &format!("{FOREIGN_SETTINGS}<languageSettings>"),
        )
        .replace("<row>", "<row xmlns:loc=\"http://v8.1c.ru/8.1/data/core\">")
        .replace("<tl>", &format!("{FOREIGN_CELL}<tl>"))
        .replace("v8:", "loc:");
    let composition = COMPOSITION
        .replace("<dataSet>", "<dataSet xmlns:loc=\"http://v8.1c.ru/8.1/data/core\">")
        .replacen(
            "<title><v8:item><v8:lang>en</v8:lang><v8:content>SameName</v8:content></v8:item></title>",
            &format!("{FOREIGN_TITLE}<title><loc:item><loc:lang>en</loc:lang><loc:content>SameName</loc:content></loc:item></title>"),
            1,
        );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    for format in [Edt, DesignerXml] {
        let tree = source_with_templates(format, &cell, &composition);
        let result = apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let mut template_count = 0;
        for file in result.tree.entries() {
            let path = file.path().as_str();
            let text = std::str::from_utf8(file.bytes()).unwrap();
            if path.contains("Sheet/") {
                assert!(text.contains(FOREIGN_CELL), "{text}");
                assert!(text.contains(FOREIGN_SETTINGS), "{text}");
                assert!(
                    text.contains("<loc:content>Text fix</loc:content>"),
                    "{text}"
                );
                template_count += 1;
            } else if path.contains("Templates/Schema/") {
                assert!(text.contains(FOREIGN_TITLE), "{text}");
                assert!(text.contains("<loc:content>Nume</loc:content>"), "{text}");
                template_count += 1;
            }
        }
        assert_eq!(template_count, 2);
    }
}

#[test]
fn language_tool_rebuilds_spreadsheet_targets_even_without_a_context_file() {
    let dictionaries = [DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &BTreeMap::from([
            (
                "src/CommonTemplates/Sheet/Template_ro.lstr".into(),
                b"Row.4.Cell.5.Content=From dictionary\n".to_vec(),
            ),
            (
                "src/CommonTemplates/Sheet/Template_en.lstr".into(),
                b"Row.4.Cell.3.Content=Do not override the source\n".to_vec(),
            ),
        ]),
        "Main",
    )
    .unwrap()];
    let declared = CELL
        .replace(
            "<v8:content>Static</v8:content></v8:item></tl>",
            "<v8:content>Static</v8:content></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>Stale</v8:content></v8:item></tl>",
        )
        .replace(
            "<parameter>SameName</parameter>",
            "<tl>\n <v8:item><v8:lang>ro</v8:lang><v8:content>Target only</v8:content></v8:item>\n</tl>",
        )
        .replace(
            "</row>",
            "<c><c><f>2</f><tl><v8:item><v8:lang>ro</v8:lang><v8:content>Target to update</v8:content></v8:item></tl></c></c></row>",
        );
    let unbound = "src/CommonTemplates/Unbound/Template.mxlx";
    let tree = SourceTree::new(
        source(Edt, &declared)
            .entries()
            .iter()
            .cloned()
            .chain([
                entry(unbound, CELL),
                entry(
                    ".settings/com.e1c.langtool.v8.dt.prefs",
                    "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
                ),
            ])
            .collect(),
    )
    .unwrap();
    let translated = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    let sheet = translated
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "src/CommonTemplates/Sheet/Template.mxlx")
        .unwrap();
    let content = std::str::from_utf8(sheet.bytes()).unwrap();
    assert!(content.contains("<v8:lang>ro</v8:lang><v8:content>Static</v8:content>"));
    assert!(!content.contains("Stale"));
    assert!(!content.contains("Target only"));
    assert!(content.contains("<v8:lang>ro</v8:lang><v8:content>From dictionary</v8:content>"));
    assert!(
        content.contains("<tl/>") || content.contains("<tl></tl>"),
        "{content}"
    );
    assert!(
        translated
            .inventory
            .entries
            .iter()
            .any(|edit| edit.status == PreviewStatus::Cleared)
    );
    let unbound_sheet = translated
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == unbound)
        .unwrap();
    let unbound_content = std::str::from_utf8(unbound_sheet.bytes()).unwrap();
    assert!(unbound_content.contains("<v8:lang>ro</v8:lang><v8:content>Static</v8:content>"));
    assert!(unbound_content.contains("<languageInfo><id>ro</id>"));
    assert!(
        translated
            .changed
            .iter()
            .any(|path| path.as_str() == unbound)
    );
    assert!(
        apply_xml_translations(&translated.tree, None, &dictionaries, &options(Edt))
            .unwrap()
            .changed
            .is_empty()
    );
    let mut common_only = options(Edt);
    common_only.storages = &[Storage::Common];
    let without_context = apply_xml_translations(&tree, None, &dictionaries, &common_only).unwrap();
    let sheet = without_context
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "src/CommonTemplates/Sheet/Template.mxlx")
        .unwrap();
    let content = std::str::from_utf8(sheet.bytes()).unwrap();
    assert!(content.contains("Stale"));
    assert!(content.contains("Target only"));
    assert!(
        !without_context
            .changed
            .iter()
            .any(|path| path.as_str() == unbound)
    );
}

#[test]
fn edt_spreadsheet_adds_language_infos_in_native_order() {
    let config = r#"<Configuration>
  <languages><name>Romanian</name><languageCode>ro</languageCode>
    <synonym><key>ro</key><value>Română</value></synonym>
  </languages>
  <languages><name>Russian</name><languageCode>ru</languageCode>
    <synonym><key>en</key><value>Russian in English</value></synonym>
  </languages>
</Configuration>"#;
    let options = PreviewOptions {
        target_languages: &["ro", "ru"],
        ..options(Edt)
    };
    let path = "src/CommonTemplates/Sheet/Template.mxlx";
    for description in ["<description>English</description>", ""] {
        let cell = CELL.replace("<description>English</description>", description);
        let tree = SourceTree::new(vec![
            entry("src/Configuration/Configuration.mdo", config),
            entry(path, &cell),
            entry(
                ".settings/com.e1c.langtool.v8.dt.prefs",
                "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
            ),
        ])
        .unwrap();
        let translated = apply_xml_translations(&tree, None, &[], &options).unwrap();
        let sheet = translated
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap();
        let applied = std::str::from_utf8(sheet.bytes()).unwrap();
        let infos = applied.split_once("</languageSettings>").unwrap().0;
        let english = infos.find("<id>en</id><code>English</code>").unwrap();
        let russian_info = "<id>ru</id><code>Russian</code>";
        let russian = infos.find(russian_info).unwrap();
        let russian_description = &infos[russian + russian_info.len()..];
        assert!(
            russian_description.starts_with("<description/>")
                || russian_description.starts_with("<description></description>")
        );
        let romanian = infos
            .find("<id>ro</id><code>Romanian</code><description>Română</description>")
            .unwrap();
        assert!(english < russian && russian < romanian, "{infos}");
        assert_eq!(
            infos.contains("<description>English</description>"),
            !description.is_empty()
        );
    }
}

#[test]
fn edt_two_pass_language_order_puts_dictionary_before_source_fallback() {
    let config = r#"<Configuration>
  <languages><name>English</name><languageCode>en</languageCode></languages>
  <languages><name>Romanian</name><languageCode>ro</languageCode></languages>
  <languages><name>Russian</name><languageCode>ru</languageCode></languages>
</Configuration>"#;
    let descriptor = r#"<mdclass:CommonTemplate xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000001">
  <name>Sheet</name>
  <synonym>
    <key>en</key>
    <value>Invoice</value>
  </synonym>
</mdclass:CommonTemplate>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", config),
        entry("src/CommonTemplates/Sheet/Sheet.mdo", descriptor),
        entry(
            ".settings/com.e1c.langtool.v8.dt.prefs",
            "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
        ),
    ])
    .unwrap();

    // 1. Both missing -> filled from EN in language name order (ro before ru),
    // independent of CLI target order.
    for targets in [&["ro", "ru"][..], &["ru", "ro"][..]] {
        let opts = PreviewOptions {
            target_languages: targets,
            ..options(Edt)
        };
        let translated = apply_xml_translations(&tree, None, &[], &opts).unwrap();
        let mdo = std::str::from_utf8(
            translated
                .tree
                .entries()
                .iter()
                .find(|e| e.path().as_str().ends_with("Sheet.mdo"))
                .unwrap()
                .bytes(),
        )
        .unwrap();
        let en = mdo.find("<key>en</key>").unwrap();
        let ro = mdo.find("<key>ro</key>").unwrap();
        let ru = mdo.find("<key>ru</key>").unwrap();
        assert!(en < ro && ro < ru, "both fallback -> en, ro, ru: {mdo}");
    }

    // 2. Dictionary entry for ro only, ru filled from EN -> ro (pass 1) before ru (pass 2).
    let temp = tempfile::tempdir().unwrap();
    let ro_dir = temp.path().join("dict-ro");
    let ro_file = ro_dir.join("src/CommonTemplates/Sheet/Sheet_ro.lstr");
    fs::create_dir_all(ro_file.parent().unwrap()).unwrap();
    fs::write(&ro_file, "Synonym=Factură\n").unwrap();
    let ro_dict = DictionaryProject::read(&ro_dir, "Main").unwrap();

    let ru_dir = temp.path().join("dict-ru");
    let ru_file = ru_dir.join("src/CommonTemplates/Sheet/Sheet_ru.lstr");
    fs::create_dir_all(ru_file.parent().unwrap()).unwrap();
    fs::write(&ru_file, "Synonym=Счет\n").unwrap();
    let ru_dict = DictionaryProject::read(&ru_dir, "Main").unwrap();

    let opts = PreviewOptions {
        target_languages: &["ru", "ro"],
        ..options(Edt)
    };
    let ro_only =
        apply_xml_translations(&tree, None, std::slice::from_ref(&ro_dict), &opts).unwrap();
    let mdo_ro = std::str::from_utf8(
        ro_only
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str().ends_with("Sheet.mdo"))
            .unwrap()
            .bytes(),
    )
    .unwrap();
    assert!(
        mdo_ro.find("<key>ro</key>").unwrap() < mdo_ro.find("<key>ru</key>").unwrap(),
        "ro from dict before ru fallback: {mdo_ro}"
    );

    // 3. Dictionary entry for ru only, ro filled from EN -> ru (pass 1) before ro (pass 2).
    let ru_only =
        apply_xml_translations(&tree, None, std::slice::from_ref(&ru_dict), &opts).unwrap();
    let mdo_ru = std::str::from_utf8(
        ru_only
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str().ends_with("Sheet.mdo"))
            .unwrap()
            .bytes(),
    )
    .unwrap();
    assert!(
        mdo_ru.find("<key>ru</key>").unwrap() < mdo_ru.find("<key>ro</key>").unwrap(),
        "ru from dict before ro fallback: {mdo_ru}"
    );

    // 4. Both in dictionary -> ordered by language name (Romanian < Russian => ro, ru),
    // even when CLI passes ["ru", "ro"].
    let both = apply_xml_translations(&tree, None, &[ro_dict, ru_dict], &opts).unwrap();
    let mdo_both = std::str::from_utf8(
        both.tree
            .entries()
            .iter()
            .find(|e| e.path().as_str().ends_with("Sheet.mdo"))
            .unwrap()
            .bytes(),
    )
    .unwrap();
    assert!(
        mdo_both.find("<key>ro</key>").unwrap() < mdo_both.find("<key>ru</key>").unwrap(),
        "both from dict -> language name order (ro, ru): {mdo_both}"
    );
}

#[test]
fn sparse_mxl_and_dcs_use_the_same_dictionary_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    for format in [Edt, DesignerXml] {
        let options = options(format);
        let original = source(format, CELL);
        let translated = apply_xml_translations(&original, None, &dictionaries, &options).unwrap();
        assert_eq!(translated.changed.len(), 3);
        for (before, after) in original.entries().iter().zip(translated.tree.entries()) {
            assert_eq!(before.path(), after.path());
            let path = after.path().as_str();
            let bytes = std::str::from_utf8(after.bytes()).unwrap();
            if path.contains("/Sheet/") {
                assert!(bytes.contains("<id>ro</id><code>Romanian</code>"));
                assert!(bytes.contains("<defaultLanguage>en</defaultLanguage>"));
                assert!(bytes.contains("<f>2</f><parameter>SameName</parameter>"));
            } else if path.contains("/Schema/") {
                assert!(bytes.contains("<![CDATA[SELECT Name FROM Catalog.Items]]>"));
                assert!(bytes.contains("<expression>Sum(Amount)</expression>"));
                assert!(bytes.contains("<dataPath>NameAlias</dataPath><field>Name</field>"));
                assert!(bytes.contains("<v8:lang>ru</v8:lang><v8:content>Подпись"));
            } else if path.ends_with("Schema.xml") || path.ends_with("Report.mdo") {
                assert!(bytes.contains("Schemă"));
            } else {
                assert_eq!(after, before);
            }
        }
        let report = preview(&translated.tree, &dictionaries, &options).unwrap();
        let values = report
            .entries
            .iter()
            .filter(|entry| entry.status == PreviewStatus::Unchanged)
            .map(|entry| {
                (
                    entry.location.key.as_deref().unwrap(),
                    entry.previous.as_deref().unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            values,
            BTreeMap::from([
                ("DataSet.Rows.Field.Name.Title.Content", "Nume"),
                ("Parameter.Caption.Title.Content", "Legendă"),
                ("Row.4.Cell.3.Content", "Text fix"),
                ("Template.Schema.Synonym", "Schemă"),
                ("Variant.Main.Presentation.Content", "Principal"),
            ])
        );
        assert!(
            report
                .entries
                .iter()
                .any(|entry| entry.status == PreviewStatus::Unsupported
                    && entry.location.source_path.ends_with("Template.html"))
        );
        let repeated =
            apply_xml_translations(&translated.tree, None, &dictionaries, &options).unwrap();
        assert!(repeated.changed.is_empty());
        assert_eq!(repeated.tree, translated.tree);
    }
}

#[test]
fn nested_template_scope_includes_its_descriptor_and_body_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    for format in [Edt, DesignerXml] {
        let mut options = options(format);
        options.scopes = &["Reports/Report/Templates/Schema"];
        let original = source(format, CELL);
        let translated = apply_xml_translations(&original, None, &dictionaries, &options).unwrap();
        let values = translated
            .inventory
            .entries
            .iter()
            .map(|entry| {
                assert_eq!(entry.status, PreviewStatus::Translated);
                (
                    entry.location.key.as_deref().unwrap(),
                    entry.value.as_deref().unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            values,
            BTreeMap::from([
                ("DataSet.Rows.Field.Name.Title.Content", "Nume"),
                ("Parameter.Caption.Title.Content", "Legendă"),
                ("Template.Schema.Synonym", "Schemă"),
                ("Variant.Main.Presentation.Content", "Principal"),
            ])
        );
        let paths = translated
            .changed
            .iter()
            .map(SourcePath::as_str)
            .collect::<Vec<_>>();
        assert_eq!(
            paths,
            match format {
                Edt => [
                    "src/Reports/Report/Report.mdo",
                    "src/Reports/Report/Templates/Schema/Template.dcs",
                ],
                DesignerXml => [
                    "Reports/Report/Templates/Schema.xml",
                    "Reports/Report/Templates/Schema/Ext/Template.xml",
                ],
            },
        );
    }
}

#[test]
fn repeated_spreadsheet_rows_are_reported_without_partial_edits() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    let repeated = CELL.replace("<index>4</index>", "<index>4</index><indexTo>6</indexTo>");
    let tree = source(Edt, &repeated);
    let result = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    assert_eq!(result.changed.len(), 2);
    assert!(result.inventory.entries.iter().any(|entry| {
        entry.status == PreviewStatus::Unsupported
            && entry.location.source_path.ends_with("Template.mxlx")
    }));
    assert_eq!(
        result
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str().ends_with("Template.mxlx"))
            .unwrap()
            .bytes(),
        repeated.as_bytes()
    );
}

#[test]
fn edt_spreadsheet_localizes_cell_notes_and_text_drawings() {
    let sheet = CELL
        .replace(
            "</tl></c></c>",
            "</tl><note><drawingType>Comment</drawingType><text><v8:item><v8:lang>en</v8:lang><v8:content>Cell tip</v8:content></v8:item></text></note></c></c>",
        )
        .replace(
            "</document>",
            r#"<drawing><drawingType>Picture</drawingType><id>33</id></drawing>
<drawing><drawingType>Text</drawingType><id>42</id>
 <text><v8:item><v8:lang>en</v8:lang><v8:content>Heading</v8:content></v8:item></text>
</drawing></document>"#,
        );
    let tree = SourceTree::new(
        source(Edt, &sheet)
            .entries()
            .iter()
            .cloned()
            .chain([entry(
                ".settings/com.e1c.langtool.v8.dt.prefs",
                "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
            )])
            .collect(),
    )
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &BTreeMap::from([(
            "src/CommonTemplates/Sheet/Template_ro.lstr".to_owned(),
            b"Drawings.1.Content=Titlu\n".to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    for (key, value) in [
        ("Row.4.Cell.3.NoteDrawing.Content", "Cell tip"),
        ("Drawings.1.Content", "Titlu"),
    ] {
        assert!(result.inventory.entries.iter().any(|field| {
            field.location.key.as_deref() == Some(key)
                && field.value.as_deref() == Some(value)
                && field.status == PreviewStatus::Translated
        }));
    }
    let output = result
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str().ends_with("Sheet/Template.mxlx"))
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    assert!(output.contains("<v8:lang>ro</v8:lang><v8:content>Cell tip</v8:content>"));
    assert!(output.contains("<v8:lang>ro</v8:lang><v8:content>Titlu</v8:content>"));
    assert!(output.contains("<drawingType>Text</drawingType><id>42</id>"));
}

#[test]
fn union_member_titles_use_named_dataset_paths() {
    let union = r#"<dataSet xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="DataSetUnion">
    <name>Root</name>
    <field><field>Value</field><title><v8:item><v8:lang>en</v8:lang><v8:content>Main value</v8:content></v8:item></title></field>
    <item xsi:type="DataSetObject"><name>Objects</name>
      <field><field>Value</field><title><v8:item><v8:lang>en</v8:lang><v8:content>Object value</v8:content></v8:item></title></field>
    </item>
    <item xsi:type="DataSetUnion"><name>Nested</name>
      <item xsi:type="DataSetQuery"><name>Query</name>
        <field><field>Value</field><title><v8:item><v8:lang>en</v8:lang><v8:content>Query value</v8:content></v8:item></title></field>
      </item>
    </item>
</dataSet>"#;
    let schema = COMPOSITION.replace(
        "</DataCompositionSchema>",
        &format!("{union}</DataCompositionSchema>"),
    );
    let expected = [
        (
            "DataSet.Root.Field.Value.Title.Content",
            "Valoare principala",
        ),
        (
            "DataSet.Root.Objects.Field.Value.Title.Content",
            "Valoare obiect",
        ),
        (
            "DataSet.Root.Nested.Query.Field.Value.Title.Content",
            "Valoare interogare",
        ),
    ];
    let context = expected
        .iter()
        .map(|(key, value)| format!("{key}={value}\n"))
        .collect::<String>();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &BTreeMap::from([(
            "src/Reports/Report/Templates/Schema/Template_ro.lstr".to_owned(),
            context.into_bytes(),
        )]),
        "Main",
    )
    .unwrap();
    for (format, path) in [
        (Edt, "src/Reports/Report/Templates/Schema/Template.dcs"),
        (
            DesignerXml,
            "Reports/Report/Templates/Schema/Ext/Template.xml",
        ),
    ] {
        let tree = source_with_templates(format, CELL, &schema);
        let applied = apply_xml_translations(
            &tree,
            None,
            std::slice::from_ref(&dictionary),
            &options(format),
        )
        .unwrap();
        let output = applied
            .tree
            .entries()
            .iter()
            .find(|file| file.path().as_str() == path)
            .unwrap();
        let output = std::str::from_utf8(output.bytes()).unwrap();
        for (key, value) in expected {
            assert!(applied.inventory.entries.iter().any(|field| {
                field.location.key.as_deref() == Some(key)
                    && field.status == PreviewStatus::Translated
                    && field.value.as_deref() == Some(value)
            }));
            assert!(output.contains(&format!(
                "<v8:lang>ro</v8:lang><v8:content>{value}</v8:content>"
            )));
        }
    }
}

#[test]
fn unrecognized_union_titles_are_reported_without_partially_editing_the_schema() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path())];
    let schema = |title: &str| {
        let union = format!(
            r#"<dataSet xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="DataSetUnion">
                <name>UnionRows</name><item xsi:type="DataSetUnion"><name>NestedUnion</name>
                    <item xsi:type="UnknownDataSet"><name>Member</name>
                        <field xsi:type="DataSetFieldField"><dataPath>MemberLabel</dataPath>
                            <field>MemberName</field>{title}
                        </field><query>SELECT 1 AS MemberName</query>
                    </item>
                </item>
            </dataSet>"#
        );
        COMPOSITION.replace(
            "</DataCompositionSchema>",
            &format!("{union}</DataCompositionSchema>"),
        )
    };

    for format in [Edt, DesignerXml] {
        let mut opts = options(format);
        opts.scopes = &["Reports/Report/Templates/Schema/Template"];
        let with_title = schema(
            "<title><v8:item><v8:lang>en</v8:lang><v8:content>Member label</v8:content></v8:item></title>",
        );
        let tree = source_with_templates(format, CELL, &with_title);
        let report = preview(&tree, &dictionaries, &opts).unwrap();
        assert_eq!(report.entries.len(), 1, "{format:?}: {report:?}");
        let entry = &report.entries[0];
        assert_eq!(entry.status, PreviewStatus::Unsupported);
        assert!(entry.detail.as_deref().unwrap().contains("union member"));

        let result = apply_xml_translations(&tree, None, &dictionaries, &opts).unwrap();
        assert!(result.changed.is_empty());
        assert_eq!(result.tree, tree);

        let without_title = source_with_templates(format, CELL, &schema(""));
        let result = apply_xml_translations(&without_title, None, &dictionaries, &opts).unwrap();
        assert_eq!(result.changed.len(), 1);
        assert_eq!(
            result
                .inventory
                .entries
                .iter()
                .filter(|entry| entry.status == PreviewStatus::Translated)
                .count(),
            3
        );
    }
}

#[test]
fn edt_spreadsheet_registers_languages_without_localized_cells() {
    let sheet = CELL.replace(
        "<tl><v8:item><v8:lang>en</v8:lang><v8:content>Static</v8:content></v8:item></tl>",
        "<parameter>Amount</parameter>",
    );
    let tree = source(Edt, &sheet);
    let mut opts = options(Edt);
    opts.fill_empty_from_source = true;
    opts.scopes = &["CommonTemplates/Sheet"];
    let result = apply_xml_translations(&tree, None, &[], &opts).unwrap();
    let file = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str().ends_with("Sheet/Template.mxlx"))
        .unwrap();
    let xml = std::str::from_utf8(file.bytes()).unwrap();
    assert!(xml.contains("<languageInfo><id>ro</id><code>Romanian</code>"));
    assert!(xml.contains("<parameter>Amount</parameter>"));
    assert!(!xml.contains("<v8:lang>"));
    assert_eq!(result.changed, [file.path().clone()]);
    let again = apply_xml_translations(&result.tree, None, &[], &opts).unwrap();
    assert!(again.changed.is_empty());
    opts.scopes = &["CommonTemplates/Other"];
    let excluded = apply_xml_translations(&tree, None, &[], &opts).unwrap();
    assert!(excluded.changed.is_empty());
}
