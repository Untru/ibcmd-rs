//! Inline metadata retirements are separate from physical Config files.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    export::{
        candidate_removed_retained_direct_attribute_ids, removed_retained_direct_attribute_ids,
        retirement_postimage_owned_descriptors,
    },
    metadata_kind::retained_own_attribute_kind,
    root::export::configuration_service_facts,
};
use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};

use crate::sql::{SqlBackend, SqlExec};

type Graph = BTreeMap<String, Vec<u8>>;

use ibcmd_module_blob::physical_uuid_stem as physical_name_identity;

fn physical_identities(ids: &BTreeSet<String>) -> Result<BTreeSet<uuid::Uuid>> {
    ids.iter()
        .map(|id| uuid::Uuid::parse_str(id).map_err(Into::into))
        .collect()
}

fn physical_identity_conflicts<'a>(
    ids: &BTreeSet<String>,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<bool> {
    let ids = physical_identities(ids)?;
    Ok(names
        .into_iter()
        .any(|name| physical_name_identity(name).is_some_and(|id| ids.contains(&id))))
}

/// Keep the prepared row bytes borrowed. A whole CF may include very large
/// modules and other bodies; only its declared metadata descriptors matter.
pub(super) fn staged_rows<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<BTreeMap<String, &'a [u8]>> {
    let mut staged = BTreeMap::new();
    for (name, bytes) in rows {
        ensure!(
            staged.insert(name.to_ascii_lowercase(), bytes).is_none(),
            "ambiguous staged row identity {name}"
        );
    }
    Ok(staged)
}

fn root_identity(bytes: &[u8]) -> Result<String> {
    Ok(parse_root_plain(&inflate_complete_row(bytes)?)?.configuration_uuid)
}

fn declarations(root: &str, descriptor: &[u8]) -> Result<BTreeMap<String, String>> {
    let facts =
        configuration_service_facts(&parse_row_strict(&inflate_complete_row(descriptor)?)?)?;
    ensure!(
        root == facts.uuid,
        "configuration descriptor differs from its root pointer"
    );
    let mut owners = BTreeMap::new();
    for (kind, members) in facts.children {
        for member in members {
            let member = uuid::Uuid::parse_str(&member)?.to_string();
            ensure!(
                member != root && owners.insert(member, kind.clone()).is_none(),
                "ambiguous declared top-level metadata identity"
            );
        }
    }
    Ok(owners)
}

/// Select the relevant, complete effective descriptor graph, not a physical
/// row-name difference. Root and retained owner descriptors absent from a
/// sparse patch remain active; they are never silently treated as removed.
fn effective_graph(
    old: &Graph,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
    whole: bool,
    all_families: bool,
) -> Result<Graph> {
    let deleted = physical_deleted
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let row = |name: &str| -> Result<&[u8]> {
        ensure!(
            !deleted.contains(name),
            "effective metadata descriptor is physically deleted: {name}"
        );
        staged
            .get(name)
            .copied()
            .or_else(|| (!whole).then(|| old.get(name).map(Vec::as_slice)).flatten())
            .with_context(|| format!("effective metadata descriptor is absent: {name}"))
    };
    let root_bytes = row("root")?;
    let configuration = root_identity(root_bytes)?;
    let config = row(&configuration)?;
    let owners = declarations(&configuration, config)?;
    let mut graph = BTreeMap::from([
        ("root".into(), root_bytes.to_vec()),
        (configuration, config.to_vec()),
    ]);
    let mut frontier = owners
        .into_iter()
        .filter(|(_, kind)| all_families || retained_own_attribute_kind(kind))
        .collect::<Vec<_>>();
    while let Some((name, kind)) = frontier.pop() {
        let bytes = row(&name)?;
        ensure!(
            graph.insert(name, bytes.to_vec()).is_none(),
            "ambiguous postimage metadata ownership"
        );
        if all_families {
            frontier.extend(
                retirement_postimage_owned_descriptors(&kind, bytes)?
                    .into_iter()
                    .map(|(kind, id)| (id, kind)),
            );
        }
    }
    Ok(graph)
}

fn candidate_inline_deletions(
    old: &Graph,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
    whole: bool,
) -> Result<BTreeSet<String>> {
    if old.is_empty() {
        return Ok(BTreeSet::new());
    }
    if whole
        && root_identity(staged.get("root").context("complete stage has no root")?)?
            != root_identity(&old["root"])?
    {
        return Ok(BTreeSet::new());
    }
    let effective = effective_graph(old, staged, physical_deleted, whole, false)?;
    candidate_removed_retained_direct_attribute_ids(old, &effective)
}

