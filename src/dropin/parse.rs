//! The platform ibcmd's `infobase` mode, parsed the way the platform's ibcmd
//! parses it (measured against 8.3.27.2214):
//!
//! - after the mode come command words (`config`, `export`, ...), options
//!   and arguments in any order;
//! - an option is `--name=value`, `--name value` or `-x value` (`-xvalue`
//!   is an error), names are case-sensitive;
//! - an option is known only from its own command on: the mode's options
//!   (`--dbms`, `--db-name`, ...) anywhere after the mode, `config`'s
//!   (`--user`, `--password`) after `config`, `export`'s after `export`.
//!
//! The whole native command tree is known, so every native command is
//! recognized: `config export`, `config import`, `config import files`,
//! `config apply` and `config save` are served, everything else is refused
//! by name (see `super`).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::cli::InfobaseConfigSourceVersion;
use crate::mssql_config_apply::BackupPolicy;
use crate::platform::PlatformSpec;

/// One option of the grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opt {
    // common to every mode
    Help,
    Version,
    Pid,
    Remote,
    // the infobase mode
    Config,
    System,
    Dbms,
    DbServer,
    DbName,
    DbUser,
    DbPwd,
    RequestDbPwd,
    DbPath,
    Data,
    Lock,
    Temp,
    UsersData,
    SessionData,
    SttData,
    LogData,
    FtextData,
    Ftext2Data,
    OpenidData,
    BinDataStrg,
    ClntNotifData,
    WebsocketData,
    // `infobase create`
    Locale,
    DateOffset,
    CreateDatabase,
    Restore,
    Load,
    Import,
    Apply,
    // `config`
    User,
    Password,
    // `config export`
    Base,
    File,
    Extension,
    ExtensionName,
    ExtensionActive,
    ExtensionSafeMode,
    ExtensionSecurityProfile,
    ExtensionUnsafeActionProtection,
    ExtensionDistributedUse,
    ExtensionScope,
    Sync,
    Force,
    Threads,
    Archive,
    IgnoreUnresolvedRefs,
    Short,
    Recursive,
    // `config import`
    Out,
    // `config import files`
    BaseDir,
    Partial,
    NoCheck,
    // `config save`
    Db,
    // `config apply`
    Dynamic,
    SessionTerminate,
    SessionTerminateMessage,
    Commit,
    Rollback,
    FixMetadata,
    // ibcmd-rs's own (no native spelling)
    Report,
    Platform,
    Sqlcmd,
    TrustServerCertificate,
    Settings,
    SourceVersion,
    SourceFormat,
    SourceProfile,
    ChartSeriesNames,
    DbPwdEnv,
    BaseFree,
    Exclusivity,
    RecoveryBackup,
    IHaveABackup,
    Verify,
    NoVerify,
    Rac,
    RasEndpoint,
    ClusterId,
    InfobaseId,
}

/// How an option is spelled and whether it takes a value.
#[derive(Debug, Clone, Copy)]
pub struct OptSpec {
    pub opt: Opt,
    /// Long names, the first is the one messages use.
    pub long: &'static [&'static str],
    pub short: Option<char>,
    pub value: bool,
}

const fn flag(opt: Opt, long: &'static [&'static str], short: Option<char>) -> OptSpec {
    OptSpec {
        opt,
        long,
        short,
        value: false,
    }
}

const fn valued(opt: Opt, long: &'static [&'static str], short: Option<char>) -> OptSpec {
    OptSpec {
        opt,
        long,
        short,
        value: true,
    }
}

/// `ibcmd --help`, `--version`, `--pid`, `--remote`: every mode has them.
pub const GLOBAL_OPTIONS: &[OptSpec] = &[
    flag(Opt::Help, &["help"], Some('h')),
    flag(Opt::Help, &[], Some('?')),
    flag(Opt::Version, &["version"], Some('v')),
    valued(Opt::Pid, &["pid"], Some('p')),
    valued(Opt::Remote, &["remote"], Some('r')),
];

/// The infobase mode's own parameters, plus ibcmd-rs's.
pub const MODE_OPTIONS: &[OptSpec] = &[
    valued(Opt::Config, &["config"], Some('c')),
    valued(Opt::System, &["system"], None),
    valued(Opt::Dbms, &["dbms"], None),
    valued(Opt::DbServer, &["database-server", "db-server"], None),
    valued(Opt::DbName, &["database-name", "db-name"], None),
    valued(Opt::DbUser, &["database-user", "db-user"], None),
    valued(Opt::DbPwd, &["database-password", "db-pwd"], None),
    flag(
        Opt::RequestDbPwd,
        &["request-database-password", "request-db-pwd"],
        Some('W'),
    ),
    valued(Opt::DbPath, &["database-path", "db-path"], None),
    valued(Opt::Data, &["data"], Some('d')),
    valued(Opt::Lock, &["lock"], None),
    valued(Opt::Temp, &["temp"], Some('t')),
    valued(Opt::UsersData, &["users-data"], None),
    valued(Opt::SessionData, &["session-data"], None),
    valued(Opt::SttData, &["stt-data"], None),
    valued(Opt::LogData, &["log-data"], None),
    valued(Opt::FtextData, &["ftext-data"], None),
    valued(Opt::Ftext2Data, &["ftext2-data"], None),
    valued(Opt::OpenidData, &["openid-data"], None),
    valued(Opt::BinDataStrg, &["bin-data-strg"], None),
    valued(Opt::ClntNotifData, &["clnt-notif-data"], None),
    valued(Opt::WebsocketData, &["websocket-data"], None),
    valued(Opt::Report, &["report"], None),
    valued(Opt::Sqlcmd, &["sqlcmd"], None),
    flag(
        Opt::TrustServerCertificate,
        &[
            "trust-server-certificate",
            "sqlcmd-trust-cert",
            "trust-cert",
        ],
        None,
    ),
    valued(Opt::Settings, &["settings"], None),
    valued(Opt::Platform, &["platform"], None),
    valued(Opt::SourceVersion, &["source-version"], None),
    valued(Opt::DbPwdEnv, &["db-pwd-env"], None),
    valued(Opt::Rac, &["rac"], None),
    valued(Opt::RasEndpoint, &["ras-endpoint"], None),
    valued(Opt::ClusterId, &["cluster-id"], None),
    valued(Opt::InfobaseId, &["infobase-id"], None),
];

const CREATE_OPTIONS: &[OptSpec] = &[
    valued(Opt::Locale, &["locale"], Some('l')),
    valued(Opt::DateOffset, &["date-offset"], None),
    flag(Opt::CreateDatabase, &["create-database"], None),
    valued(Opt::Restore, &["restore"], None),
    valued(Opt::Load, &["load"], None),
    valued(Opt::Import, &["import"], None),
    valued(Opt::SourceFormat, &["source-format"], None),
    valued(Opt::SourceProfile, &["source-profile"], None),
    flag(Opt::Apply, &["apply"], None),
    flag(Opt::Force, &["force"], Some('F')),
    flag(Opt::Verify, &["verify"], None),
    flag(Opt::NoVerify, &["no-verify"], None),
];

const CONFIG_OPTIONS: &[OptSpec] = &[
    valued(Opt::User, &["user"], Some('u')),
    valued(Opt::Password, &["password"], Some('P')),
];

const EXPORT_OPTIONS: &[OptSpec] = &[
    valued(Opt::ChartSeriesNames, &["chart-series-names"], None),
    valued(Opt::Base, &["base"], Some('b')),
    valued(Opt::File, &["file"], Some('f')),
    valued(Opt::Extension, &["extension"], Some('e')),
    flag(Opt::Sync, &["sync"], None),
    flag(Opt::Force, &["force"], None),
    valued(Opt::Threads, &["threads"], Some('T')),
    flag(Opt::Archive, &["archive"], Some('A')),
    flag(Opt::IgnoreUnresolvedRefs, &["ignore-unresolved-refs"], None),
];

const EXPORT_INFO_OPTIONS: &[OptSpec] = &[valued(Opt::Out, &["out"], Some('o'))];
const EXPORT_STATUS_OPTIONS: &[OptSpec] = &[
    valued(Opt::Out, &["out"], Some('o')),
    flag(Opt::Short, &["short"], Some('s')),
];
const EXPORT_OBJECTS_OPTIONS: &[OptSpec] = &[
    valued(Opt::Out, &["out"], Some('o')),
    flag(Opt::Recursive, &["recursive"], Some('r')),
];

const IMPORT_OPTIONS: &[OptSpec] = &[
    valued(Opt::Out, &["out"], Some('o')),
    valued(Opt::Extension, &["extension"], Some('e')),
    valued(Opt::Threads, &["threads"], Some('T')),
    valued(Opt::SourceFormat, &["source-format"], None),
    valued(Opt::SourceProfile, &["source-profile"], None),
    flag(Opt::BaseFree, &["base-free"], None),
    flag(Opt::Verify, &["verify"], None),
    flag(Opt::NoVerify, &["no-verify"], None),
];

/// `config import files (--base-dir=<dir> | --archive=<file.zip>) [--partial] [--no-check] <files>`
const IMPORT_FILES_OPTIONS: &[OptSpec] = &[
    valued(Opt::BaseDir, &["base-dir"], None),
    valued(Opt::Archive, &["archive"], None),
    flag(Opt::Partial, &["partial"], None),
    flag(Opt::NoCheck, &["no-check"], None),
];

const IMPORT_ALL_EXTENSIONS_OPTIONS: &[OptSpec] = &[flag(Opt::NoCheck, &["no-check"], None)];

/// `config save [--db] [--extension=<name>] <path>`: the native options (the
/// issue's syntax, Untru/ibcmd-rs#352); settled named extensions save as CFE.
const SAVE_OPTIONS: &[OptSpec] = &[
    flag(Opt::Db, &["db"], None),
    valued(Opt::Extension, &["extension"], Some('e')),
];

/// `config load [--force] [--extension=<name>] <path>`.
const LOAD_OPTIONS: &[OptSpec] = &[
    valued(Opt::Extension, &["extension"], Some('e')),
    flag(Opt::Force, &["force"], Some('F')),
];
const EXTENSION_ONLY_OPTIONS: &[OptSpec] = &[valued(Opt::Extension, &["extension"], Some('e'))];
const EXTENSION_INFO_OPTIONS: &[OptSpec] = &[valued(Opt::ExtensionName, &["name"], None)];
const EXTENSION_UPDATE_OPTIONS: &[OptSpec] = &[
    valued(Opt::ExtensionName, &["name"], None),
    valued(Opt::ExtensionActive, &["active"], None),
    valued(Opt::ExtensionSafeMode, &["safe-mode"], None),
    valued(
        Opt::ExtensionSecurityProfile,
        &["security-profile-name"],
        None,
    ),
    valued(
        Opt::ExtensionUnsafeActionProtection,
        &["unsafe-action-protection"],
        None,
    ),
    valued(
        Opt::ExtensionDistributedUse,
        &["used-in-distributed-infobase"],
        None,
    ),
    valued(Opt::ExtensionScope, &["scope"], None),
];

const REPAIR_OPTIONS: &[OptSpec] = &[
    valued(Opt::Extension, &["extension"], Some('e')),
    flag(Opt::Commit, &["commit"], None),
    flag(Opt::Rollback, &["rollback"], None),
    flag(Opt::FixMetadata, &["fix-metadata"], None),
];

// The platform accepts an extension selector for this command, but the
// current own check establishes only the main configuration graph.
const CHECK_OPTIONS: &[OptSpec] = &[
    valued(Opt::Extension, &["extension"], Some('e')),
    flag(Opt::Force, &["force"], Some('F')),
];

const APPLY_OPTIONS: &[OptSpec] = &[
    valued(Opt::Extension, &["extension"], Some('e')),
    flag(Opt::Force, &["force"], Some('F')),
    valued(Opt::Dynamic, &["dynamic"], None),
    valued(Opt::SessionTerminate, &["session-terminate"], None),
    valued(
        Opt::SessionTerminateMessage,
        &["session-terminate-message"],
        None,
    ),
    valued(Opt::Exclusivity, &["exclusivity"], None),
    valued(Opt::RecoveryBackup, &["recovery-backup"], None),
    flag(Opt::IHaveABackup, &["i-have-a-backup"], None),
];

/// What a command word leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// Needs one of its subcommands.
    Group,
    /// `infobase create`.
    Create,
    /// `infobase config export`.
    Export,
    ExportInfo,
    ExportStatus,
    ExportObjects,
    ExportAllExtensions,
    ImportAllExtensions,
    /// `infobase config import`.
    Import,
    /// `infobase config import files`.
    ImportFiles,
    /// `infobase config apply`.
    Apply,
    /// `infobase config save`.
    Save,
    /// `infobase config load`.
    Load,
    /// `infobase config reset`.
    Reset,
    /// `infobase config repair`.
    Repair,
    /// `infobase config generation-id`.
    GenerationId,
    /// `infobase config data-separation list` (declared metadata only).
    DataSeparationList,
    Check,
    ExtensionList,
    ExtensionInfo,
    ExtensionUpdate,
    ExtensionDelete,
    /// A native command ibcmd-rs does not implement yet.
    Unsupported,
}

/// One command of the tree.
#[derive(Debug)]
pub struct Node {
    pub name: &'static str,
    /// The platform's own one-line description.
    pub summary: &'static str,
    pub kind: NodeKind,
    pub options: &'static [OptSpec],
    pub children: &'static [Node],
}

const fn unsupported(name: &'static str, summary: &'static str) -> Node {
    Node {
        name,
        summary,
        kind: NodeKind::Unsupported,
        options: &[],
        children: &[],
    }
}

/// The infobase mode as the platform's `ibcmd help infobase` lists it.
pub static INFOBASE: Node = Node {
    name: "infobase",
    summary: "Режим управления информационной базой",
    kind: NodeKind::Group,
    options: MODE_OPTIONS,
    children: &[
        Node {
            name: "create",
            summary: "Создание информационной базы",
            kind: NodeKind::Create,
            options: CREATE_OPTIONS,
            children: &[],
        },
        unsupported("dump", "Выгрузка данных информационной базы"),
        unsupported("restore", "Загрузка данных информационной базы"),
        unsupported("clear", "Очистка информационной базы"),
        unsupported("replicate", "Репликация информационной базы"),
        Node {
            name: "config",
            summary: "Управление конфигурацией информационной базы",
            kind: NodeKind::Group,
            options: CONFIG_OPTIONS,
            children: &[
                Node {
                    name: "load",
                    summary: "Загрузка конфигурации",
                    kind: NodeKind::Load,
                    options: LOAD_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "save",
                    summary: "Выгрузка конфигурации",
                    kind: NodeKind::Save,
                    options: SAVE_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "check",
                    summary: "Проверка конфигурации",
                    kind: NodeKind::Check,
                    options: CHECK_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "apply",
                    summary: "Обновление конфигурации базы данных",
                    kind: NodeKind::Apply,
                    options: APPLY_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "reset",
                    summary: "Возврат к конфигурации базы данных",
                    kind: NodeKind::Reset,
                    options: EXTENSION_ONLY_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "repair",
                    summary: "Восстановление конфигурации после незавершенной операции",
                    kind: NodeKind::Repair,
                    options: REPAIR_OPTIONS,
                    children: &[],
                },
                Node {
                    name: "export",
                    summary: "Экспорт конфигурации в XML",
                    kind: NodeKind::Export,
                    options: EXPORT_OPTIONS,
                    children: &[
                        Node {
                            name: "info",
                            summary: "Вывести информацию о состоянии конфигурации (ConfigDumpInfo)",
                            kind: NodeKind::ExportInfo,
                            options: EXPORT_INFO_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "status",
                            summary: "Вывести информацию о изменениях конфигурации относительно переданного состояния (ConfigDumpInfo)",
                            kind: NodeKind::ExportStatus,
                            options: EXPORT_STATUS_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "objects",
                            summary: "Экспорт выбранных объектов конфигурации в XML",
                            kind: NodeKind::ExportObjects,
                            options: EXPORT_OBJECTS_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "all-extensions",
                            summary: "Экспорт всех расширений конфигурации в XML",
                            kind: NodeKind::ExportAllExtensions,
                            options: &[],
                            children: &[],
                        },
                    ],
                },
                Node {
                    name: "import",
                    summary: "Импорт конфигурации из XML",
                    kind: NodeKind::Import,
                    options: IMPORT_OPTIONS,
                    children: &[
                        Node {
                            name: "files",
                            summary: "Импорт выбранных файлов конфигурации из XML",
                            kind: NodeKind::ImportFiles,
                            options: IMPORT_FILES_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "all-extensions",
                            summary: "Импорт всех расширений конфигурации из XML",
                            kind: NodeKind::ImportAllExtensions,
                            options: IMPORT_ALL_EXTENSIONS_OPTIONS,
                            children: &[],
                        },
                    ],
                },
                Node {
                    name: "support",
                    summary: "Настройка поддержки конфигурации",
                    kind: NodeKind::Unsupported,
                    options: &[],
                    children: &[unsupported("disable", "Снять конфигурацию с поддержки")],
                },
                Node {
                    name: "data-separation",
                    summary: "Получение информации о разделителях информационной базы",
                    kind: NodeKind::Group,
                    options: &[],
                    children: &[Node {
                        name: "list",
                        summary: "Вывод списка имён разделителей информационной базы",
                        kind: NodeKind::DataSeparationList,
                        options: &[],
                        children: &[],
                    }],
                },
                Node {
                    name: "extension",
                    summary: "Управление расширениями конфигурации",
                    kind: NodeKind::Group,
                    options: &[],
                    children: &[
                        unsupported("create", "Создание расширения"),
                        Node {
                            name: "info",
                            summary: "Получить информацию о расширении",
                            kind: NodeKind::ExtensionInfo,
                            options: EXTENSION_INFO_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "list",
                            summary: "Получить список расширений",
                            kind: NodeKind::ExtensionList,
                            options: &[],
                            children: &[],
                        },
                        Node {
                            name: "update",
                            summary: "Установить указанные значения свойств расширения",
                            kind: NodeKind::ExtensionUpdate,
                            options: EXTENSION_UPDATE_OPTIONS,
                            children: &[],
                        },
                        Node {
                            name: "delete",
                            summary: "Удаление расширения",
                            kind: NodeKind::ExtensionDelete,
                            options: EXTENSION_INFO_OPTIONS,
                            children: &[],
                        },
                    ],
                },
                Node {
                    name: "generation-id",
                    summary: "Получить идентификатор поколения конфигурации",
                    kind: NodeKind::GenerationId,
                    options: EXTENSION_ONLY_OPTIONS,
                    children: &[],
                },
                unsupported("sign", "Цифровая подпись конфигурации/расширения"),
            ],
        },
    ],
};

