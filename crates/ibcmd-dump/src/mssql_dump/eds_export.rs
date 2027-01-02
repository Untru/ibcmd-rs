//! Targeted exporter for ExternalDataSource descriptors and their child files.
//!
//! The EDS writers use the owner chain, names and generated types collected
//! here. Keep only selected descriptors alive after the model plan consumes
//! the audited inputs.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::Context;
use ibcmd_ir::md_header::IndexedHeaders;
use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row};
use ibcmd_metadata_model::metadata_model::export::{
    ExportContext, NameIndex, ObjectNames, write_document,
};
use ibcmd_metadata_model::metadata_model::external_data_source;
use ibcmd_metadata_model::metadata_model::external_data_source_children;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;

use super::model_export::{DescriptorInput, DescriptorInputs};
use super::{
    ExtractedMetadataSourceXml, MetadataSourceExtractionDiagnostic, MetadataSourceFailureClass,
    MetadataTextRow, inflate_raw_deflate, metadata,
};

pub(crate) struct EdsExport<'a> {
    context: ExportContext,
    pub(super) eds_names: NameIndex,
    descriptors: HashMap<&'a str, EdsDescriptor<'a>>,
    #[cfg(test)]
    rows_reusing_headers: std::sync::atomic::AtomicUsize,
}

struct EdsDescriptor<'a> {
    kind: &'static str,
    text: &'a str,
    prepared: Option<PreparedEds>,
}

struct PreparedEds {
    stored: Option<Arc<[u8]>>,
    tree: Arc<Brace>,
    headers: IndexedHeaders,
}

impl<'a> EdsDescriptor<'a> {
    fn index(
        row: &'a MetadataTextRow,
        input: Option<&DescriptorInput>,
        tree: &Arc<Brace>,
        names: impl FnOnce() -> Option<(&'static str, ObjectNames)>,
    ) -> Option<(Self, ObjectNames)> {
        let ((kind, object), prepared) = if let Some(input) = input.filter(|input| input.selected) {
            let (names, headers) = IndexedHeaders::capture(names);
            let names = names?;
            let prepared = PreparedEds {
                stored: input.stored_for_tree(tree),
                tree: tree.clone(),
                headers,
            };
            (names, Some(prepared))
        } else {
            (names()?, None)
        };
        Some((
            Self {
                kind,
                text: &row.text,
                prepared,
            },
            object,
        ))
    }

    /// SQL fetches the output batch after indexing. Recompression is harmless,
    /// but a different descriptor invalidates the indexed owner graph.
    fn matches(&self, file_name: &str, stored: &[u8]) -> anyhow::Result<bool> {
        if let Some(original) = self.prepared.as_ref().and_then(|row| row.stored.as_deref()) {
            return Ok(original == stored
                || inflate_raw_deflate(original)? == inflate_raw_deflate(stored)?);
        }
        // Incremental exports and rewritten descriptors do not carry original
        // bytes. Compare the same representation that the audit indexed.
        let raw = inflate_raw_deflate(stored)?;
        let text = std::str::from_utf8(&raw)?.trim_start_matches('\u{feff}');
        let indexed = self.text.trim_start_matches('\u{feff}');
        Ok(text == indexed
            || metadata::normalized_metadata_text(file_name, text.to_owned()) == indexed)
    }
}

/// Exclude impossible roots before parsing. Candidates still pass the
/// complete model check, including the row identity.
fn root_tree(row: &MetadataTextRow, input: Option<&DescriptorInput>) -> Option<Arc<Brace>> {
    if let Some(code) = row.object_code
        && let Ok(eds) = ibcmd_schema::external_data_source::RECORD_CODE.parse::<u32>()
        && code != eds
    {
        return None;
    }
    // Scheduled jobs share the EDS record code. A valid root must contain
    // all three distinct collection classes, even when it has zero cubes
    // (external_data_source::admit_root). A kind hint alone can be stale.
    if row
        .kind
        .as_deref()
        .is_some_and(|kind| kind != ibcmd_schema::external_data_source::KIND)
        && !row
            .text
            .contains(ibcmd_format_schema::external_data_source::CUBE_CLASS)
    {
        return None;
    }
    metadata::descriptor_tree(&row.text, input).ok()
}

pub(super) fn build<'a>(
    rows: &'a [MetadataTextRow],
    version: &str,
    inputs: &DescriptorInputs,
) -> Option<EdsExport<'a>> {
    let by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut names = NameIndex::default();
    let mut descriptors = HashMap::new();
    let mut roots = Vec::new();
    for row in rows {
        // Only audited EDS roots need a retained tree. A shared code alone
        // must not populate the descriptor cache for every scheduled job.
        let input = if row.kind.as_deref() == Some(ibcmd_schema::external_data_source::KIND) {
            inputs.get(&row.file_name)
        } else {
            None
        };
        let Some(tree) = root_tree(row, input) else {
            continue;
        };
        let Some((descriptor, root)) = EdsDescriptor::index(row, input, &tree, || {
            let root = external_data_source::source_names_from_row(&tree, &row.file_name)?;
            Some((ibcmd_schema::external_data_source::KIND, root))
        }) else {
            continue;
        };
        names.add(&root);
        descriptors.insert(row.file_name.as_str(), descriptor);
        roots.push((tree, root.full_name));
    }
    if roots.is_empty() {
        return None;
    }
    let mut source_members = Vec::new();
    let mut add_child = |uuid: &str, owner: &str| {
        let row = *by_name.get(uuid)?;
        let input = inputs.get(uuid);
        let tree = metadata::descriptor_tree(&row.text, input).ok()?;
        let (descriptor, object) =
            EdsDescriptor::index(row, input, &tree, || child_names(&tree, uuid, owner))?;
        let kind = descriptor.kind;
        names.add(&object);
        descriptors.insert(row.file_name.as_str(), descriptor);
        if let Ok(members) =
            external_data_source_children::owned_source_members_from_row(kind, &tree)
            && !members.is_empty()
        {
            source_members.push((object.uuid, members));
        }
        Some((object.full_name, tree))
    };
    for (tree, root_full) in roots {
        let (cubes, tables) = external_data_source_children::root_children_from_row(&tree).ok()?;
        for uuid in tables {
            add_child(&uuid, &root_full)?;
        }
        for uuid in cubes {
            let (cube_full, cube) = add_child(&uuid, &root_full)?;
            let dimensions =
                external_data_source_children::dimension_table_refs_from_row(&cube).ok()?;
            for dimension in dimensions {
                add_child(&dimension, &cube_full)?;
            }
        }
    }
    // Index separately stored forms and templates after their owners so
    // owner-qualified EDS names retain precedence.
    for (uuid, members) in source_members {
        let Some(owner_full) = names.name(&uuid).map(str::to_string) else {
            continue;
        };
        for (tag, member) in members {
            if let Some(member_row) = by_name.get(member.as_str())
                && let Some(header) = member_row.header.as_ref()
            {
                names.add_named_child(format!("{owner_full}.{tag}.{}", header.name), member);
            }
        }
    }
    let eds_names = names.clone();
    // A reference from an EDS descriptor can name any configuration object
    // (a common form, a document in `BasedOn`). Those names are spelled
    // `Kind.Name`, and the EDS entries above keep their owner-qualified form
    // because they were inserted first.
    for row in rows {
        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            continue;
        };
        names.add_named_child(format!("{kind}.{}", header.name), header.uuid.clone());
    }
    Some(EdsExport {
        context: ExportContext {
            names,
            version: version.to_string(),
            compat: Compat(8, 3, 27),
        },
        eds_names,
        descriptors,
        #[cfg(test)]
        rows_reusing_headers: Default::default(),
    })
}

