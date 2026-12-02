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

fn object_form_bundle(
    format: ibcmd_edt::TranslationSourceFormat,
    artwork: [&str; 2],
    bsl: [&str; 2],
) -> [SourceTree; 2] {
    const BASE_FORM: &str = "1e23a53a-4698-4e03-a08e-c03fbb419543";
    const EXTENSION_FORM: &str = "2ccb06a5-41e3-4244-98ba-5bf8bbff0696";
    let [base_xml, extension_xml] = artwork;
    let [base_bsl, extension_bsl] = bsl;
    match format {
        Edt => {
            let base = format!(
                r#"<Catalog uuid="{CATALOG}"><name>CorpusList</name><attributes><name>SortKey</name></attributes><tabularSections><name>Lines</name><attributes><name>LineField</name></attributes></tabularSections><forms uuid="{BASE_FORM}"><name>ListForm</name></forms></Catalog>"#
            );
            let extension = format!(
                r#"<Catalog uuid="{CATALOG_EXTENSION}"><name>CorpusList</name><objectBelonging>Adopted</objectBelonging><extendedConfigurationObject>{CATALOG}</extendedConfigurationObject><forms uuid="{EXTENSION_FORM}"><name>ListForm</name><objectBelonging>Adopted</objectBelonging><extendedConfigurationObject>{BASE_FORM}</extendedConfigurationObject></forms></Catalog>"#
            );
            [
                (base, base_xml, base_bsl),
                (extension, extension_xml, extension_bsl),
            ]
            .map(|(catalog, form, module)| {
                tree(&[
                    ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
                    ("src/Catalogs/CorpusList/CorpusList.mdo", &catalog),
                    ("src/Catalogs/CorpusList/Forms/ListForm/Form.form", form),
                    ("src/Catalogs/CorpusList/Forms/ListForm/Module.bsl", module),
                ])
            })
        }
        DesignerXml => {
            let base = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Catalog uuid="{CATALOG}"><Properties><Name>CorpusList</Name></Properties><ChildObjects><Attribute><Properties><Name>SortKey</Name></Properties></Attribute><TabularSection><Properties><Name>Lines</Name></Properties><ChildObjects><Attribute><Properties><Name>LineField</Name></Properties></Attribute></ChildObjects></TabularSection><Form>ListForm</Form></ChildObjects></Catalog></MetaDataObject>"#
            );
            let extension = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Catalog uuid="{CATALOG_EXTENSION}"><Properties><Name>CorpusList</Name><ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>{CATALOG}</ExtendedConfigurationObject></Properties><ChildObjects><Form>ListForm</Form></ChildObjects></Catalog></MetaDataObject>"#
            );
            let base_form = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Form uuid="{BASE_FORM}"><Properties><Name>ListForm</Name></Properties></Form></MetaDataObject>"#
            );
            let extension_form = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Form uuid="{EXTENSION_FORM}"><Properties><Name>ListForm</Name><ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>{BASE_FORM}</ExtendedConfigurationObject></Properties></Form></MetaDataObject>"#
            );
            [
                (base, base_form, base_xml, base_bsl),
                (extension, extension_form, extension_xml, extension_bsl),
            ]
            .map(|(catalog, form, body, module)| {
                tree(&[
                    ("Configuration.xml", DESIGNER_CONFIGURATION),
                    ("Languages/English.xml", DESIGNER_LANGUAGE),
                    ("Catalogs/CorpusList.xml", &catalog),
                    ("Catalogs/CorpusList/Forms/ListForm.xml", &form),
                    ("Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml", body),
                    (
                        "Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl",
                        module,
                    ),
                ])
            })
        }
    }
}

fn model_bundle<'a>(
    format: ibcmd_edt::TranslationSourceFormat,
    sources: &'a [SourceTree; 2],
) -> [ModelTreeInput<'a>; 2] {
    [
        ModelTreeInput {
            owner: "Base",
            base_owner: None,
            format,
            source: &sources[0],
        },
        ModelTreeInput {
            owner: "Extension",
            base_owner: Some("Base"),
            format,
            source: &sources[1],
        },
    ]
}

fn typed_form_bodies() -> [(
    ibcmd_edt::TranslationSourceFormat,
    &'static str,
    &'static str,
); 2] {
    [
        (
            DesignerXml,
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config"><ChildItems><InputField><DataPath>Object.SortKey</DataPath></InputField></ChildItems><Attributes><Attribute name="Object"><Type><v8:Type>cfg:CatalogObject.CorpusList</v8:Type></Type><MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#,
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><Attributes/></Form>"#,
        ),
        (
            Edt,
            r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"><items><dataPath>Object.SortKey</dataPath></items><attributes><name>Object</name><valueType><types>CatalogObject.CorpusList</types></valueType><mainAttribute>true</mainAttribute></attributes></form:Form>"#,
            r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"/>"#,
        ),
    ]
}

