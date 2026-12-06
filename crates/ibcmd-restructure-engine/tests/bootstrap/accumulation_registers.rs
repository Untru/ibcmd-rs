//! Synthetic first-publication accumulation-register controls.
use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::{
    brace::parse_row,
    initial::InitialValue,
    schema::{PhysicalTable, SqlType},
    service_cache::rows,
};
use ibcmd_restructure_engine::restructure::caches::{
    names_tables::NamesTables,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
};

use accumulation_register_source::{
    AMOUNT, BASE, Case, DETAIL, DIM_DATE, DIM_TEXT, RECORDER, SECOND_RECORDER, SPLIT, TURNOVER,
    names,
};

fn input(profile: BootstrapProfile, mode: Case) -> BootstrapInput {
    let mixed = mode == Case::Composition;
    source_with_additions(
        profile,
        false,
        Some(1),
        true,
        None,
        SourceAdditions {
            enums: mixed,
            constants: mixed,
            information_registers: mixed.then_some(information_register_source::Case::Recorders),
            accumulation_registers: Some(mode),
            ..Default::default()
        },
    )
    .0
}
fn public(profile: BootstrapProfile) -> PathBuf {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{version}/combined/native"
    ))
}
fn table<'a>(tables: &'a [PhysicalTable], name: &str) -> &'a PhysicalTable {
    tables
        .iter()
        .find(|table| table.name == name)
        .unwrap_or_else(|| panic!("missing physical relation {name}"))
}

fn recorder_entries(bytes: &[u8]) -> Vec<(String, Vec<String>)> {
    let tree = parse_row(bytes).unwrap();
    let section = tree.as_list().unwrap()[1].as_list().unwrap();
    let count = section[0].as_atom().unwrap().parse::<usize>().unwrap();
    let mut tail = &section[1..];
    let mut entries = Vec::new();
    for _ in 0..count {
        let [key, owners, rest @ ..] = tail else {
            panic!("invalid recorder owner map")
        };
        let count = owners.as_atom().unwrap().parse::<usize>().unwrap();
        let ids = rest[..count]
            .iter()
            .map(|id| id.as_atom().unwrap().to_owned())
            .collect();
        entries.push((key.as_atom().unwrap().to_owned(), ids));
        tail = &rest[count..];
    }
    assert!(tail.is_empty());
    entries
}

