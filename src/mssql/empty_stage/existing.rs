//! Keep native representations only for a complete, verified live tree.
//! Compiled rows still define the inventory. No ConfigSave input is read.
//! A second export checks the actual payloads before the snapshot-bound write.
use super::*;
use crate::mssql::delta_stage::{default_handler_slots, same_body, slot_warning};
use crate::mssql::stage_guard::{Difference, FileDifference};
use std::sync::Arc;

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

pub(in crate::mssql) fn retain(
    stage: &mut EmptyStage,
    version: Option<crate::cli::InfobaseConfigSourceVersion>,
    proof: Arc<crate::mssql::stage_guard::Bindings>,
    warnings: &mut Vec<String>,
    load: impl FnOnce() -> Result<BTreeMap<String, Arc<Vec<u8>>>>,
) -> Result<Option<Vec<String>>> {
    use ibcmd_restructure::configuration_service::inflate_complete_row;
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
    let active = load()?;
    // An export can hide a non-default binding even on a byte match.
    // Retain the other rows and advance just these bodies and their generations.
    let mut layouts = BTreeMap::new();
    for row in stage.rows().filter(|r| r.source.ends_with("/Ext/Form.xml")) {
        if let Some(stored) = active.get(&row.file_name)
            && !same_body(stored, &row.blob)
            && (!default_handler_slots(stored) || !default_handler_slots(&row.blob))
        {
            layouts.insert(row.source.as_str(), row.file_name.as_str());
            warnings.extend(slot_warning(&row.source, stored, Some(&row.blob)));
        }
    }
    if !names.iter().eq(active.keys()) {
        return Ok(None);
    }
    let Some(versions) = active.get("versions") else {
        return Ok(None);
    };

    for row in &stage.service {
        if row.file_name != "versions"
            && inflate_complete_row(&active[&row.file_name])? != inflate_complete_row(&row.blob)?
        {
            return Ok(None);
        }
    }
    let mut failed = Vec::new();
    for failure in stage.failures() {
        let name = failure
            .file_name
            .as_ref()
            .context("missing form body name")?;
        if !default_handler_slots(&active[name]) {
            let path = format!("{}/Ext/Form.xml", failure.source.trim_end_matches(".xml"));
            let Some(message) = slot_warning(&path, &active[name], None) else {
                return Ok(None);
            };
            failed.push((path, message));
        }
    }
    let mut differences = crate::mssql::stage_guard::live_tree_differences(
        &stage.context.root,
        version,
        &stage.tree_files,
        &active,
        proof.clone(),
    )?;
    differences.retain(|d| {
        !matches!(d.difference, Difference::Changed { .. })
            || !layouts.contains_key(d.path.as_str())
    });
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
    let Some(mut changes) = select(&paths, &differences) else {
        return Ok(None);
    };
    changes.extend(layouts.into_values().map(str::to_owned));
    for (path, message) in failed {
        if !proof.matches_form(&path, &fs::read(stage.context.root.join(&path))?) {
            return Ok(None);
        }
        warnings.push(message);
    }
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
            if same_body(&active[&o.uuid], &row.blob) {
                changes.retain(|id| id != &o.uuid);
            }
        }
    }
    // A no-op keeps even the header generation. An edit gives the
    // changed rows and the platform service entries fresh UUIDs.
    let updated = active_versions(versions, &names, &changes)?;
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

fn active_versions(
    blob: &[u8],
    names: &BTreeSet<String>,
    changes: &[String],
) -> Result<Option<Vec<u8>>> {
    use ibcmd_restructure::configuration_service::{
        inflate_complete_row, parse_native_database_versions_plain,
    };
    // Native Config may count only a prefix. Bind the entire map, including
    // the tail, to the physical inventory before borrowing any generation.
    let map = parse_native_database_versions_plain(&inflate_complete_row(blob)?)?;
    map.validate_initial_inventory(names)?;
    if changes.is_empty() {
        return Ok(None);
    }

    // The validator folds names and rejects collisions. The byte patcher
    // needs the original spelling, including optional embedded service keys.
    let stored = crate::mssql::override_stage::versions_names(blob)?
        .into_iter()
        .map(|name| (name.to_lowercase(), name))
        .collect::<BTreeMap<_, _>>();
    anyhow::ensure!(
        stored.keys().eq(map.entries.keys()),
        "versions spellings do not match the validated map"
    );
    let mut keys = changes
        .iter()
        .map(|name| {
            stored
                .get(&name.to_lowercase())
                .cloned()
                .context("missing changed generation")
        })
        .collect::<Result<Vec<_>>>()?;
    keys.extend(
        ["root", "version", "versions"]
            .into_iter()
            .filter_map(|name| stored.get(name).cloned()),
    );
    Ok(Some(
        crate::module_blob::patch_versions_blob_bytes(blob, &keys, false)?.blob,
    ))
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
    const ID: &str = "a965b982-1ce6-4bad-83f4-70347cb12f4f";
    fn inventory() -> BTreeSet<String> {
        ["root", "version", "versions", "owner", "body"]
            .into_iter()
            .map(String::from)
            .collect()
    }
    #[test]
    fn native_counted_prefix_still_binds_every_non_service_pair() -> Result<()> {
        let blob = deflate_raw(format!(r#"{{1,1,"",{ID},"owner",{ID},"body",{ID}}}"#).as_bytes())?;
        let mut names = inventory();
        assert!(active_versions(&blob, &names, &[])?.is_none());
        let patched = active_versions(&blob, &names, &["owner".into()])?.unwrap();
        let text = String::from_utf8(inflate_raw(&patched)?)?;
        assert!(text.starts_with(r#"{1,1,"","#));
        assert!(text.ends_with(&format!(r#""body",{ID}}}"#)));
        assert!(!text.contains(&format!(r#""owner",{ID}"#)));
        names.remove("body");
        assert!(active_versions(&blob, &names, &[]).is_err());
        let mut extra = inventory();
        extra.insert("absent".into());
        assert!(active_versions(&blob, &extra, &[]).is_err());
        Ok(())
    }
    #[test]
    fn native_generation_updates_keep_key_spelling_and_order() -> Result<()> {
        let text = format!(
            r#"{{1,6,"",{ID},"Root",{ID},"version",{ID},"Versions",{ID},"owner",{ID},"body",{ID}}}"#
        );
        let blob = deflate_raw(text.as_bytes())?;
        let patched = active_versions(&blob, &inventory(), &["owner".into()])?.unwrap();
        let plain = String::from_utf8(inflate_raw(&patched)?)?;
        assert_eq!(plain.matches(ID).count(), 1);
        assert!(plain.ends_with(&format!(r#""body",{ID}}}"#)));
        let keys = |s: &str| {
            s.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&plain), keys(&text));
        Ok(())
    }

    #[test]
    fn native_generation_rejects_case_collisions() -> Result<()> {
        let text = format!(r#"{{1,4,"",{ID},"Root",{ID},"root",{ID},"owner",{ID},"body",{ID}}}"#);
        let blob = deflate_raw(text.as_bytes())?;
        assert!(active_versions(&blob, &inventory(), &["owner".into()]).is_err());
        Ok(())
    }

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
