//! PostgreSQL physical preimages and a single-connection apply transaction.
//! This module does not generate or execute a configuration apply plan.

use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};
use crate::sql::{
    SqlRow,
    postgres::{PgConnection, TransactionMarker, TransactionStatus, query_on_with_tag},
};

/// The measured blank database DDL in
/// docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql owns the seven
/// represented columns of the single relation to be replaced. Other
/// ordinary core relations are only read, never rewritten.
const CONFIGSAVE_ADMISSION: &str = r#"
WITH expected(num, name, ns, ty, rendered) AS (
    VALUES
       (1,'filename','public','mvarchar','mvarchar(128)'),
       (2,'creation','pg_catalog','timestamp','timestamp without time zone'),
       (3,'modified','pg_catalog','timestamp','timestamp without time zone'),
       (4,'attributes','pg_catalog','int4','integer'),
       (5,'datasize','pg_catalog','int8','bigint'),
       (6,'binarydata','pg_catalog','bytea','bytea'),
       (7,'partno','pg_catalog','int4','integer')
), actual AS (
    SELECT a.attnum::pg_catalog.int4 AS num, a.attname::pg_catalog.text AS name,
       n.nspname::pg_catalog.text AS ns, t.typname::pg_catalog.text AS ty,
       CASE WHEN n.nspname='public' AND t.typname='mvarchar'
         THEN pg_catalog.replace(pg_catalog.format_type(a.atttypid,a.atttypmod),'public.','')
         ELSE pg_catalog.format_type(a.atttypid,a.atttypmod) END AS rendered
    FROM pg_catalog.pg_attribute a
    JOIN pg_catalog.pg_type t ON t.oid=a.atttypid
    JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace
    WHERE a.attrelid='public.configsave'::pg_catalog.regclass AND a.attnum>0
      AND a.attnotnull AND NOT a.attisdropped AND NOT a.atthasdef
      AND a.attidentity='' AND a.attgenerated=''
)
SELECT
    (SELECT pg_catalog.count(*)=7 FROM pg_catalog.pg_attribute a
      WHERE a.attrelid='public.configsave'::pg_catalog.regclass AND a.attnum>0)
    AND EXISTS(SELECT 1 FROM pg_catalog.pg_class
      WHERE oid='public.configsave'::pg_catalog.regclass AND relkind='r' AND relpersistence='p')
    AND NOT EXISTS (SELECT * FROM actual EXCEPT SELECT * FROM expected)
    AND NOT EXISTS (SELECT * FROM expected EXCEPT SELECT * FROM actual)
    AND (SELECT pg_catalog.count(*)=1 AND pg_catalog.bool_and(indisprimary AND indisunique
      AND indisvalid AND indisready AND indislive AND indpred IS NULL
      AND indexprs IS NULL AND indnatts=2 AND indnkeyatts=2 AND indkey::pg_catalog.text='1 7')
      FROM pg_catalog.pg_index WHERE indrelid='public.configsave'::pg_catalog.regclass)
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger
      WHERE tgrelid='public.configsave'::pg_catalog.regclass AND tgenabled<>'D')
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE contype='f'
      AND (conrelid='public.configsave'::pg_catalog.regclass OR confrelid='public.configsave'::pg_catalog.regclass))
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public.configsave'::pg_catalog.regclass)
"#;

pub fn require_configsave_layout(connection: &mut PgConnection) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "reset requires a held PostgreSQL transaction"
    );
    let marker = connection
        .transaction_marker()
        .context("reset transaction identity missing")?;
    let mut observed = false;
    let (_, tag) = query_on_with_tag(connection, CONFIGSAVE_ADMISSION, &[], &mut |row| {
        ensure!(
            !observed && row.values.len() == 1 && row.i64(0)? == 1,
            "reset requires the measured ordinary ConfigSave layout without deletion side effects"
        );
        observed = true;
        Ok(())
    })?;
    ensure!(
        observed
            && tag.as_deref() == Some("SELECT 1")
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL reset layout observation not confirmed"
    );
    Ok(())
}