fn prepared_inline_deletions(
    old: &Graph,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
    whole: bool,
) -> Result<BTreeSet<String>> {
    let candidate = candidate_inline_deletions(old, staged, physical_deleted, whole)?;
    if candidate.is_empty() {
        return Ok(candidate);
    }
    ensure!(
        !physical_identity_conflicts(
            &candidate,
            old.keys()
                .chain(staged.keys())
                .chain(physical_deleted.iter())
                .map(String::as_str)
        )?,
        "inline retirement conflicts with a physical row identity"
    );
    let effective = effective_graph(old, staged, physical_deleted, whole, true)?;
    removed_retained_direct_attribute_ids(old, &effective)
}

/// The live route reads the active generation's complete logical descriptors
/// (including all multipart bytes), not a ConfigSave overlay. Fetch other
/// root-listed descriptors only when a candidate inline retirement exists.
pub(super) fn live_inline_deletions(
    sql: &SqlExec,
    database: &str,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
    whole: bool,
) -> Result<BTreeSet<String>> {
    let ids = crate::mssql_dump::with_database_table(sql, database, |table| {
        table_inline_deletions(table, staged, physical_deleted, whole)
    })?;
    if !ids.is_empty() {
        require_no_physical_ids(sql, database, &ids)?;
    }
    Ok(ids)
}

/// A rows-directory script has an actual offline preimage, but no live
/// snapshot whose locks can protect a metadata retirement. Detect rather
/// than emit an incomplete or unbound executable retirement script.
pub(super) fn refuse_offline_inline_deletions(
    dir: &std::path::Path,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
) -> Result<()> {
    let ids = crate::mssql_dump::with_rows_dir_table(dir, |table| {
        table_inline_deletions(table, staged, physical_deleted, false)
    })?;
    require_offline_empty(ids)
}

fn require_offline_empty(ids: BTreeSet<String>) -> Result<()> {
    ensure!(
        ids.is_empty(),
        "inline metadata retirement requires a guarded live staging target; offline script refused"
    );
    Ok(())
}

fn table_inline_deletions(
    table: &crate::mssql_dump::ConfigTable<'_>,
    staged: &BTreeMap<String, &[u8]>,
    physical_deleted: &[String],
    whole: bool,
) -> Result<BTreeSet<String>> {
    let names = table.names()?;
    if names.is_empty() {
        return Ok(BTreeSet::new());
    }
    let exact = |needed: BTreeSet<String>| -> Result<Graph> {
        let mut found = Graph::new();
        for (name, bytes) in table.rows(&needed)? {
            ensure!(
                found.insert(name.to_ascii_lowercase(), bytes).is_none(),
                "ambiguous physical metadata descriptor identity"
            );
        }
        ensure!(
            found.keys().cloned().collect::<BTreeSet<_>>() == needed,
            "active metadata descriptor census is incomplete"
        );
        Ok(found)
    };
    let mut old = exact(BTreeSet::from(["root".into()]))?;
    let configuration = root_identity(&old["root"])?;
    if whole
        && root_identity(staged.get("root").context("complete stage has no root")?)?
            != configuration
    {
        return Ok(BTreeSet::new());
    }
    old.extend(exact(BTreeSet::from([configuration.clone()]))?);
    let active_owners = declarations(&configuration, &old[&configuration])?;
    old.extend(exact(
        active_owners
            .iter()
            .filter(|(_, kind)| retained_own_attribute_kind(kind))
            .map(|(name, _)| name.clone())
            .collect(),
    )?);
    let candidate = candidate_inline_deletions(&old, staged, physical_deleted, whole)?;
    if candidate.is_empty() {
        return Ok(candidate);
    }
    // An inline identity must not be a physical row name. Keep the
    // effective-name census and guard the raw physical table as well.
    ensure!(
        !physical_identity_conflicts(
            &candidate,
            names
                .iter()
                .chain(staged.keys())
                .chain(physical_deleted.iter())
                .map(String::as_str)
        )?,
        "inline retirement conflicts with a physical Config or prepared row identity"
    );
    if !whole {
        let new_descriptor = staged
            .get(&configuration)
            .copied()
            .unwrap_or(&old[&configuration]);
        let mut frontier = declarations(&configuration, new_descriptor)?
            .into_iter()
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        // Fetch by declaration level, not by physical row-name guess.
        // No metadata body data is duplicated to establish this census.
        while !frontier.is_empty() {
            let needed = frontier
                .iter()
                .map(|(name, _)| name)
                .filter(|name| !staged.contains_key(*name) && !old.contains_key(*name))
                .cloned()
                .collect();
            old.extend(exact(needed)?);
            let mut next = Vec::new();
            for (name, kind) in frontier {
                ensure!(
                    seen.insert(name.clone()),
                    "ambiguous postimage metadata ownership"
                );
                let bytes = staged
                    .get(&name)
                    .copied()
                    .or_else(|| old.get(&name).map(Vec::as_slice))
                    .context("owned postimage descriptor is missing")?;
                next.extend(
                    retirement_postimage_owned_descriptors(&kind, bytes)?
                        .into_iter()
                        .map(|(kind, id)| (id, kind)),
                );
            }
            frontier = next;
        }
    }
    let final_ids = prepared_inline_deletions(&old, staged, physical_deleted, whole)?;
    ensure!(
        final_ids == candidate,
        "inline retirement census changed between metadata projections"
    );
    Ok(final_ids)
}

