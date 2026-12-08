use ibcmd_translation::{
    BslCommonModule, BslModelModule, BslModelOptions, BslModelReference, DictionaryProject,
    KeyCase, Storage, translate_bsl_model,
};

fn dictionary(temp: &tempfile::TempDir, files: &[(&str, &str)]) -> DictionaryProject {
    for (module, values) in files {
        let directory = temp.path().join("src/CommonModules").join(module);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("Module_en.trans"), values).unwrap();
    }
    DictionaryProject::read(temp.path(), "Main").unwrap()
}

fn options() -> BslModelOptions<'static> {
    BslModelOptions {
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
        references: &[],
    }
}

fn module<'a>(resource: &'a str, name: &'a str, text: &'a str) -> BslModelModule<'a> {
    BslModelModule {
        resource,
        owners: &["Main"],
        common_module: Some(BslCommonModule {
            name,
            target_name: None,
            global: false,
        }),
        text,
    }
}

#[test]
fn patched_query_continuations_block_model_translation() {
    let text = include_str!("fixtures/extension_query_edits.bsl");
    let input = [module("CommonModules/Orders/Module", "Orders", text)];
    let error = translate_bsl_model(&input, &[], &options()).unwrap_err();
    assert!(error.to_string().contains("patched BSL strings"));
}

#[test]
fn renames_scoped_bindings_and_cross_module_calls_without_rewriting_literals() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[
            (
                "Orders",
                concat!(
                    "Method.Заголовок.Name=OrderCaption\n",
                    "Method.Заголовок.Param.Вход.Name=OrderValue\n",
                    "Method.Заголовок.Var.Результат.Name=OrderResult\n",
                    "Method.Другой.Var.Результат.Name=OtherResult\n",
                ),
            ),
            (
                "Shipments",
                concat!(
                    "Method.Заголовок.Name=ShipmentCaption\n",
                    "Method.Заголовок.Param.Вход.Name=ShipmentValue\n",
                    "Method.Заголовок.Var.Результат.Name=ShipmentResult\n",
                ),
            ),
        ],
    );
    let order = concat!(
        "\u{feff}&НаСервере\r\n",
        "Функция Заголовок(Вход = Неопределено) Экспорт\r\n",
        "\tПерем Результат;\r\n",
        "\tЕсли ЗначениеЗаполнено(Вход) Тогда\r\n",
        "\t\tРезультат = НСтр(\"ru='Заголовок'; en='Heading'\"); // Результат\r\n",
        "\tКонецЕсли;\r\n",
        "\tВозврат Результат;\r\n",
        "КонецФункции\r\n",
        "Функция Другой()\r\n",
        "\tРезультат = Заголовок();\r\n",
        "\tВозврат Результат;\r\n",
        "КонецФункции\r\n",
    );
    let shipping = concat!(
        "Функция Заголовок(Вход) Экспорт\n",
        "\tПерем Результат;\n",
        "\tРезультат = Orders.Заголовок(Вход);\n",
        "\tВозврат Результат;\n",
        "КонецФункции\n",
    );
    let mut order_module = module("CommonModules/Orders/Module", "Orders", order);
    order_module.common_module.as_mut().unwrap().target_name = Some("OrderMessages");
    let result = translate_bsl_model(
        &[
            order_module,
            module("CommonModules/Shipments/Module", "Shipments", shipping),
        ],
        &[project],
        &options(),
    )
    .unwrap();
    assert!(result[0].text.starts_with(
        "\u{feff}&AtServer\r\nFunction OrderCaption(OrderValue = Undefined) Export\r\n"
    ));
    assert!(
        result[0]
            .text
            .contains("Var OrderResult;\r\n\tIf ValueIsFilled(OrderValue) Then\r\n")
    );
    assert!(
        result[0]
            .text
            .contains("OrderResult = NStr(\"ru='Заголовок'; en='Heading'\"); // Результат\r\n")
    );
    assert!(result[0].text.contains("OtherResult = OrderCaption();"));
    assert_eq!(result[0].methods[0].source, "Заголовок");
    assert_eq!(result[0].methods[0].target, "OrderCaption");
    assert!(
        result[1]
            .text
            .contains("ShipmentResult = OrderMessages.OrderCaption(ShipmentValue);")
    );
}

