//! Initial Constant singleton values and FunctionalOption content bindings.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Bool,
    All,
    EmptyOptions,
    CatalogContent,
    QualifiedRootContent,
    MultiContent,
    ScalarDefaults,
    ReferenceDefaults,
    NonBooleanOption,
    NonBooleanContent,
    ProgrammaticStores,
    ValidNames,
    InvalidName,
    DefinedBool,
    UnusualContent,
    OrderedContent,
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
    let mut paths = if matches!(mode, Mode::All | Mode::ValidNames | Mode::OrderedContent) {
        std::fs::read_dir(public.join("Constants"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect()
    } else if matches!(mode, Mode::NonBooleanOption | Mode::NonBooleanContent) {
        vec![public.join("Constants/CovTemplate.xml")]
    } else if matches!(
        mode,
        Mode::ScalarDefaults | Mode::ReferenceDefaults | Mode::ProgrammaticStores
    ) {
        Vec::new()
    } else {
        vec![public.join("Constants/CovFlag.xml")]
    };
    paths.sort();
    let mut ordered_target_names = Vec::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let stored_name = match (mode, name) {
            (Mode::ValidNames, "CovFlag") => "1Leading",
            (Mode::ValidNames, "CovTemplate") => "-Dash",
            (Mode::ValidNames, "CovDataLockControlMode_Automatic") => "Name.With.Dot",
            (Mode::InvalidName, "CovFlag") => "Hash#Inside",
            _ => name,
        };
        let mut xml = std::fs::read_to_string(&path)
            .unwrap()
            .replace(name, stored_name);
        if matches!(mode, Mode::DefinedBool) {
            let at = xml.find("<Type>").unwrap();
            let end = at + xml[at..].find("</Type>").unwrap() + "</Type>".len();
            xml.replace_range(
                at..end,
                "<Type><v8:TypeSet>cfg:DefinedType.CovTemplate</v8:TypeSet></Type>",
            );
        }
        children.push_str(&format!("<Constant>{stored_name}</Constant>"));
        ordered_target_names.push(stored_name.to_owned());
        files.push((
            source.join(format!("Constants/{stored_name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    if matches!(mode, Mode::DefinedBool) {
        let mut xml = std::fs::read_to_string(public.join("DefinedTypes/CovTemplate.xml")).unwrap();
        let at = xml.find("<Type>").unwrap();
        let end = at + xml[at..].find("</Type>").unwrap() + "</Type>".len();
        xml.replace_range(at..end, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
        files.push((
            source.join("DefinedTypes/CovTemplate.xml"),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str("<DefinedType>CovTemplate</DefinedType>");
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
        Mode::ProgrammaticStores => &[
            (
                "Text",
                "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>",
            ),
            (
                "Date",
                "<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>",
            ),
            (
                "Number",
                "<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>12</v8:Digits><v8:FractionDigits>2</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>",
            ),
            ("Enum", "<v8:Type>cfg:EnumRef.CovTemplate</v8:Type>"),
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
    let root_xml =
        ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(configuration).unwrap();
    let root_name = root_xml
        .object()
        .unwrap()
        .child("Properties")
        .unwrap()
        .child_text("Name")
        .unwrap();
    let qualified_root_content = format!(
        "<xr:Object>Configuration.{root_name}</xr:Object><xr:Object>Catalog.CovTemplate</xr:Object>"
    );
    let options: &[(&str, &str)] = match mode {
        Mode::EmptyOptions | Mode::DefinedBool => &[
            ("CovTemplate_FO", ""),
            ("CovPrivilegedGetMode_false_FO", ""),
        ],
        Mode::CatalogContent => &[(
            "CovTemplate_FO",
            "<xr:Object>Catalog.CovTemplate</xr:Object>",
        )],
        Mode::QualifiedRootContent => &[("CovTemplate_FO", &qualified_root_content)],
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
        Mode::NonBooleanContent => &[(
            "CovTemplate_FO",
            "<xr:Object>Constant.CovTemplate</xr:Object>",
        )],
        Mode::OrderedContent => &[("CovTemplate_FO", "")],
        Mode::UnusualContent => &[(
            "CovTemplate_FO",
            "<xr:Object>ScheduledJob.CovPredefined_true</xr:Object><xr:Object>FunctionalOption.CovTemplate_FO</xr:Object><xr:Object>Constant.CovFlag</xr:Object><xr:Object>CommonModule.CovHandlers</xr:Object>",
        )],
        _ => &[],
    };
    for (name, content) in options {
        let path = public.join(format!("FunctionalOptions/{name}.xml"));
        let mut xml = std::fs::read_to_string(path).unwrap();
        if matches!(mode, Mode::NonBooleanOption | Mode::NonBooleanContent) {
            xml = xml.replace("Constant.CovFlag", "Constant.CovTemplate");
        }
        let ordered_content = ordered_target_names
            .iter()
            .rev()
            .map(|name| format!("<xr:Object>Constant.{name}</xr:Object>"))
            .collect::<String>();
        let content = if matches!(mode, Mode::OrderedContent) {
            ordered_content.as_str()
        } else {
            content
        };
        if !content.is_empty() {
            xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
        }
        files.push((
            source.join(format!("FunctionalOptions/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<FunctionalOption>{name}</FunctionalOption>"));
    }
    if matches!(mode, Mode::ProgrammaticStores) {
        let template =
            std::fs::read_to_string(public.join("FunctionalOptions/CovTemplate_FO.xml")).unwrap();
        let doc =
            ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(template.as_bytes())
                .unwrap();
        let id = doc.object().unwrap().attr("uuid").unwrap();
        for (i, (location, visibility)) in [
            ("Constant.CovConstText", false),
            ("Constant.CovConstDate", false),
            ("Constant.CovConstNumber", false),
            ("Constant.CovConstEnum", false),
            ("Catalog.CovTemplate.Attribute.OwnText", false),
            ("Catalog.CovTemplate.Attribute.Boolean", true),
        ]
        .into_iter()
        .enumerate()
        {
            let name = format!("CovProgrammaticOption{i}");
            let mut xml = template
                .replace(id, &Uuid::from_u128(0x817a00 + i as u128).to_string())
                .replace("CovTemplate_FO", &name)
                .replace("Constant.CovFlag", location);
            if visibility {
                xml = xml.replace(
                    "<Content/>",
                    "<Content><xr:Object>Catalog.CovTemplate</xr:Object></Content>",
                );
            }
            files.push((
                source.join(format!("FunctionalOptions/{name}.xml")),
                Arc::new(xml.into_bytes()),
            ));
            children.push_str(&format!("<FunctionalOption>{name}</FunctionalOption>"));
        }
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn functional_option_inverse_map_follows_hashed_registry_order_at_scale() {
    use ibcmd_restructure::service_cache::{CACHE_CF8B5E0F, rows::REGISTRY};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                constant_options: Some(Mode::OrderedContent),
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
        let row = |name| result.params.iter().find(|r| r.name == name).unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&row(REGISTRY).bytes).unwrap()).unwrap();
        let ids = descriptor_names(&input, "Constant");
        let ordered = registry
            .records
            .iter()
            .filter(|record| ids.contains(&record.uuid))
            .map(|record| record.uuid.as_str())
            .collect::<Vec<_>>();
        let expected =
            ibcmd_restructure_engine::restructure::caches::order::iteration_order(ordered).unwrap();
        let body = ibcmd_metadata_model::metadata_model::brace::parse_row_strict(
            &inflate(&row(CACHE_CF8B5E0F).bytes).unwrap(),
        )
        .unwrap();
        let fields = body.as_list().unwrap()[1].as_list().unwrap();
        let actual = fields[1..]
            .chunks_exact(3)
            .map(|entry| {
                assert_eq!(entry[1].as_atom(), Some("1"));
                entry[0].as_atom().unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}

#[test]
fn initial_constant_xdto_validates_emitted_type_names_not_the_bare_name() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let build = |mode| {
            member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    constant_options: Some(mode),
                    ..Default::default()
                },
            )
        };
        let valid = plan(&build(Mode::ValidNames), &opts).unwrap();
        let raw = valid
            .params
            .iter()
            .find(|p| p.name == ibcmd_restructure::service_cache::rows::XDTO)
            .unwrap();
        let model = ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel::parse(
            &inflate(&raw.bytes).unwrap(),
        )
        .unwrap();
        for name in ["1Leading", "-Dash", "Name.With.Dot"] {
            assert!(model.xml.contains(&format!("ConstantValueManager.{name}")));
            assert!(model.xml.contains(&format!("ConstantValueKey.{name}")));
        }
        let invalid = plan(&build(Mode::InvalidName), &opts).unwrap_err();
        assert!(format!("{invalid:#}").contains("constant XDTO name"));
    }
}

#[test]
fn initial_constant_defined_boolean_type_resolves_for_storage_and_xdto() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                constant_options: Some(Mode::DefinedBool),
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
        let row = result
            .params
            .iter()
            .find(|p| p.name == ibcmd_restructure::service_cache::rows::XDTO)
            .unwrap();
        let model = ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel::parse(
            &inflate(&row.bytes).unwrap(),
        )
        .unwrap();
        assert!(
            model
                .xml
                .contains("<property name=\"Value\" type=\"xs:boolean\"/>")
        );
        let group = result
            .initial_rows
            .iter()
            .find(|g| g.table().starts_with("_Const"))
            .unwrap();
        assert_eq!(
            group.rows()[0][0],
            ibcmd_restructure::initial::InitialValue::Boolean(false)
        );
        let defined = descriptor_names(&input, "DefinedType").remove(0);
        let type_id = ibcmd_metadata_model::metadata_model::export::object_names(
            "DefinedType",
            &ibcmd_metadata_model::metadata_model::brace::parse_row_strict(
                &inflate(&input.staged_rows[&defined]).unwrap(),
            )
            .unwrap(),
        )
        .unwrap()
        .types[0]
            .type_id
            .clone();
        let constant = descriptor_names(&input, "Constant").remove(0);
        let help = result
            .params
            .iter()
            .find(|p| p.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
            .unwrap();
        let props = ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
            &inflate(&help.bytes).unwrap(),
        )
        .unwrap();
        assert_eq!(
            props
                .entries
                .iter()
                .map(|e| e.key.as_str())
                .collect::<Vec<_>>(),
            [
                type_id.as_str(),
                "00000000-0000-0000-0000-000000000000",
                constant.as_str()
            ]
        );
        assert_eq!(props.entries[0].props[0].0, "23");
        assert_eq!(props.entries[2].props[0].0, "24");
        assert!(format!("{:?}", props.entries[0].props[0].1).contains(&constant));
        assert!(format!("{:?}", props.entries[2].props[0].1).contains(&type_id));
    }
}

#[test]
fn functional_option_preserves_non_visibility_descriptors_without_cache_entries() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                constant_options: Some(Mode::UnusualContent),
                scheduled_jobs: Some(scheduled_jobs::Mode::Predefined),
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
        let row = result
            .params
            .iter()
            .find(|p| p.name == ibcmd_restructure::service_cache::CACHE_CF8B5E0F)
            .unwrap();
        let expected = format!(
            "{{0,\r\n{{1,{},1,{}}}\r\n}}",
            descriptor_names(&input, "Constant")[0],
            descriptor_names(&input, "FunctionalOption")[0]
        );
        assert_eq!(
            String::from_utf8(inflate(&row.bytes).unwrap())
                .unwrap()
                .trim_start_matches('\u{feff}'),
            expected
        );
    }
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
fn functional_option_nonboolean_store_domain() {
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
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        assert_eq!(descriptor_names(&input, "FunctionalOption").len(), 1);
        assert!(
            result
                .params
                .iter()
                .any(|row| row.name == ibcmd_restructure::service_cache::CACHE_CF8B5E0F)
        );
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                constant_options: Some(Mode::NonBooleanContent),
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
fn functional_option_programmatic_scalar_and_catalog_store_domain() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                enumerations: true,
                coverage_enumerations: true,
                own_attributes: true,
                full_types: true,
                constant_options: Some(Mode::ProgrammaticStores),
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
        .unwrap_or_else(|err| panic!("{profile:?}: {err:#}"));
        assert_eq!(descriptor_names(&input, "FunctionalOption").len(), 6);
        let row = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::CACHE_CF8B5E0F)
            .unwrap();
        let plain = String::from_utf8(inflate(&row.bytes).unwrap()).unwrap();
        let active = Uuid::from_u128(0x817a05).to_string();
        assert!(plain.contains(&active));
        for n in 0..5 {
            assert!(!plain.contains(&Uuid::from_u128(0x817a00 + n).to_string()));
        }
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
fn initial_enum_node_constant_schema_and_type_class_traversals_are_distinct() {
    use ibcmd_restructure::initial::InitialDateTime;
    use ibcmd_restructure_engine::restructure::{
        bootstrap::plan_with_clock,
        caches::{facts::tabular_class, root::kind_of_class, type_index::TypeIndex},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(true),
                exchange_owned_fields: true,
                own_attributes: true,
                enumerations: true,
                constant_options: Some(Mode::CatalogContent),
                ..Default::default()
            },
        );
        let plan = plan_with_clock(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
            Some(InitialDateTime::new([2026, 12, 3, 0, 0, 0]).unwrap()),
        )
        .unwrap();
        let nodes = descriptor_names(&input, "ExchangePlan");
        let enums = descriptor_names(&input, "Enum");
        assert!(!nodes.is_empty() && !enums.is_empty());
        let dist = plan.schema.position("ConfigChngR").unwrap();
        for node in nodes {
            let number = plan.names.number_of(&node, "Node").unwrap();
            assert!(plan.schema.position(&format!("Node{number}")).unwrap() < dist);
        }
        let constant = descriptor_names(&input, "Constant").remove(0);
        let constant_position = plan
            .schema
            .position(&format!(
                "Const{}",
                plan.names.number_of(&constant, "Const").unwrap()
            ))
            .unwrap();
        for owner in enums {
            let number = plan.names.number_of(&owner, "Enum").unwrap();
            let at = plan.schema.position(&format!("Enum{number}")).unwrap();
            assert!(dist < at && at < constant_position);
        }
        let row = plan
            .params
            .iter()
            .find(|p| p.name == ibcmd_restructure::service_cache::rows::TYPE_INDEX)
            .unwrap();
        let index = TypeIndex::parse(&inflate(&row.bytes).unwrap()).unwrap();
        let position = |class| {
            index
                .sections
                .iter()
                .position(|s| s.class == class)
                .unwrap()
        };
        let root_position = |kind| {
            index
                .sections
                .iter()
                .position(|s| kind_of_class(&s.class) == Some(kind))
                .unwrap()
        };
        assert!(root_position("ExchangePlan") < root_position("Enum"));
        assert!(root_position("Constant") < position(tabular_class("ExchangePlan").unwrap()));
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
            (Mode::QualifiedRootContent, true, 1),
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
