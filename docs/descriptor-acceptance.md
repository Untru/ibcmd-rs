# Приёмка экспорта описаний на одном коммите (#1488)

Запускайте из чистой копии кандидата с закреплённым подмодулем в отдельном сеансе PowerShell 7.4+. Сохраните вывод команд и число реально выполненных тестов. При ошибке остановитесь. Пустая выборка по фильтру оставляет проверку открытой.

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
# B6_SHA и B6_FIXTURES берём из журнала приёмки до входа в рабочее дерево.
$sha = $env:B6_SHA
$pin = $env:B6_FIXTURES
$module = 'tests/fixtures/1c-fixtures'
if ((git rev-parse HEAD) -cne $sha -or (git rev-parse "HEAD:$module") -cne $pin) { throw 'Другая ревизия' }
if ((git ls-files --stage -- $module) -cne "160000 $pin 0`t$module") { throw 'Изменён gitlink в индексе' }
git ls-files --error-unmatch -- tools/coverage/db_acceptance.py tools/measure-descriptors.py
git submodule update --init --recursive
if ((git -C $module rev-parse HEAD) -cne $pin) { throw 'Другой корпус' }
if (git status --porcelain) { throw 'Нужна чистая копия' }
$sha
git submodule status
rustc -Vv
python -B tools/coverage/descriptor_consumers.py --revision $sha
```

[Статический анализ](../tools/coverage/descriptor_consumers.py) сопоставляет потребителей IR и места разрешения ссылок с [контрактом C1](../openspec/changes/add-command-reference-storage/design.md). Сверьте изменения списка вручную. Наличие вызова в исходнике не подтверждает исполнение.

## Общая ревизия для #1487 и #1488

До начала приёмки зафиксируйте полный SHA принятого коммита и SHA gitlink в журнале. В дереве уже должны присутствовать принятые изменения #1476, #1483, #1486 и оба инструмента проверки. До объединения веток результаты предварительные. Передайте согласованную пару как `B6_SHA` и `B6_FIXTURES` в каждый сеанс. Сверяйте с ней каждый checkout. Значение HEAD, считанное на месте, само по себе не доказывает выбор согласованного коммита.

До замера подтвердите успешный `cargo xtask ci` для этих же SHA и gitlink. В шаге `test (workspace crates)` проверьте итог всей библиотеки `ibcmd_dump` без фильтра. До очистки сохраните из `target/xtask/test-workspace-crates.log` строку запуска и итог с числами прошедших, упавших, пропущенных и отфильтрованных тестов. При отсутствии результата или сбое оставьте приёмку открытой. Целевые проверки ниже охватывают лишь часть библиотеки.

1. В чистом дереве выполните проверки форматов, корпуса и расширений ниже и сохраните вывод C1 с указанием ревизии. Для отдельного рабочего дерева SQL повторите начальную проверку идентичности. У каждого дерева собственный инициализированный подмодуль. Пути к скриптам берите из проверяемого дерева. Драйвер БД определяет корень по расположению файла. Для исторического D1 применяется [отдельный порядок](descriptor-measurements.md).
2. В свободное от CI и БД окно снимите D1 и кандидата. Сохраните оба JSON до окончания сверки. Уберите временные сборки и сообщите об освобождении окна.
3. В отдельное окно запустите P0 и матрицу БД. Для них нужен один проверенный CLI и тот же корпус. Сохраните журнал происхождения CLI с полным SHA исходников, профилем и SHA-256 бинарника. Для File также сохраните SHA-256 утилиты снимков. Тестовый файл D1, CLI и утилита снимков собираются раздельно. Версия CLI или совпадение пути не связывает его с коммитом. Если связь не доказана, приёмка остаётся открытой.
4. После успешной матрицы свяжите её исходный отчёт с замерами без повторной сборки. Ниже `$bin`, `$sha256`, `$pilot`, `$dbReport`, `$scratch`, `$peakGiB`, `$d1Report`, `$candidateReport` и `$linkedReport` задаёт оператор по журналу. Используйте абсолютные пути и новые имена выходных файлов вне репозитория. Подготовьте существующий приватный `$scratch`, а файлы отчётов разместите вне него. Задайте `IBCMD_FILE_SNAPSHOT`, настройки выделенных экземпляров SQL и резерв под параллельные работы по инструкции `docs/db-acceptance.md` из общего коммита.

Для пробы одной строки укажите вместе `--engine`, `--build` и `--case`, например `--engine MSSQL --build 8.3.27.2214 --case 15`. Для полной матрицы снимите все три фильтра. В одном изолированном сеансе нужны сразу оба разрешённых экземпляра SQL и утилита File. До запуска сверьте для каждого клиента путь и хеш, для каждого сервера его процесс и привязку только к loopback по [правилам стенда](db-acceptance.md#windows-sql-lab). Подготовьте защищённое окружение PostgreSQL. Следующая проверка выполняется без соединений. Она выявляет пропущенные настройки, но не подтверждает изоляцию. Если стенд неполный, сохраните замеры D1 отдельно. Склеивать отчёты отдельных СУБД нельзя.

```powershell
@'
import os, pathlib, shutil, sys
for key in ('IBCMD_ACCEPT_MSSQL_PORT', 'IBCMD_ACCEPT_PG_PORT'):
    port = os.environ.get(key, '')
    if not (port.isascii() and port.isdecimal() and len(port) <= 5 and 1 <= int(port) <= 65535):
        sys.exit('Проверьте ' + key)
