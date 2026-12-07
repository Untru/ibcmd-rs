//! The export of an infobase on PostgreSQL (`--dbms=PostgreSQL`, #369): the
//! rows of its `config` table, with a completed import stage of
//! `configsave` folded in as for a file infobase, become the offline rows
//! every read of the export answers from.
//!
//! The tables are the SQL Server ones under lower-case names (8.5.1.1529
//! `infobase create --dbms=PostgreSQL`): `config`, `configsave`, columns
//! `filename` (1C's `mvarchar`), `creation`, `modified`, `attributes`,
//! `datasize`, `binarydata` (`bytea`), `partno`; the stored bytes are the
//! same raw-deflate rows.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail, ensure};

use super::offline_rows::OfflineRows;
use crate::sql::postgres::{PgClient, PgConnection, PgTarget, TransactionStatus, decode_bytea};

mod extension_base;
mod extension_update;
pub use extension_update::{PostgresExtensionPropertyWriter, mutate_postgres_active_extension};

/// A single export operation's retained PostgreSQL rows. Clones share the same
/// single-use slot; neither a target key nor credentials enter shared state.
#[derive(Clone)]
pub struct PostgresExportSnapshot {
    rows: Arc<Mutex<Option<Arc<OfflineRows>>>>,
}

impl std::fmt::Debug for PostgresExportSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PostgresExportSnapshot")
            .finish_non_exhaustive()
    }
}

impl PostgresExportSnapshot {
    fn new(rows: Arc<OfflineRows>) -> Self {
        Self {
            rows: Arc::new(Mutex::new(Some(rows))),
        }
    }

    fn take_rows(&self) -> Result<Option<Arc<OfflineRows>>> {
        Ok(self
            .rows
            .lock()
            .map_err(|_| anyhow::anyhow!("PostgreSQL snapshot lock is poisoned"))?
            .take())
    }

    /// Move the snapshot out of a resolved connection before export preflight.
    /// All connection clones then lose access, including when preflight fails.
    #[doc(hidden)]
    pub fn transfer(&self) -> Result<Option<Self>> {
        Ok(self.take_rows()?.map(Self::new))
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub fn synthetic(label: &[u8]) -> Self {
        Self::new(Arc::new(OfflineRows::from_memory([(
            "root".to_owned(),
            Arc::new(label.to_vec()),
        )])))
    }
}

/// Read one snapshot for this probe and retain it only in its returned carrier.
pub(super) fn load_for_probe(
    target: &PgTarget,
) -> Result<(Arc<OfflineRows>, PostgresExportSnapshot)> {
    let rows = Arc::new(load(target, false)?);
    let snapshot = PostgresExportSnapshot::new(Arc::clone(&rows));
    Ok((rows, snapshot))
}

/// Consume this export's snapshot once, or read a fresh one when it had no probe.
pub(super) fn load_published(
    target: &PgTarget,
    snapshot: Option<&PostgresExportSnapshot>,
) -> Result<Arc<OfflineRows>> {
    if let Some(snapshot) = snapshot {
        return snapshot
            .take_rows()?
            .context("PostgreSQL export snapshot already consumed");
    }
    Ok(Arc::new(load(target, false)?))
}

/// The configuration the database publishes, as offline rows; with
/// `stored_only` its `config` table alone (`config save --db`).
pub(crate) fn load(target: &PgTarget, stored_only: bool) -> Result<OfflineRows> {
    Ok(load_snapshot(target, stored_only, false)?.0)
}

/// Preserve the actual Config inventory for save's unfinished-operation gate,
/// including when a completed stage changes the published row inventory.
pub(super) fn load_with_stored_names(
    target: &PgTarget,
    stored_only: bool,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    load_snapshot(target, stored_only, false)
}

/// The declaration inventory is read only from a settled active generation,
/// with the same ordinary-relation admission and certified held receipts.
pub(super) fn load_settled_main(target: &PgTarget) -> Result<(OfflineRows, BTreeSet<String>)> {
    load_snapshot(target, false, true)
}

fn load_snapshot(
    target: &PgTarget,
    stored_only: bool,
    require_settled: bool,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    protected_snapshot(target, stored_only, |connection| {
        read_published(connection, stored_only, require_settled)
    })
}

/// Metadata check must see both raw preparations before deciding the
/// effective generation, using the same certified ordinary transaction.
pub(super) fn load_checked_main_tables(
    target: &PgTarget,
) -> Result<super::config_check::MainTables> {
    protected_snapshot(target, false, |connection| {
        Ok((
            read_table(connection, "config")?,
            read_table(connection, "configsave")?,
        ))
    })
}

fn protected_snapshot<T>(
    target: &PgTarget,
    stored_only: bool,
    read: impl FnOnce(&mut PgConnection) -> Result<T>,
) -> Result<T> {
    let scope = if stored_only {
        MetadataReadScope::StoredMain
    } else {
        MetadataReadScope::EffectiveMain
    };
    protected_metadata_snapshot(target, scope, read)
}

#[derive(Clone, Copy)]
enum MetadataReadScope {
    StoredMain,
    EffectiveMain,
    ExtensionRegistry,
    ActiveExtension,
}

impl MetadataReadScope {
    fn names(self) -> &'static [&'static str] {
        use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as Layout;
        match self {
            Self::StoredMain => Layout::POSTGRES_STORED_MAIN_RELATIONS,
            Self::EffectiveMain => Layout::POSTGRES_EFFECTIVE_MAIN_RELATIONS,
            Self::ExtensionRegistry => Layout::POSTGRES_REGISTRY_RELATIONS,
            Self::ActiveExtension => Layout::POSTGRES_ACTIVE_RELATIONS,
        }
    }
}

