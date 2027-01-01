//! Universal fast incremental staging for adding one or more new metadata objects
//! (any of the 42 top-level configuration kinds, plus nested forms/templates/
//! subsystems/recalculations) to an existing MSSQL configuration without reading
//! all 50k+ rows from SQL Server or compiling unrelated objects.
//!
//! How it works:
//! - Detects whether any scoped candidate XML is absent from active `Config`
//!   (a single small batch query). If none are new, returns `Ok(None)` so
//!   existing-object edits continue on the normal patch path.
//! - Uses a two-tier `EmptyStageContext`:
//!   - **Tier 1 (zero tree walk)**: compiles with only `Configuration.xml` (if
//!     present) and the selected XMLs (~0.2–0.5s for self-contained objects).
//!   - **Tier 2 (automatic fallback)**: when an object references another object
//!     or generated type (e.g. `CatalogRef.*`, `CommonModule.*`, `Role` rights,
//!     `Subsystem` content), builds `ConfigIndex` from `source_root` and compiles
//!     only the selected object(s) via `empty_stage::prepare_object`.
//! - Patches only the affected top-level collection slot(s) in the active
//!   `Configuration` root descriptor (via `patch_root_collections`) and/or the
//!   affected owned-group slot (`FORMS`/`TEMPLATES`) on an existing parent object
//!   for a new nested form/template, keeping all other bytes identical.
//! - Round-trip verifies compiled descriptors and module bodies when `--verify`
//!   is enabled, then stages only the minimal delta rows (`Config`, `versions`,
//!   `root`, `version`) into `ConfigSave`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail, ensure};

use super::empty_stage::{
    EmptyStageContext, EmptyStageObject, descriptor_xmls_of, prepare_object, read_descriptor_xmls,
};
use super::files_stage::{FilesRefused, FilesSelection};
use super::override_stage::StageOverrides;
use super::patch_refusal::{self, ObjectFailure};
use super::stage_guard::{self, StageVerification};
use super::{
    GeneratedBlobReport, PreparedMetadataBodyStage, PreparedMetadataObjectStage, StageAdditions,
    StageSourceObjectsReport, decode_hex, default_stage_script_path,
    fetch_classified_versions_blob, fetch_config_blob, fetch_config_blobs_for_files,
    is_configuration_metadata_xml, legacy_non_xml_compile_axes, read_stage_source,
    source_relative_path, source_stage_change_ids, source_xml_version_from_bytes,
    stage_source_rows_bulk, staged_metadata_object_report, storage_table_stats,
    unqueried_storage_table_stats,
};
use crate::cli::MssqlStageSourceObjectsArgs;
use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::metadata_model::export::names::owned_groups;
use crate::metadata_model::export::{ExportContext, NameIndex, export_descriptor};
use crate::metadata_model::index::ROOT_COLLECTIONS;
use crate::metadata_model::root::{ConfigurationFacts, configuration_facts};
use crate::metadata_model::xml::MetadataXml;
use crate::module_blob::{
    MetadataSourceContext, SimpleMetadataXmlProperties, deflate_raw, hex_sha256, inflate_raw,
    parse_simple_metadata_xml_properties, patch_versions_blob_bytes_allowing_additions,
    unpack_module_blob_text,
};
use crate::plan::{diff_indexed_xml_values, parse_indexed_xml_values};
use crate::source_listing;
use crate::sql::SqlExec;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::root::export::{
    configuration_service_facts, configuration_version_and_comment, patch_root_collections,
    remove_root_collection_members, root_collection_groups, root_configuration_uuid, stored_shape,
    top_level_objects,
};

const OWNED_FORMS_CLASS: &str = "d5b0e5ed-256d-401c-9c36-f630cafd8a62";
const OWNED_TEMPLATES_CLASS: &str = "3daea016-69b7-4ed4-9453-127911372fe6";

struct CandidateObject {
    xml_path: PathBuf,
    relative_xml: String,
    uuid: String,
    kind: String,
    name: String,
    raw_xml: Arc<Vec<u8>>,
    is_top_level: bool,
    parent_relative_xml: Option<String>,
}

