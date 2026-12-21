//! Targeted exporter for ExternalDataSource descriptors and their child files.
//!
//! The legacy descriptor path has no owner chain for EDS children, and the
//! model exporter is not part of `cf export`. This index carries only the EDS
//! names and generated types the child writers need; every other kind keeps
//! its existing path.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row};
use ibcmd_metadata_model::metadata_model::export::{
    ExportContext, NameIndex, ObjectNames, write_document,
};
use ibcmd_metadata_model::metadata_model::external_data_source;
use ibcmd_metadata_model::metadata_model::external_data_source_children;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;

use super::model_export::DescriptorInputs;
use super::{ExtractedMetadataSourceXml, MetadataTextRow, metadata};

pub(crate) struct EdsExport {
    names: NameIndex,
    eds_names: NameIndex,
    kinds: HashMap<String, &'static str>,
    version: String,
}

/// A different known record code cannot be an EDS root. For a shared or
/// unknown code keep the complete model check, including the row identity.
fn root_names(row: &MetadataTextRow, inputs: Option<&DescriptorInputs>) -> Option<ObjectNames> {
    if let Some(code) = row.object_code
        && let Ok(eds) = ibcmd_schema::external_data_source::RECORD_CODE.parse::<u32>()
        && code != eds
    {
        return None;
    }
    // Only audited EDS roots need a retained tree. A shared code alone
    // must not populate the descriptor cache for every scheduled job.
    if row.kind.as_deref() == Some(ibcmd_schema::external_data_source::KIND)
        && let Some(input) = inputs.and_then(|inputs| inputs.get(&row.file_name))
        && let Some(tree) = input.normalized_tree(&row.text)
    {
        return external_data_source::source_names_from_row(tree.ok()?.as_ref(), &row.file_name);
    }
    external_data_source::source_names(&row.text, &row.file_name)
}

pub(super) fn build(
    rows: &[MetadataTextRow],
    version: &str,
    inputs: &DescriptorInputs,
) -> Option<EdsExport> {
    let by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut names = NameIndex::default();
    let mut kinds = HashMap::new();
    let mut roots = Vec::new();
    for row in rows {
        let Some(root) = root_names(row, Some(inputs)) else {
            continue;
        };
        names.add(&root);
        kinds.insert(row.file_name.clone(), "ExternalDataSource");
        roots.push((row.file_name.clone(), root.full_name));
    }
    if roots.is_empty() {
        return None;
    }
    let mut source_members = Vec::new();
    let mut add_child = |uuid: &str, owner: &str| {
        let row = by_name.get(uuid)?;
        let tree = metadata::descriptor_tree(&row.text, inputs.get(uuid)).ok()?;
        let (kind, object) = child_names(&tree, uuid, owner)?;
        names.add(&object);
        kinds.insert(uuid.to_string(), kind);
        if let Ok(members) =
            external_data_source_children::owned_source_members_from_row(kind, &tree)
            && !members.is_empty()
        {
            source_members.push((object.uuid, members));
        }
        Some((object.full_name, tree))
    };
    for (file_name, root_full) in &roots {
        let row = by_name.get(file_name.as_str())?;
        let tree = metadata::descriptor_tree(&row.text, inputs.get(file_name)).ok()?;
        let (cubes, tables) = external_data_source_children::root_children_from_row(&tree).ok()?;
        for uuid in tables {
            add_child(&uuid, root_full)?;
        }
        for uuid in cubes {
            let (cube_full, cube) = add_child(&uuid, root_full)?;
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
        names,
        eds_names,
        kinds,
        version: version.to_string(),
    })
}

fn child_names(tree: &Brace, uuid: &str, owner: &str) -> Option<(&'static str, ObjectNames)> {
    let (kind, _) = external_data_source_children::family_from_row(tree, uuid)?;
    let object = external_data_source_children::owned_names(kind, tree, owner).ok()?;
    Some((kind, object))
}

impl EdsExport {
    pub(super) fn reference_name(&self, uuid: &str) -> Option<&str> {
        self.eds_names.name(uuid)
    }

