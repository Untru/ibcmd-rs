use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::Renderer,
    schema::{PhysicalTable, SqlType},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp, postgres::RelationName};
use crate::sql::{
    SqlParam, SqlRow,
    postgres::{PgConnection, TransactionStatus, query_on_with_tag},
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

/// Every read is complete and delivered on its original transaction.
pub(super) fn query_on(
    connection: &mut PgConnection,
    sql: &str,
    parameters: &[SqlParam<'_>],
    each: &mut dyn FnMut(SqlRow) -> Result<()>,
) -> Result<()> {
    let state = connection
        .transaction_status()
        .context("undrained PostgreSQL query")?;
    ensure!(
        state != TransactionStatus::FailedTransaction,
        "failed PostgreSQL transaction"
    );
    let marker = connection.transaction_marker();
    let mut rows = 0u64;
    let (_, tag) = query_on_with_tag(connection, sql, parameters, &mut |row| {
        rows = rows
            .checked_add(1)
            .context("PostgreSQL row count overflow")?;
        each(row)
    })?;
    ensure!(
        tag.as_deref() == Some(format!("SELECT {rows}").as_str())
            && connection.transaction_status() == Some(state)
            && connection.transaction_marker() == marker,
        "PostgreSQL publication SELECT was not confirmed"
    );
    Ok(())
}

pub(super) fn command(connection: &mut PgConnection, sql: &str, expected: &str) -> Result<()> {
    let marker = connection
        .transaction_marker()
        .context("missing PostgreSQL transaction")?;
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "inactive PostgreSQL publication"
    );
    let tags = connection.query_with_tags(sql, &mut |_| {
        anyhow::bail!("unexpected PostgreSQL command row")
    })?;
    ensure!(
        tags == [expected]
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL {expected} completion was not confirmed"
    );
    Ok(())
}

pub(super) fn write_command(
    connection: &mut PgConnection,
    sql: &str,
    parameters: &[SqlParam<'_>],
    expected: &str,
) -> Result<()> {
    let marker = connection
        .transaction_marker()
        .context("missing PostgreSQL transaction")?;
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "inactive PostgreSQL publication"
    );
    let (_, tag) = query_on_with_tag(connection, sql, parameters, &mut |_| {
        anyhow::bail!("unexpected PostgreSQL write row")
    })?;
    ensure!(
        tag.as_deref() == Some(expected)
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL {expected} completion was not confirmed"
    );
    Ok(())
}

pub(super) fn identifier_bound(connection: &mut PgConnection) -> Result<usize> {
    let mut bounds = Vec::new();
    query_on(
        connection,
        "SELECT pg_catalog.current_setting('max_identifier_length')",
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
        "SELECT c.relname::pg_catalog.text FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p','f','v','m') ORDER BY c.relname",
        &[],
        &mut |mut row| {
            ensure!(
                names.insert(row.take_text(0)?),
                "duplicate PostgreSQL relation"
            );
            Ok(())
        },
    )?;
    Ok(names)
}

/// Exact physical public heap/type identities for a resident recovery seal.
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

/// Unlike a row fingerprint, the resident lease identity permits later
/// ordinary DML but binds every persistent definition and owned identity.
pub(super) fn generation_identity(connection: &mut PgConnection) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&relation_identities(connection)?)?);
    for name in relations(connection)? {
        let qualified = qualified(&name)?;
        let bytes = serde_json::to_vec(&(
            &name,
            definition(connection, &name)?,
            super::shape::raw_catalog(connection, &qualified)?,
            super::index_types::read(connection, &qualified)?,
        ))?;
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
        &mut |mut row| {
            names.push(row.take_text(0)?);
            Ok(())
        },
    )?;
    Ok(names)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Column {
    name: String,
    ty: String,
    not_null: bool,
    default: Option<String>,
    storage: String,
    plain_storage: bool,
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
    permanent: bool,
    constraints: Vec<Constraint>,
    extra: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Constraint {
    name: String,
    definition: String,
    primary: bool,
    not_null: bool,
    validated: bool,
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
      'columns', (SELECT coalesce(json_agg(json_build_object('name',a.attname,'ty',format_type(a.atttypid,a.atttypmod),'not_null',a.attnotnull,'default',pg_get_expr(d.adbin,d.adrelid),'storage',a.attstorage,'plain_storage',a.attstorage='p','identity',a.attidentity,'generated',a.attgenerated) ORDER BY a.attnum),'[]'::json) FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),
      'indexes', (SELECT coalesce(json_agg(json_build_object('name',ic.relname,'unique',i.indisunique,'primary',i.indisprimary,'clustered',i.indisclustered,'valid',i.indisvalid AND i.indisready,'predicate',i.indpred IS NOT NULL,'expression',i.indexprs IS NOT NULL,'definition',pg_get_indexdef(i.indexrelid),'columns',(SELECT json_agg(a.attname ORDER BY key.ordinality) FROM unnest(i.indkey) WITH ORDINALITY key(attnum,ordinality) LEFT JOIN pg_attribute a ON a.attrelid=c.oid AND a.attnum=key.attnum)) ORDER BY ic.relname),'[]'::json) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=c.oid),
      'triggers',(SELECT count(*) FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal),
      'rules',(SELECT count(*) FROM pg_rewrite r WHERE r.ev_class=c.oid),
      'foreign_keys',(SELECT count(*) FROM pg_constraint k WHERE k.contype='f' AND (k.conrelid=c.oid OR k.confrelid=c.oid)),
      'row_security',c.relrowsecurity OR c.relforcerowsecurity,
      'permanent',c.relpersistence='p',
      'constraints',(SELECT coalesce(json_agg(json_build_object('name',k.conname,'definition',pg_get_constraintdef(k.oid),'primary',k.contype='p','not_null',k.contype='n','validated',k.convalidated) ORDER BY k.conname),'[]'::json) FROM pg_constraint k WHERE k.conrelid=c.oid),
      'extra',json_build_object('owner',c.relowner,'persistence',c.relpersistence,'options',c.reloptions,'acl',c.relacl,'accessmethod',c.relam,
        'attributes',(SELECT json_agg(json_build_object('name',a.attname,'type',a.atttypid,'collation',a.attcollation,'compression',a.attcompression,'statistics',a.attstattarget,'options',a.attoptions,'fdwoptions',a.attfdwoptions,'missing',a.attmissingval) ORDER BY a.attnum) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped)))::text FROM pg_class c WHERE c.oid=to_regclass($1)", &[SqlParam::Text(&relation)], &mut |mut row| { values.push(serde_json::from_str(&row.take_text(0)?)?); Ok(()) })?;
    ensure!(
        values.len() == 1,
        "missing PostgreSQL table definition {relation}"
    );
    Ok(values.remove(0))
}

