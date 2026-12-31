//! The Russian help of the drop-in modes, in the layout of the platform's
//! `ibcmd help infobase`.

use super::parse::{INFOBASE, NodeKind, OTHER_MODES, command_paths};

/// `ibcmd help infobase`.
pub fn infobase_help(program: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let unsupported = command_paths()
        .into_iter()
        .filter(|(path, kind)| {
            *kind == NodeKind::Unsupported
                // a command whose parent is already listed as unsupported
                && super::parse::node_at(&path[..path.len() - 1])
                    .is_none_or(|parent| parent.kind != NodeKind::Unsupported)
        })
        .map(|(path, _)| format!("        {program} infobase {}", path.join(" ")))
        .collect::<Vec<_>>()
        .join("\n");
    let modes = OTHER_MODES
        .iter()
        .map(|(mode, _)| *mode)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "ibcmd-rs {version}: выгрузка и загрузка конфигурации информационной базы Microsoft SQL Server \
без платформы 1С:Предприятия, с командной строкой ibcmd
{summary}

Использование:

\t{program} infobase [command] [options] [arguments]

Общие параметры:

    --version | -v
        получение версии утилиты

    --help | -? | -h
        отображение краткой информации об утилите

Режим:

    infobase
        {summary}

Параметры:

    --config=<path> | -c <path>
        Путь к конфигурационному файлу ibcmd. Из его раздела database:
        берутся СУБД, сервер, база, пользователь и пароль, не заданные
        параметрами

    --dbms=<kind>
        Тип СУБД, в которой размещается информационная база:
        MSSQLServer или PostgreSQL (на PostgreSQL выполняются config
        export, config import, config load, config check и первое config apply)

    --database-server=<server> | --db-server=<server>
        Имя сервера СУБД: server, server\\instance, server/instance или
        server,port (по умолчанию из настроек, иначе localhost)

    --database-name=<name> | --db-name=<name>
        Имя базы данных

    --database-user=<name> | --db-user=<name>
        Имя пользователя сервера СУБД. Без него (и без настроек) используется
        проверка подлинности Windows

    --database-password=<password> | --db-pwd=<password>
        Пароль пользователя сервера СУБД. Без него берется из переменной
        окружения IBCMD_DB_PSW или из раздела database: файла --config

    --request-database-password | --request-db-pwd | -W
        Запрос пароля пользователя сервера СУБД через стандартный поток ввода (STDIN)

    --data=<path> | -d <path>
        Путь к каталогу данных сервера. Импорт оставляет служебные файлы
        в его подкаталоге temp

    --temp=<path> | -t <path>
        Путь к каталогу временных файлов (относительный путь считается от
        каталога данных сервера)

    --system, --lock, --users-data, --session-data, --stt-data, --log-data,
    --ftext-data, --ftext2-data, --openid-data, --bin-data-strg,
    --clnt-notif-data, --websocket-data
        Принимаются для совместимости и не используются

    --database-path=<path> | --db-path=<path>
        Каталог файловой информационной базы (с файлом 1Cv8.1CD) вместо
        --dbms, --db-server и --db-name. Поддерживаются config export,
        config import и config check; база должна быть закрыта для загрузки,
        перед записью сохраняется копия 1Cv8.1CD.ibcmd-rs.bak

Команды:

    create
        Создание информационной базы (File .1CD, MSSQLServer, PostgreSQL)

        --locale=<name> | -l <name>
            Имя локейла информационной базы (ru_RU по умолчанию, либо en_US)

        --date-offset=<years>
            Смещение дат для Microsoft SQL Server (по умолчанию 2000)

        --create-database
            Создать базу данных в случае отсутствия

        --import=<directory>
            После создания загрузить конфигурацию из каталога XML или проекта EDT
            (при --source-format=edt --source-profile=<profile>) в ConfigSave

        --source-format=<xml|edt>
            Формат каталога для --import (по умолчанию xml)

        --source-profile=<profile>
            Профиль проекта EDT (edt-2025.1-xml-2.20, edt-2025.2-xml-2.20/2.21,
            edt-2026.1-xml-2.20/2.21, edt-2026.2-xml-2.20/2.21; прежние
            edt-2025.2.3-* и edt-2026.2.2-* сохранены) при --source-format=edt

        --load=<file>
            После создания загрузить конфигурацию из файла .cf в ConfigSave

        --apply
            Для File (--db-path): после создания и загрузки применить первую
            поддерживаемую конфигурацию собственным исполнителем. При отказе
            применения созданная база и её резервная копия сохраняются.
            Для MSSQLServer и PostgreSQL: первое применение после
            --import/--load собственным исполнителем. При отказе созданная
            база сохраняется, отчёт отдельно указывает создание и применение.

    config
        Управление конфигурацией информационной базы

        --user=<name> | -u <name>
            Имя пользователя информационной базы. Используется для проверки
            привязки RAS при загрузке и применении SQL-расширения

        --password=<password> | -P <password>
            Пароль пользователя информационной базы для проверки RAS

        Дополнительные команды:
            export
                Экспорт конфигурации в XML

                --file=<path> | -f <path>
                    Полная выгрузка обычного CF или допущенного локального CFE
                    (корень, языки, собственные общие модули) без доступа к базе.
                    CFE выгружается без ConfigDumpInfo.xml. Каталог
                    должен отсутствовать или быть пустым. --platform задаёт
                    XML-версию, параметры --db-path и --data принимаются для
                    совместимости файлового контекста.
                    Для --report укажите новый файл вне дерева выгрузки.
                    Каталог выгрузки и отчёт могут иметь общую папку.

                --extension=<name> | -e <name>
                    Экспортировать расширение конфигурации с этим именем, а не
                    конфигурацию. Выгружается то состояние расширения, которое
                    выгружает ibcmd: подготовленное к применению, если оно есть
                    (File 8.3.27/MSSQL). Для File 8.5.1 и PostgreSQL допущено
                    завершённое активное локальное состояние.

                --threads=<n> | -T <n>
                    Количество потоков, используемых при экспорте

                --force
                    Принимается для совместимости. Каталог выгрузки, как и у
                    ibcmd, должен быть пустым или отсутствовать (кроме
                    выгрузки с --base или --sync)

                --chart-series-names=<stored|russian|english>
                    Язык только автоматически созданных подписей диаграмм.
                    По умолчанию stored: хранимое написание. Пользовательские
                    подписи сохраняются. russian/english требуют полной
                    выгрузки без --base, --sync и --extension.

                --ignore-unresolved-refs
                    Принимается для совместимости (также в export objects)

                --archive | -A
                    Выгрузить XML-дерево в ZIP-архив (основная конфигурация,
                    --extension или export objects --out=<file.zip>). Нельзя
                    сочетать с --sync

                --base=<path> | -b <path>
                    Файл ConfigDumpInfo.xml предыдущей выгрузки. Выгружаются
                    только объекты, версия (configVersion) которых отличается
                    от указанной в файле, и ConfigDumpInfo.xml всей
                    конфигурации (или выбранного --extension); файлы остальных
                    объектов не записываются. При удалении или переименовании
                    требуется полная выгрузка (код -1). Без изменений ничего
                    не записывается.

                --sync
                    Обновить существующий каталог по его ConfigDumpInfo.xml
                    (для основной конфигурации или выбранного --extension).
                    При удалении/переименовании требуется полная выгрузка
                    (код -1); при отсутствии изменений файлы не записываются.
                    Нельзя указывать вместе с --base (код 2).

                info [--extension=<name>] [--out=<directory>]
                    ConfigDumpInfo конфигурации или расширения. Без --out:
                    XML в stdout без BOM; --out: существующий каталог.

                status [--extension=<name>] --base=<ConfigDumpInfo.xml> [--out=<file>] [--short]
                    Изменения версий конфигурации или расширения: added/modified;
                    при удалении или переименовании modified: all. Без изменений
                    stdout пуст.

                objects [--extension=<name>] [--archive] [--ignore-unresolved-refs] --out=<directory|file.zip> [--recursive] <objects...>
                    Выбранные объекты конфигурации или расширения по полному
                    имени (в каталог или с --archive в ZIP-архив). Дочерние
                    объекты включаются только с --recursive. Без ConfigDumpInfo.xml.

                all-extensions [--report=<file>] <directory>
                    Полный набор активных локальных расширений: File,
                    PostgreSQL, MSSQLServer. Публикуется единое полное дерево
                    только после подтверждения всех расширений; подготовленное
                    состояние и непустой каталог отклоняются.
                    Отчёт — только новый файл вне каталога выгрузки.

                <path>
                    путь к каталогу файлов конфигурации

            import
                Импорт конфигурации из XML или проекта EDT в сохраненную
                конфигурацию базы (таблица ConfigSave); применяет ее команда
                config apply. Если в базе нет конфигурации дерева (пустая база),
                каждая строка собирается из дерева, конфигурация базы не читается

                --out=<file.cf|file.cfe|file.epf|file.erf> | -o <file>
                    Собрать обычный CF или самостоятельный локальный CFE из
                    полного XML-дерева, либо отдельный EPF/ERF из явно
                    указанного корневого XML и его каталога.
                    CFE без контекста основной конфигурации: допущенные
                    собственные объекты, корневое и языковое описание.
                    Выход должен отсутствовать. Полная обратная проверка
                    исходников обязательна; --db-path и --data не используются.

                --source-format=<xml|edt>
                    Формат исходного дерева: xml (по умолчанию) или edt

                --source-profile=<profile>
                    Явный профиль проекта EDT (edt-2025.1-xml-2.20,
                    edt-2025.2-xml-2.20/2.21, edt-2026.1-xml-2.20/2.21,
                    edt-2026.2-xml-2.20/2.21; прежние edt-2025.2.3-* и
                    edt-2026.2.2-* сохранены); обязателен при --source-format=edt

                --extension=<name> | -e <name>
                    Загрузить XML установленного активного SQL-расширения
                    в ConfigCASSave на 8.3.27.2214 или 8.5.1.1150. Дерево
                    проверяется обратной выгрузкой; реструктуризация не
                    выполняется. Нужна привязка RAS, указанная ниже.
                    Для --report укажите новый файл вне каталога исходников.
                    При импорте ZIP отчёт не может заменить архив.
                    Для параллельных импортов задайте разные имена отчётов.

                --threads=<n> | -T <n>
                    Количество потоков при компиляции и проверке импорта

                <path>
                    путь к каталогу или ZIP-архиву с файлами конфигурации

                Дополнительные команды:
                    all-extensions [--no-check] <directory>
                        Подготовить все уже зарегистрированные локальные
                        расширения File, PostgreSQL или SQL Server одним
                        атомарным изменением ConfigCASSave.
                        Только полный набор исходников, правки обычных BSL
                        и скалярной версии; незавершённые, новые и структурные
                        расширения отклоняются.

                    files
                        Импорт выбранных файлов конфигурации из XML: в
                        ConfigSave записываются только строки, которые
                        собираются из перечисленных файлов (описание объекта,
                        модуль, форма, макет, справка...), и root, version,
                        versions; остальные строки остаются как в
                        конфигурации базы. Файл описания объекта
                        (Catalogs/X.xml) загружает объект целиком: его
                        файлы, которые есть в каталоге, и вложенные объекты,
                        как у платформы. Объект каждого файла должен быть в
                        базе, а файл его описания - в каталоге. Удаление
                        файлов и объектов, новые объекты, Configuration.xml
                        и загрузка поверх уже подготовленной в ConfigSave
                        не выполняются: код возврата 1

                        --base-dir=<path>
                            Каталог, относительно которого указаны файлы.
                            Файл вне его не загружается

                        --archive=<file.zip>
                            ZIP-архив с XML-файлами вместо --base-dir
                            (взаимоисключающе с --base-dir)

                        --partial
                            Разрешить частичный набор файлов объектов: файл
                            из списка, которого нет в каталоге, пропускается,
                            тела загружаемого целиком объекта, которых нет в
                            каталоге, остаются. Без него платформа их удаляет;
                            ibcmd-rs такую загрузку отклоняет (код 1)

                        --no-check
                            Не проверять перед записью, что выгрузка
                            загруженных строк совпадает с перечисленными
                            файлами (по умолчанию проверяется)

                        <file> ...
                            файлы конфигурации для загрузки, относительно
                            --base-dir

            apply
                Для закрытой File базы (--db-path): первичное применение
                Language/CommonModule и простых Catalog/Document, без
                изменений существующей конфигурации и расширений. Публикация
                монопольна и сохраняет исходный файл в .ibcmd-rs.bak.
                Для первого применения задайте --platform=8.3.27 или 8.5.1
                (либо platform-version в настройках); пустой ConfigSave
                не требует выбора профиля и не меняет файл.

                --extension=<name> | -e <name>
                    Монопольно применить выбранное SQL-расширение на точных
                    8.3.27.2214 и 8.5.1.1150. Без стадии ничего не меняется.
                    Изменения структуры, --dynamic=force и завершение сеансов
                    не поддерживаются. Нужна привязка RAS, указанная ниже

                Обновление основной конфигурации базы данных: переносит конфигурацию,
                сохраненную командой import (таблица ConfigSave), в действующую
                (таблица Config) в монопольном режиме, одной транзакцией.
                Реструктуризацию реквизитов справочников и документов
                (добавление, удаление, увеличение длины строки, индексирование
                реквизита) и создание нового справочника или документа (без
                форм, макетов, команд и предопределенных элементов) выполняет
                само, в той же транзакции, если указан
                --recovery-backup или --i-have-a-backup; без них ничего не
                меняет и отвечает про резервную копию, код возврата 1. Другую
                реструктуризацию базы (или изменение, которое ibcmd-rs не
                выполняет) не выполняет, ничего не меняет и отвечает
                \"требуется штатный config apply: <причины>\", код возврата 1.
                Если к базе подключены другие сеансы, отказывает словами ibcmd
                об исключительной блокировке, код возврата -1 (если небольшую
                конфигурацию можно применить динамически, добавляет строку
                \"можно применить динамически: --dynamic=force\")

                --force | -F
                    Подтверждение выполнения операции в случае наличия
                    предупреждений. Принимается: предупреждений, которые нужно
                    подтверждать, это применение не выдает

                --dynamic=<auto|disable|prompt|force>
                    Использование динамического обновления. auto (по
                    умолчанию), disable и неинтерактивный prompt выполняются
                    монопольно. prompt в терминале после отказа SQL-guard до
                    записи предлагает отмену, один монопольный повтор или
                    явно выбранное динамическое обновление допустимой группы
                    строк. Это не режим --pid/--remote и не завершение сеансов.
                    force публикует небольшую конфигурацию (строки нескольких
                    общих модулей и общих форм и служебные строки, не более 128
                    строк) поколением рядом с действующей, не требуя
                    монопольного доступа и не отключая сеансы; любую другую
                    конфигурацию не применяет и отвечает \"требуется штатный
                    config apply: <причины>\", код возврата 1. На 8.3.27.2214
                    допускается измеренная группа общих модулей и общих форм,
                    включая проверенную историю поколений. На 8.5.1.1150 —
                    только первое поколение: пять строк существующего общего
                    модуля или модуля общей формы, с неизменённым описанием и
                    изменённым текстом .0 в проверенной раскладке контейнера;
                    другие части форм и повторные поколения не поддерживаются.
                    Другие сборки не допускаются автоматически

                --session-terminate=<disable|prompt|force>
                    Завершение активных сеансов. disable (по умолчанию);
                    при монопольном применении с подключёнными сеансами
                    prompt и force возвращают код 1. При --dynamic=force
                    сеансы сохраняются при любом значении этого параметра

                --session-terminate-message=<message>
                    Принимается и не используется

            save
                Выгрузка конфигурации в файл .cf: строки конфигурации
                записываются в файл как есть, без XML. Без --db - основная
                конфигурация (загруженная командой import и еще не
                примененная, если она есть, иначе конфигурация базы данных),
                с --db - конфигурация базы данных (таблица Config).
                Существующий файл заменяется, когда новый записан и проверен

                --db
                    Выгрузить конфигурацию базы данных

                --extension=<name> | -e <name>
                    Сохранить допущенное активное локальное расширение в CFE.
                    Подготовленная или незавершённая стадия отклоняется;
                    существующий CFE не заменяется, база не меняется.

                <path>
                    путь к файлу конфигурации

            load
                Загрузка конфигурации из файла .cf: элементы файла
                записываются как есть в подготовку загрузки (ConfigSave) вместе
                со списком строк базы, которых в файле нет; применяет загрузку
                config apply (для первого применения PostgreSQL — ibcmd-rs).
                Файловая база (--db-path), PostgreSQL и SQL Server

                --force | -F
                    Принимается для совместимости

                --extension=<name>
                    Подготовить совместимый полный CFE существующего
                    локального расширения File, PostgreSQL или SQL Server
                    без активации и изменения схемы.

                <path>
                    путь к файлу конфигурации

            reset
                Сбросить обычную завершённую подготовку основной конфигурации
                (ConfigSave) в File, PostgreSQL или SQL Server. Не изменяет
                Config и схему; пустая стадия не записывается. Незавершённые
                операции, расширения и управляемые/удалённые режимы отклоняются.

            check
                Проверить корректность метаданных эффективной основной
                конфигурации File, PostgreSQL или SQL Server без записи
                и выгрузки. Проверяется целостность графа метаданных;
                проверка не компилирует BSL и не проверяет прикладную схему БД.

                --force | -F
                    Принимается для совместимости; не отключает проверки.

            repair [--commit|--rollback] [--fix-metadata]
                Восстановление измеренного прерванного первого применения File
                или PostgreSQL с явно указанной целевой платформой:
                удаляются только доказанные пустые таблицы NG, сохраняется стадия.
                В SQL Server пока только проверенный неизменяющийся settled-режим.
                Другие прерванные состояния и расширения отклоняются.

            generation-id
                Идентификатор эффективного поколения основной конфигурации
                File/PostgreSQL/MSSQL: 40 шестнадцатеричных символов.
                Полная подготовка ConfigSave имеет приоритет над Config.
                Операция только читает, не создаёт выгрузку.

            data-separation list
                Имена объявленных разделителей основной конфигурации.
                Только обычное активное состояние, без подготовленной стадии.
                Не читает значения разделителей или данные пользователей.

            extension list
                Список активного реестра расширений File, PostgreSQL и MSSQLServer.
                Не изменяет базу; подготовленный ConfigCAS не заменяет активный хеш.

            extension info --name=<name>
                Информация об одном расширении по точному имени из того же реестра.

            extension update --name=<name>
                Установить только явно заданные свойства существующего локального
                расширения: --active=yes|no, --safe-mode=yes|no,
                --unsafe-action-protection=yes|no, --security-profile-name=<name>,
                --used-in-distributed-infobase=yes|no. --scope=infobase сохраняет
                текущую область; смена области не поддержана. Не меняет CAS или
                схему, отклоняет неподтверждённую или подготовленную стадию.

            extension delete --name=<name>
                Удалить существующее обычное локальное расширение по точному имени
                в File, PostgreSQL или MSSQLServer без собственных таблиц БД.
                Удаляет только запись реестра и подготовленную стадию этого
                расширения, сохраняя остальные расширения, основную конфигурацию
                и активный CAS.

Параметры ibcmd-rs (у ibcmd их нет):

    --report=<file>
        Записать отчет о выполнении команды в файл JSON
        Для config import и config import files укажите путь вне
        каталога исходников. Отчёт не может заменить входной ZIP
        или CF. Команда config load --extension не принимает --report.

    --platform=<version>
        Выпуск или точная сборка платформы. Для 8.3.27 формат XML — 2.20,
        для 8.5.1 — 2.21, для 8.5.4 — 2.22. Сборки 8.5.1.1621 и 8.5.4.2145
        задают только формат своего выпуска. Для импорта XML и загрузки .cf
        в файловую базу на 8.5.4.2145 нужен штатный ibcmd.
        Без параметра версия берётся
        из настроек (запись базы в ibcmd-rs.toml, IBCMD_RS_PLATFORM),
        при импорте — из дерева. Также можно указать
        --source-version=<2.20|2.21|2.22>

    --sqlcmd=<path>
        Работать через sqlcmd и bcp, как версия 0.2. По умолчанию ibcmd-rs
        подключается к SQL Server сам

    --settings=<file>
        Файл настроек JSON (ключи vrunner и ibcmd-rs)

    --db-pwd-env=<name>
        Переменная окружения с паролем пользователя СУБД (по умолчанию IBCMD_DB_PSW)

    --base-free
        (import) Собрать каждую строку из дерева, не читая конфигурацию базы

    --exclusivity=<sql|assumed>
        (apply) Как убедиться, что с базой никто не работает. sql (по
        умолчанию): по сеансам, которые видит SQL Server (нужно право VIEW
        SERVER STATE). assumed: сеансы не проверяются; берите его, когда у
        логина СУБД нет этого права или соединение держит лишь пул рабочего
        процесса, а вы знаете, что пользователей в базе нет

    --recovery-backup=<file>
        (apply) Согласие на реструктуризацию, которую применение выполняет
        само: перед транзакцией снять BACKUP DATABASE ... WITH COPY_ONLY в
        этот файл (путь, куда может писать служба SQL Server; файл не должен
        существовать) и назвать его в отчете. Без этого параметра или
        --i-have-a-backup такая реструктуризация не выполняется: отказ, код
        возврата 1. Изменения, которые применение не выполняет само,
        по-прежнему отправляются на штатный config apply

    --i-have-a-backup
        (apply) Подтвердить, что резервная копия базы у вас есть; это
        записывается в отчете

    --verify | --no-verify
        (import) Перед записью в ConfigSave выгрузить моделью конфигурацию,
        какой она станет после загрузки, и сравнить каждый файл с деревом;
        при расхождении загрузка отменяется (код -1), ConfigSave остается как
        был. Проверяется любая загрузка (и в базу с конфигурацией, и --base-free,
        и в пустую базу), --verify это подтверждает; --no-verify пропускает
        проверку

Привязка RAS для import/apply --extension:

    --cluster-id=<uuid> --infobase-id=<uuid>
        Обязательные идентификаторы кластера и информационной базы
    --rac=<path> --ras-endpoint=<host:port>
        Клиент rac (по умолчанию rac) и RAS (по умолчанию localhost:1545).
        Проверяются точная сборка платформы и соответствие SQL-базы

Не поддерживаются в этой версии ibcmd-rs (планируются в следующих):

{unsupported}
        параметры export --file для CFE вне допущенной локальной области,
        EPF/ERF и несовместимых режимов;
        import --out для CFE, требующих контекста основной конфигурации,
        и несовместимых режимов;
        --extension у import files
        параметр apply --sqlcmd для основной конфигурации
        сохранение подготовленного или незавершённого расширения
        общие параметры --pid, --remote
        режимы {modes}

Коды возврата: 0 - успех, 2 - ошибка в командной строке, -1 - ошибка
выполнения (как у ibcmd), 1 - команда или параметр не поддерживаются в этой
версии ibcmd-rs.

Справочник по всем командам, настройкам и версиям платформы:
https://github.com/Untru/ibcmd-rs/blob/master/docs/COMMANDS.md
",
        summary = INFOBASE.summary,
    )
}

