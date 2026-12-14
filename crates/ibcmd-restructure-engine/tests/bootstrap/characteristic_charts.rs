//! First-publication layouts independently measured in both frozen public
//! Coverage profiles (English and Russian first apply).
use super::*;
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict, serialize_row},
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps,
    names_tables::NamesTables,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
    xdto_types::XdtoModel,
};

use ibcmd_restructure_engine::restructure::caches::xdto_types::{RefNames, attribute_property};
#[test]
fn measured_namespace_writer_preserves_core_attribute_bytes() {
    for (id, typ) in [
        ("e199ca70-93cf-46ce-a54b-6edc88c3a296", "ValueStorage"),
        ("fc01b5df-97fe-449b-83d4-218a090e681e", "UUID"),
    ] {
        let pattern =
            parse_row_strict(format!("{{\"Pattern\",{{\"#\",{id}}}}}").as_bytes()).unwrap();
        for optional in [false, true] {
            let lower = if optional { " lowerBound=\"0\"" } else { "" };
            assert_eq!(
                attribute_property("Value", &pattern, optional, &RefNames::default()).unwrap(),
                format!(
                    "\t\t\t<property xmlns:d4p1=\"http://v8.1c.ru/8.1/data/core\" name=\"Value\" type=\"d4p1:{typ}\"{lower}/>\r\n"
                )
            );
        }
    }
}

const KIND: &str = "ChartOfCharacteristicTypes";
const CLASS: &str = "82a1b659-b220-4d94-a9bd-14d757b95a48";
const TABLE: &str = "Chrc";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    AllShared,
    ChartFirstShared,
    UnsupportedType,
    ZeroCode,
    HierarchyFoldersOff,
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
    let config =
        MetadataXml::parse(&std::fs::read(tree.join("Configuration.xml")).unwrap()).unwrap();
    let objects = config.object().unwrap().child("ChildObjects").unwrap();
    let mut children = String::new();
    let names = if mode == Mode::AllShared {
        objects
            .children_named(KIND)
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
    } else {
        vec!["CovTemplate"]
    };
    assert_eq!(names.len(), if mode == Mode::AllShared { 16 } else { 1 });
    for name in names {
        children.push_str(&format!("<{KIND}>{name}</{KIND}>"));
        let relative = format!("ChartsOfCharacteristicTypes/{name}.xml");
        let mut xml = std::fs::read_to_string(tree.join(&relative)).unwrap();
        match mode {
            Mode::UnsupportedType => {
                let begin = xml.find("<Type>").unwrap();
                let end = xml.find("</Type>").unwrap() + "</Type>".len();
                xml.replace_range(begin..end, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
            }
            Mode::ZeroCode => {
                xml = xml.replace("<CodeLength>9</CodeLength>", "<CodeLength>0</CodeLength>")
            }
            Mode::HierarchyFoldersOff => {
                xml = xml
                    .replace("<Hierarchical>false", "<Hierarchical>true")
                    .replace("<FoldersOnTop>true", "<FoldersOnTop>false")
            }
            _ => {}
        }
        files.push((source.join(relative), Arc::new(xml.into_bytes())));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn staged(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    let mixed = mode == Mode::AllShared;
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            characteristic_charts: Some(mode),
            common_attributes: matches!(mode, Mode::AllShared | Mode::ChartFirstShared)
                .then_some(common_attribute_source::Mode::Automatic),
            ..Default::default()
        },
    )
    .0
}

