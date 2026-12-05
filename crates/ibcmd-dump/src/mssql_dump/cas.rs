//! Typed access to the 8.3.27 MSSQL configuration-extension CAS.
//!
//! `ConfigCAS` is not a flat configuration table.  The registry points at a
//! SHA-1 named, raw-deflated manifest.  That manifest maps the configuration's
//! logical storage names to SHA-1 named, raw-deflated payload rows.  Resolving
//! the manifest first is important: fetching all CAS rows and treating their
//! hashes as storage names would mix independent extensions.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail};
use ibcmd_core::storage::{StorageImage, StorageKey, StorageName};

use super::config_rows::BinaryConfigRow;
use super::fetch::{
    BCP_INLINE_QUERY_MAX_CHARS, fetch_binary_rows, run_sql_capture_tsv_with_policy,
    split_selected_file_names_for_bcp_query,
};
use crate::sql::{SqlBackend, SqlExec};
#[cfg(test)]
use ibcmd_core::storage::MAX_STORAGE_ENTRIES;

/// A supported physical MSSQL configuration storage table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MssqlStorageTable {
    Config,
    ConfigSave,
    ConfigCas,
    ConfigCasSave,
}

impl MssqlStorageTable {
    pub const fn sql_name(self) -> &'static str {
        match self {
            Self::Config => "Config",
            Self::ConfigSave => "ConfigSave",
            Self::ConfigCas => "ConfigCAS",
            Self::ConfigCasSave => "ConfigCASSave",
        }
    }

    pub const fn is_content_addressed(self) -> bool {
        matches!(self, Self::ConfigCas)
    }
}

#[cfg(test)]
use ibcmd_mssql_extensions::cas::checked_budget_add;
pub use ibcmd_mssql_extensions::cas::{
    CasGraphError, CasHash, CasManifest, CasManifestEntry, CasStorageRow,
    resolve_cas_storage_image, resolve_cas_storage_image_with_origin,
};
use ibcmd_mssql_extensions::cas::{resolve_sql_cas_dependency_image, validate_content_hash};

#[derive(Clone, Copy)]
enum CasReadMode {
    Standard,
    SqlDependencyScan,
}

fn cas_row_from_binary(row: BinaryConfigRow) -> std::result::Result<CasStorageRow, CasGraphError> {
    if row.part_no != 0 {
        return Err(CasGraphError::InvalidRow {
            hash: row.file_name,
            reason: format!("assembled row has non-zero part {}", row.part_no),
        });
    }
    if row.data_size < 0 || row.data_size as usize != row.binary.len() {
        return Err(CasGraphError::InvalidRow {
            hash: row.file_name,
            reason: format!(
                "DataSize {} does not match {} packed bytes",
                row.data_size,
                row.binary.len()
            ),
        });
    }
    Ok(CasStorageRow {
        hash: CasHash::parse_hex(&row.file_name)?,
        packed: row.binary,
    })
}

/// Fetches the manifest first and then only its referenced CAS rows.
pub fn fetch_cas_storage_image(
    sql: &SqlExec,
    database: &str,
    table: MssqlStorageTable,
    root_hash: CasHash,
) -> Result<StorageImage> {
    Ok(fetch_cas_storage_image_with_manifest(sql, database, table, root_hash)?.0)
}

/// Fetches one reachable CAS graph and retains its configuration identity for
/// extension staging.
pub fn fetch_cas_storage_image_with_manifest(
    sql: &SqlExec,
    database: &str,
    table: MssqlStorageTable,
    root_hash: CasHash,
) -> Result<(StorageImage, CasManifest)> {
    fetch_cas_storage_image_layered(sql, database, table, root_hash, Vec::new())
}

/// As [`fetch_cas_storage_image_with_manifest`], with rows the caller already
/// holds: an extension's staged `ConfigCASSave` namespace, whose rows stand
/// for the `ConfigCAS` rows of the same digest. A row supplied here is used
/// and not fetched; the rest of the graph comes from the table. The root may be
/// a supplied row.
pub fn fetch_cas_storage_image_layered(
    sql: &SqlExec,
    database: &str,
    table: MssqlStorageTable,
    root_hash: CasHash,
    supplied: Vec<CasStorageRow>,
) -> Result<(StorageImage, CasManifest)> {
    fetch_cas_storage_image_for(
        sql,
        database,
        table,
        root_hash,
        supplied,
        CasReadMode::Standard,
    )
}