fn select_on(
    connection: &mut PgConnection,
    state: TransactionStatus,
    statement: &str,
    each: &mut dyn FnMut(SqlRow) -> Result<()>,
) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(state),
        "PostgreSQL snapshot read is outside its expected transaction state"
    );
    let marker = connection.transaction_marker();
    let mut delivered = 0u64;
    let (_, tag) = query_on_with_tag(connection, statement, &[], &mut |row| {
        delivered = delivered
            .checked_add(1)
            .context("PostgreSQL row count overflow")?;
        each(row)
    })?;
    ensure!(
        tag.as_deref() == Some(format!("SELECT {delivered}").as_str())
            && connection.transaction_status() == Some(state)
            && connection.transaction_marker() == marker,
        "PostgreSQL snapshot SELECT completion or transaction state was not confirmed"
    );
    Ok(())
}

fn command(
    connection: &mut PgConnection,
    statement: &str,
    tag: &str,
    state: TransactionStatus,
) -> Result<()> {
    let tags = connection.query_with_tags(statement, &mut |_| {
        bail!("unexpected PostgreSQL command row")
    })?;
    ensure!(
        tags == [tag] && connection.transaction_status() == Some(state),
        "PostgreSQL {tag} completion or transaction state was not confirmed"
    );
    Ok(())
}

fn decode_row(mut row: SqlRow) -> Result<StoredRow> {
    ensure!(
        row.values.len() == 8,
        "PostgreSQL snapshot row needs eight columns"
    );
    let length = usize::try_from(row.i64(7)?)?;
    let part = u32::try_from(i32::try_from(row.i64(1)?)?).context("invalid PartNo")?;
    let attributes = i32::try_from(row.i64(4)?)?;
    let stored = StoredRow {
        name: row.take_text(0)?,
        part,
        creation: StoredTimestamp::PostgreSql(row.take_text(2)?),
        modified: StoredTimestamp::PostgreSql(row.take_text(3)?),
        // The PostgreSQL column is int4, unlike SQL Server's smallint. Keep
        // all its physical bits, including the distinction between -1 and 65535.
        attributes: u32::from_le_bytes(attributes.to_le_bytes()),
        data_size: u64::try_from(row.i64(5)?).context("negative DataSize")?,
        bytes: row.take_binary(6)?,
    };
    ensure!(
        stored.bytes.len() == length,
        "PostgreSQL snapshot binary length differs from server"
    );
    Ok(stored)
}

/// Read on the caller's connection. Use [`LockedSnapshot`] to bind all six
/// tables to one serializable snapshot before planning or writing.
pub fn read(connection: &mut PgConnection) -> Result<ConfigurationSnapshot> {
    let state = connection
        .transaction_status()
        .context("PostgreSQL snapshot connection is undrained")?;
    ensure!(
        state != TransactionStatus::FailedTransaction,
        "PostgreSQL snapshot transaction is failed"
    );
    let mut rows = |table: &str| -> Result<Vec<StoredRow>> {
        let mut output = Vec::new();
        // Explicit text casts avoid the extension-owned mvarchar OID.
        // US preserves all timestamp microseconds; AD distinguishes BC years.
        select_on(connection, state, &format!(
            "SELECT filename::pg_catalog.text, partno, CASE WHEN pg_catalog.isfinite(creation) THEN pg_catalog.to_char(creation, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD') END, CASE WHEN pg_catalog.isfinite(modified) THEN pg_catalog.to_char(modified, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD') END, attributes, datasize, binarydata, pg_catalog.octet_length(binarydata) FROM public.{table} ORDER BY filename, partno"
        ), &mut |row| {
            crate::cancel::check()?;
            output.push(decode_row(row)?);
            Ok(())
        }).with_context(|| format!("PostgreSQL snapshot of {table}"))?;
        Ok(output)
    };
    let active = rows("config")?;
    let staged = rows("configsave")?;
    let params = rows("params")?;
    let files = rows("files")?;
    let mut schemas = Vec::new();
    select_on(
        connection,
        state,
        "SELECT serializeddata FROM public.dbschema",
        &mut |mut row| {
            crate::cancel::check()?;
            ensure!(
                row.values.len() == 1,
                "PostgreSQL DBSchema row needs one column"
            );
            schemas.push(row.take_binary(0)?);
            Ok(())
        },
    )?;
    ensure!(schemas.len() == 1, "DBSchema must contain exactly one row");
    let mut schema_storage = Vec::new();
    select_on(
        connection,
        state,
        "SELECT schemaid, status, currentschema, newgencreated, newgendropped FROM public.schemastorage ORDER BY schemaid",
        &mut |mut row| {
            crate::cancel::check()?;
            ensure!(
                row.values.len() == 5,
                "PostgreSQL SchemaStorage row needs five columns"
            );
            schema_storage.push(SchemaState {
                id: row.i64(0)?,
                status: row.i64(1)?,
                current_schema: row.take_binary(2)?,
                new_generation_created: row.take_binary(3)?,
                new_generation_dropped: row.take_binary(4)?,
            });
            Ok(())
        },
    )?;
    Ok(ConfigurationSnapshot {
        active,
        staged,
        params,
        files,
        published_schema: schemas.remove(0),
        schema_storage,
    })
}

