//! Document journal with standard fields and a bound document domain.
use super::*;

pub fn document_journal_entry(
    number: u64,
    documents: &[u64],
    number_types: Vec<TypeEntry>,
) -> Result<Brace> {
    use document_journal_layout as l;
    anyhow::ensure!(
        number > 0
            && !documents.is_empty()
            && documents.iter().all(|n| *n > 0)
            && !number_types.is_empty(),
        "invalid DocumentJournal relation identities or number"
    );
    let document = if let [one] = documents {
        TypeEntry::new("R", 0, 0, &format!("Document{one}"), 3)
    } else {
        TypeEntry::new("R", 0, 0, "", 4)
    };
    let fields = [
        FieldEntry::new("Document", false, vec![document]),
        FieldEntry::new("Date_Time", false, vec![TypeEntry::new("T", 0, 0, "", 0)]),
        FieldEntry::new("Marked", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        FieldEntry::new("Posted", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        FieldEntry::new("Number", false, number_types),
    ];
    let date_keys = ["Date_Time", "Document", "Marked"];
    let indexes = [
        declared_index_brace(l::BY_DOCUMENT, true, true, &["Document"]),
        declared_index_brace(l::BY_DOCUMENT_DATE, true, false, &date_keys),
    ];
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
    Ok(brace_list![
        Brace::str(format!("{}{number}", l::TABLE_KIND)),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        fields,
        brace_list![Brace::num(0)],
        indexes,
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}
