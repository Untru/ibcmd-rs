//! Public Coverage business-process/task first-publication controls.
use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::{
    initial::InitialValue,
    schema::{PhysicalTable, SqlType},
    service_cache::rows,
};
use ibcmd_restructure_engine::restructure::caches::{
    names_tables::NamesTables,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Singleton,
    Section { choice: bool },
    Routes,
    Multiline,
    Full,
}

const ROWS: u128 = 0xa100_0000_0000_4000_8000_0000_0000_1201;
const FLAG: &str = "b1000000-0000-4000-8000-000000001201";
const TEST_VALUE: &str = "b1000000-0000-4000-8000-000000001202";

fn section_id(offset: u128) -> String {
    Uuid::from_u128(ROWS + offset).to_string()
}

// The two 1112-choice inputs in report_trials.bootstrap_cases() differ
// only in the enumeration dependency and the choice parameter on Rows.Flag.
fn process_section(owner: &str, choice: bool) -> String {
    let mut section = owner_members::section_xml("Documents", owner, ROWS, 5, false)
        .replace("DocumentTabularSection", "BusinessProcessTabularSection")
        .replace(&section_id(5), FLAG)
        .replace("<Name>LineText</Name>", "<Name>Flag</Name>");
    let start = section.find("<Type>").unwrap();
    let end = section.find("</Type>").unwrap() + "</Type>".len();
    section.replace_range(start..end, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
    if choice {
        section = section.replace(
            "<ChoiceParameters/>",
            concat!(
                r#"<ChoiceParameters><app:item name="Filter.Kind">"#,
                r#"<app:value xsi:type="xr:DesignTimeRef">Enum.Kind.EnumValue.Test</app:value>"#,
                "</app:item></ChoiceParameters>",
            ),
        );
    }
    section
}

pub(super) fn public(profile: BootstrapProfile) -> PathBuf {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{version}/combined/native"
    ))
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let public = public(profile);
    let families: &[(&str, &str, &[&str])] = match mode {
        Mode::Plain => &[
            ("BusinessProcess", "BusinessProcesses", &["CovTemplate"]),
            ("Task", "Tasks", &["CovTask", "CovTemplate"]),
        ],
        Mode::Singleton | Mode::Section { .. } => &[
            ("BusinessProcess", "BusinessProcesses", &["CovTemplate"]),
            ("Task", "Tasks", &["CovTask"]),
        ],
        Mode::Routes | Mode::Multiline => &[
            (
                "BusinessProcess",
                "BusinessProcesses",
                &[
                    "CovAddressedProcess",
                    "CovFlowchartProcess",
                    "CovCompoundFlowchart",
                    "CovGifFlowchart",
                    "CovProcessingFlowchart",
                    "CovPrintedFlowchart",
                ],
            ),
            (
                "Task",
                "Tasks",
                &["CovTask", "CovAddressedTask", "CovEventTask", "CovTemplate"],
            ),
        ],
        Mode::Full => &[
            (
                "BusinessProcess",
                "BusinessProcesses",
                &[
                    "CovAddressedProcess",
                    "CovFlowchartProcess",
                    "CovCompoundFlowchart",
                    "CovGifFlowchart",
                    "CovProcessingFlowchart",
                    "CovPrintedFlowchart",
                    "CovTemplate",
                    "CovUseStandardCommands_false",
                    "CovNumberLength_11",
                    "CovCheckUnique_false",
                    "CovAutonumbering_false",
                    "CovCreateTaskInPrivilegedMode_false",
                    "CovIncludeHelpInContents_true",
                    "CovListPresentation_Cov",
                    "CovExplanation_Cov",
                    "CovUpdateDataHistoryImmediatelyAfterWrite_true",
                    "CovExecuteAfterWriteDataHistoryVersionProcessing_true",
                ],
            ),
            (
                "Task",
                "Tasks",
                &[
                    "CovTask",
                    "CovAddressedTask",
                    "CovEventTask",
                    "CovTemplate",
                    "CovUseStandardCommands_false",
                    "CovNumberLength_14",
                    "CovNumberAllowedLength_Fixed",
                    "CovCheckUnique_false",
                    "CovAutonumbering_false",
                    "CovDescriptionLength_150",
                    "CovIncludeHelpInContents_true",
                    "CovListPresentation_Cov",
                    "CovUpdateDataHistoryImmediatelyAfterWrite_true",
                    "CovExecuteAfterWriteDataHistoryVersionProcessing_true",
                ],
            ),
        ],
    };
    let mut children = String::new();
    if let Mode::Section { choice: true } = mode {
        let template = std::fs::read_to_string(public.join("Enums/CovTemplate.xml")).unwrap();
        let value = format!(
            r#"<EnumValue uuid="{TEST_VALUE}"><Properties><Name>Test</Name><Synonym/><Comment/></Properties></EnumValue>"#
        );
        let xml = owner_members::append_children(&template.replace("CovTemplate", "Kind"), &value);
        files.push((source.join("Enums/Kind.xml"), Arc::new(xml.into_bytes())));
        children.push_str("<Enum>Kind</Enum>");
    }
    for &(kind, folder, names) in families {
        for &name in names {
            let relative = format!("{folder}/{name}.xml");
            let mut xml = std::fs::read(public.join(&relative)).unwrap();
            if kind == "BusinessProcess"
                && let Mode::Section { choice } = mode
            {
                xml = owner_members::append_children(
                    std::str::from_utf8(&xml).unwrap(),
                    &process_section(name, choice),
                )
                .into_bytes();
            }
            if mode == Mode::Multiline && matches!(name, "CovAddressedProcess" | "CovAddressedTask")
            {
                xml = String::from_utf8(xml).unwrap()
                    .replace("<Synonym/>", "<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Owner one\nOwner two</v8:content></v8:item></Synonym>")
                    .replace("<ListPresentation/>", "<ListPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>List one\nList two</v8:content></v8:item></ListPresentation>")
                    .replace("<Explanation/>", "<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Explain one&#13;\nExplain two</v8:content></v8:item></Explanation>")
                    .into_bytes();
            }
            files.push((source.join(&relative), Arc::new(xml)));
            children.push_str(&format!("<{kind}>{name}</{kind}>"));
            if kind == "BusinessProcess"
                && matches!(mode, Mode::Routes | Mode::Multiline | Mode::Full)
            {
                let relative = format!("{folder}/{name}/Ext/Flowchart.xml");
                if public.join(&relative).is_file() {
                    files.push((
                        source.join(&relative),
                        Arc::new(std::fs::read(public.join(&relative)).unwrap()),
                    ));
                }
                if name == "CovGifFlowchart" {
                    let relative = format!("{folder}/{name}/Ext/Flowchart/Items/Work/Picture.gif");
                    files.push((
                        source.join(&relative),
                        Arc::new(std::fs::read(public.join(&relative)).unwrap()),
                    ));
                }
            }
            if kind == "Task" && name == "CovEventTask" {
                let relative = format!("{folder}/{name}/Forms/EventsForm.xml");
                files.push((
                    source.join(&relative),
                    Arc::new(std::fs::read(public.join(&relative)).unwrap()),
                ));
            }
        }
    }
    let mut xml = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"));
    if matches!(mode, Mode::Section { .. }) {
        // Both compatibility modes stay at 8.3.27 even on the 8.5.1 runtime.
        xml = xml.replace(
            "CompatibilityMode>Version8_5_1<",
            "CompatibilityMode>Version8_3_27<",
        );
    }
    *configuration = xml.into_bytes();
}