#[test]
fn bsl_form_metadata_reference_requires_a_proved_child_binding() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(&temp)];
    let affected = "Procedure ReadValue()\n    Message(Object.SortKey);\nEndProcedure\n";
    let unaffected = "Procedure ReadValue(Object)\n    Message(Object.SortKey);\n    Message(Other.SortKey);\nEndProcedure\n";
    for (format, typed_form, overlay) in typed_form_bodies() {
        for (owner, modules) in [
            ("Base", [affected, unaffected]),
            ("Extension", [unaffected, affected]),
        ] {
            let sources = object_form_bundle(format, [typed_form, overlay], modules);
            let error =
                translate_model_trees(&model_bundle(format, &sources), &dictionaries, &options())
                    .unwrap_err();
            assert!(error.starts_with(&format!("{owner}:")), "{error}");
            assert!(error.contains("Module.bsl:2"), "{error}");
            assert!(error.contains("Object.SortKey"), "{error}");
            assert!(error.contains("Catalog.CorpusList"), "{error}");
        }
        let sources = object_form_bundle(format, [typed_form, overlay], [unaffected, unaffected]);
        let result =
            translate_model_trees(&model_bundle(format, &sources), &dictionaries, &options())
                .unwrap();
        let form = result.trees[0]
            .entries()
            .iter()
            .find(|entry| {
                entry.path().as_str().ends_with("Form.xml")
                    || entry.path().as_str().ends_with("Form.form")
            })
            .unwrap();
        assert!(
            std::str::from_utf8(form.bytes())
                .unwrap()
                .contains("Object.RankKey")
        );
        for source in result.trees {
            let module = source
                .entries()
                .iter()
                .find(|entry| entry.path().as_str().ends_with("Module.bsl"))
                .unwrap();
            assert_eq!(std::str::from_utf8(module.bytes()).unwrap(), unaffected);
        }
    }
}

