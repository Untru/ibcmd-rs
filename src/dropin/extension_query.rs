//! Native local extension inventory from one protected active registry view.
use super::{
    EXIT_FAILED, EXIT_UNSUPPORTED, generation_id, parse::Common, postgres_apply,
    read_requested_password,
};
use crate::mssql_extensions::inventory::{NativeRegistryEntry, render_native_registry};
use crate::{
    mssql_dump::{PostgresMetadataReader, read_postgres_extension_registry},
    sql::{SqlClient, SqlExec, SqlParam, SqlRow, SqlSession, postgres::decode_bytea},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_schema::extension_registry::{
    ExtensionRegistryLayout as L, SqlExtensionStorageLayout as S,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};

pub(super) fn run(mut common: Common, name: Option<String>) -> i32 {
    let command = if name.is_some() {
        "infobase config extension info"
    } else {
        "infobase config extension list"
    };
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        crate::error_report::record_error(Some(command), &error);
        return EXIT_FAILED;
    }
    let result = (|| -> Result<Option<String>> {
        Ok(render_native_registry(
            read(&common)?,
            name.as_deref(),
            cfg!(windows),
        )?)
    })();
    match result {
        Ok(Some(output)) => match std::io::stdout().lock().write_all(output.as_bytes()) {
            Ok(()) => 0,
            Err(error) => {
                let message = error.to_string();
                eprintln!("[ERROR] {message}");
                crate::error_report::record_error(Some(command), &message);
                EXIT_FAILED
            }
        },
        Ok(None) => {
            let name = name.expect("only a named query can be absent");
            let ending = if cfg!(windows) { "\r\n" } else { "\n" };
            let message = format!(
                "Операция не может быть выполнена, так как расширение конфигурации '{name}' не найдено."
            );
            let _ = write!(std::io::stderr().lock(), "[ERROR] {message}{ending}");
            crate::error_report::record_error(Some(command), &message);
            EXIT_UNSUPPORTED
        }
        Err(error) => {
            let message = format!("{error:#}");
            eprintln!("[ERROR] {message}");
            crate::error_report::record_error(Some(command), &message);
            EXIT_FAILED
        }
    }
}

pub(crate) fn read(common: &Common) -> Result<Vec<NativeRegistryEntry>> {
    let _engine = ibcmd_cancel::engine();
    let config = postgres_apply::resolve(common)?;
    if let Some(path) = &config.file_infobase {
        let mut db = ibcmd_filedb::FileDb::open(path)?;
        return db
            .extension_registry_inventory()?
            .into_iter()
            .map(|row| {
                crate::cancel::check()?;
                Ok(NativeRegistryEntry::from_fields(
                    row.physical_id,
                    row.name,
                    i64::from(row.order),
                    i64::from(row.purpose),
                    i64::from(row.scope),
                    row.used_in_distributed_infobase,
                    &row.zipped_info,
                )?)
            })
            .collect();
    }
    if let Some(target) = config.postgres()? {
        return read_postgres_extension_registry(&target, postgres_inventory);
    }
    generation_id::with_mssql_registry_reader(common, &config, mssql_inventory)
}

/// Bound the actual wire envelopes and scalar widths, not CAS bodies. Row
/// count uses checked allocation rather than silently truncating the result.
pub(super) fn reserve_entries(
    count: i64,
    max_name: i64,
    max_blob: i64,
    max_master: i64,
    sql_server: bool,
) -> Result<(usize, Vec<NativeRegistryEntry>)> {
    let count = usize::try_from(count)?;
    let name_width = if sql_server { 2 } else { 4 };
    let master_width = if sql_server { 2 } else { 1 };
    ensure!(
        usize::try_from(max_name)? <= S::EXTENSION_NAME_UTF16_UNITS * name_width,
        "extension name exceeds the native field width"
    );
    ensure!(
        usize::try_from(max_blob)? <= L::MAX_ENVELOPE_BYTES,
        "extension registry envelope exceeds its measured encoding"
    );
    ensure!(
        usize::try_from(max_master)? <= L::EMPTY_FILE_MASTER_NODE.len() * master_width,
        "unclassified extension master-node state"
    );
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .context("cannot allocate complete extension inventory")?;
    Ok((count, rows))
}