if not all(os.environ.get(key) for key in ('IBCMD_ACCEPT_PG_USER', 'IBCMD_ACCEPT_PG_PASSWORD')):
    sys.exit('Проверьте защищённое окружение PostgreSQL')
snapshot = pathlib.Path(os.environ.get('IBCMD_FILE_SNAPSHOT', ''))
if not snapshot.is_absolute() or not snapshot.is_file():
    sys.exit('Проверьте IBCMD_FILE_SNAPSHOT')
if not all(shutil.which(client) for client in ('sqlcmd', 'psql')):
    sys.exit('Проверьте пути к обоим клиентам SQL')
'@ | python -B -X utf8 -
```

```powershell
if (Test-Path -LiteralPath $linkedReport) { throw 'Итоговый отчёт уже существует' }
if ((Get-FileHash -LiteralPath $bin -Algorithm SHA256).Hash.ToLowerInvariant() -cne $sha256) { throw 'CLI изменён' }
python -B tools/coverage/property_pilot.py $bin $pilot --sha256 $sha256 --require-p0
python -B tools/coverage/db_acceptance.py $bin $dbReport --sha256 $sha256 --revision $sha --p0 $pilot --scratch $scratch --peak-gib $peakGiB
python -B tools/measure-descriptors.py --compare $d1Report $candidateReport --revision $sha --database-report $dbReport > $linkedReport
```

При отказе драйвера сохраните предварительный D1 и отдельный отчёт БД в лаборатории. Например, если адаптер не реализует проверку расширения, этот случай остаётся `unchecked` и совместного зачёта нет. Не публикуйте исходный JSON с локальными путями.

Сохраните итоговый JSON с хешем файла отчёта БД и хешами обоих исполняемых файлов только при успешном завершении. Инструмент сверяет идентичность входов и проверяет `source` с ревизией, обоими gitlink и HEAD корпуса. От драйвера БД требуются `passed: true` и `end_verified: true`. Результаты отдельных операций, сохранность данных, пропуски, использованные сборки и причины замедлений проверьте по исходным отчётам. Смена SHA или gitlink требует новой согласованной пары и повторной приёмки.

## Команды, форматы и диагностика

```powershell
function Assert-DescriptorChecks([string[]]$Lines, [string[]]$Names) {
    foreach ($name in $Names) {
        if (@($Lines -ceq "test $name ... ok").Count -ne 1) {
            throw "Ожидался один успешный результат $name"
        }
    }
}
cargo test --locked -p ibcmd-format-schema -p ibcmd-schema --lib
cargo test --locked -p ibcmd-ir --test basic_db_object_slice --test adopted_common_attribute --test field_owner_projection --test command_storage --test si_project_commands --test phase0_parity --test application_descriptors --test edt_metadata_values --test service_typed_mdobjects --test style_storage -- --color never |
    Tee-Object -Variable irLog
