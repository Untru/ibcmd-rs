use std::fs;
use std::path::PathBuf;

use ibcmd_metadata_model::metadata_model::export::{ExportContext, NameIndex, export_descriptor};
use ibcmd_metadata_model::metadata_model::objects::parts::compatibility;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ibcmd-{label}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_minimal_config(root: &std::path::Path, child_objects: &str) {
    let config = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" version=\"2.20\">\r\n\
\t<Configuration uuid=\"11111111-1111-4111-8111-111111111111\">\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>TestCfg</Name>\r\n\
\t\t\t<CompatibilityMode>Version8_3_27</CompatibilityMode>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects>\r\n\
{child_objects}\
\t\t</ChildObjects>\r\n\
\t</Configuration>\r\n\
</MetaDataObject>"
    );
    fs::write(root.join("Configuration.xml"), config).unwrap();
}

#[test]
fn chart_of_accounts_preserves_empty_lang_standard_tabular_section_synonym() {
    let temp = TempDir::new("std-ts-coa");
    write_minimal_config(
        &temp.0,
        "\t\t\t<ChartOfAccounts>TestAccounts</ChartOfAccounts>\r\n",
    );
    fs::create_dir_all(temp.0.join("ChartsOfAccounts")).unwrap();

    let coa_xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<ChartOfAccounts uuid=\"22222222-2222-4222-8222-222222222220\">\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsObject.TestAccounts\" category=\"Object\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-222222222221</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-222222222222</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsRef.TestAccounts\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-222222222223</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-222222222224</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsSelection.TestAccounts\" category=\"Selection\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-222222222225</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-222222222226</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsList.TestAccounts\" category=\"List\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-222222222227</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-222222222228</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsManager.TestAccounts\" category=\"Manager\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-222222222229</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-22222222222a</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsExtDimensionTypes.TestAccounts\" category=\"ExtDimensionTypes\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-22222222222b</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-22222222222c</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfAccountsExtDimensionTypesRow.TestAccounts\" category=\"ExtDimensionTypesRow\">\r\n\
\t\t\t\t<xr:TypeId>22222222-2222-4222-8222-22222222222d</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>22222222-2222-4222-8222-22222222222e</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>TestAccounts</Name>\r\n\
\t\t\t<Synonym/>\r\n\
\t\t\t<Comment/>\r\n\
\t\t\t<UseStandardCommands>true</UseStandardCommands>\r\n\
\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n\
\t\t\t<BasedOn/>\r\n\
\t\t\t<ExtDimensionTypes/>\r\n\
\t\t\t<MaxExtDimensionCount>0</MaxExtDimensionCount>\r\n\
\t\t\t<CodeMask/>\r\n\
\t\t\t<CodeLength>8</CodeLength>\r\n\
\t\t\t<DescriptionLength>25</DescriptionLength>\r\n\
\t\t\t<CodeSeries>WholeChartOfAccounts</CodeSeries>\r\n\
\t\t\t<CheckUnique>false</CheckUnique>\r\n\
\t\t\t<DefaultPresentation>AsDescription</DefaultPresentation>\r\n\
\t\t\t<Characteristics/>\r\n\
\t\t\t<PredefinedDataUpdate>Auto</PredefinedDataUpdate>\r\n\
\t\t\t<EditType>InDialog</EditType>\r\n\
\t\t\t<QuickChoice>false</QuickChoice>\r\n\
\t\t\t<ChoiceMode>BothWays</ChoiceMode>\r\n\
\t\t\t<InputByString/>\r\n\
\t\t\t<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>\r\n\
\t\t\t<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>\r\n\
\t\t\t<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>\r\n\
\t\t\t<DefaultObjectForm/>\r\n\
\t\t\t<DefaultListForm/>\r\n\
\t\t\t<DefaultChoiceForm/>\r\n\
\t\t\t<AuxiliaryObjectForm/>\r\n\
\t\t\t<AuxiliaryListForm/>\r\n\
\t\t\t<AuxiliaryChoiceForm/>\r\n\
\t\t\t<AutoOrderByCode>false</AutoOrderByCode>\r\n\
\t\t\t<OrderLength>0</OrderLength>\r\n\
\t\t\t<DataLockFields/>\r\n\
\t\t\t<DataLockControlMode>Managed</DataLockControlMode>\r\n\
\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t<ObjectPresentation/>\r\n\
\t\t\t<ExtendedObjectPresentation/>\r\n\
\t\t\t<ListPresentation/>\r\n\
\t\t\t<ExtendedListPresentation/>\r\n\
\t\t\t<Explanation/>\r\n\
\t\t\t<CreateOnInput>Use</CreateOnInput>\r\n\
\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t<DataHistory>DontUse</DataHistory>\r\n\
\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\r\n\
\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\r\n\
\t\t\t<StandardTabularSections>\r\n\
\t\t\t\t<xr:StandardTabularSection name=\"ExtDimensionTypes\">\r\n\
\t\t\t\t\t<xr:Synonym>\r\n\
\t\t\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t\t\t<v8:lang/>\r\n\
\t\t\t\t\t\t\t<v8:content>ExtDimTitle</v8:content>\r\n\
\t\t\t\t\t\t</v8:item>\r\n\
\t\t\t\t\t</xr:Synonym>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:StandardAttributes/>\r\n\
\t\t\t\t</xr:StandardTabularSection>\r\n\
\t\t\t</StandardTabularSections>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects/>\r\n\
\t</ChartOfAccounts>\r\n\
</MetaDataObject>";

    let path = temp.0.join("ChartsOfAccounts/TestAccounts.xml");
    fs::write(&path, coa_xml).unwrap();
    let descriptor_context = DescriptorContext::new(&temp.0, "2.20").unwrap();
    let compiled = compile_descriptor(
        "ChartOfAccounts",
        &path,
        coa_xml.as_bytes(),
        &descriptor_context,
    )
    .unwrap();
    let compiled_text = String::from_utf8(compiled.clone()).unwrap();
    assert!(
        compiled_text.contains("\"\",\"ExtDimTitle\""),
        "compiled row lost empty-lang synonym: {compiled_text}"
    );

    let export_context = ExportContext {
        names: NameIndex::from_config_index(&descriptor_context.index),
        version: "2.20".to_string(),
        compat: compatibility(&descriptor_context),
    };
    let exported = export_descriptor("ChartOfAccounts", &compiled, &export_context).unwrap();
    assert!(
        exported.contains("<v8:lang/>")
            && exported.contains("<v8:content>ExtDimTitle</v8:content>"),
        "exported XML lost empty-lang synonym: {exported}"
    );
}

