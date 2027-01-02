//! `infobase config import --db-path` (#374): the import of an XML tree into
//! a file infobase.
//!
//! Full imports plan from the visible main configuration. Classic stores
//! receive a complete CONFIGSAVE stage. Object stores receive a generation
//! and a version marker. Both use the same XML verification before writing.
//! Selected imports and combined creation retain their classic stage contract.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_filedb::{
    ConfigHead, ConfigRow, ConfigStorage, ObjectConfigRow, ObjectConfigSource, Timestamp,
    WriteSession,
};
use ibcmd_restructure::configuration_service::{
    CompatibilityMode, ConfigurationVersion, inflate_complete_row_bounded, parse_version_plain,
};
use ibcmd_schema::dcs_picture_values::{
    EmptyPictureSpelling, empty_readable_value, empty_stored_value,
};

use crate::cli::{InfobaseConfigImportArgs, InfobaseImportStageMode, InfobaseImportVerify};
use crate::infobase::{ConnectionConfig, InfobaseConfigImportReport, absolute_path};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::platform::PlatformSpec;

mod selected;
pub(crate) use selected::import_mssql_scalar as import_selected_mssql_scalar;
pub(crate) use selected::import_postgres as import_selected_postgres;

/// A stored row longer than this is written as several parts, each carrying
/// the whole row's size, as the platform splits it (10 000 000 bytes,
/// measured on 8.5.1.1150 file infobases).
const PART_BYTES: usize = ibcmd_config_apply::portable::CONFIG_ROW_PART_BYTES;

/// Only this fixed diagnostic may cross the MCP error boundary.
#[derive(Debug)]
pub(crate) struct InvisibleStage;

impl std::fmt::Display for InvisibleStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "Платформа 8.5.4.2145 не увидит конфигурацию из CONFIGSAVE в новой файловой базе. \
             Создайте базу отдельно и выполните полный импорт XML. Для применения \
             используйте штатный ibcmd. Для частичной загрузки нужна база с классическим \
             хранением, например в режиме Version8_3_27.",
        )
    }
}

impl std::error::Error for InvisibleStage {}

pub(crate) fn require_visible_stage(platform: Option<PlatformSpec>) -> Result<()> {
    if platform.is_some_and(|p| p.display() == "8.5.4.2145") {
        return Err(InvisibleStage.into());
    }
    Ok(())
}

pub(crate) fn stage_warning(
    storage: ConfigStorage,
    platform: Option<PlatformSpec>,
) -> Result<Option<&'static str>> {
    match storage {
        ConfigStorage::Classic => return Ok(None),
        ConfigStorage::FutureObjects(mode) => {
            bail!("Режим совместимости {mode} новее 8.5.4. Используйте штатный ibcmd.")
        }
        ConfigStorage::Objects => {}
    }
    require_visible_stage(platform)?;
    Ok(Some(
        "Платформа 8.5.4 увидит конфигурацию только после применения. Из каталога с файлом 1Cv8.1CD выполните ibcmd-rs infobase config apply --platform=8.5.4 --db-path=.",
    ))
}

/// Creation checks an exact CONFIGSAVE receipt before combined apply.
/// It does not opt into generation publication.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StagePurpose {
    Command,
    Creation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StageStorage {
    Classic,
    Classic854,
    Objects,
}

const APPLY_WARNING: &str = "Конфигурация подготовлена в хранилище 8.5.4. Для применения изменений используйте штатный ibcmd 8.5.4 (infobase config apply).";

const NATIVE_APPLY_WARNING: &str =
    "Для применения этой конфигурации используйте штатный ibcmd 8.5.4 (infobase config apply).";
const HIDDEN_STAGE_WARNING: &str = "Штатный ibcmd 8.5.4 не видит подготовку в CONFIGSAVE. Чтобы заменить её, выполните ibcmd-rs infobase config reset. Затем повторите импорт или загрузку и примените конфигурацию штатным ibcmd 8.5.4.";
const CONVERSION_WARNING: &str = "Конфигурация подготовлена в CONFIGSAVE. Для перехода в хранилище объектов используйте штатный ibcmd 8.5.4 (infobase config apply).";

fn apply_warning(mode: CompatibilityMode, fallback: Option<&'static str>) -> Option<&'static str> {
    if mode == CompatibilityMode::ORDINARY_ONLY {
        Some(
            "Конфигурация подготовлена. Платформа 8.5.4 не применяет конфигурации в режиме Version8_1.",
        )
    } else if mode.is_future() {
        Some("Конфигурация подготовлена. Для применения нужна версия платформы новее 8.5.4.")
    } else if !mode.can_apply_classic() {
        fallback.or(Some(NATIVE_APPLY_WARNING))
    } else {
        fallback
    }
}

fn classic_warning(mode: CompatibilityMode, current: Option<u32>) -> Option<&'static str> {
    let warning = if mode.uses_objects() {
        Some(CONVERSION_WARNING)
    } else if current.is_some_and(|old| old != mode.packed()) {
        Some(
            "ibcmd-rs не применит смену режима совместимости. Используйте штатный ibcmd 8.5.4 (infobase config apply).",
        )
    } else {
        None
    };
    apply_warning(mode, warning)
}

struct Publication {
    backend: &'static str,
    counts: (usize, usize),
    backup: PathBuf,
    warning: Option<&'static str>,
}

impl Publication {
    fn classic(report: ibcmd_filedb::ReplaceReport, warning: Option<&'static str>) -> Self {
        Self {
            backend: "file-infobase-configsave-stage",
            counts: (report.rows_before, report.rows_after),
            backup: report.backup,
            warning,
        }
    }
}

