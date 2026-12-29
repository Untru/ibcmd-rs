use ibcmd_edt::TranslationSourceFormat::{self, DesignerXml, Edt};
use ibcmd_translation::{
    DictionaryProject, Domain, KeyCase, PreviewOptions, PreviewStatus, Storage,
    apply_xml_translations, preview,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use std::{fs, path::Path};

const CONFIG_NATIVE: &str = r#"<MetaDataObject><Configuration uuid="afb733a6-eae8-418b-b73c-fb9eb581e093"><Properties><DefaultLanguage>Language.English</DefaultLanguage></Properties><ChildObjects><Language>English</Language><Language>Romanian</Language></ChildObjects></Configuration></MetaDataObject>"#;
const CONFIG_EDT: &str = r#"<Configuration><defaultLanguage>Language.English</defaultLanguage><languages><name>English</name><languageCode>en</languageCode></languages><languages><name>Romanian</name><languageCode>ro</languageCode></languages></Configuration>"#;
const MODULE_NATIVE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns:v8=\"http://v8.1c.ru/8.1/data/core\"><CommonModule uuid=\"70254fa6-f489-4be2-b536-5635fbfc7c50\"><Properties>\r\n\
  <Name>Orders</Name><Server>true</Server><!-- preserve -->\r\n\
  <Synonym>\r\n\
    <v8:item><v8:lang>en</v8:lang><v8:content>Order &#38; delivery</v8:content></v8:item>\r\n\
    <v8:item><v8:lang>ru</v8:lang><v8:content>Заказ</v8:content></v8:item>\r\n\
    <v8:item><v8:lang>ro</v8:lang><v8:content/></v8:item>\r\n\
  </Synonym>\r\n\
</Properties></CommonModule></MetaDataObject>\r\n";
const MODULE_EDT: &str = r#"<CommonModule uuid="70254fa6-f489-4be2-b536-5635fbfc7c50"><name>Orders</name><server>true</server><synonym><key>en</key><value>Order &#38; delivery</value></synonym><synonym><key>ru</key><value>Заказ</value></synonym><synonym><key>ro</key><value/></synonym></CommonModule>"#;
const FORM_NATIVE: &str = r#"<Form xmlns:v8="http://v8.1c.ru/8.1/data/core"><AutoTitle>true</AutoTitle><Title/><ChildItems><InputField name="Memo" id="17"><Title><v8:item><v8:lang>en</v8:lang><v8:content>Open</v8:content></v8:item></Title><ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Hint</v8:content></v8:item></ToolTip></InputField><InputField name="Automatic" id="19"><DataPath>Document.Automatic</DataPath></InputField></ChildItems><Commands><Command name="Show" id="21"><Title><v8:item><v8:lang>en</v8:lang><v8:content>Open</v8:content></v8:item></Title><Action>Show</Action></Command></Commands></Form>"#;
const FORM_EDT: &str = r#"<Form><autoTitle>true</autoTitle><items><name>Memo</name><id>17</id><title><key>en</key><value>Open</value></title><toolTip><key>en</key><value>Hint</value></toolTip></items><items><name>Automatic</name><id>19</id><dataPath>Document.Automatic</dataPath></items><commands><name>Show</name><id>21</id><title><key>en</key><value>Open</value></title><action>Show</action></commands></Form>"#;

fn entry(path: &str, text: &str) -> SourceEntry {
    SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
}

fn source(format: TranslationSourceFormat, romanian: bool) -> SourceTree {
    match format {
        DesignerXml => {
            let config = if romanian {
                CONFIG_NATIVE.to_owned()
            } else {
                CONFIG_NATIVE.replace("<Language>Romanian</Language>", "")
            };
            SourceTree::new(vec![
                entry("Configuration.xml", &config),
                entry("Languages/English.xml", r#"<MetaDataObject><Language uuid="d0594aa5-25ee-4ce5-bf8e-5c050a284e1d"><Properties><Name>English</Name><LanguageCode>en</LanguageCode></Properties></Language></MetaDataObject>"#),
                // The existence of a descriptor alone cannot register an orphan.
                entry("Languages/Romanian.xml", r#"<MetaDataObject><Language uuid="db9c2c0d-ce81-407b-93e4-4465d144e9fd"><Properties><Name>Romanian</Name><LanguageCode>ro</LanguageCode></Properties></Language></MetaDataObject>"#),
                entry("CommonForms/Details/Ext/Form.xml", FORM_NATIVE),
                entry("Catalogs/Orders/Forms/Details.xml", r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Form><Properties><Name>Details</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Details</v8:content></v8:item></Synonym></Properties></Form></MetaDataObject>"#),
                entry("CommonModules/Orders.xml", MODULE_NATIVE),
                entry("CommonModules/Orders/Ext/Module.bsl", "// unchanged\r\n"),
            ])
        }
        Edt => {
            let config = if romanian {
                CONFIG_EDT.to_owned()
            } else {
                CONFIG_EDT.replace("<languages><name>Romanian</name><languageCode>ro</languageCode></languages>", "")
            };
            SourceTree::new(vec![
                entry("src/Configuration/Configuration.mdo", &config),
                entry("src/CommonForms/Details/Form.form", FORM_EDT),
                entry("src/Catalogs/Orders/Orders.mdo", "<Catalog><name>Orders</name><forms><name>Details</name><synonym><key>en</key><value>Details</value></synonym></forms></Catalog>"),
                entry("src/CommonModules/Orders/Orders.mdo", MODULE_EDT),
                entry("src/CommonModules/Orders/Module.bsl", "// unchanged\r\n"),
            ])
        }
    }
    .unwrap()
}

fn dictionary(root: &Path, name: &str, synonym: &str) -> DictionaryProject {
    let root = root.join(name);
    for (path, value) in [
        ("src/Catalogs/Orders/Orders_ro.lstr", "Form.Details.Synonym=Detalii\n".to_owned()),
        ("src/CommonModules/Orders/Orders_ro.lstr", format!("Synonym={synonym}\n")),
        ("src/CommonForms/Details/Form_ro.lstr", "Item.Memo.Title=Câmp\nItem.Memo.ToolTip=Indiciu\nCommand.Show.Title=Deschide\nItem.Automatic.Title=Do not materialize\n".to_owned()),
    ] {
        let target = root.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, value).unwrap();
    }
    DictionaryProject::read(&root, "Main").unwrap()
}

fn options(format: TranslationSourceFormat) -> PreviewOptions<'static> {
    PreviewOptions {
        format,
        owners: &["Main"],
        domain: Domain::Interface,
        source_language: "EN",
        target_languages: &["RO"],
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
        placeholder_policy: Default::default(),
        scopes: &[],
        fill_empty_from_source: false,
    }
}

#[test]
fn edt_metadata_flowchart_uses_item_names_and_numeric_ids() {
    let path = "src/BusinessProcesses/Approval/Flowchart.scheme";
    let scheme = r#"<GraphicalSchema xmlns="http://v8.1c.ru/8.3/xcf/scheme" xmlns:v8="http://v8.1c.ru/8.1/data/core">
  <Items>
    <Activity id="3"><Properties><Name>Check</Name>
      <Title><v8:item><v8:lang>en</v8:lang><v8:content>Check</v8:content></v8:item></Title>
    </Properties></Activity>
    <ConnectionLine id="4"><Properties>
      <ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Yes</v8:content></v8:item></ToolTip>
    </Properties></ConnectionLine>
  </Items>
</GraphicalSchema>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, &scheme.replace('\n', "\r\n")),
    ])
    .unwrap();
    let dict = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/BusinessProcesses/Approval/Flowchart_ro.lstr".to_owned(),
            b"Item.Check.Title=Verificare\nItem.4.ToolTip=Da\\nNu\n".to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dict], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|e| e.path().as_str() == path)
        .unwrap();
    let xml = std::str::from_utf8(output.bytes()).unwrap();
    assert!(xml.contains("<v8:lang>ro</v8:lang><v8:content>Verificare</v8:content>"));
    assert!(xml.contains("<v8:lang>ro</v8:lang><v8:content>Da\r\nNu</v8:content>"));
}