fn child_names(tree: &Brace, uuid: &str, owner: &str) -> Option<(&'static str, ObjectNames)> {
    let (kind, _) = external_data_source_children::family_from_row(tree, uuid)?;
    let object = external_data_source_children::owned_names(kind, tree, owner).ok()?;
    Some((kind, object))
}

type ExtractedEds = Result<ExtractedMetadataSourceXml, MetadataSourceExtractionDiagnostic>;

/// The dump can collect individual codec diagnostics, but a changed SQL row
/// invalidates the entire owner index, including the names in ConfigDumpInfo.
pub(super) fn extract_eds_row(
    export: Option<&EdsExport<'_>>,
    file_name: &str,
    bytes: &[u8],
) -> anyhow::Result<Option<ExtractedEds>> {
    let Some(export) = export else {
        return Ok(None);
    };
    let Some(descriptor) = export.descriptors.get(file_name) else {
        return Ok(None);
    };
    anyhow::ensure!(
        descriptor
            .matches(file_name, bytes)
            .with_context(|| format!("cannot verify indexed EDS descriptor {file_name}"))?,
        "EDS descriptor changed after indexing: {file_name}"
    );
    Ok(Some(export.render(file_name, descriptor).map_err(|_| {
        MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Unknown,
            ibcmd_schema::external_data_source::KIND,
            "eds_export_failed",
        )
    })))
}

