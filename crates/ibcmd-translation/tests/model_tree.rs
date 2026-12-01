use ibcmd_edt::TranslationSourceFormat::{DesignerXml, Edt};
use ibcmd_translation::{
    DictionaryProject, KeyCase, ModelTreeChange, ModelTreeInput, ModelTreeOptions, Storage,
    translate_model_trees,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};

const CATALOG: &str = "2ef8d32a-aec3-4bab-931b-c6567b5ff8fa";
const CATALOG_EXTENSION: &str = "20d0428d-fd7f-4729-9c67-ade732f09edc";

fn dictionary(directory: &tempfile::TempDir) -> DictionaryProject {
    let catalog = directory.path().join("src/Catalogs/CorpusList");
    std::fs::create_dir_all(&catalog).unwrap();
    std::fs::write(
        catalog.join("CorpusList_en.trans"),
        concat!(
            "Name=OrderLedger\n",
            "Attribute.SortKey.Name=RankKey\n",
            "Form.ListForm.Name=OrderList\n",
        ),
    )
    .unwrap();
    let forms = catalog.join("Forms/ListForm");
    std::fs::create_dir_all(&forms).unwrap();
    std::fs::write(
        forms.join("Module_en.trans"),
        "Method.ОбновитьСписок.Name=RefreshList\n",
    )
    .unwrap();
    DictionaryProject::read(directory.path(), "Base").unwrap()
}

fn tree(contents: &[(&str, &str)]) -> SourceTree {
    SourceTree::new(
        contents
            .iter()
            .map(|(path, text)| {
                SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec())
                    .unwrap()
            })
            .collect(),
    )
    .unwrap()
}

fn options() -> ModelTreeOptions<'static> {
    ModelTreeOptions {
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
    }
}

fn text<'a>(tree: &'a SourceTree, path: &str) -> &'a str {
    std::str::from_utf8(
        tree.entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap()
            .bytes(),
    )
    .unwrap()
}

const FORM_BSL: &str = "Процедура ОбновитьСписок()\n\tСообщить(\"untouched\");\nКонецПроцедуры\n";
const DESIGNER_CONFIGURATION: &str = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Configuration uuid="c2022924-410c-4b11-a998-2870154afc4c"><Properties><Name>Configuration</Name><ScriptVariant>Russian</ScriptVariant><DefaultLanguage>Language.Russian</DefaultLanguage></Properties><ChildObjects><Language>English</Language><Catalog>CorpusList</Catalog></ChildObjects></Configuration></MetaDataObject>"#;
const DESIGNER_LANGUAGE: &str = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Language uuid="b7b98933-1d75-4762-9aae-cd01e39a07a9"><Properties><Name>English</Name><LanguageCode>en</LanguageCode></Properties></Language></MetaDataObject>"#;
const EDT_CONFIGURATION: &str = r#"<Configuration><name>Configuration</name><scriptVariant>Russian</scriptVariant><defaultLanguage>Language.Russian</defaultLanguage><languages><name>English</name><languageCode>en</languageCode></languages><catalogs>Catalog.CorpusList</catalogs></Configuration>"#;

#[test]
fn reports_scoped_bsl_renames_with_their_dictionary_keys_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("src/CommonModules/Orders");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("Module_en.trans"),
        concat!(
            "Method.Caption.Name=Caption\n",
            "Var.Итог.Name=Total\n",
            "Method.Caption.Param.Запись.Name=Record\n",
            "Method.Caption.Var.Итог.Name=Subtotal\n",
        ),
    )
    .unwrap();
    let projects = [DictionaryProject::read(temp.path(), "Base").unwrap()];
    let module = "Var Итог;\nFunction Caption(Запись) Export\n    Var Итог;\n    Итог = Запись;\n    Return Итог;\nEndFunction\n";
    let designer_path = "CommonModules/Orders/Ext/Module.bsl";
    let designer = tree(&[
        ("Configuration.xml", DESIGNER_CONFIGURATION),
        ("Languages/English.xml", DESIGNER_LANGUAGE),
        (designer_path, module),
    ]);
    let edt_path = "src/CommonModules/Orders/Module.bsl";
    let edt = tree(&[
        ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
        (edt_path, module),
    ]);

    for (format, source, path) in [
        (DesignerXml, &designer, designer_path),
        (Edt, &edt, edt_path),
    ] {
        let output = translate_model_trees(
            &[ModelTreeInput {
                owner: "Base",
                base_owner: None,
                format,
                source,
            }],
            &projects,
            &options(),
        )
        .unwrap();
        let expected = [
            ("Var.Итог", "Var.Total", 1),
            (
                "Method.Caption.Param.Запись",
                "Method.Caption.Param.Record",
                2,
            ),
            ("Method.Caption.Var.Итог", "Method.Caption.Var.Subtotal", 3),
        ]
        .map(|(source, target, line)| ModelTreeChange {
            owner: "Base".to_owned(),
            source: format!("CommonModules/Orders/Module.{source}"),
            target: format!("CommonModules/Orders/Module.{target}"),
            line: Some(line),
            source_path: SourcePath::new(path).unwrap(),
            dictionary_key: format!("{source}.Name"),
        });
        assert_eq!(output.changes, expected);
        assert!(output.diagnostics.is_empty());
        assert_eq!(
            text(&output.trees[0], path),
            "Var Total;\nFunction Caption(Record) Export\n    Var Subtotal;\n    Subtotal = Record;\n    Return Subtotal;\nEndFunction\n"
        );
    }
}

