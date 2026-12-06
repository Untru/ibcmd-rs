//! Independently native-measured initial information-register shapes.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    All,
    Periodic,
    Recorders,
    Types,
    Option,
    Shared,
    Indexed,
    Master,
    PeriodicRecorder,
    MultiRecorder,
    MissingRecorder,
    LobDimension,
    ReservedProperty,
    SharedCollision,
    PeriodicOption,
    RecorderOption,
    NonBooleanOption,
    OptionDimension,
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
    let folder = public.join("InformationRegisters");
    let names = match mode {
        Mode::Plain
        | Mode::Shared
        | Mode::Indexed
        | Mode::Master
        | Mode::LobDimension
        | Mode::ReservedProperty
        | Mode::SharedCollision => vec!["CovTemplate".to_owned()],
        Mode::PeriodicRecorder | Mode::MultiRecorder | Mode::MissingRecorder => {
            vec!["CovRsBeta".to_owned()]
        }
        Mode::All => {
            let mut names = std::fs::read_dir(&folder)
                .unwrap()
                .filter_map(|e| {
                    let path = e.unwrap().path();
                    (path.extension().is_some_and(|ext| ext == "xml"))
                        .then(|| path.file_stem().unwrap().to_str().unwrap().to_owned())
                })
                .collect::<Vec<_>>();
            names.sort();
            names
        }
        Mode::Periodic => [
            "CovInformationRegisterPeriodicity_Day",
            "CovInformationRegisterPeriodicity_Second",
            "CovEnableTotalsSliceFirst_true",
            "CovEnableTotalsSliceLast_true",
            "CovMainFilterOnPeriod_true",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        Mode::Recorders => [
            "CovRsAlpha",
            "CovRsBeta",
            "CovRsDelta",
            "CovRsEpsilon",
            "CovRsGamma",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        Mode::Types => [
            "CovDefinedResourceTemplate",
            "CovResourceStorageTemplate",
            "CovNetworkOptions",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        Mode::Option
        | Mode::PeriodicOption
        | Mode::RecorderOption
        | Mode::NonBooleanOption
        | Mode::OptionDimension => {
            vec!["CovNetworkOptions".to_owned()]
        }
    };
    for name in names {
        children.push_str(&format!(
            "<InformationRegister>{name}</InformationRegister>"
        ));
        let mut xml = std::fs::read_to_string(folder.join(format!("{name}.xml"))).unwrap();
        match mode {
            Mode::Indexed => {
                xml = xml.replace(
                    "<Indexing>DontIndex</Indexing>",
                    "<Indexing>Index</Indexing>",
                )
            }
            Mode::Master => xml = xml.replace("<Master>false</Master>", "<Master>true</Master>"),
            Mode::PeriodicRecorder | Mode::PeriodicOption | Mode::ReservedProperty => {
                xml = xml.replace(
                    "<InformationRegisterPeriodicity>Nonperiodical",
                    "<InformationRegisterPeriodicity>Day",
                )
            }
            Mode::RecorderOption => {
                xml = xml.replace("<WriteMode>Independent", "<WriteMode>RecorderSubordinate")
            }
            Mode::LobDimension => {
                xml = xml.replace("<v8:Length>10</v8:Length>", "<v8:Length>0</v8:Length>")
            }
            Mode::SharedCollision => {
                xml = xml.replace("<Name>CovDimension</Name>", "<Name>CovAutoUse_Use</Name>")
            }
            Mode::NonBooleanOption => {
                xml = xml.replace(
                    "<v8:Type>xs:boolean</v8:Type>",
                    "<v8:Type>xs:string</v8:Type>",
                )
            }
            _ => {}
        }
        if mode == Mode::ReservedProperty {
            xml = xml.replace("<Name>CovDimension</Name>", "<Name>Period</Name>");
        }
        if matches!(mode, Mode::PeriodicOption | Mode::RecorderOption) {
            xml = xml
                .replace(
                    "<MainFilter>true</MainFilter>",
                    "<MainFilter>false</MainFilter>",
                )
                .replace(
                    "<DenyIncompleteValues>false</DenyIncompleteValues>",
                    "<DenyIncompleteValues>true</DenyIncompleteValues>",
                );
        }
        files.push((
            source.join(format!("InformationRegisters/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    if matches!(
        mode,
        Mode::Recorders
            | Mode::All
            | Mode::PeriodicRecorder
            | Mode::MultiRecorder
            | Mode::RecorderOption
    ) {
        children.push_str("<Document>CovRsRecorder</Document>");
        let mut xml = std::fs::read_to_string(public.join("Documents/CovRsRecorder.xml")).unwrap();
        if matches!(
            mode,
            Mode::PeriodicRecorder | Mode::MultiRecorder | Mode::RecorderOption
        ) {
            xml = xml.replace(
                "<xr:Item xsi:type=\"xr:MDObjectRef\">InformationRegister.CovRsDelta</xr:Item>",
                "",
            );
            if mode == Mode::RecorderOption {
                xml = xml.replace(
                    "InformationRegister.CovRsBeta",
                    "InformationRegister.CovNetworkOptions",
                );
            }
        }
        files.push((
            source.join("Documents/CovRsRecorder.xml"),
            Arc::new(xml.into_bytes()),
        ));
    }
    if mode == Mode::MultiRecorder {
        let (_, body) = files
            .iter_mut()
            .find(|(path, _)| path == &source.join("Documents/CovTemplate.xml"))
            .unwrap();
        let xml=String::from_utf8(body.as_ref().clone()).unwrap().replace("<RegisterRecords/>","<RegisterRecords><xr:Item xsi:type=\"xr:MDObjectRef\">InformationRegister.CovRsBeta</xr:Item></RegisterRecords>");
        *body = Arc::new(xml.into_bytes());
    }
    if matches!(mode, Mode::Types | Mode::All) {
        children.push_str("<DefinedType>CovResourceType</DefinedType>");
        files.push((
            source.join("DefinedTypes/CovResourceType.xml"),
            Arc::new(std::fs::read(public.join("DefinedTypes/CovResourceType.xml")).unwrap()),
        ));
    }
    if mode == Mode::Periodic {
        let body = std::fs::read(folder.join("CovTemplate.xml")).unwrap();
        let doc = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&body).unwrap();
        let object = doc.object().unwrap();
        let mut identities = vec![object.attr("uuid").unwrap()];
        for def in object
            .child("InternalInfo")
            .unwrap()
            .children_named("GeneratedType")
        {
            identities.extend([
                def.child_text("TypeId").unwrap(),
                def.child_text("ValueId").unwrap(),
            ]);
        }
        for dim in object
            .child("ChildObjects")
            .unwrap()
            .children_named("Dimension")
        {
            identities.push(dim.attr("uuid").unwrap());
        }
        for (i, period) in ["Month", "Quarter", "Year", "Day"].iter().enumerate() {
            let name = format!("CovPeriodic{period}");
            let mut xml = String::from_utf8(body.clone())
                .unwrap()
                .replace("CovTemplate", &name)
                .replace(
                    "<InformationRegisterPeriodicity>Nonperiodical",
                    &format!("<InformationRegisterPeriodicity>{period}"),
                )
                .replace("<MainFilterOnPeriod>false", "<MainFilterOnPeriod>true")
                .replace(
                    "<EnableTotalsSliceFirst>false",
                    "<EnableTotalsSliceFirst>true",
                )
                .replace(
                    "<EnableTotalsSliceLast>false",
                    "<EnableTotalsSliceLast>true",
                );
            for (j, id) in identities.iter().enumerate() {
                xml = xml.replace(
                    id,
                    &Uuid::from_u128(0x817b000 + i as u128 * 32 + j as u128).to_string(),
                );
            }
            children.push_str(&format!(
                "<InformationRegister>{name}</InformationRegister>"
            ));
            files.push((
                source.join(format!("InformationRegisters/{name}.xml")),
                Arc::new(xml.into_bytes()),
            ));
        }
    }
    if matches!(
        mode,
        Mode::Option
            | Mode::PeriodicOption
            | Mode::RecorderOption
            | Mode::NonBooleanOption
            | Mode::OptionDimension
    ) {
        let mut xml =
            std::fs::read_to_string(public.join("FunctionalOptions/CovNetworkOption.xml"))
                .unwrap()
                .replace("Catalog.CovNetworkAlpha", "Catalog.CovTemplate")
                .replace(
                    "<xr:Object>Catalog.CovNetworkConsumer.Attribute.Mixed</xr:Object>",
                    "",
                );
        if mode == Mode::OptionDimension {
            xml = xml.replace(
                "InformationRegister.CovNetworkOptions.Resource.Enabled",
                "InformationRegister.CovNetworkOptions.Dimension.CovDimension",
            );
        }
        children.push_str("<FunctionalOption>CovNetworkOption</FunctionalOption>");
        files.push((
            source.join("FunctionalOptions/CovNetworkOption.xml"),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_information_registers_cover_plain_members_periodic_totals_and_recorders() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Mode::Plain,
            Mode::All,
            Mode::Periodic,
            Mode::Recorders,
            Mode::Types,
            Mode::Option,
            Mode::Shared,
            Mode::PeriodicOption,
            Mode::RecorderOption,
        ] {
            let mixed = mode != Mode::Plain;
            let input = member_source_input(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                MemberSource {
                    information_registers: Some(mode),
                    common_attributes: (mode == Mode::Shared)
                        .then_some(common_attributes::Mode::Automatic),
                    ..Default::default()
                },
            );
            let result = match plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            ) {
                Ok(plan) => plan,
                Err(error) => {
                    failures.push(format!("{profile:?}/{mode:?}: {error:#}"));
                    continue;
                }
            };
            let owners = descriptor_names(&input, "InformationRegister");
            assert!(!owners.is_empty());
            use ibcmd_restructure::service_cache::rows;
            use ibcmd_restructure_engine::restructure::caches::{
                help_props::HelpProps,
                names_tables::NamesTables,
                type_index::TypeIndex,
                type_sets::{TypeSets, member_id},
                xdto_types::XdtoModel,
            };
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
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
            let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
            for id in owners {
                let number = result
                    .names
                    .number_of(&id, "InfoRg")
                    .expect("register table number");
                let name = format!("_InfoRg{number}");
                let table = result
                    .created_tables
                    .iter()
                    .find(|t| t.name == name)
                    .expect("register physical table");
                assert!(!table.columns.is_empty());
                let native_name = format!("InfoRg{number}");
                let schema = result.schema.named(&native_name).unwrap();
                let fields = schema.fields().unwrap();
                let indexes = schema.indexes().unwrap();
                let subordinate = fields.iter().any(|field| field.name == "Recorder");
                let periodic = fields.iter().any(|field| field.name == "Period");
                let by_dims = indexes.iter().find(|idx| idx.name == "ByDims").unwrap();
                assert_eq!(by_dims.unique, !subordinate);
                assert_eq!(by_dims.clustered, !subordinate);
                assert_eq!(indexes.len(), if periodic || subordinate { 2 } else { 1 });
                if subordinate {
                    assert!(
                        indexes
                            .iter()
                            .any(|idx| idx.name == "ByRecorder" && idx.unique && idx.clustered)
                    );
                }
                if periodic {
                    assert!(
                        indexes
                            .iter()
                            .any(|idx| idx.name == "ByPeriod" && idx.unique && !idx.clustered)
                    );
                }
                let record = registry
                    .records
                    .iter()
                    .find(|record| record.uuid == id)
                    .unwrap();
                assert_eq!(
                    registry.classes[record.kind],
                    "13134201-f60b-11d5-a3c7-0050bae0a776"
                );
                let generated = index
                    .sections
                    .iter()
                    .flat_map(|section| &section.entries)
                    .find(|entry| entry.object == id)
                    .unwrap();
                assert_eq!(
                    generated
                        .types
                        .iter()
                        .map(|slot| slot.index)
                        .collect::<Vec<_>>(),
                    [0, 1, 2, 3, 4, 5, 6]
                );
                assert!(sets.sets.iter().any(|(key, members)| {
                    key == "07a69271-b204-40d7-842e-a5ce48c0c9bc"
                        && members
                            .iter()
                            .any(|member| member_id(member) == Some(&generated.types[4].type_id))
                }));
                let named = names
                    .entries
                    .iter()
                    .filter(|entry| entry.object == id)
                    .collect::<Vec<_>>();
                assert_eq!(named.len(), if periodic { 3 } else { 1 });
                assert_eq!(named[0].table.as_ref().unwrap().number, number);
                assert!(named.iter().skip(1).all(|entry| entry.table.is_none()));
                for kind in ["Record", "RecordKey", "RecordSet"] {
                    assert!(
                        xdto.xml
                            .contains(&format!("InformationRegister{kind}.{}", record.name))
                    );
                }
                assert!(help.entries.iter().any(
                    |entry| entry.key == id && entry.props.iter().any(|(prop, _)| prop == "7")
                ));
                if mode == Mode::Shared {
                    let shared = result
                        .names
                        .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld")
                        .unwrap();
                    assert!(
                        fields
                            .iter()
                            .any(|field| field.name == format!("Fld{shared}"))
                    );
                    assert!(
                        xdto.xml
                            .contains("<property name=\"CovAutoUse_Use\" type=\"xs:string\"/>")
                    );
                }
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|group| group.table() != name),
                    "initial register contains no application rows"
                );
            }
            if mode == Mode::Periodic {
                for kind in ["InfoRgOpt", "InfoRgSL", "InfoRgSF"] {
                    assert_eq!(
                        result
                            .names
                            .entries
                            .iter()
                            .filter(|entry| entry.kind == kind)
                            .count(),
                        4
                    );
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "initial register refusal: {}",
        failures.join("; ")
    );
}

#[test]
fn register_metadata_with_unmeasured_or_ambiguous_physical_effects_is_refused() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, expected) in [
            (Mode::Indexed, "indexed information register member"),
            (Mode::Master, "master information register dimension"),
            (
                Mode::PeriodicRecorder,
                "unmeasured periodical recorder register",
            ),
            (
                Mode::MultiRecorder,
                "recorder membership has no measured physical layout",
            ),
            (
                Mode::MissingRecorder,
                "recorder membership has no measured physical layout",
            ),
            (
                Mode::LobDimension,
                "information register dimension physical key",
            ),
            (
                Mode::ReservedProperty,
                "duplicate information register XDTO property",
            ),
            (
                Mode::SharedCollision,
                "duplicate information register XDTO property",
            ),
            (
                Mode::NonBooleanOption,
                "functional option requires a boolean store",
            ),
            (
                Mode::OptionDimension,
                "functional option location has no represented physical store",
            ),
        ] {
            let mixed = matches!(
                mode,
                Mode::MultiRecorder | Mode::NonBooleanOption | Mode::OptionDimension
            );
            let input = member_source_input(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                MemberSource {
                    information_registers: Some(mode),
                    common_attributes: (mode == Mode::SharedCollision)
                        .then_some(common_attributes::Mode::Automatic),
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
                format!("{error:#}").contains(expected),
                "{profile:?}/{mode:?}: {error:#}"
            );
        }
    }
}

/// Native CF loading preserves dormant physical property encodings which its
/// own XML export intentionally projects to their effective values. The four
/// existing Coverage objects reproduce these layouts on both platform profiles.
#[test]
fn native_dormant_property_projection_does_not_change_register_service_plan() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_metadata_model::metadata_model::types::{empty_string_value, undefined};

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let canonical = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                information_registers: Some(Mode::All),
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let expected = plan(&canonical, &opts).unwrap();
        let mut staged = canonical.clone();
        let ids = [
            "6d4bfb3f-02e2-5c4b-8542-a237fdea6851", // CovNetworkOptions (Boolean)
            "b079a06b-dd92-5fbf-83f2-b3f5c0edeac4", // CovDefinedResourceTemplate (defined)
            "fc53d574-bedf-5127-92e3-6cf0fa374461", // CovResourceStorageTemplate (ValueStorage)
            "276a8c7b-ab8c-530a-8755-b7fe20fc4b6f", // CovMainFilterOnPeriod_true
        ];
        fn slot<'a>(tree: &'a mut Brace, path: &[usize]) -> &'a mut Brace {
            path.iter()
                .fold(tree, |node, &index| &mut node.as_list_mut().unwrap()[index])
        }
        for (i, id) in ids.iter().enumerate() {
            let mut row = parse_row_strict(&inflate(&staged.staged_rows[*id]).unwrap()).unwrap();
            if i < 3 {
                let fill = slot(&mut row, &[3, 2, 0, 1, 19]);
                assert_eq!(*fill, undefined());
                *fill = empty_string_value();
            } else {
                let flag = slot(&mut row, &[1, 23]);
                assert_eq!(*flag, Brace::flag(false));
                *flag = Brace::flag(true);
            }
            staged
                .staged_rows
                .insert((*id).into(), deflate(&serialize_row(&row)).unwrap());
        }
        let actual = plan(&staged, &opts).unwrap_or_else(|error| panic!("{profile:?}: {error:#}"));
        assert_eq!(
            format!("{:?}", expected.schema),
            format!("{:?}", actual.schema)
        );
        // Compare every typed service cache; their independently generated
        // version stamps are intentionally not stable across publications.
        for key in ibcmd_restructure::service_cache::CACHE_ORDER {
            let digest =
                |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
                    let row = plan.params.iter().find(|r| r.name == *key).unwrap();
                    Sha256::digest(inflate(&row.bytes).unwrap())
                };
            assert_eq!(digest(&expected), digest(&actual), "{profile:?}/{key}");
        }

        // Projection must not hide malformed FillValue framing, invalid
        // Boolean atoms, or unrelated unrepresented fields on the same row.
        for (id, path, invalid) in [
            (
                ids[0],
                &[3, 2, 0, 1, 19][..],
                Brace::list(vec![Brace::str("S"), Brace::str(""), Brace::num(99)]),
            ),
            (ids[3], &[1, 23][..], Brace::num(2)),
            (ids[0], &[1, 0][..], Brace::num(999)),
        ] {
            let mut corrupt = staged.clone();
            let mut row = parse_row_strict(&inflate(&corrupt.staged_rows[id]).unwrap()).unwrap();
            *slot(&mut row, path) = invalid;
            corrupt
                .staged_rows
                .insert(id.into(), deflate(&serialize_row(&row)).unwrap());
            assert!(
                plan(&corrupt, &opts).is_err(),
                "{profile:?}: accepted corrupt register {id} at {path:?}"
            );
        }
    }
}
