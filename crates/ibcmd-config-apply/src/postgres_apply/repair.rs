//! The bounded first-generation recovery owns fully classified empty pending
//! relations and exact generated Enumeration and predefined ScheduledJob
//! records. The projected stage is never the physical preimage.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, inflate_complete_row_bounded},
    initial::InitialTableRows,
    names::{DbNames, deflate, parse_version},
    postgres::Renderer,
    schema::{
        DbSchema, PhysicalTable, SqlType, TableView, enum_main_entry, external_data_source_layout,
        physical_tables,
    },
    service_cache::{
        DB_NAMES, DB_NAMES_VERSION, EDS_FILE_OWNER_PREFIX, EDS_FILE_OWNER_VECTOR, MOBILE_VERSIONS,
        PROSPECTIVE_SERVICE_SUFFIX, SI_SUFFIX,
    },
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapOptions, BootstrapProfile},
    storage,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{catalog, physical};
use crate::{
    portable::{PublicationPlan, plan_first, plan_first_postgres_recovery},
    snapshot::{
        ConfigurationSnapshot, StoredTimestamp,
        repair::{Disposition, classify, logical_stored_row},
    },
    sql::{
        SqlParam,
        postgres::{PgConnection, TransactionStatus},
    },
};

const CORE_DDL: &str =
    include_str!("../../../../docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql");
const CORE_SCHEMA: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
const CORE_NAMES: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
const CORE_CATALOG: &str = include_str!("repair_core.sql");
const CORE_DIGESTS: &str = include_str!(
    "../../../../docs/apply/evidence/native-create-8.3.27/postgres-repair-core-sha256.json"
);
const PENDING_NAMES: &str = "DBNames.New";
const PENDING_SI: &str = ".sinew";
const VIRTUAL_NAME_PREFIX_MISMATCH: &str =
    "PostgreSQL reserved external-source name prefix differs from the prospective book";
const VIRTUAL_NAME_ENTRY_INVALID: &str =
    "invalid PostgreSQL reserved external-source name prefix entry";
const PROSPECTIVE_FILE_UNCLASSIFIED: &str = "unclassified PostgreSQL pending Files record";
// pg_constraint.contype wire discriminants, not application metadata names.
const PRIMARY_CONSTRAINT: &str = "p";
const NOT_NULL_CONSTRAINT: &str = "n";
// pg_attribute.attstorage wire discriminants.
const PLAIN_STORAGE: &str = "p";
const EXTENDED_STORAGE: &str = "x";

pub(super) fn catalog_lockset() -> Vec<&'static str> {
    catalog::PERSISTENT
        .iter()
        .copied()
        .chain(["pg_am", "pg_collation", "pg_tablespace", "pg_extension"])
        .collect()
}

pub(super) fn core_relations() -> Result<BTreeSet<String>> {
    let mut result = BTreeSet::new();
    for line in CORE_DDL.lines() {
        if let Some(declaration) = line.strip_prefix("CREATE TABLE public.") {
            let (name, _) = declaration
                .split_once(' ')
                .context("invalid retained core definition")?;
            ensure!(
                result.insert(name.to_owned()),
                "duplicate retained core relation"
            );
        }
    }
    let expected: BTreeMap<String, String> = serde_json::from_str(CORE_DIGESTS)?;
    ensure!(
        !result.is_empty() && result == expected.into_keys().collect(),
        "retained PostgreSQL core census differs"
    );
    Ok(result)
}

fn catalog_facts(connection: &mut PgConnection) -> Result<BTreeMap<String, String>> {
    let mut facts = BTreeMap::new();
    physical::query_on(connection, CORE_CATALOG, &[], &mut |mut row| {
        ensure!(
            row.values.len() == 2 && facts.insert(row.take_text(0)?, row.take_text(1)?).is_none(),
            "invalid PostgreSQL core catalog census"
        );
        Ok(())
    })?;
    Ok(facts)
}

pub(super) fn require_core_catalog(
    connection: &mut PgConnection,
    core: &BTreeSet<String>,
) -> Result<()> {
    let facts = catalog_facts(connection)?;
    let expected: BTreeMap<String, String> = serde_json::from_str(CORE_DIGESTS)?;
    ensure!(
        core == &expected.keys().cloned().collect(),
        "invalid PostgreSQL core definition census"
    );
    for (name, digest) in expected {
        let observed = facts
            .get(&name)
            .context("missing PostgreSQL core physical relation")?;
        ensure!(
            format!("{:x}", Sha256::digest(observed.as_bytes())) == digest,
            "PostgreSQL core definition differs: {name}"
        );
    }
    Ok(())
}

fn mobile_identity(bytes: &[u8]) -> Result<Uuid> {
    let root = parse_row_strict(bytes)?;
    let [count, id] = root.as_list().context("invalid pending mobile record")? else {
        anyhow::bail!("invalid pending mobile record shape");
    };
    ensure!(count.as_atom() == Some("1"), "invalid pending mobile count");
    let id = Uuid::parse_str(id.as_atom().context("missing mobile UUID")?)?;
    ensure!(!id.is_nil(), "nil prospective mobile generation");
    Ok(id)
}

fn names(source: &ConfigurationSnapshot, name: &str) -> Result<Option<DbNames>> {
    logical_stored_row("Params", &source.params, name)?
        .map(|packed| DbNames::parse_strict(&inflate_complete_row(&packed)?))
        .transpose()
}

fn external_registry_row(name: &str) -> bool {
    name.eq_ignore_ascii_case(EDS_FILE_OWNER_VECTOR)
        || name
            .get(..EDS_FILE_OWNER_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(EDS_FILE_OWNER_PREFIX))
}

fn final_external_registry_name(name: &str, generation: Uuid) -> Result<String> {
    if name == EDS_FILE_OWNER_VECTOR {
        return Ok(name.to_owned());
    }
    let (owner, staged) = name
        .strip_prefix(EDS_FILE_OWNER_PREFIX)
        .and_then(|rest| rest.strip_suffix(PROSPECTIVE_SERVICE_SUFFIX))
        .and_then(|rest| rest.split_once('_'))
        .context("unrepresented PostgreSQL prospective external-source owner name")?;
    let id = Uuid::parse_str(owner)?;
    ensure!(
        !id.is_nil() && id.to_string() == owner && generation.to_string() == staged,
        "PostgreSQL prospective external-source owner differs from the held generation"
    );
    Ok(format!("{EDS_FILE_OWNER_PREFIX}{id}_{}", Uuid::nil()))
}

struct PendingFiles {
    mobile: Uuid,
    external: BTreeMap<String, Vec<u8>>,
}