/// Reads a persisted SQL extension graph for dependency inspection, including
/// legacy formats whose write and activation paths require the standard decoder.
pub fn fetch_sql_cas_dependency_image(
    sql: &SqlExec,
    database: &str,
    root_hash: CasHash,
) -> Result<StorageImage> {
    Ok(fetch_cas_storage_image_for(
        sql,
        database,
        MssqlStorageTable::ConfigCas,
        root_hash,
        Vec::new(),
        CasReadMode::SqlDependencyScan,
    )?
    .0)
}

fn fetch_cas_storage_image_for(
    sql: &SqlExec,
    database: &str,
    table: MssqlStorageTable,
    root_hash: CasHash,
    supplied: Vec<CasStorageRow>,
    mode: CasReadMode,
) -> Result<(StorageImage, CasManifest)> {
    if !table.is_content_addressed() {
        bail!(
            "{} is not a content-addressed storage table",
            table.sql_name()
        );
    }
    let mut supplied = supplied
        .into_iter()
        .map(|row| (row.hash, row))
        .collect::<BTreeMap<_, _>>();
    let root_row = match supplied.remove(&root_hash) {
        Some(row) => row,
        None => {
            let root_names = BTreeSet::from([root_hash.to_hex()]);
            preflight_cas_fetch(sql, database, table, &root_names)?;
            let root_rows = fetch_binary_rows(sql, database, table.sql_name(), &root_names, false)?;
            let root_rows = root_rows
                .into_iter()
                .map(cas_row_from_binary)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            root_rows
                .into_iter()
                .find(|row| row.hash == root_hash)
                .ok_or(CasGraphError::MissingRoot(root_hash))?
        }
    };
    validate_content_hash(&root_row)?;
    let manifest = match mode {
        CasReadMode::Standard => CasManifest::decode(&root_row.packed)?,
        CasReadMode::SqlDependencyScan => {
            CasManifest::decode_sql_dependency_for_admission(&root_row.packed, &mut || {
                crate::cancel::check()
                    .map_err(|error| CasGraphError::Interrupted(error.to_string()))
            })?
        }
    };
    let referenced = manifest.referenced_hashes();
    if referenced.contains(&root_hash) {
        bail!("CAS root {root_hash} references itself");
    }
    preflight_manifest_names(&manifest)?;
    let child_names = referenced
        .iter()
        .filter(|hash| !supplied.contains_key(hash))
        .map(|hash| hash.to_hex())
        .collect::<BTreeSet<_>>();
    let child_rows = if child_names.is_empty() {
        Vec::new()
    } else {
        preflight_cas_fetch(sql, database, table, &child_names)?;
        fetch_binary_rows(sql, database, table.sql_name(), &child_names, false)?
    };
    let mut rows = vec![root_row];
    rows.extend(
        supplied
            .into_values()
            .filter(|row| referenced.contains(&row.hash)),
    );
    rows.extend(
        child_rows
            .into_iter()
            .map(cas_row_from_binary)
            .collect::<std::result::Result<Vec<_>, _>>()?,
    );
    let image = match mode {
        CasReadMode::Standard => resolve_cas_storage_image(root_hash, rows),
        CasReadMode::SqlDependencyScan => resolve_sql_cas_dependency_image(root_hash, rows),
    }
    .context("failed to resolve selected CAS root")?;
    Ok((image, manifest))
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct CasFetchStats {
    physical_rows: usize,
    logical_rows: usize,
    packed_bytes: usize,
}

fn preflight_cas_fetch(
    sql: &SqlExec,
    database: &str,
    table: MssqlStorageTable,
    selected_hashes: &BTreeSet<String>,
) -> Result<()> {
    if selected_hashes.is_empty() {
        return Ok(());
    }
    let batches = split_selected_file_names_for_bcp_query(
        database,
        table.sql_name(),
        selected_hashes,
        BCP_INLINE_QUERY_MAX_CHARS,
    );
    let mut total = CasFetchStats::default();
    for batch in batches {
        let query = build_cas_fetch_stats_sql(database, table, &batch);
        let batch = match sql.backend() {
            SqlBackend::Client(client) => {
                let rows = client.query_rows(&query, &[])?;
                let [row] = rows.as_slice() else {
                    return Err(CasGraphError::InvalidPreflightOutput(format!(
                        "{} aggregate rows",
                        rows.len()
                    ))
                    .into());
                };
                let count = |index: usize| -> Result<usize> {
                    usize::try_from(row.i64(index)?)
                        .map_err(|_| anyhow::anyhow!("negative CAS preflight count"))
                };
                CasFetchStats {
                    physical_rows: count(0)?,
                    logical_rows: count(1)?,
                    packed_bytes: count(2)?,
                }
            }
            SqlBackend::Tools(tools) => {
                let stdout = run_sql_capture_tsv_with_policy(
                    &tools.sqlcmd,
                    sql.server(),
                    sql.user(),
                    sql.password(),
                    sql.trust_server_certificate(),
                    &query,
                )?;
                parse_cas_fetch_stats(&stdout)?
            }
        };
        total.physical_rows = total
            .physical_rows
            .checked_add(batch.physical_rows)
            .context("actual CAS physical row count overflows usize")?;
        total.logical_rows = total
            .logical_rows
            .checked_add(batch.logical_rows)
            .context("actual CAS logical row count overflows usize")?;
        total.packed_bytes = total
            .packed_bytes
            .checked_add(batch.packed_bytes)
            .context("actual CAS packed byte count overflows usize")?;
    }
    if total.logical_rows != selected_hashes.len() {
        return Err(CasGraphError::MissingPreflightRows {
            expected: selected_hashes.len(),
            actual: total.logical_rows,
        }
        .into());
    }
    Ok(())
}

fn build_cas_fetch_stats_sql(
    database: &str,
    table: MssqlStorageTable,
    selected_hashes: &BTreeSet<String>,
) -> String {
    let values = selected_hashes
        .iter()
        .map(|value| format!("N'{}'", super::quote_string(value)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "SET NOCOUNT ON;\n\
         SELECT COUNT_BIG(*) AS physical_rows,\n\
                COUNT_BIG(DISTINCT FileName) AS logical_rows,\n\
                COALESCE(SUM(CONVERT(decimal(38,0), DATALENGTH(BinaryData))), 0) AS packed_bytes\n\
         FROM {}\n\
         WHERE FileName IN ({values});",
        super::qualified_storage_table(database, table.sql_name())
    )
}

fn parse_cas_fetch_stats(stdout: &str) -> std::result::Result<CasFetchStats, CasGraphError> {
    let mut parsed = None;
    for line in stdout.lines().map(str::trim_end) {
        if line.trim().is_empty()
            || line.contains("physical_rows")
            || line.chars().all(|ch| ch == '-' || ch == '\t' || ch == ' ')
        {
            continue;
        }
        let fields = line.split('\t').map(str::trim).collect::<Vec<_>>();
        if fields.len() != 3 {
            continue;
        }
        let values = fields
            .iter()
            .map(|value| value.parse::<usize>())
            .collect::<std::result::Result<Vec<_>, _>>();
        let Ok(values) = values else {
            continue;
        };
        if parsed.is_some() {
            return Err(CasGraphError::InvalidPreflightOutput(
                "more than one aggregate row".to_owned(),
            ));
        }
        parsed = Some(CasFetchStats {
            physical_rows: values[0],
            logical_rows: values[1],
            packed_bytes: values[2],
        });
    }
    parsed
        .ok_or_else(|| CasGraphError::InvalidPreflightOutput("aggregate row is missing".to_owned()))
}

fn preflight_manifest_names(manifest: &CasManifest) -> std::result::Result<(), CasGraphError> {
    let mut retained_name_bytes = 0_usize;
    for entry in manifest.entries() {
        StorageName::new(&entry.logical_name)?;
        StorageKey::new(&entry.logical_name)?;
        retained_name_bytes = entry
            .logical_name
            .len()
            .checked_mul(2)
            .and_then(|increment| retained_name_bytes.checked_add(increment))
            .ok_or(ibcmd_core::storage::StorageBuildError::RetainedByteCountOverflow)?;
    }
    Ok(())
}

#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
fn parse_count(value: &str) -> std::result::Result<usize, CasGraphError> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CasGraphError::InvalidManifest(
            "mapping count is not an unsigned integer".to_owned(),
        ));
    }
    value
        .parse()
        .map_err(|_| CasGraphError::InvalidManifest("mapping count does not fit usize".to_owned()))
}

