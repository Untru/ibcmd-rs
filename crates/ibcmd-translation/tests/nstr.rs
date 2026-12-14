use ibcmd_translation::{
    DictionaryProject, KeyCase, NstrOptions, NstrPlaceholderPolicy, NstrStatus, Storage,
    preview_nstr, translate_nstr,
};
use std::fs;

fn dictionary(root: &std::path::Path, entries: &str) -> DictionaryProject {
    let file = root.join("src/CommonModules/Labels/Module_ro.lstr");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, entries).unwrap();
    DictionaryProject::read(root, "Main").unwrap()
}

fn options() -> NstrOptions<'static> {
    NstrOptions {
        resource: "CommonModules/Labels/Module",
        owners: &["Main"],
        source_language: "en",
        target_languages: &["ro"],
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
        placeholder_policy: NstrPlaceholderPolicy::Validate,
        fill_from_source: false,
    }
}

#[test]
fn continuations_use_the_literal_column_and_existing_indents() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Caption.NStr.Invalid\\ address.Lines=Adresă nevalidă\n\
         Method.Caption.NStr.First\\nSecond\\nThird.Lines=Unu\\nDoi\n",
    )];
    let source = concat!(
        "Procedure Caption()\n",
        "\t\tRaise NStr(\"en = 'Invalid address'\");\n",
        "\tReturn NStr(\"en = 'First\n",
        "\t\t|Second\n",
        "\t |Third'\");\n",
        "EndProcedure\n",
    );
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(
        result.text,
        concat!(
            "Procedure Caption()\n",
            "\t\tRaise NStr(\"en = 'Invalid address';\n",
            "\t\t\t\t\t|ro = 'Adresă nevalidă'\");\n",
            "\tReturn NStr(\"en = 'First\n",
            "\t\t|Second\n",
            "\t |Third';\n",
            "\t |ro = 'Unu\n",
            "\t |Doi'\");\n",
            "EndProcedure\n",
        )
    );
}

#[test]
fn marketplace_log_translations_match_language_tool_layout() {
    let source = concat!(
        "Function NameForLogEvents() Export\r\n",
        "\tReturn NStr(\"en = 'Marketplace integration'\");\r\n",
        "EndFunction\r\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let key = "Method.NameForLogEvents.NStr.Marketplace\\ integration.Lines";
    dictionary(root, &format!("{key}=Integrare cu marketplace-uri\n"));
    fs::write(
        root.join("src/CommonModules/Labels/Module_ru.lstr"),
        format!("{key}=Интеграция с маркетплейсами\n"),
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(root, "Main").unwrap()];
    let mut settings = options();
    settings.target_languages = &["ro", "ru"];

    let result = translate_nstr(source, &dictionaries, &settings).unwrap();
    assert_eq!(
        result.text,
        concat!(
            "Function NameForLogEvents() Export\r\n",
            "\tReturn NStr(\"ru = 'Интеграция с маркетплейсами';\r\n",
            "\t\t\t\t|en = 'Marketplace integration';\r\n",
            "\t\t\t\t|ro = 'Integrare cu marketplace-uri'\");\r\n",
            "EndFunction\r\n",
        )
    );
    let repeated = translate_nstr(&result.text, &dictionaries, &settings).unwrap();
    assert_eq!(repeated.text, result.text);
}

#[test]
fn query_extension_directives_do_not_block_neighboring_nstr() {
    let source = include_str!("fixtures/extension_query_edits.bsl");
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Caption.NStr.Order\\ %1.Lines=Comandă %1\n",
    )];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    let line_break = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    assert_eq!(
        result.text,
        source.replace(
            "en = 'Order %1'",
            &format!("en = 'Order %1';{line_break}\t\t\t\t|ro = 'Comandă %1'")
        )
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].status, NstrStatus::Translated);
}

#[test]
fn language_tool_policy_uses_dictionary_text_and_reports_placeholder_mismatch() {
    let source = "Function Caption()\n    Return NStr(\"en = 'Item %1'\");\nEndFunction\n";
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Caption.NStr.Item\\ %1.Lines=Articol %2\n",
    )];
    let mut compatibility = options();
    compatibility.placeholder_policy = NstrPlaceholderPolicy::LanguageTool;
    let preview = preview_nstr(source, &dictionaries, &compatibility).unwrap();
    assert_eq!(preview[0].status, NstrStatus::Translated);
    assert_eq!(preview[0].value.as_deref(), Some("Articol %2"));
    assert!(
        preview[0]
            .description
            .as_deref()
            .unwrap()
            .contains("changed placeholders")
    );
    assert_eq!(preview[0].origins[0].line, 1);
    let applied = translate_nstr(source, &dictionaries, &compatibility).unwrap();
    assert_eq!(
        applied.text,
        concat!(
            "Function Caption()\n",
            "    Return NStr(\"en = 'Item %1';\n",
            "\t\t\t\t|ro = 'Articol %2'\");\n",
            "EndFunction\n",
        )
    );
    assert_eq!(applied.findings[0].description, preview[0].description);
    assert!(translate_nstr(source, &dictionaries, &options()).is_err());
}