/// Read-only cursor tied to one certified ordinary metadata snapshot.
#[doc(hidden)]
pub struct PostgresMetadataReader<'a> {
    connection: &'a mut PgConnection,
    scope: MetadataReadScope,
}

impl PostgresMetadataReader<'_> {
    /// Each SELECT must produce its exact completion and delivered row count.
    pub fn select(
        &mut self,
        sql: &str,
        each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
    ) -> Result<()> {
        ensure!(
            sql.starts_with(HeldCommand::SELECT_PREFIX),
            "metadata reader only admits SELECT queries"
        );
        held_query(self.connection, HeldCommand::Select, sql, each)
    }

    /// The selected base reference graph is only admitted with the ordinary
    /// main relations and active extension graph held in this same snapshot.
    pub fn extension_base_provider(&mut self) -> Result<super::extension::BaseIndexProvider> {
        let held = matches!(self.scope, MetadataReadScope::ActiveExtension);
        ensure!(held, "extension base is not held by this metadata reader");
        extension_base::capture(self)
    }

    /// Bind complete active main sources to the very same certified ordinary
    /// snapshot used for the extension registry, with no second connection.
    pub fn settled_extension_main(&mut self) -> Result<super::config_check::CheckedRows> {
        let held = matches!(self.scope, MetadataReadScope::ActiveExtension);
        ensure!(
            held,
            "extension main configuration is not held by this metadata reader"
        );
        super::config_check::checked_settled((
            read_table(self.connection, "config")?,
            read_table(self.connection, "configsave")?,
        ))
    }
}

#[doc(hidden)]
pub fn read_postgres_extension_registry<T>(
    target: &PgTarget,
    read: impl FnOnce(&mut PostgresMetadataReader<'_>) -> Result<T>,
) -> Result<T> {
    protected_metadata_snapshot(target, MetadataReadScope::ExtensionRegistry, |connection| {
        read(&mut PostgresMetadataReader {
            connection,
            scope: MetadataReadScope::ExtensionRegistry,
        })
    })
}

/// The settled active graph and every guard relation must share the same
/// admitted, held read-only snapshot as the registry.
#[doc(hidden)]
pub fn read_postgres_active_extension<T>(
    target: &PgTarget,
    read: impl FnOnce(&mut PostgresMetadataReader<'_>) -> Result<T>,
) -> Result<T> {
    protected_metadata_snapshot(target, MetadataReadScope::ActiveExtension, |connection| {
        read(&mut PostgresMetadataReader {
            connection,
            scope: MetadataReadScope::ActiveExtension,
        })
    })
}

/// Ordinary metadata custody for the existing-local extension stage executor.
/// This reader only acquires/recertifies held relation identities; the caller
/// owns the fixed ConfigCASSave DML, explicit completion and rollback.
#[doc(hidden)]
pub struct PostgresExtensionStageScope<'a> {
    connection: &'a mut PgConnection,
    admitted: BTreeMap<String, u32>,
    marker: crate::sql::postgres::TransactionMarker,
}

impl<'a> PostgresExtensionStageScope<'a> {
    pub fn begin(connection: &'a mut PgConnection) -> Result<Self> {
        crate::cancel::check()?;
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL extension stage connection is not idle"
        );
        let scope = MetadataReadScope::ActiveExtension;
        let admitted = configuration_relations(connection, scope, TransactionStatus::Idle)?;
        let tags = connection.query_with_tags(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ WRITE",
            &mut |_| bail!("unexpected extension stage BEGIN row"),
        )?;
        ensure!(
            tags == ["BEGIN"]
                && connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL extension stage transaction not established"
        );
        let marker = connection
            .transaction_marker()
            .context("missing extension stage transaction identity")?;
        protect_configuration_reads(connection, scope, &admitted, true)?;
        ensure!(
            connection.transaction_marker() == Some(marker),
            "extension stage transaction changed while locking"
        );
        Ok(Self {
            connection,
            admitted,
            marker,
        })
    }

    pub fn connection(&mut self) -> Result<&mut PgConnection> {
        require_held_snapshot(self.connection)?;
        ensure!(
            self.connection.transaction_marker() == Some(self.marker),
            "PostgreSQL extension stage transaction changed"
        );
        Ok(&mut *self.connection)
    }

    pub fn read<T>(
        &mut self,
        read: impl FnOnce(&mut PostgresMetadataReader<'_>) -> Result<T>,
    ) -> Result<T> {
        let scope = MetadataReadScope::ActiveExtension;
        self.connection()?;
        ensure!(
            configuration_relations(self.connection, scope, TransactionStatus::InTransaction)?
                == self.admitted,
            "PostgreSQL extension stage relation identity changed"
        );
        let result = read(&mut PostgresMetadataReader {
            connection: self.connection,
            scope,
        })?;
        self.connection()?;
        Ok(result)
    }
}

fn protected_metadata_snapshot<T>(
    target: &PgTarget,
    scope: MetadataReadScope,
    read: impl FnOnce(&mut PgConnection) -> Result<T>,
) -> Result<T> {
    PgClient::new(target.clone()).with_session(|connection| {
        let result: Result<_> = (|| {
            crate::cancel::check()?;
            ensure!(
                connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL configuration snapshot session is not idle"
            );
            // Reject existing views, inherited/partitioned relations and
            // row filtering before LOCK can touch their other relations.
            // This observation is outside BEGIN, so the actual MVCC snapshot
            // is still acquired only after the ONLY locks.
            let admitted = configuration_relations(connection, scope, TransactionStatus::Idle)?;
            let tags = connection.query_with_tags(
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
                &mut |_| bail!("unexpected PostgreSQL snapshot BEGIN row"),
            )?;
            ensure!(
                tags == ["BEGIN"]
                    && connection.transaction_status() == Some(TransactionStatus::InTransaction),
                "PostgreSQL configuration snapshot not established"
            );
            let marker = connection.transaction_marker().context("missing PostgreSQL snapshot identity")?;
            // CONFIG, the CONFIGSAVE census and its lazy payload must belong to
            // the same generation, even when an import/apply commits meanwhile.
            protect_configuration_reads(connection, scope, &admitted,false)?;
            let rows = read(connection)?;
            require_held_snapshot(connection)?;
            crate::cancel::check()?;
            ensure!(connection.transaction_marker() == Some(marker), "PostgreSQL configuration snapshot replaced");
            // PostgreSQL can acknowledge COMMIT with a ROLLBACK tag and no
            // error response. Idle alone does not certify the captured rows.
            let tags = connection.query_with_tags("COMMIT", &mut |_| bail!("unexpected PostgreSQL snapshot COMMIT row"))?;
            ensure!(
                tags == ["COMMIT"]
                    && connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL configuration snapshot completion not confirmed"
            );
            Ok(rows)
        })();
        if result.is_err() {
            match connection.transaction_status() {
                Some(TransactionStatus::Idle) => {}
                Some(TransactionStatus::InTransaction | TransactionStatus::FailedTransaction) => {
                    let rollback = connection.query_with_tags("ROLLBACK", &mut |_| bail!("unexpected PostgreSQL snapshot ROLLBACK row"));
                    if !rollback.as_ref().is_ok_and(|tags| tags == &["ROLLBACK"])
                        || connection.transaction_status() != Some(TransactionStatus::Idle)
                    {
                        connection.disconnect();
                        return result.context("PostgreSQL configuration snapshot rollback not confirmed; session closed");
                    }
                }
                // A command not fully drained cannot safely accept another one.
                // Closing the session releases the read transaction and locks.
                None => connection.disconnect(),
            }
        }
        result
    })
}

fn require_held_snapshot(connection: &PgConnection) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "PostgreSQL configuration snapshot lost"
    );
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum HeldCommand {
    Set,
    LockTable,
    Select,
    UpdateOne,
}

