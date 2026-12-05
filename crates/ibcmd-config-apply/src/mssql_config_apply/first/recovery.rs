//! Exclusive, durable artifacts sealed by the caller-owned SQL transaction.
use super::*;
use crate::sql::SqlCommitReceipt;

fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(name))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn prepare(
    first: &FirstPublication,
    options: &ConfigApplyOptions,
    dir: &Path,
    token: &str,
) -> Result<()> {
    fs::create_dir_all(dir.parent().context("recovery directory has no parent")?)?;
    fs::create_dir(dir)
        .with_context(|| format!("cannot create new recovery artifact {}", dir.display()))?;
    let pending = serde_json::json!({"schema_version":2,"kind":"sqlserver_first_publication","state":"awaiting_transaction_held_catalog_proof","database":options.database,"token":token,"source_sha256":hex_lower(&first.source.fingerprint()?),"output_sha256":hex_lower(&first.publication.output().fingerprint()?),"rehearsal":options.rehearse,"includes_preimage_bytes":false});
    write_new(dir, "pending.json", &serde_json::to_vec_pretty(&pending)?)?;
    write_new(dir,"README.txt",b"First-publication recovery. pending.json is not an executable recovery. A successful transaction-held catalog proof durably seals manifest.json and, when preimages were requested, restore.sql before COMMIT. commit-confirmed.json records a verified COMMIT receipt; absence is not proof of rollback. restore.sql validates the exact original database, physical table generations, complete persistent catalog facts, configuration/service/schema postimages and initial application records under transaction locks before any mutation. Run only against the original disposable database with exclusive access. Manifest-only artifacts cannot restore bytes.\n")
}

pub(super) fn seal(
    first: &FirstPublication,
    options: &ConfigApplyOptions,
    dir: &Path,
    token: &str,
    proof: &catalog::GeneratedProof,
    versions: &BTreeMap<String, [u8; 8]>,
    core_postimage: &layout::Postimage,
) -> Result<()> {
    ensure!(
        !options.rehearse,
        "a rehearsal cannot publish executable recovery"
    );
    ensure!(
        first.layout.has_core_transition()
            == ibcmd_restructure::schema::mssql_publication::first_core_lock_transition_required(
                first.publication.created_tables().len()
            ),
        "first recovery core option inventory differs from generated physical relations"
    );
    let names = first
        .publication
        .created_tables()
        .iter()
        .map(|t| t.name.clone())
        .collect::<Vec<_>>();
    ensure!(
        proof.names == names,
        "catalog proof is not bound to the complete generated inventory"
    );
    let expected_versions = first
        .publication
        .initial_rows()
        .iter()
        .filter(|group| {
            group
                .columns()
                .iter()
                .any(|column| column.sql_type == SqlType::Timestamp)
        })
        .map(|group| group.table())
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(
        versions
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>()
            == expected_versions
            && versions.values().all(|value| *value != [0; 8]),
        "assigned rowversion proof is not bound to the complete seed inventory"
    );
    let mut restore = transaction(&options.database)?;
    assert_snapshot(&mut restore, first.publication.output())?;
    assert_exclusive(&mut restore, options);
    layout::assert_row_state(&mut restore, first.offset);
    restore.push_str(&first.layout.recovery_guard_sql(core_postimage));
    // Acquire the complete generated relation lockset before the full catalog
    // comparison, and before the first service/application DELETE or DROP.
    let mut sorted = names
        .iter()
        .map(String::as_str)
        .chain(
            first
                .publication
                .existing_initial_rows()
                .iter()
                .map(|group| group.table()),
        )
        .collect::<Vec<_>>();
    sorted.sort();
    restore.push_str("DECLARE @ibcmd_recovery_touch bigint;\n");
    for name in sorted {
        writeln!(
            restore,
            "SELECT @ibcmd_recovery_touch=COUNT_BIG(*) FROM dbo.{} WITH(TABLOCKX,HOLDLOCK);",
            quote_ident(name)?
        )
        .unwrap();
    }
    restore.push_str(&proof.guard_sql());
    for table in first.publication.created_tables() {
        assert_initial_records(
            &mut restore,
            table,
            first.publication.initial_rows_for(&table.name),
            true,
            versions.get(&table.name),
            first.offset.unwrap_or(0),
        )?;
    }
    for group in first.publication.existing_initial_rows() {
        assert_initial_records(
            &mut restore,
            group.definition(),
            Some(group),
            true,
            None,
            first.offset.unwrap_or(0),
        )?;
    }
    for (table, rows) in [
        ("Config", &first.source.active),
        ("ConfigSave", &first.source.staged),
        ("Params", &first.source.params),
        ("Files", &first.source.files),
    ] {
        writeln!(restore, "DELETE FROM dbo.{table};").unwrap();
        insert_rows(&mut restore, table, rows)?;
    }
    schema(&mut restore, &first.source);
    for table in first.publication.created_tables().iter().rev() {
        writeln!(restore, "DROP TABLE dbo.{};", table.name).unwrap();
    }
    for group in first.publication.existing_initial_rows() {
        writeln!(restore, "DELETE FROM dbo.{};", group.table())?;
        assert_initial_records(
            &mut restore,
            group.definition(),
            None,
            true,
            None,
            first.offset.unwrap_or(0),
        )?;
    }
    first.layout.restore_core_options(&mut restore)?;
    assert_snapshot(&mut restore, &first.source)?;
    finish(&mut restore, false);
    let keeps_blobs = options.recovery_blobs == RecoveryBlobs::Changed;
    let manifest = serde_json::json!({"schema_version":2,"kind":"sqlserver_first_publication","state":"sealed_before_commit","database":options.database,"token":token,"source_sha256":hex_lower(&first.source.fingerprint()?),"output_sha256":hex_lower(&first.publication.output().fingerprint()?),"restore_sql_sha256":keeps_blobs.then(||hex_lower(&Sha256::digest(restore.as_bytes()))),"generated_catalog_sha256":proof.digest,"core_layout_preimage_sha256":first.layout.source_digest(),"core_layout_postimage_sha256":core_postimage.digest(),"core_lock_options_preimage":first.layout.core_options_preimage(),"generated_rowversions":versions,"created_tables":proof.names,"includes_preimage_bytes":keeps_blobs});
    // Manifest and script use create_new; a repeated callback cannot overwrite
    // preimages from an earlier transaction or a prior operator artifact.
    write_new(dir, "manifest.json", &serde_json::to_vec_pretty(&manifest)?)?;
    if keeps_blobs {
        write_new(dir, "restore.sql", restore.as_bytes())?;
    }
    Ok(())
}

pub(super) fn confirm(dir: &Path, receipt: &SqlCommitReceipt) -> Result<()> {
    write_new(
        dir,
        "commit-confirmed.json",
        &serde_json::to_vec_pretty(
            &serde_json::json!({"state":"commit_confirmed","session_id":receipt.session_id,"database_id":receipt.database_id}),
        )?,
    )
}
