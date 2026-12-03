//! Measured native initial calculation charts and registers in combined Coverage.
use super::*;
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict, serialize_row},
    export::object_names,
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    names_tables::NamesTables,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
    xdto_types::XdtoModel,
};

const CHART: &str = "ChartOfCalculationTypes";
const REGISTER: &str = "CalculationRegister";
const CHART_CLASS: &str = "30b100d6-b29f-47ac-aec7-cb8ca8a54767";
const REGISTER_CLASS: &str = "f2de87a8-64e5-45eb-a22d-b3aedab050e7";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    PlainChart,
    AllShared,
    MissingRecorder,
    MultilineLf,
    MultilineCrlf,
}

fn public(profile: BootstrapProfile) -> PathBuf {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ))
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let tree = public(profile);
    let cfg_bytes = std::fs::read(tree.join("Configuration.xml")).unwrap();
    let cfg = MetadataXml::parse(&cfg_bytes).unwrap();
    let declared = cfg.object().unwrap().child("ChildObjects").unwrap();
    let mut children = String::new();
    for (kind, folder) in [
        (CHART, "ChartsOfCalculationTypes"),
        (REGISTER, "CalculationRegisters"),
    ] {
        if mode == Mode::PlainChart && kind == REGISTER {
            continue;
        }
        let names = if mode != Mode::PlainChart {
            declared
                .children_named(kind)
                .map(|child| child.text.as_str())
                .collect::<Vec<_>>()
        } else {
            vec!["CovCalculationTypes"]
        };
        for name in names {
            let relative = format!("{folder}/{name}.xml");
            let mut bytes = std::fs::read(tree.join(&relative)).unwrap();
            if kind == REGISTER && matches!(mode, Mode::MultilineLf | Mode::MultilineCrlf) {
                let eol = if mode == Mode::MultilineCrlf {
                    "\r\n"
                } else {
                    "\n"
                };
                let mut xml = String::from_utf8(bytes).unwrap();
                for (property, prefix) in [("Synonym", "Synonym"), ("ListPresentation", "Line")] {
                    let localized = format!(
                        "<{property}><v8:item><v8:lang>ru</v8:lang><v8:content>{prefix} one{eol}{prefix} two &#13;{eol}{prefix} three &amp; &quot;quote&quot;</v8:content></v8:item></{property}>"
                    );
                    xml = xml.replace(&format!("<{property}/>"), &localized);
                }
                bytes = xml.into_bytes();
            }
            files.push((source.join(&relative), Arc::new(bytes)));
            children.push_str(&format!("<{kind}>{name}</{kind}>"));
        }
    }
    if !matches!(mode, Mode::PlainChart | Mode::MissingRecorder) {
        let relative = "Documents/CovCalculationRecorder.xml";
        files.push((
            source.join(relative),
            Arc::new(std::fs::read(tree.join(relative)).unwrap()),
        ));
        children.push_str("<Document>CovCalculationRecorder</Document>");
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn staged(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    let mixed = mode != Mode::PlainChart;
    member_source_input(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        MemberSource {
            calculation_families: Some(mode),
            common_attributes: mixed.then_some(common_attributes::Mode::Automatic),
            ..Default::default()
        },
    )
}

fn normalize_schema(schema: &ibcmd_restructure::schema::DbSchema, prefix: &str) -> Vec<Brace> {
    fn normalize(node: &mut Brace) {
        match node {
            Brace::List(items) => items.iter_mut().for_each(normalize),
            Brace::Str(value) => {
                for prefix in ["CKindsDN", "CKinds", "CRg", "Document", "Fld", "Acc"] {
                    if value.strip_prefix(prefix).is_some_and(|suffix| {
                        !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                    }) {
                        *value = prefix.to_owned();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    schema
        .tables()
        .iter()
        .filter_map(|row| {
            let name = ibcmd_restructure::schema::TableView::new(row)
                .unwrap()
                .name();
            if !name.starts_with(prefix) || name == "CKindsOpt" {
                return None;
            }
            let mut raw = row.clone();
            normalize(&mut raw);
            raw.as_list_mut().unwrap()[2] = Brace::num(0);
            Some(raw)
        })
        .collect()
}

fn xdto_blocks(xml: &str, prefixes: &[&str]) -> String {
    let mut result = String::new();
    let mut capture = false;
    for line in xml.split_inclusive('\n') {
        if line.starts_with("\t\t<valueType ") || line.starts_with("\t\t<objectType ") {
            capture = prefixes
                .iter()
                .any(|prefix| line.contains(&format!("name=\"{prefix}")));
            if capture {
                result.push_str(line);
            }
            if line.ends_with("/>\r\n") {
                capture = false;
            }
        } else if capture {
            result.push_str(line);
            if line.starts_with("\t\t</objectType>") || line.starts_with("\t\t</valueType>") {
                capture = false;
            }
        }
    }
    result
}

#[test]
fn initial_calculation_chart_and_register_match_measured_native_contracts() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::PlainChart, Mode::AllShared] {
            let input = staged(profile, mode);
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let result = match plan(&input, &opts) {
                Ok(plan) => plan,
                Err(e) => {
                    failures.push(format!("{profile:?}/{mode:?}: {e:#}"));
                    continue;
                }
            };
            let chart_ids = descriptor_names(&input, CHART);
            let reg_ids = if mode == Mode::AllShared {
                descriptor_names(&input, REGISTER)
            } else {
                Vec::new()
            };
            assert_eq!(
                chart_ids.len(),
                if mode == Mode::AllShared { 12 } else { 1 }
            );
            assert_eq!(reg_ids.len(), if mode == Mode::AllShared { 4 } else { 0 });
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let xml = XdtoModel::parse(&cache(rows::XDTO)).unwrap().xml;
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            for (kind, class, ids, expected_slots, categories, table_kind) in [
                (
                    CHART,
                    CHART_CLASS,
                    &chart_ids,
                    &[0, 1, 2, 3, 4, 5, 6, 9, 10, 7, 8][..],
                    &[
                        "Object",
                        "Ref",
                        "Selection",
                        "List",
                        "Manager",
                        "DisplacingCalculationTypes",
                        "DisplacingCalculationTypesRow",
                        "LeadingCalculationTypes",
                        "LeadingCalculationTypesRow",
                        "BaseCalculationTypes",
                        "BaseCalculationTypesRow",
                    ][..],
                    "CKinds",
                ),
                (
                    REGISTER,
                    REGISTER_CLASS,
                    &reg_ids,
                    &[0, 1, 2, 3, 4, 5, 6][..],
                    &[
                        "Record",
                        "Manager",
                        "Selection",
                        "List",
                        "RecordSet",
                        "RecordKey",
                        "Recalcs",
                    ][..],
                    "CRg",
                ),
            ] {
                for id in ids {
                    let tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
                    let object = object_names(kind, &tree).unwrap();
                    let entry = index
                        .section(class)
                        .unwrap()
                        .entries
                        .iter()
                        .find(|r| r.object == *id)
                        .unwrap();
                    assert_eq!(
                        entry
                            .types
                            .iter()
                            .map(|slot| slot.index)
                            .collect::<Vec<_>>(),
                        expected_slots
                    );
                    for (slot, category) in entry.types.iter().zip(categories) {
                        let generated = object
                            .types
                            .iter()
                            .find(|g| g.category == *category)
                            .unwrap();
                        assert_eq!(slot.type_id, generated.type_id, "{kind}/{id}/{category}");
                        assert_eq!(slot.value_id, generated.value_id, "{kind}/{id}/{category}");
                    }
                    let record = registry.records.iter().find(|r| r.uuid == *id).unwrap();
                    assert_eq!(registry.classes[record.kind], class);
                    let number = result.names.number_of(id, table_kind).unwrap();
                    let name = format!("{table_kind}{number}");
                    let table = result.schema.named(&name).unwrap();
                    assert_eq!(table.number().unwrap(), number);
                    let named = names
                        .entries
                        .iter()
                        .find(|r| r.object == *id)
                        .unwrap()
                        .table
                        .as_ref()
                        .unwrap();
                    assert_eq!(named.number, number);
                    assert_eq!(
                        named.type_id,
                        if kind == CHART {
                            entry.types[1].type_id.as_str()
                        } else {
                            "00000000-0000-0000-0000-000000000000"
                        }
                    );
                    assert!(
                        result
                            .initial_rows
                            .iter()
                            .all(|r| r.table() != format!("_{name}"))
                    );
                    let families = if kind == CHART {
                        vec![
                            ("593cd424-0877-470d-91f9-b90a982059b4", 1),
                            ("58624d2c-d2af-4161-bd55-e2c2e2f2c0e6", 0),
                            ("280f5f0e-9c8a-49cc-bf6d-4d296cc17a63", 1),
                        ]
                    } else {
                        vec![("7d1d8e6f-ac14-4591-9de5-ac13d7220fa9", 4)]
                    };
                    for (set, slot) in families {
                        assert!(
                            sets.sets
                                .iter()
                                .find(|(key, _)| key == set)
                                .unwrap()
                                .1
                                .iter()
                                .any(|m| member_id(m) == Some(&entry.types[slot].type_id))
                        );
                    }
                }
            }
            if mode == Mode::AllShared {
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(serialize_row(&Brace::list(normalize_schema(
                            &result.schema,
                            "CKinds"
                        ))))
                    ),
                    "cf74dd34bb4e532e16205da787b92ffc125170b52969dca53e672d19527b23ab"
                );
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(serialize_row(&Brace::list(normalize_schema(
                            &result.schema,
                            "CRg"
                        ))))
                    ),
                    "0c21a2dc92e6608b607757ffd0b468ba925d326fd01f5d65b92262177b4a1b8d"
                );
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(
                            xdto_blocks(
                                &xml,
                                &[
                                    "ChartOfCalculationTypesRef.",
                                    "ChartOfCalculationTypesObject.",
                                    "LeadingCalculationTypesRow.",
                                    "DisplacingCalculationTypesRow.",
                                    "BaseCalculationTypesRow."
                                ]
                            )
                            .as_bytes()
                        )
                    ),
                    "cf4b335b6a565ceb97c273457894186d1ec56f1e1a932595a3fdca5bfbefb24c"
                );
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(
                            xdto_blocks(
                                &xml,
                                &[
                                    "CalculationRegisterRecord.",
                                    "CalculationRegisterRecordSet.",
                                    "CalculationRegisterRecordKey."
                                ]
                            )
                            .as_bytes()
                        )
                    ),
                    "8639f5e66fe7674d17d0b070bac4a8675fd53d7a0710d7312f65b007b73d7d00"
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "native calculation families refused: {failures:?}"
    );
}