/// The platform ibcmd's other modes (`ibcmd help`), none served yet.
pub const OTHER_MODES: &[(&str, &str)] = &[
    ("server", "Режим настройки автономного сервера"),
    ("eventlog", "Режим работы с журналом регистрации"),
    ("config", "Режим работы с конфигурациями и расширениями"),
    ("extension", "Режим работы с расширениями"),
    ("mobile-app", "Режим работы с мобильным приложением"),
    ("mobile-client", "Режим работы с мобильным клиентом"),
    (
        "session",
        "Режим администрирования сеансов информационных баз",
    ),
    ("lock", "Режим администрирования блокировок"),
    (
        "binary-data-storage",
        "Режим администрирования хранилищ двоичных данных",
    ),
];

/// A command line refused before anything runs; `super::refusal_exit_code`
/// gives its exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// An unknown option, a value where none is taken, an extra argument.
    Parse(String),
    /// An option without its value, a command without its path.
    MissingValue(String),
    /// A command word that needs one of its subcommands.
    Incomplete {
        path: Vec<&'static str>,
    },
    /// A native command ibcmd-rs does not implement yet.
    UnsupportedCommand(String),
    /// A native option of a served command that ibcmd-rs does not implement.
    UnsupportedOption {
        option: String,
        command: String,
    },
    /// `--pid`/`--remote`: a running standalone server.
    UnsupportedServer(String),
    /// A DBMS the platform knows and ibcmd-rs does not serve.
    UnsupportedDbms(String),
    /// A DBMS the platform does not know either.
    UnknownDbms(String),
    /// An import from a `.zip`.
    ImportArchive(PathBuf),
    /// A value of the wrong shape.
    InvalidValue {
        option: String,
        value: String,
    },
    /// An option of a fixed set of words given another one (or none), as the
    /// platform words it: `Некорректное значение параметра: dynamic`.
    BadValue(String),
    /// Two options that exclude each other.
    Conflict {
        first: String,
        second: String,
    },
    /// A line ibcmd-rs will not run, with the reason in its own words.
    Unsupported(String),
    NativeMalformed(String),
}

/// The connection and the other options every served command shares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Common {
    /// `--config`/`-c`: the platform ibcmd's configuration file.
    pub native_config: Option<PathBuf>,
    /// `--db-path`/`--database-path`: a file infobase, in place of a DBMS.
    pub db_path: Option<PathBuf>,
    pub dbms: Option<String>,
    pub db_server: Option<String>,
    pub db_name: Option<String>,
    pub db_user: Option<String>,
    pub db_pwd: Option<String>,
    /// `-W`: read the database password from STDIN.
    pub request_db_pwd: bool,
    pub data: Option<PathBuf>,
    pub temp: Option<PathBuf>,
    pub user: Option<String>,
    pub password: Option<String>,
    pub report: Option<PathBuf>,
    pub sqlcmd: Option<PathBuf>,
    pub trust_server_certificate: bool,
    pub settings: Option<PathBuf>,
    /// `--platform` (ibcmd-rs's own): the platform whose XML format is read
    /// or written, a release (`8.3.27`) or an exact build of the registry.
    pub platform: Option<PlatformSpec>,
    pub source_version: Option<InfobaseConfigSourceVersion>,
    pub db_pwd_env: Option<String>,
    pub extension: Option<String>,
    pub rac: Option<PathBuf>,
    pub ras_endpoint: Option<String>,
    pub cluster_id: Option<uuid::Uuid>,
    pub infobase_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRequest {
    pub chart_series_names: crate::mssql_dump::MoxelChartSeriesAutomaticName,
    pub common: Common,
    pub threads: Option<usize>,
    /// The extension to export (`--extension`, `-e`); the configuration
    /// itself without it.
    pub extension: Option<String>,
    /// `--base`, `-b`: the ConfigDumpInfo.xml of an earlier export; only
    /// what changed since is written.
    pub base: Option<PathBuf>,
    /// `--sync`: the directory is brought in line with the configuration.
    pub sync: bool,
    /// `--archive` / `-A`: write a ZIP archive instead of a directory.
    pub archive: bool,
    /// The directory or archive file as given.
    pub path: OsString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileExportRequest {
    pub common: Common,
    pub threads: Option<usize>,
    pub input: PathBuf,
    pub output: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutRequest {
    pub common: Common,
    pub source: PathBuf,
    pub output: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportAllExtensionsRequest {
    pub common: Common,
    pub threads: Option<usize>,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportAllExtensionsRequest {
    pub common: Common,
    pub path: PathBuf,
}

/// Native export queries share connection resolution and the export pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportQueryRequest {
    pub export: ExportRequest,
    pub kind: ExportQueryKind,
    pub out: Option<PathBuf>,
    pub short: bool,
    pub recursive: bool,
    pub objects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportQueryKind {
    Info,
    Status,
    Objects,
}

/// Source format for `infobase config import` / `infobase create --import`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSourceFormat {
    Xml,
    Edt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    pub common: Common,
    pub threads: Option<usize>,
    pub base_free: bool,
    /// `--verify`: check the staged state against the tree (the default).
    pub verify: bool,
    /// `--no-verify`: check nothing.
    pub no_verify: bool,
    /// `--source-format`: `xml` (default) or `edt`.
    pub source_format: ImportSourceFormat,
    /// `--source-profile`: explicit EDT profile when `--source-format=edt`.
    pub source_profile: Option<String>,
    /// The directory or ZIP archive as given.
    pub path: OsString,
}

/// `--dynamic`: whether the platform may update the running infobase
/// dynamically. The default is `auto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicMode {
    Auto,
    Disable,
    Prompt,
    Force,
}

impl DynamicMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Disable => "disable",
            Self::Prompt => "prompt",
            Self::Force => "force",
        }
    }
}

/// `--session-terminate`: what to do with the sessions that keep the
/// exclusive lock from being taken. The default is `disable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTerminate {
    Disable,
    Prompt,
    Force,
}

impl SessionTerminate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Prompt => "prompt",
            Self::Force => "force",
        }
    }
}

/// `--exclusivity` (ibcmd-rs's own): how the apply learns that nobody else
/// works with the infobase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusivityMode {
    /// Other sessions on the database as SQL Server sees them (the default).
    Sql,
    /// The caller guarantees it; nothing is looked at.
    Assumed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyRequest {
    pub common: Common,
    /// Internal only: ordinary config apply has no expected staging receipt.
    pub(crate) expected_stage: Option<ibcmd_config_apply::snapshot::StageIdentity>,
    /// `--force`/`-F`: confirm the warnings.
    pub force: bool,
    pub dynamic: DynamicMode,
    pub session_terminate: SessionTerminate,
    /// `--session-terminate-message`: the text a terminated session shows.
    pub session_terminate_message: Option<String>,
    pub exclusivity: ExclusivityMode,
    /// `--recovery-backup <file>` / `--i-have-a-backup` (ibcmd-rs's own): what
    /// the operator says about a way back before a restructuring. The
    /// platform has no such thing; it matters only for a stage the own apply
    /// restructures.
    pub backup: BackupPolicy,
}

/// `infobase config import files (--base-dir=<dir> | --archive=<file.zip>) [--partial] [--no-check]
/// <files>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFilesRequest {
    pub common: Common,
    pub threads: Option<usize>,
    /// `--base-dir`: the directory the files are relative to (empty when `--archive` is set).
    pub base_dir: PathBuf,
    /// `--archive`: ZIP archive holding XML files in place of `--base-dir`.
    pub archive: Option<PathBuf>,
    /// The files as given.
    pub files: Vec<String>,
    /// `--partial`: the directory holds part of the configuration's files.
    pub partial: bool,
    /// `--verify` (ibcmd-rs's own): check the staged files (the default).
    pub verify: bool,
    /// `--no-check` (or ibcmd-rs's `--no-verify`): check nothing before
    /// the write.
    pub no_check: bool,
}

/// `infobase config save [--db] <file>`.
/// `infobase config load <file.cf>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadRequest {
    pub common: Common,
    /// The `.cf` as given.
    pub path: OsString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    pub common: Common,
    /// `--db`: the database configuration (Config) instead of the main one.
    pub database_configuration: bool,
    /// The file as given.
    pub path: OsString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateRequest {
    pub common: Common,
    pub locale: Option<String>,
    pub date_offset: i32,
    pub create_database: bool,
    pub import_dir: Option<PathBuf>,
    pub source_format: ImportSourceFormat,
    pub source_profile: Option<String>,
    pub load_cf: Option<PathBuf>,
    pub apply: bool,
    pub force: bool,
    pub verify: bool,
    pub no_verify: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionScopeRequest {
    Infobase,
    DataSeparation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionUpdateRequest {
    pub common: Common,
    pub name: String,
    pub properties: crate::mssql_extensions::update::RegistryPropertyUpdate,
    pub scope: Option<ExtensionScopeRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    Help,
    Version,
    Create(CreateRequest),
    Export(ExportRequest),
    ExportFile(FileExportRequest),
    ExportAllExtensions(ExportAllExtensionsRequest),
    ImportAllExtensions(ImportAllExtensionsRequest),
    ExportQuery(ExportQueryRequest),
    Import(ImportRequest),
    ImportOut(ImportOutRequest),
    ImportFiles(ImportFilesRequest),
    Apply(ApplyRequest),
    Save(SaveRequest),
    Load(LoadRequest),
    Reset(Common),
    Repair(Common),
    GenerationId(Common),
    DataSeparationList(Common),
    Check(Common),
    ExtensionQuery(Common, Option<String>),
    ExtensionUpdate(ExtensionUpdateRequest),
    ExtensionDelete(Common, String),
}

/// The tokens of one command line, resolved against the tree.
struct Scan {
    /// The command path from the mode down (`["config", "export"]`).
    path: Vec<&'static Node>,
    /// Options in order: which one, how it was spelled, its value.
    options: Vec<(Opt, String, Option<String>)>,
    /// Arguments of the last command.
    arguments: Vec<OsString>,
    /// The first unknown option or option without its value.
    error: Option<Refusal>,
}

impl Scan {
    fn node(&self) -> &'static Node {
        self.path.last().copied().unwrap_or(&INFOBASE)
    }

    fn command(&self) -> String {
        std::iter::once("infobase")
            .chain(self.path.iter().map(|node| node.name))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn has(&self, opt: Opt) -> bool {
        self.options.iter().any(|(found, _, _)| *found == opt)
    }

    /// The last value given for an option.
    fn value(&self, opt: Opt) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(found, _, _)| *found == opt)
            .and_then(|(_, _, value)| value.as_deref())
    }

    fn spelled(&self, opt: Opt) -> Option<&str> {
        self.options
            .iter()
            .find(|(found, _, _)| *found == opt)
            .map(|(_, spelled, _)| spelled.as_str())
    }
}

/// The options in force at a command: its own, its ancestors', the mode's
/// and the global ones, innermost first.
fn lookup<'a>(
    path: &[&'static Node],
    matches: impl Fn(&OptSpec) -> bool + 'a,
) -> Option<&'static OptSpec> {
    path.iter()
        .rev()
        .flat_map(|node| node.options.iter())
        .chain(INFOBASE.options.iter())
        .chain(GLOBAL_OPTIONS.iter())
        .find(|spec| matches(spec))
}

fn scan(args: &[OsString]) -> Scan {
    let mut scan = Scan {
        path: Vec::new(),
        options: Vec::new(),
        arguments: Vec::new(),
        error: None,
    };
    let mut index = 0;
    while index < args.len() {
        let raw = &args[index];
        index += 1;
        let text = raw.to_string_lossy();
        if text.len() > 1 && text.starts_with('-') {
            let (spec, spelled, attached) = if let Some(long) = text.strip_prefix("--") {
                let (name, attached) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value.to_string())),
                    None => (long, None),
                };
                let spec = (!name.is_empty())
                    .then(|| lookup(&scan.path, |spec| spec.long.contains(&name)))
                    .flatten();
                (spec, format!("--{name}"), attached)
            } else {
                let mut chars = text.chars().skip(1);
                let short = chars.next();
                let spec = match (short, chars.next()) {
                    (Some(short), None) => lookup(&scan.path, |spec| spec.short == Some(short)),
                    _ => None,
                };
                (spec, text.to_string(), None)
            };
            let Some(spec) = spec else {
                scan.error.get_or_insert(Refusal::Parse(text.to_string()));
                continue;
            };
            let value = if spec.value {
                match attached {
                    Some(value) => Some(value),
                    None if index < args.len() => {
                        index += 1;
                        Some(args[index - 1].to_string_lossy().into_owned())
                    }
                    None => {
                        let name = spec
                            .long
                            .first()
                            .map(|name| name.to_string())
                            .unwrap_or_else(|| spelled.clone());
                        scan.error.get_or_insert(Refusal::MissingValue(name));
                        continue;
                    }
                }
            } else {
                if attached.is_some() {
                    // measured on 8.3.27.2214 (`export --force=yes`, `apply --force=yes`):
                    // the option's name without the dashes
                    let name = spec
                        .long
                        .first()
                        .map_or_else(|| text.to_string(), |name| name.to_string());
                    scan.error.get_or_insert(Refusal::Parse(name));
                    continue;
                }
                None
            };
            scan.options.push((spec.opt, spelled, value));
            continue;
        }
        // A command word descends while no argument has been given at this
        // level; anything else is an argument of the command reached.
        let node = scan.node();
        if scan.arguments.is_empty()
            && let Some(child) = node
                .children
                .iter()
                .find(|child| OsStr::new(child.name) == raw)
        {
            scan.path.push(child);
            continue;
        }
        scan.arguments.push(raw.clone());
    }
    scan
}