/// The planner produces contiguous parts in ascending order. Move version
/// first so the writer can check the marker without spooling the other rows.
fn object_input(mut rows: Vec<ConfigRow>) -> ibcmd_filedb::Result<Vec<ObjectConfigRow>> {
    let version = rows
        .iter()
        .position(|row| row.file_name == "version")
        .ok_or_else(|| ibcmd_filedb::Error::Refused("missing version".into()))?;
    rows.rotate_left(version);
    let mut input = Vec::new();
    let mut parts = rows.into_iter().peekable();
    while let Some(first) = parts.next() {
        let name = first.file_name;
        let invalid = || ibcmd_filedb::Error::Refused(format!("invalid stage parts for {name}"));
        if first.part_no != 0 || first.attributes != 0 {
            return Err(invalid());
        }
        let mut binary = first.binary;
        let mut next = 1_u32;
        while let Some(part) = parts.next_if(|part| part.file_name == name) {
            if part.part_no != next || part.data_size != first.data_size || part.attributes != 0 {
                return Err(invalid());
            }
            binary
                .try_reserve(part.binary.len())
                .map_err(|_| invalid())?;
            binary.extend(part.binary);
            next = next.checked_add(1).ok_or_else(invalid)?;
        }
        if binary.len() as u64 != first.data_size {
            return Err(invalid());
        }
        input.push(ObjectConfigRow {
            name,
            binary,
            version: None,
        });
    }
    Ok(input)
}

fn publish_objects(
    session: WriteSession,
    identity: &str,
    source: ObjectConfigSource,
    platform: Option<PlatformSpec>,
    stage: &mut Stage,
    check: impl FnMut(&fs::Metadata) -> ibcmd_filedb::Result<()>,
) -> Result<Publication> {
    let rows = object_input(std::mem::take(&mut stage.rows))?;
    let prepared = session
        .prepare_object_configuration_at_snapshot_guarded(
            identity,
            source,
            rows.into_iter().map(Ok),
            check,
        )
        .map_err(|error| match error {
            ibcmd_filedb::Error::Refused(_)
            | ibcmd_filedb::Error::Unsupported(_)
            | ibcmd_filedb::Error::Corrupt(_) => anyhow::Error::new(error).context(
                "Не удалось подготовить конфигурацию в хранилище 8.5.4. Используйте штатный ibcmd.",
            ),
            _ => anyhow::Error::new(error),
        })?;
    Ok(Publication {
        backend: "file-infobase-object-stage",
        counts: (prepared.rows_before, prepared.rows_after),
        backup: prepared.backup,
        warning: (prepared.requires_native_apply
            || platform.is_some_and(|p| p.has_only_format_evidence()))
        .then_some(APPLY_WARNING),
    })
}

/// Check the input before compilation or creation. The actual version row
/// is also checked under the writer lock before publishing CONFIGSAVE.
pub(crate) fn require_classic_xml(root: &Path) -> Result<u32> {
    let facts = tree_configuration_facts(root, true)?;
    ConfigStorage::require_classic_mode(facts.compatibility, facts.features)?;
    Ok(facts.compatibility)
}

/// XML 2.21 alone does not distinguish the two measured DCS writers. Read
/// only canonical empty settings values, never named pictures or XML text.
/// The compiler and both verification exports must share one spelling.
fn source_picture_spelling(root: &Path) -> Result<Option<EmptyPictureSpelling>> {
    use ibcmd_schema::dcs_picture_values::VALUE_TAG;
    use quick_xml::{NsReader, events::Event, name::ResolveResult};

    const SCHEMA: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/schema";
    const CORE: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/core";
    let stored = empty_stored_value();
    let mut spelling = None;
    for path in crate::source_listing::walk(root)?.files {
        if !path.ends_with("Ext/Template.xml") {
            continue;
        }
        crate::cancel::check()?;
        let file = fs::File::open(&path).with_context(|| format!("open {}", path.display()))?;
        let mut reader = NsReader::from_reader(std::io::BufReader::new(file));
        let mut buffer = Vec::new();
        let mut depth = 0usize;
        loop {
            buffer.clear();
            let (namespace, event) = reader
                .read_resolved_event_into(&mut buffer)
                .with_context(|| format!("read {}", path.display()))?;
            match event {
                Event::Start(tag) => {
                    if depth == 0
                        && (tag.local_name().as_ref() != b"DataCompositionSchema"
                            || !matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == SCHEMA))
                    {
                        break;
                    }
                    depth += 1;
                }
                Event::End(_) => {
                    depth = depth.checked_sub(1).context("unmatched template end tag")?;
                    if depth == 0 {
                        break;
                    }
                }
                Event::Empty(_) if depth == 0 => break,
                Event::Empty(tag)
                    if tag.name().as_ref() == VALUE_TAG.as_bytes()
                        && matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == CORE) =>
                {
                    let value = format!("<{}/>\r\n", std::str::from_utf8(&tag)?);
                    let found = if value == stored {
                        EmptyPictureSpelling::Stored
                    } else if value == empty_readable_value(depth + 1) {
                        EmptyPictureSpelling::Readable
                    } else {
                        continue;
                    };
                    ensure!(
                        spelling.is_none_or(|previous| previous == found),
                        "{}: conflicting XML 2.21 empty DCS picture spellings",
                        path.display()
                    );
                    spelling = Some(found);
                }
                Event::Eof => break,
                _ => {}
            }
        }
    }
    Ok(spelling)
}

