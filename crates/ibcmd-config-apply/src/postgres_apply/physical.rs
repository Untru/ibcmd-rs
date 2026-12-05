use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

#[cfg(test)]
mod index_proof_tests;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::Renderer,
    schema::{PhysicalTable, SqlType},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::snapshot::postgres::RelationName;
use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp};
use crate::sql::{
    SqlParam,
    postgres::{PgConnection, query_on},
};

pub(super) const CORE: [&str; 6] = [
    "config",
    "configsave",
    "params",
    "files",
    "dbschema",
    "schemastorage",
];

pub(super) fn qualified(name: &str) -> Result<String> {
    ensure!(
        !name.is_empty() && !name.contains('\0'),
        "invalid PostgreSQL relation name"
    );
    Ok(format!("public.\"{}\"", name.replace('"', "\"\"")))
}

pub(super) fn identifier_bound(connection: &mut PgConnection) -> Result<usize> {
    let mut bounds = Vec::new();
    query_on(
        connection,
        "SELECT current_setting('max_identifier_length')",
        &[],
        &mut |mut row| {
            bounds.push(row.take_text(0)?.parse()?);
            Ok(())
        },
    )?;
    ensure!(bounds.len() == 1, "missing PostgreSQL identifier bound");
    Ok(bounds[0])
}

pub(super) fn relations(connection: &mut PgConnection) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    query_on(
        connection,
        "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p','f','v','m') ORDER BY c.relname",
        &[],
        &mut |mut row| {
            names.insert(row.take_text(0)?);
            Ok(())
        },
    )?;
    Ok(names)
}

/// Check every actual relation, not just the tables rebuilt by the plan.
/// The publication holds the catalog and table locks while this runs.
pub(super) fn require_vacant_field_columns(
    connection: &mut PgConnection,
    plan: &crate::restructure::plan::Plan,
) -> Result<()> {
    if plan.vacant_field_numbers.is_empty() {
        return Ok(());
    }
    query_on(
        connection,
        "SELECT c.relname::text,a.attname::text FROM pg_attribute a JOIN pg_class c ON c.oid=a.attrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p','f') AND a.attnum>0 AND NOT a.attisdropped",
        &[],
        &mut |mut row| {
            let table = row.take_text(0)?;
            let column = row.take_text(1)?;
            plan.require_vacant_field_columns([(table.as_str(), column.as_str())])
        },
    )?;
    Ok(())
}

pub(super) fn relation_identities(connection: &mut PgConnection) -> Result<Vec<serde_json::Value>> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT json_build_object('schema',n.nspname,'namespace',n.oid::bigint,'name',c.relname,'oid',c.oid::bigint,'kind',c.relkind,'rowtype',c.reltype::bigint,'arraytype',coalesce(r.typarray,0)::bigint,'filenode',c.relfilenode::bigint,'toast',c.reltoastrelid::bigint)::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace LEFT JOIN pg_type r ON r.oid=c.reltype WHERE n.nspname='public' AND c.relkind IN('r','p','f','v','m') ORDER BY c.relname",
        &[],
        &mut |mut row| {
            values.push(serde_json::from_str(&row.take_text(0)?)?);
            Ok(())
        },
    )?;
    Ok(values)
}

/// Database-resident lease binding excludes data, so ordinary writes remain
/// admissible, but includes exact identities and every persistent definition.
pub(super) fn generation_identity(connection: &mut PgConnection) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&relation_identities(connection)?)?);
    for name in relations(connection)? {
        let bytes = serde_json::to_vec(&(&name, definition(connection, &name)?))?;
        hash.update(u64::try_from(bytes.len())?.to_le_bytes());
        hash.update(bytes);
    }
    Ok(hash.finalize().into())
}

pub(super) fn plain_relations(connection: &mut PgConnection) -> Result<Vec<String>> {
    let mut names = Vec::new();
    query_on(
        connection,
        "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r' ORDER BY c.relname",
        &[],
        &mut |mut r| {
            names.push(r.take_text(0)?);
            Ok(())
        },
    )?;
    Ok(names)
}

