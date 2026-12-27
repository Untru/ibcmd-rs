//! Accounting-register first-publication controls from the frozen public Coverage cohorts.
use super::*;
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict, serialize_row},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    initial::{InitialDateTime, InitialValue},
    service_cache::rows,
};
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps,
    names_tables::NamesTables,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
    xdto_types::{Family, RefNames, XdtoModel, attribute_property, section_property_line},
};
const KIND: &str = "AccountingRegister";
const BASE: &str = "CovTemplate_Bk";
const RECORDER: &str = "CovAccountingRecorder";
const NAV_RECORDER: &str = "CovNavigationAccountingRecorder";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    All,
    Plain,
    NoRecorder,
    NoRecorderLink,
    NoChartLink,
    NoResource,
    NonBalance,
    Multiline,
}
fn public(profile: BootstrapProfile) -> PathBuf {
    let platform = crate::combined_fixture_build(profile);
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
    let root = config.object().unwrap().child("ChildObjects").unwrap();
    let names = if mode == Mode::All {
        root.children_named(KIND)
            .map(|x| x.text.as_str())
            .collect::<Vec<_>>()
    } else {
        vec![BASE]
    };
    let mut children = String::new();
    for name in &names {
        children.push_str(&format!("<{KIND}>{name}</{KIND}>"));
        let relative = format!("AccountingRegisters/{name}.xml");
        let mut xml = std::fs::read_to_string(tree.join(&relative)).unwrap();
        if mode == Mode::NoChartLink {
            let begin = xml.find("<ChartOfAccounts>").unwrap() + "<ChartOfAccounts>".len();
            let end = xml.find("</ChartOfAccounts>").unwrap();
            assert!(xml[begin..end].starts_with("ChartOfAccounts."));
            xml.replace_range(begin..end, "");
        }
        if mode == Mode::NoResource {
            assert_eq!(xml.matches("<Resource ").count(), 1);
            let begin = xml.find("<Resource ").unwrap();
            let end = xml.find("</Resource>").unwrap() + "</Resource>".len();
            xml.replace_range(begin..end, "");
        }
        if mode == Mode::NonBalance {
            xml = xml.replace("<Balance>true</Balance>", "<Balance>false</Balance>");
        }
        if mode == Mode::Multiline {
            xml=xml.replacen("<Synonym/>","<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Owner\nName&#xD;&#xA;Tail</v8:content></v8:item></Synonym>",1);
            xml=xml.replacen("<Synonym/>","<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Member\nName&#xD;&#xA;Tail</v8:content></v8:item></Synonym>",1);
            xml=xml.replace("<ListPresentation/>","<ListPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>List\nName&#xD;&#xA;Tail</v8:content></v8:item></ListPresentation>");
        }
        files.push((source.join(relative), Arc::new(xml.into_bytes())));
    }
    if mode != Mode::NoRecorder {
        let mut docs = vec![RECORDER];
        if mode == Mode::All && profile == BootstrapProfile::Platform85 {
            docs.push(NAV_RECORDER);
        }
        for name in docs {
            children.push_str(&format!("<Document>{name}</Document>"));
            let relative = format!("Documents/{name}.xml");
            let mut xml = std::fs::read_to_string(tree.join(&relative)).unwrap();
            if mode != Mode::All {
                let begin = xml.find("<RegisterRecords>").unwrap();
                let end = xml.find("</RegisterRecords>").unwrap() + "</RegisterRecords>".len();
                let records = if mode == Mode::NoRecorderLink {
                    String::new()
                } else {
                    format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{KIND}.{BASE}</xr:Item>")
                };
                xml.replace_range(
                    begin..end,
                    &format!("<RegisterRecords>{records}</RegisterRecords>"),
                );
            }
            files.push((source.join(relative), Arc::new(xml.into_bytes())));
        }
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
            account_charts: Some(account_charts::Mode::AllShared),
            accounting_registers: Some(mode),
            common_attributes: (mode == Mode::All)
                .then_some(common_attribute_source::Mode::Automatic),
            ..Default::default()
        },
    )
    .0
}
fn normalize(node: &mut Brace, aliases: &BTreeMap<String, String>) {
    match node {
        Brace::List(xs) => {
            for x in xs {
                normalize(x, aliases);
            }
        }
        Brace::Str(s) => {
            if let Some(value) = aliases.get(s) {
                *s = value.clone();
            }
        }
        _ => {}
    }
}

