# Параметры командной строки ibcmd-rs 0.9.0

В таблицах указана команда, к которой относится параметр. Например,
`infobase config export --base` читает предыдущий `ConfigDumpInfo.xml`,
а `translate --base` читает исходники базовой конфигурации расширения.
Условия применения и примеры собраны в [справочнике команд](COMMANDS.md).

## Совместимый синтаксис

Столбец «Штатный синтаксис» перечисляет параметры 1С, которые принимает
`ibcmd-rs` для указанной команды. Столбец «Дополнения ibcmd-rs» отмечает
параметры, появившиеся в нашей утилите. Семантика и ограничения сверены со
справкой `ibcmd help infobase` платформ 8.3.27.2214 и 8.5.1.1150 и описанием
совместимых маршрутов. Это перечень синтаксиса, а не гарантия для каждой
СУБД: [карта штатных возможностей](COMMANDS.md#карта-штатных-возможностей).
[Руководство 1С](https://1c-dn.com/library/tutorials/1c_enterprise_administrator_guide_file_mode_8_3_27/) · [Поддержка и ограничения](COMMANDS.md#1-синтаксис-штатного-ibcmd)

| Команда | Аргументы | Штатный синтаксис | Дополнения ibcmd-rs |
|---|---|---|---|
| Общие справка и версия | `help infobase` | `--help`, `-h`, `-?` · `--version`, `-v` | `-V` для версии |
| `infobase` · подключение | — | `--config`, `-c` · `--dbms` · `--database-server`, `--db-server` · `--database-name`, `--db-name` · `--database-user`, `--db-user` · `--database-password`, `--db-pwd` · `--request-database-password`, `--request-db-pwd`, `-W` · `--database-path`, `--db-path` | `--db-pwd-env`, `--settings`, `--sqlcmd`, `--trust-server-certificate` |
| `infobase` · рабочие каталоги | — | `--data`, `-d` · `--temp`, `-t` | `--report` |
| `infobase` · каталоги, принимаемые для совместимости | — | `--system`, `--lock`, `--users-data`, `--session-data`, `--stt-data`, `--log-data`, `--ftext-data`, `--ftext2-data`, `--openid-data`, `--bin-data-strg`, `--clnt-notif-data`, `--websocket-data` | — |
| `infobase` · версия формата и RAS | — | — | `--platform`, `--source-version` · `--rac`, `--ras-endpoint`, `--cluster-id`, `--infobase-id` для операций с расширениями |
| `infobase create` | — | `--locale`, `-l` · `--date-offset` · `--create-database` · `--load` · `--import` · `--apply` · `--force`, `-F` | `--source-format`, `--source-profile` для `--import` · `--verify`, `--no-verify` |
| `infobase config` · авторизация 1С | — | `--user`, `-u` · `--password`, `-P` | — |
| `infobase config export` | `<каталог\|архив.zip>` | `--file`, `-f` (обычный CF, допущенный локальный CFE) · `--extension`, `-e` · `--archive`, `-A` · `--threads`, `-T` · `--force` · `--ignore-unresolved-refs` · `--base`, `-b` · `--sync` | `--chart-series-names` |
| `infobase config export info` | — | `--extension`, `-e` · `--out`, `-o` | — |
| `infobase config export status` | — | `--extension`, `-e` · `--base`, `-b` · `--out`, `-o` · `--short`, `-s` | — |
| `infobase config export objects` | `<объекты...>` | `--extension`, `-e` · `--archive`, `-A` · `--ignore-unresolved-refs` · `--out`, `-o` · `--recursive`, `-r` · `--threads`, `-T` | — |
| `infobase config export all-extensions` | `<каталог>` | `--threads`, `-T` | — |
| `infobase config import` | `<каталог\|архив.zip>` / `<корневой.xml>` | `--extension`, `-e` · `--threads`, `-T` · `--out`, `-o` (обычный CF, самостоятельный CFE/EPF/ERF из XML) | `--source-format`, `--source-profile`, `--base-free`, `--verify`, `--no-verify` |
| `infobase config import files` | `<файлы...>` | `--base-dir` · `--archive` · `--partial` · `--no-check` · `--threads`, `-T` | `--verify`, `--no-verify` |
| `infobase config import all-extensions` | `<каталог>` | `--no-check` | — |
| `infobase config apply` | — | `--extension`, `-e` · `--force`, `-F` · `--dynamic` · `--session-terminate`, `--session-terminate-message` | `--exclusivity`, `--recovery-backup`, `--i-have-a-backup` |
| `infobase config save` | `<файл.cf\|.cfe>` | `--db` · `--extension`, `-e` | — |
| `infobase config load` | `<файл.cf\|.cfe>` | `--extension`, `-e` · `--force`, `-F` | — |
| `infobase config generation-id` | — | `--user`, `-u` · `--password`, `-P` | Только для совместимости. Команда читает таблицы напрямую и предупреждает в stderr, что вход в информационную базу не проверяется. |
| `infobase config check` / `reset` / `repair` | — | `--commit`, `--rollback`, `--fix-metadata` (для `repair`) | — |
| `infobase config data-separation list` | — | — | — |
| `infobase config extension list` / `info` / `update` / `delete` | — | `--name`, `--active`, `--safe-mode`, `--unsafe-action-protection`, `--security-profile-name`, `--used-in-distributed-infobase`, `--scope` | — |

| Команда | Штатные варианты, которые обычная сборка ibcmd-rs отклоняет |
|---|---|
| `infobase` | `--pid`, `-p` · `--remote`, `-r` |
| `infobase create` | `--restore` |
| `infobase config export` | `--file`, `-f` для CFE вне допущенной локальной области, EPF/ERF и сочетаний с SQL/поименованным расширением · `--base` и `--sync` одновременно · `--archive` и `--sync` одновременно |
| `infobase config export info`, `status` | `--archive`, `-A` |
| `infobase config import` | `--out`, `-o` для CFE с необходимым контекстом основной конфигурации, SQL-контекста, поименованного расширения и EDT |
| `infobase config import files` | `--extension`, `-e` · `--base-dir` и `--archive` одновременно |

[Ограничения совместимых маршрутов](COMMANDS.md#что-пока-не-поддерживается)

Для `config import` и `config import files` задайте `--report` вне
каталога исходников. При импорте ZIP и загрузке CF через `config load`
выберите отдельный путь рядом с исходным файлом или в другой папке.
Проверка проходит до распаковки и до обращения к базе, в том числе
при `--partial`. При загрузке основной конфигурации в базу путь к источнику
может проходить через символическую ссылку. В пути отчёта такие ссылки
запрещены. Если отдельный отчёт уже существует, команда перезаписывает
его в том же файле с сохранением прав доступа. Повторная запись в файл
с несколькими жёсткими ссылками отклоняется. Перед повторной записью
утилита также проверяет, не указывает ли ссылка из каталога исходников
на файл отчёта или его родительский каталог. Для этого ей нужен доступ
к списку файлов в подпапках, включая каталоги по вложенным ссылкам.
При цикле или ошибке обхода повторная запись отклоняется. Для
`config import files` дополнительно
проверяется фактический путь каждого указанного файла, даже если
`--partial` пропустит его из-за отсутствия. Размещение отчёта в подпапке
исходников, отдельно смонтированной под другим именем, не поддерживается.

Команды `config import --out` (`-o`) и `config import --extension`
(`-e`) требуют новый файл. Команда `config load --extension` не принимает `--report`.
Для параллельных импортов выбирайте разные имена отчётов. Они могут
находиться в одной папке, даже если её ещё нет. При `config export --file`
укажите путь за пределами выгружаемого дерева. Например, для выгрузки
в `run/src` подойдёт `--report=run/result.json`.

Если вы используете JSON как подтверждение операции, выберите путь,
где только доверенные пользователи могут создавать, заменять или удалять
папки и файлы. Это относится ко всем родительским папкам, включая те,
которые будут созданы во время выполнения команды. После записи отчёта
его сохранность зависит от прав доступа к этим папкам.

`--source-profile` требуется для EDT и неприменим к XML/`import files`;
прямой EDT-импорт расширения не поддержан. `--sqlcmd` запрещён у прямого
основного XML-импорта SQL Server 2019+ и собственного применения основной конфигурации;
для импорта TLS проверяется по умолчанию, явный `--trust-server-certificate`
применяется только по решению оператора.

`--dynamic` и `--extension` у `config apply` не означают универсальное
динамическое применение или применение расширений: собственные маршруты
MSSQL ограничены точными сборками и измеренными группами изменений.
См. [условия, интерактивный `prompt` и отказы](COMMANDS.md#применение-конфигурации).

У `export info --out` в `ibcmd-rs` аргумент указывает на существующий
каталог для `ConfigDumpInfo.xml`. `export status --out` принимает имя
файла. Эти запросы поддержаны для File, PostgreSQL и MSSQL, включая
`--extension`/`-e`. Подробности приведены в [описании команд выгрузки](COMMANDS.md#native-export-queries-362).

## Собственные команды ibcmd-rs

Все команды и параметры следующих таблиц относятся к `ibcmd-rs`.
У каждой команды доступен `--help` (`-h`), версия утилиты отображается
через `ibcmd-rs --version` (`-v`, `-V`). Типы значений, умолчания
и обязательность параметров печатает `ibcmd-rs <команда> --help`.
Профиль перевода и примеры запуска описаны в [справочнике](COMMANDS.md#перевод-исходников-и-сборка).
`translate --dry-run` печатает текстовый diff, `--dry-run --json` — машинный
отчёт; запись нового дерева выполняет `--output`, сборку нового CF/CFE —
`--build` с `--platform`. Режимы взаимоисключающие.

### Перевод, архивы и преобразования

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `convert` | `<INPUT>`, `<OUTPUT>` | `--source-format <SOURCE_FORMAT>`, `--target-format <TARGET_FORMAT>`, `--source-profile <SOURCE_PROFILE>`, `--target-profile <TARGET_PROFILE>`, `--loss <LOSS>`, `--dry-run`, `--report <REPORT>`, `--profile-dir <PROFILE_DIR>`, `--source-compression <SOURCE_COMPRESSION>`, `--target-revision <TARGET_REVISION>`, `--target-storage-version <TARGET_STORAGE_VERSION>`, `--target-page-size <TARGET_PAGE_SIZE>`, `--target-reserved <TARGET_RESERVED>` |
| `translate` | `<INPUT>` при запуске без `--translation-profile` | `--translation-profile <ID>`, `--interface-parts <LANG=PART[,PART]>`, `--source-format <SOURCE_FORMAT>`, `--source-profile <SOURCE_PROFILE>`, `--mode <MODE>`, `--source-language <SOURCE_LANGUAGE>`, `--target-language <TARGET_LANGUAGES>`, `--dictionary-project <DICTIONARY_PROJECTS>`, `--owner <OWNER>`, `--base <BASE>`, `--base-owner <BASE_OWNER>`, `--scope <SCOPES>`, `--folded-keys`, `--dry-run`, `--output <OUTPUT>`, `--build <BUILD>`, `--platform <PLATFORM>`, `--build-base-source <BUILD_BASE_SOURCE>`, `--build-extension-source <BUILD_EXTENSION_SOURCE>`, `--strict`, `--language-tool-placeholders`, `--json` |
| `cf` | — | — |
| `compatibility` | — | `-o, --output <OUTPUT>` |
| `cf inspect` | `<INPUT>` | `--profile <PROFILE>`, `--compression <COMPRESSION>`, `--element <ELEMENTS>` |
| `cf verify` | `<INPUT>` | `--profile <PROFILE>`, `--compression <COMPRESSION>`, `--element <ELEMENTS>`, `--list-only`, `--expect-sha256 <NAME=SHA256>` |
| `cf extract` | `<INPUT>`, `<ELEMENT>`, `<OUTPUT_DIR>` | `--profile <PROFILE>`, `--compression <COMPRESSION>` |
| `cf export` | `<INPUT>`, `<OUTPUT_DIR>` | `--profile <PROFILE>`, `--compression <COMPRESSION>`, `--platform <VERSION>`, `--overwrite`, `--index`, `--fail-on-opaque`, `--update` |
| `cf overlay` | `<BASE>`, `<OUTPUT>` | `--profile <PROFILE>`, `--compression <COMPRESSION>`, `--platform <VERSION>`, `--module <KEY=FILE>`, `--raw-asset <KEY=FILE>`, `--compiled-asset <KEY=FILE>`, `--metadata-xml <KEY=FILE>`, `--common-module-xml <KEY=FILE>`, `--command-interface <KEY=FILE>`, `--form-xml <KEY=FILE>` |
| `cf bootstrap` | `<SOURCE_DIR>`, `<OUTPUT>` | `--platform <VERSION>`, `--target-profile <TARGET_PROFILE>`, `--profile-dir <PROFILE_DIR>`, `--revision <REVISION>`, `--storage-version <STORAGE_VERSION>`, `--page-size <PAGE_SIZE>`, `--reserved <RESERVED>`, `--base-free` |
| `cf load` | `<SOURCE_DIR>`, `<OUTPUT>` | `--base <BASE>`, `--platform <VERSION>` |

### Редактор, MCP и настройки

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `serve` | — | `--stdio` |
| `mcp` | — | `--settings <SETTINGS>`, `--policy <POLICY>` |
| `objects` | — | — |
| `settings` | — | — |
| `objects tree` | — | `--rows-dir <ROWS_DIR>`, `--server <SERVER>`, `--database <DATABASE>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--platform <VERSION>`, `--node <NODE>` |
| `objects status` | — | `--rows-dir <ROWS_DIR>`, `--server <SERVER>`, `--database <DATABASE>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--platform <VERSION>`, `--source-dir <SOURCE_DIR>`, `--object <FULL_NAME>` |
| `objects read` | — | `--rows-dir <ROWS_DIR>`, `--server <SERVER>`, `--database <DATABASE>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--platform <VERSION>`, `--path <PATH>`, `-o, --output <OUTPUT>` |
| `objects export` | — | `--rows-dir <ROWS_DIR>`, `--server <SERVER>`, `--database <DATABASE>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--platform <VERSION>`, `--target-dir <TARGET_DIR>`, `--object <FULL_NAME>` |
| `settings show` | — | `--db-server <DB_SERVER>`, `--db-name <DB_NAME>`, `--config <CONFIG>`, `--platform <VERSION>`, `--json` |

### Исходники и сравнение

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `scan` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `plan` | `<CURRENT>` | `-b, --baseline <BASELINE>`, `-o, --output <OUTPUT>` |
| `source-diff` | `<LEFT>`, `<RIGHT>` | `--path-prefix <PATH_PREFIX>`, `-o, --output <OUTPUT>` |
| `source-diff-explain` | `<PATH>` | `--diff <DIFF>`, `--left-root <LEFT_ROOT>`, `--right-root <RIGHT_ROOT>`, `--leaf-path-prefix <LEAF_PATH_PREFIX>`, `--limit <LIMIT>`, `-o, --output <OUTPUT>` |
| `source-diff-signatures` | `<DIFF>` | `--max-files-per-kind <MAX_FILES_PER_KIND>`, `--kind-limit <KIND_LIMIT>`, `--top <TOP>`, `--examples-per-signature <EXAMPLES_PER_SIGNATURE>`, `-o, --output <OUTPUT>` |
| `source-diff-matrix` | `<DIFF>` | `--database <DATABASE>`, `--run-id <RUN_ID>`, `--git-sha <GIT_SHA>`, `--full`, `--scoped`, `-o, --output <OUTPUT>`, `--markdown <MARKDOWN>`, `--overwrite` |
| `source-diff-matrix-merge` | `<MATRICES>...` | `-o, --output <OUTPUT>`, `--markdown <MARKDOWN>`, `--overwrite` |
| `source-three-way-oracle` | — | `--native <NATIVE>`, `--edt <EDT>`, `--ours <OURS>`, `--source-version <SOURCE_VERSION>`, `--native-tool-version <NATIVE_TOOL_VERSION>`, `--edt-tool-version <EDT_TOOL_VERSION>`, `--ours-tool-version <OURS_TOOL_VERSION>`, `--max-files <MAX_FILES>`, `--max-total-bytes <MAX_TOTAL_BYTES>`, `--max-file-bytes <MAX_FILE_BYTES>`, `-o, --output <OUTPUT>`, `--markdown <MARKDOWN>` |
| `apply-check-trees` | — | `--old <OLD>`, `--new <NEW>`, `--json`, `--fail-on-restructuring`, `--s1` |

### Обслуживание баз и снимки SQL Server

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `mssql-dump-config` | — | `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--runtime-journal <RUNTIME_JOURNAL>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--trust-server-certificate`, `--database <DATABASE>`, `--rows-dir <ROWS_DIR>`, `--file-infobase <FILE_INFOBASE>`, `-o, --output-dir <OUTPUT_DIR>`, `--overwrite`, `--include-config-save`, `--main-configuration`, `--file-name <FILE_NAMES>`, `--file-name-list <FILE_NAME_LISTS>`, `--object <FULL_NAME>`, `--inflate`, `--extract-module-text`, `--extract-metadata-xml`, `--chart-series-names <CHART_SERIES_NAMES>`, `--require-complete-root-metadata`, `--require-complete-source-assets`, `--collect-all-source-asset-diagnostics`, `--platform <VERSION>`, `--no-binary-rows`, `--base <FILE>`, `--sync` |
| `mssql-save-config` | `<OUTPUT>` | `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--trust-server-certificate`, `--database <DATABASE>`, `--rows-dir <ROWS_DIR>`, `--db`, `--overwrite` |
| `mssql-load-config` | `<INPUT>` | `--database <DATABASE>`, `--script-only`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-extension-list` | — | `--sqlcmd <SQLCMD>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--sqlcmd-trust-cert`, `--database <DATABASE>`, `--format <FORMAT>` |
| `mssql-dump-extension` | — | `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--sqlcmd-trust-cert`, `--database <DATABASE>`, `--extension <EXTENSION>`, `--all-extensions`, `-o, --output-dir <OUTPUT_DIR>`, `--overwrite`, `--image <IMAGE>`, `--platform <VERSION>` |
| `mssql-load-extension` | — | `--platform-profile <PLATFORM_PROFILE>`, `--rac <RAC>`, `--ras-endpoint <RAS_ENDPOINT>`, `--cluster-id <CLUSTER_ID>`, `--infobase-id <INFOBASE_ID>`, `--infobase-user <INFOBASE_USER>`, `--infobase-pwd <INFOBASE_PWD>`, `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--extension <EXTENSION>`, `--all-extensions`, `-i, --input-dir <INPUT_DIR>`, `--path-prefix <PATH_PREFIX>`, `--replace-staging`, `--dry-run`, `--allow-non-lab`, `--sqlcmd-trust-cert`, `--platform <VERSION>` |
| `mssql-activate-staged-extension` | — | `--platform-profile <PLATFORM_PROFILE>`, `--rac <RAC>`, `--ras-endpoint <RAS_ENDPOINT>`, `--cluster-id <CLUSTER_ID>`, `--infobase-id <INFOBASE_ID>`, `--infobase-user <INFOBASE_USER>`, `--infobase-pwd <INFOBASE_PWD>`, `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--extension <EXTENSION>`, `--mode <MODE>`, `--dry-run`, `--allow-non-lab`, `--sqlcmd-trust-cert`, `--script-output <SCRIPT_OUTPUT>`, `--recovery-output <RECOVERY_OUTPUT>` |
| `mssql-dump-timing-summary` | `<INPUT>...` | `-o, --output <OUTPUT>` |
| `mssql-compare` | — | `--server <SERVER>`, `--sqlcmd <SQLCMD>`, `--left <LEFT>`, `--right <RIGHT>`, `-o, --output <OUTPUT>` |
| `mssql-activation-snapshot` | — | `--server <SERVER>`, `--database <DATABASE>`, `--sqlcmd <SQLCMD>`, `-o, --output <OUTPUT>` |
| `mssql-activation-diff` | — | `--before <BEFORE>`, `--after <AFTER>`, `-o, --output <OUTPUT>` |
| `mssql-activate-staged-main` | — | `--managed-worker-parent <MANAGED_WORKER_PARENT>`, `--managed-platform-bin <MANAGED_PLATFORM_BIN>`, `--managed-powershell <MANAGED_POWERSHELL>`, `--managed-agent-port <MANAGED_AGENT_PORT>`, `--managed-cluster-port <MANAGED_CLUSTER_PORT>`, `--managed-ras-port <MANAGED_RAS_PORT>`, `--managed-worker-first <MANAGED_WORKER_FIRST>`, `--managed-worker-last <MANAGED_WORKER_LAST>`, `--managed-timeout-seconds <MANAGED_TIMEOUT_SECONDS>`, `--managed-registration-user <MANAGED_REGISTRATION_USER>`, `--managed-registration-pwd-env <MANAGED_REGISTRATION_PWD_ENV>`, `--managed-infobase-user <MANAGED_INFOBASE_USER>`, `--managed-infobase-pwd-env <MANAGED_INFOBASE_PWD_ENV>`, `--retain-for-undo`, `--live-checkpoint`, `--live-compact-recovery`, `--platform-profile <PLATFORM_PROFILE>`, `--sqlcmd-trust-cert`, `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--mode <MODE>`, `--dry-run`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>`, `--recovery-output <RECOVERY_OUTPUT>`, `--tail-log-output <TAIL_LOG_OUTPUT>`, `--interrupt-sessions`, `--rac <RAC>`, `--ras-endpoint <RAS_ENDPOINT>`, `--cluster-id <CLUSTER_ID>`, `--infobase-id <INFOBASE_ID>`, `--infobase-user <INFOBASE_USER>`, `--infobase-pwd <INFOBASE_PWD>` |
| `mssql-live-continue` | — | `--artifact <ARTIFACT>`, `--database <DATABASE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--sqlcmd-trust-cert`, `--allow-non-lab`, `--interrupt-sessions`, `--rac <RAC>`, `--ras-endpoint <RAS_ENDPOINT>`, `--infobase-user <INFOBASE_USER>`, `--infobase-pwd <INFOBASE_PWD>` |
| `mssql-apply-check` | — | `--server <SERVER>`, `--database <DATABASE>`, `--tree <TREE>`, `--partial`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--xml-version <XML_VERSION>`, `--json`, `--fail-on-restructuring`, `--s1` |
| `mssql-config-apply` | — | `--platform-profile <PLATFORM_PROFILE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--dry-run`, `--rehearse`, `--allow-non-lab`, `--exclusivity <EXCLUSIVITY>`, `--recovery-dir <RECOVERY_DIR>`, `--recovery-blobs <RECOVERY_BLOBS>`, `--recovery-keep <RECOVERY_KEEP>`, `--allow-restructure <ALLOW_RESTRUCTURE>`, `--i-have-a-backup`, `--recovery-backup <RECOVERY_BACKUP>`, `--restructure-limit-rows <RESTRUCTURE_LIMIT_ROWS>`, `--restructure-limit-bytes <RESTRUCTURE_LIMIT_BYTES>`, `--gate <GATE>`, `--admit-unverified-roles`, `--script-output <SCRIPT_OUTPUT>`, `--report <REPORT>` |
| `mssql-apply-source-change` | — | `--managed-worker-parent <MANAGED_WORKER_PARENT>`, `--managed-platform-bin <MANAGED_PLATFORM_BIN>`, `--managed-powershell <MANAGED_POWERSHELL>`, `--managed-agent-port <MANAGED_AGENT_PORT>`, `--managed-cluster-port <MANAGED_CLUSTER_PORT>`, `--managed-ras-port <MANAGED_RAS_PORT>`, `--managed-worker-first <MANAGED_WORKER_FIRST>`, `--managed-worker-last <MANAGED_WORKER_LAST>`, `--managed-timeout-seconds <MANAGED_TIMEOUT_SECONDS>`, `--managed-registration-user <MANAGED_REGISTRATION_USER>`, `--managed-registration-pwd-env <MANAGED_REGISTRATION_PWD_ENV>`, `--managed-infobase-user <MANAGED_INFOBASE_USER>`, `--managed-infobase-pwd-env <MANAGED_INFOBASE_PWD_ENV>`, `--live-checkpoint`, `--platform-profile <PLATFORM_PROFILE>`, `--sqlcmd <SQLCMD>`, `--bcp-executable <BCP_EXECUTABLE>`, `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--sqlcmd-trust-cert`, `--database <DATABASE>`, `--source-root <SOURCE_ROOT>`, `--path <SOURCE_PATH>`, `--extension <EXTENSION>`, `--mode <MODE>`, `--dry-run`, `--allow-non-lab`, `--platform <VERSION>`, `--script-output <SCRIPT_OUTPUT>`, `--recovery-output <RECOVERY_OUTPUT>`, `--tail-log-output <TAIL_LOG_OUTPUT>`, `--interrupt-sessions`, `--rac <RAC>`, `--ras-endpoint <RAS_ENDPOINT>`, `--cluster-id <CLUSTER_ID>`, `--infobase-id <INFOBASE_ID>`, `--infobase-user <INFOBASE_USER>`, `--infobase-pwd <INFOBASE_PWD>`, `--watch`, `--watch-debounce-ms <WATCH_DEBOUNCE_MS>` |
| `mssql-restructure` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--dry-run`, `--trial`, `--skip-session-check`, `--allow-non-lab`, `--names-version <NAMES_VERSION>`, `--alter-add`, `--skip-xdto`, `--skip-registry`, `--report <REPORT>`, `--dump-plan <DUMP_PLAN>`, `--extensions-report <EXTENSIONS_REPORT>`, `--through-apply`, `--rehearse`, `--script-output <SCRIPT_OUTPUT>`, `--restructure-limit-rows <RESTRUCTURE_LIMIT_ROWS>`, `--restructure-limit-bytes <RESTRUCTURE_LIMIT_BYTES>`, `--recovery-dir <RECOVERY_DIR>`, `--recovery-backup <RECOVERY_BACKUP>`, `--i-have-a-backup` |
| `mssql-audit-source-parity` | — | `--server <SERVER>`, `--database <DATABASE>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--batch-size <BATCH_SIZE>`, `--platform <VERSION>`, `--path-prefix <PATH_PREFIX>`, `-o, --output <OUTPUT>` |
| `mssql-clone` | — | `--server <SERVER>`, `--sqlcmd <SQLCMD>`, `--source <SOURCE>`, `--target <TARGET>`, `--backup <BACKUP>`, `--overwrite`, `--allow-non-lab` |
| `mssql-storage-export` | — | `--server <SERVER>`, `--database <DATABASE>`, `-o, --output-dir <OUTPUT_DIR>`, `--sqlcmd <SQLCMD>`, `--bcp <BCP>`, `--bcp-trust-cert`, `--overwrite` |
| `mssql-storage-import` | — | `--server <SERVER>`, `--database <DATABASE>`, `-i, --input-dir <INPUT_DIR>`, `--sqlcmd <SQLCMD>`, `--bcp <BCP>`, `--bcp-trust-cert`, `--replace`, `--allow-non-lab` |
| `mssql-delta-export` | — | `--server <SERVER>`, `--database <DATABASE>`, `-o, --output-dir <OUTPUT_DIR>`, `--sqlcmd <SQLCMD>`, `--bcp <BCP>`, `--bcp-trust-cert`, `--overwrite` |
| `mssql-delta-import` | — | `--server <SERVER>`, `--database <DATABASE>`, `-i, --input-dir <INPUT_DIR>`, `--sqlcmd <SQLCMD>`, `--bcp <BCP>`, `--bcp-trust-cert`, `--replace-config-save`, `--allow-non-lab` |

### Подготовка объектов SQL Server

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `mssql-stage-common-module` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--module-id <MODULE_ID>`, `--text <TEXT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-modules` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--module <MODULES>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-module-metadata` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--module-id <MODULE_ID>`, `--xml <XML>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-module-object` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--module-id <MODULE_ID>`, `--xml <XML>`, `--text <TEXT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-module-objects` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--xml <XMLS>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-metadata-objects` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--xml <XMLS>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-source-metadata-objects` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-source-common-module-objects` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--database <DATABASE>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-source-objects` | — | `--server <SERVER>`, `--sql-user <SQL_USER>`, `--sql-pwd <SQL_PWD>`, `--sql-pwd-env <SQL_PWD_ENV>`, `--trust-server-certificate`, `--database <DATABASE>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--batch-size <BATCH_SIZE>`, `--platform <VERSION>`, `--path-prefix <PATH_PREFIX>`, `--file <PATH>`, `--script-output <SCRIPT_OUTPUT>`, `--script-only`, `--bulk`, `--per-row`, `--bcp-executable <BCP_EXECUTABLE>`, `--base-free`, `--verify` |
| `mssql-stage-exchange-plan-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-business-process-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-document-journal-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-report-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-data-processor-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-catalog-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-information-register-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-scheduled-job-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-xdtopackage-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-role-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-constant-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-defined-type-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-session-parameter-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-settings-storage-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-functional-option-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-functional-options-parameter-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-event-subscription-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-http-service-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-web-service-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-attribute-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-language-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-style-item-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-style-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-bot-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-document-numerator-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-integration-service-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-sequence-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-ws-reference-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-task-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-subsystem-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-command-group-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-enum-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-document-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-filter-criteria-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-accounting-register-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-accumulation-register-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-calculation-register-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-chart-of-characteristic-types-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-chart-of-accounts-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-chart-of-calculation-types-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-chart-of-calculation-registers-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-command-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-form-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-picture-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |
| `mssql-stage-common-template-object` | — | `--server <SERVER>`, `--database <DATABASE>`, `--xml <XML>`, `--source-root <SOURCE_ROOT>`, `--sqlcmd <SQLCMD>`, `--replace-config-save`, `--allow-non-lab`, `--script-output <SCRIPT_OUTPUT>` |

### Анализ форм, макетов и служебных данных

| Команда | Позиционные аргументы | Параметры ibcmd-rs |
|---|---|---|
| `audit-spreadsheet-templates` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `audit-spreadsheet-roundtrip` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `audit-form-sources` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `form-diff-candidates` | — | `--base-xml <BASE_XML>`, `--variant-xml <VARIANT_XML>`, `--base-blob <BASE_BLOB>`, `--variant-blob <VARIANT_BLOB>`, `-o, --output <OUTPUT>` |
| `form-provenance-corpus` | — | `--run-root <RUN_ROOT>`, `--output <OUTPUT>`, `--property <PROPERTY>`, `--source-commit <SOURCE_COMMIT>` |
| `mxl-line-provenance-corpus` | — | `--run-root <RUN_ROOT>`, `--output <OUTPUT>`, `--asset <ASSET>` |
| `form-context-summary` | — | `--run-root <RUN_ROOT>`, `--source-commit <SOURCE_COMMIT>` |
| `audit-source-load-coverage` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `audit-form-body-blockers` | `<ROOT>` | `-o, --output <OUTPUT>` |
| `audit-native-form-writer` | `<ROOT>`, `<BODIES>` | `-o, --output <OUTPUT>` |
| `audit-dcs-template-writer` | `<ROOT>`, `<BODIES>`, `<DUMP>` | `-o, --output <OUTPUT>` |
| `trace-template` | `<OUTPUT_DIR>` | `--overwrite` |
| `trace-analyze` | `<INPUT>...` | `-o, --output <OUTPUT>` |
| `storage-map` | `<INPUT>...` | `-o, --output <OUTPUT>` |
| `module-blob-pack` | — | `--text <TEXT>`, `-o, --output <OUTPUT>`, `--base-blob <BASE_BLOB>`, `--info-file <INFO_FILE>` |
| `versions-blob-patch` | — | `-i, --input <INPUT>`, `-o, --output <OUTPUT>`, `--change <CHANGES>`, `--no-standard-entries` |