#[test]
fn separate_methods_get_different_values_and_explicit_language_argument_is_preserved() {
    let source = concat!(
        "Function Heading() Export\r\n",
        "\tReturn NStr(\"en = 'Order %1'; ru = 'Заказ %1'\", \"ro\");\r\n",
        "EndFunction\r\n",
        "\r\n",
        "Function Shipping() Export\r\n",
        "\tReturn NStr(\"en = 'Order %1'\");\r\n",
        "EndFunction\r\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.Order\\ %1.Lines=Comanda %1\nMethod.Shipping.NStr.Order\\ %1.Lines=Expediere %1\n",
    )];
    let first = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(
        first.text,
        concat!(
            "Function Heading() Export\r\n",
            "\tReturn NStr(\"ru = 'Заказ %1';\r\n",
            "\t\t\t\t|en = 'Order %1';\r\n",
            "\t\t\t\t|ro = 'Comanda %1'\", \"ro\");\r\n",
            "EndFunction\r\n",
            "\r\n",
            "Function Shipping() Export\r\n",
            "\tReturn NStr(\"en = 'Order %1';\r\n",
            "\t\t\t\t|ro = 'Expediere %1'\");\r\n",
            "EndFunction\r\n",
        )
    );
    assert_eq!(first.findings[0].line, 2);
    assert_eq!(first.findings[0].status, NstrStatus::Translated);
    assert_eq!(first.findings[1].line, 6);
    let second = translate_nstr(&first.text, &dictionaries, &options()).unwrap();
    assert_eq!(second.text, first.text);
    assert!(
        second
            .findings
            .iter()
            .all(|finding| finding.status == NstrStatus::Unchanged)
    );
}

#[test]
fn russian_nstr_and_multiline_values_preserve_quotes_and_placeholders() {
    let source = concat!(
        "\u{feff}Функция Заголовок() Экспорт\r\n",
        "\tВозврат НСтр(\"en = 'O''Brien %1;\r\n",
        "\t\t|\"\"label\"\" %2'; ru = 'Метка %1 %2'\");\r\n",
        "КонецФункции\r\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Заголовок.NStr.O'Brien\\ %1;\\n\"label\"\\ %2.Lines=%2 anunț\\nO'Brien %1\n",
    )];
    let translated = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert!(translated.text.starts_with('\u{feff}'));
    assert!(
        translated
            .text
            .contains("en = 'O''Brien %1;\r\n\t\t|\"\"label\"\" %2'")
    );
    assert!(translated.text.contains("ru = 'Метка %1 %2'"));
    assert!(
        translated
            .text
            .contains("ro = '%2 anunț\r\n\t\t|O''Brien %1'")
    );
    assert_eq!(translated.findings[0].status, NstrStatus::Translated);
    assert_eq!(
        translate_nstr(&translated.text, &dictionaries, &options())
            .unwrap()
            .text,
        translated.text
    );
}

#[test]
fn comments_between_continuations_are_kept_without_changing_lookup_values() {
    let query = concat!(
        "\tQuery = \"SELECT\r\n",
        "\t\t// Query details: \"%Ignore%\"\r\n",
        "\t\t|Field\";\r\n",
    );
    let literal = concat!(
        "\tReturn NStr(\"en = 'First\r\n",
        "\t\t// Keep this source comment with its continuation.\r\n",
        "\t\t// The text containing \"quote\" and %Marker% is not part of the key.\r\n",
        "\t\t|Second';\r\n",
        "\t\t// Keep the comment between language variants.\r\n",
        "\t\t|ro = 'Vechi\r\n",
        "\t\t// Keep the old translation comment too.\r\n",
        "\t\t|Rând'\");\r\n",
    );
    let source = format!("Function Heading()\r\n{query}{literal}EndFunction\r\n");
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.First\\nSecond.Lines=Nou\n",
    )];

    let result = translate_nstr(&source, &dictionaries, &options()).unwrap();
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].line, 5);
    assert_eq!(result.findings[0].source.as_deref(), Some("First\nSecond"));
    assert_eq!(result.findings[0].status, NstrStatus::Translated);
    assert!(result.text.contains(query));
    assert!(result.text.contains(concat!(
        "\t\t// The text containing \"quote\" and %Marker% is not part of the key.\r\n",
        "\t\t|Second';\r\n",
        "\t\t// Keep the comment between language variants.\r\n",
        "\t\t|ro = 'Nou'\"",
        "\r\n\t\t// Keep the old translation comment too.\r\n",
        "\t\t);",
    )));
    let second = translate_nstr(&result.text, &dictionaries, &options()).unwrap();
    assert_eq!(second.findings[0].status, NstrStatus::Unchanged);
    assert_eq!(second.text, result.text);
}

