//! Backend-neutral process, route-point and task first-publication relations.
use super::{FieldEntry, TypeEntry, declared_index_brace as index};
use crate::{brace::Brace, brace_list};
use anyhow::{Result, ensure};
use ibcmd_schema::business_task as l;

fn field(name: &str, tag: &str, width: u64) -> FieldEntry {
    FieldEntry::new(name, false, vec![TypeEntry::new(tag, width, 0, "", 0)])
}
fn date(name: &str) -> FieldEntry {
    field(name, "T", 0)
}
fn flag(name: &str) -> FieldEntry {
    field(name, "L", 0)
}
fn string(name: &str, width: u32, variable: bool) -> FieldEntry {
    field(
        name,
        "S",
        u64::from(width) | if variable { 1u64 << 31 } else { 0 },
    )
}
fn reference(name: &str, table: &str, kind: i64) -> FieldEntry {
    FieldEntry::new(name, false, vec![TypeEntry::new("R", 0, 0, table, kind)])
}
fn composite(name: &str) -> FieldEntry {
    FieldEntry::new(
        name,
        false,
        vec![
            TypeEntry::new("E", 0, 0, "", 0),
            TypeEntry::new("R", 0, 0, "", 4),
        ],
    )
}
fn relation(kind: &str, number: u64, fields: &[FieldEntry], indexes: Vec<Brace>) -> Brace {
    brace_list![
        Brace::str(format!("{kind}{number}")),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        Brace::List(
            std::iter::once(Brace::atom(fields.len()))
                .chain(fields.iter().map(FieldEntry::to_brace))
                .collect()
        ),
        brace_list![Brace::num(0)],
        Brace::List(
            std::iter::once(Brace::atom(indexes.len()))
                .chain(indexes)
                .collect()
        ),
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ]
}
fn reference_start(kind: &str, number: u64) -> Vec<FieldEntry> {
    vec![
        reference("ID", &format!("{kind}{number}"), 2),
        field("Version", "V", 0),
        flag("Marked"),
    ]
}
/// The independent route-point relation carries the same physical shape
/// whether it is reached from its BusinessProcess or from a Task inverse.
pub fn business_process_point_entry(points: u64) -> Result<Brace> {
    ensure!(points > 0, "invalid business process point relation");
    let point_fields = [
        reference("ID", &format!("{}{points}", l::POINT_TABLE), 2),
        field("RoutePointOrder", "N", 10),
    ];
    Ok(relation(
        l::POINT_TABLE,
        points,
        &point_fields,
        vec![index("ByOrder", true, false, &["RoutePointOrder", "ID"])],
    ))
}
pub fn business_process_entries(
    main: u64,
    points: u64,
    number_length: u32,
    singleton_task: Option<u64>,
    common: &[FieldEntry],
) -> Result<[Brace; 2]> {
    ensure!(
        main > 0
            && points > 0
            && main != points
            && number_length > 0
            && singleton_task.is_none_or(|task| task > 0),
        "invalid initial business process relation or number"
    );
    let mut fields = reference_start(l::PROCESS_TABLE, main);
    fields.extend([
        date("Date_Time"),
        flag("Completed"),
        string("Number", number_length, true),
        match singleton_task {
            Some(task) => reference("HeadTask", &format!("{}{task}", l::TASK_TABLE), 3),
            None => composite("HeadTask"),
        },
        flag("Started"),
    ]);
    fields.extend_from_slice(common);
    let keys = vec![
        index("ByBPNum", true, false, &["Number", "ID"]),
        index("ByBPDate", true, false, &["Date_Time", "ID"]),
        index(
            "ByCompleted",
            true,
            false,
            &["Completed", "Date_Time", "ID"],
        ),
        index("ByHeadTask", true, false, &["HeadTask", "ID"]),
        index("ByStarted", true, false, &["Started", "Date_Time", "ID"]),
    ];
    Ok([
        relation(l::PROCESS_TABLE, main, &fields, keys),
        business_process_point_entry(points)?,
    ])
}
pub struct TaskShape<'a> {
    pub number: u64,
    pub number_length: u32,
    pub variable: bool,
    pub description_length: u32,
    pub processes: &'a [(u64, u64)],
    pub addressing: &'a [FieldEntry],
    pub common: &'a [FieldEntry],
}
pub fn task_entry(shape: TaskShape<'_>) -> Result<Brace> {
    ensure!(
        shape.number > 0
            && shape.number_length > 0
            && shape.description_length > 0
            && shape
                .processes
                .iter()
                .all(|(p, r)| *p > 0 && *r > 0 && p != r),
        "invalid initial task relation or number"
    );
    let mut fields = reference_start(l::TASK_TABLE, shape.number);
    match shape.processes {
        [] => {}
        [(process, points)] => fields.extend([
            reference(
                "BusinessProcess",
                &format!("{}{process}", l::PROCESS_TABLE),
                3,
            ),
            reference("Point", &format!("{}{points}", l::POINT_TABLE), 3),
        ]),
        _ => fields.extend([composite("BusinessProcess"), composite("Point")]),
    }
    fields.extend([
        date("Date_Time"),
        string("Number", shape.number_length, shape.variable),
        string("Name", shape.description_length, true),
        flag("Executed"),
    ]);
    fields.extend_from_slice(shape.addressing);
    fields.extend_from_slice(shape.common);
    let mut indexes = vec![
        index("ByTaskNum", true, false, &["Number", "ID"]),
        index("ByTaskDate", true, false, &["Date_Time", "ID"]),
        index(
            "ByExecTaskDate",
            true,
            false,
            &["Executed", "Date_Time", "ID"],
        ),
    ];
    if !shape.processes.is_empty() {
        indexes.extend([
            index(
                "ByProcPoint",
                true,
                false,
                &["BusinessProcess", "Point", "ID"],
            ),
            index(
                "ByProcPointExec",
                true,
                false,
                &["Executed", "BusinessProcess", "Point", "ID"],
            ),
            index(
                "ByProcDate",
                true,
                false,
                &["BusinessProcess", "Date_Time", "ID"],
            ),
        ]);
    }
    indexes.extend([
        index("ByName", true, false, &["Name", "ID"]),
        index("ByNameExec", true, false, &["Executed", "Name", "ID"]),
    ]);
    if !shape.addressing.is_empty() {
        let keys = shape
            .addressing
            .iter()
            .map(|f| f.name.as_str())
            .chain(["ID"])
            .collect::<Vec<_>>();
        indexes.push(index("ByAddrProps", true, false, &keys));
    }
    Ok(relation(l::TASK_TABLE, shape.number, &fields, indexes))
}