pub(super) fn verify_metadata(
    connection: &mut PgConnection,
    expected: &[TableState],
) -> Result<()> {
    for before in expected {
        ensure!(
            before.definition == definition(connection, &before.name)?,
            "PostgreSQL persistent public definition changed: {}",
            before.name
        );
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Column {
    name: String,
    ty: String,
    not_null: bool,
    default: Option<String>,
    storage: String,
    identity: String,
    generated: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Index {
    name: String,
    unique: bool,
    primary: bool,
    clustered: bool,
    valid: bool,
    predicate: bool,
    expression: bool,
    columns: Vec<String>,
    definition: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Definition {
    columns: Vec<Column>,
    indexes: Vec<Index>,
    triggers: i64,
    rules: i64,
    foreign_keys: i64,
    row_security: bool,
    extra: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    index_types: Option<Vec<super::index_types::IndexIdentity>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    catalog_facts: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct CoreDefinition {
    name: String,
    definition: Definition,
}

pub(super) fn core_definitions(connection: &mut PgConnection) -> Result<Vec<CoreDefinition>> {
    CORE.iter()
        .map(|name| {
            Ok(CoreDefinition {
                name: (*name).into(),
                definition: definition(connection, name)?,
            })
        })
        .collect()
}

fn definition(connection: &mut PgConnection, name: &str) -> Result<Definition> {
    definition_at(connection, &RelationName::public(name)?)
}

pub(super) fn definition_at(
    connection: &mut PgConnection,
    name: &RelationName,
) -> Result<Definition> {
    let relation = name.quoted()?;
    let mut values = Vec::new();
    query_on(connection, "SELECT json_build_object(
      'columns', (SELECT coalesce(json_agg(json_build_object('name',a.attname,'ty',format_type(a.atttypid,a.atttypmod),'not_null',a.attnotnull,'default',pg_get_expr(d.adbin,d.adrelid),'storage',a.attstorage,'identity',a.attidentity,'generated',a.attgenerated) ORDER BY a.attnum),'[]'::json) FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),
      'indexes', (SELECT coalesce(json_agg(json_build_object('name',ic.relname,'unique',i.indisunique,'primary',i.indisprimary,'clustered',i.indisclustered,'valid',i.indisvalid AND i.indisready,'predicate',i.indpred IS NOT NULL,'expression',i.indexprs IS NOT NULL,'definition',pg_get_indexdef(i.indexrelid),'columns',(SELECT json_agg(a.attname ORDER BY key.ordinality) FROM unnest(i.indkey) WITH ORDINALITY key(attnum,ordinality) LEFT JOIN pg_attribute a ON a.attrelid=c.oid AND a.attnum=key.attnum)) ORDER BY ic.relname),'[]'::json) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=c.oid),
      'triggers',(SELECT count(*) FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal),
      'rules',(SELECT count(*) FROM pg_rewrite r WHERE r.ev_class=c.oid),
      'foreign_keys',(SELECT count(*) FROM pg_constraint k WHERE k.contype='f' AND (k.conrelid=c.oid OR k.confrelid=c.oid)),
      'row_security',c.relrowsecurity OR c.relforcerowsecurity,
      'extra',json_build_object('rowtypes',(SELECT json_agg(json_build_object('row',t.oid=c.reltype,'name',t.typname,'namespace',t.typnamespace,'schema',n.nspname) ORDER BY (t.oid=c.reltype)) FROM pg_type r JOIN pg_type t ON t.oid=r.oid OR t.oid=r.typarray JOIN pg_namespace n ON n.oid=t.typnamespace WHERE r.oid=c.reltype),'owner',c.relowner,'persistence',c.relpersistence,'options',c.reloptions,'acl',c.relacl,'accessmethod',c.relam,
        'attributes',(SELECT json_agg(json_build_object('name',a.attname,'type',a.atttypid,'collation',a.attcollation,'compression',a.attcompression,'statistics',a.attstattarget,'options',a.attoptions,'fdwoptions',a.attfdwoptions,'missing',a.attmissingval) ORDER BY a.attnum) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),
        'constraints',(SELECT json_agg(json_build_object('name',k.conname,'definition',pg_get_constraintdef(k.oid)) ORDER BY k.conname) FROM pg_constraint k WHERE k.conrelid=c.oid)))::text FROM pg_class c WHERE c.oid=to_regclass($1)", &[SqlParam::Text(&relation)], &mut |mut row| { values.push(serde_json::from_str(&row.take_text(0)?)?); Ok(()) })?;
    ensure!(
        values.len() == 1,
        "missing PostgreSQL table definition {relation}"
    );
    let mut value: Definition = values.remove(0);
    value.index_types = Some(super::index_types::read(connection, &relation)?);
    value.catalog_facts = Some(super::shape::raw_catalog(connection, &relation)?);
    Ok(value)
}

impl Definition {
    fn unchanged(&self, actual: &Self, untouched: bool) -> Result<bool> {
        let actual_types = actual
            .index_types
            .as_ref()
            .context("current PostgreSQL index type proof missing")?;
        let mut compatible = actual.clone();
        if self.index_types.is_none() {
            ensure!(
                untouched || actual_types.iter().all(|i| i.reltype == 0),
                "destructive PostgreSQL recovery lacks index-owned type proof"
            );
            // Only an explicitly nondestructive comparison or an actual
            // checked absence of type-bearing indexes permits legacy facts.
            compatible.index_types = None;
        }
        if self.catalog_facts.is_none() {
            ensure!(
                untouched,
                "destructive PostgreSQL recovery lacks complete physical catalog proof"
            );
            compatible.catalog_facts = None;
        } else {
            ensure!(
                actual.catalog_facts.is_some(),
                "current PostgreSQL complete catalog proof missing"
            );
        }
        Ok(*self == compatible)
    }
    fn recreated(&self, actual: &Self) -> Result<bool> {
        let old = self
            .index_types
            .as_ref()
            .context("recreated PostgreSQL source index proof missing")?;
        let new = actual
            .index_types
            .as_ref()
            .context("recreated PostgreSQL current index proof missing")?;
        let project=|values:&[super::index_types::IndexIdentity]|->Result<BTreeMap<String,serde_json::Value>> {
            let mut result=BTreeMap::new();
            for value in values { ensure!(result.insert(value.name.clone(),value.semantic(&value.name)?).is_none(),"duplicate recreated PostgreSQL index identity"); }
            Ok(result)
        };
        if project(old)? != project(new)? {
            return Ok(false);
        }
        let mut expected = self.clone();
        expected.index_types = actual.index_types.clone();
        Ok(expected == *actual)
    }
}

/// Core tables are never dropped by configuration recovery. Legacy absence
/// cannot erase a present proof and does not authorize destructive comparison.
pub(super) fn verify_core_unchanged(
    connection: &mut PgConnection,
    expected: &[CoreDefinition],
) -> Result<()> {
    let current = core_definitions(connection)?;
    ensure!(
        expected.len() == current.len(),
        "PostgreSQL core definition inventory changed"
    );
    for (before, after) in expected.iter().zip(&current) {
        ensure!(
            before.name == after.name && before.definition.unchanged(&after.definition, true)?,
            "PostgreSQL core physical definitions changed"
        );
    }
    Ok(())
}

pub(super) fn require_core_layout(connection: &mut PgConnection) -> Result<()> {
    let expected_names = [
        "filename",
        "creation",
        "modified",
        "attributes",
        "datasize",
        "binarydata",
        "partno",
    ];
    let expected_types = [
        "mvarchar(128)",
        "timestamp without time zone",
        "timestamp without time zone",
        "integer",
        "bigint",
        "bytea",
        "integer",
    ];
    for table in &CORE[..4] {
        let definition = definition(connection, table)?;
        ensure!(
            definition.columns.len() == expected_names.len()
                && definition.triggers == 0
                && definition.rules == 0
                && definition.foreign_keys == 0
                && !definition.row_security,
            "unmodeled PostgreSQL configuration table behavior {table}"
        );
        for ((column, name), ty) in definition
            .columns
            .iter()
            .zip(expected_names)
            .zip(expected_types)
        {
            ensure!(
                column.name == name
                    && column.ty == ty
                    && column.not_null
                    && column.identity.is_empty()
                    && column.generated.is_empty(),
                "unmodeled PostgreSQL configuration column in {table}"
            );
        }
        ensure!(
            definition.indexes.len() == 1
                && definition.indexes[0].primary
                && definition.indexes[0].unique
                && definition.indexes[0].valid
                && !definition.indexes[0].predicate
                && !definition.indexes[0].expression
                && definition.indexes[0].columns == ["filename", "partno"],
            "unmodeled PostgreSQL configuration indexes in {table}"
        );
    }
    for table in &CORE[4..] {
        let definition = definition(connection, table)?;
        ensure!(
            definition.triggers == 0
                && definition.rules == 0
                && definition.foreign_keys == 0
                && !definition.row_security,
            "unmodeled PostgreSQL schema table behavior {table}"
        );
        let (names, types) = if *table == CORE[4] {
            (vec!["serializeddata"], vec!["bytea"])
        } else {
            (
                vec![
                    "schemaid",
                    "status",
                    "currentschema",
                    "newgencreated",
                    "newgendropped",
                ],
                vec!["integer", "integer", "bytea", "bytea", "bytea"],
            )
        };
        ensure!(
            definition.columns.len() == names.len(),
            "unmodeled PostgreSQL schema columns in {table}"
        );
        for ((column, name), ty) in definition.columns.iter().zip(names).zip(types) {
            ensure!(
                column.name == name
                    && column.ty == ty
                    && column.identity.is_empty()
                    && column.generated.is_empty(),
                "unmodeled PostgreSQL schema column in {table}"
            );
        }
    }
    Ok(())
}

pub(super) fn require_initial_extensions(connection: &mut PgConnection) -> Result<()> {
    for table in [
        "configcas",
        "configcassave",
        "_extensionsinfo",
        "_extensionsinfongs",
    ] {
        ensure!(
            row_count(connection, table)? == 0,
            "first PostgreSQL main publication found existing extension state in {table}"
        );
    }
    Ok(())
}

/// Additional native CAS sweep preimages; the normal initial-extension
/// admission above already checks both CAS stores and both registries.
pub(super) fn require_empty_gc_restructure(connection: &mut PgConnection) -> Result<()> {
    for table in ["_extensionsrestruct", "_extensionsrestructngs"] {
        ensure!(
            row_count(connection, table)? == 0,
            "first PostgreSQL CAS collection found existing extension restructure state in {table}"
        );
    }
    Ok(())
}

pub(super) fn row_count(connection: &mut PgConnection, table: &str) -> Result<u64> {
    let mut count = None;
    query_on(
        connection,
        &format!("SELECT count(*) FROM {}", qualified(table)?),
        &[],
        &mut |row| {
            count = Some(u64::try_from(row.i64(0)?)?);
            Ok(())
        },
    )?;
    count.context("missing PostgreSQL row count")
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct TableState {
    pub name: String,
    definition: Definition,
    rows: u64,
    digest: [u8; 32],
}

impl TableState {
    pub(super) fn role_security_count(&self, columns: &[&str]) -> Result<u64> {
        ensure!(
            self.definition
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .eq(columns.iter().copied()),
            "PostgreSQL Role security relation {} has an unrecognized column inventory",
            self.name
        );
        Ok(self.rows)
    }
}

/// Existing core seed targets must be empty, retained physical relations.
/// This checks the saved preimage and retains its complete definition for
/// the postimage check under the same lock set.
pub(super) fn seed_preimages(
    states: &[TableState],
    groups: &[InitialTableRows],
) -> Result<Vec<TableState>> {
    groups
        .iter()
        .map(|group| {
            let before = states
                .iter()
                .find(|state| state.name.eq_ignore_ascii_case(group.table()))
                .context("existing PostgreSQL core seed table is absent")?;
            ensure!(
                before.rows == 0,
                "existing PostgreSQL core seed preimage is not empty"
            );
            Ok(before.clone())
        })
        .collect()
}

pub(super) fn seed_names(groups: &[InitialTableRows]) -> Vec<String> {
    groups
        .iter()
        .map(|group| group.table().to_ascii_lowercase())
        .collect()
}

/// Retained generated rows must have exactly one original physical table
/// with the same complete row census, not an empty first-publication seed.
pub(super) fn enum_order_preimages(
    states: &[TableState],
    changes: &[ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition],
) -> Result<Vec<TableState>> {
    let mut names = BTreeSet::new();
    changes
        .iter()
        .map(|change| {
            let name = change.before.table().to_ascii_lowercase();
            ensure!(
                names.insert(name.clone()),
                "duplicate Enum physical transition"
            );
            let matches = states
                .iter()
                .filter(|state| state.name == name)
                .collect::<Vec<_>>();
            let [before] = matches.as_slice() else {
                anyhow::bail!("Enum physical preimage is missing or ambiguous")
            };
            ensure!(
                before.rows == u64::try_from(change.before.rows().len())?,
                "Enum original physical row census differs"
            );
            Ok((*before).clone())
        })
        .collect()
}

pub(super) fn state(connection: &mut PgConnection, name: &str) -> Result<TableState> {
    let definition = definition(connection, name)?;
    let (rows, digest) = row_digest(
        connection,
        &format!("SELECT row_to_json(t)::text FROM {} t", qualified(name)?),
        &[],
    )?;
    Ok(TableState {
        name: name.into(),
        definition,
        rows,
        digest,
    })
}

/// Shared multiset fingerprint for backend-owned row projections. SQL is
/// constructed from typed plans/names by the caller, never recovery text.
pub(super) fn row_digest(
    connection: &mut PgConnection,
    sql: &str,
    params: &[SqlParam<'_>],
) -> Result<(u64, [u8; 32])> {
    let mut hashes = BTreeMap::<[u8; 32], u64>::new();
    let mut rows = 0u64;
    query_on(connection, sql, params, &mut |mut row| {
        crate::cancel::check()?;
        let text = row.take_text(0)?;
        *hashes
            .entry(Sha256::digest(text.as_bytes()).into())
            .or_default() += 1;
        rows = rows
            .checked_add(1)
            .context("PostgreSQL row count overflow")?;
        Ok(())
    })?;
    let mut digest = Sha256::new();
    for (hash, count) in hashes {
        digest.update(hash);
        digest.update(count.to_le_bytes());
    }
    Ok((rows, digest.finalize().into()))
}

pub(super) fn preserved(
    connection: &mut PgConnection,
    tables: &BTreeSet<String>,
) -> Result<Vec<TableState>> {
    canonical_output(connection)?;
    tables
        .iter()
        .filter(|name| !CORE.contains(&name.as_str()))
        .map(|name| state(connection, name))
        .collect()
}

pub(super) fn canonical_output(connection: &mut PgConnection) -> Result<()> {
    connection.query("SET LOCAL search_path=pg_catalog,public; SET LOCAL bytea_output='hex'; SET LOCAL DateStyle='ISO,YMD'", &mut |_| Ok(()))
}

pub(super) fn verify_preserved(
    connection: &mut PgConnection,
    expected: &[TableState],
) -> Result<()> {
    for table in expected {
        ensure!(
            {
                let actual = state(connection, &table.name)?;
                table.definition.unchanged(&actual.definition, false)?
                    && table.rows == actual.rows
                    && table.digest == actual.digest
            },
            "PostgreSQL publication changed preserved table {}",
            table.name
        );
    }
    Ok(())
}

/// These relations are retained in place, never DROP/recreated by the caller.
pub(super) fn verify_untouched(
    connection: &mut PgConnection,
    expected: &[TableState],
) -> Result<()> {
    for table in expected {
        let actual = state(connection, &table.name)?;
        ensure!(
            table.definition.unchanged(&actual.definition, true)?
                && table.rows == actual.rows
                && table.digest == actual.digest,
            "PostgreSQL publication changed untouched table {}",
            table.name
        );
    }
    Ok(())
}

/// Only a typed recreation path may regenerate proven own index OIDs. The
/// ordinary structural path remains empty; a dropped job has its exact
/// separately reconstructed old instance census.
pub(super) fn verify_restored(
    connection: &mut PgConnection,
    expected: &[TableState],
    recreated: &[String],
    job_recreation: &JobRecreationProof,
) -> Result<()> {
    ensure!(
        job_recreation
            .rows
            .keys()
            .all(|name| recreated.contains(name)),
        "restored ScheduledJob relation missing from recreation scope"
    );
    for table in expected {
        let actual = state(connection, &table.name)?;
        let matches = if recreated.contains(&table.name) {
            let rows = job_recreation.rows.get(&table.name).copied().unwrap_or(0);
            ensure!(
                table.rows == rows && actual.rows == rows,
                "recreated recovery row census differs from the typed restoration"
            );
            table.definition.recreated(&actual.definition)?
        } else {
            table.definition.unchanged(&actual.definition, true)?
        };
        ensure!(
            matches && table.rows == actual.rows && table.digest == actual.digest,
            "PostgreSQL recovery changed restored table {}",
            table.name
        );
    }
    Ok(())
}

fn recreation_table<'a>(expected: &'a [TableState], name: &str) -> Result<&'a TableState> {
    let matches = expected
        .iter()
        .filter(|table| table.name == name)
        .collect::<Vec<_>>();
    ensure!(
        matches.len() == 1,
        "recovery original table proof missing or duplicated"
    );
    Ok(matches[0])
}

fn require_recreation_rows(table: &TableState, rows: u64) -> Result<()> {
    ensure!(
        table.rows == rows
            && table.definition.index_types.is_some()
            && table.definition.catalog_facts.is_some(),
        "PostgreSQL restoration lacks exact rows or complete original catalog proof"
    );
    Ok(())
}

pub(super) fn require_recreation_proofs(expected: &[TableState], names: &[String]) -> Result<()> {
    for name in names {
        require_recreation_rows(recreation_table(expected, name)?, 0)?;
    }
    Ok(())
}

/// Populated recreation is permitted exclusively for a verified whole-job
/// removal. The count comes from the typed old instance values, never a
/// requested relation name or an untyped artifact row count.
pub(super) struct JobRecreationProof {
    rows: BTreeMap<String, u64>,
}

pub(super) fn require_job_recreation_proofs(
    expected: &[TableState],
    transitions: &[crate::portable::scheduled_jobs::Transition],
) -> Result<JobRecreationProof> {
    let mut rows = BTreeMap::new();
    for transition in transitions
        .iter()
        .filter(|transition| transition.table.dropped())
    {
        let name = transition.table.definition.name.to_ascii_lowercase();
        ensure!(
            transition.after.is_empty()
                && transition.seed.is_none()
                && transition.removed.is_none(),
            "whole ScheduledJob definition drop has a mixed instance transition"
        );
        let count = u64::try_from(transition.before.len())?;
        require_recreation_rows(recreation_table(expected, &name)?, count)?;
        ensure!(
            rows.insert(name, count).is_none(),
            "duplicate ScheduledJob recreation owner"
        );
    }
    Ok(JobRecreationProof { rows })
}

pub(super) fn verify_created(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
) -> Result<()> {
    // Typed native DDL uses the renderer's canonical storage spelling. Only
    // this logical-to-physical boundary folds; discovered catalog names do not.
    let physical_name = table.name.to_ascii_lowercase();
    ensure!(
        row_count(connection, &physical_name)? == 0,
        "new PostgreSQL table is not empty: {}",
        table.name
    );
    verify_created_definition(connection, table, renderer)
}

/// Full typed structure verification shared with new relations whose initial
/// records are generated by the portable plan rather than empty.
pub(super) fn verify_created_definition(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
) -> Result<()> {
    let physical_name = table.name.to_ascii_lowercase();
    verify_structure_at(
        connection,
        table,
        renderer,
        &RelationName::public(&physical_name)?,
    )
}

pub(super) fn verify_structure_at(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    relation: &RelationName,
) -> Result<()> {
    let actual = definition_at(connection, relation)?;
    ensure!(
        actual.columns.len() == table.columns.len()
            && actual.triggers == 0
            && actual.rules == 0
            && actual.foreign_keys == 0
            && !actual.row_security,
        "new PostgreSQL table has unplanned structure"
    );
    for (actual, expected) in actual.columns.iter().zip(&table.columns) {
        let ty = renderer.column_type(expected)?.replace("public.", "");
        ensure!(
            actual.name == expected.name.to_ascii_lowercase()
                && actual.ty == ty
                && actual.not_null != expected.nullable
                && actual.identity.is_empty()
                && actual.generated.is_empty(),
            "new PostgreSQL column differs from typed plan"
        );
        if expected.identity {
            ensure!(
                actual.default.is_some(),
                "new identity sequence has no default"
            );
        } else {
            let default = if expected.sql_type == SqlType::Timestamp {
                Some("0")
            } else {
                None
            };
            ensure!(
                actual.default.as_deref() == default,
                "new PostgreSQL default differs from typed plan"
            );
        }
        if matches!(expected.sql_type, SqlType::Binary(_)) {
            ensure!(
                actual.storage == "p",
                "new fixed binary storage differs from typed plan"
            );
        }
    }
    ensure!(
        actual.indexes.len() == table.indexes.len() + usize::from(table.inline_pk.is_some()),
        "new PostgreSQL index count differs"
    );
    for index in &actual.indexes {
        ensure!(
            index.valid && !index.predicate && !index.expression,
            "unplanned PostgreSQL index behavior"
        );
        if index.primary {
            let key = table
                .inline_pk
                .as_ref()
                .context("unplanned PostgreSQL primary key")?;
            ensure!(
                index.unique && !index.clustered && index.columns == [key.to_ascii_lowercase()],
                "new PostgreSQL primary key differs"
            );
        } else {
            let expected = table
                .indexes
                .iter()
                .find(|expected| expected.name.eq_ignore_ascii_case(&index.name))
                .context("unplanned PostgreSQL index")?;
            ensure!(
                index.unique == expected.unique
                    && index.clustered == expected.clustered
                    && index.columns
                        == expected
                            .columns
                            .iter()
                            .map(|s| s.to_ascii_lowercase())
                            .collect::<Vec<_>>(),
                "new PostgreSQL index differs from typed plan"
            );
        }
    }
    Ok(())
}

pub(super) fn insert_initial_records(
    connection: &mut PgConnection,
    group: &InitialTableRows,
    renderer: &Renderer,
    suffix: &str,
) -> Result<()> {
    group.validate(group.definition())?;
    let relation = format!(
        "public.{}",
        renderer.identifier(&format!("{}{suffix}", group.table()))?
    );
    let columns = group
        .columns()
        .iter()
        .map(|column| renderer.identifier(&column.name))
        .collect::<Result<Vec<_>>>()?;
    let markers = group
        .columns()
        .iter()
        .enumerate()
        .map(|(index, column)| -> Result<String> {
            let cast = match column.sql_type {
                SqlType::Reference
                | SqlType::Binary(1 | 4 | 16)
                | SqlType::VarBinaryMax
                | SqlType::Numeric(_, _)
                | SqlType::Boolean
                | SqlType::NVarChar(_)
                | SqlType::NVarCharMax
                | SqlType::NChar(_)
                | SqlType::DateTime2
                | SqlType::Timestamp => renderer.column_type(column)?,
                _ => anyhow::bail!(
                    "unmeasured PostgreSQL initial record column {}",
                    column.name
                ),
            };
            Ok(format!("${}::{cast}", index + 1))
        })
        .collect::<Result<Vec<_>>>()?;
    let statement = format!(
        "INSERT INTO {relation} ({}) VALUES ({})",
        columns.join(","),
        markers.join(",")
    );
    for row in group.rows() {
        crate::cancel::check()?;
        let mut text_values = Vec::new();
        text_values.try_reserve_exact(row.len())?;
        for value in row {
            text_values.push(match value {
                InitialValue::UnsignedDecimal(number) => Some(number.to_string()),
                InitialValue::Reference(_)
                | InitialValue::Binary16(_)
                | InitialValue::GeneratedBinary16(_)
                | InitialValue::UndefinedType
                | InitialValue::ConstantRecordKey
                | InitialValue::ZeroReferenceType
                | InitialValue::Blob(_)
                | InitialValue::UndefinedValueStorage => None,
                InitialValue::ZeroDecimal => Some("0".to_owned()),
                InitialValue::Boolean(value) => Some(value.to_string()),
                InitialValue::EmptyString | InitialValue::EmptyFixedString => Some(String::new()),
                InitialValue::Text(value) => Some(value.clone()),
                InitialValue::DateTime(value) | InitialValue::LogicalDateTime(value) => {
                    Some(value.sql_text())
                }
                InitialValue::EmptyDateTime => Some("0001-01-01T00:00:00".to_owned()),
                InitialValue::InitialRowVersion => Some("0".to_owned()),
            });
        }
        let mut params = Vec::new();
        params.try_reserve_exact(row.len())?;
        for (value, text) in row.iter().zip(&text_values) {
            params.push(match value {
                InitialValue::Reference(bytes)
                | InitialValue::Binary16(bytes)
                | InitialValue::GeneratedBinary16(bytes) => SqlParam::Binary(bytes),
                InitialValue::UndefinedType => SqlParam::Binary(&[1]),
                InitialValue::ConstantRecordKey => {
                    SqlParam::Binary(ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES)
                }
                InitialValue::Blob(value) => SqlParam::Binary(value),
                InitialValue::ZeroReferenceType => SqlParam::Binary(&[0; 4]),
                InitialValue::UndefinedValueStorage => {
                    SqlParam::Binary(ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES)
                }
                _ => SqlParam::Text(text.as_deref().context("missing initial text parameter")?),
            });
        }
        query_on(connection, &statement, &params, &mut |_| Ok(()))?;
    }
    Ok(())
}

/// Compare the actual full multiset without depending on row layout/ctid or
/// hash equality. Ordered reference/numeric values have the same sort order
/// as InitialValue; the measured current-node relation has exactly one row.
pub(super) fn verify_initial_records(
    connection: &mut PgConnection,
    group: &InitialTableRows,
    renderer: &Renderer,
) -> Result<()> {
    group.validate(group.definition())?;
    let relation = qualified(&group.table().to_ascii_lowercase())?;
    let columns = group
        .columns()
        .iter()
        .map(|column| Ok(format!("t.{}", renderer.identifier(&column.name)?)))
        .collect::<Result<Vec<_>>>()?;
    let selected = columns
        .iter()
        .zip(group.columns())
        .map(|(name, column)| match column.sql_type {
            SqlType::Reference | SqlType::Binary(1 | 4 | 16) | SqlType::VarBinaryMax => {
                Ok(name.clone())
            }
            SqlType::Numeric(_, _)
            | SqlType::Boolean
            | SqlType::NVarChar(_)
            | SqlType::NVarCharMax
            | SqlType::NChar(_)
            | SqlType::Timestamp => Ok(format!("{name}::text")),
            SqlType::DateTime2 => Ok(format!(
                "to_char({name}, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')"
            )),
            _ => anyhow::bail!(
                "unmeasured PostgreSQL initial record column {}",
                column.name
            ),
        })
        .collect::<Result<Vec<_>>>()?;
    let statement = format!(
        "SELECT {} FROM {relation} AS t ORDER BY {}",
        selected.join(","),
        columns.join(",")
    );
    let mut expected = Vec::new();
    expected.try_reserve_exact(group.rows().len())?;
    expected.extend(group.rows());
    expected.sort_unstable();
    let mut expected = expected.into_iter();
    query_on(connection, &statement, &[], &mut |mut row| {
        crate::cancel::check()?;
        let target = expected
            .next()
            .context("unexpected additional PostgreSQL initial record")?;
        ensure!(
            row.values.len() == target.len(),
            "PostgreSQL initial record width differs"
        );
        for (index, value) in target.iter().enumerate() {
            let matches = match value {
                InitialValue::Reference(bytes)
                | InitialValue::Binary16(bytes)
                | InitialValue::GeneratedBinary16(bytes) => {
                    row.take_binary(index)?.as_slice() == bytes
                }
                InitialValue::UnsignedDecimal(number) => {
                    row.take_text(index)?.parse::<u64>()? == *number
                }
                InitialValue::ZeroDecimal => {
                    let text = row.take_text(index)?;
                    let mut parts = text.split('.');
                    let whole = parts.next().context("missing numeric initial zero")?;
                    !whole.is_empty()
                        && whole.bytes().all(|byte| byte == b'0')
                        && parts.next().is_none_or(|fraction| {
                            !fraction.is_empty() && fraction.bytes().all(|byte| byte == b'0')
                        })
                        && parts.next().is_none()
                }
                InitialValue::Boolean(value) => row.take_text(index)? == value.to_string(),
                InitialValue::EmptyString => row.take_text(index)?.is_empty(),
                InitialValue::Text(value) => row.take_text(index)? == *value,
                InitialValue::Blob(value) => row.take_binary(index)? == *value,
                InitialValue::EmptyFixedString => {
                    let text = row.take_text(index)?;
                    let SqlType::NChar(width) = group.columns()[index].sql_type else {
                        anyhow::bail!("fixed string seed shape changed");
                    };
                    (text.is_empty() || text.len() == width as usize)
                        && text.bytes().all(|byte| byte == b' ')
                }
                InitialValue::ZeroReferenceType => row.take_binary(index)?.as_slice() == [0; 4],
                InitialValue::UndefinedValueStorage => {
                    row.take_binary(index)?.as_slice()
                        == ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES
                }
                InitialValue::DateTime(value) | InitialValue::LogicalDateTime(value) => {
                    ibcmd_restructure::initial::InitialDateTime::from_sql_clock(
                        &row.take_text(index)?,
                    )? == *value
                }
                InitialValue::EmptyDateTime => {
                    ibcmd_restructure::initial::InitialDateTime::from_sql_clock(
                        &row.take_text(index)?,
                    )? == ibcmd_restructure::initial::InitialDateTime::new([1, 1, 1, 0, 0, 0])?
                }
                InitialValue::UndefinedType => row.take_binary(index)?.as_slice() == [1],
                InitialValue::ConstantRecordKey => {
                    row.take_binary(index)?.as_slice()
                        == ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES
                }
                InitialValue::InitialRowVersion => row.take_text(index)?.parse::<u32>()? == 0,
            };
            ensure!(
                matches,
                "PostgreSQL initial record changed in {}",
                group.table()
            );
        }
        Ok(())
    })?;
    ensure!(
        expected.next().is_none(),
        "missing PostgreSQL initial record in {}",
        group.table()
    );
    Ok(())
}

fn timestamp(value: &StoredTimestamp) -> Result<&str> {
    let StoredTimestamp::PostgreSql(text) = value else {
        anyhow::bail!("PostgreSQL write needs PostgreSQL timestamp preimages")
    };
    ensure!(!text.contains('\0'), "timestamp contains NUL");
    Ok(text)
}

fn csv(text: &str, bytes: &mut Vec<u8>) {
    bytes.push(b'"');
    for ch in text.bytes() {
        bytes.push(ch);
        if ch == b'"' {
            bytes.push(ch);
        }
    }
    bytes.push(b'"');
}

fn row_csv(row: &StoredRow) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    csv(&row.name, &mut bytes);
    bytes.push(b',');
    csv(timestamp(&row.creation)?, &mut bytes);
    bytes.push(b',');
    csv(timestamp(&row.modified)?, &mut bytes);
    bytes.push(b',');
    write!(
        bytes,
        "{},{},\\x",
        i32::from_le_bytes(row.attributes.to_le_bytes()),
        i64::try_from(row.data_size)?
    )?;
    for byte in &row.bytes {
        write!(bytes, "{byte:02x}")?;
    }
    writeln!(bytes, ",{}", i32::try_from(row.part)?)?;
    Ok(bytes)
}

pub(super) fn write(connection: &mut PgConnection, snapshot: &ConfigurationSnapshot) -> Result<()> {
    for (table, rows) in [
        ("config", &snapshot.active),
        ("configsave", &snapshot.staged),
        ("params", &snapshot.params),
        ("files", &snapshot.files),
    ] {
        crate::cancel::check()?;
        // Validate headers before starting COPY, so iterator production is infallible.
        for row in rows {
            timestamp(&row.creation)?;
            timestamp(&row.modified)?;
            i64::try_from(row.data_size)?;
            i32::try_from(row.part)?;
        }
        connection.query(&format!("DELETE FROM {}", qualified(table)?), &mut |_| {
            Ok(())
        })?;
        let command = format!(
            "COPY {} (filename,creation,modified,attributes,datasize,binarydata,partno) FROM STDIN WITH (FORMAT csv)",
            qualified(table)?
        );
        connection.copy_in(
            &command,
            rows.iter()
                .map(|row| row_csv(row).expect("prevalidated physical row can be encoded")),
        )?;
    }
    query_on(
        connection,
        "UPDATE public.dbschema SET serializeddata=$1",
        &[SqlParam::Binary(&snapshot.published_schema)],
        &mut |_| Ok(()),
    )?;
    connection.query("DELETE FROM public.schemastorage", &mut |_| Ok(()))?;
    for state in &snapshot.schema_storage {
        query_on(
            connection,
            "INSERT INTO public.schemastorage(schemaid,status,currentschema,newgencreated,newgendropped) VALUES($1,$2,$3,$4,$5)",
            &[
                SqlParam::I32(i32::try_from(state.id)?),
                SqlParam::I32(i32::try_from(state.status)?),
                SqlParam::Binary(&state.current_schema),
                SqlParam::Binary(&state.new_generation_created),
                SqlParam::Binary(&state.new_generation_dropped),
            ],
            &mut |_| Ok(()),
        )?;
    }
    Ok(())
}