#[test]
fn comments_qualified_calls_and_computed_arguments_do_not_change() {
    let source = concat!(
        "Procedure ShowText() Export\n",
        "\t// NStr(\"en = 'Ignored'\")\n",
        "\tValue = NStr(Prefix + Suffix);\n",
        "\tOther = NStr(\"en = 'One'\" + Tail);\n",
        "\tLocalValue = Obj.NStr(\"en = 'Ignored'\");\n",
        "EndProcedure\n",
    );
    let result = translate_nstr(source, &[], &options()).unwrap();
    assert_eq!(result.text, source);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|finding| finding.line)
            .collect::<Vec<_>>(),
        [3, 4]
    );
    assert!(
        result
            .findings
            .iter()
            .all(|finding| finding.status == NstrStatus::Unsupported)
    );
}

#[test]
fn malformed_nstr_keeps_its_literal_and_allows_other_calls_to_translate() {
    let source = concat!(
        "Procedure Heading()\n",
        "    Message(NStr(\"en = 'Broken' ro = 'Vechi'\"));\n",
        "    Message(NStr(\"en = 'Ready'\"));\n",
        "EndProcedure\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.Broken.Lines=Never applied\nMethod.Heading.NStr.Ready.Lines=Gata\n",
    )];

    let report = preview_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(report.len(), 2);
    assert_eq!(report[0].status, NstrStatus::Unsupported);
    assert_eq!(report[0].line, 2);
    assert_eq!(report[1].status, NstrStatus::Translated);
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(result.text.lines().nth(1), source.lines().nth(1));
    assert!(result.text.contains("ro = 'Gata'"));
}

#[test]
fn contextual_nstr_literals_are_translated_outside_the_builtin_call() {
    let source = concat!(
        "Procedure Heading()\n",
        "    FillDescription(Item, Describe(Kind, Code), \"en = 'Export'\"); // @НСтр-2\n",
        "    Description = StrTemplate(\"en = '%1'\", Percent);\n",
        "    Pattern = \"en = 'Saved %1'\"; // @NStr\n",
        "    Other = \"en = 'Saved %1'\";\n",
        "    Ignored = \"en = 'Export'\" + Suffix;\n",
        "EndProcedure\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        concat!(
            "Method.Heading.NStr.Export.Lines=Exportat\n",
            "Method.Heading.Var.Description.NStr.%1.Lines=%1\n",
            "Method.Heading.Var.Pattern.NStr.Saved\\ %1.Lines=Salvat %1\n",
        ),
    )];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(result.findings.len(), 3);
    assert!(result.text.contains("ro = 'Exportat'"));
    assert!(result.text.contains("ro = '%1'"));
    assert!(result.text.contains("ro = 'Salvat %1'\"; // @NStr"));
    assert!(result.text.contains("Other = \"en = 'Saved %1'\";"));
    assert!(
        result
            .text
            .contains("Ignored = \"en = 'Export'\" + Suffix;")
    );
    assert_eq!(
        translate_nstr(&result.text, &dictionaries, &options())
            .unwrap()
            .text,
        result.text
    );

    fs::write(
        temp.path().join("src/common_ro.lsdict"),
        "#Translations for: common-interface\nExport=Traducere comună\nSaved\\ %1=Șablon comun %1\n",
    )
    .unwrap();
    let dictionaries = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let mut settings = options();
    settings.storages = &[Storage::Common, Storage::Context];
    let result = translate_nstr(source, &dictionaries, &settings).unwrap();
    assert!(result.text.contains("ro = 'Traducere comună'"));
    assert!(result.text.contains("ro = 'Șablon comun %1'"));
    assert!(result.text.contains("Other = \"en = 'Saved %1'\";"));
}

fn edt_options() -> NstrOptions<'static> {
    NstrOptions {
        key_case: KeyCase::LanguageToolContext {
            case_sensitive: false,
        },
        target_languages: &["ro", "ru"],
        fill_from_source: true,
        ..options()
    }
}

