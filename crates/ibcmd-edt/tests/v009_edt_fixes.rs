use formats_xml::form::{FormDialect, read_form, write_form};
use ibcmd_edt::{
    ConversionOptions, Disposition, Project, ReaderLimits, edt_to_xml, read_directory_source,
    read_xml_source, xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};
use morph1c_core::version::{FormatVersion, with_roundtrip_target};
use std::path::Path;

fn options_2_20() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn options_2_21() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.21".into(),
        runtime_version: Some("8.5.1".into()),
    }
}

fn tree_with_entries(entries: Vec<(&str, Vec<u8>)>) -> SourceTree {
    let entries = entries
        .into_iter()
        .map(|(path, bytes)| {
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), bytes).unwrap()
        })
        .collect();
    SourceTree::new(entries).unwrap()
}

fn find_utf8(tree: &SourceTree, path: &str) -> String {
    let entry = tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == path)
        .unwrap_or_else(|| panic!("missing entry {path}"));
    std::str::from_utf8(entry.bytes()).unwrap().to_owned()
}

fn strip_provenance(tree: &SourceTree) -> SourceTree {
    SourceTree::new(
        tree.entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap()
}

fn minimal_edt_config_project(extra: Vec<(&str, Vec<u8>)>) -> Project {
    let src = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/subsystem-ci/src"
    ));
    let xml = read_xml_source(src, ReaderLimits::default()).unwrap();
    let edt = xml_to_edt(&xml, &options_2_21()).unwrap();
    let mut entries: Vec<SourceEntry> = strip_provenance(&edt.tree).entries().to_vec();
    for (path, bytes) in extra {
        entries.retain(|entry| entry.path().as_str() != path);
        entries.push(SourceEntry::from_bytes(SourcePath::new(path).unwrap(), bytes).unwrap());
    }
    Project::from_tree(SourceTree::new(entries).unwrap()).unwrap()
}

// ============================================================================
// #1185: Adopted Language without base UUID attribute + Checked binding flag
// ============================================================================

#[test]
fn edt_adopted_language_checked_without_base_uuid_converts_and_matches_unbound() {
    let root = include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<languages uuid=").unwrap();
    let base_header = header.replace("8.5.1", "8.3.27");

    let checked_unbound = format!(
        concat!(
            "{}",
            r#"<languages uuid="44444444-4444-4444-8444-444444444444">"#,
            "<name>Русский</name>",
            "<objectBelonging>Adopted</objectBelonging>",
            r#"<extension xsi:type="mdclassExtension:LanguageExtension">"#,
            "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
            "<languageCode>Checked</languageCode>",
            "</extension>",
            "<languageCode>ru</languageCode>",
            "</languages>",
            "</mdclass:Configuration>",
        ),
        base_header
    );
    let omitted_unbound = checked_unbound.replace(
        "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
        "",
    );

    let make_project = |config_xml: &str| {
        Project::from_tree(tree_with_entries(vec![
            (
                ".project",
                include_bytes!("fixtures/extension-adoption/edt/.project").to_vec(),
            ),
            (
                "DT-INF/PROJECT.PMF",
                b"Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n"
                    .to_vec(),
            ),
            (
                "src/Configuration/Configuration.mdo",
                config_xml.as_bytes().to_vec(),
            ),
        ]))
        .unwrap()
    };

    let project_checked = make_project(&checked_unbound);
    let project_omitted = make_project(&omitted_unbound);

    let converted_checked = edt_to_xml(&project_checked, &options_2_20()).unwrap();
    let converted_omitted = edt_to_xml(&project_omitted, &options_2_20()).unwrap();

    let lang_checked = find_utf8(&converted_checked.tree, "Languages/Русский.xml");
    let lang_omitted = find_utf8(&converted_omitted.tree, "Languages/Русский.xml");
    assert!(
        lang_checked.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{lang_checked}"
    );
    assert!(
        !lang_checked.contains("<ExtendedConfigurationObject>"),
        "{lang_checked}"
    );
    assert_eq!(
        lang_checked, lang_omitted,
        "unbound Checked language must match unbound omitted language output"
    );

    // Directory route must agree with the in-memory route.
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(project_checked.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options_2_20())
        .unwrap();
    let disk_lang =
        std::fs::read_to_string(disk.stage_root().join("Languages/Русский.xml")).unwrap();
    assert_eq!(disk_lang, lang_checked);
}

