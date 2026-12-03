//! Recover a measured PostgreSQL main configuration publication. A declared
//! pending generation must match the prepared configuration, its allocation
//! and its exact physical catalog before any table is removed.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::{
        ConfigurationVersionFormat, inflate_complete_row, parse_version_plain,
    },
    initial::InitialTableRows,
    names::{DbNames, parse_version},
    postgres::Renderer,
    schema::{DbSchema, PhysicalTable, TableView, enum_main_entry, physical_tables},
    service_cache::{DB_NAMES, DB_NAMES_VERSION, SI_SUFFIX, configuration_rows as service},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapOptions, BootstrapProfile},
    storage,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{catalog, physical, shape};
use crate::{
    portable::{PublicationPlan, plan_first_with_empty_extension_store},
    snapshot::{
        ConfigurationSnapshot, logical_stored_row,
        postgres::{LockedSnapshot, read},
        repair::{
            Disposition, classify,
            pending_files::{PendingFiles, project_pending_files},
            without_prepublication_clones,
        },
    },
    sql::{
        SqlParam,
        postgres::{PgClient, PgConnection, query_on},
    },
};

// These are the independently retained, clean-room PostgreSQL creation
// records; do not let the target invent its own definition of an empty core.
const CORE_DDL: &str =
    include_str!("../../../../docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql");
const CORE_SCHEMA: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
const CORE_NAMES: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
const CORE_CATALOG: &str = include_str!("repair_core.sql");
const CORE_CATALOG_DIGESTS: &str = include_str!(
    "../../../../docs/apply/evidence/native-create-8.3.27/postgres-repair-core-sha256.json"
);
const PENDING_NAMES: &str = "DBNames.New";
const CORE_DDL_TABLE_PREFIX: &str = "CREATE TABLE public.";
const PENDING_SI_SUFFIX: &str = ".sinew";
const PENDING_SUFFIX: &str = "new";
const GENERATION_SUFFIX: &str = "ng";

#[derive(Debug, Serialize)]
pub struct PostgresRepairReport {
    pub operation: &'static str,
    pub backend: &'static str,
    pub nothing_to_repair: bool,
    pub rolled_back_tables: usize,
}

pub fn repair(
    client: &PgClient,
    profile: Option<BootstrapProfile>,
) -> Result<PostgresRepairReport> {
    client.with_session(|connection| repair_on(connection, profile))
}

fn report(tables: usize) -> PostgresRepairReport {
    PostgresRepairReport {
        operation: "infobase config repair",
        backend: "postgres-own-repair",
        nothing_to_repair: tables == 0,
        rolled_back_tables: tables,
    }
}

fn repair_on(
    connection: &mut PgConnection,
    profile: Option<BootstrapProfile>,
) -> Result<PostgresRepairReport> {
    let discovered = physical::relations(connection)?;
    let names = discovered.iter().map(String::as_str).collect::<Vec<_>>();
    let mut preview = LockedSnapshot::begin_with_full_inventory(connection, &names)?;
    catalog::inventory_binding(&mut preview, &discovered)?;
    if matches!(classify(preview.snapshot())?, Disposition::Settled) {
        // Settled repair is deliberately not a semantic metadata validator,
        // even when ConfigSave contains a complete or damaged preparation.
        preview.commit(|connection, before| {
            ensure!(
                read(connection)? == *before,
                "settled PostgreSQL repair changed configuration"
            );
            ensure!(
                physical::relations(connection)? == discovered,
                "settled PostgreSQL repair changed relations"
            );
            Ok(())
        })?;
        return Ok(report(0));
    }
    let preview_snapshot = preview.snapshot().clone();
    // Require all destructive catalog locks before the first SELECT of the
    // actual serializable transaction. A changing preview cannot authorize
    // work on a different source.
    drop(preview);
    let catalogs = catalog_lockset();
    let mut tx = LockedSnapshot::begin_with_catalog_lockset(connection, &names, &catalogs)?;
    catalog::inventory_binding(&mut tx, &discovered)?;
    tx.require_preimage(&preview_snapshot)?;
    let Disposition::RollbackCreated(pending) = classify(tx.snapshot())? else {
        anyhow::bail!("PostgreSQL repair state changed after preview");
    };
    rollback_created(tx, &discovered, &pending, profile)
}

