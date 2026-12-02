use super::*;

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    all: bool,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/ExchangePlans"
    ));
    let mut paths = if all {
        std::fs::read_dir(&public)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>()
    } else {
        vec![public.join("CovTemplate.xml")]
    };
    paths.sort();
    let mut children = String::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        files.push((
            source.join("ExchangePlans").join(path.file_name().unwrap()),
            Arc::new(bytes),
        ));
        children.push_str(&format!("<ExchangePlan>{name}</ExchangePlan>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_exchange_plans_create_owned_node_relations_and_current_node_records() {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for all in [false, true] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    exchange_plans: Some(all),
                    own_attributes: true,
                    line_length: Some(5),
                    ..Default::default()
                },
            );
            let plan = match plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            ) {
                Ok(plan) => plan,
                Err(error) => {
                    refusals.push(format!("{profile:?}/all={all}: {error:#}"));
                    continue;
                }
            };
            let ids = descriptor_names(&input, "ExchangePlan");
            assert!(!ids.is_empty());
            for id in ids {
                let number = plan
                    .names
                    .number_of(&id, "Node")
                    .expect("exchange plan has a native Node number");
                let name = format!("_Node{number}");
                let table = plan
                    .created_tables
                    .iter()
                    .find(|table| table.name == name)
                    .expect("node relation");
                let group = plan
                    .initial_rows
                    .iter()
                    .find(|group| group.table() == name)
                    .expect("current node seed");
                group.validate(table).unwrap();
                assert_eq!(group.rows().len(), 1);
            }
        }
    }
    assert!(
        refusals.is_empty(),
        "exchange plan must be fully planned: {}",
        refusals.join("; ")
    );
}