pub(super) fn require_column_inventory(
    connection: &mut PgConnection,
    model: &PhysicalTable,
) -> Result<()> {
    let actual = definition(connection, &model.name.to_ascii_lowercase())?;
    ensure!(
        actual
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .eq(model
                .columns
                .iter()
                .map(|column| column.name.to_ascii_lowercase())
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str)),
        "unclassified PostgreSQL application column inventory in {}",
        model.name
    );
    Ok(())
}

pub(super) fn require_core_layout(connection: &mut PgConnection) -> Result<Vec<Definition>> {
    let mut definitions = Vec::new();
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
                    && column.default.is_none()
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
        require_constraints(&definition, 1)?;
        definitions.push(definition);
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
        let schema_storage = *table != CORE[4];
        let (names, types) = if !schema_storage {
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
                    && column.not_null
                    && column.default.is_none()
                    && column.identity.is_empty()
                    && column.generated.is_empty(),
                "unmodeled PostgreSQL schema column in {table}"
            );
        }
        let expected_keys = usize::from(schema_storage);
        ensure!(
            definition.indexes.len() == expected_keys
                && definition.indexes.iter().all(|index| index.primary
                    && index.unique
                    && index.valid
                    && !index.predicate
                    && !index.expression
                    && index.columns == ["schemaid"]),
            "unmodeled PostgreSQL schema indexes in {table}"
        );
        require_constraints(&definition, expected_keys)?;
        definitions.push(definition);
    }
    Ok(definitions)
}