Assert-DescriptorChecks $irLog @(
    'catalog_fields_bind_after_indexing_and_reject_same_named_foreign_fields'
    'section_paths_preserve_both_segments_and_check_each_link_after_indexing'
    'functional_option_and_parameter_round_trip'
    'compact_use_preserves_order_and_rejects_invalid_references'
    'common_attribute_rename_preserves_content_order_and_wrapped_ids'
    'normalized_cfe_section_requires_matching_base_for_inherited_zero'
    'adopted_common_attribute_preserves_binding_and_type_presence'
)
cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --exact seed_cache_bodies_match_the_independent_27_and_85_measurements --color never |
    Tee-Object -Variable bootstrapLog
Assert-DescriptorChecks $bootstrapLog 'seed_cache_bodies_match_the_independent_27_and_85_measurements'
cargo test --locked -p ibcmd-metadata-model --test command_group_clean --test common_command_revisions --test style_references --test subsystems_integrations_clean -- --color never |
    Tee-Object -Variable modelLog
Assert-DescriptorChecks $modelLog @(
    'stored_subsystem_projects_late_children_and_renamed_content'
    'command_identity_survives_rename_and_failed_projection'
    'all_fields_roundtrip_through_xml_edt_and_brace'
)
cargo test --locked -p ibcmd-metadata-model --lib -- command_references::tests:: ir_codec::tests:: design_time_enum_ adopted_constant_ metadata_model::root::tests::configuration_v85_older_projection_never_discards_values_or_changes_76_pairs --color never |
    Tee-Object -Variable referenceLog
