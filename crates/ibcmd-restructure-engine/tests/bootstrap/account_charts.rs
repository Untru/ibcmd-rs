//! Native first-publication ChartOfAccounts controls, sourced from the
//! existing generated Coverage variants on both profiles.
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

const KIND: &str = "ChartOfAccounts";
const CLASS: &str = "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed";
const TABLE: &str = "Acc";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    AllShared,
    ChartFirstShared,
    ZeroCode,
    Legacy,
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
pub(super) fn legacy_path(profile: BootstrapProfile) -> PathBuf {
    public(profile)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("corpus-legacy-compat81-configuration/native/ChartsOfAccounts/CovLegacyCoa.xml")
}
pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    if mode == Mode::Legacy {
        let data = std::fs::read(legacy_path(profile)).unwrap();
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<ChartOfAccounts>CovLegacyCoa</ChartOfAccounts></ChildObjects>",
            )
            .into_bytes();
        files.push((
            source.join("ChartsOfAccounts/CovLegacyCoa.xml"),
            Arc::new(data),
        ));
        return;
    }
    let tree = public(profile);
    let config =
        MetadataXml::parse(&std::fs::read(tree.join("Configuration.xml")).unwrap()).unwrap();
    let owners = config.object().unwrap().child("ChildObjects").unwrap();
    let names = if mode == Mode::AllShared {
        owners
            .children_named(KIND)
            .map(|o| o.text.as_str())
            .collect::<Vec<_>>()
    } else {
        vec!["CovTemplate"]
    };
    assert_eq!(names.len(), if mode == Mode::AllShared { 16 } else { 1 });
    let mut children = String::new();
    for name in names {
        children.push_str(&format!("<{KIND}>{name}</{KIND}>"));
        let relative = format!("ChartsOfAccounts/{name}.xml");
        let mut xml = std::fs::read_to_string(tree.join(&relative)).unwrap();
        if mode == Mode::ZeroCode {
            xml = xml.replace("<CodeLength>9</CodeLength>", "<CodeLength>0</CodeLength>");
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
            account_charts: Some(mode),
            compatibility_override: (mode == Mode::Legacy).then_some("Version8_1"),
            common_attributes: matches!(mode, Mode::AllShared | Mode::ChartFirstShared)
                .then_some(common_attribute_source::Mode::Automatic),
            ..Default::default()
        },
    )
    .0
}
fn normalize(node: &mut Brace, table: &str, shared: &str) {
    match node {
        Brace::List(items) => {
            for item in items {
                normalize(item, table, shared);
            }
        }
        Brace::Str(value) if value == table => *value = "Acc".into(),
        Brace::Str(value) if value == shared => *value = "Fld".into(),
        _ => {}
    }
}

