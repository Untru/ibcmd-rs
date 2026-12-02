use ibcmd_edt::TranslationSourceFormat;
use ibcmd_translation::{
    DictionaryProject, Domain, KeyCase, PreviewOptions, PreviewStatus, Storage, preview,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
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
        scopes: &[],
    }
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