#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
fn parse_quoted_string(value: &str) -> Option<String> {
    let value = value.trim();
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut output = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            chars.next_if_eq(&'"')?;
        }
        output.push(ch);
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::DeflateEncoder;

    use super::*;

    #[test]
    fn tools_cas_preflight_obeys_certificate_policy_in_actual_arguments() {
        use super::super::fetch::{begin_subprocess_journal, current_subprocess_calls};
        use crate::sql::{SqlLogin, SqlTarget, SqlTools};
        for trust in [false, true] {
            let missing = std::env::temp_dir()
                .join(format!("ibcmd-cas-tool-missing-{}", uuid::Uuid::new_v4()));
            let _scratch = crate::test_scratch::TestScratch::adopt(&missing);
            let sql = SqlExec::with_tools(
                SqlTarget {
                    server: "must-not-connect".into(),
                    database: None,
                    login: SqlLogin::Integrated,
                    trust_server_certificate: trust,
                },
                SqlTools {
                    sqlcmd: missing.clone(),
                    bcp: missing,
                },
            );
            let guard =
                begin_subprocess_journal("<password-source:none>", "fake", "db", None).unwrap();
            let hashes = BTreeSet::from(["e1a4957cd700e47cea9ad20e66d489f9e5b0bac2".to_owned()]);
            assert!(
                preflight_cas_fetch(&sql, "db", MssqlStorageTable::ConfigCas, &hashes).is_err()
            );
            let calls = current_subprocess_calls();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].arguments.iter().any(|x| x == "-C"), trust);
            assert_eq!(calls[0].status, "failed");
            assert!(calls[0].exit_code.is_none());
            guard
                .finish_failed(&anyhow::anyhow!("intentional missing tool"))
                .unwrap();
        }
    }

    fn deflate(value: &[u8]) -> Vec<u8> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(value).unwrap();
        encoder.finish().unwrap()
    }

    fn base64(hash: CasHash) -> String {
        ibcmd_1c_text::encode_base64(hash.as_bytes())
    }

    fn row(plain: &[u8]) -> CasStorageRow {
        let packed = deflate(plain);
        CasStorageRow::new(CasHash::for_packed_bytes(&packed), packed)
    }

    fn manifest(entries: &[(&str, CasHash)]) -> CasStorageRow {
        manifest_with_format(entries, 80_324)
    }

    fn manifest_with_format(entries: &[(&str, CasHash)], storage_format: u32) -> CasStorageRow {
        assert!(
            !entries.is_empty(),
            "a native configinfo always maps its root UUID"
        );
        let configuration_id = "00000000-0000-0000-0000-000000000001";
        let mut mappings = if entries.iter().any(|(name, _)| *name == configuration_id) {
            Vec::new()
        } else {
            vec![(configuration_id, entries[0].1)]
        };
        mappings.extend_from_slice(entries);
        mappings.sort_by_key(|(name, _)| *name);
        let fields = mappings
            .iter()
            .map(|(name, hash)| format!(",\"{}\",{}", name.replace('"', "\"\""), base64(*hash)))
            .collect::<String>();
        row(format!(
            "{{0,{{216,0,{{{storage_format},0}}}}}},\r\n{{2,{configuration_id},}},\r\n{{{}{fields}}}",
            mappings.len()
        )
        .as_bytes())
    }

    #[test]
    fn general_cas_resolution_refuses_legacy_sql_dependency_manifests() {
        let content = row(b"dependency configuration");
        for format in [80_313, 80_317, 80_320] {
            let root = manifest_with_format(&[("dependency", content.hash)], format);
            assert!(matches!(
                CasManifest::decode(&root.packed),
                Err(CasGraphError::InvalidManifest(_))
            ));
            assert!(matches!(
                resolve_cas_storage_image(root.hash, [root.clone(), content.clone()]),
                Err(CasGraphError::InvalidManifest(_))
            ));
            assert!(
                ibcmd_mssql_extensions::cas::resolve_file_cas_storage_image(
                    root.hash,
                    [root.clone(), content.clone()]
                )
                .is_err()
            );
            let image =
                resolve_sql_cas_dependency_image(root.hash, [root.clone(), content.clone()])
                    .unwrap();
            assert!(image.entries().iter().any(|entry| {
                entry.logical_name().as_str() == "dependency"
                    && entry.unpacked_payload() == b"dependency configuration"
            }));
            assert!(resolve_sql_cas_dependency_image(root.hash, [root.clone()]).is_err());
            let mut corrupted = content.clone();
            corrupted.packed.push(0);
            assert!(resolve_sql_cas_dependency_image(root.hash, [root, corrupted]).is_err());
        }
        let unknown = manifest_with_format(&[("dependency", content.hash)], 80_314);
        assert!(resolve_sql_cas_dependency_image(unknown.hash, [unknown, content]).is_err());
    }

    #[test]
    fn storage_table_boundary_names_all_four_tables() {
        assert_eq!(MssqlStorageTable::Config.sql_name(), "Config");
        assert_eq!(MssqlStorageTable::ConfigSave.sql_name(), "ConfigSave");
        assert_eq!(MssqlStorageTable::ConfigCas.sql_name(), "ConfigCAS");
        assert_eq!(MssqlStorageTable::ConfigCasSave.sql_name(), "ConfigCASSave");
        assert!(!MssqlStorageTable::Config.is_content_addressed());
        assert!(MssqlStorageTable::ConfigCas.is_content_addressed());
        assert!(!MssqlStorageTable::ConfigCasSave.is_content_addressed());
    }

    #[test]
    fn fetch_rejects_namespaced_config_cas_save_before_launching_tools() {
        let root = CasHash::parse_hex("e1a4957cd700e47cea9ad20e66d489f9e5b0bac2").unwrap();
        let sql = crate::sql::SqlExec::from_options(crate::sql::SqlOptions::integrated(
            "localhost",
            Some(std::path::Path::new("does-not-exist-sqlcmd")),
        ))
        .unwrap();
        let error = fetch_cas_storage_image(&sql, "TestDb", MssqlStorageTable::ConfigCasSave, root)
            .unwrap_err();
        assert!(error.to_string().contains("not a content-addressed"));
    }

    #[test]
    fn cas_hash_hex_boundary_is_exact_and_canonical() {
        let value = "E1A4957CD700E47CEA9AD20E66D489F9E5B0BAC2";
        let hash = CasHash::parse_hex(value).unwrap();
        assert_eq!(hash.to_hex(), value.to_ascii_lowercase());
        assert!(CasHash::parse_hex("e1a4957c").is_err());
        assert!(CasHash::parse_hex("z1a4957cd700e47cea9ad20e66d489f9e5b0bac2").is_err());
    }

    #[test]
    fn selected_root_isolated_from_other_extension_rows() {
        let alpha = row(b"alpha payload");
        let beta = row(b"beta payload");
        let alpha_root = manifest(&[("alpha", alpha.hash)]);
        let beta_root = manifest(&[("beta", beta.hash)]);

        let image = resolve_cas_storage_image(
            alpha_root.hash,
            vec![beta_root, beta, alpha_root.clone(), alpha.clone()],
        )
        .unwrap();

        assert_eq!(image.len(), 2);
        let alpha_entry = image
            .entries()
            .iter()
            .find(|entry| entry.logical_name().as_str() == "alpha")
            .unwrap();
        assert_eq!(alpha_entry.packed_payload(), alpha.packed);
        assert_eq!(alpha_entry.unpacked_payload(), b"alpha payload");
        assert_eq!(alpha_entry.attributes(), alpha.hash.as_bytes());
    }

    #[test]
    fn shared_content_hash_can_back_distinct_logical_files() {
        let content = row(b"same bytes");
        let root = manifest(&[("first", content.hash), ("second", content.hash)]);
        let image = resolve_cas_storage_image(root.hash, vec![root.clone(), content]).unwrap();
        assert_eq!(image.len(), 3);
        assert!(
            image
                .entries()
                .iter()
                .any(|entry| entry.logical_key().as_str() == "first")
        );
        assert!(
            image
                .entries()
                .iter()
                .any(|entry| entry.logical_key().as_str() == "second")
        );
    }

    #[test]
    fn minimal_manifest_resolves_without_unrelated_rows() {
        let configuration = row(b"configuration");
        let unrelated = row(b"not reachable");
        let root = manifest(&[("00000000-0000-0000-0000-000000000001", configuration.hash)]);
        let image =
            resolve_cas_storage_image(root.hash, vec![root.clone(), configuration, unrelated])
                .unwrap();
        assert_eq!(image.len(), 1);
    }

    #[test]
    fn missing_referenced_content_is_a_typed_error() {
        let absent = row(b"absent");
        let root = manifest(&[("missing", absent.hash)]);
        assert!(matches!(
            resolve_cas_storage_image(root.hash, vec![root.clone()]),
            Err(CasGraphError::MissingContent { hash, .. }) if hash == absent.hash
        ));
    }

    #[test]
    fn rejects_hash_mismatch_and_malformed_manifest() {
        let content = row(b"content");
        let root = manifest(&[("content", content.hash)]);
        let corrupt = CasStorageRow::new(content.hash, deflate(b"different"));
        assert!(matches!(
            resolve_cas_storage_image(root.hash, vec![root.clone(), corrupt]),
            Err(CasGraphError::HashMismatch { .. })
        ));

        let malformed = row(b"{0,{216,0,{80324,0}}},{2,x,},{2,\"only-one\"}");
        assert!(matches!(
            resolve_cas_storage_image(malformed.hash, vec![malformed.clone()]),
            Err(CasGraphError::InvalidManifest(_))
        ));
    }

    #[test]
    fn rejects_incomplete_manifest_by_actual_fields_before_mapping_allocation() {
        let root = row(format!(
            "{{0,{{216,0,{{80324,0}}}}}},{{2,00000000-0000-0000-0000-000000000000,}},{{{}}}",
            MAX_STORAGE_ENTRIES + 1
        )
        .as_bytes());
        assert!(matches!(
            resolve_cas_storage_image(root.hash, vec![root.clone()]),
            Err(CasGraphError::InvalidManifest(reason))
                if reason.contains("mapping fields")
        ));
    }

    #[test]
    fn parses_preflight_stats_and_rejects_resource_overflow() {
        let stdout = "physical_rows\tlogical_rows\tpacked_bytes\n-------------\t------------\t------------\n2\t1\t4096\n";
        assert_eq!(
            parse_cas_fetch_stats(stdout).unwrap(),
            CasFetchStats {
                physical_rows: 2,
                logical_rows: 1,
                packed_bytes: 4096,
            }
        );
        assert!(matches!(
            checked_budget_add(8, 5, 10, "fixture"),
            Err(CasGraphError::ResourceBudgetExceeded {
                resource: "fixture",
                maximum: 10,
                actual: 13,
            })
        ));
    }

    #[test]
    fn preflight_sql_quotes_database_and_selected_hashes() {
        let selected = BTreeSet::from(["abc'def".to_owned()]);
        let sql = build_cas_fetch_stats_sql("db]name", MssqlStorageTable::ConfigCas, &selected);
        assert!(sql.contains("FROM [db]]name].dbo.[ConfigCAS]"));
        assert!(sql.contains("FileName IN (N'abc''def')"));
    }

    #[test]
    fn rejects_duplicate_logical_names() {
        let first = row(b"one");
        let second = row(b"two");
        let root = manifest(&[("same", first.hash), ("same", second.hash)]);
        let error =
            resolve_cas_storage_image(root.hash, vec![root.clone(), first, second]).unwrap_err();
        match error {
            CasGraphError::DuplicateLogicalName(name) => assert_eq!(name, "same"),
            CasGraphError::InvalidManifest(_) => {}
            other => panic!("unexpected error: {other}"),
        }
    }
}