#[test]
fn edt_metadata_language_synonyms_can_come_only_from_the_dictionary() {
    let path = "src/Configuration/Configuration.mdo";
    let tree = SourceTree::new(vec![
        entry(
            path,
            &CONFIG_EDT.replace(
                "<name>English</name>",
                "<name>English</name><objectBelonging>Adopted</objectBelonging>",
            ),
        ),
        entry(
            ".settings/com.e1c.langtool.v8.dt.prefs",
            "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
        ),
    ])
    .unwrap();
    let dict = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/Configuration/Configuration_ro.lstr".to_owned(),
            b"Language.Romanian.Synonym=Romana\nLanguage.English.Synonym=Engleza\n".to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dict], &options(Edt)).unwrap();
    let config = result
        .tree
        .entries()
        .iter()
        .find(|e| e.path().as_str() == path)
        .unwrap();
    let xml = std::str::from_utf8(config.bytes()).unwrap();
    assert!(xml.contains("<synonym><key>ro</key><value>Romana</value></synonym>"));
    assert_eq!(xml.matches("<synonym>").count(), 1);
}

#[test]
fn edt_metadata_translates_presentations_standard_attributes_and_operation_parameters() {
    let catalog = r#"<Catalog><name>Orders</name>
  <objectPresentation><key>en</key><value>Order</value></objectPresentation>
  <standardAttributes><name>Parent</name>
    <toolTip><key>en</key><value>Folder</value></toolTip>
  </standardAttributes>
  <attributes><name>Paid</name>
    <format><key>en</key><value>BF=No; BT=Yes</value></format>
    <editFormat><key>en</key><value>BF=Off; BT=On</value></editFormat>
  </attributes>
</Catalog>"#;
    let service = r#"<WebService><name>Exchange</name>
  <operations><name>Send</name>
    <parameters><name>Data</name><synonym><key>en</key><value>Data</value></synonym></parameters>
  </operations>
</WebService>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry("src/Catalogs/Orders/Orders.mdo", catalog),
        entry("src/WebServices/Exchange/Exchange.mdo", service),
    ])
    .unwrap();
    let dict = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([
            (
                "src/Catalogs/Orders/Orders_ro.lstr".to_owned(),
                concat!(
                    "ObjectPresentation=Comanda\n",
                    "StandardAttribute.Parent.ToolTip=Dosar\n",
                    "Attribute.Paid.Format=BF=Nu; BT=Da\n",
                    "Attribute.Paid.EditFormat=BF=Inactiv; BT=Activ\n",
                )
                .as_bytes()
                .to_vec(),
            ),
            (
                "src/WebServices/Exchange/Exchange_ro.lstr".to_owned(),
                b"Operation.Send.Parameter.Data.Synonym=Date\n".to_vec(),
            ),
        ]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dict], &options(Edt)).unwrap();
    assert_eq!(result.changed.len(), 2);
    for (tag, value) in [
        ("objectPresentation", "Comanda"),
        ("toolTip", "Dosar"),
        ("format", "BF=Nu; BT=Da"),
        ("editFormat", "BF=Inactiv; BT=Activ"),
        ("synonym", "Date"),
    ] {
        let expected = format!("<{tag}><key>ro</key><value>{value}</value></{tag}>");
        assert!(
            result.tree.entries().iter().any(|file| {
                std::str::from_utf8(file.bytes())
                    .unwrap()
                    .contains(&expected)
            }),
            "{expected}"
        );
    }
}

#[test]
fn edt_form_translates_choice_presentations_edit_format_and_attribute_columns() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance">
  <items x:type="f:FormField">
    <name>Period</name>
    <extInfo x:type="f:InputFieldExtInfo">
      <choiceList><value>0</value></choiceList>
      <choiceList><presentation><key>en</key><value>Any</value></presentation><value>1</value></choiceList>
      <editFormat><key>en</key><value>DE=01/01/0001</value></editFormat>
    </extInfo>
  </items>
  <attributes><name>Rows</name>
    <columns><name>Note</name><title><key>en</key><value>Note</value></title></columns>
    <additionalColumns><tablePath x:type="f:DataPath"><segments>Rows.Products</segments></tablePath>
      <columns><name>Note</name><title><key>en</key><value>Product note</value></title></columns>
    </additionalColumns>
    <additionalColumns><tablePath x:type="f:DataPath"><segments>Rows.Services</segments></tablePath>
      <columns><name>Note</name><title><key>en</key><value>Service note</value></title></columns>
    </additionalColumns>
  </attributes>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dict = DictionaryProject::read_snapshot(Path::new("dictionary"), &std::collections::BTreeMap::from([(
        "src/CommonForms/Details/Form_ro.lstr".to_owned(),
        b"Item.Period.ChoiceList.1.Presentation=Oricare\nItem.Period.EditFormat=DE=00/00/0000\nAttribute.Rows.Note.Title=Nota\nAttribute.Rows.Products.Note.Title=Nota produs\nAttribute.Rows.Services.Note.Title=Nota serviciu\n".to_vec(),
    )]), "Main").unwrap();
    let result = apply_xml_translations(&tree, None, &[dict], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    assert!(output.contains("<choiceList><value>0</value></choiceList>"));
    for (pair, value) in [
        ("presentation", "Oricare"),
        ("editFormat", "DE=00/00/0000"),
        ("title", "Nota"),
        ("title", "Nota produs"),
        ("title", "Nota serviciu"),
    ] {
        assert!(
            output.contains(&format!(
                "<{pair}><key>ro</key><value>{value}</value></{pair}>"
            )),
            "{output}"
        );
    }
    assert_eq!(result.changed.len(), 1);
}

#[test]
fn edt_form_display_format_uses_its_own_dictionary_key() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance" xmlns:foreign="urn:foreign">
  <items x:type="f:FormField">
    <name>Amount</name>
    <extInfo x:type="f:InputFieldExtInfo">
      <format><key>en</key><value>NFD=2; NZ=0.00</value></format>
      <editFormat><key>en</key><value>NFD=2</value></editFormat>
      <foreign:format><key>en</key><value>Foreign</value></foreign:format>
    </extInfo>
  </items>
  <items x:type="f:FormField">
    <name>Empty</name>
    <extInfo x:type="f:InputFieldExtInfo"/>
  </items>
  <items x:type="f:FormTable">
    <name>Rows</name>
    <extInfo><format><key>en</key><value>Table</value></format></extInfo>
  </items>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            b"Item.Amount.Format=NFD=2; NZ=0,00\nItem.Amount.EditFormat=NFD=3\nItem.Empty.Format=Missing\nItem.Rows.Format=Unsupported\n".to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    assert!(output.contains("<format><key>ro</key><value>NFD=2; NZ=0,00</value></format>"));
    assert!(output.contains("<editFormat><key>ro</key><value>NFD=3</value></editFormat>"));
    assert!(
        output.contains("<foreign:format><key>en</key><value>Foreign</value></foreign:format>")
    );
    assert!(output.contains("<format><key>en</key><value>Table</value></format>"));
    assert!(!output.contains("<value>Missing</value>"));
    assert!(!output.contains("<value>Unsupported</value>"));
    assert_eq!(result.changed.len(), 1);
}

