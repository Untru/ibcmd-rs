# #409 — ONLINE на 8.3.27.2342 и SQL Server 17.0.1155.3

## Стенд

Windows x64, локальный SQL Server 17.0.1155.3, Windows Integrated
Authentication. Для сравнения использованы отдельные лабораторные базы
`ibcmd_409_online_2342` и `ibcmd_409_online_2342_rust` с собственными
MDF/LDF в `C:/oc-work/issue409-online`. Частный консольный кластер
1С 8.3.27.2342 слушал порты агента/регистрации/RAS 5670/5671/5675.
В обеих регистрациях запрещены регламентные задания. Вызовы с локальной
доверенной SQL-учётной записью допускали сертификат локального SQL Server.

Исходный CF — небольшая конфигурация из лаборатории #418,
`measurements/designer-portable/synthetic.cf`, SHA-256
`6224457dd74b5ec87b8b6e6d8fddf18fcb147c19cd2d9316dccfed6e6780a661`.
В одном общем модуле `ФайловаяБазаПроверка` функция `Ответ()` возвращает
число. Для двух циклов числа менялись с 42 на 31409 и затем на 41409.
Нативные create/load/force apply с динамикой disable и экспорт XML 2.20
завершились с кодом 0. Первая правка была загружена штатным
`infobase config import files --partial --base-dir=<дерево> <Module.bsl>`.
Полученный staged-снимок скопирован через `BACKUP ... WITH COPY_ONLY,CHECKSUM`
и `RESTORE ... WITH CHECKSUM`. До запуска совпали карты строк Config,
ConfigSave, Params, Files, ConfigCAS, ConfigCASSave, включая имя файла,
номер части, длину и SHA-256 каждого бинарного тела.

Во время каждого применения отдельное SQL-подключение к целевой базе
держалось открытым, `@@SPID` читался до и после. После применения отдельный
свежий thin client 8.3.27.2342 через `/Execute` открывал лабораторную
обработку. Её форма вызывала `ФайловаяБазаПроверка.Ответ()` в
`&НаСервереБезКонтекста`, записывала полученное значение и закрывала сеанс.

## Штатный контроль

| Цикл | `ibcmd infobase config apply --force --dynamic=force` | SQL SPID | ConfigSave после | Алиасы Config | Свежий 1С-сеанс |
| --- | ---: | --- | ---: | ---: | ---: |
| 1 | rc 0, 23 116 мс | 85 → 85 | 0 | 3 | 31409 |
| 2 | rc 0, 6 283 мс | 67 → 67 | 0 | 6 | 41409 |

После второго цикла совпали длина и SHA-256 всех трёх строк первого
поколения. После обоих циклов присутствовали Config и Params
`DynamicallyUpdated`. Во втором цикле размеры их бинарных тел составили
82 и 119 байт. Порт, свежий потребитель и удержанный SQL SPID фиксируют
разные свойства. Замер проверяет новый сеанс 1С и непрерывность SQL SPID.

## Drop-in Rust

Бинарник `target/issue409-runtime.exe` собран из дерева #409 на базе
`c948ca97060463fbcb6d504cdaa22408bb9eaff3` с текущими локальными изменениями,
SHA-256 `bcafc7518ef841240aaedca57ade7852ceabc039ddeb01e53f97ed199969045f`.
Команда `ibcmd-rs infobase config apply --dbms=MSSQLServer
--db-server=localhost --db-name=ibcmd_409_online_2342_rust --force
--dynamic=force` вызвана без `--platform`. Стандартное разрешение
релиза 8.3.27 в `src/dropin/apply.rs::profile_of` использует профиль
хранилища 8.3.27.2214. Нативный импорт и клиент работали на точной 2342.

| Цикл | Drop-in | SQL SPID | ConfigSave после | Алиасы Config | Свежий 1С-сеанс |
| --- | ---: | --- | ---: | ---: | ---: |
| 1 | rc 0, 1 201 мс | 58 → 58 | 0 | 3 | 31409 |
| 2 | rc 0, 1 510 мс | 58 → 58 | 0 | 6 | 41409 |