#[test]
fn edt_recognizes_localized_literals_and_fills_missing_languages() {
    let source = concat!(
        "Function Caption()\n",
        "    Fill(Item, \"Title\", \"en = 'Save'\"); // @NStr-2\n",
        "    Raise \"en = 'Error'\";\n",
        "    Return \"en = 'Next'\"; // @NStr-1\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dict = dictionary(temp.path(), "Method.Caption.NStr.Save.Lines=Salvare\n");
    let text = translate_nstr(source, &[dict], &edt_options())
        .unwrap()
        .text;
    assert!(text.contains("ru = 'Save'") && text.contains("ro = 'Salvare'"));
    assert!(text.contains("ru = 'Error'") && text.contains("ro = 'Next'"));
}

#[test]
fn edt_literal_annotations_override_nstr_inference() {
    let source = concat!(
        "Procedure Render()\n",
        "    Add(\"Key\", NStr(\"en = 'Keep'\")); // @NON-NLS-1\n",
        "    Add(NStr(\"en = 'Skip'\"), \"Key\"); //@NON-NLS-1, @NON-NLS-2\n",
        "    Add(NStr(\"ru = 'A';\n        |en = 'B'\")); // @query-part\n",
        "    Raise NStr(\"en = 'Failure'\" + Suffix);\n",
        "    Add(NStr(\"en = 'Send'\"), \"user@example.org\n        |next line\");\n",
        "EndProcedure\n",
    );
    let text = translate_nstr(source, &[], &edt_options()).unwrap().text;
    assert!(text.contains("ro = 'Keep'"));
    assert!(text.contains("NStr(\"en = 'Skip'\")"));
    assert!(!text.contains("ro = 'B'"));
    assert!(text.contains("ro = 'Failure'\" + Suffix"));
    assert!(text.contains("ro = 'Send'") && text.contains("user@example.org"));
}

#[test]
fn edt_decimal_ending_in_dot_before_then_starts_a_new_assignment() {
    let source = "Procedure Save()\nIf Row.Amount = 0. Then\nErrorText = NStr(\"en = 'Empty'\");\nEndIf;\nEndProcedure";
    let temp = tempfile::tempdir().unwrap();
    let dict = dictionary(
        temp.path(),
        "Method.Save.Var.ErrorText.NStr.Empty.Lines=Gol\n",
    );
    let result = translate_nstr(source, &[dict], &edt_options()).unwrap();
    assert!(result.text.contains("ro = 'Gol'"));
}

#[test]
fn edt_assignment_does_not_use_the_method_level_key() {
    let temp = tempfile::tempdir().unwrap();
    let projects = [dictionary(
        temp.path(),
        "Method.Notice.NStr.Operation\\ failed.Lines=Operațiune eșuată\n",
    )];
    let source = concat!(
        "Procedure Notice()\n",
        "\tFailure = NStr(\"en = 'Operation failed'\");\n",
        "\tExplanation = Describe(NStr(\"en = 'Operation failed'\"));\n",
        "\tNotification.Text = NStr(\"en = 'Operation failed'\");\n",
        "\tNotification.Text.Value = NStr(\"en = 'Operation failed'\");\n",
        "\tNotifications[Index] = NStr(\"en = 'Operation failed'\");\n",
        "\tRaise NStr(\"en = 'Operation failed'\");\n",
        "EndProcedure\n",
    );
    let options = NstrOptions {
        key_case: KeyCase::LanguageToolContext {
            case_sensitive: false,
        },
        fill_from_source: true,
        ..options()
    };
    let result = translate_nstr(source, &projects, &options).unwrap();
    assert_eq!(result.findings.len(), 6);
    let receivers = ["Failure", "Explanation", "Notification"];
    for (finding, name) in result.findings.iter().zip(receivers) {
        let key = format!("Method.Notice.Var.{name}.NStr.Operation failed.Lines");
        assert_eq!(finding.key.as_deref(), Some(key.as_str()));
        assert_eq!(finding.value.as_deref(), Some("Operation failed"));
        assert!(finding.origins.is_empty());
    }
    for finding in &result.findings[receivers.len()..] {
        assert_eq!(finding.value.as_deref(), Some("Operațiune eșuată"));
        assert_eq!(
            finding.key.as_deref(),
            Some("Method.Notice.NStr.Operation failed.Lines")
        );
    }
}

#[test]
fn edt_nested_assignment_uses_one_key_across_languages() {
    let temp = tempfile::tempdir().unwrap();
    let module = temp.path().join("src/CommonModules/Labels");
    fs::create_dir_all(&module).unwrap();
    let method = "Method.Notice.NStr.Failed.Lines";
    let key = "Method.Notice.Var.Detail.NStr.Failed.Lines";
    fs::write(module.join("Module_ro.lstr"), format!("{method}=Eșec\n")).unwrap();
    fs::write(
        module.join("Module_ru.lstr"),
        format!("{method}=Ошибка\n{key}=Сбой\n"),
    )
    .unwrap();
    let projects = [DictionaryProject::read(temp.path(), "Main").unwrap()];
    let source = concat!(
        "Procedure Notice()\n",
        "\tDetail = Text.Describe(\n",
        "\t\tNStr(\"en = 'Failed'\"));\n",
        "EndProcedure\n",
    );
    let options = NstrOptions {
        key_case: KeyCase::LanguageToolContext {
            case_sensitive: false,
        },
        target_languages: &["ro", "ru"],
        fill_from_source: true,
        ..options()
    };
    let result = translate_nstr(source, &projects, &options).unwrap();
    assert!(result.text.contains("ro = 'Failed'"));
    assert!(result.text.contains("ru = 'Сбой'"));
    let [ro, ru] = result.findings.as_slice() else {
        panic!("expected one finding per language");
    };
    assert_eq!(ro.key.as_deref(), Some(key));
    assert!(ro.origins.is_empty());
    assert_eq!(ru.key.as_deref(), Some(key));
    assert_eq!(ru.origins[0].line, 2);
}

#[test]
fn builtin_nstr_uses_the_enclosing_assignment_for_context_keys() {
    let source = concat!(
        "Procedure Heading()\n",
        "    Info.Presentation = NStr(\"en = 'Revenue'\", LanguageCode);\n",
        "    Message = Text.Substitute(\n",
        "        NStr(\"en = 'Incorrect type (%1)'\"), Kind);\n",
        "    If AnotherFlag And\n",
        "        Kind = NStr(\"en = 'Other'\") Then\n",
        "        Return;\n",
        "    EndIf;\n",
        "    Try\n",
        "        Primary = NStr(\"en = 'Trying'\");\n",
        "    Except\n",
        "        Secondary = NStr(\"en = 'Retry'\");\n",
        "    EndTry;\n",
        "    Return NStr(\"en = 'Done'\");\n",
        "EndProcedure\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        concat!(
            "Method.Heading.Var.Info.NStr.Revenue.Lines=Venit\n",
            "Method.Heading.Var.Message.NStr.Incorrect\\ type\\ (%1).Lines=Tip incorect (%1)\n",
            "Method.Heading.Var.Kind.NStr.Other.Lines=Valoare atribuită\n",
            "Method.Heading.NStr.Other.Lines=Altă valoare\n",
            "Method.Heading.Var.Primary.NStr.Trying.Lines=Se încearcă\n",
            "Method.Heading.Var.Secondary.NStr.Retry.Lines=Reîncercați\n",
            "Method.Heading.NStr.Done.Lines=Gata\n",
        ),
    )];
    let translated = translate_nstr(source, &dictionaries, &options()).unwrap();
    for text in [
        "Venit",
        "Tip incorect (%1)",
        "Altă valoare",
        "Se încearcă",
        "Reîncercați",
        "Gata",
    ] {
        assert!(translated.text.contains(&format!("ro = '{text}'")));
    }
    assert!(!translated.text.contains("Valoare atribuită"));
}