#[test]
fn changes_configuration_language_without_rewriting_extension_checks() {
    let edt = tree(&[(
        "src/Configuration/Configuration.mdo",
        r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:mdclassExtension="http://g5.1c.ru/v8/dt/metadata/mdclass/extension" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<name>Extension</name>
<objectBelonging>Adopted</objectBelonging>
<extension xsi:type="mdclassExtension:ConfigurationExtension"><defaultLanguage>Checked</defaultLanguage><interfaceCompatibilityMode>Checked</interfaceCompatibilityMode></extension>
<scriptVariant>Russian</scriptVariant>
<defaultLanguage>Language.Russian</defaultLanguage>
<defaultLanguage xmlns="urn:example">Other</defaultLanguage>
<languages><name>English</name><languageCode>en</languageCode></languages>
</mdclass:Configuration>"#,
    )]);
    let designer = tree(&[
        (
            "Configuration.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:extra="urn:example">
<Configuration xmlns:alias="http://v8.1c.ru/8.3/MDClasses"><InternalInfo><Properties><DefaultLanguage>Other</DefaultLanguage><ScriptVariant>Original</ScriptVariant></Properties></InternalInfo>
<Properties><Name>Extension</Name><ScriptVariant>Russian</ScriptVariant><alias:DefaultLanguage>Language.Russian</alias:DefaultLanguage><extra:DefaultLanguage>Other</extra:DefaultLanguage><DefaultLanguage xmlns="urn:example">Other</DefaultLanguage></Properties>
</Configuration>
</MetaDataObject>"#,
        ),
        ("Languages/English.xml", DESIGNER_LANGUAGE),
    ]);
    let output = translate_model_trees(
        &[
            ModelTreeInput {
                owner: "EdtExtension",
                base_owner: None,
                format: Edt,
                source: &edt,
            },
            ModelTreeInput {
                owner: "DesignerExtension",
                base_owner: None,
                format: DesignerXml,
                source: &designer,
            },
        ],
        &[],
        &options(),
    )
    .unwrap();
    let edt = text(&output.trees[0], "src/Configuration/Configuration.mdo");
    assert!(edt.contains("<scriptVariant>English</scriptVariant>"));
    assert!(edt.contains("<defaultLanguage>Language.English</defaultLanguage>"));
    assert!(edt.contains(r#"<defaultLanguage xmlns="urn:example">Other</defaultLanguage>"#));
    assert!(edt.contains(concat!(
        "<defaultLanguage>Checked</defaultLanguage>",
        "<interfaceCompatibilityMode>Checked</interfaceCompatibilityMode></extension>",
    )));
    let designer = text(&output.trees[1], "Configuration.xml");
    assert!(designer.contains("<ScriptVariant>English</ScriptVariant>"));
    assert!(designer.contains("<alias:DefaultLanguage>Language.English</alias:DefaultLanguage>"));
    assert!(designer.contains("<DefaultLanguage>Other</DefaultLanguage>"));
    assert!(designer.contains("<ScriptVariant>Original</ScriptVariant>"));
    assert!(designer.contains("<extra:DefaultLanguage>Other</extra:DefaultLanguage>"));
    assert!(designer.contains(r#"<DefaultLanguage xmlns="urn:example">Other</DefaultLanguage>"#));
}

#[test]
fn translates_both_formats_to_the_same_metadata_identity_references() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(&temp)];
    let descriptor = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><Catalog uuid="{CATALOG}"><InternalInfo><xr:GeneratedType name="CatalogObject.CorpusList" category="Object"/></InternalInfo><Properties><Name>CorpusList</Name><DefaultListForm>Catalog.CorpusList.Form.ListForm</DefaultListForm></Properties><ChildObjects><Attribute uuid="c2ba4601-237e-46d0-b173-734fa5514ae0"><Properties><Name>SortKey</Name></Properties></Attribute><Form>ListForm</Form></ChildObjects></Catalog></MetaDataObject>"#
    );
    let designer = tree(&[
        ("Configuration.xml", DESIGNER_CONFIGURATION),
        ("Languages/English.xml", DESIGNER_LANGUAGE),
        ("Catalogs/CorpusList.xml", &descriptor),
        (
            "Catalogs/CorpusList/Forms/ListForm.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Form uuid="c062caf2-454e-42db-9038-6f5192a85ac2"><Properties><Name>ListForm</Name></Properties></Form></MetaDataObject>"#,
        ),
        (
            "Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml",
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><Events><Event name="OnOpen">ОбновитьСписок</Event></Events><ChildItems><InputField><DataPath>Список.SortKey</DataPath></InputField></ChildItems><Attributes><Attribute name="Список"><Settings><MainTable>Catalog.CorpusList</MainTable></Settings></Attribute></Attributes></Form>"#,
        ),
        (
            "Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl",
            FORM_BSL,
        ),
    ]);
    let edt_descriptor = format!(
        r#"<Catalog uuid="{CATALOG}"><name>CorpusList</name><defaultListForm>Catalog.CorpusList.Form.ListForm</defaultListForm><attributes><name>SortKey</name></attributes><forms><name>ListForm</name></forms></Catalog>"#
    );
    let edt = tree(&[
        ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
        ("src/Catalogs/CorpusList/CorpusList.mdo", &edt_descriptor),
        (
            "src/Catalogs/CorpusList/Forms/ListForm/Form.form",
            r#"<Form><events><handler>ОбновитьСписок</handler></events><items><dataPath>Список.SortKey</dataPath></items><attributes><name>Список</name><settings><mainTable>Catalog.CorpusList</mainTable></settings></attributes></Form>"#,
        ),
        (
            "src/Catalogs/CorpusList/Forms/ListForm/Module.bsl",
            FORM_BSL,
        ),
        (
            ".ibcmd-provenance/xml/Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl",
            FORM_BSL,
        ),
    ]);
    let designer_result = translate_model_trees(
        &[ModelTreeInput {
            owner: "Base",
            base_owner: None,
            format: DesignerXml,
            source: &designer,
        }],
        &dictionaries,
        &options(),
    )
    .unwrap();
    let edt_result = translate_model_trees(
        &[ModelTreeInput {
            owner: "Base",
            base_owner: None,
            format: Edt,
            source: &edt,
        }],
        &dictionaries,
        &options(),
    )
    .unwrap();
    let identities = |changes: &[ibcmd_translation::ModelTreeChange]| {
        changes
            .iter()
            .map(|change| (change.source.clone(), change.target.clone()))
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        identities(&designer_result.changes),
        identities(&edt_result.changes)
    );

    let designer = &designer_result.trees[0];
    let edt = &edt_result.trees[0];
    let config = text(designer, "Configuration.xml");
    assert!(config.contains("<Catalog>OrderLedger</Catalog>"));
    assert!(config.contains("<ScriptVariant>English</ScriptVariant>"));
    assert!(config.contains("<DefaultLanguage>Language.English</DefaultLanguage>"));
    let catalog = text(designer, "Catalogs/OrderLedger.xml");
    assert!(catalog.contains(CATALOG) && catalog.contains("CatalogObject.OrderLedger"));
    assert!(catalog.contains("<Form>OrderList</Form>"));
    assert!(catalog.contains("Catalog.OrderLedger.Form.OrderList"));
    let form = text(
        designer,
        "Catalogs/OrderLedger/Forms/OrderList/Ext/Form.xml",
    );
    assert!(form.contains("<DataPath>Список.RankKey</DataPath>"));
    assert!(form.contains("<MainTable>Catalog.OrderLedger</MainTable>"));
    assert!(form.contains(">RefreshList</Event>"));
    let bsl = text(
        designer,
        "Catalogs/OrderLedger/Forms/OrderList/Ext/Form/Module.bsl",
    );
    assert!(bsl.contains("Procedure RefreshList()"));
    assert_eq!(
        bsl,
        text(edt, "src/Catalogs/OrderLedger/Forms/OrderList/Module.bsl")
    );
    assert_eq!(
        text(
            edt,
            ".ibcmd-provenance/xml/Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl"
        ),
        FORM_BSL
    );
    let edt_form = text(edt, "src/Catalogs/OrderLedger/Forms/OrderList/Form.form");
    assert!(edt_form.contains("<dataPath>Список.RankKey</dataPath>"));
    assert!(edt_form.contains("<handler>RefreshList</handler>"));
    let edt_catalog = text(edt, "src/Catalogs/OrderLedger/OrderLedger.mdo");
    assert!(edt_catalog.contains("<name>OrderList</name>") && edt_catalog.contains(CATALOG));
}

#[test]
fn borrowed_object_keeps_the_base_uuid_across_the_bundle() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(&temp)];
    let base_catalog = format!(r#"<Catalog uuid="{CATALOG}"><name>CorpusList</name></Catalog>"#);
    let base = tree(&[
        ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
        ("src/Catalogs/CorpusList/CorpusList.mdo", &base_catalog),
    ]);
    let extension_catalog = format!(
        r#"<Catalog uuid="{CATALOG_EXTENSION}"><name>CorpusList</name><extendedConfigurationObject>{CATALOG}</extendedConfigurationObject></Catalog>"#
    );
    let extension = tree(&[
        (
            "src/Configuration/Configuration.mdo",
            r#"<Configuration><name>Addition</name><scriptVariant>Russian</scriptVariant><defaultLanguage>Language.Russian</defaultLanguage><version>1.0.0.1</version><catalogs>Catalog.CorpusList</catalogs></Configuration>"#,
        ),
        ("src/Catalogs/CorpusList/CorpusList.mdo", &extension_catalog),
    ]);
    let result = translate_model_trees(
        &[
            ModelTreeInput {
                owner: "Base",
                base_owner: None,
                format: Edt,
                source: &base,
            },
            ModelTreeInput {
                owner: "Extension",
                base_owner: Some("Base"),
                format: Edt,
                source: &extension,
            },
        ],
        &dictionaries,
        &options(),
    )
    .unwrap();
    let output = text(&result.trees[1], "src/Catalogs/OrderLedger/OrderLedger.mdo");
    assert!(output.contains(&format!(
        "<extendedConfigurationObject>{CATALOG}</extendedConfigurationObject>"
    )));
    assert!(output.contains(CATALOG_EXTENSION));
    assert!(
        text(&result.trees[1], "src/Configuration/Configuration.mdo")
            .contains("<version>1.0.0.1</version>")
    );
    let error = translate_model_trees(
        &[ModelTreeInput {
            owner: "Extension",
            base_owner: None,
            format: Edt,
            source: &extension,
        }],
        &dictionaries,
        &options(),
    )
    .unwrap_err();
    assert!(error.contains("unresolved adopted object UUID"));
}

