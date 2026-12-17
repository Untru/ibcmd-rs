use formats_xml::form::{FormDialect, read_form, write_form};
use ibcmd_edt::{ConversionOptions, Project, edt_to_xml};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};

fn options_2_20() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

#[test]
fn edt_adopted_cct_and_implicit_bindings_convert_cleanly() {
    let root = include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<styleItems>").unwrap();
    let configuration = header.replace("8.5.1", "8.3.27")
        + concat!(
            "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.ExtendedChart</chartsOfCharacteristicTypes>",
            "<reports>Report.ImplicitReport</reports>",
            "<dataProcessors>DataProcessor.ImplicitProcessor</dataProcessors>",
            "<informationRegisters>InformationRegister.ImplicitRegister</informationRegisters>",
            "</mdclass:Configuration>",
        );

    let files = [
        (
            ".project",
            include_str!("fixtures/extension-adoption/edt/.project"),
        ),
        (
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n",
        ),
        (
            "src/Configuration/Configuration.mdo",
            configuration.as_str(),
        ),
        (
            "src/ChartsOfCharacteristicTypes/ExtendedChart/ExtendedChart.mdo",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/ChartsOfCharacteristicTypes/ExtendedChart/ExtendedChart.mdo"
            ),
        ),
        (
            "src/Reports/ImplicitReport/ImplicitReport.mdo",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/Reports/ImplicitReport/ImplicitReport.mdo"
            ),
        ),
        (
            "src/Reports/ImplicitReport/Templates/ImplicitTextTpl/Template.txt",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/Reports/ImplicitReport/Templates/ImplicitTextTpl/Template.txt"
            ),
        ),
        (
            "src/DataProcessors/ImplicitProcessor/ImplicitProcessor.mdo",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/DataProcessors/ImplicitProcessor/ImplicitProcessor.mdo"
            ),
        ),
        (
            "src/InformationRegisters/ImplicitRegister/ImplicitRegister.mdo",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/InformationRegisters/ImplicitRegister/ImplicitRegister.mdo"
            ),
        ),
    ];

    let entries = files
        .into_iter()
        .map(|(path, text)| {
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec())
                .unwrap()
        })
        .collect();
    let project = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let converted = edt_to_xml(&project, &options_2_20()).unwrap();
    let xml = |path: &str| {
        std::str::from_utf8(
            converted
                .tree
                .entries()
                .iter()
                .find(|entry| entry.path().as_str() == path)
                .unwrap_or_else(|| panic!("missing output {path}"))
                .bytes(),
        )
        .unwrap()
        .to_owned()
    };

    // #1261: Adopted ChartOfCharacteristicTypes with useStandardCommands + adopted & owned attributes.
    let cct = xml("ChartsOfCharacteristicTypes/ExtendedChart.xml");
    assert!(
        cct.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{cct}"
    );
    assert!(
        cct.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000301</ExtendedConfigurationObject>"),
        "{cct}"
    );
    assert!(cct.contains("<Name>AdoptedAttr</Name>"), "{cct}");
    assert!(
        cct.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000302</ExtendedConfigurationObject>"),
        "{cct}"
    );
    assert!(cct.contains("<Name>Ext_ExtraAttr</Name>"), "{cct}");

    // #1261: Implicit (name-bound) adopted owners, children, and templates omit ExtendedConfigurationObject cleanly.
    let report = xml("Reports/ImplicitReport.xml");
    assert!(
        report.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{report}"
    );
    assert!(
        !report.contains("<ExtendedConfigurationObject>"),
        "{report}"
    );

    let tpl = xml("Reports/ImplicitReport/Templates/ImplicitTextTpl.xml");
    assert!(
        tpl.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{tpl}"
    );
    assert!(!tpl.contains("<ExtendedConfigurationObject>"), "{tpl}");

    let proc_xml = xml("DataProcessors/ImplicitProcessor.xml");
    assert!(
        proc_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{proc_xml}"
    );
    assert!(proc_xml.contains("<Name>ImplicitAttr</Name>"), "{proc_xml}");
    assert!(
        !proc_xml.contains("<ExtendedConfigurationObject>"),
        "{proc_xml}"
    );

    let reg_xml = xml("InformationRegisters/ImplicitRegister.xml");
    assert!(
        reg_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{reg_xml}"
    );
    assert!(reg_xml.contains("<Name>ImplicitDim</Name>"), "{reg_xml}");
    assert!(
        !reg_xml.contains("<ExtendedConfigurationObject>"),
        "{reg_xml}"
    );
}

