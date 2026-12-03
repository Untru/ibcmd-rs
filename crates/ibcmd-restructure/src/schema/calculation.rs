//! Exact typed initial calculation-chart and register relation definitions.
use super::{
    FieldEntry, TypeEntry, declared_index_brace as index, declared_index_with_record_number,
};
use crate::{brace::Brace, brace_list};
use anyhow::{Result, ensure};
use ibcmd_schema::calculation_families as l;

fn field(name: &str, tag: &str, width: u64) -> FieldEntry {
    FieldEntry::new(name, false, vec![TypeEntry::new(tag, width, 0, "", 0)])
}
fn reference(name: &str, table: &str, kind: i64) -> FieldEntry {
    FieldEntry::new(name, false, vec![TypeEntry::new("R", 0, 0, table, kind)])
}
fn numbered(number: u64) -> Result<()> {
    ensure!(
        number != 0 && number <= i64::MAX as u64,
        "calculation relation number outside native range"
    );
    Ok(())
}
fn variable(name: &str, length: u32) -> Result<FieldEntry> {
    ensure!(
        length > 0 && length < 0x8000_0000,
        "calculation string length is not represented"
    );
    Ok(field(name, "S", u64::from(length) | 0x8000_0000))
}
fn relation(
    name: &str,
    number: u64,
    owner: Option<&str>,
    fields: &[FieldEntry],
    subtables: Vec<Brace>,
    indexes: Vec<Brace>,
    reference_object: bool,
) -> Brace {
    brace_list![
        Brace::str(name),
        Brace::str(if owner.is_some() { "I" } else { "N" }),
        Brace::atom(number),
        Brace::str(owner.unwrap_or_default()),
        Brace::List(
            std::iter::once(Brace::atom(fields.len()))
                .chain(fields.iter().map(FieldEntry::to_brace))
                .collect()
        ),
        Brace::List(
            std::iter::once(Brace::atom(subtables.len()))
                .chain(subtables)
                .collect()
        ),
        Brace::List(
            std::iter::once(Brace::atom(indexes.len()))
                .chain(indexes)
                .collect()
        ),
        Brace::num(1),
        Brace::str(if reference_object { "R" } else { "S" }),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ]
}

/// Main chart with the native standard LeadingCK and optional DisplacedCK
/// subtables. The latter is accompanied by its numbered displacement
/// relation. Only the native assigned numbers vary across backends.
pub fn calculation_chart_entries(
    number: u64,
    displacement: Option<u64>,
    code_length: u32,
    description_length: u32,
    action_period: bool,
    shared: &[FieldEntry],
) -> Result<Vec<Brace>> {
    numbered(number)?;
    ensure!(
        action_period == displacement.is_some(),
        "calculation chart action/displacement relation mismatch"
    );
    let name = format!("{}{number}", l::CHART_TABLE);
    let mut fields = vec![
        reference("ID", &name, 2),
        field("Version", "V", 0),
        field("Marked", "L", 0),
        field("PredefinedID", "B", 16),
        variable("Code", code_length)?,
        variable("Description", description_length)?,
    ];
    if action_period {
        fields.push(field("BaseAsAct", "L", 0));
    }
    fields.extend_from_slice(shared);
    let leading = FieldEntry::new(
        "LeadingCKLeadingCK",
        false,
        vec![
            TypeEntry::new("E", 0, 0, "", 0),
            TypeEntry::new("R", 0, 0, "", 4),
        ],
    );
    let mut subs = vec![relation(
        "LeadingCK",
        0,
        Some(&name),
        &[
            field("LeadingCKLineNo", "N", 5),
            leading,
            field("PredefinedLeadingCKTableLine", "L", 0),
        ],
        vec![],
        vec![index(
            "ByLeadCKLeadCK",
            false,
            false,
            &["LeadingCKLeadingCK"],
        )],
        false,
    )];
    if action_period {
        subs.push(relation(
            "DisplacedCK",
            0,
            Some(&name),
            &[
                field("DisplacedCKLineNo", "N", 5),
                reference("DisplacedCKDisplCK", &name, 3),
                field("PredefinedDisplCKTableLine", "L", 0),
            ],
            vec![],
            vec![index(
                "ByDispCKDispCK",
                false,
                false,
                &["DisplacedCKDisplCK"],
            )],
            false,
        ));
    }
    let mut result = vec![relation(
        &name,
        number,
        None,
        &fields,
        subs,
        vec![
            index("ByPredefinedIDNotUniq", false, false, &["PredefinedID"]),
            index("Code", true, false, &["Code", "ID"]),
            index("Descr", true, false, &["Description", "ID"]),
        ],
        true,
    )];
    if let Some(n) = displacement {
        numbered(n)?;
        ensure!(n != number, "calculation chart relation number alias");
        let dn = format!("{}{n}", l::DISPLACEMENT_TABLE);
        result.push(relation(
            &dn,
            n,
            None,
            &[reference("CKRef", &name, 3), field("DisplNumber", "N", 10)],
            vec![],
            vec![
                index("ByRef", true, false, &["CKRef"]),
                index("ByDisplNumber", false, false, &["DisplNumber"]),
            ],
            false,
        ));
    }
    Ok(result)
}

/// Measured Month calculation register, single recorder, optional base dates.
pub fn calculation_register_entry(
    number: u64,
    recorder_number: u64,
    chart_number: u64,
    base_period: bool,
    shared: &[FieldEntry],
) -> Result<Brace> {
    for n in [number, recorder_number, chart_number] {
        numbered(n)?;
    }
    let name = format!("{}{number}", l::REGISTER_TABLE);
    let recorder = format!("Document{recorder_number}");
    let chart = format!("{}{chart_number}", l::CHART_TABLE);
    let mut fields = vec![
        field("Period", "T", 0),
        reference("Recorder", &recorder, 3),
        field("LineNo", "N", 9),
        reference("CalcKind", &chart, 3),
    ];
    if base_period {
        fields.extend([field("BPDateFrom", "T", 0), field("BPDateTill", "T", 0)]);
    }
    fields.extend([field("Active", "L", 0), field("Storno", "L", 0)]);
    fields.extend_from_slice(shared);
    Ok(relation(
        &name,
        number,
        None,
        &fields,
        vec![],
        vec![
            index("ByPeriodDim", false, false, &["Period"]),
            declared_index_with_record_number(
                "ByRecorder",
                true,
                true,
                true,
                &["Recorder", "LineNo"],
            ),
            index(
                "ByPRecorder",
                true,
                false,
                &["Period", "Recorder", "LineNo"],
            ),
        ],
        false,
    ))
}
