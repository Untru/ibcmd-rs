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

const BASE: &str = "CovTemplate_Acc";
const TURNOVER: &str = "CovRegisterType_Turnovers_Acc";
const SPLIT: &str = "CovEnableTotalsSplitting_true_Acc";
const RECORDER: &str = "CovAccumulationRecorder";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    All,
    Shared,
    SharedIndexed,
    SharedIndexPlain,
    SplitSharedIndexPlain,
    SplitSharedIndexExcluded,
    MembersBalance,
    MembersTurnover,
    SplitMembers,
    Indexed,
    IndexedPlain,
    TurnoverNoTotals,
    TurnoverReference,
    BalanceExcluded,
    BooleanResource,
    MultiRecorder,
    Collision,
    Composition,
    LobDimension,
    MissingRecorder,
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

fn names(mode: Mode) -> Vec<&'static str> {
    match mode {
        Mode::All => vec![
            BASE,
            "CovUseStandardCommands_false_Acc",
            TURNOVER,
            "CovIncludeHelpInContents_true_Acc",
            SPLIT,
        ],
        Mode::MembersTurnover | Mode::TurnoverNoTotals | Mode::TurnoverReference => vec![TURNOVER],
        Mode::SplitMembers | Mode::SplitSharedIndexPlain | Mode::SplitSharedIndexExcluded => {
            vec![SPLIT]
        }
        Mode::MultiRecorder | Mode::Composition => vec![BASE, TURNOVER],
        _ => vec![BASE],
    }
}

fn member_mode(mode: Mode) -> bool {
    matches!(
        mode,
        Mode::MembersBalance
            | Mode::MembersTurnover
            | Mode::SplitMembers
            | Mode::Indexed
            | Mode::IndexedPlain
            | Mode::TurnoverNoTotals
            | Mode::TurnoverReference
            | Mode::BalanceExcluded
            | Mode::LobDimension
    )
}

const DIM_TEXT: u128 = 0xa817_1001;
const DIM_DATE: u128 = 0xa817_1002;
const AMOUNT: u128 = 0xa817_1003;
const DETAIL: u128 = 0xa817_1004;
const SECOND_RECORDER: u128 = 0xa817_2000;
const COLLISIONS: [u32; 10] = [1, 2, 9, 10, 65, 3, 4, 11, 12, 67];

fn replace_type(xml: &mut String, replacement: &str) {
    let begin = xml.find("<Type>").unwrap();
    let end = xml.find("</Type>").unwrap() + "</Type>".len();
    xml.replace_range(begin..end, replacement);
}

