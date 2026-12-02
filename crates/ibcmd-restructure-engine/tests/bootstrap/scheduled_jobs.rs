//! First publication of independently generated public scheduled jobs.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Ordinary,
    Predefined,
    All,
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
    let module = "CommonModules/CovHandlers.xml";
    let mut children = String::new();
    if !files.iter().any(|(path, _)| path.ends_with(module)) {
        files.push((
            source.join(module),
            Arc::new(std::fs::read(public.join(module)).unwrap()),
        ));
        children.push_str("<CommonModule>CovHandlers</CommonModule>");
    }
    let jobs = public.join("ScheduledJobs");
    let mut entries = match mode {
        Mode::Ordinary => vec![jobs.join("CovTemplate.xml")],
        Mode::Predefined => vec![jobs.join("CovPredefined_true.xml")],
        Mode::All => std::fs::read_dir(&jobs)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect(),
    };
    entries.sort();
    for file in entries {
        let name = file.file_stem().unwrap().to_str().unwrap();
        let mut xml = std::fs::read_to_string(&file).unwrap();
        if matches!(mode, Mode::Predefined) {
            xml = xml
                .replace(
                    "<Description/>",
                    "<Description>Schedule control</Description>",
                )
                .replace("<Key/>", "<Key>ControlKey</Key>")
                .replace("<Use>true</Use>", "<Use>false</Use>")
                .replace(
                    "<RestartCountOnFailure>3</RestartCountOnFailure>",
                    "<RestartCountOnFailure>7</RestartCountOnFailure>",
                )
                .replace(
                    "<RestartIntervalOnFailure>10</RestartIntervalOnFailure>",
                    "<RestartIntervalOnFailure>25</RestartIntervalOnFailure>",
                );
        }
        files.push((
            source.join("ScheduledJobs").join(file.file_name().unwrap()),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<ScheduledJob>{name}</ScheduledJob>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn scheduled_job_initial_publication_allocates_tables_and_predefined_seeds() {
    use ibcmd_restructure::{brace::NIL_UUID, scheduled_jobs::table_entry};
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, expected_tables, expected_seeds) in [
            (Mode::Ordinary, 1, 0),
            (Mode::Predefined, 1, 1),
            (Mode::All, 9, 1),
        ] {
            for mixed in [false, true] {
                let opts = BootstrapOptions {
                    profile,
                    ..options()
                };
                let input = member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource {
                        scheduled_jobs: Some(mode),
                        ..Default::default()
                    },
                );
                let result = match plan(&input, &opts) {
                    Ok(result) => result,
                    Err(error) => {
                        failures.push(format!("{profile:?}/{mode:?}/mixed={mixed}: {error:#}"));
                        continue;
                    }
                };
                let ids = descriptor_names(&input, "ScheduledJob");
                assert_eq!(ids.len(), expected_tables);
                for id in &ids {
                    let number = result
                        .names
                        .number_of(id, "ScheduledJobs")
                        .expect("scheduled job number");
                    let name = format!("ScheduledJobs{number}");
                    assert_eq!(
                        result.schema.clone().remove(&name).unwrap(),
                        table_entry(number)
                    );
                    assert!(
                        result
                            .created_tables
                            .iter()
                            .any(|table| table.name == format!("_{name}"))
                    );
                }
                let jobs = result
                    .initial_rows
                    .iter()
                    .filter(|group| group.table().starts_with("_ScheduledJobs"))
                    .collect::<Vec<_>>();
                assert_eq!(jobs.len(), expected_seeds);
                assert!(
                    jobs.iter().all(|group| group.rows().len() == 1
                        && group.validate(group.definition()).is_ok())
                );
                let max = ids
                    .iter()
                    .map(|id| result.names.number_of(id, "ScheduledJobs").unwrap())
                    .max()
                    .unwrap();
                assert_eq!(result.names.number_of(NIL_UUID, "Consts"), Some(max + 1));
                if !mixed {
                    assert_eq!(max, 52 + expected_tables as u64);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "scheduled-job first publication refused: {}",
        failures.join("; ")
    );
}

#[test]
fn predefined_job_seed_is_descriptor_bound_and_replan_stable() {
    use ibcmd_module_blob::v8_container::parse_v8_container;
    use ibcmd_restructure::{
        initial::{InitialValue as V, reference_storage_bytes},
        scheduled_jobs::{JobLayout, default_activation_payload},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                scheduled_jobs: Some(Mode::Predefined),
                ..Default::default()
            },
        );
        let id = Uuid::parse_str(&descriptor_names(&input, "ScheduledJob").remove(0)).unwrap();
        let mut opts = BootstrapOptions {
            profile,
            mobile_generation: Uuid::from_u128(0x817901),
            ..options()
        };
        let output = plan(&input, &opts).unwrap();
        assert_eq!(output.initial_rows.len(), 1);
        let group = &output.initial_rows[0];
        let row = &group.rows()[0];
        let V::GeneratedBinary16(identity) = row[0] else {
            panic!("predefined job identity must be publication-bound")
        };
        assert_ne!(identity, [0; 16]);
        assert_ne!(identity, reference_storage_bytes(id.as_bytes()));
        assert_eq!(
            row[1..7],
            [
                V::Text("Schedule control".into()),
                V::Text("ControlKey".into()),
                V::Binary16(reference_storage_bytes(id.as_bytes())),
                V::Boolean(true),
                V::Blob(JobLayout::EMPTY_PARAMETERS.to_vec()),
                V::EmptyString
            ]
        );
        let V::Blob(activation) = &row[7] else {
            panic!("activation condition is a binary V8 container")
        };
        let elements = parse_v8_container(activation).unwrap();
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].name, JobLayout::ACTIVATION_STREAM_NAME);
        assert_eq!(elements[0].data, default_activation_payload());
        assert_eq!(
            row[8..],
            [
                V::Boolean(false),
                V::UnsignedDecimal(7),
                V::UnsignedDecimal(25),
                V::UnsignedDecimal(0),
                V::UnsignedDecimal(0),
                V::EmptyDateTime,
                V::EmptyDateTime,
                V::UnsignedDecimal(1)
            ]
        );
        assert_eq!(
            plan(&input, &opts).unwrap().initial_rows,
            output.initial_rows
        );
        opts.mobile_generation = Uuid::from_u128(0x817902);
        let other = plan(&input, &opts).unwrap();
        assert_ne!(other.initial_rows[0].rows()[0][0], row[0]);
        assert_eq!(other.initial_rows[0].rows()[0][1..], row[1..]);
        opts.mobile_generation = Uuid::nil();
        assert!(plan(&input, &opts).is_err());
    }
}