impl HeldCommand {
    // Fixed SQL wire command token, not a metadata-object name.
    const SELECT_PREFIX: &'static str = "SELECT ";

    fn completed(self, tags: &[String], rows: u64) -> bool {
        match self {
            Self::Set => rows == 0 && tags == ["SET"],
            Self::LockTable => rows == 0 && tags == ["LOCK TABLE"],
            Self::Select => tags == [format!("SELECT {rows}")],
            Self::UpdateOne => rows == 0 && tags == ["UPDATE 1"],
        }
    }
}

fn held_query(
    connection: &mut PgConnection,
    command: HeldCommand,
    statement: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    certified_query(
        connection,
        TransactionStatus::InTransaction,
        command,
        statement,
        each,
    )
}

fn certified_query(
    connection: &mut PgConnection,
    state: TransactionStatus,
    command: HeldCommand,
    statement: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    crate::cancel::check()?;
    ensure!(
        connection.transaction_status() == Some(state),
        "PostgreSQL configuration snapshot lost"
    );
    let marker = connection.transaction_marker();
    ensure!(
        marker.is_some() == (state == TransactionStatus::InTransaction),
        "invalid PostgreSQL snapshot identity"
    );
    let mut rows = 0u64;
    let tags = connection.query_with_tags(statement, &mut |row| {
        crate::cancel::check()?;
        rows = rows
            .checked_add(1)
            .context("PostgreSQL configuration query row count overflow")?;
        each(row)
    })?;
    // Every statement here is one known command. ReadyForQuery describes
    // the transaction state, not completion of the command or its row set.
    ensure!(
        command.completed(&tags, rows)
            && connection.transaction_status() == Some(state)
            && connection.transaction_marker() == marker,
        "PostgreSQL configuration query completion not confirmed ({command:?}, {rows} delivered rows)"
    );
    crate::cancel::check()?;
    Ok(())
}

/// Inspect the named local relations without resolving a view's underlying
/// query. Carry their catalog identities across acquisition of the locks.
fn configuration_relations(
    connection: &mut PgConnection,
    scope: MetadataReadScope,
    state: TransactionStatus,
) -> Result<BTreeMap<String, u32>> {
    // This is the backend's fixed relation scope, not a metadata object-name
    // rule. Derive the catalog predicate and validation from one set.
    let expected = scope.names();
    let names = format!("('{}')", expected.join("','"));
    let statement = format!(
        "SELECT c.relname::pg_catalog.text, c.oid::pg_catalog.text, (c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhparent=c.oid OR i.inhrelid=c.oid)) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relname IN {names} ORDER BY c.relname"
    );
    let mut admitted = BTreeMap::new();
    certified_query(
        connection,
        state,
        HeldCommand::Select,
        &statement,
        &mut |row| {
            ensure!(
                row.len() == 3,
                "invalid PostgreSQL configuration relation census"
            );
            let name = text(&row, 0)?;
            ensure!(
                expected.contains(&name.as_str()),
                "unexpected PostgreSQL configuration relation"
            );
            let oid = text(&row, 1)?
                .parse::<u32>()
                .context("invalid PostgreSQL relation identity")?;
            ensure!(
                oid != 0 && row[2].as_deref() == Some(b"t"),
                "configuration read requires ordinary, unfiltered main configuration tables"
            );
            ensure!(
                !admitted.values().any(|existing| *existing == oid),
                "duplicate PostgreSQL configuration relation identity"
            );
            ensure!(
                admitted.insert(name, oid).is_none(),
                "duplicate PostgreSQL configuration relation"
            );
            Ok(())
        },
    )?;
    ensure!(
        admitted.len() == expected.len(),
        "missing PostgreSQL configuration relation"
    );
    Ok(admitted)
}