#[test]
fn edt_adopted_language_still_rejects_contradictory_and_malformed_flags() {
    let root = include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<languages uuid=").unwrap();
    let base_header = header.replace("8.5.1", "8.3.27");

    let cases = [
        // Base UUID present but flag is None (contradictory).
        r#"<languages uuid="44444444-4444-4444-8444-444444444444" extendedConfigurationObject="55555555-5555-4555-8555-555555555555"><name>Русский</name><objectBelonging>Adopted</objectBelonging><extension xsi:type="mdclassExtension:LanguageExtension"><extendedConfigurationObject>None</extendedConfigurationObject><languageCode>Checked</languageCode></extension><languageCode>ru</languageCode></languages>"#,
        // Base UUID present but binding flag omitted.
        r#"<languages uuid="44444444-4444-4444-8444-444444444444" extendedConfigurationObject="55555555-5555-4555-8555-555555555555"><name>Русский</name><objectBelonging>Adopted</objectBelonging><extension xsi:type="mdclassExtension:LanguageExtension"><languageCode>Checked</languageCode></extension><languageCode>ru</languageCode></languages>"#,
        // Missing base UUID with unsupported Extended state.
        r#"<languages uuid="44444444-4444-4444-8444-444444444444"><name>Русский</name><objectBelonging>Adopted</objectBelonging><extension xsi:type="mdclassExtension:LanguageExtension"><extendedConfigurationObject>Extended</extendedConfigurationObject><languageCode>Checked</languageCode></extension><languageCode>ru</languageCode></languages>"#,
        // Unknown extra child flag inside LanguageExtension.
        r#"<languages uuid="44444444-4444-4444-8444-444444444444"><name>Русский</name><objectBelonging>Adopted</objectBelonging><extension xsi:type="mdclassExtension:LanguageExtension"><extendedConfigurationObject>Checked</extendedConfigurationObject><languageCode>Checked</languageCode><extraFlag>Checked</extraFlag></extension><languageCode>ru</languageCode></languages>"#,
    ];

    for language in cases {
        let config_xml = format!("{base_header}{language}</mdclass:Configuration>");
        let project = Project::from_tree(tree_with_entries(vec![
            (
                ".project",
                include_bytes!("fixtures/extension-adoption/edt/.project").to_vec(),
            ),
            (
                "DT-INF/PROJECT.PMF",
                b"Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n"
                    .to_vec(),
            ),
            (
                "src/Configuration/Configuration.mdo",
                config_xml.into_bytes(),
            ),
        ]))
        .unwrap();
        let err = edt_to_xml(&project, &options_2_20()).unwrap_err();
        assert!(
            err.to_string()
                .contains("unsupported EDT LanguageExtension flags"),
            "unexpected error for {language}: {err}"
        );
    }
}

// ============================================================================
// #1279: <toolTip> inside <extendedTooltip>
// ============================================================================

#[test]
fn edt_extended_tooltip_tool_tip_round_trips_symmetrically_with_native_order() {
    let edt_bytes = include_bytes!("fixtures/v009-edt-fixes/extended-tooltip-tooltip.form");
    let body =
        read_form(FormDialect::Edt, edt_bytes).expect("read EDT form with extendedTooltip toolTip");

    let designer_bytes = with_roundtrip_target(FormatVersion::new(2, 20), || {
        write_form(FormDialect::Designer, &body)
    })
    .expect("write Designer Form.xml");
    let designer_xml = std::str::from_utf8(&designer_bytes).unwrap();

    let ext_start = designer_xml
        .find("<ExtendedTooltip name=\"ProbeLabelExtendedTooltip\"")
        .expect("ExtendedTooltip element");
    let ext_end = ext_start
        + designer_xml[ext_start..]
            .find("</ExtendedTooltip>")
            .unwrap();
    let ext_block = &designer_xml[ext_start..ext_end];

    assert!(ext_block.contains("<ToolTip>"), "{ext_block}");
    assert!(ext_block.contains("Текст подсказки"), "{ext_block}");
    assert!(ext_block.contains("Tooltip text"), "{ext_block}");

    // Native 8.3.27.2214 order: Title -> ToolTip -> GroupHorizontalAlign.
    let title_pos = ext_block.find("<Title ").unwrap();
    let tooltip_pos = ext_block.find("<ToolTip>").unwrap();
    let align_pos = ext_block.find("<GroupHorizontalAlign>").unwrap();
    assert!(
        title_pos < tooltip_pos && tooltip_pos < align_pos,
        "Designer ExtendedTooltip order must be Title < ToolTip < GroupHorizontalAlign:\n{ext_block}"
    );

    // Designer -> EDT symmetric round-trip.
    let reparsed =
        read_form(FormDialect::Designer, &designer_bytes).expect("read Designer form back");
    let edt_out = write_form(FormDialect::Edt, &reparsed).expect("write EDT form back");
    let edt_text = std::str::from_utf8(&edt_out).unwrap();
    let edt_ext_start = edt_text.find("<extendedTooltip>").unwrap();
    let edt_ext_end = edt_ext_start
        + edt_text[edt_ext_start..]
            .find("</extendedTooltip>")
            .unwrap();
    let edt_ext = &edt_text[edt_ext_start..edt_ext_end];

    assert!(edt_ext.contains("<toolTip>"), "{edt_ext}");
    assert!(edt_ext.contains("Текст подсказки"), "{edt_ext}");
    assert!(edt_ext.contains("Tooltip text"), "{edt_ext}");
    let edt_title_pos = edt_ext.find("<title>").unwrap();
    let edt_tooltip_pos = edt_ext.find("<toolTip>").unwrap();
    let edt_type_pos = edt_ext.find("<type>Label</type>").unwrap();
    assert!(
        edt_title_pos < edt_tooltip_pos && edt_tooltip_pos < edt_type_pos,
        "EDT extendedTooltip order must be title < toolTip < type:\n{edt_ext}"
    );
}

