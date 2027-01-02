//! The staging compiler (`stage_source_objects`) run against a container's
//! own entries instead of a database: an exported source tree, or the objects
//! of it under some path prefixes, compiled into the rows the container
//! stores. `cf load` uses it for the edits a module overlay cannot carry
//! (`crate::load`).
//!
//! The rows of a `.cf` are the rows of the `Config` table: an entry's payload
//! is the raw-deflated `BinaryData`. The compiler patches each object's base
//! row, so the base container must hold every object it compiles; an object
//! it has not got is compiled against no base row and fails, naming it.

use super::*;
use crate::extension::build::is_adopted;
use crate::metadata_model::brace::{self, Brace};

mod session;
pub use session::skipped_bodies;
pub(super) use session::{active, note_skipped, row};

const DETACHED: &str = "an offline compile reads no database";

pub(super) fn container(sql: &SqlExec) -> bool {
    sql.detached_reason() == Some(DETACHED)
}

/// Exercise the patch writers with stored rows and no process-wide SQL state.
#[cfg(test)]
pub(super) fn with_test_rows<T>(
    root: &Path,
    rows: std::collections::HashMap<String, Vec<u8>>,
    work: impl FnOnce(&SqlExec) -> T,
) -> T {
    session::Session::new(root, rows).run(|| work(&SqlExec::detached(DETACHED)))
}

/// The name the container rows are filed under; no database is reached.
const OFFLINE_DATABASE: &str = "offline-container";

/// The metadata kind of a subsystem, as its XML names it.
const SUBSYSTEM_KIND: &str = "Subsystem";

/// The rows an offline compile gives.
#[derive(Debug, Default)]
pub struct CompiledContainerRows {
    /// Entry name -> packed payload, as the container stores it.
    pub rows: Vec<(String, Vec<u8>)>,
    /// The container's `versions` entry with the compiled rows' generations
    /// moved on (`None` for a container that keeps none, an extension).
    pub versions: Option<Vec<u8>>,
}

/// Compiles the objects of `source_root` under `prefixes` (every object when
/// empty) against `base`, a container's entries (name -> packed payload).
/// `fresh` (tree-relative metadata XML paths) are compiled base-free even when
/// the base has them: a parent whose child objects came or went (the patch of
/// a base row keeps the base's child lists). Each call owns its base rows.
pub fn compile_source_rows_offline(
    source_root: &Path,
    base: std::collections::HashMap<String, Vec<u8>>,
    prefixes: &[String],
    fresh: &[String],
) -> Result<CompiledContainerRows> {
    compile_source_rows_offline_with_base(source_root, base, prefixes, fresh, None, None)
}