#[test]
fn literal_query_parameters_and_setters_share_a_binding() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Orders",
            concat!(
                "Method.Заголовок.Name=OrderCaption\n",
                "Method.Заголовок.Param.Фильтр.Name=FilterInput\n",
                "Method.Заголовок.Var.ЗапросДанных.Name=OrderQuery\n",
                "Method.Заголовок.Var.ЗапросДанных.Lines.Param.Фильтр.Name=SqlFilter\n",
            ),
        )],
    );
    let text = concat!(
        "Функция Заголовок(Фильтр = Неопределено) Экспорт\r\n",
        "\tЗапросДанных = Новый Запрос;\r\n",
        "\tЗапросДанных.Текст = \"ВЫБРАТЬ\r\n\t|\t&Фильтр КАК Значение\";\r\n",
        "\tЗапросДанных.УстановитьПараметр(\"Фильтр\", Фильтр);\r\n",
        "\tВозврат ЗапросДанных.Выполнить();\r\n",
        "КонецФункции\r\n",
    );
    let result = translate_bsl_model(
        &[module("CommonModules/Orders/Module", "Orders", text)],
        &[project],
        &options(),
    )
    .unwrap();
    assert!(result[0].text.contains("OrderQuery = New Query;\r\n"));
    assert!(
        result[0]
            .text
            .contains("OrderQuery.Text = \"SELECT\r\n\t|\t&SqlFilter AS Значение\";\r\n")
    );
    assert!(
        result[0]
            .text
            .contains("OrderQuery.SetParameter(\"SqlFilter\", FilterInput);")
    );
    assert!(result[0].text.contains("Return OrderQuery.Execute();"));
}

#[test]
fn literal_query_order_by_follows_renamed_projection_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Orders",
            concat!(
                "Method.Heading.Var.ТекстЗапроса.Lines.Expr.Значение.Alias=DisplayValue\n",
                "Method.Heading.Var.ТекстЗапроса.Lines.Expr.Метка.Alias=Label\n",
            ),
        )],
    );
    let text = concat!(
        "Function Heading()\n",
        "    ТекстЗапроса = Новый Запрос;\n",
        "    ТекстЗапроса.Текст = \"ВЫБРАТЬ 1 КАК Значение, 2 КАК Метка\n",
        "    |ИЗ Справочник.Товары КАК Т\n",
        "    |УПОРЯДОЧИТЬ ПО Значение УБЫВ, Т.Значение, Метка\";\n",
        "EndFunction\n",
    );
    let output = translate_bsl_model(
        &[module("CommonModules/Orders/Module", "Orders", text)],
        &[project],
        &options(),
    )
    .unwrap();
    assert!(
        output[0].text.contains(concat!(
            "SELECT 1 AS DisplayValue, 2 AS Label\n",
            "    |FROM Catalog.Товары AS Т\n",
            "    |ORDER BY DisplayValue DESC, Т.Значение, Label",
        )),
        "{}",
        output[0].text,
    );
}

#[test]
fn renamed_projection_rejects_execution_and_query_escapes() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Orders",
            "Method.Run.Var.OrderQuery.Lines.Expr.Value.Alias=DisplayValue\n",
        )],
    );
    for usage in [
        "Return OrderQuery.Execute();",
        "Return OrderQuery.ExecuteBatch();",
        "Return OrderQuery.Выполнить().Select().Value;",
        "Result = OrderQuery;",
        "Return OrderQuery;",
        "Consume(OrderQuery);",
        "Consume(OrderQuery.Text);",
        "Execute(\"OrderQuery.Execute();\");",
        "Return Eval(\"OrderQuery.Execute()\");",
    ] {
        let text = format!(
            "Function Run()\n    OrderQuery = New Query;\n    OrderQuery.Text = \"SELECT 1 AS Value\";\n    {usage}\nEndFunction\n"
        );
        let error = translate_bsl_model(
            &[module("CommonModules/Orders/Module", "Orders", &text)],
            std::slice::from_ref(&project),
            &options(),
        )
        .unwrap_err();
        assert_eq!(error.line, 4, "{usage}: {error}");
        assert!(
            error.message.contains("query projection alias"),
            "{usage}: {error}"
        );
    }
}