pub(crate) fn import(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
    purpose: StagePurpose,
) -> Result<InfobaseConfigImportReport> {
    if args.native_files.is_some() {
        return selected::import(config, args);
    }
    let data_file = config
        .file_infobase
        .as_deref()
        .ok_or_else(|| anyhow!("no file infobase"))?;
    let (source_root, selected_version) = import_source(config, args)?;
    // A JSON profile can explicitly select older XML for an 8.5.4 base.
    // New descriptors still use V79. Only the overlay and verification
    // export use the source dialect.
    let writer_version = config.import_writer_version(selected_version)?;
    let source_version = if writer_version == InfobaseConfigSourceVersion::V2_22 {
        let declared = crate::settings::source_tree_platform(&source_root)?
            .context("Configuration.xml declares no source version")?
            .value
            .xml_version();
        ensure!(
            selected_version == writer_version || selected_version == declared,
            "Configuration.xml is XML {}, but the selected source dialect is {}",
            declared.as_str(),
            selected_version.as_str()
        );
        declared
    } else {
        selected_version
    };
    if source_version != writer_version {
        // Unprofiled exports use readable empty pictures and no 8.5.4 button
        // default. The 8.5.1 release profile retains the stored spelling.
        crate::platform::clear_export_platform();
        if source_version == InfobaseConfigSourceVersion::V2_21
            && source_picture_spelling(&source_root)? == Some(EmptyPictureSpelling::Stored)
        {
            let release = crate::platform::for_xml_version(source_version)?;
            crate::platform::note_export_platform(release);
        }
    }
    // The lock is taken before the tree is compiled and held until the stage
    // is written: an open infobase is refused at once, and nothing changes
    // CONFIG between the read the stage is built on and the write.
    let mut session = ibcmd_filedb::open_for_write(data_file).map_err(|err| anyhow!("{err}"))?;
    let objects = purpose == StagePurpose::Command
        && session.configuration_storage()? == ConfigStorage::Objects;
    let (stage, written) = if objects {
        let identity = session.snapshot()?;
        let main = session
            .object_configuration(ConfigHead::Main)?
            .context("File configuration storage changed")?;
        ensure!(
            main.classic_staged_rows == 0,
            "В CONFIGSAVE уже есть подготовленная конфигурация. Чтобы заменить её, выполните ibcmd-rs infobase config reset и повторите импорт."
        );
        let target = crate::mssql_dump::FileInfobaseConfig {
            published: main.rows,
            stored_names: main.names,
        };
        let (mut stage, mode) = plan_target(
            target,
            &source_root,
            source_version,
            writer_version,
            config.staging_platform,
            args,
            StageStorage::Objects,
        )?;
        let mut cancelled = None;
        let result = publish_objects(
            session,
            &identity,
            ObjectConfigSource::Import,
            config.file_platform,
            &mut stage,
            |_| {
                crate::cancel::check().map_err(|error| {
                    let message = error.to_string();
                    cancelled = Some(error);
                    ibcmd_filedb::Error::Refused(message)
                })
            },
        );
        if let Some(error) = cancelled {
            return Err(error.into());
        }
        let mut publication = result?;
        publication.warning = apply_warning(mode, publication.warning);
        (stage, publication)
    } else {
        let storage = session.require_main_config()?;
        let warning = stage_warning(storage, config.file_platform)?;
        let file_854 = session.has_object_tables()? || config.targets_file_854()?;
        if file_854 && purpose == StagePurpose::Creation {
            require_classic_xml(&source_root)?;
        }
        let target = crate::mssql_dump::file_infobase_config(session.config_rows("CONFIG")?)?;
        let staging = if file_854 {
            StageStorage::Classic854
        } else {
            StageStorage::Classic
        };
        let current_mode = if staging == StageStorage::Classic854 {
            target
                .published
                .get("version")
                .map(|bytes| decode_file_version(bytes).map(|row| row.compatibility))
                .transpose()?
        } else {
            None
        };
        let (stage, mode) = plan_target(
            target,
            &source_root,
            source_version,
            writer_version,
            config.staging_platform,
            args,
            staging,
        )?;
        if staging == StageStorage::Classic || purpose == StagePurpose::Creation {
            session.require_config_write(&stage.rows)?;
        }
        let written = session
            .replace("CONFIGSAVE", &stage.rows)
            .with_context(|| format!("не удалось записать CONFIGSAVE в {}", data_file.display()))?;
        let mut publication = Publication::classic(written, warning);
        if storage == ConfigStorage::Objects && !mode.can_apply_classic() {
            publication.warning = apply_warning(mode, Some(HIDDEN_STAGE_WARNING));
        } else if staging == StageStorage::Classic854 && purpose == StagePurpose::Command {
            publication.warning = classic_warning(mode, current_mode);
        }
        (stage, publication)
    };
    let mut report = stage.report(
        config,
        source_root,
        Some(source_version),
        written.backend,
        written.counts,
        Some(written.backup),
    );
    report.warning = written.warning;
    if objects {
        report.expected_stage = None;
    }
    Ok(report)
}

