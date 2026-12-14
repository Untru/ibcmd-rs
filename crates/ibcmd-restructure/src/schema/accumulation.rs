//! Backend-neutral first-publication accumulation-register relation shapes.
use super::{FieldEntry, IndexEntry, TypeEntry, field_columns};
use crate::{brace::Brace, brace_list};
use anyhow::{Result, ensure};
use ibcmd_schema::accumulation_register as l;
use std::collections::BTreeSet;

pub struct AccumulationAggregateRelations {
    pub dimensions: Option<u64>,
    pub grid: u64,
    pub options: u64,
    pub dictionaries: Vec<u64>,
    pub delta: u64,
    pub buffer: u64,
    pub state: u64,
}

pub struct AccumulationRegisterRelations {
    pub main: u64,
    pub totals: Option<u64>,
    pub aggregates: Option<AccumulationAggregateRelations>,
}

pub(super) fn declared_index_with_record_number(
    name: &str,
    unique: bool,
    clustered: bool,
    record_number: bool,
    fields: &[&str],
) -> Brace {
    IndexEntry {
        name: name.into(),
        unique,
        clustered,
        fields: fields.iter().map(|name| (*name).to_owned()).collect(),
    }
    .to_brace_with_record_number(record_number)
}

fn index(name: &str, unique: bool, clustered: bool, fields: &[&str]) -> Brace {
    declared_index_with_record_number(name, unique, clustered, false, fields)
}

fn field(name: &str, tag: &str, width: u64, scale: u64) -> FieldEntry {
    FieldEntry::new(name, false, vec![TypeEntry::new(tag, width, scale, "", 0)])
}
fn date(name: &str) -> FieldEntry {
    field(name, "T", 0, 0)
}
fn flag(name: &str) -> FieldEntry {
    field(name, "L", 0, 0)
}
fn integer(name: &str, width: u64) -> FieldEntry {
    field(name, "N", width, 0)
}
fn binary(name: &str, width: u64) -> FieldEntry {
    field(name, "B", width, 0)
}
fn dictionary_key(name: &str) -> FieldEntry {
    let mut f = integer(name, 10);
    f.types[0].six = Some(1);
    f
}