#[test]
fn changed_placeholder_refuses_a_module_plan() {
    let source = "Function Heading()\n\tReturn NStr(\"en = '%%3 %1 %2'\");\nEndFunction\n";
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.%%3\\ %1\\ %2.Lines=%%3 %2\n",
    )];
    let error = translate_nstr(source, &dictionaries, &options())
        .err()
        .unwrap();
    assert_eq!(error.line, 2);
    assert!(error.message.contains("changed placeholders"));
    let report = preview_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(report[0].status, NstrStatus::InvalidTranslation);
    assert_eq!(report[0].source.as_deref(), Some("%%3 %1 %2"));
    assert_eq!(report[0].value.as_deref(), Some("%%3 %2"));
    assert_eq!(report[0].origins[0].line, 1);
}

#[test]
fn preview_keeps_a_conflict_alongside_an_unrelated_call() {
    let source = "Procedure Heading()\nMessage(NStr(\"en='Order'\"));\nMessage(NStr(\"en='Ship'; ro='Vechi'\"));\nEndProcedure\n";
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.Order.Lines=A\nMethod.Heading.NStr.Order.Lines=B\nMethod.Heading.NStr.Ship.Lines=Expediere\n",
    )];
    let report = preview_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(report[0].status, NstrStatus::Conflict);
    assert_eq!(report[0].origins.len(), 2);
    assert_eq!(report[1].status, NstrStatus::Translated);
    assert_eq!(report[1].previous.as_deref(), Some("Vechi"));
    assert_eq!(report[1].value.as_deref(), Some("Expediere"));
    assert!(translate_nstr(source, &dictionaries, &options()).is_err());
}

#[test]
fn percent_escape_is_literal_and_placeholder_order_can_change() {
    let source = "Function Heading()\n\tReturn NStr(\"en = '%%3 %1 %2'\");\nEndFunction\n";
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.%%3\\ %1\\ %2.Lines=%2 procent %%3 %1\n",
    )];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert!(result.text.contains("ro = '%2 procent %%3 %1'"));
}