Assert-DescriptorChecks $referenceLog @(
    'metadata_model::command_references::tests::errors_follow_source_order_and_preserve_storage'
    'metadata_model::root::tests::configuration_v85_older_projection_never_discards_values_or_changes_76_pairs'
    'metadata_model::export::tests::design_time_enum_rechecks_value_availability_across_bases'
    'metadata_model::simple::tests::adopted_constant_choice_parameter_checks_base_owner_after_decode'
)
$dumpChecks = @(
    'mssql_dump::model_export::tests::combined_descriptors_reuse_the_indexed_rows_and_match_reference_xml'
    'mssql_dump::model_export::tests::conflicting_descriptor_paths_preserve_previous_export_on_overwrite'
    'mssql_dump::tests::adopted_form_validation_does_not_leave_a_module'
    'mssql_dump::model_export::tests::selected_service_references_fail_in_source_order_before_publication'
    'mssql_dump::model_export::tests::invalid_service_reference_preserves_previous_export_on_overwrite'
    'mssql_dump::model_export::tests::missing_sequence_document_preserves_previous_full_export'
    'mssql_dump::model_export::tests::wrong_kind_sequence_document_preserves_previous_full_export'
    'mssql_dump::model_export::tests::selected_projection_and_reference_errors_keep_source_positions_across_eds'
    'mssql_dump::eds_export::tests::matrix_eds_tree_is_byte_exact_and_nested'
    'mssql_dump::eds_export::tests::selected_cube_reuses_its_tree_only_for_the_same_content'
    'mssql_dump::tests::dump_rejects_foreign_eds_input_field_before_overwrite'
    'mssql_dump::tests::dump_rejects_catalog_command_picture_pointing_to_its_owner_before_overwrite'
    'mssql_dump::tests::dump_rejects_foreign_input_field_before_writing_catalog'
    'mssql_dump::model_export::tests::constant_choice_parameter_publication_rejects_foreign_enum_uuid'
    'mssql_dump::model_export::tests::prepared_attribute_resolves_nested_choice_value_like_direct_export'
    'mssql_dump::model_export::tests::functional_option_publication_rejects_missing_content_uuid'
    'mssql_dump::model_export::tests::selected_palette_refuses_a_missing_style_before_publication'
)
$readChecks = @(
    'stored_objects::descriptor_read_tests::changed_handler_during_read_file_refuses_then_retries'
    'stored_objects::descriptor_read_tests::changed_versions_during_descriptor_conversion_refuse_then_retry_fresh'
)
$scopeChecks = @(
    'selected_subsystem_reads_its_later_owner_without_publishing_dependencies'
    'incremental_subsystem_keeps_the_unselected_owner_name'
)
$priorWorkers = $env:IBCMD_RS_WORKERS
try {
    foreach ($workers in 1, 4) {
        $env:IBCMD_RS_WORKERS = "$workers"
        cargo test --locked -p ibcmd-dump --lib -- --exact @dumpChecks --test-threads=1 --color never --show-output |
            Tee-Object -Variable dumpLog
        Assert-DescriptorChecks $dumpLog $dumpChecks
        foreach ($platform in '8.3.27.2214', '8.5.1.1150', '8.5.1.1529') {
            if (@($dumpLog -clike "$platform incremental kind=total inputs=*").Count -ne 1) {
                throw "Ожидался один итог incremental для $platform при $workers потоках"
            }
        }
        cargo test --locked -p ibcmd-rs --lib --no-default-features -- --exact @readChecks --test-threads=1 --color never |
            Tee-Object -Variable readLog
        Assert-DescriptorChecks $readLog $readChecks
        cargo test --locked -p ibcmd-dump --test v010_scheme_and_mssql_scope -- --exact @scopeChecks --test-threads=1 --color never |
            Tee-Object -Variable scopeLog
        Assert-DescriptorChecks $scopeLog $scopeChecks
    }
} finally {
    $env:IBCMD_RS_WORKERS = $priorWorkers
}
```

- **Команды.** На 8.3.27 и 8.5.1 тест `command_identity_survives_rename_and_failed_projection` проверяет имена в XML и EDT после переименования и совпадение физической записи после повторного чтения. Сверьте ревизию, UUID, картинку и группу. В `command_group_clean` полный цикл XML, EDT и физической записи группы проверяется на 8.5.1.
- **Корень конфигурации.** В формах V67, V68 и V76 проверьте, что старое и новое имена одного свойства дают одинаковое значение по отдельности. Одновременное указание обоих имён должно завершаться отказом при любом порядке. В `early_xml_221_root_properties_and_mobile_flags_survive_bootstrap_and_export` проверьте явные значения после сборки CF и выгрузки на 1150 и 1529. Если оба свойства отсутствуют во входном XML профиля `8.5.1`, в выгрузке ожидаются `OpenDataInTabs` и `Use`. При дублировании свойства или неизвестном значении `Future` на 1150 и 1529 выходной CF не должен появиться.
- **Списки ссылок.** Для `FunctionalOptionsParameter.Use` сравните XML и EDT при хранении имён и UUID в обоих порядках пары каталогов. Неполный индекс должен остановить обе проекции. Проверьте также порядок `FunctionalOption.Content` и сохранность обёрток UUID в `CommonAttribute` после переименования.
- **Проекция подсистемы.** На обоих профилях `stored_subsystem_projects_late_children_and_renamed_content` проверяет обратный порядок UUID в проекции `.si` и повторное кодирование исходной записи без разрешения имён.
- **Побайтовая эквивалентность.** Тест `bootstrap` сверяет SHA-256 распакованных тел выбранных `.si`. Равенство полей проекции само по себе такой проверки не даёт.
- **Ошибки.** При каждой ширине пула блок требует 17 результатов экспорта, два результата чтения и два результата выбора подсистемы по полным именам. Параметр `--show-output` выводит диагностику после строк статуса. При конфликте путей `Probe` и `probe` предыдущий файл должен остаться единственным и сохранить исходные байты. При ошибке одной заимствованной формы не должен остаться её модуль, а исправный соседний документ должен выгрузиться. В `errors_follow_source_order_and_preserve_storage` сравниваются диагностики при одном и четырёх потоках. Для выбранных сервисов ожидайте `MissingTarget` перед `WrongKind` в порядке исходных строк. При отказе с перезаписью предыдущая выгрузка должна сохраниться.
- **Внешний источник данных.** Проверьте пути и байты XML корня, куба, таблицы и таблицы измерения. При переупаковке прежнего содержимого куба XML должен совпасть. Изменённая или повреждённая запись должна дать ошибку с UUID куба. Для ввода по строке поле своей таблицы допустимо. Одноимённое поле таблицы измерения должно вызвать `FieldReference` и оставить единственный прежний файл `Configuration.xml` с байтами `<Previous/>`. Это отдельный путь экспорта. Его проверки не входят в число декодирований D1.
- **Ссылки `Sequence.Documents`.** При 1 и 4 потоках подтвердите по имени оба теста с суффиксом `_sequence_document_preserves_previous_full_export`. На 8.3.27.2214 и 8.5.1.1529 при отсутствии документа ожидается `MissingTarget`, при ссылке на справочник вместо документа — `WrongKind`. В каждом случае ожидается одна ошибка `InvalidReferences` с UUID последовательности, полем `Sequence.Documents` и подставленным UUID цели. После отказа с перезаписью единственный файл `previous.xml` должен сохранить байты `<previous/>`.
- **Память при отборе объектов.** Из вывода `combined_descriptors_reuse_the_indexed_rows_and_match_reference_xml` сохраните строки `incremental kind=total` для 8.3.27.2214, 8.5.1.1150 и 8.5.1.1529 при каждом числе потоков. Для 1150 проверьте состав описаний и байты XML по эталону этой сборки. У неё нет исходного замера D1. Для двух остальных профилей сопоставьте число входов, `payload_bytes` и `cached_trees` с теми же данными до изменения отбора. Снимок сделан до построения плана. Сумма длин `stored` и `raw` не включает память деревьев и накладные расходы аллокатора. Снимок не показывает число повторных распаковок. Пиковая память полного экспорта измеряется отдельно.
- **Выборочная выгрузка.** Для каждого числа потоков проверьте `changed_handler_during_read_file_refuses_then_retries` и `changed_versions_during_descriptor_conversion_refuse_then_retry_fresh` в корневой библиотеке. После отказа и повторного чтения задания публикуется только запрошенный файл. В `v010_scheme_and_mssql_scope` должны пройти оба выбранных теста. Первый читает объявленного позже владельца дочерней подсистемы без публикации зависимостей. Второй проверяет путь и байты дочернего XML при неверном `IncludeHelpInContents` владельца. При выборе самого владельца ожидается отказ с его UUID и текстом `expected 0/1, got 99`. В обоих случаях XML владельца не записывается.
- **Контекст основы.** В группе `design_time_enum_` на итоговом SHA подтвердите, что при смене основы принадлежность значения проверяется заново. В группе `adopted_constant_` отдельно проверьте `adopted_constant_choice_parameter_checks_base_owner_after_decode`. Пропущенная проверка остаётся открытой даже при успешном завершении других тестов.

- **Пустое содержимое подсистемы.** В уже выбранном `stored_subsystem_projects_late_children_and_renamed_content` убедитесь, что проверены обе записи пустого `Content`, `{0}` и `{0,0}`. При повторном кодировании должна сохраниться исходная запись, а XML должен совпасть с результатом прямого чтения.

## Корпус и расширения

Выполните блок в том же сеансе с функцией `Assert-DescriptorChecks`. Вывод `--show-output` отделяет строки статуса от диагностики. Для [карты видов](kind-map.md) проверьте пять результатов внутри `coverage_corpus::`. В отдельном наборе `coverage_round_trip` имена тестов идут без префикса модуля.

```powershell
cargo test --locked -p ibcmd-rs --no-default-features --test integration -- coverage_corpus:: cf_roundtrip:: edt_conversion_cli:: direct_edt_import:: cfe_adopted_properties_bootstrap:: cfe_source_roundtrip:: extension_export:: cf_bootstrap_package_intent::early_xml_221_root_properties_and_mobile_flags_survive_bootstrap_and_export --color never --show-output |
    Tee-Object -Variable corpusLog