#[test]
fn projection_alias_binding_distinguishes_other_queries_and_shadowing() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Orders",
            concat!(
                "Var.Query.Lines.Expr.Value.Alias=DisplayValue\n",
                "Method.Compare.Var.Compared.Lines.Expr.Value.Alias=DisplayValue\n",
            ),
        )],
    );
    let text = concat!(
        "Var Query;\n",
        "Procedure Configure()\n",
        "    Query = New Query;\n",
        "    Query.Text = \"SELECT &Filter AS Value ORDER BY Value\";\n",
        "    Query.SetParameter(\"Filter\", 1);\n",
        "EndProcedure\n",
        "Procedure ExecuteShadow(Query)\n",
        "    Query.Execute();\n",
        "    Execute(\"Query.Execute();\");\n",
        "EndProcedure\n",
        "Procedure ExecuteOther()\n",
        "    Other = New Query();\n",
        "    Other.Text = \"SELECT 2 AS Value\";\n",
        "    Other.Execute();\n",
        "EndProcedure\n",
        "Function Compare()\n",
        "    Compared = New Query;\n",
        "    Return Compared.Text = \"SELECT 3 AS Value\";\n",
        "EndFunction\n",
    );
    let output = translate_bsl_model(
        &[module("CommonModules/Orders/Module", "Orders", text)],
        &[project],
        &options(),
    )
    .unwrap();
    assert!(
        output[0]
            .text
            .contains("SELECT &Filter AS DisplayValue ORDER BY DisplayValue")
    );
    assert!(
        output[0]
            .text
            .contains("Query.SetParameter(\"Filter\", 1);")
    );
    assert!(output[0].text.contains("    Query.Execute();"));
    assert!(output[0].text.contains("Execute(\"Query.Execute();\");"));
    assert!(
        output[0]
            .text
            .contains("Return Compared.Text = \"SELECT 3 AS Value\";")
    );
    assert!(
        output[0]
            .text
            .contains("Other.Text = \"SELECT 2 AS Value\";\n    Other.Execute();")
    );
}

#[test]
fn renamed_projection_rejects_query_bindings_visible_to_callers() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Orders",
            concat!(
                "Var.Shared.Lines.Expr.Value.Alias=DisplayValue\n",
                "Method.Configure.Var.Parameter.Lines.Expr.Value.Alias=DisplayValue\n",
            ),
        )],
    );
    for text in [
        concat!(
            "Var Shared Export;\n",
            "Shared = New Query;\n",
            "Shared.Text = \"SELECT 1 AS Value\";\n",
        ),
        concat!(
            "Procedure Configure(Parameter)\n",
            "    Parameter = New Query;\n",
            "    Parameter.Text = \"SELECT 1 AS Value\";\n",
            "EndProcedure\n",
        ),
    ] {
        let error = translate_bsl_model(
            &[module("CommonModules/Orders/Module", "Orders", text)],
            std::slice::from_ref(&project),
            &options(),
        )
        .unwrap_err();
        assert_eq!(error.line, 1, "{error}");
        assert!(error.message.contains("query projection alias"), "{error}");
    }
}

#[test]
fn model_failures_never_return_a_partial_module_batch() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Broken",
            concat!("Method.Один.Name=Repeated\n", "Method.Два.Name=repeated\n",),
        )],
    );
    let modules = [
        module(
            "CommonModules/Orders/Module",
            "Orders",
            "Процедура Работает()\nКонецПроцедуры\n",
        ),
        module(
            "CommonModules/Broken/Module",
            "Broken",
            "Процедура Один()\nКонецПроцедуры\nПроцедура Два()\nКонецПроцедуры\n",
        ),
    ];
    let error = translate_bsl_model(&modules, &[project], &options()).unwrap_err();
    assert_eq!(error.resource, "CommonModules/Broken/Module");
    assert!(error.message.contains("collides"));
}