pub(super) fn catalog_lockset() -> Vec<&'static str> {
    catalog::PERSISTENT
        .iter()
        .copied()
        .chain(["pg_am", "pg_collation", "pg_tablespace"])
        .collect()
}

pub(super) fn core_relations() -> Result<BTreeSet<String>> {
    let mut relations = BTreeSet::new();
    for line in CORE_DDL.lines() {
        if let Some(relation) = line.strip_prefix(CORE_DDL_TABLE_PREFIX) {
            let (name, _) = relation
                .split_once(' ')
                .context("invalid retained core declaration")?;
            ensure!(
                relations.insert(name.to_owned()),
                "duplicate retained core definition"
            );
        }
    }
    ensure!(
        !relations.is_empty(),
        "retained PostgreSQL core relation inventory is empty"
    );
    Ok(relations)
}

/// Bind every retained measured core physical relation before a destructive
/// rollback or first-publication continuation. The digest excludes only
/// database-specific identities independently checked under the same locks.
pub(super) fn require_core_catalog(
    connection: &mut PgConnection,
    core: &BTreeSet<String>,
) -> Result<()> {
    let expected: BTreeMap<String, String> = serde_json::from_str(CORE_CATALOG_DIGESTS)?;
    ensure!(
        expected.keys().cloned().collect::<BTreeSet<_>>() == *core,
        "retained PostgreSQL core catalog census differs"
    );
    let mut seen = BTreeSet::new();
    query_on(connection, CORE_CATALOG, &[], &mut |mut row| {
        let name = row.take_text(0)?;
        if let Some(digest) = expected.get(&name) {
            let facts = row.take_text(1)?;
            ensure!(
                format!("{:x}", Sha256::digest(facts.as_bytes())) == *digest,
                "PostgreSQL core physical layout differs from measured creation: {name}"
            );
            ensure!(
                seen.insert(name),
                "duplicate PostgreSQL core physical definition"
            );
        }
        Ok(())
    })?;
    ensure!(seen == *core, "incomplete PostgreSQL physical core census");
    Ok(())
}

fn names_row(snapshot: &ConfigurationSnapshot, name: &str) -> Result<DbNames> {
    let row = logical_stored_row("Params", &snapshot.params, name)?
        .with_context(|| format!("missing Params.{name}"))?;
    DbNames::parse(&inflate_complete_row(&row)?)
}

fn validate_names_prefix(core: &DbNames, current: &DbNames, intended: &DbNames) -> Result<()> {
    ensure!(
        current.entries.starts_with(&core.entries)
            && intended.entries.starts_with(&current.entries),
        "PostgreSQL preallocated DBNames are not a prefix of the intended generation"
    );
    let highest = current
        .entries
        .iter()
        .map(|entry| entry.number)
        .max()
        .context("empty current DBNames")?;
    ensure!(
        current.max == highest && core.max <= current.max && current.max <= intended.max,
        "PostgreSQL preallocated DBNames has an unclassified counter"
    );
    Ok(())
}

struct PendingParameters {
    expected_names: Option<DbNames>,
    service_information: BTreeMap<String, Vec<u8>>,
}

/// A native status-100 first publication can retain its exact Config copies
/// and prospective cache records after either a structure cut or repair.
/// The projected planning view never authorizes writes without this proof.
pub(super) struct PendingPreparation {
    params: PendingParameters,
    files: PendingFiles,
}

pub(super) fn planning_source<'a>(
    raw: &'a ConfigurationSnapshot,
    projection: &'a Option<(ConfigurationSnapshot, PendingPreparation)>,
) -> &'a ConfigurationSnapshot {
    projection.as_ref().map_or(raw, |(source, _)| source)
}

impl PendingPreparation {
    pub(super) fn require_plan(&self, plan: &PublicationPlan) -> Result<()> {
        self.params.require_plan(plan)?;
        self.files.require_plan(plan)
    }
}

