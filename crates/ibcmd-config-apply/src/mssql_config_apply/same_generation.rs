//! Exact ordinary full-stage reuse of an active configuration generation.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{CACHE_ORDER, MOBILE_VERSIONS, SI_VERSIONS, configuration_rows},
};
use sha2::{Digest, Sha256};

use super::{
    model::{RowMeta, hex_lower},
    sqlgen,
    versions::VersionsRow,
};
use crate::{
    snapshot::{
        logical_stored_row,
        mssql::{SelectedGuardScope, SelectedTable, guard_named_rows, read_named_rows},
    },
    sql::SqlClient,
};

pub(super) struct StageFacts<'a> {
    pub(super) active: &'a [RowMeta],
    pub(super) staged: &'a [RowMeta],
    pub(super) active_versions: &'a VersionsRow,
    pub(super) staged_versions: &'a VersionsRow,
    pub(super) deleted_packed: &'a [u8],
    pub(super) no_history: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Proof {
    active: Vec<RowMeta>,
    staged: Vec<RowMeta>,
}

type Groups<'a> = BTreeMap<String, Vec<&'a RowMeta>>;

fn groups(rows: &[RowMeta]) -> Result<Groups<'_>> {
    let mut result: Groups<'_> = BTreeMap::new();
    for row in rows {
        ensure!(
            !row.name.is_empty()
                && row.name.encode_utf16().count() <= 128
                && !row.name.contains('\0')
                && row.part >= 0
                && row.data_size >= 0
                && row.byte_len >= 0
                && row.sha256.len() == 64
                && row.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                && [&row.creation, &row.modified]
                    .iter()
                    .all(|text| !text.is_empty() && text.len() <= 27 && text.is_ascii()),
            "same-generation stage contains malformed physical metadata"
        );
        result.entry(row.name.to_lowercase()).or_default().push(row);
    }
    for (name, parts) in &mut result {
        parts.sort_by_key(|row| row.part);
        let first = parts.first().context("empty same-generation row group")?;
        let mut size = 0i64;
        for (index, row) in parts.iter().enumerate() {
            ensure!(
                usize::try_from(row.part)? == index
                    && row.name == first.name
                    && row.data_size == first.data_size,
                "same-generation row {name} has incomplete or ambiguous parts"
            );
            size = size
                .checked_add(row.byte_len)
                .context("same-generation logical row size overflow")?;
        }
        ensure!(
            size == first.data_size,
            "same-generation row {name} is incomplete"
        );
    }
    Ok(result)
}

/// Bind a complete logical payload read separately from the row metadata to
/// every physical part the planning census observed, without a size cap.
pub(super) fn bind_logical(rows: &[RowMeta], name: &str, packed: &[u8]) -> Result<()> {
    let relevant = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .cloned()
        .collect::<Vec<_>>();
    let inventory = groups(&relevant)?;
    let parts = inventory
        .get(&name.to_lowercase())
        .context("same-generation service row missing")?;
    let mut at = 0usize;
    for part in parts {
        let end = at
            .checked_add(usize::try_from(part.byte_len)?)
            .context("same-generation service size overflow")?;
        let bytes = packed
            .get(at..end)
            .context("same-generation service read is incomplete")?;
        ensure!(
            hex_lower(&Sha256::digest(bytes)).eq_ignore_ascii_case(&part.sha256),
            "same-generation service bytes changed after the census"
        );
        at = end;
    }
    ensure!(
        at == packed.len(),
        "same-generation service read has extra bytes"
    );
    Ok(())
}

/// Read only the needed logical service, retaining the existing fast
/// one-part path and assembling an arbitrary complete multipart row when
/// required. Its digest is bound to the planning metadata census.
pub(super) fn read_bound_service(
    client: &dyn SqlClient,
    database: &str,
    table: SelectedTable,
    name: &str,
    metadata: &[RowMeta],
) -> Result<Vec<u8>> {
    let parts = metadata
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .collect::<Vec<_>>();
    ensure!(
        !parts.is_empty(),
        "{table_name}.{name} is missing",
        table_name = table.sql_name()
    );
    let packed = if parts.len() == 1 && parts[0].part == 0 {
        super::read_blob(client, database, table.sql_name(), name)?
            .with_context(|| format!("{}.{name} is missing", table.sql_name()))?
    } else {
        let rows = read_named_rows(client, database, table, &BTreeSet::from([name.into()]))?;
        logical_stored_row(table.sql_name(), &rows, name)?
            .with_context(|| format!("{}.{name} is missing", table.sql_name()))?
    };
    bind_logical(metadata, name, &packed)?;
    Ok(packed)
}