fn parse_file_export(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = &scan.error {
        return Err(error.clone());
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    // A standalone archive is the input. A local File context in the
    // historically measured spelling is harmless, but DB selectors and
    // authentication options do not describe this route.
    if [Opt::Dbms, Opt::DbServer, Opt::DbName]
        .iter()
        .any(|opt| scan.has(*opt))
    {
        return Err(Refusal::UnsupportedOption {
            option: scan.spelled(Opt::File).unwrap_or("--file").into(),
            command: scan.command(),
        });
    }
    for (opt, spelled, _) in &scan.options {
        if !matches!(
            opt,
            Opt::File
                | Opt::DbPath
                | Opt::Data
                | Opt::Platform
                | Opt::SourceVersion
                | Opt::Threads
                | Opt::Report
                | Opt::Force
        ) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.clone(),
                command: scan.command(),
            });
        }
    }
    let common = common(scan)?;
    let input = scan
        .value(Opt::File)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| Refusal::MissingValue("file".into()))?;
    let output = match scan.arguments.as_slice() {
        [] => {
            return Err(Refusal::MissingValue(
                "путь к каталогу файлов конфигурации".into(),
            ));
        }
        [path] => PathBuf::from(path),
        [_, extra, ..] => return Err(Refusal::Parse(extra.to_string_lossy().into_owned())),
    };
    let threads = scan
        .value(Opt::Threads)
        .map(|value| {
            value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|threads| *threads > 0)
                .ok_or_else(|| Refusal::InvalidValue {
                    option: "--threads".into(),
                    value: value.into(),
                })
        })
        .transpose()?;
    Ok(Invocation::ExportFile(FileExportRequest {
        common,
        threads,
        input: PathBuf::from(input),
        output,
    }))
}

fn parse_import_out(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = &scan.error {
        return Err(error.clone());
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_owned()));
        }
    }
    if [Opt::Dbms, Opt::DbServer, Opt::DbName, Opt::Extension]
        .iter()
        .any(|opt| scan.has(*opt))
    {
        return Err(Refusal::UnsupportedOption {
            option: scan.spelled(Opt::Out).unwrap_or("--out").into(),
            command: scan.command(),
        });
    }
    for (opt, spelled, _) in &scan.options {
        if !matches!(
            opt,
            Opt::Out
                | Opt::DbPath
                | Opt::Data
                | Opt::Temp
                | Opt::Platform
                | Opt::SourceVersion
                | Opt::Report
                | Opt::Verify
                | Opt::BaseFree
                | Opt::SourceFormat
        ) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.clone(),
                command: scan.command(),
            });
        }
    }
    let (format, _) = parse_import_source_format(scan)?;
    if format != ImportSourceFormat::Xml {
        return Err(Refusal::UnsupportedOption {
            option: "--source-format=edt".into(),
            command: scan.command(),
        });
    }
    let common = common(scan)?;
    let output = scan
        .value(Opt::Out)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| Refusal::MissingValue("out".into()))?;
    let source = match scan.arguments.as_slice() {
        [] => {
            return Err(Refusal::MissingValue(
                "путь к каталогу файлов конфигурации".into(),
            ));
        }
        [path] => PathBuf::from(path),
        [_, extra, ..] => return Err(Refusal::Parse(extra.to_string_lossy().into_owned())),
    };
    Ok(Invocation::ImportOut(ImportOutRequest {
        common,
        source,
        output: PathBuf::from(output),
    }))
}

fn parse_export_query(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_owned()));
        }
    }
    let kind = match scan.node().kind {
        NodeKind::ExportInfo => ExportQueryKind::Info,
        NodeKind::ExportStatus => ExportQueryKind::Status,
        _ => ExportQueryKind::Objects,
    };
    let unsupported_query_opts: &[Opt] = match kind {
        ExportQueryKind::Objects => &[Opt::File, Opt::Sync, Opt::Force, Opt::ChartSeriesNames],
        _ => &[
            Opt::File,
            Opt::Archive,
            Opt::Sync,
            Opt::Force,
            Opt::IgnoreUnresolvedRefs,
            Opt::ChartSeriesNames,
        ],
    };
    for opt in unsupported_query_opts {
        if let Some(spelled) = scan.spelled(*opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.into(),
                command: scan.command(),
            });
        }
    }
    let out = match scan.value(Opt::Out) {
        Some("") => return Err(Refusal::MissingValue("out".into())),
        value => value.map(PathBuf::from),
    };
    if kind == ExportQueryKind::Status && !scan.has(Opt::Base) {
        return Err(Refusal::NativeMalformed(
            "Не указан путь к файлу ConfigDumpInfo.xml".into(),
        ));
    }
    if kind == ExportQueryKind::Objects && out.is_none() {
        return Err(Refusal::MissingValue("out".into()));
    }
    if kind == ExportQueryKind::Objects && scan.arguments.is_empty() {
        return Err(Refusal::NativeMalformed(
            "Не указано ни одного объекта метаданных.".into(),
        ));
    }
    if kind != ExportQueryKind::Objects && !scan.arguments.is_empty() {
        return Err(Refusal::Parse(
            scan.arguments[0].to_string_lossy().into_owned(),
        ));
    }
    if kind != ExportQueryKind::Status && scan.has(Opt::Base) {
        return Err(Refusal::UnsupportedOption {
            option: "--base".into(),
            command: scan.command(),
        });
    }
    let extension = match scan.value(Opt::Extension) {
        None => None,
        Some(value) if value.trim().is_empty() => {
            return Err(Refusal::InvalidValue {
                option: "--extension".to_string(),
                value: value.to_string(),
            });
        }
        Some(value) => Some(value.to_owned()),
    };
    let threads = scan
        .value(Opt::Threads)
        .map(|v| {
            v.parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| Refusal::InvalidValue {
                    option: "--threads".into(),
                    value: v.into(),
                })
        })
        .transpose()?;
    Ok(Invocation::ExportQuery(ExportQueryRequest {
        export: ExportRequest {
            chart_series_names: crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored,
            common: common(scan)?,
            threads,
            extension,
            base: scan.value(Opt::Base).map(PathBuf::from),
            sync: false,
            archive: scan.has(Opt::Archive),
            path: out.clone().unwrap_or_default().into_os_string(),
        },
        kind,
        out,
        short: scan.has(Opt::Short),
        recursive: scan.has(Opt::Recursive),
        objects: scan
            .arguments
            .iter()
            .map(|v| v.to_string_lossy().into_owned())
            .collect(),
    }))
}

/// The research route accepts only a local, explicitly named apply target.
#[cfg(feature = "platform-oracle")]
pub(super) fn is_pid_apply(args: &[OsString]) -> bool {
    let scan = scan(args);
    scan.node().kind == NodeKind::Apply
        && scan.error.is_none()
        && !scan.has(Opt::Help)
        && !scan.has(Opt::Version)
        && !scan.has(Opt::Remote)
        && scan
            .value(Opt::Pid)
            .is_some_and(|value| value.parse::<u32>().is_ok_and(|pid| pid != 0))
}

/// Parses the arguments that follow `infobase`.
pub fn parse_infobase(args: &[OsString]) -> Result<Invocation, Refusal> {
    let scan = scan(args);
    if scan.has(Opt::Help) {
        return Ok(Invocation::Help);
    }
    if scan.has(Opt::Version) {
        return Ok(Invocation::Version);
    }
    let node = scan.node();
    match node.kind {
        NodeKind::Unsupported => return Err(Refusal::UnsupportedCommand(scan.command())),
        NodeKind::Group => {
            if let Some(error) = scan.error {
                return Err(error);
            }
            return Err(Refusal::Incomplete {
                path: scan.path.iter().map(|node| node.name).collect(),
            });
        }
        NodeKind::Create
        | NodeKind::Export
        | NodeKind::ExportInfo
        | NodeKind::ExportStatus
        | NodeKind::ExportObjects
        | NodeKind::ExportAllExtensions
        | NodeKind::ImportAllExtensions
        | NodeKind::Import
        | NodeKind::ImportFiles
        | NodeKind::Apply
        | NodeKind::Save
        | NodeKind::Load
        | NodeKind::Reset
        | NodeKind::Repair
        | NodeKind::GenerationId
        | NodeKind::DataSeparationList
        | NodeKind::Check
        | NodeKind::ExtensionList
        | NodeKind::ExtensionInfo
        | NodeKind::ExtensionUpdate
        | NodeKind::ExtensionDelete => {}
    }
    if node.kind == NodeKind::Create {
        return parse_create(&scan);
    }
    if matches!(
        node.kind,
        NodeKind::ExportInfo | NodeKind::ExportStatus | NodeKind::ExportObjects
    ) {
        return parse_export_query(&scan);
    }
    if node.kind == NodeKind::ExportAllExtensions {
        return parse_all_extension_export(&scan);
    }
    if node.kind == NodeKind::ImportAllExtensions {
        return parse_all_extension_import(&scan);
    }
    if node.kind == NodeKind::Apply {
        return parse_apply(&scan);
    }
    if node.kind == NodeKind::ImportFiles {
        return parse_import_files(&scan);
    }
    if node.kind == NodeKind::Save {
        return parse_save(&scan);
    }
    if node.kind == NodeKind::Load {
        return parse_load(&scan);
    }
    if node.kind == NodeKind::Reset {
        return parse_reset(&scan);
    }
    if node.kind == NodeKind::Repair {
        let common = local_main_read(&scan)?;
        if scan.has(Opt::Commit) && scan.has(Opt::Rollback) {
            return Err(Refusal::Conflict {
                first: "commit".into(),
                second: "rollback".into(),
            });
        }
        // All six valid flag combinations have the same measured outcome
        // within the admitted repair states. Later states refuse, not guess.
        return Ok(Invocation::Repair(common));
    }
    if node.kind == NodeKind::GenerationId {
        return local_main_read(&scan).map(Invocation::GenerationId);
    }
    if node.kind == NodeKind::DataSeparationList {
        return local_main_read(&scan).map(Invocation::DataSeparationList);
    }
    if node.kind == NodeKind::Check {
        return local_main_read(&scan).map(Invocation::Check);
    }
    if matches!(node.kind, NodeKind::ExtensionList | NodeKind::ExtensionInfo) {
        let common = local_main_read(&scan)?;
        let name = if node.kind == NodeKind::ExtensionInfo {
            Some(
                scan.value(Opt::ExtensionName)
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| Refusal::MissingValue("name".into()))?
                    .to_owned(),
            )
        } else {
            None
        };
        return Ok(Invocation::ExtensionQuery(common, name));
    }
    if node.kind == NodeKind::ExtensionUpdate {
        return parse_extension_update(&scan);
    }
    if node.kind == NodeKind::ExtensionDelete {
        let common = local_main_read(&scan)?;
        let name = scan
            .value(Opt::ExtensionName)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Refusal::MissingValue("name".into()))?
            .to_owned();
        return Ok(Invocation::ExtensionDelete(common, name));
    }
    if node.kind == NodeKind::Export && scan.has(Opt::File) {
        return parse_file_export(&scan);
    }
    if node.kind == NodeKind::Import && scan.has(Opt::Out) {
        return parse_import_out(&scan);
    }
    let postgres_cli = scan
        .value(Opt::Dbms)
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("PostgreSQL"))
        && !scan.has(Opt::DbPath);
    // With no positional path the platform counts a trailing connection
    // option as supplied, then diagnoses the first absent required field.
    let trailing = match &scan.error {
        Some(Refusal::MissingValue(name))
            if postgres_cli
                && scan.arguments.is_empty()
                && matches!(
                    name.as_str(),
                    "database-server" | "database-name" | "database-user" | "database-password"
                ) =>
        {
            Some(name.as_str())
        }
        Some(error) => return Err(error.clone()),
        None => None,
    };
    // A YAML config or vrunner settings can also select the DBMS. Leave
    // unreadable settings to normal connection error reporting.
    if !scan.has(Opt::DbPath)
        && (postgres_cli || scan.has(Opt::Config) || scan.has(Opt::Settings))
        && !(scan.has(Opt::DbServer) && scan.has(Opt::DbName))
        && let Ok(Some(name)) = crate::infobase::missing_postgres_parameter(
            scan.value(Opt::Dbms).map(str::trim),
            scan.has(Opt::DbServer) || trailing == Some("database-server"),
            scan.has(Opt::DbName) || trailing == Some("database-name"),
            scan.value(Opt::Settings).map(Path::new),
            scan.value(Opt::Config).map(Path::new),
        )
    {
        return Err(Refusal::MissingValue(name.into()));
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    let unsupported_options: &[Opt] = match node.kind {
        NodeKind::Export => &[Opt::File],
        _ => &[Opt::Out],
    };
    for opt in unsupported_options {
        if let Some(spelled) = scan.spelled(*opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command: scan.command(),
            });
        }
    }
    if node.kind == NodeKind::Export && scan.has(Opt::Base) && scan.has(Opt::Sync) {
        return Err(Refusal::NativeMalformed(
            "Опции base и sync не могут быть использованы одновременно.".into(),
        ));
    }
    if node.kind == NodeKind::Export && scan.has(Opt::Archive) && scan.has(Opt::Sync) {
        return Err(Refusal::Conflict {
            first: "--archive".to_string(),
            second: "--sync".to_string(),
        });
    }
    let chart_series_names = match scan.value(Opt::ChartSeriesNames) {
        None => crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored,
        Some(value) => {
            <crate::mssql_dump::MoxelChartSeriesAutomaticName as clap::ValueEnum>::from_str(
                value, false,
            )
            .map_err(|_| Refusal::InvalidValue {
                option: "--chart-series-names".into(),
                value: value.into(),
            })?
        }
    };
    if chart_series_names != crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored
        && (scan.has(Opt::Base) || scan.has(Opt::Sync) || scan.has(Opt::Extension))
    {
        return Err(Refusal::NativeMalformed(
            "--chart-series-names=russian|english requires a full configuration export without --base, --sync or --extension".into(),
        ));
    }
    let common = common(&scan)?;
    let path = match scan.arguments.as_slice() {
        [] => {
            return Err(Refusal::MissingValue(
                match node.kind {
                    NodeKind::Export => "путь к каталогу файлов конфигурации",
                    _ => "путь к каталогу или архиву с файлами конфигурации",
                }
                .to_string(),
            ));
        }
        [path] => path.clone(),
        [_, extra, ..] => return Err(Refusal::Parse(extra.to_string_lossy().into_owned())),
    };
    Ok(match node.kind {
        NodeKind::Export => Invocation::Export(ExportRequest {
            chart_series_names,
            common,
            extension: match scan.value(Opt::Extension) {
                None => None,
                Some(value) if value.trim().is_empty() => {
                    return Err(Refusal::InvalidValue {
                        option: "--extension".to_string(),
                        value: value.to_string(),
                    });
                }
                Some(value) => Some(value.to_string()),
            },
            base: match scan.value(Opt::Base) {
                None => None,
                Some(value) if value.trim().is_empty() => {
                    return Err(Refusal::InvalidValue {
                        option: "--base".to_string(),
                        value: value.to_string(),
                    });
                }
                Some(value) => Some(PathBuf::from(value)),
            },
            sync: scan.has(Opt::Sync),
            archive: scan.has(Opt::Archive),
            threads: match scan.value(Opt::Threads) {
                None => None,
                Some(value) => Some(
                    value
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|threads| *threads > 0)
                        .ok_or_else(|| Refusal::InvalidValue {
                            option: "--threads".to_string(),
                            value: value.to_string(),
                        })?,
                ),
            },
            path,
        }),
        _ => {
            if scan.has(Opt::Verify) && scan.has(Opt::NoVerify) {
                return Err(Refusal::Conflict {
                    first: "--verify".to_string(),
                    second: "--no-verify".to_string(),
                });
            }
            let threads = match scan.value(Opt::Threads) {
                None => None,
                Some(value) => Some(
                    value
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|threads| *threads > 0)
                        .ok_or_else(|| Refusal::InvalidValue {
                            option: "--threads".to_string(),
                            value: value.to_string(),
                        })?,
                ),
            };
            let (source_format, source_profile) = parse_import_source_format(&scan)?;
            if source_format == ImportSourceFormat::Edt && Path::new(&path).is_file() {
                return Err(Refusal::Unsupported(
                    "Импорт проекта EDT из архива не поддерживается, укажите каталог проекта EDT"
                        .to_string(),
                ));
            }
            if source_format == ImportSourceFormat::Edt && common.extension.is_some() {
                return Err(Refusal::Unsupported(
                    "Импорт расширения из проекта EDT (--source-format=edt --extension) пока не поддерживается"
                        .to_string(),
                ));
            }
            Invocation::Import(ImportRequest {
                common,
                threads,
                base_free: scan.has(Opt::BaseFree),
                verify: scan.has(Opt::Verify),
                no_verify: scan.has(Opt::NoVerify),
                source_format,
                source_profile,
                path,
            })
        }
    })
}