impl EdsExport<'_> {
    /// The private index owns EDS paths. External type IDs and enum
    /// values in Type, FillValue and ChoiceParameters need the model's identities.
    pub(super) fn bind_configuration(&mut self, names: &NameIndex) {
        self.context.names.absorb(names.clone());
    }

    pub(super) fn overlay_version(&mut self, version: &str) {
        version.clone_into(&mut self.context.version);
    }

    pub(super) fn descriptor_path(&self, id: &str) -> Option<PathBuf> {
        path_from_full(self.descriptor_name(id)?)
    }

    pub(super) fn reference_name(&self, uuid: &str) -> Option<&str> {
        self.eds_names.name(uuid)
    }

    /// Unlike ConfigDumpInfo the object index handles forms, commands and
    /// templates separately, so it needs only the four descriptor families.
    pub(super) fn descriptor_name(&self, uuid: &str) -> Option<&str> {
        self.descriptors.get(uuid)?;
        self.reference_name(uuid)
    }

    /// Inventory reads the audited spelling, which may differ from the stored row.
    pub(super) fn prepared_tree(&self, row: &MetadataTextRow) -> Option<&Brace> {
        let descriptor = self.descriptors.get(row.file_name.as_str())?;
        if descriptor.text != row.text {
            return None;
        }
        Some(descriptor.prepared.as_ref()?.tree.as_ref())
    }

    /// The model still needs these rows for names and path collision checks.
    /// It need not prepare a second XML document for the ordinary writer.
    pub(super) fn take_rendering_from(&self, inputs: &mut DescriptorInputs) {
        for &id in self.descriptors.keys() {
            if let Some(input) = inputs.get_mut(id) {
                input.selected = false;
            }
        }
    }

    fn render(
        &self,
        file_name: &str,
        descriptor: &EdsDescriptor<'_>,
    ) -> anyhow::Result<ExtractedMetadataSourceXml> {
        let decode = |tree: &Brace| {
            if descriptor.kind == ibcmd_schema::external_data_source::KIND {
                external_data_source::decode(tree, &self.context.names)
            } else {
                external_data_source_children::decode_row(descriptor.kind, tree, &self.context)
            }
        };
        let element = if let Some(prepared) = &descriptor.prepared {
            let (element, _hits) = prepared.headers.reuse(|| decode(&prepared.tree));
            #[cfg(test)]
            self.rows_reusing_headers
                .fetch_add(usize::from(_hits > 0), std::sync::atomic::Ordering::Relaxed);
            element?
        } else {
            decode(&parse_row(descriptor.text.as_bytes())?)?
        };
        let full = self
            .context
            .names
            .name(file_name)
            .ok_or_else(|| anyhow::anyhow!("no EDS name for {file_name}"))?;
        let relative_path = path_from_full(full)
            .ok_or_else(|| anyhow::anyhow!("unexpected EDS full name {full}"))?;
        Ok(ExtractedMetadataSourceXml {
            relative_path,
            xml: write_document(&element, &self.context.version).into_bytes(),
        })
    }
}

fn path_from_full(full: &str) -> Option<PathBuf> {
    dir_from_full(full).map(|path| path.with_extension("xml"))
}

/// The owner directory an EDS full name stands for: the descriptor XML and
/// every child source (forms, templates, commands, modules, help) live there.
fn dir_from_full(full: &str) -> Option<PathBuf> {
    let parts = full.split('.').collect::<Vec<_>>();
    if parts.len() < 2 || parts.len() % 2 != 0 {
        return None;
    }
    let mut path = PathBuf::new();
    for pair in parts.chunks(2) {
        let folder = match pair[0] {
            "ExternalDataSource" => "ExternalDataSources",
            "Cube" => "Cubes",
            "Table" => "Tables",
            "DimensionTable" => "DimensionTables",
            _ => return None,
        };
        path.push(folder);
        path.push(pair[1]);
    }
    Some(path)
}

/// Source path readers share the EDS directories of exactly these rows.
/// A partial inventory can still name some owners without a complete XML index.
pub(super) struct SourceRows<'a> {
    pub(super) texts: &'a [MetadataTextRow],
    orphans: Option<&'a super::OrphanDescriptors>,
    dirs: OnceLock<BTreeMap<String, PathBuf>>,
    partial: OnceLock<BTreeMap<String, String>>,
}

impl<'a> SourceRows<'a> {
    pub(super) fn new(texts: &'a [MetadataTextRow], export: Option<&EdsExport<'_>>) -> Self {
        let dirs = export.map_or_else(OnceLock::new, |eds| {
            let paths = eds
                .descriptors
                .keys()
                .filter_map(|&id| Some((id.to_owned(), dir_from_full(eds.reference_name(id)?)?)))
                .collect::<BTreeMap<_, _>>();
            OnceLock::from(paths)
        });
        Self {
            texts,
            orphans: None,
            dirs,
            partial: OnceLock::new(),
        }
    }

    pub(super) fn with_orphans(mut self, orphans: &'a super::OrphanDescriptors) -> Self {
        self.orphans = Some(orphans);
        self
    }