impl PendingFiles {
    fn project(projected: &mut ConfigurationSnapshot) -> Result<Self> {
        let pending_name = format!("{MOBILE_VERSIONS}{PROSPECTIVE_SERVICE_SUFFIX}");
        let mut mobile_parts = projected
            .files
            .iter()
            .filter(|row| row.name == pending_name);
        let mobile = mobile_parts
            .next()
            .context("missing single prospective mobile record")?;
        let backend_clock = matches!(&mobile.creation, StoredTimestamp::PostgreSql(_));
        ensure!(
            mobile_parts.next().is_none()
                && mobile.part == 0
                && mobile.attributes == 0
                && mobile.creation == mobile.modified
                && backend_clock,
            "unclassified prospective mobile header"
        );
        let previous_mobile = mobile_identity(&mobile.bytes)?;
        let mut external = BTreeMap::new();
        let suffix = PROSPECTIVE_SERVICE_SUFFIX.to_ascii_lowercase();
        let generation = if projected
            .files
            .iter()
            .any(|row| external_registry_row(&row.name))
        {
            Some(
                projected
                    .validate()?
                    .staged
                    .filter(|stage| !stage.generation.is_nil())
                    .context("pending PostgreSQL external-source stage is absent or nil")?
                    .generation,
            )
        } else {
            None
        };
        for row in &projected.files {
            crate::cancel::check()?;
            if row.name == pending_name {
                continue;
            }
            if external_registry_row(&row.name) {
                ensure!(
                    row.part == 0
                        && row.attributes == 0
                        && row.creation == mobile.creation
                        && row.modified == mobile.modified,
                    "unclassified PostgreSQL external-source Files header"
                );
                let generation =
                    generation.context("missing PostgreSQL external-source generation")?;
                let name = final_external_registry_name(&row.name, generation)?;
                let bytes = logical_stored_row("Files", &projected.files, &row.name)?
                    .context("missing PostgreSQL prospective external-source record")?;
                ensure!(
                    external.insert(name, bytes).is_none(),
                    "duplicate PostgreSQL prospective external-source record"
                );
            } else {
                ensure!(
                    !row.name.eq_ignore_ascii_case(MOBILE_VERSIONS)
                        && !row.name.to_ascii_lowercase().ends_with(&suffix),
                    "{PROSPECTIVE_FILE_UNCLASSIFIED} {}",
                    row.name
                );
            }
        }
        ensure!(
            external.is_empty()
                || (external.len() > 1 && external.contains_key(EDS_FILE_OWNER_VECTOR)),
            "{PROSPECTIVE_FILE_UNCLASSIFIED} inventory"
        );
        projected
            .files
            .retain(|row| row.name != pending_name && !external_registry_row(&row.name));
        Ok(Self {
            mobile: previous_mobile,
            external,
        })
    }

    fn require_plan(&self, plan: &PublicationPlan) -> Result<()> {
        let rows = &plan.output().files;
        let mut planned = BTreeSet::new();
        for row in rows.iter().filter(|row| external_registry_row(&row.name)) {
            ensure!(
                row.part == 0 && planned.insert(row.name.as_str()),
                "planned PostgreSQL external-source registry is not a complete single-part inventory"
            );
        }
        ensure!(
            planned
                .iter()
                .copied()
                .eq(self.external.keys().map(String::as_str)),
            "prospective PostgreSQL external-source registry differs from the exact owner census"
        );
        for (name, retained) in &self.external {
            let expected = logical_stored_row("Files", rows, name)?
                .context("planned PostgreSQL external-source record is absent")?;
            let matches = if name == EDS_FILE_OWNER_VECTOR {
                &expected == retained
            } else {
                let expected = inflate_complete_row(&expected)?;
                inflate_complete_row_bounded(retained, expected.len())? == expected
            };
            ensure!(
                matches,
                "prospective PostgreSQL external-source record differs from the held plan"
            );
        }
        let final_mobile = logical_stored_row("Files", rows, MOBILE_VERSIONS)?
            .context("planned mobile generation missing")?;
        ensure!(
            mobile_identity(&final_mobile)? != self.mobile,
            "continuation reuses pending mobile generation"
        );
        Ok(())
    }
}

/// A late native EDS preparation can reserve only virtual external relations
/// in its current book. Hide that reservation from the logical starting
/// book after proving it is a prefix of the prospective allocation. The
/// caller still requires that complete allocation to equal the held plan.
fn project_core_names(
    projected: &mut ConfigurationSnapshot,
    prospective: Option<&DbNames>,
) -> Result<()> {
    let retained = logical_stored_row("Params", &projected.params, DB_NAMES)?
        .context("missing original PostgreSQL name book")?;
    let retained = inflate_complete_row(&retained)?;
    if retained == CORE_NAMES {
        return Ok(());
    }
    let core = DbNames::parse_strict(CORE_NAMES)?;
    let current = DbNames::parse_strict(&retained)?;
    let prospective = prospective.context("reserved PostgreSQL names have no prospective book")?;
    let reserved = current
        .entries
        .strip_prefix(core.entries.as_slice())
        .context("PostgreSQL reserved external-source name prefix changes the core")?;
    let expected_max = core
        .max
        .checked_add(u64::try_from(reserved.len())?)
        .context("PostgreSQL reserved name counter overflows")?;
    ensure!(
        !reserved.is_empty()
            && current.max == expected_max
            && prospective.max > current.max
            && prospective.entries.len() > current.entries.len()
            && prospective.entries.starts_with(&current.entries),
        "{VIRTUAL_NAME_PREFIX_MISMATCH}"
    );
    let mut identities = BTreeSet::new();
    for (number, entry) in (core.max + 1..=expected_max).zip(reserved) {
        let owner = Uuid::parse_str(&entry.uuid)
            .context("invalid PostgreSQL reserved external-source name UUID")?;
        ensure!(
            entry.kind == external_data_source_layout::VIRTUAL_TABLE_KIND
                && entry.number == number
                && !owner.is_nil()
                && owner.to_string() == entry.uuid
                && identities.insert(owner)
                && !core
                    .entries
                    .iter()
                    .any(|core_entry| core_entry.uuid == entry.uuid),
            "{VIRTUAL_NAME_ENTRY_INVALID}"
        );
    }

    let mut original_part = None;
    for name in [DB_NAMES, PENDING_NAMES] {
        let mut parts = projected
            .params
            .iter()
            .enumerate()
            .filter(|(_, row)| row.name.eq_ignore_ascii_case(name));
        let (index, part) = parts
            .next()
            .context("missing physical PostgreSQL DBNames")?;
        let pg_clock = matches!(part.creation, StoredTimestamp::PostgreSql(_));
        ensure!(
            parts.next().is_none()
                && part.name == name
                && part.part == 0
                && part.attributes == 0
                && part.creation == part.modified
                && pg_clock,
            "unclassified PostgreSQL reserved DBNames header"
        );
        if name == DB_NAMES {
            original_part = Some(index);
        }
    }
    let index = original_part.context("missing physical PostgreSQL DBNames")?;
    let part = &mut projected.params[index];
    part.bytes = deflate(CORE_NAMES)?;
    part.data_size = u64::try_from(part.bytes.len())?;
    Ok(())
}