#[test]
fn named_placeholders_preserve_delimiters_unicode_identity_and_count() {
    let source = concat!(
        "Function Heading()\n",
        "\tReturn NStr(\"en = 'Order %User% [Документ] %User% %1 %%Text%%'\");\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let key = "Method.Heading.NStr.Order\\ %User%\\ [Документ]\\ %User%\\ %1\\ %%Text%%.Lines";
    for value in [
        "Comanda %1 [Документ] %User%",
        "Comanda %1 [Документ] %User% %Utilizator%",
        "Comanda %1 %Документ% %User% %User%",
        "Comanda %1 [Документ] %user% %user%",
        "Comanda %1 [Документ] %User% %User% %Text%",
    ] {
        let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
        let report = preview_nstr(source, &dictionaries, &options()).unwrap();
        assert_eq!(report[0].status, NstrStatus::InvalidTranslation, "{value}");
        let error = translate_nstr(source, &dictionaries, &options()).unwrap_err();
        assert!(error.message.contains("changed placeholders"), "{error}");
    }

    let value = "Comanda %(1)0 %User% [Документ] %%Text tradus%% %User%";
    let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert!(result.text.contains(&format!("ro = '{value}'")));
    assert_eq!(result.findings[0].status, NstrStatus::Translated);
}

#[test]
fn parenthesized_placeholders_are_validated_by_argument_number() {
    let source = concat!(
        "Function Heading(Number, Label)\n",
        "\tReturn StrTemplate(NStr(\"en = 'Order %(1)0 %2 %%(3)'\"), Number, Label);\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let key = "Method.Heading.NStr.Order\\ %(1)0\\ %2\\ %%(3).Lines";

    for value in ["Comanda %2 %%(3)", "Comanda %1 %2 %(3)", "Comanda %1 %(1)0"] {
        let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
        let preview = preview_nstr(source, &dictionaries, &options()).unwrap();
        assert_eq!(preview[0].status, NstrStatus::InvalidTranslation, "{value}");
        assert!(translate_nstr(source, &dictionaries, &options()).is_err());
    }

    let value = "Comanda %(2)0 %1 %%(3)";
    let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert!(result.text.contains(&format!("ro = '{value}'")));
    assert_eq!(result.findings[0].status, NstrStatus::Translated);
}

#[test]
fn malformed_numeric_placeholders_cannot_be_introduced() {
    let source = concat!(
        "Function Heading(Number)\n",
        "\tReturn StrTemplate(NStr(\"en = 'Order %1'\"), Number);\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let key = "Method.Heading.NStr.Order\\ %1.Lines";
    let mut compatibility = options();
    compatibility.placeholder_policy = NstrPlaceholderPolicy::LanguageTool;
    for malformed in ["%(3", "%(3x)", "%(0)"] {
        let value = format!("Comanda %1 {malformed}");
        let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
        let preview = preview_nstr(source, &dictionaries, &options()).unwrap();
        assert_eq!(preview[0].status, NstrStatus::InvalidTranslation, "{value}");
        let error = translate_nstr(source, &dictionaries, &options())
            .expect_err("a malformed placeholder must block apply");
        assert!(error.message.contains("malformed placeholder"), "{error}");
        assert!(translate_nstr(source, &dictionaries, &compatibility).is_err());
    }

    let value = "%1 at 95%(before tax); escaped %%(3";
    let dictionaries = [dictionary(temp.path(), &format!("{key}={value}\n"))];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert!(result.text.contains(&format!("ro = '{value}'")));
    assert_eq!(result.findings[0].status, NstrStatus::Translated);
}

#[test]
fn dictionary_line_breaks_round_trip_through_bsl_continuations() {
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.Order\\ %1.Lines=Comanda %1\\r\\n\\nLinie\\rUltima\n",
    )];
    let value = "Comanda %1\n\nLinie\nUltima";
    for line_break in ["\n", "\r\n", "\r"] {
        let module = [
            "Function Heading()",
            "\tReturn NStr(\"en = 'Order %1'\");",
            "EndFunction",
            "",
        ]
        .join(line_break);
        let result = translate_nstr(&module, &dictionaries, &options()).unwrap();
        let again = preview_nstr(&result.text, &dictionaries, &options()).unwrap();
        assert_eq!(again[0].status, NstrStatus::Unchanged, "{line_break:?}");
        assert_eq!(again[0].previous.as_deref(), Some(value));
        assert_eq!(again[0].value.as_deref(), Some(value));
        assert_eq!(result.findings[0].value.as_deref(), Some(value));
        assert!(result.text.contains(&format!(
            "ro = 'Comanda %1{line_break}\t\t\t\t|{line_break}\t\t\t\t|Linie{line_break}\t\t\t\t|Ultima'"
        )));
        let repeated = translate_nstr(&result.text, &dictionaries, &options()).unwrap();
        assert_eq!(repeated.text, result.text);
    }
}

#[test]
fn a_module_method_with_the_platform_name_blocks_builtin_assumption() {
    let source = concat!(
        "Function NStr(Value) Export\n",
        "\tReturn Value;\n",
        "EndFunction\n",
        "\n",
        "Function Heading()\n",
        "\tReturn NStr(\"en = 'Order %1'\");\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        "Method.Heading.NStr.Order\\ %1.Lines=Comanda %1\n",
    )];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(result.text, source);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].status, NstrStatus::Unsupported);
    assert_eq!(result.findings[0].line, 6);
}