/// Caller owns the ordinary unfiltered registry and next-generation locks.
pub(super) fn mssql_inventory(
    sql: &SqlExec,
    active: u64,
    next: u64,
) -> Result<Vec<NativeRegistryEntry>> {
    ensure!(
        next == 0,
        "prepared next-generation extension registry is not supported"
    );
    let client = sql
        .client()
        .context("extension inventory requires a held own MSSQL reader")?;
    let mut session = ClientReadSession(client);
    mssql_read_layout(&mut session)?;
    let census = session.query_rows("SELECT COUNT_BIG(*), COALESCE(MAX(DATALENGTH(_ExtName)),0), COALESCE(MAX(DATALENGTH(_ExtensionZippedInfo)),0), COALESCE(MAX(DATALENGTH(_MasterNode)),0) FROM dbo._ExtensionsInfo OPTION (EXPAND VIEWS)", &[])?;
    let [census] = census.as_slice() else {
        bail!("invalid extension registry census");
    };
    ensure!(
        census.values.len() == 4,
        "invalid extension registry census width"
    );
    let (count, mut entries) = reserve_entries(
        census.i64(0)?,
        census.i64(1)?,
        census.i64(2)?,
        census.i64(3)?,
        true,
    )?;
    ensure!(
        u64::try_from(count)? == active,
        "extension registry census differs from locked physical count"
    );
    session.read_rows("SELECT CONVERT(varbinary(max),_IDRRef),CONVERT(nvarchar(max),_ExtName),CONVERT(bigint,_ExtensionOrder),CONVERT(bigint,_ExtensionUsePurpose),CONVERT(bigint,_ExtensionScope),CONVERT(varbinary(max),_UsedInDistributedInfoBase),CONVERT(varbinary(max),_ExtensionZippedInfo),CONVERT(nvarchar(max),_MasterNode) FROM dbo._ExtensionsInfo OPTION (EXPAND VIEWS)", &[], &mut |row| {
        crate::cancel::check()?;
        ensure!(row.values.len()==8 && entries.len()<count, "extension registry census differs");
        ensure!(row.text(7)? == L::EMPTY_FILE_MASTER_NODE, "unclassified extension master-node state");
        let id = row.binary(0)?.try_into().context("invalid extension registry identity width")?;
        let distributed = match row.binary(5)? { [0] => false, [1] => true, _ => bail!("invalid extension distributed-use flag") };
        entries.push(NativeRegistryEntry::from_fields(id, row.text(1)?.to_owned(), row.i64(2)?, row.i64(3)?, row.i64(4)?, distributed, row.binary(6)?)?);
        Ok(())
    })?;
    ensure!(entries.len() == count, "extension registry census differs");
    crate::cancel::check()?;
    Ok(entries)
}

/// Adapt the read-only held client to the same typed query seam as a
/// dedicated precommit transaction. This does not grant write access.
pub(super) struct ClientReadSession<'a>(pub &'a dyn SqlClient);
impl SqlSession for ClientReadSession<'_> {
    fn read_rows(
        &mut self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        self.0.read_rows(query, params, each)
    }
}

pub(super) fn mssql_layout(session: &mut dyn SqlSession) -> Result<()> {
    mssql_layout_checked(session, false)
}

/// Read-only layout check for `_ExtensionsInfo` / `_ExtensionsInfoNGS`:
/// requires the 10 fixed native columns identically on both tables and permits
/// matching trailing 1C data-separation columns (`_DataSeparationUse*`, `_Fld*`).
pub(super) fn mssql_read_layout(session: &mut dyn SqlSession) -> Result<()> {
    mssql_layout_checked(session, true)
}

