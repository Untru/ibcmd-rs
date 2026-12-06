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
        export, config import и config load)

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
        --dbms, --db-server и --db-name. Поддерживаются config export и
        config import; база должна быть закрыта для загрузки, перед записью
        сохраняется копия 1Cv8.1CD.ibcmd-rs.bak

Команды:

    create
        Создание информационной базы (File .1CD, MSSQLServer, PostgreSQL)

        --locale=<name> | -l <name>
            Имя локейла информационной базы (ru_RU по умолчанию, либо en_US;
            en_US_POSIX поддерживается для файловой базы)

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
            Профиль проекта EDT (edt-2025.2.3-xml-2.20 или edt-2025.2.3-xml-2.21)
            при --source-format=edt

        --load=<file>
            После создания загрузить конфигурацию из файла .cf в ConfigSave

    config
        Управление конфигурацией информационной базы

        --user=<name> | -u <name>
            Имя пользователя информационной базы. Используется для проверки
            привязки RAS при загрузке и применении SQL-расширения

        --password=<password> | -P <password>
            Пароль пользователя информационной базы для проверки RAS

        Дополнительные команды:
            check
                Проверка корректности метаданных основной конфигурации на
                File, PostgreSQL и MSSQLServer, без изменения базы и без платформы

                --force | -F
                    Не ослабляет проверку и не применяет подготовленные изменения

            extension list
                Список активного реестра расширений File, PostgreSQL и MSSQLServer.
                Не изменяет базу; подготовленный ConfigCAS не заменяет активный хеш.

            extension info --name=<name>
                Информация об одном расширении по точному имени из того же реестра.

            data-separation list
                Имена общих реквизитов-разделителей основной конфигурации
                (DataSeparation=Separate), File, PostgreSQL и MSSQLServer.
                Только метаданные; по одному имени в строке, без значений
                разделителей и пользовательских данных.

            extension update --name=<name>
                Атомарное изменение параметров активного локального расширения;
                подготовленные и неизвестные состояния отклоняются без записи.
                --active=<yes|no> --safe-mode=<yes|no>
                --security-profile-name=<name> --unsafe-action-protection=<yes|no>
                --used-in-distributed-infobase=<yes|no>
                --scope=infobase (смена на data-separation не поддерживается)

            repair
                Восстановление измеренных состояний основной конфигурации
                File, PostgreSQL и MSSQLServer без платформы; незавершенное первое создание поколения
                откатывается с сохранением подготовленной конфигурации.
                Не заменяет check и не применяет подготовленные изменения.

                --commit | --rollback | --fix-metadata
                    В измеренных состояниях результат одинаковый;
                    неизвестные состояния отклоняются без записи.

            export
                Экспорт конфигурации в XML

                --extension=<name> | -e <name>
                    Экспортировать расширение конфигурации с этим именем, а не
                    конфигурацию. Выгружается то состояние расширения, которое
                    выгружает ibcmd: подготовленное к применению, если оно есть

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
                    Принимается для совместимости

                --base=<path> | -b <path>
                    Файл ConfigDumpInfo.xml предыдущей выгрузки. Выгружаются
                    только объекты, версия (configVersion) которых отличается
                    от указанной в файле, и ConfigDumpInfo.xml всей
                    конфигурации; файлы остальных объектов не записываются.
                    При удалении или переименовании требуется полная выгрузка
                    (код -1). Без изменений ничего не записывается.

                --sync
                    Обновить существующий каталог по его ConfigDumpInfo.xml.
                    При удалении/переименовании требуется полная выгрузка
                    (код -1); при отсутствии изменений файлы не записываются.
                    Нельзя указывать вместе с --base (код 2).

                info [--out=<directory>]
                    ConfigDumpInfo без конвертации тел объектов. Без --out:
                    XML в stdout без BOM; --out: существующий каталог.

                status --base=<ConfigDumpInfo.xml> [--out=<file>] [--short]
                    Изменения версий: added/modified; при удалении или
                    переименовании modified: all. Без изменений stdout пуст.

                objects --out=<directory> [--recursive] <objects...>
                    Выбранные объекты по полному имени. Дочерние объекты
                    включаются только с --recursive. Без ConfigDumpInfo.xml.

                all-extensions [--threads=<n>] <path>
                    Единая атомарная выгрузка локальных активных расширений
                    в собственный каталог bundle (по каталогу на расширение).
                    Точный штатный архивный формат пока не подтвержден.

                <path>
                    путь к каталогу файлов конфигурации

            import
                Импорт конфигурации из XML или проекта EDT в сохраненную
                конфигурацию базы (таблица ConfigSave); применяет ее команда
                config apply. Если в базе нет конфигурации дерева (пустая база),
                каждая строка собирается из дерева, конфигурация базы не читается

                --source-format=<xml|edt>
                    Формат исходного дерева: xml (по умолчанию) или edt

                --source-profile=<profile>
                    Явный профиль проекта EDT (edt-2025.2.3-xml-2.20 или
                    edt-2025.2.3-xml-2.21); обязателен при --source-format=edt

                --extension=<name> | -e <name>
                    Загрузить XML установленного активного SQL-расширения
                    в ConfigCASSave на 8.3.27.2214 или 8.5.1.1150. Дерево
                    проверяется обратной выгрузкой; реструктуризация не
                    выполняется. Нужна привязка RAS, указанная ниже

                <path>
                    путь к каталогу с файлами конфигурации

                Дополнительные команды:
                    all-extensions <path>
                        Импорт полного каталога существующих локальных
                        расширений: отдельный собственный компилятор для
                        каждого дерева, одна подготовка ConfigCASSave.
                        Примененную конфигурацию и реестр не меняет.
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
                    Другие сборки не допускаются автоматически.
                    На File и PostgreSQL точных 8.3.27.2214 и 8.5.1.1529
                    отдельно поддержана публикация поколений существующей
                    справки справочника или документа (пять строк стадии,
                    включая проверенную историю). Это обновление хранилища
                    с собственной монопольной блокировкой; работа с
                    подключёнными сеансами не заявлена. При auto/disable
                    непустая допустимая Help-стадия сворачивает поколения,
                    пустая стадия ничего не меняет

                --session-terminate=<disable|prompt|force>
                    Завершение активных сеансов. disable (по умолчанию);
                    при монопольном применении с подключёнными сеансами
                    prompt и force возвращают код 1. При --dynamic=force
                    на измеренном онлайн-маршруте MSSQL сеансы сохраняются
                    при любом значении этого параметра; File/PostgreSQL
                    используют собственную монопольную блокировку

                --session-terminate-message=<message>
                    Принимается и не используется

                --rehearse (ibcmd-rs)
                    Только PostgreSQL, основная конфигурация и --dynamic=disable;
                    выполняет и проверяет транзакцию, подтверждает ROLLBACK.
                    Изменения не публикуются; это не предварительный dry-run.
                    Использует собственный артефакт восстановления в --data.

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
                    Сохранить завершённый активный локальный образ расширения
                    в новый .cfe, сохранив исходный CAS-манифест и все строки.
                    Проверены File и PostgreSQL на 8.3.27 и 8.5.1.
                    Наполненный MSSQL пока не принят. В завершённом состоянии
                    выбор с --db или без него одинаков. Существующий файл
                    не перезаписывается.

                <path>
                    путь к файлу конфигурации

            load
                Загрузка конфигурации из файла .cf: элементы файла
                записываются как есть в подготовку загрузки (ConfigSave) вместе
                со списком строк базы, которых в файле нет; подготовка
                применяется отдельной командой config apply. Файловая база (--db-path), PostgreSQL и
                SQL Server

                --extension=<name> | -e <name>
                    Загрузить проверенный совместимый .cfe существующего
                    локального расширения в ConfigCASSave без изменения
                    активной конфигурации. Измеренные профили 27/85, пустая
                    подготовка; структурные переходы отдельно.

                <path>
                    путь к файлу конфигурации

