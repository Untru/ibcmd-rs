use ibcmd_edt::TranslationSourceFormat;
use ibcmd_translation::{
    DictionaryProject, Domain, InterfacePart, InterfaceSelection, KeyCase, PreviewOptions,
    PreviewStatus, Storage, preview, preview_interface,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn entry(relative: &str, content: &str) -> SourceEntry {
    SourceEntry::from_bytes(
        SourcePath::new(relative).unwrap(),
        content.as_bytes().to_owned(),
    )
    .unwrap()
}

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn interface_options(format: TranslationSourceFormat) -> PreviewOptions<'static> {
    PreviewOptions {
        format,
        owners: &["Main"],
        domain: Domain::Interface,
        source_language: "en",
        target_languages: &["ro", "ru"],
        storages: &[Storage::Context, Storage::Common],
        key_case: KeyCase::Exact,
        placeholder_policy: Default::default(),
        scopes: &[],
        fill_empty_from_source: false,
    }
}

#[test]
fn text_preview_shows_source_target_diff_and_dictionary_provenance() {
    let temp = tempfile::tempdir().unwrap();
    let module_key = "Method.Caption.NStr.Order %1.Lines";
    write(
        temp.path(),
        "src/CommonModules/Orders/Module_ro.lstr",
        "Method.Caption.NStr.Order\\ %1.Lines=Comanda %1\n",
    );
    write(
        temp.path(),
        "src/common_ro.lsdict",
        "#Translations for: common-interface\nOrder\\ labels=Comenzi\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let tree = SourceTree::new(vec![
        entry(
            "CommonModules/Orders.xml",
            r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><CommonModule><Properties><Name>Orders</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Order labels</v8:content></v8:item></Synonym></Properties></CommonModule></MetaDataObject>"#,
        ),
        entry(
            "CommonModules/Orders/Ext/Module.bsl",
            "Function Caption()\n Return NStr(\"en='Order %1'; ro='Vechi %1'\");\nEndFunction\n",
        ),
    ])
    .unwrap();
    let mut options = interface_options(TranslationSourceFormat::DesignerXml);
    options.target_languages = &["ro"];
    let report = preview(&tree, &dictionaries, &options).unwrap();
    let module_dictionary = &report.entries[0].dictionary[0].path;
    let descriptor_dictionary = &report.entries[1].dictionary[0].path;

    assert_eq!(
        report.to_string(),
        format!(
            concat!(
                "Translated Main CommonModules/Orders/Module {0} ",
                "(CommonModules/Orders/Ext/Module.bsl:2) [ro] source \"Order %1\" ",
                "target \"Vechi %1\" -> \"Comanda %1\" [dictionary {1:?}:1 \"{0}\"]\n",
                "Translated Main CommonModules/Orders/Orders Synonym ",
                "(CommonModules/Orders.xml) [ro] source \"Order labels\" ",
                "target <missing> -> \"Comenzi\" [dictionary {2:?}:2 \"Order labels\"]\n",
            ),
            module_key, module_dictionary, descriptor_dictionary,
        ),
    );
}