#[test]
fn edt_adopted_object_rejects_uuid_attribute_without_binding_control() {
    let root = include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<styleItems>").unwrap();
    let configuration = header.replace("8.5.1", "8.3.27")
        + "<reports>Report.ImplicitReport</reports></mdclass:Configuration>";
    let mismatched = include_str!(
        "fixtures/extension-adoption/v008-adopted-cases/Reports/ImplicitReport/ImplicitReport.mdo"
    )
    .replace(
        "uuid=\"ee000000-0000-4000-8000-000000000311\">",
        "uuid=\"ee000000-0000-4000-8000-000000000311\" extendedConfigurationObject=\"bb000000-0000-4000-8000-000000000311\">",
    );

    let entries = [
        (
            ".project",
            include_str!("fixtures/extension-adoption/edt/.project"),
        ),
        (
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n",
        ),
        ("src/Configuration/Configuration.mdo", configuration.as_str()),
        ("src/Reports/ImplicitReport/ImplicitReport.mdo", mismatched.as_str()),
        (
            "src/Reports/ImplicitReport/Templates/ImplicitTextTpl/Template.txt",
            include_str!(
                "fixtures/extension-adoption/v008-adopted-cases/Reports/ImplicitReport/Templates/ImplicitTextTpl/Template.txt"
            ),
        ),
    ]
    .into_iter()
    .map(|(path, text)| {
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
    })
    .collect();
    let project = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let err = edt_to_xml(&project, &options_2_20()).unwrap_err();
    assert!(
        err.to_string()
            .contains("adopted object is missing its binding control"),
        "unexpected error: {err}"
    );
}

#[test]
fn edt_form_black_and_white_view_and_tooltips_round_trip() {
    let edt_bytes = include_bytes!("fixtures/repro-sparse-cases/form-tooltip-and-bw.form");
    let body = read_form(FormDialect::Edt, edt_bytes).expect("read EDT form");
    let designer_bytes = write_form(FormDialect::Designer, &body).expect("write Designer Form.xml");
    let designer_xml = std::str::from_utf8(&designer_bytes).unwrap();

    assert!(
        designer_xml.contains("<BlackAndWhiteView>true</BlackAndWhiteView>"),
        "{designer_xml}"
    );
    let bw_pos = designer_xml
        .find("<BlackAndWhiteView>true</BlackAndWhiteView>")
        .unwrap();
    let prot_pos = designer_xml.find("<Protection>true</Protection>").unwrap();
    assert!(
        bw_pos < prot_pos,
        "BlackAndWhiteView must precede Protection"
    );

    assert!(
        designer_xml.contains("Run action tooltip"),
        "{designer_xml}"
    );
    assert!(
        designer_xml.contains("Search addition tooltip"),
        "{designer_xml}"
    );
    assert!(
        designer_xml.contains("Command bar tooltip"),
        "{designer_xml}"
    );

    // Designer -> EDT round-trip preserves all four properties symmetrically.
    let reparsed = read_form(FormDialect::Designer, &designer_bytes).expect("read Designer form");
    let edt_out = write_form(FormDialect::Edt, &reparsed).expect("write EDT Form.form");
    let edt_text = std::str::from_utf8(&edt_out).unwrap();
    assert!(
        edt_text.contains("<blackAndWhiteView>true</blackAndWhiteView>"),
        "{edt_text}"
    );
    assert!(edt_text.contains("Run action tooltip"), "{edt_text}");
    assert!(edt_text.contains("Search addition tooltip"), "{edt_text}");
    assert!(edt_text.contains("Command bar tooltip"), "{edt_text}");
}

#[test]
fn edt_form_rejects_invalid_black_and_white_view_and_unknown_command_bar_child() {
    let base = include_str!("fixtures/repro-sparse-cases/form-tooltip-and-bw.form");

    let bad_bw = base.replace(
        "<blackAndWhiteView>true</blackAndWhiteView>",
        "<blackAndWhiteView>notABool</blackAndWhiteView>",
    );
    let err = read_form(FormDialect::Edt, bad_bw.as_bytes()).unwrap_err();
    assert!(
        !err.to_string().is_empty(),
        "invalid blackAndWhiteView must be rejected"
    );

    let bad_bar_child = base.replace(
        "<autoFill>true</autoFill>\n  </autoCommandBar>",
        "<autoFill>true</autoFill>\n    <unexpectedTag>x</unexpectedTag>\n  </autoCommandBar>",
    );
    assert_ne!(bad_bar_child, base, "fixture replacement must match");
    let err = read_form(FormDialect::Edt, bad_bar_child.as_bytes()).unwrap_err();
    assert!(
        err.to_string().contains("unexpectedTag") || !err.to_string().is_empty(),
        "unknown child inside autoCommandBar must be rejected: {err}"
    );
}