fn require_constraints(definition: &Definition, primary_keys: usize) -> Result<()> {
    // PostgreSQL 18 represents NOT NULL declarations as catalog constraints
    // as well as column flags. Older servers expose only the primary key.
    let constraints = &definition.constraints;
    let count = constraints.len();
    let keys = constraints
        .iter()
        .filter(|constraint| constraint.primary)
        .count();
    ensure!(
        constraints
            .iter()
            .all(|constraint| constraint.validated && (constraint.primary || constraint.not_null)),
        "unmodeled PostgreSQL service constraint"
    );
    ensure!(
        keys == primary_keys
            && (count == keys
                || count
                    == keys
                        + definition
                            .columns
                            .iter()
                            .filter(|column| column.not_null)
                            .count()),
        "unmodeled PostgreSQL constraint inventory"
    );
    ensure!(
        definition.permanent,
        "PostgreSQL service table is not permanent"
    );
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

pub(super) fn row_count(connection: &mut PgConnection, table: &str) -> Result<u64> {
    let mut count = None;
    query_on(
        connection,
        &format!("SELECT count(*) FROM {}", qualified(table)?),
        &[],
        &mut |row| {
            ensure!(
                count.replace(u64::try_from(row.i64(0)?)?).is_none(),
                "duplicate PostgreSQL count"
            );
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
    pub(super) fn require_same_layout(&self, other: &Self) -> Result<()> {
        ensure!(
            self.name == other.name
                && self.definition == other.definition
                && self.rows == other.rows,
            "PostgreSQL Enum permutation changed physical layout or membership"
        );
        Ok(())
    }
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

/// Complete, multiplicity-preserving fingerprint of a backend-owned row
/// projection. Every row uses the original certified SELECT receipt.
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
    tables
        .iter()
        .filter(|name| !CORE.contains(&name.as_str()))
        .map(|name| state(connection, name))
        .collect()
}

pub(super) fn canonical_output(connection: &mut PgConnection) -> Result<()> {
    for statement in [
        "SET LOCAL search_path=pg_catalog,public,pg_temp",
        "SET LOCAL bytea_output='hex'",
        "SET LOCAL DateStyle='ISO,YMD'",
    ] {
        command(connection, statement, "SET")?;
    }
    Ok(())
}

pub(super) fn verify_preserved(
    connection: &mut PgConnection,
    expected: &[TableState],
) -> Result<()> {
    for table in expected {
        ensure!(
            state(connection, &table.name)? == *table,
            "PostgreSQL publication changed preserved table {}",
            table.name
        );
    }
    Ok(())
}

pub(super) fn verify_seed_preimage(
    connection: &mut PgConnection,
    preserved: &[TableState],
    group: &InitialTableRows,
    renderer: &Renderer,
) -> Result<()> {
    let before = preserved
        .iter()
        .find(|table| table.name.eq_ignore_ascii_case(group.table()))
        .context("missing PostgreSQL service table preimage")?;
    ensure!(before.rows == 0, "PostgreSQL service table is not empty");
    verify_created(connection, group.definition(), renderer, None)
}

pub(super) fn verify_seeded_publication(
    connection: &mut PgConnection,
    preserved: &[TableState],
    groups: &[InitialTableRows],
    renderer: &Renderer,
) -> Result<()> {
    let mut verified = 0;
    for table in preserved {
        if let Some(group) = groups
            .iter()
            .find(|group| table.name.eq_ignore_ascii_case(group.table()))
        {
            ensure!(
                table.rows == 0 && definition(connection, &table.name)? == table.definition,
                "PostgreSQL service table was not empty or changed definition"
            );
            verify_created(connection, group.definition(), renderer, Some(group))?;
            verified += 1;
        } else {
            verify_preserved(connection, std::slice::from_ref(table))?;
        }
    }
    ensure!(
        verified == groups.len(),
        "missing PostgreSQL service table postimage"
    );
    Ok(())
}

pub(super) fn verify_created(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    group: Option<&InitialTableRows>,
) -> Result<()> {
    verify_generation(connection, table, renderer, group, "")
}

pub(super) fn verify_pending_empty(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
) -> Result<()> {
    verify_generation(connection, table, renderer, None, "ng")
}

pub(super) fn verify_pending_seed(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    group: &InitialTableRows,
) -> Result<()> {
    verify_generation(connection, table, renderer, Some(group), "ng")
}

fn verify_generation(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    group: Option<&InitialTableRows>,
    suffix: &str,
) -> Result<()> {
    let relation = format!("{}{suffix}", table.name.to_ascii_lowercase());
    if let Some(group) = group {
        group.validate(table)?;
    } else {
        ensure!(
            row_count(connection, &relation)? == 0,
            "new PostgreSQL table is not empty: {}",
            table.name
        );
    }
    verify_model_at(
        connection,
        table,
        renderer,
        &RelationName::public(&relation)?,
        suffix,
        Some(&format!("{}ng_pkey", table.name.to_ascii_lowercase())),
    )?;
    if let Some(group) = group {
        verify_initial_records_at(connection, group, renderer, &relation)?;
    }
    Ok(())
}

pub(super) fn verify_structure_at(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    relation: &RelationName,
) -> Result<()> {
    verify_model_at(connection, table, renderer, relation, "", None)
}

/// Both exact measured native builds choose the ordinary inline PK's
/// automatic NG name while the prior generation still occupies its own
/// name, alternating between the base and its first numeric suffix.
pub(super) fn rebuild_primary(
    connection: &mut PgConnection,
    table: &PhysicalTable,
) -> Result<(String, String)> {
    ensure!(
        table.inline_pk.is_some(),
        "unmeasured Catalog without an inline primary key"
    );
    let actual = definition(connection, &table.name.to_ascii_lowercase())?;
    let primary = actual
        .indexes
        .iter()
        .filter(|index| index.primary)
        .collect::<Vec<_>>();
    let [primary] = primary.as_slice() else {
        anyhow::bail!("missing or ambiguous Catalog primary key")
    };
    let base = format!("{}ng_pkey", table.name.to_ascii_lowercase());
    let alternate = format!("{base}1");
    let next = if primary.name == base {
        alternate
    } else if primary.name == alternate {
        base
    } else {
        anyhow::bail!("unmeasured existing PostgreSQL Catalog primary name")
    };
    Ok((primary.name.clone(), next))
}

pub(super) fn verify_rebuild_pending(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    primary: &str,
) -> Result<()> {
    let name = format!("{}ng", table.name.to_ascii_lowercase());
    ensure!(
        row_count(connection, &name)? == 0,
        "new Catalog generation is not empty before copy"
    );
    verify_model_at(
        connection,
        table,
        renderer,
        &RelationName::public(&name)?,
        "ng",
        Some(primary),
    )
}

pub(super) fn verify_rebuild_final(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    primary: &str,
) -> Result<()> {
    verify_model_at(
        connection,
        table,
        renderer,
        &RelationName::public(&table.name.to_ascii_lowercase())?,
        "",
        Some(primary),
    )
}

fn verify_model_at(
    connection: &mut PgConnection,
    table: &PhysicalTable,
    renderer: &Renderer,
    relation: &RelationName,
    suffix: &str,
    primary_name: Option<&str>,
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
    require_constraints(&actual, usize::from(table.inline_pk.is_some()))?;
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
        ensure!(
            !expected.identity,
            "identity sequence is outside first-publication proof"
        );
        {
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
                actual.plain_storage,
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
                primary_name.is_none_or(|name| index.name == name)
                    && index.unique
                    && !index.clustered
                    && index.columns == [key.to_ascii_lowercase()],
                "new PostgreSQL primary key differs"
            );
        } else {
            let expected = table
                .indexes
                .iter()
                .find(|expected| {
                    format!("{}{suffix}", expected.name).eq_ignore_ascii_case(&index.name)
                })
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

/// Bind typed cells, not rendered metadata expressions, to the newly made
/// NG relation. The owner checks the actual INSERT completion for each row.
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
                SqlType::Reference | SqlType::Binary(1 | 4 | 16) | SqlType::VarBinaryMax => {
                    "bytea".to_owned()
                }
                SqlType::Numeric(_, _) => "numeric".to_owned(),
                SqlType::Boolean
                | SqlType::NChar(_)
                | SqlType::NVarChar(_)
                | SqlType::NVarCharMax
                | SqlType::DateTime2
                | SqlType::Timestamp => renderer.column_type(column)?,
                _ => anyhow::bail!(
                    "unmeasured PostgreSQL initial record column {}",
                    column.name
                ),
            };
            let marker = format!("${}::{cast}", index + 1);
            // A nullable TypeDescription is either NULL or a nonempty,
            // validated value-storage frame. The driver binds binary parameters.
            if column.nullable && column.sql_type == SqlType::VarBinaryMax {
                Ok(format!("NULLIF({marker}, ''::bytea)"))
            } else {
                Ok(marker)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let statement = format!(
        "INSERT INTO {relation} ({}) VALUES ({})",
        columns.join(","),
        markers.join(",")
    );
    for row in group.rows() {
        crate::cancel::check()?;
        let mut numbers = Vec::new();
        numbers.try_reserve_exact(row.len())?;
        for value in row {
            numbers.push(match value {
                InitialValue::PostgresRowVersion => Some("0".into()),
                InitialValue::UnsignedDecimal(number) => Some(number.to_string()),
                InitialValue::ZeroDecimal => Some("0".into()),
                InitialValue::Boolean(value) => Some(value.to_string()),
                InitialValue::EmptyString | InitialValue::EmptyFixedString => Some(String::new()),
                InitialValue::EmptyDateTime => {
                    Some(ibcmd_restructure::initial::EMPTY_POSTGRES_DATETIME_PARAMETER.into())
                }
                InitialValue::LogicalDateTime(value) => Some(value.sql_text()),
                InitialValue::Text(value) => Some(value.clone()),
                InitialValue::FileRowVersion => anyhow::bail!("File rowversion in PostgreSQL seed"),
                InitialValue::SqlServerRowVersion => {
                    anyhow::bail!("SQL Server rowversion in PostgreSQL seed")
                }
                InitialValue::Reference(_)
                | InitialValue::Binary16(_)
                | InitialValue::GeneratedBinary16(_)
                | InitialValue::NullBlob
                | InitialValue::Blob(_)
                | InitialValue::ZeroReferenceType
                | InitialValue::UndefinedValueStorage
                | InitialValue::UndefinedType
                | InitialValue::ConstantRecordKey => None,
            });
        }
        let mut params = Vec::new();
        params.try_reserve_exact(row.len())?;
        for (value, number) in row.iter().zip(&numbers) {
            params.push(match value {
                InitialValue::Reference(bytes)
                | InitialValue::Binary16(bytes)
                | InitialValue::GeneratedBinary16(bytes) => SqlParam::Binary(bytes),
                InitialValue::NullBlob => SqlParam::Binary(&[]),
                InitialValue::Blob(value) => SqlParam::Binary(value),
                InitialValue::ZeroReferenceType => SqlParam::Binary(&[0; 4]),
                InitialValue::UndefinedType => SqlParam::Binary(&[1]),
                InitialValue::ConstantRecordKey => {
                    SqlParam::Binary(ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES)
                }
                InitialValue::UndefinedValueStorage => {
                    SqlParam::Binary(ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES)
                }
                _ => SqlParam::Text(
                    number
                        .as_deref()
                        .context("missing initial numeric parameter")?,
                ),
            });
        }
        write_command(connection, &statement, &params, "INSERT 0 1")?;
    }
    Ok(())
}

/// Compare the complete held value multiset; the typed bytea and unsigned
/// decimal sort order agrees with the native plan, including duplicates.
fn verify_initial_records_at(
    connection: &mut PgConnection,
    group: &InitialTableRows,
    renderer: &Renderer,
    relation: &str,
) -> Result<()> {
    group.validate(group.definition())?;
    let relation = qualified(relation)?;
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
            | SqlType::NChar(_)
            | SqlType::NVarChar(_)
            | SqlType::NVarCharMax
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
                    let SqlType::Numeric(_, scale) = group.columns()[index].sql_type else {
                        anyhow::bail!("zero decimal seed column differs")
                    };
                    ibcmd_restructure::initial::postgres_zero_decimal(&row.take_text(index)?, scale)
                }
                InitialValue::PostgresRowVersion => row.take_text(index)?.parse::<u32>()? == 0,
                InitialValue::Boolean(value) => row.take_text(index)? == value.to_string(),
                InitialValue::EmptyString => row.take_text(index)?.is_empty(),
                InitialValue::Text(value) => row.take_text(index)? == *value,
                InitialValue::NullBlob => row.values[index].is_null(),
                InitialValue::Blob(value) => row.take_binary(index)? == *value,
                InitialValue::EmptyFixedString => {
                    let SqlType::NChar(width) = group.columns()[index].sql_type else {
                        anyhow::bail!("fixed string seed column differs")
                    };
                    let text = row.take_text(index)?;
                    (text.is_empty() || text.len() == width as usize)
                        && text.bytes().all(|b| b == b' ')
                }
                InitialValue::EmptyDateTime => {
                    row.take_text(index)?
                        == ibcmd_restructure::initial::EMPTY_POSTGRES_DATETIME_TEXT
                }
                InitialValue::LogicalDateTime(value) => {
                    row.take_text(index)? == value.postgres_text()
                }
                InitialValue::FileRowVersion => anyhow::bail!("File rowversion in PostgreSQL seed"),
                InitialValue::SqlServerRowVersion => {
                    anyhow::bail!("SQL Server rowversion in PostgreSQL seed")
                }
                InitialValue::ZeroReferenceType => row.take_binary(index)?.as_slice() == [0; 4],
                InitialValue::UndefinedType => row.take_binary(index)?.as_slice() == [1],
                InitialValue::ConstantRecordKey => {
                    row.take_binary(index)?.as_slice()
                        == ibcmd_restructure::initial::CONSTANT_RECORD_KEY_BYTES
                }
                InitialValue::UndefinedValueStorage => {
                    row.take_binary(index)?.as_slice()
                        == ibcmd_restructure::initial::UNDEFINED_VALUE_STORAGE_BYTES
                }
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

/// Append an already validated set to a caller-owned empty stage. The
/// physical writer admits no other target or destructive operation here.
pub(super) fn copy_selected_stage(connection: &mut PgConnection, rows: &[StoredRow]) -> Result<()> {
    for row in rows {
        timestamp(&row.creation)?;
        timestamp(&row.modified)?;
        i64::try_from(row.data_size)?;
        i32::try_from(row.part)?;
    }
    copy_config_rows(connection, &qualified("configsave")?, rows.iter())
}

fn copy_config_rows<'a>(
    connection: &mut PgConnection,
    relation: &str,
    rows: impl Iterator<Item = &'a StoredRow>,
) -> Result<()> {
    crate::cancel::check()?;
    let command = format!(
        "COPY {relation} (filename,creation,modified,attributes,datasize,binarydata,partno) FROM STDIN WITH (FORMAT csv)"
    );
    let marker = connection
        .transaction_marker()
        .context("missing PostgreSQL transaction")?;
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "inactive PostgreSQL COPY publication"
    );
    connection.copy_in(
        &command,
        rows.map(|row| row_csv(row).expect("prevalidated physical row can be encoded")),
    )?;
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL COPY publication was not confirmed"
    );
    crate::cancel::check()?;
    Ok(())
}