/// The native TypeIndex order differs from XML/descriptor generated-pair
/// order for Manager and Characteristic. Check the actual pair IDs against
/// public source categories, not just the vector of numeric indices.
#[test]
fn native_characteristic_type_index_pairs_match_named_fixture_categories() {
    let mut mismatches = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = staged(profile, Mode::AllShared);
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let cache = |key: &str| {
            inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
        };
        let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
        let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
        let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
        for id in descriptor_names(&input, KIND) {
            let owner = registry.records.iter().find(|r| r.uuid == id).unwrap();
            let xml = MetadataXml::parse(
                &std::fs::read(
                    public(profile).join(format!("ChartsOfCharacteristicTypes/{}.xml", owner.name)),
                )
                .unwrap(),
            )
            .unwrap();
            let info = xml.object().unwrap().child("InternalInfo").unwrap();
            let expected = [
                ("Object", 0),
                ("Ref", 1),
                ("Selection", 2),
                ("List", 3),
                ("Manager", 5),
                ("Characteristic", 4),
            ]
            .into_iter()
            .map(|(category, index)| {
                let named = info
                    .children_named("GeneratedType")
                    .find(|g| g.attr("category") == Some(category))
                    .unwrap();
                (
                    named.child_text("TypeId").unwrap().to_owned(),
                    named.child_text("ValueId").unwrap().to_owned(),
                    index,
                )
            })
            .collect::<Vec<_>>();
            let actual = index
                .sections
                .iter()
                .find(|s| s.class == CLASS)
                .unwrap()
                .entries
                .iter()
                .find(|e| e.object == id)
                .unwrap();
            let actual = actual
                .types
                .iter()
                .map(|s| (s.type_id.clone(), s.value_id.clone(), s.index))
                .collect::<Vec<_>>();
            if actual != expected {
                mismatches.push(format!(
                    "{profile:?}/{}: wrong named TypeIndex pair at Manager or Characteristic",
                    owner.name
                ));
            }
            let characteristic_id = &expected[5].0;
            let pattern = sets
                .sets
                .iter()
                .find(|(key, _)| key == characteristic_id)
                .unwrap();
            assert_eq!(pattern.1, vec![parse_row_strict(b"{\"S\",10,1}").unwrap()]);
            assert!(sets.sets.iter().all(|(key, _)| key != &expected[4].0));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} named TypeIndex mismatches: {}",
        mismatches.len(),
        mismatches.join("; ")
    );
}

#[test]
fn chart_first_common_field_allocation_matches_native() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = staged(profile, Mode::ChartFirstShared);
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let owner = &descriptor_names(&input, KIND)[0];
        assert_eq!(result.names.number_of(owner, TABLE), Some(53));
        assert_eq!(
            result
                .names
                .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld"),
            Some(54)
        );
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(55)
        );
        assert_eq!(result.names.max, 56);
        assert!(
            result
                .schema
                .named("Chrc53")
                .unwrap()
                .fields()
                .unwrap()
                .iter()
                .any(|f| f.name == "Fld54" && !f.nullable)
        );
    }
}

