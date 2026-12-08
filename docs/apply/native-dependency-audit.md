# Что осталось заменить без штатного ibcmd — #817

Исходный аудит v0.7.0 (`babf7c6a`), 01.12.2026; состояние реализации
обновлено 07.12.2026 с учётом проверенных инкрементов #870–#916 и
последующих измеренных File/CF, PostgreSQL stage и MSSQL recovery контролей.
[Задача #817](https://github.com/Untru/ibcmd-rs/issues/817) остаётся открытой
до собственного полного цикла на File, PostgreSQL и MSSQL. Таблица ниже
описывает маршруты в текущем инкременте, а не полную приёмку или обещание
покрытия всех вариантов; исторические наблюдения помечены отдельно.

Последующий инкремент [#874](https://github.com/Untru/ibcmd-rs/issues/874):
реализован собственный PostgreSQL-маршрут чтения основной конфигурации
`export info/status/objects`; обе версии платформы прошли реальные
PostgreSQL-контроли защищённой выгрузки, выбранных объектов и версий.

Инкременты [#880](https://github.com/Untru/ibcmd-rs/issues/880),
[#900](https://github.com/Untru/ibcmd-rs/issues/900),
[#901](https://github.com/Untru/ibcmd-rs/issues/901),
[#906](https://github.com/Untru/ibcmd-rs/issues/906) и
[#907](https://github.com/Untru/ibcmd-rs/issues/907) расширяют собственные
маршруты первого и существующего применения. В реальных File, PostgreSQL
и MSSQL на 8.3.27.2214 и 8.5.1.1529 (6/6 сочетаний) проверен смешанный
чистый источник (72 файла на каждую ячейку, 71 прикладная таблица в каждой
из четырёх SQL-ячеек), созданный тремя независимыми способами: XML
import/apply, combined XML и CF. File дополнительно проверяет побайтовый
no-op исходного 1CD после повторного apply и settled repair. Это не приёмка
произвольной конфигурации, произвольного изменения схемы или существующих
данных.

Точные манифесты, границы сравнения и уборка:
[смешанный SQL](../../openspec/changes/replace-native-configuration-operations/evidence/live-sql-common-attributes-20261206.md),
[смешанный File](../../openspec/changes/replace-native-configuration-operations/evidence/live-file-mixed-20261206.md),
[MSSQL 8.5.1.1529, существующий модуль](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-existing-module-851529-906-20261206.md),
[существующие SQL-расширения, чтение, свойства и staging](../../openspec/changes/replace-native-configuration-operations/evidence/live-sql-existing-extension-20261206.md),
[File, существующие расширения, активация](../../openspec/changes/replace-native-configuration-operations/evidence/existing-extension-apply-909-file-20261206.md),
[MSSQL, собственная активация, транзакционные тесты](../../openspec/changes/replace-native-configuration-operations/evidence/existing-extension-apply-909-mssql-20261206.md),
[MSSQL, живая активация 27/1529](../../openspec/changes/replace-native-configuration-operations/evidence/existing-extension-apply-909-integrated-live-20261206.md),
[PG, выбранные тела шаблонов и healthy repair](../../openspec/changes/replace-native-configuration-operations/evidence/live-pg-selected-templates-repair-20261206.md),
[обычный CF, собственный import --out и export --file](../../openspec/changes/replace-native-configuration-operations/evidence/standalone-config-import-out-20261207.md),
[standalone EPF/ERF, собственный import --out](../../openspec/changes/replace-native-configuration-operations/evidence/standalone-external-import-out-20261207.md),
[standalone локальный CFE, собственный export --file](../../openspec/changes/replace-native-configuration-operations/evidence/standalone-cfe-export-831-20261207.md),
[standalone локальный CFE, собственный import --out](../../openspec/changes/replace-native-configuration-operations/evidence/standalone-cfe-import-out-20261207.md),
[CF/CFE, проверка целостности при публикации](../../openspec/changes/replace-native-configuration-operations/evidence/guarded-bootstrap-commit-integrity-20261207.md),
[File, добавление реквизита существующего справочника](../../openspec/changes/replace-native-configuration-operations/evidence/existing-catalog-file-817-20261207.md),
[PostgreSQL, добавление реквизита заполненного справочника, удержание и восстановление поколения](../../openspec/changes/replace-native-configuration-operations/evidence/existing-catalog-postgres-817-20261207.md),
[PG, контроль полного исходного реестра расширений](../../openspec/changes/replace-native-configuration-operations/evidence/existing-extension-stage-903-pg-preimage-20261207.md),
[MSSQL, отказ собственной транзакции и resume](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-own-first-abort-resume-884-20261207.md),
[SQL, непустая база без деклараций разделителей](../../openspec/changes/replace-native-configuration-operations/evidence/live-sql-separator-empty-inventory-20261207.md),
[File, отрицательные подготовленные декларации разделителей](../../openspec/changes/replace-native-configuration-operations/evidence/live-file-separator-prepared-refusal-20261207.md).

## Загрузка и применение — разные результаты

`import` и `load` подготавливают `ConfigSave`. Экспорт может читать
законченную подготовку поверх `Config`, поэтому совпавшая выгрузка не
доказывает, что применены схема, служебные структуры или изменения данных.
Приёмка собственного `apply` должна проверять и эти состояния.

## Команды конфигурации

«Свой код» означает наличие маршрута без штатного ibcmd, а не полное покрытие
всех вариантов. «Отказ» означает код ошибки до выполнения команды; скрытого
запуска штатного ibcmd вместо неё в релизном маршруте нет.
Для каждого маршрута сохраняется измеренная область приёмки. Живой прогон
малой фикстуры не доказывает покрытие любого источника.

| Команда | File | PostgreSQL | MSSQL | Оставшаяся работа |
|---|---|---|---|---|
| `infobase create` | свой код, включая `--apply` для первой допущенной стадии | свой код, включая `--import/--load --apply` | свой код, включая `--import/--load --apply` | новые типы метаданных и комбинации за границами измеренного первого плана |
| `config export` | свой код | свой клиент | свой клиент | сохранить точную классификацию неизвестных форматов и расширений, включая #816 |
| `config export info/status/objects` | свой маршрут | свой маршрут | свой маршрут | измерены обычные локальные операции; дополнительные варианты и расширения отдельно |
| `config import`, `config load` | свой CONFIGSAVE | свой configsave | свой ConfigSave | собственное последующее применение и реструктуризация |
| `config import --out`, `config export --file` | автономно, без базы | автономно, без базы | автономно, без базы | обычный CF в обе стороны; EPF/ERF import, локальный CFE import и export в измеренной области; остальные CFE, EPF/ERF export, архивы и другие параметры остаются в #831 |
| `config import files` | собственная подготовка существующих модулей и обычных scalar template bodies | собственная подготовка существующих модулей и обычных scalar template bodies | свой код с ограничениями, включая collation #904 и подтвержденный на 27/1529 цикл выбранных обычных scalar CommonTemplate bodies #913 | остальные виды файлов/удаление, смешанные неподтвержденные роли |
| `config save` | свой код | свой код | свой код | произвольные CFE/необычные стадии отдельно |
| `config apply` | первое применение допущенных типов, обычные существующие модули и измеренное добавление строкового реквизита существующего справочника с данными на 27.2214/1529 | свой первый, обычный существующий модульный маршрут и измеренное добавление строкового реквизита существующего справочника с данными на 27.2214/1529: новое физическое поколение, проверенное удержание, точное восстановление и финализация | собственное первое применение и допущенные существующие изменения, обычный модуль на 8.5.1.1529 | остальные семейства, другие SQL-структурные переходы и режимы dynamic/online |
| `postgres-config-recover` / `postgres-config-finalize` | отдельно | только подтверждённое собственное удерживаемое поколение указанного структурного среза, без реконструкции MVCC; финализация сохраняет обычный DML | отдельно | неизвестные/утраченные поколения, поздние стадии и широкое восстановление БД |
| `config check` | собственная проверка метаданных | собственный защищённый снимок | собственный защищённый снимок | read-only проверка целого эффективного поколения, не компиляция BSL или аудит прикладной схемы |
| `config reset` | собственный сброс обычной стадии | собственный сброс обычной стадии | собственный сброс обычной стадии | расширения, удалённые и незавершённые состояния отдельно |
| `config repair` | доказанное прерванное первое применение с пустыми NG; ограниченный обычный Enum с полным точным сгенерированным набором (реальные собственные File-доноры на обоих профилях) | живой healthy prepared/settled no-op, ограниченное восстановление первой пустой генерации и 4/4 реальные прерванные Enum с полным набором сгенерированных значений | settled no-op, 2/2 живых проверок атомарного отказа собственного первого apply и последующего repair/resume | #884: долговечные прерванные legacy-генерации MSSQL, File/PG EDS и иные заполненные NG, поздние фазы |
| `config export/import all-extensions`, named CFE save/load | собственный export/stage | собственный export/stage, включая полный held preimage всех участников | собственный export/stage | #898/#903: существующие settled local, полная активация PG и first install отдельно |
| `config extension list/info` | собственное чтение активного реестра | собственный защищённый снимок | собственный защищённый снимок | #890: точный активный CAS хеш; распределённые/управляемые режимы отдельно |
| `config extension update` | собственный локальный property update | собственный локальный property update | собственный локальный property update | #902, только измеренные свойства существующего реестра; произвольная модификация не доказана |
| `config apply --extension` | собственная активация обычного существующего модуля/Version | собственный проверенный no-op для полностью пустой подготовки на 27.2214 и 1529; непустая подготовка отклоняется | собственная обычная активация на 27.2214 и 1529 (без legacy-маркера), ранее допущенный управляемый путь зависит от RAS | #909: PostgreSQL activation, неподтверждённый legacy-маркер 1529, новые/структурные расширения, полная runtime-приёмка |
| `config extension create/delete` | отказ | отказ | отказ в локальном синтаксисе ibcmd | #840: preflight не создаёт регистрацию; #914: точный lifecycle удаления, включая общие CAS-объекты |
| `config support disable` | отказ | отказ | отказ | #911: собственное изменение поддержки, отдельный точный preimage/postimage без изменения подписи или лицензирования по догадке |
| `config data-separation list` | собственное чтение деклараций, 4/4 живых положительных и 4/4 отказов подготовленной File | собственный защищённый снимок, непустая settled без деклараций, 2/2 | собственный защищённый снимок, непустая settled без деклараций, 2/2 | #882: живые SQL с декларациями разделителей и точная stdout; #910: физическая публикация separator/schema отдельно |
| `config generation-id` | основная конфигурация | основная конфигурация, живые проверки | основная конфигурация, живые проверки | расширения и удалённый/управляемый режим не реализованы |
| `config sign` | отказ | отказ | отказ | отдельный контракт подписания и проверки |
| `infobase dump/restore/clear/replicate` | отказ | отказ | отказ | собственные операции данных, их форматы и восстановление |

Источники маршрутизации: `src/dropin/parse.rs` (`INFOBASE`, `OTHER_MODES`,
`parse_create`), `src/dropin/mod.rs::run_infobase`,
`src/infobase.rs::{save_config,load_config,import_config}`,
`src/infobase_create.rs`. В объявленном дереве `infobase` учтены 28 команд
(включая команды с допустимыми дочерними командами).

Отдельно распознаются и пока целиком отклоняются девять других native-режимов:
`server`, `eventlog`, `config`, `extension`, `mobile-app`, `mobile-client`,
`session`, `lock`, `binary-data-storage`. Их подкоманды нельзя считать
реализованными из-за наличия верхнего имени в `--help`; подробная реализация
этих семейств остаётся открытым пунктом #817; совместимые параметры и
серверные режимы также учитываются в [#831](https://github.com/Untru/ibcmd-rs/issues/831).
`serve --stdio` — собственный
протокол редактора, не реализация native-режима `server`.

Опции, которые также требуют замены/доработки: `--pid`, `--remote`,
`--file` для EPF/ERF и CFE вне измеренной области, `--out` для CFE вне измеренной области,
`--archive`, некоторые сочетания `--extension`,
`--base`/`--sync`, EDT-расширения и режимы завершения сеансов.
Разбор каждой опции находится в `src/dropin/parse.rs`; отказ нельзя
заменять успехом без её реализации.

## Оставшиеся классы MSSQL apply

Основной `config apply` создаёт `SqlExec` со встроенным клиентом
(`sqlcmd=None`, `bcp=None`), а `native_profile` выбирает описание формата,
не запускает платформу. Уже существующий код необходимо сохранить.

Не закрыты полной независимостью:

- **Первое применение в базе, созданной нашим инструментом:** исторический
  [прогон без native](../../openspec/changes/replace-native-configuration-operations/evidence/mssql-first-apply-baseline.md)
  на синтетическом источнике завершился `Config holds no versions row`:
  Config = 0, ConfigSave = 7. #872/#879 и последующие инкременты уже имеют
  живое подтверждение измеренного первого маршрута на MSSQL; этот исторический
  отказ не является текущим замером. Остаётся покрытие произвольных конфигураций;
- первая загрузка и произвольные структурные изменения за пределами
  измеренных S1, обычных регистров/итогов, общих реквизитов и индексов:
  непройденные комбинации, преобразование типов и данных, сложные новые
  объекты, расширения и связанные служебные структуры;
- незавершённая реструктуризация и `repair`;
- свёртка всех вариантов pending-поколений и Params SI aliases,
  полный набор dynamic/online/live/worker сценариев на обеих платформах;
- неизвестные удаления/составные тела и отдельные многосоставные строки;
- построение поисковых индексов справки: новая справка может сохраняться,
  а её поиск оставаться на прежнем индексе;
- полная приёмка служебных кэшей, регистраций обмена и больших таблиц,
  включая сохранность прикладных данных.

Детали и исторические измерения: [own-apply.md](own-apply.md),
[dropin-dynamic.md](dropin-dynamic.md), [restructuring.md](restructuring.md).
Их старые ограничения и даты не являются свежими замерами. Существующие
#336, #403, #407, #418, #344, #345, #347, #348, #409 сохраняют владельцев
и критерии; новая задача объединяет результат, не объявляет их закрытыми.

## Внешние процессы

| Место | Что запускает | Граница и необходимая замена |
|---|---|---|
| `dump_sources`, `infobase_oracle`, `profile`, oracle-модуль `dropin` | штатный ibcmd или явно выбранная исследовательская программа | только feature `platform-oracle`; отсутствует в default/release. Эталонный прогон не входит в собственный приёмочный цикл |
| `mssql_platform_profile`, `rac_process`, managed/live/extension маршруты | `rac` и управляемые внешние процессы | собственные протоколы/привязка/проверки сеансов; наличие своего SQL-клиента не устраняет эту зависимость |
| `SqlBackend::Tools`, `mssql_dump::fetch`, legacy storage/delta-команды | `sqlcmd`, `bcp` | явный выбор legacy tools либо лабораторный пакет. Основные команды используют встроенный клиент; no-platform приёмка не должна выбирать tools |
| `server::sql_stage` | тот же ibcmd-rs как worker | собственный процесс; не считать запуском платформы |
| `cfg(test)` subprocess-тесты | собственный тестовый процесс и OS helpers | только тесты; отличать от production-графа |

Просмотрены точки `Command::new` в `src/` и `crates/`, исключая vendor и
внешние тестовые каталоги; контекст `cfg(test)` и `platform-oracle`
проверяется отдельно. Поиск строк не доказывает отсутствие всякого
подпроцесса: окончательная приёмка обязана запускать реальные backend-команды
без платформенных путей и проверять их результат и журнал процессов.

## Первый реализованный шаг

File backend получает атомарную замену нескольких CONFIG-family таблиц:
один захваченный файл, одна проверенная копия и одна публикация с резервной
копией полного исходного поколения. Проверяется отказ на поздней таблице,
отказ последнего guard, рост нескольких таблиц и сохранность остальных
страниц. Этот шаг сам по себе **не включает File apply**.
[Проверка первой реализации](../../openspec/changes/replace-native-configuration-operations/evidence/file-publication-verification.md):
56 тестов FileDB, полный локальный CI 37/37 и независимое APPROVE.

Дальше нужен общий семантический план, а затем File/PG исполнители и
расширение MSSQL. Механическое `CONFIGSAVE → CONFIG` не заменяет применение.
#803 сохраняет расширенную PG-матрицу; она также не заменяет собственный apply.