#[test]
fn text_preview_keeps_multiline_keys_and_diagnostics_on_one_line() {
    use ibcmd_translation::{Inventory, PreviewEntry, TranslationLocation};

    let tree = SourceTree::new(vec![entry(
        "CommonModules/Orders/Ext/Module.bsl",
        "Function Caption()\n Return NStr(\"en='Order\n|line'\");\nEndFunction\n",
    )])
    .unwrap();
    let mut options = interface_options(TranslationSourceFormat::DesignerXml);
    options.target_languages = &["ro"];
    let mut report = preview(&tree, &[], &options).unwrap();
    report.entries.push(PreviewEntry {
        location: TranslationLocation {
            owner: "Main".into(),
            resource: "CommonModules/Outside".into(),
            key: None,
            source_path: "CommonModules/Outside/Ext/Module.bsl".into(),
            line: None,
        },
        target_language: Some("en".into()),
        source: None,
        previous: None,
        value: None,
        status: PreviewStatus::PublicationBlocked,
        dictionary: Vec::new(),
        detail: Some("affected module is outside requested scope".into()),
    });

    let display = Inventory {
        entries: report.entries,
        interface_parts: None,
    }
    .to_string();
    let rows: Vec<_> = display.lines().collect();
    assert_eq!(rows.len(), 2, "{display}");
    assert!(rows[0].contains(r"Method.Caption.NStr.Order\nline.Lines"));
    assert!(rows[0].contains(r#"source "Order\nline" target <missing>"#));
    assert_eq!(
        rows[1],
        "PublicationBlocked Main CommonModules/Outside (CommonModules/Outside/Ext/Module.bsl) \
         [en] (affected module is outside requested scope)"
    );
}
#[test]
fn duplicate_source_text_has_the_same_distinct_addresses_on_both_formats() {
    let module_id = "70254fa6-f489-4be2-b536-5635fbfc7c50";
    let second_id = "e88e30cd-16f4-4f75-a26e-d40c2c040166";
    let native = |name, id| {
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core"><CommonModule uuid="{id}"><Properties><Name>{name}</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Order &amp; delivery</v8:content></v8:item></Synonym></Properties></CommonModule></MetaDataObject>"#
        )
    };
    let edt = |name, id| {
        format!(
            r#"<mdclass:CommonModule xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="{id}"><name>{name}</name><synonym><key>en</key><value>Order &amp; delivery</value></synonym></mdclass:CommonModule>"#
        )
    };
    let xml_files = SourceTree::new(vec![
        entry(
            "CommonModules/OrderLabels.xml",
            &native("OrderLabels", module_id),
        ),
        entry(
            "CommonModules/ShipmentLabels.xml",
            &native("ShipmentLabels", second_id),
        ),
    ])
    .unwrap();
    let edt_files = SourceTree::new(vec![
        entry(
            "src/CommonModules/OrderLabels/OrderLabels.mdo",
            &edt("OrderLabels", module_id),
        ),
        entry(
            "src/CommonModules/ShipmentLabels/ShipmentLabels.mdo",
            &edt("ShipmentLabels", second_id),
        ),
    ])
    .unwrap();

    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/CommonModules/OrderLabels/OrderLabels_ro.lstr",
        "Synonym=Comanda\n",
    );
    write(
        temp.path(),
        "src/CommonModules/ShipmentLabels/ShipmentLabels_ro.lstr",
        "Synonym=Expediere\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let a = preview(
        &xml_files,
        &dictionaries,
        &interface_options(TranslationSourceFormat::DesignerXml),
    )
    .unwrap();
    let b = preview(
        &edt_files,
        &dictionaries,
        &interface_options(TranslationSourceFormat::Edt),
    )
    .unwrap();
    assert_eq!(a.entries.len(), 4);
    for (left, right) in a.entries.iter().zip(&b.entries) {
        assert_eq!(left.location.resource, right.location.resource);
        assert_eq!(left.location.key, right.location.key);
        assert_ne!(left.location.source_path, right.location.source_path);
        assert_eq!(left.status, right.status);
        assert_eq!(left.value, right.value);
        assert_eq!(left.source.as_deref(), Some("Order & delivery"));
    }
    assert_eq!(a.entries[0].value.as_deref(), Some("Comanda"));
    assert_eq!(a.entries[1].status, PreviewStatus::Missing);
    assert_eq!(a.entries[2].value.as_deref(), Some("Expediere"));
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(json["entries"][0]["status"], "translated");
    assert_eq!(json["entries"][0]["dictionary"][0]["line"], 1);
    assert!(a.to_string().contains("-> \"Comanda\""));
}