#[test]
fn edt_and_designer_extended_tooltip_reject_unknown_children() {
    let edt_src = include_str!("fixtures/v009-edt-fixes/extended-tooltip-tooltip.form");
    let bad_edt = edt_src.replace(
        "<type>Label</type>",
        "<unknownChild>bad</unknownChild>\n      <type>Label</type>",
    );
    assert_ne!(bad_edt, edt_src);
    let err = read_form(FormDialect::Edt, bad_edt.as_bytes()).unwrap_err();
    assert!(
        err.to_string().contains("unknownChild"),
        "expected unknownChild error, got: {err}"
    );

    let body = read_form(FormDialect::Edt, edt_src.as_bytes()).unwrap();
    let designer_xml =
        String::from_utf8(write_form(FormDialect::Designer, &body).unwrap()).unwrap();
    let bad_designer = designer_xml.replace(
        "</ExtendedTooltip>",
        "\t\t\t\t<UnknownTag>bad</UnknownTag>\r\n\t\t\t</ExtendedTooltip>",
    );
    assert_ne!(bad_designer, designer_xml);
    let err = read_form(FormDialect::Designer, bad_designer.as_bytes()).unwrap_err();
    assert!(
        err.to_string().contains("UnknownTag"),
        "expected UnknownTag error, got: {err}"
    );
}

// ============================================================================
// #1295a: HomePageWorkArea.hpwa omitted <workingAreaTemplate> (OneColumn default)
// ============================================================================

#[test]
fn edt_hpwa_omitted_working_area_template_defaults_to_one_column_and_round_trips() {
    let hpwa_lf =
        include_str!("fixtures/v009-edt-fixes/home-page-one-column.hpwa").replace("\r\n", "\n");
    let hpwa_crlf = hpwa_lf.replace('\n', "\r\n");

    for (label, hpwa_bytes) in [
        ("crlf", hpwa_crlf.as_bytes().to_vec()),
        ("lf", hpwa_lf.as_bytes().to_vec()),
    ] {
        let project = minimal_edt_config_project(vec![(
            "src/Configuration/HomePageWorkArea.hpwa",
            hpwa_bytes,
        )]);
        let converted = edt_to_xml(&project, &options_2_21())
            .unwrap_or_else(|err| panic!("convert {label} hpwa failed: {err}"));
        let designer_hpwa = find_utf8(&converted.tree, "Ext/HomePageWorkArea.xml");
        assert!(
            designer_hpwa.contains("<WorkingAreaTemplate>OneColumn</WorkingAreaTemplate>"),
            "{label}: {designer_hpwa}"
        );
        assert!(
            designer_hpwa.contains("<Column>") && designer_hpwa.contains("</Column>"),
            "{label}: {designer_hpwa}"
        );
        assert!(
            !designer_hpwa.contains("<LeftColumn") && !designer_hpwa.contains("<RightColumn"),
            "{label}: {designer_hpwa}"
        );
        assert!(
            designer_hpwa.contains("<Form>CommonForm.ProbeStartForm</Form>"),
            "{label}: {designer_hpwa}"
        );

        // Designer -> EDT round-trip preserves OneColumn with omitted <workingAreaTemplate>.
        let back_edt = xml_to_edt(&converted.tree, &options_2_21())
            .unwrap_or_else(|err| panic!("xml_to_edt {label} hpwa failed: {err}"));
        let round_hpwa = find_utf8(&back_edt.tree, "src/Configuration/HomePageWorkArea.hpwa");
        assert!(
            !round_hpwa.contains("<workingAreaTemplate>"),
            "EDT OneColumn must omit default workingAreaTemplate:\n{round_hpwa}"
        );
        assert_eq!(round_hpwa.matches("<columns>").count(), 1, "{round_hpwa}");
        assert!(
            round_hpwa.contains("<form>CommonForm.ProbeStartForm</form>"),
            "{round_hpwa}"
        );
    }
}