#[test]
fn account_charts_generate_exact_measured_schema_xdto_and_named_types() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Plain, Mode::AllShared] {
            let input = staged(profile, mode);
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
            let ids = descriptor_names(&input, KIND);
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let types = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
            let shared = if mode == Mode::AllShared {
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
            let mut numbers = Vec::new();
            let mut tables = Vec::new();
            let mut refs = Vec::new();
            let mut object_blocks = Vec::new();
            for id in &ids {
                let owner = registry.records.iter().find(|o| o.uuid == *id).unwrap();
                assert_eq!(registry.classes[owner.kind], CLASS);
                let number = result.names.number_of(id, TABLE).unwrap();
                numbers.push(number);
                let table = format!("{TABLE}{number}");
                let view = result.schema.named(&table).unwrap();
                let fields = view.fields().unwrap();
                let indexes = view.indexes().unwrap();
                let mut expected_fields = vec![
                    "ID",
                    "Version",
                    "Marked",
                    "PredefinedID",
                    "ParentID",
                    "Code",
                    "Description",
                ];
                let ordered = owner.name == "CovOrderLength_5";
                if ordered {
                    expected_fields.push("OrderField");
                }
                expected_fields.extend(["Kind", "OffBalance"]);
                if let Some(shared) = &shared {
                    expected_fields.push(shared);
                }
                assert_eq!(
                    fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
                    expected_fields
                );
                let mut expected_indexes = vec![
                    "ByPredefinedIDNotUniq",
                    "ByCode",
                    "ByParentCode",
                    "ByDescr",
                    "ByParentDescr",
                ];
                if ordered {
                    expected_indexes.extend(["ByOrder", "ByParentOrder"]);
                }
                assert_eq!(
                    indexes.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
                    expected_indexes
                );
                if let Some(shared) = &shared {
                    let mut raw = result
                        .schema
                        .tables()
                        .iter()
                        .find(|n| n.as_list().unwrap()[0].as_str() == Some(table.as_str()))
                        .unwrap()
                        .clone();
                    normalize(&mut raw, &table, shared);
                    raw.as_list_mut().unwrap()[2] = Brace::num(0);
                    tables.push(raw);
                }
                let fixture = MetadataXml::parse(
                    &std::fs::read(
                        public(profile).join(format!("ChartsOfAccounts/{}.xml", owner.name)),
                    )
                    .unwrap(),
                )
                .unwrap();
                let info = fixture.object().unwrap().child("InternalInfo").unwrap();
                let expected = [
                    "Object",
                    "Ref",
                    "Selection",
                    "List",
                    "Manager",
                    "ExtDimensionTypes",
                    "ExtDimensionTypesRow",
                ]
                .iter()
                .enumerate()
                .map(|(slot, category)| {
                    let named = info
                        .children_named("GeneratedType")
                        .find(|g| g.attr("category") == Some(category))
                        .unwrap();
                    (
                        named.child_text("TypeId").unwrap().to_owned(),
                        named.child_text("ValueId").unwrap().to_owned(),
                        slot as u32,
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
                    .find(|e| e.object == *id)
                    .unwrap();
                assert_eq!(
                    actual
                        .types
                        .iter()
                        .map(|s| (s.type_id.clone(), s.value_id.clone(), s.index))
                        .collect::<Vec<_>>(),
                    expected
                );
                for (set, identity) in [
                    ("ac606d60-0209-4159-8e4c-794bc091ce38", &expected[1].0),
                    ("71b5c8fd-60d6-4b3f-abd6-99e41a45d05c", &expected[0].0),
                    ("280f5f0e-9c8a-49cc-bf6d-4d296cc17a63", &expected[1].0),
                ] {
                    assert!(
                        types
                            .sets
                            .iter()
                            .find(|(key, _)| key == set)
                            .unwrap()
                            .1
                            .iter()
                            .any(|member| member_id(member) == Some(identity))
                    );
                }
                let named = names.entries.iter().find(|n| n.object == *id).unwrap();
                assert_eq!(named.name, format!("{KIND}.{}", owner.name));
                let t = named.table.as_ref().unwrap();
                assert_eq!(t.number, number);
                assert_eq!(t.type_id, expected[1].0);
                let props = &help.entries.iter().find(|h| h.key == *id).unwrap().props;
                let expected_props = if owner.name == "CovQuickChoice_true" {
                    vec!["10", "3"]
                } else {
                    vec!["3"]
                };
                assert_eq!(
                    props.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
                    expected_props
                );
                let ref_name = format!("name=\"ChartOfAccountsRef.{}\"", owner.name);
                refs.push(
                    xdto.xml
                        .split_inclusive("\r\n")
                        .find(|line| line.contains(&ref_name))
                        .unwrap(),
                );
                let start = xdto
                    .xml
                    .find(&format!(
                        "<objectType name=\"ChartOfAccountsObject.{}\">",
                        owner.name
                    ))
                    .unwrap();
                let tail = &xdto.xml[start..];
                let end = start + tail.find("</objectType>").unwrap() + "</objectType>\r\n".len();
                let block = &xdto.xml[start - 2..end];
                object_blocks.push(block);
                assert_eq!(block.contains("name=\"Order\""), ordered);
                assert!(block.contains("type=\"d4p1:AccountType\""));
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|group| group.table() != format!("_{table}"))
                );
            }
            assert!(numbers.windows(2).all(|pair| pair[0] + 1 == pair[1]));
            if mode == Mode::AllShared {
                assert_eq!(
                    format!("{:x}", Sha256::digest(serialize_row(&Brace::list(tables)))),
                    "a03606e103846bf3ffe46153dfc887c5b6a795b83ff0d524b09f37627e4eb32f"
                );
                assert_eq!(
                    format!(
                        "{:x}",
                        Sha256::digest(
                            refs.into_iter()
                                .chain(object_blocks)
                                .collect::<String>()
                                .as_bytes()
                        )
                    ),
                    "6295fbd1be4b77c07bfb28f3d4723850eb172f7a1f61426f12e7b73d0c13b1df"
                );
                let catalog = descriptor_names(&input, "Catalog")[0].clone();
                assert_eq!(
                    result.names.number_of(&catalog, "Reference").unwrap(),
                    numbers.last().unwrap() + 1
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "initial account charts refused: {}",
        failures.join("; ")
    );
}

#[test]
fn account_charts_match_first_shared_field_and_refuse_unmeasured_zero_code_layouts() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let shared = staged(profile, Mode::ChartFirstShared);
        let result = plan(
            &shared,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        assert_eq!(
            result
                .names
                .number_of(&descriptor_names(&shared, KIND)[0], "Acc"),
            Some(53)
        );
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
                .named("Acc53")
                .unwrap()
                .fields()
                .unwrap()
                .iter()
                .any(|f| f.name == "Fld54" && !f.nullable)
        );
        let error = plan(
            &staged(profile, Mode::ZeroCode),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(
            format!("{error:#}")
                .contains("unmeasured zero account chart code or description length"),
            "{profile:?}: {error:#}"
        );
        let mut input = staged(profile, Mode::Plain);
        let id = descriptor_names(&input, KIND)[0].clone();
        let mut raw = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        raw.as_list_mut().unwrap().push(Brace::num(987));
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
            .is_err()
        );
    }
}

#[test]
fn legacy_predefined_account_matches_tracked_native_file_postimage() {
    use ibcmd_restructure::initial::{InitialDateTime, InitialValue};
    use ibcmd_restructure_engine::restructure::bootstrap::plan_file_exchange;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = staged(profile, Mode::Legacy);
        let owner = &descriptor_names(&input, KIND)[0];
        let key = format!("{owner}.9");
        // Measured in tests/fixtures/file-infobase/compat81-mixed-case.1CD.gz.
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(inflate(&input.staged_rows[&key]).unwrap())
            ),
            "4ffa1d6b0c4217008091b77bcd88d5518a0d789083b8f7f28049a8e6ddcd8435"
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let clock = InitialDateTime::new([2026, 1, 1, 0, 0, 0]).unwrap();
        let result = plan_file_exchange(&input, &opts, clock).unwrap();
        assert!(result.asset_rows.contains(&key));
        let table = format!("Acc{}", result.names.number_of(owner, TABLE).unwrap());
        let mut raw = result
            .schema
            .tables()
            .iter()
            .find(|t| t.as_list().unwrap()[0].as_str() == Some(&table))
            .unwrap()
            .clone();
        normalize(&mut raw, &table, "unused");
        raw.as_list_mut().unwrap()[2] = Brace::num(0);
        assert_eq!(
            format!("{:x}", Sha256::digest(serialize_row(&raw))),
            "6b99eed75c56008269bbf0a4cc26d93d35e8e625d2cadb635662b7d3d20983e7"
        );
        let seed = result
            .initial_rows
            .iter()
            .find(|group| group.table() == format!("_{table}"))
            .unwrap();
        assert_eq!(
            seed.rows(),
            [vec![
                InitialValue::Reference([
                    179, 234, 71, 246, 133, 97, 208, 236, 91, 179, 23, 125, 166, 243, 85, 92
                ]),
                InitialValue::FileRowVersion,
                InitialValue::Boolean(false),
                InitialValue::Boolean(true),
                InitialValue::Reference([0; 16]),
                InitialValue::Text("01".into()),
                InitialValue::Text("CovAccount".into()),
                InitialValue::UnsignedDecimal(0),
                InitialValue::Boolean(false),
            ]]
        );
        use ibcmd_restructure_engine::restructure::bootstrap::{
            plan_mssql_exchange, plan_postgres_first,
        };
        for (candidate, version) in [
            (
                plan_mssql_exchange(&input, &opts, clock).unwrap(),
                InitialValue::SqlServerRowVersion,
            ),
            (
                plan_postgres_first(&input, &opts).unwrap(),
                InitialValue::PostgresRowVersion,
            ),
        ] {
            let records = candidate
                .initial_rows
                .iter()
                .find(|group| group.table() == format!("_{table}"))
                .unwrap();
            let mut expected = seed.rows()[0].clone();
            expected[1] = version;
            assert_eq!(records.rows(), [expected]);
        }
    }
}

