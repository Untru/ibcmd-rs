//! Keep native representations only for a complete, verified live tree.
//! Compiled rows still define the inventory. No ConfigSave input is read.
//! A second export checks the actual payloads before the snapshot-bound write.
use super::*;
use crate::mssql::stage_guard::{Difference, FileDifference};

fn select(paths: &BTreeMap<&str, &str>, differences: &[FileDifference]) -> Option<Vec<String>> {
    differences
        .iter()
        .map(|d| {
            if !matches!(d.difference, Difference::Changed { .. }) {
                return None;
            }
            paths.get(d.path.as_str()).map(|id| id.to_string())
        })
        .collect()
}

pub(super) fn retain(
    stage: &mut EmptyStage,
    args: &MssqlStageSourceObjectsArgs,
    sql: &SqlExec,
    proof: std::sync::Arc<crate::mssql::stage_guard::Bindings>,
) -> Result<Option<Vec<String>>> {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    if !stage.preparation_failures.is_empty()
        || !stage.stubs.failures.is_empty()
        || stage.objects.iter().any(|o| {
            o.failures.iter().any(|f| {
                o.kind != "Form"
                    || f.family != "kind body"
                    || f.file_name.as_deref() != Some(&format!("{}.0", o.uuid))
                    || !f.error.contains("<InputField> binds to ")
            })
        })
    {
        return Ok(None);
    }
    // Even a failed form must have an unambiguous owner and an actual
    // stored body. Do not repair a partial inventory from the database.
    let mut names = BTreeSet::new();
    if !stage
        .rows()
        .map(|r| &r.file_name)
        .chain(stage.failures().filter_map(|f| f.file_name.as_ref()))
        .all(|name| names.insert(name.clone()))
    {
        return Ok(None);
    }
    let active = crate::mssql_dump::active_config_bodies(sql, &args.database)?;
    if !names.iter().eq(active.keys()) {
        return Ok(None);
    }
    let Some(versions) = active.get("versions") else {
        return Ok(None);
    };
    parse_versions_plain(&inflate_complete_row(versions)?)?.validate_exact_inventory(&names)?;
    for row in &stage.service {
        if row.file_name != "versions"
            && inflate_complete_row(&active[&row.file_name])? != inflate_complete_row(&row.blob)?
        {
            return Ok(None);
        }
    }
    let differences = crate::mssql::stage_guard::live_tree_differences(
        args,
        &stage.tree_files,
        &active,
        proof.clone(),
    )?;
    let paths = stage
        .objects
        .iter()
        .filter(|o| {
            matches!(o.kind.as_str(), "Catalog" | "Document")
                && o.rows
                    .iter()
                    .any(|r| r.family == "descriptor" && r.file_name == o.uuid)
        })
        .map(|o| (o.relative.as_str(), o.uuid.as_str()))
        .collect();
    let Some(changes) = select(&paths, &differences) else {
        return Ok(None);
    };
    // The existing-target writer has a distinct 2.20 layout.
    for o in &mut stage.objects {
        if changes.contains(&o.uuid) {
            let xml = fs::read(&o.xml)?;
            anyhow::ensure!(
                proof.matches_owner(&o.relative, &o.uuid, &xml),
                "the changed descriptor does not match the verified owner"
            );
            let plain =
                compile_patch_descriptor(&o.kind, &o.xml, &xml, &stage.context.descriptors)?;
            let row = o
                .rows
                .iter_mut()
                .find(|r| r.file_name == o.uuid)
                .context("missing changed descriptor")?;
            row.blob = deflate_raw(&plain)?;
            row.plain = None;
        }
    }
    // A no-op keeps even the header generation. An edit gives the
    // changed descriptors and the platform service entries fresh UUIDs.
    let updated = if changes.is_empty() {
        None
    } else {
        Some(crate::module_blob::patch_versions_blob_bytes(versions, &changes, true)?.blob)
    };
    for o in &mut stage.objects {
        for failure in o.failures.drain(..) {
            let name = failure.file_name.context("missing form body name")?;
            o.rows.push(EmptyStageRow {
                file_name: name,
                family: failure.family,
                source: failure.source,
                blob: Vec::new(),
                plain: None,
            });
        }
    }
    let mut changed = changes;
    if updated.is_some() {
        changed.push("versions".into())
    }
    for r in stage
        .objects
        .iter_mut()
        .flat_map(|o| &mut o.rows)
        .chain(&mut stage.stubs.rows)
        .chain(&mut stage.service)
    {
        if r.file_name == "versions"
            && let Some(blob) = &updated
        {
            r.blob = blob.clone();
            r.plain = None;
        } else if !changed.contains(&r.file_name) {
            r.blob = active[&r.file_name].as_ref().clone();
            r.plain = None;
        }
    }
    Ok(Some(changed))
}

