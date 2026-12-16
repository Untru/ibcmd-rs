//! One private File publication, holding the actual writer descriptor across
//! the complete registry/graph/source plan and prepublication receipt.
use super::*;
use crate::dropin::extension_save::{
    CasPart, read_archive, require_no_dynamic, require_settled_schema,
};
use crate::mssql_dump::cas::CasHash;
use crate::mssql_extensions::inventory::{NativeRegistryEntry, local_stage_members};
use ibcmd_filedb::{Cell, ConfigRow, Mutation, Timestamp, WriteSession};

fn file_check() -> ibcmd_filedb::Result<()> {
    crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
}

fn prepared_row(row: &ConfigRow) -> activation::PreparedRow<'_> {
    activation::PreparedRow {
        name: &row.file_name,
        part: row.part_no,
        attributes: row.attributes,
        total: row.data_size,
        bytes: &row.binary,
    }
}

fn settled(db: &mut WriteSession) -> Result<()> {
    settled_state(db, false)
}

fn settled_state(db: &mut WriteSession, allow_prepared_extension: bool) -> Result<()> {
    for table in ["CONFIGSAVE", "CONFIGCASSAVE"] {
        if allow_prepared_extension && table == "CONFIGCASSAVE" {
            continue;
        }
        ensure!(
            db.config_headers(table)?.is_empty(),
            "prepared configuration/extension stage must be resolved first"
        );
    }
    for table in ["_EXTENSIONSRESTRUCT", "_EXTENSIONSRESTRUCTNGS"] {
        ensure!(
            db.rows(table)?.is_empty(),
            "unclassified extension restructuring state"
        );
    }
    for table in ["CONFIG", "PARAMS"] {
        let mut census = super::physical_census::Census::default();
        for row in db.config_headers(table)? {
            require_no_dynamic(&row.file_name)?;
            if table == "CONFIG" {
                census.add(
                    false,
                    &row.file_name,
                    row.part_no,
                    row.data_size,
                    row.attributes,
                    None,
                )?;
            }
        }
        census.finish()?;
    }
    let schema = db
        .table("SCHEMASTORAGE")
        .context("missing active SchemaStorage")?;
    ensure!(
        schema.fields.iter().map(|f| f.name.as_str()).eq([
            "SCHEMAID",
            "STATUS",
            "CURRENTSCHEMA",
            "NEWGENCREATED",
            "NEWGENDROPPED"
        ]),
        "unclassified File schema layout"
    );
    let state = db.rows("SCHEMASTORAGE")?;
    let [row] = state.as_slice() else {
        anyhow::bail!("unclassified File schema generation count")
    };
    let [
        Cell::Number(id),
        Cell::Number(status),
        Cell::Binary(current),
        Cell::Binary(created),
        Cell::Binary(dropped),
    ] = row.as_slice()
    else {
        anyhow::bail!("unclassified File schema generation")
    };
    let published = db.rows("DBSCHEMA")?;
    let [row] = published.as_slice() else {
        anyhow::bail!("missing published File schema")
    };
    let [Cell::Binary(published)] = row.as_slice() else {
        anyhow::bail!("unclassified published File schema")
    };
    require_settled_schema(
        id.parse()?,
        status.parse()?,
        current,
        created,
        dropped,
        published,
    )
}

