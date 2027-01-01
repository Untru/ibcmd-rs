//! Read-only metadata integrity verification of one complete main configuration.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    export::{names, object_names, owned_object_names},
    root::{ConfigurationShape, export as root, validate_service_version_plain},
};
use ibcmd_restructure::{
    configuration_service::{
        inflate_complete_row, parse_native_database_versions_plain, parse_root_plain,
    },
    service_cache::configuration_rows as service,
};

use super::offline_rows::OfflineRows;
use super::{DumpHooks, FileSink, MssqlDumpConfigArgs, config_dump_info, config_save};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::sql::{SqlExec, postgres::PgTarget};

type Rows = BTreeMap<String, Vec<u8>>;
pub(super) type MainTables = (Rows, Rows);

fn memory(rows: Rows) -> OfflineRows {
    OfflineRows::from_memory(
        rows.into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    )
}

/// The native prepublication copy is not a descriptor of its own. Omit only
/// a recognized suffix whose complete packed payload equals a staged row.
fn prepublication_clone_names(active: &Rows, staged: &Rows) -> Result<BTreeSet<String>> {
    let mut clones = BTreeSet::new();
    for (name, bytes) in active {
        if let Some(prepared) = name.strip_suffix(service::STAGE_NEW_SUFFIX) {
            ensure!(
                !prepared.is_empty() && staged.get(prepared) == Some(bytes),
                "unclassified prepublication copy {name}"
            );
            clones.insert(name.clone());
        }
    }
    ensure!(
        clones.is_empty() || staged.contains_key(service::VERSIONS),
        "prepublication copies have no prepared versions"
    );
    Ok(clones)
}

fn check_dynamic_spelling(rows: &Rows) -> Result<()> {
    // Reject case aliases that the measured storage resolver cannot select.
    ensure!(
        rows.keys().all(|name| {
            if name.eq_ignore_ascii_case(super::DYNAMIC_UPDATE_MARKER_ROW) {
                name == super::DYNAMIC_UPDATE_MARKER_ROW
            } else {
                !super::dynamic_generation::is_dynamic_generation_alias(&name.to_ascii_lowercase())
                    || super::dynamic_generation::is_dynamic_generation_alias(name)
            }
        }),
        "unclassified dynamic row spelling"
    );
    Ok(())
}