#[test]
fn calculation_initial_graph_rejects_missing_recorder_and_generated_alias() {
    fn replace_uuid(node: &mut Brace, from: &str, to: &str) {
        match node {
            Brace::Atom(value) if value == from => *value = to.into(),
            Brace::List(items) => items
                .iter_mut()
                .for_each(|item| replace_uuid(item, from, to)),
            _ => {}
        }
    }
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let missing = staged(profile, Mode::MissingRecorder);
        let Err(err) = plan(&missing, &opts) else {
            panic!("missing recorder accepted");
        };
        assert!(
            format!("{err:#}").contains("calculation register has no declared recorder"),
            "{err:#}"
        );
        let mut candidate = staged(profile, Mode::AllShared);
        let owner = descriptor_names(&candidate, REGISTER)[0].clone();
        let mut row = parse_row_strict(&inflate(&candidate.staged_rows[&owner]).unwrap()).unwrap();
        let names = object_names(REGISTER, &row).unwrap();
        replace_uuid(&mut row, &names.types[1].type_id, &names.types[0].type_id);
        candidate
            .staged_rows
            .insert(owner, deflate(&serialize_row(&row)).unwrap());
        regenerate_versions(&mut candidate);
        assert!(
            plan(&candidate, &opts).is_err(),
            "duplicate generated type accepted"
        );
    }
}

