//! Targeted exporter for ExternalDataSource descriptors and their child files.
//!
//! The legacy descriptor path has no owner chain for EDS children, and the
//! model exporter is not part of `cf export`. This index carries only the EDS
//! names and generated types the child writers need; every other kind keeps
//! its existing path.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

use ibcmd_metadata_model::metadata_model::brace::parse_row;
use ibcmd_metadata_model::metadata_model::export::{ExportContext, NameIndex, write_document};
use ibcmd_metadata_model::metadata_model::external_data_source;
use ibcmd_metadata_model::metadata_model::external_data_source_children;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;

use super::{ExtractedMetadataSourceXml, MetadataTextRow};

pub(crate) struct EdsExport {
    names: NameIndex,
    eds_names: NameIndex,
    kinds: HashMap<String, &'static str>,
    version: String,
}

pub(crate) fn build(rows: &[MetadataTextRow], version: &str) -> Option<EdsExport> {
    let by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<HashMap<_, _>>();
    let mut names = NameIndex::default();
    let mut kinds = HashMap::new();
    let mut roots = Vec::new();
    for row in rows {
        if external_data_source::source_family(&row.text, &row.file_name).is_none() {
            continue;
        }
        let tree = parse_row(row.text.as_bytes()).ok()?;
        let root = external_data_source::names(&tree).ok()?;
        names.add(&root);
        kinds.insert(row.file_name.clone(), "ExternalDataSource");
        roots.push((row.file_name.clone(), root.full_name));
    }
    if roots.is_empty() {
        return None;
    }
    for (file_name, root_full) in &roots {
        let text = &by_name.get(file_name.as_str())?.text;
        let (cubes, tables) = external_data_source_children::root_children(text).ok()?;
        for uuid in tables {
            add_child(&mut names, &mut kinds, &by_name, &uuid, root_full)?;
        }
        for uuid in cubes {
            let (_, cube_full) = add_child(&mut names, &mut kinds, &by_name, &uuid, root_full)?;
            let cube_text = &by_name.get(uuid.as_str())?.text;
            let dimensions = external_data_source_children::dimension_table_refs(cube_text).ok()?;
            for dimension in dimensions {
                add_child(&mut names, &mut kinds, &by_name, &dimension, &cube_full)?;
            }
        }
    }
    // Forms, templates and commands of an EDS child are descriptor rows of
    // their own; the child's XML references them by full name, so it needs
    // their names even though it does not render them inline.
    for (uuid, kind) in &kinds {
        let Some(row) = by_name.get(uuid.as_str()) else {
            continue;
        };
        let Some(owner_full) = names.name(uuid).map(str::to_string) else {
            continue;
        };
        let Ok(members) = external_data_source_children::owned_source_members(kind, &row.text)
        else {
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

fn add_child(
    names: &mut NameIndex,
    kinds: &mut HashMap<String, &'static str>,
    by_name: &HashMap<&str, &MetadataTextRow>,
    uuid: &str,
    owner: &str,
) -> Option<(String, String)> {
    let row = by_name.get(uuid)?;
    let (kind, _) = external_data_source_children::family(&row.text, uuid)?;
    let tree = parse_row(row.text.as_bytes()).ok()?;
    let object = external_data_source_children::owned_names(kind, &tree, owner).ok()?;
    names.add(&object);
    kinds.insert(uuid.to_string(), kind);
    Some((kind.to_string(), object.full_name))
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

/// Reconstruct the owner-qualified member identity from a path established
/// by the EDS owner graph. Only declared EDS hierarchies are accepted.
pub(super) fn owned_member_reference(path: &Path, member_kind: &str) -> Option<(String, String)> {
    use ibcmd_metadata_model::metadata_model::index::kind_of_collection;
    use ibcmd_schema::external_data_source_children as eds;

    if !matches!(member_kind, eds::FORM_KIND | eds::TEMPLATE_KIND)
        || !super::source_assets::is_xml_path(path)
    {
        return None;
    }
    let member_name = path.file_stem()?.to_str()?;
    let member_dir = path.parent()?;
    if kind_of_collection(member_dir.file_name()?.to_str()?) != Some(member_kind) {
        return None;
    }
    let parts = member_dir
        .parent()?
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let [root_folder, root_name, child_folder, child_name, tail @ ..] = parts.as_slice() else {
        return None;
    };
    let root_kind = kind_of_collection(root_folder)?;
    let child_kind = kind_of_collection(child_folder)?;
    let valid_name = |name: &str| !name.is_empty() && !name.contains('.');
    if root_kind != ibcmd_schema::external_data_source::KIND
        || !matches!(child_kind, eds::TABLE_KIND | eds::CUBE_KIND)
        || ![root_name, child_name, &member_name]
            .into_iter()
            .all(|name| valid_name(name))
    {
        return None;
    }
    let mut owner = format!("{root_kind}.{root_name}.{child_kind}.{child_name}");
    if let [dimension_folder, dimension_name] = tail {
        if child_kind != eds::CUBE_KIND
            || kind_of_collection(dimension_folder) != Some(eds::DIMENSION_TABLE_KIND)
            || !valid_name(dimension_name)
        {
            return None;
        }
        owner.push_str(&format!(".{}.{dimension_name}", eds::DIMENSION_TABLE_KIND));
    } else if !tail.is_empty() {
        return None;
    }
    let reference = format!("{owner}.{member_kind}.{member_name}");
    Some((owner, reference))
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
        if external_data_source::source_family(&row.text, &row.file_name).is_none() {
            continue;
        }
        let Ok(tree) = parse_row(row.text.as_bytes()) else {
            continue;
        };
        let Ok(root) = external_data_source::names(&tree) else {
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
    let (kind, _) = external_data_source_children::family(&row.text, uuid)?;
    let tree = parse_row(row.text.as_bytes()).ok()?;
    let object = external_data_source_children::owned_names(kind, &tree, owner).ok()?;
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

    #[test]
    fn owned_member_reference_retains_exact_eds_hierarchy() {
        use ibcmd_schema::external_data_source_children as eds;
        for (path, kind, owner, reference) in [
            (
                "ExternalDataSources/Root/Tables/Rows/Forms/Edit.xml",
                eds::FORM_KIND,
                "ExternalDataSource.Root.Table.Rows",
                "ExternalDataSource.Root.Table.Rows.Form.Edit",
            ),
            (
                "ExternalDataSources/Root/Cubes/Stats/Forms/View.xml",
                eds::FORM_KIND,
                "ExternalDataSource.Root.Cube.Stats",
                "ExternalDataSource.Root.Cube.Stats.Form.View",
            ),
            (
                "ExternalDataSources/Root/Cubes/Stats/DimensionTables/Countries/Templates/Print.xml",
                eds::TEMPLATE_KIND,
                "ExternalDataSource.Root.Cube.Stats.DimensionTable.Countries",
                "ExternalDataSource.Root.Cube.Stats.DimensionTable.Countries.Template.Print",
            ),
        ] {
            assert_eq!(
                owned_member_reference(Path::new(path), kind),
                Some((owner.to_owned(), reference.to_owned()))
            );
        }
        for path in [
            "ExternalDataSources/Root/Forms/Edit.xml",
            "ExternalDataSources/Root/Tables/Rows/DimensionTables/Invalid/Forms/Edit.xml",
            "ExternalDataSources/Root/Cubes/Stats/Tables/Invalid/Forms/Edit.xml",
            "ExternalDataSources/Root/Cubes/Stats/Templates/Edit.xml",
            "Catalogs/Root/Tables/Rows/Forms/Edit.xml",
            "ExternalDataSources/Root/Tables/Rows/Forms/Not.xml.bin",
            "ExternalDataSources/Root/Tables/Rows/Forms/Bad.Name.xml",
        ] {
            assert_eq!(
                owned_member_reference(Path::new(path), eds::FORM_KIND),
                None,
                "{path}"
            );
        }
    }

    fn assert_case(directory: &str, rows: Vec<MetadataTextRow>, fixtures: &[(&str, &str, &str)]) {
        let export = build(&rows, "2.20").expect("EDS index");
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
        assert!(build(&rows, "2.20").is_some());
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