fn effective(mut active: Rows, mut staged: Rows) -> Result<Rows> {
    let had_physical_rows = !active.is_empty() || !staged.is_empty();
    let mut folded = BTreeMap::new();
    for name in active.keys().chain(staged.keys()) {
        let prior = folded.insert(name.to_lowercase(), name);
        ensure!(
            prior.is_none_or(|previous| previous == name),
            "ambiguous physical row spelling across the main tables"
        );
    }
    for name in prepublication_clone_names(&active, &staged)? {
        active.remove(&name);
    }
    config_save::refuse_unfinished_operation(active.keys().map(String::as_str))?;
    config_save::refuse_unfinished_operation(
        staged
            .keys()
            .filter(|name| name.as_str() != service::DELETED)
            .map(String::as_str),
    )?;
    check_dynamic_spelling(&active)?;
    check_dynamic_spelling(&staged)?;
    if let Some(marker) = active.get(super::DYNAMIC_UPDATE_MARKER_ROW) {
        // The marker and alias names use the same textual UUID spelling.
        ensure!(
            super::dynamic_generation::has_canonical_history_and_aliases(
                marker,
                active.keys().map(String::as_str)
            ),
            "malformed or noncanonical dynamic generation history or alias"
        );
        active = memory(active)
            .with_staged(Vec::<(String, Arc<Vec<u8>>)>::new(), &[])?
            .into_rows()?;
    } else {
        active.retain(|name, _| !super::dynamic_generation::is_dynamic_generation_alias(name));
    }
    let had_stage = !staged.is_empty();
    staged.retain(|name, _| {
        name != super::DYNAMIC_UPDATE_MARKER_ROW
            && !super::dynamic_generation::is_dynamic_generation_alias(name)
    });
    ensure!(
        !had_stage || !staged.is_empty(),
        "preparation has no effective rows"
    );
    if !staged.is_empty() {
        let versions = staged
            .get(service::VERSIONS)
            .context("preparation lacks versions")?;
        parse_native_database_versions_plain(&inflate_complete_row(versions)?)?;
        let union = active
            .keys()
            .chain(staged.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        let unlisted =
            config_dump_info::unlisted_entries(versions, union.iter().map(String::as_str))?;
        ensure!(
            unlisted.iter().all(|name| !staged.contains_key(name)),
            "preparation contains rows absent from its versions inventory"
        );
        let expected = versions.clone();
        let deleted = staged
            .get(service::DELETED)
            .map(|bytes| ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(bytes)?))
            .transpose()?
            .unwrap_or_default();
        for (_, flag) in &deleted {
            ibcmd_module_blob::DeletedEntryKind::from_wire(*flag)
                .with_context(|| format!("unclassified deletion flag {flag}"))?;
        }
        active = memory(active)
            .with_staged(
                staged
                    .into_iter()
                    .map(|(name, bytes)| (name, Arc::new(bytes))),
                &[],
            )?
            .into_rows()?;
        ensure!(
            active.get(service::VERSIONS) == Some(&expected),
            "prepared generation was not selected"
        );
        active.remove(service::DELETED);
        let effective_names = active
            .keys()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        for (name, _) in deleted {
            ensure!(
                !effective_names.contains(&name),
                "deletion references an effective configuration row {name}"
            );
        }
    }
    ensure!(
        !had_physical_rows || !active.is_empty(),
        "nonempty physical state has no effective configuration"
    );
    if !active.is_empty() {
        let versions = active
            .get(service::VERSIONS)
            .context("no effective versions row")?;
        let generation = config_dump_info::read_effective_generation(
            versions,
            &active.keys().cloned().collect(),
        )?;
        ensure!(
            !generation.is_nil(),
            "nil effective generation in nonempty configuration"
        );
        parse_native_database_versions_plain(&inflate_complete_row(versions)?)?;
        ensure!(
            active.contains_key(service::ROOT) && active.contains_key(service::VERSION),
            "incomplete effective configuration service rows"
        );
    }
    Ok(active)
}

fn descriptor(rows: &BTreeMap<String, Vec<u8>>, uuid: &str) -> Result<Brace> {
    let bytes = rows
        .get(uuid)
        .with_context(|| format!("declared metadata descriptor {uuid} is absent"))?;
    parse_row_strict(&inflate_complete_row(bytes)?)
        .with_context(|| format!("invalid metadata descriptor {uuid}"))
}

pub(super) fn descriptor_version(configuration: &Brace) -> Result<InfobaseConfigSourceVersion> {
    Ok(match root::stored_shape_and_v79(configuration)? {
        (_, true) => InfobaseConfigSourceVersion::V2_22,
        (ConfigurationShape::V76, false) => InfobaseConfigSourceVersion::V2_21,
        _ => InfobaseConfigSourceVersion::V2_20,
    })
}