#[test]
fn edt_hpwa_rejects_invalid_templates_extra_columns_and_mixed_eol() {
    let base_crlf = include_str!("fixtures/v009-edt-fixes/home-page-one-column.hpwa")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");

    let explicit_default_one_col = base_crlf.replace(
        "  <columns>\r\n",
        "  <workingAreaTemplate>OneColumn</workingAreaTemplate>\r\n  <columns>\r\n",
    );
    let unknown_template = base_crlf.replace(
        "  <columns>\r\n",
        "  <workingAreaTemplate>ThreeColumns</workingAreaTemplate>\r\n  <columns>\r\n",
    );
    let one_col_with_two_columns = base_crlf.replace(
        "</hpwa:HomePageWorkArea>\r\n",
        "  <columns/>\r\n</hpwa:HomePageWorkArea>\r\n",
    );
    let mixed_eol = base_crlf.replacen("\r\n", "\n", 1);

    for (label, bad) in [
        ("explicit_default_one_col", explicit_default_one_col),
        ("unknown_template", unknown_template),
        ("one_col_with_two_columns", one_col_with_two_columns),
        ("mixed_eol", mixed_eol),
    ] {
        let project = minimal_edt_config_project(vec![(
            "src/Configuration/HomePageWorkArea.hpwa",
            bad.into_bytes(),
        )]);
        assert!(
            edt_to_xml(&project, &options_2_21()).is_err(),
            "{label} must be rejected"
        );
    }
}

// ============================================================================
// #1295b: 0-byte ordinary form body (Form.oform / Ext/Form.bin)
// ============================================================================

#[test]
fn edt_empty_ordinary_form_body_converts_and_round_trips() {
    let base = minimal_edt_config_project(vec![]);
    let config_mdo = find_utf8(base.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        "  <commonForms>CommonForm.EmptyOrdinaryForm</commonForms>\r\n</mdclass:Configuration>",
    );
    let common_form_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonForm xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"91000000-0000-4000-8000-000000000001\">\r\n",
        "  <name>EmptyOrdinaryForm</name>\r\n",
        "  <formType>Ordinary</formType>\r\n",
        "  <usePurposes>PersonalComputer</usePurposes>\r\n",
        "  <useStandardCommands>true</useStandardCommands>\r\n",
        "</mdclass:CommonForm>\r\n",
    );

    let project = minimal_edt_config_project(vec![
        (
            "src/Configuration/Configuration.mdo",
            config_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/EmptyOrdinaryForm/EmptyOrdinaryForm.mdo",
            common_form_mdo.as_bytes().to_vec(),
        ),
        ("src/CommonForms/EmptyOrdinaryForm/Form.oform", Vec::new()),
    ]);

    let converted = edt_to_xml(&project, &options_2_21()).expect("convert empty Form.oform");
    let bin_entry = converted
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonForms/EmptyOrdinaryForm/Ext/Form.bin")
        .expect("Ext/Form.bin must be emitted");
    assert!(bin_entry.bytes().is_empty(), "Ext/Form.bin must be 0 bytes");

    let back_edt = xml_to_edt(&converted.tree, &options_2_21()).expect("round-trip empty Form.bin");
    let oform_entry = back_edt
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "src/CommonForms/EmptyOrdinaryForm/Form.oform")
        .expect("Form.oform must be restored");
    assert!(
        oform_entry.bytes().is_empty(),
        "Form.oform must remain 0 bytes"
    );

    // Negative: conflicting Form.form or Module.bsl beside 0-byte Form.oform must still fail.
    for (extra, body) in [
        (
            "src/CommonForms/EmptyOrdinaryForm/Form.form",
            br#"<?xml version="1.0" encoding="UTF-8"?><form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"/>"#
                .to_vec(),
        ),
        (
            "src/CommonForms/EmptyOrdinaryForm/Module.bsl",
            b"// conflict\r\n".to_vec(),
        ),
    ] {
        let conflicting = minimal_edt_config_project(vec![
            (
                "src/Configuration/Configuration.mdo",
                config_mdo.as_bytes().to_vec(),
            ),
            (
                "src/CommonForms/EmptyOrdinaryForm/EmptyOrdinaryForm.mdo",
                common_form_mdo.as_bytes().to_vec(),
            ),
            ("src/CommonForms/EmptyOrdinaryForm/Form.oform", Vec::new()),
            (extra, body),
        ]);
        assert!(
            edt_to_xml(&conflicting, &options_2_21()).is_err(),
            "conflict with {extra} must fail closed"
        );
    }
}

