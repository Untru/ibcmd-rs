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
    Routes,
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
        Mode::Routes => &[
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
    };
    let mut children = String::new();
    for &(kind, folder, names) in families {
        for &name in names {
            let relative = format!("{folder}/{name}.xml");
            files.push((
                source.join(&relative),
                Arc::new(std::fs::read(public.join(&relative)).unwrap()),
            ));
            children.push_str(&format!("<{kind}>{name}</{kind}>"));
            if kind == "BusinessProcess" && mode == Mode::Routes {
                let relative = format!("{folder}/{name}/Ext/Flowchart.xml");
                files.push((
                    source.join(&relative),
                    Arc::new(std::fs::read(public.join(&relative)).unwrap()),
                ));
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
            business_task: Some(mode),
            common_attributes: Some(common_attributes::Mode::Automatic),
            ..Default::default()
        },
    )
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
