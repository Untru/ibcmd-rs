# Что осталось заменить без штатного ibcmd — #817

[Задача #817](https://github.com/Untru/ibcmd-rs/issues/817) требует полного
собственного цикла File, PostgreSQL и MSSQL на 8.3.27 и 8.5.1. Она остаётся
открытой. Ни запись ConfigSave, ни совпавший экспорт не доказывают применение
схемы, служебных данных и изменений прикладных записей.

## Реализация в рабочей ветке

Это состояние реализации #817, а не описание возможностей тега v0.7.0.
Первоначальный аудит тега и его воспроизведённый отказ MSSQL сохранены в
[исходном замере](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-first-apply-baseline.md).
«Свой код» ниже означает наличие собственного маршрута для реализованных
вариантов. Остальные варианты остаются открытой работой; отказ не завершает её.

| Команда | File | PostgreSQL | MSSQL | Оставшаяся работа |
|---|---|---|---|---|
| `infobase create` | свой код | свой код | свой код | отдельные create/import или load/apply проверены на 12/12 комбинированных Coverage; все составные опции ещё требуют приёмки |
| `config export` | свой код | свой клиент | свой клиент | неизвестные форматы/расширения, включая #816, и полная приёмка |
| `config export info/status/objects` | свой маршрут | отказ | свой маршрут | PostgreSQL и приёмка всех опций; #362 |
| `config import`, `config load` | свой CONFIGSAVE | свой configsave | свой ConfigSave | загрузка не заменяет применение; fidelity всех типов XML/CF/EDT |
| `config import files` | свой код, измеренные сценарии | свой код, измеренные сценарии | свой код с ограничениями | выбранные BSL/Help, накопление подготовки и отказ вне источника проверены на File/PG; остальные варианты удаления/владения и полная матрица |
| `config save` | свой код | свой код | свой код | расширения и полная приёмка форматов |
| `config apply` | первая Coverage, измеренные изменения и S1 | первая Coverage, измеренные изменения/S1 с данными | первая Coverage и измеренные изменения/S1 | все неструктурные и структурные варианты, данные/регистрации, dynamic/расширения, полные циклы БСП/ERP |
| `config check` | отказ | отказ | отказ | самостоятельная проверка целостности и схемы; внутренний apply-check не реализует CLI-команду |
| `config reset` | основной этап | основной этап | основной этап | незавершённые операции, расширения и удалённый режим |
| `config repair` | отказ | отказ | отказ | восстановление незавершённых состояний; recovery собственного apply не реализует общий repair |
| `config export/import all-extensions` | отказ | отказ | отказ | пакетные маршруты расширений |
| `config extension create/info/list/update/delete` | отказ | отказ | отказ в синтаксисе ibcmd | полные маршруты; отдельный `mssql-extensions` уже читает реестр своим клиентом |
| `config support disable` | отказ | отказ | отказ | изменение поддержки |
| `config data-separation list` | отказ | отказ | отказ | чтение разделителей |
| `config generation-id` | основная конфигурация | основная конфигурация | основная конфигурация | расширения, удалённый режим и аутентификация пользователя 1С |
| `config sign` | отказ | отказ | отказ | контракт подписания/проверки |
| `infobase dump/restore/clear/replicate` | отказ | отказ | отказ | операции данных, форматы и восстановление |

Источники: `src/dropin/parse.rs`, `src/dropin/mod.rs`,
`src/dropin/{apply,file_apply,postgres_apply}.rs`, `src/infobase.rs`,
`src/infobase_create.rs`, `crates/ibcmd-config-apply/src/`.
Дерево `infobase` включает 28 объявленных команд. Дополнительно распознаются
и пока отклоняются девять native-режимов: `server`, `eventlog`, `config`,
`extension`, `mobile-app`, `mobile-client`, `session`, `lock`,
`binary-data-storage`. `serve --stdio` не реализует native-режим `server`.

Открыты также `--pid`, `--remote`, `--file`, `--archive`, `--out`,
часть сочетаний `--extension`, `--base`/`--sync`, EDT-расширения и управление
сеансами. Разбор опций находится в `src/dropin/parse.rs`.

## File

Собственный apply публикует CONFIG, CONFIGSAVE, PARAMS, FILES, DBSCHEMA,
SCHEMASTORAGE и новые прикладные таблицы в одной проверенной файловой
генерации. Источник и индексы проверяются под тем же захваченным дескриптором;
исходное поколение сохраняется в полной резервной копии. Повтор после успеха
не публикует новую генерацию.

Проверены первоначальные конфигурации с поддержанными семействами и
изменения кода модулей существующей конфигурации:
[первое применение](../../openspec/changes/replace-native-configuration-operations/evidence/file-first-apply.md),
[изменение модулей](../../openspec/changes/replace-native-configuration-operations/evidence/file-existing-body-publication.md).
Типизированный [помощник миграции записей](../../openspec/changes/replace-native-configuration-operations/evidence/file-typed-record-migration.md)
теперь подключён к [структурному исполнителю](evidence/file-structural-consumer.md).
Он потребляет полный представленный S1 rebuild и публикует данные вместе со
схемой, конфигурацией и служебными строками. Собственный CLI-цикл на сохранённой
native27 базе проверяет шесть записей, ключи, повтор и восстановление; компонент
получил независимое APPROVE.
Для представленного S1 rebuild подключена
[миграция нескольких заполненных RV-таблиц](../../openspec/changes/replace-native-configuration-operations/evidence/file-multi-rv-implementation.md).
На 8.3.27 и 8.5.1 проверены четыре собственных CLI-цикла: физический порядок
живых записей, defaults, все поля, 96 ключей, заголовки данных, повтор и backup.
Компонент получил независимое APPROVE; внутренние счётчики и размещение индексов
отличаются от native и раскрыты в отчёте. Полного побайтного равенства 1CD нет.
Открыты остальные структурные классы и семейства, регистрации, расширения и
полная объединённая приёмка.
Граница выборки в 43 символа для CONFIG-family ключей устранена по
[нативным индексам и правилу сжатия](../../openspec/changes/replace-native-configuration-operations/evidence/file-index-secondary-runs.md):
проверены все ключи и реальная перезапись трёх снимков с длинными FILES/CAS
именами. Unicode-коллации вне представленного набора ещё не поддержаны.
[Контекст заимствований расширений](../../openspec/changes/replace-native-configuration-operations/evidence/file-extension-context.md)
читается из удерживаемого снимка с полной проверкой CAS и строгого синтаксиса
дескрипторов. Это не завершает применение расширений и все профили File.
Для CAS сняты перечисленные
[квоты выгрузки и подготовки](../../openspec/changes/replace-native-configuration-operations/evidence/cas-production-size-policy.md),
включая исправление аварии при отказе памяти в сортировке. Остальные политики
core, компилятора и чтения XML/CF остаются отдельной открытой работой.
Сырые различия DBSchema/TypeSets независимо созданных баз раскрыты в evidence;
равенство всех байтов схемы на одном исходном файле пока не доказано.

## PostgreSQL

Собственные первый apply и изменение модулей выполняются в одной транзакции
с блокировками полного набора отношений, проверками физического контекста,
заголовков/частей строк и конечного состояния. Регистр физических имён
сохраняется. Recovery хранит точные исходные данные и проверяет постобраз
перед восстановлением. Это не зависимость от внешнего SQL-клиента.

Проверены [первый apply](../../openspec/changes/replace-native-configuration-operations/evidence/postgres-first-publication.md),
[изменение модулей](../../openspec/changes/replace-native-configuration-operations/evidence/postgres-existing-publication.md),
[config save](../../openspec/changes/replace-native-configuration-operations/evidence/postgres-config-save.md).
DDL строится из типизированной модели, не переводом T-SQL. Подключён
структурный исполнитель для пустых таблиц: он сохраняет идентичность типов,
проверяет защищённые каталоги и точное восстановление. На текущей общей сборке
[повторены CLI-циклы двух профилей](../../openspec/changes/replace-native-configuration-operations/evidence/integrated-verification-1409.md),
включая отказы без изменения базы, XML/CF, повтор и recovery.
Перенос заполненных таблиц и точное сохранение их исходного поколения,
остальные структурные классы, регистрации, dynamic/расширения и недостающие
маршруты остаются открытыми.

## MSSQL

Основной apply использует встроенный клиент (`sqlcmd=None`, `bcp=None`).
`native_profile` выбирает формат и не запускает платформу. Собственный первый
apply заменил исходный отказ `Config holds no versions row`:
[первое применение](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-first-publication.md),
[физические preimages](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-physical-first-preimages.md).
Существующий S1-адаптер сохранён, а его типизированное решение выделено до SQL.

Полная независимость ещё не доказана для всех классов: остальные семейства
метаданных, регистры/итоги, общие реквизиты и сложные преобразования данных;
незавершённая реструктуризация и общий repair; все pending/dynamic/online/live
сценарии; удаления/расширения; поисковые индексы справки; регистрации обмена и
полная приёмка больших таблиц. Реализованный узкий вариант не закрывает класс.

Подробности: [own-apply.md](own-apply.md), [dropin-dynamic.md](dropin-dynamic.md),
[restructuring.md](restructuring.md). Исторические ограничения этих документов
не являются свежими замерами. #336, #403, #407, #418, #344, #345, #347, #348,
#409 сохраняют критерии и владельцев; #817 не объявляет их выполненными.

## Внешние процессы

| Место | Что запускает | Граница и необходимая замена |
|---|---|---|
| `dump_sources`, `infobase_oracle`, `profile`, oracle-модуль `dropin` | штатный ibcmd или выбранную исследовательскую программу | только `platform-oracle`, исключённый из default/release; эталон не участвует в candidate-операциях |
| `mssql_platform_profile`, `rac_process`, managed/live/extension-маршруты | `rac` и управляемые процессы | собственные протоколы/проверки сеансов; SQL-клиент не устраняет зависимость |
| `SqlBackend::Tools`, `mssql_dump::fetch`, legacy storage/delta/extension-команды | `sqlcmd`, `bcp` | явно выбранный legacy tools/лабораторный маршрут; no-platform приёмка их не выбирает |
| `server::sql_stage` | тот же ibcmd-rs как worker | собственный процесс |
| subprocess-тесты под `cfg(test)` | свой тестовый процесс/OS helpers | отсутствуют в production-графе |

Поиск `Command::new` в `src/` и `crates/` исключает vendor; затем отдельно
проверяются `cfg(test)` и `platform-oracle`. Статический поиск сам по себе
не доказывает отсутствие подпроцесса. Собственная приёмка запускает реальные
команды с пустым PATH, без обнаружения платформы, и проверяет базу/процессы.
Скрытого штатного fallback у отказавших release-команд нет.

План и незакрытая приёмка находятся в
[OpenSpec tasks](../../openspec/changes/replace-native-configuration-operations/tasks.md).
Baseline и обязательные проверки остаются действующими; #817 закрывается
только после полного цикла всех трёх backend с данными и восстановлением.