/// Attempts the fast incremental path for staging one or more new metadata
/// objects (any top-level kind or nested Form/Template) into `ConfigSave`.
///
/// Returns `Ok(None)` when the selection is a full import or contains no new
/// objects at all, allowing the standard patch pipeline to proceed unchanged.
pub(super) fn try_stage_new_objects(
    args: &MssqlStageSourceObjectsArgs,
    selection: Option<&FilesSelection>,
    sql: &SqlExec,
    original: Option<&MetadataSourceContext>,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
    metadata_xmls: &[PathBuf],
    common_module_xmls: &[PathBuf],
) -> Result<Option<StageSourceObjectsReport>> {
    let selection_has_cfg = selection.is_some_and(|sel| {
        sel.files()
            .iter()
            .any(|file| is_configuration_metadata_xml(file))
    });
    if args.per_row || args.path_prefix.is_empty() {
        if selection_has_cfg {
            return Err(FilesRefused::configuration_xml_unsupported().into());
        }
        return Ok(None);
    }

    // Collect non-Configuration candidate XML paths, deduplicated and sorted so
    // parent objects appear before their nested children.
    let mut explicit_cfg_xml = selection_has_cfg;
    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    let mut seen_rel: HashSet<String> = HashSet::new();
    for path in metadata_xmls.iter().chain(common_module_xmls.iter()) {
        let rel = source_relative_path(&args.source_root, path);
        if is_configuration_metadata_xml(&rel) {
            explicit_cfg_xml = true;
            continue;
        }
        if seen_rel.insert(rel.to_ascii_lowercase()) {
            candidate_paths.push(path.clone());
        }
    }

    if candidate_paths.is_empty() {
        return Ok(None);
    }
    candidate_paths.sort();

    // Parse candidate XML heads.
    let mut candidates = Vec::with_capacity(candidate_paths.len());
    let mut seen_uuids = HashSet::new();
    for xml_path in &candidate_paths {
        let raw_xml = Arc::new(read_source_bytes(original, xml_path)?);
        let properties = parse_simple_metadata_xml_properties(&raw_xml)
            .with_context(|| format!("failed to parse {}", xml_path.display()))?;
        let uuid = properties.uuid.to_ascii_lowercase();
        ensure!(
            seen_uuids.insert(uuid.clone()),
            "duplicate metadata object UUID in selection: {uuid}"
        );
        let relative_xml = source_relative_path(&args.source_root, xml_path);
        let (is_top_level, parent_relative_xml) = classify_object_path(&relative_xml);
        candidates.push(CandidateObject {
            xml_path: xml_path.clone(),
            relative_xml,
            uuid,
            kind: properties.kind,
            name: properties.name,
            raw_xml,
            is_top_level,
            parent_relative_xml,
        });
    }

    // Query Config once for candidate UUIDs to see which ones are brand new.
    let candidate_uuids: Vec<String> = candidates.iter().map(|c| c.uuid.clone()).collect();
    let existing_rows = fetch_config_blobs_for_files(sql, &args.database, &candidate_uuids)?;
    let mut existing_blobs: HashMap<String, Vec<u8>> = HashMap::new();
    for row in existing_rows {
        existing_blobs.insert(
            row.file_name.to_ascii_lowercase(),
            decode_hex(&row.binary_hex)?,
        );
    }

    let new_candidates: Vec<&CandidateObject> = candidates
        .iter()
        .filter(|candidate| !existing_blobs.contains_key(&candidate.uuid))
        .collect();
    if new_candidates.is_empty() {
        if selection_has_cfg {
            return Err(FilesRefused::configuration_xml_unsupported().into());
        }
        return Ok(None);
    }

    // Adding a new object via file selection requires its metadata XML file.
    if let Some(sel) = selection {
        for candidate in &new_candidates {
            let has_xml = sel
                .files()
                .iter()
                .any(|file| file.eq_ignore_ascii_case(&candidate.relative_xml));
            if !has_xml {
                return Err(FilesRefused::unsupported_message(format!(
                    "Загрузка невозможна: для нового объекта {}.{} нужно указать файл его описания {}",
                    candidate.kind, candidate.name, candidate.relative_xml
                ))
                .into());
            }
        }
    }

    let new_rel_set: HashSet<String> = new_candidates
        .iter()
        .map(|c| c.relative_xml.to_ascii_lowercase())
        .collect();

    // Separate new top-level objects from new nested objects on existing parents.
    let new_top_level: Vec<&CandidateObject> = new_candidates
        .iter()
        .copied()
        .filter(|c| c.is_top_level)
        .collect();
    let new_nested_on_existing: Vec<&CandidateObject> = new_candidates
        .iter()
        .copied()
        .filter(|c| {
            !c.is_top_level
                && c.parent_relative_xml
                    .as_ref()
                    .is_some_and(|parent| !new_rel_set.contains(&parent.to_ascii_lowercase()))
        })
        .collect();

    // If Configuration.xml was explicitly listed, at least one new top-level object must exist.
    if selection_has_cfg && new_top_level.is_empty() {
        return Err(FilesRefused::configuration_xml_unsupported().into());
    }

    // Read active Configuration root descriptor (needed both for root roster patching
    // and for fallback ConfigurationFacts in sparse directories).
    let root_blob = fetch_config_blob(sql, &args.database, "root")
        .context("failed to read active Config.root")?;
    let root_plain = inflate_raw(&root_blob).context("failed to inflate active Config.root")?;
    let root_row = parse_row(&root_plain).context("failed to parse active Config.root")?;
    let cfg_uuid = root_configuration_uuid(&root_row)?;

    let active_cfg_blob = fetch_config_blob(sql, &args.database, &cfg_uuid)
        .with_context(|| format!("failed to read active Configuration descriptor {cfg_uuid}"))?;
    let active_cfg_plain = inflate_raw(&active_cfg_blob)
        .with_context(|| format!("failed to inflate Configuration descriptor {cfg_uuid}"))?;
    let active_cfg_tree = parse_row(&active_cfg_plain)
        .with_context(|| format!("failed to parse Configuration descriptor {cfg_uuid}"))?;
    let cfg_facts = configuration_service_facts(&active_cfg_tree)?;

    // Build compiled objects via two-tier EmptyStageContext:
    // Tier 1: minimal files (Configuration.xml + candidates + existing parent XMLs) -> ~0.2s.
    // Tier 2: full ConfigIndex from source_root -> handles any cross-object reference!
    let version = args.source_version.map(|v| v.as_str());
    let fallback_facts = ConfigurationFacts {
        uuid: cfg_facts.uuid.clone(),
        compatibility: cfg_facts.compatibility,
        shape: stored_shape(&active_cfg_tree)?,
        features: Vec::new(),
    };
    let mut tier1_files: Vec<(PathBuf, Arc<Vec<u8>>)> = Vec::new();
    let cfg_xml_path = args.source_root.join("Configuration.xml");
    let cfg_xml_bytes = if cfg_xml_path.is_file() {
        let bytes = Arc::new(read_source_bytes(original, &cfg_xml_path)?);
        tier1_files.push((cfg_xml_path.clone(), bytes.clone()));
        Some(bytes)
    } else {
        None
    };
    let mut added_paths: HashSet<PathBuf> = HashSet::new();
    for candidate in &candidates {
        if added_paths.insert(candidate.xml_path.clone()) {
            tier1_files.push((candidate.xml_path.clone(), candidate.raw_xml.clone()));
        }
        if let Some(parent_rel) = &candidate.parent_relative_xml {
            let parent_path = at(&args.source_root, parent_rel);
            if parent_path.is_file() && added_paths.insert(parent_path.clone()) {
                let bytes = Arc::new(read_source_bytes(original, &parent_path)?);
                tier1_files.push((parent_path, bytes));
            }
        }
    }

    // Determine which candidates need full compilation (all new objects + any
    // co-selected existing objects that aren't purely an existing parent of a
    // new Form/Template whose descriptor we patch in-place).
    let mut existing_parent_rels: HashSet<String> = HashSet::new();
    for nested in &new_nested_on_existing {
        ensure!(
            matches!(nested.kind.as_str(), "Form" | "Template"),
            "incremental addition of nested {} ({}) under an existing owner is not supported yet; import the owner directory",
            nested.kind,
            nested.relative_xml
        );
        if let Some(parent_rel) = &nested.parent_relative_xml {
            existing_parent_rels.insert(parent_rel.to_ascii_lowercase());
        }
    }

    // Compile every candidate (including any co-selected existing parent of a
    // new Form/Template so edits to the parent's body files are not dropped;
    // the parent's descriptor row itself still comes from the in-place patch).
    let to_compile: Vec<&CandidateObject> = candidates.iter().collect();

    let verify = stage_guard::wanted(args.verify);
    let (context, compiled_objects) = compile_candidates_two_tier(
        &args.source_root,
        version,
        &tier1_files,
        &fallback_facts,
        Some(cfg_facts.module_group_uuid.clone()),
        &to_compile,
        verify,
    )?;

    let mut metadata_objects: Vec<PreparedMetadataObjectStage> = Vec::new();
    let mut new_ids: HashSet<String> = HashSet::new();
    let mut built_files: Vec<String> = Vec::new();
    let mut compiled_files: Vec<String> = Vec::new();

    // 1. Patch Configuration root descriptor for all new top-level objects.
    let mut patched_cfg_plain_for_verify: Option<(Vec<u8>, HashSet<String>, Vec<String>)> = None;
    if !new_top_level.is_empty() {
        let mut by_kind: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for candidate in &new_top_level {
            by_kind
                .entry(candidate.kind.clone())
                .or_default()
                .push((candidate.uuid.clone(), candidate.name.clone()));
        }
        let affected_kinds: BTreeSet<String> = by_kind.keys().cloned().collect();

        // Extract existing UUID lists for the affected kinds from the active root.
        let active_groups = root_collection_groups(&active_cfg_tree);
        let mut existing_by_kind: HashMap<String, Vec<String>> = HashMap::new();
        let mut all_existing_uuids_to_name: Vec<String> = Vec::new();
        for group in active_groups {
            if affected_kinds.contains(group.kind) {
                all_existing_uuids_to_name.extend(group.members.iter().cloned());
                existing_by_kind.insert(group.kind.to_owned(), group.members);
            }
        }
        for (kind, entries) in &by_kind {
            let existing = existing_by_kind.entry(kind.clone()).or_default();
            let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
            for (uuid, _) in entries {
                ensure!(
                    !existing_set.contains(uuid.as_str()),
                    "Configuration descriptor already lists {kind} {uuid}"
                );
            }
        }

        // Fetch existing descriptor names ONLY for the affected kinds.
        let existing_kind_rows =
            fetch_config_blobs_for_files(sql, &args.database, &all_existing_uuids_to_name)?;
        let mut existing_names: HashMap<String, String> =
            HashMap::with_capacity(existing_kind_rows.len());
        for row in existing_kind_rows {
            let uuid = row.file_name.to_ascii_lowercase();
            let bytes = decode_hex(&row.binary_hex)?;
            let plain = inflate_raw(&bytes)
                .with_context(|| format!("failed to inflate existing descriptor {uuid}"))?;
            let name = extract_object_name_from_descriptor(&plain)
                .with_context(|| format!("failed to read name of existing descriptor {uuid}"))?;
            existing_names.insert(uuid, name);
        }

        // Parse and validate Configuration.xml if present.
        let xml_children_by_kind = if let Some(bytes) = &cfg_xml_bytes {
            Some(parse_and_validate_configuration_xml(
                &active_cfg_tree,
                bytes,
                &cfg_uuid,
                &affected_kinds,
                explicit_cfg_xml,
            )?)
        } else {
            None
        };

        let mut updates: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (kind, new_pairs) in &by_kind {
            let existing_uuids = existing_by_kind.get(kind).map(Vec::as_slice).unwrap_or(&[]);
            let xml_names = xml_children_by_kind
                .as_ref()
                .map(|map| map.get(kind).map(Vec::as_slice).unwrap_or(&[]));
            let desired = plan_kind_roster(
                kind,
                existing_uuids,
                &existing_names,
                new_pairs,
                xml_names,
                explicit_cfg_xml,
            )?;
            updates.insert(kind.clone(), desired);
        }

        let patched_cfg_plain = patch_root_collections(&active_cfg_plain, &updates)?;
        let patched_cfg_blob = deflate_raw(&patched_cfg_plain)?;
        let added_top_uuids: HashSet<String> =
            new_top_level.iter().map(|c| c.uuid.clone()).collect();
        let affected_kind_list: Vec<String> = affected_kinds.into_iter().collect();
        patched_cfg_plain_for_verify = Some((
            patched_cfg_plain.clone(),
            added_top_uuids,
            affected_kind_list,
        ));

        metadata_objects.push(PreparedMetadataObjectStage {
            object_id: cfg_uuid.clone(),
            kind: "Configuration".to_string(),
            xml: cfg_xml_path,
            properties: SimpleMetadataXmlProperties {
                kind: "Configuration".to_string(),
                uuid: cfg_uuid.clone(),
                name: cfg_facts.name.clone(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            metadata_plain_bytes: patched_cfg_plain.len(),
            metadata_blob_sha256: hex_sha256(&patched_cfg_blob),
            metadata_blob: patched_cfg_blob,
            body_rows: Vec::new(),
        });
        compiled_files.push("Configuration.xml".to_string());
    }

    // 2. Patch existing parent descriptors for any new nested Form/Template objects.
    let mut patched_parents_for_verify: Vec<(Brace, Vec<u8>, HashSet<String>)> = Vec::new();
    if !new_nested_on_existing.is_empty() {
        let mut by_parent: BTreeMap<String, Vec<&CandidateObject>> = BTreeMap::new();
        for nested in &new_nested_on_existing {
            let parent_rel = nested
                .parent_relative_xml
                .clone()
                .ok_or_else(|| anyhow!("nested {} has no parent path", nested.relative_xml))?;
            by_parent.entry(parent_rel).or_default().push(*nested);
        }
        for (parent_rel, children) in by_parent {
            let parent_path = at(&args.source_root, &parent_rel);
            let parent_xml = read_source_bytes(original, &parent_path)?;
            let parent_props = parse_simple_metadata_xml_properties(&parent_xml)?;
            let parent_uuid = parent_props.uuid.to_ascii_lowercase();
            let active_parent_blob = fetch_config_blob(sql, &args.database, &parent_uuid)
                .with_context(|| {
                    format!("failed to read active parent descriptor {parent_uuid}")
                })?;
            let active_parent_plain = inflate_raw(&active_parent_blob)?;
            let active_parent_tree = parse_row(&active_parent_plain)?;

            let mut form_additions = Vec::new();
            let mut template_additions = Vec::new();
            let mut added_set = HashSet::new();
            for child in &children {
                added_set.insert(child.uuid.clone());
                if child.kind == "Form" {
                    form_additions.push(child.uuid.clone());
                } else {
                    template_additions.push(child.uuid.clone());
                }
            }
            let patched_parent_plain = patch_parent_owned_groups(
                &active_parent_plain,
                &form_additions,
                &template_additions,
            )?;
            let patched_parent_blob = deflate_raw(&patched_parent_plain)?;
            patched_parents_for_verify.push((
                active_parent_tree,
                patched_parent_plain.clone(),
                added_set,
            ));
            metadata_objects.push(PreparedMetadataObjectStage {
                object_id: parent_uuid,
                kind: parent_props.kind.clone(),
                xml: parent_path,
                properties: parent_props,
                metadata_plain_bytes: patched_parent_plain.len(),
                metadata_blob_sha256: hex_sha256(&patched_parent_blob),
                metadata_blob: patched_parent_blob,
                body_rows: Vec::new(),
            });
            compiled_files.push(parent_rel);
        }
    }

    // 3. Collect compiled objects (trimmed to file selection if active).
    let staged_uuid_set: HashSet<String> = candidates
        .iter()
        .map(|c| c.uuid.clone())
        .chain(existing_blobs.keys().cloned())
        .collect();
    let mut verify_descriptors: Vec<(&CandidateObject, Vec<u8>, Vec<(PathBuf, String, Vec<u8>)>)> =
        Vec::new();
    let mut warnings = Vec::new();
    for (candidate, mut empty_obj) in to_compile.iter().zip(compiled_objects) {
        let issues = std::mem::take(&mut empty_obj.warnings);
        let is_new = !existing_blobs.contains_key(&candidate.uuid);
        let is_patched_existing_parent =
            !is_new && existing_parent_rels.contains(&candidate.relative_xml.to_ascii_lowercase());
        let mut prepared = into_prepared(&args.source_root, empty_obj)?;
        let descriptor_plain = inflate_raw(&prepared.metadata_blob)?;
        if is_new {
            let compiled_tree = parse_row(&descriptor_plain)?;
            for group in owned_groups(&compiled_tree) {
                for child_uuid in &group.members {
                    ensure!(
                        staged_uuid_set.contains(child_uuid),
                        "new {}.{} references nested {} {} which is not included in the selection; add its XML file to the import",
                        candidate.kind,
                        candidate.name,
                        group.kind,
                        child_uuid
                    );
                }
            }
        }
        if is_patched_existing_parent {
            // The parent's descriptor row was already staged via in-place patch
            // above; retain only any co-selected body rows (e.g. ObjectModule.bsl).
            prepared.metadata_blob.clear();
            prepared.metadata_blob_sha256.clear();
            prepared.metadata_plain_bytes = 0;
        }
        if let Some(sel) = selection {
            let listed_lower: Vec<String> = sel.files().iter().map(|f| f.to_lowercase()).collect();
            let wants_xml = listed_lower
                .iter()
                .any(|f| *f == candidate.relative_xml.to_lowercase());
            if !wants_xml {
                prepared.metadata_blob.clear();
                prepared.metadata_blob_sha256.clear();
                prepared.metadata_plain_bytes = 0;
            }
            prepared.body_rows.retain(|body| {
                let rel = source_relative_path(&args.source_root, &body.path).to_lowercase();
                let folder = source_folder(&rel);
                listed_lower.iter().any(|listed| {
                    *listed == rel
                        || folder
                            .as_deref()
                            .is_some_and(|dir| listed.starts_with(&format!("{dir}/")))
                })
            });
        }
        // This path compiles every selected descriptor without a base, including
        // existing objects selected together with a new one.
        if !prepared.metadata_blob.is_empty() {
            super::check_active_document_targets(
                sql,
                &args.database,
                std::slice::from_ref(&candidate.xml_path),
                original,
            )?;
        }
        collect_form_warnings(
            &args.source_root,
            &prepared.body_rows,
            issues,
            &mut warnings,
        );
        if is_new {
            new_ids.insert(candidate.uuid.clone());
            built_files.push(format!("new {}", candidate.relative_xml));
        }
        let bsl_bodies: Vec<(PathBuf, String, Vec<u8>)> = prepared
            .body_rows
            .iter()
            .filter(|body| {
                let rel = source_relative_path(&args.source_root, &body.path);
                rel.to_ascii_lowercase().ends_with(".bsl")
                    && !rel.to_ascii_lowercase().contains("/ext/form/")
            })
            .map(|body| {
                (
                    body.path.clone(),
                    source_relative_path(&args.source_root, &body.path),
                    body.blob.clone(),
                )
            })
            .collect();
        verify_descriptors.push((
            *candidate,
            if prepared.metadata_blob.is_empty() {
                Vec::new()
            } else {
                descriptor_plain
            },
            bsl_bodies,
        ));
        if is_patched_existing_parent {
            if !prepared.body_rows.is_empty() {
                if let Some(existing_stage) = metadata_objects
                    .iter_mut()
                    .find(|stage| stage.object_id.eq_ignore_ascii_case(&candidate.uuid))
                {
                    existing_stage.body_rows.extend(prepared.body_rows);
                } else {
                    metadata_objects.push(prepared);
                }
            }
        } else if !prepared.metadata_blob.is_empty() || !prepared.body_rows.is_empty() {
            metadata_objects.push(prepared);
        }
    }
    if let Some(sel) = selection {
        ensure_all_selected_files_claimed(&args.source_root, sel, &metadata_objects)?;
    }

    // 4. Round-trip verification before writing anything to ConfigSave.
    let verification = if verify {
        warnings.sort();
        warnings.dedup();
        let started = Instant::now();
        let mut checked_files = 0usize;
        let mut identical_files = 0usize;

        if let Some((patched_plain, added_top, affected_kinds)) = &patched_cfg_plain_for_verify {
            let kind_refs: Vec<&str> = affected_kinds.iter().map(String::as_str).collect();
            let mut stripped = parse_row(patched_plain)?;
            remove_root_collection_members(&mut stripped, added_top, &kind_refs);
            ensure!(
                stripped == active_cfg_tree,
                "patched Configuration descriptor changed more than the added object collection(s)"
            );
            checked_files += 1;
        }
        for (active_parent_tree, patched_plain, added_set) in &patched_parents_for_verify {
            let mut stripped = parse_row(patched_plain)?;
            crate::metadata_model::export::names::remove_owned(&mut stripped, added_set);
            ensure!(
                &stripped == active_parent_tree,
                "patched parent descriptor changed more than the added owned object(s)"
            );
            checked_files += 1;
        }

        let (major, minor, patch) =
            ibcmd_restructure::configuration_service::CompatibilityMode::from_stored(
                cfg_facts.compatibility,
            )?
            .components();
        let compat = Compat(major, minor, patch);
        let shared_names = NameIndex::from_config_index(&context.descriptors.index);
        for (candidate, plain, bsl_bodies) in &verify_descriptors {
            if !plain.is_empty() {
                let candidate_version = source_xml_version_from_bytes(&candidate.raw_xml)?
                    .unwrap_or_else(|| context.version.clone());
                let export_ctx = ExportContext {
                    names: shared_names.clone(),
                    version: candidate_version,
                    compat,
                };
                let exact = verify_object_descriptor(
                    &candidate.kind,
                    &candidate.raw_xml,
                    plain,
                    &export_ctx,
                    &candidate.relative_xml,
                )?;
                checked_files += 1;
                if exact {
                    identical_files += 1;
                }
            }
            for (path, rel, blob) in bsl_bodies {
                let source_bytes = read_source_bytes(original, path)?;
                let exact = verify_module_body(&source_bytes, blob, rel)?;
                checked_files += 1;
                if exact {
                    identical_files += 1;
                }
            }
        }
        let elapsed = started.elapsed().as_secs_f64();
        Some(StageVerification {
            warnings,
            checked_files,
            identical_files,
            state_rows: metadata_objects
                .iter()
                .map(|o| usize::from(!o.metadata_blob.is_empty()) + o.body_rows.len())
                .sum::<usize>()
                + 3,
            read_seconds: 0.0,
            export_seconds: elapsed,
            total_seconds: elapsed,
        })
    } else {
        None
    };

    let changes = source_stage_change_ids(&metadata_objects, &[]);
    let versions_blob = fetch_classified_versions_blob(
        sql,
        &args.database,
        &legacy_non_xml_compile_axes(),
        changes.len(),
    )?;
    let patched_versions =
        patch_versions_blob_bytes_allowing_additions(&versions_blob, &changes, true)?;
    let additions = StageAdditions {
        new_ids: new_ids.clone(),
        deleted_row: None,
        deleted_names: Vec::new(),
    };

    let before = if args.script_only {
        unqueried_storage_table_stats("ConfigSave")
    } else {
        storage_table_stats(sql, &args.database, "ConfigSave")?
    };
    let scripts = stage_source_rows_bulk(
        args,
        sql,
        &metadata_objects,
        &[],
        &patched_versions.blob,
        &additions,
        snapshot,
    )?;
    let after = if args.script_only {
        before.clone()
    } else {
        storage_table_stats(sql, &args.database, "ConfigSave")?
    };
    let script = scripts.last().cloned().unwrap_or_else(|| {
        args.script_output.clone().unwrap_or_else(|| {
            default_stage_script_path(
                &args.database,
                &format!("source_objects_{}_0", metadata_objects.len()),
            )
        })
    });

    built_files.sort();
    compiled_files.sort();
    let new_count = new_ids.len();
    let overrides = Some(StageOverrides {
        built_objects: new_count,
        new_objects: new_count,
        compiled_descriptors: compiled_files.len(),
        built_files,
        compiled_files,
        ..StageOverrides::default()
    });
    let metadata_object_reports = metadata_objects
        .into_iter()
        .map(staged_metadata_object_report)
        .collect();

    Ok(Some(StageSourceObjectsReport {
        database: args.database.clone(),
        source_version: args
            .source_version
            .map(|version| version.as_str().to_string()),
        metadata_objects: metadata_object_reports,
        common_modules: Vec::new(),
        scripts,
        script,
        before,
        after,
        versions_blob: GeneratedBlobReport {
            bytes: patched_versions.blob.len(),
            sha256: patched_versions.output_sha256,
        },
        expected_stage: None,
        version_replacements: patched_versions.replacements,
        verification,
        overrides,
        exact_stage: None,
    }))
}

fn compile_candidates_two_tier(
    source_root: &Path,
    version: Option<&str>,
    tier1_files: &[(PathBuf, Arc<Vec<u8>>)],
    fallback_facts: &ConfigurationFacts,
    fallback_module_group: Option<String>,
    candidates: &[&CandidateObject],
    verify: bool,
) -> Result<(EmptyStageContext, Vec<EmptyStageObject>)> {
    // Tier 1: minimal context without walking the source tree.
    if let Ok(ctx) = EmptyStageContext::for_incremental(
        source_root,
        version,
        tier1_files,
        fallback_facts.clone(),
        fallback_module_group.clone(),
        None,
    ) {
        let compiled: Vec<EmptyStageObject> = candidates
            .iter()
            .map(|c| prepare_object(&ctx, &c.xml_path, true, false, verify))
            .collect();
        if compiled.iter().all(|obj| obj.failures.is_empty()) {
            return Ok((ctx, compiled));
        }
    }

    // Tier 2: full ConfigIndex from source_root (needed when the new object
    // references existing types/objects/modules/roles).
    let walked = source_listing::walk(source_root)?;
    let descriptor_paths = descriptor_xmls_of(source_root, &walked.files);
    let files = read_descriptor_xmls(&descriptor_paths)?;
    let ctx = EmptyStageContext::for_incremental(
        source_root,
        version,
        &files,
        fallback_facts.clone(),
        fallback_module_group,
        walked.listing,
    )?;
    drop(files);
    let compiled: Vec<EmptyStageObject> = candidates
        .iter()
        .map(|c| prepare_object(&ctx, &c.xml_path, true, false, verify))
        .collect();
    let failures: Vec<ObjectFailure> = compiled
        .iter()
        .filter(|obj| !obj.failures.is_empty())
        .map(|obj| {
            let reasons = obj
                .failures
                .iter()
                .map(|f| format!("{}: {}", f.family, f.error))
                .collect::<Vec<_>>()
                .join("; ");
            ObjectFailure {
                xml: obj.xml.clone(),
                error: anyhow!("cannot build from the tree: {reasons}"),
            }
        })
        .collect();
    if !failures.is_empty() {
        return Err(patch_refusal::refusal(source_root, failures));
    }
    Ok((ctx, compiled))
}

fn collect_form_warnings(
    root: &Path,
    bodies: &[PreparedMetadataBodyStage],
    issues: Vec<crate::extension::build::BuildIssue>,
    warnings: &mut Vec<String>,
) {
    for issue in issues {
        if issue.code == "form_handler_dropped"
            && bodies
                .iter()
                .any(|body| source_relative_path(root, &body.path) == issue.element)
        {
            warnings.push(issue.message);
        }
    }
}

fn into_prepared(root: &Path, object: EmptyStageObject) -> Result<PreparedMetadataObjectStage> {
    let Some(properties) = object.properties else {
        bail!(
            "compiled object {} has no readable XML properties",
            object.xml.display()
        );
    };
    let mut descriptor = None;
    let mut body_rows = Vec::new();
    for row in object.rows {
        if row.file_name.eq_ignore_ascii_case(&object.uuid) {
            descriptor = Some(row);
        } else {
            body_rows.push(PreparedMetadataBodyStage {
                body_id: row.file_name,
                path: at(root, &row.source),
                blob_sha256: hex_sha256(&row.blob),
                blob: row.blob,
            });
        }
    }
    let Some(descriptor) = descriptor else {
        bail!(
            "compiled object {} produced no descriptor row",
            object.xml.display()
        );
    };
    Ok(PreparedMetadataObjectStage {
        object_id: object.uuid,
        kind: object.kind,
        xml: object.xml,
        properties,
        metadata_plain_bytes: descriptor.plain.as_ref().map_or(0, Vec::len),
        metadata_blob_sha256: hex_sha256(&descriptor.blob),
        metadata_blob: descriptor.blob,
        body_rows,
    })
}

fn read_source_bytes(source: Option<&MetadataSourceContext>, path: &Path) -> Result<Vec<u8>> {
    Ok(read_stage_source(source, path)?.to_vec())
}

fn at(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

fn source_folder(source: &str) -> Option<String> {
    let (folder, name) = source.rsplit_once('/').unwrap_or(("", source));
    let (stem, _) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(if folder.is_empty() {
        stem.to_string()
    } else {
        format!("{folder}/{stem}")
    })
}

/// Classifies a relative XML path as either a top-level metadata object
/// (`<RootCollection>/<Name>.xml`) or a nested object with its direct parent's
/// relative XML path (e.g. `Catalogs/X/Forms/F.xml` -> `Some("Catalogs/X.xml")`).
pub(crate) fn classify_object_path(relative: &str) -> (bool, Option<String>) {
    let parts: Vec<&str> = relative.split('/').collect();
    if parts.len() == 2
        && ROOT_COLLECTIONS
            .iter()
            .any(|(folder, _)| folder.eq_ignore_ascii_case(parts[0]))
    {
        return (true, None);
    }
    if parts.len() >= 4 {
        let parent_dir = parts[..parts.len() - 2].join("/");
        return (false, Some(format!("{parent_dir}.xml")));
    }
    (false, None)
}

/// Computes the exact updated UUID roster for one top-level metadata kind,
/// preserving the relative order of all existing UUIDs and inserting each new
/// object at its `Configuration.xml` position (or appended when sparse).
pub(crate) fn plan_kind_roster(
    kind: &str,
    existing_uuids: &[String],
    existing_names: &HashMap<String, String>,
    new_objects: &[(String, String)],
    cfg_xml_names: Option<&[String]>,
    strict_cfg_xml: bool,
) -> Result<Vec<String>> {
    let mut existing_by_name_lower: HashMap<String, String> =
        HashMap::with_capacity(existing_uuids.len());
    for uuid in existing_uuids {
        let uuid_lower = uuid.to_ascii_lowercase();
        let name = existing_names
            .get(&uuid_lower)
            .ok_or_else(|| anyhow!("missing name for existing {kind} {uuid_lower}"))?;
        existing_by_name_lower.insert(name.to_ascii_lowercase(), uuid_lower);
    }

    let mut new_by_name_lower: HashMap<String, String> = HashMap::with_capacity(new_objects.len());
    for (uuid, name) in new_objects {
        let uuid_lower = uuid.to_ascii_lowercase();
        let name_lower = name.to_ascii_lowercase();
        ensure!(
            !existing_by_name_lower.contains_key(&name_lower),
            "{kind} {name} already exists in the active configuration under a different UUID"
        );
        ensure!(
            new_by_name_lower.insert(name_lower, uuid_lower).is_none(),
            "duplicate new {kind} name {name}"
        );
    }

    let Some(xml_names) = cfg_xml_names else {
        let mut sorted = new_objects.to_vec();
        sorted.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()));
        let mut out: Vec<String> = existing_uuids
            .iter()
            .map(|u| u.to_ascii_lowercase())
            .collect();
        out.extend(sorted.into_iter().map(|(u, _)| u.to_ascii_lowercase()));
        return Ok(out);
    };

    let mut seen_in_xml = HashSet::with_capacity(xml_names.len());
    for name in xml_names {
        let lower = name.to_ascii_lowercase();
        ensure!(
            seen_in_xml.insert(lower),
            "Configuration.xml lists {kind} {name} more than once"
        );
    }
    for (_, name) in new_objects {
        ensure!(
            seen_in_xml.contains(&name.to_ascii_lowercase()),
            "Configuration.xml does not list new {kind} {name} in <ChildObjects>"
        );
    }

    if strict_cfg_xml {
        let expected: BTreeSet<String> = existing_by_name_lower
            .keys()
            .chain(new_by_name_lower.keys())
            .cloned()
            .collect();
        let actual: BTreeSet<String> = seen_in_xml.iter().cloned().collect();
        if actual != expected {
            let added_extra: Vec<&str> = actual.difference(&expected).map(String::as_str).collect();
            let removed_extra: Vec<&str> =
                expected.difference(&actual).map(String::as_str).collect();
            bail!(
                "Configuration.xml changes {kind} entries outside the selected additions (extra added: {added_extra:?}, removed: {removed_extra:?})"
            );
        }
    }

    let mut before_first: Vec<String> = Vec::new();
    let mut after_existing: HashMap<String, Vec<String>> = HashMap::new();
    let mut last_existing_uuid: Option<String> = None;
    for name in xml_names {
        let lower = name.to_ascii_lowercase();
        if let Some(existing_uuid) = existing_by_name_lower.get(&lower) {
            last_existing_uuid = Some(existing_uuid.clone());
        } else if let Some(new_uuid) = new_by_name_lower.get(&lower) {
            match &last_existing_uuid {
                Some(anchor) => after_existing
                    .entry(anchor.clone())
                    .or_default()
                    .push(new_uuid.clone()),
                None => before_first.push(new_uuid.clone()),
            }
        }
    }

    let mut out = Vec::with_capacity(existing_uuids.len() + new_objects.len());
    out.extend(before_first);
    for uuid in existing_uuids {
        let lower = uuid.to_ascii_lowercase();
        out.push(lower.clone());
        if let Some(inserted) = after_existing.remove(&lower) {
            out.extend(inserted);
        }
    }
    ensure!(
        out.len() == existing_uuids.len() + new_objects.len(),
        "failed to place every new {kind} in the Configuration roster"
    );
    Ok(out)
}

/// Parses `Configuration.xml` and returns its `<ChildObjects>` lists grouped by
/// metadata kind. When `strict` is true (i.e. `Configuration.xml` was explicitly
/// listed), also verifies root UUID, `Properties/Name`, and that no unrelated
/// child kind changed count.
pub(crate) fn parse_and_validate_configuration_xml(
    active_cfg_tree: &Brace,
    cfg_xml_bytes: &[u8],
    expected_cfg_uuid: &str,
    affected_kinds: &BTreeSet<String>,
    strict: bool,
) -> Result<BTreeMap<String, Vec<String>>> {
    let doc = MetadataXml::parse(cfg_xml_bytes).context("failed to parse Configuration.xml")?;
    let root = doc
        .object()
        .context("Configuration.xml has no root object")?;
    ensure!(
        root.name == "Configuration",
        "Configuration.xml root element is {}, expected Configuration",
        root.name
    );
    let xml_uuid = root
        .attr("uuid")
        .ok_or_else(|| anyhow!("Configuration.xml has no uuid attribute"))?
        .to_ascii_lowercase();
    ensure!(
        xml_uuid == expected_cfg_uuid.to_ascii_lowercase(),
        "Configuration.xml uuid {xml_uuid} does not match active Configuration {expected_cfg_uuid}"
    );

    if strict {
        let stored_facts = configuration_service_facts(active_cfg_tree)?;
        let (stored_version, stored_comment) = configuration_version_and_comment(active_cfg_tree)?;
        if let Some(props) = root.child("Properties") {
            if let Some(xml_name) = props.child_text("Name").map(str::trim) {
                ensure!(
                    xml_name == stored_facts.name,
                    "Configuration.xml changes Properties/Name ({} -> {xml_name}); partial Configuration.xml import only supports adding selected objects",
                    stored_facts.name
                );
            }
            let xml_version = props.child_text("Version").unwrap_or_default().trim();
            ensure!(
                xml_version == stored_version,
                "Configuration.xml changes Properties/Version ({stored_version:?} -> {xml_version:?}); partial Configuration.xml import only supports adding selected objects"
            );
            let xml_comment = props.child_text("Comment").unwrap_or_default().trim();
            ensure!(
                xml_comment == stored_comment.trim(),
                "Configuration.xml changes Properties/Comment; partial Configuration.xml import only supports adding selected objects"
            );
            if props.child("CompatibilityMode").is_some() {
                let xml_facts = configuration_facts(cfg_xml_bytes)?;
                ensure!(
                    xml_facts.compatibility == stored_facts.compatibility,
                    "Configuration.xml changes Properties/CompatibilityMode ({} -> {}); partial Configuration.xml import only supports adding selected objects",
                    stored_facts.compatibility,
                    xml_facts.compatibility
                );
            }
        }
    }

    let mut by_kind: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut xml_other_counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(children) = root.child("ChildObjects") {
        for child in &children.children {
            let text = child.text.trim();
            ensure!(
                !text.is_empty(),
                "Configuration.xml has an empty <{}> entry",
                child.name
            );
            by_kind
                .entry(child.name.clone())
                .or_default()
                .push(text.to_owned());
            if !affected_kinds.contains(&child.name) {
                *xml_other_counts.entry(child.name.clone()).or_default() += 1;
            }
        }
    }

    if strict {
        let mut stored_other_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (kind, _) in top_level_objects(active_cfg_tree)? {
            if !affected_kinds.contains(&kind) {
                *stored_other_counts.entry(kind).or_default() += 1;
            }
        }
        if xml_other_counts != stored_other_counts {
            let mut diffs = Vec::new();
            let all_kinds: BTreeSet<&str> = xml_other_counts
                .keys()
                .chain(stored_other_counts.keys())
                .map(String::as_str)
                .collect();
            for kind in all_kinds {
                let before = stored_other_counts.get(kind).copied().unwrap_or(0);
                let after = xml_other_counts.get(kind).copied().unwrap_or(0);
                if before != after {
                    diffs.push(format!("{kind}: {before} -> {after}"));
                }
            }
            bail!(
                "Configuration.xml changes unselected ChildObjects ({}); partial import only supports adding the selected objects",
                diffs.join(", ")
            );
        }
    }

    Ok(by_kind)
}

/// Appends new owned Form / Template UUIDs into the corresponding owned-group
/// slot(s) of an existing parent descriptor, preserving every other byte.
pub(crate) fn patch_parent_owned_groups(
    active_parent_plain: &[u8],
    add_forms: &[String],
    add_templates: &[String],
) -> Result<Vec<u8>> {
    let mut tree = parse_row(active_parent_plain)?;
    let existing = owned_groups(&tree);
    for uuid in add_forms.iter().chain(add_templates.iter()) {
        let lower = uuid.to_ascii_lowercase();
        ensure!(
            !existing.iter().any(|g| g.members.contains(&lower)),
            "parent descriptor already lists owned object {lower}"
        );
    }
    if !add_forms.is_empty() {
        ensure!(
            append_owned_group_members(&mut tree, OWNED_FORMS_CLASS, add_forms),
            "parent descriptor has no Forms collection slot"
        );
    }
    if !add_templates.is_empty() {
        ensure!(
            append_owned_group_members(&mut tree, OWNED_TEMPLATES_CLASS, add_templates),
            "parent descriptor has no Templates collection slot"
        );
    }
    Ok(serialize_row(&tree))
}

fn append_owned_group_members(node: &mut Brace, class_id: &str, additions: &[String]) -> bool {
    let Some(members) = node.as_list_mut() else {
        return false;
    };
    if members.len() >= 2
        && members[0].as_atom() == Some(class_id)
        && let Some(count) = members[1]
            .as_atom()
            .and_then(|value| value.parse::<usize>().ok())
        && count == members.len() - 2
        && members[2..].iter().all(|m| m.as_atom().is_some())
    {
        for uuid in additions {
            members.push(Brace::uuid(uuid));
        }
        members[1] = Brace::Atom((members.len() - 2).to_string());
        return true;
    }
    for member in members {
        if append_owned_group_members(member, class_id, additions) {
            return true;
        }
    }
    false
}

/// Reads the object name from any standard stored metadata descriptor's
/// `{3, {1, 0, <uuid>}, "Name", ...}` header.
pub(crate) fn extract_object_name_from_descriptor(plain: &[u8]) -> Result<String> {
    let tree = parse_row(plain)?;
    find_header_name(&tree)
        .ok_or_else(|| anyhow!("metadata descriptor has no standard object header"))
}

fn find_header_name(node: &Brace) -> Option<String> {
    let members = node.as_list()?;
    if members.len() == 9
        && members.first().and_then(Brace::as_atom) == Some("3")
        && members
            .get(1)
            .and_then(Brace::as_list)
            .is_some_and(|identity| {
                identity.len() == 3 && identity.get(1).and_then(Brace::as_atom) == Some("0")
            })
        && let Some(name) = members.get(2).and_then(Brace::as_str)
    {
        return Some(name.to_owned());
    }
    members.iter().find_map(find_header_name)
}

fn verify_object_descriptor(
    kind: &str,
    source_xml: &[u8],
    compiled_plain: &[u8],
    context: &ExportContext,
    relative_path: &str,
) -> Result<bool> {
    let exported = export_descriptor(kind, compiled_plain, context)
        .with_context(|| format!("failed to export compiled {kind} {relative_path}"))?;
    if exported.as_bytes() == source_xml {
        return Ok(true);
    }
    let left = parse_indexed_xml_values(exported.as_bytes())
        .with_context(|| format!("failed to parse exported XML for {relative_path}"))?;
    let right = parse_indexed_xml_values(source_xml)
        .with_context(|| format!("failed to parse source XML for {relative_path}"))?;
    let prefix = format!("MetaDataObject[1]/{kind}[1]");
    let diffs = diff_indexed_xml_values(&left, &right, &[prefix]);
    ensure!(
        diffs.is_empty(),
        "compiled {kind} {relative_path} differs from source XML ({} differences, first: {:?})",
        diffs.len(),
        diffs.first()
    );
    Ok(false)
}

fn normalize_text_for_verify(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    String::from_utf8_lossy(body).replace("\r\n", "\n")
}

fn verify_module_body(
    source_bytes: &[u8],
    packed_blob: &[u8],
    relative_path: &str,
) -> Result<bool> {
    let unpacked = unpack_module_blob_text(packed_blob)
        .with_context(|| format!("failed to unpack compiled module body {relative_path}"))?;
    if unpacked == source_bytes {
        return Ok(true);
    }
    ensure!(
        normalize_text_for_verify(&unpacked) == normalize_text_for_verify(source_bytes),
        "compiled module body {relative_path} differs from source text"
    );
    Ok(false)
}

fn ensure_all_selected_files_claimed(
    root: &Path,
    selection: &FilesSelection,
    objects: &[PreparedMetadataObjectStage],
) -> Result<()> {
    let listed: Vec<String> = selection
        .files()
        .iter()
        .map(|file| file.to_lowercase())
        .collect();
    let mut claimed = vec![false; listed.len()];
    let mut claim = |source: &Path, folder_too: bool| {
        let rel = source_relative_path(root, source).to_lowercase();
        let folder = folder_too.then(|| source_folder(&rel)).flatten();
        for (index, file) in listed.iter().enumerate() {
            let inside = folder
                .as_deref()
                .is_some_and(|dir| file.starts_with(&format!("{dir}/")));
            if *file == rel || inside {
                claimed[index] = true;
            }
        }
    };
    for object in objects {
        if !object.metadata_blob.is_empty() {
            claim(&object.xml, false);
        }
        for body in &object.body_rows {
            claim(&body.path, true);
        }
    }
    let unplaced: Vec<&str> = selection
        .files()
        .iter()
        .zip(&claimed)
        .filter(|(_, claimed)| !**claimed)
        .map(|(file, _)| file.as_str())
        .collect();
    if !unplaced.is_empty() {
        return Err(FilesRefused::unsupported_message(format!(
            "Загрузка невозможна: файл(ы) {} не соответствуют ни одной подготовленной строке конфигурации",
            unplaced.join(", ")
        ))
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::root::ConfigurationShape;

    const MOD_A: &str = "11111111-2222-4333-8444-555555555551";
    const MOD_B: &str = "11111111-2222-4333-8444-555555555552";
    const MOD_NEW: &str = "11111111-2222-4333-8444-555555555553";
    const FORM_OLD: &str = "22222222-2222-4333-8444-555555555551";
    const FORM_NEW: &str = "22222222-2222-4333-8444-555555555552";
    const TPL_NEW: &str = "33333333-2222-4333-8444-555555555551";

    #[test]
    fn classifies_top_level_and_nested_object_paths() {
        assert_eq!(classify_object_path("CommonModules/Mod.xml"), (true, None));
        assert_eq!(classify_object_path("Catalogs/Items.xml"), (true, None));
        assert_eq!(classify_object_path("Roles/Admin.xml"), (true, None));
        assert_eq!(classify_object_path("HTTPServices/Api.xml"), (true, None));
        assert_eq!(
            classify_object_path("InformationRegisters/Prices.xml"),
            (true, None)
        );
        assert_eq!(
            classify_object_path("Catalogs/Items/Forms/ItemForm.xml"),
            (false, Some("Catalogs/Items.xml".to_owned()))
        );
        assert_eq!(
            classify_object_path("DataProcessors/Tool/Templates/Print.xml"),
            (false, Some("DataProcessors/Tool.xml".to_owned()))
        );
    }

    #[test]
    fn plans_roster_in_configuration_xml_order_for_any_kind_and_rejects_collisions() {
        let existing_uuids = vec![MOD_A.to_owned(), MOD_B.to_owned()];
        let existing_names = HashMap::from([
            (MOD_A.to_owned(), "AlphaRole".to_owned()),
            (MOD_B.to_owned(), "GammaRole".to_owned()),
        ]);
        let new_objects = vec![(MOD_NEW.to_owned(), "BetaRole".to_owned())];
        let xml_order = vec![
            "AlphaRole".to_owned(),
            "BetaRole".to_owned(),
            "GammaRole".to_owned(),
        ];
        let planned = plan_kind_roster(
            "Role",
            &existing_uuids,
            &existing_names,
            &new_objects,
            Some(&xml_order),
            true,
        )
        .unwrap();
        assert_eq!(planned, vec![MOD_A, MOD_NEW, MOD_B]);

        // Sparse directory without Configuration.xml appends cleanly.
        let sparse = plan_kind_roster(
            "Role",
            &existing_uuids,
            &existing_names,
            &new_objects,
            None,
            false,
        )
        .unwrap();
        assert_eq!(sparse, vec![MOD_A, MOD_B, MOD_NEW]);

        // Strict mode rejects unlisted removal of an existing object of the same kind.
        let missing_existing = vec!["AlphaRole".to_owned(), "BetaRole".to_owned()];
        let err = plan_kind_roster(
            "Role",
            &existing_uuids,
            &existing_names,
            &new_objects,
            Some(&missing_existing),
            true,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("removed"), "{err:#}");

        // Case-insensitive name collision is refused.
        let dup = vec![(MOD_NEW.to_owned(), "alpharole".to_owned())];
        let err = plan_kind_roster(
            "Role",
            &existing_uuids,
            &existing_names,
            &dup,
            Some(&xml_order),
            false,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("already exists"), "{err:#}");
    }

    #[test]
    fn patches_existing_parent_owned_groups_in_place() {
        let active = format!(
            "\u{feff}{{1,{{{OWNED_TEMPLATES_CLASS},0}},{{{OWNED_FORMS_CLASS},1,{FORM_OLD}}},{{7,keep}}}}"
        );
        let active_tree = parse_row(active.as_bytes()).unwrap();
        let patched = patch_parent_owned_groups(
            active.as_bytes(),
            &[FORM_NEW.to_owned()],
            &[TPL_NEW.to_owned()],
        )
        .unwrap();
        let mut stripped = parse_row(&patched).unwrap();
        let added = HashSet::from([FORM_NEW.to_owned(), TPL_NEW.to_owned()]);
        assert_eq!(
            crate::metadata_model::export::names::remove_owned(&mut stripped, &added),
            2
        );
        assert_eq!(stripped, active_tree);
    }

    #[test]
    fn incremental_form_addition_warns_only_for_a_dropped_action() {
        const BODY: &str = "CommonForms/Item/Ext/Form.xml";
        for extra in ["<Action>Old</Action>", ""] {
            let root = crate::test_scratch::TestScratch::new("ibcmd-inc-form");
            let body = root.join(BODY);
            std::fs::create_dir_all(body.parent().unwrap()).unwrap();
            std::fs::write(
                &body,
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
<AutoCommandBar name="FormCommandBar" id="-1"/>
<Commands><Command name="Run" id="1000001">{extra}<Action>New</Action></Command></Commands>
</Form>"#
                ),
            )
            .unwrap();
            let descriptor = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
<CommonForm uuid="{FORM_NEW}"><Properties><Name>Item</Name><Synonym/><Comment/><FormType>Managed</FormType></Properties></CommonForm>
</MetaDataObject>"#
            );
            let candidate = CandidateObject {
                xml_path: root.join("CommonForms/Item.xml"),
                relative_xml: "CommonForms/Item.xml".into(),
                uuid: FORM_NEW.into(),
                kind: "CommonForm".into(),
                name: "Item".into(),
                raw_xml: Arc::new(descriptor.into_bytes()),
                is_top_level: true,
                parent_relative_xml: None,
            };
            std::fs::write(&candidate.xml_path, candidate.raw_xml.as_slice()).unwrap();
            let files = [(candidate.xml_path.clone(), candidate.raw_xml.clone())];
            let facts = ConfigurationFacts {
                uuid: "66193438-abc5-410b-a1f1-a204102d1a62".to_owned(),
                compatibility: 80327,
                shape: ConfigurationShape::V68,
                features: Vec::new(),
            };
            let (_, mut objects) = compile_candidates_two_tier(
                &root,
                Some("2.20"),
                &files,
                &facts,
                None,
                &[&candidate],
                true,
            )
            .unwrap();
            let mut object = objects.pop().unwrap();
            let issues = std::mem::take(&mut object.warnings);
            let prepared = into_prepared(&root, object).unwrap();
            assert!(prepared.body_rows.iter().any(|row| row.path == body));
            let mut warnings = Vec::new();
            collect_form_warnings(&root, &prepared.body_rows, issues, &mut warnings);
            if extra.is_empty() {
                assert!(warnings.is_empty());
            } else {
                assert_eq!(warnings.len(), 1);
                for part in [BODY, "Run", "Old"] {
                    assert!(warnings[0].contains(part));
                }
                assert!(!warnings[0].contains("New"));
            }
        }
    }

    #[test]
    fn compiles_and_round_trip_verifies_multiple_new_metadata_kinds() {
        let dir =
            std::env::temp_dir().join(format!("ibcmd-rs-inc-add-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("CommonModules/AddedMod/Ext")).unwrap();
        std::fs::create_dir_all(dir.join("HTTPServices/AddedApi/Ext")).unwrap();
        std::fs::create_dir_all(dir.join("Roles/AddedRole/Ext")).unwrap();

        let cm_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<CommonModule uuid="{MOD_A}">
		<Properties>
			<Name>AddedMod</Name>
			<Synonym/>
			<Comment/>
			<Global>false</Global>
			<ClientManagedApplication>false</ClientManagedApplication>
			<Server>true</Server>
			<ExternalConnection>false</ExternalConnection>
			<ClientOrdinaryApplication>false</ClientOrdinaryApplication>
			<ServerCall>false</ServerCall>
			<Privileged>false</Privileged>
			<ReturnValuesReuse>DontUse</ReturnValuesReuse>
		</Properties>
	</CommonModule>
</MetaDataObject>
"#
        );
        let http_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<HTTPService uuid="{MOD_B}">
		<Properties>
			<Name>AddedApi</Name>
			<Synonym/>
			<Comment/>
			<RootURL>added-api</RootURL>
			<ReuseSessions>DontUse</ReuseSessions>
			<SessionMaxAge>20</SessionMaxAge>
		</Properties>
		<ChildObjects/>
	</HTTPService>
</MetaDataObject>
"#
        );
        let role_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<Role uuid="{MOD_NEW}">
		<Properties>
			<Name>AddedRole</Name>
			<Synonym/>
			<Comment/>
		</Properties>
	</Role>
</MetaDataObject>
"#
        );
        let cm_path = dir.join("CommonModules/AddedMod.xml");
        let http_path = dir.join("HTTPServices/AddedApi.xml");
        let role_path = dir.join("Roles/AddedRole.xml");
        std::fs::write(&cm_path, &cm_xml).unwrap();
        std::fs::write(
            dir.join("CommonModules/AddedMod/Ext/Module.bsl"),
            "// mod\r\n",
        )
        .unwrap();
        std::fs::write(&http_path, &http_xml).unwrap();
        std::fs::write(
            dir.join("HTTPServices/AddedApi/Ext/Module.bsl"),
            "// api\r\n",
        )
        .unwrap();
        std::fs::write(&role_path, &role_xml).unwrap();

        let fallback = ConfigurationFacts {
            uuid: "66193438-abc5-410b-a1f1-a204102d1a62".to_owned(),
            compatibility: 80327,
            shape: ConfigurationShape::V68,
            features: Vec::new(),
        };
        let files = vec![
            (cm_path.clone(), Arc::new(cm_xml.as_bytes().to_vec())),
            (http_path.clone(), Arc::new(http_xml.as_bytes().to_vec())),
            (role_path.clone(), Arc::new(role_xml.as_bytes().to_vec())),
        ];
        let ctx =
            EmptyStageContext::for_incremental(&dir, Some("2.20"), &files, fallback, None, None)
                .unwrap();
        let export_ctx = ExportContext {
            names: NameIndex::from_config_index(&ctx.descriptors.index),
            version: "2.20".to_owned(),
            compat: Compat(8, 3, 27),
        };
        for (kind, path, xml, rel) in [
            (
                "CommonModule",
                &cm_path,
                cm_xml.as_bytes(),
                "CommonModules/AddedMod.xml",
            ),
            (
                "HTTPService",
                &http_path,
                http_xml.as_bytes(),
                "HTTPServices/AddedApi.xml",
            ),
            (
                "Role",
                &role_path,
                role_xml.as_bytes(),
                "Roles/AddedRole.xml",
            ),
        ] {
            let empty_obj = prepare_object(&ctx, path, true, false, true);
            assert!(
                empty_obj.failures.is_empty(),
                "{kind}: {:?}",
                empty_obj.failures
            );
            let prepared = into_prepared(&dir, empty_obj).unwrap();
            let plain = inflate_raw(&prepared.metadata_blob).unwrap();
            assert_eq!(
                extract_object_name_from_descriptor(&plain).unwrap(),
                prepared.properties.name
            );
            verify_object_descriptor(kind, xml, &plain, &export_ctx, rel).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