/// Exact preparation projection. Late prospective DBNames/SI must describe
/// the same deterministic allocation and all planned per-object SI bytes.
/// A prospective registry must also match every complete planned owner
/// payload and the raw vector before the held write path can proceed.
pub(super) fn project_plan(
    raw: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    clock: &StoredTimestamp,
) -> Result<(ConfigurationSnapshot, PublicationPlan)> {
    let settled_first = matches!(classify(raw)?, Disposition::FirstCopies);
    ensure!(settled_first, "PostgreSQL first preparation is not settled");
    ensure!(
        raw.published_schema == CORE_SCHEMA,
        "PostgreSQL first preparation differs from retained core schema"
    );
    for rows in [&raw.params, &raw.files] {
        let mut names = BTreeMap::new();
        for row in rows {
            if let Some(previous) = names.insert(row.name.to_lowercase(), &row.name) {
                ensure!(
                    previous == &row.name,
                    "aliased PostgreSQL prospective physical parts"
                );
            }
        }
    }
    let version = logical_stored_row("Params", &raw.params, DB_NAMES_VERSION)?
        .context("missing original PostgreSQL name book version")?;
    parse_row_strict(&version)?;
    ensure!(
        !Uuid::parse_str(&parse_version(&version)?)?.is_nil(),
        "nil PostgreSQL name book version"
    );
    let mut projected = raw.clone();
    projected.active.clear();
    let prospective_names = names(raw, PENDING_NAMES)?;
    project_core_names(&mut projected, prospective_names.as_ref())?;
    let prospective_suffix = PROSPECTIVE_SERVICE_SUFFIX.to_ascii_lowercase();
    let mut si = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    for row in &raw.params {
        let lower = row.name.to_ascii_lowercase();
        if row.name == PENDING_NAMES || lower.ends_with(PENDING_SI) {
            ensure!(
                row.attributes == 0 && row.creation == row.modified,
                "unclassified PostgreSQL prospective Params header"
            );
            if row.name != PENDING_NAMES {
                let owner = lower
                    .strip_suffix(PENDING_SI)
                    .context("invalid prospective SI suffix")?;
                ensure!(
                    !Uuid::parse_str(owner)?.is_nil() && row.name == lower,
                    "invalid prospective SI owner"
                );
                si.insert(
                    format!("{owner}{SI_SUFFIX}"),
                    logical_stored_row("Params", &raw.params, &row.name)?
                        .context("missing prospective SI")?,
                );
            }
            excluded.insert(row.name.clone());
        } else {
            ensure!(
                !lower.ends_with(&prospective_suffix) && !lower.eq_ignore_ascii_case(PENDING_NAMES),
                "unknown prospective PostgreSQL parameter {}",
                row.name
            );
        }
    }
    ensure!(
        prospective_names.is_some() || si.is_empty(),
        "partial prospective PostgreSQL SI"
    );
    projected.params.retain(|row| !excluded.contains(&row.name));
    let files = PendingFiles::project(&mut projected)?;
    let plan = if files.external.is_empty() {
        plan_first(&projected, options, clock)?
    } else {
        plan_first_postgres_recovery(&projected, options, clock)?
    };
    require_enumeration_seed_cohort(&plan)?;
    files.require_plan(&plan)?;
    if let Some(prospective_names) = prospective_names {
        ensure!(
            names(plan.output(), DB_NAMES)? == Some(prospective_names),
            "prospective PostgreSQL allocation differs from exact stage"
        );
        let expected: BTreeSet<_> = plan
            .output()
            .params
            .iter()
            .map(|row| row.name.to_ascii_lowercase())
            .filter(|name| name.ends_with(SI_SUFFIX))
            .collect();
        ensure!(
            expected == si.keys().cloned().collect(),
            "prospective PostgreSQL SI census differs"
        );
        for (name, payload) in si {
            let planned = logical_stored_row("Params", &plan.output().params, &name)?
                .context("planned prospective SI missing")?;
            ensure!(
                inflate_complete_row(&planned)? == inflate_complete_row(&payload)?,
                "prospective PostgreSQL SI differs: {name}"
            );
        }
    }
    Ok((projected, plan))
}

struct Prepared {
    idle: ConfigurationSnapshot,
    models: BTreeMap<String, PhysicalTable>,
    seeds: BTreeMap<String, InitialTableRows>,
    enum_tables: BTreeSet<String>,
    late: bool,
}

/// Only the measured native Enumeration and predefined ScheduledJob schemas can
/// authorize dropping generated records. An initial record group from another
/// family is still outside measured recovery, even when its pending physical
/// relation is empty.
fn require_enumeration_seed_cohort(plan: &PublicationPlan) -> Result<()> {
    ensure!(
        plan.existing_initial_rows().is_empty(),
        "PostgreSQL pending recovery does not support core service seeds"
    );
    if plan.initial_rows().is_empty() {
        return Ok(());
    }
    let schema = DbSchema::parse_strict(&plan.output().published_schema)?;
    let mut admitted = BTreeSet::new();
    for position in 0..schema.len() {
        let declaration = schema.view(position)?;
        let number = declaration.number()?;
        let is_enum = enum_main_entry(number)
            .ok()
            .and_then(|enumeration| {
                Some(declaration.same_definition_except_number(&TableView::new(&enumeration).ok()?))
            })
            .unwrap_or(false);
        let is_scheduled_job = declaration.same_definition_except_number(&TableView::new(
            &ibcmd_restructure::scheduled_jobs::table_entry(number),
        )?);
        if is_enum || is_scheduled_job {
            for table in physical_tables(&declaration)? {
                admitted.insert(table.name);
            }
        }
    }
    ensure!(
        plan.initial_rows()
            .iter()
            .all(|group| admitted.contains(group.table())),
        "unrepresented PostgreSQL recovery seed cohort"
    );
    Ok(())
}

fn prepare(
    raw: &ConfigurationSnapshot,
    options: &BootstrapOptions,
    clock: &StoredTimestamp,
) -> Result<Prepared> {
    let Disposition::RollbackCreated(pending) = classify(raw)? else {
        anyhow::bail!("not a PostgreSQL created pending generation");
    };
    let mut idle = raw.clone();
    idle.schema_storage[0].status = storage::STATUS_IDLE;
    idle.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
    let (_, plan) = project_plan(&idle, options, clock)?;
    let intended = DbSchema::parse_strict(&plan.output().published_schema)?;
    let mut models = BTreeMap::new();
    let mut seeds = BTreeMap::new();
    let mut enum_tables = BTreeSet::new();
    for (position, declaration) in pending.tables().iter().enumerate() {
        let view = pending.view(position)?;
        let index = intended
            .position(view.name())
            .context("pending PostgreSQL declaration absent from exact stage")?;
        ensure!(
            declaration == &intended.tables()[index],
            "pending PostgreSQL logical table differs from staged allocation"
        );
        let is_enum = enum_main_entry(view.number()?)
            .ok()
            .and_then(|enumeration| {
                Some(view.same_definition_except_number(&TableView::new(&enumeration).ok()?))
            })
            .unwrap_or(false);
        for expected in physical_tables(&view)? {
            let model = plan
                .created_tables()
                .iter()
                .find(|model| model.name == expected.name)
                .context("pending PostgreSQL relation is not a newly planned table")?;
            let name = format!("{}ng", model.name.to_ascii_lowercase());
            if is_enum {
                enum_tables.insert(name.clone());
            }
            if let Some(group) = plan.initial_rows_for(&model.name) {
                group.validate(model)?;
                ensure!(
                    seeds.insert(name.clone(), group.clone()).is_none(),
                    "duplicate PostgreSQL pending seed group"
                );
            }
            ensure!(
                models.insert(name, model.clone()).is_none(),
                "duplicate PostgreSQL pending relation"
            );
        }
    }
    ensure!(!models.is_empty(), "empty PostgreSQL pending declaration");
    let late = names(raw, PENDING_NAMES)?.is_some();
    if plan
        .output()
        .files
        .iter()
        .any(|row| external_registry_row(&row.name))
    {
        let created = plan
            .created_tables()
            .iter()
            .map(|table| format!("{}ng", table.name.to_ascii_lowercase()))
            .collect::<BTreeSet<_>>();
        ensure!(
            late && created.iter().eq(models.keys()),
            "late PostgreSQL external-source pending relations differ from the exact stage"
        );
    }
    if late {
        // The exact prospective book/SI marks the measured completed
        // creation phase. Every planned seed group must still be declared,
        // including an intentionally empty Enum; an absent model cannot
        // stand in for its required records.
        for group in plan.initial_rows() {
            let pending_name = format!("{}ng", group.table().to_ascii_lowercase());
            ensure!(
                seeds.get(&pending_name) == Some(group),
                "late PostgreSQL generation is missing a planned seed relation"
            );
        }
    }
    Ok(Prepared {
        idle,
        models,
        seeds,
        enum_tables,
        late,
    })
}