pub(super) struct RowDelta<'a> {
    pub removed: Vec<&'a StoredRow>,
    pub inserted: Vec<&'a StoredRow>,
}

/// Match logical multipart keys using the snapshot's validated key domain,
/// but compare exact rows (including case/header/payload). Unchanged service
/// and instance-owned rows must never be overwritten or copied to recovery.
pub(super) fn delta<'a>(source: &'a [StoredRow], output: &'a [StoredRow]) -> RowDelta<'a> {
    let key = |row: &StoredRow| (row.name.to_lowercase(), row.part);
    let before = source
        .iter()
        .map(|row| (key(row), row))
        .collect::<BTreeMap<_, _>>();
    let after = output
        .iter()
        .map(|row| (key(row), row))
        .collect::<BTreeMap<_, _>>();
    RowDelta {
        removed: before
            .iter()
            .filter(|(key, row)| after.get(*key) != Some(*row))
            .map(|(_, row)| *row)
            .collect(),
        inserted: after
            .iter()
            .filter(|(key, row)| before.get(*key) != Some(*row))
            .map(|(_, row)| *row)
            .collect(),
    }
}

type RowSet<'a> = (&'static str, &'a [StoredRow], &'a [StoredRow]);

fn row_sets<'a>(
    source: &'a ConfigurationSnapshot,
    output: &'a ConfigurationSnapshot,
) -> [RowSet<'a>; 4] {
    [
        ("config", &source.active, &output.active),
        ("configsave", &source.staged, &output.staged),
        ("params", &source.params, &output.params),
        ("files", &source.files, &output.files),
    ]
}

