//! First publication of independently generated public scheduled jobs.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Absent,
    Ordinary,
    Predefined,
    Multiline,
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
        Mode::Absent => Vec::new(),
        Mode::Ordinary => vec![jobs.join("CovTemplate.xml")],
        Mode::Predefined | Mode::Multiline => vec![jobs.join("CovPredefined_true.xml")],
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
        if matches!(mode, Mode::Predefined | Mode::Multiline) {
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
            if matches!(mode, Mode::Multiline) {
                xml = xml
                    .replace("Schedule control", "Schedule\ncontrol &amp; sample")
                    .replace("ControlKey", "Control&#13;Key");
            }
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
fn scheduled_job_schedule_body_binds_new_seed_and_retained_inventory() {
    use ibcmd_module_blob::v8_container::parse_v8_container;
    use ibcmd_restructure::{
        brace::parse_row_strict, initial::InitialValue, scheduled_jobs::JobLayout,
        service_cache::rows,
    };
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, project_existing_root_registry,
    };
    let schedule = "\u{feff}{00010101000000,00010101000000,00010101080000,00010101170000,00010101000000,0,60,0,2,6,7,0,-1,2,1,12,1,0,0}";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let before = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                scheduled_jobs: Some(Mode::Predefined),
                ..Default::default()
            },
        );
        let owner = descriptor_names(&before, "ScheduledJob").remove(0);
        let body = format!("{owner}.0");
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut after = before.clone();
        after
            .staged_rows
            .insert(body.clone(), deflate(schedule.as_bytes()).unwrap());
        regenerate_versions(&mut after);
        let initial = plan(&after, &opts).unwrap();
        let group = &initial.initial_rows[0];
        let column = group
            .definition()
            .columns
            .iter()
            .position(|column| {
                column
                    .name
                    .eq_ignore_ascii_case(&format!("_{}", JobLayout::ACTIVATION_CONDITION))
            })
            .unwrap();
        let InitialValue::Blob(blob) = &group.rows()[0][column] else {
            panic!("typed activation")
        };
        let streams = parse_v8_container(blob).unwrap();
        let activation = parse_row_strict(&streams[0].data).unwrap();
        assert_eq!(
            activation.as_list().unwrap().last().unwrap(),
            &parse_row_strict(schedule.as_bytes()).unwrap()
        );
        let previous = plan(&before, &opts).unwrap();
        let registry = &previous
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        let projection = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert!(
            projection.modified[0].body_changed
                && !projection.modified[0].descriptor_changed
                && !projection.modified[0].registry_header_changed
        );
        assert_eq!(&projection.registry.bytes, registry);
        let mut bad = after.clone();
        bad.staged_rows.insert(
            body,
            deflate(schedule.replace(",2,6,7,", ",3,6,7,").as_bytes()).unwrap(),
        );
        regenerate_versions(&mut bad);
        assert!(plan(&bad, &opts).is_err());
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &before.staged_rows,
                effective: &bad.staged_rows,
                registry,
                profile
            })
            .is_err()
        );
    }
}

#[test]
fn scheduled_job_definition_membership_projects_only_the_bound_cohort() {
    use ibcmd_restructure::service_cache::rows;
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = |mode| {
            member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    scheduled_jobs: Some(mode),
                    ..Default::default()
                },
            )
        };
        for (before, after, n_before, n_after) in [
            (Mode::Absent, Mode::Predefined, 0, 1),
            (Mode::Predefined, Mode::Absent, 1, 0),
        ] {
            let old = stage(before);
            let effective = stage(after);
            let before_plan = plan(
                &old,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let registry = &before_plan
                .params
                .iter()
                .find(|row| row.name == rows::REGISTRY)
                .unwrap()
                .bytes;
            let proof = project_existing_root_registry(&ExistingRootRegistryInput {
                before: &old.staged_rows,
                effective: &effective.staged_rows,
                registry,
                profile,
            })
            .unwrap();
            assert_eq!(proof.scheduled_jobs.len(), n_before);
            assert_eq!(proof.added.len(), n_after);
            assert_eq!(proof.removed.len(), n_before);
            assert!(proof.modified.is_empty());
            assert!(proof.added.iter().chain(&proof.removed).all(|change|matches!(&change.service,RootLeafService::ScheduledJobRuntime{defaults} if defaults.predefined())));
            assert_ne!(&proof.registry.bytes, registry);
        }
    }
}

