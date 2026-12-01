use ibcmd_edt::{
    TranslationResourceKind, TranslationSourceFormat, translation_resource, translation_resources,
};
use ibcmd_xml::source_tree::SourcePath;

#[test]
fn equivalent_resources_share_a_dictionary_path() {
    let paths = [
        (
            "src/Configuration/Configuration.mdo",
            "Configuration.xml",
            "Configuration/Configuration",
        ),
        (
            "src/Configuration/ManagedApplicationModule.bsl",
            "Ext/ManagedApplicationModule.bsl",
            "Configuration/ManagedApplicationModule",
        ),
        (
            "src/CommonModules/OrderLabels/OrderLabels.mdo",
            "CommonModules/OrderLabels.xml",
            "CommonModules/OrderLabels/OrderLabels",
        ),
        (
            "src/CommonModules/OrderLabels/Module.bsl",
            "CommonModules/OrderLabels/Ext/Module.bsl",
            "CommonModules/OrderLabels/Module",
        ),
        (
            "src/CommonForms/Диалог/Диалог.mdo",
            "CommonForms/Диалог.xml",
            "CommonForms/Диалог/Диалог",
        ),
        (
            "src/CommonForms/Диалог/Form.form",
            "CommonForms/Диалог/Ext/Form.xml",
            "CommonForms/Диалог/Form",
        ),
        (
            "src/CommonForms/Диалог/Module.bsl",
            "CommonForms/Диалог/Ext/Form/Module.bsl",
            "CommonForms/Диалог/Module",
        ),
        (
            "src/Catalogs/Orders/Forms/Details/Form.form",
            "Catalogs/Orders/Forms/Details/Ext/Form.xml",
            "Catalogs/Orders/Forms/Details/Form",
        ),
        (
            "src/Catalogs/Orders/Forms/Details/Module.bsl",
            "Catalogs/Orders/Forms/Details/Ext/Form/Module.bsl",
            "Catalogs/Orders/Forms/Details/Module",
        ),
        (
            "src/Catalogs/Orders/Commands/Print/CommandModule.bsl",
            "Catalogs/Orders/Commands/Print/Ext/CommandModule.bsl",
            "Catalogs/Orders/Commands/Print/CommandModule",
        ),
        (
            "src/Catalogs/Orders/ObjectModule.bsl",
            "Catalogs/Orders/Ext/ObjectModule.bsl",
            "Catalogs/Orders/ObjectModule",
        ),
        (
            "src/CommonCommands/Print/CommandModule.bsl",
            "CommonCommands/Print/Ext/CommandModule.bsl",
            "CommonCommands/Print/CommandModule",
        ),
    ];
    for (edt, xml, expected) in paths {
        let edt_path = SourcePath::new(edt).unwrap();
        let xml_path = SourcePath::new(xml).unwrap();
        let edt_resource = translation_resource(TranslationSourceFormat::Edt, "Main", &edt_path)
            .unwrap()
            .unwrap();
        let xml_resource =
            translation_resource(TranslationSourceFormat::DesignerXml, "Main", &xml_path)
                .unwrap()
                .unwrap();
        assert_eq!(edt_resource, xml_resource, "resource differs for {edt}");
        assert_eq!(edt_resource.dictionary_path.as_str(), expected);
    }
}

#[test]
fn equal_form_names_are_scoped_by_object_and_project() {
    let first = SourcePath::new("Catalogs/Orders/Forms/Details/Ext/Form.xml").unwrap();
    let second = SourcePath::new("Catalogs/Shipments/Forms/Details/Ext/Form.xml").unwrap();
    let format = TranslationSourceFormat::DesignerXml;
    let resources = translation_resources(format, "Main", [&first, &second]).unwrap();
    assert_eq!(resources.len(), 2);

    let base = translation_resource(format, "Main", &first)
        .unwrap()
        .unwrap();
    let ext = translation_resource(format, "SalesExtension", &first)
        .unwrap()
        .unwrap();
    assert_ne!(base, ext);
    assert_eq!(base.kind, TranslationResourceKind::Form);
    assert_eq!(base.dictionary_path, ext.dictionary_path);
    assert_eq!(resources.get(&base), Some(&first));
}