/// The exact declared graph, including owned form/template/subsystem and EDS
/// descriptor rows, must be closed. Typed names validate the measured layouts;
/// every recognized child group must have valid counts and UUIDs.
pub(super) fn descriptor_graph(
    rows: &BTreeMap<String, Vec<u8>>,
) -> Result<(InfobaseConfigSourceVersion, BTreeSet<String>)> {
    if rows.is_empty() {
        return Ok((InfobaseConfigSourceVersion::V2_20, BTreeSet::new()));
    }
    // The root service has a legitimate empty signature field on both native
    // builds. Its own schema reader handles that exact envelope; descriptor
    // rows still require complete braced syntax.
    let root_id = parse_root_plain(&inflate_complete_row(
        rows.get(service::ROOT).context("no effective root row")?,
    )?)?
    .configuration_uuid;
    ensure!(
        !uuid::Uuid::parse_str(&root_id)?.is_nil(),
        "effective configuration owner identity is nil"
    );
    let configuration = descriptor(rows, &root_id)?;
    let facts = root::configuration_service_facts(&configuration)?;
    ensure!(
        facts.uuid == root_id,
        "configuration identity differs from root"
    );
    let profile = descriptor_version(&configuration)?;
    validate_service_version_plain(
        &inflate_complete_row(
            rows.get(service::VERSION)
                .context("no effective version row")?,
        )?,
        facts.compatibility,
        profile.as_str(),
    )?;
    let mut seen = BTreeSet::from([root_id]);
    let mut pending = root::top_level_objects(&configuration)?
        .into_iter()
        .map(|(kind, id)| (kind, id, None::<String>))
        .collect::<Vec<_>>();
    while let Some((kind, id, owner)) = pending.pop() {
        crate::cancel::check()?;
        let id = uuid::Uuid::parse_str(&id)?;
        ensure!(
            !id.is_nil() && seen.insert(id.to_string()),
            "duplicate or nil metadata descriptor identity {id}"
        );
        let id = id.to_string();
        let row = descriptor(rows, &id)?;
        let (identity, full_name) = if let Some(owner) = owner {
            let object = owned_object_names(&kind, &row, &owner)?;
            (object.uuid, object.full_name)
        } else if names::has_names(&kind) {
            let object = object_names(&kind, &row)?;
            (object.uuid, object.full_name)
        } else {
            let (uuid, name) =
                names::own_header(&row).context("metadata descriptor has no own header")?;
            (uuid, format!("{kind}.{name}"))
        };
        ensure!(
            identity.eq_ignore_ascii_case(&id),
            "metadata descriptor identity differs from its declared UUID {id}"
        );
        for (child_kind, child_id) in names::owned_objects_strict(&row)? {
            pending.push((child_kind.to_owned(), child_id, Some(full_name.clone())));
        }
    }
    Ok((profile, seen))
}

/// Root-declared CommonForms are independent objects rather than forms of
/// another metadata object. The caller has already validated the complete
/// ordinary descriptor graph, so these are proven owner-free identities.
pub(super) fn declared_common_form_ids(
    rows: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeSet<String>> {
    let root_id = parse_root_plain(&inflate_complete_row(
        rows.get(service::ROOT).context("no effective root row")?,
    )?)?
    .configuration_uuid;
    let configuration = descriptor(rows, &root_id)?;
    Ok(root::top_level_objects(&configuration)?
        .into_iter()
        .filter_map(|(kind, id)| {
            (kind == ibcmd_schema::configuration_root::COMMON_FORM_KIND).then_some(id)
        })
        .collect())
}

/// The immutable captured effective generation and its validated graph.
pub struct CheckedRows {
    pub source_version: InfobaseConfigSourceVersion,
    rows: BTreeMap<String, Arc<Vec<u8>>>,
    settled_source: bool,
}

fn checked(tables: MainTables) -> Result<CheckedRows> {
    checked_with_scope(tables, false)
}

/// A first-install reference source must be compared to active, ordinary
/// metadata, not to a prepared/dynamic or default synthesized configuration.
pub(super) fn checked_settled(tables: MainTables) -> Result<CheckedRows> {
    let (active, staged) = &tables;
    ensure!(
        !active.is_empty() && staged.is_empty(),
        "main source binding requires a nonempty, settled active configuration"
    );
    config_dump_info::validate_ordinary_inventory(
        active
            .get(service::VERSIONS)
            .context("missing active versions")?,
        &active.keys().cloned().collect(),
    )?;
    checked_with_scope(tables, true)
}

fn checked_with_scope(tables: MainTables, settled: bool) -> Result<CheckedRows> {
    let (active, staged) = tables;
    let rows = effective(active, staged).context("Нарушена целостность структуры конфигурации")?;
    let (source_version, descriptors) =
        descriptor_graph(&rows).context("Нарушена целостность структуры конфигурации")?;
    if settled {
        ensure!(
            rows.keys()
                .all(|name| uuid::Uuid::parse_str(name).is_err() || descriptors.contains(name)),
            "unclassified standalone descriptor in active main configuration"
        );
    }
    Ok(CheckedRows {
        source_version,
        settled_source: settled,
        rows: rows
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes)))
            .collect(),
    })
}