После первого цикла вся карта Config совпала с нативным близнецом,
включая имена трёх алиасов. Совпало и бинарное тело маркера Params.
После второго цикла сохранились все три алиаса первого поколения с теми
же именами, частями, длинами и SHA-256. Вся карта обычных строк Config
сохранилась. Оба маркера есть после каждого цикла, ConfigSave опустела;
во втором цикле размеры маркеров совпали с нативным контролем. Вторые
этапы штатного импорта выполнялись независимо в двух базах, поэтому
различаются UUID новых поколений. Сравнение второго цикла проверяет
сохранение истории каждой базы, форму маркеров и результат свежего сеанса.

## Standalone staged-main и точный 8.5.1.1529

На отложенном Rust-близнеце перед первой публикацией отдельно вызвана
`mssql-activate-staged-main --mode online --platform-profile
platform-8.3.27.2342` с UUID регистрации 2342 и обычным подтверждением
записи. За 82 мс команда вернула rc 1 с сообщением
`capability mssql.main.write is not declared for platform profile
platform-8.3.27.2342`. До и после совпали карты шести SQL-таблиц, в том
числе сохранённая стадия. SHA-256 обоих снимков
`910ef4a1bea5c9b38e768c9ab6730fa18fda1760e4a74b5dedc44a1c9c109bb5`.
Публикация через standalone на этом точном профиле остаётся открытой.

Для отдельного контроля попытки записи 8.5.1.1529 восстановлена только
собственная копия `ibcmd_409_online_1529` из #346 COPY_ONLY backup
`sql/repeat-copyonly.bak`, SHA-256
`ff1a27e44546c94e9ff72342fad8c60bc9aaf6823786b467b1fd7b36d57fd5d7`.
В начале 28 строк Config и 0 ConfigSave, пять исторических групп
алиасов и пара маркеров. Клон зарегистрирован на отдельном консольном
кластере 8.5.1.1529 с RAS на 5645. Команда `mssql-apply-source-change
--mode online --platform-profile platform-8.5.1.1529` вернула rc 2
за 76 мс на разборе аргумента: этот build отсутствует в списке
принимаемых профилей записи. Карты Config/ConfigSave/Params до и после
совпали, SHA-256 `39de197bf035eba85a14b362cf5e76e7389cd7ce133e3bb5ee6a54cb13594b34`.

Снимки SQL, вывод команд, исходник и журналы наблюдателя сохранены
в `C:/oc-work/issue409-online`. Результат относится к двум
последовательным публикациям одного CommonModule и дополняет отдельные
проверки LIVE и WORKER.

## Повторное сравнение и уже открытый сеанс

Во втором цикле по точным SQL (имя, часть, длина, SHA-256)
совпали 12 из 16 строк Config, 23 из 26 Params и 2 из 5 Files.
ConfigSave, ConfigCAS и ConfigCASSave пусты у обоих близнецов.
В Config изменились новый маркер и группа из трёх новых имён.
После сопоставления по роли совпало тело нового дескриптора. В
распакованном теле Module.bsl длиной 1283 байта различаются только
12 байт в четырёх 64-битных полях заголовков контейнера `info` и
`text`, начинающихся на смещениях 102, 110, 708 и 716. Значение каждого
поля в единицах 100 мкс от 0001-01-01 соответствует местному времени
завершения соответствующего штатного импорта (23:26:43 и 23:28:25).
Сопоставление `versions` после подстановки одного UUID второго
поколения оставляет ровно пять разных значений, для дескриптора и
тела CommonModule, `root`, `version` и `versions`. Все три новых
алиаса Rust имеют те же длины и SHA-256, что и соответствующие строки
его ConfigSave после штатного импорта. Config и Params маркеры после
замены UUID второго поколения одинаковы, включая порядок двух
поколений и исходный UUID в Params.

Прочие несовпадения в Params — два файла `.ui`. В Files различаются
`.pfl`, `extd_props_cached/gc.mrk` и `MobileVersions.dat`.
В снимках Rust непосредственно до и после force из этих строк менялся
только `MobileVersions.dat`. Также изменился маркер Params.
Парный снимок нативной базы непосредственно перед вторым apply не
снят, поэтому эти остаточные различия не приписаны одной команде.