#[test]
fn bsl_form_metadata_checks_explicit_current_form_and_balanced_row_indexes() {
    let temp = tempfile::tempdir().unwrap();
    dictionary(&temp);
    let catalog = temp
        .path()
        .join("src/Catalogs/CorpusList/CorpusList_en.trans");
    let original = std::fs::read_to_string(&catalog).unwrap();
    std::fs::write(
        catalog,
        original + "TabularSection.Lines.Attribute.LineField.Name=RenamedLineField\n",
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Base").unwrap()];
    let mut missed = Vec::new();
    for (format, typed_form, overlay) in typed_form_bodies() {
        for (access, source) in [
            ("ThisForm.Object.SortKey", typed_form.to_owned()),
            (
                "ЭтаФорма.Объект.SortKey",
                typed_form
                    .replace("name=\"Object\"", "name=\"Объект\"")
                    .replace(">Object<", ">Объект<")
                    .replace("Object.SortKey", "Объект.SortKey"),
            ),
            ("Object.Lines[0].LineField", typed_form.to_owned()),
            (
                "ThisForm.Object.Lines[Indexes[0]].LineField",
                typed_form.to_owned(),
            ),
        ] {
            let affected = format!("Procedure ReadValue()\n    Message({access});\nEndProcedure\n");
            for (owner, scripts) in [
                ("Base", [affected.as_str(), ""]),
                ("Extension", ["", affected.as_str()]),
            ] {
                let sources = object_form_bundle(format, [&source, overlay], scripts);
                match translate_model_trees(
                    &model_bundle(format, &sources),
                    &dictionaries,
                    &options(),
                ) {
                    Ok(_) => missed.push(format!("{format:?} {owner} {access}")),
                    Err(error) => {
                        assert!(error.starts_with(&format!("{owner}:")), "{error}");
                        assert!(error.contains("Module.bsl:2"), "{error}");
                        assert!(error.contains(access), "{error}");
                    }
                }
            }
        }
        let unaffected = "Procedure ReadValue(Object, ThisForm)\n    Message(Object.Lines[0].LineField);\n    Message(ThisForm.Object.SortKey);\n    Message(Other.Object.Lines[0].LineField);\nEndProcedure\n";
        let sources = object_form_bundle(format, [typed_form, overlay], [unaffected, unaffected]);
        translate_model_trees(&model_bundle(format, &sources), &dictionaries, &options()).unwrap();
    }
    assert!(missed.is_empty(), "missed bound references {missed:?}");
}

#[test]
fn adopted_form_handlers_are_scoped_to_the_measured_base_snapshot() {
    let temp = tempfile::tempdir().unwrap();
    dictionary(&temp);
    std::fs::write(
        temp.path()
            .join("src/Catalogs/CorpusList/Forms/ListForm/Module_en.trans"),
        "Method.ПриОткрытии.Name=OpenLedger\n",
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Base").unwrap()];
    let base_bsl = "&НаКлиенте\nПроцедура ПриОткрытии(Отказ)\nКонецПроцедуры\n";
    let native = include_str!(
        "../../../tests/fixtures/external/v85_extension/adopted_form_events/Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml"
    );
    let native_module = include_str!(
        "../../../tests/fixtures/external/v85_extension/adopted_form_events/Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form/Module.bsl"
    );
    let base_native = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><Events><Event name="OnOpen">ПриОткрытии</Event></Events><Attributes/></Form>"#;
    let sources = object_form_bundle(
        DesignerXml,
        [base_native, native],
        [base_bsl, native_module],
    );
    let translated = translate_model_trees(
        &model_bundle(DesignerXml, &sources),
        &dictionaries,
        &options(),
    )
    .unwrap();
    let form = text(
        &translated.trees[1],
        "Catalogs/OrderLedger/Forms/OrderList/Ext/Form.xml",
    );
    assert!(
        form.contains(r#"<Event name="OnOpen" callType="Before">Расш_ПриОткрытииПеред</Event>"#),
        "{form}"
    );
    assert!(
        form.contains(r#"<Event name="OnOpen" callType="Before">OpenLedger</Event>"#),
        "{form}"
    );
    let base_edt = r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"><events><name>OnOpen</name><handler>ПриОткрытии</handler></events></form:Form>"#;
    let overlay = r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"><events><name>OnOpen</name><handler>ПриОткрытии</handler></events></form:Form>"#;
    let sources = object_form_bundle(Edt, [base_edt, overlay], [base_bsl, native_module]);
    let error =
        translate_model_trees(&model_bundle(Edt, &sources), &dictionaries, &options()).unwrap_err();
    assert!(
        error.contains("Extension:src/Catalogs/CorpusList/Forms/ListForm/Form.form"),
        "{error}"
    );
    assert!(error.contains("inherited form handler"), "{error}");
    assert!(error.contains("ПриОткрытии"), "{error}");
}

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
<ChildObjects><Language>English</Language></ChildObjects>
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
fn designer_default_language_requires_local_or_inherited_registration() {
    let extension_config = DESIGNER_CONFIGURATION.replace("<Language>English</Language>", "");
    let orphan = DESIGNER_LANGUAGE.replace("<Name>English</Name>", "<Name>Unregistered</Name>");
    let extension = tree(&[
        ("Configuration.xml", &extension_config),
        ("Languages/Unregistered.xml", &orphan),
    ]);
    let unbound = ModelTreeInput {
        owner: "Extension",
        base_owner: None,
        format: DesignerXml,
        source: &extension,
    };
    let error = translate_model_trees(&[unbound], &[], &options()).unwrap_err();
    assert!(error.contains("Extension: configuration has no registered English language"));

    let base = tree(&[
        ("Configuration.xml", DESIGNER_CONFIGURATION),
        ("Languages/English.xml", DESIGNER_LANGUAGE),
    ]);
    let result = translate_model_trees(
        &[
            ModelTreeInput {
                owner: "Base",
                base_owner: None,
                format: DesignerXml,
                source: &base,
            },
            ModelTreeInput {
                owner: "Extension",
                base_owner: Some("Base"),
                format: DesignerXml,
                source: &extension,
            },
        ],
        &[],
        &options(),
    )
    .unwrap();
    assert!(
        text(&result.trees[1], "Configuration.xml")
            .contains("<DefaultLanguage>Language.English</DefaultLanguage>")
    );
    assert_eq!(text(&result.trees[1], "Languages/Unregistered.xml"), orphan);
}

#[test]
fn model_translation_preserves_nested_templates_when_the_report_moves() {
    let temp = tempfile::tempdir().unwrap();
    let dictionary = temp.path().join("src/Reports/Report");
    std::fs::create_dir_all(&dictionary).unwrap();
    std::fs::write(
        dictionary.join("Report_en.trans"),
        "Name=LedgerReport\nTemplate.Schema.Name=UnexpectedRename\n",
    )
    .unwrap();
    let projects = [DictionaryProject::read(temp.path(), "Base").unwrap()];
    let designer_report = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Report><Properties><Name>Report</Name></Properties><ChildObjects><Template>Schema</Template></ChildObjects></Report></MetaDataObject>"#;
    let designer_template = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core">
  <Template><Properties><Name>Schema</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Schema caption</v8:content></v8:item></Synonym><TemplateType>DataCompositionSchema</TemplateType></Properties></Template>
</MetaDataObject>"#;
    let edt_template = "<templates><name>Schema</name><synonym><key>en</key><value>Schema caption</value></synonym><templateType>DataCompositionSchema</templateType></templates>";
    let edt_report = format!("<Report><name>Report</name>{edt_template}</Report>");
    let schema = r#"<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema" xmlns:v8="http://v8.1c.ru/8.1/data/core">
  <parameter><name>Caption</name><title><v8:item><v8:lang>en</v8:lang><v8:content>Display caption</v8:content></v8:item></title></parameter>
</DataCompositionSchema>"#;
    let designer_config =
        DESIGNER_CONFIGURATION.replace("<Catalog>CorpusList</Catalog>", "<Report>Report</Report>");
    let edt_config = EDT_CONFIGURATION.replace(
        "<catalogs>Catalog.CorpusList</catalogs>",
        "<reports>Report.Report</reports>",
    );
    let designer = tree(&[
        ("Configuration.xml", &designer_config),
        ("Languages/English.xml", DESIGNER_LANGUAGE),
        ("Reports/Report.xml", designer_report),
        ("Reports/Report/Templates/Schema.xml", designer_template),
        ("Reports/Report/Templates/Schema/Ext/Template.xml", schema),
    ]);
    let edt = tree(&[
        ("src/Configuration/Configuration.mdo", &edt_config),
        ("src/Reports/Report/Report.mdo", &edt_report),
        ("src/Reports/Report/Templates/Schema/Template.dcs", schema),
    ]);
    let translate = |format, source| {
        translate_model_trees(
            &[ModelTreeInput {
                owner: "Base",
                base_owner: None,
                format,
                source,
            }],
            &projects,
            &options(),
        )
        .unwrap()
    };
    let designer_result = translate(DesignerXml, &designer);
    let designer = &designer_result.trees[0];
    assert!(text(designer, "Reports/LedgerReport.xml").contains("<Name>LedgerReport</Name>"));
    assert_eq!(
        text(designer, "Reports/LedgerReport/Templates/Schema.xml"),
        designer_template
    );
    assert_eq!(
        text(
            designer,
            "Reports/LedgerReport/Templates/Schema/Ext/Template.xml"
        ),
        schema
    );
    let edt_result = translate(Edt, &edt);
    let edt = &edt_result.trees[0];
    assert_eq!(
        text(edt, "src/Reports/LedgerReport/LedgerReport.mdo"),
        edt_report.replace("<name>Report</name>", "<name>LedgerReport</name>")
    );
    assert_eq!(
        text(
            edt,
            "src/Reports/LedgerReport/Templates/Schema/Template.dcs"
        ),
        schema
    );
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
fn a_typed_form_attribute_follows_its_metadata_member_in_both_formats() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(&temp)];
    let designer_catalog = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Catalog uuid="{CATALOG}"><Properties><Name>CorpusList</Name></Properties><ChildObjects><Attribute><Properties><Name>SortKey</Name></Properties></Attribute></ChildObjects></Catalog></MetaDataObject>"#
    );
    let edt_catalog = format!(
        r#"<Catalog uuid="{CATALOG}"><name>CorpusList</name><attributes><name>SortKey</name></attributes></Catalog>"#
    );
    for ambiguous in [false, true] {
        let designer_alternative = if ambiguous {
            "<v8:Type>cfg:DocumentObject.Shipment</v8:Type>"
        } else {
            ""
        };
        let designer_form = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config"><ChildItems><InputField><DataPath>Record.SortKey</DataPath></InputField></ChildItems><Attributes><Attribute name="Record"><Type><v8:Type>cfg:CatalogObject.CorpusList</v8:Type>{designer_alternative}</Type></Attribute></Attributes></Form>"#
        );
        let designer_path = "CommonForms/Details/Ext/Form.xml";
        let designer = tree(&[
            ("Configuration.xml", DESIGNER_CONFIGURATION),
            ("Languages/English.xml", DESIGNER_LANGUAGE),
            ("Catalogs/CorpusList.xml", &designer_catalog),
            (designer_path, &designer_form),
        ]);
        let edt_alternative = if ambiguous {
            "<types>DocumentObject.Shipment</types>"
        } else {
            ""
        };
        let edt_form = format!(
            r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form"><items><dataPath>Record.SortKey</dataPath></items><attributes><name>Record</name><valueType><types>CatalogObject.CorpusList</types>{edt_alternative}</valueType></attributes></form:Form>"#
        );
        let edt_path = "src/CommonForms/Details/Form.form";
        let edt = tree(&[
            ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
            ("src/Catalogs/CorpusList/CorpusList.mdo", &edt_catalog),
            (edt_path, &edt_form),
        ]);
        for (format, source, form_path, target_type) in [
            (
                DesignerXml,
                &designer,
                designer_path,
                "cfg:CatalogObject.OrderLedger",
            ),
            (Edt, &edt, edt_path, "CatalogObject.OrderLedger"),
        ] {
            let result = translate_model_trees(
                &[ModelTreeInput {
                    owner: "Base",
                    base_owner: None,
                    format,
                    source,
                }],
                &dictionaries,
                &options(),
            );
            if ambiguous {
                let error = result.unwrap_err();
                assert!(error.contains(form_path), "{error}");
                assert!(
                    error.contains(
                        r#"cannot resolve metadata owner for form data path "Record.SortKey""#
                    ),
                    "{error}"
                );
            } else {
                let result = result.unwrap();
                let form = text(&result.trees[0], form_path);
                assert!(form.contains(target_type), "{form}");
                assert!(form.contains("Record.RankKey"), "{form}");
            }
        }
    }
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
fn borrowed_declarations_must_match_the_base_family_and_parent() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(&temp)];
    let first_child = "c2ba4601-237e-46d0-b173-734fa5514ae0";
    let other_catalog = "d22ee984-a761-44f7-89e0-996c29f60f91";
    let other_child = "14ed5891-374e-4dfe-98e4-d0eb286c46e7";
    let module_uuid = "3cb9c986-9cb6-445c-af5f-b594806b5a89";
    let catalog = |name: &str, uuid: &str, child: &str| {
        format!(
            r#"<Catalog uuid="{uuid}"><name>{name}</name><attributes uuid="{child}"><name>SortKey</name></attributes></Catalog>"#
        )
    };
    let first = catalog("CorpusList", CATALOG, first_child);
    let other = catalog("Other", other_catalog, other_child);
    let module =
        format!(r#"<CommonModule uuid="{module_uuid}"><name>Shared</name></CommonModule>"#);
    let base = tree(&[
        ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
        ("src/Catalogs/CorpusList/CorpusList.mdo", &first),
        ("src/Catalogs/Other/Other.mdo", &other),
        ("src/CommonModules/Shared/Shared.mdo", &module),
    ]);
    for (catalog_origin, child_origin, expected_error) in [
        (
            module_uuid,
            first_child,
            Some("adopted metadata family mismatch"),
        ),
        (
            CATALOG,
            other_child,
            Some("adopted metadata parent mismatch"),
        ),
        (CATALOG, first_child, None),
    ] {
        let adopted = format!(
            r#"<Catalog uuid="{CATALOG_EXTENSION}"><name>CorpusList</name><extendedConfigurationObject>{catalog_origin}</extendedConfigurationObject><attributes uuid="69635a43-d891-4dd3-a438-1c473ae41ad7"><name>SortKey</name><extendedConfigurationObject>{child_origin}</extendedConfigurationObject></attributes></Catalog>"#
        );
        let extension = tree(&[
            ("src/Configuration/Configuration.mdo", EDT_CONFIGURATION),
            ("src/Catalogs/CorpusList/CorpusList.mdo", &adopted),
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
        );
        if let Some(expected) = expected_error {
            let error = result.unwrap_err();
            assert!(
                error.contains("Extension:src/Catalogs/CorpusList/CorpusList.mdo"),
                "{error}"
            );
            assert!(error.contains(expected), "{error}");
        } else {
            let result = result.unwrap();
            let xml = text(&result.trees[1], "src/Catalogs/OrderLedger/OrderLedger.mdo");
            assert!(xml.contains("<name>RankKey</name>"));
            assert!(xml.contains(first_child));
        }
    }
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
    for argument in ["\"Получить\" + \"Суффикс\"", "\"Получить\", \"Еще\""]
    {
        let computed = with_annotation(&format!(
            "&Перед({argument})\nПроцедура BeforeFetch()\nКонецПроцедуры\n"
        ));
        assert!(
            translate(&computed)
                .unwrap_err()
                .contains("must name its base method literally")
        );
    }
}