#[test]
fn accounting_register_rejects_a_missing_dependency() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let baseline = staged(profile, Mode::Plain);
        plan(&baseline, &opts).unwrap();
        for (mode, kind, reason) in [
            (
                Mode::NoRecorderLink,
                "Document",
                "accounting register requires one measured recorder",
            ),
            (
                Mode::NoChartLink,
                KIND,
                "unbound accounting chart reference",
            ),
            (
                Mode::NoResource,
                KIND,
                "unmeasured accounting register member inventory",
            ),
        ] {
            let input = staged(profile, mode);
            let ids = descriptor_names(&baseline, kind);
            assert_eq!(descriptor_names(&input, kind), ids);
            let changed = ids
                .iter()
                .filter(|id| baseline.staged_rows[*id] != input.staged_rows[*id])
                .count();
            assert_eq!(changed, 1, "{profile:?} {mode:?}");
            let Err(err) = plan(&input, &opts) else {
                panic!("{profile:?} accepted {mode:?}");
            };
            assert!(
                format!("{err:#}").contains(reason),
                "{profile:?} {mode:?}: {err:#}"
            );
        }
    }
}

#[test]
fn accounting_registers_match_native_full_schema_xdto_and_named_pairs() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = staged(profile, Mode::All);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let result = match plan(&input, &opts) {
            Ok(result) => result,
            Err(error) => {
                failures.push(format!("{profile:?}: {error:#}"));
                continue;
            }
        };
        let ids = descriptor_names(&input, KIND);
        let count = if profile == BootstrapProfile::Platform83 {
            6
        } else {
            7
        };
        assert_eq!(ids.len(), count);
        let cache =
            |k: &str| inflate(&result.params.iter().find(|r| r.name == k).unwrap().bytes).unwrap();
        let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
        let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
        let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
        let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
        let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
        let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
        let owners = parse_row_strict(&cache(rows::OWNER_MAP)).unwrap();
        let owner_map = owners.as_list().unwrap()[1].as_list().unwrap();
        let account = registry
            .records
            .iter()
            .find(|r| r.name == "CovAccounts")
            .unwrap();
        let account_table = format!(
            "Acc{}",
            result.names.number_of(&account.uuid, "Acc").unwrap()
        );
        let mut aliases = BTreeMap::new();
        let mut blocks = Vec::new();
        let mut expected_tables = Vec::new();
        let mut option_tables = Vec::new();
        let shared = result
            .names
            .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld")
            .unwrap();
        aliases.insert(format!("Fld{shared}"), "SharedFld".into());
        for id in descriptor_names(&input, "ChartOfAccounts") {
            aliases.insert(
                format!("Acc{}", result.names.number_of(&id, "Acc").unwrap()),
                "Acc".into(),
            );
        }
        for id in descriptor_names(&input, "Document") {
            aliases.insert(
                format!(
                    "Document{}",
                    result.names.number_of(&id, "Document").unwrap()
                ),
                "Document".into(),
            );
        }
        for id in &ids {
            let owner = registry.records.iter().find(|r| r.uuid == *id).unwrap();
            let fixture = MetadataXml::parse(
                &std::fs::read(
                    public(profile).join(format!("AccountingRegisters/{}.xml", owner.name)),
                )
                .unwrap(),
            )
            .unwrap();
            let object = fixture.object().unwrap();
            let res = object
                .child("ChildObjects")
                .unwrap()
                .child("Resource")
                .unwrap();
            let member = res.attr("uuid").unwrap();
            let info = object.child("InternalInfo").unwrap();
            assert_eq!(
                registry.classes[owner.kind],
                "2deed9b8-0056-4ffe-a473-c20a6c32a0bc"
            );
            let resource = registry
                .records
                .iter()
                .find(|record| record.uuid == member)
                .unwrap();
            assert_eq!(resource.parent, *id);
            assert_eq!(
                registry.classes[resource.kind],
                "63405499-7491-4ce3-ac72-43433cbe4112"
            );
            let recorder_name = if owner.name == "CovNavigationRegister" {
                NAV_RECORDER
            } else {
                RECORDER
            };
            let recorder = registry
                .records
                .iter()
                .find(|r| r.name == recorder_name)
                .unwrap();
            let recorder_table = format!(
                "Document{}",
                result.names.number_of(&recorder.uuid, "Document").unwrap()
            );
            assert!(
                owner_map
                    .windows(3)
                    .any(|entry| entry[0].as_atom() == Some(id)
                        && entry[1].as_atom() == Some("1")
                        && entry[2].as_atom() == Some(&recorder.uuid))
            );
            let corresponding = owner.name == "CovCorrespondence_true_Bk";
            let splitting = owner.name == "CovEnableTotalsSplitting_true_Bk";
            let mut kinds = vec!["AccRg", "AccRgAT0"];
            if corresponding {
                kinds.push("AccRgCT");
            }
            for kind in kinds {
                let name = format!("{kind}{}", result.names.number_of(id, kind).unwrap());
                for field in result.schema.named(&name).unwrap().fields().unwrap() {
                    for ty in field.types.iter().filter(|ty| ty.tag == "R") {
                        if field.name == "Recorder" {
                            assert_eq!(ty.reference, recorder_table);
                        } else {
                            assert!(field.name.starts_with("Account"));
                            assert_eq!(ty.reference, account_table);
                        }
                    }
                }
                aliases.insert(name.clone(), kind.into());
                expected_tables.push(name);
            }
            let option = format!(
                "AccRgOpt{}",
                result.names.number_of(id, "AccRgOpt").unwrap()
            );
            aliases.insert(option.clone(), "AccRgOpt".into());
            option_tables.push(option.clone());
            for kind in ["Fld", "TurnoverDt", "TurnoverCt", "Turnover"] {
                let n = result.names.number_of(member, kind).unwrap();
                aliases.insert(format!("{kind}{n}"), kind.into());
            }
            let section = index
                .sections
                .iter()
                .find(|s| s.entries.iter().any(|e| e.object == *id))
                .unwrap();
            let slots = &section
                .entries
                .iter()
                .find(|e| e.object == *id)
                .unwrap()
                .types;
            assert_eq!(section.class, "2deed9b8-0056-4ffe-a473-c20a6c32a0bc");
            let expected = [
                ("Record", 0),
                ("RecordSet", 2),
                ("RecordKey", 3),
                ("Selection", 4),
                ("List", 5),
                ("Manager", 6),
            ]
            .into_iter()
            .map(|(category, i)| {
                let g = info
                    .children_named("GeneratedType")
                    .find(|x| x.attr("category") == Some(category))
                    .unwrap();
                (
                    g.child_text("TypeId").unwrap().to_owned(),
                    g.child_text("ValueId").unwrap().to_owned(),
                    i,
                )
            })
            .collect::<Vec<_>>();
            assert_eq!(
                slots
                    .iter()
                    .map(|s| (s.type_id.clone(), s.value_id.clone(), s.index))
                    .collect::<Vec<_>>(),
                expected
            );
            let recordset = &expected[1].0;
            assert!(
                sets.sets
                    .iter()
                    .find(|(k, _)| k == "725c537f-a2e4-4714-85c4-77a4e36fb9eb")
                    .unwrap()
                    .1
                    .iter()
                    .any(|m| member_id(m) == Some(recordset))
            );
            assert!(help.entries.iter().all(|e| e.key != *id && e.key != member));
            let nt = names
                .entries
                .iter()
                .filter(|n| n.object == *id)
                .collect::<Vec<_>>();
            assert_eq!(nt.len(), if corresponding { 6 } else { 5 });
            let mut virtuals = vec![
                ("RecordsWithExtDimensions", "ДвиженияССубконто", 3),
                ("Balance", "Остатки", 4),
                ("Turnovers", "Обороты", 5),
            ];
            if corresponding {
                virtuals.push(("DrCrTurnovers", "ОборотыДтКт", 6));
            }
            virtuals.push(("BalanceAndTurnovers", "ОстаткиИОбороты", 7));
            let prefix = format!("AccountingRegister.{}", owner.name);
            let ru_prefix = format!("РегистрБухгалтерии.{}", owner.name);
            assert_eq!(
                (&nt[0].name, &nt[0].russian_name, nt[0].a, nt[0].b),
                (&prefix, &ru_prefix, 1, 0)
            );
            assert_eq!(
                nt[0].table.as_ref().unwrap().type_id,
                "00000000-0000-0000-0000-000000000000"
            );
            for (entry, (suffix, ru, flag)) in nt[1..].iter().zip(virtuals) {
                assert_eq!(entry.name, format!("{prefix}.{suffix}"));
                assert_eq!(entry.russian_name, format!("{ru_prefix}.{ru}"));
                assert_eq!((entry.a, entry.b), (flag, 1));
                assert!(entry.table.is_none());
            }
            for kind in ["Record", "RecordSet", "RecordKey", "ExtDimensions"] {
                let start = xdto
                    .xml
                    .find(&format!(
                        "<objectType name=\"AccountingRegister{kind}.{}\">",
                        owner.name
                    ))
                    .unwrap();
                let end = start
                    + xdto.xml[start..].find("</objectType>").unwrap()
                    + "</objectType>\r\n".len();
                blocks.push(&xdto.xml[start - 2..end]);
            }
            let seed = result
                .initial_rows
                .iter()
                .find(|rows| rows.table() == format!("_{option}"));
            if splitting {
                let expected = vec![
                    InitialValue::Binary16(Uuid::parse_str(id).unwrap().to_bytes_le()),
                    InitialValue::EmptyDateTime,
                    InitialValue::Boolean(true),
                    InitialValue::UnsignedDecimal(9),
                    InitialValue::UnsignedDecimal(1),
                    InitialValue::UnsignedDecimal(0),
                    InitialValue::LogicalDateTime(
                        InitialDateTime::new([3999, 11, 1, 0, 0, 0]).unwrap(),
                    ),
                    InitialValue::Boolean(true),
                    InitialValue::EmptyDateTime,
                ];
                assert_eq!(seed.unwrap().rows(), [expected]);
            } else {
                assert!(seed.is_none());
            }
        }
        expected_tables.extend(option_tables);
        let raw = result
            .schema
            .tables()
            .iter()
            .filter(|t| {
                t.as_list().unwrap()[0]
                    .as_str()
                    .unwrap()
                    .starts_with("AccRg")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            raw.iter()
                .map(|t| t.as_list().unwrap()[0].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected_tables
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
        let normalized = raw
            .into_iter()
            .map(|table| {
                let mut t = table.clone();
                normalize(&mut t, &aliases);
                t.as_list_mut().unwrap()[2] = Brace::num(0);
                t
            })
            .collect::<Vec<_>>();
        let expected = if profile == BootstrapProfile::Platform83 {
            (
                "caefe7759fd96015ca06a8467027d3efeeba427b62c22cf312799e77b08f233d",
                "e3b11e98bbc8de7a62b459ecd93864977dd09e7269bd7af064ec3c1ac43d0d6d",
            )
        } else {
            (
                "8e49307e2fd1cf824af1f113674e3765f5fb454d0cc58e7e09ecce648c232bff",
                "7039cf33b72be043bfcd55088ea67e8ad6f8155a9ae375936b4bd81b87c78c10",
            )
        };
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(serialize_row(&Brace::list(normalized)))
            ),
            expected.0,
            "{profile:?} accounting schema"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(blocks.concat().as_bytes())),
            expected.1,
            "{profile:?} accounting XDTO"
        );
    }
    assert!(
        failures.is_empty(),
        "initial AccountingRegister refused: {}",
        failures.join("; ")
    );
}

