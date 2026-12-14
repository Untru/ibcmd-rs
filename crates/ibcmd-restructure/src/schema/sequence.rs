use super::*;

/// Main and boundary relations of a newly created sequence. The caller
/// supplies physical recorder numbers, typed dimensions and allocated shared
/// properties; no database-specific DDL logic is duplicated here.
pub fn sequence_entries(
    main: u64,
    boundary: u64,
    recorders: &[u64],
    dimensions: &[FieldEntry],
    shared: &[(FieldEntry, Option<u64>)],
) -> Result<[Brace; 2]> {
    use sequence_layout as l;
    anyhow::ensure!(
        main > 0
            && boundary > 0
            && main != boundary
            && !recorders.is_empty()
            && recorders.iter().all(|n| *n > 0),
        "invalid Sequence relation identities"
    );
    let period = FieldEntry::new("Period", false, vec![TypeEntry::new("T", 0, 0, "", 0)]);
    let recorder = match recorders {
        [number] => TypeEntry::new("R", 0, 0, &format!("Document{number}"), 3),
        _ => TypeEntry::new("R", 0, 0, "", 4),
    };
    let mut main_fields = vec![
        period.clone(),
        FieldEntry::new("Recorder", false, vec![recorder]),
    ];
    main_fields.extend_from_slice(dimensions);
    main_fields.extend(shared.iter().map(|(field, _)| field.clone()));
    let dims = dimensions
        .iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    let dims_period_recorder = dims
        .iter()
        .copied()
        .chain(["Period", "Recorder"])
        .collect::<Vec<_>>();
    let mut main_indexes = vec![
        declared_index_brace("ByRecorder", dims.is_empty(), true, &["Recorder"]),
        declared_index_brace("ByDims", true, false, &dims_period_recorder),
    ];
    for (field, index) in shared {
        if let Some(number) = index {
            main_indexes.push(declared_index_brace(
                &format!("{}{number}", l::SHARED_INDEX_KIND),
                false,
                false,
                &[&field.name],
            ));
        }
    }
    let mut boundary_fields = dimensions.to_vec();
    boundary_fields.push(period);
    boundary_fields.push(FieldEntry::new(
        "Recorder",
        false,
        vec![
            TypeEntry::new("E", 0, 0, "", 0),
            TypeEntry::new("R", 0, 0, "", 4),
        ],
    ));
    let boundary_indexes = if dims.is_empty() {
        Vec::new()
    } else {
        vec![declared_index_brace("ByDims", true, true, &dims)]
    };
    let relation =
        |kind: &str, number: u64, fields: Vec<FieldEntry>, indexes: Vec<Brace>| -> Brace {
            let fields = Brace::List(
                std::iter::once(Brace::atom(fields.len()))
                    .chain(fields.iter().map(FieldEntry::to_brace))
                    .collect(),
            );
            let indexes = Brace::List(
                std::iter::once(Brace::atom(indexes.len()))
                    .chain(indexes)
                    .collect(),
            );
            brace_list![
                Brace::str(format!("{kind}{number}")),
                Brace::str("N"),
                Brace::atom(number),
                Brace::str(""),
                fields,
                brace_list![Brace::num(0)],
                indexes,
                Brace::num(1),
                Brace::str("S"),
                brace_list![Brace::num(0)],
                brace_list![Brace::num(0)],
                Brace::str(""),
                Brace::num(0),
                Brace::num(0)
            ]
        };
    Ok([
        relation(l::TABLE_KIND, main, main_fields, main_indexes),
        relation(
            l::BOUNDARY_KIND,
            boundary,
            boundary_fields,
            boundary_indexes,
        ),
    ])
}