В третьем цикле Rust опубликовал 51409, пока 1С-сеанс №1 уже работал
и опрашивал серверный модуль. Apply вернул rc 0 за 647 мс. Старый
сеанс зафиксировал 41409 дважды до завершения команды и ещё трижды
до остановки наблюдателя. Последняя запись появилась через три секунды
после выхода apply. ConfigSave снова пуста, алиасов 9, все 6 строк
первых двух поколений сохранили свои хеши. Два маркера присутствуют.
Этот сеанс был закрыт при прекращении тестов с внешней обработкой.

## Два старта с наблюдателем в конфигурации

Запуски с внешней EPF потребовали ручного подтверждения её открытия.
Для отдельного контроля подготовлена новая одноразовая БД
`ibcmd_409_online_2342_builtin`. В копии исходного XML наблюдатель
встроен в `Ext/ManagedApplicationModule.bsl`, а для общего модуля
установлено `ServerCall=true`. 1C Designer 8.3.27.2342 собрал CF
`builtin.cf` (SHA-256
`b9811efb448ff57b776b30a6cba556cc8c3a07c9a40724c6e261d5f8ab41db43`).
Нативные SQL create, load, apply и export вернули 0. Оба старта
`1cv8c ENTERPRISE /S<своя ИБ> /C<журнал>` использовали только
встроенный обработчик. При старте он прочитал значение на сервере,
записал результат и закрыл клиент. Первый старт вернул rc 0 и 42,
после штатного частичного импорта и drop-in `--dynamic=force` с rc 0
второй старт вернул rc 0 и 61409. Оба старта завершились без кликов
либо изменения параметров безопасности.

Рабочий исходник и команда запуска сохранены в
[scripts/apply-lab/online-observer](../../../scripts/apply-lab/online-observer).
Сохранённый `run.ps1` дополнительно запущен дважды на той же БД после
публикации. Оба независимых журнала подтвердили 61409 и rc 0.

## Physical marker timestamps on 8.3.27.2342

A restored copy of the native staged backup had five ConfigSave rows, no
dynamic marker and no client sessions. 1C 8.3.27.2342 `config apply
--dynamic=force` returned 0 and consumed all five staged rows. The MSSQL
17.0.1155.3 Windows host reported local time 17:27:13–17:27:19 on
2026-12-02 and UTC time 14:27:13–14:27:19. The raw `datetime2(0)`
`Creation` and `Modified` values were `4026-12-02 17:27:19` in
Config.DynamicallyUpdated and `4026-12-02 17:27:18` in
Params.DynamicallyUpdated. The published aliases copied their original
ConfigSave timestamps (23:23:34–23:23:35 on 4026-12-01).

The managed 2342 ONLINE undo plan uses the SQL host's local clock with
the 2000-year offset for this marker stamp. Publication and the guarded
postimage share one stamp. The measurement used 1C and SQL Server on
the same Windows host.

## Public guarded rollback on 8.3.27.2342

The `bdb7dd01` release binary used the built-in MSSQL client against a
dedicated SQL Server 16.0.1000.6 instance. The starting physical counts
were 11 Config, 4 ConfigSave, 26 Params, and 0 in each CAS table. The
public `mssql-activate-staged-main --mode online --retain-for-undo`
confirmed the publication. Independent SQL readback found 14 Config
rows including two aliases and one marker, 27 Params including the
other marker, and an empty ConfigSave.

The harness sent the newline-terminated `undo` choice. The command
exited 0 with `guarded_online_undo=undone`. All physical headers and
payload hashes in Config, Params, ConfigCAS and ConfigCASSave matched the
original image. ConfigSave stayed empty and exactly one
`ibcmd-rs:undo:<operation>` property recorded the rollback. The private
port range had no listening sockets after exit. The local receipt is
`C:/oc-work/issue409-online-undo/resumed-bdb7dd01-ok-b9fda2a6/receipt.json`.

A separate public control on `f449c29d` published to a fresh staged
copy on the same SQL 16 instance. Before sending `undo`, the harness
changed one alias payload byte and kept the row key, size and timestamps
unchanged. The command retained the original owner at
`guarded_undo_sql_unproved`. A separate full SQL readback matched the
intentionally changed image in all five tables and found no undo
witness. The private 1C listener range was empty.

The two published markers both used `4026-12-02 18:23:07`, within the
independently sampled SQL host's local time interval shifted by 2000
years. The local receipts are
`C:/oc-work/issue409-online-undo/resumed-f449c29d-drift/receipt.json`
and `marker-clock.json` in the same directory.
