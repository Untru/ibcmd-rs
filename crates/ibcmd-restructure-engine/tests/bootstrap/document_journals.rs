use super::*;
use ibcmd_restructure::service_cache::{CACHE_215D232C, CACHE_59274B8D, rows};
use ibcmd_restructure_engine::restructure::caches::{
    names_tables::NamesTables, type_index::TypeIndex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Multiple,
    Column,
    Indexed,
    AdditionalOrder,
    Empty,
    EmptyColumn,
    Composition,
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/DocumentJournals/CovTemplate.xml"));
    let mut xml = std::fs::read_to_string(fixture).unwrap();
    let reference = |name: &str| format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{name}</xr:Item>");
    if mode == Mode::Multiple {
        xml = xml.replace(
            "</RegisteredDocuments>",
            &format!(
                "{}</RegisteredDocuments>",
                reference("Document.CovTemplate")
            ),
        );
    }
    if mode == Mode::Empty {
        xml = xml.replace(&reference("Document.CovRecorder"), "");
    }
    if matches!(
        mode,
        Mode::Column | Mode::Indexed | Mode::AdditionalOrder | Mode::EmptyColumn
    ) {
        xml = xml.replace("Document.CovRecorder", "Document.CovTemplate");
        let indexing = match mode {
            Mode::Indexed => "Index",
            Mode::AdditionalOrder => "IndexWithAdditionalOrder",
            _ => "DontIndex",
        };
        let refs = if mode == Mode::EmptyColumn {
            String::new()
        } else {
            reference("Document.CovTemplate.Attribute.OwnText")
        };
        let column = format!(
            "<Column uuid=\"{}\"><Properties><Name>CovColumn</Name><Synonym/><Comment/><Indexing>{indexing}</Indexing><References>{refs}</References></Properties></Column>",
            Uuid::from_u128(0x93_0100)
        );
        xml = xml.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{column}</ChildObjects>"),
        );
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<DocumentJournal>CovTemplate</DocumentJournal></ChildObjects>",
        )
        .into_bytes();
    files.push((
        source.join("DocumentJournals/CovTemplate.xml"),
        Arc::new(xml.into_bytes()),
    ));
}

fn input(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            registry_cohort: Some(false),
            document_journals: Some(mode),
            sequences: (mode == Mode::Composition).then_some(sequences::Mode::Plain),
            ..Default::default()
        },
    )
}

#[test]
fn document_journal_first_publication_builds_complete_registration_and_columns() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mode in [
            Mode::Plain,
            Mode::Multiple,
            Mode::Column,
            Mode::Indexed,
            Mode::AdditionalOrder,
            Mode::Composition,
        ] {
            let input = input(profile, mode);
            let result = match plan(&input, &options) {
                Ok(p) => p,
                Err(e) => {
                    refused.push(format!("{profile:?}/{mode:?}: {e:#}"));
                    continue;
                }
            };
            let owner = descriptor_names(&input, "DocumentJournal").pop().unwrap();
            let number = result.names.number_of(&owner, "DocumentJournal").unwrap();
            let name = format!("_DocumentJournal{number}");
            let table = result
                .created_tables
                .iter()
                .find(|t| t.name == name)
                .unwrap();
            let expected = if matches!(mode, Mode::Indexed | Mode::AdditionalOrder) {
                3
            } else {
                2
            };
            assert_eq!(table.indexes.len(), expected);
            assert!(table.indexes.iter().all(|i| i.unique));
            assert!(result.initial_rows.iter().all(|g| g.table() != name));
            let cache = |key: &str| {
                inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == key)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let named = names
                .entries
                .iter()
                .find(|entry| entry.object == owner)
                .unwrap();
            assert_eq!(named.table.as_ref().unwrap().number, number);
            let types = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let entry = types
                .sections
                .iter()
                .flat_map(|s| &s.entries)
                .find(|item| item.object == owner)
                .unwrap();
            assert_eq!(
                entry.types.iter().map(|t| t.index).collect::<Vec<_>>(),
                [0, 1, 2]
            );
            assert!(String::from_utf8_lossy(&cache(CACHE_59274B8D)).contains(&owner));
            if matches!(mode, Mode::Column | Mode::Indexed | Mode::AdditionalOrder) {
                let id = Uuid::from_u128(0x93_0100).to_string();
                assert!(result.names.number_of(&id, "Fld").is_some());
                assert!(String::from_utf8_lossy(&cache(CACHE_215D232C)).contains(&id));
                assert_eq!(
                    result.names.number_of(&id, "ByField").is_some(),
                    mode != Mode::Column
                );
            }
        }
        for mode in [Mode::Empty, Mode::EmptyColumn] {
            assert!(plan(&input(profile, mode), &options).is_err());
        }
    }
    assert!(
        refused.is_empty(),
        "DocumentJournal valid controls refused: {refused:?}"
    );
}