/// Retain the physical index role and key semantics while comparing a
/// generated witness with the measured NG names. Only catalog-owned names
/// differ between these otherwise identical definitions.
fn normalized_definition(raw: &str, table: &PhysicalTable) -> Result<serde_json::Value> {
    let mut facts: serde_json::Value = serde_json::from_str(raw)?;
    let relation = format!("{}ng", table.name.to_ascii_lowercase());
    let primary = format!("{relation}_pkey");
    let mut roles = BTreeMap::new();
    if table.inline_pk.is_some() {
        roles.insert(primary.clone(), "primary".to_owned());
    }
    for (position, index) in table.indexes.iter().enumerate() {
        ensure!(
            roles
                .insert(
                    format!("{}ng", index.name.to_ascii_lowercase()),
                    format!("index-{position}")
                )
                .is_none(),
            "duplicate expected PostgreSQL index name"
        );
    }
    let indexes = facts
        .get_mut("indexes")
        .and_then(serde_json::Value::as_array_mut)
        .context("missing pending index proof")?;
    ensure!(indexes.len() == roles.len(), "pending index census differs");
    let mut seen = BTreeSet::new();
    for index in indexes.iter_mut() {
        let name = index["name"]
            .as_str()
            .context("missing pending index name")?
            .to_owned();
        let role = roles
            .get(&name)
            .context("unclassified pending index name")?;
        ensure!(
            seen.insert(name.clone()),
            "duplicate pending index definition"
        );
        let definition = index["definition"]
            .as_str()
            .context("missing pending index definition")?;
        let unique = if index["unique"]
            .as_bool()
            .context("missing pending uniqueness")?
        {
            "UNIQUE "
        } else {
            ""
        };
        // Typed plan names are simple ordinary ASCII native names. The
        // server itself emits the remaining index expression/ordering text.
        let prefix = format!("CREATE {unique}INDEX {name} ON ");
        let target = definition
            .strip_prefix(&prefix)
            .context("unclassified pending index declaration")?;
        let tail = target
            .strip_prefix(&format!("public.{relation} USING "))
            .or_else(|| target.strip_prefix(&format!("{relation} USING ")))
            .context("pending index targets a different table")?
            .to_owned();
        index["definition"] = serde_json::Value::String(tail);
        index["name"] = serde_json::Value::String(role.clone());
    }
    indexes.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let constraints = facts
        .get_mut("constraints")
        .and_then(serde_json::Value::as_array_mut)
        .context("missing pending constraints")?;
    for constraint in constraints.iter_mut() {
        let name = constraint["name"]
            .as_str()
            .context("missing constraint name")?;
        let normalized = if name == primary && constraint["kind"] == PRIMARY_CONSTRAINT {
            "primary".to_owned()
        } else if constraint["kind"] == NOT_NULL_CONSTRAINT {
            let suffix = name
                .strip_prefix(&format!("{relation}_"))
                .context("unclassified pending constraint name")?;
            ensure!(
                table.columns.iter().any(|col| !col.nullable
                    && suffix == format!("{}_not_null", col.name.to_ascii_lowercase())),
                "unclassified pending NOT NULL name"
            );
            suffix.to_owned()
        } else {
            anyhow::bail!("unclassified PostgreSQL pending constraint");
        };
        constraint["name"] = serde_json::Value::String(normalized);
    }
    constraints.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(facts)
}

/// On the measured 8.5.1 late Enum interruption, the populated reference
/// column and its index key have `plain` storage whereas the empty renderer
/// witness uses `extended`. Every other property still compares exactly.
fn normalize_populated_enum_storage(
    observed: &mut serde_json::Value,
    witness: &serde_json::Value,
    model: &PhysicalTable,
) -> Result<()> {
    let references = model
        .columns
        .iter()
        .filter(|column| column.sql_type == SqlType::Reference)
        .collect::<Vec<_>>();
    let [reference] = references.as_slice() else {
        anyhow::bail!("invalid recovered Enumeration reference schema")
    };
    let reference = reference.name.to_ascii_lowercase();
    let normalize = |observed: &mut serde_json::Value, witness: &serde_json::Value| -> Result<()> {
        let actual = observed
            .as_array_mut()
            .context("missing pending column catalog")?;
        let expected = witness
            .as_array()
            .context("missing witness column catalog")?;
        ensure!(
            actual.len() == expected.len(),
            "pending column census differs"
        );
        for (actual, expected) in actual.iter_mut().zip(expected) {
            if actual["name"] == reference
                && expected["name"] == reference
                && actual["storage"] == PLAIN_STORAGE
                && expected["storage"] == EXTENDED_STORAGE
            {
                actual["storage"] = expected["storage"].clone();
            }
        }
        Ok(())
    };
    normalize(&mut observed["columns"], &witness["columns"])?;
    let actual = observed["indexes"]
        .as_array_mut()
        .context("missing pending index catalog")?;
    let expected = witness["indexes"]
        .as_array()
        .context("missing witness index catalog")?;
    ensure!(
        actual.len() == expected.len(),
        "pending index census differs"
    );
    for (actual, expected) in actual.iter_mut().zip(expected) {
        ensure!(
            actual["name"] == expected["name"],
            "pending index role differs"
        );
        normalize(&mut actual["columns"], &expected["columns"])?;
    }
    Ok(())
}

// The core catalog digest proves portable structural properties. In addition
// a discarded relation may not own arbitrary side effects (grants, comments,
// labels, extension membership, sequences or unrelated dependent objects).
const DISPOSABLE: &str = r#"WITH RECURSIVE edges(parent,child) AS (
 SELECT indrelid,indexrelid FROM pg_catalog.pg_index UNION ALL SELECT oid,reltoastrelid FROM pg_catalog.pg_class WHERE reltoastrelid<>0
), objects(oid) AS (
 SELECT c.oid FROM pg_catalog.pg_class c WHERE c.oid=pg_catalog.to_regclass($1)
 UNION SELECT e.child FROM objects o JOIN edges e ON e.parent=o.oid
), types(oid) AS (
 SELECT t.oid FROM pg_catalog.pg_type t JOIN objects o ON o.oid=t.typrelid
 UNION SELECT a.oid FROM pg_catalog.pg_type a JOIN pg_catalog.pg_type t ON a.oid=t.typarray JOIN objects o ON o.oid=t.typrelid
), constraints(oid) AS (SELECT c.oid FROM pg_catalog.pg_constraint c JOIN objects o ON o.oid=c.conrelid),
admitted(classid,oid) AS (
 SELECT 'pg_class'::pg_catalog.regclass,oid FROM objects
 UNION ALL SELECT 'pg_type'::pg_catalog.regclass,oid FROM types
 UNION ALL SELECT 'pg_constraint'::pg_catalog.regclass,oid FROM constraints
 UNION ALL SELECT 'pg_attrdef'::pg_catalog.regclass,d.oid FROM pg_catalog.pg_attrdef d JOIN objects o ON o.oid=d.adrelid
)
SELECT (EXISTS(SELECT 1 FROM objects)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_class c JOIN objects o ON c.oid=o.oid WHERE c.relacl IS NOT NULL OR c.relowner<>(SELECT oid FROM pg_catalog.pg_roles WHERE rolname=current_user) OR c.relkind NOT IN('r','i','t'))
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_type t JOIN types o ON t.oid=o.oid WHERE t.typacl IS NOT NULL OR t.typowner<>(SELECT oid FROM pg_catalog.pg_roles WHERE rolname=current_user))
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_attribute a JOIN objects o ON a.attrelid=o.oid WHERE a.attacl IS NOT NULL)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_description d JOIN admitted a ON d.classoid=a.classid AND d.objoid=a.oid)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_seclabel d JOIN admitted a ON d.classoid=a.classid AND d.objoid=a.oid)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_depend d JOIN admitted a ON d.classid=a.classid AND d.objid=a.oid WHERE d.refclassid='pg_extension'::pg_catalog.regclass)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_depend d JOIN admitted a ON d.refclassid=a.classid AND d.refobjid=a.oid WHERE NOT EXISTS(SELECT 1 FROM admitted x WHERE x.classid=d.classid AND x.oid=d.objid))),
 (SELECT coalesce(json_agg(json_build_array(CASE classid WHEN 'pg_class'::pg_catalog.regclass THEN 'pg_class' WHEN 'pg_type'::pg_catalog.regclass THEN 'pg_type' WHEN 'pg_constraint'::pg_catalog.regclass THEN 'pg_constraint' WHEN 'pg_attrdef'::pg_catalog.regclass THEN 'pg_attrdef' END,oid::text)),'[]'::json)::text FROM admitted)"#;