fn mssql_layout_checked(session: &mut dyn SqlSession, allow_separators: bool) -> Result<()> {
    let mut seen_core = BTreeSet::new();
    let mut extras_active: BTreeMap<usize, (String, String, i64, i64, i64, i64)> = BTreeMap::new();
    let mut extras_next: BTreeMap<usize, (String, String, i64, i64, i64, i64)> = BTreeMap::new();
    session.read_rows("SELECT OBJECT_NAME(c.object_id),CONVERT(bigint,c.column_id),c.name,t.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,CASE WHEN c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND t.is_user_defined=0 THEN CASE WHEN c.is_nullable=0 THEN 1 ELSE 2 END ELSE 0 END) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id WHERE c.object_id IN (OBJECT_ID(N'dbo._ExtensionsInfo',N'U'),OBJECT_ID(N'dbo._ExtensionsInfoNGS',N'U'))", &[], &mut |row| {
        ensure!(row.values.len()==8, "invalid extension registry catalog result");
        let table = row.text(0)?;
        let ordinal = usize::try_from(row.i64(1)?)?;
        let col_name = row.text(2)?;
        let sql_type = row.text(3)?;
        let max_len = row.i64(4)?;
        let precision = row.i64(5)?;
        let scale = row.i64(6)?;
        let flags = row.i64(7)?;
        ensure!(matches!(table, "_ExtensionsInfo" | "_ExtensionsInfoNGS"), "unclassified extension registry catalog");
        if let Some(expected) = ordinal.checked_sub(1).and_then(|idx| S::MSSQL_REGISTRY_COLUMNS.get(idx)) {
            ensure!(seen_core.insert((table.to_owned(), ordinal)), "unclassified extension registry catalog");
            ensure!(expected == &(col_name, sql_type, max_len, precision, scale) && flags == 1, "unclassified SQL Server extension registry column {table}/{ordinal}");
        } else if allow_separators
            && (flags == 1 || (flags == 2 && col_name.starts_with("_Fld")))
            && S::is_mssql_separator_column(col_name, sql_type, max_len, precision, scale)
        {
            let target = if table == "_ExtensionsInfo" { &mut extras_active } else { &mut extras_next };
            ensure!(target.insert(ordinal, (col_name.to_owned(), sql_type.to_owned(), max_len, precision, scale, flags)).is_none(), "unclassified extension registry catalog");
        } else {
            bail!("unclassified SQL Server extension registry column {table}/{ordinal}");
        }
        Ok(())
    })?;
    ensure!(
        seen_core.len() == 2 * S::MSSQL_REGISTRY_COLUMNS.len(),
        "incomplete extension registry catalog"
    );
    ensure!(
        extras_active == extras_next,
        "mismatched SQL Server extension registry separator columns"
    );
    Ok(())
}

/// Read registry under the caller's already-held ordinary-table snapshot.
pub(super) fn postgres_inventory(
    connection: &mut PostgresMetadataReader<'_>,
) -> Result<Vec<NativeRegistryEntry>> {
    postgres_layout(connection)?;
    let mut next = None;
    connection.select(
        "SELECT count(*) FROM ONLY public._extensionsinfongs",
        &mut |row| {
            ensure!(
                next.is_none() && row.len() == 1,
                "invalid next-generation registry census"
            );
            next = Some(pg_number(&row, 0)?);
            Ok(())
        },
    )?;
    ensure!(
        next == Some(0),
        "prepared next-generation extension registry is not supported"
    );
    let mut census = None;
    connection.select(
        "SELECT count(*),coalesce(max(octet_length(_extname::text)),0),coalesce(max(octet_length(_extensionzippedinfo)),0),coalesce(max(octet_length(_masternode::text)),0) FROM ONLY public._extensionsinfo",
        &mut |row| {
            ensure!(
                census.is_none() && row.len() == 4,
                "invalid extension registry census"
            );
            census = Some((
                pg_number(&row, 0)?,
                pg_number(&row, 1)?,
                pg_number(&row, 2)?,
                pg_number(&row, 3)?,
            ));
            Ok(())
        },
    )?;
    let (count, a, b, c) = census.context("missing extension registry census")?;
    let (count, mut entries) = reserve_entries(count, a, b, c, false)?;
    connection.select(
        "SELECT encode(_idrref,'hex'),_extname::text,_extensionorder::bigint,_extensionusepurpose::bigint,_extensionscope::bigint,_usedindistributedinfobase,encode(_extensionzippedinfo,'hex'),_masternode::text FROM ONLY public._extensionsinfo",
        &mut |row| {
            crate::cancel::check()?;
            ensure!(
                row.len() == 8 && entries.len() < count,
                "extension registry census differs"
            );
            ensure!(
                pg_text(&row, 7)? == L::EMPTY_FILE_MASTER_NODE,
                "unclassified extension master-node state"
            );
            let id: [u8; 16] = pg_binary(&row, 0)?
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid extension registry identity width"))?;
            let distributed = match pg_text(&row, 5)? {
                "t" => true,
                "f" => false,
                _ => bail!("invalid extension distributed-use flag"),
            };
            entries.push(NativeRegistryEntry::from_fields(
                id,
                pg_text(&row, 1)?.to_owned(),
                pg_number(&row, 2)?,
                pg_number(&row, 3)?,
                pg_number(&row, 4)?,
                distributed,
                &pg_binary(&row, 6)?,
            )?);
            Ok(())
        },
    )?;
    ensure!(entries.len() == count, "extension registry census differs");
    crate::cancel::check()?;
    Ok(entries)
}

