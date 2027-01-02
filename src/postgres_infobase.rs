//! `infobase config import --dbms=PostgreSQL` (#370): the import of an XML
//! tree into an infobase on PostgreSQL.
//!
//! The platform's import there stages the configuration in `configsave` the
//! way it does in a file infobase (8.5.1.1529 into an empty database: every
//! row, then `deleted`, `root`, `version`, `versions`; attributes `0`, the
//! local time in `creation`/`modified`), and `config apply` takes the stage.
//! This import builds the same stage with the file infobase's builder
//! (`crate::file_infobase::plan_stage`) over the database's `config` rows,
//! checks it, and replaces `configsave` with it in one transaction.
//! Selected-file import uses a separate direct delta planner and the checked
//! physical transaction owner; it never deletes/replaces an occupied stage.

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_config_apply::snapshot::{StoredTimestamp, postgres as snapshot};
use ibcmd_filedb::{ConfigRow, Timestamp};
use std::collections::{BTreeMap, BTreeSet};

use crate::cli::InfobaseConfigImportArgs;
use crate::infobase::{ConnectionConfig, InfobaseConfigImportReport};
use crate::sql::SqlParam;
use crate::sql::postgres::{
    PgClient, PgConnection, TransactionMarker, TransactionStatus, copy_rows, decode_bytea,
    query_on_with_tag,
};

pub(crate) fn import(
    config: &ConnectionConfig,
    args: &InfobaseConfigImportArgs,
) -> Result<InfobaseConfigImportReport> {
    if args.native_files.is_some() {
        return crate::file_infobase::import_selected_postgres(config, args);
    }
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow!("no PostgreSQL database"))?;
    let (source_root, source_version) = crate::file_infobase::import_source(config, args)?;
    let database = target.database.clone();
    PgClient::new(target).with_session(|connection| {
        begin_stage(connection)?;
        let stage = crate::file_infobase::plan_stage(
            read_rows(connection, "config")?,
            &source_root,
            source_version,
            config.staging_platform,
            args,
        )?;
        let before = write_xml_stage(connection, &stage.rows)
            .with_context(|| format!("не удалось записать configsave базы {}", database))?;
        let after = stage.rows.len();
        Ok(stage.report(
            config,
            source_root,
            Some(source_version),
            "postgres-configsave-stage",
            (before, after),
            None,
        ))
    })
}

/// `infobase config load <file.cf>` into a PostgreSQL infobase (#353).
pub(crate) fn load_cf(
    config: &ConnectionConfig,
    input: &std::path::Path,
) -> Result<InfobaseConfigImportReport> {
    load_cf_with_check(config, input, &mut || {
        crate::cancel::check().map_err(Into::into)
    })
}