struct Rollback<'c> {
    connection: &'c mut PgConnection,
    active: bool,
    marker: Option<TransactionMarker>,
}

impl Rollback<'_> {
    fn owns_current(&self) -> bool {
        self.marker.is_some() && self.connection.transaction_marker() == self.marker
    }
}

impl Drop for Rollback<'_> {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        // An undrained protocol (including a panic inside a row/COPY callback)
        // cannot safely accept another command. Close it to abort on the server.
        // Before BEGIN is confirmed, a newly opened block still belongs to
        // the attempted acquisition from our previously verified idle session.
        // Afterwards never send ROLLBACK to a different transaction owner.
        let owned_open = self.connection.transaction_marker().is_some()
            && (self.marker.is_none() || self.owns_current());
        let rolled_back = owned_open
            && command(
                self.connection,
                "ROLLBACK",
                "ROLLBACK",
                TransactionStatus::Idle,
            )
            .is_ok();
        if !rolled_back {
            self.connection.disconnect();
        }
    }
}

/// Locks and preimages on one connection. Dropping without successful explicit
/// commit rolls back, including after a callback error, cancellation or panic.
/// The executor may use the connection for data/DDL but must leave transaction
/// control (including savepoint rollback) to this owner. A lifecycle marker
/// detects lost continuity; it cannot undo a transaction already completed
/// by a caller that violated this contract. Application tables read by a plan
/// need their own locks and preimages in addition to these six tables.
pub struct LockedSnapshot<'c> {
    rollback: Rollback<'c>,
    snapshot: ConfigurationSnapshot,
    locked_relations: BTreeSet<String>,
    locked_catalogs: BTreeSet<String>,
    preimage_failed: bool,
}

fn lockset(additional: &[&str], max_identifier_bytes: usize) -> Result<BTreeSet<String>> {
    ensure!(
        max_identifier_bytes > 0,
        "invalid PostgreSQL identifier bound"
    );
    let mut names = BTreeSet::new();
    for name in [
        "config",
        "configsave",
        "params",
        "files",
        "dbschema",
        "schemastorage",
    ]
    .into_iter()
    .chain(additional.iter().copied())
    {
        ensure!(
            !name.is_empty() && !name.contains('\0') && name.len() <= max_identifier_bytes,
            "invalid PostgreSQL relation identifier"
        );
        names.insert(name.to_owned());
    }
    Ok(names)
}

fn quoted_relation(name: &str) -> String {
    format!("public.\"{}\"", name.replace('"', "\"\""))
}

impl<'c> LockedSnapshot<'c> {
    /// Metadata-only lock scope. An executor that reads application tables
    /// must use `begin_with_lockset` with its complete previously discovered set.
    pub fn begin(connection: &'c mut PgConnection) -> Result<Self> {
        Self::begin_with_lockset(connection, &[])
    }

    /// Discover the plan's affected application tables before entering this
    /// transaction, lock the complete set here, then reread/compare metadata.
    /// These are exact physical catalog names, not logical native DDL names.
    /// Adding application locks after the first SELECT is not sufficient for
    /// a serializable MVCC snapshot to see their latest committed data.
    pub fn begin_with_lockset(
        connection: &'c mut PgConnection,
        additional_relations: &[&str],
    ) -> Result<Self> {
        Self::begin_checked(connection, additional_relations, false, &[], None, &[])
    }