/// Bind the mobile epoch to full physical parts, including timestamps and
/// attributes for exact recovery. The legacy digest-only write can otherwise
/// delete an unexpected extra part that appeared after planning.
pub(super) fn plan_mobile_epoch(
    client: &dyn SqlClient,
    database: &str,
) -> Result<(String, sqlgen::LogicalServiceRewrite)> {
    let names = BTreeSet::from([MOBILE_VERSIONS.to_owned()]);
    let before = read_named_rows(client, database, SelectedTable::Files, &names)?;
    let current = logical_stored_row("Files", &before, MOBILE_VERSIONS)?
        .context("same-generation mobile service preimage missing")?;
    let old = super::versions::marker_fields(&current)?;
    let fresh = loop {
        let id = uuid::Uuid::new_v4();
        if !old
            .iter()
            .skip(1)
            .any(|v| uuid::Uuid::parse_str(v).ok() == Some(id))
        {
            break id;
        }
    };
    let next = super::versions::mobile_versions_prepend(&current, fresh)?;
    let guard = guard_named_rows(
        SelectedGuardScope::Mobile,
        SelectedTable::Files,
        &names,
        &before,
    )?;
    Ok((
        guard,
        sqlgen::LogicalServiceRewrite::new(sqlgen::LogicalServiceTable::Files, before, next, true)?,
    ))
}

fn same_payload(left: &RowMeta, right: &RowMeta) -> bool {
    left.name == right.name
        && left.part == right.part
        && left.attributes == right.attributes
        && left.data_size == right.data_size
        && left.byte_len == right.byte_len
        && left.sha256.eq_ignore_ascii_case(&right.sha256)
}

pub(super) fn prove(facts: StageFacts<'_>) -> Result<Proof> {
    ensure!(
        facts.no_history
            && !facts.active_versions.generation.is_nil()
            && facts.active_versions == facts.staged_versions,
        "staged generation reuses an active generation with changed history or versions"
    );
    let active = groups(facts.active)?;
    let staged = groups(facts.staged)?;
    ensure!(
        !active.contains_key(configuration_rows::DELETED)
            && active.len().checked_add(1) == Some(staged.len()),
        "same-generation stage lacks a complete identical inventory and explicit deletion list"
    );
    for name in [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
    ] {
        ensure!(
            active.contains_key(name),
            "active same-generation service {name} is missing"
        );
    }
    let mut listed = BTreeSet::new();
    for (name, _) in &facts.active_versions.entries {
        let key = name.to_lowercase();
        ensure!(
            active.contains_key(&key) && listed.insert(key),
            "same-generation versions inventory is incomplete or duplicated"
        );
    }
    ensure!(
        facts.active_versions.entries.len().checked_add(1) == Some(facts.active_versions.count),
        "same-generation versions count differs"
    );
    ensure!(
        staged
            .get(configuration_rows::DELETED)
            .is_some_and(|parts| parts
                .iter()
                .all(|row| row.name == configuration_rows::DELETED)),
        "same-generation explicit deletion list has an unexpected physical name"
    );
    bind_logical(
        facts.staged,
        configuration_rows::DELETED,
        facts.deleted_packed,
    )?;
    ensure!(
        ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(facts.deleted_packed)?)?
            .is_empty(),
        "same-generation stage has a nonempty deletion list"
    );
    for (name, before) in &active {
        let after = staged
            .get(name)
            .context("same-generation stage omitted an active logical row")?;
        ensure!(
            before.len() == after.len()
                && before
                    .iter()
                    .zip(after)
                    .all(|(old, new)| same_payload(old, new)),
            "same-generation stage changed an active payload or non-clock header"
        );
    }
    Ok(Proof {
        active: facts.active.to_vec(),
        staged: facts.staged.to_vec(),
    })
}

