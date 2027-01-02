//! Drop-in `ibcmd`: the platform ibcmd's command line, so that scripts
//! written for it run against ibcmd-rs renamed to `ibcmd`.
//!
//! - `infobase config export` and `infobase config import` are served
//!   (`crate::infobase`), for Microsoft SQL Server infobases, and so is
//!   `infobase config import files` (the partial import of listed files,
//!   `crate::mssql::files_stage`, Untru/ibcmd-rs#363);
//! - `infobase config apply` is served by the own exclusive apply
//!   (`crate::mssql_config_apply`, [`apply`]): it moves the staged
//!   configuration into the active one, refuses what needs a restructuring
//!   (`требуется штатный config apply: ...`) and what a connected session
//!   keeps from an exclusive lock; `--dynamic=force` is served by the dynamic
//!   apply (`crate::mssql_config_apply::dynamic`), which publishes a small
//!   stage as a generation while sessions stay connected;
//! - `infobase config save [--db] <file>` writes the configuration's rows as
//!   a `.cf` (`crate::infobase::save_config`, Untru/ibcmd-rs#352);
//! - every other native mode, command and option is recognized and refused
//!   by name with exit code 1 (`Команда `infobase config check` не
//!   поддерживается в этой версии ibcmd-rs (планируется в следующих)`);
//!   the platform is never launched in its place.
//!
//! Output follows the platform's: `[INFO] ...` lines on stdout when an
//! operation starts and when it succeeds, `[ERROR] ...` lines on stderr when
//! it fails, a bare line on stderr for a refused command line (the list of
//! commands for an incomplete one goes to stdout, as natively). The JSON
//! report is written only to `--report <file>`. Exit codes are the
//! platform's (measured on 8.3.27.2214): 0 success, 2 a malformed or
//! incomplete command line, -1 a failed operation (255 to a POSIX shell).
//! 1 is ibcmd-rs's own: a mode, command, option or DBMS this version does
//! not serve, which the platform would have run (the platform itself exits
//! 1 for `config apply` only when its metadata check finds errors).

pub mod apply;
mod check;
mod create_apply;
mod data_separation;
mod export_queries;
mod extension;
pub(crate) mod extension_bundle;
pub(crate) mod extension_bundle_import;
mod extension_delete;
pub mod extension_first_install;
pub(crate) mod extension_output;
pub(crate) mod extension_query;
pub(crate) mod extension_save;
mod extension_update;
mod external_package;
mod file_apply;
mod file_export;
mod first_profile;
pub(crate) use first_profile::{configured_file_platform, named_file_platform, named_platform};
mod generation_id;
pub mod help;
mod import_out;
pub mod parse;
mod postgres_apply;
mod postgres_extension_export;
mod protected_report;
mod repair;
mod reset;
pub(crate) mod xml_archive;

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use ibcmd_dump::mssql_dump::{EXPORT_LOCK_WARNING, incremental::IncrementalExportSummary};
use serde::Serialize;

use crate::cli::{
    InfobaseConfigExportArgs, InfobaseConfigImportArgs, InfobaseConfigLoadArgs,
    InfobaseConfigSaveArgs, InfobaseImportStageMode, InfobaseImportVerify,
};
use crate::infobase::OutputDirectoryNotEmpty;
pub use parse::{
    ApplyRequest, Common, CreateRequest, ExportRequest, ImportFilesRequest, ImportRequest,
    ImportSourceFormat, Invocation, LoadRequest, Refusal, SaveRequest,
};
pub(crate) use postgres_extension_export::export as export_postgres_extension;

const PLANNED: &str = "не поддерживается в этой версии ibcmd-rs (планируется в следующих)";

/// Exit code of what this version does not serve (no platform equivalent).
pub const EXIT_UNSUPPORTED: i32 = 1;
/// Exit code of a malformed or incomplete command line, as the platform's.
pub const EXIT_MALFORMED: i32 = 2;
/// Exit code of a failed operation, as the platform's: -1, which Windows
/// shows as -1 (`%ERRORLEVEL%`, `$LASTEXITCODE`) and a POSIX shell as 255.
pub const EXIT_FAILED: i32 = -1;

/// The exit code of a refused command line: the platform's for a line it
/// would refuse too, ibcmd-rs's own for one the platform would run.
pub fn refusal_exit_code(refusal: &Refusal) -> i32 {
    match refusal {
        Refusal::NativeMalformed(_)
        | Refusal::Parse(_)
        | Refusal::MissingValue(_)
        | Refusal::Incomplete { .. }
        | Refusal::UnknownDbms(_)
        | Refusal::InvalidValue { .. }
        | Refusal::BadValue(_)
        | Refusal::Conflict { .. } => EXIT_MALFORMED,
        Refusal::UnsupportedCommand(_)
        | Refusal::UnsupportedOption { .. }
        | Refusal::UnsupportedServer(_)
        | Refusal::UnsupportedDbms(_)
        | Refusal::ImportArchive(_)
        | Refusal::Unsupported(_) => EXIT_UNSUPPORTED,
    }
}