#[test]
fn global_export_collisions_only_block_shared_visibility() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [
        dictionary(
            &temp,
            &[
                ("First", "Method.Alpha.Name=Shared\n"),
                ("Second", "Method.Bravo.Name=shared\n"),
            ],
        ),
        DictionaryProject::read(temp.path(), "Other").unwrap(),
    ];
    let modules = |second_owners: &'static [&'static str]| {
        let mut first = module(
            "CommonModules/First/Module",
            "First",
            "Procedure Alpha() Export\nEndProcedure\n",
        );
        first.common_module.as_mut().unwrap().global = true;
        let mut second = module(
            "CommonModules/Second/Module",
            "Second",
            "Procedure Bravo() Export\nEndProcedure\n",
        );
        second.common_module.as_mut().unwrap().global = true;
        second.owners = second_owners;
        let caller = module(
            "CommonModules/Caller/Module",
            "Caller",
            "Procedure Alpha()\nEndProcedure\nProcedure Run()\n    Alpha();\nEndProcedure\n",
        );
        [first, second, caller]
    };

    for shared_scope in [&["Main"][..], &["Other", "Main"][..]] {
        let error =
            translate_bsl_model(&modules(shared_scope), &dictionaries, &options()).unwrap_err();
        assert!(error.message.contains("global method name collision"));
    }
    let independent = modules(&["Other"]);
    let result = translate_bsl_model(&independent, &dictionaries, &options()).unwrap();
    assert!(result[0].text.contains("Procedure Shared()"));
    assert!(result[1].text.contains("Procedure shared()"));
    assert_eq!(result[2].text, independent[2].text);

    let mut unchanged = modules(&["Main"]);
    unchanged[1].text = unchanged[0].text;
    let result = translate_bsl_model(&unchanged, &[], &options()).unwrap();
    assert_eq!(result[0].text, unchanged[0].text);
    assert_eq!(result[1].text, unchanged[1].text);
}

#[test]
fn global_export_calls_keep_their_effective_owner_and_method() {
    let cases = [
        ("shared", &["Top", "Middle", "Main"][..], "Alpha", None),
        (
            "MiddleBeta",
            &["Top", "Middle", "Main"],
            "Alpha",
            Some("Shared"),
        ),
        (
            "shared",
            &["Top", "Middle", "Main"],
            "Beta",
            Some("TopBeta"),
        ),
        ("shared", &["Top", "Main"], "Alpha", Some("Shared")),
    ];
    for (middle_target, caller_owners, call, expected) in cases {
        let temp = tempfile::tempdir().unwrap();
        let middle_entries = format!("Method.Beta.Name={middle_target}\n");
        let project = dictionary(
            &temp,
            &[
                ("Base", "Method.Alpha.Name=Shared\n"),
                ("Middle", &middle_entries),
                ("Top", "Method.Beta.Name=TopBeta\n"),
            ],
        );
        let projects = [
            project,
            DictionaryProject::read(temp.path(), "Middle").unwrap(),
            DictionaryProject::read(temp.path(), "Top").unwrap(),
        ];
        let mut base = module(
            "CommonModules/Base/Module",
            "Base",
            "Function Alpha() Export\n    Return 1;\nEndFunction\n",
        );
        let mut middle = module(
            "CommonModules/Middle/Module",
            "Middle",
            "Function Beta() Export\n    Return 2;\nEndFunction\n",
        );
        middle.owners = &["Middle"];
        let mut top = module(
            "CommonModules/Top/Module",
            "Top",
            "Function Beta() Export\n    Return 3;\nEndFunction\n",
        );
        top.owners = &["Top"];
        for provider in [&mut base, &mut middle, &mut top] {
            provider.common_module.as_mut().unwrap().global = true;
        }
        let text = format!("Function Read()\n    Return {call}();\nEndFunction\n");
        let mut caller = module("CommonModules/Caller/Module", "Caller", &text);
        caller.owners = caller_owners;
        let result = translate_bsl_model(&[base, middle, top, caller], &projects, &options());
        if let Some(expected) = expected {
            assert!(
                result.unwrap()[3]
                    .text
                    .contains(&format!("Return {expected}();"))
            );
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.resource, "CommonModules/Caller/Module");
            assert_eq!(error.line, 2);
            assert!(
                error
                    .message
                    .contains("would resolve to CommonModules/Middle/Module")
            );
        }
    }
}

