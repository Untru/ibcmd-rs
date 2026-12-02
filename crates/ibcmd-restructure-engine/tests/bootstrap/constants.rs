//! Initial Constant singleton values and FunctionalOption content bindings.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Bool,
    All,
    EmptyOptions,
    CatalogContent,
    MultiContent,
    ScalarDefaults,
    ReferenceDefaults,
    NonBooleanOption,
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
    } else if matches!(mode, Mode::NonBooleanOption) {
        vec![public.join("Constants/CovTemplate.xml")]
    } else if matches!(mode, Mode::ScalarDefaults | Mode::ReferenceDefaults) {
        Vec::new()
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
    let variants: &[(&str, &str)] = match mode {
        Mode::ScalarDefaults => &[
            (
                "Numeric",
                "<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>12</v8:Digits><v8:FractionDigits>2</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>",
            ),
            (
                "Date",
                "<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>",
            ),
            ("UUID", "<v8:Type>v8:UUID</v8:Type>"),
            ("Storage", "<v8:Type>v8:ValueStorage</v8:Type>"),
            (
                "Fixed",
                "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>5</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers>",
            ),
            (
                "Long",
                "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>",
            ),
        ],
        Mode::ReferenceDefaults => &[
            ("Reference", "<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>"),
            (
                "Multiple",
                "<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type><v8:Type>cfg:DocumentRef.CovTemplate</v8:Type>",
            ),
            (
                "Composite",
                "<v8:Type>xs:boolean</v8:Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers><v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>",
            ),
        ],
        _ => &[],
    };
    let template = std::fs::read(public.join("Constants/CovTemplate.xml")).unwrap();
    let doc = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&template).unwrap();
    let root = doc.object().unwrap();
    let mut identities = vec![root.attr("uuid").unwrap()];
    for generated in root
        .child("InternalInfo")
        .unwrap()
        .children_named("GeneratedType")
    {
        identities.push(generated.child_text("TypeId").unwrap());
        identities.push(generated.child_text("ValueId").unwrap());
    }
    for (i, (suffix, pattern)) in variants.iter().enumerate() {
        let name = format!("CovConst{suffix}");
        let mut xml = String::from_utf8(template.clone())
            .unwrap()
            .replace("CovTemplate", &name);
        for (j, id) in identities.iter().enumerate() {
            xml = xml.replace(
                id,
                &Uuid::from_u128(0x817900 + i as u128 * 16 + j as u128).to_string(),
            );
        }
        let start = xml.find("<Type>").unwrap();
        let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
        xml.replace_range(start..end, &format!("<Type>{pattern}</Type>"));
        files.push((
            source.join(format!("Constants/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<Constant>{name}</Constant>"));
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
        Mode::NonBooleanOption => &[("CovTemplate_FO", "")],
        _ => &[],
    };
    for (name, content) in options {
        let path = public.join(format!("FunctionalOptions/{name}.xml"));
        let mut xml = std::fs::read_to_string(path).unwrap();
        if matches!(mode, Mode::NonBooleanOption) {
            xml = xml.replace("Constant.CovFlag", "Constant.CovTemplate");
        }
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
fn initial_constant_defaults_cover_scalar_and_reference_components() {
    use ibcmd_restructure::initial::InitialValue;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, count) in [(Mode::ScalarDefaults, 6), (Mode::ReferenceDefaults, 3)] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    constant_options: Some(mode),
                    ..Default::default()
                },
            );
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let groups = result
                .initial_rows
                .iter()
                .filter(|group| group.table().starts_with("_Const"))
                .collect::<Vec<_>>();
            assert_eq!(groups.len(), count);
            assert!(groups.iter().all(|group| group.rows().len() == 1
                && group.rows()[0].last() == Some(&InitialValue::ConstantRecordKey)));
            let values = groups.iter().flat_map(|g| &g.rows()[0]).collect::<Vec<_>>();
            if matches!(mode, Mode::ScalarDefaults) {
                for expected in [
                    InitialValue::ZeroDecimal,
                    InitialValue::EmptyDateTime,
                    InitialValue::Binary16([0; 16]),
                    InitialValue::UndefinedValueStorage,
                    InitialValue::EmptyFixedString,
                    InitialValue::EmptyString,
                ] {
                    assert!(values.contains(&&expected), "missing {expected:?}");
                }
            } else {
                for expected in [
                    InitialValue::Reference([0; 16]),
                    InitialValue::ZeroReferenceType,
                    InitialValue::UndefinedType,
                    InitialValue::Boolean(false),
                    InitialValue::EmptyString,
                ] {
                    assert!(values.contains(&&expected), "missing {expected:?}");
                }
            }
        }
    }
}

#[test]
fn functional_option_refuses_unrepresented_nonboolean_location() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                constant_options: Some(Mode::NonBooleanOption),
                ..Default::default()
            },
        );
        let error = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("functional option requires a boolean store"),
            "{error:#}"
        );
    }
}

#[test]
fn constants_follow_distributed_registration_and_precede_scheduled_jobs() {
    use ibcmd_restructure::initial::InitialDateTime;
    use ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(true),
                scheduled_jobs: Some(scheduled_jobs::Mode::Predefined),
                constant_options: Some(Mode::CatalogContent),
                own_attributes: true,
                ..Default::default()
            },
        );
        let result = plan_with_clock(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
            Some(InitialDateTime::new([2026, 12, 3, 0, 0, 0]).unwrap()),
        )
        .unwrap();
        let constant = descriptor_names(&input, "Constant").remove(0);
        let job = descriptor_names(&input, "ScheduledJob").remove(0);
        let number = result.names.number_of(&constant, "Const").unwrap();
        let registration = result
            .names
            .number_of("00000000-0000-0000-0000-000000000000", "ConfigChngR")
            .unwrap();
        let job = result.names.number_of(&job, "ScheduledJobs").unwrap();
        assert_eq!(registration + 1, number);
        assert!(number + 1 < job);
        assert_eq!(result.names.number_of(&constant, "Fld"), Some(number + 1));
        let registration_position = result.schema.position("ConfigChngR").unwrap();
        let constant_position = result.schema.position(&format!("Const{number}")).unwrap();
        let job_position = result
            .schema
            .position(&format!("ScheduledJobs{job}"))
            .unwrap();
        assert!(registration_position < constant_position && constant_position < job_position);
    }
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