fn require_no_physical_ids(sql: &SqlExec, database: &str, ids: &BTreeSet<String>) -> Result<()> {
    let ids = physical_identities(ids)?;
    walk_raw_physical_names(sql, database, |name| {
        ensure!(
            !physical_name_identity(name).is_some_and(|id| ids.contains(&id)),
            "inline retirement conflicts with a stored physical Config row identity"
        );
        Ok(())
    })
}

fn walk_raw_physical_names(
    sql: &SqlExec,
    database: &str,
    mut each: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    // The active logical view can hide an older alias. Check the actual
    // physical names, all PartNo values, not just the part-zero prefetch.
    // Read no payload: SQL equality on an exact dashed UUID misses both
    // alternate UUID spelling and any row with an asset suffix.
    let query = format!(
        "SET NOCOUNT ON; USE {}; SELECT FileName AS file_name FROM dbo.Config",
        super::quote_ident(database)
    );
    match sql.backend() {
        SqlBackend::Client(client) => {
            super::ensure_online("check inline metadata retirement physical row identities")?;
            client.read_rows(&query, &[], &mut |mut row| {
                let name = row.take_text(0)?;
                each(&name)
            })?;
        }
        SqlBackend::Tools(_) => {
            #[derive(serde::Deserialize)]
            struct PhysicalName {
                file_name: String,
            }
            if let Some(reply) = super::query_json(
                sql,
                &format!("{query} FOR JSON PATH;"),
                "check inline metadata retirement physical row identities",
            )? {
                let rows: Vec<PhysicalName> = serde_json::from_str(&reply)?;
                for row in rows {
                    each(&row.file_name)?;
                }
            }
        }
    }
    Ok(())
}

/// Complete live replacement: every physical row absent from the staged
/// names needs its flag-0 omission beside any inline flag-1 retirement.
/// Collapse identical multipart names, but never ambiguous spellings.
pub(super) fn live_whole_stage_physical_deletions(
    sql: &SqlExec,
    database: &str,
    staged: &BTreeMap<String, &[u8]>,
) -> Result<Vec<String>> {
    let mut raw = BTreeMap::new();
    walk_raw_physical_names(sql, database, |name| insert_physical_name(&mut raw, name))?;
    Ok(physical_omissions(raw, staged))
}

fn insert_physical_name(raw: &mut BTreeMap<String, String>, name: &str) -> Result<()> {
    let canonical = name.to_ascii_lowercase();
    if let Some(prior) = raw.get(&canonical) {
        ensure!(
            prior == name,
            "ambiguous case spelling of physical Config rows"
        );
    } else {
        raw.insert(canonical, name.to_owned());
    }
    Ok(())
}

