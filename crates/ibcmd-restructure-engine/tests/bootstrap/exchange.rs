//! First publication of the two pinned exchange plan sets.
use super::*;
use ibcmd_restructure::{
    initial::{InitialDateTime, InitialValue},
    schema::SqlType,
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    ExchangeSeed, plan_file_exchange, plan_mssql_exchange, plan_with_exchange,
};

const PLANS: &[&str] = &[
    "CovTemplate",
    "CovUseStandardCommands_false",
    "CovCodeLength_36",
    "CovDescriptionLength_150",
    "CovDescriptionLength_250",
    "CovQuickChoice_true",
    "CovDistributedInfoBase_true",
    "CovIncludeHelpInContents_true",
    "CovObjectPresentation_Cov",
    "CovListPresentation_Cov",
    "CovUpdateDataHistoryImmediatelyAfterWrite_true",
    "CovExecuteAfterWriteDataHistoryVersionProcessing_true",
];

fn plans(profile: BootstrapProfile) -> impl Iterator<Item = &'static str> {
    let palette: &[&str] = match profile {
        BootstrapProfile::Platform83 => &[],
        BootstrapProfile::Platform85 => &["CovCommandPlan", "CovNavigationPlan"],
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    PLANS.iter().chain(palette).copied()
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let public = business_task::public(profile);
    let mut children = String::new();
    for name in plans(profile) {
        let relative = format!("ExchangePlans/{name}.xml");
        let xml = std::fs::read(public.join(&relative)).unwrap();
        files.push((source.join(&relative), Arc::new(xml)));
        children.push_str(&format!("<ExchangePlan>{name}</ExchangePlan>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
        .into_bytes();
}

fn input(profile: BootstrapProfile) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            exchange: true,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn initial_exchange_plans_have_distinct_nodes_and_one_registration() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let clock = InitialDateTime::new([2026, 12, 3, 14, 30, 0]).unwrap();
        assert!(plan(&input, &opts).is_err(), "missing backend clock");
        for (result, expected) in [
            (
                plan_file_exchange(&input, &opts, clock),
                InitialValue::FileRowVersion,
            ),
            (
                plan_mssql_exchange(&input, &opts, clock),
                InitialValue::SqlServerRowVersion,
            ),
            (
                plan_with_exchange(&input, &opts, ExchangeSeed::Postgres(clock), false),
                InitialValue::PostgresRowVersion,
            ),
        ] {
            let result = result.unwrap();
            let nodes = result
                .initial_rows
                .iter()
                .filter(|row| row.table().starts_with("_Node"))
                .collect::<Vec<_>>();
            assert_eq!(nodes.len(), plans(profile).count());
            let mut ids = std::collections::BTreeSet::new();
            let mut predefined = std::collections::BTreeSet::new();
            for seed in &nodes {
                let [values] = seed.rows() else {
                    panic!("expected one current node")
                };
                assert!(ids.insert(&values[0]));
                assert!(predefined.insert(&values[7]));
                assert_eq!(values[1], expected);
                assert_eq!(values[8], InitialValue::LogicalDateTime(clock));
            }
            for (column, width) in [("_Code", 36), ("_Description", 150), ("_Description", 250)] {
                assert!(nodes.iter().any(|row| {
                    row.columns()
                        .iter()
                        .any(|c| c.name == column && c.sql_type == SqlType::NVarChar(width))
                }));
            }
            for name in ["_ConfigChngR", "_ConfigChngR_ExtProps"] {
                assert_eq!(
                    result
                        .created_tables
                        .iter()
                        .filter(|table| table.name == name)
                        .count(),
                    1
                );
            }
        }
    }
}

#[test]
fn sql_server_exchange_accepts_the_combined_language_pair_for_each_writer() {
    let clock = InitialDateTime::new([2026, 12, 3, 14, 30, 0]).unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let (missing, existing) = match profile {
            BootstrapProfile::Platform83 => ("en", "ru"),
            BootstrapProfile::Platform85 => ("ru", "en"),
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
        };
        let source = |code, compatibility_override| {
            source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    exchange: true,
                    second_language: Some(code),
                    compatibility_override,
                    ..Default::default()
                },
            )
            .0
        };
        let input = source(missing, None);
        let plan = plan_mssql_exchange(&input, &opts, clock).unwrap();
        assert_eq!(
            plan.initial_rows
                .iter()
                .filter(|r| r.table().starts_with("_Node"))
                .count(),
            plans(profile).count()
        );
        assert_eq!(descriptor_names(&input, "Language").len(), 2);
        for code in ["de", existing] {
            let other = source(code, None);
            let Err(error) = plan_mssql_exchange(&other, &opts, clock) else {
                panic!("unmeasured or duplicate language pair")
            };
            assert!(
                format!("{error:#}").to_lowercase().contains("language"),
                "{error:#}"
            );
        }
        let old = source(missing, Some("Version8_3_24"));
        assert!(plan_mssql_exchange(&old, &opts, clock).is_err());
    }
}