type ObjectId = (String, String);
type ObjectCensus = BTreeMap<ObjectId, String>;

/// Exact public relation, index and type identities, including those that
/// the ordinary table census alone cannot bind. Only independently proven
/// owned objects may disappear during a pending generation drop.
pub(super) fn public_objects(connection: &mut PgConnection) -> Result<ObjectCensus> {
    let mut result = BTreeMap::new();
    physical::query_on(
        connection,
        "SELECT 'pg_class',c.oid::text,c.relname::text FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' UNION ALL SELECT 'pg_type',t.oid::text,t.typname::text FROM pg_catalog.pg_type t JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname='public'",
        &[],
        &mut |mut row| {
            let key = (row.take_text(0)?, row.take_text(1)?);
            ensure!(
                result.insert(key, row.take_text(2)?).is_none(),
                "duplicate PostgreSQL catalog identity"
            );
            Ok(())
        },
    )?;
    Ok(result)
}

fn require_disposable(connection: &mut PgConnection, name: &str) -> Result<BTreeSet<ObjectId>> {
    let qualified = physical::qualified(name)?;
    let mut values = Vec::new();
    physical::query_on(
        connection,
        DISPOSABLE,
        &[SqlParam::Text(&qualified)],
        &mut |mut row| {
            ensure!(
                row.values.len() == 2 && row.i64(0)? == 1,
                "pending PostgreSQL relation has unrepresented side effects: {name}"
            );
            let objects: Vec<ObjectId> = serde_json::from_str(&row.take_text(1)?)?;
            let unique: BTreeSet<_> = objects.iter().cloned().collect();
            ensure!(
                !objects.is_empty() && unique.len() == objects.len(),
                "invalid disposable catalog object census"
            );
            values.push(unique);
            Ok(())
        },
    )?;
    ensure!(
        values.len() == 1,
        "missing disposable PostgreSQL relation proof: {name}"
    );
    Ok(values.remove(0))
}

fn verify_pending(
    connection: &mut PgConnection,
    prepared: &Prepared,
    renderer: &Renderer,
    profile: BootstrapProfile,
) -> Result<BTreeSet<ObjectId>> {
    let catalog = catalog_facts(connection)?;
    let mut disposable = BTreeSet::new();
    for (name, model) in &prepared.models {
        crate::cancel::check()?;
        let populated = physical::row_count(connection, name)? != 0;
        if prepared.late
            && let Some(group) = prepared.seeds.get(name)
        {
            physical::verify_pending_seed(connection, model, renderer, group)?;
        } else {
            ensure!(
                !populated,
                "{}",
                if prepared.late {
                    "unrepresented PostgreSQL pending data"
                } else {
                    "early PostgreSQL generation contains pending records"
                }
            );
            physical::verify_pending_empty(connection, model, renderer)?;
        }
        for object in require_disposable(connection, name)? {
            ensure!(
                disposable.insert(object),
                "pending relations share a disposable catalog identity"
            );
        }
        let mut observed = normalized_definition(
            catalog
                .get(name)
                .context("missing pending catalog definition")?,
            model,
        )
        .with_context(|| format!("unclassified retained PostgreSQL pending definition: {name}"))?;
        // The schema renderer is the independent typed witness. Probe DDL
        // and its removal are in the same transaction, under the same locks.
        // Keep the full random identity while leaving room for PostgreSQL's
        // generated column-based NOT NULL names. A longer relation prefix
        // truncates the prefix in those names at NAMEDATALEN.
        let prefix = format!("_w_{}", Uuid::new_v4().simple());
        let mut witness = model.clone();
        witness.name = prefix.clone();
        for (position, index) in witness.indexes.iter_mut().enumerate() {
            index.name = format!("{prefix}_i{position}");
        }
        let before = public_objects(connection)?;
        catalog::require(connection, std::slice::from_ref(&witness), renderer)?;
        for statement in renderer.create_table(&witness, "NG")? {
            physical::command(connection, &statement, super::ddl_tag(&statement)?)?;
        }
        let probe = format!("{prefix}ng");
        physical::verify_pending_empty(connection, &witness, renderer)?;
        let _ = require_disposable(connection, &probe)?;
        let actual = catalog_facts(connection)?;
        let expected = normalized_definition(
            actual
                .get(&probe)
                .context("missing pending witness catalog")?,
            &witness,
        )
        .with_context(|| {
            format!("unclassified independently rendered PostgreSQL definition: {name}")
        })?;
        if populated
            && profile == BootstrapProfile::Platform85
            && prepared.enum_tables.contains(name)
        {
            normalize_populated_enum_storage(&mut observed, &expected, model)?;
        }
        ensure!(
            observed == expected,
            "pending PostgreSQL physical definition differs from typed witness: {name}"
        );
        physical::command(
            connection,
            &format!("DROP TABLE {}", physical::qualified(&probe)?),
            "DROP TABLE",
        )?;
        ensure!(
            public_objects(connection)? == before,
            "pending PostgreSQL witness left catalog objects"
        );
    }
    Ok(disposable)
}

