pub const ENUM: &str = "10000000-0000-4000-8000-000000000001";
pub const REPORT: &str = "bbccef6f-f4ca-49fd-b3ba-e5f7b7bc26a3";

pub fn status(version: &str, color: &str) -> String {
    let types = ["Ref", "Manager", "List"]
        .iter()
        .enumerate()
        .map(|(i, category)| {
            format!(
                r#"<xr:GeneratedType name="Enum{category}.Status" category="{category}">
                <xr:TypeId>10000000-0000-4000-8000-{:012}</xr:TypeId>
                <xr:ValueId>10000000-0000-4000-8000-{:012}</xr:ValueId>
                </xr:GeneratedType>"#,
                2 * i + 2,
                2 * i + 3
            )
        })
        .collect::<String>();
    format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"
        xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{version}">
        <Enum uuid="{ENUM}"><InternalInfo>{types}</InternalInfo>
        <Properties><Name>Status</Name><Synonym/><Comment/>
        <UseStandardCommands>false</UseStandardCommands><Characteristics/>
        <QuickChoice>true</QuickChoice><ChoiceMode>BothWays</ChoiceMode>
        <DefaultListForm/><DefaultChoiceForm/><AuxiliaryListForm/><AuxiliaryChoiceForm/>
        <ListPresentation/><ExtendedListPresentation/><Explanation/>
        <ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput></Properties>
        <ChildObjects><EnumValue uuid="10000000-0000-4000-8000-000000000010">
        <Properties><Name>V0</Name><Synonym/><Comment/>{color}</Properties>
        </EnumValue></ChildObjects></Enum></MetaDataObject>"#
    )
}

pub fn report(version: &str) -> String {
    include_str!(
        "../fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/seed/Reports/FilterProbeReport.xml"
    )
    .replace("version=\"2.20\"", &format!("version=\"{version}\""))
    .replace("Report.FilterProbeReport.Template.MainSchema", "")
    .replace("<Template>MainSchema</Template>", "")
}