fn physical_omissions(
    raw: BTreeMap<String, String>,
    staged: &BTreeMap<String, &[u8]>,
) -> Vec<String> {
    raw.into_iter()
        .filter_map(|(canonical, name)| (!staged.contains_key(&canonical)).then_some(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_module_blob::deflate_raw;
    use std::{path::Path, sync::Arc};

    const OWNER: &str = "5eab8a1b-070f-4dcf-bdcc-a259c62c3693";
    const ATTRIBUTE: &str = "c60cdc87-198a-4f6e-8f17-76bcb1b1914b";

    #[test]
    fn physical_retirement_conflicts_include_uuid_spelling_and_asset_suffix() {
        let ids = BTreeSet::from([ATTRIBUTE.to_owned()]);
        for name in [
            ATTRIBUTE.to_owned(),
            ATTRIBUTE.to_ascii_uppercase(),
            format!("{ATTRIBUTE}.0"),
            format!("{}.asset", ATTRIBUTE.to_ascii_uppercase().replace('-', "")),
            format!("{{{ATTRIBUTE}}}.2"),
        ] {
            assert!(
                physical_identity_conflicts(&ids, [name.as_str()]).unwrap(),
                "{name}"
            );
        }
        for name in [
            "root".to_owned(),
            format!("{OWNER}.0"),
            format!("malformed.{ATTRIBUTE}"),
            format!("{ATTRIBUTE}x.0"),
        ] {
            assert!(
                !physical_identity_conflicts(&ids, [name.as_str()]).unwrap(),
                "{name}"
            );
        }
    }

    // The public raw owner pair contains unrelated form declarations but not
    // their separate descriptors. Omit those groups from this small clean
    // reproduction, keeping every inline attribute exactly as in the pair.
    fn without_owned(blob: &[u8]) -> Vec<u8> {
        use ibcmd_restructure::descriptor::{Coll, layout};
        let mut row = parse_row_strict(&inflate_complete_row(blob).unwrap()).unwrap();
        let classes = layout("Catalog")
            .unwrap()
            .collections
            .iter()
            .filter(|(_, content)| matches!(content, Coll::Forms | Coll::Templates))
            .map(|(class, _)| *class)
            .collect::<BTreeSet<_>>();
        for group in row.as_list_mut().unwrap() {
            if let Some(items) = group.as_list_mut()
                && items
                    .first()
                    .and_then(|item| item.as_atom())
                    .is_some_and(|class| classes.contains(class))
            {
                items.truncate(2);
                items[1] = ibcmd_restructure::brace::Brace::num(0);
            }
        }
        deflate_raw(&ibcmd_restructure::brace::serialize_row(&row)).unwrap()
    }

    fn active() -> BTreeMap<String, Vec<u8>> {
        let base = Path::new("synthetic-source");
        let configuration = String::from_utf8(
            include_bytes!("../../tests/fixtures/file-infobase/empty-xml-8.3.27/Configuration.xml")
                .to_vec(),
        )
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Catalog>_ДемоПартнеры</Catalog></ChildObjects>",
        );
        let catalog = format!(
            r#"<MetaDataObject version="2.20"><Catalog uuid="{OWNER}"><Properties><Name>_ДемоПартнеры</Name></Properties></Catalog></MetaDataObject>"#
        );
        let config_path = base.join("Configuration.xml");
        let files = vec![
            (
                config_path.clone(),
                Arc::new(configuration.as_bytes().to_vec()),
            ),
            (
                base.join("Languages/Русский.xml"),
                Arc::new(
                    include_bytes!(
                        "../../tests/fixtures/file-infobase/empty-xml-8.3.27/Languages/Русский.xml"
                    )
                    .to_vec(),
                ),
            ),
            (
                base.join("Catalogs/_ДемоПартнеры.xml"),
                Arc::new(catalog.into_bytes()),
            ),
        ];
        let context = DescriptorContext::with_files(base, "2.20", &files).unwrap();
        let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
        let descriptor = compile_descriptor(
            "Configuration",
            &config_path,
            configuration.as_bytes(),
            &context,
        )
        .unwrap();
        let language_path = &files[1].0;
        let language_xml = &files[1].1;
        let language =
            compile_descriptor("Language", language_path, language_xml, &context).unwrap();
        let language_facts =
            configuration_service_facts(&parse_row_strict(&descriptor).unwrap()).unwrap();
        let language_id = language_facts
            .children
            .iter()
            .find(|(kind, _)| kind == "Language")
            .unwrap()
            .1[0]
            .clone();
        BTreeMap::from([
            (
                "root".to_string(),
                deflate_raw(&root::root_row(&facts)).unwrap(),
            ),
            (facts.uuid, deflate_raw(&descriptor).unwrap()),
            (
                OWNER.into(),
                without_owned(include_bytes!(
                    "../../tests/fixtures/native-evidence/restructure/catalog-reference20-new.deflate"
                )),
            ),
            (language_id, deflate_raw(&language).unwrap()),
        ])
    }

    #[test]
    fn patch_and_complete_stage_list_only_retained_inline_attribute_omissions() {
        let old = active();
        let reduced = without_owned(include_bytes!(
            "../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate"
        ));
        let patch = BTreeMap::from([(OWNER.to_string(), reduced.as_slice())]);
        assert_eq!(
            prepared_inline_deletions(&old, &patch, &["other.0".into()], false).unwrap(),
            BTreeSet::from([ATTRIBUTE.to_string()])
        );
        let inline = prepared_inline_deletions(&old, &patch, &["other.0".into()], false).unwrap();
        let deleted =
            ibcmd_module_blob::deleted_row_with_metadata(&["other.0".into()], &inline).unwrap();
        let entries =
            ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&deleted).unwrap())
                .unwrap();
        assert_eq!(
            entries.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([("other.0".into(), 0), (ATTRIBUTE.into(), 1)])
        );
        let mut whole = old
            .iter()
            .map(|(name, blob)| (name.clone(), blob.as_slice()))
            .collect::<BTreeMap<_, _>>();
        whole.insert(OWNER.into(), reduced.as_slice());
        assert_eq!(
            prepared_inline_deletions(&old, &whole, &[], true).unwrap(),
            BTreeSet::from([ATTRIBUTE.to_string()])
        );
        assert!(
            prepared_inline_deletions(&old, &BTreeMap::new(), &[], false)
                .unwrap()
                .is_empty()
        );
        // The owner remains declared: a missing complete row or a physical
        // deletion of that same row is not an inline attribute retirement.
        assert!(prepared_inline_deletions(&old, &patch, &[OWNER.into()], false).is_err());
        assert!(
            prepared_inline_deletions(&old, &patch, &[ATTRIBUTE.to_ascii_uppercase()], false)
                .is_err()
        );
        let asset = format!("{}.0", ATTRIBUTE.to_ascii_uppercase().replace('-', ""));
        assert!(
            prepared_inline_deletions(&old, &patch, std::slice::from_ref(&asset), false).is_err()
        );
        let mut staged_asset = patch.clone();
        staged_asset.insert(asset, b"asset");
        assert!(prepared_inline_deletions(&old, &staged_asset, &[], false).is_err());
        let dynamic = format!(
            "{}_DYNUPDATE_{}.0",
            ATTRIBUTE.to_ascii_uppercase(),
            uuid::Uuid::from_u128(7)
        );
        assert!(
            prepared_inline_deletions(&old, &patch, std::slice::from_ref(&dynamic), false).is_err()
        );
        let mut stale_alias = old.clone();
        stale_alias.insert(dynamic, b"superseded".to_vec());
        assert!(prepared_inline_deletions(&stale_alias, &patch, &[], false).is_err());
        whole.remove(OWNER);
        assert!(prepared_inline_deletions(&old, &whole, &[], true).is_err());
    }

    #[test]
    fn live_whole_replacement_combines_physical_asset_omissions_with_inline_retirements() {
        let old = active();
        let reduced = without_owned(include_bytes!(
            "../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate"
        ));
        let mut whole = old
            .iter()
            .map(|(name, blob)| (name.clone(), blob.as_slice()))
            .collect::<BTreeMap<_, _>>();
        whole.insert(OWNER.into(), reduced.as_slice());
        let retained = format!("{OWNER}.1");
        let omitted = format!("{OWNER}.2");
        whole.insert(retained.clone(), b"retained asset");
        let mut names = BTreeMap::new();
        for name in old.keys().cloned().chain([
            retained.to_ascii_uppercase(),
            omitted.clone(),
            omitted.clone(),
        ]) {
            insert_physical_name(&mut names, &name).unwrap();
        }
        assert!(insert_physical_name(&mut names, &retained).is_err());
        let physical = physical_omissions(names, &whole);
        assert_eq!(physical, [omitted.clone()]);
        let metadata = prepared_inline_deletions(&old, &whole, &physical, true).unwrap();
        let deleted = ibcmd_module_blob::deleted_row_with_metadata(&physical, &metadata).unwrap();
        assert_eq!(
            ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&deleted).unwrap())
                .unwrap()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([(omitted, 0), (ATTRIBUTE.into(), 1)])
        );
    }

    #[test]
    fn offline_planner_detects_retirement_and_refuses_unbound_script() {
        let old = active()
            .into_iter()
            .map(|(name, blob)| (name, Arc::new(blob)))
            .collect::<BTreeMap<_, _>>();
        let reduced = without_owned(include_bytes!(
            "../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate"
        ));
        let patch = BTreeMap::from([(OWNER.to_string(), reduced.as_slice())]);
        crate::mssql_dump::with_memory_rows_table(&old, |table| {
            let ids = table_inline_deletions(table, &patch, &[], false)?;
            assert_eq!(ids, BTreeSet::from([ATTRIBUTE.to_owned()]));
            assert!(require_offline_empty(ids).is_err());
            require_offline_empty(table_inline_deletions(table, &BTreeMap::new(), &[], false)?)
        })
        .unwrap();
    }
}