#[test]
fn edt_form_uses_typed_field_and_extended_tooltip_dictionary_keys() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance" xmlns:foreign="urn:foreign">
  <items x:type="f:FormField">
    <name>OrderCode</name>
    <footerText><key>en</key><value>Total</value></footerText>
    <warningOnEdit><key>en</key><value>Confirm edits</value></warningOnEdit>
    <extendedTooltip>
      <name>OrderCodeTooltip</name>
      <title><key>en</key><value>Order help</value></title>
      <foreign:title><key>en</key><value>Foreign title</value></foreign:title>
    </extendedTooltip>
    <extInfo x:type="f:InputFieldExtInfo">
      <inputHint><key>en</key><value>Enter a code</value></inputHint>
    </extInfo>
  </items>
  <items x:type="f:FormField">
    <name>OrderLabel</name>
    <extInfo x:type="f:LabelFieldExtInfo"><inputHint><key>en</key><value>Label hint</value></inputHint></extInfo>
  </items>
  <items x:type="f:Table">
    <name>Rows</name>
    <warningOnEdit><key>en</key><value>Table warning</value></warningOnEdit>
    <searchControlAddition>
      <name>RowsSearch</name><type>SearchControlAddition</type>
      <title><key>en</key><value>Search</value></title>
    </searchControlAddition>
    <autoCommandBar>
      <items x:type="f:Button">
        <name>FillRows</name>
        <extendedTooltip>
          <name>FillRowsHelp</name>
          <title><key>en</key><value>Fill the rows</value></title>
        </extendedTooltip>
      </items>
    </autoCommandBar>
  </items>
  <items x:type="f:FormGroup">
    <name>OtherGroup</name>
    <searchControlAddition>
      <name>OtherSearch</name><type>SearchControlAddition</type>
      <title><key>en</key><value>Other search</value></title>
    </searchControlAddition>
  </items>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            concat!(
                "Item.OrderCode.FooterText=Total general\n",
                "Item.OrderCode.WarningOnEdit=Confirmați modificările\n",
                "Item.OrderCode.InputHint=Introduceți un cod\n",
                "Item.OrderCodeTooltip.Title=Ajutor pentru comandă\n",
                "Item.OrderCode.Title=Wrong tooltip address\n",
                "Item.OrderLabel.InputHint=Unsupported hint\n",
                "Item.Rows.WarningOnEdit=Unsupported warning\n",
                "Item.RowsSearch.Title=Căutare\n",
                "Item.FillRowsHelp.Title=Completează rândurile\n",
                "Item.OtherSearch.Title=Unsupported addition\n",
            )
            .as_bytes()
            .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    for (tag, expected) in [
        ("footerText", "Total general"),
        ("warningOnEdit", "Confirmați modificările"),
        ("inputHint", "Introduceți un cod"),
        ("title", "Ajutor pentru comandă"),
        ("title", "Căutare"),
        ("title", "Completează rândurile"),
    ] {
        assert!(output.contains(&format!(
            "<{tag}><key>ro</key><value>{expected}</value></{tag}>"
        )));
    }
    for unchanged in [
        "<foreign:title><key>en</key><value>Foreign title</value></foreign:title>",
        "<inputHint><key>en</key><value>Label hint</value></inputHint>",
        "<warningOnEdit><key>en</key><value>Table warning</value></warningOnEdit>",
        "<title><key>en</key><value>Other search</value></title>",
    ] {
        assert!(output.contains(unchanged));
    }
    assert!(!output.contains("Wrong tooltip address"));
    assert!(!output.contains("Unsupported"));
    assert_eq!(result.changed.len(), 1);
}

#[test]
fn edt_empty_picture_captions_use_the_typed_form_dictionary_key() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance">
  <items x:type="f:FormField">
    <name>Logo</name>
    <extInfo x:type="f:ImageFieldExtInfo"><nonselectedPictureText><key>en</key><value>Add logo</value></nonselectedPictureText></extInfo>
  </items>
  <items x:type="f:FormField">
    <name>Other</name>
    <extInfo x:type="f:InputFieldExtInfo"><nonselectedPictureText><key>en</key><value>Keep this</value></nonselectedPictureText></extInfo>
  </items>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            "Item.Logo.NonselectedPictureText=Adaugă logo\nItem.Other.NonselectedPictureText=Unsupported field\n"
                .as_bytes()
                .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    assert!(output.contains(
        "<nonselectedPictureText><key>ro</key><value>Adaugă logo</value></nonselectedPictureText>"
    ));
    assert!(output.contains(
        "<nonselectedPictureText><key>en</key><value>Keep this</value></nonselectedPictureText>"
    ));
    assert!(!output.contains("Unsupported field"));
}

#[test]
fn edt_group_captions_and_tooltip_holders_use_form_dictionary_keys() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance">
  <items x:type="f:FormGroup">
    <name>Filters</name>
    <extInfo x:type="f:UsualGroupExtInfo">
      <collapsedRepresentationTitle><key>en</key><value>Date filter</value></collapsedRepresentationTitle>
      <format><key>en</key><value>DF=HH:mm</value></format>
    </extInfo>
    <extendedTooltip><name>FilterHelp</name><title><key>en</key><value>Filter help</value></title></extendedTooltip>
    <items x:type="f:Button">
      <name>Show</name>
      <extendedTooltip><name>ShowHelp</name><title><key>en</key><value>Show help</value></title></extendedTooltip>
    </items>
  </items>
  <items x:type="f:FormGroup">
    <name>Other</name>
    <extInfo x:type="f:ButtonGroupExtInfo"><format><key>en</key><value>Keep this</value></format></extInfo>
  </items>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            concat!(
                "Item.Filters.CollapsedRepresentationTitle=Filtru de dată\n",
                "Item.Filters.Format=ДФ=ЧЧ:мм\n",
                "Item.FilterHelp.Title=Ajutor pentru filtru\n",
                "Item.ShowHelp.Title=Ajutor pentru afișare\n",
                "Item.Other.Format=Unsupported format\n",
            )
            .as_bytes()
            .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    for (tag, expected) in [
        ("collapsedRepresentationTitle", "Filtru de dată"),
        ("format", "DF=HH:mm"),
        ("title", "Ajutor pentru filtru"),
        ("title", "Ajutor pentru afișare"),
    ] {
        assert!(output.contains(&format!(
            "<{tag}><key>ro</key><value>{expected}</value></{tag}>"
        )));
    }
    assert!(!output.contains("Unsupported format"));
}

const ORDERS_LIST_FORM: &str = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance"
        xmlns:dcs="http://g5.1c.ru/v8/dt/data-composition-system/schema" xmlns:foreign="urn:foreign">
  <attributes>
    <name>Orders</name>
    <extInfo x:type="f:DynamicListExtInfo">
      <fields x:type="dcs:DataCompositionSchemaDataSetField">
        <dataPath>NumberShown</dataPath><field>OrderNumber</field>
        <title><localValue><content><key>en</key><value>Number</value></content></localValue></title>
      </fields>
      <fields x:type="dcs:DataCompositionSchemaDataSetField">
        <dataPath>NumberShown</dataPath><field>OrderNumber</field>
        <title><localValue><content><key>en</key><value>Number</value></content></localValue></title>
      </fields>
      <fields x:type="foreign:DataCompositionSchemaDataSetField">
        <field>ExternalNumber</field>
        <title><localValue><content><key>en</key><value>External</value></content></localValue></title>
      </fields>
      <fields x:type="dcs:DataCompositionSchemaDataSetField">
        <field>AbsentTitle</field>
      </fields>
      <parameters><name>NoTitle</name></parameters>
      <parameters><name>End</name>
        <title><localValue><content><key>en</key><value>End date</value></content></localValue></title>
      </parameters>
      <parameters x:type="foreign:DataCompositionSchemaParameter"><name>External</name>
        <title><localValue><content><key>en</key><value>External parameter</value></content></localValue></title>
      </parameters>
    </extInfo>
  </attributes>
