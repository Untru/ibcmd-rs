use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;

#[test]
fn settings_composer_data_and_output_parameters_place_all_members() -> anyhow::Result<()> {
    let xml = include_bytes!("fixtures/settings-composer-data-parameters/form.xml");
    let text = compile_native_form_body_through(xml, None, None, None)?;
    let parsed = parse_form_body_plain(&text)?;

    // Native 8.3.27.2214 verified tokens for attribute id=1 (dcsset:SettingsComposer):
    // Settings(0) -> DataParameters(0) -> Use(10000), Parameter(10001), ValuePicture(10002), Value(10003)
    for token in [
        "{4,{1},{0},{0},{10000}}",
        "{4,{1},{0},{0},{10001}}",
        "{4,{1},{0},{0},{10002}}",
        "{4,{1},{0},{0},{10003}}",
        // Settings(0) -> OutputParameters(5) -> same 4 member codes
        "{4,{1},{0},{5},{10000}}",
        "{4,{1},{0},{5},{10001}}",
        "{4,{1},{0},{5},{10002}}",
        "{4,{1},{0},{5},{10003}}",
    ] {
        assert!(
            parsed.layout.contains(token),
            "expected token {token} in layout:\n{}",
            parsed.layout
        );
    }

    // Verify exporter round-trip recovers every DataParameters / OutputParameters path.
    let exported = extract_form_body_xml_from_body_timed(
        &parsed,
        &FormParseContext::new(
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        ),
        None,
    )
    .ok_or_else(|| anyhow::anyhow!("expected compiled form body to export cleanly"))?;
    for expected_path in [
        "<DataPath>Composer.Settings.DataParameters</DataPath>",
        "<DataPath>Composer.Settings.DataParameters.Use</DataPath>",
        "<DataPath>Composer.Settings.DataParameters.Parameter</DataPath>",
        "<DataPath>Composer.Settings.DataParameters.Value</DataPath>",
        "<DataPath>Composer.Settings.DataParameters.ValuePicture</DataPath>",
        "<DataPath>Composer.Settings.OutputParameters</DataPath>",
        "<DataPath>Composer.Settings.OutputParameters.Use</DataPath>",
        "<DataPath>Composer.Settings.OutputParameters.Parameter</DataPath>",
        "<DataPath>Composer.Settings.OutputParameters.Value</DataPath>",
        "<DataPath>Composer.Settings.OutputParameters.ValuePicture</DataPath>",
    ] {
        assert!(
            exported.contains(expected_path),
            "expected exported XML to contain {expected_path}:\n{exported}"
        );
    }
    Ok(())
}