/// `ibcmd help`: the modes, which one is served.
pub fn overview(program: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let mut out = format!(
        "ibcmd-rs {version}: выгрузка и загрузка конфигурации информационной базы Microsoft SQL Server \
без платформы 1С:Предприятия, с командной строкой ibcmd

Использование:

\t{program} [mode] [command] [options] [arguments]

Поддерживаемые режимы:

{infobase:<23}{summary}: config export, config import, config import files, config apply, config save, config load, config reset, config check, config repair, config generation-id, config data-separation list, config extension list/info/update

Привязка RAS для import/apply --extension:

    --cluster-id=<uuid> --infobase-id=<uuid>
        Обязательные идентификаторы кластера и информационной базы
    --rac=<path> --ras-endpoint=<host:port>
        Клиент rac (по умолчанию rac) и RAS (по умолчанию localhost:1545).
        Проверяются точная сборка платформы и соответствие SQL-базы

Не поддерживаются в этой версии ibcmd-rs (планируются в следующих):

",
        infobase = "infobase",
        summary = INFOBASE.summary,
    );
    for (mode, summary) in OTHER_MODES {
        out.push_str(&format!("{mode:<23}{summary}\n"));
    }
    out.push_str(&format!(
        "\nСправка по режиму: {program} help infobase\n\
         Исследовательские команды ibcmd-rs (справка на английском): {program} --help\n"
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_names_every_refused_command_and_no_platform_path() {
        let help = infobase_help("ibcmd");
        for command in [
            "ibcmd infobase dump",
            "ibcmd infobase config support",
            "ibcmd infobase config extension create",
        ] {
            assert!(help.contains(command), "{command}");
        }
        // create is served: described with its options, not listed as refused
        assert!(!help.contains("ibcmd infobase create"));
        assert!(help.contains("extension info --name=<name>"));
        assert!(!help.contains("ibcmd infobase config extension list"));
        assert!(!help.contains("ibcmd infobase config import all-extensions"));
        assert!(!help.contains("ibcmd infobase config extension info"));
        assert!(!help.contains("ibcmd infobase config extension update"));
        assert!(!help.contains("ibcmd infobase config extension delete"));
        assert!(help.contains("extension update --name=<name>"));
        assert!(help.contains("extension delete --name=<name>"));
        for word in [
            "--locale=<name>",
            "--date-offset=<years>",
            "--create-database",
            "--import=<directory>",
            "--load=<file>",
        ] {
            assert!(help.contains(word), "{word}");
        }
        assert!(help.contains("info [--extension=<name>] [--out=<directory>]"));
        assert!(help.contains("status [--extension=<name>] --base=<ConfigDumpInfo.xml>"));
        assert!(help.contains("objects [--extension=<name>] [--archive] [--ignore-unresolved-refs] --out=<directory|file.zip>"));
        // import files is served (#363): described, not listed as refused
        assert!(!help.contains("ibcmd infobase config import files"));
        for word in [
            "--base-dir=<path>",
            "--archive=<file.zip>",
            "--partial",
            "--no-check",
            "<file> ...",
        ] {
            assert!(help.contains(word), "{word}");
        }
        // children of a refused command are covered by it
        assert!(!help.contains("config support disable"));
        // apply is served: described with its words, not listed as refused
        assert!(!help.contains("ibcmd infobase config apply"));
        // so are save and load (#353)
        assert!(!help.contains("ibcmd infobase config save"));
        assert!(!help.contains("ibcmd infobase config load"));
        assert!(!help.contains("ibcmd infobase config check"));
        assert!(help.contains("Проверить корректность метаданных эффективной основной"));
        assert!(help.contains("не компилирует BSL"));
        assert!(help.contains("Принимается для совместимости; не отключает проверки."));
        assert!(help.contains("путь к файлу конфигурации"));
        for word in [
            "--dynamic=<auto|disable|prompt|force>",
            "--session-terminate=<disable|prompt|force>",
            "--session-terminate-message=<message>",
            "требуется штатный config apply: <причины>",
            "--exclusivity=<sql|assumed>",
            "--recovery-backup=<file>",
            "--i-have-a-backup",
        ] {
            assert!(help.contains(word), "{word}");
        }
        assert!(help.contains("--db-server"));
        assert!(help.contains("--request-db-pwd"));
        // the release audit forbids the platform's executable names
        assert!(!help.to_ascii_lowercase().contains(".exe"));
        let overview = overview("ibcmd");
        assert!(overview.contains("binary-data-storage"));
        assert!(overview.contains("config check"));
        assert!(overview.contains("ibcmd help infobase"));
    }
}