fn parse_import_source_format(
    scan: &Scan,
) -> Result<(ImportSourceFormat, Option<String>), Refusal> {
    let source_format = match scan.value(Opt::SourceFormat) {
        None => ImportSourceFormat::Xml,
        Some(value) if value.eq_ignore_ascii_case("xml") => ImportSourceFormat::Xml,
        Some(value) if value.eq_ignore_ascii_case("edt") => ImportSourceFormat::Edt,
        Some(other) => {
            return Err(Refusal::InvalidValue {
                option: "--source-format".to_string(),
                value: other.to_string(),
            });
        }
    };
    let source_profile = match scan.value(Opt::SourceProfile) {
        None => None,
        Some(value) if value.trim().is_empty() => {
            return Err(Refusal::InvalidValue {
                option: "--source-profile".to_string(),
                value: value.to_string(),
            });
        }
        Some(value) => Some(value.trim().to_string()),
    };
    match (source_format, &source_profile) {
        (ImportSourceFormat::Edt, None) => Err(Refusal::MissingValue("source-profile".to_string())),
        (ImportSourceFormat::Xml, Some(_)) => Err(Refusal::NativeMalformed(
            "Параметр --source-profile указывается только вместе с --source-format=edt".to_string(),
        )),
        _ => Ok((source_format, source_profile)),
    }
}

/// `infobase config apply`, parsed as the platform's (8.3.27.2214) is: a
/// stray argument is ignored, a value outside the option's words is
/// `Некорректное значение параметра: <name>` (exit 2) whether it is wrong or
/// missing, and the words are case-sensitive.
fn parse_apply(scan: &Scan) -> Result<Invocation, Refusal> {
    let command = scan.command();
    if let Some(error) = scan.error.clone() {
        return Err(match error {
            Refusal::MissingValue(name) if name == "dynamic" || name == "session-terminate" => {
                Refusal::BadValue(name)
            }
            other => other,
        });
    }
    let dynamic = match scan.value(Opt::Dynamic) {
        None => DynamicMode::Auto,
        Some("auto") => DynamicMode::Auto,
        Some("disable") => DynamicMode::Disable,
        Some("prompt") => DynamicMode::Prompt,
        Some("force") => DynamicMode::Force,
        Some(_) => return Err(Refusal::BadValue("dynamic".to_string())),
    };
    let session_terminate = match scan.value(Opt::SessionTerminate) {
        None => SessionTerminate::Disable,
        Some("disable") => SessionTerminate::Disable,
        Some("prompt") => SessionTerminate::Prompt,
        Some("force") => SessionTerminate::Force,
        Some(_) => return Err(Refusal::BadValue("session-terminate".to_string())),
    };
    let exclusivity = match scan.value(Opt::Exclusivity) {
        None | Some("sql") => ExclusivityMode::Sql,
        Some("assumed") => ExclusivityMode::Assumed,
        Some(other) => {
            return Err(Refusal::InvalidValue {
                option: "--exclusivity".to_string(),
                value: other.to_string(),
            });
        }
    };
    // A file names the way back; the word alone only says there is one.
    let backup = match (scan.value(Opt::RecoveryBackup), scan.has(Opt::IHaveABackup)) {
        (Some(""), _) => {
            return Err(Refusal::InvalidValue {
                option: "--recovery-backup".to_string(),
                value: String::new(),
            });
        }
        (Some(file), _) => BackupPolicy::File(PathBuf::from(file)),
        (None, true) => BackupPolicy::Acknowledged,
        (None, false) => BackupPolicy::None,
    };
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    if scan.has(Opt::Sqlcmd) && !scan.has(Opt::Extension) {
        return Err(Refusal::Unsupported(format!(
            "Параметр `--sqlcmd` команды `{command}` не поддерживается: применение основной конфигурации работает только через встроенный клиент SQL Server"
        )));
    }
    let common = common(scan)?;
    // `--dynamic=force` is served (docs/apply/dropin-dynamic.md): the request carries it and the
    // apply decides, from the platform and the stage, whether it can be carried out.
    Ok(Invocation::Apply(ApplyRequest {
        common,
        expected_stage: None,
        force: scan.has(Opt::Force),
        dynamic,
        session_terminate,
        session_terminate_message: scan.value(Opt::SessionTerminateMessage).map(str::to_string),
        exclusivity,
        backup,
    }))
}

/// `infobase config import files`: `--base-dir`, the files, `--partial`,
/// `--no-check`, and the connection. The words of a missing `--base-dir` or
/// file list are this program's (the platform's are not measured).
fn parse_import_files(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    let command = scan.command();
    for opt in [
        Opt::Out,
        Opt::Extension,
        Opt::SourceFormat,
        Opt::SourceProfile,
    ] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command,
            });
        }
    }
    if scan.has(Opt::BaseFree) {
        return Err(Refusal::Unsupported(format!(
            "Параметр `--base-free` не применяется к команде `{command}`: частичная загрузка \
             изменяет строки конфигурации базы, а не собирает ее с нуля"
        )));
    }
    if scan.has(Opt::Verify) {
        for opt in [Opt::NoCheck, Opt::NoVerify] {
            if let Some(spelled) = scan.spelled(opt) {
                return Err(Refusal::Conflict {
                    first: "--verify".to_string(),
                    second: spelled.to_string(),
                });
            }
        }
    }
    let common = common(scan)?;
    let threads = match scan.value(Opt::Threads) {
        None => None,
        Some(value) => Some(
            value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|threads| *threads > 0)
                .ok_or_else(|| Refusal::InvalidValue {
                    option: "--threads".to_string(),
                    value: value.to_string(),
                })?,
        ),
    };
    if scan.has(Opt::BaseDir) && scan.has(Opt::Archive) {
        return Err(Refusal::Conflict {
            first: "--base-dir".to_string(),
            second: "--archive".to_string(),
        });
    }
    let (base_dir, archive) = match (scan.value(Opt::BaseDir), scan.value(Opt::Archive)) {
        (None, None) => return Err(Refusal::MissingValue("base-dir".to_string())),
        (Some(value), None) if value.trim().is_empty() => {
            return Err(Refusal::InvalidValue {
                option: "--base-dir".to_string(),
                value: value.to_string(),
            });
        }
        (Some(value), None) => (PathBuf::from(value), None),
        (None, Some(value)) if value.trim().is_empty() => {
            return Err(Refusal::InvalidValue {
                option: "--archive".to_string(),
                value: value.to_string(),
            });
        }
        (None, Some(value)) => (PathBuf::new(), Some(PathBuf::from(value))),
        (Some(_), Some(_)) => unreachable!("checked above"),
    };
    if scan.arguments.is_empty() {
        return Err(Refusal::MissingValue(
            "файлы конфигурации для загрузки".to_string(),
        ));
    }
    Ok(Invocation::ImportFiles(ImportFilesRequest {
        common,
        threads,
        base_dir,
        archive,
        files: scan
            .arguments
            .iter()
            .map(|file| file.to_string_lossy().into_owned())
            .collect(),
        partial: scan.has(Opt::Partial),
        verify: scan.has(Opt::Verify),
        no_check: scan.has(Opt::NoCheck) || scan.has(Opt::NoVerify),
    }))
}

/// The main local configuration only. Refuse any selector whose semantics
/// would switch the target to an unimplemented remote or managed route.
fn local_main_read(scan: &Scan) -> Result<Common, Refusal> {
    local_read(scan, false, false)
}

fn parse_extension_update(scan: &Scan) -> Result<Invocation, Refusal> {
    let common = local_main_read(scan)?;
    let name = scan
        .value(Opt::ExtensionName)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Refusal::MissingValue("name".into()))?
        .to_owned();
    for (index, (opt, spelling, _)) in scan.options.iter().enumerate() {
        if scan.options[..index]
            .iter()
            .any(|(prior, _, _)| prior == opt)
        {
            return Err(Refusal::NativeMalformed(format!(
                "Повторный параметр: {spelling}"
            )));
        }
    }
    let flag = |opt, option: &str| match scan.value(opt) {
        None => Ok(None),
        Some("yes") => Ok(Some(true)),
        Some("no") => Ok(Some(false)),
        Some(_) => Err(Refusal::BadValue(option.into())),
    };
    let properties = crate::mssql_extensions::update::RegistryPropertyUpdate {
        active: flag(Opt::ExtensionActive, "active")?,
        safe_mode: flag(Opt::ExtensionSafeMode, "safe-mode")?,
        unsafe_action_protection: flag(
            Opt::ExtensionUnsafeActionProtection,
            "unsafe-action-protection",
        )?,
        security_profile_name: scan.value(Opt::ExtensionSecurityProfile).map(str::to_owned),
        used_in_distributed_infobase: flag(
            Opt::ExtensionDistributedUse,
            "used-in-distributed-infobase",
        )?,
    };
    let scope = match scan.value(Opt::ExtensionScope) {
        None => None,
        Some("infobase") => Some(ExtensionScopeRequest::Infobase),
        Some("data-separation") => Some(ExtensionScopeRequest::DataSeparation),
        Some(_) => return Err(Refusal::BadValue("scope".into())),
    };
    if properties.is_empty() && scope.is_none() {
        return Err(Refusal::NativeMalformed(
            "Не указаны свойства расширения для изменения".into(),
        ));
    }
    Ok(Invocation::ExtensionUpdate(ExtensionUpdateRequest {
        common,
        name,
        properties,
        scope,
    }))
}

fn local_read(scan: &Scan, named_save: bool, takes_path: bool) -> Result<Common, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [
        Opt::Pid,
        Opt::Remote,
        Opt::Rac,
        Opt::RasEndpoint,
        Opt::ClusterId,
        Opt::InfobaseId,
    ] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    for opt in [
        Opt::Extension,
        Opt::Sqlcmd,
        Opt::User,
        Opt::Password,
        Opt::Report,
        Opt::System,
        Opt::Lock,
        Opt::UsersData,
        Opt::SessionData,
        Opt::SttData,
        Opt::LogData,
        Opt::FtextData,
        Opt::Ftext2Data,
        Opt::OpenidData,
        Opt::BinDataStrg,
        Opt::ClntNotifData,
        Opt::WebsocketData,
    ] {
        if (named_save && opt == Opt::Extension)
            || (takes_path && opt == Opt::Report)
            || (scan.node().kind == NodeKind::GenerationId
                && matches!(opt, Opt::User | Opt::Password))
        {
            continue;
        }
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command: scan.command(),
            });
        }
    }
    if scan.has(Opt::DbPath) {
        for opt in [
            Opt::DbUser,
            Opt::DbPwd,
            Opt::RequestDbPwd,
            Opt::DbPwdEnv,
            Opt::TrustServerCertificate,
        ] {
            if let Some(spelled) = scan.spelled(opt) {
                return Err(Refusal::UnsupportedOption {
                    option: spelled.to_string(),
                    command: scan.command(),
                });
            }
        }
    }
    if !takes_path && let Some(extra) = scan.arguments.first() {
        return Err(Refusal::Parse(extra.to_string_lossy().into_owned()));
    }
    common(scan)
}

fn parse_all_extension_export(scan: &Scan) -> Result<Invocation, Refusal> {
    let common = local_read(scan, false, true)?;
    for opt in [
        Opt::Base,
        Opt::File,
        Opt::Sync,
        Opt::Force,
        Opt::Archive,
        Opt::IgnoreUnresolvedRefs,
        Opt::ChartSeriesNames,
        Opt::Out,
    ] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command: scan.command(),
            });
        }
    }
    let path = scan
        .arguments
        .first()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| Refusal::MissingValue("каталог выгрузки".into()))?;
    if let Some(extra) = scan.arguments.get(1) {
        return Err(Refusal::Parse(extra.to_string_lossy().into_owned()));
    }
    let threads = scan
        .value(Opt::Threads)
        .map(|value| {
            value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|count| *count > 0)
                .ok_or_else(|| Refusal::InvalidValue {
                    option: "--threads".into(),
                    value: value.into(),
                })
        })
        .transpose()?;
    Ok(Invocation::ExportAllExtensions(
        ExportAllExtensionsRequest {
            common,
            threads,
            path,
        },
    ))
}

fn parse_all_extension_import(scan: &Scan) -> Result<Invocation, Refusal> {
    let common = local_extension_stage(scan, false)?;
    let path = scan
        .arguments
        .first()
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| Refusal::MissingValue("каталог расширений".into()))?;
    if let Some(extra) = scan.arguments.get(1) {
        return Err(Refusal::Parse(extra.to_string_lossy().into_owned()));
    }
    Ok(Invocation::ImportAllExtensions(
        ImportAllExtensionsRequest { common, path },
    ))
}

fn local_extension_stage(scan: &Scan, named: bool) -> Result<Common, Refusal> {
    let common = local_read(scan, named, true)?;
    let mut seen = std::collections::HashSet::new();
    for (opt, spelled, _) in &scan.options {
        let allowed = matches!(
            opt,
            Opt::DbPath
                | Opt::Dbms
                | Opt::DbServer
                | Opt::DbName
                | Opt::DbUser
                | Opt::DbPwd
                | Opt::DbPwdEnv
                | Opt::RequestDbPwd
                | Opt::TrustServerCertificate
                | Opt::Config
                | Opt::Settings
                | Opt::Platform
                | Opt::SourceVersion
                | Opt::Data
                | Opt::Temp
        ) || (named && *opt == Opt::Extension)
            || (scan.node().kind == NodeKind::Load && *opt == Opt::Force)
            || (scan.node().kind == NodeKind::ImportAllExtensions && *opt == Opt::NoCheck);
        if !allowed || !seen.insert(*opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command: scan.command(),
            });
        }
    }
    Ok(common)
}

/// `infobase config save`: one file argument, `--db`, and the connection.
/// The words of a missing path are this program's (the platform's own for
/// `config save` are not measured).
fn parse_save(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    let common = if let Some(name) = scan.value(Opt::Extension) {
        if name.trim().is_empty() {
            return Err(Refusal::InvalidValue {
                option: "--extension".into(),
                value: name.into(),
            });
        }
        local_read(scan, true, true)?
    } else {
        common(scan)?
    };
    let path = match scan.arguments.as_slice() {
        [] => {
            return Err(Refusal::MissingValue(
                "путь к файлу конфигурации".to_string(),
            ));
        }
        [path] => path.clone(),
        [_, extra, ..] => return Err(Refusal::Parse(extra.to_string_lossy().into_owned())),
    };
    Ok(Invocation::Save(SaveRequest {
        common,
        database_configuration: scan.has(Opt::Db),
        path,
    }))
}