Assert-DescriptorChecks $corpusLog @(
    'cf_bootstrap_package_intent::early_xml_221_root_properties_and_mobile_flags_survive_bootstrap_and_export'
    'coverage_corpus::coverage_sets_hold_their_baseline'
    'coverage_corpus::report_settings_storage_round_trips_and_rejects_a_missing_target'
    'coverage_corpus::accounting_register_bootstrap_rejects_a_missing_chart'
    'coverage_corpus::accounting_record_set_filter_survives_two_base_free_cycles'
    'coverage_corpus::empty_composition_picture_values_follow_the_explicit_build'
)
$syncChecks = @(
    'export_base_sync::a_changed_row_writes_its_own_files_and_no_other'
    'export_base_sync::nothing_changed_writes_config_dump_info_alone'
    'export_base_sync::sync_removes_what_the_configuration_no_longer_has'
    'export_base_sync::sync_rejects_a_removed_content_target_of_an_unchanged_functional_option'
    'export_base_sync::sync_rejects_a_removed_catalog_attribute_of_an_unchanged_functional_option'
    'export_base_sync::sync_rejects_a_removed_attribute_in_an_unchanged_catalog_choice_link'
)
$syncOutput = cargo test --locked -p ibcmd-rs --no-default-features --test integration -- --exact @syncChecks --test-threads=1 --color never
$syncOutput
Assert-DescriptorChecks $syncOutput $syncChecks
cargo test --locked -p ibcmd-dump --test v010_cfe_export
$env:IBCMD_ROUND_TRIP_ALL = '1'
cargo test --locked -p ibcmd-rs --no-default-features --test coverage_round_trip -- --color never --show-output |
    Tee-Object -Variable roundTripLog