Параметры ibcmd-rs (у ibcmd их нет):

    --report=<file>
        Записать отчет о выполнении команды в файл JSON

    --platform=<version>
        Версия платформы базы: 8.3.27 или 8.5.1 (или сборка 8.3.27.2214,
        8.5.1.1150). Задает формат XML: 2.20 для 8.3, 2.21 для 8.5. Без него
        берется из настроек (запись базы в ibcmd-rs.toml, IBCMD_RS_PLATFORM),
        при импорте - из дерева. Прежний --source-version=<2.20|2.21> тоже
        принимается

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
        отклоняются явно; штатный ibcmd вместо них не запускается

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
        параметры export --file, --archive; --base и --sync с --extension
        параметр import --out; --extension у import files
        параметр apply --sqlcmd для основной конфигурации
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

{infobase:<23}{summary}: config export, config import, config import files, config apply, config save, config load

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
        assert!(help.contains("Сохранить завершённый активный локальный образ расширения"));
        assert!(!help.contains("параметр save --extension"));
        assert!(!help.contains("по-прежнему отправляются на штатный config apply"));
        for command in [
            "ibcmd infobase dump",
            "ibcmd infobase config support",
            "ibcmd infobase config extension create",
            "ibcmd infobase config extension delete",
        ] {
            assert!(help.contains(command), "{command}");
        }
        assert!(help.contains("--commit | --rollback | --fix-metadata"));
        assert!(!help.contains("ibcmd infobase config repair"));
        assert!(help.contains("extension list"));
        assert!(help.contains("extension info --name=<name>"));
        assert!(!help.contains("ibcmd infobase config extension list"));
        assert!(!help.contains("ibcmd infobase config extension info"));
        assert!(!help.contains("ibcmd infobase config extension update"));
        // create is served: described with its options, not listed as refused
        assert!(!help.contains("ibcmd infobase create"));
        for word in [
            "--locale=<name>",
            "--date-offset=<years>",
            "--create-database",
            "--import=<directory>",
            "--load=<file>",
        ] {
            assert!(help.contains(word), "{word}");
        }
        assert!(help.contains("info [--out=<directory>]"));
        assert!(help.contains("status --base=<ConfigDumpInfo.xml>"));
        assert!(help.contains("objects --out=<directory>"));
        assert!(help.contains("all-extensions <path>"));
        assert!(!help.contains("ibcmd infobase config import all-extensions"));
        // import files is served (#363): described, not listed as refused
        assert!(!help.contains("ibcmd infobase config import files"));
        for word in ["--base-dir=<path>", "--partial", "--no-check", "<file> ..."] {
            assert!(help.contains(word), "{word}");
        }
        // children of a refused command are covered by it
        assert!(!help.contains("config support disable"));
        // apply is served: described with its words, not listed as refused
        assert!(!help.contains("ibcmd infobase config apply"));
        // so are save and load (#353)
        assert!(!help.contains("ibcmd infobase config save"));
        assert!(!help.contains("ibcmd infobase config load"));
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
        assert!(overview.contains("ibcmd help infobase"));
    }
}