#[test]
fn retained_scheduled_job_descriptor_projection_binds_existing_registry() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_restructure::service_cache::rows;
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, project_existing_root_registry,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let before = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                scheduled_jobs: Some(Mode::Predefined),
                ..Default::default()
            },
        );
        let old = plan(
            &before,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = &old
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        let owner = descriptor_names(&before, "ScheduledJob").remove(0);
        let mut after = before.clone();
        let mut tree = parse_row_strict(&inflate(&after.staged_rows[&owner]).unwrap()).unwrap();
        let fields = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        fields[2] = Brace::str("Retained key");
        fields[3] = Brace::str("Retained description");
        fields[5] = Brace::num(0);
        fields[8] = Brace::num(9);
        fields[9] = Brace::num(50);
        after
            .staged_rows
            .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut after);
        let projection = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert_eq!(projection.modified.len(), 1);
        assert_eq!(projection.modified[0].after.uuid, owner);
        assert!(projection.added.is_empty() && projection.removed.is_empty());
        assert_eq!(
            inflate(&projection.registry.bytes).unwrap(),
            inflate(registry).unwrap()
        );
        let mut retained = after.clone();
        // Use belongs to the descriptor and new-instance defaults, while
        // existing instance flags are independently bound by the executor.
        tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[4] = Brace::num(1);
        tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[7] = Brace::str("ChangedHandler");
        retained
            .staged_rows
            .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut retained);
        let retained_projection = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &retained.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert!(!retained_projection.modified[0].registry_header_changed);
        let renamed = String::from_utf8(serialize_row(&tree))
            .unwrap()
            .replace("\"CovPredefined_true\"", "\"RenamedJob\"");
        retained
            .staged_rows
            .insert(owner.clone(), deflate(renamed.as_bytes()).unwrap());
        regenerate_versions(&mut retained);
        let renamed_projection = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &retained.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert!(renamed_projection.modified[0].registry_header_changed);
        assert_eq!(renamed_projection.modified[0].after_name, "RenamedJob");
        assert_eq!(renamed_projection.modified[0].after.uuid, owner);
        for invalid in [
            renamed.replace("\"ChangedHandler\"", "\"Invalid Handler\""),
            renamed.replace("\"RenamedJob\"", "\"Invalid/Job\""),
        ] {
            retained
                .staged_rows
                .insert(owner.clone(), deflate(invalid.as_bytes()).unwrap());
            regenerate_versions(&mut retained);
            assert!(
                project_existing_root_registry(&ExistingRootRegistryInput {
                    before: &before.staged_rows,
                    effective: &retained.staged_rows,
                    registry,
                    profile,
                })
                .is_err()
            );
        }
    }
}