#[test]
fn source_fallback_preserves_inline_variants_and_context_priority() {
    let source = concat!(
        "Function Caption()\n",
        "\tNStr(\"en = 'Absent %1'\");\n",
        "\tNStr(\"en = 'Empty'; ro = ''\");\n",
        "\tNStr(\"en = 'Keep'; ro = 'Păstrat'\");\n",
        "\tNStr(\"en = 'Listed'; ro = 'Vechi'\");\n",
        "\tNStr(\"en = '  '\");\n",
        "\tText = \"en = 'Unproven'\";\n",
        "EndFunction\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        concat!(
            "Method.Caption.NStr.Empty.Lines=\n",
            "Method.Caption.NStr.Keep.Lines=\n",
            "Method.Caption.NStr.Listed.Lines=Tradus\n",
        ),
    )];
    let mut settings = options();
    settings.fill_from_source = true;

    let preview = preview_nstr(source, &dictionaries, &settings).unwrap();
    let result = translate_nstr(source, &dictionaries, &settings).unwrap();
    for findings in [&preview, &result.findings] {
        let decisions = findings
            .iter()
            .map(|finding| (finding.status, finding.value.as_deref()))
            .collect::<Vec<_>>();
        assert_eq!(
            decisions,
            [
                (NstrStatus::Translated, Some("Absent %1")),
                (NstrStatus::Translated, Some("Empty")),
                (NstrStatus::Unchanged, Some("Păstrat")),
                (NstrStatus::Translated, Some("Tradus")),
            ],
        );
        assert!(findings[0].origins.is_empty());
        assert_eq!(findings[1].origins[0].line, 1);
        assert_eq!(findings[3].origins[0].line, 3);
    }
    assert!(result.text.contains("ro = 'Absent %1'"));
    assert!(result.text.contains("ro = 'Empty'"));
    assert!(
        result
            .text
            .contains("\tNStr(\"en = 'Keep'; ro = 'Păstrat'\");")
    );
    assert!(result.text.contains("ro = 'Tradus'"));
    assert!(result.text.contains("\tNStr(\"en = '  '\");"));
    assert!(result.text.contains("\tText = \"en = 'Unproven'\";"));
    assert_eq!(
        translate_nstr(&result.text, &dictionaries, &settings)
            .unwrap()
            .text,
        result.text,
    );
}

#[test]
fn source_fallback_preview_uses_edt_preferences_without_a_module_dictionary() {
    use ibcmd_edt::TranslationSourceFormat;
    use ibcmd_translation::{
        Domain, InterfacePart, InterfaceSelection, PreviewOptions, PreviewStatus,
        fills_empty_nstr_translations, preview_interface,
    };
    use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
    use std::collections::BTreeMap;

    let make_entry = |path, text: &str| {
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
    };
    let module = make_entry(
        "src/CommonModules/Labels/Module.bsl",
        "Function Caption()\n\tReturn NStr(\"en = 'Example'\");\nEndFunction\n",
    );
    let active = SourceTree::new(vec![
        module.clone(),
        make_entry(
            ".settings/com.e1c.langtool.v8.dt.prefs",
            "eclipse.preferences.version=1\ntranslationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
        ),
    ])
    .unwrap();
    let inactive = SourceTree::new(vec![module]).unwrap();
    let selected = InterfaceSelection::new(
        &["ro".to_owned()],
        BTreeMap::from([("ro".to_owned(), vec![InterfacePart::Nstr])]),
    )
    .unwrap();
    let preview_options = PreviewOptions {
        format: TranslationSourceFormat::Edt,
        domain: Domain::Interface,
        owners: &["Main"],
        source_language: "en",
        target_languages: &["ro"],
        storages: &[Storage::Context],
        key_case: KeyCase::Exact,
        scopes: &[],
        placeholder_policy: NstrPlaceholderPolicy::Validate,
        fill_empty_from_source: false,
    };
    let report = preview_interface(&active, &[], &preview_options, &selected).unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].status, PreviewStatus::Translated);
    assert_eq!(report.entries[0].value.as_deref(), Some("Example"));
    let report = preview_interface(&inactive, &[], &preview_options, &selected).unwrap();
    assert_eq!(report.entries[0].status, PreviewStatus::Missing);
    assert!(
        !fills_empty_nstr_translations(&active, TranslationSourceFormat::Edt, &[Storage::Common])
            .unwrap()
    );
    assert!(
        !fills_empty_nstr_translations(
            &active,
            TranslationSourceFormat::DesignerXml,
            &[Storage::Context]
        )
        .unwrap()
    );
}