#[test]
fn nested_form_descriptor_uses_owner_dictionary_and_prefixed_key() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/Catalogs/Orders/Orders_ro.lstr",
        "Form.Details.Synonym=Detalii\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    for (format, path, content) in [
        (
            TranslationSourceFormat::Edt,
            "src/Catalogs/Orders/Orders.mdo",
            "<Catalog><name>Orders</name><synonym><key>en</key><value>Orders</value></synonym><forms><name>Details</name><synonym><key>en</key><value>Details</value></synonym></forms></Catalog>",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders/Forms/Details.xml",
            r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Form><Properties><Name>Details</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Details</v8:content></v8:item></Synonym></Properties></Form></MetaDataObject>"#,
        ),
    ] {
        let mut files = vec![entry(path, content)];
        if format == TranslationSourceFormat::DesignerXml {
            files.push(entry(
                "Catalogs/Orders.xml",
                r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Catalog><Properties><Name>Orders</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Orders</v8:content></v8:item></Synonym></Properties></Catalog></MetaDataObject>"#,
            ));
        }
        let source = SourceTree::new(files).unwrap();
        let mut options = interface_options(format);
        options.target_languages = &["ro"];
        let report = preview(&source, &dictionaries, &options).unwrap();
        assert_eq!(report.entries.len(), 2);
        let entry = &report.entries[0];
        assert_eq!(entry.location.resource, "Catalogs/Orders/Orders");
        assert_eq!(entry.location.key.as_deref(), Some("Form.Details.Synonym"));
        assert_eq!(entry.location.source_path, path);
        assert_eq!(entry.value.as_deref(), Some("Detalii"));

        for scopes in [
            &["Catalogs/Orders/Forms"],
            &["Catalogs/Orders/Forms/Details"],
        ] {
            options.scopes = scopes;
            let scoped = preview(&source, &dictionaries, &options).unwrap();
            assert_eq!(scoped.entries, std::slice::from_ref(entry));
        }
        options.scopes = &["Catalogs/Orders/Forms/Other"];
        assert!(
            preview(&source, &dictionaries, &options)
                .unwrap()
                .entries
                .is_empty()
        );
    }
}

fn assert_nested_object_command_captions(format: TranslationSourceFormat) {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/Catalogs/Orders/Orders_ro.lstr",
        "Synonym=Comenzi\nCommand.Print.Synonym=Titlu tipărire\n",
    );
    write(
        temp.path(),
        "src/Catalogs/Orders/Commands/Print/CommandModule_ro.lstr",
        "Method.Caption.NStr.Print\\ order.Lines=Tipărește\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    // The owning EDT descriptor and the BSL module use different dictionary addresses.
    let (path, descriptor, module) = match format {
        TranslationSourceFormat::DesignerXml => (
            "Catalogs/Orders.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><Catalog uuid="10000000-0000-4000-8000-000000000010"><Properties><Name>Orders</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Order labels</v8:content></v8:item></Synonym></Properties><ChildObjects><Command uuid="10000000-0000-4000-8000-000000000011"><Properties><Name>Print</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Print order</v8:content></v8:item></Synonym><ToolTip/></Properties></Command><Command uuid="10000000-0000-4000-8000-000000000012"><Properties><Name>Empty</Name><Synonym/><ToolTip/></Properties></Command></ChildObjects></Catalog></MetaDataObject>"#,
            "Catalogs/Orders/Commands/Print/Ext/CommandModule.bsl",
        ),
        TranslationSourceFormat::Edt => (
            "src/Catalogs/Orders/Orders.mdo",
            r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000010"><name>Orders</name><synonym><key>en</key><value>Order labels</value></synonym><commands uuid="10000000-0000-4000-8000-000000000011"><name>Print</name><synonym><key>en</key><value>Print order</value></synonym></commands><commands uuid="10000000-0000-4000-8000-000000000012"><name>Empty</name></commands></mdclass:Catalog>"#,
            "src/Catalogs/Orders/Commands/Print/CommandModule.bsl",
        ),
    };
    let tree = SourceTree::new(vec![
        entry(path, descriptor),
        entry(
            module,
            "Function Caption()\n Return NStr(\"en='Print order'\");\nEndFunction\n",
        ),
    ])
    .unwrap();
    let mut options = interface_options(format);
    options.target_languages = &["ro"];
    let report = preview(&tree, &dictionaries, &options).unwrap();
    let command = report
        .entries
        .iter()
        .find(|entry| match format {
            TranslationSourceFormat::Edt => {
                entry.location.key.as_deref() == Some("Command.Print.Synonym")
            }
            TranslationSourceFormat::DesignerXml => entry.status == PreviewStatus::Unsupported,
        })
        .unwrap();
    assert_eq!(command.location.owner, "Main");
    assert_eq!(command.location.source_path, path);
    assert_eq!(command.target_language.as_deref(), Some("ro"));
    match format {
        TranslationSourceFormat::Edt => {
            assert_eq!(command.location.resource, "Catalogs/Orders/Orders");
            assert_eq!(command.value.as_deref(), Some("Titlu tipărire"));
            assert_eq!(command.status, PreviewStatus::Translated);
        }
        TranslationSourceFormat::DesignerXml => {
            assert_eq!(command.location.resource, "Catalogs/Orders/Commands/Print");
            assert!(command.dictionary.is_empty() && command.value.is_none());
            assert!(
                command
                    .detail
                    .as_ref()
                    .unwrap()
                    .contains("dictionary address")
            );
        }
    }
    assert!(report.entries.iter().any(|entry| {
        entry.location.resource == "Catalogs/Orders/Orders"
            && entry.value.as_deref() == Some("Comenzi")
            && entry.status == PreviewStatus::Translated
    }));
    assert!(report.entries.iter().any(|entry| {
        entry.location.resource == "Catalogs/Orders/Commands/Print/CommandModule"
            && entry.value.as_deref() == Some("Tipărește")
            && entry.status == PreviewStatus::Translated
    }));

    options.scopes = &["Catalogs/Orders/Commands/Print"];
    let scoped = preview(&tree, &dictionaries, &options).unwrap();
    assert!(scoped.entries.contains(command));
    assert_eq!(scoped.entries.len(), 2);
    options.scopes = &["Catalogs/Orders/Commands/Print/CommandModule"];
    let module_only = preview(&tree, &dictionaries, &options).unwrap();
    assert_eq!(module_only.entries.len(), 1);
    assert_eq!(module_only.entries[0].status, PreviewStatus::Translated);
    options.scopes = &["Catalogs/Orders/Commands/Empty"];
    assert!(
        preview(&tree, &dictionaries, &options)
            .unwrap()
            .entries
            .is_empty()
    );

    options.scopes = &[];
    options.target_languages = &["ro", "ru"];
    let selection = InterfaceSelection::new(
        &["ro".into(), "ru".into()],
        BTreeMap::from([("ro".into(), vec![InterfacePart::Nstr])]),
    )
    .unwrap();
    let selected = preview_interface(&tree, &dictionaries, &options, &selection).unwrap();
    let commands: Vec<_> = selected
        .entries
        .iter()
        .filter(|entry| match format {
            TranslationSourceFormat::Edt => {
                entry.location.key.as_deref() == Some("Command.Print.Synonym")
            }
            TranslationSourceFormat::DesignerXml => entry.status == PreviewStatus::Unsupported,
        })
        .collect();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].target_language.as_deref(), Some("ru"));
}