fn load_cf_with_check(
    config: &ConnectionConfig,
    input: &std::path::Path,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<InfobaseConfigImportReport> {
    let target = config
        .postgres()?
        .ok_or_else(|| anyhow!("no PostgreSQL database"))?;
    let database = target.database.clone();
    PgClient::new(target).with_session(|connection| {
        let identities = core_identities(connection)?;
        let mut tx = snapshot::LockedSnapshot::begin(connection)?;
        ensure!(
            core_identities(tx.connection())? == identities,
            "PostgreSQL CF core relation identities changed"
        );
        ibcmd_config_apply::config_reset::require_ordinary_stage_context(tx.snapshot())?;
        let stage =
            crate::file_infobase::plan_cf_stage_from_snapshot(&tx.snapshot().active, input)?;
        check()?;
        let before = write_stage(tx, &stage.rows, &identities, check)
            .with_context(|| format!("не удалось записать configsave базы {}", database))?;
        let after = stage.rows.len();
        Ok(stage.load_report(
            config,
            input,
            "postgres-configsave-stage",
            (before, after),
            None,
        ))
    })
}

/// Pre-admit ordinary local physical tables before name-based locks, then
/// compare OIDs under the held snapshot and again before publication.
fn core_identities(connection: &mut PgConnection) -> Result<BTreeMap<String, u32>> {
    const CORE: [&str; 6] = [
        "config",
        "configsave",
        "dbschema",
        "files",
        "params",
        "schemastorage",
    ];
    let names = CORE.join("','");
    let query = format!(
        "SELECT c.relname::pg_catalog.text, c.oid::pg_catalog.text, (c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relforcerowsecurity AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits i WHERE i.inhparent=c.oid OR i.inhrelid=c.oid)) FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relname IN ('{names}') ORDER BY c.relname"
    );
    let state = connection
        .transaction_status()
        .context("CF catalog session undrained")?;
    ensure!(
        matches!(
            state,
            TransactionStatus::Idle | TransactionStatus::InTransaction
        ),
        "CF catalog session failed"
    );
    let marker = connection.transaction_marker();
    let mut identities = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let (_, tag) = query_on_with_tag(connection, &query, &[], &mut |mut row| {
        ensure!(
            row.values.len() == 3 && row.i64(2)? == 1,
            "nonordinary PostgreSQL CF core relation"
        );
        let name = row.take_text(0)?;
        let oid = row.take_text(1)?.parse::<u32>()?;
        ensure!(
            oid != 0
                && CORE.contains(&name.as_str())
                && seen.insert(oid)
                && identities.insert(name, oid).is_none(),
            "invalid PostgreSQL CF relation identity"
        );
        Ok(())
    })?;
    ensure!(
        identities.len() == CORE.len()
            && tag.as_deref() == Some("SELECT 6")
            && connection.transaction_status() == Some(state)
            && connection.transaction_marker() == marker,
        "incomplete PostgreSQL CF relation census"
    );
    Ok(identities)
}

/// Hold the configuration generation stable until its replacement stage commits.
fn begin_stage(connection: &mut PgConnection) -> Result<()> {
    connection.query("BEGIN", &mut |_| Ok(()))?;
    connection.query(
        "LOCK TABLE config, configsave IN SHARE ROW EXCLUSIVE MODE",
        &mut |_| Ok(()),
    )
}

/// Every part of every row of `table`.
fn read_rows(connection: &mut PgConnection, table: &str) -> Result<Vec<ConfigRow>> {
    let now = Timestamp::now_utc();
    let mut rows = Vec::new();
    connection
        .query(
            &format!(
                "SELECT filename::text, partno, datasize, encode(binarydata, 'hex') FROM {table}"
            ),
            &mut |row| {
                let text = |column: usize| -> Result<String> {
                    let value = row
                        .get(column)
                        .and_then(Option::as_deref)
                        .ok_or_else(|| anyhow!("{table}: NULL in column {column}"))?;
                    Ok(String::from_utf8(value.to_vec())?)
                };
                rows.push(ConfigRow {
                    file_name: text(0)?,
                    part_no: text(1)?.parse().context("part number")?,
                    creation: now,
                    modified: now,
                    attributes: 0,
                    data_size: text(2)?.parse().context("data size")?,
                    binary: match row.get(3).and_then(Option::as_deref) {
                        Some(value) => decode_bytea(value)?,
                        None => Vec::new(),
                    },
                });
                Ok(())
            },
        )
        .with_context(|| format!("failed to read the {table} table"))?;
    Ok(rows)
}

fn write_xml_stage(connection: &mut PgConnection, rows: &[ConfigRow]) -> Result<usize> {
    let written = (|| -> Result<usize> {
        let mut metadata = None;
        connection.query(
            "SELECT count(*), LOCALTIMESTAMP(0)::text FROM configsave",
            &mut |row| {
                let text = |i: usize| -> Result<&str> {
                    Ok(std::str::from_utf8(
                        row.get(i)
                            .and_then(Option::as_deref)
                            .context("missing stage metadata")?,
                    )?)
                };
                metadata = Some((text(0)?.parse::<usize>()?, text(1)?.to_owned()));
                Ok(())
            },
        )?;
        let (before, timestamp) = metadata.context("missing stage metadata row")?;
        connection.query("DELETE FROM configsave", &mut |_| Ok(()))?;
        connection.copy_in(
            "COPY configsave (filename, creation, modified, attributes, datasize, binarydata, partno) FROM STDIN WITH (FORMAT csv)",
            rows.iter().map(|row| copy_row(row, &timestamp)),
        )?;
        Ok(before)
    })();
    match written {
        Ok(before) => {
            connection.query("COMMIT", &mut |_| Ok(()))?;
            Ok(before)
        }
        Err(error) => {
            let _ = connection.query("ROLLBACK", &mut |_| Ok(()));
            Err(error)
        }
    }
}

fn copy_row(row: &ConfigRow, timestamp: &str) -> Vec<u8> {
    use std::io::Write;

    let mut bytes = Vec::new();
    let name = row.file_name.replace('"', "\"\"");
    write!(
        bytes,
        "\"{name}\",{timestamp},{timestamp},{},{},\\x",
        row.attributes, row.data_size
    )
    .unwrap();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in &row.binary {
        bytes.extend_from_slice(&[HEX[(byte >> 4) as usize], HEX[(byte & 15) as usize]]);
    }
    writeln!(bytes, ",{}", row.part_no).unwrap();
    bytes
}

/// Stage changes are admitted and verified on the held six-table snapshot.
fn transaction_owned(connection: &PgConnection, marker: TransactionMarker) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL CF stage transaction ownership changed"
    );
    Ok(())
}