pub fn capture_local(file: Option<&Path>, postgres: Option<&PgTarget>) -> Result<CheckedRows> {
    let tables = if let Some(path) = file {
        super::file_infobase::load_checked_main_tables(path)
    } else {
        super::postgres_infobase::load_checked_main_tables(
            postgres.context("missing local check target")?,
        )
    }
    .context("Нарушена целостность структуры конфигурации")?;
    checked(tables)
}

pub fn capture_mssql(
    sql: &SqlExec,
    database: &str,
    counts: config_save::MssqlGenerationCounts,
) -> Result<CheckedRows> {
    let tables = config_save::read_mssql_main_tables_for_check(sql, database, counts)
        .context("Нарушена целостность структуры конфигурации")?;
    checked(tables)
}

/// Use the same held file descriptor as the extension registry reader.
#[doc(hidden)]
pub fn capture_settled_file(db: &mut ibcmd_filedb::FileDb) -> Result<CheckedRows> {
    checked_settled(super::file_infobase::load_checked_main_tables_on(db)?)
}

/// Use the same admitted transaction and independent physical counts as the
/// MSSQL extension registry reader.
#[doc(hidden)]
pub fn capture_settled_mssql(
    sql: &SqlExec,
    database: &str,
    counts: config_save::MssqlGenerationCounts,
) -> Result<CheckedRows> {
    checked_settled(config_save::read_mssql_main_tables_for_check(
        sql, database, counts,
    )?)
}

struct Discard;
impl FileSink for Discard {
    fn accept(&self, _path: &Path, _bytes: &[u8]) -> Result<()> {
        Ok(())
    }
}

impl CheckedRows {
    /// Reuse strict typed root metadata extraction on these same bytes, not
    /// an actual export. The sink writes nothing, including when conversion fails.
    pub fn verify(self, args: MssqlDumpConfigArgs) -> Result<()> {
        self.render(args, false, Arc::new(Discard))
    }

    /// Render every source asset from the captured main rows, with both
    /// completeness gates. The comparison sink writes no files.
    #[doc(hidden)]
    pub fn verify_main_source(
        self,
        args: MssqlDumpConfigArgs,
        requested: InfobaseConfigSourceVersion,
        sink: Arc<dyn FileSink>,
    ) -> Result<()> {
        ensure!(
            self.settled_source && !self.rows.is_empty(),
            "main source comparison requires a settled active snapshot"
        );
        ensure!(
            self.source_version == requested,
            "active main configuration source dialect differs from requested profile"
        );
        for variable in [
            "IBCMD_RS_LEGACY_EXPORT",
            "IBCMD_RS_MODEL_EXPORT",
            "IBCMD_RS_MODEL_EXPORT_SHADOW",
            "IBCMD_RS_XML_2_21_FORM_PASS",
        ] {
            ensure!(
                std::env::var_os(variable).is_none(),
                "main source binding cannot use the research override {variable}"
            );
        }
        self.render(args, true, sink)
    }

    fn render(
        self,
        mut args: MssqlDumpConfigArgs,
        complete_assets: bool,
        sink: Arc<dyn FileSink>,
    ) -> Result<()> {
        // A diagnostic export override must never stand in for the captured
        // infobase's own bytes, or write out a separate research artifact.
        for variable in [
            "IBCMD_RS_ROW_OVERRIDE_DIR",
            "IBCMD_RS_FORM_BODY_OVERRIDE_DIR",
            "IBCMD_RS_EXTENSION_MODE",
            "IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT",
            "IBCMD_RS_PROFILE_INDEXES_ONLY",
        ] {
            ensure!(
                std::env::var_os(variable).is_none(),
                "metadata check cannot use the research override {variable}"
            );
        }
        if self.rows.is_empty() {
            return Ok(());
        }
        args.source_version = self.source_version;
        args.extract_module_text = complete_assets;
        args.extract_metadata_xml = true;
        args.require_complete_root_metadata = true;
        args.require_complete_source_assets = false;
        args.collect_all_source_asset_diagnostics = false;
        args.no_binary_rows = true;
        if complete_assets {
            args.model_export = true;
            args.inflate = false;
            args.chart_series_names = super::MoxelChartSeriesAutomaticName::Stored;
        }
        args.include_config_save = false;
        args.main_configuration = true;
        args.rows_dir = None;
        args.file_infobase = None;
        args.postgres = None;
        args.postgres_snapshot = None;
        args.sqlcmd = None;
        args.bcp_executable = None;
        args.runtime_journal = None;
        args.platform = None;
        args.sql_user = None;
        args.sql_pwd = None;
        args.file_names.clear();
        args.file_name_lists.clear();
        args.objects.clear();
        args.base = None;
        args.sync = false;
        args.write_binary_rows = false;
        args.write_manifest = false;
        let report = super::dump_config_with_selected_validation(
            &args,
            DumpHooks {
                rows_snapshot: Some(Arc::new(self.rows)),
                sql: Some(SqlExec::detached(
                    "metadata check uses immutable captured rows",
                )),
                sink: Some(sink),
                ..DumpHooks::default()
            },
        )
        .context("Нарушена целостность структуры конфигурации")?;
        if complete_assets {
            verify_main_source_assets(&report.source_assets)?;
        }
        Ok(())
    }
}