#[test]
fn legacy_account_rejects_unknown_row_aliases_and_bad_widths() {
    use ibcmd_restructure_engine::restructure::bootstrap::plan_postgres_first;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = staged(profile, Mode::Legacy);
        let owner = descriptor_names(&input, KIND)[0].clone();
        let key = format!("{owner}.9");
        let original = String::from_utf8(inflate(&input.staged_rows[&key]).unwrap()).unwrap();
        for changed in [
            original.replace("a6f3555c-177d-5bb3-b3ea-47f68561d0ec", &owner),
            original.replace("\"01\"", "\"0123456789\""),
            original.replace("\"CovAccount\"", "\"MoreThanTwentyFiveCharactersHere\""),
            original.replace("{\"B\",0}", "{\"B\",1}"),
            original.replace("{\"N\",0}", "{\"N\",1}"),
            format!("{original}{{0}}"),
        ] {
            assert_ne!(changed, original);
            input
                .staged_rows
                .insert(key.clone(), deflate(changed.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            assert!(plan_postgres_first(&input, &opts).is_err());
        }
        input.staged_rows.insert(
            key.clone(),
            deflate(original.replace("\"01\"", "\"02\"").as_bytes()).unwrap(),
        );
        regenerate_versions(&mut input);
        let changed = plan_postgres_first(&input, &opts).unwrap();
        let table = format!("_Acc{}", changed.names.number_of(&owner, TABLE).unwrap());
        let seed = changed
            .initial_rows
            .iter()
            .find(|g| g.table() == table)
            .unwrap();
        assert_eq!(
            seed.rows()[0][5],
            ibcmd_restructure::initial::InitialValue::Text("02".into())
        );
    }
}