pub(super) fn validate_write(
    source: &ConfigurationSnapshot,
    output: &ConfigurationSnapshot,
) -> Result<()> {
    for (_, before, after) in row_sets(source, output) {
        let changed = delta(before, after);
        for row in changed.removed.into_iter().chain(changed.inserted) {
            timestamp(&row.creation)?;
            timestamp(&row.modified)?;
            i64::try_from(row.data_size)?;
            i32::try_from(row.part)?;
        }
    }
    ensure!(
        source.schema_storage.len() == 1
            && source.schema_storage[0].id == 0
            && output.schema_storage.len() == 1
            && output.schema_storage[0].id == 0,
        "unmodeled PostgreSQL schema storage generation"
    );
    i32::try_from(output.schema_storage[0].status)?;
    Ok(())
}

pub(super) fn write(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    snapshot: &ConfigurationSnapshot,
) -> Result<()> {
    for (table, before, after) in row_sets(source, snapshot) {
        crate::cancel::check()?;
        let changed = delta(before, after);
        // The whole stage was consumed by the first-publication planner.
        // Other service tables retain unchanged physical rows in place.
        let relation = qualified(table)?;
        if after.is_empty() && changed.removed.len() == before.len() && !before.is_empty() {
            write_command(
                connection,
                &format!("DELETE FROM {relation}"),
                &[],
                &format!("DELETE {}", before.len()),
            )?;
        } else {
            for row in changed.removed {
                write_command(
                    connection,
                    &format!(
                        "DELETE FROM {relation} WHERE filename::pg_catalog.text COLLATE pg_catalog.\"C\"=$1 AND partno=$2"
                    ),
                    &[
                        SqlParam::Text(&row.name),
                        SqlParam::I32(i32::try_from(row.part)?),
                    ],
                    "DELETE 1",
                )?;
            }
        }
        if changed.inserted.is_empty() {
            continue;
        }
        copy_config_rows(connection, &relation, changed.inserted.into_iter())?;
    }
    if source.published_schema != snapshot.published_schema {
        write_command(
            connection,
            "UPDATE public.dbschema SET serializeddata=$1",
            &[SqlParam::Binary(&snapshot.published_schema)],
            "UPDATE 1",
        )?;
    }
    if source.schema_storage != snapshot.schema_storage {
        let state = &snapshot.schema_storage[0];
        write_command(
            connection,
            "UPDATE public.schemastorage SET status=$2,currentschema=$3,newgencreated=$4,newgendropped=$5 WHERE schemaid=$1",
            &[
                SqlParam::I32(i32::try_from(state.id)?),
                SqlParam::I32(i32::try_from(state.status)?),
                SqlParam::Binary(&state.current_schema),
                SqlParam::Binary(&state.new_generation_created),
                SqlParam::Binary(&state.new_generation_dropped),
            ],
            "UPDATE 1",
        )?;
    }
    Ok(())
}

