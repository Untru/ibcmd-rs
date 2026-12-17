use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;

#[test]
fn settings_composer_available_fields_place_field_picture_and_title() -> anyhow::Result<()> {
    let xml = include_bytes!("fixtures/settings-composer-available-fields/form.xml");
    let text = compile_native_form_body_through(xml, None, None, None)?;
    let parsed = parse_form_body_plain(&text)?;

    // Native 8.3.27.2214 verified tokens for attribute id=7 (dcsset:SettingsComposer):
    // Settings(0) -> Selection(2) -> SelectionAvailableFields(0) -> FieldPicture(10000) / Title(10001)
    assert!(
        parsed.layout.contains("{5,{7},{0},{2},{0},{10000}}"),
        "expected SelectionAvailableFields.FieldPicture token in layout:\n{}",
        parsed.layout
    );
    assert!(
        parsed.layout.contains("{5,{7},{0},{2},{0},{10001}}"),
        "expected SelectionAvailableFields.Title token in layout:\n{}",
        parsed.layout
    );
    // Settings(0) -> Order(3) -> OrderAvailableFields(0) -> FieldPicture(10000)
    assert!(
        parsed.layout.contains("{5,{7},{0},{3},{0},{10000}}"),
        "expected OrderAvailableFields.FieldPicture token in layout:\n{}",
        parsed.layout
    );
    Ok(())
}