#[test]
fn common_module_receivers_cannot_be_captured_by_translated_variables() {
    let cases = [
        (
            "Источник",
            Some("Shared"),
            "Procedure Play()\n    Var Местная;\n    Источник.Run();\nEndProcedure\n",
            "Method.Play.Var.Местная.Name=sHaReD\n",
            None,
        ),
        (
            "Shared",
            None,
            "Var Модульная;\nProcedure Play()\n    Shared.Run();\nEndProcedure\n",
            "Var.Модульная.Name=shared\n",
            None,
        ),
        (
            "Источник",
            Some("Shared"),
            concat!(
                "Var Shared;\nProcedure Play(Shared)\n",
                "    Источник.Run();\nEndProcedure\n",
            ),
            "Var.Shared.Name=ModuleValue\nMethod.Play.Param.Shared.Name=Argument\n",
            Some(concat!(
                "Var ModuleValue;\nProcedure Play(Argument)\n",
                "    Shared.Run();\nEndProcedure\n",
            )),
        ),
    ];
    for (source, target, caller, entries, expected) in cases {
        let temp = tempfile::tempdir().unwrap();
        let project = dictionary(&temp, &[("Caller", entries)]);
        let mut common = module(
            "CommonModules/Source/Module",
            source,
            "Procedure Run() Export\nEndProcedure\n",
        );
        common.common_module.as_mut().unwrap().target_name = target;
        let caller = module("CommonModules/Caller/Module", "Caller", caller);
        let result = translate_bsl_model(&[common, caller], &[project], &options());
        if let Some(expected) = expected {
            assert_eq!(result.unwrap()[1].text, expected);
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.resource, "CommonModules/Caller/Module");
            assert_eq!(error.line, 3);
            assert!(error.message.contains("would be shadowed by variable"));
        }
    }
}

#[test]
fn common_module_receivers_keep_their_visible_owner_after_renaming() {
    let cases = [
        (
            ("Source", Some("Shared")),
            ("Shared", None),
            "Source.BaseRun()",
            None,
        ),
        (
            ("Shared", None),
            ("Closer", Some("shared")),
            "Shared.BaseRun()",
            None,
        ),
        (
            ("Source", Some("Shared")),
            ("Shared", Some("Closer")),
            "Source.BaseRun() + Shared.ExtensionRun()",
            Some("Shared.BaseRun() + Closer.ExtensionRun()"),
        ),
        (
            ("Shared", None),
            ("Shared", None),
            "Shared.ExtensionRun()",
            Some("Shared.ExtensionRun()"),
        ),
        (
            ("Source", Some("Shared")),
            ("Closer", Some("Shared")),
            "Closer.ExtensionRun()",
            Some("Shared.ExtensionRun()"),
        ),
    ];
    for ((base_source, base_target), (near_source, near_target), call, expected) in cases {
        let mut base = module(
            "CommonModules/Base/Module",
            base_source,
            "Function BaseRun() Export\n    Return 1;\nEndFunction\n",
        );
        base.common_module.as_mut().unwrap().target_name = base_target;
        let mut nearer = module(
            "CommonModules/Nearer/Module",
            near_source,
            "Function ExtensionRun() Export\n    Return 2;\nEndFunction\n",
        );
        nearer.common_module.as_mut().unwrap().target_name = near_target;
        nearer.owners = &["Extension", "Main"];
        let caller_text = format!("Function Probe()\n    Return {call};\nEndFunction\n");
        let mut caller = module("CommonModules/Caller/Module", "Caller", &caller_text);
        caller.owners = nearer.owners;
        let result = translate_bsl_model(&[base, nearer, caller], &[], &options());
        if let Some(expected) = expected {
            assert!(
                result.unwrap()[2]
                    .text
                    .contains(&format!("Return {expected};"))
            );
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.resource, "CommonModules/Caller/Module");
            assert_eq!(error.line, 2);
            assert!(
                error
                    .message
                    .contains("would resolve to CommonModules/Nearer/Module")
            );
        }
    }
}

#[test]
fn global_export_calls_cannot_be_captured_by_translated_local_methods() {
    let cases = [
        ("Пуск", "Shared", "Local", "sHaReD", None),
        ("Пуск", "Shared", "Shared", "Shared", None),
        ("Shared", "Shared", "Local", "shared", None),
        ("Пуск", "Shared", "Shared", "Renamed", Some("Renamed")),
    ];
    for (global_source, global_target, local_source, local_target, vacated) in cases {
        let temp = tempfile::tempdir().unwrap();
        let global_entries = format!("Method.{global_source}.Name={global_target}\n");
        let caller_entries = format!("Method.{local_source}.Name={local_target}\n");
        let project = dictionary(
            &temp,
            &[("Global", &global_entries), ("Caller", &caller_entries)],
        );
        let global_text = format!("Procedure {global_source}() Export\nEndProcedure\n");
        let mut global = module("CommonModules/Global/Module", "Global", &global_text);
        global.common_module.as_mut().unwrap().global = true;
        let caller_text = format!(
            "Procedure {local_source}()\nEndProcedure\nProcedure Play()\n    {global_source}();\n    {local_source}();\nEndProcedure\n",
        );
        let caller = module("CommonModules/Caller/Module", "Caller", &caller_text);
        let result = translate_bsl_model(&[global, caller], &[project], &options());
        if let Some(vacated) = vacated {
            assert!(
                result.unwrap()[1]
                    .text
                    .contains(&format!("    {global_target}();\n    {vacated}();"))
            );
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.resource, "CommonModules/Caller/Module");
            assert_eq!(error.line, 4);
            assert!(error.message.contains("would be shadowed by local method"));
        }
    }
}