</f:Form>"#;

#[test]
fn edt_dynamic_list_rejects_conflicting_titles_for_one_field() {
    let form = ORDERS_LIST_FORM.replacen("<value>Number</value>", "<value>Other</value>", 1);
    let tree = SourceTree::new(vec![entry("src/CommonForms/Details/Form.form", &form)]).unwrap();
    let report = preview(&tree, &[], &options(Edt)).unwrap();
    let entry = &report.entries[0];
    assert_eq!(entry.status, PreviewStatus::ReadError);
    assert_eq!(
        entry.detail.as_deref(),
        Some(
            "multiple localized form members for Attribute.Orders.Field.OrderNumber.Title.LocalValue.Content"
        )
    );
}

#[test]
fn edt_dynamic_list_field_title_uses_the_schema_field_name() {
    let path = "src/CommonForms/Details/Form.form";
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, ORDERS_LIST_FORM),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            concat!(
                "Attribute.Orders.Field.OrderNumber.Title.LocalValue.Content=Număr\n",
                "Attribute.Orders.Field.NumberShown.Title.LocalValue.Content=Wrong path\n",
                "Attribute.Orders.Field.ExternalNumber.Title.LocalValue.Content=Foreign type\n",
                "Attribute.Orders.Field.AbsentTitle.Title.LocalValue.Content=Unexpected caption\n",
                "Attribute.Orders.Parameters.0.Title.LocalValue.Content=Unexpected first parameter\n",
                "Attribute.Orders.Parameters.1.Title.LocalValue.Content=Data finală\n",
                "Attribute.Orders.Parameters.2.Title.LocalValue.Content=Foreign parameter\n",
                "Attribute.Orders.Parameters.End.Title.LocalValue.Content=Wrong parameter key\n",
            )
            .as_bytes()
            .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    assert_eq!(
        output
            .matches("<content><key>ro</key><value>Număr</value></content>")
            .count(),
        2
    );
    assert!(output.contains("<content><key>ro</key><value>Data finală</value></content>"));
    assert_eq!(
        output
            .matches("<dataPath>NumberShown</dataPath><field>OrderNumber</field>")
            .count(),
        2
    );
    assert!(output.contains("<content><key>en</key><value>External</value></content>"));
    assert!(output.contains("<content><key>en</key><value>External parameter</value></content>"));
    for unexpected in [
        "Wrong path",
        "Foreign type",
        "Unexpected caption",
        "Unexpected first parameter",
        "Foreign parameter",
        "Wrong parameter key",
    ] {
        assert!(!output.contains(unexpected));
    }
    assert_eq!(result.changed.len(), 1);
}

#[test]
fn edt_conditional_appearance_translates_only_typed_localized_values() {
    let path = "src/CommonForms/Details/ConditionalAppearance.dcssca";
    let other_path = "src/CommonForms/Details/OtherAppearance.dcssca";
    let appearance = r#"
<ConditionalAppearance xmlns="http://v8.1c.ru/8.1/data-composition-system/settings"
    xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
    xmlns:v="http://v8.1c.ru/8.1/data/core" xmlns:x="http://www.w3.org/2001/XMLSchema-instance"
    xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:foreign="urn:foreign">
  <item><appearance>
    <c:item x:type="SettingsParameterValue"><c:parameter>Visible</c:parameter><c:value x:type="xs:boolean">false</c:value></c:item>
    <c:item x:type="SettingsParameterValue"><c:parameter>Format</c:parameter>
      <c:value x:type="v:LocalStringType"><v:item><v:lang>en</v:lang><v:content>DF=qq.yyyy</v:content></v:item></c:value>
    </c:item>
    <c:item x:type="foreign:SettingsParameterValue"><c:parameter>Format</c:parameter>
      <c:value x:type="v:LocalStringType"><v:item><v:lang>en</v:lang><v:content>Foreign</v:content></v:item></c:value>
    </c:item>
  </appearance></item>
  <item><presentation x:type="v:LocalStringType"><v:item><v:lang>en</v:lang><v:content>Ready</v:content></v:item></presentation></item>
</ConditionalAppearance>"#;
    let config = CONFIG_EDT.replace(
        "</Configuration>",
        "<languages><name>Russian</name><languageCode>ru</languageCode></languages></Configuration>",
    );
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", &config),
        entry(
            ".settings/com.e1c.langtool.v8.dt.prefs",
            "eclipse.preferences.version=1\ntranslationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
        ),
        entry(path, appearance),
        entry(other_path, appearance),
    ]).unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/ConditionalAppearance_ro.lstr".to_owned(),
            concat!(
                "Items.0.Appearance.Items.0.Content=Unexpected boolean\n",
                "Items.0.Appearance.Items.1.Content=ЧДЦ=2\n",
                "Items.0.Appearance.Items.2.Content=Unexpected foreign type\n",
                "Items.1.Presentation.Content=Gata\n",
            )
            .as_bytes()
            .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let options = PreviewOptions {
        target_languages: &["ro", "ru"],
        ..options(Edt)
    };
    let result = apply_xml_translations(&tree, None, &[dictionary], &options).unwrap();
    let read = |path| {
        let file = result
            .tree
            .entries()
            .iter()
            .find(|file| file.path().as_str() == path)
            .unwrap();
        std::str::from_utf8(file.bytes()).unwrap()
    };
    let output = read(path);
    assert!(output.contains("<v:lang>ro</v:lang><v:content>NFD=2</v:content>"));
    assert!(output.contains("<v:lang>ru</v:lang><v:content>DF=qq.yyyy</v:content>"));
    assert!(output.contains("<c:value x:type=\"xs:boolean\">false</c:value>"));
    assert!(output.contains("<v:lang>en</v:lang><v:content>Foreign</v:content>"));
    assert!(!output.contains("Unexpected"));
    assert!(output.contains("<v:lang>ro</v:lang><v:content>Gata</v:content>"));
    assert!(output.contains("<v:lang>ru</v:lang><v:content>Ready</v:content>"));
    assert_eq!(read(other_path), appearance);
    assert_eq!(result.changed.len(), 1);
}