#[test]
fn nested_object_command_designer_reports_unsupported() {
    assert_nested_object_command_captions(TranslationSourceFormat::DesignerXml);
}

#[test]
fn nested_object_command_edt_uses_owner_dictionary() {
    assert_nested_object_command_captions(TranslationSourceFormat::Edt);
}

#[test]
fn nested_object_command_tooltip_only_is_inventoried_for_its_scope() {
    for (format, path, source) in [
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><Catalog><Properties><Name>Orders</Name></Properties><ChildObjects><Command uuid="10000000-0000-4000-8000-000000000011"><Properties><Name>Print</Name><Synonym/><ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Print order hint</v8:content></v8:item></ToolTip></Properties></Command></ChildObjects></Catalog></MetaDataObject>"#,
        ),
        (
            TranslationSourceFormat::Edt,
            "src/Catalogs/Orders/Orders.mdo",
            r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"><name>Orders</name><commands uuid="10000000-0000-4000-8000-000000000011"><name>Print</name><toolTip><key>en</key><value>Print order hint</value></toolTip></commands></mdclass:Catalog>"#,
        ),
    ] {
        let tree = SourceTree::new(vec![entry(path, source)]).unwrap();
        let mut options = interface_options(format);
        options.target_languages = &["ro"];
        options.scopes = &["Catalogs/Orders/Commands/Print"];
        let report = preview(&tree, &[], &options).unwrap();
        assert_eq!(report.entries.len(), 1, "{format:?}: {report}");
        let finding = &report.entries[0];
        match format {
            TranslationSourceFormat::Edt => {
                assert_eq!(finding.status, PreviewStatus::Missing);
                assert_eq!(finding.location.resource, "Catalogs/Orders/Orders");
                assert_eq!(
                    finding.location.key.as_deref(),
                    Some("Command.Print.ToolTip")
                );
            }
            TranslationSourceFormat::DesignerXml => {
                assert_eq!(finding.status, PreviewStatus::Unsupported);
                assert_eq!(finding.location.resource, "Catalogs/Orders/Commands/Print");
                assert_eq!(finding.location.key, None);
            }
        }
        assert_eq!(finding.location.source_path, path);
        assert_eq!(finding.target_language.as_deref(), Some("ro"));
        assert!(finding.dictionary.is_empty() && finding.value.is_none());
    }
}