#[test]
fn chart_of_calculation_types_preserves_all_three_empty_lang_standard_ts_synonyms() {
    let temp = TempDir::new("std-ts-coct");
    write_minimal_config(
        &temp.0,
        "\t\t\t<ChartOfCalculationTypes>TestCalc</ChartOfCalculationTypes>\r\n",
    );
    fs::create_dir_all(temp.0.join("ChartsOfCalculationTypes")).unwrap();

    let coct_xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<ChartOfCalculationTypes uuid=\"33333333-3333-4333-8333-333333333330\">\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfCalculationTypesObject.TestCalc\" category=\"Object\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333331</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333332</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfCalculationTypesRef.TestCalc\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333333</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333334</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfCalculationTypesSelection.TestCalc\" category=\"Selection\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333335</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333336</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfCalculationTypesList.TestCalc\" category=\"List\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333337</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333338</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"ChartOfCalculationTypesManager.TestCalc\" category=\"Manager\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333339</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-33333333333a</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DisplacingCalculationTypes.TestCalc\" category=\"DisplacingCalculationTypes\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-33333333333b</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-33333333333c</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DisplacingCalculationTypesRow.TestCalc\" category=\"DisplacingCalculationTypesRow\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-33333333333d</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-33333333333e</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"BaseCalculationTypes.TestCalc\" category=\"BaseCalculationTypes\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-33333333333f</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333340</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"BaseCalculationTypesRow.TestCalc\" category=\"BaseCalculationTypesRow\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333341</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333342</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"LeadingCalculationTypes.TestCalc\" category=\"LeadingCalculationTypes\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333343</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333344</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"LeadingCalculationTypesRow.TestCalc\" category=\"LeadingCalculationTypesRow\">\r\n\
\t\t\t\t<xr:TypeId>33333333-3333-4333-8333-333333333345</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>33333333-3333-4333-8333-333333333346</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>TestCalc</Name>\r\n\
\t\t\t<Synonym/>\r\n\
\t\t\t<Comment/>\r\n\
\t\t\t<UseStandardCommands>true</UseStandardCommands>\r\n\
\t\t\t<CodeLength>9</CodeLength>\r\n\
\t\t\t<CodeType>String</CodeType>\r\n\
\t\t\t<CodeAllowedLength>Variable</CodeAllowedLength>\r\n\
\t\t\t<DefaultPresentation>AsDescription</DefaultPresentation>\r\n\
\t\t\t<EditType>InDialog</EditType>\r\n\
\t\t\t<QuickChoice>false</QuickChoice>\r\n\
\t\t\t<ChoiceMode>BothWays</ChoiceMode>\r\n\
\t\t\t<DescriptionLength>25</DescriptionLength>\r\n\
\t\t\t<DependenceOnCalculationTypes>DontUse</DependenceOnCalculationTypes>\r\n\
\t\t\t<BaseCalculationTypes/>\r\n\
\t\t\t<ActionPeriodUse>false</ActionPeriodUse>\r\n\
\t\t\t<StandardTabularSections>\r\n\
\t\t\t\t<xr:StandardTabularSection name=\"LeadingCalculationTypes\">\r\n\
\t\t\t\t\t<xr:Synonym>\r\n\
\t\t\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t\t\t<v8:lang/>\r\n\
\t\t\t\t\t\t\t<v8:content>LeadingTitle</v8:content>\r\n\
\t\t\t\t\t\t</v8:item>\r\n\
\t\t\t\t\t</xr:Synonym>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:StandardAttributes/>\r\n\
\t\t\t\t</xr:StandardTabularSection>\r\n\
\t\t\t\t<xr:StandardTabularSection name=\"DisplacingCalculationTypes\">\r\n\
\t\t\t\t\t<xr:Synonym>\r\n\
\t\t\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t\t\t<v8:lang/>\r\n\
\t\t\t\t\t\t\t<v8:content>DisplacingTitle</v8:content>\r\n\
\t\t\t\t\t\t</v8:item>\r\n\
\t\t\t\t\t</xr:Synonym>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:StandardAttributes/>\r\n\
\t\t\t\t</xr:StandardTabularSection>\r\n\
\t\t\t\t<xr:StandardTabularSection name=\"BaseCalculationTypes\">\r\n\
\t\t\t\t\t<xr:Synonym>\r\n\
\t\t\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t\t\t<v8:lang/>\r\n\
\t\t\t\t\t\t\t<v8:content>BaseTitle</v8:content>\r\n\
\t\t\t\t\t\t</v8:item>\r\n\
\t\t\t\t\t</xr:Synonym>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:StandardAttributes/>\r\n\
\t\t\t\t</xr:StandardTabularSection>\r\n\
\t\t\t</StandardTabularSections>\r\n\
\t\t\t<Characteristics/>\r\n\
\t\t\t<PredefinedDataUpdate>Auto</PredefinedDataUpdate>\r\n\
\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n\
\t\t\t<InputByString/>\r\n\
\t\t\t<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>\r\n\
\t\t\t<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>\r\n\
\t\t\t<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>\r\n\
\t\t\t<DefaultObjectForm/>\r\n\
\t\t\t<DefaultListForm/>\r\n\
\t\t\t<DefaultChoiceForm/>\r\n\
\t\t\t<AuxiliaryObjectForm/>\r\n\
\t\t\t<AuxiliaryListForm/>\r\n\
\t\t\t<AuxiliaryChoiceForm/>\r\n\
\t\t\t<BasedOn/>\r\n\
\t\t\t<DataLockFields/>\r\n\
\t\t\t<DataLockControlMode>Managed</DataLockControlMode>\r\n\
\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t<ObjectPresentation/>\r\n\
\t\t\t<ExtendedObjectPresentation/>\r\n\
\t\t\t<ListPresentation/>\r\n\
\t\t\t<ExtendedListPresentation/>\r\n\
\t\t\t<Explanation/>\r\n\
\t\t\t<CreateOnInput>Use</CreateOnInput>\r\n\
\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t<DataHistory>DontUse</DataHistory>\r\n\
\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\r\n\
\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects/>\r\n\
\t</ChartOfCalculationTypes>\r\n\
</MetaDataObject>";

    let path = temp.0.join("ChartsOfCalculationTypes/TestCalc.xml");
    fs::write(&path, coct_xml).unwrap();
    let descriptor_context = DescriptorContext::new(&temp.0, "2.20").unwrap();
    let compiled = compile_descriptor(
        "ChartOfCalculationTypes",
        &path,
        coct_xml.as_bytes(),
        &descriptor_context,
    )
    .unwrap();
    let export_context = ExportContext {
        names: NameIndex::from_config_index(&descriptor_context.index),
        version: "2.20".to_string(),
        compat: compatibility(&descriptor_context),
    };
    let exported =
        export_descriptor("ChartOfCalculationTypes", &compiled, &export_context).unwrap();
    for title in ["LeadingTitle", "DisplacingTitle", "BaseTitle"] {
        assert!(
            exported.contains(&format!("<v8:content>{title}</v8:content>")),
            "exported XML lost {title}: {exported}"
        );
    }
    assert_eq!(exported.matches("<v8:lang/>").count(), 3);
}