fn checked_command(
    connection: &mut PgConnection,
    marker: TransactionMarker,
    statement: &str,
    expected: &str,
) -> Result<()> {
    transaction_owned(connection, marker)?;
    let tags =
        connection.query_with_tags(statement, &mut |_| bail!("unexpected CF stage command row"))?;
    ensure!(
        tags == [expected],
        "PostgreSQL CF stage command completion not confirmed"
    );
    transaction_owned(connection, marker)
}

fn require_insert_layout(connection: &mut PgConnection, marker: TransactionMarker) -> Result<()> {
    snapshot::require_configsave_layout(connection)?;
    let mut observed = false;
    let (_, tag) = query_on_with_tag(
        connection,
        "SELECT NOT EXISTS(SELECT 1 FROM pg_catalog.pg_constraint WHERE conrelid='public.configsave'::pg_catalog.regclass AND contype NOT IN ('p','n'))",
        &[],
        &mut |row| {
            ensure!(
                !observed && row.values.len() == 1 && row.i64(0)? == 1,
                "CF stage requires the measured ordinary INSERT layout"
            );
            observed = true;
            Ok(())
        },
    )?;
    ensure!(
        observed && tag.as_deref() == Some("SELECT 1"),
        "CF stage INSERT layout observation not confirmed"
    );
    transaction_owned(connection, marker)
}

fn stage_params(row: &ConfigRow) -> [Result<SqlParam<'_>>; 5] {
    [
        Ok(SqlParam::Text(&row.file_name)),
        i32::try_from(row.attributes)
            .map(SqlParam::I32)
            .map_err(Into::into),
        i64::try_from(row.data_size)
            .map(SqlParam::I64)
            .map_err(Into::into),
        Ok(SqlParam::Binary(&row.binary)),
        i32::try_from(row.part_no)
            .map(SqlParam::I32)
            .map_err(Into::into),
    ]
}