pub(super) fn apply_existing(
    path: &Path,
    name: &str,
    version: Version,
    temporary: Option<&Path>,
) -> Result<activation::Report> {
    use crate::mssql_extensions::update::{
        file_registry_update_epoch, plan_existing_content_publication,
        require_existing_content_preimage, require_registry_epoch,
    };
    let mut db = ibcmd_filedb::open_for_write_source(path, file_check)?;
    let snapshot = db.snapshot()?;
    db.validate_table_layouts(&[
        "CONFIG",
        "CONFIGSAVE",
        "CONFIGCAS",
        "CONFIGCASSAVE",
        "PARAMS",
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
        "SCHEMASTORAGE",
        "DBSCHEMA",
    ])?;
    settled_state(&mut db, true)?;
    let registry = db.extension_registry_write_snapshot()?;
    let native = registry
        .entries
        .iter()
        .map(|row| {
            file_check()?;
            let r = &row.entry;
            let epoch = file_registry_update_epoch(row.row_version, registry.record_counter)?;
            require_registry_epoch(&r.zipped_info, epoch.prior_stamp)?;
            Ok(NativeRegistryEntry::from_fields(
                r.physical_id,
                r.name.clone(),
                i64::from(r.order),
                i64::from(r.purpose),
                i64::from(r.scope),
                r.used_in_distributed_infobase,
                &r.zipped_info,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    let inventory = local_stage_members(&native)?;
    let headers = db.config_headers("CONFIGCAS")?;
    let mut census = super::physical_census::Census::default();
    for header in &headers {
        census.add(
            true,
            &header.file_name,
            header.part_no,
            header.data_size,
            header.attributes,
            None,
        )?;
    }
    census.finish()?;
    let mut members = Vec::new();
    members.try_reserve_exact(inventory.len())?;
    for (name, physical_id, root) in inventory {
        let active = graph(&mut db, &headers, cas_digest(root)?, Some(version))?;
        members.push(Member {
            name,
            physical_id,
            active,
        });
    }
    let member = members
        .iter()
        .find(|m| m.name == name)
        .context("named existing extension missing")?;
    let row = registry
        .entries
        .iter()
        .find(|r| r.entry.physical_id == member.physical_id)
        .context("selected registry preimage missing")?;
    let epoch = file_registry_update_epoch(row.row_version, registry.record_counter)?;
    require_existing_content_preimage(
        &row.entry.zipped_info,
        epoch.prior_stamp,
        sha1::Sha1::digest(&member.active.rows["configinfo"]).into(),
        &activation::identity_version(&member.active)?,
    )?;
    let base =
        crate::mssql_dump::extension::file_active_extension_base_provider_for_write(&mut db)?;
    let prepared = db.config_rows("CONFIGCASSAVE")?;
    let selected = activation::prepare(
        name,
        version,
        members,
        prepared.iter().map(prepared_row),
        base,
        "storage:file-configcas",
        temporary,
    )?;
    ensure!(
        db.snapshot()? == snapshot,
        "File held extension source changed"
    );
    let Some(selected) = selected else {
        return Ok(activation::Report::no_op(name));
    };
    let remaining = prepared
        .iter()
        .filter(|row| !selected.physical_names.contains(&row.file_name))
        .cloned()
        .collect::<Vec<_>>();
    ensure!(
        prepared.len().checked_sub(remaining.len()) == Some(selected.physical_names.len()),
        "selected prepared physical census changed"
    );
    if !selected.changed() {
        let reports = db.mutate_at_snapshot_guarded(
            &snapshot,
            &[Mutation::Config {
                table: "CONFIGCASSAVE",
                rows: &remaining,
            }],
            |_| file_check(),
        )?;
        ensure!(
            reports.len() == 1
                && reports[0].rows_before == prepared.len()
                && reports[0].rows_after == remaining.len(),
            "File cleanup was published but completion receipt differs; recovery backup retained"
        );
        return Ok(activation::Report::published(
            name,
            false,
            selected.physical_names.len(),
            0,
            Some(reports[0].backup.clone()),
        ));
    }
    let mut cas = db.config_rows("CONFIGCAS")?;
    let missing = activation::missing_cas(&selected, cas.iter().map(prepared_row))?;
    let missing_count = missing.len();
    let cas_before = cas.len();
    let now = Timestamp::now_local()?;
    cas.try_reserve_exact(missing_count)?;
    for (hash, bytes) in missing {
        cas.push(ConfigRow {
            file_name: hash,
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: u64::try_from(bytes.len())?,
            binary: bytes,
        });
    }
    let row = registry
        .entries
        .iter()
        .find(|r| r.entry.physical_id == selected.id)
        .context("selected File registry row missing")?;
    let epoch = file_registry_update_epoch(row.row_version, registry.record_counter)?;
    let after = plan_existing_content_publication(
        &row.entry.zipped_info,
        epoch.prior_stamp,
        selected.old_digest,
        selected.new_digest,
        &selected.old_version,
        &selected.new_version,
    )?;
    let counter = registry
        .record_counter
        .checked_add(1)
        .context("File registry epoch exhausted")?;
    let registry_count = registry.entries.len();
    let rows = registry.replace_selected_content(selected.id, after, now, epoch.new_row_version)?;
    let reports = db.mutate_existing_extension_at_snapshot_guarded(
        &snapshot,
        (missing_count != 0).then_some(cas.as_slice()),
        &remaining,
        &rows,
        counter,
        |_| file_check(),
    )?;
    let expected = if missing_count == 0 {
        vec![
            (prepared.len(), remaining.len()),
            (registry_count, registry_count),
        ]
    } else {
        vec![
            (cas_before, cas.len()),
            (prepared.len(), remaining.len()),
            (registry_count, registry_count),
        ]
    };
    ensure!(
        reports
            .iter()
            .map(|r| (r.rows_before, r.rows_after))
            .eq(expected),
        "File extension activation was published but completion receipts differ; recovery backup retained"
    );
    let backup = reports.last().expect("registry receipt").backup.clone();
    Ok(activation::Report::published(
        name,
        true,
        selected.physical_names.len(),
        missing_count,
        Some(backup),
    ))
}

fn graph(
    db: &mut WriteSession,
    headers: &[ConfigRow],
    root: CasHash,
    version: Option<Version>,
) -> Result<Archive> {
    Archive::from_active(read_archive(root, version, |hashes| {
        let names = hashes
            .iter()
            .map(|hash| hash.to_hex())
            .collect::<BTreeSet<_>>();
        let mut expected = BTreeMap::new();
        for row in headers {
            crate::cancel::check()?;
            let folded = row.file_name.to_ascii_lowercase();
            if names.contains(&folded) {
                ensure!(
                    row.file_name == folded
                        && expected
                            .insert(
                                (row.file_name.clone(), row.part_no),
                                (row.data_size, row.attributes)
                            )
                            .is_none(),
                    "ambiguous physical File CAS part"
                );
            }
        }
        let mut found = BTreeMap::<CasHash, Vec<CasPart>>::new();
        for row in db.config_rows_named("CONFIGCAS", &names)? {
            ensure!(
                expected.remove(&(row.file_name.clone(), row.part_no))
                    == Some((row.data_size, row.attributes)),
                "File CAS payload differs from locked census"
            );
            found
                .entry(CasHash::parse_hex(&row.file_name)?)
                .or_default()
                .push(CasPart {
                    name: row.file_name,
                    part: row.part_no,
                    total: row.data_size,
                    attributes: row.attributes,
                    bytes: row.binary,
                });
        }
        ensure!(
            expected.is_empty(),
            "incomplete selected File active CAS census"
        );
        Ok(found)
    })?)
}

pub(super) fn stage(
    path: &Path,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<(StagePlan, Option<PathBuf>)> {
    let mut db = ibcmd_filedb::open_for_write_source(path, file_check)?;
    let snapshot = db.snapshot()?;
    settled(&mut db)?;
    let rows = db.extension_registry_stage_inventory()?;
    let mut registry = Vec::new();
    registry.try_reserve_exact(rows.len())?;
    for row in rows {
        registry.push(NativeRegistryEntry::from_fields(
            row.physical_id,
            row.name,
            i64::from(row.order),
            i64::from(row.purpose),
            i64::from(row.scope),
            row.used_in_distributed_infobase,
            &row.zipped_info,
        )?);
    }
    let inventory = local_stage_members(&registry)?;
    input.require_inventory(&inventory)?;
    let mut plan = StagePlan::default();
    let headers = db.config_headers("CONFIGCAS")?;
    let mut census = super::physical_census::Census::default();
    for header in &headers {
        census.add(
            true,
            &header.file_name,
            header.part_no,
            header.data_size,
            header.attributes,
            None,
        )?;
    }
    census.finish()?;
    if !inventory.is_empty() {
        let mut members = Vec::new();
        members.try_reserve_exact(inventory.len())?;
        for (name, physical_id, root) in inventory {
            let active = graph(&mut db, &headers, cas_digest(root)?, input.version())?;
            ensure!(
                input.version() == Some(active.version),
                "captured active extension profile differs from source"
            );
            members.push(Member {
                name,
                physical_id,
                active,
            });
        }
        let base =
            crate::mssql_dump::extension::file_active_extension_base_provider_for_write(&mut db)?;
        for member in members {
            let candidate =
                input.plan_member(&member, base.clone(), "storage:file-configcas", temporary)?;
            plan.add(member, candidate)?;
        }
    }
    input.verify()?;
    ensure!(
        db.snapshot()? == snapshot,
        "File extension preimage changed"
    );
    if plan.rows.is_empty() {
        return Ok((plan, None));
    }
    let now = Timestamp::now_local()?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(plan.rows.len())?;
    for (name, bytes) in &plan.rows {
        rows.push(ConfigRow {
            file_name: name.clone(),
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: u64::try_from(bytes.len())?,
            binary: copy(bytes)?,
        });
    }
    let reports = db.mutate_at_snapshot_guarded(
        &snapshot,
        &[Mutation::Config {
            table: "CONFIGCASSAVE",
            rows: &rows,
        }],
        |_| {
            file_check()?;
            input
                .verify()
                .map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        },
    )?;
    let [report]: [ibcmd_filedb::ReplaceReport; 1] =
        reports.try_into().expect("sole stage mutation");
    ensure!(
        report.rows_before == 0 && report.rows_after == plan.rows.len(),
        "File stage was published but its completion receipt differs; recovery backup retained"
    );
    Ok((plan, Some(report.backup)))
}