pub(super) fn postgres_layout(connection: &mut PostgresMetadataReader<'_>) -> Result<()> {
    let mut seen = BTreeSet::new();
    connection.select(
        "SELECT c.relname::text,a.attnum,a.attname::text,n.nspname::text,t.typname::text,a.atttypmod,CASE WHEN a.attnotnull AND NOT a.attisdropped AND a.attgenerated='' AND a.attidentity='' THEN 1 ELSE 0 END FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE c.oid IN ('public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass) AND a.attnum>0",
        &mut |row| {
            ensure!(row.len() == 7, "invalid extension registry catalog result");
            let table = pg_text(&row, 0)?;
            let ordinal = usize::try_from(pg_number(&row, 1)?)?;
            let expected = ordinal
                .checked_sub(1)
                .and_then(|ordinal| S::POSTGRES_REGISTRY_COLUMNS.get(ordinal));
            ensure!(
                matches!(table, "_extensionsinfo" | "_extensionsinfongs")
                    && seen.insert((table.to_owned(), ordinal)),
                "unclassified extension registry catalog"
            );
            ensure!(
                expected
                    == Some(&(
                        pg_text(&row, 2)?,
                        pg_text(&row, 3)?,
                        pg_text(&row, 4)?,
                        pg_number(&row, 5)?
                    ))
                    && pg_number(&row, 6)? == 1,
                "unclassified PostgreSQL extension registry column {table}/{ordinal}"
            );
            Ok(())
        },
    )?;
    ensure!(
        seen.len() == 2 * S::POSTGRES_REGISTRY_COLUMNS.len(),
        "incomplete extension registry catalog"
    );
    Ok(())
}