fn input(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            business_task: Some(mode),
            ..Default::default()
        },
    )
    .0
}
fn owner(profile: BootstrapProfile, folder: &str, name: &str) -> String {
    let bytes = std::fs::read(public(profile).join(format!("{folder}/{name}.xml"))).unwrap();
    MetadataXml::parse(&bytes)
        .unwrap()
        .object()
        .unwrap()
        .attr("uuid")
        .unwrap()
        .into()
}
fn table<'a>(tables: &'a [PhysicalTable], name: &str) -> &'a PhysicalTable {
    tables
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}
fn cache<'a>(
    plan: &'a ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
    name: &str,
) -> &'a [u8] {
    &plan.params.iter().find(|r| r.name == name).unwrap().bytes
}

#[test]
fn business_process_section_preserves_boolean_storage_and_types() {
    use ibcmd_restructure::{
        descriptor::{Coll, layout},
        schema::TypeEntry,
    };
    use ibcmd_restructure_engine::restructure::caches::{
        type_index::TypeSlot, xdto_types::XdtoModel,
    };
    let (section_class, column_class) = layout("BusinessProcess")
        .unwrap()
        .collections
        .iter()
        .find_map(|&(class, collection)| match collection {
            Coll::TabularSections {
                attribute_class, ..
            } => Some((class, attribute_class)),
            _ => None,
        })
        .unwrap();
    let section = section_id(0);
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let bp = owner(profile, "BusinessProcesses", "CovTemplate");
        let task = owner(profile, "Tasks", "CovTask");
        for choice in [false, true] {
            let source = input(profile, Mode::Section { choice });
            let raw = String::from_utf8(inflate(&source.staged_rows[&bp]).unwrap()).unwrap();
            assert!(raw.contains(&task));
            assert_eq!(raw.contains("Filter.Kind"), choice);
            assert_eq!(raw.contains(TEST_VALUE), choice);
            let result = plan(
                &source,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let main = result.names.number_of(&bp, "BPr").unwrap();
            let vt = result.names.number_of(&section, "VT").unwrap();
            let line = result.names.number_of(&section, "LineNo").unwrap();
            let flag = result.names.number_of(FLAG, "Fld").unwrap();
            let subs = result
                .schema
                .named(&format!("BPr{main}"))
                .unwrap()
                .subtables()
                .unwrap();
            assert_eq!(subs.len(), 1);
            assert_eq!(subs[0].name(), format!("VT{vt}"));
            let fields = subs[0].fields().unwrap();
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].name, format!("LineNo{line}"));
            assert_eq!(fields[0].types, [TypeEntry::new("N", 5, 0, "", 0)]);
            assert_eq!(fields[1].name, format!("Fld{flag}"));
            assert_eq!(fields[1].types, [TypeEntry::new("L", 0, 0, "", 0)]);
            let physical = table(&result.created_tables, &format!("_BPr{main}_VT{vt}"));
            assert_eq!(physical.columns.len(), 4);
            assert_eq!(physical.columns[2].name, format!("_LineNo{line}"));
            assert_eq!(physical.columns[2].sql_type, SqlType::Numeric(5, 0));
            assert_eq!(physical.columns[3].name, format!("_Fld{flag}"));
            assert_eq!(physical.columns[3].sql_type, SqlType::Boolean);
            assert_eq!(physical.indexes.len(), 1);
            let key = &physical.indexes[0];
            assert!(key.unique && key.clustered);
            assert_eq!(
                key.columns,
                [format!("_BPr{main}_IDRRef"), "_KeyField".to_owned()]
            );

            let service = |name: &str| inflate(cache(&result, name)).unwrap();
            let registry = ibcmd_restructure_engine::si::parse(&service(rows::REGISTRY)).unwrap();
            let record = |uuid: &str| registry.records.iter().find(|r| r.uuid == uuid).unwrap();
            assert_eq!(record(&section).parent, bp);
            assert_eq!(registry.classes[record(&section).kind], section_class);
            assert_eq!(record(FLAG).parent, section);
            assert_eq!(registry.classes[record(FLAG).kind], column_class);
            let index = TypeIndex::parse(&service(rows::TYPE_INDEX)).unwrap();
            let group = index
                .sections
                .iter()
                .find(|s| s.class == section_class)
                .unwrap();
            assert_eq!(group.entries.len(), 1);
            assert_eq!(group.entries[0].object, section);
            assert_eq!(
                group.entries[0].types,
                [0, 1].map(|index| TypeSlot {
                    type_id: section_id(1 + u128::from(index) * 2),
                    value_id: section_id(2 + u128::from(index) * 2),
                    index,
                })
            );
            let xdto = XdtoModel::parse(&service(rows::XDTO)).unwrap().xml;
            let block = |name: &str| {
                xdto.split_once(&format!(r#"<objectType name="{name}">"#))
                    .unwrap()
                    .1
                    .split_once("</objectType>")
                    .unwrap()
                    .0
            };
            assert!(block("BusinessProcessObject.CovTemplate").contains(
                r#"name="Rows" type="d4p1:BusinessProcessTabularSectionRow.CovTemplate.Rows" lowerBound="0" upperBound="99999""#
            ));
            assert!(
                block("BusinessProcessTabularSectionRow.CovTemplate.Rows")
                    .contains(r#"name="Flag" type="xs:boolean""#)
            );
        }
    }
}

#[test]
fn business_process_section_rejects_missing_aliased_or_unknown_types() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = input(profile, Mode::Section { choice: true });
        let bp = owner(profile, "BusinessProcesses", "CovTemplate");
        let raw = String::from_utf8(inflate(&source.staged_rows[&bp]).unwrap()).unwrap();
        for (from, to) in [
            (section_id(3), Uuid::nil().to_string()),
            (section_id(3), section_id(1)),
            (r#"{"B"}"#.to_owned(), r#"{"Unknown"}"#.to_owned()),
        ] {
            assert_eq!(raw.matches(&from).count(), 1);
            let mut broken = source.clone();
            broken.staged_rows.insert(
                bp.clone(),
                deflate(raw.replace(&from, &to).as_bytes()).unwrap(),
            );
            regenerate_versions(&mut broken);
            plan(
                &broken,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .expect_err("accepted a damaged process section");
        }
    }
}

#[test]
fn business_process_head_task_uses_the_complete_native_task_domain() {
    use ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Singleton, Mode::Plain] {
            let input = input(profile, mode);
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let bp = owner(profile, "BusinessProcesses", "CovTemplate");
            let task = owner(profile, "Tasks", "CovTask");
            let number = result.names.number_of(&bp, "BPr").unwrap();
            let task_number = result.names.number_of(&task, "Task").unwrap();
            let fields = result
                .schema
                .named(&format!("BPr{number}"))
                .unwrap()
                .fields()
                .unwrap();
            let head = fields.iter().find(|f| f.name == "HeadTask").unwrap();
            let xdto = XdtoModel::parse(&inflate(cache(&result, rows::XDTO)).unwrap())
                .unwrap()
                .xml;
            let block = xdto
                .split("<objectType name=\"BusinessProcessObject.CovTemplate\">")
                .nth(1)
                .unwrap()
                .split("</objectType>")
                .next()
                .unwrap();
            if mode == Mode::Singleton {
                assert_eq!(head.types.len(), 1);
                assert_eq!(
                    head.types[0],
                    ibcmd_restructure::schema::TypeEntry::new(
                        "R",
                        0,
                        0,
                        &format!("Task{task_number}"),
                        3
                    )
                );
                assert!(block.contains("name=\"HeadTask\" type=\"d4p1:TaskRef.CovTask\""));
                let physical = table(&result.created_tables, &format!("_BPr{number}"));
                assert!(physical.columns.iter().any(|c| c.name == "_HeadTaskRRef"));
                assert!(physical.columns.iter().all(|c| c.name != "_HeadTask_TYPE"));
            } else {
                assert_eq!(head.types.len(), 2);
                assert_eq!(head.types[0].tag, "E");
                assert_eq!(
                    head.types[1],
                    ibcmd_restructure::schema::TypeEntry::new("R", 0, 0, "", 4)
                );
                assert!(block.contains("name=\"HeadTask\" nillable=\"true\""));
            }
        }
    }
}