#[test]
fn platform_calls_cannot_be_captured_by_translated_methods() {
    for call in ["Сообщить", "mEsSaGe"] {
        let temp = tempfile::tempdir().unwrap();
        let project = dictionary(
            &temp,
            &[
                ("Caller", "Method.Помощник.Name=mEsSaGe\n"),
                ("Global", "Method.Помощник.Name=mEsSaGe\n"),
            ],
        );
        let helper = "Procedure Помощник(Text) Export\nEndProcedure\n";
        let caller_text = format!("Procedure Play()\n    {call}(\"Data\");\nEndProcedure\n");
        let local_text = format!("{helper}{caller_text}");
        let local = module("CommonModules/Caller/Module", "Caller", &local_text);
        let error =
            translate_bsl_model(&[local], std::slice::from_ref(&project), &options()).unwrap_err();
        assert_eq!(error.line, 4);
        assert!(error.message.contains("shadowed by local method"));

        let mut global = module("CommonModules/Global/Module", "Global", helper);
        global.common_module.as_mut().unwrap().global = true;
        let caller = module("CommonModules/Caller/Module", "Caller", &caller_text);
        let error = translate_bsl_model(&[global, caller], &[project], &options()).unwrap_err();
        assert_eq!(error.resource, "CommonModules/Caller/Module");
        assert_eq!(error.line, 2);
        assert!(error.message.contains("shadowed by global method"));
    }
}

#[test]
fn platform_fallback_preserves_source_method_precedence_and_unknown_calls() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[
            (
                "Local",
                concat!(
                    "Method.Сообщить.Name=LocalMessage\n",
                    "Method.Helper.Name=Message\n",
                ),
            ),
            (
                "Vacates",
                "Method.Message.Name=LocalMessage\nMethod.Helper.Name=UnknownBuiltin\n",
            ),
            ("Global", "Method.Сообщить.Name=GlobalMessage\n"),
            ("Caller", "Method.Helper.Name=Message\n"),
        ],
    );
    let declarations = "Procedure Helper()\nEndProcedure\n";
    let aliased_call = "Procedure Play()\n    Сообщить(\"Data\");\nEndProcedure\n";
    let local_text =
        format!("Procedure Сообщить(Text)\nEndProcedure\n{declarations}{aliased_call}");
    let local = module("CommonModules/Local/Module", "Local", &local_text);
    let vacates = module(
        "CommonModules/Vacates/Module",
        "Vacates",
        concat!(
            "Procedure Message(Text)\nEndProcedure\n",
            "Procedure Helper()\nEndProcedure\n",
            "Procedure Play()\n    Сообщить(\"Data\");\n",
            "    UnknownBuiltin();\n    Size = sTrLeN(\"Data\");\nEndProcedure\n",
        ),
    );
    let project_ref = std::slice::from_ref(&project);
    let result = translate_bsl_model(&[local, vacates], project_ref, &options()).unwrap();
    assert!(result[0].text.contains("LocalMessage(\"Data\");"));
    assert!(result[1].text.contains("Message(\"Data\");"));
    assert!(result[1].text.contains("    UnknownBuiltin();"));
    assert!(result[1].text.contains("    Size = sTrLeN(\"Data\");"));

    let mut global = module(
        "CommonModules/Global/Module",
        "Global",
        "Procedure Сообщить(Text) Export\nEndProcedure\n",
    );
    global.common_module.as_mut().unwrap().global = true;
    let caller_text = format!("{declarations}{aliased_call}");
    let caller = module("CommonModules/Caller/Module", "Caller", &caller_text);
    let result = translate_bsl_model(&[global, caller], &[project], &options()).unwrap();
    assert!(result[1].text.contains("GlobalMessage(\"Data\");"));
}