#[test]
fn calculation_register_localized_cache_retains_native_line_breaks() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::MultilineLf, Mode::MultilineCrlf] {
            let result = plan(
                &staged(profile, mode),
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let stored_eol = if mode == Mode::MultilineCrlf {
                "\r\r\n"
            } else {
                "\r\n"
            };
            for (key, prefix) in [(rows::REGISTRY, "Synonym"), (rows::SYNONYMS, "Line")] {
                let expected = format!(
                    "{prefix} one{stored_eol}{prefix} two \r{stored_eol}{prefix} three & \"\"quote\"\""
                );
                let raw = String::from_utf8(
                    inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    raw.matches(&expected).count(),
                    4,
                    "{profile:?}/{mode:?}/{key}"
                );
            }
        }
    }
}

#[test]
fn mixed_initial_physical_families_follow_native_family_phases() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                calculation_families: Some(Mode::AllShared),
                characteristic_charts: Some(characteristic_charts::Mode::AllShared),
                account_charts: Some(account_charts::Mode::AllShared),
                business_task: Some(business_task::Mode::Full),
                common_attributes: Some(common_attributes::Mode::Automatic),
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
        let numbers = |kind: &str, table: &str| {
            descriptor_names(&input, kind)
                .into_iter()
                .map(|id| result.names.number_of(&id, table).unwrap())
                .collect::<Vec<_>>()
        };
        let chrcs = numbers("ChartOfCharacteristicTypes", "Chrc");
        let accounts = numbers("ChartOfAccounts", "Acc");
        let kinds = numbers(CHART, "CKinds");
        let regs = numbers(REGISTER, "CRg");
        let processes = numbers("BusinessProcess", "BPr");
        let points = numbers("BusinessProcess", "BPrPoints");
        let tasks = numbers("Task", "Task");
        assert_eq!(chrcs.len(), 16);
        assert_eq!(accounts.len(), 16);
        assert_eq!(kinds.len(), 12);
        assert_eq!(regs.len(), 4);
        assert_eq!(processes.len(), 17);
        assert_eq!(tasks.len(), 14);
        assert!(
            processes
                .iter()
                .zip(&points)
                .all(|(process, point)| point == &(process + 1))
        );
        assert!(kinds.iter().max() < processes.iter().min());
        assert!(points.iter().max() < tasks.iter().min());
        assert!(chrcs.iter().max() < kinds.iter().min());
        assert!(accounts.iter().max() < chrcs.iter().min());
        assert!(kinds.iter().max() < regs.iter().min());
        let names = NamesTables::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::NAMES_TABLES)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let first = |kind: &str| {
            names
                .entries
                .iter()
                .position(|entry| entry.name.starts_with(&format!("{kind}.")))
                .unwrap()
        };
        assert!(first("ChartOfCharacteristicTypes") < first(CHART));
        assert!(first("ChartOfCharacteristicTypes") < first("ChartOfAccounts"));
        assert!(first("ChartOfCharacteristicTypes") < first("BusinessProcess"));
        assert!(first("BusinessProcess") < first("Task"));
        assert!(first("Task") < first("ChartOfAccounts"));
        assert!(first("ChartOfAccounts") < first(CHART));
        assert!(first(CHART) < first(REGISTER));
        let xml = XdtoModel::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::XDTO)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap()
        .xml;
        assert!(
            xml.find("ChartOfCharacteristicTypesRef.") < xml.find("ChartOfCalculationTypesRef.")
        );
        assert!(xml.find("ChartOfAccountsRef.") < xml.find("ChartOfCharacteristicTypesRef."));
        assert!(xml.find("ChartOfAccountsObject.") < xml.find("ChartOfCharacteristicTypesObject."));
        for (first, second) in [
            ("BusinessProcessRef.", "TaskRef."),
            ("TaskRef.", "ChartOfAccountsRef."),
            ("BusinessProcessObject.", "TaskObject."),
            ("TaskObject.", "ChartOfAccountsObject."),
        ] {
            assert!(
                xml.find(first).unwrap() < xml.find(second).unwrap(),
                "{first} must precede {second}"
            );
        }
        assert!(
            xml.find("ChartOfCharacteristicTypesObject.")
                < xml.find("ChartOfCalculationTypesObject.")
        );
        assert!(
            xml.find("ChartOfCalculationTypesObject.") < xml.find("CalculationRegisterRecord.")
        );
    }
}