impl Proof {
    /// Keep this admission tied to ordinary header promotion and the known SI
    /// and mobile epoch only; no unrelated cache repair, DDL or lifecycle
    /// action may ride along under a reused generation.
    pub(super) fn require_script(&self, input: &sqlgen::ScriptInputs) -> Result<()> {
        let deleted_parts = self.staged.len() - self.active.len();
        ensure!(
            input.staged.rows == self.staged.len() as i64
                && input.replaced.rows == self.active.len() as i64
                && input.consumed_names == [configuration_rows::DELETED]
                && input.consumed_row_count == deleted_parts as i64
                && !input.clear_params_marker
                && input.special_params.rows == 0
                && input.special_config.rows == 0
                && input.structure_sql.is_none()
                && input.generations.is_empty()
                && input.help_fold_aliases.is_empty()
                && !input.reset_change_registrations
                && input.new_registrations.is_empty()
                && input.nodes.is_empty()
                && input.nodes_seen == 0
                && input.registration_additions.is_empty()
                && input.registration_rows_expected == 0
                && input.registration_file_rows_expected == 0
                && input.plan_node_counts.is_empty()
                && input.extra_changed_objects.is_empty()
                && input.appended_files.is_empty()
                && input.appended_registration_ids.is_none()
                && input.removed_rows.is_empty()
                && input.dropped_rows.is_empty()
                && input.params_rewrites.is_empty()
                && input.files_rewrites.is_empty()
                && !input.help_services_guard_sql.is_empty(),
            "same-generation publication contains unmeasured service, structural or registration writes"
        );
        let mut expected: BTreeSet<_> = CACHE_ORDER
            .iter()
            .copied()
            .chain([SI_VERSIONS])
            .map(str::to_ascii_lowercase)
            .collect();
        let mut mobile = false;
        for rewrite in &input.help_service_rewrites {
            let name = &rewrite
                .before
                .first()
                .context("same-generation cache preimage missing")?
                .name;
            let before = logical_stored_row(rewrite.table.sql_name(), &rewrite.before, name)?
                .context("same-generation cache payload missing")?;
            if rewrite.table == sqlgen::LogicalServiceTable::Files {
                ensure!(
                    name == MOBILE_VERSIONS
                        && !mobile
                        && rewrite.set_creation
                        && before != rewrite.new_bytes,
                    "same-generation publication contains an unclassified Files write"
                );
                let next = super::versions::marker_fields(&rewrite.new_bytes)?;
                let head = uuid::Uuid::parse_str(
                    next.get(1)
                        .context("same-generation mobile epoch has no fresh head")?,
                )?;
                let old = super::versions::marker_fields(&before)?;
                ensure!(
                    !head.is_nil()
                        && !old
                            .iter()
                            .skip(1)
                            .any(|v| uuid::Uuid::parse_str(v).ok() == Some(head))
                        && rewrite.new_bytes
                            == super::versions::mobile_versions_prepend(&before, head)?,
                    "same-generation mobile epoch does not preserve the prior ring"
                );
                mobile = true;
                continue;
            }
            ensure!(
                expected.remove(&name.to_ascii_lowercase()),
                "same-generation publication contains an unclassified cache write"
            );
            if name.eq_ignore_ascii_case(SI_VERSIONS) {
                ensure!(
                    !rewrite.set_creation && before != rewrite.new_bytes,
                    "same-generation epoch changes its Creation clock"
                );
                super::si::validate_cache_versions(&before)?;
                super::si::validate_cache_versions(&rewrite.new_bytes)?;
            } else {
                ensure!(
                    rewrite.set_creation && before == rewrite.new_bytes,
                    "same-generation publication changes a cache payload"
                );
            }
        }
        ensure!(
            expected.is_empty() && mobile,
            "same-generation publication lacks a complete cache epoch"
        );
        Ok(())
    }

