use ibcmd_edt::Project;
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};

pub fn adopted_chart_input(control: &str, module: Option<&str>) -> Project {
    // Keep the extension root and inline languages, replacing its object list with one chart.
    let root =
        include_str!("../fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<styleItems>").unwrap();
    let configuration = header.replace("8.5.1", "8.3.27")
        + concat!(
            "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.InheritedChart</chartsOfCharacteristicTypes>",
            "</mdclass:Configuration>",
        );
    let chart = include_str!("../fixtures/extension-adoption/adopted-descriptor-assets/ChartsOfCharacteristicTypes/InheritedChart/InheritedChart.mdo")
        .replace("<typeExtension/>", &format!("{control}<typeExtension/>"));
    let mut files = vec![
        (
            ".project",
            include_str!("../fixtures/extension-adoption/edt/.project"),
        ),
        (
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n",
        ),
        ("src/Configuration/Configuration.mdo", &configuration),
        (
            "src/ChartsOfCharacteristicTypes/InheritedChart/InheritedChart.mdo",
            &chart,
        ),
    ];
    if let Some(module) = module {
        files.push((
            "src/ChartsOfCharacteristicTypes/InheritedChart/ManagerModule.bsl",
            module,
        ));
    }
    let entries = files.into_iter().map(|(path, text)| {
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
    });
    Project::from_tree(SourceTree::new(entries.collect()).unwrap()).unwrap()
}
