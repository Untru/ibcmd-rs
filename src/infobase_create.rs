//! `infobase create`: creates an empty 1C:Enterprise infobase without the
//! platform on File (`.1CD`), Microsoft SQL Server, or PostgreSQL, and
//! optionally stages an initial configuration via `--import` or `--load`.
//!
//! Evidence for the exact schema, DDL, and initial rows lives in
//! `docs/apply/native-infobase-create.md` and
//! `docs/apply/evidence/native-create-8.3.27/`.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::DeflateEncoder};
use ibcmd_filedb::{ConfigRow, Timestamp};
use serde::Serialize;

use crate::cli::{
    InfobaseConfigImportArgs, InfobaseConfigLoadArgs, InfobaseConfigSourceVersion,
    InfobaseImportStageMode, InfobaseImportVerify,
};
use crate::infobase::{
    ConnectionRequest, InfobaseConfigImportReport, PlatformNeed, is_postgres, resolve_connection,
};
use crate::platform::PlatformSpec;
use crate::sql::mssql::MssqlClient;
use crate::sql::postgres::PgClient;
use crate::sql::{ScriptVariables, SqlClient, SqlExec, SqlOptions, SqlParam, SqlTarget, SqlValue};

const MSSQL_DDL: &str = include_str!("../docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql");
const PG_DDL: &str = include_str!("../docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql");
const DB_SCHEMA_BYTES: &[u8] =
    include_bytes!("../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
const DB_NAMES_BYTES: &[u8] =
    include_bytes!("../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
const FILE_EMPTY_RU_GZ: &[u8] = include_bytes!("../tests/fixtures/file-infobase/ru-empty.1CD.gz");
const FILE_EMPTY_EN_GZ: &[u8] = include_bytes!("../tests/fixtures/file-infobase/en-empty.1CD.gz");

const NEW_GEN_EMPTY: &[u8] = b"\xef\xbb\xbf{0,\r\n{0}\r\n}";
const IB_VERSION: i32 = 7;
const PLATFORM_VERSION_REQ: i32 = 80313;
const CREATED_SQL_TABLES: usize = 72;

/// Arguments for `infobase create`.
#[derive(Debug, Clone)]
pub struct InfobaseCreateArgs {
    pub settings: Option<PathBuf>,
    pub native_config: Option<PathBuf>,
    pub platform: Option<PlatformSpec>,
    pub source_version: Option<InfobaseConfigSourceVersion>,
    pub db_path: Option<PathBuf>,
    pub dbms: Option<String>,
    pub db_server: Option<String>,
    pub db_name: Option<String>,
    pub db_user: Option<String>,
    pub db_pwd: Option<String>,
    pub db_pwd_env: String,
    pub sqlcmd: Option<PathBuf>,
    pub trust_server_certificate: bool,
    /// `ru_RU` (default) or `en_US`.
    pub locale: Option<String>,
    /// Date offset in years (MSSQL `_YearOffset`, default 2000).
    pub date_offset: i32,
    /// `--create-database`: create the SQL database or file directory if missing.
    pub create_database: bool,
    /// `--import=<directory>`: stage an XML or EDT configuration tree after creation.
    pub import_dir: Option<PathBuf>,
    /// When set alongside `import_dir`, convert an EDT project via this explicit
    /// EDT profile in an ephemeral private XML stage before creating the infobase.
    pub edt_source_profile: Option<String>,
    /// `--load=<file.cf>`: stage a `.cf` configuration after creation.
    pub load_cf: Option<PathBuf>,
    /// Verification policy when `--import` is used.
    pub verify: InfobaseImportVerify,
    /// Script output path for `--import` on SQL Server.
    pub script_output: Option<PathBuf>,
}

/// JSON report written by `infobase create --report <file>`.
#[derive(Debug, Serialize)]
pub struct InfobaseCreateReport {
    pub operation: &'static str,
    pub backend: &'static str,
    pub dbms: String,
    pub db_server: String,
    pub db_name: String,
    pub locale: String,
    pub date_offset: i32,
    pub database_created: bool,
    pub tables_created: usize,
    pub ibparams_profile: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import: Option<InfobaseConfigImportReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocaleKind {
    RuRu,
    EnUs,
}

impl LocaleKind {
    fn parse(raw: Option<&str>) -> Result<Self> {
        match raw.map(str::trim).filter(|value| !value.is_empty()) {
            None => Ok(Self::RuRu),
            Some(value)
                if value.eq_ignore_ascii_case("ru_ru") || value.eq_ignore_ascii_case("ru") =>
            {
                Ok(Self::RuRu)
            }
            Some(value)
                if value.eq_ignore_ascii_case("en_us") || value.eq_ignore_ascii_case("en") =>
            {
                Ok(Self::EnUs)
            }
            Some(other) => bail!(
                "локейл '{other}' пока не поддерживается в ibcmd-rs infobase create (поддерживаются ru_RU и en_US)"
            ),
        }
    }

    fn canonical(self) -> &'static str {
        match self {
            Self::RuRu => "ru_RU",
            Self::EnUs => "en_US",
        }
    }

    fn mssql_collation(self) -> &'static str {
        match self {
            Self::RuRu => "Cyrillic_General_CI_AS",
            Self::EnUs => "Latin1_General_CI_AS",
        }
    }
}

struct InitialRows {
    ibparams_profile: &'static str,
    params: Vec<(&'static str, Vec<u8>)>,
    files: Vec<(&'static str, Vec<u8>)>,
}

impl InitialRows {
    fn generate(locale: LocaleKind, platform_8_5: bool) -> Result<Self> {
        let log_guid = uuid::Uuid::new_v4();
        let dbnames_version_guid = uuid::Uuid::new_v4();
        let random_u64 = u64::from_le_bytes(
            uuid::Uuid::new_v4().as_bytes()[..8]
                .try_into()
                .expect("uuid has 16 bytes"),
        );

        let locale_inf = format!(
            "\u{feff}{{\"{}\",0,0,\"\",-1,\"\",\"\",\"\",\"\",1,0,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000}}",
            locale.canonical()
        );
        let log_inf = format!(
            "\u{feff}{{{log_guid},0,5,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,1,2}}"
        );
        let evlogparams_inf = "\u{feff}{1}".to_string();
        let (ibparams_profile, ibparams_inf) = if platform_8_5 {
            (
                "8.5",
                format!(
                    "\u{feff}{{20,0,0,1,\"\",1200,86400,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,-1,0,4,5,30,\"\",\r\n\
                     {{0,\"\",3,8,3,30,\"\",\"\",\"\",{random_u64},465,1,\"\",\"\",\"\",\"\",160,0,0,0,432000,1,0,0,\"\",1,1,600}},0,0,0,0,0,432000,0,0,2,0,0,0,\r\n\
                     {{3,6,3,60,\"\",\"\",\"\",0,465,1,\"\",\"\",\"\",\"\",600}},0}}"
                ),
            )
        } else {
            (
                "8.3.27",
                format!(
                    "\u{feff}{{20,0,0,1,\"\",1200,86400,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,-1,0,4,5,30,\"\",\r\n\
                     {{0,\"\",3,8,3,30,\"\",\"\",\"\",{random_u64},465,1,\"\",\"\",\"\",\"\",160,0,0,0,432000,1,0,0,\"\",1,1,600,0,2,\"/AccessToken\",\"\"}},0,0,0,0,0,432000,0,0,2,0,0,0,\r\n\
                     {{3,6,3,60,\"\",\"\",\"\",0,465,1,\"\",\"\",\"\",\"\",600,0,2,\"\",\"\"}}\r\n}}"
                ),
            )
        };
        let dbnames_deflated = deflate_raw(DB_NAMES_BYTES)?;
        let dbnames_version = format!("\u{feff}{{0,{dbnames_version_guid}}}");
        let dbcopiesparams = "\u{feff}{1,2}".to_string();

        Ok(Self {
            ibparams_profile,
            params: vec![
                ("DBNames", dbnames_deflated),
                ("DBNamesVersion-DBNames", dbnames_version.into_bytes()),
                ("evlogparams.inf", evlogparams_inf.into_bytes()),
                ("ibparams.inf", ibparams_inf.into_bytes()),
                ("locale.inf", locale_inf.into_bytes()),
                ("log.inf", log_inf.into_bytes()),
            ],
            files: vec![("dbcopiesparams", dbcopiesparams.into_bytes())],
        })
    }
}

fn deflate_raw(input: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(input)?;
    Ok(encoder.finish()?)
}

fn wants_file_854(args: &InfobaseCreateArgs) -> bool {
    args.db_path.is_some()
        && args
            .platform
            .map(|p| p.xml_version())
            .or(args.source_version)
            == Some(InfobaseConfigSourceVersion::V2_22)
}

fn creation_storage_error(error: anyhow::Error) -> anyhow::Error {
    if matches!(
        error.downcast_ref::<ibcmd_filedb::Error>(),
        Some(ibcmd_filedb::Error::Refused(_))
    ) {
        error.context(
            "Создание файловой базы с конфигурацией в хранилище 8.5.4 пока не поддерживается.",
        )
    } else {
        error
    }
}

/// Read just the service element before creating a database from the 8.5.4
/// template. The ordinary load still validates the complete archive and
/// checks the actual stage under the database lock.
fn require_classic_cf(path: &Path, apply: bool) -> Result<()> {
    use ibcmd_core::limits::ResourceLimits;
    use ibcmd_core::source_policy::SourceOperationPolicy;
    use ibcmd_core::storage::StorageBuildError;
    use ibcmd_v8::reader::StreamingReader;

    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let limits = ResourceLimits::for_input_bytes(file.metadata()?.len());
    let mut check = || {
        crate::cancel::check().map_err(|error| StorageBuildError::Interrupted(error.to_string()))
    };
    let mut reader =
        StreamingReader::open_with_policy(file, limits, SourceOperationPolicy::Source, &mut check)?;
    let (index, entry) = reader
        .index()
        .entry("version")
        .context("missing CF version")?;
    ensure!(
        entry
            .data
            .as_ref()
            .is_some_and(|data| data.data_size <= ibcmd_filedb::ConfigStorage::MAX_VERSION_BYTES),
        "invalid CF version extent"
    );
    let version = reader
        .read_entry_data_checked(index, &mut check)?
        .context("empty CF version")?;
    if apply {
        ibcmd_filedb::ConfigStorage::require_classic_apply(&version)?;
    } else {
        ibcmd_filedb::ConfigStorage::require_classic_version(&version)?;
    }
    Ok(())
}

fn wants_platform_8_5(args: &InfobaseCreateArgs) -> bool {
    if let Some(platform) = args.platform {
        return platform.xml_version() != InfobaseConfigSourceVersion::V2_20;
    }
    matches!(
        args.source_version,
        Some(InfobaseConfigSourceVersion::V2_21 | InfobaseConfigSourceVersion::V2_22)
    )
}

/// Executes `infobase create` on File (`.1CD`), MSSQLServer, or PostgreSQL.
pub fn create_infobase(args: &InfobaseCreateArgs) -> Result<InfobaseCreateReport> {
    create_with_apply_preflight(args, false)
}

/// Reject unsupported combined File transitions before creating the target.
/// The executor independently checks the staged bytes under the write lock.
pub(crate) fn create_with_apply_preflight(
    args: &InfobaseCreateArgs,
    apply: bool,
) -> Result<InfobaseCreateReport> {
    if args.import_dir.is_some() && args.load_cf.is_some() {
        bail!("Параметры --import и --load нельзя указывать вместе");
    }
    if args.edt_source_profile.is_some() && args.import_dir.is_none() {
        bail!("Параметры --source-format edt и --source-profile требуют --import");
    }
    let prepared_edt = match (
        args.import_dir.as_deref(),
        args.edt_source_profile.as_deref(),
    ) {
        (Some(import_dir), Some(profile)) => Some(
            crate::conversion::prepare_edt_main_import_stage(import_dir, profile)?,
        ),
        _ => None,
    };
    let staging = args.import_dir.is_some() || args.load_cf.is_some();
    let mut target = args.platform;
    if let Some(path) = args.db_path.as_deref()
        && target.is_none()
        && (args.source_version.is_none() || (staging && wants_file_854(args)))
    {
        target = crate::dropin::configured_file_platform(
            path,
            args.settings.as_deref(),
            args.native_config.as_deref(),
        )?;
    }
    let mut configured;
    let args = if args.db_path.is_some() && args.platform.is_none() && args.source_version.is_none()
    {
        configured = args.clone();
        configured.platform = target;
        // The 8.5.4 empty schema must already be present before import.
        // Keep the existing 2.20/2.21 creation defaults and named targets.
        if let Some(root) = prepared_edt
            .as_ref()
            .map(|stage| stage.stage_root())
            .or(args.import_dir.as_deref())
            && let Some(source) = crate::settings::source_tree_platform(root)?
            && source.value.xml_version() == InfobaseConfigSourceVersion::V2_22
        {
            // A tree-derived platform becomes an explicit import argument.
            // Check higher-priority JSON settings before promoting it.
            if let Some(path) = args.settings.as_deref()
                && let Some(xml) = crate::infobase::settings_xml_dialect(&Some(
                    crate::infobase::read_settings(path)?,
                ))?
            {
                ensure!(
                    &xml == source.value.xml_version().version_axes().xml_dialect(),
                    "Configuration.xml declares XML 2.22, but --settings selects XML {xml}"
                );
            }
            configured.platform.get_or_insert(source.value);
        }
        &configured
    } else {
        args
    };
    let locale = LocaleKind::parse(args.locale.as_deref())?;
    let platform_8_5 = wants_platform_8_5(args)
        || (args.platform.is_none()
            && args.source_version.is_none()
            && matches!(
                prepared_edt.as_ref().map(|stage| stage.source_version),
                Some(InfobaseConfigSourceVersion::V2_21 | InfobaseConfigSourceVersion::V2_22)
            ));
    let mut initial = InitialRows::generate(locale, platform_8_5)?;
    if wants_file_854(args) {
        if staging {
            crate::file_infobase::require_visible_stage(target)?;
        }
        if let Some(root) = prepared_edt
            .as_ref()
            .map(|stage| stage.stage_root())
            .or(args.import_dir.as_deref())
        {
            let mode =
                crate::file_infobase::require_classic_xml(root).map_err(creation_storage_error)?;
            if apply {
                ibcmd_filedb::ConfigStorage::require_measured_apply(mode)?;
            }
        } else if let Some(path) = args.load_cf.as_deref() {
            require_classic_cf(path, apply).map_err(creation_storage_error)?;
        }
        initial.ibparams_profile = "8.5.4";
        for (name, value) in &mut initial.params {
            match *name {
                "DBNames" => {
                    *value = deflate_raw(include_bytes!(
                        "../docs/apply/evidence/native-create-8.5.4/DBNames.txt"
                    ))?
                }
                "ibparams.inf" => {
                    let random = u64::from_le_bytes(
                        uuid::Uuid::new_v4().as_bytes()[..8].try_into().unwrap(),
                    );
                    *value = format!("\u{feff}{{20,0,0,1,\"\",1200,86400,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,-1,0,4,5,30,\"\",\r\n\
                    {{0,\"\",3,8,3,30,\"\",\"\",\"\",{random},465,1,\"\",\"\",\"\",\"\",160,0,0,0,432000,1,0,0,\"\",1,1,600,0,2,\"/AccessToken\",\"\"}},0,0,0,0,0,432000,0,0,2,0,0,0,\r\n\
                    {{3,6,3,60,\"\",\"\",\"\",0,465,1,\"\",\"\",\"\",\"\",600,0,2,\"\",\"\"}},0,1}}").into_bytes();
                }
                _ => {}
            }
        }
    }

    let mut report = if let Some(db_path) = args.db_path.as_deref() {
        create_file_infobase(db_path, args, locale, &initial)?
    } else {
        let config = resolve_connection(ConnectionRequest {
            settings: args.settings.as_deref(),
            native_config: args.native_config.as_deref(),
            format: None,
            platform: args.platform,
            source_version: args.source_version,
            db_path: None,
            dbms: args.dbms.as_deref(),
            db_server: args.db_server.as_deref(),
            db_name: args.db_name.as_deref(),
            db_user: args.db_user.as_deref(),
            db_pwd: args.db_pwd.as_deref(),
            db_pwd_env: &args.db_pwd_env,
            need: PlatformNeed::Publish,
        })?;
        let import_root = prepared_edt
            .as_ref()
            .map(|stage| stage.stage_root())
            .or(args.import_dir.as_deref());
        if import_root
            .and_then(crate::metadata_model::export::tree_version)
            .as_deref()
            == Some(InfobaseConfigSourceVersion::V2_22.as_str())
        {
            bail!("8.5.4 publication requires a file database (--db-path)");
        }
        if is_postgres(&config.dbms) {
            create_postgres_infobase(&config, args, locale, &initial)?
        } else {
            create_mssql_infobase(&config, args, locale, &initial)?
        }
    };

    if let Some(import_dir) = args.import_dir.as_ref() {
        let effective_source_dir = prepared_edt
            .as_ref()
            .map(|stage| stage.stage_root().to_path_buf())
            .unwrap_or_else(|| import_dir.clone());
        let effective_source_version = args
            .source_version
            .or_else(|| prepared_edt.as_ref().map(|stage| stage.source_version));
        let import_args = InfobaseConfigImportArgs {
            settings: args.settings.clone(),
            native_config: args.native_config.clone(),
            format: None,
            platform: args.platform,
            source_version: effective_source_version,
            db_path: args.db_path.clone(),
            dbms: args.dbms.clone(),
            db_server: args.db_server.clone(),
            db_name: args.db_name.clone(),
            db_user: args.db_user.clone(),
            db_pwd: args.db_pwd.clone(),
            db_pwd_env: args.db_pwd_env.clone(),
            user: None,
            password: None,
            password_env: "IBCMD_USER_PSW".to_string(),
            sqlcmd: args.sqlcmd.clone(),
            trust_server_certificate: args.trust_server_certificate,
            replace_config_save: true,
            allow_non_lab: true,
            batch_size: None,
            path_prefix: Vec::new(),
            files: Vec::new(),
            native_files: None,
            script_output: args.script_output.clone(),
            stage_mode: InfobaseImportStageMode::BaseFree,
            verify: args.verify,
            edt_source_profile: None,
            source_dir: effective_source_dir,
        };
        let mut import_report = crate::infobase::import_config_for(
            &import_args,
            crate::file_infobase::StagePurpose::Creation,
        )?;
        if prepared_edt.is_some() {
            import_report.format = "edt";
            import_report.source_dir =
                crate::infobase::absolute_path(import_dir).unwrap_or_else(|_| import_dir.clone());
        }
        report.import = Some(import_report);
    } else if let Some(load_cf) = args.load_cf.as_ref() {
        let load_args = InfobaseConfigLoadArgs {
            platform: args.platform,
            source_version: args.source_version,
            settings: args.settings.clone(),
            native_config: args.native_config.clone(),
            db_path: args.db_path.clone(),
            dbms: args.dbms.clone(),
            db_server: args.db_server.clone(),
            db_name: args.db_name.clone(),
            db_user: args.db_user.clone(),
            db_pwd: args.db_pwd.clone(),
            db_pwd_env: args.db_pwd_env.clone(),
            sqlcmd: args.sqlcmd.clone(),
            trust_server_certificate: args.trust_server_certificate,
            input: load_cf.clone(),
        };
        report.import = Some(crate::infobase::load_config_for(
            &load_args,
            crate::file_infobase::StagePurpose::Creation,
        )?);
    }

    Ok(report)
}

fn create_file_infobase(
    db_path: &Path,
    args: &InfobaseCreateArgs,
    locale: LocaleKind,
    initial: &InitialRows,
) -> Result<InfobaseCreateReport> {
    for (given, option) in [
        (args.dbms.as_deref(), "--dbms"),
        (args.db_server.as_deref(), "--db-server"),
        (args.db_name.as_deref(), "--db-name"),
        (args.db_user.as_deref(), "--db-user"),
    ] {
        if given.is_some() {
            bail!(
                "--db-path задаёт файловую информационную базу: {option} вместе с ним не указывается"
            );
        }
    }
    let abs = if db_path.is_absolute() {
        db_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(db_path)
    };
    let data_file = ibcmd_filedb::data_file(&abs);
    if data_file.exists() {
        bail!(
            "Файловая информационная база уже существует: {}",
            data_file.display()
        );
    }
    let parent = data_file
        .parent()
        .ok_or_else(|| anyhow!("некорректный путь файловой базы: {}", data_file.display()))?;
    fs::create_dir_all(parent).with_context(|| {
        format!(
            "не удалось создать каталог файловой информационной базы {}",
            parent.display()
        )
    })?;

    let seed_gz: &[u8] = match (locale, wants_file_854(args)) {
        (LocaleKind::RuRu, true) => {
            include_bytes!("resources/file-infobase/ru-854-empty.1CD.gz")
        }
        (LocaleKind::EnUs, true) => {
            include_bytes!("resources/file-infobase/en-854-empty.1CD.gz")
        }
        (LocaleKind::RuRu, false) => FILE_EMPTY_RU_GZ,
        (LocaleKind::EnUs, false) => FILE_EMPTY_EN_GZ,
    };
    let mut decoder = GzDecoder::new(seed_gz);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .context("не удалось распаковать шаблон пустой 1Cv8.1CD")?;

    let tmp_path = data_file.with_extension("1CD.create.tmp");
    {
        let mut out = File::create(&tmp_path)
            .with_context(|| format!("не удалось создать временный файл {}", tmp_path.display()))?;
        out.write_all(&raw)?;
        out.sync_all()?;
    }
    fs::rename(&tmp_path, &data_file).with_context(|| {
        let _ = fs::remove_file(&tmp_path);
        format!("не удалось переместить {}", data_file.display())
    })?;

    let now = Timestamp::now_utc();
    let mut params_rows = initial
        .params
        .iter()
        .map(|(name, bytes)| ConfigRow {
            file_name: (*name).to_string(),
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: bytes.len() as u64,
            binary: bytes.clone(),
        })
        .collect::<Vec<_>>();
    let files_rows = initial
        .files
        .iter()
        .map(|(name, bytes)| ConfigRow {
            file_name: (*name).to_string(),
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: bytes.len() as u64,
            binary: bytes.clone(),
        })
        .collect::<Vec<_>>();

    let patch_result = (|| -> Result<()> {
        let mut session = ibcmd_filedb::open_for_write(&data_file)
            .map_err(|err| anyhow!("не удалось открыть новую 1Cv8.1CD для инициализации: {err}"))?;
        if !wants_file_854(args) {
            // System relation numbers belong to the embedded File schema.
            // The SQL seed can assign another table to the very same number.
            let names = session
                .config_rows("PARAMS")?
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .context("missing File template DBNames")?;
            let target = params_rows
                .iter_mut()
                .find(|row| row.file_name == "DBNames")
                .context("missing initial DBNames")?;
            target.binary = names.binary;
            target.data_size = names.data_size;
        }
        session
            .replace("PARAMS", &params_rows)
            .map_err(|err| anyhow!("не удалось записать PARAMS в новую 1Cv8.1CD: {err}"))?;
        let session = ibcmd_filedb::open_for_write(&data_file).map_err(|err| {
            anyhow!("не удалось повторно открыть новую 1Cv8.1CD для записи FILES: {err}")
        })?;
        session
            .replace("FILES", &files_rows)
            .map_err(|err| anyhow!("не удалось записать FILES в новую 1Cv8.1CD: {err}"))?;
        Ok(())
    })();

    let backup = ibcmd_filedb::backup_file(&data_file);
    let _ = fs::remove_file(&backup);

    if let Err(error) = patch_result {
        let _ = fs::remove_file(&data_file);
        return Err(error);
    }

    Ok(InfobaseCreateReport {
        operation: "infobase create",
        backend: "file-infobase-create",
        dbms: "File".to_string(),
        db_server: String::new(),
        db_name: parent.display().to_string(),
        locale: locale.canonical().to_string(),
        date_offset: 0,
        database_created: true,
        tables_created: 0,
        ibparams_profile: initial.ibparams_profile,
        import: None,
    })
}

fn quote_mssql_ident(ident: &str) -> Result<String> {
    ensure!(!ident.is_empty(), "имя базы данных не может быть пустым");
    ensure!(
        !ident.contains('\0'),
        "имя базы данных содержит нулевой байт"
    );
    Ok(format!("[{}]", ident.replace(']', "]]")))
}

fn quote_pg_ident(ident: &str) -> Result<String> {
    ensure!(!ident.is_empty(), "имя базы данных не может быть пустым");
    ensure!(
        !ident.contains('\0'),
        "имя базы данных содержит нулевой байт"
    );
    Ok(format!("\"{}\"", ident.replace('"', "\"\"")))
}

fn quote_pg_literal(value: &str) -> Result<String> {
    ensure!(
        !value.contains('\0'),
        "строковый литерал содержит нулевой байт"
    );
    Ok(format!("'{}'", value.replace('\'', "''")))
}

fn create_mssql_infobase(
    config: &crate::infobase::ConnectionConfig,
    args: &InfobaseCreateArgs,
    locale: LocaleKind,
    initial: &InitialRows,
) -> Result<InfobaseCreateReport> {
    if args.sqlcmd.is_some() {
        bail!(
            "Параметр `--sqlcmd` команды `infobase create` не поддерживается: используйте встроенный клиент SQL Server (при необходимости с --trust-server-certificate)"
        );
    }
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &config.db_server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: &args.db_pwd_env,
        trust_server_certificate: args.trust_server_certificate || config.trust_server_certificate,
    })?;
    let base_target = sql.target().clone();
    let quoted_db = quote_mssql_ident(&config.db_name)?;
    let target_collation = locale.mssql_collation();

    let master_client = MssqlClient::new(
        SqlTarget {
            database: Some("master".to_string()),
            ..base_target.clone()
        },
        1,
    )?;

    let existing_id = master_client
        .query_scalar(
            "SELECT CAST(DB_ID(@P1) AS bigint)",
            &[SqlParam::Text(&config.db_name)],
        )
        .context("не удалось проверить существование базы данных на SQL Server")?;
    let db_exists = matches!(existing_id, Some(SqlValue::Int(_)));

    let database_created = if !db_exists {
        if !args.create_database {
            bail!(
                "База данных '{}' не существует на сервере '{}'; передайте --create-database для её создания",
                config.db_name,
                config.db_server
            );
        }
        master_client
            .execute(
                &format!("CREATE DATABASE {quoted_db} COLLATE {target_collation}"),
                &[],
            )
            .with_context(|| format!("не удалось создать базу данных '{}'", config.db_name))?;
        true
    } else {
        let current_collation = master_client
            .query_scalar(
                "SELECT CAST(DATABASEPROPERTYEX(@P1, 'Collation') AS nvarchar(128))",
                &[SqlParam::Text(&config.db_name)],
            )
            .context("не удалось прочитать порядок сортировки базы данных")?;
        if let Some(SqlValue::Text(collation)) = current_collation
            && !collation.eq_ignore_ascii_case(target_collation)
        {
            master_client
                .execute(
                    &format!("ALTER DATABASE {quoted_db} COLLATE {target_collation}"),
                    &[],
                )
                .with_context(|| {
                    format!(
                        "не удалось изменить порядок сортировки базы '{}' на {target_collation}",
                        config.db_name
                    )
                })?;
        }
        false
    };

    let db_client = MssqlClient::new(
        SqlTarget {
            database: Some(config.db_name.clone()),
            ..base_target
        },
        1,
    )?;

    let existing_ib = db_client
        .query_scalar(
            "SELECT CAST(OBJECT_ID(N'dbo.IBVersion', N'U') AS bigint)",
            &[],
        )
        .context("не удалось проверить таблицу dbo.IBVersion")?;
    if matches!(existing_ib, Some(SqlValue::Int(_))) {
        bail!(
            "База данных '{}' уже содержит информационную базу (таблица dbo.IBVersion уже существует)",
            config.db_name
        );
    }

    db_client
        .run_script(MSSQL_DDL, ScriptVariables::Literal)
        .with_context(|| {
            format!(
                "не удалось создать служебные таблицы информационной базы '{}'",
                config.db_name
            )
        })?;

    db_client
        .execute(
            "INSERT INTO dbo.IBVersion (IBVersion, PlatformVersionReq) VALUES (@P1, @P2)",
            &[
                SqlParam::I32(IB_VERSION),
                SqlParam::I32(PLATFORM_VERSION_REQ),
            ],
        )
        .context("не удалось записать dbo.IBVersion")?;
    db_client
        .execute(
            "INSERT INTO dbo._YearOffset (Offset) VALUES (@P1)",
            &[SqlParam::I32(args.date_offset)],
        )
        .context("не удалось записать dbo._YearOffset")?;
    db_client
        .execute(
            "INSERT INTO dbo.DBSchema (SerializedData) VALUES (@P1)",
            &[SqlParam::Binary(DB_SCHEMA_BYTES)],
        )
        .context("не удалось записать dbo.DBSchema")?;
    db_client
        .execute(
            "INSERT INTO dbo.SchemaStorage (SchemaID, Status, CurrentSchema, NewGenCreated, NewGenDropped) VALUES (0, 100, @P1, @P2, @P3)",
            &[
                SqlParam::Binary(DB_SCHEMA_BYTES),
                SqlParam::Binary(NEW_GEN_EMPTY),
                SqlParam::Binary(NEW_GEN_EMPTY),
            ],
        )
        .context("не удалось записать dbo.SchemaStorage")?;

    for (name, bytes) in &initial.params {
        db_client
            .execute(
                "INSERT INTO dbo.Params (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo) \
                 VALUES (@P1, CAST(GETDATE() AS datetime2(0)), CAST(GETDATE() AS datetime2(0)), 0, @P2, @P3, 0)",
                &[
                    SqlParam::Text(name),
                    SqlParam::I64(i64::try_from(bytes.len())?),
                    SqlParam::Binary(bytes),
                ],
            )
            .with_context(|| format!("не удалось записать dbo.Params.{name}"))?;
    }
    for (name, bytes) in &initial.files {
        db_client
            .execute(
                "INSERT INTO dbo.Files (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo) \
                 VALUES (@P1, CAST(GETDATE() AS datetime2(0)), CAST(GETDATE() AS datetime2(0)), 0, @P2, @P3, 0)",
                &[
                    SqlParam::Text(name),
                    SqlParam::I64(i64::try_from(bytes.len())?),
                    SqlParam::Binary(bytes),
                ],
            )
            .with_context(|| format!("не удалось записать dbo.Files.{name}"))?;
    }

    Ok(InfobaseCreateReport {
        operation: "infobase create",
        backend: "mssql-infobase-create",
        dbms: config.dbms.clone(),
        db_server: config.db_server.clone(),
        db_name: config.db_name.clone(),
        locale: locale.canonical().to_string(),
        date_offset: args.date_offset,
        database_created,
        tables_created: CREATED_SQL_TABLES,
        ibparams_profile: initial.ibparams_profile,
        import: None,
    })
}

fn pick_postgres_locale(admin: &PgClient, locale: LocaleKind) -> Result<(String, String)> {
    let rows = admin.query_rows(
        "SELECT datcollate::text, datctype::text FROM pg_database WHERE datname = 'template1'",
        &[],
    )?;
    let (tpl_collate, tpl_ctype) = rows
        .first()
        .and_then(|row| Some((row.text(0).ok()?.to_string(), row.text(1).ok()?.to_string())))
        .unwrap_or_else(|| ("ru_RU.UTF-8".to_string(), "ru_RU.UTF-8".to_string()));
    let lower = tpl_collate.to_ascii_lowercase();
    let windows_style = lower.contains("1251")
        || lower.contains("1252")
        || lower.starts_with("russian_")
        || lower.starts_with("english_");

    match locale {
        LocaleKind::RuRu => {
            if lower.starts_with("russian_") || lower.starts_with("ru_ru") {
                Ok((tpl_collate, tpl_ctype))
            } else if windows_style {
                Ok((
                    "Russian_Russia.1251".to_string(),
                    "Russian_Russia.1251".to_string(),
                ))
            } else {
                Ok(("ru_RU.UTF-8".to_string(), "ru_RU.UTF-8".to_string()))
            }
        }
        LocaleKind::EnUs => {
            if lower.starts_with("english_") || lower.starts_with("en_us") {
                Ok((tpl_collate, tpl_ctype))
            } else if windows_style {
                Ok((
                    "English_United States.1252".to_string(),
                    "English_United States.1252".to_string(),
                ))
            } else {
                Ok(("en_US.UTF-8".to_string(), "en_US.UTF-8".to_string()))
            }
        }
    }
}

fn create_postgres_infobase(
    config: &crate::infobase::ConnectionConfig,
    args: &InfobaseCreateArgs,
    locale: LocaleKind,
    initial: &InitialRows,
) -> Result<InfobaseCreateReport> {
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow!("не удалось разобрать параметры подключения PostgreSQL"))?;
    let mut admin_target = target.clone();
    admin_target.database = "postgres".to_string();
    let admin_client = PgClient::new(admin_target);

    let exists = admin_client
        .query_scalar(
            "SELECT 1 FROM pg_database WHERE datname = $1",
            &[SqlParam::Text(&target.database)],
        )
        .context("не удалось проверить существование базы данных в PostgreSQL")?
        .is_some();

    let database_created = if !exists {
        if !args.create_database {
            bail!(
                "База данных '{}' не существует на сервере PostgreSQL '{}'; передайте --create-database для её создания",
                target.database,
                config.db_server
            );
        }
        let (lc_collate, lc_ctype) = pick_postgres_locale(&admin_client, locale)?;
        let quoted_db = quote_pg_ident(&target.database)?;
        let sql = format!(
            "CREATE DATABASE {quoted_db} ENCODING 'UTF8' TEMPLATE template0 LC_COLLATE {} LC_CTYPE {}",
            quote_pg_literal(&lc_collate)?,
            quote_pg_literal(&lc_ctype)?,
        );
        admin_client
            .run_script(&sql, ScriptVariables::Literal)
            .with_context(|| {
                format!(
                    "не удалось создать базу данных PostgreSQL '{}'",
                    target.database
                )
            })?;
        true
    } else {
        false
    };

    let db_client = PgClient::new(target.clone());
    let has_ibversion = db_client
        .query_scalar(
            "SELECT CASE WHEN to_regclass('public.ibversion') IS NOT NULL THEN 1 ELSE 0 END",
            &[],
        )
        .context("не удалось проверить таблицу public.ibversion")?;
    if matches!(has_ibversion, Some(SqlValue::Int(1))) {
        bail!(
            "База данных '{}' уже содержит информационную базу (таблица public.ibversion уже существует)",
            target.database
        );
    }

    db_client
        .run_script(PG_DDL, ScriptVariables::Literal)
        .with_context(|| {
            format!(
                "не удалось создать служебные таблицы и расширения PostgreSQL в базе '{}'",
                target.database
            )
        })?;

    db_client
        .execute(
            "INSERT INTO public.ibversion (ibversion, platformversionreq) VALUES ($1, $2)",
            &[
                SqlParam::I32(IB_VERSION),
                SqlParam::I32(PLATFORM_VERSION_REQ),
            ],
        )
        .context("не удалось записать public.ibversion")?;
    db_client
        .execute(
            "INSERT INTO public.dbschema (serializeddata) VALUES ($1)",
            &[SqlParam::Binary(DB_SCHEMA_BYTES)],
        )
        .context("не удалось записать public.dbschema")?;
    db_client
        .execute(
            "INSERT INTO public.schemastorage (schemaid, status, currentschema, newgencreated, newgendropped) VALUES (0, 100, $1, $2, $3)",
            &[
                SqlParam::Binary(DB_SCHEMA_BYTES),
                SqlParam::Binary(NEW_GEN_EMPTY),
                SqlParam::Binary(NEW_GEN_EMPTY),
            ],
        )
        .context("не удалось записать public.schemastorage")?;

    for (name, bytes) in &initial.params {
        db_client
            .execute(
                "INSERT INTO public.params (filename, creation, modified, attributes, datasize, binarydata, partno) \
                 VALUES ($1::mvarchar, LOCALTIMESTAMP(0), LOCALTIMESTAMP(0), 0, $2, $3, 0)",
                &[
                    SqlParam::Text(name),
                    SqlParam::I64(i64::try_from(bytes.len())?),
                    SqlParam::Binary(bytes),
                ],
            )
            .with_context(|| format!("не удалось записать public.params.{name}"))?;
    }
    for (name, bytes) in &initial.files {
        db_client
            .execute(
                "INSERT INTO public.files (filename, creation, modified, attributes, datasize, binarydata, partno) \
                 VALUES ($1::mvarchar, LOCALTIMESTAMP(0), LOCALTIMESTAMP(0), 0, $2, $3, 0)",
                &[
                    SqlParam::Text(name),
                    SqlParam::I64(i64::try_from(bytes.len())?),
                    SqlParam::Binary(bytes),
                ],
            )
            .with_context(|| format!("не удалось записать public.files.{name}"))?;
    }

    Ok(InfobaseCreateReport {
        operation: "infobase create",
        backend: "postgres-infobase-create",
        dbms: config.dbms.clone(),
        db_server: config.db_server.clone(),
        db_name: config.db_name.clone(),
        locale: locale.canonical().to_string(),
        date_offset: 0,
        database_created,
        tables_created: CREATED_SQL_TABLES,
        ibparams_profile: initial.ibparams_profile,
        import: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_rows_match_native_shapes_for_8327_and_85() {
        let rows_83 = InitialRows::generate(LocaleKind::RuRu, false).unwrap();
        assert_eq!(rows_83.ibparams_profile, "8.3.27");
        assert_eq!(rows_83.params.len(), 6);
        assert_eq!(rows_83.files.len(), 1);
        let ibparams_83 = rows_83
            .params
            .iter()
            .find(|(name, _)| *name == "ibparams.inf")
            .unwrap();
        let text_83 = std::str::from_utf8(&ibparams_83.1).unwrap();
        assert!(text_83.contains("\"/AccessToken\""));

        let rows_85 = InitialRows::generate(LocaleKind::EnUs, true).unwrap();
        assert_eq!(rows_85.ibparams_profile, "8.5");
        let locale_en = rows_85
            .params
            .iter()
            .find(|(name, _)| *name == "locale.inf")
            .unwrap();
        assert!(
            std::str::from_utf8(&locale_en.1)
                .unwrap()
                .contains("\"en_US\"")
        );
        let ibparams_85 = rows_85
            .params
            .iter()
            .find(|(name, _)| *name == "ibparams.inf")
            .unwrap();
        let text_85 = std::str::from_utf8(&ibparams_85.1).unwrap();
        assert!(!text_85.contains("\"/AccessToken\""));
        assert!(text_85.ends_with(",0}"));
    }

    fn file_args(db_dir: &std::path::Path, locale: &str) -> InfobaseCreateArgs {
        InfobaseCreateArgs {
            settings: None,
            native_config: None,
            platform: None,
            source_version: None,
            db_path: Some(db_dir.to_path_buf()),
            dbms: None,
            db_server: None,
            db_name: None,
            db_user: None,
            db_pwd: None,
            db_pwd_env: "IBCMD_DB_PSW".to_string(),
            sqlcmd: None,
            trust_server_certificate: false,
            locale: Some(locale.to_owned()),
            date_offset: 2000,
            create_database: true,
            import_dir: None,
            edt_source_profile: None,
            load_cf: None,
            verify: InfobaseImportVerify::Auto,
            script_output: None,
        }
    }

    #[test]
    fn creates_the_measured_english_file_locale_on_both_profiles() {
        let dir = crate::test_scratch::TestScratch::new("infobase_create_english");
        for (name, version) in [
            ("27", InfobaseConfigSourceVersion::V2_20),
            ("85", InfobaseConfigSourceVersion::V2_21),
        ] {
            let path = dir.join(name);
            let mut args = file_args(&path, "en_US");
            args.source_version = Some(version);
            let report = create_infobase(&args).unwrap();
            assert_eq!(report.locale, "en_US");
            let mut db = ibcmd_filedb::FileDb::open(&path).unwrap();
            assert_eq!(db.locale(), "en_US");
            let params = db.config_rows("PARAMS").unwrap();
            let locale = params
                .iter()
                .find(|row| row.file_name == "locale.inf")
                .unwrap();
            assert!(
                std::str::from_utf8(&locale.binary)
                    .unwrap()
                    .contains("\"en_US\"")
            );
            for table in ["CONFIG", "CONFIGSAVE", "PARAMS", "FILES"] {
                db.verify_index(table).unwrap();
            }
        }
    }

    #[test]
    fn file_854_templates_start_without_users_or_configuration() {
        let dir = crate::test_scratch::TestScratch::new("file_854_templates");
        for locale in ["ru_RU", "en_US"] {
            let path = dir.join(locale);
            let mut args = file_args(&path, locale);
            args.source_version = Some(InfobaseConfigSourceVersion::V2_22);
            let report = create_infobase(&args).unwrap();
            assert_eq!(report.ibparams_profile, "8.5.4");
            let mut db = ibcmd_filedb::FileDb::open(&path).unwrap();
            assert_eq!(db.locale(), locale);
            for table in [
                "CONFIG",
                "CONFIGSAVE",
                "V8USERS",
                "_EXTENSIONSINFO",
                "_EXTENSIONSINFONGS",
            ] {
                assert!(db.rows(table).unwrap().is_empty(), "{locale} {table}");
            }
        }
    }

    #[test]
    fn file_registry_references_resolve_to_the_seed_schema() -> Result<()> {
        use crate::restructure::{names::DbNames, schema::DbSchema};
        let dir = crate::test_scratch::TestScratch::new("file-register-seed");
        for locale in ["ru_RU", "en_US"] {
            let path = dir.join(locale);
            let mut args = file_args(&path, locale);
            args.source_version = Some(InfobaseConfigSourceVersion::V2_20);
            create_infobase(&args)?;
            let mut db = ibcmd_filedb::FileDb::open(&path)?;
            let params = db.config_rows("PARAMS")?;
            let names = DbNames::parse_row(
                &params
                    .iter()
                    .find(|r| r.file_name == "DBNames")
                    .unwrap()
                    .binary,
            )?;
            let rows = db.rows("DBSCHEMA")?;
            let ibcmd_filedb::Cell::Binary(schema) = &rows[0][0] else {
                panic!("expected DBSchema bytes")
            };
            let schema = DbSchema::parse_strict(schema)?;
            for table in [
                "ExtensionsInfo",
                "ExtensionsInfoNGS",
                "ExtensionsRestruct",
                "ExtensionsRestructNGS",
            ] {
                assert_eq!(
                    names
                        .entries
                        .iter()
                        .find(|e| e.kind == table)
                        .unwrap()
                        .number,
                    schema.named(table)?.number()?,
                    "{locale} {table}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn creates_file_infobase_and_initializes_unique_params() {
        let dir = crate::test_scratch::TestScratch::new("infobase_create_file");
        let db_dir = dir.join("new-ib");
        let args = file_args(&db_dir, "ru_RU");
        let report = create_infobase(&args).unwrap();
        assert_eq!(report.backend, "file-infobase-create");
        assert!(report.database_created);
        assert!(db_dir.join("1Cv8.1CD").is_file());
        assert!(!ibcmd_filedb::backup_file(&db_dir).exists());

        let mut db = ibcmd_filedb::FileDb::open(&db_dir).unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        assert_eq!(params.len(), 6);
        let locale_row = params
            .iter()
            .find(|row| row.file_name == "locale.inf")
            .unwrap();
        assert!(
            std::str::from_utf8(&locale_row.binary)
                .unwrap()
                .contains("\"ru_RU\"")
        );
        // Second create on same path must refuse cleanly.
        assert!(create_infobase(&args).is_err());
    }
}