    /// Compare the complete discovered public relation inventory under the
    /// initial locks before reading the configuration snapshot.
    pub fn begin_with_full_inventory(
        connection: &'c mut PgConnection,
        discovered_relations: &[&str],
    ) -> Result<Self> {
        Self::begin_checked(connection, discovered_relations, true, &[], None, &[])
    }

    /// A read-only settled repair pre-admits the complete ordinary public
    /// catalog before LOCK and checks those exact identities before reading
    /// any configuration payload from the locked transaction.
    pub(crate) fn begin_with_bound_inventory(
        connection: &'c mut PgConnection,
        admitted: &BTreeMap<String, u32>,
    ) -> Result<Self> {
        let names = admitted.keys().map(String::as_str).collect::<Vec<_>>();
        Self::begin_checked(connection, &names, true, &[], Some(admitted), &[])
    }

    /// Destructive first-generation repair must bind exact ordinary relation
    /// OIDs before payload reads even after reacquiring the catalog lockset.
    pub(crate) fn begin_with_bound_catalog_lockset(
        connection: &'c mut PgConnection,
        admitted: &BTreeMap<String, u32>,
        catalogs: &[&str],
    ) -> Result<Self> {
        let names = admitted.keys().map(String::as_str).collect::<Vec<_>>();
        Self::begin_checked(connection, &names, true, catalogs, Some(admitted), &[])
    }

    /// A resident inverse must protect both public and verified retained
    /// identities in the initial lock statement, before any payload SELECT.
    pub(crate) fn begin_resident(
        connection: &'c mut PgConnection,
        admitted: &BTreeMap<String, u32>,
        catalogs: &[&str],
        private: &[(RelationName, u32)],
    ) -> Result<Self> {
        ensure!(
            !private.is_empty(),
            "resident PostgreSQL operation has no retained lockset"
        );
        let names = admitted.keys().map(String::as_str).collect::<Vec<_>>();
        Self::begin_checked(connection, &names, true, catalogs, Some(admitted), private)
    }