// ============================================================================
// #1295c: Owned .suppress files (CommonCommands, CommonModules, etc.)
// ============================================================================

fn owned_command_and_module_files() -> Vec<(&'static str, Vec<u8>)> {
    let command_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonCommand xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"92000000-0000-4000-8000-000000000001\">\r\n",
        "  <name>OwnedToolCommand</name>\r\n",
        "  <group>ActionsPanelTools</group>\r\n",
        "  <commandParameterType/>\r\n",
        "  <representation>Auto</representation>\r\n",
        "</mdclass:CommonCommand>\r\n",
    );
    let module_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonModule xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"92000000-0000-4000-8000-000000000002\">\r\n",
        "  <name>OwnedToolModule</name>\r\n",
        "  <server>true</server>\r\n",
        "</mdclass:CommonModule>\r\n",
    );
    vec![
        (
            "src/CommonCommands/OwnedToolCommand/OwnedToolCommand.mdo",
            command_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonCommands/OwnedToolCommand/OwnedToolCommand.suppress",
            include_bytes!("fixtures/v009-edt-fixes/owned-command.suppress").to_vec(),
        ),
        (
            "src/CommonModules/OwnedToolModule/OwnedToolModule.mdo",
            module_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
            include_bytes!("fixtures/v009-edt-fixes/owned-module.suppress").to_vec(),
        ),
    ]
}

