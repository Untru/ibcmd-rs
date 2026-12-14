//! Measured native initial calculation charts in combined Coverage.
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
const CHART_CLASS: &str = "30b100d6-b29f-47ac-aec7-cb8ca8a54767";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    PlainChart,
    AllShared,
}

pub(super) fn public(profile: BootstrapProfile) -> PathBuf {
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
    let names = if mode == Mode::AllShared {
        declared
            .children_named(CHART)
            .map(|child| child.text.as_str())
            .collect::<Vec<_>>()
    } else {
        vec!["CovTemplate"]
    };
    for name in names {
        let relative = format!("ChartsOfCalculationTypes/{name}.xml");
        let bytes = std::fs::read(tree.join(&relative)).unwrap();
        files.push((source.join(&relative), Arc::new(bytes)));
        children.push_str(&format!("<{CHART}>{name}</{CHART}>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn staged(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    let mixed = mode != Mode::PlainChart;
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            calculation_charts: Some(mode),
            common_attributes: mixed.then_some(common_attribute_source::Mode::Automatic),
            ..Default::default()
        },
    )
    .0
}

pub(super) fn normalize_schema(
    schema: &ibcmd_restructure::schema::DbSchema,
    prefix: &str,
) -> Vec<Brace> {
    fn normalize(node: &mut Brace, prefixes: &[&str]) {
        match node {
            Brace::List(items) => items.iter_mut().for_each(|item| normalize(item, prefixes)),
            Brace::Str(value) => {
                for &prefix in prefixes {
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
            let prefixes: &[&str] = match prefix {
                "CKinds" => &["CKindsDN", "CKinds", "Fld"],
                "CRg" => &["CKinds", "CRg", "Document", "Fld"],
                _ => panic!("unknown relation prefix {prefix}"),
            };
            normalize(&mut raw, prefixes);
            raw.as_list_mut().unwrap()[2] = Brace::num(0);
            Some(raw)
        })
        .collect()
}

pub(super) fn xdto_blocks(xml: &str, prefixes: &[&str]) -> String {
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
fn initial_calculation_charts_match_measured_native_contracts() {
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
            assert_eq!(
                chart_ids.len(),
                if mode == Mode::AllShared { 12 } else { 1 }
            );
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let xml = XdtoModel::parse(&cache(rows::XDTO)).unwrap().xml;
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let expected_slots = &[0, 1, 2, 3, 4, 5, 6, 9, 10, 7, 8][..];
            let categories = &[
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
            ][..];
            for id in &chart_ids {
                let tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
                let object = object_names(CHART, &tree).unwrap();
                let entry = index
                    .section(CHART_CLASS)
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
                    assert_eq!(slot.type_id, generated.type_id, "{CHART}/{id}/{category}");
                    assert_eq!(slot.value_id, generated.value_id, "{CHART}/{id}/{category}");
                }
                let record = registry.records.iter().find(|r| r.uuid == *id).unwrap();
                assert_eq!(registry.classes[record.kind], CHART_CLASS);
                let number = result.names.number_of(id, "CKinds").unwrap();
                let name = format!("CKinds{number}");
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
                assert_eq!(named.type_id, entry.types[1].type_id.as_str());
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|r| r.table() != format!("_{name}"))
                );
                let families = [
                    ("593cd424-0877-470d-91f9-b90a982059b4", 1),
                    ("58624d2c-d2af-4161-bd55-e2c2e2f2c0e6", 0),
                    ("280f5f0e-9c8a-49cc-bf6d-4d296cc17a63", 1),
                ];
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
            } else {
                let row = xml
                    .split("<objectType name=\"LeadingCalculationTypesRow.CovTemplate\">")
                    .nth(1)
                    .unwrap()
                    .split("</objectType>")
                    .next()
                    .unwrap();
                assert!(row.contains(
                    "name=\"CalculationType\" type=\"d4p1:ChartOfCalculationTypesRef.CovTemplate\""
                ));
                assert_eq!(
                    result
                        .names
                        .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
                    Some(55)
                );
                assert_eq!(result.names.max, 55);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "native calculation charts refused: {failures:?}"
    );
}

#[test]
fn calculation_chart_rejects_generated_alias() {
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
        let mut candidate = staged(profile, Mode::AllShared);
        let owner = descriptor_names(&candidate, CHART)[0].clone();
        let mut row = parse_row_strict(&inflate(&candidate.staged_rows[&owner]).unwrap()).unwrap();
        let names = object_names(CHART, &row).unwrap();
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