    pub(crate) fn export_row(
        &self,
        file_name: &str,
        row: &MetadataTextRow,
    ) -> Option<Result<ExtractedMetadataSourceXml, String>> {
        let kind = *self.kinds.get(file_name)?;
        let tree = match parse_row(row.text.as_bytes()) {
            Ok(tree) => tree,
            Err(error) => return Some(Err(format!("{error:#}"))),
        };
        let context = ExportContext {
            names: self.names.clone(),
            version: self.version.clone(),
            compat: Compat(8, 3, 27),
        };
        let element = if kind == "ExternalDataSource" {
            external_data_source::decode(&tree, &self.names)
        } else {
            external_data_source_children::decode_row(kind, &tree, &context)
        };
        Some(match element {
            Ok(element) => {
                let xml = write_document(&element, &self.version);
                let full = match self.names.name(file_name) {
                    Some(full) => full,
                    None => return Some(Err(format!("no EDS name for {file_name}"))),
                };
                match path_from_full(full) {
                    Some(relative_path) => Ok(ExtractedMetadataSourceXml {
                        relative_path,
                        xml: xml.into_bytes(),
                    }),
                    None => Err(format!("unexpected EDS full name {full}")),
                }
            }
            Err(error) => Err(format!("{error:#}")),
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

/// Owner directories of every EDS child, keyed by the child's row file name.
///
/// The native tree nests cubes and tables under their external data source and
/// dimension tables under their cube; forms, templates, commands and modules
/// of those children hang off the same directory. Readers that build a child
/// source path from the row's own folder have no owner chain, so they consult
/// this map instead of writing the child at the top level.
pub(crate) fn owner_dirs(rows: &[MetadataTextRow]) -> BTreeMap<String, PathBuf> {
    owner_names(rows)
        .into_iter()
        .filter_map(|(uuid, full)| Some((uuid, dir_from_full(&full)?)))
        .collect()
}

/// Owner full names of every EDS child, keyed by the child's row file name.
///
/// A reference to a cube, table or dimension table is spelled with its whole
/// chain (`ExternalDataSource.<root>.Cube.<cube>`), which the row's own kind
/// and name alone cannot produce.
pub(crate) fn owner_names(rows: &[MetadataTextRow]) -> BTreeMap<String, String> {
    let by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut names = BTreeMap::new();
    for row in rows {
        let Some(root) = root_names(row, None) else {
            continue;
        };
        names.insert(row.file_name.clone(), root.full_name.clone());
        let Ok((cubes, tables)) = external_data_source_children::root_children(&row.text) else {
            continue;
        };
        for uuid in tables {
            child_full_name(&mut names, &by_name, &uuid, &root.full_name);
        }
        for uuid in cubes {
            let Some(cube_full) = child_full_name(&mut names, &by_name, &uuid, &root.full_name)
            else {
                continue;
            };
            let Some(cube_row) = by_name.get(uuid.as_str()) else {
                continue;
            };
            let Ok(dimensions) =
                external_data_source_children::dimension_table_refs(&cube_row.text)
            else {
                continue;
            };
            for dimension in dimensions {
                child_full_name(&mut names, &by_name, &dimension, &cube_full);
            }
        }
    }
    names
}

fn child_full_name(
    names: &mut BTreeMap<String, String>,
    by_name: &HashMap<&str, &MetadataTextRow>,
    uuid: &str,
    owner: &str,
) -> Option<String> {
    let row = by_name.get(uuid)?;
    let tree = parse_row(row.text.as_bytes()).ok()?;
    let (_, object) = child_names(&tree, uuid, owner)?;
    names.insert(uuid.to_string(), object.full_name.clone());
    Some(object.full_name)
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
        let inputs = audited_inputs(&rows);
        let export = build(&rows, "2.20", &inputs).expect("EDS index");
        for (uuid, fixture, expected_path) in fixtures {
            let row = rows.iter().find(|row| row.file_name == *uuid).unwrap();
            let out = export
                .export_row(uuid, row)
                .unwrap_or_else(|| panic!("{uuid} was not exported"))
                .unwrap_or_else(|error| panic!("{uuid}: {error}"));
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
    }

    #[test]
    fn owner_names_carry_the_whole_external_data_source_chain() {
        let rows = vec![
            row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", ROOT),
            row("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", CUBE),
            row("87f7ae12-3120-4257-92a1-11beacd7b790", TABLE),
            row("79581bb0-b72d-43bb-b988-8f45c602139a", DIMENSION),
        ];
        let names = owner_names(&rows);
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
        let names = owner_names(&rows);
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
        rows[1].text = cube.to_string();
        let changed = build(&rows, "2.20", &inputs).unwrap();
        assert_eq!(changed.reference_name(FORM), None);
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