// DataSize is repeated on each part and describes the complete body.
// Compare physical lengths independently, as SQL pads binary comparisons.
pub(super) fn guard_sql(changed: &[String], stage: &str) -> String {
    let filter = if changed.is_empty() {
        String::new()
    } else {
        format!(
            "WHERE FileName NOT IN ({})",
            changed
                .iter()
                .map(|name| format!("N'{}'", crate::mssql::quote_string(name)))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    format!("DECLARE @retained TABLE (name nvarchar(128) PRIMARY KEY);
    INSERT INTO @retained SELECT DISTINCT FileName FROM {stage} {filter};
    IF EXISTS (SELECT 1 FROM {stage} s JOIN @retained n ON n.name COLLATE DATABASE_DEFAULT=s.FileName
       LEFT JOIN dbo.Config c WITH (UPDLOCK,HOLDLOCK) ON c.FileName=n.name COLLATE DATABASE_DEFAULT AND c.PartNo=s.PartNo
       WHERE c.FileName IS NULL OR c.Attributes IS NULL OR c.Attributes<>0
       OR DATALENGTH(c.FileName)<>DATALENGTH(s.FileName) OR CONVERT(varbinary(max),c.FileName)<>CONVERT(varbinary(max),s.FileName)
       OR c.DataSize IS NULL OR c.DataSize<>s.DataSize OR c.BinaryData IS NULL
       OR DATALENGTH(c.BinaryData)<>DATALENGTH(s.BinaryData) OR c.BinaryData<>s.BinaryData)
       THROW 55006, 'An active body changed during import. Retry the import.', 1;\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retention_checks_whole_size_and_each_part_independently() {
        let sql = guard_sql(&["versions".to_owned()], "stage");
        assert!(sql.contains("c.PartNo=s.PartNo"));
        assert!(sql.contains("c.DataSize<>s.DataSize"));
        assert!(sql.contains("DATALENGTH(c.BinaryData)<>DATALENGTH(s.BinaryData)"));
        assert!(!sql.contains("DATALENGTH(c.BinaryData)<>s.DataSize"));
        assert!(sql.contains("c.BinaryData<>s.BinaryData"));
        assert!(sql.contains("NOT IN (N'versions')"));
        assert!(!guard_sql(&[], "stage").contains("NOT IN"));
    }

    #[test]
    fn actual_body_edits_and_incomplete_trees_cannot_reuse_active_bodies() {
        let changed = |path: &str, difference| FileDifference {
            path: path.into(),
            difference,
        };
        let descriptor = "Catalogs/Items.xml";
        let paths = BTreeMap::from([(descriptor, "item-id")]);
        let edit = Difference::Changed { leaves: vec![] };
        assert_eq!(select(&paths, &[]), Some(vec![]));
        assert_eq!(
            select(&paths, &[changed(descriptor, edit.clone())]),
            Some(vec!["item-id".to_owned()])
        );
        for difference in [Difference::OnlyInTree, Difference::OnlyInState] {
            assert_eq!(select(&paths, &[changed(descriptor, difference)]), None);
        }
        for other in [
            "Catalogs/Items/Ext/ObjectModule.bsl",
            "Catalogs/Items/Forms/Edit/Ext/Form.xml",
            "Configuration.xml",
        ] {
            assert_eq!(
                select(
                    &paths,
                    &[
                        changed(descriptor, edit.clone()),
                        changed(other, edit.clone())
                    ]
                ),
                None
            );
        }
    }
}