#[test]
fn accumulation_register_first_publication_builds_movement_totals_and_options() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mode in accumulation_register_source::CONTROL_CASES
            .iter()
            .copied()
            .filter(|mode| matches!(mode, Case::Plain | Case::All))
        {
            let input = input(profile, mode);
            let result = match plan(&input, &options) {
                Ok(plan) => plan,
                Err(error) => {
                    refused.push(format!("{profile:?}/{mode:?}: {error:#}"));
                    continue;
                }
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
            let names_table = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let types = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let register_owners = recorder_entries(&cache(rows::OWNER_MAP));
            let public = public(profile);
            let recorder = std::fs::read(public.join(format!("Documents/{RECORDER}.xml"))).unwrap();
            let recorder = MetadataXml::parse(&recorder).unwrap();
            let recorder = recorder.object().unwrap().attr("uuid").unwrap();
            let mut main_last = 0;
            let mut option_first = u64::MAX;
            for name in names(mode) {
                let xml = std::fs::read(public.join(format!("AccumulationRegisters/{name}.xml")))
                    .unwrap();
                let xml = MetadataXml::parse(&xml).unwrap();
                let object = xml.object().unwrap();
                let owner = object.attr("uuid").unwrap();
                let resource = object
                    .child("ChildObjects")
                    .unwrap()
                    .child("Resource")
                    .unwrap()
                    .attr("uuid")
                    .unwrap();
                let n = result.names.number_of(owner, "AccumRg").unwrap();
                let field = result.names.number_of(resource, "Fld").unwrap();
                let main = table(&result.created_tables, &format!("_AccumRg{n}"));
                main_last = main_last.max(n).max(field);
                assert_eq!(main.indexes.len(), 2);
                assert!(main.indexes[0].unique && main.indexes[0].clustered);
                assert!(main.indexes[1].unique && !main.indexes[1].clustered);
                assert_eq!(
                    main.indexes[0].columns,
                    ["_Period", "_RecorderRRef", "_LineNo"]
                );
                assert_eq!(main.indexes[1].columns, ["_RecorderRRef", "_LineNo"]);
                let field_name = format!("_Fld{field}");
                assert_eq!(
                    main.columns
                        .iter()
                        .find(|col| col.name == field_name)
                        .unwrap()
                        .sql_type,
                    SqlType::Numeric(10, 0)
                );
                assert_eq!(
                    main.columns.iter().any(|col| col.name == "_RecordKind"),
                    name != TURNOVER
                );
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|rows| rows.table() != main.name)
                );
                let names = names_table
                    .entries
                    .iter()
                    .filter(|entry| entry.object == owner)
                    .map(|entry| (entry.a, entry.b))
                    .collect::<Vec<_>>();
                assert_eq!(
                    names,
                    if name == TURNOVER {
                        vec![(1, 0), (4, 1)]
                    } else {
                        vec![(1, 0), (4, 1), (3, 1), (5, 1)]
                    }
                );
                let generated = index
                    .sections
                    .iter()
                    .flat_map(|section| &section.entries)
                    .find(|entry| entry.object == owner)
                    .unwrap();
                assert_eq!(
                    generated
                        .types
                        .iter()
                        .map(|slot| slot.index)
                        .collect::<Vec<_>>(),
                    [0, 1, 2, 3, 4, 5]
                );
                let record_set = &generated.types[4].type_id;
                let bucket = types
                    .sets
                    .iter()
                    .find(|(id, _)| id == "8c14f598-c69f-412d-bc22-8bd651798244")
                    .unwrap();
                assert!(
                    bucket
                        .1
                        .iter()
                        .any(|member| member_id(member) == Some(record_set.as_str()))
                );
                assert_eq!(
                    register_owners
                        .iter()
                        .find(|(id, _)| id == owner)
                        .unwrap()
                        .1,
                    [recorder]
                );
                if name == TURNOVER {
                    assert!(result.names.number_of(owner, "AccumRgT").is_none());
                    assert!(
                        result
                            .names
                            .number_of(&Uuid::nil().to_string(), "AccumRgAggDims")
                            .is_some()
                    );
                    assert!(
                        result
                            .created_tables
                            .iter()
                            .any(|t| t.name == "_AccumRgAggDims")
                    );
                    for kind in [
                        "AccumRgAggGridK",
                        "AccumRgAggOptK",
                        "AccumRgDlK",
                        "AccumRgBfK",
                        "AccumRgSt",
                    ] {
                        let number = result.names.number_of(owner, kind).unwrap();
                        main_last = main_last.max(number);
                        let relation = table(&result.created_tables, &format!("_{kind}{number}"));
                        assert!(
                            result
                                .initial_rows
                                .iter()
                                .all(|rows| rows.table() != relation.name)
                        );
                    }
                } else {
                    let totals = result.names.number_of(owner, "AccumRgT").unwrap();
                    main_last = main_last.max(totals);
                    let totals = table(&result.created_tables, &format!("_AccumRgT{totals}"));
                    assert_eq!(
                        totals
                            .columns
                            .iter()
                            .find(|col| col.name == field_name)
                            .unwrap()
                            .sql_type,
                        SqlType::Numeric(16, 0)
                    );
                    assert_eq!(
                        totals.columns.iter().any(|col| col.name == "_Splitter"),
                        name == SPLIT
                    );
                    assert_eq!(
                        totals.indexes[0].columns,
                        if name == SPLIT {
                            vec!["_Period", "_Splitter"]
                        } else {
                            vec!["_Period"]
                        }
                    );
                    assert!(
                        result
                            .initial_rows
                            .iter()
                            .all(|rows| rows.table() != totals.name)
                    );
                }
                let option_number = result.names.number_of(owner, "AccumRgOpt").unwrap();
                option_first = option_first.min(option_number);
                let options_table = table(
                    &result.created_tables,
                    &format!("_AccumRgOpt{option_number}"),
                );
                assert_eq!(options_table.columns.len(), 9);
                assert_eq!(options_table.indexes[0].columns, ["_RegID"]);
                let seed = result
                    .initial_rows
                    .iter()
                    .find(|rows| rows.table() == options_table.name);
                if name == SPLIT {
                    let rows = seed.unwrap().rows();
                    assert_eq!(rows.len(), 1);
                    assert_eq!(
                        rows[0][0],
                        InitialValue::Binary16(Uuid::parse_str(owner).unwrap().to_bytes_le())
                    );
                    assert_eq!(rows[0][1], InitialValue::EmptyDateTime);
                    assert_eq!(rows[0][2], InitialValue::Boolean(true));
                    assert_eq!(rows[0][3], InitialValue::UnsignedDecimal(9));
                    assert_eq!(rows[0][4], InitialValue::UnsignedDecimal(1));
                    assert_eq!(rows[0][5], InitialValue::UnsignedDecimal(0));
                    assert_eq!(
                        serde_json::to_value(&rows[0][6]).unwrap(),
                        serde_json::json!({"kind":"LogicalDateTime","value":[3999,11,1,0,0,0]})
                    );
                    assert_eq!(rows[0][7], InitialValue::Boolean(true));
                    assert_eq!(rows[0][8], InitialValue::EmptyDateTime);
                } else {
                    assert!(seed.is_none());
                }
            }
            assert!(
                option_first > main_last,
                "native options form a separate allocation pass"
            );
        }
    }
    assert!(
        refused.is_empty(),
        "valid accumulation register controls refused: {refused:?}"
    );
}