    // A stale owner can still list a child that moved to a live owner.
    // Exclude it before deciding whether that child's parent is unique.
    pub(super) fn may_own(&self, row: &MetadataTextRow) -> bool {
        self.orphans
            .is_none_or(|orphans| !orphans.contains_row(&row.file_name))
    }

    // Form and template paths can request directories before object references.
    // Populate partial owners with audited inputs before that first lookup.
    pub(super) fn prepare_owner_index(&self, inputs: &DescriptorInputs) {
        if self.dirs.get().is_none() && !inputs.is_empty() {
            self.partial_names(inputs);
        }
    }

    pub(super) fn partial_names(&self, inputs: &DescriptorInputs) -> &BTreeMap<String, String> {
        self.partial.get_or_init(|| owner_names(self.texts, inputs))
    }

    /// The object index owns its references now. Later asset readers need only paths.
    pub(super) fn finish_owner_index(&mut self) {
        if self.partial.get().is_some() {
            self.owner_dirs();
            self.partial.take();
        }
    }

    pub(super) fn owner_dirs(&self) -> &BTreeMap<String, PathBuf> {
        self.dirs.get_or_init(|| {
            self.partial_names(&DescriptorInputs::default())
                .iter()
                .filter_map(|(uuid, full)| Some((uuid.clone(), dir_from_full(full)?)))
                .collect()
        })
    }
}

/// Owner full names of every EDS child, keyed by the child's row file name.
///
/// A reference to a cube, table or dimension table is spelled with its whole
/// chain (`ExternalDataSource.<root>.Cube.<cube>`), which the row's own kind
/// and name alone cannot produce.
pub(crate) fn owner_names(
    rows: &[MetadataTextRow],
    inputs: &DescriptorInputs,
) -> BTreeMap<String, String> {
    let by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut names = BTreeMap::new();
    for row in rows {
        let Some(tree) = root_tree(row, inputs.get(&row.file_name)) else {
            continue;
        };
        let Some(root) = external_data_source::source_names_from_row(&tree, &row.file_name) else {
            continue;
        };
        names.insert(row.file_name.clone(), root.full_name.clone());
        let Ok((cubes, tables)) = external_data_source_children::root_children_from_row(&tree)
        else {
            continue;
        };
        for uuid in tables {
            index_child(&mut names, &by_name, &uuid, &root.full_name, inputs);
        }
        for uuid in cubes {
            let Some((cube_full, cube)) =
                index_child(&mut names, &by_name, &uuid, &root.full_name, inputs)
            else {
                continue;
            };
            let Ok(dimensions) =
                external_data_source_children::dimension_table_refs_from_row(&cube)
            else {
                continue;
            };
            drop(cube);
            for dimension in dimensions {
                index_child(&mut names, &by_name, &dimension, &cube_full, inputs);
            }
        }
    }
    names
}