#[test]
fn form_attribute_and_item_use_independent_keys() {
    let native = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core"><ChildItems><HTMLDocumentField name="Memo"><Title><v8:item><v8:lang>en</v8:lang><v8:content>Document</v8:content></v8:item></Title></HTMLDocumentField></ChildItems><Attributes><Attribute name="Memo"><Title><v8:item><v8:lang>en</v8:lang><v8:content>Document</v8:content></v8:item></Title></Attribute></Attributes></Form>"#;
    let edt = r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"><items><name>Memo</name><title><key>en</key><value>Document</value></title></items><attributes><name>Memo</name><title><key>en</key><value>Document</value></title></attributes></form:Form>"#;
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/CommonForms/Details/Form_ro.lstr",
        "Attribute.Memo.Title=Document intern\nItem.Memo.Title=Document afişat\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    for (format, physical, source) in [
        (
            TranslationSourceFormat::DesignerXml,
            "CommonForms/Details/Ext/Form.xml",
            native,
        ),
        (
            TranslationSourceFormat::Edt,
            "src/CommonForms/Details/Form.form",
            edt,
        ),
    ] {
        let tree = SourceTree::new(vec![entry(physical, source)]).unwrap();
        let mut options = interface_options(format);
        options.target_languages = &["ro"];
        let inv = preview(&tree, &dictionaries, &options).unwrap();
        assert_eq!(inv.entries.len(), 2);
        assert_eq!(
            inv.entries[0].location.key.as_deref(),
            Some("Attribute.Memo.Title")
        );
        assert_eq!(inv.entries[0].value.as_deref(), Some("Document intern"));
        assert_eq!(
            inv.entries[1].location.key.as_deref(),
            Some("Item.Memo.Title")
        );
        assert_eq!(inv.entries[1].value.as_deref(), Some("Document afişat"));
    }
}

#[test]
fn preview_reports_conflicts_read_errors_and_unsupported_files() {
    let form = r#"<Form xmlns:v8="http://v8.1c.ru/8.1/data/core"><Title><v8:item><v8:lang>en</v8:lang><v8:content>Order</v8:content></v8:item></Title></Form>"#;
    let invalid = r#"<Form xmlns:v8="http://v8.1c.ru/8.1/data/core"><Title><v8:item><v8:lang>en</v8:lang></v8:item></Title></Form>"#;
    let tree = SourceTree::new(vec![
        entry("CommonForms/Orders/Ext/Form.xml", form),
        entry("CommonForms/Unbound/Ext/Form.xml", invalid),
        entry(
            "CommonForms/Orders/Ext/Form/Module.bsl",
            "Procedure T() Export\nMessage(NStr(Resource));\nEndProcedure",
        ),
    ])
    .unwrap();
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/CommonForms/Orders/Form_ro.lstr",
        "Title=First\nTitle=Second\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let mut options = interface_options(TranslationSourceFormat::DesignerXml);
    options.target_languages = &["ro"];
    let report = preview(&tree, &dictionaries, &options).unwrap();
    assert_eq!(
        report
            .entries
            .iter()
            .map(|entry| &entry.status)
            .collect::<Vec<_>>(),
        [
            &PreviewStatus::Conflict,
            &PreviewStatus::Unsupported,
            &PreviewStatus::ReadError
        ]
    );
    assert_eq!(report.entries[0].dictionary.len(), 2);

    options.scopes = &["CommonForms/Orders"];
    let scoped = preview(&tree, &dictionaries, &options).unwrap();
    assert_eq!(scoped.entries.len(), 2);
}