#[test]
fn business_task_plain_joint_owner_storage() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &input(profile, Mode::Plain),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let bp = owner(profile, "BusinessProcesses", "CovTemplate");
        let task = owner(profile, "Tasks", "CovTask");
        let unused = owner(profile, "Tasks", "CovTemplate");
        let main = result.names.number_of(&bp, "BPr").unwrap();
        let points = result.names.number_of(&bp, "BPrPoints").unwrap();
        let task_no = result.names.number_of(&task, "Task").unwrap();
        let unused_no = result.names.number_of(&unused, "Task").unwrap();
        assert!(main < points && points < task_no && task_no < unused_no);
        let bp_table = table(&result.created_tables, &format!("_BPr{main}"));
        assert_eq!(bp_table.indexes.len(), 5);
        assert!(bp_table.columns.iter().any(|x| x.name == "_HeadTask_TYPE"));
        let point_table = table(&result.created_tables, &format!("_BPrPoints{points}"));
        assert_eq!(
            point_table
                .columns
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>(),
            ["_IDRRef", "_RoutePointOrder"]
        );
        assert_eq!(point_table.columns[1].sql_type, SqlType::Numeric(10, 0));
        assert_eq!(
            point_table.indexes[0].columns,
            ["_RoutePointOrder", "_IDRRef"]
        );
        let task_table = table(&result.created_tables, &format!("_Task{task_no}"));
        assert_eq!(task_table.indexes.len(), 8);
        assert!(
            task_table
                .columns
                .iter()
                .any(|col| col.name == "_BusinessProcessRRef")
        );
        assert!(
            task_table
                .columns
                .iter()
                .any(|col| col.name == "_PointRRef")
        );
        let unused_table = table(&result.created_tables, &format!("_Task{unused_no}"));
        assert_eq!(unused_table.indexes.len(), 5);
        assert!(unused_table.columns.iter().all(
            |col| !col.name.starts_with("_BusinessProcess") && !col.name.starts_with("_Point")
        ));
        assert!(result.initial_rows.iter().all(|rows| {
            ![bp_table, point_table, task_table, unused_table]
                .iter()
                .any(|t| t.name == rows.table())
                || rows.rows().is_empty()
        }));
        let names =
            NamesTables::parse(&inflate(cache(&result, rows::NAMES_TABLES)).unwrap()).unwrap();
        assert_eq!(
            names
                .entries
                .iter()
                .filter(|e| e.object == bp)
                .map(|e| (e.name.as_str(), e.a, e.b))
                .collect::<Vec<_>>(),
            [
                ("BusinessProcess.CovTemplate", 1, 0),
                ("BusinessProcess.CovTemplate.Points", 2, 0)
            ]
        );
        let index = TypeIndex::parse(&inflate(cache(&result, rows::TYPE_INDEX)).unwrap()).unwrap();
        let slots = index
            .sections
            .iter()
            .flat_map(|s| &s.entries)
            .find(|e| e.object == bp)
            .unwrap();
        assert_eq!(
            slots.types.iter().map(|s| s.index).collect::<Vec<_>>(),
            [0, 2, 4, 6, 8, 10]
        );
        use ibcmd_restructure_engine::restructure::{
            caches::xdto_types::RefNames, entry::RefTables,
        };
        let refs = RefTables::build(&names);
        assert_eq!(refs.of_object(&bp), Some(format!("BPr{main}").as_str()));
        assert_eq!(
            refs.get(&slots.types[5].type_id),
            Some(format!("BPrPoints{points}").as_str())
        );
        let names = RefNames::build(&names);
        assert_eq!(
            names.get(&slots.types[5].type_id),
            Some("BusinessProcessRoutePointRef.CovTemplate")
        );
        let sets = TypeSets::parse(&inflate(cache(&result, rows::TYPE_SETS)).unwrap()).unwrap();
        assert!(sets.sets.iter().any(|(id, types)| {
            id == "11e5f865-1501-40c6-b4d4-022095a296a5"
                && types
                    .iter()
                    .any(|v| member_id(v) == Some(slots.types[5].type_id.as_str()))
        }));
    }
}

