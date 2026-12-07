//! The measured initial empty register relation contract used by all providers.
use super::{Brace, FieldEntry, IndexEntry, TypeEntry, field_columns};
use crate::brace_list;
use anyhow::{Result, ensure};
use ibcmd_schema::information_register as l;
use std::collections::BTreeSet;

pub struct InformationRegisterRelations {
    pub main: u64,
    pub options: Option<u64>,
    pub last: Option<u64>,
    pub first: Option<u64>,
}

pub fn information_register_entries(
    numbers: &InformationRegisterRelations,
    periodical: bool,
    recorder: Option<u64>,
    dimensions: &[FieldEntry],
    values: &[FieldEntry],
) -> Result<Vec<Brace>> {
    ensure!(
        !dimensions.is_empty(),
        "information register has no measured dimension key"
    );
    for dimension in dimensions {
        ensure!(
            field_columns(dimension)?
                .iter()
                .all(|column| !column.sql_type.is_unbounded()),
            "information register dimension contains an unindexable unlimited field"
        );
    }
    ensure!(
        recorder.is_none() || !periodical,
        "unmeasured periodical recorder register"
    );
    ensure!(
        numbers.options.is_some() == (numbers.first.is_some() || numbers.last.is_some())
            && (numbers.options.is_none() || periodical),
        "invalid information register totals relation inventory"
    );
    let mut seen = BTreeSet::new();
    for number in [
        Some(numbers.main),
        numbers.options,
        numbers.last,
        numbers.first,
        recorder,
    ]
    .into_iter()
    .flatten()
    {
        ensure!(
            (1..=i64::MAX as u64).contains(&number) && seen.insert(number),
            "invalid or duplicated register relation number"
        );
    }
    let mut fields = Vec::new();
    if periodical {
        fields.push(FieldEntry::new(
            "Period",
            false,
            vec![TypeEntry::new("T", 0, 0, "", 0)],
        ));
    }
    if let Some(number) = recorder {
        fields.extend([
            FieldEntry::new(
                "Recorder",
                false,
                vec![TypeEntry::new("R", 0, 0, &format!("Document{number}"), 3)],
            ),
            FieldEntry::new("LineNo", false, vec![TypeEntry::new("N", 9, 0, "", 0)]),
            FieldEntry::new("Active", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        ]);
    }
    fields.extend_from_slice(dimensions);
    fields.extend_from_slice(values);
    let mut field_names = BTreeSet::new();
    ensure!(
        fields
            .iter()
            .all(|field| !field.nullable && field_names.insert(field.name.to_ascii_lowercase())),
        "invalid or duplicate information register field"
    );
    let mut dims = dimensions
        .iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    let index = |name: &str, unique, clustered, fields: &[&str]| IndexEntry {
        name: name.into(),
        unique,
        clustered,
        fields: fields.iter().map(|key| (*key).to_owned()).collect(),
    };
    let mut indexes = Vec::new();
    if periodical {
        let by_period = std::iter::once("Period")
            .chain(dims.iter().copied())
            .collect::<Vec<_>>();
        indexes.push(index("ByPeriod", true, false, &by_period).to_brace());
        dims.push("Period");
    }
    if recorder.is_some() {
        indexes.push(
            index("ByRecorder", true, true, &["Recorder", "LineNo"])
                .to_brace_with_record_number(true),
        );
    }
    let by_dims = index("ByDims", recorder.is_none(), recorder.is_none(), &dims).to_brace();
    indexes.push(by_dims.clone());
    let relation = |kind: &str, number: u64, fields: &[FieldEntry], indexes: Vec<Brace>| -> Brace {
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
            Brace::str("S"),
            brace_list![Brace::num(0)],
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(0),
            Brace::num(0)
        ]
    };
    let mut result = vec![relation(l::TABLE_KIND, numbers.main, &fields, indexes)];
    if let Some(number) = numbers.options {
        result.push(relation(
            l::OPTION_KIND,
            number,
            &[FieldEntry::new(
                "SliceUsing",
                false,
                vec![TypeEntry::new("L", 0, 0, "", 0)],
            )],
            Vec::new(),
        ));
    }
    for (kind, number) in [
        (l::SLICE_LAST_KIND, numbers.last),
        (l::SLICE_FIRST_KIND, numbers.first),
    ] {
        if let Some(number) = number {
            result.push(relation(kind, number, &fields, vec![by_dims.clone()]));
        }
    }
    Ok(result)
}