#[test]
fn edt_captions_fill_missing_and_empty_translations_from_source() {
    let role_path = "src/Roles/ManageReasons/ManageReasons.mdo";
    let form_path = "src/CommonForms/Details/Form.form";
    let role = r#"<mdclass:Role xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"><name>ManageReasons</name>
  <synonym><key>en</key><value>Manage reasons</value></synonym>
</mdclass:Role>"#;
    let catalog_path = "src/Catalogs/Orders/Orders.mdo";
    let catalog = r#"<Catalog><name>Orders</name>
  <synonym><key>en</key><value>Orders</value></synonym>
  <synonym><key>ro</key><value>Old translation</value></synonym>
  <synonym><key>de</key><value>Bestellungen</value></synonym>
  <codeLength>11</codeLength>
  <forms><name>Details</name><objectBelonging>Adopted</objectBelonging>
    <synonym><key>en</key><value>Details</value></synonym>
    <toolTip><key>en</key><value/></toolTip>
  </forms>
</Catalog>"#;
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([
            (
                "src/Catalogs/Orders/Orders_ro.lstr".to_owned(),
                b"Synonym=\nForm.Details.Synonym=Detalii\n".to_vec(),
            ),
            (
                "src/Catalogs/Orders/Orders_en.lstr".to_owned(),
                b"Synonym=Purchase orders\n".to_vec(),
            ),
        ]),
        "Main",
    )
    .unwrap();
    let options = PreviewOptions {
        target_languages: &["ro", "ru"],
        ..options(Edt)
    };
    let config = CONFIG_EDT.replace(
        "</Configuration>",
        "<languages><name>Russian</name><languageCode>ru</languageCode></languages></Configuration>",
    );
    for fill in [false, true] {
        let prefs = format!(
            "eclipse.preferences.version=1\ntranslationProperties/fillEmptyInterfaceTranslationFromSource={fill}\n"
        );
        let tree = SourceTree::new(vec![
            entry(".settings/com.e1c.langtool.v8.dt.prefs", &prefs),
            entry("src/Configuration/Configuration.mdo", &config),
            entry(role_path, role),
            entry(form_path, FORM_EDT),
            entry(catalog_path, catalog),
        ])
        .unwrap();
        let translated =
            apply_xml_translations(&tree, None, std::slice::from_ref(&dictionary), &options)
                .unwrap();
        let content = |path| {
            let file = translated
                .tree
                .entries()
                .iter()
                .find(|file| file.path().as_str() == path)
                .unwrap();
            std::str::from_utf8(file.bytes()).unwrap()
        };
        let role_output = content(role_path);
        let catalog_output = content(catalog_path);
        let form_output = content(form_path);
        for lang in ["ro", "ru"] {
            assert_eq!(
                form_output.contains(&format!(
                    "<toolTip><key>{lang}</key><value>Hint</value></toolTip>"
                )),
                fill
            );
            assert_eq!(
                role_output.contains(&format!("<key>{lang}</key><value>Manage reasons</value>")),
                fill
            );
            let edit = translated
                .inventory
                .entries
                .iter()
                .find(|edit| {
                    edit.location.source_path == role_path
                        && edit.target_language.as_deref() == Some(lang)
                })
                .unwrap();
            assert_eq!(
                edit.status,
                if fill {
                    PreviewStatus::Translated
                } else {
                    PreviewStatus::Missing
                }
            );
        }
        assert!(catalog_output.contains("<key>ro</key><value>Detalii</value>"));
        assert!(catalog_output.contains("<key>de</key><value>Bestellungen</value>"));
        assert!(catalog_output.contains("<codeLength>11</codeLength>"));
        assert!(catalog_output.contains("<toolTip><key>en</key><value/></toolTip>"));
        assert!(!catalog_output.contains("<toolTip><key>ro"));
        assert!(!catalog_output.contains("<toolTip><key>ru"));
        if fill {
            assert!(catalog_output.contains("<key>ro</key><value>Orders</value>"));
            assert!(catalog_output.contains("<key>ru</key><value>Orders</value>"));
            assert!(!catalog_output.contains("Old translation"));
        } else {
            assert!(catalog_output.contains("<key>ro</key><value>Old translation</value>"));
            assert!(!catalog_output.contains("<key>ru</key>"));
        }
    }
}

#[test]
fn edt_captions_remove_stale_targets_without_source_text() {
    let role_path = "src/Roles/ManageReasons/ManageReasons.mdo";
    let role = r#"<mdclass:Role xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"><name>ManageReasons</name>
  <synonym><key>ro</key><value>Stale role</value></synonym>
</mdclass:Role>"#;
    let form_path = "src/CommonForms/Details/Form.form";
    let form = r#"<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance">
  <items x:type="f:FormField">
    <name>Memo</name>
    <title><key>en</key><value/></title>
    <title><key>ro</key><value>Stale title</value></title>
    <toolTip><key>ro</key><value>Old tooltip</value></toolTip>
    <toolTip><key>de</key><value>Hinweis</value></toolTip>
  </items>
  <items x:type="f:FormField"><name>Automatic</name><toolTip/></items>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry(
            ".settings/com.e1c.langtool.v8.dt.prefs",
            "translationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
        ),
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(role_path, role),
        entry(form_path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            b"Item.Memo.Title=\nItem.Memo.ToolTip=Updated tooltip\nItem.Automatic.ToolTip=Do not add\n"
                .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let common_only = PreviewOptions {
        storages: &[Storage::Common],
        ..options(Edt)
    };
    let retained =
        apply_xml_translations(&tree, None, std::slice::from_ref(&dictionary), &common_only)
            .unwrap();
    assert!(retained.changed.is_empty());
    assert!(retained.inventory.entries.iter().any(|edit| {
        edit.location.source_path == role_path
            && edit.previous.as_deref() == Some("Stale role")
            && edit.status == PreviewStatus::MissingSource
    }));

    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let content = |path| {
        std::str::from_utf8(
            result
                .tree
                .entries()
                .iter()
                .find(|file| file.path().as_str() == path)
                .unwrap()
                .bytes(),
        )
        .unwrap()
    };
    let role = content(role_path);
    assert!(!role.contains("<synonym"));
    let form = content(form_path);
    assert!(!form.contains("<title><key>ro</key>"));
    assert!(form.contains("<title><key>en</key><value/></title>"));
    assert!(form.contains("<toolTip><key>ro</key><value>Updated tooltip</value></toolTip>"));
    assert!(form.contains("<toolTip><key>de</key><value>Hinweis</value></toolTip>"));
    assert!(form.contains("<name>Automatic</name><toolTip/>"));
    let cleared = result
        .inventory
        .entries
        .iter()
        .filter(|entry| entry.status == PreviewStatus::Cleared)
        .map(|entry| entry.location.key.as_deref().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        cleared,
        ["Item.Memo.Title", "Synonym"]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
    );
}

#[test]
fn edt_metadata_applies_dictionary_keys_for_named_child_members() {
    let config = CONFIG_EDT.replace(
        "</Configuration>",
        "<detailedInformation><key>en</key><value>Details</value></detailedInformation></Configuration>",
    );
    let descriptors = [
        (
            "src/Configuration/Configuration.mdo",
            config.as_str(),
            &[("DetailedInformation", "Detalii")][..],
        ),
        (
            "src/DataProcessors/Example/Example.mdo",
            r#"<DataProcessor xmlns:x="urn:extension"><name>Example</name>
  <attributes><name>Warehouse</name><synonym><key>en</key><value>Warehouse</value></synonym>
    <x:synonym><key>en</key><value>Opaque</value></x:synonym>
  </attributes>
  <commands><name>Print</name><synonym><key>en</key><value>Print</value></synonym></commands>
  <tabularSections><name>Rows</name><synonym><key>en</key><value>Rows</value></synonym>
    <attributes><name>Unit</name><toolTip><key>en</key><value>Unit hint</value></toolTip></attributes>
  </tabularSections>
</DataProcessor>"#,
            &[
                ("Attribute.Warehouse.Synonym", "Depozit"),
                ("Command.Print.Synonym", "Tiparire"),
                ("TabularSection.Rows.Synonym", "Randuri"),
                ("TabularSection.Rows.Attribute.Unit.ToolTip", "Indiciu"),
            ][..],
        ),
        (
            "src/Enums/OrderStatus/OrderStatus.mdo",
            r#"<Enum><name>OrderStatus</name><enumValues><name>Pending</name>
  <synonym><key>en</key><value>Pending</value></synonym>
</enumValues></Enum>"#,
            &[("EnumValue.Pending.Synonym", "In asteptare")][..],
        ),
        (
            "src/InformationRegisters/Prices/Prices.mdo",
            r#"<InformationRegister><name>Prices</name>
  <dimensions><name>Product</name><synonym><key>en</key><value>Product</value></synonym></dimensions>
  <resources><name>Amount</name><synonym><key>en</key><value>Amount</value></synonym></resources>
</InformationRegister>"#,
            &[
                ("Dimension.Product.Synonym", "Produs"),
                ("Resource.Amount.Synonym", "Suma"),
            ][..],
        ),
        (
            "src/HTTPServices/Api/Api.mdo",
            r#"<HTTPService><name>Api</name>
  <urlTemplates><name>Orders</name><synonym><key>en</key><value>Orders</value></synonym>
    <methods><name>Get</name><synonym><key>en</key><value>Get</value></synonym></methods>
  </urlTemplates>
</HTTPService>"#,
            &[
                ("URLTemplate.Orders.Synonym", "Comenzi"),
                ("URLTemplate.Orders.Method.Get.Synonym", "Citire"),
            ][..],
        ),
    ];
    let tree = SourceTree::new(
        descriptors
            .iter()
            .map(|(path, text, _)| entry(path, text))
            .collect(),
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &descriptors
            .iter()
            .map(|(path, _, values)| {
                let path = format!("{}_ro.lstr", path.trim_end_matches(".mdo"));
                let text = values
                    .iter()
                    .map(|(key, value)| format!("{key}={value}\n"))
                    .collect::<String>();
                (path, text.into_bytes())
            })
            .collect(),
        "Main",
    )
    .unwrap()];
    let applied = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    assert_eq!(applied.changed.len(), descriptors.len());
    for (path, _, values) in descriptors {
        let file = applied
            .tree
            .entries()
            .iter()
            .find(|file| file.path().as_str() == path)
            .unwrap();
        let output = std::str::from_utf8(file.bytes()).unwrap();
        if path.ends_with("Example.mdo") {
            assert!(output.contains("<x:synonym><key>en</key><value>Opaque</value></x:synonym>"));
        }
        for &(key, value) in values {
            assert!(output.contains(&format!("<key>ro</key><value>{value}</value>")));
            assert!(applied.inventory.entries.iter().any(|edit| {
                edit.location.source_path == path
                    && edit.location.key.as_deref() == Some(key)
                    && edit.value.as_deref() == Some(value)
                    && edit.status == PreviewStatus::Translated
            }));
        }
    }

    let scoped = PreviewOptions {
        scopes: &["HTTPServices/Api/URLTemplates/Orders/Methods/Get"],
        ..options(Edt)
    };
    let applied = apply_xml_translations(&tree, None, &dictionaries, &scoped).unwrap();
    assert_eq!(applied.changed.len(), 1);
    assert_eq!(applied.inventory.entries.len(), 1);
    assert_eq!(
        applied.inventory.entries[0].location.key.as_deref(),
        Some("URLTemplate.Orders.Method.Get.Synonym")
    );
}