#[test]
fn business_task_route_point_seed_and_addressed_task() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &input(profile, Mode::Routes),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let bp = owner(profile, "BusinessProcesses", "CovAddressedProcess");
        let route_number = result.names.number_of(&bp, "BPrPoints").unwrap();
        let route = table(&result.created_tables, &format!("_BPrPoints{route_number}"));
        let route_rows = result
            .initial_rows
            .iter()
            .find(|rows| rows.table() == route.name)
            .unwrap();
        let expected = [
            "5b918780-8c0e-53b7-8eee-cbe3225d612f",
            "49b5d2c6-1f20-5fd4-81d5-7c74f7221787",
            "8483d494-0072-5340-8f40-1dbc5f93f0bd",
            "87344596-b26c-5165-94e3-cc349f6013da",
        ];
        for (row, id) in route_rows.rows().iter().zip(expected) {
            assert_eq!(
                row[0],
                InitialValue::reference(Uuid::parse_str(id).unwrap().as_bytes())
            );
        }
        assert_eq!(
            route_rows
                .rows()
                .iter()
                .map(|row| row[1].clone())
                .collect::<Vec<_>>(),
            [
                InitialValue::UnsignedDecimal(1),
                InitialValue::UnsignedDecimal(1),
                InitialValue::UnsignedDecimal(1),
                InitialValue::UnsignedDecimal(2)
            ]
        );
        let addressed = owner(profile, "Tasks", "CovAddressedTask");
        let number = result.names.number_of(&addressed, "Task").unwrap();
        let t = table(&result.created_tables, &format!("_Task{number}"));
        assert_eq!(t.indexes.len(), 9);
        assert_eq!(t.indexes[8].columns.len(), 5);
        let multiple = owner(profile, "Tasks", "CovTask");
        let number = result.names.number_of(&multiple, "Task").unwrap();
        let t = table(&result.created_tables, &format!("_Task{number}"));
        assert!(
            t.columns
                .iter()
                .any(|col| col.name == "_BusinessProcess_TYPE")
        );
    }
}