#[test]
fn declared_eval_methods_keep_their_source_binding() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[
            ("Local", "Method.Eval.Name=EvaluateLocal\n"),
            ("Global", "Method.Вычислить.Name=EvaluateGlobal\n"),
        ],
    );
    let local = module(
        "CommonModules/Local/Module",
        "Local",
        concat!(
            "Function Eval(Value)\n    Return Value;\nEndFunction\n",
            "Function Read()\n    Return Eval(1);\nEndFunction\n",
        ),
    );
    let mut global = module(
        "CommonModules/Global/Module",
        "Global",
        "Function Вычислить(Value) Export\n    Return Value;\nEndFunction\n",
    );
    global.common_module.as_mut().unwrap().global = true;
    let caller = module(
        "CommonModules/Caller/Module",
        "Caller",
        "Function Read()\n    Return Вычислить(1);\nEndFunction\n",
    );
    let result = translate_bsl_model(&[local, global, caller], &[project], &options()).unwrap();
    assert!(result[0].text.contains("Function EvaluateLocal(Value)"));
    assert!(result[0].text.contains("Return EvaluateLocal(1);"));
    assert!(
        result[1]
            .text
            .contains("Function EvaluateGlobal(Value) Export")
    );
    assert!(result[2].text.contains("Return EvaluateGlobal(1);"));
}

#[test]
fn dynamic_platform_code_rejects_renamed_visible_variables() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[(
            "Caller",
            "Var.Сумма.Name=Total\nMethod.Read.Var.Сумма.Name=Total\n",
        )],
    );
    for code in [
        "Execute(\"Message(Сумма)\");",
        "Выполнить(\"Сообщить(Сумма)\");",
        "Value = Eval(\"Сумма\");",
        "Value = Вычислить(\"Сумма\");",
    ] {
        for before_code in [
            "Var Сумма;\nProcedure Read()\n",
            "Procedure Read()\n    Var Сумма;\n",
        ] {
            let text = format!("{before_code}    {code}\nEndProcedure\n");
            let caller = module("CommonModules/Caller/Module", "Caller", &text);
            let error = translate_bsl_model(&[caller], std::slice::from_ref(&project), &options())
                .unwrap_err();
            assert_eq!(error.line, 3);
            assert!(error.message.contains("dynamic BSL reference"));
        }
    }

    let unrelated_scope = module(
        "CommonModules/Caller/Module",
        "Caller",
        concat!(
            "Procedure Read()\n    Var Сумма;\n    Сумма = 1;\nEndProcedure\n",
            "Function Other()\n    Return Вычислить(\"1 + 1\");\nEndFunction\n",
        ),
    );
    let result = translate_bsl_model(&[unrelated_scope], &[project], &options()).unwrap();
    assert!(result[0].text.contains("Total = 1;"));
    assert!(result[0].text.contains("Return Eval(\"1 + 1\");"));
}

#[test]
fn module_variable_references_keep_their_original_binding() {
    let cases = [
        ("Местная", "sHaReD", "Местная = Модульная;", None),
        (
            "Shared",
            "Local",
            "Shared = Модульная;",
            Some("Local = Shared;"),
        ),
        ("Модульная", "Local", "Модульная = 1;", Some("Local = 1;")),
        ("Местная", "sHaReD", "Местная = 1;", Some("sHaReD = 1;")),
    ];
    for (name, target, statement, expected) in cases {
        let temp = tempfile::tempdir().unwrap();
        let entries = format!("Var.Модульная.Name=Shared\nMethod.Play.Var.{name}.Name={target}\n");
        let project = dictionary(&temp, &[("Caller", &entries)]);
        let caller_text = format!(
            "Var Модульная;\nProcedure Play()\n    Var {name};\n    {statement}\nEndProcedure\n",
        );
        let caller = module("CommonModules/Caller/Module", "Caller", &caller_text);
        let result = translate_bsl_model(&[caller], &[project], &options());
        if let Some(expected) = expected {
            assert!(result.unwrap()[0].text.contains(expected));
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.resource, "CommonModules/Caller/Module");
            assert_eq!(error.line, 4);
            assert!(error.message.contains("would be shadowed by local name"));
        }
    }
}