    /// The ordinary transaction already owns exclusive locks on both tables.
    /// Compare complete binary names, physical headers and cryptographic
    /// payload digests against the exact planned censuses, including the
    /// explicit deleted row. Aggregate/replaced-only fingerprints are not
    /// sufficient: a new unrelated active row must be seen as drift.
    pub(super) fn guard_sql(&self) -> Result<String> {
        let mut sql =
            String::from("-- exact identical-generation Config and ConfigSave censuses\n");
        sql.push_str(super::first::repair_catalog_visibility_sql());
        writeln!(sql,"IF EXISTS (SELECT 1 FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN (N'Config',N'ConfigSave',N'Params',N'Files',N'SchemaStorage',N'DBSchema',N'_ExtensionsInfo',N'_ExtensionsInfoNGS',N'_ExtensionsRestruct',N'_ExtensionsRestructNGS')) THROW {}, 'same-generation service census may be row-filtered', 1;",sqlgen::code::ACTIVE_DRIFTED).unwrap();
        writeln!(sql,"IF EXISTS (SELECT 1 FROM sys.triggers tr WHERE tr.is_disabled=0 AND (tr.parent_class=0 OR tr.parent_id IN (OBJECT_ID(N'dbo.Config'),OBJECT_ID(N'dbo.ConfigSave'),OBJECT_ID(N'dbo.Params'),OBJECT_ID(N'dbo.Files')))) THROW {}, 'same-generation publication has unmeasured database callbacks', 1;",sqlgen::code::ACTIVE_DRIFTED).unwrap();
        for (table, temp, rows, code) in [
            (
                "Config",
                "#ibcmd_identical_config",
                &self.active,
                sqlgen::code::ACTIVE_DRIFTED,
            ),
            (
                "ConfigSave",
                "#ibcmd_identical_stage",
                &self.staged,
                sqlgen::code::STAGE_DRIFTED,
            ),
        ] {
            append_census_guard(&mut sql, table, temp, rows, code)?;
        }
        sql.push_str("DROP TABLE #ibcmd_identical_config;\n");
        writeln!(sql,"IF EXISTS (SELECT 1 FROM dbo.Params WHERE FileName=N'DynamicallyUpdated' OR FileName LIKE {}) THROW {}, 'same-generation dynamic state appeared', 1;",sqlgen::ALIAS_PATTERN,sqlgen::code::SPECIAL_DRIFTED).unwrap();
        sql.push_str("IF OBJECT_ID(N'dbo._ConfigChngR',N'U') IS NOT NULL OR OBJECT_ID(N'dbo._ConfigChngR_ExtProps',N'U') IS NOT NULL OR EXISTS (SELECT 1 FROM dbo._ExtensionsInfo WITH (UPDLOCK,HOLDLOCK)) OR EXISTS (SELECT 1 FROM dbo._ExtensionsInfoNGS WITH (UPDLOCK,HOLDLOCK)) OR EXISTS (SELECT 1 FROM dbo._ExtensionsRestruct WITH (UPDLOCK,HOLDLOCK)) OR EXISTS (SELECT 1 FROM dbo._ExtensionsRestructNGS WITH (UPDLOCK,HOLDLOCK)) THROW 57316, 'same-generation registration or extension state changed', 1;\n");
        Ok(sql)
    }