#[test]
fn initial_exchange_rejects_unrepresented_content() {
    let profile = BootstrapProfile::Platform85;
    let mut input = input(profile);
    let opts = BootstrapOptions {
        profile,
        ..options()
    };
    let clock = InitialDateTime::new([2026, 12, 3, 14, 30, 0]).unwrap();
    let xml = std::fs::read(business_task::public(profile).join("ExchangePlans/CovTemplate.xml"))
        .unwrap();
    let document = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&xml).unwrap();
    let id = document.object().unwrap().attr("uuid").unwrap();
    input.staged_rows.insert(
        format!("{id}.1"),
        deflate(format!("{{1,1,{id},1}}").as_bytes()).unwrap(),
    );
    regenerate_versions(&mut input);
    let Err(error) = plan_file_exchange(&input, &opts, clock) else {
        panic!("unrepresented change registration")
    };
    assert!(
        format!("{error:#}").contains("registered objects"),
        "{error:#}"
    );
}

#[test]
fn exchange_nodes_store_shared_fields_and_use_the_shared_index_identity() {
    use common_attribute_source::Mode;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let clock = InitialDateTime::new([2026, 12, 3, 14, 30, 0]).unwrap();
        for (mode, id, indexed) in [
            (Mode::Automatic, 0x820002, false),
            (Mode::PlainIndex, 0x820001, true),
        ] {
            let input = source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    exchange: true,
                    common_attributes: Some(mode),
                    ..Default::default()
                },
            )
            .0;
            let owner = uuid::Uuid::from_u128(id).to_string();
            for result in [
                plan_file_exchange(&input, &opts, clock),
                plan_mssql_exchange(&input, &opts, clock),
                plan_with_exchange(&input, &opts, ExchangeSeed::Postgres(clock), false),
            ] {
                let output = result.unwrap();
                let field = output.names.number_of(&owner, "Fld").unwrap();
                let index = output.names.number_of(&owner, "ByField");
                assert_eq!(index.is_some(), indexed);
                let mut seen = 0;
                for node in output
                    .initial_rows
                    .iter()
                    .filter(|row| row.table().starts_with("_Node"))
                {
                    seen += 1;
                    let [values] = node.rows() else {
                        panic!("expected one seeded node")
                    };
                    assert_eq!(node.columns().len(), values.len());
                    assert_eq!(node.columns().last().unwrap().name, format!("_Fld{field}"));
                    assert_eq!(values.last(), Some(&InitialValue::EmptyString));
                    if let Some(n) = index {
                        let schema = output
                            .schema
                            .named(node.table().trim_start_matches('_'))
                            .unwrap();
                        assert!(
                            schema
                                .indexes()
                                .unwrap()
                                .iter()
                                .any(|idx| idx.name == format!("ByField{n}")
                                    && idx.fields == [format!("Fld{field}"), "ID".to_owned()])
                        );
                    }
                }
                assert_eq!(seen, plans(profile).count());
            }
        }
    }
}