#[test]
fn declared_parameters_have_separate_context_from_local_assignment() {
    let source = concat!(
        "Procedure Caption(Val Prefix = \", ignored\", ResultMessage = Undefined) Export\n",
        "\tresultMESSAGE.Text = StrTemplate(NStr(\"en = 'Saved %1'\"), Prefix);\n",
        "\tCaptionText = StrTemplate(NStr(\"en = 'Saved %1'\"), Prefix);\n",
        "\tResultMessage = \"en = 'Ready'\";\n",
        "\tLocalText = \"en = 'Unproven'\";\n",
        "EndProcedure\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        concat!(
            "Method.Caption.Param.resultMESSAGE.NStr.Saved\\ %1.Lines=Parametru %1\n",
            "Method.Caption.Var.resultMESSAGE.NStr.Saved\\ %1.Lines=Wrong variable %1\n",
            "Method.Caption.Var.CaptionText.NStr.Saved\\ %1.Lines=Local %1\n",
            "Method.Caption.Param.CaptionText.NStr.Saved\\ %1.Lines=Wrong parameter %1\n",
            "Method.Caption.Param.ResultMessage.NStr.Ready.Lines=Gata\n",
            "Method.Caption.Param.LocalText.NStr.Unproven.Lines=Wrong inferred parameter\n",
        ),
    )];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    let decisions = result
        .findings
        .iter()
        .map(|finding| {
            (
                finding.key.as_deref().unwrap(),
                finding.value.as_deref().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        decisions,
        [
            (
                "Method.Caption.Param.resultMESSAGE.NStr.Saved %1.Lines",
                "Parametru %1"
            ),
            (
                "Method.Caption.Var.CaptionText.NStr.Saved %1.Lines",
                "Local %1"
            ),
            (
                "Method.Caption.Param.ResultMessage.NStr.Ready.Lines",
                "Gata"
            ),
        ]
    );
    assert!(result.text.contains("\tLocalText = \"en = 'Unproven'\";"));
}

#[test]
fn module_level_literal_requires_a_bare_context_dictionary_key() {
    let source = concat!(
        "#If Client Then\n",
        "Raise NStr(\"en = 'Example'\");\n",
        "Trace(\"en = 'Not an NStr call'\");\n",
        "#EndIf\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let dictionaries = [dictionary(
        temp.path(),
        concat!(
            "NStr.Example.Lines=Exemplu\n",
            "NStr.Not\\ an\\ NStr\\ call.Lines=Unproven context\n",
        ),
    )];
    let mut settings = options();
    settings.target_languages = &["ro", "ru"];
    let preview = preview_nstr(source, &dictionaries, &settings).unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].target_language.as_deref(), Some("ro"));

    settings.fill_from_source = true;
    let preview = preview_nstr(source, &dictionaries, &settings).unwrap();
    assert_eq!(preview.len(), 2);
    assert_eq!(preview[0].key.as_deref(), Some("NStr.Example.Lines"));
    assert_eq!(preview[0].value.as_deref(), Some("Exemplu"));
    assert_eq!(preview[1].target_language.as_deref(), Some("ru"));
    assert_eq!(preview[1].value.as_deref(), Some("Example"));
    assert!(preview[1].origins.is_empty());
    let translated = translate_nstr(source, &dictionaries, &settings).unwrap();
    assert!(translated.text.contains("ro = 'Exemplu'"));
    assert!(translated.text.contains("ru = 'Example'"));
    assert!(
        translated
            .text
            .contains("Trace(\"en = 'Not an NStr call'\");")
    );

    let without_dictionary = translate_nstr(source, &[], &settings).unwrap();
    assert_eq!(without_dictionary.text, source);
    assert_eq!(
        without_dictionary.findings[0].status,
        NstrStatus::Unsupported
    );
    settings.storages = &[Storage::Common];
    let without_context = translate_nstr(source, &dictionaries, &settings).unwrap();
    assert_eq!(without_context.text, source);
    assert_eq!(without_context.findings[0].status, NstrStatus::Unsupported);
}

#[test]
fn context_keys_use_ordinary_space_without_rewriting_inline_nbsp() {
    let source = concat!(
        "#If Client Then\n",
        "Raise NStr(\"en = 'Open\u{a0}now'\");\n",
        "#Else\n",
        "Procedure Caption(Output)\n",
        "\tOutput = NStr(\"en = 'Open\u{a0}now'\");\n",
        "\tLog(NStr(\"en = 'Open\u{a0}now'\"));\n",
        "EndProcedure\n",
        "#EndIf\n",
    );
    let temp = tempfile::tempdir().unwrap();
    let addresses = [
        ("NStr", "Modul"),
        ("Method.Caption.Param.Output.NStr", "Parametru"),
        ("Method.Caption.NStr", "Metodă"),
    ];
    let entries = addresses
        .iter()
        .map(|(key, value)| {
            format!("{key}.Open\\ now.Lines={value}\n{key}.Open\u{a0}now.Lines=Wrong\n")
        })
        .collect::<String>();
    let dictionaries = [dictionary(temp.path(), &entries)];
    let result = translate_nstr(source, &dictionaries, &options()).unwrap();
    assert_eq!(result.findings.len(), addresses.len());
    for (finding, (prefix, value)) in result.findings.iter().zip(addresses) {
        assert_eq!(
            finding.key.as_deref(),
            Some(format!("{prefix}.Open now.Lines").as_str())
        );
        assert_eq!(finding.source.as_deref(), Some("Open\u{a0}now"));
        assert_eq!(finding.value.as_deref(), Some(value));
        assert!(result.text.contains(&format!("ro = '{value}'")));
    }
    assert_eq!(
        result.text.matches("en = 'Open\u{a0}now'").count(),
        addresses.len()
    );
    assert!(!result.text.contains("Wrong"));
}
