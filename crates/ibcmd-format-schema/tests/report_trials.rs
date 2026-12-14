use ibcmd_format_schema::extension_properties::{Meaning, meaning};

#[test]
fn adopted_template_block_1115() {
    let guid = include_str!(
        "../../../tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/1115-template.txt"
    )
    .trim();
    assert_eq!(meaning("Template", guid), Some(Meaning::Block("Template")));
    assert_eq!(meaning("Document", guid), None);
}