#[test]
fn shared_xdto_property_renderers_preserve_previous_native_bytes() {
    use ibcmd_restructure::descriptor::LineNumberLength;
    let rows = LineNumberLength::LEGACY.max_rows();
    assert_eq!(
        section_property_line(
            Family::Catalog,
            "Owner & Co",
            "Items & Rows",
            LineNumberLength::LEGACY
        ),
        format!(
            "\t\t\t<property xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" name=\"Items &amp; Rows\" type=\"d4p1:CatalogTabularSectionRow.Owner &amp; Co.Items &amp; Rows\" lowerBound=\"0\" upperBound=\"{rows}\"/>\r\n"
        )
    );
    let pattern = parse_row_strict(b"{\"Pattern\",{\"B\"},{\"S\",10,1}}").unwrap();
    for nullable in [false, true] {
        let lower = if nullable { " lowerBound=\"0\"" } else { "" };
        assert_eq!(
            attribute_property("Value", &pattern, nullable, &RefNames::default()).unwrap(),
            format!("\t\t\t<property name=\"Value\"{lower} nillable=\"true\"/>\r\n")
        );
    }
}

#[test]
fn accounting_register_multiline_cache_text_preserves_stored_line_breaks_and_refuses_unmeasured_graphs()
 {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        assert!(plan(&staged(profile, Mode::Plain), &opts).is_ok());
        let staged_input = staged(profile, Mode::Multiline);
        let result = plan(&staged_input, &opts).unwrap();
        let cache = |key: &str| {
            String::from_utf8(
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap(),
            )
            .unwrap()
        };
        let registry = cache(rows::REGISTRY);
        let raw = String::from_utf8(
            inflate(&staged_input.staged_rows[&descriptor_names(&staged_input, KIND)[0]]).unwrap(),
        )
        .unwrap();
        // Explicit CR + LF references have the platform's CRCRLF stored
        // form; compare to the actual descriptor text, not a normalized
        // XML spelling.
        assert!(
            raw.contains("Owner\r\nName\r\r\nTail")
                && raw.contains("Member\r\nName\r\r\nTail")
                && raw.contains("List\r\nName\r\r\nTail")
        );
        assert!(
            registry.contains("Owner\r\nName\r\r\nTail")
                && registry.contains("Member\r\nName\r\r\nTail")
        );
        assert!(cache(rows::SYNONYMS).contains("List\r\nName\r\r\nTail"));
        for mode in [Mode::NoRecorder, Mode::NonBalance] {
            assert!(
                plan(&staged(profile, mode), &opts).is_err(),
                "accepted {mode:?}"
            );
        }
    }
}
