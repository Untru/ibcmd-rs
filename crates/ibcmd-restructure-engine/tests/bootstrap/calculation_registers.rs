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

use super::calculation_charts::{normalize_schema, public, xdto_blocks};
const REGISTER: &str = "CalculationRegister";

const REGISTER_CLASS: &str = "f2de87a8-64e5-45eb-a22d-b3aedab050e7";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    AllShared,
    MissingRecorder,
    MultilineLf,
    MultilineCrlf,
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
    for child in declared.children_named(REGISTER) {
        let name = &child.text;
        let relative = format!("CalculationRegisters/{name}.xml");
        let mut bytes = std::fs::read(tree.join(&relative)).unwrap();
        if matches!(mode, Mode::MultilineLf | Mode::MultilineCrlf) {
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
        children.push_str(&format!("<{REGISTER}>{name}</{REGISTER}>"));
    }
    if mode != Mode::MissingRecorder {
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
    source_with_additions(
        profile,
        false,
        Some(1),
        true,
        None,
        SourceAdditions {
            calculation_charts: Some(calculation_charts::Mode::AllShared),
            calculation_registers: Some(mode),
            common_attributes: Some(common_attribute_source::Mode::Automatic),
            ..Default::default()
        },
    )
    .0
}

#[test]
fn initial_calculation_chart_and_register_match_measured_native_contracts() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mode = Mode::AllShared;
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
        let reg_ids = descriptor_names(&input, REGISTER);
        assert_eq!(reg_ids.len(), 4);
        let cache = |key: &str| {
            inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
        };
        let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
        let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
        let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
        let xml = XdtoModel::parse(&cache(rows::XDTO)).unwrap().xml;
        let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
        let kind = REGISTER;
        let class = REGISTER_CLASS;
        let table_kind = "CRg";
        let expected_slots = &[0, 1, 2, 3, 4, 5, 6][..];
        let categories = &[
            "Record",
            "Manager",
            "Selection",
            "List",
            "RecordSet",
            "RecordKey",
            "Recalcs",
        ][..];
        let table_of = |name: &str, kind: &str| {
            let owner = registry.records.iter().find(|r| r.name == name).unwrap();
            format!(
                "{kind}{}",
                result.names.number_of(&owner.uuid, kind).unwrap()
            )
        };
        let chart = table_of("CovCalculationTypes", "CKinds");
        let recorder = table_of("CovCalculationRecorder", "Document");
        for id in &reg_ids {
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
            let fields = table.fields().unwrap();
            for (name, target) in [("Recorder", &recorder), ("CalcKind", &chart)] {
                let field = fields.iter().find(|f| f.name == name).unwrap();
                assert_eq!(field.types.len(), 1);
                assert_eq!(field.types[0].tag, "R");
                assert_eq!(&field.types[0].reference, target);
            }
            let named = names
                .entries
                .iter()
                .find(|r| r.object == *id)
                .unwrap()
                .table
                .as_ref()
                .unwrap();
            assert_eq!(named.number, number);
            assert_eq!(named.type_id, "00000000-0000-0000-0000-000000000000");
            assert!(
                result
                    .initial_rows
                    .iter()
                    .all(|r| r.table() != format!("_{name}"))
            );
            let families = [("7d1d8e6f-ac14-4591-9de5-ac13d7220fa9", 4)];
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
