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

1. В чистом дереве выполните проверки форматов, корпуса и расширений ниже и сохраните вывод C1 с указанием ревизии. Для отдельного рабочего дерева SQL повторите начальную проверку идентичности. У каждого дерева собственный инициализированный подмодуль. Пути к скриптам берите из проверяемого дерева. Драйвер БД определяет корень по расположению файла. Для исторического D1 применяется [отдельный порядок](descriptor-measurements.md).
2. В свободное от CI и БД окно снимите D1 и кандидата. Сохраните оба JSON до окончания сверки. Уберите временные сборки и сообщите об освобождении окна.
3. В отдельное окно запустите P0 и матрицу БД. Для них нужен один проверенный CLI и тот же корпус. Сохраните журнал происхождения CLI с полным SHA исходников, профилем и SHA-256 бинарника. Для File также сохраните SHA-256 утилиты снимков. Тестовый файл D1, CLI и утилита снимков собираются раздельно. Версия CLI или совпадение пути не связывает его с коммитом. Если связь не доказана, приёмка остаётся открытой.
4. После успешной матрицы свяжите её исходный отчёт с замерами без повторной сборки. Ниже `$bin`, `$sha256`, `$pilot`, `$dbReport`, `$scratch`, `$peakGiB`, `$d1Report`, `$candidateReport` и `$linkedReport` задаёт оператор по журналу. Используйте абсолютные пути и новые имена выходных файлов вне репозитория. Подготовьте существующий приватный `$scratch`, а файлы отчётов разместите вне него. Задайте `IBCMD_FILE_SNAPSHOT`, настройки выделенных экземпляров SQL и резерв под параллельные работы по инструкции `docs/db-acceptance.md` из общего коммита.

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
cargo test --locked -p ibcmd-format-schema -p ibcmd-schema --lib
cargo test --locked -p ibcmd-ir --test basic_db_object_slice --test adopted_common_attribute --test field_owner_projection --test command_storage --test si_project_commands --test phase0_parity --test application_descriptors --test edt_metadata_values --test service_typed_mdobjects --test style_storage
cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --exact seed_cache_bodies_match_the_independent_27_and_85_measurements
cargo test --locked -p ibcmd-metadata-model --test command_group_clean --test common_command_revisions --test style_references --test subsystems_integrations_clean
cargo test --locked -p ibcmd-metadata-model --lib -- command_references::tests:: ir_codec::tests:: design_time_enum_uses_the_current_base_owner_and_value adopted_constant_
$dumpChecks = @(
    'selected_service_references_fail_in_source_order_before_publication'
    'invalid_service_reference_preserves_previous_export_on_overwrite'
    'selected_projection_and_reference_errors_keep_source_positions_across_eds'
    'dump_rejects_catalog_command_picture_pointing_to_its_owner_before_overwrite'
    'dump_rejects_foreign_input_field_before_writing_catalog'
    'constant_choice_parameter_publication_rejects_foreign_enum_uuid'
    'prepared_attribute_resolves_nested_choice_value_like_direct_export'
    'functional_option_publication_rejects_missing_content_uuid'
    'selected_palette_refuses_a_missing_style_before_publication'
)
foreach ($workers in 1, 4) {
    $env:IBCMD_RS_WORKERS = "$workers"
    cargo test --locked -p ibcmd-dump --lib -- @dumpChecks --test-threads=1
}
Remove-Item Env:IBCMD_RS_WORKERS
```

- **Команды.** На 8.3.27 и 8.5.1 тест `command_identity_survives_rename_and_failed_projection` проверяет имена в XML и EDT после переименования и совпадение физической записи после повторного чтения. Сверьте ревизию, UUID, картинку и группу. В `command_group_clean` полный цикл XML, EDT и физической записи группы проверяется на 8.5.1.
- **Проекция подсистемы.** На обоих профилях `stored_subsystem_projects_late_children_and_renamed_content` проверяет обратный порядок UUID в проекции `.si` и повторное кодирование исходной записи без разрешения имён.
- **Побайтовая эквивалентность.** Тест `bootstrap` сверяет SHA-256 распакованных тел выбранных `.si`. Равенство полей проекции само по себе такой проверки не даёт.
- **Ошибки.** Проверьте, что при каждой ширине пула прошли все девять тестов из `$dumpChecks`. В `errors_follow_source_order_and_preserve_storage` сравниваются диагностики при одном и четырёх потоках. Для выбранных сервисов ожидайте `MissingTarget` перед `WrongKind` в порядке исходных строк. При отказе с перезаписью предыдущая выгрузка должна сохраниться.

## Корпус и расширения

```powershell
cargo test --locked -p ibcmd-rs --no-default-features --test integration -- coverage_corpus:: cf_roundtrip:: edt_conversion_cli:: direct_edt_import:: cfe_adopted_properties_bootstrap:: cfe_source_roundtrip:: extension_export:: --nocapture
cargo test --locked -p ibcmd-dump --test v010_cfe_export
$env:IBCMD_ROUND_TRIP_ALL = '1'
cargo test --locked -p ibcmd-rs --no-default-features --test coverage_round_trip -- --nocapture
if ((git rev-parse HEAD) -ne $sha -or (git status --porcelain)) { throw 'Изменились входы проверки' }
```

`coverage_sets_hold_their_baseline` проверяет сохранённые CF относительно baseline. Для обратного пути `coverage_sets_round_trip_through_ibcmd_rs_writers` начинает с XML и сравнивает пути и байты после записи и чтения. Файловая ИБ применяется только к конфигурациям. Совпадение распакованных записей CF и детерминированность повторной упаковки учитывайте отдельно от совпадения всего контейнера с исходным файлом.

Для CFE проверьте `real_world_extension_reports_all_regressions` с контекстом основной конфигурации на 8.3.27.2214, 8.5.1.1150 и 8.5.1.1529. На каждой сборке сохраните три результата для `native-cfe`, `canonical` и `raw`. В каждом ожидается `55/55 files exact, 0 differing/missing/extra`. При расхождении тест выводит общее число и список путей. Отказы платформы, неизвестные результаты и пропуски вынесите отдельно. Офлайн-проверки не подтверждают применение расширения в SQL.

На том же SHA отдельно выполните [замеры D1](descriptor-measurements.md). Приложите к итогам сравнение с D1, перечень расхождений и первый воспроизводимый пример каждого сбоя. До выяснения причин регрессии оставьте приёмку открытой.