pub(super) fn relation(
    name: String,
    number: u64,
    fields: &[FieldEntry],
    indexes: Vec<Brace>,
) -> Brace {
    brace_list![
        Brace::str(name),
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
}

/// Native totals widen the precision by six, preserving scale. A Boolean
/// resource is accumulated numerically. No other member pattern is inferred.
pub fn accumulation_total_resource(resource: &FieldEntry) -> Result<FieldEntry> {
    let [ty] = resource.types.as_slice() else {
        anyhow::bail!("unmeasured accumulation register composite resource");
    };
    let (precision, scale) = match ty.tag.as_str() {
        "N" => (
            ty.a.checked_add(6).filter(|v| *v <= 38).ok_or_else(|| {
                anyhow::anyhow!("accumulation resource totals precision exceeds numeric capacity")
            })?,
            ty.b,
        ),
        "L" => (6, 0),
        _ => anyhow::bail!("unmeasured accumulation register resource type"),
    };
    Ok(field(&resource.name, "N", precision, scale))
}

/// Dimension slots preserve the logical field, UseInTotals, and optional
/// allocated plain index; property slots are independently allocated.
pub type AccumulationDimension = (FieldEntry, bool, Option<u64>);
pub type AccumulationProperty = (FieldEntry, Option<u64>);

pub fn accumulation_register_entries(
    numbers: &AccumulationRegisterRelations,
    balance: bool,
    splitting: bool,
    recorders: &[u64],
    dimensions: &[AccumulationDimension],
    resources: &[FieldEntry],
    properties: &[AccumulationProperty],
) -> Result<Vec<Brace>> {
    ensure!(
        numbers.main > 0
            && !recorders.is_empty()
            && recorders.iter().all(|v| *v > 0)
            && numbers.aggregates.is_some() != balance
            && (!splitting || balance)
            && numbers.totals.is_some() == (balance || dimensions.iter().any(|(_, used, _)| *used)),
        "invalid accumulation register relation inventory"
    );
    let mut allocations = BTreeSet::new();
    let mut allocate = |n: u64| -> Result<()> {
        ensure!(
            (1..=i64::MAX as u64).contains(&n) && allocations.insert(n),
            "invalid or duplicate accumulation allocation number"
        );
        Ok(())
    };
    allocate(numbers.main)?;
    for n in recorders.iter().copied().chain(numbers.totals) {
        allocate(n)?;
    }
    if let Some(agg) = &numbers.aggregates {
        for n in [agg.grid, agg.options, agg.delta, agg.buffer, agg.state]
            .into_iter()
            .chain(agg.dimensions)
            .chain(agg.dictionaries.iter().copied())
        {
            allocate(n)?;
        }
    }
    let mut field_names = [
        "period",
        "recorder",
        "lineno",
        "active",
        "recordkind",
        "splitter",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<BTreeSet<_>>();
    for field in dimensions
        .iter()
        .map(|(f, _, _)| f)
        .chain(resources)
        .chain(properties.iter().map(|(f, _)| f))
    {
        ensure!(
            !field.nullable && field_names.insert(field.name.to_ascii_lowercase()),
            "invalid or duplicate accumulation member field"
        );
    }
    for (dimension, _, number) in dimensions {
        ensure!(
            field_columns(dimension)?
                .iter()
                .all(|column| !column.sql_type.is_unbounded()),
            "unindexable accumulation register dimension"
        );
        if let Some(n) = number {
            allocate(*n)?;
        }
    }
    for (property, number) in properties {
        if let Some(n) = number {
            ensure!(
                field_columns(property)?
                    .iter()
                    .all(|column| !column.sql_type.is_unbounded()),
                "unindexable accumulation register property"
            );
            allocate(*n)?;
        }
    }
    let recorder = match recorders {
        [n] => TypeEntry::new("R", 0, 0, &format!("Document{n}"), 3),
        _ => TypeEntry::new("R", 0, 0, "", 4),
    };
    let mut fields = vec![
        date("Period"),
        FieldEntry::new("Recorder", false, vec![recorder]),
        integer("LineNo", 9),
        flag("Active"),
    ];
    if balance {
        fields.push(integer("RecordKind", 1));
    }
    fields.extend(dimensions.iter().map(|(f, _, _)| f.clone()));
    fields.extend_from_slice(resources);
    fields.extend(properties.iter().map(|(f, _)| f.clone()));
    let mut indexes = vec![
        index("ByPeriod", true, true, &["Period", "Recorder", "LineNo"]),
        declared_index_with_record_number("ByRecorder", true, false, true, &["Recorder", "LineNo"]),
    ];
    for (f, _, number) in dimensions {
        if let Some(n) = number {
            indexes.push(index(
                &format!("{}{n}", l::DIMENSION_INDEX),
                true,
                false,
                &[&f.name, "Period", "Recorder", "LineNo"],
            ));
        }
    }
    for (f, number) in properties {
        if let Some(n) = number {
            indexes.push(index(
                &format!("{}{n}", l::PROPERTY_INDEX),
                true,
                false,
                &[&f.name, "Period", "Recorder", "LineNo"],
            ));
        }
    }
    let mut result = vec![relation(
        format!("{}{n}", l::TABLE_KIND, n = numbers.main),
        numbers.main,
        &fields,
        indexes,
    )];
    let totals_resources = resources
        .iter()
        .map(accumulation_total_resource)
        .collect::<Result<Vec<_>>>()?;
    if let Some(n) = numbers.totals {
        let dims = dimensions
            .iter()
            .filter(|(_, used, _)| balance || *used)
            .collect::<Vec<_>>();
        let mut fields = vec![date("Period")];
        fields.extend(dims.iter().map(|(f, _, _)| f.clone()));
        fields.extend_from_slice(&totals_resources);
        if splitting {
            fields.push(integer("Splitter", 10));
        }
        let mut key = vec!["Period"];
        key.extend(dims.iter().map(|(f, _, _)| f.name.as_str()));
        if splitting {
            key.push("Splitter");
        }
        let mut indexes = vec![index("ByDims", true, true, &key)];
        for (f, _, number) in dims.iter().skip(1) {
            if let Some(id) = number {
                indexes.push(index(
                    &format!("{}{id}", l::DIMENSION_INDEX),
                    false,
                    false,
                    &["Period", &f.name],
                ));
            }
        }
        let kind = if balance {
            l::BALANCE_TOTALS_KIND
        } else {
            l::TURNOVER_TOTALS_KIND
        };
        result.push(relation(format!("{kind}{n}"), n, &fields, indexes));
    }
    if let Some(agg) = &numbers.aggregates {
        ensure!(
            agg.dictionaries.len() == dimensions.len()
                && dimensions.len() <= l::MAX_AGGREGATE_DIMENSIONS,
            "invalid accumulation aggregate dimension inventory"
        );
        if let Some(n) = agg.dimensions {
            result.push(relation(
                l::AGG_DIMS_KIND.into(),
                n,
                &[
                    binary("RegID", 16),
                    binary("DimUUID", 16),
                    integer("DimCode", 2),
                ],
                vec![index("ByID", true, true, &["RegID", "DimUUID"])],
            ));
        }
        let mut grid = vec![
            binary("RegID", 16),
            flag("Use"),
            integer("Level", 2),
            integer("DefaultPeriodic", 1),
            integer("Periodicity", 1),
            date("PrdBeg"),
            date("PrdEnd"),
        ];
        grid.extend((1..=l::MAX_AGGREGATE_DIMENSIONS).map(|n| flag(&format!("DimUse{n}"))));
        grid.extend([
            integer("Size", 15),
            flag("Updated"),
            integer("Version", 10),
            binary("ID", 4),
            date("DefaultPrdBeg"),
            date("DefaultPrdEnd"),
            integer("Prob", 10),
            binary("Data", 32),
            date("OffDate"),
        ]);
        result.push(relation(
            format!("{}{}", l::AGG_GRID_KIND, agg.grid),
            agg.grid,
            &grid,
            vec![index(
                "ByID",
                true,
                true,
                &["RegID", "DefaultPeriodic", "ID", "Updated"],
            )],
        ));
        result.push(relation(
            format!("{}{}", l::AGG_OPT_KIND, agg.options),
            agg.options,
            &[
                binary("RegID", 16),
                flag("AggMode"),
                flag("EnableUse"),
                date("FillStartDate"),
                date("FillEndDate"),
                integer("DeltaPeriodic", 1),
                integer("BufferPeriodic", 1),
                integer("State", 15),
            ],
            vec![index("ByID", true, true, &["RegID"])],
        ));
        for (ordinal, ((dim, _, _), n)) in dimensions.iter().zip(&agg.dictionaries).enumerate() {
            result.push(relation(
                format!("{}{n}", l::dictionary_kind(ordinal)),
                *n,
                &[dictionary_key("DimKey"), dim.clone()],
                vec![
                    index("ByKey", false, true, &["DimKey"]),
                    index("ByDim", true, false, &[&dim.name]),
                ],
            ));
        }
        for (kind, n, key_fields) in [
            (
                l::DELTA_KIND,
                agg.delta,
                dimensions
                    .iter()
                    .map(|(f, _, _)| f.clone())
                    .collect::<Vec<_>>(),
            ),
            (
                l::BUFFER_KIND,
                agg.buffer,
                dimensions
                    .iter()
                    .map(|(f, _, _)| dictionary_key(&f.name))
                    .collect::<Vec<_>>(),
            ),
        ] {
            let mut fields = vec![date("Period")];
            fields.extend(key_fields);
            fields.extend_from_slice(&totals_resources);
            result.push(relation(format!("{kind}{n}"), n, &fields, Vec::new()));
        }
        result.push(relation(
            format!("{}{}", l::STATE_KIND, agg.state),
            agg.state,
            &[
                binary("ID", 8),
                date("Period"),
                integer("Splitter", 10),
                date("PrdBeg"),
                date("PrdEnd"),
                integer("DimsMap", 31),
                integer("UseCnt", 23),
            ],
            vec![
                index("ById", false, true, &["ID", "Period", "Splitter"]),
                index("ByDMap", false, false, &["DimsMap"]),
            ],
        ));
    }
    Ok(result)
}

pub fn accumulation_option_entry(number: u64) -> Result<Brace> {
    register_option_entry(number, l::OPTION_KIND)
}

pub(super) fn register_option_entry(number: u64, kind: &str) -> Result<Brace> {
    ensure!(
        (1..=i64::MAX as u64).contains(&number),
        "invalid register option relation number"
    );
    Ok(relation(
        format!("{kind}{number}"),
        number,
        &[
            binary("RegID", 16),
            date("Period"),
            flag("ActualPeriod"),
            integer("Periodicity", 2),
            integer("RepetitionFactor", 2),
            integer("UseTotals", 1),
            date("MinPeriod"),
            flag("UseSplitter"),
            date("MinCalculatedPeriod"),
        ],
        vec![index("ByRegID", true, true, &["RegID"])],
    ))
}