#[test]
fn preview_reports_unmapped_help_and_template_payloads_in_both_formats() {
    for (format, help, page, template, picture) in [
        (
            TranslationSourceFormat::Edt,
            "src/Catalogs/Orders/Help/Help.help",
            "src/Catalogs/Orders/Help/en.html",
            "src/CommonTemplates/Sheet/Template.mxlx",
            "src/CommonPictures/Help/Picture.png",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "Catalogs/Orders/Ext/Help.xml",
            "Catalogs/Orders/Ext/Help/en.html",
            "CommonTemplates/Sheet/Ext/Template.xml",
            "CommonPictures/Help/Ext/Picture/Picture.png",
        ),
    ] {
        let sources = [
            (help, "<Help/>", "help content has no dictionary address"),
            (
                page,
                "<html>Untranslated help</html>",
                "help content has no dictionary address",
            ),
            (template, "<Document/>", "template"),
        ];
        let mut entries = sources
            .iter()
            .map(|(path, bytes, _)| entry(path, bytes))
            .collect::<Vec<_>>();
        entries.push(entry(picture, "opaque picture data"));
        let tree = SourceTree::new(entries).unwrap();
        let mut options = interface_options(format);
        let report = preview(&tree, &[], &options).unwrap();
        assert_eq!(
            report.entries.len(),
            sources.len(),
            "{format:?}: {report:?}"
        );
        for (path, bytes, detail) in sources {
            let diagnostic = report
                .entries
                .iter()
                .find(|item| item.location.source_path == path)
                .unwrap();
            assert_eq!(diagnostic.status, PreviewStatus::Unsupported);
            assert!(
                diagnostic
                    .detail
                    .as_deref()
                    .is_some_and(|message| message.starts_with(detail)),
                "{diagnostic:?}",
            );
            let original = tree
                .entries()
                .iter()
                .find(|file| file.path().as_str() == path)
                .unwrap();
            assert_eq!(original.bytes(), bytes.as_bytes());
        }
        options.scopes = &["CommonTemplates/Sheet"];
        let scoped = preview(&tree, &[], &options).unwrap();
        assert_eq!(scoped.entries.len(), 1);
        assert_eq!(scoped.entries[0].location.source_path, template);
    }
}

#[test]
fn preview_rejects_duplicate_language_or_value_elements_in_both_formats() {
    for (format, path, lang_tag, value_tag) in [
        (
            TranslationSourceFormat::Edt,
            "src/CommonForms/Orders/Form.form",
            "key",
            "value",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "CommonForms/Orders/Ext/Form.xml",
            "lang",
            "content",
        ),
    ] {
        for repeated in [lang_tag, value_tag] {
            let scalar = |tag, value| match format {
                TranslationSourceFormat::Edt => format!("<{tag}>{value}</{tag}>"),
                TranslationSourceFormat::DesignerXml => format!("<v8:{tag}>{value}</v8:{tag}>"),
            };
            let pair = format!(
                "{}{}{}",
                scalar(lang_tag, "en"),
                scalar(value_tag, "First"),
                scalar(repeated, "Duplicate"),
            );
            let xml = match format {
                TranslationSourceFormat::Edt => format!("<Form><title>{pair}</title></Form>"),
                TranslationSourceFormat::DesignerXml => format!(
                    "<Form xmlns:v8=\"http://v8.1c.ru/8.1/data/core\"><Title><v8:item>{pair}</v8:item></Title></Form>"
                ),
            };
            let tree = SourceTree::new(vec![entry(path, &xml)]).unwrap();
            let report = preview(&tree, &[], &interface_options(format)).unwrap();
            assert_eq!(report.entries.len(), 1);
            let diagnostic = &report.entries[0];
            assert_eq!(diagnostic.status, PreviewStatus::ReadError);
            assert_eq!(diagnostic.location.source_path, path);
            assert_eq!(
                diagnostic.detail.as_deref(),
                Some(format!("multiple localized {repeated} elements in Title").as_str()),
            );
        }
    }
}