fn with_members(mut xml: String, mode: Mode) -> String {
    let begin = xml.find("<Resource ").unwrap();
    let end = xml.find("</Resource>").unwrap() + "</Resource>".len();
    let resource = xml[begin..end].to_owned();
    let original_id = MetadataXml::parse(xml.as_bytes())
        .unwrap()
        .object()
        .unwrap()
        .child("ChildObjects")
        .unwrap()
        .child("Resource")
        .unwrap()
        .attr("uuid")
        .unwrap()
        .to_owned();
    let new_member = |kind: &str, name: &str, id: u128, typ: &str, properties: &str| {
        let mut text = resource
            .replace(&original_id, &Uuid::from_u128(id).to_string())
            .replace("<Resource ", &format!("<{kind} "))
            .replace("</Resource>", &format!("</{kind}>"))
            .replace("<Name>CovResource</Name>", &format!("<Name>{name}</Name>"));
        replace_type(&mut text, typ);
        text.replace("<FullTextSearch>Use</FullTextSearch>", properties)
    };
    let number = |digits, fraction| {
        format!(
            "<Type><v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>{digits}</v8:Digits><v8:FractionDigits>{fraction}</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers></Type>"
        )
    };
    let string = |length| {
        format!(
            "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>{length}</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>"
        )
    };
    let dimension = |index: &str, in_totals| {
        format!(
            "<DenyIncompleteValues>false</DenyIncompleteValues><Indexing>{index}</Indexing><FullTextSearch>Use</FullTextSearch><UseInTotals>{in_totals}</UseInTotals>"
        )
    };
    let indexed = matches!(mode, Mode::Indexed | Mode::IndexedPlain);
    let first_type = if mode == Mode::TurnoverReference {
        "<Type><v8:Type>cfg:CatalogRef.CovTemplate</v8:Type></Type>".to_owned()
    } else {
        string(if mode == Mode::LobDimension { 0 } else { 12 })
    };
    let second_type = if mode == Mode::TurnoverReference {
        string(12).replace(
            "<v8:Type>xs:string</v8:Type>",
            "<v8:Type>xs:boolean</v8:Type><v8:Type>xs:string</v8:Type>",
        )
    } else {
        "<Type><v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>Date</v8:DateFractions></v8:DateQualifiers></Type>".into()
    };
    let first = new_member(
        "Dimension",
        "DimText",
        DIM_TEXT,
        &first_type,
        &dimension(
            if indexed { "Index" } else { "DontIndex" },
            mode != Mode::TurnoverNoTotals,
        ),
    );
    let second_index = if mode == Mode::IndexedPlain {
        "Index"
    } else if indexed {
        "IndexWithAdditionalOrder"
    } else {
        "DontIndex"
    };
    let second = new_member(
        "Dimension",
        "DimDate",
        DIM_DATE,
        &second_type,
        &dimension(
            second_index,
            !matches!(
                mode,
                Mode::MembersTurnover
                    | Mode::TurnoverNoTotals
                    | Mode::TurnoverReference
                    | Mode::BalanceExcluded
            ),
        ),
    );
    let attribute = new_member(
        "Attribute",
        "Detail",
        DETAIL,
        &string(20),
        &format!("<Indexing>{second_index}</Indexing><FullTextSearch>Use</FullTextSearch>"),
    );
    let amount = new_member(
        "Resource",
        "Amount",
        AMOUNT,
        &number(7, 2),
        "<FullTextSearch>Use</FullTextSearch>",
    );
    let mut primary = resource.clone();
    replace_type(&mut primary, &number(15, 3));
    xml.replace_range(
        begin..end,
        &(primary + &amount + &attribute + &first + &second),
    );
    xml
}