pub(super) fn project_settled(
    source: &ConfigurationSnapshot,
) -> Result<Option<(ConfigurationSnapshot, PendingPreparation)>> {
    let has_clones = source.active.iter().any(|row| {
        row.name
            .to_ascii_lowercase()
            .ends_with(service::PREPUBLICATION_SUFFIX)
    });
    if !has_clones {
        source.validate()?;
        let orphan_params = source.params.iter().any(|row| {
            row.name.eq_ignore_ascii_case(PENDING_NAMES)
                || row.name.to_ascii_lowercase().ends_with(PENDING_SI_SUFFIX)
        });
        ensure!(
            !orphan_params,
            "prospective PostgreSQL parameters have no prepared Config copy"
        );
        return Ok(None);
    }
    let settled = matches!(classify(source)?, Disposition::Settled);
    ensure!(
        settled,
        "PostgreSQL configuration must be repaired before continuation"
    );
    ensure!(
        source.published_schema == CORE_SCHEMA,
        "PostgreSQL continuation does not have the measured first core schema"
    );
    let mut projected = source.clone();
    projected.active = without_prepublication_clones(source)?;
    ensure!(
        projected.active.is_empty()
            && !projected.staged.is_empty()
            && source.active.len() == projected.staged.len(),
        "unclassified PostgreSQL prepublication configuration copies"
    );
    let params = PendingParameters::project(source, &mut projected)?;
    let files = project_pending_files(source, &mut projected)?;
    ensure!(
        projected.validate()?.is_first_application(),
        "PostgreSQL pending records are not a first preparation"
    );
    Ok(Some((projected, PendingPreparation { params, files })))
}

impl PendingParameters {
    /// Native PostgreSQL already reserves EDS child names in current DBNames
    /// before the complete DBNames.New and prospective .sinew caches are
    /// published. For planning only, recover the independently captured
    /// original empty book. The actual current and prospective records stay
    /// intact, and only an exact full stage plan can authorize removing NG.
    fn project(
        source: &ConfigurationSnapshot,
        projected: &mut ConfigurationSnapshot,
    ) -> Result<Self> {
        let core = DbNames::parse(CORE_NAMES)?;
        let current = names_row(source, DB_NAMES)?;
        let expected_names = logical_stored_row("Params", &source.params, PENDING_NAMES)?
            .map(|bytes| DbNames::parse(&inflate_complete_row(&bytes)?))
            .transpose()?;
        if let Some(expected) = &expected_names {
            validate_names_prefix(&core, &current, expected)?;
        } else {
            ensure!(
                current == core,
                "early PostgreSQL generation has unknown reserved names"
            );
        }
        let version = logical_stored_row("Params", &source.params, DB_NAMES_VERSION)?
            .context("missing PostgreSQL DBNamesVersion")?;
        ensure!(
            !Uuid::parse_str(&parse_version(&version)?)?.is_nil(),
            "nil PostgreSQL DBNamesVersion"
        );

        let names = source
            .params
            .iter()
            .map(|row| row.name.to_lowercase())
            .collect::<BTreeSet<_>>();
        let mut service_information = BTreeMap::new();
        let mut excluded = BTreeSet::from([PENDING_NAMES.to_lowercase()]);
        for name in names {
            if let Some(owner) = name.strip_suffix(PENDING_SI_SUFFIX) {
                ensure!(
                    !Uuid::parse_str(owner)?.is_nil(),
                    "nil PostgreSQL prospective SI identity"
                );
                let bytes = logical_stored_row("Params", &source.params, &name)?
                    .context("missing prospective SI")?;
                for row in source
                    .params
                    .iter()
                    .filter(|row| row.name.eq_ignore_ascii_case(&name))
                {
                    ensure!(
                        row.attributes == 0,
                        "unclassified PostgreSQL prospective SI attributes"
                    );
                }
                let final_name = format!("{owner}{SI_SUFFIX}");
                ensure!(
                    service_information.insert(final_name, bytes).is_none(),
                    "duplicate prospective SI identity"
                );
                excluded.insert(name);
            } else if name != PENDING_NAMES.to_lowercase() {
                ensure!(
                    !name.ends_with(PENDING_SUFFIX),
                    "unclassified PostgreSQL prospective parameter {name}"
                );
            }
        }
        ensure!(
            expected_names.is_some() || service_information.is_empty(),
            "early PostgreSQL generation has partial prospective SI"
        );
        let mut original = source
            .params
            .iter()
            .find(|row| row.name.eq_ignore_ascii_case(DB_NAMES) && row.part == 0)
            .context("missing DBNames physical first part")?
            .clone();
        let encoded = core.to_row()?;
        original.data_size = u64::try_from(encoded.len())?;
        original.bytes = encoded;
        projected.params.retain(|row| {
            !row.name.eq_ignore_ascii_case(DB_NAMES) && !excluded.contains(&row.name.to_lowercase())
        });
        projected.params.push(original);
        Ok(Self {
            expected_names,
            service_information,
        })
    }