/// `infobase create`: creates an empty infobase on File, MSSQLServer, or PostgreSQL.
fn parse_create(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    let command = scan.command();
    if let Some(spelled) = scan.spelled(Opt::Restore) {
        return Err(Refusal::UnsupportedOption {
            option: spelled.to_string(),
            command,
        });
    }
    if scan.has(Opt::Apply)
        && !scan.has(Opt::DbPath)
        && scan.value(Opt::Dbms).is_some_and(|dbms| {
            !crate::infobase::is_postgres(dbms) && crate::infobase::ensure_mssql(dbms).is_err()
        })
    {
        return Err(Refusal::Unsupported(
            "Параметр `--apply` команды `infobase create` поддерживается для File, MSSQLServer и PostgreSQL".to_string(),
        ));
    }
    if scan.has(Opt::Apply)
        && !scan.has(Opt::DbPath)
        && !scan.has(Opt::Import)
        && !scan.has(Opt::Load)
    {
        return Err(Refusal::NativeMalformed(
            "Параметр `--apply` для SQL-базы требует `--import` или `--load`".to_string(),
        ));
    }
    if scan.has(Opt::Apply) && scan.has(Opt::Sqlcmd) {
        return Err(Refusal::Unsupported(
            "Параметр `--sqlcmd` не поддерживается с собственным `infobase create --apply`"
                .to_string(),
        ));
    }
    if scan.has(Opt::Import) && scan.has(Opt::Load) {
        return Err(Refusal::Conflict {
            first: "--import".to_string(),
            second: "--load".to_string(),
        });
    }
    if scan.has(Opt::Verify) && scan.has(Opt::NoVerify) {
        return Err(Refusal::Conflict {
            first: "--verify".to_string(),
            second: "--no-verify".to_string(),
        });
    }
    if let Some(extra) = scan.arguments.first() {
        return Err(Refusal::Parse(extra.to_string_lossy().into_owned()));
    }
    let date_offset = match scan.value(Opt::DateOffset) {
        None => 2000,
        Some(value) => value
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|years| (0..=4000).contains(years))
            .ok_or_else(|| Refusal::InvalidValue {
                option: "--date-offset".to_string(),
                value: value.to_string(),
            })?,
    };
    if (scan.has(Opt::SourceFormat) || scan.has(Opt::SourceProfile)) && !scan.has(Opt::Import) {
        return Err(Refusal::NativeMalformed(
            "Параметры --source-format и --source-profile команды `infobase create` требуют --import"
                .to_string(),
        ));
    }
    let (source_format, source_profile) = parse_import_source_format(scan)?;
    let common = common(scan)?;
    if scan.has(Opt::Apply)
        && common.db_path.is_some()
        && (common.user.is_some()
            || common.password.is_some()
            || common.request_db_pwd
            || common.db_pwd.is_some()
            || common.db_pwd_env.is_some())
    {
        return Err(Refusal::Unsupported(
            "File `infobase create --apply` не принимает параметры учётных данных".to_string(),
        ));
    }
    Ok(Invocation::Create(CreateRequest {
        common,
        locale: scan.value(Opt::Locale).map(str::to_string),
        date_offset,
        create_database: scan.has(Opt::CreateDatabase),
        import_dir: scan.value(Opt::Import).map(PathBuf::from),
        source_format,
        source_profile,
        load_cf: scan.value(Opt::Load).map(PathBuf::from),
        apply: scan.has(Opt::Apply),
        force: scan.has(Opt::Force),
        verify: scan.has(Opt::Verify),
        no_verify: scan.has(Opt::NoVerify),
    }))
}

/// `infobase config load <file>`: as `config save`, without `--db`.
/// Reset never replaces a managed, remote, extension or platform-authenticated
/// target with a different local database.
fn parse_reset(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    for opt in [
        Opt::Extension,
        Opt::Sqlcmd,
        Opt::User,
        Opt::Password,
        Opt::Report,
        Opt::Rac,
        Opt::RasEndpoint,
        Opt::ClusterId,
        Opt::InfobaseId,
        Opt::System,
        Opt::Lock,
        Opt::Data,
        Opt::Temp,
        Opt::UsersData,
        Opt::SessionData,
        Opt::SttData,
        Opt::LogData,
        Opt::FtextData,
        Opt::Ftext2Data,
        Opt::OpenidData,
        Opt::BinDataStrg,
        Opt::ClntNotifData,
        Opt::WebsocketData,
    ] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedOption {
                option: spelled.to_string(),
                command: scan.command(),
            });
        }
    }
    if scan.has(Opt::DbPath) {
        for opt in [
            Opt::DbUser,
            Opt::DbPwd,
            Opt::DbPwdEnv,
            Opt::RequestDbPwd,
            Opt::TrustServerCertificate,
        ] {
            if let Some(spelled) = scan.spelled(opt) {
                return Err(Refusal::UnsupportedOption {
                    option: spelled.to_string(),
                    command: scan.command(),
                });
            }
        }
    }
    if let Some(extra) = scan.arguments.first() {
        return Err(Refusal::Parse(extra.to_string_lossy().into_owned()));
    }
    Ok(Invocation::Reset(common(scan)?))
}

fn parse_load(scan: &Scan) -> Result<Invocation, Refusal> {
    if let Some(error) = scan.error.clone() {
        return Err(error);
    }
    for opt in [Opt::Pid, Opt::Remote] {
        if let Some(spelled) = scan.spelled(opt) {
            return Err(Refusal::UnsupportedServer(spelled.to_string()));
        }
    }
    let common = if let Some(name) = scan.value(Opt::Extension) {
        if name.trim().is_empty() {
            return Err(Refusal::InvalidValue {
                option: "--extension".into(),
                value: name.into(),
            });
        }
        local_extension_stage(scan, true)?
    } else {
        common(scan)?
    };
    let path = match scan.arguments.as_slice() {
        [] => {
            return Err(Refusal::MissingValue(
                "путь к файлу конфигурации".to_string(),
            ));
        }
        [path] => path.clone(),
        [_, extra, ..] => return Err(Refusal::Parse(extra.to_string_lossy().into_owned())),
    };
    Ok(Invocation::Load(LoadRequest { common, path }))
}

/// The DBMS the platform knows: MSSQLServer is served, the rest refused.
const KNOWN_DBMS: &[&str] = &["MSSQLServer", "PostgreSQL", "IBMDB2", "OracleDatabase"];

fn common(scan: &Scan) -> Result<Common, Refusal> {
    let text = |opt| scan.value(opt).map(str::to_string);
    let path = |opt| scan.value(opt).map(PathBuf::from);
    // `--db-path` names a file infobase; a DBMS value beside it contradicts it.
    if scan.has(Opt::DbPath) {
        for (opt, name) in [
            (Opt::Dbms, "--dbms"),
            (Opt::DbServer, "--db-server"),
            (Opt::DbName, "--db-name"),
        ] {
            if scan.has(opt) {
                return Err(Refusal::Conflict {
                    first: "--db-path".to_string(),
                    second: name.to_string(),
                });
            }
        }
    }
    let dbms = match scan.value(Opt::Dbms) {
        Some(value) => {
            let known = KNOWN_DBMS
                .iter()
                .find(|known| known.eq_ignore_ascii_case(value.trim()));
            match known {
                Some(&"MSSQLServer") => Some("MSSQLServer".to_string()),
                // Exported directly (#369); the other commands refuse it
                // (`dropin::run_infobase`).
                Some(&"PostgreSQL") => Some("PostgreSQL".to_string()),
                Some(other) => return Err(Refusal::UnsupportedDbms(other.to_string())),
                None => return Err(Refusal::UnknownDbms(value.to_string())),
            }
        }
        None => None,
    };
    // Without --dbms the platform opens a file infobase. Here a server
    // database may still come from the settings (a settings file, `--config`,
    // the environment), so a missing one is the connection's to report
    // (`infobase::resolve_connection`), not the parser's.
    let source_version = match scan.value(Opt::SourceVersion) {
        None => None,
        Some(value) => Some(
            <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(value.trim(), true)
                .map_err(|_| Refusal::InvalidValue {
                    option: "--source-version".to_string(),
                    value: value.to_string(),
                })?,
        ),
    };
    let platform = match scan.value(Opt::Platform) {
        None => None,
        Some(value) => {
            Some(
                crate::platform::parse(value.trim()).map_err(|_| Refusal::InvalidValue {
                    option: "--platform".to_string(),
                    value: format!("{value} (известные версии: {})", known_platforms()),
                })?,
            )
        }
    };
    if platform.is_some() && source_version.is_some() {
        return Err(Refusal::Conflict {
            first: "--platform".to_string(),
            second: "--source-version".to_string(),
        });
    }
    Ok(Common {
        native_config: path(Opt::Config),
        db_path: path(Opt::DbPath),
        dbms,
        db_server: text(Opt::DbServer),
        db_name: text(Opt::DbName),
        db_user: text(Opt::DbUser),
        db_pwd: text(Opt::DbPwd),
        request_db_pwd: scan.has(Opt::RequestDbPwd),
        data: path(Opt::Data),
        temp: path(Opt::Temp),
        user: text(Opt::User),
        password: text(Opt::Password),
        report: path(Opt::Report),
        sqlcmd: path(Opt::Sqlcmd),
        trust_server_certificate: scan.has(Opt::TrustServerCertificate),
        settings: path(Opt::Settings),
        platform,
        source_version,
        db_pwd_env: text(Opt::DbPwdEnv),
        extension: match scan.value(Opt::Extension) {
            Some(value) if value.trim().is_empty() => {
                return Err(Refusal::InvalidValue {
                    option: "--extension".into(),
                    value: value.into(),
                });
            }
            value => value.map(str::to_owned),
        },
        rac: path(Opt::Rac),
        ras_endpoint: text(Opt::RasEndpoint),
        cluster_id: scan
            .value(Opt::ClusterId)
            .map(|s| {
                uuid::Uuid::parse_str(s).map_err(|_| Refusal::InvalidValue {
                    option: "--cluster-id".into(),
                    value: s.into(),
                })
            })
            .transpose()?,
        infobase_id: scan
            .value(Opt::InfobaseId)
            .map(|s| {
                uuid::Uuid::parse_str(s).map_err(|_| Refusal::InvalidValue {
                    option: "--infobase-id".into(),
                    value: s.into(),
                })
            })
            .transpose()?,
    })
}