#[test]
fn module_inventory_preserves_context_source_and_navigation_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "src/CommonModules/Orders/Module_ro.lstr",
        "Method.Caption.NStr.Order\\ %1.Lines=Comanda %1\n",
    );
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    for (format, path) in [
        (
            TranslationSourceFormat::Edt,
            "src/CommonModules/Orders/Module.bsl",
        ),
        (
            TranslationSourceFormat::DesignerXml,
            "CommonModules/Orders/Ext/Module.bsl",
        ),
    ] {
        let active = "\u{feff}Function Caption()\r\n Return NStr(\"en='Order %1'; ro='Vechi %1'\");\r\nEndFunction\r\n";
        let mut sources = vec![entry(path, active)];
        if format == TranslationSourceFormat::Edt {
            sources.push(entry(
                ".ibcmd-provenance/xml/CommonModules/Orders/Ext/Module.bsl",
                active,
            ));
            sources.push(entry(
                ".ibcmd-provenance/xml/CommonForms/Order/Ext/Form.xml",
                "<Form/>",
            ));
        }
        let tree = SourceTree::new(sources).unwrap();
        let mut options = interface_options(format);
        options.target_languages = &["ro"];
        let report = preview(&tree, &dictionaries, &options).unwrap();
        assert_eq!(report.entries.len(), 1);
        let result = &report.entries[0];
        assert_eq!(result.location.source_path, path);
        assert_eq!(result.location.line, Some(2));
        assert_eq!(result.location.resource, "CommonModules/Orders/Module");
        assert_eq!(
            result.location.key.as_deref(),
            Some("Method.Caption.NStr.Order %1.Lines")
        );
        assert_eq!(result.status, PreviewStatus::Translated);
        assert_eq!(result.source.as_deref(), Some("Order %1"));
        assert_eq!(result.previous.as_deref(), Some("Vechi %1"));
        assert_eq!(result.value.as_deref(), Some("Comanda %1"));
        assert_eq!(result.dictionary[0].line, 1);
    }
}

#[test]
fn interface_parts_are_normalized_and_validated() {
    use InterfacePart::{Captions, Nstr};

    let configured = ["RU".to_owned(), "ro".to_owned(), "ru".to_owned()];
    let select = |requested| InterfaceSelection::new(&configured, requested);
    let selection = select(BTreeMap::from([("RO".to_owned(), vec![Nstr])])).unwrap();
    assert_eq!(selection.targets_for(&["Ru", "rO"], Captions), ["Ru"]);
    assert_eq!(selection.targets_for(&["Ru", "rO"], Nstr), ["Ru", "rO"]);
    for invalid in [
        BTreeMap::from([("en".to_owned(), vec![Captions])]),
        BTreeMap::from([("ru".to_owned(), vec![])]),
        BTreeMap::from([("ru".to_owned(), vec![Nstr, Nstr])]),
        BTreeMap::from([
            ("ro".to_owned(), vec![Captions]),
            ("RO".to_owned(), vec![Nstr]),
        ]),
    ] {
        assert!(select(invalid).is_err());
    }
    assert_eq!("captions".parse(), Ok(Captions));
    assert_eq!("nstr".parse(), Ok(Nstr));
    assert!("other".parse::<InterfacePart>().is_err());
    assert!(serde_json::from_value::<InterfacePart>(serde_json::json!("other")).is_err());
}

