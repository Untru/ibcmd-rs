//! Fast incremental staging for adding one or more new `CommonModule` objects
//! to an existing MSSQL configuration without scanning or compiling the whole
//! configuration tree.
//!
//! A new `CommonModule` requires only:
//! - its compiled descriptor row (`<mod_uuid>`) and optional module body (`<mod_uuid>.0`),
//! - the active `Configuration` root descriptor patched in-place to include `<mod_uuid>` in
//!   its `CommonModule` collection (`0fe48980-252d-11d6-a3c7-0050bae0a776`),
//! - an updated `versions` row (plus `root` and `version` copied by the bulk stage).
//!
//! Because only the `CommonModule` slot of the root descriptor changes, the own
//! exclusive apply (`mssql-config-apply`) accepts the stage directly without
//! restructuring or invoking the native platform `ibcmd`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail, ensure};

use super::files_stage::{FilesRefused, FilesSelection};
use super::override_stage::StageOverrides;
use super::stage_guard::{self, StageVerification};
use super::{
    GeneratedBlobReport, PreparedMetadataBodyStage, PreparedMetadataObjectStage, StageAdditions,
    StageSourceObjectsReport, decode_hex, default_stage_script_path,
    fetch_classified_versions_blob, fetch_config_blob, fetch_config_blobs_for_files,
    infer_common_module_text_path, is_configuration_metadata_xml, legacy_non_xml_compile_axes,
    mssql_compile_axes_from_metadata_xml, pack_module_body_source_with_source, read_stage_source,
    source_relative_path, source_stage_change_ids, stage_source_rows_bulk,
    staged_metadata_object_report, storage_table_stats, unqueried_storage_table_stats,
};
use crate::cli::MssqlStageSourceObjectsArgs;
use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::metadata_model::descriptor_patch::{
    compile_common_module_descriptor_blob, compile_new_common_module_descriptor_blob,
};
use crate::metadata_model::export::{ExportContext, NameIndex, export_descriptor};
use crate::metadata_model::root::export::{
    configuration_service_facts, root_configuration_uuid, top_level_objects,
};
use crate::metadata_model::xml::MetadataXml;
use crate::module_blob::{
    MetadataSourceContext, SimpleMetadataXmlProperties, deflate_raw, hex_sha256, inflate_raw,
    parse_simple_metadata_xml_properties, patch_versions_blob_bytes_allowing_additions,
    unpack_module_blob_text,
};
use crate::plan::{diff_indexed_xml_values, parse_indexed_xml_values};
use crate::sql::SqlExec;

const COMMON_MODULE_CLASS: &str = "0fe48980-252d-11d6-a3c7-0050bae0a776";

struct CandidateModule {
    xml_path: PathBuf,
    relative_xml: String,
    text_path: PathBuf,
    relative_text: String,
    uuid: String,
    name: String,
    raw_xml: Vec<u8>,
    properties: SimpleMetadataXmlProperties,
}