fn index_child(
    names: &mut BTreeMap<String, String>,
    by_name: &HashMap<&str, &MetadataTextRow>,
    uuid: &str,
    owner: &str,
    inputs: &DescriptorInputs,
) -> Option<(String, Arc<Brace>)> {
    let row = by_name.get(uuid)?;
    let tree = metadata::descriptor_tree(&row.text, inputs.get(uuid)).ok()?;
    let (_, object) = child_names(&tree, uuid, owner)?;
    names.insert(uuid.to_string(), object.full_name.clone());
    Some((object.full_name, tree))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const ROOT: &str = include_str!("../../../../tests/fixtures/eds-matrix/root.txt");
    const CUBE: &str = include_str!("../../../../tests/fixtures/eds-matrix/cube.txt");
    const TABLE: &str = include_str!("../../../../tests/fixtures/eds-matrix/table.txt");
    const DIMENSION: &str = include_str!("../../../../tests/fixtures/eds-matrix/dimension.txt");

    const CORPUS_ROOT: &str = include_str!("../../../../tests/fixtures/eds-corpus2/root.txt");
    const CORPUS_CUBE: &str = include_str!("../../../../tests/fixtures/eds-corpus2/cube.txt");
    const CORPUS_TABLE: &str = include_str!("../../../../tests/fixtures/eds-corpus2/table.txt");
    const CORPUS_DIMENSION: &str =
        include_str!("../../../../tests/fixtures/eds-corpus2/dimension.txt");

    fn row(file_name: &str, text: &str) -> MetadataTextRow {
        super::super::metadata::metadata_text_row_from_text(file_name, text.to_string())
            .unwrap_or_else(|| panic!("row {file_name} was not classified"))
    }

    fn stored_row(id: &str, text: &str) -> MetadataTextRow {
        let stored = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        metadata::metadata_text_row_from_blob(id, &stored).unwrap()
    }

    #[test]
    fn eds_root_discovery_skips_a_scheduled_job_with_the_same_record_code() {
        use ibcmd_format_schema::scheduled_job;
        use ibcmd_schema::external_data_source::RECORD_CODE;

        // The stored LoadRates job from writes_scheduled_job_schedule_to_source_layout.
        let id = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let module = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
        let text = format!(
            r#"{{1,{{2,{{3,{{1,0,{id}}},"LoadRates",{{1,"en","Load rates"}},"",0,0,00000000-0000-0000-0000-000000000000,0}},"","Load rates",1,1,{module},"LoadRates",3,10}},0}}"#
        );
        let job = stored_row(id, &text);
        assert_eq!(job.kind.as_deref(), Some(scheduled_job::KIND));
        assert_eq!(job.object_code, RECORD_CODE.parse::<u32>().ok());
        assert!(root_tree(&job, None).is_none());
    }

    fn audited_inputs(rows: &[MetadataTextRow]) -> DescriptorInputs {
        rows.iter()
            .map(|row| {
                let binary = ibcmd_module_blob::deflate_raw(row.text.as_bytes()).unwrap();
                let (_, input) =
                    metadata::audit_with_original(&row.file_name, binary.into(), true, true);
                (row.file_name.clone(), *input.unwrap())
            })
            .collect()
    }

    fn assert_case(directory: &str, rows: Vec<MetadataTextRow>, fixtures: &[(&str, &str, &str)]) {
        use super::super::{BinaryConfigRow, audit_for_model, config_row_from_binary};

        let stored = rows
            .into_iter()
            .map(|row| {
                let binary = ibcmd_module_blob::deflate_raw(row.text.as_bytes()).unwrap();
                config_row_from_binary(BinaryConfigRow {
                    file_name: row.file_name,
                    part_no: 0,
                    data_size: binary.len() as i64,
                    binary,
                })
            })
            .collect::<Vec<_>>();
        let (audit, mut inputs) = audit_for_model(&stored, true);
        let export = build(&audit.rows, "2.20", &inputs).expect("EDS index");
        export.take_rendering_from(&mut inputs);
        for row in &audit.rows {
            let input = &inputs[&row.file_name];
            assert!(!input.selected, "model must not prepare a second XML");
            let tree = input.normalized_tree(&row.text).unwrap().unwrap();
            let prepared = export.descriptors[row.file_name.as_str()]
                .prepared
                .as_ref()
                .unwrap();
            assert!(Arc::ptr_eq(&tree, &prepared.tree));
            assert!(Arc::ptr_eq(
                &input.stored_for_tree(&tree).unwrap(),
                prepared.stored.as_ref().unwrap()
            ));
        }
        drop(inputs);
        for (uuid, fixture, expected_path) in fixtures {
            let row = stored.iter().find(|row| row.file_name == *uuid).unwrap();
            let Some(result) =
                extract_eds_row(Some(&export), uuid, &row.binary_bytes().unwrap()).unwrap()
            else {
                panic!("{uuid} was not exported");
            };
            let out = result.unwrap();
            let expected = std::fs::read(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("tests/fixtures")
                    .join(directory)
                    .join(fixture),
            )
            .unwrap();
            assert_eq!(out.xml, expected, "{uuid} differs from the platform");
            assert_eq!(out.relative_path, PathBuf::from(expected_path), "{uuid}");
        }
        assert_eq!(
            export
                .rows_reusing_headers
                .load(std::sync::atomic::Ordering::Relaxed),
            fixtures.len()
        );
    }

    #[test]
    fn selected_cube_reuses_its_tree_only_for_the_same_content() {
        use flate2::{Compression, read::DeflateEncoder};
        use std::io::Read;

        let cube = "959bb0a7-39af-49f7-97cd-b9702bcf6cf0";
        let rows = [
            row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            row(cube, CUBE),
            row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ];
        let mut inputs = audited_inputs(&rows);
        for (id, input) in &mut inputs {
            input.selected = id == cube;
        }
        let export = build(&rows, "2.20", &inputs).unwrap();
        assert_eq!(
            export
                .descriptors
                .values()
                .filter(|row| row.prepared.is_some())
                .count(),
            1
        );
        let original = ibcmd_module_blob::deflate_raw(CUBE.as_bytes()).unwrap();
        drop(inputs);
        let xml = extract_eds_row(Some(&export), cube, &original)
            .unwrap()
            .unwrap()
            .unwrap()
            .xml;
        let mut repacked = Vec::new();
        DeflateEncoder::new(CUBE.as_bytes(), Compression::none())
            .read_to_end(&mut repacked)
            .unwrap();
        assert_ne!(repacked, original);
        assert_eq!(
            extract_eds_row(Some(&export), cube, &repacked)
                .unwrap()
                .unwrap()
                .unwrap()
                .xml,
            xml
        );
        let changed = CUBE.replace("Куб1", "Renamed");
        let changed = ibcmd_module_blob::deflate_raw(changed.as_bytes()).unwrap();
        for bytes in [changed.as_slice(), b"invalid"] {
            let result = extract_eds_row(Some(&export), cube, bytes);
            let error = result.err().expect("a stale index must abort the dump");
            assert!(error.to_string().contains(cube));
        }
    }

    #[test]
    fn source_function_uses_configuration_types_without_replacing_source_names() {
        let root = ROOT.replace(
            r#"{"S",10,1}"#,
            r##"{"#",11111111-1111-4111-8111-111111111111}"##,
        );
        let rows = [
            stored_row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", &root),
            stored_row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            stored_row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", CUBE),
            stored_row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ];
        let mut export = build(&rows, "2.20", &audited_inputs(&rows)).unwrap();
        let id = rows[0].file_name.as_str();
        let original = export.reference_name(id).unwrap().to_owned();
        let mut names = NameIndex::default();
        names.insert_type("11111111-1111-4111-8111-111111111111", "CatalogRef.Demo");
        names.add_named_child("Catalog.Other", id);
        names.add_named_child(
            "Enum.State.EnumValue.Open",
            "22222222-2222-4222-8222-222222222222",
        );
        export.bind_configuration(&names);
        assert_eq!(export.context.names.name(id), Some(original.as_str()));
        assert_eq!(
            export
                .context
                .names
                .name("22222222-2222-4222-8222-222222222222"),
            Some("Enum.State.EnumValue.Open")
        );
        for version in ["2.21", "2.20"] {
            export.overlay_version(version);
            let decoded = export.render(id, &export.descriptors[id]).unwrap();
            let xml = String::from_utf8(decoded.xml).unwrap();
            assert!(xml.contains(&format!(r#"version="{version}""#)));
            assert!(xml.contains("<v8:Type>cfg:CatalogRef.Demo</v8:Type>"));
        }
    }

    #[test]
    fn source_paths_reuse_indexed_eds_directories_and_keep_partial_owners() {
        use super::super::{build_body_owner_source_index_for_rows, build_form_refs_for_rows};
        use ibcmd_schema::external_data_source_children::TABLE_FORMS_COLLECTION;

        const FORM: &str = "11111111-1111-4111-8111-111111111111";
        let table = TABLE.replace(
            &format!("{{{TABLE_FORMS_COLLECTION},0}}"),
            &format!("{{{TABLE_FORMS_COLLECTION},1,{FORM}}}"),
        );
        let header = format!(r#"{{1,{{0,0,{FORM}}},"Edit",{{0}},"",0,0}}"#);
        let form = format!("{{1,{{14,{header},0,1,{{0}},0}},0}}");
        let rows = [
            stored_row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            stored_row("87f7ae12-3120-4257-92a1-11beacd7b790", &table),
            stored_row(FORM, &form),
            stored_row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", CUBE),
            stored_row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ];
        let directory = PathBuf::from("ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1");
        for version in ["2.20", "2.21"] {
            for (texts, complete) in [(&rows[..], true), (&rows[..3], false)] {
                let export = build(texts, version, &audited_inputs(texts));
                assert_eq!(export.is_some(), complete);
                let sources = SourceRows::new(texts, export.as_ref());
                assert_eq!(sources.dirs.get().is_some(), complete);
                let forms = build_form_refs_for_rows(&sources);
                assert_eq!(forms[FORM].relative_path, directory.join("Forms/Edit.xml"));
                let dirs = sources.dirs.get().expect("shared form owner paths");
                let owners = build_body_owner_source_index_for_rows(&sources, &BTreeMap::new());
                assert_eq!(owners[&rows[1].file_name].object_path, directory);
                assert_eq!(dirs.len(), if complete { 4 } else { 2 });
            }
        }
    }

    #[test]
    fn partial_owners_follow_the_current_cube_dimension_list() {
        use ibcmd_schema::external_data_source_children::CUBE_DIMENSION_TABLES_COLLECTION;

        const CUBE_ID: &str = "959bb0a7-39af-49f7-97cd-b9702bcf6cf0";
        const DIM_ID: &str = "79581bb0-b72d-43bb-b988-8f45c602139a";
        // The missing table prevents a full export, but the cube chain is intact.
        let mut rows = [
            stored_row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            stored_row(CUBE_ID, CUBE),
            stored_row(DIM_ID, DIMENSION),
        ];
        let inputs = audited_inputs(&rows);
        assert!(build(&rows, "2.20", &inputs).is_none());
        let by_name = rows.iter().map(|r| (r.file_name.as_str(), r)).collect();
        let (_, cube) = index_child(
            &mut BTreeMap::new(),
            &by_name,
            CUBE_ID,
            "ExternalDataSource.ВнешнийИсточникДанных1",
            &inputs,
        )
        .unwrap();
        let original = inputs[CUBE_ID]
            .normalized_tree(&rows[1].text)
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&cube, &original));
        let references = |sources: &SourceRows<'_>| {
            super::super::build_metadata_object_reference_indexes_with_children(
                sources,
                &super::super::child_references_by_row(sources.texts),
                &inputs,
                None,
            )
            .references
        };
        let mut sources = SourceRows::new(&rows, None);
        sources.prepare_owner_index(&inputs);
        let cube_dir = PathBuf::from("ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1");
        assert_eq!(
            sources.owner_dirs()[DIM_ID],
            cube_dir.join("DimensionTables/ТаблицаИзмерения1")
        );

        let names = sources.partial.get().expect("paths indexed partial owners");
        let indexed = references(&sources);
        assert_eq!(
            indexed[DIM_ID],
            "ExternalDataSource.ВнешнийИсточникДанных1.Cube.Куб1.DimensionTable.ТаблицаИзмерения1"
        );
        assert!(std::ptr::eq(names, sources.partial_names(&inputs)));
        sources.finish_owner_index();
        assert!(sources.partial.get().is_none());
        assert!(sources.owner_dirs().contains_key(DIM_ID));

        let list = format!("{{{CUBE_DIMENSION_TABLES_COLLECTION},1,{DIM_ID}}}");
        rows[1].text = CUBE.replace(&list, &format!("{{{CUBE_DIMENSION_TABLES_COLLECTION},0}}"));
        let mut sources = SourceRows::new(&rows, None);
        let changed = references(&sources);
        assert_eq!(changed[CUBE_ID], indexed[CUBE_ID]);
        assert_eq!(changed[DIM_ID], "DimensionTable.ТаблицаИзмерения1");
        assert!(sources.partial.get().is_some());
        sources.finish_owner_index();
        assert!(sources.partial.get().is_none());
        assert!(sources.dirs.get().is_some());
        assert_eq!(sources.owner_dirs()[CUBE_ID], cube_dir);
        assert!(!sources.owner_dirs().contains_key(DIM_ID));

        rows[1].text = CUBE.replace(
            &list,
            &format!("{{{CUBE_DIMENSION_TABLES_COLLECTION},2,{DIM_ID}}}"),
        );
        assert!(!owner_names(&rows, &inputs).contains_key(DIM_ID));
    }

    #[test]
    fn owner_names_carry_the_whole_external_data_source_chain() {
        let rows = [
            ("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            ("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", CUBE),
            ("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            ("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ]
        .map(|(id, text)| stored_row(id, text));
        let export = build(&rows, "2.20", &DescriptorInputs::default()).unwrap();
        let names = owner_names(&rows, &DescriptorInputs::default());
        let full = super::super::build_metadata_object_reference_indexes_with_children(
            &SourceRows::new(&rows, Some(&export)),
            &super::super::child_references_by_row(&rows),
            &DescriptorInputs::default(),
            Some(&export),
        );
        for row in &rows {
            assert_eq!(
                full.references.get(&row.file_name),
                Some(&names[&row.file_name])
            );
            assert_eq!(
                export.descriptor_name(&row.file_name),
                Some(names[&row.file_name].as_str())
            );
        }
        let partial = &rows[..3];
        assert!(build(partial, "2.20", &DescriptorInputs::default()).is_none());
        let indexes = super::super::build_metadata_object_reference_indexes_from_texts(partial);
        for child in &partial[1..] {
            assert_eq!(
                indexes.references.get(&child.file_name),
                Some(&names[&child.file_name])
            );
        }
        assert_eq!(
            names
                .get("959bb0a7-39af-49f7-97cd-b9702bcf6cf0")
                .map(String::as_str),
            Some("ExternalDataSource.ВнешнийИсточникДанных1.Cube.Куб1")
        );
        assert_eq!(
            names
                .get("87f7ae12-3120-4257-92a1-11beacd7b790")
                .map(String::as_str),
            Some("ExternalDataSource.ВнешнийИсточникДанных1.Table.Таблица1")
        );
        assert_eq!(
            names
                .get("79581bb0-b72d-43bb-b988-8f45c602139a")
                .map(String::as_str),
            Some(
                "ExternalDataSource.ВнешнийИсточникДанных1.Cube.Куб1.DimensionTable.ТаблицаИзмерения1"
            )
        );
    }

    /// A cube that carries forms, templates or commands keeps its owner chain:
    /// those collections name separate descriptor rows, so their being non-empty
    /// is not content this row fails to render.
    #[test]
    fn nonempty_forms_collection_does_not_hide_the_owner_chain() {
        let cube = CUBE.replace(
            "{3448e506-5add-4fce-a604-7305466b2d8e,0}",
            "{3448e506-5add-4fce-a604-7305466b2d8e,1,11111111-1111-4111-8111-111111111111}",
        );
        assert_ne!(cube, CUBE, "the forms collection spelling moved");
        let rows = vec![
            row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", &cube),
            row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ];
        let names = owner_names(&rows, &DescriptorInputs::default());
        assert_eq!(
            names
                .get("959bb0a7-39af-49f7-97cd-b9702bcf6cf0")
                .map(String::as_str),
            Some("ExternalDataSource.ВнешнийИсточникДанных1.Cube.Куб1")
        );
        assert!(build(&rows, "2.20", &DescriptorInputs::default()).is_some());
    }

    #[test]
    fn cube_members_follow_the_current_descriptor_when_audited_text_changes() {
        use ibcmd_schema::external_data_source_children::CUBE_FORMS_COLLECTION;

        const FORM: &str = "11111111-1111-4111-8111-111111111111";
        let header = format!(r#"{{1,{{0,0,{FORM}}},"Edit",{{0}},"",0,0}}"#);
        let form = format!("{{1,{{14,{header},0,1,{{0}},0}},0}}");
        let cube = CUBE.trim_start_matches('\u{feff}');
        let with_form = cube.replace(
            &format!("{{{CUBE_FORMS_COLLECTION},0}}"),
            &format!("{{{CUBE_FORMS_COLLECTION},1,{FORM}}}"),
        );
        let mut rows = vec![
            row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", &with_form),
            row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
            row(FORM, &form),
        ];
        let inputs = audited_inputs(&rows);
        let export = build(&rows, "2.20", &inputs).unwrap();
        assert_eq!(
            export.reference_name(FORM),
            Some("ExternalDataSource.ВнешнийИсточникДанных1.Cube.Куб1.Form.Edit")
        );
        assert_eq!(export.descriptor_name(FORM), None);
        rows[1].text = cube.to_string();
        let changed = build(&rows, "2.20", &inputs).unwrap();
        assert_eq!(changed.reference_name(FORM), None);
        let current = ibcmd_module_blob::deflate_raw(cube.as_bytes()).unwrap();
        let previous = ibcmd_module_blob::deflate_raw(with_form.as_bytes()).unwrap();
        let id = &rows[1].file_name;
        assert!(
            extract_eds_row(Some(&changed), id, &current)
                .unwrap()
                .unwrap()
                .is_ok()
        );
        assert!(extract_eds_row(Some(&changed), id, &previous).is_err());
    }

    #[test]
    fn matrix_eds_tree_is_byte_exact_and_nested() {
        assert_case(
            "eds-matrix",
            vec![
                row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
                row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", CUBE),
                row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
                row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
            ],
            &[
                (
                    "35f0f3eb-6bc6-455e-8200-2a8c1664122b",
                    "root.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1.xml",
                ),
                (
                    "959bb0a7-39af-49f7-97cd-b9702bcf6cf0",
                    "cube.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1.xml",
                ),
                (
                    "87f7ae12-3120-4257-92a1-11beacd7b790",
                    "table.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1.xml",
                ),
                (
                    "79581bb0-b72d-43bb-b988-8f45c602139a",
                    "dimension.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1/DimensionTables/ТаблицаИзмерения1.xml",
                ),
            ],
        );
    }

    #[test]
    fn stepwise_corpus_is_byte_exact_and_nested() {
        assert_case(
            "eds-corpus2",
            vec![
                row("7a9885f0-eba3-4020-b10e-4f2784b179cb", CORPUS_ROOT),
                row("2a643a64-766d-4f18-a3a6-718bee907cef", CORPUS_CUBE),
                row("ef3f4e83-a764-4ae6-9877-d962e074dcf0", CORPUS_TABLE),
                row("59945b31-4421-4845-b868-8eefd291dc8c", CORPUS_DIMENSION),
            ],
            &[
                (
                    "7a9885f0-eba3-4020-b10e-4f2784b179cb",
                    "root.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1.xml",
                ),
                (
                    "2a643a64-766d-4f18-a3a6-718bee907cef",
                    "cube.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1.xml",
                ),
                (
                    "ef3f4e83-a764-4ae6-9877-d962e074dcf0",
                    "table.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1.xml",
                ),
                (
                    "59945b31-4421-4845-b868-8eefd291dc8c",
                    "dimension.xml",
                    "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1/DimensionTables/ТаблицаИзмерения1.xml",
                ),
            ],
        );
    }
}