pub(super) fn reset_pending_schema(
    connection: &mut PgConnection,
    source: &crate::snapshot::SchemaState,
) -> Result<()> {
    use ibcmd_restructure_engine::restructure::storage;
    ensure!(
        source.id == 0 && source.status == storage::STATUS_CREATED,
        "unclassified PostgreSQL pending marker"
    );
    write_command(
        connection,
        "UPDATE public.schemastorage SET status=$1,newgencreated=$2 WHERE schemaid=$3 AND status=$4 AND currentschema=$5 AND newgencreated=$6 AND newgendropped=$7",
        &[
            SqlParam::I32(i32::try_from(storage::STATUS_IDLE)?),
            SqlParam::Binary(storage::EMPTY_GENERATION),
            SqlParam::I32(0),
            SqlParam::I32(i32::try_from(storage::STATUS_CREATED)?),
            SqlParam::Binary(&source.current_schema),
            SqlParam::Binary(&source.new_generation_created),
            SqlParam::Binary(&source.new_generation_dropped),
        ],
        "UPDATE 1",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, part: u32, byte: u8) -> StoredRow {
        StoredRow {
            name: name.into(),
            part,
            creation: StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
            modified: StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
            attributes: 0,
            data_size: 1,
            bytes: vec![byte],
        }
    }

    #[test]
    fn publication_delta_preserves_unchanged_rows_and_exact_changed_preimages() {
        let unchanged = row("instance", 0, 3);
        let changed = row("MixedCase", 1, 4);
        let removed = row("old", 0, 5);
        let inserted = row("mixedcase", 1, 6);
        let source = vec![unchanged.clone(), changed.clone(), removed.clone()];
        let output = vec![unchanged, inserted.clone()];
        let delta = delta(&source, &output);
        assert_eq!(delta.removed, vec![&changed, &removed]);
        assert_eq!(delta.inserted, vec![&inserted]);
    }
}