#[test]
fn accumulation_register_refuses_empty_recorder_membership() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        assert!(
            plan(
                &input(profile, Case::MissingRecorder),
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
fn accumulation_register_rejects_split_index_resource_domain_and_reserved_type_drift() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = input(profile, Case::SplitMembers);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        assert!(plan(&input, &options).is_ok());
        let id = descriptor_names(&input, "AccumulationRegister")
            .pop()
            .unwrap();
        for (path, value, reason) in [
            (&[7, 2, 0, 3][..], Brace::num(1), "indexed totals-splitting"),
            (
                &[5, 2, 0, 1, 1, 2][..],
                Brace::list(vec![
                    Brace::str("Pattern"),
                    Brace::list(vec![Brace::str("S"), Brace::num(12), Brace::num(1)]),
                ]),
                "resource",
            ),
            (
                &[1, 1][..],
                Brace::uuid("8c14f598-c69f-412d-bc22-8bd651798244"),
                "identity",
            ),
        ] {
            let mut candidate = input.clone();
            let mut row = parse_row_strict(&inflate(&candidate.staged_rows[&id]).unwrap()).unwrap();
            let target = path.iter().fold(&mut row, |node, &index| {
                &mut node.as_list_mut().unwrap()[index]
            });
            *target = value;
            candidate
                .staged_rows
                .insert(id.clone(), deflate(&serialize_row(&row)).unwrap());
            let preimage = candidate.staged_rows.clone();
            let error = plan(&candidate, &options).unwrap_err();
            assert!(
                format!("{error:#}").contains(reason),
                "{profile:?} / {path:?}: {error:#}"
            );
            assert_eq!(candidate.staged_rows, preimage);
        }
    }
}