    pub(super) fn postcondition_sql(&self) -> String {
        let mut sql = String::new();
        let deleted = hex_lower(
            &configuration_rows::DELETED
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
        let expected = format!(
            "SELECT {CENSUS_COLUMNS} FROM #ibcmd_identical_stage WHERE NameBytes<>0x{deleted}"
        );
        append_census_assertion(
            &mut sql,
            "Config",
            &expected,
            self.active.len(),
            sqlgen::code::POSTCONDITION,
        );
        sql.push_str("DROP TABLE #ibcmd_identical_stage;\n");
        sql
    }
}

const CENSUS_COLUMNS: &str =
    "NameBytes, NameLength, PartNo, Attributes, DataSize, ByteLen, Created, Modified, PayloadSha";

fn append_census_guard(
    sql: &mut String,
    table: &str,
    temp: &str,
    rows: &[RowMeta],
    code: u32,
) -> Result<()> {
    writeln!(sql,"CREATE TABLE {temp} (NameBytes varbinary(256) NOT NULL, NameLength int NOT NULL, PartNo int NOT NULL, Attributes smallint NOT NULL, DataSize bigint NOT NULL, ByteLen bigint NOT NULL, Created varbinary(27) NOT NULL, Modified varbinary(27) NOT NULL, PayloadSha binary(32) NOT NULL, PRIMARY KEY(NameBytes,NameLength,PartNo));").unwrap();
    // The SQL Server VALUES constructor has a 1000-row statement limit,
    // not a configuration size limit. Use set comparisons, not one scan per
    // descriptor part, so large exact stages remain practical.
    for batch in rows.chunks(1000) {
        writeln!(sql, "INSERT INTO {temp} VALUES").unwrap();
        for (index, row) in batch.iter().enumerate() {
            let name = row
                .name
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            writeln!(
                sql,
                "(0x{},{},{},{},{},{},0x{},0x{},0x{}){}",
                hex_lower(&name),
                name.len(),
                row.part,
                row.attributes,
                row.data_size,
                row.byte_len,
                hex_lower(row.creation.as_bytes()),
                hex_lower(row.modified.as_bytes()),
                row.sha256,
                if index + 1 == batch.len() { ";" } else { "," }
            )
            .unwrap();
        }
    }
    let expected = format!("SELECT {CENSUS_COLUMNS} FROM {temp}");
    append_census_assertion(sql, table, &expected, rows.len(), code);
    Ok(())
}

fn append_census_assertion(sql: &mut String, table: &str, expected: &str, count: usize, code: u32) {
    let actual = format!(
        "SELECT CONVERT(varbinary(max),FileName),DATALENGTH(FileName),PartNo,CONVERT(smallint,Attributes),CONVERT(bigint,DataSize),CONVERT(bigint,DATALENGTH(BinaryData)),CONVERT(varbinary(27),CONVERT(varchar(27),Creation,121)),CONVERT(varbinary(27),CONVERT(varchar(27),Modified,121)),CONVERT(binary(32),HASHBYTES('SHA2_256',BinaryData)) FROM dbo.{table} WITH (UPDLOCK,HOLDLOCK)"
    );
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo.{table} WITH (UPDLOCK,HOLDLOCK)) <> {count} OR EXISTS ({actual} EXCEPT {expected}) OR EXISTS ({expected} EXCEPT {actual}) THROW {code}, 'same-generation complete {table} census drifted', 1;").unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::{names::deflate, service_cache::configuration_rows};
    use sha2::{Digest, Sha256};
    use uuid::Uuid;

    fn row(name: &str, part: i32, total: i64, bytes: &[u8]) -> RowMeta {
        RowMeta {
            name: name.into(),
            part,
            data_size: total,
            byte_len: bytes.len() as i64,
            attributes: 0,
            creation: "2026-12-03 10:20:30".into(),
            modified: "2026-12-03 10:20:30".into(),
            sha256: super::super::model::hex_lower(&Sha256::digest(bytes)),
        }
    }
    fn sample() -> (Vec<RowMeta>, Vec<RowMeta>, VersionsRow, Vec<u8>) {
        let object = Uuid::new_v4().to_string();
        let active = vec![
            row(configuration_rows::ROOT, 0, 1, b"r"),
            row(configuration_rows::VERSION, 0, 1, b"v"),
            row(configuration_rows::VERSIONS, 0, 1, b"m"),
            row(&object, 0, 3, b"ab"),
            row(&object, 1, 3, b"c"),
        ];
        let versions = VersionsRow {
            generation: Uuid::new_v4(),
            count: 5,
            entries: vec![
                (configuration_rows::ROOT.into(), Uuid::nil()),
                (configuration_rows::VERSION.into(), Uuid::nil()),
                (configuration_rows::VERSIONS.into(), Uuid::new_v4()),
                (object, Uuid::new_v4()),
            ],
        };
        let mut staged = active.clone();
        for row in &mut staged {
            row.creation = "2026-12-03 12:20:30".into();
            row.modified = "2026-12-03 12:20:30".into();
        }
        let deleted = deflate(b"0").unwrap();
        staged.push(row(
            configuration_rows::DELETED,
            0,
            deleted.len() as i64,
            &deleted,
        ));
        (active, staged, versions, deleted)
    }

    #[test]
    fn a_complete_identical_stage_allows_timestamp_promotion() {
        let (active, staged, versions, deleted) = sample();
        prove(StageFacts {
            active: &active,
            staged: &staged,
            active_versions: &versions,
            staged_versions: &versions,
            deleted_packed: &deleted,
            no_history: true,
        })
        .unwrap();
    }