    fn require_plan(&self, plan: &PublicationPlan) -> Result<()> {
        let Some(expected_names) = &self.expected_names else {
            // Native status 200 at the observed start of data processing has
            // created the empty NG relations but not prepared DBNames.New or SI.
            return Ok(());
        };
        ensure!(
            names_row(plan.output(), DB_NAMES)? == *expected_names,
            "PostgreSQL prospective DBNames differs from the exact staged allocation"
        );
        let names = plan
            .output()
            .params
            .iter()
            .map(|row| row.name.to_lowercase())
            .filter(|name| name.ends_with(SI_SUFFIX))
            .collect::<BTreeSet<_>>();
        ensure!(
            names == self.service_information.keys().cloned().collect(),
            "PostgreSQL prospective SI inventory differs from the plan"
        );
        for (name, bytes) in &self.service_information {
            let expected = logical_stored_row("Params", &plan.output().params, name)?
                .context("planned SI vanished")?;
            ensure!(
                inflate_complete_row(&expected)? == inflate_complete_row(bytes)?,
                "PostgreSQL prospective SI {name} differs from staged generation"
            );
        }
        Ok(())
    }
}

fn inferred_profile(source: &ConfigurationSnapshot) -> Result<BootstrapProfile> {
    let version = logical_stored_row("ConfigSave", &source.staged, service::VERSION)?
        .context("missing staged PostgreSQL version")?;
    let version = parse_version_plain(&inflate_complete_row(&version)?)?;
    // 8.5.1.1529 may still emit the 216 service wire for an ordinary
    // configuration: the measured compact EDS stage has compatibility 80501.
    Ok(
        if version.format == ConfigurationVersionFormat::V217 || version.compatibility >= 80500 {
            BootstrapProfile::Platform85
        } else {
            BootstrapProfile::Platform83
        },
    )
}

fn pending_models(
    pending: &DbSchema,
    plan: &PublicationPlan,
) -> Result<BTreeMap<String, (PhysicalTable, bool)>> {
    let intended = DbSchema::parse(&plan.output().published_schema)?;
    let mut models = BTreeMap::new();
    for offset in 0..pending.len() {
        let declaration = pending.view(offset)?;
        let target = intended
            .named(declaration.name())
            .context("pending PostgreSQL logical table is not in the intended configuration")?;
        ensure!(
            declaration.number()? == target.number()?
                && declaration.same_definition_except_number(&target),
            "pending PostgreSQL logical table differs from intended declaration"
        );
        let enum_entry = enum_main_entry(declaration.number()?)?;
        let is_enum = declaration.same_definition_except_number(&TableView::new(&enum_entry)?);
        for expected in physical_tables(&declaration)? {
            let planned = plan
                .created_tables()
                .iter()
                .find(|table| table.name.eq_ignore_ascii_case(&expected.name))
                .context("pending PostgreSQL relation is not a newly planned table")?;
            let mut model = planned.clone();
            model.name = format!("{}{GENERATION_SUFFIX}", planned.name.to_lowercase());
            for index in &mut model.indexes {
                index.name = format!("{}{GENERATION_SUFFIX}", index.name.to_lowercase());
            }
            ensure!(
                models
                    .insert(planned.name.to_lowercase(), (model, is_enum))
                    .is_none(),
                "duplicate pending PostgreSQL physical table"
            );
        }
    }
    ensure!(!models.is_empty(), "empty pending PostgreSQL generation");
    Ok(models)
}