#[test]
fn business_task_complete_pinned_owner_families() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = input(profile, Mode::Full);
        let result = plan(
            &source,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let count = |prefix: &str| {
            result
                .created_tables
                .iter()
                .filter(|table| {
                    table
                        .name
                        .strip_prefix(prefix)
                        .is_some_and(|tail| tail.bytes().all(|b| b.is_ascii_digit()))
                })
                .count()
        };
        assert_eq!(count("_BPr"), 17);
        assert_eq!(count("_BPrPoints"), 17);
        assert_eq!(count("_Task"), 14);
        let seeds = result
            .initial_rows
            .iter()
            .filter(|row| row.table().starts_with("_BPrPoints"))
            .collect::<Vec<_>>();
        assert_eq!(seeds.len(), 6);
        assert_eq!(seeds.iter().map(|row| row.rows().len()).sum::<usize>(), 21);
        for (folder, name, kind, field, expected) in [
            (
                "BusinessProcesses",
                "CovNumberLength_11",
                "BPr",
                "_Number",
                SqlType::NVarChar(11),
            ),
            (
                "Tasks",
                "CovNumberLength_14",
                "Task",
                "_Number",
                SqlType::NVarChar(14),
            ),
            (
                "Tasks",
                "CovNumberAllowedLength_Fixed",
                "Task",
                "_Number",
                SqlType::NChar(9),
            ),
            (
                "Tasks",
                "CovDescriptionLength_150",
                "Task",
                "_Name",
                SqlType::NVarChar(150),
            ),
        ] {
            let id = owner(profile, folder, name);
            let n = result.names.number_of(&id, kind).unwrap();
            let t = table(&result.created_tables, &format!("_{kind}{n}"));
            assert_eq!(
                t.columns.iter().find(|c| c.name == field).unwrap().sql_type,
                expected
            );
        }
    }
}

