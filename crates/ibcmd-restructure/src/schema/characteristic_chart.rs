use super::*;

/// One initialization flag per non-separated chart with predefined data.
pub fn characteristic_state_entry(number: u64) -> Result<Brace> {
    state_entry(number, characteristic_chart_layout::STATE_KIND)
}

pub fn account_state_entry(number: u64) -> Result<Brace> {
    state_entry(number, account_chart_layout::STATE_KIND)
}

fn state_entry(number: u64, kind: &str) -> Result<Brace> {
    anyhow::ensure!(
        number > 0 && number <= i64::MAX as u64,
        "invalid chart state table number"
    );
    let initialized = FieldEntry::new(
        "PDInitialized",
        false,
        vec![TypeEntry::new("L", 0, 0, "", 0)],
    );
    Ok(brace_list![
        Brace::str(format!("{}{number}", kind)),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![Brace::num(1), initialized.to_brace()],
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// The measured reference table of a characteristic chart. Its actual
/// characteristic value domain is the generated TypeSets pattern, not a
/// column type: the TypeDescription is stored as a nullable binary body.
pub fn characteristic_chart_entry(
    number: u64,
    hierarchical: bool,
    code_length: u32,
    fixed_code: bool,
    description_length: u32,
    shared: Vec<FieldEntry>,
) -> Result<Brace> {
    use characteristic_chart_layout as l;
    anyhow::ensure!(
        number != 0
            && number <= i64::MAX as u64
            && code_length > 0
            && code_length < (1u32 << 31)
            && description_length > 0
            && description_length < (1u32 << 31),
        "invalid characteristic chart table number or string length"
    );
    let name = format!("{}{number}", l::TABLE_KIND);
    let field = |name, tag, a, nullable| {
        FieldEntry::new(name, nullable, vec![TypeEntry::new(tag, a, 0, "", 0)])
    };
    let reference = |field_name, kind| {
        FieldEntry::new(
            field_name,
            false,
            vec![TypeEntry::new("R", 0, 0, &name, kind)],
        )
    };
    let mut fields = vec![
        reference("ID", 2),
        field("Version", "V", 0, false),
        field("Marked", "L", 0, false),
        field("PredefinedID", "B", 16, false),
    ];
    if hierarchical {
        fields.extend([reference("ParentID", 3), field("Folder", "L", 0, false)]);
    }
    let variable = 1u64 << 31;
    fields.extend([
        field(
            "Code",
            "S",
            u64::from(code_length) | if fixed_code { 0 } else { variable },
            false,
        ),
        field(
            "Description",
            "S",
            u64::from(description_length) | variable,
            false,
        ),
        field("Type", "B", variable, true),
    ]);
    fields.extend(shared);
    let mut indexes = vec![
        index_brace(l::BY_PREDEFINED, false, &["PredefinedID"]),
        index_brace(l::BY_CODE, true, &["Code", "ID"]),
        index_brace(l::BY_DESCRIPTION, true, &["Description", "ID"]),
    ];
    if hierarchical {
        indexes.extend([
            index_brace(
                l::BY_PARENT_CODE,
                true,
                &["ParentID", "Folder", "Code", "ID"],
            ),
            index_brace(
                l::BY_PARENT_DESCRIPTION,
                true,
                &["ParentID", "Folder", "Description", "ID"],
            ),
        ]);
    }
    Ok(brace_list![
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
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}