    fn begin_checked(
        connection: &'c mut PgConnection,
        additional_relations: &[&str],
        full_inventory: bool,
        catalogs: &[&str],
        admitted: Option<&BTreeMap<String, u32>>,
        private: &[(RelationName, u32)],
    ) -> Result<Self> {
        crate::cancel::check()?;
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL apply requires an idle, fully drained connection"
        );
        // This server capability query is intentionally outside BEGIN.
        let mut limits = Vec::new();
        let capability = select_on(
            connection,
            TransactionStatus::Idle,
            "SELECT pg_catalog.current_setting('max_identifier_length')",
            &mut |mut row| {
                ensure!(
                    row.values.len() == 1,
                    "PostgreSQL identifier bound needs one column"
                );
                limits.push(row.take_text(0)?.parse::<usize>()?);
                Ok(())
            },
        );
        if capability.is_err() && connection.transaction_status() != Some(TransactionStatus::Idle) {
            connection.disconnect();
        }
        capability?;
        ensure!(limits.len() == 1, "missing PostgreSQL identifier bound");
        let locked_relations = lockset(additional_relations, limits[0])?;
        let mut private_relations = BTreeMap::new();
        for (name, oid) in private {
            name.require_bound(limits[0])?;
            ensure!(
                !name.is_public()
                    && *oid > 0
                    && private_relations.insert(name.clone(), *oid).is_none(),
                "invalid retained PostgreSQL lock identity"
            );
        }
        let mut locked_catalogs = BTreeSet::new();
        for name in catalogs {
            ensure!(
                !name.is_empty()
                    && name.len() <= limits[0]
                    && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "invalid PostgreSQL system catalog identifier"
            );
            locked_catalogs.insert((*name).to_owned());
        }
        crate::cancel::check()?;
        // Own cleanup before sending BEGIN: a partial receipt may already
        // have started a transaction on the server.
        let mut rollback = Rollback {
            connection,
            active: true,
            marker: None,
        };
        command(
            rollback.connection,
            "BEGIN ISOLATION LEVEL SERIALIZABLE READ WRITE",
            "BEGIN",
            TransactionStatus::InTransaction,
        )?;
        rollback.marker = Some(
            rollback
                .connection
                .transaction_marker()
                .context("PostgreSQL BEGIN has no transaction identity")?,
        );
        // Lock before the first SELECT, so the serializable MVCC snapshot is
        // taken only after all input tables are protected. NOWAIT reports a
        // conflicting session instead of blocking cancellation behind its lock.
        let public_lock_names = locked_relations
            .iter()
            .map(|name| Ok(format!("ONLY {}", quoted_relation(name))));
        let private_lock_names = private_relations
            .keys()
            .map(|name| Ok(format!("ONLY {}", name.quoted()?)));
        let lock_sql = format!(
            "LOCK TABLE {} IN ACCESS EXCLUSIVE MODE NOWAIT",
            public_lock_names
                .chain(private_lock_names)
                .collect::<Result<Vec<_>>>()?
                .join(", ")
        );
        command(
            rollback.connection,
            &lock_sql,
            "LOCK TABLE",
            TransactionStatus::InTransaction,
        )?;
        if !locked_catalogs.is_empty() {
            let sql = format!(
                "LOCK TABLE {} IN SHARE MODE NOWAIT",
                locked_catalogs
                    .iter()
                    .map(|name| format!("ONLY pg_catalog.\"{name}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            command(
                rollback.connection,
                &sql,
                "LOCK TABLE",
                TransactionStatus::InTransaction,
            )?;
        }
        ensure!(
            rollback.owns_current(),
            "PostgreSQL apply lock ownership changed"
        );
        let mut seen = BTreeSet::new();
        let mut current_inventory = BTreeSet::new();
        select_on(
            rollback.connection,
            TransactionStatus::InTransaction,
            "SELECT c.relname::pg_catalog.text, (c.relkind = 'r' AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid)), (c.relkind IN ('r','p','f','v','m')), (c.relrowsecurity OR c.relforcerowsecurity) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public'",
            &mut |mut row| {
                ensure!(
                    row.values.len() == 4,
                    "PostgreSQL catalog row needs four columns"
                );
                let name = row.take_text(0)?;
                if row.i64(2)? == 1 {
                    ensure!(
                        current_inventory.insert(name.clone()),
                        "duplicate PostgreSQL relation {name:?}"
                    );
                }
                if locked_relations.contains(&name) {
                    ensure!(
                        row.i64(1)? == 1,
                        "PostgreSQL apply lock set contains a non-plain table {name:?}"
                    );
                    // Refuse ambiguous row visibility. Never change the
                    // session's or server's row-protection configuration.
                    ensure!(
                        row.i64(3)? == 0,
                        "PostgreSQL locked table has unclassified row-level security {name:?}"
                    );
                    ensure!(
                        seen.insert(name.clone()),
                        "duplicate PostgreSQL locked relation {name:?}"
                    );
                }
                Ok(())
            },
        )?;
        ensure!(
            seen == locked_relations,
            "PostgreSQL apply lock set changed"
        );
        ensure!(
            !full_inventory || current_inventory == locked_relations,
            "PostgreSQL relation inventory changed before configuration snapshot"
        );
        if let Some(admitted) = admitted {
            ensure!(
                &ordinary_public_relation_ids(
                    rollback.connection,
                    TransactionStatus::InTransaction
                )? == admitted,
                "PostgreSQL repair relation identities changed before the held read"
            );
        }
        for (name, expected) in private_relations {
            let relation = name.quoted()?.replace('\'', "''");
            let mut actual = Vec::new();
            select_on(
                rollback.connection,
                TransactionStatus::InTransaction,
                &format!(
                    "SELECT c.oid::bigint,n.nspname::text,c.relname::text,(c.relkind='r' AND c.relpersistence='p' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid)) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE c.oid=pg_catalog.to_regclass('{relation}')"
                ),
                &mut |mut row| {
                    ensure!(
                        row.values.len() == 4 && row.i64(3)? == 1,
                        "unclassified retained PostgreSQL relation"
                    );
                    actual.push((
                        u32::try_from(row.i64(0)?)?,
                        RelationName::new(&row.take_text(1)?, &row.take_text(2)?)?,
                    ));
                    Ok(())
                },
            )?;
            ensure!(
                actual == [(expected, name)],
                "retained PostgreSQL relation identity changed before the held read"
            );
        }
        crate::cancel::check()?;
        let snapshot = read(rollback.connection)?;
        snapshot.fingerprint()?;
        ensure!(
            rollback.connection.transaction_status() == Some(TransactionStatus::InTransaction)
                && rollback.owns_current(),
            "PostgreSQL snapshot is outside the apply transaction"
        );
        Ok(Self {
            rollback,
            snapshot,
            locked_relations,
            locked_catalogs,
            preimage_failed: false,
        })
    }

    pub fn snapshot(&self) -> &ConfigurationSnapshot {
        &self.snapshot
    }

    pub fn connection(&mut self) -> &mut PgConnection {
        self.rollback.connection
    }

    /// Share the immutable preimage with an executor on the same held
    /// connection without duplicating potentially large staged rows.
    pub(crate) fn source_and_connection(
        &mut self,
    ) -> Result<(&ConfigurationSnapshot, &mut PgConnection)> {
        self.require_active()?;
        Ok((&self.snapshot, self.rollback.connection))
    }

    pub fn locked_relations(&self) -> &BTreeSet<String> {
        &self.locked_relations
    }

    pub(crate) fn require_catalog_lockset(&self, catalogs: &[&str]) -> Result<()> {
        self.require_active()?;
        ensure!(
            catalogs
                .iter()
                .all(|name| self.locked_catalogs.contains(*name)),
            "incomplete PostgreSQL catalog lockset"
        );
        Ok(())
    }

    /// Confirm a deliberate read-only preview/rehearsal rollback. Drop
    /// still owns cleanup if the server does not confirm the receipt.
    pub(crate) fn rollback(mut self) -> Result<()> {
        self.require_active()?;
        command(
            self.rollback.connection,
            "ROLLBACK",
            "ROLLBACK",
            TransactionStatus::Idle,
        )?;
        self.rollback.active = false;
        Ok(())
    }

    /// Application data/DDL execution must name only relations admitted in
    /// the initial lock set. New tables are separately owned by its DDL plan.
    pub fn require_locked(&self, relation: &str) -> Result<()> {
        self.require_active()?;
        ensure!(
            self.locked_relations.contains(relation),
            "PostgreSQL relation {relation:?} was not in the initial apply lock set"
        );
        Ok(())
    }

    /// Bind a plan made earlier to every exact physical input under the locks.
    pub fn require_preimage(&mut self, expected: &ConfigurationSnapshot) -> Result<()> {
        let result = (|| {
            crate::cancel::check()?;
            self.require_active()?;
            let current = read(self.rollback.connection)?;
            self.require_active()?;
            ensure!(
                current.fingerprint()? == expected.fingerprint()?,
                "PostgreSQL configuration snapshot changed"
            );
            Ok(())
        })();
        if result.is_err() {
            self.preimage_failed = true;
        }
        result
    }

    fn require_active(&self) -> Result<()> {
        ensure!(
            !self.preimage_failed,
            "PostgreSQL apply preimage verification already failed"
        );
        ensure!(
            self.rollback.connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL apply transaction is failed, ended or undrained"
        );
        ensure!(
            self.rollback.owns_current(),
            "PostgreSQL apply transaction ownership changed"
        );
        Ok(())
    }

    /// The executor supplies its plan's postcondition checks on this same
    /// connection. No commit occurs if checks or cancellation fail. The server
    /// must acknowledge COMMIT itself; an idle ReadyForQuery after ROLLBACK or
    /// an error is not successful publication.
    pub fn commit(
        mut self,
        verify: impl FnOnce(&mut PgConnection, &ConfigurationSnapshot) -> Result<()>,
    ) -> Result<()> {
        crate::cancel::check()?;
        self.require_active()?;
        verify(self.rollback.connection, &self.snapshot)?;
        crate::cancel::check()?;
        self.require_active()?;
        command(
            self.rollback.connection,
            "COMMIT",
            "COMMIT",
            TransactionStatus::Idle,
        )?;
        self.rollback.active = false;
        Ok(())
    }
}

/// No name resolution or locks against a nonordinary public relation. This
/// is a complete local catalog census, not a list silently filtered to tables.
pub(crate) fn ordinary_public_relation_ids(
    connection: &mut PgConnection,
    state: TransactionStatus,
) -> Result<BTreeMap<String, u32>> {
    let mut result = BTreeMap::new();
    let mut unique = BTreeSet::new();
    select_on(
        connection,
        state,
        "SELECT c.relname::pg_catalog.text,c.oid::pg_catalog.text,(c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhparent=c.oid OR i.inhrelid=c.oid)) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN('r','p','f','v','m') ORDER BY c.relname",
        &mut |mut row| {
            ensure!(
                row.values.len() == 3 && row.i64(2)? == 1,
                "nonordinary PostgreSQL repair relation"
            );
            let name = row.take_text(0)?;
            let oid = row.take_text(1)?.parse::<u32>()?;
            ensure!(
                oid != 0 && unique.insert(oid) && result.insert(name, oid).is_none(),
                "invalid PostgreSQL repair relation identity"
            );
            Ok(())
        },
    )?;
    ensure!(
        [
            "config",
            "configsave",
            "params",
            "files",
            "dbschema",
            "schemastorage"
        ]
        .iter()
        .all(|name| result.contains_key(*name)),
        "missing PostgreSQL repair core relation"
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;

    #[test]
    fn complete_locksets_keep_exact_physical_case_quote_and_sort_without_truncation() {
        let names = lockset(
            &[
                "_Reference53",
                "_REFERENCE53",
                "strange\"table",
                "public.name",
            ],
            63,
        )
        .unwrap();
        assert_eq!(names.len(), 10);
        assert_eq!(names.first().unwrap(), "_REFERENCE53");
        assert!(names.contains("_Reference53"));
        assert!(names.contains("_REFERENCE53"));
        assert!(!names.contains("_reference53"));
        assert_eq!(
            quoted_relation("strange\"table"),
            "public.\"strange\"\"table\""
        );
        assert_eq!(quoted_relation("public.name"), "public.\"public.name\"");
        for invalid in ["", "nul\0name", &"x".repeat(64)] {
            assert!(lockset(&[invalid], 63).is_err());
        }
    }

    fn row(attributes: i64) -> SqlRow {
        SqlRow {
            result_set: 0,
            values: vec![
                SqlValue::Text("row ".into()),
                SqlValue::Int(0),
                SqlValue::Text("2026-12-01T01:02:03.123456 AD".into()),
                SqlValue::Text("0001-01-01T04:05:06.000001 BC".into()),
                SqlValue::Int(attributes),
                SqlValue::Int(3),
                SqlValue::Binary(vec![0, 1, 255]),
                SqlValue::Int(3),
            ],
        }
    }

    #[test]
    fn postgres_headers_keep_all_int4_bits_and_timestamp_microseconds() {
        let stored = decode_row(row(-1)).unwrap();
        assert_eq!(stored.attributes, u32::MAX);
        assert_eq!(decode_row(row(65535)).unwrap().attributes, 65535);
        assert_eq!(stored.name, "row ");
        assert_eq!(
            stored.creation,
            StoredTimestamp::PostgreSql("2026-12-01T01:02:03.123456 AD".into())
        );
        assert_eq!(
            stored.modified,
            StoredTimestamp::PostgreSql("0001-01-01T04:05:06.000001 BC".into())
        );
    }

    #[test]
    fn malformed_postgres_headers_and_lengths_are_refused() {
        for (position, value) in [
            (1, SqlValue::Int(-1)),
            (1, SqlValue::Int(i64::MAX)),
            (4, SqlValue::Int(i64::MAX)),
            (5, SqlValue::Int(-1)),
            (7, SqlValue::Int(2)),
            (2, SqlValue::Null),
        ] {
            let mut invalid = row(0);
            invalid.values[position] = value;
            assert!(decode_row(invalid).is_err());
        }
    }
}
mod relation;
pub(crate) use relation::RelationName;
