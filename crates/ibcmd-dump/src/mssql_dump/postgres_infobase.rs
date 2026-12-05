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
use crate::sql::postgres::{PgClient, PgConnection, PgTarget, decode_bytea};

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
    if let Some(snapshot) = snapshot
        && let Some(rows) = snapshot.take_rows()?
    {
        return Ok(rows);
    }
    Ok(Arc::new(load(target, false)?))
}

/// The configuration the database publishes, as offline rows; with
/// `stored_only` its `config` table alone (`config save --db`).
pub(crate) fn load(target: &PgTarget, stored_only: bool) -> Result<OfflineRows> {
    Ok(load_snapshot(target, stored_only)?.0)
}

/// Preserve the actual Config inventory for save's unfinished-operation gate,
/// including when a completed stage changes the published row inventory.
pub(super) fn load_with_stored_names(
    target: &PgTarget,
    stored_only: bool,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    load_snapshot(target, stored_only)
}

fn load_snapshot(target: &PgTarget, stored_only: bool) -> Result<(OfflineRows, BTreeSet<String>)> {
    PgClient::new(target.clone()).with_session(|connection| {
        connection.query(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            &mut |_| Ok(()),
        )?;
        // CONFIG, the CONFIGSAVE census and its lazy payload must belong to the
        // same database generation even when an import/apply commits meanwhile.
        let read = (|| {
            protect_configuration_reads(connection, stored_only)?;
            read_published(connection, stored_only)
        })();
        match read {
            Ok(rows) => {
                connection.query("COMMIT", &mut |_| Ok(()))?;
                Ok(rows)
            }
            Err(error) => {
                let _ = connection.query("ROLLBACK", &mut |_| Ok(()));
                Err(error)
            }
        }
    })
}

/// Shared admission for the main configuration readers. Called inside a
/// read-only repeatable-read transaction, before its first MVCC read.
/// Stored-only save neither reads nor locks ConfigSave.
pub(super) fn protect_configuration_reads(
    connection: &mut PgConnection,
    stored_only: bool,
) -> Result<()> {
    connection.query("SET LOCAL search_path=pg_catalog,public", &mut |_| Ok(()))?;
    connection.query("SET LOCAL row_security=off", &mut |_| Ok(()))?;
    let (tables, count, oids) = if stored_only {
        ("public.config", 1, "('public.config'::regclass)")
    } else {
        (
            "public.config, public.configsave",
            2,
            "('public.config'::regclass,'public.configsave'::regclass)",
        )
    };
    // A repeatable read alone cannot protect a table first accessed after a
    // concurrent TRUNCATE. Hold the selected relations before inspecting them.
    connection.query(
        &format!("LOCK TABLE {tables} IN ACCESS SHARE MODE"),
        &mut |_| Ok(()),
    )?;
    let mut ordinary = None;
    connection.query(
        &format!("SELECT count(*)={count} AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits WHERE inhparent IN {oids} OR inhrelid IN {oids}) FROM pg_catalog.pg_class WHERE oid IN {oids} AND relkind='r' AND NOT relrowsecurity"),
        &mut |row| {
            ensure!(ordinary.is_none(), "configuration table admission returned more than one result");
            let [Some(value)] = row.as_slice() else {
                bail!("configuration table admission returned an invalid result");
            };
            ordinary = Some(match value.as_slice() {
                [b't'] => true,
                [b'f'] => false,
                _ => bail!("configuration table admission returned an invalid boolean"),
            });
            Ok(())
        },
    )?;
    ensure!(
        ordinary == Some(true),
        "configuration read requires ordinary, unfiltered main configuration tables"
    );
    Ok(())
}

fn read_published(
    connection: &mut PgConnection,
    stored_only: bool,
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
    connection.query(
        "SELECT DISTINCT filename::text FROM ONLY public.configsave",
        &mut |row| {
            saved_names.insert(text(&row, 0)?);
            Ok(())
        },
    )?;
    let rows = super::file_infobase::publish(config, &saved_names, || {
        read_table(connection, "configsave")
    })?;
    Ok((rows, stored_names))
}

/// Every row of `table`, its parts joined.
fn read_table(connection: &mut PgConnection, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut rows = Vec::new();
    connection
        .query(
            &format!(
                "SELECT filename::text, partno, encode(binarydata, 'hex') FROM ONLY public.{table}"
            ),
            &mut |row| {
                let name = text(&row, 0)?;
                let part: u32 = text(&row, 1)?
                    .parse()
                    .with_context(|| format!("{table}: part number of {name}"))?;
                let binary = match row.get(2).and_then(Option::as_deref) {
                    Some(value) => decode_bytea(value)?,
                    None => Vec::new(),
                };
                rows.push((name, part, binary));
                Ok(())
            },
        )
        .with_context(|| format!("failed to read the {table} table"))?;
    super::file_infobase::assemble_parts(rows, table)
}