/// Attempts the fast incremental path for staging one or more new `CommonModule`
/// objects (optionally alongside `Configuration.xml` and/or co-selected existing
/// `CommonModule`s).
///
/// Returns `Ok(None)` when the selection is outside this fast path (full import,
/// other metadata kinds, or no new `CommonModule`s at all), letting the standard
/// patch pipeline proceed unchanged.
pub(super) fn try_stage_new_common_modules(
    args: &MssqlStageSourceObjectsArgs,
    selection: Option<&FilesSelection>,
    sql: &SqlExec,
    original: Option<&MetadataSourceContext>,
    snapshot: Option<&ibcmd_sql::mssql_import::ImportSnapshot>,
    metadata_xmls: &[PathBuf],
    common_module_xmls: &[PathBuf],
) -> Result<Option<StageSourceObjectsReport>> {
    if args.per_row || args.path_prefix.is_empty() || common_module_xmls.is_empty() {
        return Ok(None);
    }
    // Only Configuration.xml (at most one) may accompany CommonModules here.
    let explicit_cfg_xml = match metadata_xmls {
        [] => false,
        [only] if is_configuration_metadata_xml(&source_relative_path(&args.source_root, only)) => {
            true
        }
        _ => return Ok(None),
    };
    let selection_has_cfg = selection.is_some_and(|sel| {
        sel.files()
            .iter()
            .any(|file| is_configuration_metadata_xml(file))
    });
    let explicit_cfg_xml = explicit_cfg_xml || selection_has_cfg;

    // Parse candidate CommonModule XMLs from disk.
    let mut candidates = Vec::with_capacity(common_module_xmls.len());
    let mut seen_uuids = HashSet::new();
    let mut seen_names = HashSet::new();
    for xml_path in common_module_xmls {
        let raw_xml = read_source_bytes(original, xml_path)
            .with_context(|| format!("failed to read {}", xml_path.display()))?;
        let properties = parse_simple_metadata_xml_properties(&raw_xml)
            .with_context(|| format!("failed to parse {}", xml_path.display()))?;
        if properties.kind != "CommonModule" {
            return Ok(None);
        }
        let uuid = properties.uuid.to_ascii_lowercase();
        let name = properties.name.clone();
        ensure!(
            seen_uuids.insert(uuid.clone()),
            "duplicate CommonModule UUID in selection: {uuid}"
        );
        ensure!(
            seen_names.insert(name.to_ascii_lowercase()),
            "duplicate CommonModule name in selection: {name}"
        );
        let relative_xml = source_relative_path(&args.source_root, xml_path);
        let text_path = infer_common_module_text_path(xml_path);
        let relative_text = source_relative_path(&args.source_root, &text_path);
        candidates.push(CandidateModule {
            xml_path: xml_path.clone(),
            relative_xml,
            text_path,
            relative_text,
            uuid,
            name,
            raw_xml,
            properties,
        });
    }

    // If a file selection is active, verify every listed file belongs to either
    // Configuration.xml or one of the candidate CommonModules.
    if let Some(sel) = selection {
        for file in sel.files() {
            if is_configuration_metadata_xml(file) {
                continue;
            }
            let matched = candidates.iter().any(|candidate| {
                file.eq_ignore_ascii_case(&candidate.relative_xml)
                    || file.eq_ignore_ascii_case(&candidate.relative_text)
            });
            if !matched {
                return Ok(None);
            }
        }
    }

    // Check which candidate UUIDs already exist in Config (one small query).
    let candidate_uuids: Vec<String> = candidates.iter().map(|c| c.uuid.clone()).collect();
    let existing_rows = fetch_config_blobs_for_files(sql, &args.database, &candidate_uuids)?;
    let mut existing_blobs: HashMap<String, Vec<u8>> = HashMap::new();
    for row in existing_rows {
        existing_blobs.insert(
            row.file_name.to_ascii_lowercase(),
            decode_hex(&row.binary_hex)?,
        );
    }

    let new_candidates: Vec<&CandidateModule> = candidates
        .iter()
        .filter(|candidate| !existing_blobs.contains_key(&candidate.uuid))
        .collect();
    if new_candidates.is_empty() {
        if selection_has_cfg {
            return Err(FilesRefused::configuration_xml_unsupported().into());
        }
        return Ok(None);
    }

    // Adding a new CommonModule via file selection requires its metadata XML file.
    if let Some(sel) = selection {
        for candidate in &new_candidates {
            let has_xml = sel
                .files()
                .iter()
                .any(|file| file.eq_ignore_ascii_case(&candidate.relative_xml));
            if !has_xml {
                return Err(FilesRefused::unsupported_message(format!(
                    "Загрузка невозможна: для нового общего модуля {} нужно указать файл его описания {}",
                    candidate.name, candidate.relative_xml
                ))
                .into());
            }
        }
    }

    // Read root -> Configuration descriptor UUID -> active Configuration descriptor.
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

    let existing_cm_uuids = extract_root_common_module_uuids(&active_cfg_tree)?;
    let existing_cm_set: HashSet<&str> = existing_cm_uuids.iter().map(String::as_str).collect();
    for candidate in &new_candidates {
        ensure!(
            !existing_cm_set.contains(candidate.uuid.as_str()),
            "Configuration descriptor already lists CommonModule {}",
            candidate.uuid
        );
    }

    // Fetch existing CommonModule names from Config (fast chunked batch query).
    let existing_cm_rows = fetch_config_blobs_for_files(sql, &args.database, &existing_cm_uuids)?;
    let mut existing_cm_names: HashMap<String, String> =
        HashMap::with_capacity(existing_cm_rows.len());
    for row in existing_cm_rows {
        let uuid = row.file_name.to_ascii_lowercase();
        let bytes = decode_hex(&row.binary_hex)?;
        let plain = inflate_raw(&bytes)
            .with_context(|| format!("failed to inflate existing CommonModule {uuid}"))?;
        let name = extract_common_module_name_from_descriptor(&plain)
            .with_context(|| format!("failed to read name of existing CommonModule {uuid}"))?;
        existing_cm_names.insert(uuid, name);
    }

    // Validate Configuration.xml if present in the source tree.
    let cfg_xml_path = args.source_root.join("Configuration.xml");
    let cfg_xml_cm_names = if cfg_xml_path.is_file() {
        let cfg_xml_bytes = read_source_bytes(original, &cfg_xml_path)
            .with_context(|| format!("failed to read {}", cfg_xml_path.display()))?;
        Some(parse_and_validate_configuration_xml(
            &active_cfg_tree,
            &cfg_xml_bytes,
            &cfg_uuid,
            explicit_cfg_xml,
        )?)
    } else {
        None
    };

    let new_pairs: Vec<(String, String)> = new_candidates
        .iter()
        .map(|candidate| (candidate.uuid.clone(), candidate.name.clone()))
        .collect();
    let desired_cm_uuids = plan_common_module_roster(
        &existing_cm_uuids,
        &existing_cm_names,
        &new_pairs,
        cfg_xml_cm_names.as_deref(),
        explicit_cfg_xml,
    )?;

    let patched_cfg_plain = patch_root_common_module_uuids(&active_cfg_plain, &desired_cm_uuids)?;
    let patched_cfg_blob = deflate_raw(&patched_cfg_plain)?;
    let cfg_facts = configuration_service_facts(&active_cfg_tree)?;
    let cfg_stage = PreparedMetadataObjectStage {
        object_id: cfg_uuid.clone(),
        kind: "Configuration".to_string(),
        xml: cfg_xml_path,
        properties: SimpleMetadataXmlProperties {
            kind: "Configuration".to_string(),
            uuid: cfg_uuid.clone(),
            name: cfg_facts.name,
            synonyms: Vec::new(),
            comment: String::new(),
        },
        metadata_plain_bytes: patched_cfg_plain.len(),
        metadata_blob_sha256: hex_sha256(&patched_cfg_blob),
        metadata_blob: patched_cfg_blob,
        body_rows: Vec::new(),
    };

    // Compile each candidate CommonModule descriptor and optional .0 body.
    let mut metadata_objects = Vec::with_capacity(1 + candidates.len());
    metadata_objects.push(cfg_stage);
    let mut new_ids = HashSet::new();
    let mut built_files = Vec::new();
    let mut verified_items: Vec<(&CandidateModule, Vec<u8>, Option<Vec<u8>>)> = Vec::new();

    for candidate in &candidates {
        let is_new = !existing_blobs.contains_key(&candidate.uuid);
        let stage_descriptor = selection.is_none()
            || selection.is_some_and(|sel| {
                sel.files()
                    .iter()
                    .any(|file| file.eq_ignore_ascii_case(&candidate.relative_xml))
            });
        let (metadata_blob, metadata_blob_sha256, metadata_plain_bytes, plain_for_verify) =
            if stage_descriptor {
                let packed = if let Some(base_blob) = existing_blobs.get(&candidate.uuid) {
                    compile_common_module_descriptor_blob(base_blob, &candidate.raw_xml)?
                } else {
                    compile_new_common_module_descriptor_blob(&candidate.raw_xml)?
                };
                let plain = inflate_raw(&packed.blob)?;
                (
                    packed.blob,
                    packed.output_sha256,
                    packed.plain_bytes,
                    Some(plain),
                )
            } else {
                (Vec::new(), String::new(), 0, None)
            };

        let mut body_rows = Vec::new();
        let mut staged_body_blob = None;
        let wants_body = candidate.text_path.is_file()
            && (selection.is_none()
                || selection.is_some_and(|sel| {
                    sel.files()
                        .iter()
                        .any(|file| file.eq_ignore_ascii_case(&candidate.relative_text))
                }));
        if wants_body {
            let axes = mssql_compile_axes_from_metadata_xml(&candidate.raw_xml)?;
            let body_id = format!("{}.0", candidate.uuid);
            let packed_body = pack_module_body_source_with_source(
                &candidate.text_path,
                &body_id,
                &axes,
                original,
            )
            .with_context(|| {
                format!(
                    "failed to pack module body {}",
                    candidate.text_path.display()
                )
            })?;
            staged_body_blob = Some(packed_body.blob.clone());
            body_rows.push(PreparedMetadataBodyStage {
                body_id,
                path: candidate.text_path.clone(),
                blob_sha256: packed_body.output_sha256,
                blob: packed_body.blob,
            });
        }

        if is_new {
            new_ids.insert(candidate.uuid.clone());
            built_files.push(format!("new {}", candidate.relative_xml));
        }
        if let Some(plain) = plain_for_verify {
            verified_items.push((candidate, plain, staged_body_blob));
        } else if staged_body_blob.is_some() {
            verified_items.push((candidate, Vec::new(), staged_body_blob));
        }

        metadata_objects.push(PreparedMetadataObjectStage {
            object_id: candidate.uuid.clone(),
            kind: "CommonModule".to_string(),
            xml: candidate.xml_path.clone(),
            properties: candidate.properties.clone(),
            metadata_plain_bytes,
            metadata_blob_sha256,
            metadata_blob,
            body_rows,
        });
    }

    // Verify staged rows before writing anything to ConfigSave.
    let verification = if stage_guard::wanted(args.verify) {
        let started = Instant::now();
        let xml_version = args
            .source_version
            .map(|v| v.as_str().to_owned())
            .or_else(|| crate::metadata_model::export::tree_version(&args.source_root))
            .unwrap_or_else(|| "2.20".to_owned());
        let mut checked_files = 0usize;
        let mut identical_files = 0usize;

        // 1. Verify patched Configuration root differs ONLY by the added CommonModule UUIDs.
        verify_patched_root_delta(&active_cfg_tree, &patched_cfg_plain, &new_ids)?;
        checked_files += 1;

        // 2. Verify each compiled CommonModule descriptor and .0 body round-trips cleanly.
        for (candidate, plain, body_blob) in &verified_items {
            if !plain.is_empty() {
                let exact = verify_common_module_descriptor(
                    &candidate.raw_xml,
                    plain,
                    &xml_version,
                    &candidate.relative_xml,
                )?;
                checked_files += 1;
                if exact {
                    identical_files += 1;
                }
            }
            if let Some(blob) = body_blob {
                let source_bytes = read_source_bytes(original, &candidate.text_path)?;
                let exact =
                    verify_common_module_body(&source_bytes, blob, &candidate.relative_text)?;
                checked_files += 1;
                if exact {
                    identical_files += 1;
                }
            }
        }
        let elapsed = started.elapsed().as_secs_f64();
        Some(StageVerification {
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
    let new_count = new_ids.len();
    let overrides = Some(StageOverrides {
        built_objects: new_count,
        new_objects: new_count,
        compiled_descriptors: 1,
        built_files,
        compiled_files: vec!["Configuration.xml".to_string()],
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

fn read_source_bytes(source: Option<&MetadataSourceContext>, path: &Path) -> Result<Vec<u8>> {
    Ok(read_stage_source(source, path)?.to_vec())
}

/// Extracts the ordered list of `CommonModule` UUIDs (lower-cased) from a stored
/// `Configuration` root descriptor.
pub(crate) fn extract_root_common_module_uuids(row: &Brace) -> Result<Vec<String>> {
    let items = row
        .as_list()
        .ok_or_else(|| anyhow!("Configuration descriptor is not a list"))?;
    ensure!(
        items.first().and_then(Brace::as_atom) == Some("2"),
        "Configuration descriptor does not open with 2"
    );
    let body = items
        .get(3)
        .and_then(Brace::as_list)
        .and_then(|section| section.get(1))
        .and_then(Brace::as_list)
        .ok_or_else(|| anyhow!("Configuration descriptor has no section 0 body"))?;
    ensure!(
        body.first().and_then(Brace::as_atom) == Some("1") && body.len() > 3,
        "Configuration descriptor section 0 body has unexpected shape"
    );
    let mut found = None;
    for slot in &body[3..] {
        let Some(members) = slot.as_list() else {
            continue;
        };
        if members.first().and_then(Brace::as_atom) != Some(COMMON_MODULE_CLASS) {
            continue;
        }
        let count = members
            .get(1)
            .and_then(Brace::as_atom)
            .and_then(|value| value.parse::<usize>().ok())
            .ok_or_else(|| anyhow!("CommonModule collection in Configuration has invalid count"))?;
        ensure!(
            members.len() == count + 2 && members[2..].iter().all(|m| m.as_atom().is_some()),
            "CommonModule collection in Configuration has malformed entries"
        );
        ensure!(
            found.is_none(),
            "Configuration descriptor has duplicate CommonModule collections"
        );
        found = Some(
            members[2..]
                .iter()
                .filter_map(Brace::as_atom)
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>(),
        );
    }
    found.ok_or_else(|| anyhow!("Configuration descriptor has no CommonModule collection"))
}

/// Replaces only the `CommonModule` collection slot inside a stored `Configuration`
/// descriptor, keeping every other byte/property/footer untouched.
pub(crate) fn patch_root_common_module_uuids(
    active_plain: &[u8],
    desired_uuids: &[String],
) -> Result<Vec<u8>> {
    let mut row = parse_row(active_plain)?;
    let items = row
        .as_list_mut()
        .ok_or_else(|| anyhow!("Configuration descriptor is not a list"))?;
    ensure!(
        items.first().and_then(Brace::as_atom) == Some("2"),
        "Configuration descriptor does not open with 2"
    );
    let body = items
        .get_mut(3)
        .and_then(Brace::as_list_mut)
        .and_then(|section| section.get_mut(1))
        .and_then(Brace::as_list_mut)
        .ok_or_else(|| anyhow!("Configuration descriptor has no section 0 body"))?;
    ensure!(
        body.first().and_then(Brace::as_atom) == Some("1") && body.len() > 3,
        "Configuration descriptor section 0 body has unexpected shape"
    );
    let mut slot_index = None;
    for (idx, slot) in body[3..].iter().enumerate() {
        let Some(members) = slot.as_list() else {
            continue;
        };
        if members.first().and_then(Brace::as_atom) == Some(COMMON_MODULE_CLASS) {
            ensure!(
                slot_index.is_none(),
                "Configuration descriptor has duplicate CommonModule collections"
            );
            slot_index = Some(3 + idx);
        }
    }
    let slot_index = slot_index
        .ok_or_else(|| anyhow!("Configuration descriptor has no CommonModule collection"))?;
    let mut replacement = Vec::with_capacity(2 + desired_uuids.len());
    replacement.push(Brace::Atom(COMMON_MODULE_CLASS.to_owned()));
    replacement.push(Brace::Atom(desired_uuids.len().to_string()));
    for uuid in desired_uuids {
        replacement.push(Brace::uuid(uuid));
    }
    body[slot_index] = Brace::List(replacement);
    Ok(serialize_row(&row))
}

/// Verifies that stripping `added_uuids` from the patched `Configuration` root's
/// `CommonModule` collection yields `active_tree` identically.
fn verify_patched_root_delta(
    active_tree: &Brace,
    patched_plain: &[u8],
    added_uuids: &HashSet<String>,
) -> Result<()> {
    let mut stripped = parse_row(patched_plain)?;
    let items = stripped
        .as_list_mut()
        .ok_or_else(|| anyhow!("patched Configuration descriptor is not a list"))?;
    let body = items
        .get_mut(3)
        .and_then(Brace::as_list_mut)
        .and_then(|section| section.get_mut(1))
        .and_then(Brace::as_list_mut)
        .ok_or_else(|| anyhow!("patched Configuration descriptor has no section 0 body"))?;
    let slot = body[3..]
        .iter_mut()
        .find(|slot| {
            slot.as_list()
                .and_then(|members| members.first())
                .and_then(Brace::as_atom)
                == Some(COMMON_MODULE_CLASS)
        })
        .and_then(Brace::as_list_mut)
        .ok_or_else(|| anyhow!("patched Configuration descriptor lost CommonModule collection"))?;
    let mut index = 0usize;
    slot.retain(|member| {
        let keep = index < 2
            || member
                .as_atom()
                .is_none_or(|uuid| !added_uuids.contains(&uuid.to_ascii_lowercase()));
        index += 1;
        keep
    });
    slot[1] = Brace::Atom((slot.len() - 2).to_string());
    ensure!(
        &stripped == active_tree,
        "patched Configuration descriptor changed more than the CommonModule collection"
    );
    Ok(())
}

/// Computes the exact updated `CommonModule` UUID roster, preserving the relative
/// order of all existing `CommonModule`s and inserting each new `CommonModule`
/// at the position declared in `Configuration.xml` (or appended when sparse).
pub(crate) fn plan_common_module_roster(
    existing_uuids: &[String],
    existing_names: &HashMap<String, String>,
    new_modules: &[(String, String)],
    cfg_xml_cm_names: Option<&[String]>,
    strict_cfg_xml: bool,
) -> Result<Vec<String>> {
    let mut existing_by_name_lower: HashMap<String, String> =
        HashMap::with_capacity(existing_uuids.len());
    for uuid in existing_uuids {
        let uuid_lower = uuid.to_ascii_lowercase();
        let name = existing_names
            .get(&uuid_lower)
            .ok_or_else(|| anyhow!("missing name for existing CommonModule {uuid_lower}"))?;
        existing_by_name_lower.insert(name.to_ascii_lowercase(), uuid_lower);
    }

    let mut new_by_name_lower: HashMap<String, String> = HashMap::with_capacity(new_modules.len());
    for (uuid, name) in new_modules {
        let uuid_lower = uuid.to_ascii_lowercase();
        let name_lower = name.to_ascii_lowercase();
        ensure!(
            !existing_by_name_lower.contains_key(&name_lower),
            "CommonModule {name} already exists in the active configuration under a different UUID"
        );
        ensure!(
            new_by_name_lower.insert(name_lower, uuid_lower).is_none(),
            "duplicate new CommonModule name {name}"
        );
    }

    let Some(xml_names) = cfg_xml_cm_names else {
        // Sparse directory without Configuration.xml: append sorted by name.
        let mut sorted = new_modules.to_vec();
        sorted.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()));
        let mut out: Vec<String> = existing_uuids
            .iter()
            .map(|u| u.to_ascii_lowercase())
            .collect();
        out.extend(sorted.into_iter().map(|(u, _)| u.to_ascii_lowercase()));
        return Ok(out);
    };

    // Check duplicates and presence of every new CommonModule in Configuration.xml.
    let mut seen_in_xml = HashSet::with_capacity(xml_names.len());
    for name in xml_names {
        let lower = name.to_ascii_lowercase();
        ensure!(
            seen_in_xml.insert(lower),
            "Configuration.xml lists CommonModule {name} more than once"
        );
    }
    for (_, name) in new_modules {
        ensure!(
            seen_in_xml.contains(&name.to_ascii_lowercase()),
            "Configuration.xml does not list new CommonModule {name} in <ChildObjects>"
        );
    }

    if strict_cfg_xml {
        // When Configuration.xml is explicitly staged, verify no CommonModule was
        // removed and no unlisted CommonModule was added.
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
                "Configuration.xml changes CommonModule entries outside the selected additions (extra added: {added_extra:?}, removed: {removed_extra:?})"
            );
        }
    }

    // Preserve the exact stored order of existing_uuids while placing each new
    // CommonModule right after its nearest preceding existing CommonModule in
    // Configuration.xml (or before the first existing CommonModule).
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

    let mut out = Vec::with_capacity(existing_uuids.len() + new_modules.len());
    out.extend(before_first);
    for uuid in existing_uuids {
        let lower = uuid.to_ascii_lowercase();
        out.push(lower.clone());
        if let Some(inserted) = after_existing.remove(&lower) {
            out.extend(inserted);
        }
    }
    ensure!(
        out.len() == existing_uuids.len() + new_modules.len(),
        "failed to place every new CommonModule in the Configuration roster"
    );
    Ok(out)
}

/// Parses `Configuration.xml` and returns its `<ChildObjects><CommonModule>` list.
/// When `strict` is true (i.e. `Configuration.xml` was explicitly listed by the
/// caller), also verifies that `Configuration.xml` matches the stored root UUID,
/// root name, and every non-`CommonModule` child collection count.
pub(crate) fn parse_and_validate_configuration_xml(
    active_cfg_tree: &Brace,
    cfg_xml_bytes: &[u8],
    expected_cfg_uuid: &str,
    strict: bool,
) -> Result<Vec<String>> {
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
        if let Some(xml_name) = root
            .child("Properties")
            .and_then(|props| props.child_text("Name"))
            .map(str::trim)
        {
            ensure!(
                xml_name == stored_facts.name,
                "Configuration.xml changes Properties/Name ({} -> {xml_name}); partial Configuration.xml import only supports adding CommonModule entries",
                stored_facts.name
            );
        }
    }

    let mut cm_names = Vec::new();
    let mut xml_other_counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(children) = root.child("ChildObjects") {
        for child in &children.children {
            let text = child.text.trim();
            if child.name == "CommonModule" {
                ensure!(
                    !text.is_empty(),
                    "Configuration.xml has an empty <CommonModule> entry"
                );
                cm_names.push(text.to_owned());
            } else {
                *xml_other_counts.entry(child.name.clone()).or_default() += 1;
            }
        }
    }

    if strict {
        let mut stored_other_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (kind, _) in top_level_objects(active_cfg_tree)? {
            if kind != "CommonModule" {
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
                "Configuration.xml changes non-CommonModule ChildObjects ({}); partial import only supports adding CommonModule entries",
                diffs.join(", ")
            );
        }
    }

    Ok(cm_names)
}

/// Reads the object name from a stored `CommonModule` descriptor's `{3,{1,0,<uuid>},"Name",...}` header.
pub(crate) fn extract_common_module_name_from_descriptor(plain: &[u8]) -> Result<String> {
    let tree = parse_row(plain)?;
    find_header_name(&tree)
        .ok_or_else(|| anyhow!("CommonModule descriptor has no standard object header"))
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

fn verify_common_module_descriptor(
    source_xml: &[u8],
    compiled_plain: &[u8],
    xml_version: &str,
    relative_path: &str,
) -> Result<bool> {
    let compat = if xml_version == "2.20" {
        ibcmd_metadata_model::metadata_model::objects::parts::Compat(8, 3, 27)
    } else {
        ibcmd_metadata_model::metadata_model::objects::parts::Compat(8, 5, 1)
    };
    let context = ExportContext {
        names: NameIndex::default(),
        version: xml_version.to_owned(),
        compat,
    };
    let exported = export_descriptor("CommonModule", compiled_plain, &context)
        .with_context(|| format!("failed to export compiled CommonModule {relative_path}"))?;
    if exported.as_bytes() == source_xml {
        return Ok(true);
    }
    let left = parse_indexed_xml_values(exported.as_bytes())
        .with_context(|| format!("failed to parse exported XML for {relative_path}"))?;
    let right = parse_indexed_xml_values(source_xml)
        .with_context(|| format!("failed to parse source XML for {relative_path}"))?;
    let diffs = diff_indexed_xml_values(
        &left,
        &right,
        &["MetaDataObject[1]/CommonModule[1]".to_owned()],
    );
    ensure!(
        diffs.is_empty(),
        "compiled CommonModule {relative_path} differs from source XML ({} differences, first: {:?})",
        diffs.len(),
        diffs.first()
    );
    Ok(false)
}

fn normalize_text_for_verify(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    String::from_utf8_lossy(body).replace("\r\n", "\n")
}

fn verify_common_module_body(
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

#[cfg(test)]
mod tests {
    use super::*;

    const CFG_UUID: &str = "66193438-abc5-410b-a1f1-a204102d1a62";
    const MOD_A: &str = "11111111-2222-4333-8444-555555555551";
    const MOD_B: &str = "11111111-2222-4333-8444-555555555552";
    const MOD_NEW: &str = "11111111-2222-4333-8444-555555555553";

    fn sample_root_plain(modules: &[&str]) -> Vec<u8> {
        let list = if modules.is_empty() {
            format!("{{{COMMON_MODULE_CLASS},0}}")
        } else {
            format!(
                "{{{COMMON_MODULE_CLASS},{},{}}}",
                modules.len(),
                modules.join(",")
            )
        };
        format!(
            "\u{feff}{{2,{{{CFG_UUID}}},1,{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"cfg\"}},1,{list}}}}},0}}"
        )
        .into_bytes()
    }

    #[test]
    fn patches_root_common_module_slot_and_verifies_minimal_delta() {
        let active_plain = sample_root_plain(&[MOD_A, MOD_B]);
        let active_tree = parse_row(&active_plain).unwrap();
        assert_eq!(
            extract_root_common_module_uuids(&active_tree).unwrap(),
            vec![MOD_A, MOD_B]
        );
        let desired = vec![MOD_A.to_owned(), MOD_NEW.to_owned(), MOD_B.to_owned()];
        let patched = patch_root_common_module_uuids(&active_plain, &desired).unwrap();
        let patched_tree = parse_row(&patched).unwrap();
        assert_eq!(
            extract_root_common_module_uuids(&patched_tree).unwrap(),
            desired
        );
        let added = HashSet::from([MOD_NEW.to_owned()]);
        verify_patched_root_delta(&active_tree, &patched, &added).unwrap();
    }

    #[test]
    fn plans_roster_in_configuration_xml_order_and_rejects_collisions() {
        let existing_uuids = vec![MOD_A.to_owned(), MOD_B.to_owned()];
        let existing_names = HashMap::from([
            (MOD_A.to_owned(), "AlphaMod".to_owned()),
            (MOD_B.to_owned(), "GammaMod".to_owned()),
        ]);
        let new_modules = vec![(MOD_NEW.to_owned(), "BetaMod".to_owned())];
        let xml_order = vec![
            "AlphaMod".to_owned(),
            "BetaMod".to_owned(),
            "GammaMod".to_owned(),
        ];
        let planned = plan_common_module_roster(
            &existing_uuids,
            &existing_names,
            &new_modules,
            Some(&xml_order),
            true,
        )
        .unwrap();
        assert_eq!(planned, vec![MOD_A, MOD_NEW, MOD_B]);

        // Sparse directory without Configuration.xml appends cleanly.
        let sparse =
            plan_common_module_roster(&existing_uuids, &existing_names, &new_modules, None, false)
                .unwrap();
        assert_eq!(sparse, vec![MOD_A, MOD_B, MOD_NEW]);

        // Strict mode rejects unlisted removal of an existing CommonModule.
        let missing_existing = vec!["AlphaMod".to_owned(), "BetaMod".to_owned()];
        let err = plan_common_module_roster(
            &existing_uuids,
            &existing_names,
            &new_modules,
            Some(&missing_existing),
            true,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("removed"), "{err:#}");

        // Name collision with existing CommonModule is refused.
        let dup = vec![(MOD_NEW.to_owned(), "alphamod".to_owned())];
        let err = plan_common_module_roster(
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
    fn compiles_and_round_trip_verifies_new_common_module_descriptor() {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<CommonModule uuid="{MOD_NEW}">
		<Properties>
			<Name>StubIntegrationHelper</Name>
			<Synonym>
				<v8:item>
					<v8:lang>en</v8:lang>
					<v8:content>Stub integration helper</v8:content>
				</v8:item>
			</Synonym>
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
        let packed = compile_new_common_module_descriptor_blob(xml.as_bytes()).unwrap();
        let plain = inflate_raw(&packed.blob).unwrap();
        assert_eq!(
            extract_common_module_name_from_descriptor(&plain).unwrap(),
            "StubIntegrationHelper"
        );
        verify_common_module_descriptor(
            xml.as_bytes(),
            &plain,
            "2.20",
            "CommonModules/StubIntegrationHelper.xml",
        )
        .unwrap();
    }
}