#[test]
fn accumulation_register_member_storage_and_index_contracts() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Case::MembersBalance,
            Case::MembersTurnover,
            Case::SplitMembers,
            Case::Indexed,
            Case::IndexedPlain,
            Case::TurnoverNoTotals,
            Case::TurnoverReference,
            Case::BalanceExcluded,
            Case::BooleanResource,
        ] {
            let candidate = input(profile, mode);
            let result = plan(
                &candidate,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap_or_else(|error| panic!("{profile:?}/{mode:?}: {error:#}"));
            let xml = std::fs::read(
                public(profile).join(format!("AccumulationRegisters/{}.xml", names(mode)[0])),
            )
            .unwrap();
            let xml = MetadataXml::parse(&xml).unwrap();
            let object = xml.object().unwrap();
            let owner = object.attr("uuid").unwrap();
            let resource = object
                .child("ChildObjects")
                .unwrap()
                .child("Resource")
                .unwrap()
                .attr("uuid")
                .unwrap();
            let number = result.names.number_of(owner, "AccumRg").unwrap();
            let main = table(&result.created_tables, &format!("_AccumRg{number}"));
            let resource_field =
                format!("_Fld{}", result.names.number_of(resource, "Fld").unwrap());
            let lookup = |id| {
                format!(
                    "_Fld{}",
                    result
                        .names
                        .number_of(&Uuid::from_u128(id).to_string(), "Fld")
                        .unwrap()
                )
            };
            let typed = |table: &PhysicalTable, field: &str| {
                table
                    .columns
                    .iter()
                    .find(|col| col.name == field)
                    .unwrap()
                    .sql_type
                    .clone()
            };
            if mode == Case::BooleanResource {
                assert_eq!(typed(main, &resource_field), SqlType::Boolean);
                let n = result.names.number_of(owner, "AccumRgT").unwrap();
                assert_eq!(
                    typed(
                        table(&result.created_tables, &format!("_AccumRgT{n}")),
                        &resource_field
                    ),
                    SqlType::Numeric(6, 0)
                );
                continue;
            }
            let dim1 = lookup(DIM_TEXT);
            let dim2 = lookup(DIM_DATE);
            let amount = lookup(AMOUNT);
            let detail = lookup(DETAIL);
            assert_eq!(typed(main, &resource_field), SqlType::Numeric(15, 3));
            assert_eq!(typed(main, &amount), SqlType::Numeric(7, 2));
            assert_eq!(typed(main, &detail), SqlType::NVarChar(20));
            let turnover = matches!(
                mode,
                Case::MembersTurnover | Case::TurnoverNoTotals | Case::TurnoverReference
            );
            let totals_kind = if turnover { "AccumRgTn" } else { "AccumRgT" };
            let totals = result.names.number_of(owner, totals_kind);
            if mode == Case::TurnoverNoTotals {
                assert!(totals.is_none());
            } else {
                let totals = table(
                    &result.created_tables,
                    &format!("_{totals_kind}{}", totals.unwrap()),
                );
                assert_eq!(typed(totals, &resource_field), SqlType::Numeric(21, 3));
                assert_eq!(typed(totals, &amount), SqlType::Numeric(13, 2));
                assert!(totals.columns.iter().any(|col| col.name.starts_with(&dim1)));
                assert_eq!(
                    totals.columns.iter().any(|col| col.name.starts_with(&dim2)),
                    !turnover
                );
                assert!(!totals.columns.iter().any(|col| col.name == detail));
                assert_eq!(
                    totals.indexes.len(),
                    if mode == Case::IndexedPlain { 2 } else { 1 }
                );
                if mode == Case::IndexedPlain {
                    assert!(!totals.indexes[1].unique);
                    assert_eq!(
                        totals.indexes[1].columns,
                        ["_Period".to_owned(), dim2.clone()]
                    );
                }
            }
            if turnover {
                for ordinal in [1, 2] {
                    let kind = format!("AccumRgAggDict{ordinal}h");
                    let number = result.names.number_of(owner, &kind).unwrap();
                    let dictionary = table(&result.created_tables, &format!("_{kind}{number}"));
                    assert_eq!(typed(dictionary, "_DimKey"), SqlType::Int);
                    assert_eq!(dictionary.indexes.len(), 2);
                    assert!(!dictionary.indexes[0].unique);
                    assert!(dictionary.indexes[1].unique);
                }
                let buffer = result.names.number_of(owner, "AccumRgBfK").unwrap();
                let buffer = table(&result.created_tables, &format!("_AccumRgBfK{buffer}"));
                assert_eq!(typed(buffer, &dim1), SqlType::Int);
                assert_eq!(typed(buffer, &dim2), SqlType::Int);
                assert_eq!(typed(buffer, &resource_field), SqlType::Numeric(21, 3));
            }
            let count = match mode {
                Case::Indexed => 3,
                Case::IndexedPlain => 5,
                _ => 2,
            };
            assert_eq!(main.indexes.len(), count);
        }
        let failure = plan(
            &input(profile, Case::LobDimension),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(
            format!("{failure:#}").contains("unindexable"),
            "{failure:#}"
        );
    }
}