#[test]
fn edt_normalizes_keys_in_typed_formats_for_english_script() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance">
  <items x:type="f:FormField"><name>Amount</name>
    <title><key>en</key><value>Amount</value></title>
    <extInfo x:type="f:InputFieldExtInfo">
      <format><key>en</key><value>NFD=2; NZ=0.00</value></format>
      <editFormat><key>en</key><value>NFD=2</value></editFormat>
    </extInfo>
  </items>
</f:Form>"#;
    let original = r#"ЧДЦ=2; ЧН='quoted; ЧДЦ=5, I''m literal'; ЧВН=; Vendor="Part; ЧН=0"; ЧРД=,"#;
    let normalized = r#"NFD=2; NZ='quoted; ЧДЦ=5, I''m literal'; NLZ=; Vendor="Part; ЧН=0"; NDS=,"#;
    let context = format!(
        "Item.Amount.Title=ЧДЦ=2\nItem.Amount.Format={original}\nItem.Amount.EditFormat=ЧРГ=.; Л=ro_RO\n"
    );
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            context.into_bytes(),
        )]),
        "Main",
    )
    .unwrap();
    for (variant, format, edit_format) in [
        ("English", normalized, "NGS=.; L=ro_RO"),
        ("Russian", original, "ЧРГ=.; Л=ro_RO"),
    ] {
        let config = CONFIG_EDT.replace(
            "</Configuration>",
            &format!("<scriptVariant>{variant}</scriptVariant></Configuration>"),
        );
        let tree = SourceTree::new(vec![
            entry("src/Configuration/Configuration.mdo", &config),
            entry(path, form),
        ])
        .unwrap();
        let applied = apply_xml_translations(
            &tree,
            None,
            std::slice::from_ref(&dictionary),
            &options(Edt),
        )
        .unwrap();
        let source = applied
            .tree
            .entries()
            .iter()
            .find(|file| file.path().as_str() == path)
            .unwrap();
        let source = std::str::from_utf8(source.bytes()).unwrap();
        for (tag, key, expected) in [
            ("format", "Format", format),
            ("editFormat", "EditFormat", edit_format),
            ("title", "Title", "ЧДЦ=2"),
        ] {
            let key = format!("Item.Amount.{key}");
            assert!(applied.inventory.entries.iter().any(|field| {
                field.location.key.as_deref() == Some(&key)
                    && field.value.as_deref() == Some(expected)
            }));
            assert!(source.contains(&format!(
                "<{tag}><key>ro</key><value>{expected}</value></{tag}>"
            )));
        }
    }
}

fn module_with_pair(
    format: TranslationSourceFormat,
    replacement: &str,
) -> (SourceTree, &'static str) {
    let (path, original, pair) = match format {
        Edt => (
            "src/CommonModules/Orders/Orders.mdo",
            MODULE_EDT,
            "<synonym><key>ro</key><value/></synonym>",
        ),
        DesignerXml => (
            "CommonModules/Orders.xml",
            MODULE_NATIVE,
            "<v8:item><v8:lang>ro</v8:lang><v8:content/></v8:item>",
        ),
    };
    let modified = original.replace(pair, replacement);
    assert_ne!(modified, original);
    let tree = source(format, true);
    let entries = tree
        .entries()
        .iter()
        .map(|file| {
            if file.path().as_str() == path {
                entry(path, &modified)
            } else {
                file.clone()
            }
        })
        .collect();
    (SourceTree::new(entries).unwrap(), path)
}