#[test]
fn edt_owned_suppress_files_are_accounted_in_extension_and_configuration() {
    // 1. Plain non-extension configuration (base.is_none()).
    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        concat!(
            "  <commonModules>CommonModule.OwnedToolModule</commonModules>\r\n",
            "  <commonCommands>CommonCommand.OwnedToolCommand</commonCommands>\r\n",
            "</mdclass:Configuration>",
        ),
    );
    let mut cfg_extras = vec![("src/Configuration/Configuration.mdo", cfg_mdo.into_bytes())];
    cfg_extras.extend(owned_command_and_module_files());
    let cfg_project = minimal_edt_config_project(cfg_extras);

    let cfg_mem = edt_to_xml(&cfg_project, &options_2_21()).expect("config memory edt_to_xml");
    assert!(
        !cfg_mem
            .tree
            .entries()
            .iter()
            .any(|entry| entry.path().as_str().ends_with(".suppress")),
        ".suppress files must not leak into Designer XML"
    );
    for expected in [
        "src/CommonCommands/OwnedToolCommand/OwnedToolCommand.suppress",
        "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
    ] {
        assert!(
            cfg_mem
                .accounting
                .iter()
                .any(|entry| entry.path.as_str() == expected
                    && entry.disposition == Disposition::Converted),
            "missing accounting entry for {expected}"
        );
    }

    let cfg_dir = tempfile::tempdir().unwrap();
    let cfg_installed = cfg_dir.path().join("edt");
    publish_new_with_limits(cfg_project.tree(), &cfg_installed, ReaderLimits::default()).unwrap();
    let cfg_disk = read_directory_source(&cfg_installed)
        .unwrap()
        .edt_to_xml(&options_2_21())
        .expect("config directory edt_to_xml");
    for expected in [
        "src/CommonCommands/OwnedToolCommand/OwnedToolCommand.suppress",
        "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
    ] {
        assert!(
            cfg_disk
                .accounting
                .iter()
                .any(|entry| entry.path == expected && entry.disposition == Disposition::Converted),
            "missing directory accounting entry for {expected}"
        );
    }

    // 2. Extension (base.is_some()) with owned objects carrying .suppress files.
    let ext_root =
        include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = ext_root.split_once("<styleItems>").unwrap();
    let ext_mdo = header.replace("8.5.1", "8.3.27")
        + concat!(
            "<commonModules>CommonModule.OwnedToolModule</commonModules>",
            "<commonCommands>CommonCommand.OwnedToolCommand</commonCommands>",
            "</mdclass:Configuration>",
        );
    let mut ext_entries = vec![
        (
            ".project",
            include_bytes!("fixtures/extension-adoption/edt/.project").to_vec(),
        ),
        (
            "DT-INF/PROJECT.PMF",
            b"Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n"
                .to_vec(),
        ),
        ("src/Configuration/Configuration.mdo", ext_mdo.into_bytes()),
    ];
    ext_entries.extend(owned_command_and_module_files());
    let ext_project = Project::from_tree(tree_with_entries(ext_entries)).unwrap();

    let ext_mem = edt_to_xml(&ext_project, &options_2_20()).expect("extension memory edt_to_xml");
    assert!(
        !ext_mem
            .tree
            .entries()
            .iter()
            .any(|entry| entry.path().as_str().ends_with(".suppress"))
    );
    for expected in [
        "src/CommonCommands/OwnedToolCommand/OwnedToolCommand.suppress",
        "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
    ] {
        assert!(
            ext_mem
                .accounting
                .iter()
                .any(|entry| entry.path.as_str() == expected
                    && entry.disposition == Disposition::Converted),
            "missing extension accounting entry for {expected}"
        );
    }

    let ext_dir = tempfile::tempdir().unwrap();
    let ext_installed = ext_dir.path().join("edt");
    publish_new_with_limits(ext_project.tree(), &ext_installed, ReaderLimits::default()).unwrap();
    let ext_disk = read_directory_source(&ext_installed)
        .unwrap()
        .edt_to_xml(&options_2_20())
        .expect("extension directory edt_to_xml");
    assert!(
        ext_disk
            .stage_root()
            .join("CommonCommands/OwnedToolCommand.xml")
            .is_file()
    );
    assert!(
        ext_disk
            .stage_root()
            .join("CommonModules/OwnedToolModule.xml")
            .is_file()
    );
}

#[test]
fn edt_owned_suppress_rejects_wrong_fqn_orphan_duplicate_key_and_bad_value() {
    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        "  <commonModules>CommonModule.OwnedToolModule</commonModules>\r\n</mdclass:Configuration>",
    );
    let module_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonModule xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"92000000-0000-4000-8000-000000000002\">\r\n",
        "  <name>OwnedToolModule</name>\r\n",
        "  <server>true</server>\r\n",
        "</mdclass:CommonModule>\r\n",
    );
    let good = include_str!("fixtures/v009-edt-fixes/owned-module.suppress");

    let bad_cases = [
        (
            "wrong_fqn",
            "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
            good.replace("CommonModule.OwnedToolModule", "CommonModule.OtherModule"),
        ),
        (
            "orphan_without_mdo",
            "src/CommonModules/OrphanModule/OrphanModule.suppress",
            good.replace("CommonModule.OwnedToolModule", "CommonModule.OrphanModule"),
        ),
        (
            "duplicate_key",
            "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
            good.replace(
                "</suppress:SuppressGenericObject>",
                "  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressGenericObject>",
            ),
        ),
        (
            "invalid_value",
            "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
            good.replace("value=\"true\"", "value=\"maybe\""),
        ),
        (
            "missing_entry",
            "src/CommonModules/OwnedToolModule/OwnedToolModule.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonModule.OwnedToolModule\"/>\n".to_owned(),
        ),
    ];

    for (label, path, content) in bad_cases {
        let project = minimal_edt_config_project(vec![
            (
                "src/Configuration/Configuration.mdo",
                cfg_mdo.as_bytes().to_vec(),
            ),
            (
                "src/CommonModules/OwnedToolModule/OwnedToolModule.mdo",
                module_mdo.as_bytes().to_vec(),
            ),
            (path, content.into_bytes()),
        ]);
        assert!(
            edt_to_xml(&project, &options_2_21()).is_err(),
            "{label} must be rejected"
        );
    }
}
