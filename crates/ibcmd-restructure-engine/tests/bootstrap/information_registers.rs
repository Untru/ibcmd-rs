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
        Mode::Plain => vec!["CovTemplate".to_owned()],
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
        Mode::Option => vec!["CovNetworkOptions".to_owned()],
    };
    for name in names {
        children.push_str(&format!(
            "<InformationRegister>{name}</InformationRegister>"
        ));
        files.push((
            source.join(format!("InformationRegisters/{name}.xml")),
            Arc::new(std::fs::read(folder.join(format!("{name}.xml"))).unwrap()),
        ));
    }
    if matches!(mode, Mode::Recorders | Mode::All) {
        children.push_str("<Document>CovRsRecorder</Document>");
        files.push((
            source.join("Documents/CovRsRecorder.xml"),
            Arc::new(std::fs::read(public.join("Documents/CovRsRecorder.xml")).unwrap()),
        ));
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
    if mode == Mode::Option {
        let xml = std::fs::read_to_string(public.join("FunctionalOptions/CovNetworkOption.xml"))
            .unwrap()
            .replace("Catalog.CovNetworkAlpha", "Catalog.CovTemplate")
            .replace(
                "<xr:Object>Catalog.CovNetworkConsumer.Attribute.Mixed</xr:Object>",
                "",
            );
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
        ] {
            let mixed = mode != Mode::Plain;
            let input = member_source_input(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                MemberSource {
                    information_registers: Some(mode),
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