#[test]
fn preview_filters_captions_and_nstr_per_language_in_both_formats() {
    use InterfacePart::{Captions, Nstr};

    let temp = tempfile::tempdir().unwrap();
    for (path, content) in [
        ("Orders_ru.lstr", "Synonym=Заказы\n"),
        ("Orders_ro.lstr", "Synonym=First\nSynonym=Second\n"),
        (
            "Module_ru.lstr",
            "Method.Caption.NStr.Order\\ %1.Lines=Заказ %1\n",
        ),
        (
            "Module_ro.lstr",
            "Method.Caption.NStr.Order\\ %1.Lines=Comanda %1\n",
        ),
    ] {
        write(
            temp.path(),
            &format!("src/CommonModules/Orders/{path}"),
            content,
        );
    }
    let projects = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let selection = InterfaceSelection::new(
        &["ro".into(), "ru".into()],
        BTreeMap::from([
            ("RO".into(), vec![Nstr]),
            ("ru".into(), vec![Nstr, Captions]),
        ]),
    )
    .unwrap();
    for (format, captions_path, captions, module_path) in [
        (
            TranslationSourceFormat::DesignerXml,
            "CommonModules/Orders.xml",
            r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><CommonModule><Properties><Name>Orders</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Orders</v8:content></v8:item></Synonym></Properties></CommonModule></MetaDataObject>"#,
            "CommonModules/Orders/Ext/Module.bsl",
        ),
        (
            TranslationSourceFormat::Edt,
            "src/CommonModules/Orders/Orders.mdo",
            "<CommonModule><name>Orders</name><synonym><key>en</key><value>Orders</value></synonym></CommonModule>",
            "src/CommonModules/Orders/Module.bsl",
        ),
    ] {
        let tree = SourceTree::new(vec![
            entry(captions_path, captions),
            entry(
                module_path,
                "Function Caption()\n Return NStr(\"en='Order %1'\");\nEndFunction\n",
            ),
        ])
        .unwrap();
        let options = interface_options(format);
        let old = preview(&tree, &projects, &options).unwrap();
        let defaults =
            preview_interface(&tree, &projects, &options, &InterfaceSelection::default()).unwrap();
        assert_eq!(old.entries.len(), 4);
        assert_eq!(old.entries, defaults.entries);
        assert!(old.interface_parts.is_none());
        assert!(!old.to_string().contains("Selected interface parts"));
        assert!(
            !serde_json::to_value(&old)
                .unwrap()
                .as_object()
                .unwrap()
                .contains_key("interface_parts")
        );
        assert!(
            old.entries
                .iter()
                .any(|entry| entry.status == PreviewStatus::Conflict)
        );

        let selected = preview_interface(&tree, &projects, &options, &selection).unwrap();
        assert_eq!(
            selected
                .entries
                .iter()
                .map(|entry| (
                    entry.location.source_path.as_str(),
                    entry.target_language.as_deref().unwrap(),
                    entry.value.as_deref().unwrap(),
                ))
                .collect::<Vec<_>>(),
            [
                (module_path, "ro", "Comanda %1"),
                (module_path, "ru", "Заказ %1"),
                (captions_path, "ru", "Заказы"),
            ],
        );
        assert!(
            selected
                .entries
                .iter()
                .all(|entry| entry.status == PreviewStatus::Translated)
        );
        assert_eq!(
            serde_json::to_value(&selected).unwrap()["interface_parts"],
            serde_json::json!({"ro": ["nstr"], "ru": ["captions", "nstr"]}),
        );
        assert!(
            selected
                .to_string()
                .starts_with("Selected interface parts [ro] nstr\n")
        );
    }
}

#[test]
fn disabled_parts_skip_read_errors_and_unmapped_resources_in_both_formats() {
    use InterfacePart::{Captions, Nstr};

    for (format, form, broken_caption, help, module, stray) in [
        (
            TranslationSourceFormat::DesignerXml,
            "CommonForms/Broken/Ext/Form.xml",
            r#"<Form xmlns:v8="http://v8.1c.ru/8.1/data/core"><Title><v8:item><v8:lang>en</v8:lang></v8:item></Title></Form>"#,
            "CommonForms/Broken/Ext/Help.xml",
            "CommonModules/Broken/Ext/Module.bsl",
            "Unknown/Stray.bsl",
        ),
        (
            TranslationSourceFormat::Edt,
            "src/CommonForms/Broken/Form.form",
            "<Form><title><key>en</key></title></Form>",
            "src/CommonForms/Broken/Help/en.html",
            "src/CommonModules/Broken/Module.bsl",
            "src/Unknown/Stray.bsl",
        ),
    ] {
        let tree = SourceTree::new(vec![
            entry(form, broken_caption),
            entry(help, "<Text/>"),
            entry(module, "Function Broken()\n Return NStr(\"\nEndFunction\n"),
            entry(stray, ""),
        ])
        .unwrap();
        let mut options = interface_options(format);
        options.target_languages = &["ro"];
        let all = preview(&tree, &[], &options).unwrap();
        for (part, broken, unsupported) in [(Captions, form, help), (Nstr, module, stray)] {
            let selection = InterfaceSelection::new(
                &["ro".into()],
                BTreeMap::from([("ro".into(), vec![part])]),
            )
            .unwrap();
            let report = preview_interface(&tree, &[], &options, &selection).unwrap();
            assert_eq!(report.entries.len(), 2);
            assert_eq!(
                report.entries.iter().collect::<Vec<_>>(),
                all.entries
                    .iter()
                    .filter(|entry| {
                        [broken, unsupported].contains(&entry.location.source_path.as_str())
                    })
                    .collect::<Vec<_>>(),
            );
            assert!(
                report
                    .entries
                    .iter()
                    .any(|entry| entry.status == PreviewStatus::ReadError
                        && entry.location.source_path == broken)
            );
            assert!(
                report
                    .entries
                    .iter()
                    .any(|entry| entry.status == PreviewStatus::Unsupported
                        && entry.location.source_path == unsupported)
            );
        }
    }
}