#[test]
fn preview_and_apply_refuse_malformed_pairs_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path(), "a", "Comandă")];
    let cases = [
        (
            "repeated language",
            "<synonym><key>ro</key><key>de</key><value/></synonym>",
            "<v8:item><v8:lang>ro</v8:lang><v8:lang>de</v8:lang><v8:content/></v8:item>",
        ),
        (
            "repeated text",
            "<synonym><key>ro</key><value/><value>Other</value></synonym>",
            "<v8:item><v8:lang>ro</v8:lang><v8:content/><v8:content>Other</v8:content></v8:item>",
        ),
        (
            "missing text",
            "<synonym><key>ro</key></synonym>",
            "<v8:item><v8:lang>ro</v8:lang></v8:item>",
        ),
        (
            "missing language",
            "<synonym><value/></synonym>",
            "<v8:item><v8:content/></v8:item>",
        ),
        (
            "foreign text that shadows the valid text",
            r#"<synonym><key>ro</key><value/><foreign:value xmlns:foreign="urn:custom"/></synonym>"#,
            r#"<v8:item><v8:lang>ro</v8:lang><v8:content/><foreign:content xmlns:foreign="urn:custom"/></v8:item>"#,
        ),
        (
            "namespace changed on the language element",
            r#"<synonym><key xmlns="urn:custom">ro</key><value/></synonym>"#,
            r#"<v8:item><v8:lang xmlns:v8="urn:custom">ro</v8:lang><v8:content/></v8:item>"#,
        ),
    ];
    for (case, edt, xml) in cases {
        for (format, replacement) in [(Edt, edt), (DesignerXml, xml)] {
            let (tree, path) = module_with_pair(format, replacement);
            let before = tree.clone();
            let report = preview(&tree, &dictionaries, &options(format)).unwrap();
            let module_entries: Vec<_> = report
                .entries
                .iter()
                .filter(|item| item.location.source_path == path)
                .map(|item| &item.status)
                .collect();
            assert_eq!(
                module_entries,
                [&PreviewStatus::ReadError],
                "{format:?}: {case}"
            );
            let error = apply_xml_translations(&tree, None, &dictionaries, &options(format))
                .err()
                .expect("malformed pairs must block apply");
            assert!(
                error.contains(path) && error.contains("ReadError"),
                "{format:?}: {error}"
            );
            assert_eq!(tree, before);
        }
    }
}

#[test]
fn comments_and_alternate_namespace_prefix_survive_pair_updates() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path(), "a", "Comandă")];
    for (format, replacement, expected) in [
        (
            Edt,
            "<synonym><key>ro</key><!-- pair --><value><!-- text --></value></synonym>",
            "<key>ro</key><!-- pair --><value>Comandă<!-- text --></value>",
        ),
        (
            DesignerXml,
            r#"<data:item xmlns:data="http://v8.1c.ru/8.1/data/core"><data:lang>ro</data:lang><!-- pair --><data:content><!-- text --></data:content></data:item>"#,
            "<data:lang>ro</data:lang><!-- pair --><data:content>Comandă<!-- text --></data:content>",
        ),
    ] {
        let (tree, path) = module_with_pair(format, replacement);
        let result = apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        let updated = result
            .tree
            .entries()
            .iter()
            .find(|item| item.path().as_str() == path)
            .unwrap();
        let text = std::str::from_utf8(updated.bytes()).unwrap();
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn writes_equivalent_values_and_keeps_unrelated_source_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path(), "a", "Comandă & livrare")];
    for format in [Edt, DesignerXml] {
        let original = source(format, true);
        let result =
            apply_xml_translations(&original, None, &dictionaries, &options(format)).unwrap();
        assert_eq!(result.changed.len(), 3);
        for (before, after) in original.entries().iter().zip(result.tree.entries()) {
            assert_eq!(before.path(), after.path());
            assert_eq!(before.uuid(), after.uuid());
            if !result.changed.contains(before.path()) {
                assert_eq!(before, after);
                continue;
            }
            let text = std::str::from_utf8(after.bytes()).unwrap();
            if before.path().as_str().contains("CommonModules") {
                assert!(text.contains("Comandă &amp; livrare"), "{text}");
                assert!(text.contains("Order &#38; delivery"), "{text}");
                assert!(text.contains("Заказ"), "{text}");
                if format == DesignerXml {
                    assert!(text.starts_with("\u{feff}<?xml"));
                    assert!(text.contains("<!-- preserve -->\r\n"));
                }
            } else if before.path().as_str().contains("CommonForms") {
                assert!(text.contains("Document.Automatic"));
                assert!(
                    text.contains("AutoTitle>true</AutoTitle>")
                        || text.contains("autoTitle>true</autoTitle>")
                );
                assert!(!text.contains("Do not materialize"));
            } else {
                assert!(text.contains("Detalii"));
            }
        }
        let report = preview(&result.tree, &dictionaries, &options(format)).unwrap();
        let translated = report
            .entries
            .iter()
            .filter(|entry| entry.status == PreviewStatus::Unchanged)
            .map(|entry| {
                (
                    entry.location.key.as_deref().unwrap(),
                    entry.previous.as_deref().unwrap(),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(
            translated,
            std::collections::BTreeMap::from([
                ("Command.Show.Title", "Deschide"),
                ("Form.Details.Synonym", "Detalii"),
                ("Item.Memo.Title", "Câmp"),
                ("Item.Memo.ToolTip", "Indiciu"),
                ("Synonym", "Comandă & livrare"),
            ])
        );
        let again =
            apply_xml_translations(&result.tree, None, &dictionaries, &options(format)).unwrap();
        assert!(again.changed.is_empty());
        assert_eq!(again.tree, result.tree);
    }
}

#[test]
fn translates_edt_form_command_captions() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path(), "a", "Comandă")];
    let path = "src/CommonForms/Details/Form.form";
    let original = source(Edt, true);
    let tree = SourceTree::new(
        original
            .entries()
            .iter()
            .map(|file| {
                if file.path().as_str() == path {
                    entry(path, include_str!("fixtures/edt_form_commands.form"))
                } else {
                    file.clone()
                }
            })
            .collect(),
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    let form = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    assert!(
        std::str::from_utf8(form.bytes())
            .unwrap()
            .contains("<value>Deschide</value>")
    );
}

#[test]
fn adopted_edt_form_and_base_snapshot_use_distinct_dictionary_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let form = "src/CommonForms/Details/Form.form";
    let base = "src/CommonForms/Details/BaseForm/Form.form";
    for (path, value) in [(form, "Current title"), (base, "Base title")] {
        let dictionary = temp.path().join(path.replace(".form", "_ro.lstr"));
        fs::create_dir_all(dictionary.parent().unwrap()).unwrap();
        fs::write(dictionary, format!("Item.Field.Title={value}\n")).unwrap();
    }
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let fixture = include_str!("fixtures/edt_base_form_caption.form");
    let original = source(Edt, true);
    let mut entries = original
        .entries()
        .iter()
        .filter(|file| file.path().as_str() != form)
        .cloned()
        .collect::<Vec<_>>();
    entries.extend([entry(form, fixture), entry(base, fixture)]);
    let tree = SourceTree::new(entries).unwrap();
    let result = apply_xml_translations(&tree, None, &dictionaries, &options(Edt)).unwrap();
    for (path, value) in [(form, "Current title"), (base, "Base title")] {
        let file = result
            .tree
            .entries()
            .iter()
            .find(|file| file.path().as_str() == path)
            .unwrap();
        assert!(
            std::str::from_utf8(file.bytes()).unwrap().contains(value),
            "{path}"
        );
    }
}