/// The releases and builds of the platform registry, for a refused
/// `--platform`.
fn known_platforms() -> String {
    crate::platform::known()
        .map(|known| {
            known
                .iter()
                .map(|spec| spec.display())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// Every command path of the tree, with its kind (for the tests and the
/// help): `["config", "export", "info"]` and so on.
pub fn command_paths() -> Vec<(Vec<&'static str>, NodeKind)> {
    fn walk(
        node: &'static Node,
        prefix: &mut Vec<&'static str>,
        out: &mut Vec<(Vec<&'static str>, NodeKind)>,
    ) {
        for child in node.children {
            prefix.push(child.name);
            out.push((prefix.clone(), child.kind));
            walk(child, prefix, out);
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    walk(&INFOBASE, &mut Vec::new(), &mut out);
    out
}

/// The node a command path leads to.
pub fn node_at(path: &[&str]) -> Option<&'static Node> {
    let mut node = &INFOBASE;
    for name in path {
        node = node.children.iter().find(|child| child.name == *name)?;
    }
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_series_names_default_values_forward_and_refuse_unknown() {
        use crate::mssql_dump::MoxelChartSeriesAutomaticName as Policy;
        assert_eq!(
            export(&["config", "export", "--db-name=lab", "out"]).chart_series_names,
            Policy::Stored
        );
        for (value, expected) in [
            ("stored", Policy::Stored),
            ("russian", Policy::Russian),
            ("english", Policy::RepublishedInEnglish),
        ] {
            let option = format!("--chart-series-names={value}");
            let request = export(&["config", "export", "--db-name=lab", &option, "out"]);
            assert_eq!(request.chart_series_names, expected);
            assert_eq!(
                crate::dropin::export_args(&request).chart_series_names,
                expected
            );
        }
        assert!(
            matches!(parse(&["config", "export", "--db-name=lab", "--chart-series-names=automatic", "out"]),
            Err(Refusal::InvalidValue { option, .. }) if option == "--chart-series-names")
        );
    }

    #[test]
    fn changed_chart_names_refuse_incremental_extension_and_query_commands() {
        for option in ["--base=previous.xml", "--sync", "--extension=Example"] {
            assert!(
                parse(&[
                    "config",
                    "export",
                    "--db-name=lab",
                    "--chart-series-names=russian",
                    option,
                    "out"
                ])
                .is_err()
            );
        }
        assert!(
            parse(&[
                "config",
                "export",
                "info",
                "--db-name=lab",
                "--chart-series-names=english"
            ])
            .is_err()
        );
        let stored = export(&[
            "config",
            "export",
            "--db-name=lab",
            "--chart-series-names=stored",
            "--base=previous.xml",
            "out",
        ]);
        assert_eq!(
            stored.chart_series_names,
            crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored
        );
    }

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn parse(list: &[&str]) -> Result<Invocation, Refusal> {
        parse_infobase(&args(list))
    }

    fn export(list: &[&str]) -> ExportRequest {
        match parse(list) {
            Ok(Invocation::Export(request)) => request,
            other => panic!("{list:?}: {other:?}"),
        }
    }

    fn import(list: &[&str]) -> ImportRequest {
        match parse(list) {
            Ok(Invocation::Import(request)) => request,
            other => panic!("{list:?}: {other:?}"),
        }
    }

    #[test]
    fn the_native_export_line_of_the_lab_scripts_parses() {
        // scripts/empty-load/run_empty.ps1 and scripts/timing/run_timing.ps1
        let request = export(&[
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=ibcmd_rs_empty_bsp8327_ours_20260925_t1",
            r"--data=F:\ibcmd\lab\model\empty\run\ibdata",
            "--user=Администратор",
            "--force",
            r"F:\ibcmd\lab\model\empty\run\export",
        ]);
        assert_eq!(request.common.dbms.as_deref(), Some("MSSQLServer"));
        assert_eq!(request.common.db_server.as_deref(), Some("localhost"));
        assert_eq!(
            request.common.db_name.as_deref(),
            Some("ibcmd_rs_empty_bsp8327_ours_20260925_t1")
        );
        assert_eq!(
            request.common.data,
            Some(PathBuf::from(r"F:\ibcmd\lab\model\empty\run\ibdata"))
        );
        assert_eq!(request.common.user.as_deref(), Some("Администратор"));
        assert_eq!(
            request.path,
            OsString::from(r"F:\ibcmd\lab\model\empty\run\export")
        );
        assert_eq!(request.threads, None);
    }

    #[test]
    fn the_native_import_line_of_the_lab_scripts_parses() {
        // scripts/timing/run_timing.ps1: `infobase config import @na <tree>`
        let request = import(&[
            "config",
            "import",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=ibcmd_rs_tm_bsp_20260924",
            r"--data=F:\ibcmd\lab\timing\out\native_data_load_bsp8327_t1",
            "--user=Администратор",
            r"F:\ibcmd\lab\parity\bsp\native",
        ]);
        assert_eq!(
            request.common.db_name.as_deref(),
            Some("ibcmd_rs_tm_bsp_20260924")
        );
        assert_eq!(
            request.path,
            OsString::from(r"F:\ibcmd\lab\parity\bsp\native")
        );
        assert!(!request.base_free);
    }

    #[test]
    fn the_native_import_files_line_of_the_lab_scripts_parses() {
        // scripts/restructure-lab/import_files.ps1: `infobase config import
        // files <connection> --base-dir=<dir> --partial <files>`
        let request = match parse(&[
            "config",
            "import",
            "files",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=base",
            r"--data=C:\ibdata\base",
            "--user=Администратор",
            r"--base-dir=C:\trees\stage",
            "--partial",
            "Catalogs/X.xml",
            "Catalogs/X/Ext/ObjectModule.bsl",
        ]) {
            Ok(Invocation::ImportFiles(request)) => request,
            other => panic!("{other:?}"),
        };
        assert_eq!(request.common.db_name.as_deref(), Some("base"));
        assert_eq!(request.base_dir, PathBuf::from(r"C:\trees\stage"));
        assert_eq!(
            request.files,
            ["Catalogs/X.xml", "Catalogs/X/Ext/ObjectModule.bsl"]
        );
        assert!(request.partial && !request.verify && !request.no_check);
        // `--no-check`, and this program's `--no-verify`, skip the check
        for skip in ["--no-check", "--no-verify"] {
            match parse(&["config", "import", "files", "--base-dir", "d", skip, "f"]) {
                Ok(Invocation::ImportFiles(request)) => {
                    assert!(request.no_check && !request.partial, "{skip}");
                }
                other => panic!("{skip}: {other:?}"),
            }
        }
        // the options of `files` are its own
        assert_eq!(
            parse(&["config", "import", "--partial", "d"]),
            Err(Refusal::Parse("--partial".to_string()))
        );
        assert_eq!(
            parse(&["config", "import", "files", "f"]),
            Err(Refusal::MissingValue("base-dir".to_string()))
        );
    }

    #[test]
    fn the_platform_is_one_the_registry_knows() {
        let request = export(&[
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-name=b",
            "--platform=8.5.1",
            "out",
        ]);
        assert_eq!(
            request.common.platform.map(|platform| platform.display()),
            Some("8.5.1")
        );
        let request = import(&["config", "import", "--platform", "8.3.27.2214", "tree"]);
        assert_eq!(
            request.common.platform.map(|platform| platform.display()),
            Some("8.3.27.2214")
        );
        for build in ["8.5.1.1621", "8.5.4.2145"] {
            let request = import(&["config", "import", "--platform", build, "tree"]);
            assert_eq!(request.common.platform.unwrap().display(), build);
            let request = export(&["config", "export", "--platform", build, "out"]);
            assert_eq!(request.common.platform.unwrap().display(), build);
        }
        match parse(&["config", "export", "--platform=8.4", "out"]) {
            Err(Refusal::InvalidValue { option, value }) => {
                assert_eq!(option, "--platform");
                assert!(value.starts_with("8.4 (известные версии: "), "{value}");
                assert!(value.contains("8.5.1.1621"), "{value}");
                assert!(value.contains("8.5.4.2145"), "{value}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            parse(&[
                "config",
                "export",
                "--platform=8.3.27",
                "--source-version=2.20",
                "out",
            ]),
            Err(Refusal::Conflict {
                first: "--platform".to_string(),
                second: "--source-version".to_string(),
            })
        );
    }

    #[test]
    fn both_spellings_and_both_value_forms_are_accepted() {
        let long = export(&[
            "config",
            "export",
            "--dbms",
            "MSSQLServer",
            "--database-server",
            "sql01",
            "--database-name",
            "base",
            "--database-user",
            "sa",
            "--database-password",
            "secret",
            "out",
        ]);
        let short = export(&[
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-server=sql01",
            "--db-name=base",
            "--db-user=sa",
            "--db-pwd=secret",
            "out",
        ]);
        assert_eq!(long, short);
        assert_eq!(long.common.db_user.as_deref(), Some("sa"));
        assert_eq!(long.common.db_pwd.as_deref(), Some("secret"));

        let request = export(&[
            "config",
            "export",
            "-c",
            r"C:\ibcmd\ibcmd.yml",
            "-d",
            r"C:\data",
            "-t",
            r"C:\temp",
            "-W",
            "-T",
            "4",
            "--db-name",
            "base",
            "out",
        ]);
        assert_eq!(
            request.common.native_config,
            Some(PathBuf::from(r"C:\ibcmd\ibcmd.yml"))
        );
        assert_eq!(request.common.data, Some(PathBuf::from(r"C:\data")));
        assert_eq!(request.common.temp, Some(PathBuf::from(r"C:\temp")));
        assert!(request.common.request_db_pwd);
        assert_eq!(request.threads, Some(4));
        for spelling in ["--request-db-pwd", "--request-database-password"] {
            let request = export(&["config", "export", spelling, "--db-name=b", "out"]);
            assert!(request.common.request_db_pwd);
        }
        let request = export(&["config", "export", "--config=cfg.yml", "--db-name=b", "out"]);
        assert_eq!(request.common.native_config, Some(PathBuf::from("cfg.yml")));
        let request = export(&["config", "export", "--threads=8", "--db-name=b", "out"]);
        assert_eq!(request.threads, Some(8));
    }

    #[test]
    fn mode_options_go_anywhere_and_command_options_after_their_command() {
        let request = export(&[
            "--dbms=MSSQLServer",
            "config",
            "--db-name=base",
            "export",
            "out",
            "--db-server=sql01",
        ]);
        assert_eq!(request.common.db_name.as_deref(), Some("base"));
        assert_eq!(request.common.db_server.as_deref(), Some("sql01"));
        // `config`'s own options after `config`
        let request = export(&[
            "config",
            "-u",
            "Админ",
            "-P",
            "",
            "export",
            "--db-name=b",
            "o",
        ]);
        assert_eq!(request.common.user.as_deref(), Some("Админ"));
        assert_eq!(request.common.password.as_deref(), Some(""));
        // an `export` option before `export` is unknown there, as natively
        assert_eq!(
            parse(&["config", "--threads", "4", "export", "--db-name=b", "o"]),
            Err(Refusal::Parse("--threads".to_string()))
        );
        assert_eq!(
            parse(&["--force", "config", "export", "--db-name=b", "o"]),
            Err(Refusal::Parse("--force".to_string()))
        );
    }

    #[test]
    fn the_data_directory_options_are_accepted() {
        let mut list = vec!["config", "export", "--db-name=b"];
        let options = [
            "--system=s",
            "--lock=l",
            "--users-data=u",
            "--session-data=s",
            "--stt-data=s",
            "--log-data=l",
            "--ftext-data=f",
            "--ftext2-data=f",
            "--openid-data=o",
            "--bin-data-strg=b",
            "--clnt-notif-data=c",
            "--websocket-data=w",
            "--ignore-unresolved-refs",
            "--force",
        ];
        list.extend(options);
        list.push("out");
        let request = export(&list);
        assert_eq!(request.path, OsString::from("out"));
    }

    #[test]
    fn parse_errors_name_the_argument_as_natively() {
        assert_eq!(
            parse(&["config", "export", "--bogus", "--db-name=b", "o"]),
            Err(Refusal::Parse("--bogus".to_string()))
        );
        assert_eq!(
            parse(&["config", "export", "--DBMS=MSSQLServer", "--db-name=b", "o"]),
            Err(Refusal::Parse("--DBMS=MSSQLServer".to_string()))
        );
        assert_eq!(
            parse(&["config", "export", "-T4", "--db-name=b", "o"]),
            Err(Refusal::Parse("-T4".to_string()))
        );
        // a flag given a value: the platform names the option without dashes
        assert_eq!(
            parse(&["config", "export", "--force=yes", "--db-name=b", "o"]),
            Err(Refusal::Parse("force".to_string()))
        );
        assert_eq!(
            parse(&["config", "export", "--db-name=b", "o", "--db-server"]),
            Err(Refusal::MissingValue("database-server".to_string()))
        );
        assert_eq!(
            parse(&["config", "export", "--db-name=b", "a", "b"]),
            Err(Refusal::Parse("b".to_string()))
        );
        assert_eq!(
            parse(&["config", "export", "--db-name=b"]),
            Err(Refusal::MissingValue(
                "путь к каталогу файлов конфигурации".to_string()
            ))
        );
        assert_eq!(
            parse(&["config", "export", "--threads=0", "--db-name=b", "o"]),
            Err(Refusal::InvalidValue {
                option: "--threads".to_string(),
                value: "0".to_string()
            })
        );
        assert_eq!(
            parse(&[
                "config",
                "export",
                "--source-version=3.0",
                "--db-name=b",
                "o"
            ]),
            Err(Refusal::InvalidValue {
                option: "--source-version".to_string(),
                value: "3.0".to_string()
            })
        );
    }

    #[test]
    fn postgres_export_and_import_require_a_database_name() {
        for command in ["export", "import"] {
            for tail in ["out", "--db-server"] {
                assert_eq!(
                    parse(&[
                        "config",
                        command,
                        "--dbms=PostgreSQL",
                        "--db-server=s",
                        tail
                    ]),
                    Err(Refusal::MissingValue("db-name".into())),
                );
            }
            assert!(
                parse(&[
                    "config",
                    command,
                    "--dbms=PostgreSQL",
                    "--config=base.yml",
                    "out"
                ])
                .is_ok()
            );
        }
    }

    #[test]
    fn the_dbms_is_checked_as_natively() {
        let request = export(&["config", "export", "--dbms=mssqlserver", "--db-name=b", "o"]);
        assert_eq!(request.common.dbms.as_deref(), Some("MSSQLServer"));
        let request = export(&[
            "config",
            "export",
            "--dbms=postgresql",
            "--db-name=b",
            "--db-server=s",
            "o",
        ]);
        assert_eq!(request.common.dbms.as_deref(), Some("PostgreSQL"));
        for dbms in ["IBMDB2", "OracleDatabase"] {
            assert_eq!(
                parse(&["config", "export", &format!("--dbms={dbms}"), "o"]),
                Err(Refusal::UnsupportedDbms(dbms.to_string()))
            );
        }
        assert_eq!(
            parse(&["config", "export", "--dbms=Foo", "o"]),
            Err(Refusal::UnknownDbms("Foo".to_string()))
        );
        // no --dbms and no database: left to the connection, which may find
        // one in the settings (and says so when it does not)
        assert!(matches!(
            parse(&["config", "export", "o"]),
            Ok(Invocation::Export(_))
        ));
        // `--db-path` names a file infobase (#375); a DBMS value beside it
        // contradicts it
        let request = export(&["config", "export", "--db-path=C:\\ib", "o"]);
        assert_eq!(request.common.db_path, Some(PathBuf::from("C:\\ib")));
        let request = import(&["config", "import", "--database-path", "C:\\ib", "o"]);
        assert_eq!(request.common.db_path, Some(PathBuf::from("C:\\ib")));
        for (option, name) in [
            ("--dbms=MSSQLServer", "--dbms"),
            ("--db-server=s", "--db-server"),
            ("--db-name=b", "--db-name"),
        ] {
            assert_eq!(
                parse(&["config", "export", "--db-path=C:\\ib", option, "o"]),
                Err(Refusal::Conflict {
                    first: "--db-path".to_string(),
                    second: name.to_string()
                })
            );
        }
        // a database name alone means the server database
        let request = export(&["config", "export", "--db-name=b", "o"]);
        assert_eq!(request.common.dbms, None);
    }

    #[test]
    fn an_extension_export_names_the_extension() {
        for spelled in [
            vec!["--extension=Расширение"],
            vec!["--extension", "Расширение"],
            vec!["-e", "Расширение"],
        ] {
            let mut list = vec!["config", "export", "--db-name=b"];
            list.extend(spelled);
            list.push("out");
            assert_eq!(
                export(&list).extension.as_deref(),
                Some("Расширение"),
                "{list:?}"
            );
        }
        let request = export(&["config", "export", "--db-name=b", "out"]);
        assert_eq!(request.extension, None);
        assert_eq!(
            parse(&["config", "export", "--db-name=b", "--extension=", "out"]),
            Err(Refusal::InvalidValue {
                option: "--extension".to_string(),
                value: String::new(),
            })
        );
    }

    #[test]
    fn an_incremental_export_names_its_base_and_sync() {
        for spelled in [
            vec!["--base=dump\\ConfigDumpInfo.xml"],
            vec!["--base", "dump\\ConfigDumpInfo.xml"],
            vec!["-b", "dump\\ConfigDumpInfo.xml"],
        ] {
            let mut list = vec!["config", "export", "--db-name=b"];
            list.extend(spelled);
            list.push("out");
            let request = export(&list);
            assert_eq!(
                request.base,
                Some(PathBuf::from("dump\\ConfigDumpInfo.xml")),
                "{list:?}"
            );
            assert!(!request.sync);
        }
        let request = export(&["config", "export", "--db-name=b", "--sync", "out"]);
        assert!(request.sync && request.base.is_none());
        let request = export(&["config", "export", "--db-name=b", "out"]);
        assert!(!request.sync && request.base.is_none());
        assert_eq!(
            parse(&["config", "export", "--db-name=b", "--base=", "out"]),
            Err(Refusal::InvalidValue {
                option: "--base".to_string(),
                value: String::new(),
            })
        );
        // a flag given a value, as the platform words it
        assert_eq!(
            parse(&["config", "export", "--db-name=b", "--sync=1", "out"]),
            Err(Refusal::Parse("sync".to_string()))
        );
        // `--base` and `--sync` also work with `--extension` (mutually exclusive)
        let ext_base = export(&[
            "config",
            "export",
            "--db-name=b",
            "-e",
            "E",
            "--base=i.xml",
            "out",
        ]);
        assert_eq!(ext_base.extension.as_deref(), Some("E"));
        assert_eq!(ext_base.base, Some(PathBuf::from("i.xml")));
        assert!(!ext_base.sync);
        let ext_sync = export(&[
            "config",
            "export",
            "--db-name=b",
            "-e",
            "E",
            "--sync",
            "out",
        ]);
        assert_eq!(ext_sync.extension.as_deref(), Some("E"));
        assert!(ext_sync.sync && ext_sync.base.is_none());
        // `export info/status/objects` accept `--extension` / `-e`
        let Invocation::ExportQuery(info_ext) =
            parse(&["config", "export", "info", "--db-name=b", "-e", "E"]).unwrap()
        else {
            panic!("expected ExportQuery");
        };
        assert_eq!(info_ext.kind, ExportQueryKind::Info);
        assert_eq!(info_ext.export.extension.as_deref(), Some("E"));
        let Invocation::ExportQuery(status_ext) = parse(&[
            "config",
            "export",
            "status",
            "--db-name=b",
            "--extension=E",
            "--base=i.xml",
        ])
        .unwrap() else {
            panic!("expected ExportQuery");
        };
        assert_eq!(status_ext.kind, ExportQueryKind::Status);
        assert_eq!(status_ext.export.extension.as_deref(), Some("E"));
        let Invocation::ExportQuery(objects_ext) = parse(&[
            "config",
            "export",
            "objects",
            "--db-name=b",
            "-e",
            "E",
            "--out=out",
            "CommonModule.M",
        ])
        .unwrap() else {
            panic!("expected ExportQuery");
        };
        assert_eq!(objects_ext.kind, ExportQueryKind::Objects);
        assert_eq!(objects_ext.export.extension.as_deref(), Some("E"));
        assert_eq!(
            parse(&["config", "export", "info", "--db-name=b", "--extension="]),
            Err(Refusal::InvalidValue {
                option: "--extension".to_string(),
                value: String::new(),
            })
        );
    }

    #[test]
    fn unsupported_options_of_served_commands_are_named() {
        for option in ["--file=a.cf", "-f"] {
            let mut list = vec!["config", "export", "--db-name=b"];
            list.push(option);
            if option == "-f" {
                list.push("value");
            }
            list.push("out");
            match parse(&list) {
                Err(Refusal::UnsupportedOption {
                    option: named,
                    command,
                }) => {
                    assert_eq!(command, "infobase config export");
                    assert!(option.starts_with(&named), "{option} named {named}");
                }
                other => panic!("{option}: {other:?}"),
            }
        }
        // `--archive` / `-A` is now supported on export & export objects,
        // conflicts with `--sync`, and stays refused on `export info`.
        let archived = export(&["config", "export", "--db-name=b", "--archive", "out.zip"]);
        assert!(archived.archive);
        let archived_short = export(&["config", "export", "--db-name=b", "-A", "out.zip"]);
        assert!(archived_short.archive);
        assert_eq!(
            parse(&[
                "config",
                "export",
                "--db-name=b",
                "--archive",
                "--sync",
                "out.zip"
            ]),
            Err(Refusal::Conflict {
                first: "--archive".to_string(),
                second: "--sync".to_string(),
            })
        );
        assert!(matches!(
            parse(&["config", "export", "info", "--db-name=b", "--archive"]),
            Err(Refusal::UnsupportedOption { command, .. }) if command == "infobase config export info"
        ));
        let Invocation::ExportQuery(objects_archived) = parse(&[
            "config",
            "export",
            "objects",
            "--db-name=b",
            "--archive",
            "--ignore-unresolved-refs",
            "--out=objs.zip",
            "CommonModule.A",
        ])
        .unwrap() else {
            panic!("expected ExportQuery");
        };
        assert!(objects_archived.export.archive);
        let imported = import(&[
            "config",
            "import",
            "--db-name=b",
            "--threads=4",
            "archive.zip",
        ]);
        assert_eq!(imported.threads, Some(4));
        let Invocation::ImportFiles(files_archive) = parse(&[
            "config",
            "import",
            "files",
            "--db-name=b",
            "--archive=tree.zip",
            "--threads=2",
            "CommonModules/A/Ext/Module.bsl",
        ])
        .unwrap() else {
            panic!("expected ImportFiles");
        };
        assert_eq!(files_archive.archive, Some(PathBuf::from("tree.zip")));
        assert_eq!(files_archive.threads, Some(2));
        assert_eq!(
            parse(&[
                "config",
                "import",
                "files",
                "--db-name=b",
                "--base-dir=tree",
                "--archive=tree.zip",
                "CommonModules/A/Ext/Module.bsl",
            ]),
            Err(Refusal::Conflict {
                first: "--base-dir".to_string(),
                second: "--archive".to_string(),
            })
        );
        assert!(matches!(
            parse(&["config", "load", "--db-name=b", "--force", "cfg.cf"]),
            Ok(Invocation::Load(_))
        ));
        assert!(matches!(
            parse(&[
                "config",
                "load",
                "--db-path=local",
                "--extension=E",
                "-F",
                "ext.cfe"
            ]),
            Ok(Invocation::Load(_))
        ));
        assert!(matches!(
            parse(&[
                "config",
                "import",
                "all-extensions",
                "--db-path=local",
                "--no-check",
                "bundle"
            ]),
            Ok(Invocation::ImportAllExtensions(_))
        ));
        for option in ["--out=a.cf"] {
            match parse(&["config", "import", "--db-name=b", option, "tree"]) {
                Err(Refusal::UnsupportedOption { command, .. }) => {
                    assert_eq!(command, "infobase config import")
                }
                other => panic!("{option}: {other:?}"),
            }
        }
        for option in ["--pid=12", "--remote=http://host:1545", "-r", "-p"] {
            let mut list = vec!["config", "export", "--db-name=b", option];
            if option.len() == 2 {
                list.push("value");
            }
            list.push("out");
            assert!(
                matches!(parse(&list), Err(Refusal::UnsupportedServer(_))),
                "{option}"
            );
        }
    }

    #[test]
    fn every_native_command_is_recognized() {
        let paths = command_paths();
        for (path, kind) in &paths {
            let result = parse(&path.iter().copied().collect::<Vec<_>>());
            match kind {
                NodeKind::Unsupported => assert_eq!(
                    result,
                    Err(Refusal::UnsupportedCommand(format!(
                        "infobase {}",
                        path.join(" ")
                    ))),
                    "{path:?}"
                ),
                NodeKind::Group => assert!(
                    matches!(result, Err(Refusal::Incomplete { .. })),
                    "{path:?}: {result:?}"
                ),
                // served: without its path (or directory) it asks for one
                NodeKind::ExportInfo => {
                    assert!(matches!(result, Ok(Invocation::ExportQuery(_))))
                }
                NodeKind::ExportStatus | NodeKind::ExportObjects => assert!(result.is_err()),
                NodeKind::Reset => assert!(matches!(result, Ok(Invocation::Reset(_)))),
                NodeKind::Repair => assert!(matches!(result, Ok(Invocation::Repair(_)))),
                NodeKind::GenerationId => {
                    assert!(matches!(result, Ok(Invocation::GenerationId(_))))
                }
                NodeKind::DataSeparationList => {
                    assert!(matches!(result, Ok(Invocation::DataSeparationList(_))))
                }
                NodeKind::Check => {
                    assert!(matches!(result, Ok(Invocation::Check(_))))
                }
                NodeKind::ExtensionList => {
                    assert!(matches!(result, Ok(Invocation::ExtensionQuery(_, None))))
                }
                NodeKind::ExtensionInfo | NodeKind::ExtensionUpdate | NodeKind::ExtensionDelete => {
                    assert_eq!(result, Err(Refusal::MissingValue("name".into())))
                }
                NodeKind::Export
                | NodeKind::ExportAllExtensions
                | NodeKind::ImportAllExtensions
                | NodeKind::Import
                | NodeKind::ImportFiles
                | NodeKind::Save
                | NodeKind::Load => {
                    assert!(
                        matches!(result, Err(Refusal::MissingValue(_))),
                        "{path:?}: {result:?}"
                    )
                }
                // served, and needs nothing but the connection
                NodeKind::Create => assert!(
                    matches!(result, Ok(Invocation::Create(_))),
                    "{path:?}: {result:?}"
                ),
                NodeKind::Apply => assert!(
                    matches!(result, Ok(Invocation::Apply(_))),
                    "{path:?}: {result:?}"
                ),
            }
        }
        let names = paths
            .iter()
            .map(|(path, _)| path.join(" "))
            .collect::<Vec<_>>();
        for expected in [
            "create",
            "dump",
            "restore",
            "clear",
            "replicate",
            "config load",
            "config save",
            "config check",
            "config apply",
            "config reset",
            "config repair",
            "config export info",
            "config export status",
            "config export objects",
            "config export all-extensions",
            "config import files",
            "config import all-extensions",
            "config support",
            "config support disable",
            "config data-separation",
            "config data-separation list",
            "config extension",
            "config extension create",
            "config extension info",
            "config extension list",
            "config extension update",
            "config extension delete",
            "config generation-id",
            "config sign",
        ] {
            assert!(names.iter().any(|name| name == expected), "{expected}");
        }
    }

    #[test]
    fn all_extension_export_accepts_only_a_local_whole_directory_bundle() {
        for target in [
            vec!["--db-path=local"],
            vec![
                "--dbms=PostgreSQL",
                "--db-server=localhost",
                "--db-name=local",
            ],
            vec![
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=local",
            ],
        ] {
            let mut args = vec!["config", "export", "all-extensions"];
            args.extend(target);
            args.push("bundle");
            assert!(matches!(
                parse(&args),
                Ok(Invocation::ExportAllExtensions(_))
            ));
        }
        for option in [
            "--archive",
            "--ignore-unresolved-refs",
            "--extension=One",
            "--remote=localhost",
            "--user=someone",
            "--sqlcmd=unused",
            "--base=prior",
            "--sync",
            "--threads=0",
        ] {
            assert!(
                parse(&[
                    "config",
                    "export",
                    "all-extensions",
                    "--db-path=local",
                    option,
                    "bundle"
                ])
                .is_err(),
                "{option}"
            );
        }
        let Invocation::ExportAllExtensions(request) = parse(&[
            "config",
            "export",
            "all-extensions",
            "--db-path=local",
            "--report=receipt.json",
            "bundle",
        ])
        .unwrap() else {
            panic!("expected complete extension export with a report")
        };
        assert_eq!(
            request.common.report.as_deref(),
            Some(std::path::Path::new("receipt.json"))
        );
        assert!(
            parse(&[
                "config",
                "export",
                "all-extensions",
                "--db-path=local",
                "one",
                "two"
            ])
            .is_err()
        );
    }

    #[test]
    fn existing_extension_stage_routes_admit_complete_local_inputs() {
        for target in [
            vec!["--db-path=local"],
            vec![
                "--dbms=PostgreSQL",
                "--db-server=localhost",
                "--db-name=local",
            ],
            vec![
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=local",
            ],
        ] {
            let mut bundle = vec!["config", "import", "all-extensions"];
            bundle.extend(target.iter().copied());
            bundle.push("bundle");
            let mut named = vec!["config", "load", "--extension=One"];
            named.extend(target);
            named.push("one.cfe");
            assert!(
                parse(&bundle).is_ok(),
                "complete local bundle route is absent"
            );
            assert!(parse(&named).is_ok(), "named local CFE route is absent");
        }
    }

    #[test]
    fn existing_named_cfe_load_route_is_present() {
        assert!(
            parse(&[
                "config",
                "load",
                "--db-path=local",
                "--extension=One",
                "one.cfe"
            ])
            .is_ok(),
            "named local CFE route is absent"
        );
    }

    #[test]
    fn extension_stage_never_ignores_unmeasured_scope_or_selectors() {
        for flag in [
            "--remote=local",
            "--sqlcmd=unused",
            "--user=unused",
            "--no-verify",
            "--source-format=edt",
            "--extension=One",
            "--report=unused",
        ] {
            assert!(
                parse(&[
                    "config",
                    "import",
                    flag,
                    "all-extensions",
                    "--db-path=local",
                    "bundle"
                ])
                .is_err(),
                "{flag}"
            );
        }
        assert!(
            parse(&[
                "config",
                "load",
                "--db-path=local",
                "--extension=One",
                "--extension=Two",
                "one.cfe"
            ])
            .is_err()
        );
        assert!(
            parse(&[
                "config",
                "load",
                "--db-path=local",
                "--extension=One",
                "--remote=local",
                "one.cfe"
            ])
            .is_err()
        );
    }

    #[test]
    fn generation_id_keeps_infobase_arguments_separate_from_database_login() {
        let Invocation::GenerationId(common) = parse(&[
            "config",
            "--user=infobase",
            "--password=",
            "generation-id",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=example",
            "--db-user=sql-login",
            "--db-pwd=sql-password",
        ])
        .unwrap() else {
            panic!("expected generation-id");
        };
        assert_eq!(common.user.as_deref(), Some("infobase"));
        assert_eq!(common.password.as_deref(), Some(""));
        assert_eq!(common.db_user.as_deref(), Some("sql-login"));
        assert_eq!(common.db_pwd.as_deref(), Some("sql-password"));
    }

    #[test]
    fn generation_id_never_ignores_a_remote_target_selector() {
        for option in [
            "--pid=123",
            "--remote=http://localhost",
            "--rac=unused-rac",
            "--ras-endpoint=localhost:1545",
            "--cluster-id=00000000-0000-4000-8000-000000000001",
            "--infobase-id=00000000-0000-4000-8000-000000000002",
        ] {
            assert!(
                matches!(
                    parse(&["config", "generation-id", "--db-path=local", option]),
                    Err(Refusal::UnsupportedServer(_))
                ),
                "{option}"
            );
        }
        for option in [
            "--extension=unused",
            "--sqlcmd=unused",
            "--report=unused",
            "--db-user=unused",
            "--db-pwd=unused",
        ] {
            assert!(
                matches!(
                    parse(&["config", "generation-id", "--db-path=local", option]),
                    Err(Refusal::UnsupportedOption { .. })
                ),
                "{option}"
            );
        }
    }

    #[test]
    fn extension_inventory_requires_exact_name_and_never_ignores_another_target() {
        let result = parse(&[
            "config",
            "extension",
            "info",
            "--db-path=local",
            "--name=Тест ",
        ]);
        assert!(matches!(result, Ok(Invocation::ExtensionQuery(_, Some(name))) if name == "Тест "));
        for args in [
            vec!["config", "extension", "info", "--name="],
            vec!["config", "extension", "list", "--name=E"],
            vec!["config", "extension", "list", "extra"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
        for option in [
            "--pid=12",
            "--remote=http://localhost",
            "--rac=unused",
            "--user=example",
            "--password=example",
            "--report=unused.json",
            "--sqlcmd=unused",
        ] {
            assert!(
                parse(&["config", "extension", "list", "--db-path=local", option]).is_err(),
                "{option}"
            );
        }
    }

    #[test]
    fn extension_update_parses_explicit_measured_properties_only() {
        let request = parse(&[
            "config",
            "extension",
            "update",
            "--db-path=local",
            "--name=E",
            "--active=no",
            "--safe-mode=yes",
            "--unsafe-action-protection=no",
            "--used-in-distributed-infobase=yes",
            "--security-profile-name=ТестПрофиль",
            "--scope=infobase",
        ])
        .unwrap();
        let Invocation::ExtensionUpdate(request) = request else {
            panic!("expected update")
        };
        assert_eq!(request.properties.active, Some(false));
        assert_eq!(request.properties.safe_mode, Some(true));
        assert_eq!(request.properties.unsafe_action_protection, Some(false));
        assert_eq!(request.properties.used_in_distributed_infobase, Some(true));
        assert_eq!(
            request.properties.security_profile_name.as_deref(),
            Some("ТестПрофиль")
        );
        assert_eq!(request.scope, Some(ExtensionScopeRequest::Infobase));
        assert!(
            parse(&[
                "config",
                "extension",
                "update",
                "--db-path=local",
                "--name=E"
            ])
            .is_err()
        );
        for option in [
            "--pid=1",
            "--remote=http://localhost",
            "--rac=unused",
            "--user=example",
            "--password=example",
            "--name=another",
            "--active=yes",
            "--safe-mode=maybe",
            "--scope=other",
            "--database-path=other",
            "--report=unused.json",
            "--sqlcmd=unused",
            "extra",
        ] {
            assert!(
                parse(&[
                    "config",
                    "extension",
                    "update",
                    "--db-path=local",
                    "--name=E",
                    "--active=no",
                    option
                ])
                .is_err(),
                "{option}"
            );
        }
    }

    #[test]
    fn unsupported_commands_are_refused_whatever_their_options() {
        assert!(matches!(
            parse(&[
                "config",
                "check",
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=b",
                "--force",
                "--extension=E",
            ]),
            Err(Refusal::UnsupportedOption { .. })
        ));
        assert!(matches!(
            parse(&[
                "create",
                "--dbms=MSSQLServer",
                "--db-name=b",
                "--locale=ru_RU",
                "--create-database",
                "--import=tree",
                "--apply",
                "--force",
            ]),
            Ok(Invocation::Create(CreateRequest { apply: true, .. }))
        ));
        assert!(matches!(
            parse(&[
                "create",
                "--dbms=PostgreSQL",
                "--db-server=localhost:5432",
                "--db-name=b",
                "--locale=ru_RU",
                "--create-database",
                "--import=tree",
                "--apply",
            ]),
            Ok(Invocation::Create(CreateRequest {
                create_database: true,
                date_offset: 2000,
                import_dir: Some(ref dir),
                apply: true,
                ..
            })) if dir == Path::new("tree")
        ));
        assert!(matches!(
            parse(&["create", "--dbms=PostgreSQL", "--apply"]),
            Err(Refusal::NativeMalformed(_))
        ));
        assert!(matches!(
            parse(&["create", "--db-path=new_ib", "--locale=en_US", "--create-database"]),
            Ok(Invocation::Create(CreateRequest {
                locale: Some(ref loc),
                create_database: true,
                ..
            })) if loc == "en_US"
        ));
        assert!(matches!(
            parse(&["create", "--db-path=new_ib", "--import=tree", "--apply"]),
            Ok(Invocation::Create(CreateRequest { apply: true, .. }))
        ));
        assert_eq!(
            parse(&["create", "--db-path=new_ib", "--restore=dump.dt"]),
            Err(Refusal::UnsupportedOption {
                option: "--restore".to_string(),
                command: "infobase create".to_string(),
            })
        );
        // load is served (#353): its file is the argument
        assert!(matches!(
            parse(&["config", "load", "--db-name=b", "--user=Админ", "a.cf"]),
            Ok(Invocation::Load(LoadRequest { path, .. })) if path == "a.cf"
        ));
        assert_eq!(
            parse(&["config", "export", "objects", "-r", "Catalog.A"]),
            Err(Refusal::MissingValue("out".to_string()))
        );
    }

    #[test]
    fn repair_modes_are_measured_and_remote_or_managed_selectors_refuse() {
        for mode in [
            &[][..],
            &["--commit"][..],
            &["--rollback"][..],
            &["--fix-metadata"][..],
            &["--commit", "--fix-metadata"][..],
            &["--rollback", "--fix-metadata"][..],
        ] {
            let mut args = vec!["config", "repair", "--db-path=local"];
            args.extend(mode.iter().copied());
            assert!(matches!(parse(&args), Ok(Invocation::Repair(_))));
        }
        assert!(matches!(
            parse(&[
                "config",
                "repair",
                "--db-path=local",
                "--commit",
                "--rollback"
            ]),
            Err(Refusal::Conflict { .. })
        ));
        for unsupported in [
            "--force",
            "--extension=E",
            "--user=u",
            "--password=p",
            "--remote=http://localhost",
            "--sqlcmd=unused",
        ] {
            assert!(
                parse(&["config", "repair", "--db-path=local", unsupported]).is_err(),
                "{unsupported}"
            );
        }
    }

    #[test]
    fn a_group_without_its_command_is_incomplete() {
        assert_eq!(parse(&[]), Err(Refusal::Incomplete { path: vec![] }));
        assert_eq!(
            parse(&["config"]),
            Err(Refusal::Incomplete {
                path: vec!["config"]
            })
        );
        assert_eq!(
            parse(&["config", "exprot", "out"]),
            Err(Refusal::Incomplete {
                path: vec!["config"]
            })
        );
        assert_eq!(parse(&["bogus"]), Err(Refusal::Incomplete { path: vec![] }));
    }

    #[test]
    fn help_and_version_win_anywhere() {
        for help in ["--help", "-h", "-?"] {
            assert_eq!(parse(&[help]), Ok(Invocation::Help));
            assert_eq!(parse(&["config", "export", help]), Ok(Invocation::Help));
            assert_eq!(parse(&["config", "apply", help]), Ok(Invocation::Help));
        }
        for version in ["--version", "-v"] {
            assert_eq!(parse(&[version]), Ok(Invocation::Version));
        }
    }

    #[test]
    fn a_directory_named_like_a_subcommand_needs_to_come_later() {
        // `export info` is the subcommand, as natively; an argument given
        // first keeps later words as arguments.
        assert!(matches!(
            parse(&["config", "export", "info"]),
            Ok(Invocation::ExportQuery(_))
        ));
        let request = export(&["config", "export", "--db-name=b", r".\info"]);
        assert_eq!(request.path, OsString::from(r".\info"));
    }

    #[test]
    fn the_ibcmd_rs_options_parse() {
        let request = export(&[
            "config",
            "export",
            "--db-name=b",
            "--report=r.json",
            "--sqlcmd=C:\\sql\\SQLCMD.EXE",
            "--settings=s.json",
            "--source-version=8.5.1",
            "--db-pwd-env=MY_PWD",
            "out",
        ]);
        assert_eq!(request.common.report, Some(PathBuf::from("r.json")));
        assert_eq!(
            request.common.sqlcmd,
            Some(PathBuf::from("C:\\sql\\SQLCMD.EXE"))
        );
        assert_eq!(request.common.settings, Some(PathBuf::from("s.json")));
        assert_eq!(
            request.common.source_version,
            Some(InfobaseConfigSourceVersion::V2_21)
        );
        assert_eq!(request.common.db_pwd_env.as_deref(), Some("MY_PWD"));
        let request = import(&["config", "import", "--settings=s.json", "--base-free", "t"]);
        assert!(request.base_free);
        assert_eq!(request.common.db_name, None);
    }

    fn apply(list: &[&str]) -> ApplyRequest {
        match parse(list) {
            Ok(Invocation::Apply(request)) => request,
            other => panic!("{list:?}: {other:?}"),
        }
    }

    #[test]
    fn the_native_apply_line_of_the_lab_scripts_parses() {
        // the lab README: `infobase config apply <common> --force --dynamic=disable`
        let request = apply(&[
            "config",
            "apply",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=ibcmd_rs_04_x",
            r"--data=F:\lab\ibdata\x",
            "--user=Администратор",
            "--force",
            "--dynamic=disable",
            "--session-terminate=disable",
        ]);
        assert_eq!(request.common.dbms.as_deref(), Some("MSSQLServer"));
        assert_eq!(request.common.db_name.as_deref(), Some("ibcmd_rs_04_x"));
        assert_eq!(request.common.data, Some(PathBuf::from(r"F:\lab\ibdata\x")));
        assert_eq!(request.common.user.as_deref(), Some("Администратор"));
        assert!(request.force);
        assert_eq!(request.dynamic, DynamicMode::Disable);
        assert_eq!(request.session_terminate, SessionTerminate::Disable);
    }

    #[test]
    fn apply_defaults_are_the_platforms_and_every_word_is_read() {
        // the help of 8.3.27.2214: `--dynamic` auto, `--session-terminate` disable
        let request = apply(&["config", "apply", "--db-name=b"]);
        assert!(!request.force);
        assert_eq!(request.dynamic, DynamicMode::Auto);
        assert_eq!(request.session_terminate, SessionTerminate::Disable);
        assert_eq!(request.session_terminate_message, None);
        assert_eq!(request.exclusivity, ExclusivityMode::Sql);
        assert_eq!(request.backup, BackupPolicy::None);
        for (word, mode) in [
            ("auto", DynamicMode::Auto),
            ("disable", DynamicMode::Disable),
            ("prompt", DynamicMode::Prompt),
            ("force", DynamicMode::Force),
        ] {
            let request = apply(&["config", "apply", &format!("--dynamic={word}")]);
            assert_eq!(request.dynamic, mode, "{word}");
            assert_eq!(request.dynamic.as_str(), word);
        }
        for (word, mode) in [
            ("disable", SessionTerminate::Disable),
            ("prompt", SessionTerminate::Prompt),
            ("force", SessionTerminate::Force),
        ] {
            let request = apply(&["config", "apply", "--session-terminate", word]);
            assert_eq!(request.session_terminate, mode, "{word}");
            assert_eq!(request.session_terminate.as_str(), word);
        }
        let request = apply(&[
            "config",
            "apply",
            "-F",
            "--session-terminate-message=Обновление конфигурации",
            "--exclusivity=assumed",
            "-u",
            "Админ",
            "-P",
            "",
            "--db-name=b",
        ]);
        assert!(request.force);
        assert_eq!(
            request.session_terminate_message.as_deref(),
            Some("Обновление конфигурации")
        );
        assert_eq!(request.exclusivity, ExclusivityMode::Assumed);
        assert_eq!(request.common.user.as_deref(), Some("Админ"));
        // the mode's options go anywhere after the mode; apply's after `apply`
        let request = apply(&["--db-name=b", "config", "apply", "--force"]);
        assert!(request.force);
        assert_eq!(
            parse(&["config", "--force", "apply", "--db-name=b"]),
            Err(Refusal::Parse("--force".to_string()))
        );
    }

    #[test]
    fn the_backup_options_are_the_own_applys() {
        // a file: the apply takes the backup itself
        let request = apply(&[
            "config",
            "apply",
            "--recovery-backup",
            r"F:\backups\before.bak",
        ]);
        assert_eq!(
            request.backup,
            BackupPolicy::File(PathBuf::from(r"F:\backups\before.bak"))
        );
        // the word alone: the operator has one
        assert_eq!(
            apply(&["config", "apply", "--i-have-a-backup"]).backup,
            BackupPolicy::Acknowledged
        );
        // both: the file wins, as it does in `mssql-config-apply`
        assert_eq!(
            apply(&[
                "config",
                "apply",
                "--i-have-a-backup",
                "--recovery-backup=x.bak"
            ])
            .backup,
            BackupPolicy::File(PathBuf::from("x.bak"))
        );
        // a file that is not named is a malformed line, not a backup
        assert_eq!(
            parse(&["config", "apply", "--recovery-backup="]),
            Err(Refusal::InvalidValue {
                option: "--recovery-backup".to_string(),
                value: String::new()
            })
        );
        assert!(matches!(
            parse(&["config", "apply", "--recovery-backup"]),
            Err(Refusal::MissingValue(_))
        ));
        // they belong to `apply`
        assert_eq!(
            parse(&["config", "export", "--i-have-a-backup", "dir"]),
            Err(Refusal::Parse("--i-have-a-backup".to_string()))
        );
    }

    #[test]
    fn apply_errors_are_worded_as_the_platform_does() {
        // measured on 8.3.27.2214, exit 2 each: the words are case-sensitive
        // and a missing word is a wrong one
        for list in [
            vec!["config", "apply", "--dynamic=bogus"],
            vec!["config", "apply", "--dynamic=AUTO"],
            vec!["config", "apply", "--dynamic="],
            vec!["config", "apply", "-F", "--dynamic=bogus"],
            vec!["config", "apply", "--db-name=b", "--dynamic"],
        ] {
            assert_eq!(
                parse(&list),
                Err(Refusal::BadValue("dynamic".to_string())),
                "{list:?}"
            );
        }
        for list in [
            vec!["config", "apply", "--session-terminate=bogus"],
            vec!["config", "apply", "--session-terminate"],
        ] {
            assert_eq!(
                parse(&list),
                Err(Refusal::BadValue("session-terminate".to_string())),
                "{list:?}"
            );
        }
        assert_eq!(
            parse(&["config", "apply", "--force=yes"]),
            Err(Refusal::Parse("force".to_string()))
        );
        assert_eq!(
            parse(&["config", "apply", "--bogus"]),
            Err(Refusal::Parse("--bogus".to_string()))
        );
        // an option of another command is unknown here
        assert_eq!(
            parse(&["config", "apply", "--threads=4"]),
            Err(Refusal::Parse("--threads=4".to_string()))
        );
        // a stray argument is ignored, as the platform ignores it
        let request = apply(&["config", "apply", "--db-name=b", "stray"]);
        assert_eq!(request.common.db_name.as_deref(), Some("b"));
        assert_eq!(
            parse(&["config", "apply", "--exclusivity=maybe"]),
            Err(Refusal::InvalidValue {
                option: "--exclusivity".to_string(),
                value: "maybe".to_string()
            })
        );
        // the connection is checked as for export and import
        assert_eq!(
            parse(&["config", "apply", "--dbms=Foo"]),
            Err(Refusal::UnknownDbms("Foo".to_string()))
        );
        assert_eq!(
            parse(&["config", "apply", "--dbms=IBMDB2"]),
            Err(Refusal::UnsupportedDbms("IBMDB2".to_string()))
        );
        // a file infobase is parsed; `super::run_infobase` refuses to apply it
        let request = apply(&["config", "apply", "--db-path=C:\\ib"]);
        assert_eq!(request.common.db_path, Some(PathBuf::from("C:\\ib")));
    }

    #[test]
    fn what_apply_does_not_serve_is_named() {
        // `--dynamic=force` is served now: it parses, with the other words, and the apply judges the stage
        assert_eq!(
            apply(&["config", "apply", "--dynamic=force"]).dynamic,
            DynamicMode::Force
        );
        for list in [
            vec!["config", "apply", "--extension=E"],
            vec!["config", "apply", "--extension", "E"],
            vec!["config", "apply", "-e", "E"],
        ] {
            assert_eq!(apply(&list).common.extension.as_deref(), Some("E"));
        }
        for option in ["--pid=12", "--remote=http://host:1545"] {
            assert!(
                matches!(
                    parse(&["config", "apply", option]),
                    Err(Refusal::UnsupportedServer(_))
                ),
                "{option}"
            );
        }
        match parse(&["config", "apply", "--sqlcmd=C:\\sql\\SQLCMD.EXE"]) {
            Err(Refusal::Unsupported(message)) => {
                assert!(message.contains("`--sqlcmd`"), "{message}");
                assert!(message.contains("встроенный клиент"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn save_takes_one_file_and_db() {
        match parse(&[
            "config",
            "save",
            "--dbms=MSSQLServer",
            "--db-name=b",
            "--db",
            "--user=Админ",
            "out.cf",
        ]) {
            Ok(Invocation::Save(request)) => {
                assert!(request.database_configuration);
                assert_eq!(request.path, OsString::from("out.cf"));
                assert_eq!(request.common.db_name.as_deref(), Some("b"));
                assert_eq!(request.common.user.as_deref(), Some("Админ"));
            }
            other => panic!("{other:?}"),
        }
        match parse(&["config", "save", "--db-name=b", "out.cf"]) {
            Ok(Invocation::Save(request)) => assert!(!request.database_configuration),
            other => panic!("{other:?}"),
        }
        // `--db` is `save`'s own: before the command it is not known yet
        assert_eq!(
            parse(&["config", "--db", "save", "out.cf"]),
            Err(Refusal::Parse("--db".to_string()))
        );
        // a flag takes no value; the platform names it without the dashes
        assert_eq!(
            parse(&["config", "save", "--db=yes", "out.cf"]),
            Err(Refusal::Parse("db".to_string()))
        );
        // export's options are not save's
        assert_eq!(
            parse(&["config", "save", "--force", "out.cf"]),
            Err(Refusal::Parse("--force".to_string()))
        );
        for option in [vec!["--extension=E"], vec!["-e", "E"]] {
            let mut list = vec!["config", "save", "--db-name=b"];
            list.extend(option.iter().copied());
            list.push("out.cfe");
            let Invocation::Save(request) = parse(&list).unwrap() else {
                panic!("expected named save")
            };
            assert_eq!(request.common.extension.as_deref(), Some("E"));
        }
        for option in ["--user=admin", "--remote=localhost", "--sqlcmd=unused"] {
            assert!(
                parse(&[
                    "config",
                    "save",
                    "--db-name=b",
                    "--extension=E",
                    option,
                    "out.cfe"
                ])
                .is_err()
            );
        }
        let Invocation::Save(request) = parse(&[
            "config",
            "save",
            "--db-name=b",
            "--extension=E",
            "--report=receipt.json",
            "out.cfe",
        ])
        .unwrap() else {
            panic!("expected named save with a report")
        };
        assert_eq!(
            request.common.report.as_deref(),
            Some(std::path::Path::new("receipt.json"))
        );
        assert_eq!(
            parse(&["config", "save", "--db-name=b"]),
            Err(Refusal::MissingValue(
                "путь к файлу конфигурации".to_string()
            ))
        );
        assert_eq!(
            parse(&["config", "save", "--db-name=b", "a.cf", "b.cf"]),
            Err(Refusal::Parse("b.cf".to_string()))
        );
        assert!(matches!(
            parse(&["config", "save", "--remote=http://host:1545", "a.cf"]),
            Err(Refusal::UnsupportedServer(_))
        ));
    }

    #[test]
    fn trust_server_certificate_flag_is_parsed_for_mssql_commands() {
        match parse(&[
            "config",
            "export",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=demo",
            "--trust-server-certificate",
            "out",
        ]) {
            Ok(Invocation::Export(request)) => {
                assert!(request.common.trust_server_certificate);
            }
            other => panic!("{other:?}"),
        }
        match parse(&[
            "config",
            "import",
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--db-name=demo",
            "src",
        ]) {
            Ok(Invocation::Import(request)) => {
                assert!(!request.common.trust_server_certificate);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            parse(&[
                "config",
                "export",
                "--dbms=MSSQLServer",
                "--db-name=demo",
                "--trust-server-certificate=true",
                "out",
            ]),
            Err(Refusal::Parse("trust-server-certificate".to_string()))
        );
        for flag in [
            "--trust-server-certificate",
            "--sqlcmd-trust-cert",
            "--trust-cert",
        ] {
            match parse(&[
                "config",
                "generation-id",
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=demo",
                flag,
            ]) {
                Ok(Invocation::GenerationId(common)) => assert!(common.trust_server_certificate),
                other => panic!("{flag}: {other:?}"),
            }
            match parse(&[
                "config",
                "extension",
                "list",
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=demo",
                flag,
            ]) {
                Ok(Invocation::ExtensionQuery(common, None)) => {
                    assert!(common.trust_server_certificate);
                }
                other => panic!("{flag}: {other:?}"),
            }
            match parse(&[
                "config",
                "extension",
                "update",
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=demo",
                "--name=ExtA",
                "--active=yes",
                flag,
            ]) {
                Ok(Invocation::ExtensionUpdate(req)) => {
                    assert!(req.common.trust_server_certificate);
                }
                other => panic!("{flag}: {other:?}"),
            }
            match parse(&[
                "config",
                "apply",
                "--dbms=MSSQLServer",
                "--db-server=localhost",
                "--db-name=demo",
                flag,
            ]) {
                Ok(Invocation::Apply(req)) => assert!(req.common.trust_server_certificate),
                other => panic!("{flag}: {other:?}"),
            }
        }
    }

    #[test]
    fn direct_edt_import_flags_are_parsed_and_validated() {
        match parse(&[
            "config",
            "import",
            "--db-path=ib",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.20",
            "proj",
        ]) {
            Ok(Invocation::Import(request)) => {
                assert_eq!(request.source_format, ImportSourceFormat::Edt);
                assert_eq!(
                    request.source_profile.as_deref(),
                    Some("edt-2025.2.3-xml-2.20")
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            parse(&[
                "config",
                "import",
                "--db-path=ib",
                "--source-format=edt",
                "proj",
            ]),
            Err(Refusal::MissingValue("source-profile".to_string()))
        );
        assert!(matches!(
            parse(&[
                "config",
                "import",
                "--db-path=ib",
                "--source-profile=edt-2025.2.3-xml-2.20",
                "proj",
            ]),
            Err(Refusal::NativeMalformed(_))
        ));
        assert_eq!(
            parse(&[
                "config",
                "import",
                "--db-path=ib",
                "--source-format=yaml",
                "proj",
            ]),
            Err(Refusal::InvalidValue {
                option: "--source-format".to_string(),
                value: "yaml".to_string(),
            })
        );
        assert!(matches!(
            parse(&[
                "config",
                "import",
                "--dbms=MSSQLServer",
                "--db-name=demo",
                "--extension=Ext",
                "--source-format=edt",
                "--source-profile=edt-2025.2.3-xml-2.20",
                "proj",
            ]),
            Err(Refusal::Unsupported(_))
        ));
        match parse(&[
            "create",
            "--db-path=new_ib",
            "--import=proj",
            "--source-format=edt",
            "--source-profile=edt-2025.2.3-xml-2.21",
        ]) {
            Ok(Invocation::Create(request)) => {
                assert_eq!(request.source_format, ImportSourceFormat::Edt);
                assert_eq!(
                    request.source_profile.as_deref(),
                    Some("edt-2025.2.3-xml-2.21")
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            parse(&[
                "create",
                "--db-path=new_ib",
                "--source-format=edt",
                "--source-profile=edt-2025.2.3-xml-2.21",
            ]),
            Err(Refusal::NativeMalformed(_))
        ));
    }
}