/// Shared admission for the main configuration readers. Called inside a
/// read-only repeatable-read transaction, before its first MVCC read.
/// Stored-only save neither reads nor locks ConfigSave.
fn protect_configuration_reads(
    connection: &mut PgConnection,
    scope: MetadataReadScope,
    admitted: &BTreeMap<String, u32>,
    writing: bool,
) -> Result<()> {
    if writing {
        protect_configuration_relations_with_setting(
            connection,
            scope,
            admitted,
            "ACCESS EXCLUSIVE MODE NOWAIT",
            "SET LOCAL DateStyle='ISO,YMD'",
        )
    } else {
        protect_configuration_relations(connection, scope, admitted, "ACCESS SHARE MODE")
    }
}

fn protect_configuration_relations(
    connection: &mut PgConnection,
    scope: MetadataReadScope,
    admitted: &BTreeMap<String, u32>,
    lock_mode: &str,
) -> Result<()> {
    protect_configuration_relations_with_setting(
        connection,
        scope,
        admitted,
        lock_mode,
        "SET LOCAL row_security=off",
    )
}

fn protect_configuration_relations_with_setting(
    connection: &mut PgConnection,
    scope: MetadataReadScope,
    admitted: &BTreeMap<String, u32>,
    lock_mode: &str,
    setting: &str,
) -> Result<()> {
    held_query(
        connection,
        HeldCommand::Set,
        "SET LOCAL search_path=pg_catalog,public",
        &mut |_| Ok(()),
    )?;
    held_query(connection, HeldCommand::Set, setting, &mut |_| Ok(()))?;
    let tables = scope
        .names()
        .iter()
        .map(|name| format!("ONLY public.{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    // A repeatable read alone cannot protect a table first accessed after a
    // concurrent TRUNCATE. Hold the selected relations before inspecting them.
    held_query(
        connection,
        HeldCommand::LockTable,
        &format!("LOCK TABLE {tables} IN {lock_mode}"),
        &mut |_| Ok(()),
    )?;
    let current = configuration_relations(connection, scope, TransactionStatus::InTransaction)?;
    ensure!(
        &current == admitted,
        "PostgreSQL configuration relation identity changed before locked read"
    );
    Ok(())
}

fn read_published(
    connection: &mut PgConnection,
    stored_only: bool,
    require_settled: bool,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    let config = read_table(connection, "config")?;
    let stored_names = config.keys().cloned().collect();
    if stored_only {
        return Ok((
            OfflineRows::from_memory(
                config
                    .into_iter()
                    .map(|(name, bytes)| (name, Arc::new(bytes))),
            ),
            stored_names,
        ));
    }
    let mut saved_names = BTreeSet::new();
    held_query(
        connection,
        HeldCommand::Select,
        "SELECT DISTINCT filename::text FROM ONLY public.configsave",
        &mut |row| {
            ensure!(row.len() == 1, "invalid PostgreSQL staged-name census row");
            let name = text(&row, 0)?;
            ensure!(
                !name.is_empty() && !name.contains('\0'),
                "invalid PostgreSQL staged-name census"
            );
            ensure!(
                saved_names.insert(name),
                "duplicate PostgreSQL staged-name census entry"
            );
            Ok(())
        },
    )?;
    ensure!(
        !require_settled || saved_names.is_empty(),
        "prepared main configuration is not admitted for separator inventory"
    );
    let genuinely_empty = config.is_empty() && saved_names.is_empty();
    let rows = super::file_infobase::publish(config, &saved_names, || {
        let staged = read_table(connection, "configsave")?;
        ensure!(
            staged.keys().eq(saved_names.iter()),
            "PostgreSQL staged payload differs from its held name census"
        );
        Ok(staged)
    })?;
    let rows = if genuinely_empty {
        rows.with_empty_postgres_main()
    } else {
        rows
    };
    Ok((rows, stored_names))
}

/// Every row of `table`, its parts joined.
fn read_table(connection: &mut PgConnection, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    struct LogicalParts {
        declared: u64,
        received: u64,
        parts: BTreeMap<u32, Vec<u8>>,
    }
    let mut rows = BTreeMap::<String, LogicalParts>::new();
    held_query(
        connection,
        HeldCommand::Select,
        &format!(
            "SELECT filename::text, partno, encode(binarydata, 'hex'), datasize, octet_length(binarydata) FROM ONLY public.{table}"
        ),
        &mut |row| {
            ensure!(row.len() == 5, "{table}: invalid physical part column count");
            let name = text(&row, 0)?;
            ensure!(!name.is_empty() && !name.contains('\0'), "{table}: invalid row name");
            let part: u32 = text(&row, 1)?
                .parse()
                .with_context(|| format!("{table}: part number of {name}"))?;
            let value = row[2].as_deref().context("NULL PostgreSQL BinaryData")?;
            let binary = decode_bytea(value)?;
            let declared: u64 = text(&row, 3)?.parse().context("invalid PostgreSQL DataSize")?;
            let physical: u64 = text(&row, 4)?.parse().context("invalid PostgreSQL octet length")?;
            ensure!(u64::try_from(binary.len())? == physical, "{table}: physical byte length differs for {name} part {part}");
            let entry = rows.entry(name.clone()).or_insert_with(|| LogicalParts { declared, received: 0, parts: BTreeMap::new() });
            ensure!(entry.declared == declared, "{table}: inconsistent declared total for {name}");
            ensure!(!entry.parts.contains_key(&part), "{table}: duplicate physical part for {name} part {part}");
            entry.received = entry.received.checked_add(physical).context("PostgreSQL logical row size overflow")?;
            ensure!(entry.received <= entry.declared, "{table}: payload exceeds declared total for {name}");
            entry.parts.insert(part, binary);
            Ok(())
        },
    )
    .with_context(|| format!("failed to read the {table} table"))?;
    let mut assembled = BTreeMap::new();
    for (name, row) in rows {
        crate::cancel::check()?;
        ensure!(
            row.received == row.declared,
            "{table}: incomplete declared total for {name} ({}/{})",
            row.received,
            row.declared
        );
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(usize::try_from(row.received)?)
            .context("cannot allocate PostgreSQL logical row")?;
        for (expected, (part, data)) in row.parts.into_iter().enumerate() {
            crate::cancel::check()?;
            ensure!(
                u32::try_from(expected)? == part,
                "{table}: missing physical part {expected} for {name} (found {part})"
            );
            bytes.extend(data);
        }
        assembled.insert(name, bytes);
    }
    Ok(assembled)
}

fn text(row: &[Option<Vec<u8>>], column: usize) -> Result<String> {
    match row.get(column) {
        Some(Some(value)) => Ok(String::from_utf8(value.clone())?),
        Some(None) => bail!("NULL in column {column}"),
        None => bail!("no column {column}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_publishes_the_rows_its_platform_probe_read() {
        let target = snapshot_isolation_target();
        let rows = Arc::new(OfflineRows::from_memory([(
            "root".to_owned(),
            Arc::new(b"probe".to_vec()),
        )]));
        let snapshot = PostgresExportSnapshot::new(Arc::clone(&rows));
        let transferred = snapshot.transfer().unwrap().unwrap();
        // The owned endpoint closes any connection: rows can only be the probe's.
        let published = load_published(&target, Some(&transferred)).unwrap();
        assert!(Arc::ptr_eq(&published, &rows));
        assert!(snapshot.take_rows().unwrap().is_none());
        assert!(load_published(&target, Some(&transferred)).is_err());
    }
    struct RefusingTarget {
        target: PgTarget,
        stop: Arc<std::sync::atomic::AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl std::ops::Deref for RefusingTarget {
        type Target = PgTarget;
        fn deref(&self) -> &PgTarget {
            &self.target
        }
    }

    impl Drop for RefusingTarget {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(worker) = self.worker.take() {
                worker.join().unwrap();
            }
        }
    }

    fn snapshot_isolation_target() -> RefusingTarget {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        // Releasing an ephemeral listener before connect can self-connect
        // on Windows when the client is assigned that same local port. Keep
        // ownership until the test ends, refusing every accepted connection.
        let worker = std::thread::spawn(move || {
            while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.shutdown(std::net::Shutdown::Both);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    Err(error) => panic!("owned rejecting listener failed: {error}"),
                }
            }
        });
        RefusingTarget {
            target: PgTarget::new(&address.to_string(), "isolated", None, None).unwrap(),
            stop,
            worker: Some(worker),
        }
    }

    fn snapshot_isolation_rows(label: &[u8]) -> Arc<OfflineRows> {
        Arc::new(OfflineRows::from_memory([(
            "root".to_owned(),
            Arc::new(label.to_vec()),
        )]))
    }

    #[test]
    fn snapshot_isolation_explicit_export_cannot_reuse_another_commands_probe() {
        let target = snapshot_isolation_target();
        let previous = snapshot_isolation_rows(b"previous command");
        let previous = PostgresExportSnapshot::new(previous);
        assert!(
            load_published(&target, None).is_err(),
            "an explicit-platform command must read its own database snapshot"
        );
        assert!(previous.take_rows().unwrap().is_some());
    }

    #[test]
    fn snapshot_isolation_failed_probe_cannot_publish_previous_rows() {
        let target = snapshot_isolation_target();
        let previous = snapshot_isolation_rows(b"previous command");
        let previous = PostgresExportSnapshot::new(previous);
        assert!(load_for_probe(&target).is_err());
        assert!(
            load_published(&target, None).is_err(),
            "a failed probe must not leave a previous command's rows eligible"
        );
        assert!(previous.take_rows().unwrap().is_some());
    }

    #[test]
    fn snapshot_isolation_two_pending_probes_keep_their_own_rows() {
        let first_target = snapshot_isolation_target();
        let mut second_target = first_target.clone();
        second_target.password = Some("different synthetic login".into());
        let first = snapshot_isolation_rows(b"first command");
        let second = snapshot_isolation_rows(b"second command");
        let first_snapshot = PostgresExportSnapshot::new(Arc::clone(&first));
        let second_snapshot = PostgresExportSnapshot::new(Arc::clone(&second));
        let published = load_published(&first_target, Some(&first_snapshot)).unwrap();
        assert!(
            Arc::ptr_eq(&published, &first),
            "a different pending operation must not replace the first snapshot"
        );
        let published = load_published(&second_target, Some(&second_snapshot)).unwrap();
        assert!(Arc::ptr_eq(&published, &second));
    }

    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn postgres_snapshot_transfer_keeps_one_database_transaction_and_same_rows() {
        let (ok, queries) = capture(false, false, true);
        assert!(ok);
        assert_eq!(queries.len(), 10);
        assert!(queries[0].starts_with("SELECT c.relname::pg_catalog.text"));
        assert_eq!(
            queries.get(1).map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries[2], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[3], "SET LOCAL row_security=off");
        assert_eq!(
            queries[4],
            "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE"
        );
        assert_eq!(queries[5], queries[0]);
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
    }

    #[test]
    fn postgres_snapshot_clones_consume_one_slot_and_debug_hides_payloads() {
        let snapshot = PostgresExportSnapshot::synthetic(b"synthetic private row");
        assert!(!format!("{snapshot:?}").contains("synthetic private row"));
        let clone = snapshot.clone();
        let transferred = snapshot.transfer().unwrap().unwrap();
        assert!(clone.transfer().unwrap().is_none());
        assert!(transferred.take_rows().unwrap().is_some());
        assert!(transferred.take_rows().unwrap().is_none());
    }

    fn message(stream: &mut TcpStream, tag: u8, body: &[u8]) {
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&((body.len() + 4) as u32).to_be_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }

    fn data_row(stream: &mut TcpStream, columns: &[&[u8]]) {
        let mut body = (columns.len() as u16).to_be_bytes().to_vec();
        for column in columns {
            body.extend_from_slice(&(column.len() as u32).to_be_bytes());
            body.extend_from_slice(column);
        }
        message(stream, b'D', &body);
    }

    fn capture(stored_only: bool, fail_config: bool, retain_snapshot: bool) -> (bool, Vec<String>) {
        capture_mode(stored_only, fail_config, retain_snapshot, false)
    }

    fn capture_mode(
        stored_only: bool,
        fail_config: bool,
        retain_snapshot: bool,
        save: bool,
    ) -> (bool, Vec<String>) {
        capture_with_admission(stored_only, fail_config, retain_snapshot, save, true)
    }

    fn capture_with_admission(
        stored_only: bool,
        fail_config: bool,
        retain_snapshot: bool,
        save: bool,
        admitted: bool,
    ) -> (bool, Vec<String>) {
        capture_with_completion(
            stored_only,
            fail_config,
            retain_snapshot,
            save,
            admitted,
            Completion::Normal,
        )
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Completion {
        Normal,
        BeginIdle,
        ConfigReadIdle,
        CommitRolledBack,
        SetMissing,
        SecondSetMismatch,
        LockMismatch,
        CatalogCountMismatch,
        PreflightCountMismatch,
        CatalogIdentityChanged,
        ConfigCountMismatch,
        SavedCensusMissing,
        SavedPartsCountMismatch,
        SettledEmpty,
        SettledPending,
    }

    fn capture_with_completion(
        stored_only: bool,
        fail_config: bool,
        retain_snapshot: bool,
        save: bool,
        admitted: bool,
        completion: Completion,
    ) -> (bool, Vec<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut length = [0; 4];
            stream.read_exact(&mut length).unwrap();
            let mut startup = vec![0; u32::from_be_bytes(length) as usize - 4];
            stream.read_exact(&mut startup).unwrap();
            message(&mut stream, b'R', &0u32.to_be_bytes());
            message(&mut stream, b'Z', b"I");
            let mut queries = Vec::new();
            loop {
                let mut header = [0; 5];
                stream.read_exact(&mut header).unwrap();
                let mut body =
                    vec![0; u32::from_be_bytes(header[1..].try_into().unwrap()) as usize - 4];
                stream.read_exact(&mut body).unwrap();
                if header[0] == b'X' {
                    break;
                }
                assert_eq!(header[0], b'Q');
                let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
                let config_read = query.starts_with("SELECT filename")
                    && query.ends_with("FROM ONLY public.config");
                let census = query.starts_with("SELECT c.relname::pg_catalog.text");
                let preflight = census && queries.is_empty();
                if config_read && fail_config {
                    message(&mut stream, b'E', b"SERROR\0Msynthetic read failure\0\0");
                    message(&mut stream, b'Z', b"E");
                } else {
                    if census {
                        let identity: &[u8] =
                            if !preflight && completion == Completion::CatalogIdentityChanged {
                                b"102"
                            } else {
                                b"100"
                            };
                        let ordinary = if admitted { b"t" } else { b"f" };
                        data_row(&mut stream, &[b"config", identity, ordinary]);
                        if !stored_only {
                            data_row(&mut stream, &[b"configsave", b"101", ordinary]);
                        }
                    } else if query.starts_with("SELECT DISTINCT") {
                        if completion != Completion::SettledEmpty {
                            data_row(&mut stream, &[b"versions"]);
                        }
                    } else if query.ends_with("FROM ONLY public.configsave") {
                        // An invalid inventory still exercises the lazy payload read;
                        // publication safely falls back to the stored configuration.
                        data_row(&mut stream, &[b"versions", b"0", b"00", b"1", b"1"]);
                    }
                    let (tag, status): (&[u8], &[u8]) = match query.as_str() {
                        "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY" => (
                            b"BEGIN\0",
                            if completion == Completion::BeginIdle {
                                b"I"
                            } else {
                                b"T"
                            },
                        ),
                        "COMMIT" if completion == Completion::CommitRolledBack => {
                            (b"ROLLBACK\0", b"I")
                        }
                        "COMMIT" => (b"COMMIT\0", b"I"),
                        "ROLLBACK" => (b"ROLLBACK\0", b"I"),
                        _ if query.starts_with("SET LOCAL ") => (b"SET\0", b"T"),
                        _ if query.starts_with("LOCK TABLE ") => (b"LOCK TABLE\0", b"T"),
                        _ if census => (
                            if stored_only {
                                b"SELECT 1\0"
                            } else {
                                b"SELECT 2\0"
                            },
                            if preflight { b"I" } else { b"T" },
                        ),
                        _ if config_read => (
                            b"SELECT 0\0",
                            if completion == Completion::ConfigReadIdle {
                                b"I"
                            } else {
                                b"T"
                            },
                        ),
                        _ if query.starts_with("SELECT DISTINCT")
                            && completion == Completion::SettledEmpty =>
                        {
                            (b"SELECT 0\0", b"T")
                        }
                        _ => (b"SELECT 1\0", b"T"),
                    };
                    let receipt = match (completion, query.as_str()) {
                        (Completion::SetMissing, "SET LOCAL search_path=pg_catalog,public") => None,
                        (Completion::SecondSetMismatch, "SET LOCAL row_security=off") => {
                            Some(b"SELECT 0\0".as_slice())
                        }
                        (Completion::LockMismatch, query) if query.starts_with("LOCK TABLE ") => {
                            Some(b"SET\0".as_slice())
                        }
                        (Completion::CatalogCountMismatch, _) if census && !preflight => {
                            Some(b"SELECT 0\0".as_slice())
                        }
                        (Completion::PreflightCountMismatch, _) if preflight => {
                            Some(b"SELECT 0\0".as_slice())
                        }
                        (Completion::ConfigCountMismatch, _) if config_read => {
                            Some(b"SELECT 1\0".as_slice())
                        }
                        (Completion::SavedCensusMissing, query)
                            if query.starts_with("SELECT DISTINCT") =>
                        {
                            None
                        }
                        (Completion::SavedPartsCountMismatch, query)
                            if query.starts_with("SELECT filename")
                                && query.ends_with("FROM ONLY public.configsave") =>
                        {
                            Some(b"SELECT 0\0".as_slice())
                        }
                        _ => Some(tag),
                    };
                    if let Some(tag) = receipt {
                        message(&mut stream, b'C', tag);
                    }
                    message(&mut stream, b'Z', status);
                }
                queries.push(query);
            }
            queries
        });
        let target = PgTarget::new(&address.to_string(), "synthetic", None, None).unwrap();
        let ok = if retain_snapshot {
            (|| -> Result<()> {
                let (rows, snapshot) = load_for_probe(&target)?;
                let clone = snapshot.clone();
                let transferred = snapshot.transfer()?.unwrap();
                assert!(clone.transfer()?.is_none());
                let published = load_published(&target, Some(&transferred))?;
                assert!(Arc::ptr_eq(&published, &rows));
                assert!(transferred.take_rows()?.is_none());
                Ok(())
            })()
            .is_ok()
        } else if matches!(
            completion,
            Completion::SettledEmpty | Completion::SettledPending
        ) {
            load_settled_main(&target).is_ok()
        } else if save {
            load_with_stored_names(&target, stored_only).is_ok()
        } else {
            load(&target, stored_only).is_ok()
        };
        (ok, server.join().unwrap())
    }

    #[test]
    fn postgres_settled_metadata_refuses_preparation_before_reading_saved_payload() {
        for (completion, expected, final_command) in [
            (Completion::SettledEmpty, true, "COMMIT"),
            (Completion::SettledPending, false, "ROLLBACK"),
        ] {
            let (ok, queries) =
                capture_with_completion(false, false, false, false, true, completion);
            assert_eq!(ok, expected);
            assert!(
                queries
                    .iter()
                    .any(|q| q == "SELECT DISTINCT filename::text FROM ONLY public.configsave")
            );
            assert!(
                !queries.iter().any(|q| q.starts_with("SELECT filename")
                    && q.ends_with("FROM ONLY public.configsave"))
            );
            assert_eq!(queries.last().map(String::as_str), Some(final_command));
        }
    }

    #[test]
    fn postgres_export_uses_one_read_only_repeatable_read_snapshot() {
        let (ok, queries) = capture(false, false, false);
        assert!(ok);
        assert_eq!(
            queries.get(1).map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries[2], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[3], "SET LOCAL row_security=off");
        assert_eq!(
            queries[4],
            "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE"
        );
        assert!(queries[0].starts_with("SELECT c.relname::pg_catalog.text"));
        assert!(queries[0].contains("pg_catalog.pg_inherits"));
        assert_eq!(queries[5], queries[0]);
        assert!(queries[6].ends_with("FROM ONLY public.config"));
        assert_eq!(
            queries[7],
            "SELECT DISTINCT filename::text FROM ONLY public.configsave"
        );
        assert!(queries[8].ends_with("FROM ONLY public.configsave"));
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
        assert_eq!(queries.len(), 10);
    }

    #[test]
    fn postgres_save_locks_selected_inputs_before_its_snapshot_read() {
        for stored_only in [false, true] {
            let (ok, queries) = capture_mode(stored_only, false, false, true);
            assert!(ok);
            assert_eq!(
                queries[1],
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
            );
            let expected = if stored_only {
                "LOCK TABLE ONLY public.config IN ACCESS SHARE MODE"
            } else {
                "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE"
            };
            assert_eq!(queries[2], "SET LOCAL search_path=pg_catalog,public");
            assert_eq!(queries[3], "SET LOCAL row_security=off");
            assert_eq!(queries[4], expected);
            assert!(queries[0].contains(if stored_only {
                "IN ('config')"
            } else {
                "IN ('config','configsave')"
            }));
            if stored_only {
                assert!(!queries[0].contains("configsave"));
            }
            assert_eq!(queries[5], queries[0]);
            assert!(queries[6].ends_with("FROM ONLY public.config"));
            assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
            assert_eq!(queries.len(), if stored_only { 8 } else { 10 });
        }
    }

    #[test]
    fn postgres_save_read_failure_rolls_back_its_input_locks() {
        let (ok, queries) = capture_mode(false, true, false, true);
        assert!(!ok);
        assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
    }

    #[test]
    fn postgres_stored_only_still_uses_a_read_only_snapshot() {
        let (ok, queries) = capture(true, false, false);
        assert!(ok);
        assert_eq!(
            queries.get(1).map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
        assert_eq!(queries[2], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[3], "SET LOCAL row_security=off");
        assert_eq!(
            queries[4],
            "LOCK TABLE ONLY public.config IN ACCESS SHARE MODE"
        );
        assert!(queries[0].contains("IN ('config')"));
        assert!(!queries[0].contains("configsave"));
        assert_eq!(queries[5], queries[0]);
        assert!(queries[6].ends_with("FROM ONLY public.config"));
        assert_eq!(queries.len(), 8);
    }

    #[test]
    fn postgres_rejects_nonordinary_selected_tables_before_reading_data() {
        for stored_only in [false, true] {
            let (ok, queries) = capture_with_admission(stored_only, false, false, true, false);
            assert!(!ok);
            assert_eq!(queries.len(), 1);
            assert!(queries[0].starts_with("SELECT c.relname::pg_catalog.text"));
        }
    }

    #[test]
    fn postgres_read_failure_rolls_back_without_publishing() {
        let (ok, queries) = capture(false, true, false);
        assert!(!ok);
        assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
    }

    #[test]
    fn postgres_snapshot_requires_verified_begin() {
        let (ok, queries) =
            capture_with_completion(false, false, true, false, true, Completion::BeginIdle);
        assert!(
            !ok,
            "an idle response to BEGIN must not establish a snapshot"
        );
        assert_eq!(queries.len(), 2);
        assert_eq!(
            queries[1],
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
        );
    }

    #[test]
    fn postgres_snapshot_requires_verified_held_reads() {
        let (ok, queries) =
            capture_with_completion(false, false, true, false, true, Completion::ConfigReadIdle);
        assert!(
            !ok,
            "rows read without a held transaction must not be retained"
        );
        assert_eq!(queries.len(), 7);
        assert!(queries.last().unwrap().ends_with("FROM ONLY public.config"));
    }

    #[test]
    fn postgres_snapshot_requires_verified_commit() {
        for (stored_only, retain_snapshot, save) in [
            (false, true, false),
            (false, false, false),
            (true, false, true),
        ] {
            let (ok, queries) = capture_with_completion(
                stored_only,
                false,
                retain_snapshot,
                save,
                true,
                Completion::CommitRolledBack,
            );
            assert!(!ok, "ROLLBACK completion cannot certify an inventory");
            assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
        }
    }

    fn assert_statement_receipt_refused(completion: Completion, query_index: usize) {
        let (ok, queries) = capture_with_completion(false, false, true, false, true, completion);
        assert!(!ok, "{completion:?} must not certify an inventory");
        assert_eq!(
            queries.len(),
            query_index + 2,
            "{completion:?}: {queries:?}"
        );
        assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
    }

    #[test]
    fn postgres_statement_receipt_requires_first_set_completion() {
        assert_statement_receipt_refused(Completion::SetMissing, 2);
    }

    #[test]
    fn postgres_statement_receipt_requires_second_set_completion() {
        assert_statement_receipt_refused(Completion::SecondSetMismatch, 3);
    }

    #[test]
    fn postgres_statement_receipt_requires_lock_completion() {
        assert_statement_receipt_refused(Completion::LockMismatch, 4);
    }

    #[test]
    fn postgres_statement_receipt_requires_complete_catalog_read() {
        assert_statement_receipt_refused(Completion::CatalogCountMismatch, 5);
    }

    #[test]
    fn postgres_statement_receipt_requires_complete_preflight() {
        let (ok, queries) = capture_with_completion(
            false,
            false,
            true,
            false,
            true,
            Completion::PreflightCountMismatch,
        );
        assert!(!ok);
        assert_eq!(queries.len(), 1);
    }

    #[test]
    fn postgres_rejects_replaced_relation_before_payload_read() {
        assert_statement_receipt_refused(Completion::CatalogIdentityChanged, 5);
    }

    #[test]
    fn postgres_statement_receipt_requires_complete_active_read() {
        assert_statement_receipt_refused(Completion::ConfigCountMismatch, 6);
        let (ok, queries) = capture_with_completion(
            true,
            false,
            false,
            true,
            true,
            Completion::ConfigCountMismatch,
        );
        assert!(!ok, "stored-only save must reject an unconfirmed read");
        assert_eq!(queries.len(), 8);
        assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
    }

    #[test]
    fn postgres_statement_receipt_requires_complete_saved_census() {
        assert_statement_receipt_refused(Completion::SavedCensusMissing, 7);
    }

    #[test]
    fn postgres_statement_receipt_requires_complete_saved_read() {
        assert_statement_receipt_refused(Completion::SavedPartsCountMismatch, 8);
    }
}