Assert-DescriptorChecks $roundTripLog @(
    'coverage_sets_round_trip_through_ibcmd_rs_writers'
    'real_world_extension_reports_all_regressions'
    'foreign_base_enum_preserves_previous_extension_export'
)
function Assert-CovCombinedRoute([string]$Route) {
    foreach ($build in '8.3.27.2214', '8.5.1.1150', '8.5.1.1529') {
        $expected = "$build/${Route}: 55/55 files exact, 0 differing/missing/extra"
        if (@($roundTripLog -ceq $expected).Count -ne 1) { throw "Ожидалась одна строка $expected" }
    }
}
foreach ($route in 'native-cfe', 'canonical', 'raw') { Assert-CovCombinedRoute $route }
if ((git rev-parse HEAD) -ne $sha -or (git status --porcelain)) { throw 'Изменились входы проверки' }
```

Для инкрементальной выгрузки нужны шесть успешных результатов `export_base_sync` по точным именам. В первых трёх проверках `manifest.json` в сравнение не входит.

- В `a_changed_row_writes_its_own_files_and_no_other` байты каждого файла сверяются с полной выгрузкой. У каждого файла, кроме `ConfigDumpInfo.xml`, должна быть ровно одна строка-владелец. В итоговой ревизии с #1486 на 8.3.27.2214 дополнительно проверьте, что тест требует отдельных владельцев для `Catalogs/CorpusList.xml` и `Catalogs/CorpusList/Forms/ListForm.xml`. Одна проверка отсутствия дублей этого не доказывает.
- В `nothing_changed_writes_config_dump_info_alone` при отсутствии изменений из файлов дерева выгрузки записывается только `ConfigDumpInfo.xml`, а `--sync` сохраняет дерево.
- В `sync_removes_what_the_configuration_no_longer_has` один `--base` оставляет прежние файлы. С `--sync` удаляются три устаревших файла выгрузки. Байты `README.md` и `.git/HEAD` должны сохраниться.
- В `sync_rejects_a_removed_content_target_of_an_unchanged_functional_option` удаляется справочник, на который ссылается неизменённая функциональная опция.
- В `sync_rejects_a_removed_catalog_attribute_of_an_unchanged_functional_option` справочник остаётся в корне, но теряет реквизит `OptionFlag`. В исходном `ConfigDumpInfo.xml` сверьте пару UUID владельца и реквизита с путём из `Content`. Строка и версия функциональной опции не меняются.
- В `sync_rejects_a_removed_attribute_in_an_unchanged_catalog_choice_link` реквизит `OptionFlag` удалён из `Catalog.CovTemplate`, а в другом справочнике `CovAutonumbering_false` осталась ссылка на него в `ChoiceParameterLinks`. Проверьте `xr:DataPath` до удаления, а также неизменность байтов строки и версии зависимого справочника.

В последних трёх сценариях на 8.3.27.2342 полная выгрузка и `--base --sync` должны завершиться отказом с UUID удалённой цели в stderr. Сравните файлы каждого каталога назначения до и после попытки. Полная выгрузка не должна создать ни одного файла, а синхронизация должна сохранить все пути и байты прежней выгрузки, включая `ConfigDumpInfo.xml` и `manifest.json`.

Эти шесть проверок не измеряют число разборов дескриптора.

`coverage_sets_hold_their_baseline` проверяет сохранённые CF относительно baseline. Для обратного пути `coverage_sets_round_trip_through_ibcmd_rs_writers` начинает с XML и сравнивает пути и байты после записи и чтения. Файловая ИБ применяется только к конфигурациям. Совпадение распакованных записей CF и детерминированность повторной упаковки учитывайте отдельно от совпадения всего контейнера с исходным файлом.

Для CFE проверьте `real_world_extension_reports_all_regressions` с контекстом основной конфигурации на 8.3.27.2214, 8.5.1.1150 и 8.5.1.1529. На каждой сборке сохраните три результата для `native-cfe`, `canonical` и `raw`. В каждом ожидается `55/55 files exact, 0 differing/missing/extra`. При расхождении тест выводит общее число и список путей. Отказы платформы, неизвестные результаты и пропуски вынесите отдельно. Офлайн-проверки не подтверждают применение расширения в SQL.

При проверке #1526 дополнительно потребуйте результат пересборки с `--source-cfe` для каждой из трёх платформ. Выполните следующую команду в том же сеансе по сохранённому выводу. Без этих трёх строк оставьте сценарий #1526 открытым. В самом тесте проверьте наличие проверки состояния `DefaultRoles` (Extended, 3). Равенство 55 файлов не доказывает сохранность этого состояния.

```powershell
Assert-CovCombinedRoute 'from-native'
```

### Строгий отказ при смене основной конфигурации (#1484)

В выводе `coverage_round_trip` на общем SHA найдите успешный тест `foreign_base_enum_preserves_previous_extension_export`. Он проверяет `--overwrite` с `--fail-on-opaque` и без него. В обоих случаях ожидается код 2 и `export_failed` с причиной конфликта. Пустая выборка или один только успешный экспорт не закрывают проверку.

Ниже приведён способ воспроизвести строгий вариант. Зафиксированный отказ на 8.3.27.2214 в версии 0.0.14-alpha затронул предыдущий XML и два посторонних файла. Этот сценарий остаётся открытым до успешного повторения на кандидате. Используйте только изолированную синтетическую фикстуру и проверяемый CLI. Сохраните SHA кандидата, gitlink, SHA-256 CLI и CFE, код выхода и диагностику. Направляйте журнал и временные данные за пределы сравниваемого дерева.

1. Из `coverage/8.3.27.2214/extensions/combined-real-world` возьмите две отдельные копии `input/base` как A и B и копию `native/CovCombined` как input. В A добавьте в `Enums/CovExternalEnum.xml` значение `ExternalValue` с UUID `4ec2a254-dd56-4cd7-9c46-54de26f93001`. В B оставьте список значений пустым и назначьте тот же UUID самому перечислению. В `input/Catalogs/Cov_ExternalRefs.xml` один раз замените `Enum.CovExternalEnum.EmptyRef` на `Enum.CovExternalEnum.EnumValue.ExternalValue`.
2. Соберите CFE с A и выгрузите его с A. Для обеих команд требуется код 0. Для экспорта ожидается ноль записей `opaque`. Сверьте все 55 исходных файлов с input по путям и байтам. Служебные `.ibcmd/` и `ConfigDumpInfo.xml` исключайте только из этой первой сверки.
3. Добавьте в export файлы `.user/notes.txt` и `keep.txt` с непустым содержимым. Перед последней командой запишите для всех обычных файлов A, B, input, CFE и export относительный путь и SHA-256. Включите скрытые и служебные файлы. Повторите снимок после отказа. Используйте один и тот же CFE и каталог вывода.

```text
ibcmd-rs --telemetry cf bootstrap input out.cfe --platform 8.3.27.2214 --base-source A
ibcmd-rs --telemetry cf export out.cfe export --platform 8.3.27.2214 --base-source A --fail-on-opaque
ibcmd-rs --telemetry cf export out.cfe export --platform 8.3.27.2214 --base-source B --fail-on-opaque --overwrite
```

Для этого известного конфликта требуется отказ до очистки каталога с ненулевым кодом, указанием UUID значения и `Enum.CovExternalEnum`. В версии 0.0.14-alpha получен код 2 с `opaque_export_refused`. Укажите фактический код и причину раннего отказа на кандидате. [Общее поведение при позднем отказе](COMMANDS.md) проверяется отдельно. Требуется полное совпадение снимков до и после, включая `export/Catalogs/Cov_ExternalRefs.xml`, оба добавленных файла и состояние индекса. Зафиксируйте список отсутствующих, изменённых и лишних путей. Любое отличие или отказ по другой причине блокирует приёмку. Положительный тест `nonempty_enum_value_from_main_configuration_round_trips` покрывает только A → A. После проверки удалите собственный временный каталог и подтвердите его отсутствие.

На том же SHA отдельно выполните [замеры D1](descriptor-measurements.md). Приложите к итогам сравнение с D1, перечень расхождений и первый воспроизводимый пример каждого сбоя. До выяснения причин регрессии оставьте приёмку открытой.