pub(super) fn pg_text(row: &[Option<Vec<u8>>], column: usize) -> Result<&str> {
    let bytes = row
        .get(column)
        .and_then(Option::as_deref)
        .context("missing extension registry field")?;
    Ok(std::str::from_utf8(bytes)?)
}
pub(super) fn pg_number(row: &[Option<Vec<u8>>], column: usize) -> Result<i64> {
    Ok(pg_text(row, column)?.parse()?)
}
pub(super) fn pg_binary(row: &[Option<Vec<u8>>], column: usize) -> Result<Vec<u8>> {
    Ok(decode_bytea(pg_text(row, column)?.as_bytes())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mssql_extensions::inventory::display_fixture;
    use crate::sql::{Dbms, ScriptVariables, SqlLogin, SqlParam, SqlRow, SqlTarget, SqlValue};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Fault {
        None,
        Layout,
        Census,
        Payload,
        Next,
        Filtered,
        ChangedOid,
        Tag,
        Commit,
    }

    struct SqlFixture {
        blob: Vec<u8>,
        fault: Fault,
        calls: Arc<Mutex<Vec<String>>>,
    }
    impl SqlClient for SqlFixture {
        fn dbms(&self) -> Dbms {
            Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
            bail!("read only")
        }
        fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
            bail!("read only")
        }
        fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
            bail!("read only")
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            bail!("unexpected query")
        }
        fn read_rows(
            &self,
            query: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            self.calls.lock().unwrap().push(query.to_owned());
            let row = |values| SqlRow {
                result_set: 0,
                values,
            };
            if query.starts_with("SELECT OBJECT_NAME") {
                for table in ["_ExtensionsInfo", "_ExtensionsInfoNGS"] {
                    for (index, (name, kind, width, precision, scale)) in
                        S::MSSQL_REGISTRY_COLUMNS.iter().enumerate()
                    {
                        let ordinary = i64::from(self.fault != Fault::Layout || index != 0);
                        each(row(vec![
                            SqlValue::Text(table.into()),
                            SqlValue::Int((index + 1) as i64),
                            SqlValue::Text((*name).into()),
                            SqlValue::Text((*kind).into()),
                            SqlValue::Int(*width),
                            SqlValue::Int(*precision),
                            SqlValue::Int(*scale),
                            SqlValue::Int(ordinary),
                        ]))?;
                    }
                }
            } else if query.starts_with("SELECT COUNT_BIG") {
                assert!(query.contains("OPTION (EXPAND VIEWS)"));
                each(row(vec![
                    SqlValue::Int(if self.fault == Fault::Census { 2 } else { 1 }),
                    SqlValue::Int(2),
                    SqlValue::Int(self.blob.len() as i64),
                    SqlValue::Int((L::EMPTY_FILE_MASTER_NODE.len() * 2) as i64),
                ]))?;
            } else if query.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
                assert!(query.contains("OPTION (EXPAND VIEWS)"));
                if self.fault != Fault::Payload {
                    each(row(vec![
                        SqlValue::Binary(vec![1; 16]),
                        SqlValue::Text("E".into()),
                        SqlValue::Int(1),
                        SqlValue::Int(1),
                        SqlValue::Int(1),
                        SqlValue::Binary(vec![0]),
                        SqlValue::Binary(self.blob.clone()),
                        SqlValue::Text(L::EMPTY_FILE_MASTER_NODE.into()),
                    ]))?;
                }
            } else {
                bail!("unclassified registry query")
            }
            Ok(())
        }
    }

    #[test]
    fn mssql_registry_reads_held_catalog_and_matches_independent_locked_count() {
        for enabled in [false, true] {
            for fault in [
                Fault::None,
                Fault::Layout,
                Fault::Census,
                Fault::Payload,
                Fault::Next,
            ] {
                let calls = Arc::new(Mutex::new(vec![]));
                let sql = SqlExec::with_client(
                    SqlTarget {
                        server: "synthetic".into(),
                        database: Some("fixture".into()),
                        login: SqlLogin::Integrated,
                        trust_server_certificate: false,
                    },
                    Box::new(SqlFixture {
                        blob: display_fixture(enabled, "Профиль"),
                        fault,
                        calls: Arc::clone(&calls),
                    }),
                );
                let result = mssql_inventory(&sql, 1, u64::from(fault == Fault::Next));
                if fault == Fault::None {
                    let output = render_native_registry(result.unwrap(), Some("E"), false)
                        .unwrap()
                        .unwrap();
                    assert!(output.contains("security-profile-name        : \"Профиль\""));
                    assert!(output.contains(if enabled {
                        "unsafe-action-protection     : yes"
                    } else {
                        "unsafe-action-protection     : no"
                    }));
                } else {
                    assert!(result.is_err(), "{fault:?}");
                }
                if fault == Fault::Next {
                    assert!(calls.lock().unwrap().is_empty());
                }
            }
        }
    }

    fn message(stream: &mut std::net::TcpStream, kind: u8, payload: &[u8]) {
        use std::io::Write;
        stream.write_all(&[kind]).unwrap();
        stream
            .write_all(&((payload.len() + 4) as u32).to_be_bytes())
            .unwrap();
        stream.write_all(payload).unwrap();
    }
    fn data_row(stream: &mut std::net::TcpStream, fields: &[String]) {
        let mut bytes = (fields.len() as u16).to_be_bytes().to_vec();
        for field in fields {
            bytes.extend((field.len() as u32).to_be_bytes());
            bytes.extend(field.as_bytes());
        }
        message(stream, b'D', &bytes);
    }
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|v| format!("{v:02x}")).collect()
    }

    #[test]
    fn postgres_registry_publishes_only_one_certified_ordinary_snapshot() {
        use crate::sql::postgres::PgTarget;
        use std::io::Read;
        use std::net::TcpListener;
        for enabled in [false, true] {
            for fault in [
                Fault::None,
                Fault::Layout,
                Fault::Census,
                Fault::Payload,
                Fault::Next,
                Fault::Filtered,
                Fault::ChangedOid,
                Fault::Tag,
                Fault::Commit,
            ] {
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let target = PgTarget::new(
                    &listener.local_addr().unwrap().to_string(),
                    "synthetic_registry",
                    None,
                    None,
                )
                .unwrap();
                let blob = display_fixture(enabled, "P");
                let worker = std::thread::spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(8)))
                        .unwrap();
                    let mut len = [0; 4];
                    stream.read_exact(&mut len).unwrap();
                    let mut start = vec![0; u32::from_be_bytes(len) as usize - 4];
                    stream.read_exact(&mut start).unwrap();
                    message(&mut stream, b'R', &[0; 4]);
                    message(&mut stream, b'Z', b"I");
                    let mut log = vec![];
                    let mut in_transaction = false;
                    let mut seen_oids = 0;
                    while stream.read_exact(&mut len[..1]).is_ok() {
                        let kind = len[0];
                        stream.read_exact(&mut len).unwrap();
                        let mut body = vec![0; u32::from_be_bytes(len) as usize - 4];
                        stream.read_exact(&mut body).unwrap();
                        if kind == b'X' {
                            break;
                        }
                        assert_eq!(kind, b'Q');
                        let query = std::str::from_utf8(body.strip_suffix(&[0]).unwrap()).unwrap();
                        log.push(query.to_owned());
                        let mut rows: Vec<Vec<String>> = vec![];
                        let tag = if query.starts_with("BEGIN") {
                            in_transaction = true;
                            "BEGIN".into()
                        } else if query.starts_with("SET LOCAL") {
                            "SET".into()
                        } else if query.starts_with("LOCK TABLE") {
                            assert!(query.contains(
                                "ONLY public._extensionsinfo, ONLY public._extensionsinfongs"
                            ));
                            "LOCK TABLE".into()
                        } else if matches!(query, "COMMIT" | "ROLLBACK") {
                            in_transaction = false;
                            if query == "COMMIT" && fault == Fault::Commit {
                                "ROLLBACK".into()
                            } else {
                                query.into()
                            }
                        } else {
                            if query.starts_with("SELECT c.relname::pg_catalog.text") {
                                seen_oids += 1;
                                rows.push(vec![
                                    "_extensionsinfo".into(),
                                    "101".into(),
                                    if fault == Fault::Filtered { "f" } else { "t" }.into(),
                                ]);
                                rows.push(vec![
                                    "_extensionsinfongs".into(),
                                    if fault == Fault::ChangedOid && seen_oids > 1 {
                                        "103"
                                    } else {
                                        "102"
                                    }
                                    .into(),
                                    "t".into(),
                                ]);
                            } else if query.starts_with("SELECT c.relname::text,a.attnum") {
                                for table in ["_extensionsinfo", "_extensionsinfongs"] {
                                    for (index, (name, ns, kind, modifier)) in
                                        S::POSTGRES_REGISTRY_COLUMNS.iter().enumerate()
                                    {
                                        rows.push(vec![
                                            table.into(),
                                            (index + 1).to_string(),
                                            (*name).into(),
                                            (*ns).into(),
                                            (*kind).into(),
                                            modifier.to_string(),
                                            if fault == Fault::Layout && index == 0 {
                                                "0"
                                            } else {
                                                "1"
                                            }
                                            .into(),
                                        ]);
                                    }
                                }
                            } else if query == "SELECT count(*) FROM ONLY public._extensionsinfongs"
                            {
                                rows.push(vec![
                                    if fault == Fault::Next { "1" } else { "0" }.into(),
                                ]);
                            } else if query.starts_with("SELECT count(*),coalesce") {
                                rows.push(vec![
                                    if fault == Fault::Census { "2" } else { "1" }.into(),
                                    "1".into(),
                                    blob.len().to_string(),
                                    L::EMPTY_FILE_MASTER_NODE.len().to_string(),
                                ]);
                            } else if query.starts_with("SELECT encode(_idrref") {
                                if fault != Fault::Payload {
                                    rows.push(vec![
                                        hex(&[1; 16]),
                                        "E".into(),
                                        "1".into(),
                                        "1".into(),
                                        "1".into(),
                                        "f".into(),
                                        hex(&blob),
                                        L::EMPTY_FILE_MASTER_NODE.into(),
                                    ]);
                                }
                            } else {
                                panic!("unexpected registry query: {query}");
                            }
                            for row in &rows {
                                data_row(&mut stream, row);
                            }
                            format!(
                                "SELECT {}",
                                rows.len()
                                    + usize::from(
                                        fault == Fault::Tag
                                            && query.starts_with("SELECT c.relname::text,a.attnum")
                                    )
                            )
                        };
                        message(&mut stream, b'C', format!("{tag}\0").as_bytes());
                        message(&mut stream, b'Z', if in_transaction { b"T" } else { b"I" });
                    }
                    log
                });
                let result = read_postgres_extension_registry(&target, postgres_inventory);
                let log = worker.join().unwrap();
                assert!(log.iter().all(|q| q.starts_with("SELECT ")
                    || q.starts_with("BEGIN")
                    || q.starts_with("SET LOCAL")
                    || q.starts_with("LOCK TABLE")
                    || matches!(q.as_str(), "COMMIT" | "ROLLBACK")));
                if fault == Fault::None {
                    let output = render_native_registry(result.unwrap(), None, false)
                        .unwrap()
                        .unwrap();
                    assert!(output.contains("security-profile-name        : \"P\""));
                    assert_eq!(log.last().unwrap(), "COMMIT");
                } else {
                    assert!(result.is_err(), "{fault:?}");
                    if fault == Fault::Filtered {
                        assert_eq!(log.len(), 1);
                    } else if fault != Fault::Commit {
                        assert_eq!(log.last().unwrap(), "ROLLBACK");
                    }
                }
            }
        }
    }

    #[test]
    fn mssql_read_layout_admits_matching_separator_columns_and_rejects_mismatch() {
        struct SepSession {
            extras_active: Vec<(&'static str, &'static str, i64, i64, i64, i64)>,
            extras_next: Vec<(&'static str, &'static str, i64, i64, i64, i64)>,
        }
        impl SqlSession for SepSession {
            fn read_rows(
                &mut self,
                _: &str,
                _: &[SqlParam<'_>],
                each: &mut dyn FnMut(SqlRow) -> Result<()>,
            ) -> Result<()> {
                let mut emit = |table: &str,
                                ordinal: usize,
                                name: &str,
                                kind: &str,
                                width: i64,
                                prec: i64,
                                scale: i64,
                                flags: i64| {
                    each(SqlRow {
                        result_set: 0,
                        values: vec![
                            SqlValue::Text(table.into()),
                            SqlValue::Int(ordinal as i64),
                            SqlValue::Text(name.into()),
                            SqlValue::Text(kind.into()),
                            SqlValue::Int(width),
                            SqlValue::Int(prec),
                            SqlValue::Int(scale),
                            SqlValue::Int(flags),
                        ],
                    })
                };
                for (table, extras) in [
                    ("_ExtensionsInfo", &self.extras_active),
                    ("_ExtensionsInfoNGS", &self.extras_next),
                ] {
                    for (i, (n, k, w, p, s)) in S::MSSQL_REGISTRY_COLUMNS.iter().enumerate() {
                        emit(table, i + 1, n, k, *w, *p, *s, 1)?;
                    }
                    for (i, (n, k, w, p, s, f)) in extras.iter().enumerate() {
                        emit(
                            table,
                            S::MSSQL_REGISTRY_COLUMNS.len() + i + 1,
                            n,
                            k,
                            *w,
                            *p,
                            *s,
                            *f,
                        )?;
                    }
                }
                Ok(())
            }
        }
        let matching = vec![
            ("_DataSeparationUse18450", "binary", 1, 0, 0, 1),
            ("_Fld1092", "numeric", 5, 7, 0, 2),
        ];
        let mut ok = SepSession {
            extras_active: matching.clone(),
            extras_next: matching.clone(),
        };
        mssql_read_layout(&mut ok).unwrap();
        // Write-side strict layout still refuses separator columns.
        assert!(mssql_layout(&mut ok).is_err());

        let mut mismatch = SepSession {
            extras_active: matching,
            extras_next: vec![],
        };
        assert!(
            mssql_read_layout(&mut mismatch)
                .unwrap_err()
                .to_string()
                .contains("mismatched")
        );
    }
}