/// The generic source audit probes every non-dotted Config name as a possible
/// metadata object. The three ordinary service rows validated by
/// `checked_settled` are deliberately not XML/asset descriptors. Admit their
/// exact, fully accounted diagnostic set while retaining every other strict
/// asset failure. Callers must independently validate the complete inventory,
/// root references, version and versions framing/semantics before using this
/// source-only gate; an unvalidated generic export cannot use it.
const SERVICE_METADATA_MISS: &str = "source_asset.discovery.metadata_decode_miss.object_code";

fn service_miss(name: &str) -> super::SourceAssetCompletenessEntry {
    super::source_asset_audit_entry(
        "Config",
        name,
        None,
        SERVICE_METADATA_MISS.to_owned(),
        "source_asset_candidate_missing",
    )
}

pub(super) fn verify_main_source_assets(
    report: &super::SourceAssetCompletenessReport,
) -> Result<()> {
    let Err(strict_failure) = report.ensure_complete(true) else {
        return Ok(());
    };
    let expected_misses = BTreeSet::from([service::ROOT, service::VERSION, service::VERSIONS])
        .into_iter()
        .map(service_miss)
        .collect::<Vec<_>>();
    let count = expected_misses.len();
    if report.scope == super::SourceAssetCompletenessScope::Full
        && !report.candidate_set_complete
        && report.status == super::SourceAssetCompletenessStatus::Unknown
        && report.opaque == 0
        && report.opaque_property_count == 0
        && report.missing == count
        && report.emitted.checked_add(report.missing) == Some(report.expected)
        && report.reasons == BTreeMap::from([(SERVICE_METADATA_MISS.to_owned(), count)])
        && report.affected_assets == expected_misses
    {
        return Ok(());
    }
    Err(strict_failure).context("active main source asset check")
}