#[test]
fn empty_automatic_title_is_missing_source_and_stays_byte_identical() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("src/CommonForms/Details/Form_ro.lstr");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, "Title=Do not materialize\n").unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];

    for (format, path, original, from, to) in [
        (
            Edt,
            "src/CommonForms/Details/Form.form",
            FORM_EDT,
            "<autoTitle>true</autoTitle>",
            "<autoTitle>true</autoTitle><title><key>en</key><value/></title><title><key>ro</key><value>Vechi</value></title>",
        ),
        (
            DesignerXml,
            "CommonForms/Details/Ext/Form.xml",
            FORM_NATIVE,
            "<Title/>",
            "<Title><v8:item><v8:lang>en</v8:lang><v8:content/></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>Vechi</v8:content></v8:item></Title>",
        ),
    ] {
        let with_empty_title = original.replacen(from, to, 1);
        assert_ne!(with_empty_title, original);
        let tree = SourceTree::new(
            source(format, true)
                .entries()
                .iter()
                .map(|file| {
                    if file.path().as_str() == path {
                        entry(path, &with_empty_title)
                    } else {
                        file.clone()
                    }
                })
                .collect(),
        )
        .unwrap();
        let report = preview(&tree, &dictionaries, &options(format)).unwrap();
        let title = report
            .entries
            .iter()
            .find(|item| {
                item.location.source_path == path && item.location.key.as_deref() == Some("Title")
            })
            .unwrap();
        assert_eq!(title.status, PreviewStatus::MissingSource);
        assert_eq!(title.source, None);
        assert_eq!(title.previous.as_deref(), Some("Vechi"));
        assert_eq!(title.value, None);

        let applied = apply_xml_translations(&tree, None, &dictionaries, &options(format)).unwrap();
        assert!(applied.changed.is_empty(), "{format:?}");
        assert_eq!(applied.tree, tree);
    }
}

#[test]
fn requires_registration_and_blocks_conflicts_before_returning_any_edits() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(temp.path(), "a", "Comandă")];
    let conflicts = [dictionary(temp.path(), "conflict", "Comandă\nSynonym=Alt")];
    for format in [Edt, DesignerXml] {
        let extension = source(format, false);
        let missing = apply_xml_translations(&extension, None, &dictionaries, &options(format));
        let error = missing.err().unwrap();
        for detail in [
            "no registered Language object",
            "RO",
            "--dictionary-project",
            "src/Languages/",
            ".tlx",
            "languageCode",
        ] {
            assert!(error.contains(detail), "{error}");
        }
        let base = source(format, true);
        let inherited =
            apply_xml_translations(&extension, Some(&base), &dictionaries, &options(format))
                .unwrap();
        assert_eq!(inherited.changed.len(), 3);
        let conflicting = apply_xml_translations(&base, None, &conflicts, &options(format));
        assert!(conflicting.err().unwrap().contains("Conflict"));
    }
}

#[test]
fn designer_extension_form_ignores_embedded_base_form_snapshot_members() {
    let temp = tempfile::tempdir().unwrap();
    let dict_file = temp.path().join("src/CommonForms/Details/Form_ro.lstr");
    fs::create_dir_all(dict_file.parent().unwrap()).unwrap();
    fs::write(dict_file, "Item.List.Title=Lista tradusa\n").unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];

    let form_with_base = r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<ChildItems>
		<Table name="List" id="1">
			<Title>
				<v8:item>
					<v8:lang>en</v8:lang>
					<v8:content>List</v8:content>
				</v8:item>
			</Title>
		</Table>
	</ChildItems>
	<BaseForm version="2.20">
		<ChildItems>
			<Table name="List" id="1">
				<Title>
					<v8:item>
						<v8:lang>en</v8:lang>
						<v8:content>Base snapshot list</v8:content>
					</v8:item>
				</Title>
			</Table>
		</ChildItems>
	</BaseForm>
</Form>
"#;
    let form_path = "CommonForms/Details/Ext/Form.xml";
    let tree = SourceTree::new(
        source(DesignerXml, true)
            .entries()
            .iter()
            .map(|file| {
                if file.path().as_str() == form_path {
                    entry(form_path, form_with_base)
                } else {
                    file.clone()
                }
            })
            .collect(),
    )
    .unwrap();
    let report = preview(&tree, &dictionaries, &options(DesignerXml)).unwrap();
    assert!(
        report
            .entries
            .iter()
            .all(|item| item.status != PreviewStatus::ReadError),
        "{:?}",
        report.entries
    );
    let applied =
        apply_xml_translations(&tree, None, &dictionaries, &options(DesignerXml)).unwrap();
    let translated_form = applied
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == form_path)
        .unwrap();
    let text = std::str::from_utf8(translated_form.bytes()).unwrap();
    let (live, base) = text.split_once("<BaseForm").unwrap();
    assert!(live.contains("Lista tradusa"), "{live}");
    assert!(base.contains("Base snapshot list"), "{base}");
    assert!(!base.contains("Lista tradusa"), "{base}");
}

#[test]
fn edt_form_nested_translations_use_langtool_keys() {
    let path = "src/CommonForms/Details/Form.form";
    let form = r#"
<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form" xmlns:x="http://www.w3.org/2001/XMLSchema-instance"
        xmlns:dcs="http://g5.1c.ru/v8/dt/data-composition-system/schema">
  <autoCommandBar>
    <items x:type="f:Button"><name>Connect</name>
      <extendedTooltip><name>ConnectHelp</name><title><key>en</key><value>Connect now</value></title></extendedTooltip>
    </items>
  </autoCommandBar>
  <items x:type="f:Table"><name>Table</name>
    <searchStringAddition><name>Find</name><title><key>en</key><value>Search</value></title></searchStringAddition>
  </items>
  <items x:type="f:Decoration"><name>Cancel</name>
    <extInfo x:type="f:PictureDecorationExtInfo">
      <nonselectedPictureText><key>en</key><value>Cancel change</value></nonselectedPictureText>
    </extInfo>
  </items>
  <attributes><name>Orders</name>
    <extInfo x:type="f:DynamicListExtInfo">
      <fields x:type="dcs:DataCompositionSchemaDataSetField"><field>State</field>
        <availableValues>
          <presentation><localValue><content><key>en</key><value>Issued</value></content></localValue></presentation>
        </availableValues>
      </fields>
      <fields x:type="dcs:DataCompositionSchemaNestedDataSet"><field>Extras</field>
        <title><localValue><content><key>en</key><value>Extras</value></content></localValue></title>
      </fields>
      <calculatedFields><dataPath>Cost</dataPath>
        <title><localValue><content><key>en</key><value>Cost</value></content></localValue></title>
      </calculatedFields>
    </extInfo>
  </attributes>
</f:Form>"#;
    let tree = SourceTree::new(vec![
        entry("src/Configuration/Configuration.mdo", CONFIG_EDT),
        entry(path, form),
    ])
    .unwrap();
    let dictionary = DictionaryProject::read_snapshot(
        Path::new("dictionary"),
        &std::collections::BTreeMap::from([(
            "src/CommonForms/Details/Form_ro.lstr".to_owned(),
            concat!(
                "Item.ConnectHelp.Title=Conectați acum\n",
                "Item.Find.Title=Căutare\n",
                "Item.Cancel.NonselectedPictureText=Anulați modificarea\n",
                "Attribute.Orders.Field.State.AvailableValues.0.Presentation.LocalValue.Content=Emis\n",
                "Attribute.Orders.Fields.1.Title.LocalValue.Content=Suplimente\n",
                "Attribute.Orders.Calc.Cost.Title.LocalValue.Content=Preț\n",
            )
            .as_bytes()
            .to_vec(),
        )]),
        "Main",
    )
    .unwrap();
    let result = apply_xml_translations(&tree, None, &[dictionary], &options(Edt)).unwrap();
    let output = result
        .tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == path)
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    for value in [
        "Conectați acum",
        "Căutare",
        "Anulați modificarea",
        "Emis",
        "Suplimente",
        "Preț",
    ] {
        assert!(
            output.contains(&format!("<key>ro</key><value>{value}</value>")),
            "{value}"
        );
    }
}
