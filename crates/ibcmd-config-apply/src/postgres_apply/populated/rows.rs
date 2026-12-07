//! Complete stored-row and MVCC identity bindings for retained generations.
use super::super::{
    index_types,
    physical::{self, Definition, query_on},
    shape,
};
use crate::{
    snapshot::postgres::RelationName,
    sql::{SqlParam, postgres::PgConnection},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    pub relation: RelationName,
    pub table_oid: i64,
    pub rowtype_oid: i64,
    pub filenode: i64,
    pub rows: u64,
    identity: Value,
    values: [u8; 32],
    versions: [u8; 32],
    definition: Definition,
    persistent: Value,
    index_types: Vec<index_types::IndexIdentity>,
}

impl State {
    pub(super) fn read(connection: &mut PgConnection, relation: &RelationName) -> Result<Self> {
        physical::canonical_output(connection)?;
        let quoted = relation.quoted()?;
        let mut identity = Vec::new();
        query_on(
            connection,
            "SELECT c.oid::bigint,c.reltype::bigint,c.relfilenode::bigint FROM pg_class c WHERE c.oid=to_regclass($1) AND c.relkind='r'",
            &[SqlParam::Text(&quoted)],
            &mut |row| {
                identity.push((row.i64(0)?, row.i64(1)?, row.i64(2)?));
                Ok(())
            },
        )?;
        ensure!(
            identity.len() == 1,
            "missing/non-plain retained PostgreSQL relation"
        );
        let (table_oid, rowtype_oid, filenode) = identity.remove(0);
        let mut raw_identity = Vec::new();
        query_on(
            connection,
            "SELECT json_build_object('table',c.oid::bigint,'rowtype',c.reltype::bigint,'arraytype',r.typarray::bigint,'filenode',c.relfilenode::bigint,'indexes',(SELECT json_agg(json_build_object('oid',i.indexrelid::bigint,'filenode',k.relfilenode::bigint) ORDER BY i.indexrelid) FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid WHERE i.indrelid=c.oid),'constraints',(SELECT json_agg(k.oid::bigint ORDER BY k.oid) FROM pg_constraint k WHERE k.conrelid=c.oid),'toast',(SELECT json_build_object('oid',t.oid::bigint,'filenode',t.relfilenode::bigint,'indexes',(SELECT json_agg(json_build_object('oid',i.indexrelid::bigint,'filenode',k.relfilenode::bigint) ORDER BY i.indexrelid) FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid WHERE i.indrelid=t.oid)) FROM pg_class t WHERE t.oid=c.reltoastrelid))::text FROM pg_class c JOIN pg_type r ON r.oid=c.reltype WHERE c.oid=to_regclass($1)",
            &[SqlParam::Text(&quoted)],
            &mut |mut row| {
                raw_identity.push(serde_json::from_str::<Value>(&row.take_text(0)?)?);
                Ok(())
            },
        )?;
        ensure!(
            raw_identity.len() == 1,
            "missing retained PostgreSQL physical identities"
        );
        let definition = physical::definition_at(connection, relation)?;
        let persistent = shape::raw_catalog(connection, &quoted)?;
        let index_types = index_types::read(connection, &quoted)?;
        let (rows, values) = physical::row_digest(
            connection,
            &format!("SELECT row_to_json(t)::text FROM {quoted} t"),
            &[],
        )?;
        // Nest data instead of adding reserved aliases to the application's
        // row, so no application column name can hide a version component.
        let (version_rows, versions) = physical::row_digest(
            connection,
            &format!(
                "SELECT json_build_object('data',row_to_json(t),'xmin',t.xmin::text,'ctid',t.ctid::text,'tableoid',t.tableoid::bigint)::text FROM {quoted} t"
            ),
            &[],
        )?;
        ensure!(
            rows == version_rows,
            "PostgreSQL data/version projection rowcounts differ"
        );
        Ok(Self {
            relation: relation.clone(),
            table_oid,
            rowtype_oid,
            filenode,
            rows,
            identity: raw_identity.remove(0),
            values,
            versions,
            definition,
            persistent,
            index_types,
        })
    }

    pub(super) fn require_current(&self, connection: &mut PgConnection) -> Result<()> {
        ensure!(
            Self::read(connection, &self.relation)? == *self,
            "retained/public PostgreSQL row, version, identity or definition changed"
        );
        Ok(())
    }

    pub(super) fn require_generation(&self, actual: &Self) -> Result<()> {
        ensure!(
            self.relation == actual.relation
                && self.table_oid == actual.table_oid
                && self.rowtype_oid == actual.rowtype_oid
                && self.filenode == actual.filenode
                && self.identity == actual.identity
                && self.definition == actual.definition
                && self.persistent == actual.persistent
                && self.index_types == actual.index_types,
            "public PostgreSQL generation identity or persistent definition changed"
        );
        Ok(())
    }

    /// SET SCHEMA must preserve all application bytes/values and MVCC state.
    /// Definition namespace changes are separately proven by typed witnesses.
    pub(super) fn require_same_records(&self, other: &Self) -> Result<()> {
        ensure!(
            self.table_oid == other.table_oid
                && self.rowtype_oid == other.rowtype_oid
                && self.filenode == other.filenode
                && self.identity == other.identity
                && self.rows == other.rows
                && self.values == other.values
                && self.versions == other.versions,
            "retaining PostgreSQL generation rewrote source records or identity"
        );
        Ok(())
    }

    pub(super) fn require_values(&self, rows: u64, digest: [u8; 32]) -> Result<()> {
        ensure!(
            self.rows == rows && self.values == digest,
            "PostgreSQL copy changed a typed mapped value or record multiplicity"
        );
        Ok(())
    }
}

/// A retained table must not silently pull an unmodeled external function,
/// view or extension member away from the new public generation. Internal
/// and auto-owned objects are discovered through PostgreSQL's real dependency
/// graph; no application object names or SQL-string matching are involved.
pub(super) fn require_unshared_dependents(c: &mut PgConnection, tables: &[i64]) -> Result<()> {
    let ids = serde_json::to_string(tables)?;
    let mut bad = Vec::new();
    query_on(
        c,
        r#"WITH RECURSIVE owned(classid,objid,objsubid) AS (
      SELECT 'pg_class'::regclass::oid, v::oid,0 FROM json_array_elements_text($1::json) v
      UNION
      SELECT d.classid,d.objid,d.objsubid FROM pg_depend d JOIN owned o
        ON d.refclassid=o.classid AND d.refobjid=o.objid AND (o.objsubid=0 OR d.refobjsubid=o.objsubid)
      WHERE d.deptype IN('i','a')
    ) SELECT
      (SELECT count(*) FROM pg_depend d JOIN owned o
        ON d.refclassid=o.classid AND d.refobjid=o.objid AND (o.objsubid=0 OR d.refobjsubid=o.objsubid)
        WHERE NOT EXISTS(SELECT 1 FROM owned child WHERE child.classid=d.classid AND child.objid=d.objid AND (child.objsubid=0 OR child.objsubid=d.objsubid)))
      +(SELECT count(*) FROM pg_depend d JOIN owned o ON d.classid=o.classid AND d.objid=o.objid AND (o.objsubid=0 OR d.objsubid=o.objsubid) WHERE d.deptype='e')
    "#,
        &[SqlParam::Text(&ids)],
        &mut |row| {
            bad.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(
        bad == [0],
        "unrepresented external PostgreSQL dependency on a retained generation"
    );
    Ok(())
}
