//! PostgreSQL physical preimages and a single-connection apply transaction.
//! This module does not generate or execute a configuration apply plan.

use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};
use crate::sql::{
    SqlRow,
    postgres::{PgConnection, TransactionStatus, query_on},
};

mod relation;
pub(crate) use relation::RelationName;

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
    let mut rows = |table: &str| -> Result<Vec<StoredRow>> {
        let mut output = Vec::new();
        // Explicit text casts avoid the extension-owned mvarchar OID.
        // US preserves all timestamp microseconds; AD distinguishes BC years.
        query_on(connection, &format!(
            "SELECT filename::text, partno, CASE WHEN isfinite(creation) THEN to_char(creation, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD') END, CASE WHEN isfinite(modified) THEN to_char(modified, 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD') END, attributes, datasize, binarydata, octet_length(binarydata) FROM public.{table} ORDER BY filename, partno"
        ), &[], &mut |row| {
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
    query_on(
        connection,
        "SELECT serializeddata FROM public.dbschema",
        &[],
        &mut |mut row| {
            crate::cancel::check()?;
            schemas.push(row.take_binary(0)?);
            Ok(())
        },
    )?;
    ensure!(schemas.len() == 1, "DBSchema must contain exactly one row");
    let mut schema_storage = Vec::new();
    query_on(
        connection,
        "SELECT schemaid, status, currentschema, newgencreated, newgendropped FROM public.schemastorage ORDER BY schemaid",
        &[],
        &mut |mut row| {
            crate::cancel::check()?;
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
}

fn acknowledged_rollback(tags: &[String], status: Option<TransactionStatus>) -> bool {
    tags == ["ROLLBACK"] && status == Some(TransactionStatus::Idle)
}

impl Drop for Rollback<'_> {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        // An undrained protocol (including a panic inside a row/COPY callback)
        // cannot safely accept another command. Close it to abort on the server.
        let rolled_back = self.connection.transaction_status().is_some()
            && self
                .connection
                .query_with_tags("ROLLBACK", &mut |_| Ok(()))
                .is_ok_and(|tags| {
                    acknowledged_rollback(&tags, self.connection.transaction_status())
                });
        if !rolled_back {
            self.connection.disconnect();
        }
    }
}

/// Locks and preimages on one connection. Dropping without successful explicit
/// commit rolls back, including after a callback error, cancellation or panic.
/// The executor may use the connection for data/DDL but must leave transaction
/// control to this owner. Application tables read by a plan need its own locks
/// and preimages in addition to these six configuration/service tables.
pub struct LockedSnapshot<'c> {
    rollback: Rollback<'c>,
    snapshot: ConfigurationSnapshot,
    locked_relations: BTreeSet<String>,
    locked_catalogs: BTreeSet<String>,
    locked_private_relations: BTreeSet<RelationName>,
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
        Self::begin_checked(connection, additional_relations, false, &[], &[])
    }

    /// Lock a complete discovered public relation inventory and compare it
    /// under those locks before reading the configuration snapshot. Physical
    /// catalog names retain their exact case and quoting throughout.
    pub fn begin_with_full_inventory(
        connection: &'c mut PgConnection,
        discovered_relations: &[&str],
    ) -> Result<Self> {
        Self::begin_checked(connection, discovered_relations, true, &[], &[])
    }

    /// The caller owns the persistent dependency set. Acquire public locks
    /// first, then catalog locks before any SELECT fixes the MVCC snapshot.
    pub(crate) fn begin_with_catalog_lockset(
        connection: &'c mut PgConnection,
        discovered_relations: &[&str],
        catalogs: &[&str],
    ) -> Result<Self> {
        Self::begin_checked(connection, discovered_relations, true, catalogs, &[])
    }

    /// Public relations first, then all retained generation relations, then
    /// the complete persistent catalogs, all before the first snapshot SELECT.
    pub(crate) fn begin_with_generation_lockset(
        connection: &'c mut PgConnection,
        discovered_relations: &[&str],
        retained: &[RelationName],
        catalogs: &[&str],
    ) -> Result<Self> {
        Self::begin_checked(connection, discovered_relations, true, catalogs, retained)
    }

    fn begin_checked(
        connection: &'c mut PgConnection,
        additional_relations: &[&str],
        full_inventory: bool,
        catalogs: &[&str],
        retained: &[RelationName],
    ) -> Result<Self> {
        crate::cancel::check()?;
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL apply requires an idle, fully drained connection"
        );
        // This server capability query is intentionally outside BEGIN.
        let mut limits = Vec::new();
        query_on(
            connection,
            "SELECT current_setting('max_identifier_length')",
            &[],
            &mut |mut row| {
                limits.push(row.take_text(0)?.parse::<usize>()?);
                Ok(())
            },
        )?;
        ensure!(limits.len() == 1, "missing PostgreSQL identifier bound");
        let locked_relations = lockset(additional_relations, limits[0])?;
        let mut locked_private_relations = BTreeSet::new();
        for relation in retained {
            relation.require_bound(limits[0])?;
            locked_private_relations.insert(relation.clone());
        }
        let mut locked_catalogs = BTreeSet::new();
        for name in catalogs {
            ensure!(
                !name.is_empty() && !name.contains('\0') && name.len() <= limits[0],
                "invalid PostgreSQL catalog identifier"
            );
            locked_catalogs.insert((*name).to_owned());
        }
        crate::cancel::check()?;
        let tags = connection
            .query_with_tags("BEGIN ISOLATION LEVEL SERIALIZABLE READ WRITE", &mut |_| {
                Ok(())
            })?;
        let rollback = Rollback {
            connection,
            active: true,
        };
        ensure!(
            tags == ["BEGIN"]
                && rollback.connection.transaction_status()
                    == Some(TransactionStatus::InTransaction),
            "PostgreSQL did not begin the apply transaction"
        );
        // This setting does not bypass row-level protection: PostgreSQL
        // refuses a query that would silently return a filtered row set.
        // Establish it before the first snapshot query for every publication,
        // settled repair, and retained-generation proof.
        rollback
            .connection
            .query("SET LOCAL row_security = off", &mut |_| Ok(()))?;
        // Lock before the first SELECT, so the serializable MVCC snapshot is
        // taken only after all input tables are protected. NOWAIT reports a
        // conflicting session instead of blocking cancellation behind its lock.
        let lock_sql = format!(
            "LOCK TABLE {} IN ACCESS EXCLUSIVE MODE NOWAIT",
            locked_relations
                .iter()
                .map(|name| quoted_relation(name))
                .collect::<Vec<_>>()
                .join(", ")
        );
        rollback.connection.query(&lock_sql, &mut |_| Ok(()))?;
        if !locked_private_relations.is_empty() {
            let sql = format!(
                "LOCK TABLE {} IN ACCESS EXCLUSIVE MODE NOWAIT",
                locked_private_relations
                    .iter()
                    .map(RelationName::quoted)
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            );
            rollback.connection.query(&sql, &mut |_| Ok(()))?;
        }
        if !locked_catalogs.is_empty() {
            let sql = format!(
                "LOCK TABLE {} IN SHARE MODE NOWAIT",
                locked_catalogs
                    .iter()
                    .map(|name| format!("pg_catalog.\"{}\"", name.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            rollback.connection.query(&sql, &mut |_| Ok(())).context(
                "could not acquire strict PostgreSQL persistent-catalog locks (native LOCK privileges required; no privileges were granted)"
            )?;
        }
        ensure!(
            rollback.connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL input locks are outside the apply transaction"
        );
        let mut seen = BTreeSet::new();
        let mut current_inventory = BTreeSet::new();
        query_on(
            rollback.connection,
            "SELECT c.relname::text, (c.relkind = 'r' AND NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid)), (c.relkind IN ('r','p','f','v','m')), (c.relrowsecurity OR c.relforcerowsecurity) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public'",
            &[],
            &mut |mut row| {
                let name = row.take_text(0)?;
                if row.i64(2)? == 1 {
                    current_inventory.insert(name.clone());
                }
                if locked_relations.contains(&name) {
                    ensure!(
                        row.i64(1)? == 1,
                        "PostgreSQL apply lock set contains a non-plain table {name:?}"
                    );
                    ensure!(
                        row.i64(3)? == 0,
                        "PostgreSQL locked table has unclassified row-level security {name:?}"
                    );
                    seen.insert(name);
                }
                Ok(())
            },
        )?;
        ensure!(
            seen == locked_relations,
            "PostgreSQL apply lock set changed"
        );
        for relation in &locked_private_relations {
            let mut definitions = Vec::new();
            query_on(
                rollback.connection,
                "SELECT c.relname::text,n.nspname::text,(c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS(SELECT 1 FROM pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid)) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE c.oid=to_regclass($1)",
                &[crate::sql::SqlParam::Text(&relation.quoted()?)],
                &mut |mut row| {
                    definitions.push((row.take_text(0)?, row.take_text(1)?, row.i64(2)?));
                    Ok(())
                },
            )?;
            ensure!(
                definitions == [(relation.name().to_owned(), relation.schema().to_owned(), 1)],
                "retained PostgreSQL lock set contains a missing/non-plain relation"
            );
        }
        ensure!(
            !full_inventory || current_inventory == locked_relations,
            "PostgreSQL relation inventory changed before configuration snapshot"
        );
        crate::cancel::check()?;
        let snapshot = read(rollback.connection)?;
        snapshot.fingerprint()?;
        ensure!(
            rollback.connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL snapshot is outside the apply transaction"
        );
        Ok(Self {
            rollback,
            snapshot,
            locked_relations,
            locked_catalogs,
            locked_private_relations,
        })
    }

    pub(crate) fn require_catalog_lockset(&self, expected: &[&str]) -> Result<()> {
        self.require_active()?;
        ensure!(
            self.locked_catalogs == expected.iter().map(|name| (*name).to_owned()).collect(),
            "PostgreSQL catalog mutation lacks its complete initial catalog lockset"
        );
        Ok(())
    }

    pub(crate) fn require_private_lockset(&self, expected: &[RelationName]) -> Result<()> {
        self.require_active()?;
        ensure!(
            self.locked_private_relations == expected.iter().cloned().collect(),
            "retained PostgreSQL generation lacks its complete initial relation locks"
        );
        Ok(())
    }

    pub fn snapshot(&self) -> &ConfigurationSnapshot {
        &self.snapshot
    }

    pub fn connection(&mut self) -> &mut PgConnection {
        self.rollback.connection
    }

    pub(crate) fn snapshot_connection(&mut self) -> (&ConfigurationSnapshot, &mut PgConnection) {
        (&self.snapshot, self.rollback.connection)
    }

    pub fn locked_relations(&self) -> &BTreeSet<String> {
        &self.locked_relations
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
        crate::cancel::check()?;
        self.require_active()?;
        let current = read(self.rollback.connection)?;
        self.require_active()?;
        ensure!(
            current.fingerprint()? == expected.fingerprint()?,
            "PostgreSQL configuration snapshot changed"
        );
        Ok(())
    }

    fn require_active(&self) -> Result<()> {
        ensure!(
            self.rollback.connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL apply transaction is failed, ended or undrained"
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
        let tags = self
            .rollback
            .connection
            .query_with_tags("COMMIT", &mut |_| Ok(()))?;
        ensure!(
            tags == ["COMMIT"]
                && self.rollback.connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL did not commit the apply transaction"
        );
        self.rollback.active = false;
        Ok(())
    }

    /// Explicit rehearsal completion. A destructor's best-effort rollback
    /// protects errors and cancellation, but is not proof of successful
    /// rehearsal. Return success only after verification and acknowledged
    /// ROLLBACK on the drained connection.
    pub(crate) fn rehearse(
        mut self,
        verify: impl FnOnce(&mut PgConnection, &ConfigurationSnapshot) -> Result<()>,
    ) -> Result<()> {
        crate::cancel::check()?;
        self.require_active()?;
        verify(self.rollback.connection, &self.snapshot)?;
        crate::cancel::check()?;
        self.require_active()?;
        let tags = self
            .rollback
            .connection
            .query_with_tags("ROLLBACK", &mut |_| Ok(()))?;
        ensure!(
            acknowledged_rollback(&tags, self.rollback.connection.transaction_status()),
            "PostgreSQL did not acknowledge rehearsal rollback"
        );
        self.rollback.active = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;

    #[test]
    fn rehearsal_completion_requires_exact_rollback_tag_and_idle() {
        let rolled_back = vec!["ROLLBACK".to_owned()];
        assert!(acknowledged_rollback(
            &rolled_back,
            Some(TransactionStatus::Idle)
        ));
        assert!(!acknowledged_rollback(&[], Some(TransactionStatus::Idle)));
        assert!(!acknowledged_rollback(
            &["COMMIT".to_owned()],
            Some(TransactionStatus::Idle)
        ));
        assert!(!acknowledged_rollback(
            &rolled_back,
            Some(TransactionStatus::InTransaction)
        ));
        assert!(!acknowledged_rollback(&rolled_back, None));
    }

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