pub(crate) fn compile_source_rows_offline_with_base(
    source_root: &Path,
    base: std::collections::HashMap<String, Vec<u8>>,
    prefixes: &[String],
    fresh: &[String],
    context: Option<crate::load::CompileContext<'_>>,
    forms: Option<&FormImports>,
) -> Result<CompiledContainerRows> {
    let has_versions = base.contains_key("versions");
    // An extension's SQL CAS can lack configinfo too. Only a configuration
    // has a root record and a complete local set of Task targets.
    let configuration = base.contains_key("root");
    let extension = base.contains_key("configinfo") && !configuration;
    // The object rows' texts, to see whether a changed object's children
    // are still the base's.
    let base_rows_for_structure = base
        .iter()
        .filter(|(key, _)| !key.contains('.'))
        .filter_map(|(key, packed)| {
            let plain = crate::module_blob::inflate_raw(packed).ok()?;
            Some((key.clone(), String::from_utf8(plain).ok()?))
        })
        .collect::<std::collections::HashMap<_, _>>();
    let session = session::Session::new(source_root, base);
    let manifest = scan_sources_with_prefixes(source_root, prefixes)?;
    let metadata_xmls = filter_source_paths_by_prefix(
        source_metadata_xmls(&manifest, source_root),
        source_root,
        prefixes,
    );
    // A skipped body writer normally leaves the container's entry intact.
    // Refuse stale bodies before that fallback or a base-free rebuild.
    session.run(|| {
        check_active_document_targets(
            &SqlExec::detached(DETACHED),
            OFFLINE_DATABASE,
            &metadata_xmls,
            None,
        )
    })?;
    let common_module_xmls = filter_source_paths_by_prefix(
        source_common_module_xmls(&manifest, source_root),
        source_root,
        prefixes,
    );
    // An object the base has not got is compiled base-free (after the
    // others: the base-free context stops every base-row read).
    let relative = |xml: &Path| {
        xml.strip_prefix(source_root)
            .unwrap_or(xml)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let fresh = fresh
        .iter()
        .map(|path| path.replace('\\', "/"))
        .collect::<std::collections::HashSet<_>>();
    let mut adopted_child_syncs =
        std::collections::HashMap::<String, std::collections::BTreeSet<String>>::new();
    let mut donor_paths = Vec::new();
    let mut retained_layouts = std::collections::HashMap::new();
    let mut changed = std::collections::HashSet::<&str>::new();
    let mut target = None;
    let (main, mut register_descriptors, external_owner) = match context {
        Some(crate::load::CompileContext::Main {
            changed: paths,
            platform,
        }) => {
            changed.extend(paths.iter().map(String::as_str));
            target = platform.and_then(|p| {
                ibcmd_format_schema::ProfileId::from_xml_version(p.xml_version().as_str())
            });
            (None, Default::default(), None)
        }
        Some(crate::load::CompileContext::Extension(ctx)) => (Some(ctx.main), ctx.restored, None),
        Some(crate::load::CompileContext::External(owner)) => {
            (None, Default::default(), Some(owner))
        }
        None => (None, Default::default(), None),
    };
    let mut register_ids = std::collections::BTreeSet::new();
    let mut in_base = |xml: &PathBuf| -> Result<bool> {
        let path = relative(xml);
        let fresh = fresh.contains(&path);
        let bytes =
            fs::read(xml).with_context(|| format!("failed to read XML {}", xml.display()))?;
        let properties = parse_simple_metadata_xml_properties(&bytes)?;
        // An owner rebuilt for a membership edit is still the same owner.
        // Header-only edits and permutations take the in-place patch below.
        if configuration
            && external_owner.is_none()
            && matches!(
                properties.kind.as_str(),
                ibcmd_schema::metadata_kind::ENUM_KIND | ibcmd_schema::metadata_kind::REPORT_KIND
            )
            && let Some(stored) = base_rows_for_structure.get(&properties.uuid)
            && (fresh || changed.contains(path.as_str()) && !same_children(&bytes, stored))
        {
            let row = brace::parse_row_strict(stored.as_bytes())?;
            if let Some(layout) =
                ibcmd_metadata_model::metadata_model::RecordLayout::stored(&properties.kind, &row)?
            {
                retained_layouts.insert(xml.clone(), (layout, target));
            }
            return Ok(false);
        }
        if fresh && !extension && main.is_none() {
            return Ok(false);
        }
        let metadata = crate::metadata_model::xml::MetadataXml::parse(&bytes)?;
        let object = metadata.object()?;
        let adopted = is_adopted(object);
        // Existing rows, including child-sync donors, own their generated IDs.
        // Only a newly adopted register needs the bootstrap initializer.
        // SQL CAS rows omit configinfo. Both SQL and CFE supply the
        // main configuration index used to resolve the adoption.
        if let Some(main) = main
            && adopted
            && properties.kind == "InformationRegister"
            && !base_rows_for_structure.contains_key(&properties.uuid)
        {
            // A form being edited can reference this register before its own
            // row is compiled. Both stages must see exactly the same type IDs.
            let dialect = source_xml_version_from_bytes(&bytes)?
                .context("added information register has no source version")?;
            let version = crate::platform::of_xml_dialect(&dialect).xml_version();
            if let Some(completed) = crate::extension::adopted_type_witness::restore_descriptor(
                &bytes,
                None,
                Some(main),
                xml.strip_prefix(source_root)?,
                version,
                &mut register_ids,
            )
            .with_context(|| format!("preparing adopted register {}", xml.display()))?
            {
                register_descriptors.insert(xml.clone(), std::sync::Arc::new(completed));
            }
        }
        if fresh {
            let existing_snapshot = extension
                && adopted
                && matches!(
                    properties.kind.as_str(),
                    "Catalog" | "Document" | "ExchangePlan"
                )
                && base_rows_for_structure.contains_key(&properties.uuid);
            anyhow::ensure!(
                !existing_snapshot,
                "{}: cannot change separately stored children while preserving the native adopted snapshot",
                relative(xml)
            );
            return Ok(false);
        }
        // Adopted common modules carry only their controlled fields. The
        // ordinary metadata overlay expects a complete descriptor, including
        // unchecked flags that native extension XML omits.
        if adopted && properties.kind == "CommonModule" {
            return Ok(false);
        }
        // A subsystem is compiled whole from its XML: the patch of its base
        // row keeps the base's content list and does not reach a nested
        // subsystem (#417: an edited content, top-level or nested, did not
        // export back), and the base-free compiler writes the БСП's 9 155
        // files back byte for byte.
        // An adopted subsystem's XML cannot express whether its always
        // printed Content is controlled. Keep its original adoption header
        // by patching the base row instead of inferring that state from XML.
        if properties.kind == SUBSYSTEM_KIND && !adopted {
            return Ok(false);
        }
        let Some(row) = base_rows_for_structure.get(&properties.uuid) else {
            return Ok(false);
        };
        // The root's child lists are the caller's (`cf load` rewrites its
        // families); its row is always patched.
        if properties.kind == "Configuration" || same_children(&bytes, row) {
            return Ok(true);
        }
        // A patch of the base row keeps its children (attributes, tabular
        // sections, ...): an object whose children came or went is compiled
        // base-free -- which an adopted object's XML, holding only what the
        // extension controls, cannot be. Instead, compile the XML as a donor
        // and sync inline child collections into the patched base row while
        // preserving the owner's and retained children's native adoption data.
        if adopted && properties.kind != "Form" {
            let expected_ids = metadata_ids(&String::from_utf8_lossy(&bytes), "uuid=\"");
            adopted_child_syncs.insert(properties.uuid, expected_ids);
            donor_paths.push(xml.clone());
            return Ok(true);
        }
        Ok(false)
    };
    let mut new_xmls = Vec::new();
    let mut metadata_xmls_in_base = Vec::new();
    for xml in metadata_xmls {
        if in_base(&xml)? {
            metadata_xmls_in_base.push(xml);
        } else {
            new_xmls.push(xml);
        }
    }
    let mut common_module_xmls_in_base = Vec::new();
    for xml in common_module_xmls {
        if in_base(&xml)? {
            common_module_xmls_in_base.push(xml);
        } else {
            new_xmls.push(xml);
        }
    }
    let (metadata_xmls, common_module_xmls) = (metadata_xmls_in_base, common_module_xmls_in_base);
    let mut source = MetadataSourceContext::new(source_root.to_path_buf());
    source.cached_tree_layout_8_5_1(|| !session.layout_8_3);
    if let Some(main) = main {
        crate::extension::base_context::install_source(&mut source, main)?;
    }
    if let Some(owner) = external_owner {
        source.set_external_help_owner(owner);
    }
    source.add_preloaded_inputs(&register_descriptors);
    let sql = &SqlExec::detached(DETACHED);
    let metadata_objects = parallel::install(|| {
        metadata_xmls
            .par_iter()
            .map(|xml| {
                session.run(|| {
                    prepare_metadata_object_stage_for_files(
                        sql,
                        OFFLINE_DATABASE,
                        xml.clone(),
                        Some(&source),
                        None,
                        forms,
                    )
                })
            })
            .collect::<Result<Vec<_>>>()
    })??;
    let common_modules = parallel::install(|| {
        common_module_xmls
            .par_iter()
            .map(|xml| {
                session.run(|| {
                    prepare_common_module_object_stage(sql, OFFLINE_DATABASE, xml.clone(), None)
                })
            })
            .collect::<Result<Vec<_>>>()
    })??;
    ensure_unique_source_stage_ids(&metadata_objects, &common_modules)?;

    let child_xmls = metadata_xmls
        .iter()
        .map(|path| {
            let xml = crate::metadata_model::xml::MetadataXml::parse(&fs::read(path)?)?;
            let id = xml
                .object()?
                .attr("uuid")
                .unwrap_or_default()
                .to_ascii_lowercase();
            Ok((id, xml))
        })
        .collect::<Result<std::collections::HashMap<_, _>>>()?;
    let mut rows = Vec::new();
    for object in &metadata_objects {
        let xml = child_xmls.get(&object.object_id);
        let mut descriptor = patch_child_headers(xml, &object.metadata_blob, !extension)?;
        if configuration && let Some(doc) = xml {
            ibcmd_metadata_blob::patch_business_process_task(doc, &mut descriptor, &source)?;
        }
        rows.push((object.object_id.clone(), descriptor));
        for body in &object.body_rows {
            rows.push((body.body_id.clone(), body.blob.clone()));
        }
    }
    for module in &common_modules {
        rows.push((module.module_id.clone(), module.metadata_blob.clone()));
        if module.has_module_body {
            rows.push((module.module_body_id.clone(), module.module_blob.clone()));
        }
    }
    new_xmls.extend(donor_paths);
    if !new_xmls.is_empty() {
        new_xmls.sort();
        new_xmls.dedup();
        for object in session.run(|| {
            ibcmd_form_writer::with_container_settings(
                Vec::new,
                ibcmd_form_writer::xml_2_21_in_layout_8_3(),
                || {
                    super::empty_stage::prepare_empty_objects_with_base(
                        source_root,
                        &new_xmls,
                        main,
                        &register_descriptors,
                        retained_layouts,
                    )
                },
            )
        })? {
            if let Some(failure) = object.failures.first() {
                bail!(
                    "the new object {} cannot be compiled ({} {}): {}",
                    object.relative,
                    failure.family,
                    failure.file_name.as_deref().unwrap_or(""),
                    failure.error
                );
            }
            if let Some(donor) = object
                .rows
                .iter()
                .find(|row| adopted_child_syncs.contains_key(&row.file_name))
            {
                let id = &donor.file_name;
                let expected_ids = adopted_child_syncs
                    .remove(id)
                    .context("missing adopted child sync plan")?;
                let (_, payload) = rows
                    .iter_mut()
                    .find(|(name, _)| name == id)
                    .context("missing staged adopted descriptor")?;
                *payload = sync_adopted_children(id, payload, &donor.blob, &expected_ids)?;
            } else {
                rows.extend(object.rows.into_iter().map(|row| (row.file_name, row.blob)));
            }
        }
    }
    anyhow::ensure!(
        adopted_child_syncs.is_empty(),
        "an adopted child sync has no compiled donor descriptor"
    );
    let versions = if has_versions {
        // Both patched and base-free rows changed, including subsystem
        // descriptors compiled from new_xmls above.
        let changes = rows.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
        let blob = session.run(|| {
            fetch_classified_versions_blob(
                sql,
                OFFLINE_DATABASE,
                &legacy_non_xml_compile_axes(),
                changes.len(),
            )
        })?;
        Some(patch_versions_blob_bytes_allowing_additions(&blob, &changes, true)?.blob)
    } else {
        None
    };
    session.finish();
    Ok(CompiledContainerRows { rows, versions })
}

/// The object XML's own and child uuids are the native md header identities.
fn same_children(xml: &[u8], row: &str) -> bool {
    metadata_ids(&String::from_utf8_lossy(xml), "uuid=\"") == metadata_ids(row, "{1,0,")
}

fn metadata_ids(text: &str, marker: &str) -> std::collections::BTreeSet<String> {
    text.match_indices(marker)
        .filter_map(|(at, marker)| text.get(at + marker.len()..at + marker.len() + 36))
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Returns `(count_index, first_collection_index)` for a descriptor or nested
/// container brace node whose trailing elements are `{class_uuid, count, ...}`
/// child collections.
fn collections_layout(node: &Brace) -> Option<(usize, usize)> {
    let items = node.as_list()?;
    let candidates: &[(usize, usize)] = if items.first().and_then(Brace::as_atom) == Some("1") {
        &[(2, 3)]
    } else {
        &[(1, 2)]
    };
    for &(count_idx, start_idx) in candidates {
        let Some(count) = items
            .get(count_idx)
            .and_then(Brace::as_atom)
            .and_then(|value| value.parse::<usize>().ok())
        else {
            continue;
        };
        if items.len() != start_idx + count {
            continue;
        }
        let all_valid = items[start_idx..].iter().all(|collection| {
            let Some(list) = collection.as_list() else {
                return false;
            };
            let Some(class_id) = list.first().and_then(Brace::as_atom) else {
                return false;
            };
            let Some(entries) = list
                .get(1)
                .and_then(Brace::as_atom)
                .and_then(|value| value.parse::<usize>().ok())
            else {
                return false;
            };
            uuid::Uuid::parse_str(class_id).is_ok() && list.len() == 2 + entries
        });
        if all_valid {
            return Some((count_idx, start_idx));
        }
    }
    None
}

fn is_v4_header(fields: &[Brace]) -> bool {
    use ibcmd_format_schema::md_object::MdHeaderRevision;

    let [
        tag,
        identity,
        Brace::Str(_),
        Brace::List(_),
        Brace::Str(_),
        ..,
    ] = fields
    else {
        return false;
    };
    if tag.as_atom() != Some(MdHeaderRevision::V4.tag())
        || !MdHeaderRevision::V4
            .spec()
            .is_some_and(|spec| fields.len() >= spec.fixed_arity())
    {
        return false;
    }
    matches!(identity.as_list(), Some([version, reserved, id])
        if version.as_atom() == Some("1")
            && reserved.as_atom() == Some("0")
            && id.as_atom().is_some_and(|id| uuid::Uuid::parse_str(id).is_ok()))
}

/// A current metadata header may have an adoption tail of variable length.
fn metadata_header_id(node: &Brace) -> Option<&str> {
    let fields = node.as_list()?;
    if (fields.first().and_then(Brace::as_atom) == Some("3") || is_v4_header(fields))
        && fields.get(2).and_then(Brace::as_str).is_some()
        && let Some([revision, reserved, id]) = fields.get(1).and_then(Brace::as_list)
        && revision.as_atom() == Some("1")
        && reserved.as_atom() == Some("0")
        && let Some(id) = id.as_atom()
        && uuid::Uuid::parse_str(id).is_ok()
    {
        return Some(id);
    }
    fields.iter().find_map(metadata_header_id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CollectionKind {
    Empty,
    InlineRecords,
    BareRefs,
}

fn classify_collection_entries(entries: &[Brace]) -> Result<CollectionKind> {
    if entries.is_empty() {
        return Ok(CollectionKind::Empty);
    }
    if entries
        .iter()
        .all(|item| item.as_list().is_some() && metadata_header_id(item).is_some())
    {
        return Ok(CollectionKind::InlineRecords);
    }
    if entries.iter().all(|item| {
        item.as_atom()
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
    }) {
        return Ok(CollectionKind::BareRefs);
    }
    bail!("unclassified child collection entry shape in adopted descriptor")
}

fn sync_inline_collection_entries(
    base_collection: &mut Vec<Brace>,
    donor_entries: &[Brace],
) -> Result<()> {
    let mut base_by_id = std::collections::HashMap::<String, Brace>::new();
    for item in base_collection.drain(2..) {
        let id = metadata_header_id(&item)
            .context("adopted base child record has no metadata identity")?
            .to_ascii_lowercase();
        anyhow::ensure!(
            base_by_id.insert(id, item).is_none(),
            "duplicate child metadata identity in adopted base descriptor"
        );
    }
    let mut rebuilt = Vec::with_capacity(donor_entries.len());
    for donor_item in donor_entries {
        let id = metadata_header_id(donor_item)
            .context("adopted donor child record has no metadata identity")?
            .to_ascii_lowercase();
        if let Some(mut retained) = base_by_id.remove(&id) {
            // If a retained composite child (e.g. TabularSection) also gained
            // or lost nested inline children, sync them recursively while
            // preserving the retained child's own adoption header.
            if collections_layout(&retained).is_some() && collections_layout(donor_item).is_some() {
                sync_node_inline_collections(&mut retained, donor_item)?;
            }
            rebuilt.push(retained);
        } else {
            rebuilt.push(donor_item.clone());
        }
    }
    base_collection[1] = Brace::atom(rebuilt.len());
    base_collection.extend(rebuilt);
    Ok(())
}

fn sync_node_inline_collections(base_node: &mut Brace, donor_node: &Brace) -> Result<()> {
    let Some((base_count_idx, base_start)) = collections_layout(base_node) else {
        bail!("adopted base descriptor has no valid child collection layout");
    };
    let Some((_, donor_start)) = collections_layout(donor_node) else {
        bail!("adopted donor descriptor has no valid child collection layout");
    };
    let donor_items = donor_node
        .as_list()
        .context("adopted donor node is not a list")?;
    let mut donor_by_class = std::collections::HashMap::<String, &[Brace]>::new();
    for collection in &donor_items[donor_start..] {
        let list = collection
            .as_list()
            .context("donor child collection is not a list")?;
        let class_id = list[0]
            .as_atom()
            .context("donor child collection has no class id")?
            .to_ascii_lowercase();
        anyhow::ensure!(
            donor_by_class.insert(class_id, list).is_none(),
            "duplicate donor child collection"
        );
    }

    let base_items = base_node
        .as_list_mut()
        .context("adopted base node is not a list")?;
    let mut seen_classes = std::collections::HashSet::<String>::new();
    for collection in &mut base_items[base_start..] {
        let list = collection
            .as_list_mut()
            .context("base child collection is not a list")?;
        let class_id = list[0]
            .as_atom()
            .context("base child collection has no class id")?
            .to_ascii_lowercase();
        anyhow::ensure!(
            seen_classes.insert(class_id.clone()),
            "duplicate base child collection"
        );
        let base_kind = classify_collection_entries(&list[2..])?;
        let donor_entries = donor_by_class
            .get(&class_id)
            .map(|donor_list| &donor_list[2..])
            .unwrap_or(&[]);
        let donor_kind = classify_collection_entries(donor_entries)?;
        match (base_kind, donor_kind) {
            (CollectionKind::Empty, CollectionKind::Empty)
            | (CollectionKind::BareRefs, _)
            | (_, CollectionKind::BareRefs) => {}
            (CollectionKind::InlineRecords, CollectionKind::InlineRecords)
            | (CollectionKind::InlineRecords, CollectionKind::Empty)
            | (CollectionKind::Empty, CollectionKind::InlineRecords) => {
                sync_inline_collection_entries(list, donor_entries)?;
            }
        }
    }

    // Append any newly populated inline child collection present in donor but
    // omitted from base (e.g. an adopted object that previously held 0 collections).
    let mut appended = 0usize;
    for collection in &donor_items[donor_start..] {
        let list = collection
            .as_list()
            .context("donor child collection is not a list")?;
        let class_id = list[0]
            .as_atom()
            .context("donor child collection has no class id")?
            .to_ascii_lowercase();
        if seen_classes.contains(&class_id) {
            continue;
        }
        if classify_collection_entries(&list[2..])? == CollectionKind::InlineRecords {
            base_items.push(collection.clone());
            appended += 1;
        }
    }
    if appended > 0 {
        let new_count = base_items.len() - base_start;
        base_items[base_count_idx] = Brace::atom(new_count);
    }
    Ok(())
}

fn sync_adopted_children(
    owner_id: &str,
    base: &[u8],
    donor: &[u8],
    expected_ids: &std::collections::BTreeSet<String>,
) -> Result<Vec<u8>> {
    let mut base = brace::parse_row(&crate::module_blob::inflate_raw(base)?)?;
    let donor = brace::parse_row(&crate::module_blob::inflate_raw(donor)?)?;
    for row in [&base, &donor] {
        let identity = row
            .as_list()
            .and_then(|fields| fields.get(1))
            .and_then(metadata_header_id)
            .context("adopted descriptor has no owner identity")?;
        anyhow::ensure!(
            identity.eq_ignore_ascii_case(owner_id),
            "adopted descriptor belongs to a different owner"
        );
    }
    sync_node_inline_collections(&mut base, &donor)?;
    let serialized = brace::serialize_row(&base);
    let actual_ids = metadata_ids(&String::from_utf8_lossy(&serialized), "{1,0,");
    anyhow::ensure!(
        actual_ids == *expected_ids,
        "synced adopted descriptor child identities do not match source XML"
    );
    crate::module_blob::deflate_raw(&serialized)
}

/// The staging patch preserves child collections, including their headers.
/// Apply edits to child names, synonyms and comments without rebuilding the
/// collection's unexported fields.
fn patch_child_headers(
    xml: Option<&crate::metadata_model::xml::MetadataXml>,
    packed: &[u8],
    main_configuration: bool,
) -> Result<Vec<u8>> {
    use crate::metadata_model::{
        brace::{self, Brace},
        xml::Element,
    };
    type HeaderPatch = (Brace, [bool; 3]);
    fn collect(node: &Element, headers: &mut std::collections::HashMap<String, HeaderPatch>) {
        if let (Some(uuid), Some(properties)) = (node.attr("uuid"), node.child("Properties")) {
            headers.insert(
                uuid.to_ascii_lowercase(),
                (
                    crate::metadata_model::md_base(uuid, properties),
                    ["Name", "Synonym", "Comment"].map(|name| properties.child(name).is_some()),
                ),
            );
        }
        for child in &node.children {
            collect(child, headers);
        }
    }
    fn patch(node: &mut Brace, headers: &std::collections::HashMap<String, HeaderPatch>) {
        let Some(items) = node.as_list_mut() else {
            return;
        };
        if items.first().and_then(Brace::as_atom) == Some("3") || is_v4_header(items) {
            let uuid = items
                .get(1)
                .and_then(Brace::as_list)
                .and_then(|v| v.get(2))
                .and_then(Brace::as_atom);
            if let Some((header, present)) = uuid.and_then(|uuid| headers.get(uuid))
                && let Some(source) = header.as_list()
                && items.len() >= 5
            {
                for (index, present) in present.iter().enumerate() {
                    if *present {
                        items[index + 2] = source[index + 2].clone();
                    }
                }
            }
        }
        for item in items {
            patch(item, headers);
        }
    }
    if let Some(xml) = xml {
        let object = xml.object()?;
        let Some(children) = object.child("ChildObjects") else {
            return Ok(packed.to_vec());
        };
        let mut headers = std::collections::HashMap::new();
        collect(children, &mut headers);
        if headers.is_empty() {
            return Ok(packed.to_vec());
        }
        let mut row = brace::parse_row(&crate::module_blob::inflate_raw(packed)?)?;
        patch(&mut row, &headers);
        if main_configuration
            && object.name == ibcmd_restructure::service_cache::ENUM_KIND
            && !is_adopted(object)
            && children.children.len() > 1
            && children
                .children
                .iter()
                .all(|child| child.name == "EnumValue")
        {
            let wanted = children
                .children
                .iter()
                .map(|child| {
                    uuid::Uuid::parse_str(child.attr("uuid").context("EnumValue has no UUID")?)
                        .context("invalid EnumValue UUID")
                })
                .collect::<Result<Vec<_>>>()?;
            ibcmd_restructure::descriptor::layout(ibcmd_restructure::service_cache::ENUM_KIND)
                .context("missing enumeration descriptor layout")?
                .permute_existing_enumeration_values(&mut row, &wanted)?;
        }
        return crate::module_blob::deflate_raw(&brace::serialize_row(&row));
    }
    Ok(packed.to_vec())
}

#[cfg(test)]
mod child_header_tests {
    use super::*;

    #[test]
    fn edited_child_comment_preserves_unexported_header_fields() {
        let id = "aaaaaaaa-0000-0000-0000-000000000001";
        let xml = crate::metadata_model::xml::MetadataXml::parse(format!(
            "<MetaDataObject><DataProcessor><ChildObjects><Attribute uuid=\"{id}\"><Properties><Name>Field</Name><Synonym/><Comment>edited</Comment></Properties></Attribute></ChildObjects></DataProcessor></MetaDataObject>"
        ).as_bytes()).unwrap();
        for (version, tail) in [
            ("3", "7,8,9,10"),
            ("4", "0,0,00000000-0000-0000-0000-000000000000,0,0,3"),
        ] {
            let row = format!(r#"{{1,{{{version},{{1,0,{id}}},"Field",{{0}},"old",{tail}}}}}"#);
            let packed = crate::module_blob::deflate_raw(row.as_bytes()).unwrap();
            let result = patch_child_headers(Some(&xml), &packed, false).unwrap();
            let result = crate::metadata_model::brace::parse_row(
                &crate::module_blob::inflate_raw(&result).unwrap(),
            )
            .unwrap();
            let expected = row.replace("\"old\"", "\"edited\"");
            assert_eq!(metadata_header_id(&result), Some(id));
            assert_eq!(
                result,
                crate::metadata_model::brace::parse_row(expected.as_bytes()).unwrap()
            );
        }
    }

    #[test]
    fn omitted_child_name_and_synonym_preserve_stored_values() {
        let id = "aaaaaaaa-0000-0000-0000-000000000001";
        let xml = crate::metadata_model::xml::MetadataXml::parse(format!(
            "<MetaDataObject><DataProcessor><ChildObjects><Attribute uuid=\"{id}\"><Properties><Comment>edited</Comment></Properties></Attribute></ChildObjects></DataProcessor></MetaDataObject>"
        ).as_bytes()).unwrap();
        let row = format!(
            "{{1,{{3,{{1,0,{id}}},\"StoredName\",{{1,\"ru\",\"Stored synonym\"}},\"old\",7,8,9,10}}}}"
        );
        let packed = crate::module_blob::deflate_raw(row.as_bytes()).unwrap();
        let result = patch_child_headers(Some(&xml), &packed, false).unwrap();
        assert_eq!(
            crate::metadata_model::brace::parse_row(
                &crate::module_blob::inflate_raw(&result).unwrap()
            )
            .unwrap(),
            crate::metadata_model::brace::parse_row(
                row.replace("\"old\"", "\"edited\"").as_bytes()
            )
            .unwrap()
        );
    }

    #[test]
    fn explicit_empty_child_fields_clear_stored_values() {
        let id = "aaaaaaaa-0000-0000-0000-000000000001";
        let xml = crate::metadata_model::xml::MetadataXml::parse(format!(
            "<MetaDataObject><DataProcessor><ChildObjects><Attribute uuid=\"{id}\"><Properties><Synonym/><Comment/></Properties></Attribute></ChildObjects></DataProcessor></MetaDataObject>"
        ).as_bytes()).unwrap();
        let row = format!(
            "{{1,{{3,{{1,0,{id}}},\"StoredName\",{{1,\"ru\",\"Stored synonym\"}},\"old\",7,8,9,10}}}}"
        );
        let packed = crate::module_blob::deflate_raw(row.as_bytes()).unwrap();
        let result = patch_child_headers(Some(&xml), &packed, false).unwrap();
        let expected = format!("{{1,{{3,{{1,0,{id}}},\"StoredName\",{{0}},\"\",7,8,9,10}}}}");
        assert_eq!(
            crate::metadata_model::brace::parse_row(
                &crate::module_blob::inflate_raw(&result).unwrap()
            )
            .unwrap(),
            crate::metadata_model::brace::parse_row(expected.as_bytes()).unwrap()
        );
    }
}

/// A module body entry (`<owner>.<n>`) packed from its text, as a stage
/// packs it (`pack_module_body_source`).
pub fn pack_module_text(key: &str, text: &[u8]) -> Result<Vec<u8>> {
    let classification = compile_mssql_source(
        &legacy_non_xml_compile_axes(),
        key,
        key,
        SourcePayload::ModuleText { text, info: None },
    )?;
    match classification.outcome() {
        StoragePatchOutcome::Compiled(payload) => Ok(payload.bytes().to_vec()),
        StoragePatchOutcome::NeedsBase { required, reason } => {
            bail!("module body {key} requires base row {required}: {reason}")
        }
        StoragePatchOutcome::Unsupported { reason } => {
            bail!("unsupported module body {key}: {reason}")
        }
    }
}

/// Whether an offline form must use the adoption adapter. XML spelling does
/// not decide this: quotes, attribute order and whitespace around '=' are all
/// interpreted by the strict XML reader.
pub(super) fn requires_adoption_adapter(form_xml: &[u8], metadata_xml: &[u8]) -> Result<bool> {
    if form_xml.is_empty() {
        return Ok(false);
    }
    let document = ibcmd_xml::XmlReader::from_slice(form_xml).context("Form.xml is malformed")?;
    let mut pending = vec![document.root()];
    let mut has_call_type = false;
    while let Some(node) = pending.pop() {
        if node.name().local() == "BaseForm" {
            return Ok(true);
        }
        has_call_type |= node.attributes().iter().any(|attribute| {
            matches!(attribute.kind(),
            ibcmd_xml::AttributeKind::Ordinary(name) if name.local() == "callType")
        });
        pending.extend(node.children().iter().filter_map(|child| match child {
            ibcmd_xml::XmlNode::Element(element) => Some(element),
            _ => None,
        }));
    }
    if !has_call_type {
        return Ok(false);
    }
    let metadata =
        ibcmd_xml::XmlReader::from_slice(metadata_xml).context("form metadata XML is malformed")?;
    let mut pending = vec![metadata.root()];
    while let Some(node) = pending.pop() {
        if node.name().local() == "ObjectBelonging" && node.children().iter().any(|child|
            matches!(child, ibcmd_xml::XmlNode::Text(text) if text.value().trim() == "Adopted")) {
            return Ok(true);
        }
        pending.extend(node.children().iter().filter_map(|child| match child {
            ibcmd_xml::XmlNode::Element(element) => Some(element),
            _ => None,
        }));
    }
    Ok(false)
}
// The adopted-form compile is the form writer's (`ibcmd-form-writer`).
pub(super) use adopted_form::adopted_form_body;
#[cfg(test)]
use adopted_form::{STAND_IN, split_form_base_xml, with_call_type_blocks, without_adoption};
use ibcmd_form_writer::adopted_form;

#[cfg(test)]
mod tests {
    #[test]
    fn stored_import_checks_roots_and_rebuilds_uuid_storage_without_a_tree() -> anyhow::Result<()> {
        let root = crate::test_scratch::TestScratch::new("form-root-patch");
        let metadata = root.join("CommonForms/Item.xml");
        let form = root.join("CommonForms/Item/Ext/Form.xml");
        std::fs::create_dir_all(form.parent().unwrap())?;
        let id = "aaaaaaaa-0000-4000-8000-000000000001";
        let key = format!("{id}.0");
        let stage = |version: &str, base: Vec<u8>, source: &str| -> anyhow::Result<Vec<u8>> {
            let descriptor = format!(
                r#"<MetaDataObject version="{version}"><CommonForm uuid="{id}"><Properties>
                <Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#
            );
            std::fs::write(&metadata, &descriptor)?;
            std::fs::write(&form, source)?;
            let session = super::session::Session::new(&root, [(key.clone(), base)].into());
            let xml = descriptor.as_bytes();
            let rows = session.run(|| {
                super::prepare_form_body_row(
                    &crate::sql::SqlExec::detached(super::DETACHED),
                    super::OFFLINE_DATABASE,
                    &metadata,
                    xml,
                    &super::parse_simple_metadata_xml_properties(xml)?,
                    None,
                    &super::mssql_compile_axes_from_metadata_xml(xml)?,
                    None,
                )
            })?;
            crate::module_blob::inflate_raw(&rows[0].blob)
        };
        let source =
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><ReadOnly>true</ReadOnly></Form>"#;
        let minimal = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"/>"#;
        let first = ibcmd_form_writer::pack_new_form_2_22(minimal.as_bytes(), None, None, None)?;
        let expected = crate::module_blob::inflate_raw(&first.blob)?;
        assert_eq!(stage("2.22", first.blob.clone(), minimal)?, expected);
        assert!(stage("2.22", first.blob, source).is_err());

        // Keep the command count explicit so the slot check can distinguish
        // an empty command list from an unreadable envelope.
        let partial = |marker: &str| {
            let plain = format!(
                r#"{{4,{{{marker},0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0}},"stored",{{0}},{{0}},{{0,0}},{{0}},{{0}},0,0}}"#
            );
            crate::module_blob::deflate_raw(plain.as_bytes())
        };
        let xml = ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(
            source.as_bytes(),
            Some("2.21"),
        )?;
        for marker in ["48", "59", "99"] {
            let base = partial(marker)?;
            let patched =
                crate::module_blob::pack_form_body_blob_from_form_xml_with_source_and_assets(
                    &base, &xml, None, None, None,
                )?;
            let expected = format!(
                r#"{{4,{{{marker},0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1}},"stored",{{0}},{{0}},{{0,0}},{{0}},{{0}},0,0}}"#
            );
            assert_eq!(
                crate::module_blob::inflate_raw(&patched.blob)?.as_slice(),
                expected.as_bytes()
            );

            // A range edit needs only ReadOnly. Without verified staging a
            // short root 59 that cannot be exported for comparison is a
            // warning; hidden handlers still refuse the edit itself.
            let staged = stage("2.21", base, source);
            if marker == "59" {
                assert_eq!(staged?.as_slice(), expected.as_bytes());
            } else {
                assert!(
                    staged
                        .unwrap_err()
                        .to_string()
                        .contains("cannot compile implicit handler slots")
                );
            }
        }
        let error = stage("2.22", partial("48")?, source).unwrap_err();
        let reason = format!("{error:#}");
        assert!(reason.contains("stored Form root 48"), "{reason}");
        assert!(reason.contains("base-free"), "{reason}");
        for marker in ["59", "99"] {
            let error = stage("2.22", partial(marker)?, source).unwrap_err();
            assert!(
                format!("{error:#}").contains("stored Form root"),
                "{error:#}"
            );
        }

        // A bare storage UUID is a complete binding. Changing the UUID
        // must change the stored reference even without a descriptor tree.
        let context = super::MetadataSourceContext::new(root.to_path_buf());
        let pack = |xml: &str| {
            crate::module_blob::pack_native_form_body_blob(
                xml.as_bytes(),
                Some(b"stored"),
                Some(&context),
                None,
            )
        };
        let original = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
            <SettingsStorage>bbbbbbbb-0000-4000-8000-000000000002</SettingsStorage>
            <ReadOnly>false</ReadOnly><AutoCommandBar name="Bar" id="-1"/></Form>"#;
        let edited = original
            .replace("false", "true")
            .replace("bbbbbbbb-", "cccccccc-");
        let base = pack(original)?;
        let expected = pack(&edited)?;
        assert_ne!(base.blob, expected.blob);
        let updated = stage("2.21", base.blob, &edited)?;
        assert_eq!(updated, crate::module_blob::inflate_raw(&expected.blob)?);
        let plain = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
            <AutoCommandBar name="Bar" id="-1"/></Form>"#;
        let base = pack(plain)?;
        let export =
            crate::mssql_dump::extract_form_body_xml_strict(&base.blob, &Default::default())
                .unwrap();
        let before = crate::module_blob::inflate_raw(&base.blob)?;
        assert_eq!(stage("2.20", base.blob.clone(), &export)?, before);
        let unbound = plain.replace(
            "</Form>",
            r#"<ChildItems><Button name="Run" id="1"><Type>UsualButton</Type>
            <CommandName>Form.Command.Gone</CommandName><ExtendedTooltip name="Tip" id="2"/>
            </Button></ChildItems></Form>"#,
        );
        let error = stage("2.20", base.blob.clone(), &unbound).unwrap_err();
        let reason = format!("{error:#}");
        assert!(reason.contains("Form.Command.Gone"), "{reason}");
        assert!(!reason.contains("cannot be patched"), "{reason}");

        for (field, reason) in [
            (
                r#"<ChildItems><InputField name="Field" id="1"><DataPath>Gone</DataPath>
            <ContextMenu name="Menu" id="2"/><ExtendedTooltip name="Tip" id="3"/>
            </InputField></ChildItems>"#,
                "Gone",
            ),
            ("<ReadOnly>maybe</ReadOnly>", "ReadOnly"),
        ] {
            let edit = plain.replace("</Form>", &format!("{field}</Form>"));
            let error = stage("2.20", base.blob.clone(), &edit).unwrap_err();
            assert!(format!("{error:#}").contains(reason), "{error:#}");
        }

        // A partial edit without services has no measured full writer.
        let sparse = stage("2.20", base.blob, source)?;
        let parsed = ibcmd_form_body::parse_form_body_plain(std::str::from_utf8(&sparse)?)?;
        assert_eq!(parsed.module_text, "stored");
        let sparse = crate::module_blob::deflate_raw(&sparse)?;
        let exported =
            crate::mssql_dump::extract_form_body_xml_strict(&sparse, &Default::default()).unwrap();
        assert!(exported.contains("<ReadOnly>true</ReadOnly>"), "{exported}");
        let module = form.with_extension("").join("Module.bsl");
        std::fs::create_dir_all(module.parent().unwrap())?;
        std::fs::write(&module, b"// new")?;
        let modified = stage("2.20", sparse.clone(), &exported)?;
        let expected = ibcmd_form_writer::replace_form_module(&sparse, b"// new")?;
        assert_eq!(modified, crate::module_blob::inflate_raw(&expected.blob)?);
        Ok(())
    }

    #[test]
    fn offline_extension_update_compiles_adopted_form_role_and_schema_together()
    -> anyhow::Result<()> {
        const CHILD: &str = "IBCMD_TEST_ADOPTED_FORM_WITHOUT_BODY_CHILD";
        // The offline compiler installs a process-wide Config snapshot.
        let Some(case) = std::env::var_os(CHILD) else {
            const TEST: &str = concat!(
                module_path!(),
                "::offline_extension_update_compiles_adopted_form_role_and_schema_together"
            );
            for case in ["new-descriptor", "existing-descriptor"] {
                let output = std::process::Command::new(std::env::current_exe()?)
                    .args([
                        "--exact",
                        TEST.trim_start_matches("ibcmd_rs::"),
                        "--nocapture",
                    ])
                    .env(CHILD, case)
                    .output()?;
                let stdout = String::from_utf8_lossy(&output.stdout);
                anyhow::ensure!(
                    output.status.success() && stdout.contains("test result: ok. 1 passed;"),
                    "{case}: {stdout}\n{}",
                    String::from_utf8_lossy(&output.stderr),
                );
            }
            return Ok(());
        };
        let root =
            std::env::temp_dir().join(format!("ibcmd-adopted-form-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let form = root.join("CommonForms/Report/Ext/Form.xml");
        std::fs::create_dir_all(form.parent().unwrap())?;
        let descriptor = root.join("CommonForms/Report.xml");
        let id = "aaaaaaaa-0000-4000-8000-000000000001";
        let main_id = "aaaaaaaa-0000-4000-8000-000000000002";
        let role_id = "aaaaaaaa-0000-4000-8000-000000000003";
        let template_id = "aaaaaaaa-0000-4000-8000-000000000004";
        let metadata = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21">
              <CommonForm uuid="{id}"><Properties><Name>Report</Name><ObjectBelonging>Adopted</ObjectBelonging>
                <ExtendedConfigurationObject>{main_id}</ExtendedConfigurationObject>
              </Properties></CommonForm></MetaDataObject>"#
        );
        std::fs::write(&descriptor, &metadata)?;
        std::fs::write(
            root.join("Configuration.xml"),
            include_bytes!(
                "../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Configuration.xml"
            ),
        )?;
        let main = crate::mssql_dump::extension::ResolvedIndexes {
            common_form_types: std::collections::BTreeMap::from([(
                main_id.to_owned(),
                crate::mssql_dump::DeclaredFormType::Managed,
            )]),
            object_refs: std::collections::BTreeMap::from([(
                "aaaaaaaa-0000-4000-8000-000000000005".to_owned(),
                "Document.External".to_owned(),
            )]),
            ..Default::default()
        };
        let mut base = std::collections::HashMap::from([("configinfo".to_owned(), Vec::new())]);
        if case == "existing-descriptor" {
            let mut context = crate::metadata_model::DescriptorContext::new(&root, "2.21")?;
            crate::extension::base_context::install_descriptor(&mut context, &main)?;
            base.insert(
                id.to_owned(),
                crate::extension::build::compile_descriptor(
                    "CommonForm",
                    &descriptor,
                    metadata.as_bytes(),
                    &context,
                )?,
            );
        }
        std::fs::write(
            &form,
            br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
                <AutoCommandBar name="FormCommandBar" id="-1"/><Attributes/>
                <BaseForm version="2.21"><AutoCommandBar name="InheritedBar" id="-1"/><Attributes/></BaseForm>
            </Form>"#,
        )?;
        let template = crate::module_blob::decode_base64_mime(include_str!(
            "../../tests/fixtures/native-evidence/8.3.27.2214/dcs-typeid-reference/native-template.xml.b64"
        )).expect("the schema fixture is valid base64");
        let renamed = String::from_utf8(template)?.replace("d5p1", "d19p1");
        for (kind, name, uuid, folder, properties, body, bytes) in [
            (
                "Role", "Access", role_id, "Roles", "", "Rights.xml",
                b"<Rights><object><name>Document.External</name><right><name>Read</name><value>true</value></right></object></Rights>".as_slice(),
            ),
            (
                "CommonTemplate", "ReportSchema", template_id, "CommonTemplates",
                "<TemplateType>DataCompositionSchema</TemplateType>", "Template.xml", renamed.as_bytes(),
            ),
        ] {
            let parent = root.join(folder);
            let ext = parent.join(name).join("Ext");
            std::fs::create_dir_all(&ext)?;
            std::fs::write(parent.join(format!("{name}.xml")), format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.21"><{kind} uuid="{uuid}"><Properties><Name>{name}</Name>{properties}</Properties></{kind}></MetaDataObject>"#,
            ))?;
            std::fs::write(ext.join(body), bytes)?;
        }
        let compiled = super::compile_source_rows_offline_with_base(
            &root,
            base,
            &[
                "CommonForms/Report",
                "Roles/Access",
                "CommonTemplates/ReportSchema",
            ]
            .map(str::to_owned),
            &[],
            Some(crate::load::CompileContext::Extension(
                crate::load::ExtensionCompileContext::new(&main),
            )),
            None,
        )?;
        assert!(compiled.rows.iter().any(|(key, _)| key == id));
        let body_key = format!("{id}.0");
        let (_, packed) = compiled
            .rows
            .iter()
            .find(|(key, _)| key == &body_key)
            .expect("the update must stage the authored CommonForm body");
        let parsed = crate::module_blob::parse_form_body_blob(packed)?;
        assert_eq!(parsed.trailing[5].trim(), "1");
        assert!(parsed.trailing[6].contains("InheritedBar"));
        for uuid in [role_id, template_id] {
            assert!(
                compiled
                    .rows
                    .iter()
                    .any(|(key, _)| key == &format!("{uuid}.0"))
            );
        }
        Ok(())
    }

    #[test]
    fn noncanonical_events_containers_cannot_silently_compile_before() {
        let metadata =
            b"<MetaDataObject><ObjectBelonging>Adopted</ObjectBelonging></MetaDataObject>";
        for xml in [
            "<Form><Events ><Event callType='After' name='OnOpen'>Handler</Event></Events></Form>",
            "<Form xmlns:f='http://v8.1c.ru/8.3/xcf/logform'><f:Events><f:Event callType='After' name='OnOpen'>Handler</f:Event></f:Events></Form>",
        ] {
            assert!(super::requires_adoption_adapter(xml.as_bytes(), metadata).unwrap());
            assert!(
                super::without_adoption(xml)
                    .unwrap_err()
                    .to_string()
                    .contains("uncompiled interceptor")
            );
        }
        for xml in [
            "<Form xmlns:lf='http://v8.1c.ru/8.3/xcf/logform'><Commands><Command><lf:Action callType='Override'>Run</lf:Action></Command></Commands></Form>",
            "<Form xmlns:lf='http://v8.1c.ru/8.3/xcf/logform'><Events><Event lf:callType='After' name='OnOpen'>Handler</Event></Events></Form>",
        ] {
            assert!(super::requires_adoption_adapter(xml.as_bytes(), metadata).unwrap());
            assert!(super::without_adoption(xml).is_err());
        }
    }
    #[test]
    fn interceptor_xml_spelling_does_not_change_dispatch_or_codes() {
        let metadata = b"<MetaDataObject><CommonForm><Properties><ObjectBelonging>Adopted</ObjectBelonging></Properties></CommonForm></MetaDataObject>";
        for event in [
            "<Event name=\"OnOpen\" callType='After'>Handler</Event>",
            "<Event callType=\"After\" name=\"OnOpen\">Handler</Event>",
            "<Event name = 'OnOpen' callType = 'After'>Handler</Event>",
            "<Event callType = 'Override' name = 'OnOpen'>Handler</Event>",
        ] {
            let xml = format!("<Form><Events>{event}</Events></Form>");
            assert!(super::requires_adoption_adapter(xml.as_bytes(), metadata).unwrap());
            let (own, stand_ins) = super::without_adoption(&xml).unwrap();
            assert!(own.contains("ИбкмдПерехватчик0"));
            assert_eq!(stand_ins["ИбкмдПерехватчик0"][0].0, "Handler");
            assert_eq!(
                stand_ins["ИбкмдПерехватчик0"][0].1,
                if event.contains("Override") {
                    "Override"
                } else {
                    "After"
                }
            );
        }
        let xml = b"<Form><Events><Event callType = 'Future' name = 'OnOpen'>Handler</Event></Events></Form>";
        assert!(super::requires_adoption_adapter(xml, metadata).unwrap());
        assert!(super::without_adoption(std::str::from_utf8(xml).unwrap()).is_err());
    }

    #[test]
    fn event_spelling_in_a_comment_is_not_an_interceptor() {
        let xml = "<Form><Events><!-- <Event name='OnOpen' callType='Before'>Bogus</Event> --><Event callType='After' name='OnOpen'>Handler</Event></Events></Form>";
        let (_, bindings) = super::without_adoption(xml).unwrap();
        assert_eq!(bindings.len(), 1);
        assert_eq!(
            bindings["ИбкмдПерехватчик0"],
            vec![("Handler".to_owned(), "After".to_owned())]
        );
    }

    #[test]
    fn a_no_base_adopted_form_compiles_native_interceptor_shapes() {
        let base =
            crate::module_blob::pack_native_form_body_blob(FORM.as_bytes(), None, None, None)
                .unwrap();
        let base_parsed = crate::module_blob::parse_form_body_blob(&base.blob).unwrap();
        for (call_type, expected) in [
            (
                "Before",
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-form-interceptors/before.block.txt"
                ),
            ),
            (
                "After",
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-form-interceptors/after.block.txt"
                ),
            ),
            (
                "Override",
                include_str!(
                    "../../tests/fixtures/native-evidence/extension-form-interceptors/override.block.txt"
                ),
            ),
        ] {
            let event = format!(
                "\t<Events>\r\n\t\t<Event name=\"OnCreateAtServer\" callType=\"{call_type}\">ПриСозданииНаСервере</Event>\r\n\t</Events>\r\n"
            );
            let xml = FORM.replace("\t<Commands>", &format!("{event}\t<Commands>"));
            let packed =
                super::adopted_form_body(xml.as_bytes(), None, None, None, &base.blob).unwrap();
            let parsed = crate::module_blob::parse_form_body_blob(&packed).unwrap();
            assert!(
                parsed.layout.contains(expected.trim()),
                "{call_type}: {}",
                parsed.layout
            );
            assert_eq!(parsed.trailing[5].trim(), "0");
            assert_eq!(parsed.trailing[6].trim(), "0");
            assert_eq!(
                parsed.trailing, base_parsed.trailing,
                "commands and trailing form sections changed"
            );
        }
    }

    #[test]
    fn unknown_xml_call_types_and_unmeasured_command_types_are_refused() {
        for call_type in ["Future", "", "before"] {
            let xml = format!(
                "<Form><Events><Event name=\"OnOpen\" callType=\"{call_type}\">ПриСозданииНаСервере</Event></Events></Form>"
            );
            assert!(super::without_adoption(&xml).is_err());
        }
        assert!(
            super::without_adoption(
                "<Form><Events><Event name=\"OnOpen\" callType=\"After\">Handler</Events></Form>"
            )
            .is_err()
        );
        assert!(super::without_adoption("<Form><Commands><Command><Action callType=\"After\">Run</Action></Command></Commands></Form>").is_err());
    }

    const FORM: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<Commands>\r\n\t\t<Command name=\"Включить\" id=\"1\">\r\n\t\t\t<Title>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Включить все</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</Title>\r\n\t\t\t<ToolTip>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Включить все</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</ToolTip>\r\n\t\t\t<Picture>\r\n\t\t\t\t<xr:Ref>StdPicture.CheckAll</xr:Ref>\r\n\t\t\t\t<xr:LoadTransparent>true</xr:LoadTransparent>\r\n\t\t\t</Picture>\r\n\t\t\t<Action>Включить</Action>\r\n\t\t\t<Representation>TextPicture</Representation>\r\n\t\t\t<CurrentRowUse>DontUse</CurrentRowUse>\r\n\t\t</Command>\r\n\t</Commands>\r\n</Form>";

    /// Diagnostics, not a check: every Form.xml under IBCMD_RS_FORMS_TREE
    /// through the native writer, the refusals counted by reason.
    #[test]
    #[ignore = "diagnostics over a local tree (IBCMD_RS_FORMS_TREE)"]
    fn native_writer_refusals_over_a_tree() {
        let Some(root) = std::env::var_os("IBCMD_RS_FORMS_TREE") else {
            return;
        };
        let root = std::path::PathBuf::from(root);
        let source = super::MetadataSourceContext::new(root.clone());
        let mut reasons = std::collections::BTreeMap::<String, usize>::new();
        let (mut total, mut refused) = (0, 0);
        for entry in walkdir::WalkDir::new(&root) {
            let entry = entry.unwrap();
            if entry.file_name() != "Form.xml" {
                continue;
            }
            total += 1;
            let xml = std::fs::read(entry.path()).unwrap();
            if xml.windows(10).any(|window| window == b"<BaseForm ") {
                continue;
            }
            let items = entry.path().with_file_name("Form").join("Items");
            if let Err(error) = crate::module_blob::pack_native_form_body_blob(
                &xml,
                None,
                Some(&source),
                Some(items.as_path()),
            ) {
                refused += 1;
                let reason = format!("{error:#}");
                let reason = reason.chars().take(90).collect::<String>();
                *reasons.entry(reason).or_default() += 1;
            }
        }
        let mut sorted = reasons.into_iter().collect::<Vec<_>>();
        sorted.sort_by(|left, right| right.1.cmp(&left.1));
        eprintln!("forms {total}, refused {refused}");
        for (reason, count) in sorted.iter().take(25) {
            eprintln!("{count:5}  {reason}");
        }
    }

    /// A table whose XML carries a dynamic list's own properties is one,
    /// though the form declares no attribute to say so (an adopted form:
    /// its list attribute is the base configuration's).
    #[test]
    fn a_table_with_dynamic_list_properties_is_written_as_one() {
        let table = "\t<ChildItems>\r\n\t\t<Table name=\"Список\" id=\"1\">\r\n\t\t\t<AutoRefresh>false</AutoRefresh>\r\n\t\t\t<AutoRefreshPeriod>60</AutoRefreshPeriod>\r\n\t\t\t<Period>\r\n\t\t\t\t<v8:variant xsi:type=\"v8:StandardPeriodVariant\">Custom</v8:variant>\r\n\t\t\t\t<v8:startDate>0001-01-01T00:00:00</v8:startDate>\r\n\t\t\t\t<v8:endDate>0001-01-01T00:00:00</v8:endDate>\r\n\t\t\t</Period>\r\n\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\t\t\t<RestoreCurrentRow>false</RestoreCurrentRow>\r\n\t\t\t<TopLevelParent xsi:nil=\"true\"/>\r\n\t\t\t<ShowRoot>true</ShowRoot>\r\n\t\t\t<AllowRootChoice>false</AllowRootChoice>\r\n\t\t\t<UpdateOnDataChange>Auto</UpdateOnDataChange>\r\n\t\t\t<ContextMenu name=\"СписокКонтекстноеМеню\" id=\"2\"/>\r\n\t\t\t<AutoCommandBar name=\"СписокКоманднаяПанель\" id=\"3\"/>\r\n\t\t\t<ExtendedTooltip name=\"СписокРасширеннаяПодсказка\" id=\"4\"/>\r\n\t\t\t<SearchStringAddition name=\"СписокСтрокаПоиска\" id=\"5\">\r\n\t\t\t\t<AdditionSource>\r\n\t\t\t\t\t<Item>Список</Item>\r\n\t\t\t\t\t<Type>SearchStringRepresentation</Type>\r\n\t\t\t\t</AdditionSource>\r\n\t\t\t\t<ContextMenu name=\"СписокСтрокаПоискаКонтекстноеМеню\" id=\"6\"/>\r\n\t\t\t\t<ExtendedTooltip name=\"СписокСтрокаПоискаРасширеннаяПодсказка\" id=\"7\"/>\r\n\t\t\t</SearchStringAddition>\r\n\t\t\t<ViewStatusAddition name=\"СписокСостояниеПросмотра\" id=\"8\">\r\n\t\t\t\t<AdditionSource>\r\n\t\t\t\t\t<Item>Список</Item>\r\n\t\t\t\t\t<Type>ViewStatusRepresentation</Type>\r\n\t\t\t\t</AdditionSource>\r\n\t\t\t\t<ContextMenu name=\"СписокСостояниеПросмотраКонтекстноеМеню\" id=\"9\"/>\r\n\t\t\t\t<ExtendedTooltip name=\"СписокСостояниеПросмотраРасширеннаяПодсказка\" id=\"10\"/>\r\n\t\t\t</ViewStatusAddition>\r\n\t\t\t<SearchControlAddition name=\"СписокУправлениеПоиском\" id=\"11\">\r\n\t\t\t\t<AdditionSource>\r\n\t\t\t\t\t<Item>Список</Item>\r\n\t\t\t\t\t<Type>SearchControl</Type>\r\n\t\t\t\t</AdditionSource>\r\n\t\t\t\t<ContextMenu name=\"СписокУправлениеПоискомКонтекстноеМеню\" id=\"12\"/>\r\n\t\t\t\t<ExtendedTooltip name=\"СписокУправлениеПоискомРасширеннаяПодсказка\" id=\"13\"/>\r\n\t\t\t</SearchControlAddition>\r\n\t\t</Table>\r\n\t</ChildItems>\r\n";
        let head = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n";
        let without = format!("{head}{table}\t<Attributes/>\r\n</Form>");
        let layout = |xml: &str| {
            let packed =
                crate::module_blob::pack_native_form_body_blob(xml.as_bytes(), None, None, None)
                    .unwrap();
            let plain =
                String::from_utf8(crate::module_blob::inflate_raw(&packed.blob).unwrap()).unwrap();
            crate::module_blob::parse_form_body_plain(&plain)
                .unwrap()
                .layout
        };
        let bare = layout(&without);
        assert!(bare.contains("{\"N\",60}"), "{bare}");
    }

    /// The form head every round trip below opens with, and the extraction
    /// the exporter reads a written body back with.
    const FORM_HEAD: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n";

    fn written_and_read_back(items: &str) -> String {
        let xml = format!(
            "{FORM_HEAD}\t<ChildItems>\r\n{items}\t</ChildItems>\r\n\t<Attributes/>\r\n</Form>"
        );
        let packed =
            crate::module_blob::pack_native_form_body_blob(xml.as_bytes(), None, None, None)
                .unwrap_or_else(|error| panic!("{error:#}"));
        crate::mssql_dump::extract_form_body_xml(&packed.blob, &std::collections::BTreeMap::new())
            .expect("the written body reads back")
    }

    /// Монитор `Catalogs/Запросы/Forms/ФормаАнализа`: a tooltip with nothing
    /// but its `DisplayImportance` keeps it through the writer and the
    /// exporter's reading of the record.
    #[test]
    fn an_empty_tooltip_keeps_its_display_importance_through_the_round_trip() {
        let items = "\t\t<LabelField name=\"Надпись\" id=\"1\">\r\n\t\t\t<ContextMenu name=\"НадписьКонтекстноеМеню\" id=\"2\"/>\r\n\t\t\t<ExtendedTooltip name=\"НадписьРасширеннаяПодсказка\" id=\"3\" DisplayImportance=\"VeryHigh\"/>\r\n\t\t</LabelField>\r\n";
        let read_back = written_and_read_back(items);
        assert!(
            read_back.contains("<ExtendedTooltip name=\"НадписьРасширеннаяПодсказка\" id=\"3\" DisplayImportance=\"VeryHigh\"/>"),
            "{read_back}"
        );
    }

    /// Документооборот's scheme fields exclude the scheme's own commands and
    /// turn `<AutoMaxWidth>` off; both reach the record and come back.
    #[test]
    fn a_graphical_schema_field_keeps_its_commands_and_auto_max_width() {
        let items = "\t\t<GraphicalSchemaField name=\"Схема\" id=\"1\">\r\n\t\t\t<TitleLocation>None</TitleLocation>\r\n\t\t\t<CommandSet>\r\n\t\t\t\t<ExcludedCommand>AlignLeft</ExcludedCommand>\r\n\t\t\t\t<ExcludedCommand>InsertItemStart</ExcludedCommand>\r\n\t\t\t\t<ExcludedCommand>Print</ExcludedCommand>\r\n\t\t\t</CommandSet>\r\n\t\t\t<AutoMaxWidth>false</AutoMaxWidth>\r\n\t\t\t<ContextMenu name=\"СхемаКонтекстноеМеню\" id=\"2\"/>\r\n\t\t\t<ExtendedTooltip name=\"СхемаРасширеннаяПодсказка\" id=\"3\"/>\r\n\t\t</GraphicalSchemaField>\r\n";
        let read_back = written_and_read_back(items);
        assert!(
            read_back.contains("<CommandSet>\r\n\t\t\t\t<ExcludedCommand>AlignLeft</ExcludedCommand>\r\n\t\t\t\t<ExcludedCommand>InsertItemStart</ExcludedCommand>\r\n\t\t\t\t<ExcludedCommand>Print</ExcludedCommand>\r\n\t\t\t</CommandSet>"),
            "{read_back}"
        );
        assert!(
            read_back.contains("<AutoMaxWidth>false</AutoMaxWidth>"),
            "{read_back}"
        );
    }

    /// Документооборот 3.0 `Catalogs/ПроектныеЗадачи/Forms/ФормаПланаПроекта`:
    /// the table a Gantt chart field nests keeps `id="0"`, and its three
    /// additions spell no `<AdditionSource>`; they serve that table, and
    /// come back the same way.
    #[test]
    fn gantt_table_additions_without_a_source_serve_their_table() {
        let items = "\t\t<GanttChartField name=\"Диаграмма\" id=\"1\">\r\n\t\t\t<ContextMenu name=\"ДиаграммаКонтекстноеМеню\" id=\"2\"/>\r\n\t\t\t<ExtendedTooltip name=\"ДиаграммаРасширеннаяПодсказка\" id=\"3\"/>\r\n\t\t\t<Table name=\"Table\" id=\"0\">\r\n\t\t\t\t<ContextMenu name=\"TableКонтекстноеМеню\" id=\"4\"/>\r\n\t\t\t\t<AutoCommandBar name=\"TableКоманднаяПанель\" id=\"5\"/>\r\n\t\t\t\t<ExtendedTooltip name=\"TableРасширеннаяПодсказка\" id=\"6\"/>\r\n\t\t\t\t<SearchStringAddition name=\"TableСтрокаПоиска\" id=\"7\">\r\n\t\t\t\t\t<ContextMenu name=\"TableСтрокаПоискаКонтекстноеМеню\" id=\"8\"/>\r\n\t\t\t\t\t<ExtendedTooltip name=\"TableСтрокаПоискаРасширеннаяПодсказка\" id=\"9\"/>\r\n\t\t\t\t</SearchStringAddition>\r\n\t\t\t\t<ViewStatusAddition name=\"TableСостояниеПросмотра\" id=\"10\">\r\n\t\t\t\t\t<ContextMenu name=\"TableСостояниеПросмотраКонтекстноеМеню\" id=\"11\"/>\r\n\t\t\t\t\t<ExtendedTooltip name=\"TableСостояниеПросмотраРасширеннаяПодсказка\" id=\"12\"/>\r\n\t\t\t\t</ViewStatusAddition>\r\n\t\t\t\t<SearchControlAddition name=\"TableУправлениеПоиском\" id=\"13\">\r\n\t\t\t\t\t<ContextMenu name=\"TableУправлениеПоискомКонтекстноеМеню\" id=\"14\"/>\r\n\t\t\t\t\t<ExtendedTooltip name=\"TableУправлениеПоискомРасширеннаяПодсказка\" id=\"15\"/>\r\n\t\t\t\t</SearchControlAddition>\r\n\t\t\t</Table>\r\n\t\t</GanttChartField>\r\n";
        let read_back = written_and_read_back(items);
        assert!(read_back.contains(items), "{read_back}");
        assert!(!read_back.contains("<AdditionSource>"), "{read_back}");
    }

    /// An interceptor with no handler compiles under a stand-in, and the event
    /// it names is not stored at all: an element that names no handler neither
    /// fills nor clears a slot (`handler-slots` rows `[["Before",""]]` and
    /// `[[null,""]]`, both `stored: null`), so its block is the native empty
    /// collection.
    #[test]
    fn an_empty_interceptor_is_not_stored() {
        let xml = "\t<Events>\r\n\t\t<Event name=\"OnOpen\" callType=\"Before\"></Event>\r\n\t</Events>\r\n";
        let (own, call_types) = super::without_adoption(xml).unwrap();
        let stand_in = format!("{}0", super::STAND_IN);
        assert!(
            own.contains(&format!("<Event name=\"OnOpen\">{stand_in}</Event>")),
            "{own}"
        );
        let block = format!(
            "{{1,3ccc650e-f631-4cae-8e33-3eaac610b5f9,\"{stand_in}\",1,0,3ccc650e-f631-4cae-8e33-3eaac610b5f9,0,1}}"
        );
        assert_eq!(
            super::with_call_type_blocks(&block, &call_types).unwrap(),
            "{0,1,0}"
        );
    }

    /// The lines of one event are its elements in document order, and each
    /// writes the slot of its call type: a handler `Before` and then an empty
    /// `Before` store the handler alone with one binding
    /// (`[["Before","First"],["Before",""]]`), and an `After` line stores the
    /// handler as the second binding behind an empty primary one
    /// (`[["After","First"]]`: handler `""`, code 0, one later binding).
    #[test]
    fn an_event_s_lines_fold_into_one_stored_event() {
        let xml = "\t<Events>\r\n\t\t<Event name=\"OnCreateAtServer\" callType=\"Before\">Перед</Event>\r\n\t\t<Event name=\"OnCreateAtServer\" callType=\"Before\"></Event>\r\n\t\t<Event name=\"BeforeWriteAtServer\" callType=\"After\">После</Event>\r\n\t</Events>\r\n";
        let (own, stand_ins) = super::without_adoption(xml).unwrap();
        let (first, second) = (
            format!("{}0", super::STAND_IN),
            format!("{}1", super::STAND_IN),
        );
        assert_eq!(
            own,
            format!(
                "\t<Events>\r\n\t\t<Event name=\"OnCreateAtServer\">{first}</Event>\r\n\t\t<Event name=\"BeforeWriteAtServer\">{second}</Event>\r\n\t</Events>\r\n"
            )
        );
        let block = format!("{{2,a,\"{first}\",b,\"{second}\",1,0,a,0,1,b,0,1}}");
        assert_eq!(
            super::with_call_type_blocks(&block, &stand_ins).unwrap(),
            "{2,a,\"Перед\",b,\"\",1,0,a,0,1,b,0,2,\"После\",1}"
        );
    }

    #[test]
    fn an_adopted_form_writes_change_and_validate_before_the_after_handler() {
        let xml = "<Form><Events><Event name=\"OnCreateAtServer\" callType=\"ChangeAndValidate\">Validate</Event><Event name=\"OnCreateAtServer\" callType=\"After\">Finish</Event></Events></Form>";
        let (_, stand_ins) = super::without_adoption(xml).unwrap();
        let stand_in = format!("{}0", super::STAND_IN);
        let block = format!("{{1,e,\"{stand_in}\",1,0,e,0,1}}");
        assert_eq!(
            super::with_call_type_blocks(&block, &stand_ins).unwrap(),
            r#"{1,e,"Validate",1,0,e,3,2,"Finish",1}"#
        );
        // The same two elements with the second one `Before` are the table's
        // `[["ChangeAndValidate","First"],["Before","Second"]]` row: the last
        // element of the primary slot wins, with code 0 and one binding.
        let (_, before_stand_ins) =
            super::without_adoption(&xml.replace("callType=\"After\"", "callType=\"Before\""))
                .unwrap();
        assert_eq!(
            super::with_call_type_blocks(
                &format!("{{1,e,\"{stand_in}\",1,0,e,0,1}}"),
                &before_stand_ins
            )
            .unwrap(),
            r#"{1,e,"Finish",1,0,e,0,1}"#
        );
    }

    /// `<UseForFoldersAndItems>` is a catalog's (or a characteristic type
    /// chart's) form property: written though the form declares no main
    /// attribute (an adopted form: its main attribute is the base form's).
    #[test]
    fn use_for_folders_and_items_is_written_without_a_main_attribute() {
        let form = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"2.20\">\r\n\t<UseForFoldersAndItems>Items</UseForFoldersAndItems>\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<Attributes/>\r\n</Form>";
        let packed =
            crate::module_blob::pack_native_form_body_blob(form.as_bytes(), None, None, None)
                .unwrap();
        let plain =
            String::from_utf8(crate::module_blob::inflate_raw(&packed.blob).unwrap()).unwrap();
        assert!(
            plain.contains("59ef2b80-c86b-11d5-a3c1-0050bae0a776"),
            "{plain}"
        );
    }

    /// A type the export could not name is written as its raw
    /// `<v8:TypeId>`; the writer stores that id as the reference type.
    #[test]
    fn a_raw_type_id_attribute_keeps_its_type() {
        let form = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"2.20\">\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<Attributes>\r\n\t\t<Attribute name=\"Значение\" id=\"1\">\r\n\t\t\t<Type>\r\n\t\t\t\t<v8:TypeId>53fde52a-3d5f-4030-a5b4-365e4b1eee72</v8:TypeId>\r\n\t\t\t</Type>\r\n\t\t</Attribute>\r\n\t</Attributes>\r\n</Form>";
        let packed =
            crate::module_blob::pack_native_form_body_blob(form.as_bytes(), None, None, None)
                .unwrap();
        let plain =
            String::from_utf8(crate::module_blob::inflate_raw(&packed.blob).unwrap()).unwrap();
        assert!(
            plain.contains("53fde52a-3d5f-4030-a5b4-365e4b1eee72"),
            "{plain}"
        );
    }

    /// The export spells the any-reference type `cfg:AnyRef` under older
    /// compatibility modes (`respell_any_ib_ref_by_compatibility`); the
    /// writer reads it back as `cfg:AnyIBRef`.
    #[test]
    fn an_any_ref_attribute_compiles_natively() {
        let form = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"2.20\">\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<Attributes>\r\n\t\t<Attribute name=\"Ссылка\" id=\"1\">\r\n\t\t\t<Type>\r\n\t\t\t\t<v8:Type>cfg:AnyRef</v8:Type>\r\n\t\t\t</Type>\r\n\t\t</Attribute>\r\n\t</Attributes>\r\n</Form>";
        let any_ib = form.replace("cfg:AnyRef", "cfg:AnyIBRef");
        let body = |xml: &str| {
            let packed =
                crate::module_blob::pack_native_form_body_blob(xml.as_bytes(), None, None, None)
                    .unwrap();
            crate::module_blob::inflate_raw(&packed.blob).unwrap()
        };
        assert_eq!(body(form), body(&any_ib));
    }

    #[test]
    fn a_command_representation_reaches_the_native_writer() {
        let packed =
            crate::module_blob::pack_native_form_body_blob(FORM.as_bytes(), None, None, None)
                .unwrap();
        let plain =
            String::from_utf8(crate::module_blob::inflate_raw(&packed.blob).unwrap()).unwrap();
        let at = plain
            .find("\"Включить\",2,")
            .or_else(|| plain.find("\"Включить\",3,"));
        eprintln!(
            "{}",
            &plain[at.unwrap_or(0).saturating_sub(10)..(at.unwrap_or(0) + 40).min(plain.len())]
        );
        assert!(plain.contains("\"Включить\",2,"), "{plain}");
    }
}

#[cfg(test)]
mod adopted_base_free_tests {
    use super::*;

    #[test]
    fn source_base_form_keeps_its_controls_and_module_separate() -> Result<()> {
        for dialect in ["2.20", "2.21"] {
            // One line deliberately: BaseForm is structural, not a tab/line
            // spelling. Reused ids in base and own must stay in separate roots.
            let xml = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}"><AutoCommandBar name="OwnBar" id="-1"/><Events><Event name="OnOpen" callType="After">OwnHandler</Event></Events><ChildItems><LabelField name="OwnLabel" id="1"><ContextMenu name="OwnMenu" id="2"/><ExtendedTooltip name="OwnTip" id="3"/></LabelField></ChildItems><BaseForm version="{dialect}"><AutoCommandBar name="BaseBar" id="-1"/><Events><Event name="OnOpen">BaseHandler</Event></Events><ChildItems><LabelField name="BaseLabel" id="1"><ContextMenu name="BaseMenu" id="2"/><ExtendedTooltip name="BaseTip" id="3"/></LabelField></ChildItems></BaseForm></Form>"#
            );
            let body = crate::module_blob::compile_native_form_body(
                xml.as_bytes(),
                Some(b"Own module"),
                None,
                None,
            )?;
            let own = crate::module_blob::parse_form_body_plain(&body)?;
            assert!(own.layout.contains("OwnLabel"));
            assert!(!own.layout.contains("BaseLabel"));
            assert_eq!(own.module_text, "Own module");
            assert_eq!(own.trailing.get(5).map(|s| s.trim()), Some("1"));
            let base = crate::module_blob::parse_form_body_plain(
                own.trailing.get(6).context("missing base body")?,
            )?;
            assert!(base.layout.contains("BaseLabel"));
            assert!(!base.layout.contains("OwnLabel"));
            assert!(base.module_text.is_empty());
            assert!(body.contains("OwnHandler"));
            assert!(!body.contains(STAND_IN));
        }
        Ok(())
    }

    #[test]
    fn source_base_form_rejects_ambiguous_or_mixed_dialect_bases() {
        for xml in [
            r#"<Form version="2.20"><BaseForm version="2.20"/><BaseForm version="2.20"/></Form>"#,
            r#"<Form version="2.20"><BaseForm version="2.21"/></Form>"#,
            r#"<Form><BaseForm><BaseForm/></BaseForm></Form>"#,
        ] {
            assert!(split_form_base_xml(xml).is_err());
        }
        let xml = "<Form><!-- BaseForm --></Form>";
        assert!(split_form_base_xml(xml).unwrap().is_none());
    }
    #[test]
    fn source_base_form_native_bom_crlf_and_empty_nodes_keep_byte_spans() -> Result<()> {
        let xml = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"2.21\">\r\n",
            "\t<Title><v8:item><v8:lang>ru</v8:lang><v8:content>Своя &amp; форма</v8:content></v8:item></Title>\r\n",
            "\t<AutoCommandBar name=\"СвояПанель\" id=\"-1\"/>\r\n",
            "\t<ChildItems><LabelField name=\"СвояНадпись\" id=\"1\"><ContextMenu name=\"СвоеМеню\" id=\"2\"/><ExtendedTooltip name=\"СвояПодсказка\" id=\"3\"/></LabelField></ChildItems>\r\n",
            "\t<BaseForm version=\"2.21\">\r\n",
            "\t\t<AutoCommandBar name=\"БазоваяПанель\" id=\"-1\"/>\r\n",
            "\t\t<ChildItems><LabelField name=\"БазоваяНадпись\" id=\"1\"><ContextMenu name=\"БазовоеМеню\" id=\"2\"/><ExtendedTooltip name=\"БазоваяПодсказка\" id=\"3\"/></LabelField></ChildItems>\r\n",
            "\t</BaseForm>\r\n</Form>",
        );
        let (own, base) = split_form_base_xml(xml)?.context("native-shaped base is missing")?;
        assert!(own.starts_with('\u{feff}'));
        assert!(own.contains("СвояНадпись"));
        assert!(!own.contains("БазоваяНадпись"));
        assert!(!own.contains("<BaseForm"));
        assert!(base.starts_with("<Form "));
        assert!(base.contains("БазоваяНадпись"));
        assert!(!base.contains("СвояНадпись"));
        ibcmd_xml::XmlReader::from_slice(own.as_bytes())?;
        ibcmd_xml::XmlReader::from_slice(base.as_bytes())?;
        let body = crate::module_blob::compile_native_form_body(xml.as_bytes(), None, None, None)?;
        let own = crate::module_blob::parse_form_body_plain(&body)?;
        assert!(!own.layout.contains("БазоваяНадпись"));
        let base = crate::module_blob::parse_form_body_plain(
            own.trailing.get(6).context("base record is missing")?,
        )?;
        assert!(base.layout.contains("БазоваяНадпись"));
        Ok(())
    }

    #[test]
    #[ignore = "local native source XML via IBCMD_RS_NATIVE_ADOPTED_FORM"]
    fn local_native_adopted_form_split_preserves_scopes() -> Result<()> {
        let path = std::path::PathBuf::from(
            std::env::var_os("IBCMD_RS_NATIVE_ADOPTED_FORM")
                .context("native XML path is missing")?,
        );
        let xml = std::fs::read_to_string(path)?;
        let (own, base) = split_form_base_xml(&xml)?.context("native BaseForm is missing")?;
        let original = ibcmd_xml::XmlReader::from_slice(xml.as_bytes())?;
        let own = ibcmd_xml::XmlReader::from_slice(own.as_bytes())?;
        let base = ibcmd_xml::XmlReader::from_slice(base.as_bytes())?;
        fn child_elements(element: &ibcmd_xml::XmlElement) -> Vec<&ibcmd_xml::XmlElement> {
            element
                .children()
                .iter()
                .filter_map(|n| match n {
                    ibcmd_xml::XmlNode::Element(e) => Some(e),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }
        let original_base = child_elements(original.root())
            .into_iter()
            .find(|n| n.name().local() == "BaseForm")
            .context("original BaseForm is missing")?;
        let own_names = child_elements(own.root())
            .iter()
            .map(|n| n.name().local().to_owned())
            .collect::<Vec<_>>();
        let original_names = child_elements(original.root())
            .iter()
            .filter(|n| n.name().local() != "BaseForm")
            .map(|n| n.name().local().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(own_names, original_names);
        let base_names = child_elements(base.root())
            .iter()
            .map(|n| n.name().local().to_owned())
            .collect::<Vec<_>>();
        let expected_base_names = child_elements(original_base)
            .iter()
            .map(|n| n.name().local().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(base_names, expected_base_names);
        println!(
            "native scopes preserved: own {} sections, base {} sections",
            own_names.len(),
            base_names.len()
        );
        Ok(())
    }

    #[test]
    fn sync_adopted_children_adds_removes_and_recursively_syncs_preserving_retained_payloads()
    -> Result<()> {
        const OWNER: &str = "ad6b03e9-9cb4-4494-9294-f7bef7724cb5";
        const ATTR_CLASS: &str = "cf4abea7-37b2-11d4-940f-008048da11f9";
        const TS_CLASS: &str = "932159f9-95b2-4e76-a8dd-8849fe5c5ded";
        const TS_ATTR_CLASS: &str = "888744e1-b616-11d4-9436-004095e12fc7";
        const FORM_CLASS: &str = "d5b0e5ed-256d-401c-9c36-f630cafd8a62";
        const FORM_ID: &str = "11111111-1111-4111-8111-111111111111";

        const ATTR_KEEP: &str = "22222222-2222-4222-8222-222222222201";
        const ATTR_DROP: &str = "22222222-2222-4222-8222-222222222202";
        const ATTR_ADD: &str = "22222222-2222-4222-8222-222222222203";

        const TS_KEEP: &str = "33333333-3333-4333-8333-333333333301";
        const TS_A_KEEP: &str = "33333333-3333-4333-8333-333333333302";
        const TS_A_DROP: &str = "33333333-3333-4333-8333-333333333303";
        const TS_A_ADD: &str = "33333333-3333-4333-8333-333333333304";

        let base_text = format!(
            "\u{feff}{{1,{{56,{{0,{{3,{{1,0,{OWNER}}},\"Owner\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}},\"OWNER_NATIVE_MARKER\"}},3,{{{ATTR_CLASS},2,{{{{0,{{3,{{1,0,{ATTR_KEEP}}},\"Keep\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"KEEP_NATIVE_MARKER\"}}}},{{{{0,{{3,{{1,0,{ATTR_DROP}}},\"Drop\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}}}}},{{{TS_CLASS},1,{{{{0,{{3,{{1,0,{TS_KEEP}}},\"Lines\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"TS_NATIVE_MARKER\"}},1,{{{TS_ATTR_CLASS},2,{{{{0,{{3,{{1,0,{TS_A_KEEP}}},\"LineKeep\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"LINE_KEEP_NATIVE\"}}}},{{{{0,{{3,{{1,0,{TS_A_DROP}}},\"LineDrop\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}}}}}}}}},{{{FORM_CLASS},1,{FORM_ID}}}}}"
        );
        let donor_text = format!(
            "\u{feff}{{1,{{56,{{0,{{3,{{1,0,{OWNER}}},\"Owner\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}},\"DONOR_OWNER_DEFAULT\"}},3,{{{ATTR_CLASS},2,{{{{0,{{3,{{1,0,{ATTR_KEEP}}},\"Keep\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"DONOR_KEEP_DEFAULT\"}}}},{{{{0,{{3,{{1,0,{ATTR_ADD}}},\"Added\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"ADDED_FROM_DONOR\"}}}}}},{{{TS_CLASS},1,{{{{0,{{3,{{1,0,{TS_KEEP}}},\"Lines\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"DONOR_TS_DEFAULT\"}},1,{{{TS_ATTR_CLASS},2,{{{{0,{{3,{{1,0,{TS_A_KEEP}}},\"LineKeep\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"DONOR_LINE_DEFAULT\"}}}},{{{{0,{{3,{{1,0,{TS_A_ADD}}},\"LineAdd\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"LINE_ADD_FROM_DONOR\"}}}}}}}}}},{{{FORM_CLASS},1,{FORM_ID}}}}}"
        );

        let base_packed = crate::module_blob::deflate_raw(base_text.as_bytes())?;
        let donor_packed = crate::module_blob::deflate_raw(donor_text.as_bytes())?;
        let expected = [OWNER, ATTR_KEEP, ATTR_ADD, TS_KEEP, TS_A_KEEP, TS_A_ADD]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let synced_packed = sync_adopted_children(OWNER, &base_packed, &donor_packed, &expected)?;
        let synced = String::from_utf8(crate::module_blob::inflate_raw(&synced_packed)?)?;

        assert!(synced.contains("OWNER_NATIVE_MARKER"), "{synced}");
        assert!(!synced.contains("DONOR_OWNER_DEFAULT"), "{synced}");
        assert!(synced.contains("KEEP_NATIVE_MARKER"), "{synced}");
        assert!(!synced.contains("DONOR_KEEP_DEFAULT"), "{synced}");
        assert!(synced.contains("ADDED_FROM_DONOR"), "{synced}");
        assert!(!synced.contains(ATTR_DROP), "{synced}");
        assert!(synced.contains("TS_NATIVE_MARKER"), "{synced}");
        assert!(synced.contains("LINE_KEEP_NATIVE"), "{synced}");
        assert!(synced.contains("LINE_ADD_FROM_DONOR"), "{synced}");
        assert!(!synced.contains(TS_A_DROP), "{synced}");
        assert!(synced.contains(FORM_ID), "{synced}");

        // Mismatched expected identity set fails closed.
        let mut bad_expected = expected;
        bad_expected.insert("99999999-9999-4999-8999-999999999999".into());
        assert!(sync_adopted_children(OWNER, &base_packed, &donor_packed, &bad_expected).is_err());
        Ok(())
    }
}