#[test]
fn characteristic_charts_generate_measured_full_schema_and_service_caches() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Plain, Mode::AllShared] {
            let input = staged(profile, mode);
            let ids = descriptor_names(&input, KIND);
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
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let type_index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
            let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
            let mut allocated = Vec::new();
            let mut characteristic_ids = Vec::new();
            let mut reference_blocks = Vec::new();
            let mut object_blocks = Vec::new();
            let mut normalized_tables = Vec::new();
            for id in &ids {
                let owner = registry.records.iter().find(|r| r.uuid == *id).unwrap();
                assert_eq!(registry.classes[owner.kind], CLASS);
                let number = result.names.number_of(id, TABLE).unwrap();
                allocated.push(number);
                let table_name = format!("{TABLE}{number}");
                let physical = result
                    .created_tables
                    .iter()
                    .find(|r| r.name == format!("_{table_name}"))
                    .unwrap();
                assert!(
                    physical
                        .columns
                        .iter()
                        .any(|c| c.name.eq_ignore_ascii_case("_TYPE") && c.nullable)
                );
                let table = result.schema.named(&table_name).unwrap();
                let fields = table.fields().unwrap();
                let indexes = table.indexes().unwrap();
                let hierarchical = owner.name == "CovHierarchical_true";
                let fixed = owner.name == "CovCodeAllowedLength_Fixed";
                let desc = match owner.name.as_str() {
                    "CovDescriptionLength_100" => 100,
                    "CovDescriptionLength_150" => 150,
                    _ => 25,
                };
                let mut field_names = vec!["ID", "Version", "Marked", "PredefinedID"];
                if hierarchical {
                    field_names.extend(["ParentID", "Folder"]);
                }
                field_names.extend(["Code", "Description", "Type"]);
                let common_name = if mode == Mode::AllShared {
                    Some(format!(
                        "Fld{}",
                        result
                            .names
                            .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld")
                            .unwrap()
                    ))
                } else {
                    None
                };
                if let Some(common) = &common_name {
                    field_names.push(common);
                    // Normalize only the dynamic table and shared field
                    // identities, not any part of the physical shape.
                    fn normalize(node: &mut Brace, table: &str, shared: &str) {
                        match node {
                            Brace::List(items) => {
                                for item in items {
                                    normalize(item, table, shared);
                                }
                            }
                            Brace::Str(value) if value == table => *value = "Chrc".into(),
                            Brace::Str(value) if value == shared => *value = "Fld".into(),
                            _ => {}
                        }
                    }
                    let mut raw = result
                        .schema
                        .tables()
                        .iter()
                        .find(|node| {
                            node.as_list().unwrap()[0].as_str() == Some(table_name.as_str())
                        })
                        .unwrap()
                        .clone();
                    normalize(&mut raw, &table_name, common);
                    raw.as_list_mut().unwrap()[2] = Brace::num(0);
                    normalized_tables.push(raw);
                }
                assert_eq!(
                    fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
                    field_names
                );
                assert_eq!(
                    fields.iter().find(|f| f.name == "Code").unwrap().types[0].a,
                    9 + (if fixed { 0 } else { 1u64 << 31 })
                );
                assert_eq!(
                    fields
                        .iter()
                        .find(|f| f.name == "Description")
                        .unwrap()
                        .types[0]
                        .a,
                    desc + (1u64 << 31)
                );
                assert!(fields.iter().find(|f| f.name == "Type").unwrap().nullable);
                assert_eq!(
                    fields.iter().find(|f| f.name == "Type").unwrap().types[0].a,
                    1u64 << 31
                );
                let mut expected_indexes = vec![
                    ("ByPredefinedIDNotUniq", false, vec!["PredefinedID"]),
                    ("ByCode", true, vec!["Code", "ID"]),
                    ("ByDescr", true, vec!["Description", "ID"]),
                ];
                if hierarchical {
                    expected_indexes.extend([
                        (
                            "ByParentCode",
                            true,
                            vec!["ParentID", "Folder", "Code", "ID"],
                        ),
                        (
                            "ByParentDescr",
                            true,
                            vec!["ParentID", "Folder", "Description", "ID"],
                        ),
                    ]);
                }
                assert_eq!(
                    indexes
                        .iter()
                        .map(|x| (
                            x.name.as_str(),
                            x.unique,
                            x.fields.iter().map(String::as_str).collect::<Vec<_>>()
                        ))
                        .collect::<Vec<_>>(),
                    expected_indexes
                );
                let generated = type_index
                    .sections
                    .iter()
                    .find(|s| s.class == CLASS)
                    .unwrap()
                    .entries
                    .iter()
                    .find(|r| r.object == *id)
                    .unwrap();
                assert_eq!(
                    generated.types.iter().map(|s| s.index).collect::<Vec<_>>(),
                    [0, 1, 2, 3, 5, 4]
                );
                let object = &generated.types[0].type_id;
                let reference = &generated.types[1].type_id;
                let custom = &generated.types[5].type_id;
                characteristic_ids.push(custom.clone());
                for (key, expected) in [
                    ("99892482-ed55-4fb5-a7f7-20888820a758", reference),
                    ("8f03014d-120b-4706-a0d8-d914e8fb56f3", object),
                    ("280f5f0e-9c8a-49cc-bf6d-4d296cc17a63", reference),
                ] {
                    assert!(
                        sets.sets
                            .iter()
                            .find(|(k, _)| k == key)
                            .unwrap()
                            .1
                            .iter()
                            .any(|m| member_id(m) == Some(expected))
                    );
                }
                let pattern = &sets.sets.iter().find(|(k, _)| k == custom).unwrap().1;
                assert_eq!(pattern, &vec![parse_row_strict(b"{\"S\",10,1}").unwrap()]);
                let named = names.entries.iter().find(|n| n.object == *id).unwrap();
                assert_eq!(named.name, format!("{KIND}.{}", owner.name));
                assert_eq!(named.table.as_ref().unwrap().number, number);
                assert_eq!(named.table.as_ref().unwrap().type_id, *reference);
                let hp = help.entries.iter().find(|h| h.key == *id).unwrap();
                let mut props = vec!["2", "5"];
                if owner.name == "CovQuickChoice_true" {
                    props.push("10");
                }
                props.push("3");
                assert_eq!(
                    hp.props.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
                    props
                );
                assert_eq!(hp.props[0].1, parse_row_strict(b"{\"N\",1}").unwrap());
                assert_eq!(
                    hp.props[1].1,
                    Brace::list(vec![Brace::str("B"), Brace::flag(hierarchical)])
                );
                assert!(
                    xdto.xml
                        .contains(&format!("ChartOfCharacteristicTypesRef.{}", owner.name))
                );
                let object_start = xdto
                    .xml
                    .find(&format!(
                        "<objectType name=\"ChartOfCharacteristicTypesObject.{}\">",
                        owner.name
                    ))
                    .unwrap();
                let object_block = &xdto.xml[object_start..];
                let object_block = &object_block[..object_block.find("</objectType>").unwrap()];
                assert!(object_block.contains("name=\"ValueType\""));
                assert!(object_block.contains("TypeDescription\""));
                assert_eq!(object_block.contains("name=\"IsFolder\""), hierarchical);
                assert_eq!(
                    object_block.contains("name=\"CovAutoUse_Use\""),
                    mode == Mode::AllShared
                );
                let ref_name = format!("name=\"ChartOfCharacteristicTypesRef.{}\"", owner.name);
                let ref_line = xdto
                    .xml
                    .split_inclusive("\r\n")
                    .find(|line| line.contains(&ref_name))
                    .unwrap();
                reference_blocks.push(ref_line);
                object_blocks.push(
                    &xdto.xml[object_start - 2
                        ..object_start + object_block.len() + "</objectType>\r\n".len()],
                );
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|group| group.table() != format!("_{table_name}"))
                );
            }
            if mode == Mode::AllShared {
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(serialize_row(&Brace::list(normalized_tables)))
                    ),
                    "5b0b0e2e2236aedf209de9128af5035f61703f8ca642476c0018d9c38e6f147c",
                    "normalized whole native chart schema"
                );
                let chart_types = reference_blocks
                    .into_iter()
                    .chain(object_blocks)
                    .collect::<String>();
                assert_eq!(
                    format!("{:x}", Sha256::digest(chart_types.as_bytes())),
                    "fa5322baef223247b6ec70086a8075d6f6925a57d15beeba1578c08d236c3647",
                    "exact native chart XDTO reference and object blocks"
                );
            }
            assert!(allocated.windows(2).all(|n| n[0] + 1 == n[1]));
            let end = sets
                .sets
                .iter()
                .position(|(k, _)| k == "8f03014d-120b-4706-a0d8-d914e8fb56f3")
                .unwrap()
                + 1;
            assert_eq!(
                sets.sets[end..end + characteristic_ids.len()]
                    .iter()
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>(),
                characteristic_ids.iter().collect::<Vec<_>>()
            );
        }
    }
    assert!(
        failures.is_empty(),
        "initial characteristic charts refused: {}",
        failures.join("; ")
    );
}

#[test]
fn unmeasured_characteristic_chart_physical_layouts_fail_before_plan() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, expected) in [
            (
                Mode::UnsupportedType,
                "unmeasured characteristic chart type pattern",
            ),
            (Mode::ZeroCode, "unmeasured zero characteristic chart"),
            (
                Mode::HierarchyFoldersOff,
                "unmeasured characteristic chart hierarchical folder ordering",
            ),
        ] {
            let input = staged(profile, mode);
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
        let mut input = staged(profile, Mode::Plain);
        let id = descriptor_names(&input, KIND)[0].clone();
        let mut raw = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        raw.as_list_mut().unwrap().push(Brace::num(999));
        input
            .staged_rows
            .insert(id, deflate(&serialize_row(&raw)).unwrap());
        assert!(
            plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                }
            )
            .is_err(),
            "accepted an unknown chart descriptor field"
        );
    }
}