    #[test]
    fn incomplete_changed_or_ambiguous_same_generation_rows_refuse() {
        let (active, staged, versions, deleted) = sample();
        let invalid = |active: &[RowMeta],
                       stage: &[RowMeta],
                       stage_versions: &VersionsRow,
                       deletion: &[u8],
                       no_history| {
            assert!(
                prove(StageFacts {
                    active,
                    staged: stage,
                    active_versions: &versions,
                    staged_versions: stage_versions,
                    deleted_packed: deletion,
                    no_history
                })
                .is_err()
            );
        };
        for index in [0, 3, 4, 5] {
            let mut altered = staged.clone();
            altered.remove(index);
            invalid(&active, &altered, &versions, &deleted, true);
        }
        let mut altered = staged.clone();
        altered.push(row("unrelated", 0, 1, b"x"));
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered.push(staged[3].clone());
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered[4].part = 2;
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered[4].sha256 = hex_lower(&Sha256::digest(b"z"));
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered[4].attributes = 1;
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered[4].name = altered[4].name.to_ascii_uppercase();
        invalid(&active, &altered, &versions, &deleted, true);
        let mut altered = staged.clone();
        altered[4].data_size += 1;
        invalid(&active, &altered, &versions, &deleted, true);
        let mut active_extra = active.clone();
        active_extra.push(row("unrelated", 0, 1, b"x"));
        invalid(&active_extra, &staged, &versions, &deleted, true);
        let mut changed_versions = versions.clone();
        changed_versions.entries[0].1 = Uuid::new_v4();
        invalid(&active, &staged, &changed_versions, &deleted, true);
        let mut changed_versions = versions.clone();
        changed_versions
            .entries
            .push(changed_versions.entries[0].clone());
        changed_versions.count += 1;
        invalid(&active, &staged, &changed_versions, &deleted, true);
        invalid(&active, &staged, &versions, &deleted, false);
        invalid(&active, &staged, &versions, b"wrong bytes", true);
        for plain in [b"1,\"extra\",0".as_slice(), b"2,\"extra\",0".as_slice()] {
            let wrong = deflate(plain).unwrap();
            let mut altered = staged.clone();
            altered[5] = row(configuration_rows::DELETED, 0, wrong.len() as i64, &wrong);
            invalid(&active, &altered, &versions, &wrong, true);
        }
    }

    #[test]
    fn logical_read_binds_every_part_and_total() {
        let (active, _, _, _) = sample();
        let object = &active[3].name;
        bind_logical(&active, object, b"abc").unwrap();
        assert!(bind_logical(&active, object, b"abz").is_err());
        assert!(bind_logical(&active, object, b"ab").is_err());
        assert!(bind_logical(&active, object, b"abcd").is_err());
    }

    #[test]
    fn complete_census_guard_checks_clock_blobs_and_binary_names_before_and_after_move() {
        let (active, staged, versions, deleted) = sample();
        let proof = prove(StageFacts {
            active: &active,
            staged: &staged,
            active_versions: &versions,
            staged_versions: &versions,
            deleted_packed: &deleted,
            no_history: true,
        })
        .unwrap();
        let guard = proof.guard_sql().unwrap();
        assert!(guard.contains("sys.security_predicates") && guard.contains("sys.triggers"));
        assert!(guard.contains("COUNT_BIG(*) FROM dbo.Config WITH (UPDLOCK,HOLDLOCK)) <> 5"));
        assert!(guard.contains("COUNT_BIG(*) FROM dbo.ConfigSave WITH (UPDLOCK,HOLDLOCK)) <> 6"));
        assert_eq!(guard.matches(" EXCEPT ").count(), 4);
        for column in [
            "CONVERT(varbinary(max),FileName)",
            "DATALENGTH(FileName)",
            "PartNo",
            "Attributes",
            "DataSize",
            "DATALENGTH(BinaryData)",
            "CONVERT(varchar(27),Creation,121)",
            "CONVERT(varchar(27),Modified,121)",
            "HASHBYTES('SHA2_256',BinaryData)",
        ] {
            assert!(
                guard.contains(column),
                "missing exact census field {column}"
            );
        }
        assert!(
            guard.contains("DROP TABLE #ibcmd_identical_config;")
                && !guard.contains("DROP TABLE #ibcmd_identical_stage;")
        );
        let after = proof.postcondition_sql();
        assert_eq!(after.matches(" EXCEPT ").count(), 2);
        assert!(after.contains("COUNT_BIG(*) FROM dbo.Config WITH (UPDLOCK,HOLDLOCK)) <> 5"));
        assert!(
            after
                .contains("#ibcmd_identical_stage WHERE NameBytes<>0x640065006c006500740065006400")
        );
        assert!(after.ends_with("DROP TABLE #ibcmd_identical_stage;\n"));
    }