fn clone_descriptor(xml: &str, name: &str, id: Uuid, seed: u128) -> String {
    let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
    let object = doc.object().unwrap();
    let old = object
        .child("Properties")
        .unwrap()
        .child_text("Name")
        .unwrap();
    let mut result = xml
        .replace(old, name)
        .replace(object.attr("uuid").unwrap(), &id.to_string());
    let mut offset = 1;
    for generated in &object.child("InternalInfo").unwrap().children {
        for value in &generated.children {
            result = result.replace(&value.text, &Uuid::from_u128(seed + offset).to_string());
            offset += 1;
        }
    }
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if let Some(old) = child.attr("uuid") {
                result = result.replace(old, &Uuid::from_u128(seed + offset).to_string());
                offset += 1;
            }
        }
    }
    result
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let public = public(profile);
    let mut children = String::new();
    let mut register_xml = Vec::new();
    if mode == Mode::Collision {
        let template =
            std::fs::read_to_string(public.join(format!("AccumulationRegisters/{BASE}.xml")))
                .unwrap();
        for (i, prefix) in COLLISIONS.into_iter().enumerate() {
            let name = format!("CovCollision{:02}", i + 1);
            let id =
                Uuid::parse_str(&format!("{prefix:08x}-8170-4000-8000-{:012x}", i + 1)).unwrap();
            register_xml.push((
                name.clone(),
                clone_descriptor(&template, &name, id, 0xa817_3000 + i as u128 * 100),
            ));
        }
    } else {
        for name in names(mode) {
            let mut xml =
                std::fs::read_to_string(public.join(format!("AccumulationRegisters/{name}.xml")))
                    .unwrap();
            if member_mode(mode) {
                xml = with_members(xml, mode);
            } else if mode == Mode::BooleanResource {
                replace_type(&mut xml, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
            }
            register_xml.push((name.to_owned(), xml));
        }
    }
    let selected = register_xml
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    for (name, xml) in register_xml {
        children.push_str(&format!(
            "<AccumulationRegister>{name}</AccumulationRegister>"
        ));
        let relative = format!("AccumulationRegisters/{name}.xml");
        files.push((source.join(&relative), Arc::new(xml.into_bytes())));
    }
    let mut add_recorder = |name: &str, selected: &[String]| {
        children.push_str(&format!("<Document>{name}</Document>"));
        let relative = format!("Documents/{name}.xml");
        let mut original =
            std::fs::read_to_string(public.join(format!("Documents/{RECORDER}.xml"))).unwrap();
        if name != RECORDER {
            original = clone_descriptor(
                &original,
                name,
                Uuid::from_u128(SECOND_RECORDER),
                SECOND_RECORDER + 16,
            );
        }
        let begin = original.find("<RegisterRecords>").unwrap();
        let end = original.find("</RegisterRecords>").unwrap() + "</RegisterRecords>".len();
        let refs = selected
            .iter()
            .map(|name| {
                format!(
                    "<xr:Item xsi:type=\"xr:MDObjectRef\">AccumulationRegister.{name}</xr:Item>"
                )
            })
            .collect::<String>();
        let mut xml = original;
        xml.replace_range(
            begin..end,
            &format!("<RegisterRecords>{refs}</RegisterRecords>"),
        );
        files.push((source.join(relative), Arc::new(xml.into_bytes())));
    };
    if mode == Mode::Collision {
        add_recorder(RECORDER, &selected[..5]);
        let mut second = vec![selected[0].clone()];
        second.extend_from_slice(&selected[5..]);
        add_recorder("CovAccumulationRecorderSecond", &second);
    } else if mode == Mode::MultiRecorder {
        add_recorder(RECORDER, &selected[..1]);
        add_recorder("CovAccumulationRecorderSecond", &selected);
    } else if mode != Mode::MissingRecorder {
        add_recorder(RECORDER, &selected);
    }
    if mode == Mode::SharedIndexPlain {
        let (_, bytes) = files
            .iter_mut()
            .find(|(path, _)| {
                path == &source.join("CommonAttributes/CovIndexing_IndexWithAdditionalOrder.xml")
            })
            .unwrap();
        let xml = String::from_utf8(bytes.as_ref().clone()).unwrap().replace(
            "<Indexing>IndexWithAdditionalOrder</Indexing>",
            "<Indexing>Index</Indexing>",
        );
        *bytes = Arc::new(xml.into_bytes());
    }
    if mode == Mode::SplitSharedIndexExcluded {
        let (_, bytes) = files
            .iter_mut()
            .find(|(path, _)| path == &source.join("CommonAttributes/CovTemplate.xml"))
            .unwrap();
        let xml = String::from_utf8(bytes.as_ref().clone()).unwrap();
        assert!(xml.contains("<Content/>"));
        let xml = xml.replace(
            "<Content/>",
            &format!("<Content><xr:Item><xr:Metadata>AccumulationRegister.{SPLIT}</xr:Metadata><xr:Use>DontUse</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>"),
        );
        *bytes = Arc::new(xml.into_bytes());
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
        .into_bytes();
}

fn input(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            accumulation_registers: Some(mode),
            common_attributes: match mode {
                Mode::Shared => Some(common_attributes::Mode::Automatic),
                Mode::SharedIndexed | Mode::SharedIndexPlain => {
                    Some(common_attributes::Mode::Indexed)
                }
                Mode::SplitSharedIndexPlain | Mode::SplitSharedIndexExcluded => {
                    Some(common_attributes::Mode::PlainIndex)
                }
                _ => None,
            },
            registry_cohort: (mode == Mode::Composition).then_some(false),
            sequences: (mode == Mode::Composition).then_some(sequences::Mode::Plain),
            information_registers: (mode == Mode::Composition)
                .then_some(information_registers::Mode::Recorders),
            ..Default::default()
        },
    )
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
        for mode in [Mode::Plain, Mode::All, Mode::Shared] {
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
                        rows[0][6],
                        InitialValue::LogicalDateTime(
                            ibcmd_restructure::initial::InitialDateTime::new([
                                3999, 11, 1, 0, 0, 0
                            ])
                            .unwrap()
                        )
                    );
                    assert_eq!(rows[0][7], InitialValue::Boolean(true));
                    assert_eq!(rows[0][8], InitialValue::EmptyDateTime);
                } else {
                    assert!(seed.is_none());
                }
                if mode == Mode::Shared {
                    let shared = result
                        .names
                        .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld")
                        .unwrap();
                    assert!(
                        main.columns
                            .iter()
                            .any(|col| col.name == format!("_Fld{shared}"))
                    );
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
                &input(profile, Mode::MissingRecorder),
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
fn accumulation_register_member_storage_and_index_contracts() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Mode::MembersBalance,
            Mode::MembersTurnover,
            Mode::SplitMembers,
            Mode::Indexed,
            Mode::IndexedPlain,
            Mode::TurnoverNoTotals,
            Mode::TurnoverReference,
            Mode::BalanceExcluded,
            Mode::BooleanResource,
            Mode::SharedIndexed,
            Mode::SharedIndexPlain,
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
            if mode == Mode::BooleanResource {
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
            if matches!(mode, Mode::SharedIndexed | Mode::SharedIndexPlain) {
                let shared = Uuid::from_u128(0x820003).to_string();
                let has_index = mode == Mode::SharedIndexPlain;
                assert_eq!(
                    result.names.number_of(&shared, "ByProperty").is_some(),
                    has_index
                );
                assert_eq!(main.indexes.len(), if has_index { 3 } else { 2 });
                if has_index {
                    assert_eq!(main.indexes[2].columns.first().unwrap(), &lookup(0x820003));
                }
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
                Mode::MembersTurnover | Mode::TurnoverNoTotals | Mode::TurnoverReference
            );
            let totals_kind = if turnover { "AccumRgTn" } else { "AccumRgT" };
            let totals = result.names.number_of(owner, totals_kind);
            if mode == Mode::TurnoverNoTotals {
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
                    if mode == Mode::IndexedPlain { 2 } else { 1 }
                );
                if mode == Mode::IndexedPlain {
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
                Mode::Indexed => 3,
                Mode::IndexedPlain => 5,
                _ => 2,
            };
            assert_eq!(main.indexes.len(), count);
        }
        let failure = plan(
            &input(profile, Mode::LobDimension),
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
fn accumulation_register_splitting_requires_measured_applicable_shared_index_contract() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let candidate = input(profile, Mode::SplitSharedIndexPlain);
        let Err(error) = plan(&candidate, &options) else {
            panic!("unmeasured shared-indexed split register must be refused");
        };
        assert!(
            format!("{error:#}").contains("shared-indexed totals-splitting"),
            "{error:#}"
        );

        // An ordinary index on another object's shared field does not
        // create an index or a field on the splitting register itself.
        let excluded = input(profile, Mode::SplitSharedIndexExcluded);
        let result = plan(&excluded, &options).unwrap();
        let shared = Uuid::from_u128(0x820001).to_string();
        assert!(result.names.number_of(&shared, "ByField").is_some());
        assert!(result.names.number_of(&shared, "ByProperty").is_none());
        let field = result.names.number_of(&shared, "Fld").unwrap();
        let owner = descriptor_names(&excluded, "AccumulationRegister")
            .pop()
            .unwrap();
        let main = result.names.number_of(&owner, "AccumRg").unwrap();
        let movement = table(&result.created_tables, &format!("_AccumRg{main}"));
        assert!(
            !movement
                .columns
                .iter()
                .any(|col| col.name == format!("_Fld{field}"))
        );
        assert_eq!(movement.indexes.len(), 2);
    }
}

#[test]
fn accumulation_register_recorder_map_composes_nested_hash_orders() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let plan = plan(&input(profile, Mode::Collision), &options).unwrap();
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
        let output = plan(&input(profile, Mode::MultiRecorder), &options).unwrap();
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
        let output = plan(&input(profile, Mode::Composition), &options).unwrap();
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
        let sequence = descriptor_names(&input(profile, Mode::Composition), "Sequence")
            .pop()
            .unwrap();
        let sequence = output.names.number_of(&sequence, "Seq").unwrap();
        assert!(info < accum && accum < acc_opt && acc_opt < sequence);
    }
}