#[test]
fn accumulation_register_recorder_map_composes_nested_hash_orders() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let plan = plan(&input(profile, Case::Collision), &options).unwrap();
        let cache = inflate(
            &plan
                .params
                .iter()
                .find(|row| row.name == rows::OWNER_MAP)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let entries = recorder_entries(&cache);
        let prefix = |id: &str| Uuid::parse_str(id).unwrap().as_fields().0;
        assert_eq!(
            entries.iter().map(|(id, _)| prefix(id)).collect::<Vec<_>>(),
            [65, 1, 9, 2, 10, 67, 3, 11, 12, 4]
        );
        let public = public(profile);
        let doc = std::fs::read(public.join(format!("Documents/{RECORDER}.xml"))).unwrap();
        let doc = MetadataXml::parse(&doc).unwrap();
        let first = doc.object().unwrap().attr("uuid").unwrap();
        let second = Uuid::from_u128(SECOND_RECORDER).to_string();
        assert_eq!(
            entries.iter().find(|(id, _)| prefix(id) == 1).unwrap().1,
            [first, second.as_str()]
        );
    }
}

#[test]
fn accumulation_register_multi_recorder_and_information_register_composition() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let output = plan(&input(profile, Case::MultiRecorder), &options).unwrap();
        let public = public(profile);
        let read = |kind: &str, name: &str| {
            let bytes = std::fs::read(public.join(format!("{kind}s/{name}.xml"))).unwrap();
            MetadataXml::parse(&bytes)
                .unwrap()
                .object()
                .unwrap()
                .attr("uuid")
                .unwrap()
                .to_owned()
        };
        let base = read("AccumulationRegister", BASE);
        let turnover = read("AccumulationRegister", TURNOVER);
        let n = output.names.number_of(&base, "AccumRg").unwrap();
        let main = table(&output.created_tables, &format!("_AccumRg{n}"));
        assert!(main.columns.iter().any(|c| c.name == "_RecorderTRef"));
        assert!(main.columns.iter().any(|c| c.name == "_RecorderRRef"));
        let output = plan(&input(profile, Case::Composition), &options).unwrap();
        let cache = inflate(
            &output
                .params
                .iter()
                .find(|row| row.name == rows::OWNER_MAP)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let entries = recorder_entries(&cache);
        let beta = read("InformationRegister", "CovRsBeta");
        let delta = read("InformationRegister", "CovRsDelta");
        assert_eq!(
            entries
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            [
                beta.as_str(),
                base.as_str(),
                turnover.as_str(),
                delta.as_str()
            ]
        );
        let info = output.names.number_of(&delta, "InfoRg").unwrap();
        let accum = output.names.number_of(&base, "AccumRg").unwrap();
        let acc_opt = output.names.number_of(&turnover, "AccumRgOpt").unwrap();
        assert!(info < accum && accum < acc_opt);
        let constant = descriptor_names(&input(profile, Case::Composition), "Constant")
            .into_iter()
            .map(|id| output.names.number_of(&id, "Const").unwrap())
            .max()
            .unwrap();
        let enumeration = descriptor_names(&input(profile, Case::Composition), "Enum")
            .into_iter()
            .map(|id| output.names.number_of(&id, "Enum").unwrap())
            .max()
            .unwrap();
        assert!(enumeration < constant && constant < info);
    }
}