#[test]
fn interceptor_targets_the_renamed_method_of_the_borrowed_module() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("src/CommonModules/Orders");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("Module_en.trans"), "Method.Получить.Name=Fetch\n").unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Base").unwrap()];
    let base_descriptor =
        format!(r#"<CommonModule uuid="{CATALOG}"><name>Orders</name></CommonModule>"#);
    let extension_descriptor = format!(
        r#"<CommonModule uuid="{CATALOG_EXTENSION}"><name>Orders</name><extendedConfigurationObject>{CATALOG}</extendedConfigurationObject></CommonModule>"#
    );
    let base = tree(&[
        ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
        ("src/CommonModules/Orders/Orders.mdo", &base_descriptor),
        (
            "src/CommonModules/Orders/Module.bsl",
            "Процедура Получить() Экспорт\nКонецПроцедуры\n",
        ),
    ]);
    let with_annotation = |bsl: &str| {
        tree(&[
            ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
            ("src/CommonModules/Orders/Orders.mdo", &extension_descriptor),
            ("src/CommonModules/Orders/Module.bsl", bsl),
        ])
    };
    let known = with_annotation("&Перед(\"Получить\")\nПроцедура BeforeFetch()\nКонецПроцедуры\n");
    let unknown = with_annotation("&Перед(\"Нет\")\nПроцедура BeforeFetch()\nКонецПроцедуры\n");
    let translate = |extension: &SourceTree| {
        translate_model_trees(
            &[
                ModelTreeInput {
                    owner: "Base",
                    base_owner: None,
                    format: Edt,
                    source: &base,
                },
                ModelTreeInput {
                    owner: "Extension",
                    base_owner: Some("Base"),
                    format: Edt,
                    source: extension,
                },
            ],
            &dictionaries,
            &options(),
        )
    };
    let output = translate(&known).unwrap();
    let bsl = text(&output.trees[1], "src/CommonModules/Orders/Module.bsl");
    assert!(bsl.contains("&Before(\"Fetch\")"));
    assert!(
        translate(&unknown)
            .unwrap_err()
            .contains("unresolved interceptor target")
    );
}