fn text(row: &[Option<Vec<u8>>], column: usize) -> Result<String> {
    match row.get(column) {
        Some(Some(value)) => Ok(String::from_utf8(value.clone())?),
        Some(None) => bail!("NULL in column {column}"),
        None => bail!("no column {column}"),
    }
}

/// Main-reference indexes from the same held snapshot as the extension CAS.
/// Read the complete name census, but only descriptor/service payloads. The
/// caller already locked ordinary unfiltered Config and proved no preparation.
#[doc(hidden)]
pub fn postgres_extension_base_provider(
    connection: &mut PgConnection,
) -> Result<super::extension::BaseIndexProvider> {
    use super::config_check::{Part, assemble, descriptor_graph};
    use ibcmd_restructure::{
        configuration_service::{inflate_complete_row, parse_version_plain, parse_versions_plain},
        service_cache::configuration_rows as service,
    };

    let mut names = BTreeSet::new();
    let mut folded = BTreeSet::new();
    connection.query(
        "SELECT DISTINCT filename::text COLLATE \"C\" FROM ONLY public.config",
        &mut |row| {
            crate::cancel::check()?;
            ensure!(row.len() == 1, "invalid base Config name census");
            let name = text(&row, 0)?;
            ensure!(
                !name.is_empty() && folded.insert(name.to_lowercase()),
                "ambiguous base Config names"
            );
            // A retained history alias is not part of an active ordinary graph.
            if !super::dynamic_generation::is_dynamic_generation_alias(&name) {
                names.insert(name);
            }
            Ok(())
        },
    )?;
    super::config_save::validate_reset_inventory(&folded, &BTreeSet::new(), None)?;
    if names.is_empty() {
        ensure!(
            folded.is_empty(),
            "base Config contains only historical aliases"
        );
        return Ok(Arc::new(|| {
            Some(super::extension::ResolvedIndexes::default())
        }));
    }
    let mut parts = Vec::new();
    connection.query("SELECT filename::text,partno,datasize,encode(binarydata,'hex'),attributes FROM ONLY public.config WHERE position('.' IN filename::text)=0", &mut |row| {
        crate::cancel::check()?;
        ensure!(row.len() == 5, "invalid base Config part row");
        let name = text(&row, 0)?;
        if !names.contains(&name) {
            ensure!(super::dynamic_generation::is_dynamic_generation_alias(&name), "base Config part has no exact census entry");
            return Ok(());
        }
        ensure!(text(&row, 4)?.parse::<u32>()? == 0, "unclassified base Config descriptor attributes");
        parts.try_reserve(1)?;
        parts.push(Part {
            name,
            number: text(&row, 1)?.parse()?,
            total: text(&row, 2)?.parse()?,
            bytes: decode_bytea(text(&row, 3)?.as_bytes())?,
        });
        Ok(())
    })?;
    let mut rows = assemble(parts)?;
    ensure!(
        rows.keys()
            .eq(names.iter().filter(|name| !name.contains('.'))),
        "incomplete base Config row census"
    );
    let versions = rows
        .get(service::VERSIONS)
        .context("base Config has no versions row")?;
    super::config_dump_info::validate_effective_inventory(versions, &names)?;
    parse_versions_plain(&inflate_complete_row(versions)?)?;
    parse_version_plain(&inflate_complete_row(
        rows.get(service::VERSION)
            .context("base Config has no version row")?,
    )?)?;
    let (base_version, ids) = descriptor_graph(&rows)?;
    let mut descriptors = Vec::new();
    descriptors.try_reserve_exact(ids.len())?;
    for id in ids {
        let bytes = rows.remove(&id).context("base descriptor is missing")?;
        descriptors.push(super::config_row_from_binary(super::BinaryConfigRow {
            file_name: id,
            part_no: 0,
            data_size: i64::try_from(bytes.len())?,
            binary: bytes,
        }));
    }
    ensure!(
        !rows.keys().any(|name| uuid::Uuid::parse_str(name).is_ok()),
        "base Config contains an unclassified standalone descriptor"
    );
    let indexes = super::extension::base_indexes_from_rows_checked(&descriptors, base_version)?;
    Ok(Arc::new(move || Some(indexes.clone())))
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
        assert_eq!(queries.len(), 9);
        assert_eq!(
            queries.first().map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries[1], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[2], "SET LOCAL row_security=off");
        assert_eq!(
            queries[3],
            "LOCK TABLE public.config, public.configsave IN ACCESS SHARE MODE"
        );
        assert!(queries[4].starts_with("SELECT count(*)=2 AND NOT EXISTS"));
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
                if query.starts_with("SELECT filename")
                    && query.ends_with("FROM ONLY public.config")
                    && fail_config
                {
                    message(&mut stream, b'E', b"SERROR\0Msynthetic read failure\0\0");
                } else {
                    if query.starts_with("SELECT count(*)=") {
                        data_row(&mut stream, &[if admitted { b"t" } else { b"f" }]);
                    } else if query.starts_with("SELECT DISTINCT") {
                        data_row(&mut stream, &[b"versions"]);
                    } else if query.ends_with("FROM ONLY public.configsave") {
                        // An invalid inventory still exercises the lazy payload read;
                        // publication safely falls back to the stored configuration.
                        data_row(&mut stream, &[b"versions", b"0", b"00"]);
                    }
                    message(&mut stream, b'C', b"OK\0");
                }
                message(&mut stream, b'Z', b"I");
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
        } else if save {
            load_with_stored_names(&target, stored_only).is_ok()
        } else {
            load(&target, stored_only).is_ok()
        };
        (ok, server.join().unwrap())
    }

    #[test]
    fn postgres_export_uses_one_read_only_repeatable_read_snapshot() {
        let (ok, queries) = capture(false, false, false);
        assert!(ok);
        assert_eq!(
            queries.first().map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries[1], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[2], "SET LOCAL row_security=off");
        assert_eq!(
            queries[3],
            "LOCK TABLE public.config, public.configsave IN ACCESS SHARE MODE"
        );
        assert!(queries[4].starts_with("SELECT count(*)=2 AND NOT EXISTS"));
        assert!(queries[4].contains("pg_catalog.pg_inherits"));
        assert!(queries[5].ends_with("FROM ONLY public.config"));
        assert_eq!(
            queries[6],
            "SELECT DISTINCT filename::text FROM ONLY public.configsave"
        );
        assert!(queries[7].ends_with("FROM ONLY public.configsave"));
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
        assert_eq!(queries.len(), 9);
    }

    #[test]
    fn postgres_save_locks_selected_inputs_before_its_snapshot_read() {
        for stored_only in [false, true] {
            let (ok, queries) = capture_mode(stored_only, false, false, true);
            assert!(ok);
            assert_eq!(
                queries[0],
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
            );
            let expected = if stored_only {
                "LOCK TABLE public.config IN ACCESS SHARE MODE"
            } else {
                "LOCK TABLE public.config, public.configsave IN ACCESS SHARE MODE"
            };
            assert_eq!(queries[1], "SET LOCAL search_path=pg_catalog,public");
            assert_eq!(queries[2], "SET LOCAL row_security=off");
            assert_eq!(queries[3], expected);
            assert!(queries[4].starts_with(if stored_only {
                "SELECT count(*)=1 AND NOT EXISTS"
            } else {
                "SELECT count(*)=2 AND NOT EXISTS"
            }));
            if stored_only {
                assert!(!queries[4].contains("configsave"));
            }
            assert!(queries[5].ends_with("FROM ONLY public.config"));
            assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
            assert_eq!(queries.len(), if stored_only { 7 } else { 9 });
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
            queries.first().map(String::as_str),
            Some("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        );
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
        assert_eq!(queries[1], "SET LOCAL search_path=pg_catalog,public");
        assert_eq!(queries[2], "SET LOCAL row_security=off");
        assert_eq!(queries[3], "LOCK TABLE public.config IN ACCESS SHARE MODE");
        assert!(queries[4].starts_with("SELECT count(*)=1 AND NOT EXISTS"));
        assert!(!queries[4].contains("configsave"));
        assert!(queries[5].ends_with("FROM ONLY public.config"));
        assert_eq!(queries.len(), 7);
    }

    #[test]
    fn postgres_rejects_nonordinary_selected_tables_before_reading_data() {
        for stored_only in [false, true] {
            let (ok, queries) = capture_with_admission(stored_only, false, false, true, false);
            assert!(!ok);
            assert_eq!(queries.len(), 6);
            assert!(queries[4].starts_with("SELECT count(*)="));
            assert_eq!(queries[5], "ROLLBACK");
        }
    }

    #[test]
    fn postgres_read_failure_rolls_back_without_publishing() {
        let (ok, queries) = capture(false, true, false);
        assert!(!ok);
        assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
    }
}
