//! Measured initial account chart main relation without extra dimensions.
use super::*;

pub fn account_chart_entry(
    number: u64,
    code_length: u32,
    description_length: u32,
    order_length: u32,
    shared: Vec<FieldEntry>,
) -> Result<Brace> {
    chart_entry(
        number,
        code_length,
        description_length,
        order_length,
        shared,
        false,
    )
}

/// Version8_1 marks a predefined row with IsMetadata and uses the item UUID
/// as ID. There is no separate PredefinedID column or corresponding index.
pub fn legacy_account_chart_entry(
    number: u64,
    code_length: u32,
    description_length: u32,
) -> Result<Brace> {
    chart_entry(number, code_length, description_length, 0, Vec::new(), true)
}

fn chart_entry(
    number: u64,
    code_length: u32,
    description_length: u32,
    order_length: u32,
    shared: Vec<FieldEntry>,
    legacy: bool,
) -> Result<Brace> {
    anyhow::ensure!(
        number > 0
            && number <= i64::MAX as u64
            && code_length > 0
            && code_length < (1u32 << 31)
            && description_length > 0
            && description_length < (1u32 << 31)
            && order_length < (1u32 << 31),
        "invalid account chart number or string lengths"
    );
    let name = format!("{}{number}", account_chart_layout::TABLE_KIND);
    let field = |name, tag, a| FieldEntry::new(name, false, vec![TypeEntry::new(tag, a, 0, "", 0)]);
    let reference = |field_name, kind| {
        FieldEntry::new(
            field_name,
            false,
            vec![TypeEntry::new("R", 0, 0, &name, kind)],
        )
    };
    let string = |name, length| field(name, "S", (1u64 << 31) | u64::from(length));
    let mut fields = vec![
        reference("ID", 2),
        field("Version", "V", 0),
        field("Marked", "L", 0),
        if legacy {
            field("IsMetadata", "L", 0)
        } else {
            field("PredefinedID", "B", 16)
        },
        reference("ParentID", 3),
        string("Code", code_length),
        string("Description", description_length),
    ];
    if order_length > 0 {
        fields.push(string("OrderField", order_length));
    }
    fields.extend([field("Kind", "N", 1), field("OffBalance", "L", 0)]);
    fields.extend(shared);
    let mut indexes = Vec::new();
    if !legacy {
        indexes.push(index_brace(
            "ByPredefinedIDNotUniq",
            false,
            &["PredefinedID"],
        ));
    }
    indexes.extend([
        index_brace("ByCode", true, &["Code", "ID"]),
        index_brace("ByParentCode", true, &["ParentID", "Code", "ID"]),
        index_brace("ByDescr", true, &["Description", "ID"]),
        index_brace("ByParentDescr", true, &["ParentID", "Description", "ID"]),
    ]);
    if order_length > 0 {
        indexes.extend([
            index_brace("ByOrder", true, &["OrderField", "ID"]),
            index_brace("ByParentOrder", true, &["ParentID", "OrderField", "ID"]),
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
