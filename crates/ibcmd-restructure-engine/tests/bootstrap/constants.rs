//! Initial Constant singleton values and FunctionalOption content bindings.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Bool,
    All,
    EmptyOptions,
    CatalogContent,
    MultiContent,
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
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    let mut children = String::new();
    let mut paths = if matches!(mode, Mode::All) {
        std::fs::read_dir(public.join("Constants"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect()
    } else {
        vec![public.join("Constants/CovFlag.xml")]
    };
    paths.sort();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        children.push_str(&format!("<Constant>{name}</Constant>"));
        files.push((
            source.join("Constants").join(path.file_name().unwrap()),
            Arc::new(std::fs::read(path).unwrap()),
        ));
    }
    let options: &[(&str, &str)] = match mode {
        Mode::EmptyOptions => &[
            ("CovTemplate_FO", ""),
            ("CovPrivilegedGetMode_false_FO", ""),
        ],
        Mode::CatalogContent => &[(
            "CovTemplate_FO",
            "<xr:Object>Catalog.CovTemplate</xr:Object>",
        )],
        Mode::MultiContent => &[
            (
                "CovTemplate_FO",
                "<xr:Object>Catalog.CovTemplate</xr:Object><xr:Object>Document.CovTemplate.Attribute.OwnText</xr:Object>",
            ),
            (
                "CovPrivilegedGetMode_false_FO",
                "<xr:Object>Catalog.CovTemplate.Attribute.OwnText</xr:Object><xr:Object>Catalog.CovTemplate</xr:Object>",
            ),
        ],
        _ => &[],
    };
    for (name, content) in options {
        let path = public.join(format!("FunctionalOptions/{name}.xml"));
        let mut xml = std::fs::read_to_string(path).unwrap();
        if !content.is_empty() {
            xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
        }
        files.push((
            source.join(format!("FunctionalOptions/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<FunctionalOption>{name}</FunctionalOption>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_constants_allocate_singleton_relations_and_seed_values() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, count) in [(Mode::Bool, 1), (Mode::All, 14)] {
            for mixed in [false, true] {
                let input = member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource {
                        constant_options: Some(mode),
                        ..Default::default()
                    },
                );
                let opts = BootstrapOptions {
                    profile,
                    ..options()
                };
                let result = match plan(&input, &opts) {
                    Ok(result) => result,
                    Err(error) => {
                        failures.push(format!("{profile:?}/{mode:?}/mixed={mixed}: {error:#}"));
                        continue;
                    }
                };
                let ids = descriptor_names(&input, "Constant");
                assert_eq!(ids.len(), count);
                for id in ids {
                    let number = result
                        .names
                        .number_of(&id, "Const")
                        .expect("constant table number");
                    assert_eq!(result.names.number_of(&id, "Fld"), Some(number + 1));
                    let name = format!("_Const{number}");
                    let table = result
                        .created_tables
                        .iter()
                        .find(|t| t.name == name)
                        .expect("constant physical table");
                    let group = result
                        .initial_rows
                        .iter()
                        .find(|g| g.table() == name)
                        .expect("constant singleton seed");
                    assert_eq!(group.rows().len(), 1);
                    group.validate(table).unwrap();
                }
                assert_eq!(
                    result
                        .initial_rows
                        .iter()
                        .filter(|g| g.table().starts_with("_Const"))
                        .count(),
                    count
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "initial constants refused: {}",
        failures.join("; ")
    );
}

#[test]
fn functional_option_initial_content_is_bound_to_registered_metadata() {
    use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, mixed, expected_count) in [
            (Mode::EmptyOptions, false, 0),
            (Mode::CatalogContent, true, 1),
            (Mode::MultiContent, true, 3),
        ] {
            let input = member_source_input(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                MemberSource {
                    constant_options: Some(mode),
                    own_attributes: mixed,
                    ..Default::default()
                },
            );
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let result = match plan(&input, &opts) {
                Ok(result) => result,
                Err(error) => {
                    failures.push(format!("{profile:?}/{mode:?}: {error:#}"));
                    continue;
                }
            };
            let row = result
                .params
                .iter()
                .find(|p| p.name == CACHE_CF8B5E0F)
                .unwrap();
            let plain = inflate(&row.bytes).unwrap();
            let parsed =
                ibcmd_metadata_model::metadata_model::brace::parse_row_strict(&plain).unwrap();
            let outer = parsed.as_list().unwrap();
            let body = outer[1].as_list().unwrap();
            assert_eq!(
                body[0].as_atom().unwrap().parse::<usize>().unwrap(),
                expected_count
            );
        }
    }
    assert!(
        failures.is_empty(),
        "initial functional option refused: {}",
        failures.join("; ")
    );
}