fn validate_pending_table(
    connection: &mut PgConnection,
    original: &str,
    model: &PhysicalTable,
    plan: &PublicationPlan,
    renderer: &Renderer,
    early: bool,
    allow_populated_enum_storage: bool,
) -> Result<()> {
    physical::verify_created_definition(connection, model, renderer)?;
    let facts = shape::read(connection, model)?;
    let populated = physical::row_count(connection, &model.name)? != 0;
    if populated && allow_populated_enum_storage {
        shape::witness_pending_enum(connection, model, &facts, renderer)?;
    } else {
        shape::witness_created(connection, model, &facts, renderer)?;
    }
    if populated {
        ensure!(
            !early,
            "early PostgreSQL generation contains unproven pending data"
        );
        let group = plan
            .initial_rows()
            .iter()
            .find(|group| group.table().eq_ignore_ascii_case(original))
            .context("pending PostgreSQL table contains unclassified data")?;
        let renamed = InitialTableRows::new(model, group.rows().to_vec())?;
        physical::verify_initial_records(connection, &renamed, renderer)
            .context("pending PostgreSQL records are not the exact configuration-generated seed")?;
    }
    Ok(())
}

fn rollback_created(
    mut tx: LockedSnapshot<'_>,
    discovered: &BTreeSet<String>,
    pending: &DbSchema,
    profile: Option<BootstrapProfile>,
) -> Result<PostgresRepairReport> {
    let source = tx.snapshot().clone();
    ensure!(
        source.published_schema == CORE_SCHEMA,
        "created PostgreSQL generation does not have the measured first core schema"
    );
    let core = core_relations()?;
    ensure!(
        core.is_subset(discovered),
        "missing old PostgreSQL core relation"
    );
    catalog::require_ddl_admission(&mut tx, &catalog_lockset())?;
    physical::require_core_layout(tx.connection())?;
    require_core_catalog(tx.connection(), &core)?;
    physical::require_initial_extensions(tx.connection())?;
    physical::require_empty_gc_restructure(tx.connection())?;
    let expected_core_definitions = physical::core_definitions(tx.connection())?;
    let preserved = physical::preserved(tx.connection(), &core)?;

    // The real postimage keeps every physical old/prospective service part.
    let mut output = source.clone();
    output.schema_storage[0].status = storage::STATUS_IDLE;
    output.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    let settled = matches!(classify(&output)?, Disposition::Settled);
    ensure!(settled, "recovered PostgreSQL state is not settled");
    // This projection exists only for independently planning the exact stage.
    let (projected, pending_preparation) = project_settled(&output)?
        .context("interrupted PostgreSQL generation has no prepared copies")?;
    let selected = profile
        .map(Ok)
        .unwrap_or_else(|| inferred_profile(&projected))?;
    let plan = plan_first_with_empty_extension_store(
        &projected,
        &BootstrapOptions {
            profile: selected,
            ..BootstrapOptions::default()
        },
        &super::clock(tx.connection())?,
        None,
    )?;
    pending_preparation.require_plan(&plan)?;

    let models = pending_models(pending, &plan)?;
    let created = models
        .values()
        .map(|(model, _)| model.name.clone())
        .collect::<BTreeSet<_>>();
    let extras = discovered
        .difference(&core)
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        created == extras,
        "unclassified PostgreSQL pending relation census (declared {}, live {})",
        created.len(),
        extras.len()
    );
    let renderer = Renderer::new(physical::identifier_bound(tx.connection())?)?;
    for (original, (model, is_enum)) in &models {
        tx.require_locked(&model.name)?;
        validate_pending_table(
            tx.connection(),
            original,
            model,
            &plan,
            &renderer,
            pending_preparation.params.expected_names.is_none(),
            *is_enum && selected == BootstrapProfile::Platform85,
        )?;
    }
    tx.require_preimage(&source)?;
    catalog::inventory_binding(&mut tx, discovered)?;
    for name in &created {
        crate::cancel::check()?;
        // Never use CASCADE. Any external dependency must refuse the transaction.
        tx.connection().query(
            &format!("DROP TABLE {}", physical::qualified(name)?),
            &mut |_| Ok(()),
        )?;
    }
    let mut changed = Vec::new();
    query_on(
        tx.connection(),
        "UPDATE public.schemastorage SET status=$1,newgencreated=$2 WHERE schemaid=$3 AND status=$4 AND newgencreated=$5 RETURNING schemaid",
        &[
            SqlParam::I32(i32::try_from(storage::STATUS_IDLE)?),
            SqlParam::Binary(storage::EMPTY_GENERATION),
            SqlParam::I32(0),
            SqlParam::I32(i32::try_from(storage::STATUS_CREATED)?),
            SqlParam::Binary(&source.schema_storage[0].new_generation_created),
        ],
        &mut |row| {
            changed.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(
        changed == [0],
        "PostgreSQL recovery updated unexpected schema rows"
    );
    tx.commit(|connection, _| {
        ensure!(
            read(connection)? == output,
            "PostgreSQL recovered service postimage differs"
        );
        ensure!(
            physical::relations(connection)? == core,
            "PostgreSQL recovered relation inventory differs"
        );
        physical::verify_core_unchanged(connection, &expected_core_definitions)?;
        physical::verify_untouched(connection, &preserved)?;
        Ok(())
    })?;
    Ok(report(created.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::names::NameEntry;

    #[test]
    fn ordinary_85_native_stage_can_use_the_216_version_wire() {
        use crate::snapshot::{StoredRow, StoredTimestamp};
        let construct = |text: &str| {
            let bytes = ibcmd_restructure::names::deflate(text.as_bytes()).unwrap();
            let clock = StoredTimestamp::PostgreSql("2026-12-03T00:00:00.000000 AD".into());
            ConfigurationSnapshot {
                active: Vec::new(),
                staged: vec![StoredRow {
                    name: service::VERSION.into(),
                    part: 0,
                    creation: clock.clone(),
                    modified: clock,
                    attributes: 0,
                    data_size: bytes.len() as u64,
                    bytes,
                }],
                params: Vec::new(),
                files: Vec::new(),
                published_schema: Vec::new(),
                schema_storage: Vec::new(),
            }
        };
        assert_eq!(
            inferred_profile(&construct("{{216,0,{80501,0}}}")).unwrap(),
            BootstrapProfile::Platform85
        );
        assert_eq!(
            inferred_profile(&construct("{{216,0,{80327,0}}}")).unwrap(),
            BootstrapProfile::Platform83
        );
    }

    #[test]
    fn native_preallocated_name_book_must_be_an_exact_prefix() {
        let core = DbNames::parse(CORE_NAMES).unwrap();
        let mut current = core.clone();
        current.max += 1;
        current.entries.push(NameEntry {
            uuid: Uuid::from_u128(1).to_string(),
            kind: "EDBT".into(),
            number: current.max,
        });
        let mut next = current.clone();
        next.max += 2;
        next.entries.push(NameEntry {
            uuid: Uuid::from_u128(2).to_string(),
            kind: "Reference".into(),
            number: next.max,
        });
        assert!(validate_names_prefix(&core, &current, &next).is_ok());
        let mut forged = current.clone();
        forged.entries.last_mut().unwrap().uuid = Uuid::from_u128(3).to_string();
        assert!(validate_names_prefix(&core, &forged, &next).is_err());
        forged = current;
        forged.max += 1;
        assert!(validate_names_prefix(&core, &forged, &next).is_err());
    }

    #[test]
    fn retained_postgres_core_declares_72_relations() {
        let names = core_relations().unwrap();
        assert_eq!(names.len(), 72);
        assert!(physical::CORE.iter().all(|name| names.contains(*name)));
    }
}