#[test]
fn metadata_manager_receivers_cannot_be_captured_by_target_symbols() {
    for manager in ["Справочники", "Catalogs"] {
        let temp = tempfile::tempdir().unwrap();
        let project = dictionary(
            &temp,
            &[
                ("Local", "Method.Read.Var.Местная.Name=cAtAlOgS\n"),
                ("Module", "Var.Модульная.Name=Catalogs\n"),
            ],
        );
        let function = format!(
            "Function Read()\n    Return {manager}.CorpusList.ПустаяСсылка();\nEndFunction\n",
        );
        let local_text = function.replace("Read()\n", "Read()\n    Var Местная;\n");
        let module_text = format!("Var Модульная;\n{function}");
        for (resource, name, text) in [
            ("CommonModules/Local/Module", "Local", &local_text),
            ("CommonModules/Module/Module", "Module", &module_text),
        ] {
            let caller = module(resource, name, text);
            let error = translate_bsl_model(&[caller], std::slice::from_ref(&project), &options())
                .unwrap_err();
            assert_eq!(error.resource, resource);
            assert_eq!(error.line, 3);
            assert!(error.message.contains("would be shadowed by variable"));
        }

        let mut common = module(
            "CommonModules/Receiver/Module",
            "Receiver",
            "Procedure Run() Export\nEndProcedure\n",
        );
        common.common_module.as_mut().unwrap().target_name = Some("cAtAlOgS");
        let mut caller = module("CommonModules/Caller/Module", "Caller", &function);
        caller.owners = &["Extension", "Main"];
        let error = translate_bsl_model(&[common, caller], &[], &options()).unwrap_err();
        assert_eq!(error.resource, "CommonModules/Caller/Module");
        assert_eq!(error.line, 2);
        assert!(
            error
                .message
                .contains("would resolve to CommonModules/Receiver/Module")
        );
    }
}

#[test]
fn metadata_manager_fallback_preserves_source_bindings_and_accepts_vacated_names() {
    let temp = tempfile::tempdir().unwrap();
    let project = dictionary(
        &temp,
        &[("Local", "Method.Read.Var.Catalogs.Name=LocalValue\n")],
    );
    let mut common = module(
        "CommonModules/Catalogs/Module",
        "Catalogs",
        "Procedure Run() Export\nEndProcedure\n",
    );
    common.common_module.as_mut().unwrap().target_name = Some("GoodsApi");
    let local = module(
        "CommonModules/Local/Module",
        "Local",
        concat!(
            "Function Read()\n    Var Catalogs;\n",
            "    List = Справочники.CorpusList.ПустаяСсылка();\n",
            "    Return Catalogs.CorpusList.ПустаяСсылка();\nEndFunction\n",
        ),
    );
    let caller = module(
        "CommonModules/Caller/Module",
        "Caller",
        concat!(
            "Function Read()\n    Catalogs.Run();\n",
            "    Return Catalogs.CorpusList.ПустаяСсылка();\nEndFunction\n",
        ),
    );
    let references = [BslModelReference {
        owner: None,
        source: &["Catalogs", "CorpusList"],
        target: &["Catalogs", "OrderLedger"],
    }];
    let result = translate_bsl_model(
        &[common, local, caller],
        &[project],
        &BslModelOptions {
            references: &references,
            ..options()
        },
    )
    .unwrap();
    assert!(
        result[1]
            .text
            .contains("List = Catalogs.OrderLedger.EmptyRef();")
    );
    assert!(
        result[1]
            .text
            .contains("Return LocalValue.CorpusList.ПустаяСсылка();")
    );
    assert!(result[2].text.contains("GoodsApi.Run();"));
    assert!(
        result[2]
            .text
            .contains("Return GoodsApi.CorpusList.ПустаяСсылка();")
    );
}

#[test]
fn applies_a_typed_metadata_reference_and_reports_a_dynamic_query() {
    let text = concat!(
        "Функция Заголовок(Текст) Экспорт\n",
        "\tЗапросДанных = Новый Запрос;\n",
        "\tЗапросДанных.Текст = \"ВЫБРАТЬ \" + Текст;\n",
        "\tВозврат Справочники.CorpusList.ПустаяСсылка();\n",
        "КонецФункции\n",
    );
    let references = [BslModelReference {
        owner: None,
        source: &["Catalogs", "CorpusList"],
        target: &["Catalogs", "OrderLedger"],
    }];
    let result = translate_bsl_model(
        &[module("CommonModules/Orders/Module", "Orders", text)],
        &[],
        &BslModelOptions {
            references: &references,
            ..options()
        },
    )
    .unwrap();
    assert!(
        result[0]
            .text
            .contains("Return Catalogs.OrderLedger.EmptyRef();")
    );
    assert!(result[0].text.contains(".Text = \"ВЫБРАТЬ \" + Текст;"));
    assert!(
        result[0]
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("dynamic"))
    );
}