pub(super) fn require_core(connection: &mut PgConnection, core: &BTreeSet<String>) -> Result<()> {
    physical::canonical_output(connection)?;
    // Catalog SHARE locks precede the first read; a concurrent compatible
    // holder can still prevent our later DDL lock upgrade. Fail promptly
    // instead of waiting indefinitely behind that holder.
    physical::command(connection, "SET LOCAL lock_timeout='1000ms'", "SET")?;
    physical::require_core_layout(connection)?;
    physical::require_initial_extensions(connection)?;
    for name in ["_extensionsrestruct", "_extensionsrestructngs"] {
        ensure!(
            physical::row_count(connection, name)? == 0,
            "unrepresented PostgreSQL extension restructure state"
        );
    }
    require_core_catalog(connection, core)?;
    // No event triggers may observe the transient or actual DDL.
    let mut events = Vec::new();
    physical::query_on(
        connection,
        "SELECT count(*) FROM pg_catalog.pg_event_trigger",
        &[],
        &mut |row| {
            events.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(events == [0], "unrepresented PostgreSQL DDL event trigger");
    Ok(())
}

pub(super) fn rollback_created(
    mut tx: crate::snapshot::postgres::LockedSnapshot<'_>,
    admitted: &BTreeMap<String, u32>,
    options: &BootstrapOptions,
) -> Result<crate::config_repair::Report> {
    let raw = tx.snapshot().clone();
    let clock = super::clock(tx.connection())?;
    let prepared = prepare(&raw, options, &clock)?;
    let core = core_relations()?;
    let pending: BTreeSet<_> = prepared.models.keys().cloned().collect();
    let live: BTreeSet<_> = admitted.keys().cloned().collect();
    ensure!(
        core.is_disjoint(&pending) && live == core.union(&pending).cloned().collect(),
        "unclassified PostgreSQL pending relation census"
    );
    tx.require_catalog_lockset(&catalog_lockset())?;
    for name in &live {
        tx.require_locked(name)?;
    }
    require_core(tx.connection(), &core)?;
    let preserved = physical::preserved(tx.connection(), &core)?;
    let old_definitions = physical::require_core_layout(tx.connection())?;
    let renderer = Renderer::new(physical::identifier_bound(tx.connection())?)?;
    let objects = public_objects(tx.connection())?;
    let disposable = verify_pending(tx.connection(), &prepared, &renderer, options.profile)?;
    ensure!(
        public_objects(tx.connection())? == objects,
        "PostgreSQL pending witness changed retained identities"
    );
    let retained_objects: ObjectCensus = objects
        .into_iter()
        .filter(|(id, _)| !disposable.contains(id))
        .collect();
    commit_pending(tx, raw, prepared, admitted, |connection| {
        ensure!(
            public_objects(connection)? == retained_objects,
            "PostgreSQL repair changed unrelated catalog objects"
        );
        require_core_catalog(connection, &core)?;
        ensure!(
            physical::require_core_layout(connection)? == old_definitions,
            "PostgreSQL repair changed core service definitions"
        );
        physical::verify_preserved(connection, &preserved)
    })
}

/// The actual transaction owner is shared by the wire tests and the fully
/// proved physical route above. No caller can commit without the exact raw
/// snapshot/OID binding, individual command receipts and full raw postimage.
fn commit_pending(
    mut tx: crate::snapshot::postgres::LockedSnapshot<'_>,
    raw: ConfigurationSnapshot,
    prepared: Prepared,
    admitted: &BTreeMap<String, u32>,
    verify: impl FnOnce(&mut PgConnection) -> Result<()>,
) -> Result<crate::config_repair::Report> {
    let pending: BTreeSet<_> = prepared.models.keys().cloned().collect();
    tx.require_preimage(&raw)?;
    ensure!(
        crate::snapshot::postgres::ordinary_public_relation_ids(
            tx.connection(),
            TransactionStatus::InTransaction
        )? == *admitted,
        "pending PostgreSQL identity changed before repair"
    );
    for name in &pending {
        crate::cancel::check()?;
        tx.require_locked(name)?;
        // Without CASCADE: unrepresented external dependencies refuse.
        physical::command(
            tx.connection(),
            &format!("DROP TABLE {}", physical::qualified(name)?),
            "DROP TABLE",
        )?;
    }
    physical::reset_pending_schema(tx.connection(), &raw.schema_storage[0])?;
    let expected_ids: BTreeMap<_, _> = admitted
        .iter()
        .filter(|(name, _)| !pending.contains(*name))
        .map(|(n, oid)| (n.clone(), *oid))
        .collect();
    tx.commit(|connection, _| {
        ensure!(
            super::read(connection)? == prepared.idle,
            "PostgreSQL repair changed unrelated service rows"
        );
        ensure!(
            crate::snapshot::postgres::ordinary_public_relation_ids(
                connection,
                TransactionStatus::InTransaction
            )? == expected_ids,
            "PostgreSQL core identities changed after repair"
        );
        verify(connection)
    })?;
    Ok(crate::config_repair::Report {
        operation: "infobase config repair",
        backend: "postgres-own-first-repair",
        nothing_to_repair: false,
        rolled_back_tables: pending.len(),
        backup: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mssql_config_apply::first_route_tests::{
            constant_stage_profile, enum_stage_profile, repair_stage,
        },
        portable::plan_first,
        snapshot::StoredRow,
    };
    use ibcmd_restructure::{
        names::{deflate, version_row},
        schema::DbSchema,
        service_cache::{DB_NAMES, DB_NAMES_VERSION, MOBILE_VERSIONS, PROSPECTIVE_SERVICE_SUFFIX},
    };
    use ibcmd_restructure_engine::restructure::{bootstrap::BootstrapProfile, storage};
    use uuid::Uuid;

    fn row(name: &str, bytes: Vec<u8>, clock: &StoredTimestamp) -> StoredRow {
        StoredRow {
            name: name.into(),
            part: 0,
            creation: clock.clone(),
            modified: clock.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }

    pub(super) fn interrupted(
        profile: BootstrapProfile,
    ) -> (ConfigurationSnapshot, BootstrapOptions, StoredTimestamp) {
        interrupted_from(
            repair_stage(profile == BootstrapProfile::Platform85),
            profile,
            false,
        )
    }

    fn interrupted_from(
        mut source: ConfigurationSnapshot,
        profile: BootstrapProfile,
        seeded: bool,
    ) -> (ConfigurationSnapshot, BootstrapOptions, StoredTimestamp) {
        let clock = StoredTimestamp::PostgreSql("2026-12-01T22:30:00.000000 AD".into());
        for record in source
            .staged
            .iter_mut()
            .chain(&mut source.params)
            .chain(&mut source.files)
        {
            record.creation = clock.clone();
            record.modified = clock.clone();
        }
        let schema =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt")
                .to_vec();
        let names =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
        source.published_schema = schema.clone();
        source.schema_storage[0].current_schema = schema.clone();
        source.params.retain(|item| item.name != DB_NAMES);
        source
            .params
            .push(row(DB_NAMES, deflate(names).unwrap(), &clock));
        source.params.push(row(
            DB_NAMES_VERSION,
            version_row(&Uuid::new_v4().to_string()),
            &clock,
        ));
        let options = BootstrapOptions {
            profile,
            ..Default::default()
        };
        let plan = plan_first(&source, &options, &clock).unwrap();
        assert_eq!(!plan.initial_rows().is_empty(), seeded);
        assert!(!plan.created_tables().is_empty());
        let old = DbSchema::parse_strict(&schema).unwrap();
        let final_schema = DbSchema::parse_strict(&plan.output().published_schema).unwrap();
        let pending = DbSchema::from_tables(
            (0..final_schema.len())
                .filter(|&i| old.position(final_schema.view(i).unwrap().name()).is_none())
                .map(|i| final_schema.tables()[i].clone())
                .collect(),
        );
        assert!(!pending.is_empty());
        source.schema_storage[0].status = storage::STATUS_CREATED;
        source.schema_storage[0].new_generation_created = pending.to_text();
        source.active = source
            .staged
            .iter()
            .cloned()
            .map(|mut row| {
                row.name.push_str(".new");
                row
            })
            .collect();
        source.files.push(row(
            &format!("{MOBILE_VERSIONS}{PROSPECTIVE_SERVICE_SUFFIX}"),
            format!("{{1,{}}}", Uuid::new_v4()).into_bytes(),
            &clock,
        ));
        (source, options, clock)
    }

    #[test]
    fn prepared_empty_sql_generation_matches_exact_first_stage_on_both_profiles() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, options, clock) = interrupted(profile);
            let prepared = prepare(&source, &options, &clock).unwrap();
            assert!(!prepared.models.is_empty());
            let (_, resumed) = project_plan(&prepared.idle, &options, &clock).unwrap();
            assert_eq!(resumed.created_tables().len(), prepared.models.len());
            assert!(resumed.initial_rows().is_empty());
            assert_eq!(prepared.idle.active, source.active);
            assert_eq!(prepared.idle.staged, source.staged);
            assert_eq!(prepared.idle.params, source.params);
            assert_eq!(prepared.idle.files, source.files);
        }
    }

    #[test]
    fn pending_sql_services_and_declarations_refuse_substitution() {
        assert_eq!(core_relations().unwrap().len(), 72);
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (raw, options, clock) = interrupted(profile);
            let prepared = prepare(&raw, &options, &clock).unwrap();
            let (_, planned) = project_plan(&prepared.idle, &options, &clock).unwrap();
            let mut late = raw.clone();
            for record in &planned.output().params {
                let name = if record.name == DB_NAMES {
                    PENDING_NAMES.to_owned()
                } else if record.name.ends_with(SI_SUFFIX) {
                    format!("{}new", record.name)
                } else {
                    continue;
                };
                let mut record = record.clone();
                record.name = name;
                record.attributes = 0;
                late.params.push(record);
            }
            assert!(prepare(&late, &options, &clock).is_ok());
            let mut bad = late.clone();
            bad.params
                .iter_mut()
                .find(|r| r.name == PENDING_NAMES)
                .unwrap()
                .bytes[0] ^= 1;
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            bad.active[0].bytes[0] ^= 1;
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            bad.files.push(row("unknownNEW", vec![1], &clock));
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            let mobile = bad.files.last_mut().unwrap();
            mobile.bytes = format!("{{1,{}}}", Uuid::nil()).into_bytes();
            mobile.data_size = mobile.bytes.len() as u64;
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            bad.schema_storage[0].new_generation_created = CORE_SCHEMA.to_vec();
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            bad.schema_storage[0].status = 400;
            assert!(prepare(&bad, &options, &clock).is_err());
            let mut bad = raw.clone();
            bad.params.push(row("unrepresented.sinew", vec![0], &clock));
            assert!(prepare(&bad, &options, &clock).is_err());
        }
    }

    #[test]
    fn external_files_projection_binds_the_generation_and_complete_plan() {
        let (raw, options, clock) = interrupted(BootstrapProfile::Platform83);
        let mut idle = prepare(&raw, &options, &clock).unwrap().idle;
        let (_, ordinary) = project_plan(&idle, &options, &clock).unwrap();
        idle.active.clear();
        let generation = idle.validate().unwrap().staged.unwrap().generation;
        let owner = Uuid::new_v4();
        let name =
            format!("{EDS_FILE_OWNER_PREFIX}{owner}_{generation}{PROSPECTIVE_SERVICE_SUFFIX}");
        idle.files
            .push(row(&name, deflate(b"complete owner").unwrap(), &clock));
        idle.files.push(row(EDS_FILE_OWNER_VECTOR, vec![0], &clock));
        let original = idle.clone();
        let projected = PendingFiles::project(&mut idle).unwrap();
        let final_name = format!("{EDS_FILE_OWNER_PREFIX}{owner}_{}", Uuid::nil());
        assert_eq!(
            projected
                .external
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([EDS_FILE_OWNER_VECTOR, final_name.as_str()])
        );
        assert!(projected.require_plan(&ordinary).is_err());
        assert!(
            !idle
                .files
                .iter()
                .any(|row| external_registry_row(&row.name))
        );
        for replacement in [
            format!(
                "{EDS_FILE_OWNER_PREFIX}{owner}_{}{PROSPECTIVE_SERVICE_SUFFIX}",
                Uuid::nil()
            ),
            format!(
                "{EDS_FILE_OWNER_PREFIX}{}_{generation}{PROSPECTIVE_SERVICE_SUFFIX}",
                Uuid::nil()
            ),
            name.to_ascii_lowercase(),
        ] {
            let mut changed = original.clone();
            changed
                .files
                .iter_mut()
                .find(|row| row.name == name)
                .unwrap()
                .name = replacement;
            assert!(PendingFiles::project(&mut changed).is_err());
        }
        let mut changed = original.clone();
        changed
            .files
            .iter_mut()
            .find(|row| row.name == name)
            .unwrap()
            .attributes = 1;
        assert!(PendingFiles::project(&mut changed).is_err());
        let mut changed = original.clone();
        changed.files.push(changed.files.last().unwrap().clone());
        assert!(PendingFiles::project(&mut changed).is_err());
    }

    #[test]
    fn reserved_external_names_are_proved_before_pending_files() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (mut source, options, clock) = interrupted(profile);
            let mut current = DbNames::parse_strict(CORE_NAMES).unwrap();
            for number in 53..=55 {
                current.entries.push(ibcmd_restructure::names::NameEntry {
                    uuid: Uuid::from_u128(number.into()).to_string(),
                    kind: external_data_source_layout::VIRTUAL_TABLE_KIND.into(),
                    number,
                });
            }
            current.max = 55;
            let mut intended = current.clone();
            intended.entries.push(ibcmd_restructure::names::NameEntry {
                uuid: Uuid::from_u128(56).to_string(),
                kind: "Reference".into(),
                number: 56,
            });
            intended.max = 56;
            source.params.retain(|row| row.name != DB_NAMES);
            source
                .params
                .push(row(DB_NAMES, current.to_row().unwrap(), &clock));
            source
                .params
                .push(row(PENDING_NAMES, intended.to_row().unwrap(), &clock));
            source
                .files
                .push(row(EDS_FILE_OWNER_VECTOR, vec![0], &clock));

            let error = prepare(&source, &options, &clock).err().unwrap();
            assert!(
                format!("{error:#}").contains(PROSPECTIVE_FILE_UNCLASSIFIED),
                "{error:#}"
            );

            let mut changed = current.clone();
            changed.entries.last_mut().unwrap().kind = "Reference".into();
            source.params.retain(|row| row.name != DB_NAMES);
            source
                .params
                .push(row(DB_NAMES, changed.to_row().unwrap(), &clock));
            let error = prepare(&source, &options, &clock).err().unwrap();
            assert!(
                format!("{error:#}").contains(VIRTUAL_NAME_PREFIX_MISMATCH),
                "{error:#}"
            );

            intended
                .entries
                .iter_mut()
                .find(|entry| entry.number == current.max)
                .unwrap()
                .kind = changed.entries.last().unwrap().kind.clone();
            source.params.retain(|row| row.name != PENDING_NAMES);
            source
                .params
                .push(row(PENDING_NAMES, intended.to_row().unwrap(), &clock));
            let error = prepare(&source, &options, &clock).err().unwrap();
            assert_eq!(format!("{error:#}"), VIRTUAL_NAME_ENTRY_INVALID);
        }
    }

    #[test]
    fn generated_enum_seed_cohort_is_admitted_but_constant_seed_refuses() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (raw, options, clock) = interrupted_from(
                enum_stage_profile(profile == BootstrapProfile::Platform85),
                profile,
                true,
            );
            let prepared = prepare(&raw, &options, &clock).unwrap();
            assert_eq!(
                prepared
                    .seeds
                    .values()
                    .map(|group| group.rows().len())
                    .sum::<usize>(),
                3
            );
            assert!(!prepared.late);
            let (_, planned) = project_plan(&prepared.idle, &options, &clock).unwrap();
            let mut late = raw.clone();
            for record in &planned.output().params {
                let name = if record.name == DB_NAMES {
                    PENDING_NAMES.to_owned()
                } else if record.name.ends_with(SI_SUFFIX) {
                    format!("{}new", record.name)
                } else {
                    continue;
                };
                let mut record = record.clone();
                record.name = name;
                record.attributes = 0;
                late.params.push(record);
            }
            let late_prepared = prepare(&late, &options, &clock).unwrap();
            assert!(late_prepared.late);
            assert_eq!(late_prepared.seeds, prepared.seeds);

            let seeded_table = late_prepared
                .seeds
                .values()
                .find(|group| !group.rows().is_empty())
                .unwrap()
                .table();
            let declared =
                DbSchema::parse_strict(&late.schema_storage[0].new_generation_created).unwrap();
            let retained = (0..declared.len())
                .filter(|&position| {
                    physical_tables(&declared.view(position).unwrap())
                        .unwrap()
                        .iter()
                        .all(|model| model.name != seeded_table)
                })
                .map(|position| declared.tables()[position].clone())
                .collect::<Vec<_>>();
            assert!(!retained.is_empty() && retained.len() < declared.len());
            late.schema_storage[0].new_generation_created =
                DbSchema::from_tables(retained).to_text();
            let missing = prepare(&late, &options, &clock)
                .err()
                .expect("late missing seeded declaration must refuse");
            assert!(
                format!("{missing:#}")
                    .contains("late PostgreSQL generation is missing a planned seed relation")
            );

            let (raw, options, clock) = interrupted_from(
                constant_stage_profile(profile == BootstrapProfile::Platform85),
                profile,
                true,
            );
            let error = prepare(&raw, &options, &clock).err().unwrap();
            assert!(format!("{error:#}").contains("unrepresented PostgreSQL recovery seed cohort"));
        }
    }

    #[test]
    fn scheduled_job_interrupted_stage_binds_predefined_seed_without_enum_normalization() {
        use crate::mssql_config_apply::first_route_tests::scheduled_job_stage_profile;

        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let modern = profile == BootstrapProfile::Platform85;
            let (raw, options, clock) =
                interrupted_from(scheduled_job_stage_profile(modern, true), profile, true);
            let prepared = prepare(&raw, &options, &clock).unwrap();
            assert!(!prepared.late);
            assert_eq!(prepared.models.len(), 1);
            assert_eq!(prepared.seeds.len(), 1);
            assert!(prepared.enum_tables.is_empty());
            let (pending_name, group) = prepared.seeds.iter().next().unwrap();
            assert!(pending_name.starts_with("_scheduledjobs"));
            assert_eq!(group.rows().len(), 1);

            let mut idle = raw.clone();
            idle.schema_storage[0].status = storage::STATUS_IDLE;
            idle.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
            let (_, plan) = project_plan(&idle, &options, &clock).unwrap();
            let mut late = raw.clone();
            for record in &plan.output().params {
                let name = if record.name == DB_NAMES {
                    PENDING_NAMES.to_owned()
                } else if record.name.ends_with(SI_SUFFIX) {
                    format!(
                        "{}{PENDING_SI}",
                        &record.name[..record.name.len() - SI_SUFFIX.len()]
                    )
                } else {
                    continue;
                };
                let mut record = record.clone();
                record.name = name;
                record.attributes = 0;
                late.params.push(record);
            }
            let late_prepared = prepare(&late, &options, &clock).unwrap();
            assert!(late_prepared.late);
            assert_eq!(late_prepared.seeds, prepared.seeds);
            assert!(late_prepared.enum_tables.is_empty());

            // Ordinary (non-predefined) job has no seed rows and is admitted empty.
            let (ordinary_raw, ordinary_options, ordinary_clock) =
                interrupted_from(scheduled_job_stage_profile(modern, false), profile, false);
            let ordinary_prepared =
                prepare(&ordinary_raw, &ordinary_options, &ordinary_clock).unwrap();
            assert_eq!(ordinary_prepared.models.len(), 1);
            assert!(ordinary_prepared.seeds.is_empty());
            assert!(ordinary_prepared.enum_tables.is_empty());
        }
    }

    #[test]
    fn populated_enum_storage_accepts_only_measured_reference_discriminator() {
        use serde_json::json;
        let entry = enum_main_entry(53).unwrap();
        let table = physical_tables(&TableView::new(&entry).unwrap())
            .unwrap()
            .remove(0);
        let id = table
            .columns
            .iter()
            .find(|col| col.sql_type == SqlType::Reference)
            .unwrap()
            .name
            .to_ascii_lowercase();
        let order = table
            .columns
            .iter()
            .find(|col| col.sql_type != SqlType::Reference)
            .unwrap()
            .name
            .to_ascii_lowercase();
        let expected = json!({"columns": [{"name":id,"storage":"x","not_null":true},{"name":order,"storage":"m"}], "indexes":[{"name":"index-0","columns":[{"name":order,"storage":"m"},{"name":id,"storage":"x"}]}]});
        let mut observed = expected.clone();
        observed["columns"][0]["storage"] = json!("p");
        observed["indexes"][0]["columns"][1]["storage"] = json!("p");
        normalize_populated_enum_storage(&mut observed, &expected, &table).unwrap();
        assert_eq!(observed, expected);
        let mut wrong = observed.clone();
        wrong["columns"][1]["storage"] = json!("p");
        wrong["columns"][0]["not_null"] = json!(false);
        normalize_populated_enum_storage(&mut wrong, &expected, &table).unwrap();
        assert_ne!(wrong, expected);
    }

    #[test]
    fn pending_index_witness_normalizes_only_exact_owned_names() {
        use serde_json::json;
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (raw, options, clock) = interrupted(profile);
            let prepared = prepare(&raw, &options, &clock).unwrap();
            let original = prepared
                .models
                .values()
                .find(|table| !table.indexes.is_empty())
                .unwrap();
            let facts = |table: &PhysicalTable| {
                let relation = format!("{}ng", table.name.to_ascii_lowercase());
                let mut indexes=table.indexes.iter().map(|index|{
                    let name=format!("{}ng",index.name.to_ascii_lowercase());
                    let unique=if index.unique{"UNIQUE "}else{""};
                    json!({"name":name,"definition":format!("CREATE {unique}INDEX {name} ON public.{relation} USING btree (_typed_key)"),"unique":index.unique})
                }).collect::<Vec<_>>();
                let mut constraints = Vec::new();
                if table.inline_pk.is_some() {
                    let primary = format!("{relation}_pkey");
                    indexes.push(json!({"name":primary,"definition":format!("CREATE UNIQUE INDEX {primary} ON public.{relation} USING btree (_typed_key)"),"unique":true}));
                    constraints.push(
                        json!({"name":primary,"kind":"p","definition":"PRIMARY KEY (_typed_key)"}),
                    );
                }
                json!({"indexes":indexes,"constraints":constraints,"options":null})
            };
            let mut probe = original.clone();
            probe.name = "_witness".into();
            for (i, index) in probe.indexes.iter_mut().enumerate() {
                index.name = format!("_witness_i{i}");
            }
            let actual = facts(original);
            let expected = facts(&probe);
            let normalized = normalized_definition(&actual.to_string(), original).unwrap();
            assert_eq!(
                normalized,
                normalized_definition(&expected.to_string(), &probe).unwrap()
            );
            let mut wrong = actual.clone();
            wrong["indexes"][0]["definition"] =
                json!("CREATE INDEX unrelated ON unrelated USING btree (_typed_key)");
            assert!(normalized_definition(&wrong.to_string(), original).is_err());
            let mut wrong = actual.clone();
            wrong["indexes"][0]["definition"] = json!(
                wrong["indexes"][0]["definition"]
                    .as_str()
                    .unwrap()
                    .replace("_typed_key", "_other_key")
            );
            assert_ne!(
                normalized,
                normalized_definition(&wrong.to_string(), original).unwrap()
            );
        }
    }
}

#[cfg(test)]
mod protocol;
