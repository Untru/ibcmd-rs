//! Backend catalog witnesses for exact typed empty-table restoration.
use super::physical;
use crate::snapshot::postgres::RelationName;
use crate::sql::{
    SqlParam,
    postgres::{PgConnection, query_on},
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    postgres::Renderer,
    schema::{PhysicalTable, SqlType},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct NamedConstraint {
    kind: String,
    key: Vec<i64>,
    name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Facts {
    pub name: String,
    shape: Value,
    storage: Vec<(String, String)>,
    indexes: Vec<(String, String)>,
    constraints: Vec<NamedConstraint>,
    #[serde(default)]
    index_types: Vec<super::index_types::IndexIdentity>,
}

// PostgreSQL 18 adds conenforced/conperiod to pg_constraint. Read these
// properties through the catalog row's JSON object so older servers return
// null for an absent field, while newer servers retain the actual value.
const CATALOG: &str = r#"SELECT json_build_object(
 'rowtypes',(SELECT json_agg(json_build_object('kind',CASE WHEN t.oid=c.reltype THEN 'row' ELSE 'array' END,'name',t.typname,'namespace',t.typnamespace,'schema',(SELECT n.nspname FROM pg_namespace n WHERE n.oid=t.typnamespace),'relation_name',c.relname,'relation_namespace',c.relnamespace,'relation_schema',(SELECT n.nspname FROM pg_namespace n WHERE n.oid=c.relnamespace),'canonical_name',CASE WHEN t.oid=c.reltype THEN c.relname::text ELSE ('_'||c.relname)::name::text END,'owner',t.typowner,'acl',t.typacl,'comment',obj_description(t.oid,'pg_type'),
   'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.objoid=t.oid AND s.classoid='pg_type'::regclass)) ORDER BY (t.oid=c.reltype)) FROM pg_type t WHERE t.oid=c.reltype OR t.oid=(SELECT r.typarray FROM pg_type r WHERE r.oid=c.reltype)),
 'table',json_build_object('kind',c.relkind,'owner',c.relowner,'method',c.relam,'tablespace',c.reltablespace,'persistence',c.relpersistence,'options',c.reloptions,'acl',c.relacl,'replica',c.relreplident,'oftype',c.reloftype,'partition',c.relispartition,'rls',c.relrowsecurity,'force_rls',c.relforcerowsecurity,'comment',obj_description(c.oid,'pg_class'),
   'inheritance',(SELECT count(*) FROM pg_inherits h WHERE h.inhrelid=c.oid OR h.inhparent=c.oid),
   'publications',(SELECT count(*) FROM pg_publication_rel p WHERE p.prrelid=c.oid),
   'policies',(SELECT count(*) FROM pg_policy p WHERE p.polrelid=c.oid),
   'triggers',(SELECT count(*) FROM pg_trigger t WHERE t.tgrelid=c.oid),
   'rules',(SELECT count(*) FROM pg_rewrite r WHERE r.ev_class=c.oid),
   'statistics',(SELECT count(*) FROM pg_statistic_ext s WHERE s.stxrelid=c.oid),
   'ownedsequences',(SELECT count(*) FROM pg_depend d JOIN pg_class s ON s.oid=d.objid WHERE d.classid='pg_class'::regclass AND d.refclassid='pg_class'::regclass AND d.refobjid=c.oid AND s.relkind='S'),
   'toast',(SELECT json_build_object('options',t.reloptions,'owner',t.relowner,'tablespace',t.reltablespace,'acl',t.relacl,'comment',obj_description(t.oid,'pg_class'),'indexoptions',(SELECT json_agg(json_build_object('options',ic.reloptions,'tablespace',ic.reltablespace,'acl',ic.relacl,'comment',obj_description(ic.oid,'pg_class')) ORDER BY ic.relname) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=t.oid)) FROM pg_class t WHERE t.oid=c.reltoastrelid),
   'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.objoid=c.oid AND s.classoid='pg_class'::regclass AND s.objsubid=0),
   'dropped',(SELECT count(*) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND a.attisdropped)),
 'columns',(SELECT coalesce(json_agg(json_build_object('name',a.attname,'number',a.attnum,'type',a.atttypid,'modifier',a.atttypmod,'dimensions',a.attndims,'notnull',a.attnotnull,'default',pg_get_expr(d.adbin,d.adrelid),'storage',a.attstorage,'compression',a.attcompression,'stats',a.attstattarget,'options',a.attoptions,'fdwoptions',a.attfdwoptions,'missing',a.attmissingval,'hasmissing',a.atthasmissing,'identity',a.attidentity,'generated',a.attgenerated,'collation',a.attcollation,'acl',a.attacl,'local',a.attislocal,'inheritance',a.attinhcount,'comment',col_description(c.oid,a.attnum),
   'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.objoid=c.oid AND s.classoid='pg_class'::regclass AND s.objsubid=a.attnum)) ORDER BY a.attnum),'[]'::json) FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),
 'indexes',(SELECT coalesce(json_agg(json_build_object('name',ic.relname,'owner',ic.relowner,'method',ic.relam,'tablespace',ic.reltablespace,'options',ic.reloptions,'acl',ic.relacl,'persistence',ic.relpersistence,'comment',obj_description(ic.oid,'pg_class'),'attributes',i.indnatts,'keys',i.indnkeyatts,'unique',i.indisunique,'nullsnotdistinct',i.indnullsnotdistinct,'primary',i.indisprimary,'exclusion',i.indisexclusion,'immediate',i.indimmediate,'clustered',i.indisclustered,'valid',i.indisvalid,'ready',i.indisready,'live',i.indislive,'replica',i.indisreplident,'columns',i.indkey::text,'collations',i.indcollation::text,'classes',i.indclass::text,'flags',i.indoption::text,'predicate',pg_get_expr(i.indpred,i.indrelid),'expressions',pg_get_expr(i.indexprs,i.indrelid),
   'keysql',(SELECT json_agg(pg_get_indexdef(i.indexrelid,k,false) ORDER BY k) FROM generate_series(1,i.indnatts) k),
   'extension_dependencies',(SELECT coalesce(json_agg(json_build_object('type',d.deptype,'extension',d.refobjid,'object_subid',d.objsubid,'referenced_subid',d.refobjsubid) ORDER BY d.deptype,d.refobjid,d.objsubid,d.refobjsubid),'[]'::json) FROM pg_depend d WHERE d.classid='pg_class'::regclass AND d.objid=ic.oid AND d.refclassid='pg_extension'::regclass),
   'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.objoid=ic.oid AND s.classoid='pg_class'::regclass)) ORDER BY ic.relname),'[]'::json) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=c.oid),
 'constraints',(SELECT coalesce(json_agg(json_build_object('name',k.conname,'kind',k.contype,'key',coalesce(k.conkey,ARRAY[]::smallint[]),'deferrable',k.condeferrable,'deferred',k.condeferred,'valid',k.convalidated,'enforced',to_jsonb(k)->'conenforced','local',k.conislocal,'inheritance',k.coninhcount,'noinherit',k.connoinherit,'period',to_jsonb(k)->'conperiod','parent',k.conparentid,'definition',pg_get_constraintdef(k.oid),'comment',obj_description(k.oid,'pg_constraint'),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.objoid=k.oid AND s.classoid='pg_constraint'::regclass)) ORDER BY k.conname),'[]'::json) FROM pg_constraint k WHERE k.conrelid=c.oid))::text FROM pg_class c WHERE c.oid=to_regclass($1)"#;

fn text(value: &Value, key: &str) -> Result<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .with_context(|| format!("missing catalog field {key}"))
}

/// Model-free persistent facts shared by typed recreation and exact row-state
/// guards. Callers supply a safely qualified identifier as a SQL parameter.
pub(super) fn raw_catalog(connection: &mut PgConnection, qualified: &str) -> Result<Value> {
    let mut values = Vec::new();
    query_on(
        connection,
        CATALOG,
        &[SqlParam::Text(qualified)],
        &mut |mut row| {
            values.push(serde_json::from_str::<Value>(&row.take_text(0)?)?);
            Ok(())
        },
    )?;
    ensure!(
        values.len() == 1,
        "missing PostgreSQL physical catalog {qualified}"
    );
    Ok(values.remove(0))
}

pub(super) fn read(connection: &mut PgConnection, model: &PhysicalTable) -> Result<Facts> {
    read_at(
        connection,
        model,
        &RelationName::public(&model.name.to_ascii_lowercase())?,
    )
}

#[derive(Clone, Copy)]
pub(super) struct NamespaceMove<'a> {
    pub source_schema: &'a str,
    pub source_oid: i64,
    pub destination_schema: &'a str,
    pub destination_oid: i64,
}

pub(super) fn read_at(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    relation: &RelationName,
) -> Result<Facts> {
    let facts = read_catalog_at(connection, model, relation)?;
    facts.validate_restore()?;
    Ok(facts)
}

/// A private generation may have index-owned types still in its original
/// namespace. Only the exact source/rename/namespace proof admits that state.
pub(super) fn read_retained(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    relation: &RelationName,
    original: &Facts,
    renames: &BTreeMap<String, String>,
    movement: NamespaceMove<'_>,
) -> Result<Facts> {
    ensure!(
        relation.schema() == movement.destination_schema,
        "retained reader destination differs from its namespace proof"
    );
    let facts = read_catalog_at(connection, model, relation)?;
    original.require_retained_move(&facts, renames, movement)?;
    Ok(facts)
}

fn read_catalog_at(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    relation: &RelationName,
) -> Result<Facts> {
    let name = model.name.to_ascii_lowercase();
    ensure!(
        name == relation.name(),
        "structural relation differs from typed table model"
    );
    let mut shape = raw_catalog(connection, &relation.quoted()?)?;
    let mut storage = Vec::new();
    for column in shape
        .get_mut("columns")
        .and_then(Value::as_array_mut)
        .context("missing catalog columns")?
    {
        let name = text(column, "name")?;
        let code = text(column, "storage")?;
        storage.push((name, code));
        column
            .as_object_mut()
            .context("invalid catalog column")?
            .remove("storage");
    }
    let mut indexes = Vec::new();
    let mut roles = BTreeSet::new();
    for index in shape
        .get_mut("indexes")
        .and_then(Value::as_array_mut)
        .context("missing catalog indexes")?
    {
        let actual = text(index, "name")?;
        let role = if index.get("primary").and_then(Value::as_bool) == Some(true) {
            ensure!(model.inline_pk.is_some(), "unrepresented primary index");
            "primary".to_owned()
        } else {
            let matching = model
                .indexes
                .iter()
                .enumerate()
                .filter(|(_, index)| index.name.eq_ignore_ascii_case(&actual))
                .collect::<Vec<_>>();
            ensure!(
                matching.len() == 1,
                "unrepresented structural index {actual}"
            );
            format!("declared{}", matching[0].0)
        };
        ensure!(
            roles.insert(role.clone()),
            "duplicate structural index role"
        );
        indexes.push((role.clone(), actual));
        let object = index.as_object_mut().context("invalid catalog index")?;
        object.remove("name");
        object.insert("role".into(), Value::String(role));
    }
    shape
        .get_mut("indexes")
        .and_then(Value::as_array_mut)
        .unwrap()
        .sort_by_key(|index| index["role"].as_str().unwrap_or_default().to_owned());
    indexes.sort();
    let mut constraints = Vec::new();
    let mut keys = BTreeSet::new();
    for constraint in shape
        .get_mut("constraints")
        .and_then(Value::as_array_mut)
        .context("missing catalog constraints")?
    {
        let kind = text(constraint, "kind")?;
        let name = text(constraint, "name")?;
        let key = serde_json::from_value::<Vec<i64>>(
            constraint
                .get("key")
                .context("missing constraint key")?
                .clone(),
        )?;
        ensure!(
            keys.insert((kind.clone(), key.clone())),
            "duplicate structural constraint role"
        );
        constraints.push(NamedConstraint { kind, key, name });
        constraint
            .as_object_mut()
            .context("invalid catalog constraint")?
            .remove("name");
    }
    shape
        .get_mut("constraints")
        .and_then(Value::as_array_mut)
        .unwrap()
        .sort_by_key(|value| value.to_string());
    constraints.sort_by(|a, b| (&a.kind, &a.key).cmp(&(&b.kind, &b.key)));
    if let Some(primary) = constraints.iter().find(|c| c.kind == "p") {
        ensure!(
            indexes
                .iter()
                .find(|(role, _)| role == "primary")
                .is_some_and(|(_, name)| *name == primary.name),
            "primary constraint/index identity differs"
        );
    }
    let index_types = super::index_types::read(connection, &relation.quoted()?)?;
    let facts = Facts {
        name,
        shape,
        storage,
        indexes,
        constraints,
        index_types,
    };
    Ok(facts)
}

/// Materialize only our typed model, then compare native catalogs. Names and
/// attstorage are the only differences restored explicitly from captured facts.
pub(super) fn witness(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    expected: &Facts,
    renderer: &Renderer,
) -> Result<()> {
    witness_inner(
        connection,
        model,
        expected,
        renderer,
        StorageWitness::Restorable,
    )
}
pub(super) fn witness_created(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    expected: &Facts,
    renderer: &Renderer,
) -> Result<()> {
    witness_inner(connection, model, expected, renderer, StorageWitness::Exact)
}

/// The native 8.5 first publication changes the populated enumeration's
/// typed reference column (and its covering index) from extended to plain.
/// No other physical storage policy is relaxed for repair.
pub(super) fn witness_pending_enum(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    expected: &Facts,
    renderer: &Renderer,
) -> Result<()> {
    witness_inner(
        connection,
        model,
        expected,
        renderer,
        StorageWitness::PopulatedEnum85,
    )
}

#[derive(Clone, Copy)]
enum StorageWitness {
    Restorable,
    Exact,
    PopulatedEnum85,
}

impl StorageWitness {
    fn admits(
        self,
        model: &PhysicalTable,
        own: &[(String, String)],
        native: &[(String, String)],
    ) -> bool {
        const PLAIN: &str = "p";
        const EXTENDED: &str = "x";
        match self {
            Self::Restorable => true,
            Self::Exact => own == native,
            Self::PopulatedEnum85 => {
                own.len() == native.len()
                    && own.iter().zip(native).all(
                        |((own_name, own_code), (native_name, native_code))| {
                            own_name == native_name
                                && (own_code == native_code
                                    || (own_code == EXTENDED
                                        && native_code == PLAIN
                                        && model.columns.iter().any(|column| {
                                            column.name.eq_ignore_ascii_case(own_name)
                                                && column.sql_type == SqlType::Reference
                                        })))
                        },
                    )
            }
        }
    }
}

fn witness_inner(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    expected: &Facts,
    renderer: &Renderer,
    storage_policy: StorageWitness,
) -> Result<()> {
    expected.validate_restore()?;
    let expected_shape = expected.witness_shape()?;
    ensure!(
        !model.columns.iter().any(|column| column.identity),
        "empty structural identity state is not yet measured"
    );
    let prefix = format!("_ibcmdw_{}", Uuid::new_v4().simple());
    let mut probe = model.clone();
    probe.name = prefix.clone();
    for (position, index) in probe.indexes.iter_mut().enumerate() {
        index.name = format!("{prefix}_i{position}");
    }
    super::catalog::reserve_types(connection, std::slice::from_ref(&probe), &[], false)?;
    for sql in renderer.create_table(&probe, "")? {
        connection.query(&sql, &mut |_| Ok(()))?;
    }
    physical::verify_created(connection, &probe, renderer)?;
    let actual = read(connection, &probe)?;
    ensure!(
        storage_policy.admits(model, &actual.storage, &expected.storage),
        "new PostgreSQL storage policy differs"
    );
    ensure!(
        actual.witness_shape()? == expected_shape,
        "unrepresented PostgreSQL physical properties in {}",
        expected.name
    );
    connection.query(
        &format!("DROP TABLE {}", physical::qualified(&prefix)?),
        &mut |_| Ok(()),
    )?;
    Ok(())
}

pub(super) fn restore_names_storage(
    connection: &mut PgConnection,
    model: &PhysicalTable,
    expected: &Facts,
) -> Result<()> {
    expected.validate_restore()?;
    let current = read(connection, model)?;
    let relation = physical::qualified(&expected.name)?;
    for (column, storage) in &expected.storage {
        let actual = current
            .storage
            .iter()
            .find(|(name, _)| name == column)
            .context("restored column missing")?;
        if &actual.1 != storage {
            let policy = match storage.as_str() {
                "p" => "PLAIN",
                "e" => "EXTERNAL",
                "m" => "MAIN",
                "x" => "EXTENDED",
                _ => anyhow::bail!("unknown restored storage policy"),
            };
            connection.query(
                &format!(
                    "ALTER TABLE ONLY {relation} ALTER COLUMN {} SET STORAGE {policy}",
                    physical::qualified(column)?.trim_start_matches("public.")
                ),
                &mut |_| Ok(()),
            )?;
        }
    }
    // Rename all constraints through unique names, so arbitrary original name
    // swaps cannot collide. PostgreSQL renames a PK's index with its constraint.
    let mut intermediate = BTreeMap::new();
    for constraint in &current.constraints {
        let temporary = format!("_ibcmdc_{}", Uuid::new_v4().simple());
        connection.query(
            &format!(
                "ALTER TABLE {relation} RENAME CONSTRAINT {} TO {}",
                quote(&constraint.name)?,
                quote(&temporary)?
            ),
            &mut |_| Ok(()),
        )?;
        intermediate.insert((constraint.kind.clone(), constraint.key.clone()), temporary);
    }
    for constraint in &expected.constraints {
        let temporary = intermediate
            .get(&(constraint.kind.clone(), constraint.key.clone()))
            .context("restored constraint missing")?;
        connection.query(
            &format!(
                "ALTER TABLE {relation} RENAME CONSTRAINT {} TO {}",
                quote(temporary)?,
                quote(&constraint.name)?
            ),
            &mut |_| Ok(()),
        )?;
    }
    let current = read(connection, model)?;
    let mut temporary_indexes = BTreeMap::new();
    for (role, name) in current.indexes.iter().filter(|(role, _)| role != "primary") {
        let temporary = format!("_ibcmdi_{}", Uuid::new_v4().simple());
        connection.query(
            &format!(
                "ALTER INDEX {} RENAME TO {}",
                physical::qualified(name)?,
                quote(&temporary)?
            ),
            &mut |_| Ok(()),
        )?;
        temporary_indexes.insert(role, temporary);
    }
    for (role, name) in expected
        .indexes
        .iter()
        .filter(|(role, _)| role != "primary")
    {
        let temporary = temporary_indexes
            .get(role)
            .context("restored index missing")?;
        connection.query(
            &format!(
                "ALTER INDEX {} RENAME TO {}",
                physical::qualified(temporary)?,
                quote(name)?
            ),
            &mut |_| Ok(()),
        )?;
    }
    ensure!(
        expected.same_recreated(&read(connection, model)?)?,
        "restored PostgreSQL physical facts differ"
    );
    Ok(())
}
impl Facts {
    pub(super) fn index_identities(&self) -> &[super::index_types::IndexIdentity] {
        &self.index_types
    }

    /// Prove the supported SET SCHEMA plus leased index-name operation. All
    /// owned OIDs, type namespaces, ACLs and other properties remain exact.
    pub(super) fn require_retained_move(
        &self,
        other: &Self,
        renames: &BTreeMap<String, String>,
        movement: NamespaceMove<'_>,
    ) -> Result<()> {
        self.validate_restore()?;
        ensure!(
            self.name == other.name
                && self.storage == other.storage
                && self.constraints == other.constraints,
            "retained move changed names, storage or constraints"
        );
        let required = self
            .index_types
            .iter()
            .filter(|i| i.reltype != 0)
            .map(|i| i.name.clone())
            .collect::<BTreeSet<_>>();
        ensure!(
            renames.keys().cloned().collect::<BTreeSet<_>>() == required
                && renames.values().collect::<BTreeSet<_>>().len() == renames.len(),
            "retained index rename inventory differs from actual typed source"
        );
        let mut expected = self.clone();
        for (_, name) in &mut expected.indexes {
            if let Some(to) = renames.get(name) {
                quote(to)?;
                name.clone_from(to);
            }
        }
        for index in &mut expected.index_types {
            index.require_linkage()?;
            ensure!(
                index.namespace == movement.source_oid && index.schema == movement.source_schema,
                "original index namespace differs from move source"
            );
            index.namespace = movement.destination_oid;
            index.schema = movement.destination_schema.into();
            if let Some(to) = renames.get(&index.name) {
                ensure!(
                    !index.primary,
                    "unrepresented constraint-coupled index type move"
                );
                let row = index
                    .row
                    .as_mut()
                    .context("leased source row type missing")?;
                let array = index
                    .array
                    .as_mut()
                    .context("leased source array type missing")?;
                row.catalog["typname"] = Value::String(to.clone());
                array.catalog["typname"] = Value::String(format!("_{to}"));
                index.name.clone_from(to);
                index.canonical_array = format!("_{to}");
            }
        }
        for index in &other.index_types {
            index.require_linkage()?;
        }
        ensure!(
            expected.indexes == other.indexes && expected.index_types == other.index_types,
            "retained index/class/type identity, namespace, owner, ACL or annotation changed"
        );
        let normalize = |facts: &Self, schema: &str, oid: i64| -> Result<Value> {
            ensure!(
                u32::try_from(oid).is_ok_and(|v| v > 0),
                "invalid PostgreSQL namespace identity"
            );
            let mut shape = facts.shape.clone();
            let identities = shape
                .get_mut("rowtypes")
                .and_then(Value::as_array_mut)
                .context("missing retained type identities")?;
            ensure!(
                identities.len() == 2,
                "incomplete retained row/array identities"
            );
            for identity in identities {
                for field in ["namespace", "relation_namespace"] {
                    let value = identity
                        .get(field)
                        .context("missing retained type namespace")?;
                    let actual = value
                        .as_i64()
                        .or_else(|| value.as_str().and_then(|s| s.parse::<i64>().ok()));
                    ensure!(
                        actual == Some(oid),
                        "retained type moved to an unexpected namespace"
                    );
                }
                ensure!(
                    text(identity, "schema")? == schema
                        && text(identity, "relation_schema")? == schema,
                    "retained type schema name differs"
                );
                let fields = identity
                    .as_object_mut()
                    .context("invalid retained type identity")?;
                for field in [
                    "namespace",
                    "relation_namespace",
                    "schema",
                    "relation_schema",
                ] {
                    fields.remove(field);
                }
            }
            Ok(shape)
        };
        ensure!(
            normalize(&expected, movement.source_schema, movement.source_oid)?
                == normalize(other, movement.destination_schema, movement.destination_oid)?,
            "retained PostgreSQL move changed persistent physical facts"
        );
        Ok(())
    }

    fn index_witness(&self) -> Result<Vec<Value>> {
        ensure!(
            self.index_types.len() == self.indexes.len(),
            "incomplete PostgreSQL index type facts"
        );
        let mut out = Vec::new();
        for (role, name) in &self.indexes {
            let found = self
                .index_types
                .iter()
                .filter(|i| i.name == *name)
                .collect::<Vec<_>>();
            ensure!(
                found.len() == 1,
                "index type identity does not match its physical role"
            );
            out.push(found[0].semantic(role)?);
        }
        Ok(out)
    }
    fn same_recreated(&self, actual: &Self) -> Result<bool> {
        if self.indexes != actual.indexes || self.index_witness()? != actual.index_witness()? {
            return Ok(false);
        }
        let mut expected = self.clone();
        // Linkage and every non-identity type fact were proven above. Only
        // index/type OIDs may differ after the typed DROP/CREATE.
        expected.index_types = actual.index_types.clone();
        Ok(expected == *actual)
    }
    /// PostgreSQL's first makeArrayTypeName candidate is an underscore plus
    /// the relation name, clipped by the native `name` type. Only canonical
    /// generated identities may be normalized for a differently named probe.
    /// Raw identities remain in the serialized facts and postimage equality.
    fn witness_shape(&self) -> Result<Value> {
        let mut shape = self.shape.clone();
        shape
            .as_object_mut()
            .context("invalid PostgreSQL witness shape")?
            .insert(
                "index_types".into(),
                serde_json::to_value(self.index_witness()?)?,
            );
        for identity in shape
            .get_mut("rowtypes")
            .and_then(Value::as_array_mut)
            .context("missing PostgreSQL type identity facts")?
        {
            let name = text(identity, "name")?;
            let canonical_name = text(identity, "canonical_name")?;
            quote(&name)?;
            quote(&canonical_name)?;
            ensure!(
                name == canonical_name && text(identity, "relation_name")? == self.name,
                "unrepresented PostgreSQL persistent type identity: {name} (expected {canonical_name})"
            );
            let namespace = identity
                .get("namespace")
                .context("missing type namespace")?;
            let relation_namespace = identity
                .get("relation_namespace")
                .context("missing relation namespace")?;
            ensure!(
                !namespace.is_null()
                    && namespace == relation_namespace
                    && text(identity, "schema")? == text(identity, "relation_schema")?,
                "unrepresented PostgreSQL persistent type namespace"
            );
            let identity = identity
                .as_object_mut()
                .context("invalid PostgreSQL type identity")?;
            identity.remove("name");
            identity.remove("canonical_name");
            identity.remove("relation_name");
        }
        Ok(shape)
    }

    /// Validate the closed restoration vocabulary before issuing any DDL,
    /// including when facts came from an externally supplied recovery pack.
    fn validate_restore(&self) -> Result<()> {
        quote(&self.name)?;
        self.witness_shape()?;
        // A recreated index has no automatic extension dependency unless the
        // relationship is explicitly restored. This writer cannot reproduce
        // such relationships; refuse before creating a structural probe.
        if let Some(indexes) = self.shape.get("indexes").and_then(Value::as_array) {
            for index in indexes {
                ensure!(
                    index
                        .get("extension_dependencies")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty),
                    "unrepresented PostgreSQL physical properties: index extension dependencies"
                );
            }
        }
        for (column, code) in &self.storage {
            quote(column)?;
            ensure!(
                matches!(code.as_str(), "p" | "e" | "m" | "x"),
                "unknown PostgreSQL storage policy"
            );
        }
        for constraint in &self.constraints {
            let kind = &constraint.kind;
            ensure!(
                matches!(kind.as_str(), "n" | "p"),
                "unrepresented structural constraint"
            );
            quote(&constraint.name)?;
        }
        for (_, name) in &self.indexes {
            quote(name)?;
        }
        Ok(())
    }
    pub(super) fn published(
        &mut self,
        connection: &mut PgConnection,
        model: &PhysicalTable,
    ) -> Result<()> {
        let before = self.witness_shape()?;
        let actual = read(connection, model)?;
        ensure!(
            actual.witness_shape()? == before,
            "published PostgreSQL physical type/layout differs"
        );
        self.name = model.name.to_ascii_lowercase();
        self.index_types = actual.index_types.clone();
        for (role, name) in &mut self.indexes {
            if let Some(position) = role.strip_prefix("declared") {
                let position = position.parse::<usize>()?;
                *name = model
                    .indexes
                    .get(position)
                    .context("published index role missing")?
                    .name
                    .to_ascii_lowercase();
            }
        }
        self.shape
            .as_object_mut()
            .context("invalid PostgreSQL shape")?
            .insert(
                "rowtypes".into(),
                actual
                    .shape
                    .get("rowtypes")
                    .context("published type identities missing")?
                    .clone(),
            );
        Ok(())
    }
}
fn quote(name: &str) -> Result<String> {
    ensure!(
        !name.is_empty() && !name.contains('\0'),
        "invalid PostgreSQL catalog identifier"
    );
    Ok(format!("\"{}\"", name.replace('\"', "\"\"")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            name: "_owned".into(),
            shape: serde_json::json!({"rowtypes":[
                {"name":"__owned","canonical_name":"__owned","namespace":"2200","schema":"public","relation_name":"_owned","relation_namespace":"2200","relation_schema":"public"},
                {"name":"_owned","canonical_name":"_owned","namespace":"2200","schema":"public","relation_name":"_owned","relation_namespace":"2200","relation_schema":"public"}
            ]}),
            storage: vec![("_field".into(), "p".into())],
            indexes: vec![],
            constraints: vec![NamedConstraint {
                kind: "n".into(),
                key: vec![1],
                name: "_owned_field_not_null".into(),
            }],
            index_types: vec![],
        }
    }

    #[test]
    fn populated_enum_storage_exception_is_reference_only() {
        let group = ibcmd_restructure::initial::enumeration(53, &[[1; 16]]).unwrap();
        let model = group.records.definition();
        let own = model
            .columns
            .iter()
            .map(|column| {
                let code = if column.sql_type == SqlType::Reference {
                    "x"
                } else {
                    "m"
                };
                (column.name.to_ascii_lowercase(), code.to_owned())
            })
            .collect::<Vec<_>>();
        let ref_index = model
            .columns
            .iter()
            .position(|column| column.sql_type == SqlType::Reference)
            .unwrap();
        let mut observed = own.clone();
        observed[ref_index].1 = "p".to_owned();
        assert!(!StorageWitness::Exact.admits(model, &own, &observed));
        assert!(StorageWitness::PopulatedEnum85.admits(model, &own, &observed));
        let numeric_index = model
            .columns
            .iter()
            .position(|column| column.sql_type != SqlType::Reference)
            .unwrap();
        observed[numeric_index].1 = "p".to_owned();
        assert!(!StorageWitness::PopulatedEnum85.admits(model, &own, &observed));
        observed = own.clone();
        observed[ref_index].1 = "m".to_owned();
        assert!(!StorageWitness::PopulatedEnum85.admits(model, &own, &observed));
    }

    #[test]
    fn unknown_recovery_storage_and_constraint_kind_refuse_before_ddl() {
        let mut value = facts();
        assert!(value.validate_restore().is_ok());
        value.storage[0].1 = "PLAIN; DROP TABLE config".into();
        assert!(value.validate_restore().is_err());
        value = facts();
        value.constraints[0].kind = "f".into();
        assert!(value.validate_restore().is_err());
        value = facts();
        value.constraints[0].name.push('\0');
        assert!(value.validate_restore().is_err());
    }

    #[test]
    fn persistent_type_identity_is_not_discarded_by_probe_normalization() {
        let value = facts();
        assert!(value.witness_shape().is_ok());
        let mut drift = value.clone();
        drift.shape["rowtypes"][0]["name"] = Value::String("___owned".into());
        assert!(drift.witness_shape().is_err());
        drift = value.clone();
        drift.shape["rowtypes"][1]["name"] = Value::String("_OWNED".into());
        assert!(drift.witness_shape().is_err());
        drift = value.clone();
        drift.shape["rowtypes"][0]["namespace"] = Value::String("other namespace".into());
        assert!(drift.witness_shape().is_err());
        drift = value;
        drift.shape["rowtypes"][1]["schema"] = Value::String("Other".into());
        assert!(drift.witness_shape().is_err());
    }

    #[test]
    fn legacy_index_artifact_without_type_facts_refuses_recreation() -> Result<()> {
        let mut value = facts();
        value
            .indexes
            .push(("declared0".into(), "owned_index".into()));
        value
            .index_types
            .push(super::super::index_types::IndexIdentity {
                oid: 9,
                name: "owned_index".into(),
                namespace: 2200,
                schema: "public".into(),
                primary: false,
                reltype: 0,
                linked_types: 0,
                canonical_array: "_owned_index".into(),
                row: None,
                array: None,
            });
        value.validate_restore()?;
        let mut legacy = serde_json::to_value(&value)?;
        legacy.as_object_mut().unwrap().remove("index_types");
        let legacy: Facts = serde_json::from_value(legacy)?;
        assert!(
            legacy
                .validate_restore()
                .unwrap_err()
                .to_string()
                .contains("incomplete PostgreSQL index type facts")
        );
        Ok(())
    }
}