    #[test]
    fn complete_census_batches_more_than_one_sql_values_constructor() {
        let active = (0..2001)
            .map(|i| row(&format!("row{i}"), 0, 1, b"x"))
            .collect::<Vec<_>>();
        let mut sql = String::new();
        append_census_guard(&mut sql, "Config", "#expected", &active, 1).unwrap();
        assert_eq!(sql.matches("INSERT INTO #expected VALUES").count(), 3);
        assert_eq!(sql.matches("(0x").count(), 2001);
        assert!(sql.contains("<> 2001"));
    }

    fn script_inputs(proof: Proof) -> sqlgen::ScriptInputs {
        use crate::snapshot::{StoredRow, StoredTimestamp};
        let mut map = format!("\u{feff}{{0,{}", CACHE_ORDER.len());
        let mut caches = Vec::new();
        let stored = |name: &str, bytes: Vec<u8>| StoredRow {
            name: name.into(),
            part: 0,
            creation: StoredTimestamp::SqlServer("4026-12-03 10:00:00".into()),
            modified: StoredTimestamp::SqlServer("4026-12-03 10:00:00".into()),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        for (i, name) in CACHE_ORDER.iter().enumerate() {
            map.push_str(&format!(",\"{name}\",{}", Uuid::from_u128(100 + i as u128)));
            let payload = vec![i as u8];
            caches.push(
                sqlgen::LogicalServiceRewrite::new(
                    sqlgen::LogicalServiceTable::Params,
                    vec![stored(name, payload.clone())],
                    payload,
                    true,
                )
                .unwrap(),
            );
        }
        map.push('}');
        let map = map.into_bytes();
        let next = super::super::si::renew_cache_versions(&map).unwrap();
        caches.push(
            sqlgen::LogicalServiceRewrite::new(
                sqlgen::LogicalServiceTable::Params,
                vec![stored(SI_VERSIONS, map)],
                next,
                false,
            )
            .unwrap(),
        );
        let mobile = format!("\u{feff}{{1,{}}}", Uuid::from_u128(500)).into_bytes();
        let next =
            super::super::versions::mobile_versions_prepend(&mobile, Uuid::from_u128(501)).unwrap();
        caches.push(
            sqlgen::LogicalServiceRewrite::new(
                sqlgen::LogicalServiceTable::Files,
                vec![stored(MOBILE_VERSIONS, mobile)],
                next,
                true,
            )
            .unwrap(),
        );
        sqlgen::ScriptInputs {
            database: "lab".into(),
            staged: sqlgen::Fingerprint {
                rows: proof.staged.len() as i64,
                ..Default::default()
            },
            replaced: sqlgen::Fingerprint {
                rows: proof.active.len() as i64,
                ..Default::default()
            },
            consumed_names: vec![configuration_rows::DELETED.into()],
            consumed_row_count: 1,
            identical_generation: Some(proof),
            help_services_guard_sql: "-- exact service preimages\n".into(),
            role_security_post_guard: String::new(),
            help_service_rewrites: caches,
            ..Default::default()
        }
    }

    #[test]
    fn exact_guard_is_inside_locked_ordinary_transaction_and_requires_closed_scope() {
        let (active, staged, versions, deleted) = sample();
        let proof = prove(StageFacts {
            active: &active,
            staged: &staged,
            active_versions: &versions,
            staged_versions: &versions,
            deleted_packed: &deleted,
            no_history: true,
        })
        .unwrap();
        let input = script_inputs(proof);
        let sql = sqlgen::render_apply_script(&input).unwrap();
        let locked = sql
            .find("FROM dbo.ConfigSave WITH (TABLOCKX, HOLDLOCK)")
            .unwrap();
        let guard = sql.find("CREATE TABLE #ibcmd_identical_config").unwrap();
        let write = sql
            .find("DELETE FROM dbo.Config WHERE FileName IN (SELECT FileName FROM dbo.ConfigSave")
            .unwrap();
        let cleanup = sql.find("DELETE FROM dbo.ConfigSave;").unwrap();
        let post = sql.find("DROP TABLE #ibcmd_identical_stage;").unwrap();
        let commit = sql.find("COMMIT TRANSACTION;").unwrap();
        assert!(
            locked < guard && guard < write && write < cleanup && cleanup < post && post < commit
        );
        let mut altered = input.clone();
        altered.structure_sql = Some("-- wrong structural writes\n".into());
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input.clone();
        altered.help_service_rewrites[0].new_bytes.push(1);
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input.clone();
        altered.help_service_rewrites.pop();
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input.clone();
        altered.help_service_rewrites.last_mut().unwrap().new_bytes = b"unmeasured mobile".to_vec();
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input.clone();
        altered.generations.push(Uuid::new_v4());
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input.clone();
        altered.reset_change_registrations = true;
        assert!(sqlgen::render_apply_script(&altered).is_err());
        let mut altered = input;
        altered.staged.rows -= 1;
        assert!(sqlgen::render_apply_script(&altered).is_err());
    }

    /// Reuse saved native compact File observations as a pure classification
    /// oracle. This does not claim native SQL execution or translate headers
    /// between backends. The File raw postimage is separately compared below.
    #[test]
    #[ignore = "requires the two saved native identical-stage JSON observations"]
    fn replay_saved_native_identical_stages() {
        use serde_json::Value;
        fn read(path: &std::path::Path) -> Value {
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        }
        fn bytes(row: &Value) -> Vec<u8> {
            let hex = row["hex"].as_str().unwrap();
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        }
        fn rows(rows: &Value) -> Vec<RowMeta> {
            rows.as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let mut meta = row(
                        r["name"].as_str().unwrap(),
                        i32::try_from(r["part"].as_i64().unwrap()).unwrap(),
                        r["size"].as_i64().unwrap(),
                        &bytes(r),
                    );
                    meta.attributes = i16::try_from(r["attributes"].as_i64().unwrap()).unwrap();
                    // Only the pure non-clock classification is shared. Do not
                    // represent any File timestamp as an actual SQL preimage.
                    meta
                })
                .collect()
        }
        fn packed(rows: &Value, name: &str) -> Vec<u8> {
            let mut parts = rows
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["name"].as_str() == Some(name))
                .collect::<Vec<_>>();
            parts.sort_by_key(|r| r["part"].as_i64().unwrap());
            parts.into_iter().flat_map(bytes).collect()
        }
        let roots = std::env::var("IBCMD_IDENTICAL_STAGE_RECEIPTS")
            .expect("semicolon-delimited compact native File oracle roots");
        for root in roots.split(';') {
            let path = std::path::Path::new(root);
            let before = read(&path.join("own-unchanged-stage.json"));
            let after = read(&path.join("own-unchanged-native-applied.json"));
            let active = &before["services"]["CONFIG"];
            let stage = &before["services"]["CONFIGSAVE"];
            let av = super::super::versions::parse_versions_plain(
                &inflate_complete_row(&packed(active, configuration_rows::VERSIONS)).unwrap(),
            )
            .unwrap();
            let sv = super::super::versions::parse_versions_plain(
                &inflate_complete_row(&packed(stage, configuration_rows::VERSIONS)).unwrap(),
            )
            .unwrap();
            let deleted = packed(stage, configuration_rows::DELETED);
            let meta_active = rows(active);
            let meta_stage = rows(stage);
            prove(StageFacts {
                active: &meta_active,
                staged: &meta_stage,
                active_versions: &av,
                staged_versions: &sv,
                deleted_packed: &deleted,
                no_history: true,
            })
            .unwrap();
            let promoted = stage
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["name"].as_str() != Some(configuration_rows::DELETED))
                .cloned()
                .collect::<Vec<_>>();
            assert_eq!(after["services"]["CONFIG"].as_array().unwrap(), &promoted);
            assert!(
                after["services"]["CONFIGSAVE"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            println!(
                "native identical-stage classification: {} ordinary physical parts exactly promoted",
                promoted.len()
            );
        }
    }
}