#[test]
fn nested_subsystem_descriptors_keep_their_ancestry_in_both_formats() {
    let expected = [
        "Subsystems/Orders/Orders",
        "Subsystems/Orders/Subsystems/Shared/Shared",
        "Subsystems/Orders/Subsystems/Shared/Subsystems/Nested/Nested",
        "Subsystems/Shipments/Subsystems/Shared/Shared",
    ];
    for format in [
        TranslationSourceFormat::Edt,
        TranslationSourceFormat::DesignerXml,
    ] {
        let sources = expected.map(|resource| {
            let path = match format {
                TranslationSourceFormat::Edt => format!("src/{resource}.mdo"),
                TranslationSourceFormat::DesignerXml => {
                    let (descriptor, _) = resource.rsplit_once('/').unwrap();
                    format!("{descriptor}.xml")
                }
            };
            SourcePath::new(path).unwrap()
        });
        let mapped = translation_resources(format, "Main", &sources).unwrap();
        assert_eq!(mapped.len(), expected.len());
        let actual = mapped
            .keys()
            .map(|resource| {
                assert_eq!(resource.kind, TranslationResourceKind::Metadata);
                assert_eq!(resource.key_prefix, None);
                resource.dictionary_path.as_str()
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}

#[test]
fn witnessed_service_and_bot_module_slots_match_between_formats() {
    for collection in ["HTTPServices", "WebServices", "IntegrationServices", "Bots"] {
        let dictionary_path = format!("{collection}/Endpoint/Module");
        let edt = SourcePath::new(format!("src/{dictionary_path}.bsl")).unwrap();
        let xml = SourcePath::new(format!("{collection}/Endpoint/Ext/Module.bsl")).unwrap();
        let edt = translation_resource(TranslationSourceFormat::Edt, "Main", &edt)
            .unwrap()
            .unwrap();
        let xml = translation_resource(TranslationSourceFormat::DesignerXml, "Main", &xml)
            .unwrap()
            .unwrap();
        assert_eq!(edt, xml);
        assert_eq!(edt.kind, TranslationResourceKind::Module);
        assert_eq!(edt.dictionary_path.as_str(), dictionary_path);
    }
}

#[test]
fn nested_designer_descriptor_contributes_to_its_parent_dictionary() {
    let format = TranslationSourceFormat::DesignerXml;
    let parent = SourcePath::new("Catalogs/Orders.xml").unwrap();
    let form = SourcePath::new("Catalogs/Orders/Forms/Details.xml").unwrap();
    let body = SourcePath::new("Catalogs/Orders/Forms/Details/Ext/Form.xml").unwrap();
    let all = translation_resources(format, "Main", [&parent, &form, &body]).unwrap();
    assert_eq!(all.len(), 3);
    let descriptor = translation_resource(format, "Main", &form)
        .unwrap()
        .unwrap();
    let edt = SourcePath::new("src/Catalogs/Orders/Orders.mdo").unwrap();
    let edt = translation_resource(TranslationSourceFormat::Edt, "Main", &edt)
        .unwrap()
        .unwrap();
    assert_eq!(descriptor.dictionary_path, edt.dictionary_path);
    assert_eq!(descriptor.key_prefix.as_deref(), Some("Form.Details"));
    assert_eq!(all[&descriptor], form);
    assert_eq!(edt.key_prefix, None);
}

#[test]
fn designer_root_modules_require_the_root_ext_directory() {
    let first = SourcePath::new("Ext/ManagedApplicationModule.bsl").unwrap();
    let alias = SourcePath::new("Configuration/Ext/ManagedApplicationModule.bsl").unwrap();
    let resources = translation_resources(
        TranslationSourceFormat::DesignerXml,
        "Main",
        [&first, &alias],
    )
    .unwrap();
    assert_eq!(resources.values().collect::<Vec<_>>(), [&first]);
}

#[test]
fn unrelated_source_files_and_unsupported_layouts_are_not_dictionary_contexts() {
    let paths = [
        (TranslationSourceFormat::Edt, "DT-INF/PROJECT.PMF"),
        (TranslationSourceFormat::Edt, "src/Ext/Marker/Marker.mdo"),
        (TranslationSourceFormat::DesignerXml, "ConfigDumpInfo.xml"),
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders/Forms/Details/Ext/Module.bsl",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders/Ext/UnknownModule.bsl",
        ),
        (
            TranslationSourceFormat::Edt,
            "src/Catalogs/Orders/Module.bsl",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders/Ext/Module.bsl",
        ),
    ];
    for (format, path) in paths {
        let source = SourcePath::new(path).unwrap();
        assert_eq!(
            translation_resource(format, "Main", &source).unwrap(),
            None,
            "{path}"
        );
    }
}