#[test]
fn business_task_flowchart_trailer_and_unknown_items_fail_closed() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = input(profile, Mode::Routes);
        let key = format!(
            "{}.7",
            owner(profile, "BusinessProcesses", "CovAddressedProcess")
        );
        let baseline = plan(&original, &opts).unwrap();
        let expected = baseline
            .initial_rows
            .iter()
            .filter(|r| r.table().starts_with("_BPrPoints"))
            .map(|r| (r.table().to_owned(), r.rows().to_vec()))
            .collect::<Vec<_>>();
        let plain = inflate(&original.staged_rows[&key]).unwrap();
        let tree = parse_row_strict(&plain).unwrap();
        let mutate = |edit: fn(&mut Vec<Brace>)| {
            let mut candidate = original.clone();
            let mut row = tree.clone();
            edit(row.as_list_mut().unwrap());
            candidate
                .staged_rows
                .insert(key.clone(), deflate(&serialize_row(&row)).unwrap());
            regenerate_versions(&mut candidate);
            candidate
        };
        let native_trailer = mutate(|fields| {
            let n = fields[2].as_atom().unwrap().parse::<i64>().unwrap();
            *fields.last_mut().unwrap() = Brace::num(n + 1);
        });
        let actual = plan(&native_trailer, &opts).unwrap();
        assert_eq!(
            actual
                .initial_rows
                .iter()
                .filter(|r| r.table().starts_with("_BPrPoints"))
                .map(|r| (r.table().to_owned(), r.rows().to_vec()))
                .collect::<Vec<_>>(),
            expected
        );
        assert!(actual.asset_rows.contains(&key));
        for (bad, message) in [
            (
                mutate(|fields| {
                    let n = fields[2].as_atom().unwrap().parse::<i64>().unwrap();
                    *fields.last_mut().unwrap() = Brace::num(n + 2);
                }),
                "trailing counter",
            ),
            (
                mutate(|fields| {
                    fields[3] = Brace::num(999);
                }),
                "unmeasured flowchart item kind",
            ),
            (
                mutate(|fields| {
                    let first = fields[4].as_list().unwrap()[0].as_list().unwrap()[2].clone();
                    fields[6].as_list_mut().unwrap()[0].as_list_mut().unwrap()[2] = first;
                }),
                "duplicate flowchart point",
            ),
        ] {
            let Err(error) = plan(&bad, &opts) else {
                panic!("malformed flowchart accepted")
            };
            assert!(format!("{error:#}").contains(message), "{error:#}");
        }
    }
}