/// Protected, complete ordinary source publication cannot use a research-only
/// override to supply other bytes, alter rendering, or emit extra artifacts.
pub(super) fn require_verified_source_environment() -> Result<()> {
    for variable in [
        "IBCMD_RS_LEGACY_EXPORT",
        "IBCMD_RS_MODEL_EXPORT",
        "IBCMD_RS_MODEL_EXPORT_SHADOW",
        "IBCMD_RS_XML_2_21_FORM_PASS",
        "IBCMD_RS_ROW_OVERRIDE_DIR",
        "IBCMD_RS_FORM_BODY_OVERRIDE_DIR",
        "IBCMD_RS_EXTENSION_MODE",
        "IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT",
        "IBCMD_RS_PROFILE_INDEXES_ONLY",
    ] {
        ensure!(
            std::env::var_os(variable).is_none(),
            "verified source export cannot use the research override {variable}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_install_source_audit_excludes_only_complete_validated_service_misses() {
        let report = |names: &[&str]| {
            let mut report = super::super::SourceAssetCompletenessReport::default();
            for name in names {
                report.record_affected_reason(service_miss(name));
            }
            report.finish_inventory(
                super::super::SourceAssetCompletenessScope::Full,
                false,
                names.len(),
            );
            report
        };
        let complete = report(&[service::ROOT, service::VERSION, service::VERSIONS]);
        assert!(verify_main_source_assets(&complete).is_ok());
        assert!(
            complete.ensure_complete(true).is_err(),
            "generic asset gate remains strict"
        );
        for names in [
            vec![service::ROOT, service::VERSION],
            vec![service::ROOT, service::VERSION, service::VERSION],
            vec![
                service::ROOT,
                service::VERSION,
                service::VERSIONS,
                "unclassified",
            ],
        ] {
            assert!(verify_main_source_assets(&report(&names)).is_err());
        }
        let mut missing = complete.clone();
        missing.missing += 1;
        missing.expected += 1;
        assert!(verify_main_source_assets(&missing).is_err());
        let mut opaque = complete.clone();
        opaque.opaque = 1;
        assert!(verify_main_source_assets(&opaque).is_err());
    }

    #[test]
    fn empty_only_when_no_preparation_exists() {
        assert!(effective(Rows::new(), Rows::new()).unwrap().is_empty());
        let partial = Rows::from([(service::ROOT.to_owned(), vec![1])]);
        assert!(effective(Rows::new(), partial.clone()).is_err());
        assert!(effective(partial, Rows::new()).is_err());
    }

    #[test]
    fn effective_check_uses_plain_dynamic_history_and_ignores_unlisted_aliases() {
        let generation = uuid::Uuid::from_u128(0xabc);
        let historical = uuid::Uuid::from_u128(2);
        let versions = format!(r#"{{1,2,"",{generation},"root",{generation}}}"#);
        let settled = Rows::from([
            (service::ROOT.into(), vec![1]),
            (service::VERSION.into(), vec![2]),
            (
                service::VERSIONS.into(),
                ibcmd_restructure::names::deflate(versions.as_bytes()).unwrap(),
            ),
        ]);
        let with_history = |history: Vec<u8>| {
            let mut rows = settled.clone();
            rows.insert(super::super::DYNAMIC_UPDATE_MARKER_ROW.into(), history);
            rows
        };
        let history = format!("{{1,1,{generation}}}").into_bytes();
        assert_eq!(
            effective(with_history(history.clone()), Rows::new()).unwrap(),
            settled
        );
        let mut rows = with_history(history.clone());
        rows.insert(format!("root_dynupdate_{historical}"), vec![3]);
        assert_eq!(effective(rows, Rows::new()).unwrap(), settled);

        let alias = format!("root_dynupdate_{generation}");
        let mut rows = with_history(history.clone());
        rows.insert(alias.clone(), vec![4]);
        let mut selected = settled.clone();
        selected.insert(service::ROOT.into(), vec![4]);
        assert_eq!(effective(rows, Rows::new()).unwrap(), selected);

        for malformed in [
            format!("{{1,2,{generation}}}"),
            format!("{{1,{},{generation}}}", usize::MAX),
            format!("{{1,1,{generation}}} extra"),
            format!("{{1,1,{}}}", generation.simple()),
            format!("{{1,1,{}}}", generation.to_string().to_ascii_uppercase()),
        ] {
            let mut rows = with_history(malformed.clone().into_bytes());
            rows.insert(alias.clone(), vec![4]);
            assert!(
                effective(rows, Rows::new()).is_err(),
                "accepted {malformed}"
            );
        }
        let mut rows = with_history(history);
        rows.insert(
            format!(
                "root_dynupdate_{}",
                generation.to_string().to_ascii_uppercase()
            ),
            vec![4],
        );
        assert!(effective(rows, Rows::new()).is_err());
    }

    #[test]
    fn prepublication_copy_must_match_complete_staged_bytes() {
        let mut active = Rows::from([("root.new".into(), vec![1, 2])]);
        let mut staged = Rows::from([("root".into(), vec![1, 2])]);
        assert!(prepublication_clone_names(&active, &staged).is_err());
        staged.insert(service::VERSIONS.into(), vec![3]);
        assert_eq!(
            prepublication_clone_names(&active, &staged).unwrap(),
            BTreeSet::from(["root.new".into()])
        );
        active.insert("root.new".into(), vec![1]);
        assert!(prepublication_clone_names(&active, &staged).is_err());
        assert!(effective(Rows::from([("root.NEW".into(), vec![1, 2])]), staged).is_err());
    }
}
