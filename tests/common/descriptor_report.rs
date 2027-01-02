pub fn report(version: &str) -> String {
    let mut xml = include_str!(
        "../fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/seed/Reports/FilterProbeReport.xml"
    )
    .replace("version=\"2.20\"", &format!("version=\"{version}\""))
    .replace(
        "<MainDataCompositionSchema>Report.FilterProbeReport.Template.MainSchema</MainDataCompositionSchema>",
        "<MainDataCompositionSchema/>",
    );
    let start = xml.find("<ChildObjects>").unwrap();
    let end = xml.find("</ChildObjects>").unwrap() + "</ChildObjects>".len();
    xml.replace_range(start..end, "<ChildObjects/>");
    if matches!(version, "2.21" | "2.22") {
        xml = xml
            .replace(
                " xmlns:style=",
                r#" xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" xmlns:style="#,
            )
            .replace(
                "<DefaultVariantForm/>",
                "<DefaultVariantForm/><AuxiliaryVariantForm/>",
            );
    }
    if version == "2.22" {
        xml = xml.replace(
            "<MainDataCompositionSchema/>",
            "<MainDataCompositionSchema/><MainAnalyticsSystemSchema/>",
        );
    }
    xml
}