/// The two reserved Task UUID atoms are retained in native CF promotion; they
/// do not enter XML or any effective first-publication service state.
#[test]
fn business_task_reserved_atoms_preserve_every_effective_service_row() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};

    fn edit(input: &mut BootstrapInput, id: &str, slot: usize, value: Brace) {
        let mut tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
        let owner = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        owner[slot] = value;
        input
            .staged_rows
            .insert(id.into(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(input);
    }

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = input(profile, Mode::Routes);
        let expected = plan(&original, &opts).unwrap();
        let first = owner(profile, "Tasks", "CovTask");
        let second = owner(profile, "Tasks", "CovTemplate");
        let process = owner(profile, "BusinessProcesses", "CovAddressedProcess");
        let a = Uuid::from_u128(0xb817_a001).to_string();
        let b = Uuid::from_u128(0xb817_a002).to_string();
        let mut staged = original.clone();
        for (id, slot, value) in [(&first, 13, &a), (&first, 14, &b), (&second, 13, &a)] {
            let row = parse_row_strict(&inflate(&staged.staged_rows[id]).unwrap()).unwrap();
            assert_eq!(row.at(&[1, slot]), Some(&Brace::nil_uuid()));
            edit(&mut staged, id, slot, Brace::atom(value));
        }
        let unchanged = staged.staged_rows.clone();
        let actual = plan(&staged, &opts).unwrap_or_else(|error| panic!("{profile:?}: {error:#}"));
        assert_eq!(unchanged, staged.staged_rows);
        assert_eq!(expected.names, actual.names);
        assert_eq!(expected.schema, actual.schema);
        assert_eq!(expected.created_tables, actual.created_tables);
        assert_eq!(expected.initial_rows, actual.initial_rows);
        assert_eq!(expected.asset_rows, actual.asset_rows);
        for key in ibcmd_restructure::service_cache::CACHE_ORDER {
            assert_eq!(
                inflate(cache(&expected, key)).unwrap(),
                inflate(cache(&actual, key)).unwrap(),
                "{profile:?}/{key}"
            );
        }
        let types =
            TypeIndex::parse(&inflate(cache(&expected, rows::TYPE_INDEX)).unwrap()).unwrap();
        let process_types = types
            .sections
            .iter()
            .flat_map(|section| &section.entries)
            .find(|entry| entry.object == process)
            .unwrap();
        let slot = &process_types.types[0];
        for (field, bad) in [
            (13, Brace::str(&a)),
            (13, Brace::atom("not-a-uuid")),
            (14, Brace::list(vec![Brace::atom(&a)])),
            (14, Brace::atom(b.to_uppercase())),
            (13, Brace::atom(&process)),
            (14, Brace::atom(&first)),
            (13, Brace::atom(&slot.type_id)),
            (14, Brace::atom(&slot.value_id)),
            (13, Brace::atom("5b918780-8c0e-53b7-8eee-cbe3225d612f")),
            (
                13,
                Brace::atom(ibcmd_restructure::service_cache::TYPE_SET_ORDER[0]),
            ),
            (
                14,
                Brace::atom(ibcmd_restructure::service_cache::CONFIGURATION_CLASS),
            ),
            (15, Brace::atom(&a)),
            (0, Brace::num(999)),
        ] {
            let mut corrupt = staged.clone();
            edit(&mut corrupt, &first, field, bad.clone());
            assert!(
                plan(&corrupt, &opts).is_err(),
                "{profile:?}: admitted invalid Task field {field}: {bad:?}"
            );
        }

        let canonical = parse_row_strict(&inflate(&original.staged_rows[&first]).unwrap()).unwrap();
        let mut short = parse_row_strict(&inflate(&staged.staged_rows[&first]).unwrap()).unwrap();
        short.as_list_mut().unwrap()[1].as_list_mut().unwrap().pop();
        assert!(
            ibcmd_metadata_model::metadata_model::objects::matches_native_task_projection(
                &short, &canonical,
            )
            .is_err()
        );
    }
}

#[test]
fn business_task_multiline_display_values_preserve_native_crlf_and_explicit_cr() {
    use ibcmd_restructure_engine::restructure::caches::synonyms::Synonyms;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &input(profile, Mode::Multiline),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = String::from_utf8(inflate(cache(&result, rows::REGISTRY)).unwrap()).unwrap();
        assert_eq!(registry.matches("Owner one\r\nOwner two").count(), 6);
        let syn = Synonyms::parse(&inflate(cache(&result, rows::SYNONYMS)).unwrap()).unwrap();
        for (folder, name) in [
            ("BusinessProcesses", "CovAddressedProcess"),
            ("Tasks", "CovAddressedTask"),
        ] {
            let id = owner(profile, folder, name);
            for text in ["List one\r\nList two", "Explain one\r\r\nExplain two"] {
                let expected = Synonyms::value(&[("ru".into(), text.into())]);
                assert!(
                    syn.sections.iter().any(|section| section
                        .entries
                        .iter()
                        .any(|entry| entry == &(id.clone(), expected.clone()))),
                    "{profile:?}/{folder} missing stored presentation {text:?}"
                );
            }
        }
    }
}