#[test]
fn retained_scheduled_job_ordinary_to_disabled_predefined_binds_measured_pair() {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        initial::InitialValue,
        scheduled_jobs::JobLayout,
        service_cache::rows,
    };
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let before = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                scheduled_jobs: Some(Mode::Ordinary),
                ..Default::default()
            },
        );
        let old = plan(
            &before,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let owner = descriptor_names(&before, "ScheduledJob").remove(0);
        let registry = &old
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        let mut tree = parse_row_strict(&inflate(&before.staged_rows[&owner]).unwrap()).unwrap();
        let fields = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(
            (fields[4].as_atom(), fields[5].as_atom()),
            (Some("1"), Some("0"))
        );
        fields[4] = Brace::num(0);
        let mut use_only = before.clone();
        use_only
            .staged_rows
            .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut use_only);
        let isolated = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &use_only.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert_eq!(isolated.modified.len(), 1);
        assert!(!isolated.modified[0].registry_header_changed);
        tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[5] = Brace::num(1);
        let mut after = before.clone();
        after
            .staged_rows
            .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut after);
        let projection = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        let [change] = projection.modified.as_slice() else {
            panic!("one retained job")
        };
        let RootLeafService::ScheduledJobRuntime { defaults } = &change.after.service else {
            panic!("typed retained job")
        };
        let number = old.names.number_of(&owner, JobLayout::TABLE_KIND).unwrap();
        let definition = old
            .created_tables
            .iter()
            .find(|table| table.name == format!("_{}{number}", JobLayout::TABLE_KIND))
            .unwrap();
        let seed = defaults
            .records(definition, Uuid::new_v4())
            .unwrap()
            .unwrap();
        let use_column = seed
            .columns()
            .iter()
            .position(|column| column.name.eq_ignore_ascii_case("_Use"))
            .unwrap();
        assert_eq!(seed.rows()[0][use_column], InitialValue::Boolean(false));
    }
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

#[test]
fn predefined_job_seed_preserves_native_multiline_text() {
    use ibcmd_restructure::initial::InitialValue;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                scheduled_jobs: Some(Mode::Multiline),
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let output = plan(&input, &opts).unwrap();
        let row = &output.initial_rows[0].rows()[0];
        assert_eq!(
            row[1],
            InitialValue::Text("Schedule\ncontrol & sample".into())
        );
        assert_eq!(row[2], InitialValue::Text("Control\rKey".into()));
        // Native loader's physical CRLF and explicit CR/LF entities produce
        // this retained stored string. Runtime instantiation removes exactly
        // one CR before each LF—not all CRs—and preserves lone CR.
        let job = descriptor_names(&input, "ScheduledJob").remove(0);
        let original = String::from_utf8(inflate(&input.staged_rows[&job]).unwrap()).unwrap();
        let changed = original.replace(
            "Schedule\r\ncontrol & sample",
            "L1\r\nL2|C1\r\r\nC2|E1\r\r\nE2|D1\r\r\r\nD2|F1\r\nF2|R1\rR2",
        );
        assert_ne!(original, changed);
        input
            .staged_rows
            .insert(job, deflate(changed.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let output = plan(&input, &opts).unwrap();
        assert_eq!(
            output.initial_rows[0].rows()[0][1],
            InitialValue::Text("L1\nL2|C1\r\nC2|E1\r\nE2|D1\r\r\nD2|F1\nF2|R1\rR2".into())
        );
    }
}

#[test]
fn scheduled_job_refuses_unbound_or_non_module_method() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                scheduled_jobs: Some(Mode::Predefined),
                ..Default::default()
            },
        );
        let job = descriptor_names(&input, "ScheduledJob").remove(0);
        let catalog = descriptor_names(&input, "Catalog").remove(0);
        let module = descriptor_names(&input, "CommonModule")
            .into_iter()
            .find(|id| {
                String::from_utf8(inflate(&input.staged_rows[id]).unwrap())
                    .unwrap()
                    .contains("\"CovHandlers\"")
            })
            .unwrap();
        let plain = String::from_utf8(inflate(&input.staged_rows[&job]).unwrap()).unwrap();
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut admitted = Vec::new();
        for (case, mutated) in [
            plain.replace(&module, &catalog),
            plain.replace("\"CovJob\"", "\"\""),
            plain.replace("\"CovJob\"", "\"Cov Job\""),
        ]
        .into_iter()
        .enumerate()
        {
            assert_ne!(mutated, plain);
            let mut candidate = input.clone();
            candidate
                .staged_rows
                .insert(job.clone(), deflate(mutated.as_bytes()).unwrap());
            regenerate_versions(&mut candidate);
            if plan(&candidate, &opts).is_ok() {
                admitted.push(case);
            }
        }
        assert!(
            admitted.is_empty(),
            "{profile:?} admitted unbound method cases {admitted:?}"
        );
    }
}