/// The name the program was started as (`ibcmd` once renamed), for the
/// usage lines of the help.
pub fn program_name() -> String {
    std::env::args_os()
        .next()
        .and_then(|path| {
            Path::new(&path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "ibcmd".to_string())
}

/// Check the selector before extraction. Full imports can publish an object
/// generation, but even an all-skipped partial import requires classic storage.
fn preflight_file_import(common: &Common, partial: bool) -> ibcmd_filedb::Result<()> {
    if common.extension.is_none()
        && let Some(path) = common.db_path.as_deref()
        && let Ok(mut db) = ibcmd_filedb::FileDb::open(path)
    {
        let storage = db.configuration_storage()?;
        if partial || matches!(storage, ibcmd_filedb::ConfigStorage::FutureObjects(_)) {
            storage.require_classic_operation("Частичная загрузка файлов")?;
        }
    }
    Ok(())
}

/// `ibcmd infobase ...`: returns the exit code.
pub fn run_infobase(args: &[OsString]) -> i32 {
    #[cfg(feature = "platform-oracle")]
    if let Some(code) = oracle::run(args) {
        return finish(code);
    }
    let code = match parse::parse_infobase(args) {
        Ok(Invocation::Help) => {
            print!("{}", help::overview(&program_name()));
            0
        }
        Ok(Invocation::Version) => {
            println!("ibcmd-rs {}", env!("CARGO_PKG_VERSION"));
            0
        }
        // Route the own supported PostgreSQL commands explicitly. A refusal
        // never launches an external implementation.
        Ok(Invocation::Apply(request)) if postgres_apply::requested(&request.common) => {
            postgres_apply::run(request)
        }
        Ok(Invocation::Create(request)) => run_create(request),
        Ok(Invocation::Export(request)) => run_export(request),
        Ok(Invocation::ExportFile(request)) => file_export::run(request),
        Ok(Invocation::ExportAllExtensions(request)) => extension_bundle::run(request),
        Ok(Invocation::ImportAllExtensions(request)) => extension_bundle_import::run_all(request),
        Ok(Invocation::ExportQuery(request)) => export_queries::run(request),
        Ok(Invocation::GenerationId(common)) => generation_id::run(common),
        Ok(Invocation::DataSeparationList(common)) => data_separation::run(common),
        Ok(Invocation::Check(common)) => check::run(common),
        Ok(Invocation::ExtensionQuery(common, name)) => extension_query::run(common, name),
        Ok(Invocation::ExtensionUpdate(request)) => extension_update::run(request),
        Ok(Invocation::ExtensionDelete(common, name)) => extension_delete::run(common, name),
        Ok(Invocation::Import(request)) => run_import(request),
        Ok(Invocation::ImportOut(request))
            if external_package::is_external_output(&request.output) =>
        {
            external_package::run(request)
        }
        Ok(Invocation::ImportOut(request)) => import_out::run(request),
        // Ordinary first File apply uses its own descriptor-bound executor.
        Ok(Invocation::Apply(request)) if request.common.db_path.is_some() => {
            file_apply::run(request)
        }
        Ok(Invocation::ImportFiles(request)) => run_import_files(request),
        Ok(Invocation::Apply(request)) => apply::run(request),
        Ok(Invocation::Save(request)) => run_save(request),
        Ok(Invocation::Load(request)) => run_load(request),
        Ok(Invocation::Reset(common)) => reset::run(common),
        Ok(Invocation::Repair(common)) => repair::run(common),
        Err(refusal) => {
            print_refusal(&refusal, &program_name());
            refusal_exit_code(&refusal)
        }
    };
    finish(code)
}

fn is_postgres(common: &parse::Common) -> bool {
    common
        .dbms
        .as_deref()
        .is_some_and(crate::infobase::is_postgres)
}

/// `ibcmd server ...` and the platform's other modes: refused.
pub fn run_other_mode(mode: &str) -> i32 {
    eprintln!("{}", unsupported_mode_message(mode));
    finish(EXIT_UNSUPPORTED)
}

/// `ibcmd help [MODE]`: the platform's help mode for its modes, this
/// program's own help for its research commands.
pub fn run_help(args: &[OsString]) -> i32 {
    let program = program_name();
    let Some(first) = args.first() else {
        print!("{}", help::overview(&program));
        return finish(0);
    };
    let name = first.to_string_lossy().into_owned();
    if name == "infobase" {
        let page = if args.len() == 1 {
            help::infobase_help(&program)
        } else {
            help::overview(&program)
        };
        print!("{page}");
        return finish(0);
    }
    if parse::OTHER_MODES.iter().any(|(mode, _)| *mode == name) {
        return run_other_mode(&name);
    }
    use clap::Parser;
    match crate::cli::Cli::try_parse_from([program.as_str(), name.as_str(), "--help"]) {
        Err(error) if !matches!(error.kind(), clap::error::ErrorKind::InvalidSubcommand) => {
            let _ = error.print();
            finish(0)
        }
        _ => {
            eprintln!(
                "Неизвестный режим: {name}. Список режимов: {program} help; команды ibcmd-rs: {program} --help"
            );
            finish(EXIT_MALFORMED)
        }
    }
}

pub fn unsupported_mode_message(mode: &str) -> String {
    format!("Режим `{mode}` {PLANNED}")
}

/// The message of a refused command line, and whether it goes to stdout
/// (the platform prints the list of an incomplete command there).
pub fn refusal_message(refusal: &Refusal, program: &str) -> (String, bool) {
    let message = match refusal {
        Refusal::NativeMalformed(message) => message.clone(),
        Refusal::Parse(argument) => format!("Ошибка разбора параметра: {argument}"),
        Refusal::MissingValue(name) => format!("Не указано значение параметра: {name}"),
        Refusal::Incomplete { path } => return (incomplete_message(path, program), true),
        Refusal::UnsupportedCommand(command) => format!("Команда `{command}` {PLANNED}"),
        Refusal::UnsupportedOption { option, command } => {
            format!("Параметр `{option}` команды `{command}` {PLANNED}")
        }
        Refusal::UnsupportedServer(option) => {
            format!("Параметр `{option}` (работа через автономный сервер) {PLANNED}")
        }
        Refusal::UnsupportedDbms(dbms) => format!(
            "СУБД `{dbms}` не поддерживается в этой версии ibcmd-rs: поддерживаются MSSQLServer и PostgreSQL"
        ),
        Refusal::UnknownDbms(dbms) => format!("Указанный тип СУБД не поддерживается: '{dbms}'"),
        Refusal::ImportArchive(path) => format!(
            "Импорт конфигурации из архива ({}) {PLANNED}",
            path.display()
        ),
        Refusal::InvalidValue { option, value } => {
            format!("Недопустимое значение параметра {option}: {value}")
        }
        Refusal::BadValue(name) => format!("Некорректное значение параметра: {name}"),
        Refusal::Conflict { first, second } => {
            format!("Параметры {first} и {second} нельзя указывать вместе")
        }
        Refusal::Unsupported(message) => message.clone(),
    };
    (message, false)
}

fn print_refusal(refusal: &Refusal, program: &str) {
    match refusal_message(refusal, program) {
        (message, true) => println!("{message}"),
        (message, false) => eprintln!("{message}"),
    }
}

/// `Указана неполная команда, возможно Вы имели ввиду:` and the commands
/// under the one given, as the platform lists them.
fn incomplete_message(path: &[&str], program: &str) -> String {
    let node = parse::node_at(path).unwrap_or(&parse::INFOBASE);
    let prefix = std::iter::once(program)
        .chain(std::iter::once("infobase"))
        .chain(path.iter().copied())
        .collect::<Vec<_>>()
        .join(" ");
    let width = node
        .children
        .iter()
        .map(|child| child.name.chars().count())
        .max()
        .unwrap_or(0)
        + 4;
    let mut out = String::from("Указана неполная команда, возможно Вы имели ввиду:\n");
    for (index, child) in node.children.iter().enumerate() {
        let lead = if index == 0 {
            prefix.clone()
        } else {
            " ".repeat(prefix.chars().count())
        };
        let padding = width - child.name.chars().count();
        out.push_str(&format!(
            "\n\t{lead} {}{}- {}",
            child.name,
            " ".repeat(padding),
            child.summary
        ));
    }
    out
}

fn finish(code: i32) -> i32 {
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    code
}

/// `-W`: the database password is the first line of STDIN.
fn read_requested_password(common: &mut Common) -> Result<(), String> {
    if !common.request_db_pwd {
        return Ok(());
    }
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|error| format!("не удалось прочитать пароль из STDIN: {error}"))?;
    common.db_pwd = Some(line.trim_end_matches(['\r', '\n']).to_string());
    Ok(())
}

/// Where an import leaves its scripts and its bulk rows file: `--temp`
/// (relative to `--data`), else `<--data>/temp`, where the platform keeps
/// its own temporary files, else the system's temporary directory.
pub fn scratch_dir(common: &Common) -> PathBuf {
    match (&common.temp, &common.data) {
        (Some(temp), Some(data)) if temp.is_relative() => data.join(temp),
        (Some(temp), _) => temp.clone(),
        (None, Some(data)) => data.join("temp"),
        (None, None) => std::env::temp_dir(),
    }
    .join("ibcmd-rs")
}

fn file_part(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// The platform spells a named instance `server/instance` (the example of
/// its own help); SQL Server's tools read `server\instance`. A server name
/// holds no `/` otherwise, and `lpc:` and the like pass as they are.
pub fn sql_server_name(value: &str) -> String {
    value.replace('/', "\\")
}

pub fn export_args(request: &ExportRequest) -> InfobaseConfigExportArgs {
    let common = &request.common;
    InfobaseConfigExportArgs {
        chart_series_names: request.chart_series_names,
        settings: common.settings.clone(),
        native_config: common.native_config.clone(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.clone(),
        dbms: common.dbms.clone(),
        db_server: common.db_server.as_deref().map(sql_server_name),
        db_name: common.db_name.clone(),
        db_user: common.db_user.clone(),
        db_pwd: common.db_pwd.clone(),
        db_pwd_env: common
            .db_pwd_env
            .clone()
            .unwrap_or_else(|| "IBCMD_DB_PSW".to_string()),
        user: common.user.clone(),
        password: common.password.clone(),
        password_env: "IBCMD_USER_PSW".to_string(),
        // the built-in SQL Server client, unless `--sqlcmd` asks for sqlcmd.exe
        sqlcmd: common.sqlcmd.clone(),
        trust_server_certificate: common.trust_server_certificate,
        extension: request.extension.clone(),
        overwrite: false,
        count_files: common.report.is_some(),
        output_dir: PathBuf::from(&request.path),
        base: request.base.clone(),
        sync: request.sync,
    }
}

pub fn import_args(request: &ImportRequest) -> InfobaseConfigImportArgs {
    let common = &request.common;
    let script = scratch_dir(common).join(format!(
        "{}_import.sql",
        file_part(common.db_name.as_deref().unwrap_or("import"))
    ));
    InfobaseConfigImportArgs {
        settings: common.settings.clone(),
        native_config: common.native_config.clone(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.clone(),
        dbms: common.dbms.clone(),
        db_server: common.db_server.as_deref().map(sql_server_name),
        db_name: common.db_name.clone(),
        db_user: common.db_user.clone(),
        db_pwd: common.db_pwd.clone(),
        db_pwd_env: common
            .db_pwd_env
            .clone()
            .unwrap_or_else(|| "IBCMD_DB_PSW".to_string()),
        user: common.user.clone(),
        password: common.password.clone(),
        password_env: "IBCMD_USER_PSW".to_string(),
        // the built-in SQL Server client, unless `--sqlcmd` asks for sqlcmd.exe
        sqlcmd: common.sqlcmd.clone(),
        trust_server_certificate: common.trust_server_certificate,
        // An import replaces the saved configuration, as the platform's does.
        replace_config_save: true,
        allow_non_lab: true,
        batch_size: None,
        path_prefix: Vec::new(),
        files: Vec::new(),
        native_files: None,
        script_output: Some(script),
        stage_mode: if request.base_free {
            InfobaseImportStageMode::BaseFree
        } else {
            InfobaseImportStageMode::Auto
        },
        verify: if request.no_verify {
            InfobaseImportVerify::Off
        } else if request.verify {
            InfobaseImportVerify::On
        } else {
            InfobaseImportVerify::Auto
        },
        edt_source_profile: (request.source_format == ImportSourceFormat::Edt)
            .then(|| request.source_profile.clone())
            .flatten(),
        source_dir: PathBuf::from(&request.path),
    }
}

/// The import of `import files`: the patch import of the directory, limited
/// to the rows of the listed files.
pub fn import_files_args(request: &ImportFilesRequest) -> InfobaseConfigImportArgs {
    let mut args = import_args(&ImportRequest {
        common: request.common.clone(),
        threads: request.threads,
        base_free: false,
        verify: request.verify,
        no_verify: request.no_check,
        source_format: ImportSourceFormat::Xml,
        source_profile: None,
        path: request.base_dir.clone().into_os_string(),
    });
    args.stage_mode = InfobaseImportStageMode::Patch;
    args.files = request.files.clone();
    args.native_files = Some(request.partial);
    args
}

pub fn save_args(request: &SaveRequest) -> InfobaseConfigSaveArgs {
    let common = &request.common;
    InfobaseConfigSaveArgs {
        settings: common.settings.clone(),
        native_config: common.native_config.clone(),
        db_path: common.db_path.clone(),
        dbms: common.dbms.clone(),
        db_server: common.db_server.as_deref().map(sql_server_name),
        db_name: common.db_name.clone(),
        db_user: common.db_user.clone(),
        db_pwd: common.db_pwd.clone(),
        db_pwd_env: common
            .db_pwd_env
            .clone()
            .unwrap_or_else(|| "IBCMD_DB_PSW".to_string()),
        sqlcmd: common.sqlcmd.clone(),
        trust_server_certificate: common.trust_server_certificate,
        database_configuration: request.database_configuration,
        // Saving to a file that exists replaces it, as saving a file does;
        // the old one stays whole until the new one is complete. The
        // platform's own behaviour here is not measured.
        overwrite: true,
        output: PathBuf::from(&request.path),
    }
}

/// The failure a `--report` file records.
#[derive(Serialize)]
struct FailureReport<'a> {
    operation: &'a str,
    ok: bool,
    error: String,
}

fn write_json(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    use anyhow::Context;
    let json = serde_json::to_string_pretty(value)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    std::fs::write(path, json)
        .with_context(|| format!("failed to write the report {}", path.display()))
}

/// One operation with the platform's messages around it.
#[derive(Clone, Copy)]
struct Operation {
    /// `infobase config export`, for the report.
    command: &'static str,
    /// `Экспорт конфигурации в XML`.
    title: &'static str,
    /// The participle that agrees with the title: `завершен` or `завершено`.
    ended: &'static str,
}

impl Operation {
    fn start(&self) {
        println!("[INFO] {}...", self.title);
        let _ = std::io::stdout().flush();
    }

    fn succeed(&self, report: Option<&Path>, value: &impl Serialize) -> i32 {
        self.succeed_with_suffix(report, value, "")
    }

    fn succeed_with_suffix(
        &self,
        report: Option<&Path>,
        value: &impl Serialize,
        suffix: impl std::fmt::Display,
    ) -> i32 {
        if let Some(path) = report
            && let Err(error) = write_json(path, value)
        {
            return self.fail_with(&format!("{error:#}"), None);
        }
        println!("[INFO] {} успешно {}{suffix}", self.title, self.ended);
        0
    }

    fn print_failure(&self, message: &str) {
        for line in message.lines() {
            eprintln!("[ERROR] {line}");
        }
        eprintln!(
            "[ERROR] {} {} с ошибкой",
            self.title,
            self.ended.trim_end_matches('.')
        );
    }

    fn print_refusal(&self, message: &str) {
        for line in message.lines() {
            eprintln!("[ERROR] {line}");
        }
    }

    fn fail_with(&self, message: &str, report: Option<&Path>) -> i32 {
        self.print_failure(message);
        self.record_failure(message, report);
        EXIT_FAILED
    }

    /// The operation is not carried out because this version does not serve
    /// what it needs: the reason alone, exit 1.
    fn refuse_with(&self, message: &str, report: Option<&Path>) -> i32 {
        self.print_refusal(message);
        self.record_failure(message, report);
        EXIT_UNSUPPORTED
    }

    fn record_failure(&self, message: &str, report: Option<&Path>) {
        crate::error_report::record_error(Some(self.command), message);
        if let Some(path) = report {
            let failure = FailureReport {
                operation: self.command,
                ok: false,
                error: message.to_string(),
            };
            if let Err(error) = write_json(path, &failure) {
                eprintln!("[ERROR] {error:#}");
            }
        }
    }
}

const CREATE: Operation = Operation {
    command: "infobase create",
    title: "Создание информационной базы",
    ended: "завершено",
};

const EXPORT: Operation = Operation {
    command: "infobase config export",
    title: "Экспорт конфигурации в XML",
    ended: "завершен",
};

const IMPORT: Operation = Operation {
    command: "infobase config import",
    title: "Импорт конфигурации из XML",
    ended: "завершен",
};

const IMPORT_EDT: Operation = Operation {
    command: "infobase config import",
    title: "Импорт конфигурации из EDT",
    ended: "завершен",
};

/// The platform's own lines of `import files` (8.3.27 and 8.5, recorded in
/// `docs/import/evidence/419/add85-vs-native.json` and
/// `native-partial-rem-refusal.json`): `[INFO] Импорт файлов конфигурации из
/// XML...`, `... успешно завершен`, `... завершен с ошибкой`.
const IMPORT_FILES: Operation = Operation {
    command: "infobase config import files",
    title: "Импорт файлов конфигурации из XML",
    ended: "завершен",
};

const APPLY: Operation = Operation {
    command: "infobase config apply",
    title: "Обновление конфигурации базы данных",
    ended: "завершено",
};

const SAVE: Operation = Operation {
    command: "infobase config save",
    title: "Сохранение конфигурации в файл",
    ended: "завершено",
};

pub fn create_args(request: &CreateRequest) -> crate::infobase_create::InfobaseCreateArgs {
    let common = &request.common;
    let script = scratch_dir(common).join(format!(
        "{}_create_import.sql",
        file_part(common.db_name.as_deref().unwrap_or("create"))
    ));
    crate::infobase_create::InfobaseCreateArgs {
        settings: common.settings.clone(),
        native_config: common.native_config.clone(),
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.clone(),
        dbms: common.dbms.clone(),
        db_server: common.db_server.as_deref().map(sql_server_name),
        db_name: common.db_name.clone(),
        db_user: common.db_user.clone(),
        db_pwd: common.db_pwd.clone(),
        db_pwd_env: common
            .db_pwd_env
            .clone()
            .unwrap_or_else(|| "IBCMD_DB_PSW".to_string()),
        sqlcmd: common.sqlcmd.clone(),
        trust_server_certificate: common.trust_server_certificate,
        locale: request.locale.clone(),
        date_offset: request.date_offset,
        create_database: request.create_database,
        import_dir: request.import_dir.clone(),
        edt_source_profile: (request.source_format == ImportSourceFormat::Edt)
            .then(|| request.source_profile.clone())
            .flatten(),
        load_cf: request.load_cf.clone(),
        verify: if request.no_verify {
            InfobaseImportVerify::Off
        } else if request.verify {
            InfobaseImportVerify::On
        } else {
            InfobaseImportVerify::Auto
        },
        script_output: Some(script),
    }
}

fn run_create(mut request: CreateRequest) -> i32 {
    let report = request.common.report.clone();
    if let Err(message) = read_requested_password(&mut request.common) {
        CREATE.start();
        return CREATE.fail_with(&message, report.as_deref());
    }
    crate::mssql_dump::model_export::set_quiet_summaries(
        std::env::var_os("IBCMD_RS_VERBOSE").is_none_or(|value| value != "1"),
    );
    CREATE.start();
    if request.apply
        && let Err(error) = create_apply::preflight(&request.common)
    {
        return CREATE.refuse_with(&format!("{error:#}"), report.as_deref());
    }
    let cli_platform = request.common.platform;
    if request.apply {
        if let Err(error) = create_apply::bind_sql_target(&mut request.common) {
            return CREATE.fail_with(&format!("{error:#}"), report.as_deref());
        }
        match first_profile::for_create(&request.common) {
            Ok(Some(platform)) => request.common.platform = Some(platform),
            Ok(None) => {}
            Err(error) => return CREATE.fail_with(&format!("{error:#}"), report.as_deref()),
        }
    }
    let mut args = create_args(&request);
    // Keep the bound build for apply. File import resolves configured targets
    // itself, so a JSON build must not masquerade as a CLI override of its XML.
    if request.apply
        && args.db_path.is_some()
        && args.import_dir.is_some()
        && args.source_version.is_none()
    {
        args.platform = cli_platform;
    }
    match crate::infobase_create::create_with_apply_preflight(&args, request.apply) {
        Ok(value) if request.apply => create_apply::finish(&request, value),
        Ok(value) => {
            if let Some(warning) = value.import.as_ref().and_then(|stage| stage.warning) {
                eprintln!("[WARN] {warning}");
            }
            CREATE.succeed(report.as_deref(), &value)
        }
        Err(error) => CREATE.fail_with(&format!("{error:#}"), report.as_deref()),
    }
}

enum OutputReport {
    None,
    Ordinary(PathBuf),
    Protected(protected_report::ProtectedReport),
    WithWarnings(Box<Self>, Vec<String>),
}

impl OutputReport {
    fn for_input(source: &Path, report: Option<&Path>) -> anyhow::Result<Self> {
        let Some(path) = report else {
            return Ok(Self::None);
        };
        // Only the read-only input may follow links. Keep the original path
        // for overlap checks when the input is missing.
        let source = match source.canonicalize() {
            Ok(path) => path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => source.to_owned(),
            Err(error) => return Err(error.into()),
        };
        if path.is_file() {
            return protected_report::ProtectedReport::replace_input_report(&source, path)
                .map(Self::Protected);
        }
        Self::prepare(&source, report, true)
    }

    fn for_import_files(request: &ImportFilesRequest) -> anyhow::Result<Self> {
        let path = request.common.report.as_deref();
        if let Some(archive) = request.archive.as_deref() {
            return Self::for_input(archive, path);
        }
        let root = &request.base_dir;
        let report = Self::for_input(root, path)?;
        if let Self::Protected(pending) = &report
            && root.is_dir()
        {
            let canonical = root.canonicalize()?;
            for given in &request.files {
                if let Some(relative) =
                    crate::mssql::files_stage::relative_inside(root, &canonical, given)
                {
                    pending.check_selected_input(&root.join(relative))?;
                }
            }
        }
        Ok(report)
    }

    fn prepare(output: &Path, path: Option<&Path>, protected: bool) -> anyhow::Result<Self> {
        Self::for_paths([output], path, protected)
    }

    fn for_paths<'a>(
        paths: impl IntoIterator<Item = &'a Path>,
        path: Option<&Path>,
        protected: bool,
    ) -> anyhow::Result<Self> {
        match path {
            None => Ok(Self::None),
            Some(path) if protected => {
                Ok(Self::Protected(protected_report::ProtectedReport::prepare(
                    path,
                    paths.into_iter().map(Path::to_owned).collect(),
                )?))
            }
            Some(path) => Ok(Self::Ordinary(path.to_owned())),
        }
    }

    // Unchanged exports, object selections and failures write their own
    // summaries instead of the full export report.
    fn with_warnings(self, warnings: Vec<String>) -> Self {
        if warnings.is_empty() || matches!(self, Self::None) {
            self
        } else {
            Self::WithWarnings(Box::new(self), warnings)
        }
    }

    fn write(&self, value: &impl Serialize) -> anyhow::Result<()> {
        match self {
            Self::None => Ok(()),
            Self::Ordinary(path) => write_json(path, value),
            Self::Protected(report) => report.write_json(value),
            Self::WithWarnings(report, warnings) => {
                let mut summary = serde_json::to_value(value)?;
                if let Some(entries) = summary
                    .get_mut("warnings")
                    .and_then(serde_json::Value::as_array_mut)
                {
                    for warning in warnings {
                        if !entries
                            .iter()
                            .any(|entry| entry.as_str() == Some(warning.as_str()))
                        {
                            entries.push(serde_json::Value::String(warning.clone()));
                        }
                    }
                } else {
                    summary["warnings"] = serde_json::to_value(warnings)?;
                }
                report.write(&summary)
            }
        }
    }

    fn succeed(&self, operation: Operation, value: &impl Serialize) -> i32 {
        self.succeed_with_suffix(operation, value, "")
    }

    fn succeed_with_suffix(
        &self,
        operation: Operation,
        value: &impl Serialize,
        suffix: impl std::fmt::Display,
    ) -> i32 {
        if let Err(error) = self.write(value) {
            return operation.fail_with(&format!("{error:#}"), None);
        }
        operation.succeed_with_suffix(None, value, suffix)
    }

    fn record_failure(&self, operation: Operation, message: &str) {
        crate::error_report::record_error(Some(operation.command), message);
        let failure = FailureReport {
            operation: operation.command,
            ok: false,
            error: message.to_owned(),
        };
        if let Err(error) = self.write(&failure) {
            eprintln!("[ERROR] {error:#}");
        }
    }

    fn fail(&self, operation: Operation, message: &str) -> i32 {
        operation.print_failure(message);
        self.record_failure(operation, message);
        EXIT_FAILED
    }

    fn refuse(&self, operation: Operation, message: &str) -> i32 {
        operation.print_refusal(message);
        self.record_failure(operation, message);
        EXIT_UNSUPPORTED
    }
}

fn sync_wrote_nothing(summary: &IncrementalExportSummary) -> bool {
    summary.sync
        && summary.reason.is_none()
        && summary.written_files == 0
        && summary.removed_files.is_empty()
}

fn unchanged_sync_report(
    summary: &IncrementalExportSummary,
    warnings: &[String],
) -> Option<serde_json::Value> {
    (sync_wrote_nothing(summary)
        // OutputReport carries the directory warning on short reports too.
        && warnings.iter().all(|warning| warning == EXPORT_LOCK_WARNING))
    .then(|| serde_json::json!({ "unchanged": true, "incremental": summary }))
}

fn run_export(mut request: ExportRequest) -> i32 {
    let operation = if request.sync {
        Operation {
            command: EXPORT.command,
            title: "Синхронизация ранее экспортированной конфигурации c конфигурацией информационной базы",
            ended: "завершен.",
        }
    } else if request.base.is_some() {
        Operation {
            command: EXPORT.command,
            title: "Экспорт изменений конфигурации в XML",
            ended: "завершен",
        }
    } else {
        EXPORT
    };
    // An ordinary failure report can itself target the busy export. Take
    // the lock before any report and keep it through the last report write.
    let output = Path::new(&request.path);
    let lock = if (request.sync || request.base.is_some()) && output.is_dir() {
        match ibcmd_dump::mssql_dump::ExportLock::acquire(output) {
            Ok(lock) => Some(lock),
            Err(error) => {
                operation.start();
                return operation.fail_with(&format!("{error:#}"), None);
            }
        }
    } else {
        None
    };
    // Report custody is admitted before password handling, DB access or any
    // failure report can materialize/overwrite an extension source tree.
    let report = match OutputReport::prepare(
        Path::new(&request.path),
        request.common.report.as_deref(),
        request.extension.is_some(),
    ) {
        Ok(report) => report,
        Err(error) => return operation.fail_with(&format!("{error:#}"), None),
    };
    let protected = matches!(report, OutputReport::Protected(_));
    let warnings = lock
        .as_ref()
        .map(|lock| lock.warnings())
        .unwrap_or_default();
    let report = report.with_warnings(warnings);
    if let Err(message) = read_requested_password(&mut request.common) {
        operation.start();
        return report.fail(operation, &message);
    }
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    // The platform's lines only; `IBCMD_RS_VERBOSE=1` keeps the export's
    // research summaries on stderr.
    crate::mssql_dump::model_export::set_quiet_summaries(
        std::env::var_os("IBCMD_RS_VERBOSE").is_none_or(|value| value != "1"),
    );
    let mut args = export_args(&request);
    let archive_dest = if request.archive {
        match xml_archive::validate_archive_destination(Path::new(&request.path)) {
            Ok(dest) => Some(dest),
            Err(error) => {
                operation.start();
                return report.fail(operation, &format!("{error:#}"));
            }
        }
    } else {
        None
    };
    let archive_staging = if archive_dest.is_some() {
        match xml_archive::PrivateTempDir::new("export-archive") {
            Ok(dir) => {
                args.output_dir = dir.path().to_path_buf();
                Some(dir)
            }
            Err(error) => {
                operation.start();
                return report.fail(operation, &format!("{error:#}"));
            }
        }
    } else {
        None
    };
    operation.start();
    if request.sync && !args.output_dir.is_dir() {
        let message = format!(
            "Операция невозможна, при выполнении экспорта конфигурации в XML обнаружены ошибки: Каталог {} не существует.",
            args.output_dir.display()
        );
        eprintln!("[ERROR] {message}");
        // An ordinary report could create the missing sync directory.
        if protected {
            report.record_failure(operation, &message);
        } else {
            crate::error_report::record_error(Some(operation.command), &message);
        }
        return EXIT_FAILED;
    }
    // Sync selects against the same inventory it will publish. A --base
    // patch must also avoid creating its destination on a no-op.
    if let Some(base_path) = &args.base {
        let changes = (|| -> anyhow::Result<_> {
            use crate::native_export_status::ConfigDumpInfoSnapshot;
            crate::mssql_dump::incremental::SyncPublication::check_patch_target(&args.output_dir)?;
            let base = ConfigDumpInfoSnapshot::parse(&std::fs::read(base_path)?)?;
            let current = crate::infobase::export_commands::info(&args)?;
            let current = ConfigDumpInfoSnapshot::parse(&current)?;
            Ok(current.compare(&base))
        })();
        match changes {
            Ok(status) if status.full_required => {
                let message = full_export_required_message(request.sync);
                eprintln!("[ERROR] {message}");
                report.record_failure(operation, &message);
                return EXIT_FAILED;
            }
            Ok(status) if status.changes.is_empty() => {
                return report.succeed(operation, &serde_json::json!({ "unchanged": true }));
            }
            Ok(_) => {}
            Err(error)
                if error
                    .downcast_ref::<crate::file_extension_export::MissingExtension>()
                    .is_some() =>
            {
                return report.refuse(operation, &format!("{error:#}"));
            }
            Err(error) => return report.fail(operation, &format!("{error:#}")),
        }
    }
    match crate::infobase::export_config_native(&args, lock.as_ref()) {
        Ok(value) => {
            for warning in &value.warnings {
                if warning != EXPORT_LOCK_WARNING {
                    eprintln!("[WARNING] {warning}");
                }
            }
            if let Some(summary) = &value.incremental {
                if let Some(short) = unchanged_sync_report(summary, &value.warnings) {
                    return report.succeed(operation, &short);
                }
                if sync_wrote_nothing(summary) {
                    // Inventory warnings require the full report even on a no-op.
                    #[derive(Serialize)]
                    struct Unchanged<'a> {
                        unchanged: bool,
                        #[serde(flatten)]
                        export: &'a crate::infobase::InfobaseConfigExportReport,
                    }
                    return report.succeed(
                        operation,
                        &Unchanged {
                            unchanged: true,
                            export: &value,
                        },
                    );
                }
                if let Some(reason) = &summary.reason {
                    println!("[INFO] Выполнена полная выгрузка ({reason}).");
                }
            }
            if let (Some(dest), Some(staging)) = (archive_dest.as_deref(), archive_staging.as_ref())
                && let Err(error) = xml_archive::pack_directory_to_zip(staging.path(), dest)
            {
                return report.fail(operation, &format!("{error:#}"));
            }
            report.succeed(operation, &value)
        }
        Err(error)
            if error
                .downcast_ref::<crate::mssql_dump::incremental::NativeFullExportRequired>()
                .is_some() =>
        {
            let message = full_export_required_message(request.sync);
            eprintln!("[ERROR] {message}");
            report.record_failure(operation, &message);
            EXIT_FAILED
        }
        Err(error)
            if error
                .downcast_ref::<crate::file_extension_export::MissingExtension>()
                .is_some() =>
        {
            report.refuse(operation, &format!("{error:#}"))
        }
        Err(error) if error.downcast_ref::<OutputDirectoryNotEmpty>().is_some() => {
            let message = format!(
                "Операция невозможна, при выполнении экспорта конфигурации в XML обнаружены ошибки: Каталог {} не пуст.",
                Path::new(&request.path).display()
            );
            eprintln!("[ERROR] {message}");
            report.record_failure(operation, &message);
            EXIT_FAILED
        }
        Err(error) => report.fail(operation, &format!("{error:#}")),
    }
}

fn full_export_required_message(sync: bool) -> String {
    let export = if sync {
        "экспорта конфигурации"
    } else {
        "экспорта изменений конфигурации"
    };
    format!(
        "Операция невозможна, при выполнении {export} в XML обнаружены ошибки: Требуется экспортировать конфигурацию полностью."
    )
}

fn run_import(mut request: ImportRequest) -> i32 {
    let operation = if request.source_format == ImportSourceFormat::Edt {
        IMPORT_EDT
    } else {
        IMPORT
    };
    // Protect the original input before any failure can write a report or
    // ZIP extraction replaces request.path with a private directory.
    let source = Path::new(&request.path);
    let path = request.common.report.as_deref();
    let prepared = if request.common.extension.is_some() {
        OutputReport::prepare(source, path, true)
    } else {
        OutputReport::for_input(source, path)
    };
    let report = match prepared {
        Ok(report) => report,
        Err(error) => return operation.fail_with(&format!("{error:#}"), None),
    };
    if (request.source_format == ImportSourceFormat::Edt || source.is_file())
        && let Err(error) = preflight_file_import(&request.common, false)
    {
        operation.start();
        return report.fail(operation, &error.to_string());
    }
    if let Err(message) = read_requested_password(&mut request.common) {
        operation.start();
        return report.fail(operation, &message);
    }
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    crate::mssql_dump::model_export::set_quiet_summaries(
        std::env::var_os("IBCMD_RS_VERBOSE").is_none_or(|value| value != "1"),
    );
    let _extracted_archive = if Path::new(&request.path).is_file() {
        let dir = match xml_archive::PrivateTempDir::new("import-archive") {
            Ok(dir) => dir,
            Err(error) => {
                operation.start();
                return report.fail(operation, &format!("{error:#}"));
            }
        };
        if let Err(error) =
            xml_archive::extract_zip_to_directory(Path::new(&request.path), dir.path())
        {
            operation.start();
            return report.fail(operation, &format!("{error:#}"));
        }
        request.path = dir.path().as_os_str().to_os_string();
        Some(dir)
    } else {
        None
    };
    if request.common.extension.is_some() {
        return extension::run_import(&request, &report);
    }
    let args = import_args(&request);
    operation.start();
    match crate::infobase::import_config(&args) {
        Ok(value) => {
            if let Some(warning) = value.warning {
                eprintln!("[WARN] {warning}");
            }
            report.succeed(operation, &value)
        }
        Err(error) => report.fail(operation, &format!("{error:#}")),
    }
}

fn run_import_files(mut request: ImportFilesRequest) -> i32 {
    use crate::mssql::files_stage::{FilesRefused, select_native, select_native_file};
    // Bind the report to the original input before extraction replaces base_dir.
    let report = match OutputReport::for_import_files(&request) {
        Ok(report) => report,
        Err(error) => return IMPORT_FILES.fail_with(&format!("{error:#}"), None),
    };
    if (request.partial || request.archive.is_some())
        && let Err(error) = preflight_file_import(&request.common, true)
    {
        IMPORT_FILES.start();
        return report.fail(IMPORT_FILES, &error.to_string());
    }
    if let Err(message) = read_requested_password(&mut request.common) {
        IMPORT_FILES.start();
        return report.fail(IMPORT_FILES, &message);
    }
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    crate::mssql_dump::model_export::set_quiet_summaries(
        std::env::var_os("IBCMD_RS_VERBOSE").is_none_or(|value| value != "1"),
    );
    IMPORT_FILES.start();
    let _extracted_archive = if let Some(archive) = request.archive.as_deref() {
        let dir = match xml_archive::PrivateTempDir::new("import-files-archive") {
            Ok(dir) => dir,
            Err(error) => return report.fail(IMPORT_FILES, &format!("{error:#}")),
        };
        if let Err(error) = xml_archive::extract_zip_to_directory(archive, dir.path()) {
            return report.fail(IMPORT_FILES, &format!("{error:#}"));
        }
        request.base_dir = dir.path().to_path_buf();
        Some(dir)
    } else {
        None
    };
    let refused = |refused: &FilesRefused| {
        if refused.unsupported {
            report.refuse(IMPORT_FILES, &refused.message)
        } else {
            report.fail(IMPORT_FILES, &refused.message)
        }
    };
    // The files are checked against the directory before any connection.
    // A directory with part of the files is taken with `--partial` and
    // without alike (8.5.1.1529, `docs/import/import-files.md`).
    let select = if request.common.db_path.is_some() {
        select_native_file
    } else {
        select_native
    };
    let selection = match select(&request.base_dir, &request.files, request.partial) {
        Ok(selection) => selection,
        Err(refusal) => return refused(&refusal),
    };
    // Every listed file missing under `--partial`: the platform stages
    // nothing and succeeds, and so does this, writing nothing.
    if selection.files().is_empty() {
        return report.succeed(
            IMPORT_FILES,
            &serde_json::json!({
                "operation": IMPORT_FILES.command,
                "ok": true,
                "staged": false,
                "skipped_files": selection.skipped(),
            }),
        );
    }
    if request.common.db_path.is_none()
        && let Err(error) =
            crate::mssql::check_sql_selection_dialects(&request.base_dir, &selection)
    {
        return report.fail(IMPORT_FILES, &format!("{error:#}"));
    }
    let args = import_files_args(&request);
    match crate::infobase::import_config(&args) {
        Ok(value) => {
            if let Some(warning) = value.warning {
                eprintln!("[WARN] {warning}");
            }
            report.succeed(IMPORT_FILES, &value)
        }
        Err(error) => match error.downcast_ref::<FilesRefused>() {
            Some(refusal) => refused(refusal),
            None => report.fail(IMPORT_FILES, &format!("{error:#}")),
        },
    }
}

/// The title is the platform's own name of the command and the lines it
/// prints (8.5.1.1529: `Загрузка конфигурации...`, `Загрузка конфигурации
/// успешно завершена`).
const LOAD: Operation = Operation {
    command: "infobase config load",
    title: "Загрузка конфигурации",
    ended: "завершена",
};

pub fn load_args(request: &LoadRequest) -> InfobaseConfigLoadArgs {
    let common = &request.common;
    InfobaseConfigLoadArgs {
        platform: common.platform,
        source_version: common.source_version,
        settings: common.settings.clone(),
        native_config: common.native_config.clone(),
        db_path: common.db_path.clone(),
        dbms: common.dbms.clone(),
        db_server: common.db_server.as_deref().map(sql_server_name),
        db_name: common.db_name.clone(),
        db_user: common.db_user.clone(),
        db_pwd: common.db_pwd.clone(),
        db_pwd_env: common
            .db_pwd_env
            .clone()
            .unwrap_or_else(|| "IBCMD_DB_PSW".to_string()),
        // the built-in SQL Server client, unless `--sqlcmd` asks for sqlcmd.exe
        sqlcmd: common.sqlcmd.clone(),
        trust_server_certificate: common.trust_server_certificate,
        input: PathBuf::from(&request.path),
    }
}

fn run_load(mut request: LoadRequest) -> i32 {
    let report =
        match OutputReport::for_input(Path::new(&request.path), request.common.report.as_deref()) {
            Ok(report) => report,
            Err(error) => return LOAD.fail_with(&format!("{error:#}"), None),
        };
    if let Err(message) = read_requested_password(&mut request.common) {
        LOAD.start();
        return report.fail(LOAD, &message);
    }
    let args = load_args(&request);
    LOAD.start();
    if request.common.extension.is_some() {
        return match extension_bundle_import::load(&request) {
            Ok(value) => report.succeed(LOAD, &value),
            Err(error) => report.fail(LOAD, &format!("{error:#}")),
        };
    }
    match crate::infobase::load_config(&args) {
        Ok(value) => {
            if let Some(warning) = value.warning {
                eprintln!("[WARN] {warning}");
            }
            report.succeed(LOAD, &value)
        }
        Err(error) => report.fail(LOAD, &format!("{error:#}")),
    }
}

fn run_save(mut request: SaveRequest) -> i32 {
    let report = match OutputReport::prepare(
        Path::new(&request.path),
        request.common.report.as_deref(),
        request.common.extension.is_some(),
    ) {
        Ok(report) => report,
        Err(error) => return SAVE.fail_with(&format!("{error:#}"), None),
    };
    if let Err(message) = read_requested_password(&mut request.common) {
        SAVE.start();
        return report.fail(SAVE, &message);
    }
    SAVE.start();
    if request.common.extension.is_some() {
        return match extension_save::save(&request) {
            Ok(value) => {
                let path = request.path.to_string_lossy();
                #[cfg(windows)]
                let path = path.replace('/', std::path::MAIN_SEPARATOR_STR);
                report.succeed_with_suffix(SAVE, &value, format_args!(": {path}"))
            }
            Err(error) => report.fail(SAVE, &format!("{error:#}")),
        };
    }
    let args = save_args(&request);
    match crate::infobase::save_config(&args) {
        Ok(value) => {
            let path = request.path.to_string_lossy();
            #[cfg(windows)]
            let path = path.replace('/', std::path::MAIN_SEPARATOR_STR);
            report.succeed_with_suffix(SAVE, &value, format_args!(": {path}"))
        }
        Err(error) => report.fail(SAVE, &format!("{error:#}")),
    }
}

/// `ibcmd-rs infobase config roundtrip|sweep`: research commands that run
/// the installed platform, only in `platform-oracle` builds.
#[cfg(feature = "platform-oracle")]
mod oracle {
    use std::ffi::OsString;

    use clap::Parser;

    use crate::cli::{InfobaseOracleCli, InfobaseOracleCommands};

    pub(super) fn run(args: &[OsString]) -> Option<i32> {
        if let Some(executable) = std::env::var_os("IBCMD_RS_STANDALONE_ORACLE")
            && super::parse::is_pid_apply(args)
        {
            return Some(run_pid_apply(std::path::Path::new(&executable), args));
        }
        let [config, command, ..] = args else {
            return None;
        };
        if config != "config" || !(command == "roundtrip" || command == "sweep") {
            return None;
        }
        let cli = match InfobaseOracleCli::try_parse_from(
            std::iter::once(OsString::from("ibcmd-rs infobase config"))
                .chain(args[1..].iter().cloned()),
        ) {
            Ok(cli) => cli,
            Err(error) => {
                let _ = error.print();
                return Some(error.exit_code());
            }
        };
        let rendered = match cli.command {
            InfobaseOracleCommands::Roundtrip(args) => {
                crate::infobase_oracle::roundtrip_config(&args)
                    .and_then(|report| Ok(serde_json::to_string_pretty(&report)?))
            }
            InfobaseOracleCommands::Sweep(args) => crate::infobase_oracle::sweep_config(&args)
                .and_then(|report| Ok(serde_json::to_string_pretty(&report)?)),
        };
        Some(match rendered {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(error) => {
                eprintln!("Error: {error:?}");
                1
            }
        })
    }

    fn run_pid_apply(executable: &std::path::Path, args: &[OsString]) -> i32 {
        if !executable.is_absolute() {
            eprintln!(
                "IBCMD_RS_STANDALONE_ORACLE должен содержать абсолютный путь к штатному ibcmd"
            );
            return super::EXIT_MALFORMED;
        }

        // Inherit the terminal streams so the server's menus and responses
        // pass through directly. Removing the opt-in also bounds recursion
        // if the supplied executable happens to be another oracle build.
        match std::process::Command::new(executable)
            .arg("infobase")
            .args(args)
            .env_remove("IBCMD_RS_STANDALONE_ORACLE")
            .status()
        {
            Ok(status) => status.code().unwrap_or(super::EXIT_FAILED),
            Err(error) => {
                eprintln!("Не удалось запустить штатный ibcmd: {error}");
                super::EXIT_FAILED
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn common() -> Common {
        Common {
            db_name: Some("base".to_string()),
            ..Common::default()
        }
    }

    #[test]
    fn the_import_scratch_follows_the_data_and_temp_directories() {
        let mut common = common();
        assert_eq!(scratch_dir(&common), std::env::temp_dir().join("ibcmd-rs"));
        common.data = Some(PathBuf::from(r"F:\run\ibdata"));
        assert_eq!(
            scratch_dir(&common),
            PathBuf::from(r"F:\run\ibdata")
                .join("temp")
                .join("ibcmd-rs")
        );
        common.temp = Some(PathBuf::from("scratch"));
        assert_eq!(
            scratch_dir(&common),
            PathBuf::from(r"F:\run\ibdata")
                .join("scratch")
                .join("ibcmd-rs")
        );
        let absolute = std::env::temp_dir().join("elsewhere");
        common.temp = Some(absolute.clone());
        assert_eq!(scratch_dir(&common), absolute.join("ibcmd-rs"));
    }

    #[test]
    fn a_load_keeps_the_sqlcmd_it_was_given() {
        let mut common = common();
        common.sqlcmd = Some(PathBuf::from(r"sqlcmd-dir/sqlcmd.exe"));
        let args = load_args(&LoadRequest {
            common,
            path: OsString::from("a.cf"),
        });
        assert_eq!(args.sqlcmd, Some(PathBuf::from(r"sqlcmd-dir/sqlcmd.exe")));
    }

    #[test]
    fn requests_become_the_library_arguments() {
        let export = ExportRequest {
            chart_series_names: crate::mssql_dump::MoxelChartSeriesAutomaticName::Stored,
            common: Common {
                dbms: Some("MSSQLServer".to_string()),
                db_server: Some("sql01".to_string()),
                report: Some(PathBuf::from("r.json")),
                ..common()
            },
            threads: Some(4),
            extension: Some("Расширение".to_string()),
            base: Some(PathBuf::from("ConfigDumpInfo.xml")),
            sync: true,
            archive: false,
            path: OsString::from("out"),
        };
        let args = export_args(&export);
        assert_eq!(args.extension.as_deref(), Some("Расширение"));
        assert_eq!(args.base, Some(PathBuf::from("ConfigDumpInfo.xml")));
        assert!(args.sync);
        assert_eq!(args.db_server.as_deref(), Some("sql01"));
        assert_eq!(sql_server_name("sql01/inst"), r"sql01\inst");
        assert_eq!(sql_server_name(r"lpc:sql01\inst"), r"lpc:sql01\inst");
        assert_eq!(args.db_pwd_env, "IBCMD_DB_PSW");
        assert_eq!(args.sqlcmd, None);
        assert!(!args.overwrite);
        assert!(args.count_files);
        assert_eq!(args.output_dir, PathBuf::from("out"));

        let import = ImportRequest {
            common: Common {
                data: Some(PathBuf::from(r"F:\run\ibdata")),
                ..common()
            },
            threads: None,
            base_free: false,
            verify: false,
            no_verify: false,
            source_format: ImportSourceFormat::Xml,
            source_profile: None,
            path: OsString::from("tree"),
        };
        let args = import_args(&import);
        assert!(args.replace_config_save && args.allow_non_lab);
        assert_eq!(args.stage_mode, InfobaseImportStageMode::Auto);
        assert_eq!(args.verify, InfobaseImportVerify::Auto);
        assert_eq!(
            args.script_output,
            Some(
                PathBuf::from(r"F:\run\ibdata")
                    .join("temp")
                    .join("ibcmd-rs")
                    .join("base_import.sql")
            )
        );
        let args = import_args(&ImportRequest {
            base_free: true,
            ..import.clone()
        });
        assert_eq!(args.stage_mode, InfobaseImportStageMode::BaseFree);
        let args = import_args(&ImportRequest {
            no_verify: true,
            ..import.clone()
        });
        assert_eq!(args.verify, InfobaseImportVerify::Off);
        let args = import_args(&ImportRequest {
            verify: true,
            ..import
        });
        assert_eq!(args.verify, InfobaseImportVerify::On);

        let save = SaveRequest {
            common: Common {
                db_server: Some("sql01/inst".to_string()),
                ..common()
            },
            database_configuration: true,
            path: OsString::from("out.cf"),
        };
        let args = save_args(&save);
        assert!(args.database_configuration && args.overwrite);
        assert_eq!(args.db_server.as_deref(), Some(r"sql01\inst"));
        assert_eq!(args.db_pwd_env, "IBCMD_DB_PSW");
        assert_eq!(args.output, PathBuf::from("out.cf"));
    }

    #[test]
    fn refusals_speak_russian_and_name_what_is_refused() {
        let (message, stdout) = refusal_message(
            &Refusal::UnsupportedCommand("infobase config check".to_string()),
            "ibcmd",
        );
        assert_eq!(
            message,
            "Команда `infobase config check` не поддерживается в этой версии ibcmd-rs (планируется в следующих)"
        );
        assert!(!stdout);
        assert_eq!(
            unsupported_mode_message("server"),
            "Режим `server` не поддерживается в этой версии ibcmd-rs (планируется в следующих)"
        );
        let (message, stdout) = refusal_message(
            &Refusal::Incomplete {
                path: vec!["config"],
            },
            "ibcmd",
        );
        assert!(stdout);
        assert!(message.starts_with("Указана неполная команда, возможно Вы имели ввиду:"));
        assert!(message.contains("\tibcmd infobase config load"));
        assert!(message.contains("export"));
        assert!(message.contains("- Импорт конфигурации из XML"));
        let (message, _) = refusal_message(&Refusal::Parse("--bogus".to_string()), "ibcmd");
        assert_eq!(message, "Ошибка разбора параметра: --bogus");
    }

    #[test]
    fn refusals_exit_as_the_platform_where_it_refuses_too() {
        // 8.3.27.2214: an unknown option, a missing value, an incomplete
        // command and an unknown DBMS all exit 2.
        for refusal in [
            Refusal::Parse("--bogus".to_string()),
            Refusal::MissingValue("path".to_string()),
            Refusal::Incomplete {
                path: vec!["config"],
            },
            Refusal::UnknownDbms("Foo".to_string()),
            Refusal::InvalidValue {
                option: "--threads".to_string(),
                value: "many".to_string(),
            },
            Refusal::BadValue("dynamic".to_string()),
        ] {
            assert_eq!(refusal_exit_code(&refusal), EXIT_MALFORMED, "{refusal:?}");
        }
        // the platform's words for a wrong `--dynamic` or `--session-terminate`
        assert_eq!(
            refusal_message(&Refusal::BadValue("session-terminate".to_string()), "ibcmd").0,
            "Некорректное значение параметра: session-terminate"
        );
        // what the platform would run exits 1, a code it never uses for them
        for refusal in [
            Refusal::UnsupportedCommand("infobase config check".to_string()),
            Refusal::UnsupportedDbms("PostgreSQL".to_string()),
            Refusal::Unsupported("Параметр `--sqlcmd` не поддерживается".to_string()),
        ] {
            assert_eq!(refusal_exit_code(&refusal), EXIT_UNSUPPORTED, "{refusal:?}");
        }
    }

    #[test]
    fn unchanged_sync_keeps_the_short_report_with_only_a_lock_warning() -> anyhow::Result<()> {
        let summary = IncrementalExportSummary {
            sync: true,
            mode: "incremental".into(),
            ..Default::default()
        };
        let warnings = vec![EXPORT_LOCK_WARNING.to_owned()];
        let short = unchanged_sync_report(&summary, &warnings).expect("unchanged sync");
        assert_eq!(unchanged_sync_report(&summary, &[]), Some(short.clone()));
        let root = crate::test_scratch::TestScratch::new("sync-lock-warning");
        let path = root.join("report.json");
        OutputReport::Ordinary(path.clone())
            .with_warnings(warnings)
            .write(&short)?;
        let actual: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
        assert_eq!(
            actual,
            serde_json::json!({
                "unchanged": true,
                "incremental": summary,
                "warnings": [EXPORT_LOCK_WARNING],
            })
        );
        let mixed = [EXPORT_LOCK_WARNING.to_owned(), "unknown row".to_owned()];
        assert!(unchanged_sync_report(&summary, &mixed).is_none());
        assert!(unchanged_sync_report(&summary, &mixed[1..]).is_none());
        Ok(())
    }

    #[test]
    fn short_export_reports_keep_one_directory_warning() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("export-report");
        let path = root.join("report.json");
        let report = OutputReport::Ordinary(path.clone()).with_warnings(vec!["unlocked".into()]);
        for summary in [
            serde_json::json!({"unchanged": true}),
            serde_json::json!({"ok": true}),
            serde_json::json!({"ok": false, "error": "failed"}),
            serde_json::json!({"warnings": ["unlocked"]}),
        ] {
            report.write(&summary)?;
            let actual: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
            let mut expected = summary;
            expected["warnings"] = serde_json::json!(["unlocked"]);
            assert_eq!(actual, expected);
        }
        report.write(&serde_json::json!({"warnings": ["unknown row"]}))?;
        let actual: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(
            actual["warnings"],
            serde_json::json!(["unknown row", "unlocked"])
        );
        Ok(())
    }

    #[test]
    fn output_report_record_failure_and_fail_capture_error_once() {
        let _ = crate::error_report::take_recorded_error();
        let report = OutputReport::None;
        let reason = "Операция невозможна, при выполнении экспорта конфигурации в XML обнаружены ошибки: Каталог out не пуст.";
        report.record_failure(EXPORT, reason);
        assert_eq!(
            crate::error_report::take_recorded_error(),
            Some((
                Some("infobase config export".to_string()),
                reason.to_string()
            ))
        );

        let full_required = full_export_required_message(false);
        assert_eq!(report.fail(EXPORT, &full_required), EXIT_FAILED);
        assert_eq!(
            crate::error_report::take_recorded_error(),
            Some((Some("infobase config export".to_string()), full_required))
        );
    }
}