/// The source tree and the selected XML dialect.
pub(crate) fn import_source(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<(PathBuf, InfobaseConfigSourceVersion)> {
    if !args.path_prefix.is_empty() {
        bail!(
            "path-prefix is not supported by whole-tree file import; use the verified editor partial import API"
        );
    }
    if !args.files.is_empty() {
        bail!("Частичная загрузка файлов в эту информационную базу пока не поддерживается");
    }
    let source_root = absolute_path(&args.source_dir)?;
    if !source_root.is_dir() {
        bail!(
            "каталог файлов конфигурации не найден: {}",
            args.source_dir.display()
        );
    }
    let source_version = if config.xml_version_given {
        config.legacy_source_version()?
    } else {
        let found = crate::metadata_model::export::tree_version(&source_root)
            .unwrap_or_else(|| InfobaseConfigSourceVersion::V2_20.as_str().to_string());
        <InfobaseConfigSourceVersion as clap::ValueEnum>::from_str(&found, true).map_err(|_| {
            anyhow!(
                "версия XML {found} дерева {} не поддерживается",
                source_root.display()
            )
        })?
    };
    Ok((source_root, source_version))
}

/// The `CONFIGSAVE` stage of an import, built over the target's `CONFIG`
/// rows and checked before anything is written.
pub(crate) struct Stage {
    /// The rows to write, parts split, `deleted` last when present.
    pub(crate) rows: Vec<ConfigRow>,
    pub(crate) expected_stage: ibcmd_config_apply::snapshot::StageIdentity,
    base_free: bool,
    reason: String,
    target_rows: usize,
    verification: Option<crate::mssql::StageVerification>,
}

fn stage_identity(rows: &[ConfigRow]) -> Result<ibcmd_config_apply::snapshot::StageIdentity> {
    ibcmd_config_apply::snapshot::StageIdentity::from_parts(rows.iter().map(|row| {
        (
            row.file_name.as_str(),
            row.part_no,
            row.attributes,
            row.data_size,
            row.binary.as_slice(),
        )
    }))
}

fn decode_file_version(packed: &[u8]) -> Result<ConfigurationVersion> {
    let limit = ConfigStorage::MAX_VERSION_BYTES;
    ensure!(packed.len() as u64 <= limit, "oversized file version");
    parse_version_plain(&inflate_complete_row_bounded(packed, limit as usize)?)
}

fn normalize_file_version(
    packed: &mut Vec<u8>,
    service: &ConfigurationVersion,
    current: Option<&[u8]>,
) -> Result<CompatibilityMode> {
    let mode = service.file_mode(false).map_err(|error| {
        anyhow!(
            "Строка version режима {} не поддерживается в файловой базе 8.5.4 ({error}). Используйте штатный ibcmd.",
            service.compatibility
        )
    })?;
    // Apply compares the entire version text. Preserve an earlier writer's
    // 217 row only when the incoming configuration has the same features.
    if let Some(bytes) = current {
        let old = decode_file_version(bytes)?;
        old.file_mode(false)?;
        if old.compatibility == service.compatibility && old.features == service.features {
            *packed = bytes.to_vec();
            return Ok(mode);
        }
    }
    if service.format != mode.file_format() && service.features.is_empty() {
        *packed = ibcmd_restructure::names::deflate(&mode.file_version(false))?;
    }
    Ok(mode)
}

/// Builds the stage of `source_root` over the target's `CONFIG` rows: the
/// whole configuration compiled from the tree when `CONFIG` holds none of
/// it, else the tree loaded onto its rows (see the module docs).
pub(crate) fn plan_stage(
    config_rows: Vec<ConfigRow>,
    source_root: &Path,
    source_version: InfobaseConfigSourceVersion,
    platform: Option<PlatformSpec>,
    args: &InfobaseConfigImportArgs,
) -> Result<Stage> {
    let target = crate::mssql_dump::file_infobase_config(config_rows)?;
    Ok(plan_target(
        target,
        source_root,
        source_version,
        source_version,
        platform,
        args,
        StageStorage::Classic,
    )?
    .0)
}

fn plan_target(
    target: crate::mssql_dump::FileInfobaseConfig,
    source_root: &Path,
    source_version: InfobaseConfigSourceVersion,
    writer_version: InfobaseConfigSourceVersion,
    platform: Option<PlatformSpec>,
    args: &InfobaseConfigImportArgs,
    storage: StageStorage,
) -> Result<(Stage, CompatibilityMode)> {
    let objects = storage == StageStorage::Objects;
    let facts = tree_configuration_facts(source_root, storage != StageStorage::Classic)?;
    let mode = if storage == StageStorage::Classic {
        CompatibilityMode::from_stored(facts.compatibility)?
    } else {
        CompatibilityMode::from_packed(facts.compatibility)?
    };
    let configuration = facts.uuid;
    let target_name = if objects { "main:head" } else { "CONFIG" };
    let (base_free, reason) = match args.stage_mode {
        InfobaseImportStageMode::BaseFree => (true, "asked for (--base-free)".to_string()),
        InfobaseImportStageMode::Patch => (false, "asked for".to_string()),
        InfobaseImportStageMode::Auto => {
            if target.published.is_empty() {
                (true, format!("the target's {target_name} is empty"))
            } else if target.published.contains_key(&configuration) {
                // A patch reuses the descriptor and service rows. A mode
                // change needs both rebuilt, including the V79 properties.
                let changed = if storage == StageStorage::Classic {
                    false
                } else {
                    let current = target
                        .published
                        .get("version")
                        .context("missing target version")?;
                    let old = decode_file_version(current)?;
                    old.compatibility != facts.compatibility || old.features != facts.features
                };
                if changed {
                    (
                        true,
                        "configuration compatibility or features changed".to_string(),
                    )
                } else {
                    (
                        false,
                        format!(
                            "the target's {target_name} ({} rows) holds configuration {configuration}",
                            target.published.len()
                        ),
                    )
                }
            } else {
                (
                    true,
                    format!(
                        "the target's {target_name} ({} rows) holds no row of configuration {configuration}",
                        target.published.len()
                    ),
                )
            }
        }
    };
    if !base_free && !target.published.contains_key(&configuration) {
        bail!(
            "в {target_name} информационной базы нет конфигурации {configuration}: загрузите дерево без --patch"
        );
    }
    let crate::mssql_dump::FileInfobaseConfig {
        published,
        stored_names,
    } = target;

    let current = if storage == StageStorage::Classic854 {
        published.get("version").cloned()
    } else {
        None
    };
    let mut warnings = Vec::new();
    let fresh_import = base_free && published.is_empty();
    let mut added_forms = Vec::new();
    let mut entries = if base_free {
        crate::mssql::base_free_cf::file_import_entries(
            source_root,
            writer_version,
            platform.map(|target| target.xml_version().as_str()),
            &published,
            &mut warnings,
        )?
    } else {
        load_onto_target(
            source_root,
            published,
            source_version,
            platform,
            args,
            &mut warnings,
            &mut added_forms,
        )?
    };
    for service in ["root", "version", "versions"] {
        if !entries.contains_key(service) {
            bail!("стадия загрузки без строки {service}: конфигурация не собрана");
        }
    }

    if storage != StageStorage::Classic {
        let version = entries.get_mut("version").context("missing version")?;
        let service = decode_file_version(version)?;
        ensure!(
            service.compatibility == facts.compatibility
                && service
                    .features
                    .iter()
                    .map(String::as_str)
                    .eq(facts.features),
            "stage version differs from Configuration.xml (expected mode {})",
            facts.compatibility
        );
        normalize_file_version(version, &service, current.as_deref())?;
    }

    // The rows of the target the configuration no longer has: the apply
    // removes what the `deleted` row lists.
    let deleted = stored_names
        .iter()
        .filter(|name| !entries.contains_key(*name))
        .cloned()
        .collect::<Vec<_>>();

    let verification =
        if crate::mssql::stage_guard_wanted(!matches!(args.verify, InfobaseImportVerify::Off)) {
            let staged = entries
                .iter()
                .map(|(name, bytes)| crate::mssql_dump::StagedRow {
                    file_name: name,
                    bytes,
                })
                .collect::<Vec<_>>();
            let mut verified = crate::mssql::verify_staged_state(
                &crate::mssql::GuardRequest {
                    kind: if fresh_import {
                        crate::mssql::StageKind::FreshImport
                    } else if base_free {
                        crate::mssql::StageKind::BaseFree
                    } else {
                        crate::mssql::StageKind::Patch
                    },
                    source_root,
                    tree: crate::mssql::TreeFiles::Unlisted,
                    original: None,
                    added_forms: &added_forms,
                    removed: &[],
                    path_prefix: &[],
                    source_version: Some(source_version),
                },
                crate::mssql_dump::StateBase::Nothing,
                &staged,
            )?;
            crate::mssql::merge_form_warnings(&mut verified.warnings, warnings);
            Some(verified)
        } else {
            for warning in warnings {
                eprintln!("[WARN] {warning}");
            }
            None
        };

    let rows = stage_rows(&entries, &deleted)?;
    let expected_stage = stage_identity(&rows)?;
    Ok((
        Stage {
            rows,
            expected_stage,
            base_free,
            reason,
            target_rows: stored_names.len(),
            verification,
        },
        mode,
    ))
}

/// `infobase config load <file.cf>` into a file infobase (#353).
pub(crate) fn load_cf(
    config: &ConnectionConfig,
    input: &Path,
    purpose: StagePurpose,
) -> Result<InfobaseConfigImportReport> {
    load_cf_with_check(config, input, purpose, &mut || {
        crate::cancel::check().map_err(Into::into)
    })
}

fn load_cf_with_check(
    config: &ConnectionConfig,
    input: &Path,
    purpose: StagePurpose,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<InfobaseConfigImportReport> {
    let data_file = config
        .file_infobase
        .as_deref()
        .ok_or_else(|| anyhow!("no file infobase"))?;
    let mut session = ibcmd_filedb::open_for_write(data_file).map_err(|err| anyhow!("{err}"))?;
    if purpose == StagePurpose::Creation {
        session.require_main_config()?;
    }
    let source = ibcmd_config_apply::snapshot::file::read_for_cf_stage(&mut session)?;
    let objects = purpose == StagePurpose::Command && source.storage == ConfigStorage::Objects;
    let warning = if objects {
        None
    } else {
        stage_warning(source.storage, config.file_platform)?
    };
    let mut entries = cf_entries(input)?;
    let mut mode = None;
    let mut hidden_unmeasured = false;
    let mut current_mode = None;
    if session.has_object_tables()? || config.targets_file_854()? {
        let version = entries
            .get_mut("version")
            .context("missing version in CF stage")?;
        let service = decode_file_version(version)?;
        ensure!(
            service.compatibility != crate::metadata_model::root::VERSION_8_1_PACKED,
            "Несоответствие режима совместимости информационной базы. Для изменения режима совместимости используйте платформу 1С:Предприятие версии 8.2 или 8.3."
        );
        let current = if source.storage == ConfigStorage::Classic {
            source
                .configuration
                .active
                .iter()
                .find(|row| row.name.eq_ignore_ascii_case("version"))
                .map(|row| row.bytes.as_slice())
        } else {
            None
        };
        let incoming = normalize_file_version(version, &service, current)?;
        if purpose == StagePurpose::Command {
            current_mode = current
                .map(decode_file_version)
                .transpose()?
                .map(|v| v.compatibility);
            mode = Some(incoming);
        } else if source.storage == ConfigStorage::Objects && !incoming.can_apply_classic() {
            hidden_unmeasured = true;
        }
    }
    let (mut stage, _) = plan_cf_stage_entries(&source.configuration.active, entries)?;
    if mode.is_none() {
        session.require_config_write(&stage.rows)?;
    }
    source.require_current(&session)?;
    check()?;
    // The writer checks once before work and once after the verified
    // private generation, before it publishes either image or backup.
    let mut rejected = None;
    let guard = |_: &fs::Metadata| match check() {
        Ok(()) => Ok(()),
        Err(error) => {
            let message = error.to_string();
            rejected = Some(error);
            Err(ibcmd_filedb::Error::Refused(message))
        }
    };
    let result = if objects {
        publish_objects(
            session,
            source.source_identity(),
            ObjectConfigSource::CfLoad,
            config.file_platform,
            &mut stage,
            guard,
        )
    } else {
        session
            .mutate_at_snapshot_guarded(
                source.source_identity(),
                &[ibcmd_filedb::Mutation::Config {
                    table: "CONFIGSAVE",
                    rows: &stage.rows,
                }],
                guard,
            )
            .with_context(|| format!("не удалось записать CONFIGSAVE в {}", data_file.display()))
            .and_then(|mut written| {
                ensure!(
                    written.len() == 1,
                    "CF File publication returned unexpected mutation reports"
                );
                Ok(Publication::classic(written.remove(0), warning))
            })
    };
    if let Some(error) = rejected {
        return Err(error.context("CF File publication refused"));
    }
    let written = result?;
    let mut report = stage.load_report(
        config,
        input,
        written.backend,
        written.counts,
        Some(written.backup),
    );
    report.warning = match mode {
        Some(mode) if !objects => classic_warning(mode, current_mode),
        Some(mode) => apply_warning(mode, written.warning),
        None if hidden_unmeasured => Some(HIDDEN_STAGE_WARNING),
        None => written.warning,
    };
    if objects {
        report.expected_stage = None;
    }
    Ok(report)
}

/// The stage of a `.cf` over the target's `CONFIG` rows: packed elements
/// unchanged except for the measured ordinary archive versions conversion,
/// then `deleted` naming what the target stores and the file
/// does not. The file replaces the whole main configuration.
pub(crate) fn plan_cf_stage_from_snapshot(
    active: &[ibcmd_config_apply::snapshot::StoredRow],
    input: &Path,
) -> Result<Stage> {
    Ok(plan_cf_stage_entries(active, cf_entries(input)?)?.0)
}

fn cf_entries(input: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    Ok(crate::mssql::cf_load_stage::cf_load_rows(input)?
        .into_iter()
        .map(|row| (row.file_name, row.blob))
        .collect())
}

pub(crate) fn plan_cf_stage_entries(
    active: &[ibcmd_config_apply::snapshot::StoredRow],
    entries: BTreeMap<String, Vec<u8>>,
) -> Result<(Stage, usize)> {
    let stored_names = ibcmd_config_apply::config_reset::ordinary_active_inventory(active)?;
    let spelling = stored_names
        .iter()
        .map(|name| (name.to_lowercase(), name))
        .collect::<BTreeMap<_, _>>();
    for name in entries.keys() {
        crate::cancel::check()?;
        ensure!(
            spelling
                .get(&name.to_lowercase())
                .is_none_or(|stored| *stored == name),
            "CF row name differs from the existing physical identity: {name}"
        );
    }
    let deleted = stored_names
        .iter()
        .filter(|name| !entries.contains_key(*name))
        .cloned()
        .collect::<Vec<_>>();
    let rows = stage_rows_with_check(&entries, &deleted, &mut || {
        crate::cancel::check().map_err(Into::into)
    })?;
    let expected_stage = stage_identity(&rows)?;
    Ok((
        Stage {
            rows,
            expected_stage,
            base_free: true,
            reason: format!(
                "the .cf replaces the main configuration ({} elements)",
                entries.len()
            ),
            target_rows: stored_names.len(),
            verification: None,
        },
        deleted.len(),
    ))
}

/// Verify only the planned CONFIGSAVE mutation on the held SQL connection;
/// all other represented core bytes and timestamps must be unchanged.
pub(crate) fn verify_cf_stage_postimage(
    before: &ibcmd_config_apply::snapshot::ConfigurationSnapshot,
    after: &ibcmd_config_apply::snapshot::ConfigurationSnapshot,
    expected: &[ConfigRow],
    timestamp: &ibcmd_config_apply::snapshot::StoredTimestamp,
) -> Result<()> {
    after.fingerprint()?;
    ensure!(
        before.active == after.active
            && before.params == after.params
            && before.files == after.files
            && before.published_schema == after.published_schema
            && before.schema_storage == after.schema_storage,
        "CF stage changed retained core rows"
    );
    ensure!(
        after.staged.len() == expected.len(),
        "CF stage postimage part count differs"
    );
    let actual: BTreeMap<_, _> = after
        .staged
        .iter()
        .map(|row| ((row.name.as_str(), row.part), row))
        .collect();
    for row in expected {
        crate::cancel::check()?;
        let stored = actual
            .get(&(row.file_name.as_str(), row.part_no))
            .context("CF stage postimage lacks a planned part")?;
        ensure!(
            stored.attributes == row.attributes
                && stored.data_size == row.data_size
                && stored.bytes == row.binary
                && &stored.creation == timestamp
                && &stored.modified == timestamp,
            "CF stage postimage differs from a planned part"
        );
    }
    Ok(())
}

impl Stage {
    /// What `config load` did once the stage is written.
    pub(crate) fn load_report(
        self,
        config: &ConnectionConfig,
        input: &Path,
        backend: &'static str,
        rows: (usize, usize),
        backup: Option<PathBuf>,
    ) -> InfobaseConfigImportReport {
        let mut report = self.report(config, input.to_path_buf(), None, backend, rows, backup);
        report.operation = "infobase config load";
        report.format = "cf";
        report
    }
}

impl Stage {
    /// What the import did once the stage is written: `rows` is the stage
    /// table's row count before and after.
    pub(crate) fn report(
        self,
        config: &ConnectionConfig,
        source_root: PathBuf,
        source_version: Option<InfobaseConfigSourceVersion>,
        backend: &'static str,
        rows: (usize, usize),
        backup: Option<PathBuf>,
    ) -> InfobaseConfigImportReport {
        InfobaseConfigImportReport {
            operation: "infobase config import",
            backend,
            format: "xml",
            source_version: source_version.map(|version| version.as_str().to_string()),
            dbms: config.dbms.clone(),
            db_server: config.db_server.clone(),
            db_name: config.db_name.clone(),
            db_user: config.db_user.clone(),
            native_config: config.native_config.clone(),
            source_dir: source_root,
            stage_mode: if self.base_free { "base-free" } else { "patch" },
            stage_mode_reason: self.reason,
            files: Vec::new(),
            target_config_rows: self.target_rows as i64,
            staged_rows_before: rows.0 as i64,
            staged_rows_after: rows.1 as i64,
            expected_stage: Some(self.expected_stage),
            warning: None,
            scripts: Vec::new(),
            backup,
            verification: self.verification,
            overrides: None,
        }
    }
}

/// The tree loaded onto the target's rows, through a `.cf` of them as
/// `cf load` loads a tree onto a file: name -> stored bytes of the result.
fn load_onto_target(
    source_root: &Path,
    published: BTreeMap<String, Vec<u8>>,
    source_version: InfobaseConfigSourceVersion,
    platform: Option<PlatformSpec>,
    args: &InfobaseConfigImportArgs,
    warnings: &mut Vec<String>,
    added_forms: &mut Vec<String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let scratch = scratch_dir(args)?;
    let result = (|| {
        let base = scratch.join("target.cf");
        let output = scratch.join("staged.cf");
        crate::mssql_dump::config_save::write_rows_cf(published, &base, false)
            .context("не удалось собрать .cf из CONFIG файловой базы")?;
        match crate::load::load_file_edit(
            source_root,
            &base,
            &output,
            source_version,
            platform,
            None,
        ) {
            Ok(report) => {
                warnings.extend(report.warnings);
                *added_forms = report.added_forms;
                read_cf_entries(&output)
            }
            // The tree is the target's configuration: the stage is its rows.
            Err(crate::load::LoadError::NoChanges) => read_cf_entries(&base),
            Err(error) => Err(anyhow!("{error}"))
                .context("не удалось загрузить дерево поверх конфигурации файловой базы"),
        }
    })();
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn scratch_dir(args: &InfobaseConfigImportArgs) -> Result<PathBuf> {
    let parent = args
        .script_output
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::temp_dir().join("ibcmd-rs"));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = parent.join(format!("file-import-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).with_context(|| format!("не удалось создать {}", dir.display()))?;
    Ok(dir)
}

pub(crate) fn read_cf_entries(path: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let length = bytes.len() as u64;
    let archive = ibcmd_cf::archive::decode_packed_archive(
        std::io::Cursor::new(bytes),
        ibcmd_core::limits::ResourceLimits::for_input_bytes(length),
        ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli")?,
    )
    .map_err(|error| anyhow!("{error}"))
    .with_context(|| format!("failed to decode {}", path.display()))?;
    let mut entries = BTreeMap::new();
    for entry in archive.entries() {
        if entries
            .insert(entry.name().to_string(), entry.payload().to_vec())
            .is_some()
        {
            bail!("{}: entry {} appears twice", path.display(), entry.name());
        }
    }
    Ok(entries)
}

/// `CONFIGSAVE` rows: every entry split into parts, then the `deleted` row,
/// stamped with the current time and no attributes, as the platform's import
/// writes them.
pub(crate) fn stage_rows(
    entries: &BTreeMap<String, Vec<u8>>,
    deleted: &[String],
) -> Result<Vec<ConfigRow>> {
    stage_rows_with_check(entries, deleted, &mut || Ok(()))
}

fn stage_rows_with_check(
    entries: &BTreeMap<String, Vec<u8>>,
    deleted: &[String],
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<ConfigRow>> {
    check()?;
    let now = Timestamp::now_utc();
    let deleted_row = crate::mssql::stage_deleted_row(deleted)?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(
        entries
            .len()
            .checked_add(1)
            .context("CONFIGSAVE row count overflow")?,
    )
    .context("allocate CONFIGSAVE rows")?;
    let all = entries
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .chain(std::iter::once(("deleted", deleted_row.as_slice())));
    for (name, bytes) in all {
        check()?;
        let data_size = u64::try_from(bytes.len()).context("CONFIGSAVE DataSize overflow")?;
        for (part_no, part) in bytes
            .chunks(PART_BYTES)
            .chain(bytes.is_empty().then_some(bytes))
            .enumerate()
        {
            check()?;
            rows.try_reserve(1).context("allocate CONFIGSAVE part")?;
            let mut file_name = String::new();
            file_name
                .try_reserve_exact(name.len())
                .context("allocate CONFIGSAVE row name")?;
            file_name.push_str(name);
            let mut binary = Vec::new();
            binary
                .try_reserve_exact(part.len())
                .context("allocate CONFIGSAVE binary part")?;
            binary.extend_from_slice(part);
            rows.push(ConfigRow {
                file_name,
                part_no: u32::try_from(part_no).context("CONFIGSAVE PartNo overflow")?,
                creation: now,
                modified: now,
                attributes: 0,
                data_size,
                binary,
            });
        }
    }
    check()?;
    Ok(rows)
}

fn tree_configuration_facts(
    source_root: &Path,
    file_854: bool,
) -> Result<crate::metadata_model::root::ConfigurationFacts> {
    let path = source_root.join("Configuration.xml");
    let xml = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let facts = crate::metadata_model::root::configuration_facts(&xml)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if file_854 && facts.compatibility == CompatibilityMode::ORDINARY_ONLY.packed() {
        let document = ibcmd_metadata_blob::xml::MetadataXml::parse(&xml)?;
        ensure!(
            document
                .object()?
                .path(&["Properties", "DefaultRunMode"])
                .is_some_and(|node| node.text.trim() == "OrdinaryApplication"),
            "Version8_1 requires DefaultRunMode=OrdinaryApplication on 8.5.4"
        );
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_pictures_distinguish_the_two_xml_221_spellings() {
        let scratch = crate::test_scratch::TestScratch::new("file-source-pictures");
        let root = scratch.join("CommonTemplates/Example/Ext");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("Template.xml");
        let write = |values: &str| {
            fs::write(
                &path,
                format!(
                    r#"<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema"
                    xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core"
                    xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
                    xmlns:v8ui="http://v8.1c.ru/8.1/data/ui">
{values}</DataCompositionSchema>"#
                ),
            )
            .unwrap();
        };
        let stored = empty_stored_value();
        let readable = empty_readable_value(2);
        write(r#"<dcscor:value xsi:type="v8ui:Picture" ref="v8ui:Information"/>"#);
        assert_eq!(source_picture_spelling(&scratch).unwrap(), None);
        write(&stored);
        assert_eq!(
            source_picture_spelling(&scratch).unwrap(),
            Some(EmptyPictureSpelling::Stored)
        );
        let old = scratch.join(".ibcmd-export-30000000-0000-4000-8000-000000000001/old/Ext");
        fs::create_dir_all(&old).unwrap();
        fs::copy(&path, old.join("Template.xml")).unwrap();
        write(&readable);
        assert_eq!(
            source_picture_spelling(&scratch).unwrap(),
            Some(EmptyPictureSpelling::Readable)
        );
        write(&format!("{stored}{readable}"));
        assert!(source_picture_spelling(&scratch).is_err());
        write(&stored);
        fs::write(scratch.join(ibcmd_xml::source_tree::OVERWRITE_PENDING), b"").unwrap();
        assert!(source_picture_spelling(&scratch).is_err());
    }

    #[test]
    fn classic_854_warns_when_apply_will_refuse_a_mode_change() {
        let incoming = CompatibilityMode::from_packed(80501).unwrap();
        assert!(
            classic_warning(incoming, Some(80327))
                .unwrap()
                .contains("штатный ibcmd")
        );
        assert_eq!(classic_warning(incoming, Some(80501)), None);
        assert_eq!(classic_warning(incoming, None), None);
    }

    #[test]
    fn file_854_keeps_matching_80501_rows_and_creates_featureless_216() {
        use ibcmd_restructure::names::deflate;
        let archive = deflate(b"{{217,0,{80501,0}}}").unwrap();
        let native = deflate(b"\xef\xbb\xbf{\r\n{216,0,\r\n{80501,0}\r\n}\r\n}").unwrap();
        let palette =
            deflate(b"{{217,0,{80501,1,{2dd2d9e1-40c8-430b-a433-a81ec6856ab0}}}}").unwrap();
        for (input, current, expected) in [
            (&archive, None, &native),
            (&archive, Some(native.as_slice()), &native),
            (&native, Some(archive.as_slice()), &archive),
            (&palette, Some(native.as_slice()), &palette),
            (&archive, Some(palette.as_slice()), &native),
        ] {
            let mut packed = input.clone();
            normalize_file_version(&mut packed, &decode_file_version(input).unwrap(), current)
                .unwrap();
            assert_eq!(&packed, expected);
        }
    }

    #[test]
    fn cf_load_cancelled_at_final_file_gate_preserves_previous_image_and_backup() {
        use std::io::Read as _;
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
        let scratch = crate::test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
            "ibcmd-cf-final-file-gate-{}",
            uuid::Uuid::new_v4().simple()
        )));
        fs::create_dir(&*scratch).unwrap();
        let path = scratch.join("1Cv8.1CD");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture.join("tiny.1CD.gz")).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        fs::write(&path, bytes).unwrap();
        let config = ConnectionConfig {
            dbms: "File".into(),
            db_server: String::new(),
            db_name: String::new(),
            db_user: None,
            db_pwd: None,
            password_source: None,
            native_config: None,
            format: crate::cli::InfobaseConfigFormat::Xml,
            legacy_adapter: crate::adapters::mssql_legacy::MssqlLegacyAdapter::from_legacy_selector(
                crate::cli::InfobaseConfigSourceVersion::V2_21,
            ),
            xml_version_given: true,
            file_infobase: Some(path.clone()),
            file_platform: None,
            staging_platform: None,
            postgres_snapshot: None,
            trust_server_certificate: false,
        };
        let cf = fixture.join("tiny.cf");
        load_cf(&config, &cf, StagePurpose::Command).unwrap();
        let before = fs::read(&path).unwrap();
        let backup = ibcmd_filedb::backup_file(&path);
        let old_backup = fs::read(&backup).unwrap();
        let mut checks = 0;
        let error = load_cf_with_check(&config, &cf, StagePurpose::Command, &mut || {
            checks += 1;
            // First: after plan; second: writer before work; third: verified
            // private generation immediately before publication.
            if checks == 3 {
                return Err(ibcmd_cancel::Cancelled.into());
            }
            Ok(())
        })
        .unwrap_err();
        assert_eq!(checks, 3);
        assert!(ibcmd_cancel::is_cancelled(&error), "{error:#}");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), old_backup);
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 2);
    }

    #[test]
    fn object_input_joins_parts_and_sends_version_first() {
        let entries = BTreeMap::from([
            ("body".to_string(), vec![7; PART_BYTES + 1]),
            ("version".to_string(), vec![1]),
        ]);
        let mut rows = stage_rows(&entries, &[]).unwrap();
        let joined = object_input(rows.clone()).unwrap();
        assert_eq!(joined[0].name, "version");
        let body = joined.iter().find(|row| row.name == "body").unwrap();
        assert_eq!(body.binary, entries["body"]);
        rows[1].part_no = 2;
        assert!(object_input(rows).is_err());
    }

    #[test]
    fn long_rows_are_split_like_the_platform_splits_them() {
        let mut entries = BTreeMap::new();
        entries.insert("big".to_string(), vec![7u8; PART_BYTES * 2 + 5]);
        entries.insert("small".to_string(), vec![1u8; 3]);
        let rows = stage_rows(&entries, &[]).unwrap();
        let big: Vec<_> = rows.iter().filter(|r| r.file_name == "big").collect();
        assert_eq!(big.len(), 3);
        assert!(
            big.iter()
                .all(|r| r.data_size == (PART_BYTES * 2 + 5) as u64)
        );
        assert_eq!(big[2].binary.len(), 5);
        assert_eq!(big.iter().map(|r| r.part_no).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(
            rows.iter()
                .any(|r| r.file_name == "deleted" && r.part_no == 0)
        );
    }
}