/// The old stage is replaced only after all physical inputs are read and
/// held. Every COPY/INSERT and commit has its own exact receipt.
fn write_stage(
    mut tx: snapshot::LockedSnapshot<'_>,
    rows: &[ConfigRow],
    identities: &BTreeMap<String, u32>,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<usize> {
    let before = tx.snapshot().staged.len();
    let connection = tx.connection();
    let marker = connection
        .transaction_marker()
        .context("CF stage transaction missing")?;
    transaction_owned(connection, marker)?;
    checked_command(
        connection,
        marker,
        "SET LOCAL search_path=pg_catalog,public,pg_temp",
        "SET",
    )?;
    require_insert_layout(connection, marker)?;
    let mut metadata = None;
    let (_, tag) = query_on_with_tag(
        connection,
        "SELECT pg_catalog.has_database_privilege(pg_catalog.current_database(),'TEMP'),pg_catalog.to_char(LOCALTIMESTAMP(0), 'YYYY-MM-DD\"T\"HH24:MI:SS.US AD')",
        &[],
        &mut |mut row| {
            ensure!(
                metadata.is_none() && row.values.len() == 2,
                "CF stage clock observation ambiguous"
            );
            let copy = row.i64(0)?;
            ensure!(copy == 0 || copy == 1, "invalid TEMP observation");
            metadata = Some((copy == 1, StoredTimestamp::PostgreSql(row.take_text(1)?)));
            Ok(())
        },
    )?;
    ensure!(
        tag.as_deref() == Some("SELECT 1"),
        "CF stage clock observation not confirmed"
    );
    let (can_copy, timestamp) = metadata.context("missing CF stage clock")?;
    transaction_owned(connection, marker)?;
    check()?;
    checked_command(
        connection,
        marker,
        "DELETE FROM ONLY public.configsave",
        &format!("DELETE {before}"),
    )?;
    if can_copy {
        check()?;
        checked_command(
            connection,
            marker,
            "CREATE TEMP TABLE ibcmd_stage (name text, attributes int4, size int8, data bytea, part int4) ON COMMIT DROP",
            "CREATE TABLE",
        )?;
        copy_rows(
            connection,
            "pg_temp.ibcmd_stage",
            &["name", "attributes", "size", "data", "part"],
            rows.iter().map(|row| {
                let mut params = stage_params(row);
                if let Err(error) = check() {
                    params[0] = Err(error);
                }
                params
            }),
        )?;
        transaction_owned(connection, marker)?;
        check()?;
        checked_command(
            connection,
            marker,
            "INSERT INTO public.configsave (filename, creation, modified, attributes, datasize, binarydata, partno) SELECT name::public.mvarchar, LOCALTIMESTAMP(0), LOCALTIMESTAMP(0), attributes, size, data, part FROM pg_temp.ibcmd_stage",
            &format!("INSERT 0 {}", rows.len()),
        )?;
    } else {
        for row in rows {
            check()?;
            transaction_owned(connection, marker)?;
            let params = stage_params(row).into_iter().collect::<Result<Vec<_>>>()?;
            let (_, tag) = query_on_with_tag(
                connection,
                "INSERT INTO public.configsave (filename, creation, modified, attributes, datasize, binarydata, partno) VALUES (CAST($1 AS public.mvarchar), LOCALTIMESTAMP(0), LOCALTIMESTAMP(0), $2, $3, $4, $5)",
                &params,
                &mut |_| bail!("unexpected CF stage INSERT row"),
            )?;
            ensure!(
                tag.as_deref() == Some("INSERT 0 1"),
                "CF stage INSERT completion not confirmed"
            );
            transaction_owned(connection, marker)?;
        }
    }
    tx.commit(|connection, before| {
        let after = snapshot::read(connection)?;
        crate::file_infobase::verify_cf_stage_postimage(before, &after, rows, &timestamp)?;
        require_insert_layout(connection, marker)?;
        ensure!(
            core_identities(connection)? == *identities,
            "PostgreSQL CF core relation identities changed"
        );
        check()
    })?;
    Ok(before)
}

#[cfg(test)]
#[path = "postgres_infobase/cf_stage_tests.rs"]
mod tests;

#[cfg(test)]
mod xml_copy_tests {
    use super::*;

    #[derive(Clone, Copy)]
    enum CopyReply {
        Complete,
        Error,
        Short,
    }

    fn wire_queries(
        reply: CopyReply,
        run: impl FnOnce(&ConnectionConfig) -> Result<()>,
    ) -> Vec<String> {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        fn send(stream: &mut TcpStream, tag: u8, body: &[u8]) {
            stream.write_all(&[tag]).unwrap();
            stream
                .write_all(&((body.len() + 4) as u32).to_be_bytes())
                .unwrap();
            stream.write_all(body).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut size = [0; 4];
            stream.read_exact(&mut size).unwrap();
            let mut startup = vec![0; u32::from_be_bytes(size) as usize - 4];
            stream.read_exact(&mut startup).unwrap();
            send(&mut stream, b'R', &0u32.to_be_bytes());
            send(&mut stream, b'Z', b"I");
            let mut queries = Vec::new();
            let mut row_count = 0;
            loop {
                let mut header = [0; 5];
                stream.read_exact(&mut header).unwrap();
                let mut body =
                    vec![0; u32::from_be_bytes(header[1..].try_into().unwrap()) as usize - 4];
                stream.read_exact(&mut body).unwrap();
                if header[0] == b'X' {
                    break;
                }
                if header[0] == b'd' {
                    // The tiny fixtures have no line breaks in their file names.
                    row_count += body.iter().filter(|&&byte| byte == b'\n').count();
                    continue;
                }
                if header[0] == b'c' {
                    match reply {
                        CopyReply::Error => {
                            send(&mut stream, b'E', b"SERROR\0Msynthetic COPY failure\0\0")
                        }
                        CopyReply::Short => send(&mut stream, b'C', b"COPY 1\0"),
                        CopyReply::Complete => {
                            send(&mut stream, b'C', format!("COPY {row_count}\0").as_bytes())
                        }
                    }
                } else {
                    assert_eq!(header[0], b'Q');
                    let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
                    queries.push(query.clone());
                    if query.starts_with("COPY ") {
                        send(
                            &mut stream,
                            b'G',
                            &[0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                        );
                        continue;
                    }
                    if query.starts_with("SELECT count(*)") {
                        send(
                            &mut stream,
                            b'D',
                            b"\0\x02\0\0\0\x01\x30\0\0\0\x132026-01-01 00:00:00",
                        );
                    }
                    send(&mut stream, b'C', b"OK\0");
                }
                send(&mut stream, b'Z', b"I");
            }
            queries
        });
        let version = crate::cli::InfobaseConfigSourceVersion::V2_21;
        let config = ConnectionConfig {
            dbms: "PostgreSQL".into(),
            db_server: address,
            db_name: "synthetic".into(),
            db_user: None,
            db_pwd: None,
            password_source: None,
            native_config: None,
            format: crate::cli::InfobaseConfigFormat::Xml,
            legacy_adapter: crate::adapters::mssql_legacy::MssqlLegacyAdapter::from_legacy_selector(
                version,
            ),
            xml_version_given: true,
            file_infobase: None,
            file_platform: None,
            staging_platform: None,
            postgres_snapshot: None,
            trust_server_certificate: false,
        };
        let result = run(&config);
        let queries = worker.join().unwrap();
        match reply {
            CopyReply::Complete => assert!(result.is_ok(), "{result:?}"),
            CopyReply::Error => {
                let error = result.unwrap_err();
                assert!(
                    format!("{error:#}").contains("synthetic COPY failure"),
                    "{error:#}"
                );
            }
            CopyReply::Short => {
                let error = result.unwrap_err();
                assert!(
                    format!("{error:#}").contains("COPY acknowledged 1 of 2 rows"),
                    "{error:#}"
                );
            }
        }
        queries
    }

    fn assert_locked_stage(queries: &[String]) {
        assert_eq!(queries.first().map(String::as_str), Some("BEGIN"));
        assert_eq!(
            queries.get(1).map(String::as_str),
            Some("LOCK TABLE config, configsave IN SHARE ROW EXCLUSIVE MODE")
        );
        assert!(queries[2].ends_with("FROM config"));
        assert_eq!(
            queries
                .iter()
                .filter(|sql| sql.starts_with("COPY configsave "))
                .count(),
            1
        );
        assert!(
            !queries
                .iter()
                .any(|sql| sql.starts_with("INSERT INTO configsave"))
        );
        assert_eq!(queries.last().map(String::as_str), Some("COMMIT"));
    }

    fn xml_args() -> InfobaseConfigImportArgs {
        use crate::cli::{
            InfobaseConfigFormat, InfobaseConfigSourceVersion, InfobaseImportStageMode,
            InfobaseImportVerify,
        };
        let version = InfobaseConfigSourceVersion::V2_21;
        InfobaseConfigImportArgs {
            settings: None,
            native_config: None,
            format: Some(InfobaseConfigFormat::Xml),
            platform: None,
            source_version: Some(version),
            db_path: None,
            dbms: None,
            db_server: None,
            db_name: None,
            db_user: None,
            db_pwd: None,
            db_pwd_env: "UNUSED_SYNTHETIC_PG_PASSWORD".into(),
            user: None,
            password: None,
            password_env: "UNUSED_SYNTHETIC_IB_PASSWORD".into(),
            sqlcmd: None,
            trust_server_certificate: false,
            replace_config_save: true,
            allow_non_lab: true,
            batch_size: None,
            path_prefix: vec![],
            files: vec![],
            native_files: None,
            script_output: None,
            stage_mode: InfobaseImportStageMode::Auto,
            verify: InfobaseImportVerify::Auto,
            edt_source_profile: None,
            source_dir: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/file-infobase/tiny-source"),
        }
    }

    #[test]
    fn an_import_locks_both_tables_before_reading_its_base() {
        // Stage verification reads an ordinary root through the process-wide export context.
        let _export = crate::test_scratch::extension_export_lock();
        let args = xml_args();
        assert_locked_stage(&wire_queries(CopyReply::Complete, |config| {
            import(config, &args).map(|_| ())
        }));
    }

    #[test]
    fn a_rejected_copy_rolls_back_the_stage_replacement() {
        let rows = ["first", "second"].map(|name| ConfigRow {
            file_name: name.into(),
            part_no: 0,
            creation: Timestamp::now_utc(),
            modified: Timestamp::now_utc(),
            attributes: 0,
            data_size: 1,
            binary: vec![0xab],
        });
        for reply in [CopyReply::Error, CopyReply::Short] {
            let queries = wire_queries(reply, |config| {
                let target = config.postgres()?.context("synthetic PostgreSQL target")?;
                PgClient::new(target).with_session(|connection| {
                    begin_stage(connection)?;
                    write_xml_stage(connection, &rows).map(|_| ())
                })
            });
            assert!(queries.iter().any(|sql| sql == "DELETE FROM configsave"));
            assert_eq!(queries.last().map(String::as_str), Some("ROLLBACK"));
            assert!(!queries.iter().any(|sql| sql == "COMMIT"));
        }
    }

    #[test]
    fn copy_csv_preserves_a_quoted_multiline_name_and_bytea() {
        let row = ConfigRow {
            file_name: "a,\"'\\b\nc".into(),
            part_no: 1,
            creation: Timestamp::now_utc(),
            modified: Timestamp::now_utc(),
            attributes: 0,
            data_size: 20,
            binary: vec![0, 0xab],
        };
        assert_eq!(
            copy_row(&row, "2026-01-01 00:00:00"),
            b"\"a,\"\"'\\b\nc\",2026-01-01 00:00:00,2026-01-01 00:00:00,0,20,\\x00ab,1\n"
        );
    }
}
