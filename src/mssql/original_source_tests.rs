//! These exercise the same private encoder/read handlers used by source apply.
use super::*;
use crate::mssql_source_change::HeldSourceRoot;
use std::sync::Arc;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("ibcmd-compiler-original-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }
    fn source(&self) -> MetadataSourceContext {
        MetadataSourceContext::with_original_source(Arc::new(
            HeldSourceRoot::open_compiler_operation(&self.0).unwrap(),
        ))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        assert!(
            self.0
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("ibcmd-compiler-original-")
        );
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn actual_module_encoder_consumes_owned_original_in_both_dialects() {
    let fixture = Fixture::new();
    let path = fixture.write(
        "CommonModules/M/Ext/Module.bsl",
        b"Procedure Example() Export\r\nEndProcedure\r\n",
    );
    let source = fixture.source();
    for dialect in ["2.20", "2.21"] {
        let axes = mssql_compile_axes(XmlDialect::parse(dialect).unwrap());
        let key = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0";
        // Positive actual encoder before integrity-negative attempts.
        let ordinary = pack_module_body_source(&path, key, &axes).unwrap();
        let owned = pack_module_body_source_with_source(&path, key, &axes, Some(&source)).unwrap();
        assert_eq!(owned.blob, ordinary.blob);
        assert_eq!(owned.output_sha256, ordinary.output_sha256);
        assert_eq!(owned.text_bytes, ordinary.text_bytes);
        assert!(
            pack_module_body_source_with_source(
                &fixture.0.join("late.bsl"),
                key,
                &axes,
                Some(&source)
            )
            .is_err()
        );
    }
    source.require_original_unchanged().unwrap();
}

#[test]
fn actual_html_handler_reads_pages_and_attachments_through_same_owner() {
    let fixture = Fixture::new();
    let body = fixture.write("Reports/R/Templates/Page/Ext/Template.xml",
        br#"<?xml version="1.0" encoding="UTF-8"?><Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"><Page>index</Page></Help>"#);
    fixture.write(
        "Reports/R/Templates/Page/Ext/Template/index.html",
        b"<html><body>Example</body></html>",
    );
    fixture.write(
        "Reports/R/Templates/Page/Ext/Template/_files/a.txt",
        b"attachment",
    );
    let source = fixture.source();
    let ordinary =
        read_help_source_parts(&body, "Template", HtmlPageOwner::Template, None).unwrap();
    let owned =
        read_help_source_parts(&body, "Template", HtmlPageOwner::Template, Some(&source)).unwrap();
    assert_eq!(owned, ordinary);
    assert_eq!(owned.0.len(), 1);
    assert_eq!(owned.1, vec![("a.txt".to_owned(), b"attachment".to_vec())]);
    fixture.write(
        "Reports/R/Templates/Page/Ext/Template/_files/late.txt",
        b"not in census",
    );
    assert!(
        read_help_source_parts(&body, "Template", HtmlPageOwner::Template, Some(&source)).is_err()
    );
    assert!(source.require_original_unchanged().is_err());
}

#[test]
fn actual_module_encoder_does_not_use_new_unadmitted_file_or_another_context() {
    let first = Fixture::new();
    let second = Fixture::new();
    let relative = "CommonModules/M/Ext/Module.bsl";
    let first_path = first.write(relative, b"// FIRST\r\n");
    let second_path = second.write(relative, b"// SECOND\r\n");
    let source = first.source();
    let axes = legacy_non_xml_compile_axes();
    let key = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0";
    assert!(pack_module_body_source_with_source(&first_path, key, &axes, Some(&source)).is_ok());
    assert!(pack_module_body_source_with_source(&second_path, key, &axes, Some(&source)).is_err());
    let late = first.write(
        "late.bsl",
        b"// actual file exists but was not admitted\r\n",
    );
    assert!(pack_module_body_source_with_source(&late, key, &axes, Some(&source)).is_err());
}

/// A context on a held tree answers what the tree answers: its canonical
/// root, the very bytes the tree captured, and the tree's own errors, read
/// errors as the tree's message and the change check as the tree's
/// `SourceChangeError` itself.
#[test]
fn a_context_on_a_held_tree_answers_with_the_trees_own_bytes_and_errors() {
    use crate::module_blob::SourceBytes;
    use crate::mssql_source_change::SourceChangeError;

    let fixture = Fixture::new();
    let path = fixture.write("CommonModules/M/Ext/Module.bsl", b"// ORIGINAL\r\n");
    let held = Arc::new(HeldSourceRoot::open_compiler_operation(&fixture.0).unwrap());
    let source = MetadataSourceContext::with_original_source(held.clone());

    let held_root = held.canonical_root().to_owned();
    assert_eq!(
        source
            .read_source(&held_root.join("CommonModules/M/Ext/Module.bsl"))
            .unwrap()
            .into_vec(),
        b"// ORIGINAL\r\n"
    );
    let SourceBytes::Shared(bytes) = source.read_source(&path).unwrap() else {
        panic!("a held tree's file is read from the tree");
    };
    assert!(Arc::ptr_eq(
        &bytes,
        &held.read_original_path(&path).unwrap()
    ));

    use std::io::ErrorKind;
    for (missing, kind) in [
        (fixture.0.join("late.bsl"), ErrorKind::NotFound),
        (std::env::temp_dir().join("elsewhere.bsl"), ErrorKind::Other),
    ] {
        let expected = held.read_original_path(&missing).unwrap_err();
        let error = match source.read_source(&missing) {
            Err(error) => error,
            Ok(_) => panic!("{} is not in the held tree", missing.display()),
        };
        assert_eq!(error.kind(), kind);
        assert_eq!(error.to_string(), expected.to_string());
    }

    source.require_original_unchanged().unwrap();
    fs::write(&path, b"// CHANGED\r\n").unwrap();
    let expected = held.require_unchanged().unwrap_err();
    let error = source.require_original_unchanged().unwrap_err();
    assert_eq!(error.downcast_ref::<SourceChangeError>(), Some(&expected));
    assert_eq!(error.chain().count(), 1);
    assert_eq!(format!("{error:#}"), expected.to_string());
}

fn grid_additions() -> String {
    let mut additions = String::new();
    for (id, kind, mode) in [
        (5, "SearchString", "SearchStringRepresentation"),
        (8, "ViewStatus", "ViewStatusRepresentation"),
        (11, "SearchControl", "SearchControl"),
    ] {
        additions.push_str(&format!(
            r#"<{kind}Addition name="Grid{kind}" id="{id}">
            <AdditionSource><Item>Grid</Item><Type>{mode}</Type></AdditionSource>
            <ContextMenu name="Grid{kind}ContextMenu" id="{}"/>
            <ExtendedTooltip name="Grid{kind}ExtendedTooltip" id="{}"/>
            </{kind}Addition>"#,
            id + 1,
            id + 2
        ));
    }
    additions
}

#[test]
fn stored_table_events_follow_the_comparison_xml_version() -> Result<()> {
    // As in the native form_events dumps, the table needs a data path.
    // An unbound table keeps these UUIDs even in 2.21.
    let selected = "147fd867-8f22-4463-939d-4b48c5860c89";
    let hover = "c676f87f-6c33-4dba-aad8-0526726d1bcf";
    let additions = grid_additions();
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
        <AutoCommandBar name="Bar" id="-1"/><ChildItems><Table name="Grid" id="1">
        <DataPath>Rows</DataPath>
        <ContextMenu name="Menu" id="2"/><AutoCommandBar name="Actions" id="3"/>
        <ExtendedTooltip name="Tip" id="4"/>{additions}
        <Events><Event name="{selected}">SelectRows</Event><Event name="{hover}">Hover</Event></Events>
        </Table></ChildItems><Attributes><Attribute name="Rows" id="1">
        <Type><v8:Type>v8:ValueTable</v8:Type></Type></Attribute></Attributes></Form>"#
    );
    let table =
        ibcmd_form_writer::pack_native_form_body_blob_through(xml.as_bytes(), None, None, None)?;
    for modern in [false, true] {
        let bytes = crate::mssql_dump::extract_import_form_xml(&table.blob, modern, false)?;
        let exported = std::str::from_utf8(&bytes)?;
        for (uuid, name, handler) in [
            (selected, "OnSelectedRowsSetChange", "SelectRows"),
            (hover, "OnHover", "Hover"),
        ] {
            let key = if modern { name } else { uuid };
            let event = format!(r#"<Event name="{key}">{handler}</Event>"#);
            assert!(exported.contains(&event), "missing {event} in {exported}");
        }
    }
    Ok(())
}

#[test]
fn held_form_resolves_external_roles_and_rejects_unverified_visibility_changes() -> Result<()> {
    let fixture = Fixture::new();
    let role = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let additions = grid_additions();
    let role_form = |name: &str| {
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
            <AutoCommandBar name="Bar" id="-1"/><ChildItems><Table name="Grid" id="1">
            <UserVisible><xr:Common>true</xr:Common><xr:Value name="{name}">false</xr:Value></UserVisible>
            <ContextMenu name="Menu" id="2"/><AutoCommandBar name="Actions" id="3"/>
            <ExtendedTooltip name="Tip" id="4"/>{additions}</Table></ChildItems></Form>"#
        )
    };
    let xml = role_form(role);
    let named = role_form("Role.Missing");
    fixture.write("CommonForms/Item/Ext/Form.xml", named.as_bytes());
    let descriptor = br#"<MetaDataObject version="2.20"><CommonForm uuid="bbbbbbbb-0000-4000-8000-000000000001"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#;
    let metadata = fixture.write("CommonForms/Item.xml", descriptor);
    let mut source = fixture.source();
    let pack = |xml: &str, context: Option<&dyn MetadataSource>| {
        ibcmd_form_writer::pack_native_form_body_blob_through(xml.as_bytes(), None, context, None)
    };
    let original = pack(&xml, None)?;
    let stage = |source: &MetadataSourceContext| -> Result<Vec<u8>> {
        let properties = parse_simple_metadata_xml_properties(descriptor)?;
        let key = format!("{}.0", properties.uuid);
        offline_compile::with_test_rows(&fixture.0, [(key, original.blob.clone())].into(), |sql| {
            let mut rows = prepare_form_body_row(
                sql,
                "offline",
                &metadata,
                descriptor,
                &properties,
                Some(source),
                &mssql_compile_axes_from_metadata_xml(descriptor)?,
                None,
            )?;
            Ok(rows.remove(0).blob)
        })
    };
    assert!(pack(&named, Some(&source)).is_err());
    assert_eq!(stage(&source)?, original.blob);
    let forms = FormImports::new(&fixture.0);
    stage_field_with_warnings(&fixture, &original.blob, Some(&source), Some(&forms))?;
    let warning = forms.warnings_for(|_| true).join("\n");
    assert!(warning.contains("not checked, no names: 1"), "{warning}");
    assert!(!warning.contains(role), "{warning}");
    let changed = named.replace(">false<", ">true<");
    fixture.write("CommonForms/Item/Ext/Form.xml", changed.as_bytes());
    source = fixture.source();
    let error = stage(&source).unwrap_err();
    assert!(format!("{error:#}").contains("Role.Missing"));
    source.set_external_references(
        Default::default(),
        [
            ("Role.Missing".into(), role.into()),
            ("CommonPicture.Icon".into(), role.into()),
        ]
        .into(),
    );
    assert_eq!(
        source.resolve_common_picture_uuid("CommonPicture.Icon")?,
        role
    );
    assert_eq!(pack(&named, Some(&source))?.blob, original.blob);
    let resolved = stage(&source)?;
    // Stored and new tables have different picture path defaults. Compare
    // both visibility values against the same row, using the role UUID directly.
    let expected = |xml: &str| {
        ibcmd_form_writer::pack_native_form_body_blob_for_patch(
            xml.as_bytes(),
            None,
            None,
            None,
            Some(&original.blob),
        )
    };
    assert_ne!(resolved, expected(&xml)?.blob);
    assert_eq!(resolved, expected(&xml.replace(">false<", ">true<"))?.blob);
    Ok(())
}

#[test]
fn held_form_bindings_only_fill_absent_descriptors() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("Roles/Damaged.xml", b"<");
    let mut source = fixture.source();
    let id = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    source.set_external_references(
        [
            ("DefinedType.Label".into(), id.into()),
            ("CatalogRef.Entry".into(), id.into()),
        ]
        .into(),
        [
            ("SettingsStorage.User".into(), id.into()),
            ("FunctionalOption.Enabled".into(), id.into()),
            ("StyleItem.Accent".into(), id.into()),
            ("Role.Damaged".into(), id.into()),
        ]
        .into(),
    );
    for reference in ["cfg:DefinedType.Label", "cfg:CatalogRef.Entry"] {
        assert_eq!(source.resolve_metadata_type_id(reference)?, id);
    }
    for reference in ["SettingsStorage.User", "FunctionalOption.Enabled"] {
        assert_eq!(source.resolve_metadata_reference_uuid(reference)?, id);
    }
    assert_eq!(source.resolve_style_item_uuid("StyleItem.Accent")?, id);
    assert!(
        source
            .resolve_simple_metadata_uuid("Role.Damaged", "Role", "Roles", "Role.")
            .is_err()
    );
    Ok(())
}

const FIELD_DESCRIPTOR: &[u8] = br#"<MetaDataObject version="2.20"><CommonForm uuid="bbbbbbbb-0000-4000-8000-000000000001"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#;

fn field_form(version: &str, path: &str, ty: &str, properties: &str) -> String {
    format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core"
        xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:xs="http://www.w3.org/2001/XMLSchema"
        xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{version}">
        <AutoCommandBar name="Bar" id="-1"/><ChildItems><InputField name="Editor" id="1">
        <DataPath>{path}</DataPath>{properties}
        <ContextMenu name="EditorMenu" id="2"/><ExtendedTooltip name="EditorTip" id="3"/>
        </InputField></ChildItems><Attributes><Attribute name="Object" id="1">
        <Type><v8:Type>{ty}</v8:Type></Type></Attribute></Attributes></Form>"#
    )
}

fn stage_field(
    fixture: &Fixture,
    stored: &[u8],
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<u8>> {
    stage_field_with_warnings(fixture, stored, source, None)
}

fn stage_field_with_warnings(
    fixture: &Fixture,
    stored: &[u8],
    source: Option<&MetadataSourceContext>,
    forms: Option<&FormImports>,
) -> Result<Vec<u8>> {
    let metadata = fixture.0.join("CommonForms/Item.xml");
    let descriptor = fs::read(&metadata)?;
    let properties = parse_simple_metadata_xml_properties(&descriptor)?;
    let rows = [(format!("{}.0", properties.uuid), stored.to_vec())].into();
    offline_compile::with_test_rows(&fixture.0, rows, |sql| {
        let mut rows = prepare_form_body_row(
            sql,
            "offline",
            &metadata,
            &descriptor,
            &properties,
            source,
            &mssql_compile_axes_from_metadata_xml(&descriptor)?,
            forms.map(FormWarnings::Patch),
        )?;
        Ok(rows.remove(0).blob)
    })
}

const FIELD_INPUTS: [(&str, &str, &str, &str, &str); 10] = [
    (
        "2.20",
        "Object",
        "xs:string",
        "<TextColor>style:AccentInk</TextColor>",
        "StyleItems/AccentInk.xml",
    ),
    (
        "2.20",
        "Object",
        "xs:string",
        r#"<Font kind="StyleItem" ref="style:AccentFace"/>"#,
        "StyleItems/AccentFace.xml",
    ),
    (
        "2.20",
        "Object.Code",
        "cfg:CatalogObject.Entry",
        "",
        "Catalogs/Entry.xml",
    ),
    (
        "2.20",
        "Object.Target.Code",
        "cfg:CatalogObject.Entry",
        "",
        "DefinedTypes/TargetType.xml",
    ),
    (
        "2.21",
        "Object",
        "xs:string",
        "<Picture><xr:Ref>CommonPicture.Icon</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture>",
        "CommonPictures/Icon.xml",
    ),
    (
        "2.20",
        "Object.Enabled",
        "cfg:ConstantsSet",
        "",
        "Constants/Enabled.xml",
    ),
    (
        "2.20",
        "Object.RegisterRecords.Totals",
        "cfg:DocumentObject.Entry",
        "",
        "AccountingRegisters/Totals.xml",
    ),
    (
        "2.20",
        "Object.Code",
        "cfg:CatalogRef.Entry</v8:Type><v8:Type>cfg:CatalogRef.Other",
        "",
        "Catalogs/Entry.xml",
    ),
    (
        "2.20",
        "Object",
        "d5p1:Chart",
        "",
        "StyleItems/ChartInk.xml",
    ),
    (
        "2.20",
        "Object",
        "xs:string",
        "",
        "CommandGroups/Actions.xml",
    ),
];

fn chart_form(xml: &str, color: &str) -> String {
    let settings = include_str!("../../tests/fixtures/native-evidence/8.3.27.2214/form-chart-series-count/native/zero-series-settings.xml")
        .replace("<d4p1:bkgColor>#FFFFFF", &format!("<d4p1:bkgColor>{color}"));
    xml.replace("<Form ", r#"<Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:d5p1="http://v8.1c.ru/8.2/data/chart" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" "#)
        .replace("</Attribute>", &format!("{settings}</Attribute>"))
}

#[test]
fn chart_build_uses_platform_color_only_when_configuration_style_is_absent() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
    let field = field_form("2.20", "Object", "d5p1:Chart", "");
    let request = chart_form(&field, "style:FieldBackColor");
    fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
    let build = || {
        ibcmd_form_writer::pack_native_form_body_blob_through(
            request.as_bytes(),
            None,
            Some(&fixture.source()),
            None,
        )
    };
    let body = |blob: &[u8]| -> Result<String> {
        Ok(String::from_utf8(crate::module_blob::inflate_raw(blob)?)?.replace("\r\n", ""))
    };
    assert!(body(&build()?.blob)?.contains("{3,3,{-10}}"));
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        chart_form(&field, "#FFFFFF").as_bytes(),
        None,
        None,
        None,
    )?;
    let row = stage_field(&fixture, &stored.blob, Some(&fixture.source()))?;
    assert!(body(&row)?.contains("{3,3,{-10}}"));

    let file = "StyleItems/FieldBackColor.xml";
    fixture.write(file, br#"<MetaDataObject><StyleItem uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>FieldBackColor</Name></Properties></StyleItem></MetaDataObject>"#);
    assert!(body(&build()?.blob)?.contains("{3,3,{0,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa}}"));
    fixture.write(file, b"<");
    let error = build().err().context("accepted a damaged style")?;
    assert!(!error.is::<ibcmd_form_writer::MissingFormInput>());
    Ok(())
}

fn field_request(
    fixture: &Fixture,
    version: &str,
    path: &str,
    ty: &str,
    property: &str,
    file: &str,
) -> String {
    let xml = field_form(version, path, ty, property);
    match file {
        "DefinedTypes/TargetType.xml" => {
            fixture.write(
                "Catalogs/Entry.xml",
                br#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"
                xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config">
                <Catalog uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
                <InternalInfo><GeneratedType name="CatalogObject.Entry"><TypeId>cccccccc-cccc-4ccc-cccc-cccccccccccc</TypeId></GeneratedType></InternalInfo>
                <Properties><Name>Entry</Name></Properties><ChildObjects>
                <Attribute uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"><Properties><Name>Target</Name>
                <Type><v8:Type>cfg:DefinedType.TargetType</v8:Type></Type></Properties></Attribute>
                </ChildObjects></Catalog></MetaDataObject>"#,
            );
            xml
        }
        "AccountingRegisters/Totals.xml" => {
            fixture.write("Documents/Entry.xml", br#"<MetaDataObject><Document uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Entry</Name></Properties></Document></MetaDataObject>"#);
            xml
        }
        "StyleItems/ChartInk.xml" => chart_form(&xml, "style:ChartInk"),
        "CommandGroups/Actions.xml" => {
            fixture.write("CommonCommands/Run.xml", br#"<MetaDataObject><CommonCommand uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Run</Name></Properties></CommonCommand></MetaDataObject>"#);
            xml.replace("</Form>", r#"<CommandInterface><NavigationPanel><Item><Command>CommonCommand.Run</Command>
                <Type>Added</Type><CommandGroup>CommandGroup.Actions</CommandGroup></Item></NavigationPanel></CommandInterface></Form>"#)
        }
        _ => xml,
    }
}

#[test]
fn missing_field_inputs_still_allow_a_stored_form_edit() -> Result<()> {
    for (version, path, ty, property, file) in FIELD_INPUTS {
        let fixture = Fixture::new();
        let descriptor = std::str::from_utf8(FIELD_DESCRIPTOR)?.replace("2.20", version);
        fixture.write("CommonForms/Item.xml", descriptor.as_bytes());
        let original = field_form(version, "Object", "xs:string", "");
        let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
            original.as_bytes(),
            None,
            None,
            None,
        )?;
        let request = field_request(&fixture, version, path, ty, property, file);
        fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
        let module = b"\xef\xbb\xbf// edited";
        fixture.write("CommonForms/Item/Ext/Form/Module.bsl", module);
        let held = fixture.source();
        for source in [Some(&held), None] {
            // The previous readiness check propagated parse errors, then
            // used the range edit despite any base-free blockers.
            let _ = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
                request.as_bytes(),
                true,
                0,
                source.is_some(),
            )?;
            let previous = ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
                &stored.blob,
                request.as_bytes(),
                Some(module),
                source.map(|source| source as &dyn MetadataSource),
                None,
            )?;
            let row = stage_field(&fixture, &stored.blob, source)?;
            assert_eq!(row, previous.blob, "{file}");
            assert_eq!(
                crate::mssql_dump::unpack_form_body_module_text(&row).as_deref(),
                Some(module.as_slice())
            );
        }
    }
    Ok(())
}

#[test]
fn missing_input_survives_the_writer_but_damage_and_unknown_members_do_not() -> Result<()> {
    for (version, path, ty, property, file) in FIELD_INPUTS {
        let fixture = Fixture::new();
        let request = field_request(&fixture, version, path, ty, property, file);
        let items = fixture.0.join("CommonForms/Item/Ext/Form/Items");
        let refusal = |request: &str| -> Result<anyhow::Error> {
            let source = fixture.source();
            ibcmd_form_writer::pack_native_form_body_blob_options(
                request.as_bytes(),
                None,
                Some(&source),
                Some(&items),
                None,
                false,
            )
            .context("writing a field")
            .err()
            .context("writer accepted an unresolved field")
        };
        let missing = refusal(&request)?;
        assert!(
            missing.is::<ibcmd_form_writer::MissingFormInput>(),
            "{missing:#}"
        );
        assert!(
            ibcmd_form_writer::permits_stored_form_import_patch(&missing),
            "{missing:#}"
        );
        assert!(
            format!("{missing:#}").replace('\\', "/").contains(file),
            "{missing:#}"
        );
        fixture.write(file, b"<");
        let damaged = refusal(&request)?;
        assert!(
            !ibcmd_form_writer::permits_stored_form_import_patch(&damaged),
            "{damaged:#}"
        );
        if path == "Object.Code" {
            fixture.write(file, br#"<MetaDataObject><Catalog uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"><Properties><Name>Entry</Name></Properties></Catalog></MetaDataObject>"#);
            let request = request.replace("Object.Code", "Object.BadMember");
            let reversed = request.replace(
                "cfg:CatalogRef.Entry</v8:Type><v8:Type>cfg:CatalogRef.Other",
                "cfg:CatalogRef.Other</v8:Type><v8:Type>cfg:CatalogRef.Entry",
            );
            for xml in [&request, &reversed] {
                let unknown = refusal(xml)?;
                assert!(format!("{unknown:#}").contains("Object.BadMember"));
                assert!(
                    !ibcmd_form_writer::permits_stored_form_import_patch(&unknown),
                    "{unknown:#}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn stored_empty_choice_ref_requires_names_only_for_verification() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
    let original = field_form(
        "2.20",
        "Object",
        "xs:string",
        r#"<ChoiceParameters xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
        <app:item name="Filter.State"><app:value xsi:type="FormChoiceListDesTimeValue">
        <Presentation/><Value xsi:type="xr:DesignTimeRef">Catalog.State.EmptyRef</Value>
        </app:value></app:item></ChoiceParameters>"#,
    );
    let request = original.replace(
        "<ContextMenu",
        r#"<UserVisible><xr:Common>true</xr:Common><xr:Value name="Role.Missing">false</xr:Value></UserVisible><ContextMenu"#,
    );
    fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
    let module = b"// edited";
    fixture.write("CommonForms/Item/Ext/Form/Module.bsl", module);
    let mut source = fixture.source();
    source.set_external_references(
        [(
            "CatalogRef.State".into(),
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".into(),
        )]
        .into(),
        Default::default(),
    );
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        original.as_bytes(),
        None,
        Some(&source),
        None,
    )?;
    let _ = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
        request.as_bytes(),
        true,
        0,
        true,
    )?;
    let previous = ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
        &stored.blob,
        request.as_bytes(),
        Some(module),
        Some(&source),
        None,
    )?;
    let forms = FormImports::new(&fixture.0);
    let stage = |forms: &FormImports| {
        stage_field_with_warnings(&fixture, &stored.blob, Some(&source), Some(forms))
    };
    assert_eq!(stage(&forms)?, previous.blob);
    let warning = forms.warnings_for(|_| true).join("\n");
    for expected in [
        "Missing.xml",
        "could not compare:",
        "OpaqueChoiceParameters",
    ] {
        assert!(warning.contains(expected), "{warning}");
    }
    let mut forms = FormImports::new(&fixture.0);
    forms.staged_readback = Some(Default::default());
    assert_eq!(stage(&forms)?, previous.blob);
    let warning = forms.warnings_for(|_| true).join("\n");
    assert!(warning.contains("Missing.xml") && !warning.contains("could not compare"));
    let deferred = forms.staged_readback.unwrap().into_inner().unwrap();
    assert!(deferred["CommonForms/Item/Ext/Form.xml"].contains("Missing.xml"));
    Ok(())
}

#[test]
fn stored_list_readback_failures_warn_after_a_successful_edit() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
    let original = field_form("2.20", "Object", "xs:string", "")
        .replace(
            "</Attributes>",
            r#"<Attribute name="Rows" id="2"><Type><v8:Type>cfg:DynamicList</v8:Type></Type>
        <Settings xsi:type="DynamicList">
        <ManualQuery>false</ManualQuery><DynamicDataRead>true</DynamicDataRead>
        </Settings></Attribute></Attributes>"#,
        )
        .replace(
            "<Form ",
            r#"<Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" "#,
        );
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        original.as_bytes(),
        None,
        None,
        None,
    )?;
    let plain = String::from_utf8(crate::module_blob::inflate_raw(&stored.blob)?)?;
    let appearance = plain.find("\"Appearance\"").context("list appearance")?;
    let start = appearance + plain[appearance..].find("{#base64:").context("token")?;
    let end = start + plain[start..].find('}').context("token end")? + 1;
    let row = |id: &str| {
        let document = format!(
            r#"<ConditionalAppearance xmlns="http://v8.1c.ru/8.1/data-composition-system/settings" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><item><appearance><item xmlns="http://v8.1c.ru/8.1/data-composition-system/core" xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" xsi:type="dcsset:SettingsParameterValue"><parameter>Шрифт</parameter><value xmlns:u="http://v8.1c.ru/8.1/data/ui" xsi:type="u:Font" ref="0:{id}" kind="StyleItem"/></item></appearance></item></ConditionalAppearance>"#
        );
        let mut text = plain.clone();
        text.replace_range(
            start..end,
            &ibcmd_1c_text::asset_base64_token(document.as_bytes()),
        );
        crate::module_blob::deflate_raw(text.as_bytes())
    };
    let request = original.replace(
        "<ContextMenu",
        r#"<UserVisible><xr:Common>true</xr:Common><xr:Value name="Role.Missing">false</xr:Value></UserVisible><ContextMenu"#,
    );
    fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
    let module = b"// edited";
    fixture.write("CommonForms/Item/Ext/Form/Module.bsl", module);
    let source = fixture.source();
    let id = "aaaaaaaa-0000-4000-8000-000000000001";
    let stored = row(id)?;
    let names = [(id.to_owned(), "StyleItem.Face".to_owned())].into();
    assert!(
        crate::mssql_dump::extract_form_body_xml_strict(&stored, &names)
            .is_some_and(|xml| xml.contains("style:Face"))
    );
    // The former import ended at this range edit.
    let _ = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
        request.as_bytes(),
        true,
        0,
        true,
    )?;
    let previous = ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
        &stored,
        request.as_bytes(),
        Some(module),
        Some(&source),
        None,
    )?;
    let forms = FormImports::new(&fixture.0);
    let staged = stage_field_with_warnings(&fixture, &stored, Some(&source), Some(&forms))?;
    assert_eq!(staged, previous.blob);
    assert_eq!(
        crate::module_blob::parse_form_body_blob(&staged)?.module_text,
        "// edited"
    );
    let warning = forms.warnings_for(|_| true).join("\n");
    // A reference to an unnamed style exports as stored, so the comparison
    // runs and names the setting that the stored edit did not write.
    for expected in [
        "Missing.xml",
        "Form.xml differs on readback",
        r#"missing Form/ChildItems/InputField[name="Editor"]/UserVisible"#,
    ] {
        assert!(warning.contains(expected), "{warning}");
    }
    let broken = row("broken")?;
    let forms = FormImports::new(&fixture.0);
    let staged = stage_field_with_warnings(&fixture, &broken, Some(&source), Some(&forms))?;
    assert_eq!(
        crate::module_blob::parse_form_body_blob(&staged)?.module_text,
        "// edited"
    );
    let warning = forms.warnings_for(|_| true).join("\n");
    assert!(
        warning.contains("could not compare: cannot export stored Form.xml"),
        "{warning}"
    );
    Ok(())
}

pub(crate) fn stored_form_edit() -> (String, String) {
    let original = field_form(
        "2.20",
        "Object",
        "xs:string",
        "<BackColor>#112233</BackColor>",
    )
    .replace(
        "<ChildItems>",
        r#"<ChildItems><Button name="Run" id="4"><Type>UsualButton</Type>
        <ExtendedTooltip name="RunTip" id="5"/></Button>"#,
    );
    // Resolve the first control before the changed binding on the second.
    let request = field_form(
        "2.20", "Object.Code", "cfg:CatalogObject.Entry",
        r#"<TextColor>#334455</TextColor><Font kind="AutoFont" bold="true"/>"#,
    )
    .replace("<ChildItems>", r#"<ChildItems><Button name="Run" id="4"><Type>UsualButton</Type>
        <UserVisible><xr:Common>true</xr:Common><xr:Value name="Role.Missing">false</xr:Value></UserVisible>
        <ExtendedTooltip name="RunTip" id="5"/></Button>"#)
    .replace("</ChildItems>", r#"<LabelDecoration name="Added" id="6"/></ChildItems>"#);
    (original, request)
}

#[test]
fn stored_import_warning_lists_each_ignored_edit_after_a_missing_role() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
    let (original, request) = stored_form_edit();
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        original.as_bytes(),
        None,
        None,
        None,
    )?;
    fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
    let forms = FormImports::new(&fixture.0);
    let source = fixture.source();
    stage_field_with_warnings(&fixture, &stored.blob, Some(&source), Some(&forms))?;
    let warning = forms.warnings_for(|_| true).join("\n");
    for detail in [
        "Missing.xml",
        "Editor",
        "DataPath",
        "TextColor",
        "BackColor",
        "Font",
        "Added",
    ] {
        assert!(warning.contains(detail), "missing {detail} in {warning}");
    }
    Ok(())
}

#[test]
fn retry_without_a_tree_reads_the_forms_own_picture_and_preserves_the_module() -> Result<()> {
    let fixture = Fixture::new();
    fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
    let picture = include_bytes!(
        "../../crates/ibcmd-form-writer/tests/fixtures/v010-forms-parity/Items/InputWithPic/ChoiceButtonPicture.bmp"
    );
    fixture.write(
        "CommonForms/Item/Ext/Form/Items/Editor/ChoiceButtonPicture.bmp",
        picture,
    );
    let original = field_form("2.20", "Object", "xs:string", "");
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        original.as_bytes(),
        Some(b"stored"),
        None,
        None,
    )?;
    let storage = "aaaaaaaa-0000-4000-8000-000000000001";
    let request = field_form("2.20", "Object", "xs:string",
        "<ChoiceButtonPicture><xr:Abs>ChoiceButtonPicture.bmp</xr:Abs><xr:LoadTransparent>true</xr:LoadTransparent></ChoiceButtonPicture>",
    ).replace("<AutoCommandBar", &format!("<SettingsStorage>{storage}</SettingsStorage><AutoCommandBar"));
    fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
    let row = stage_field(&fixture, &stored.blob, None)?;
    let body = crate::module_blob::parse_form_body_blob(&row)?;
    assert!(body.layout.contains(storage));
    assert_eq!(body.module_text, "stored");
    let assets = ibcmd_form_body::form_body::extract_form_item_assets(&row);
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].item_name, "Editor");
    assert_eq!(assets[0].content.as_slice(), picture.as_slice());

    let missing = request.replace(
        "<ContextMenu",
        r#"<UserVisible><xr:Common>true</xr:Common>
        <xr:Value name="Role.Missing">false</xr:Value></UserVisible><ContextMenu"#,
    );
    fixture.write("CommonForms/Item/Ext/Form.xml", missing.as_bytes());
    let forms = FormImports::new(&fixture.0);
    let updated = stage_field_with_warnings(&fixture, &row, None, Some(&forms))?;
    let warnings = forms.warnings_for(|_| true).join("\n");
    assert!(
        warnings.contains("Missing.xml") && warnings.contains("UserVisible"),
        "{warnings}"
    );
    let assets = ibcmd_form_body::form_body::extract_form_item_assets(&updated);
    assert_eq!(assets[0].content.as_slice(), picture.as_slice());
    Ok(())
}

#[test]
fn module_only_import_splices_the_active_row_without_repacking() -> Result<()> {
    let fixture = Fixture::new();
    let descriptor = br#"<MetaDataObject version="2.20"><CommonForm uuid="bbbbbbbb-0000-4000-8000-000000000001"><Properties><Name>Item</Name><FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#;
    let metadata = fixture.write("CommonForms/Item.xml", descriptor);
    let module = b"// quotes: \"x\"\n";
    fixture.write("CommonForms/Item/Ext/Form/Module.bsl", module);
    let original = crate::module_blob::deflate_raw(br#"{4, {50,0}, "old",0}"#)?;
    let expected = ibcmd_form_writer::replace_form_module(&original, module)?;
    let properties = parse_simple_metadata_xml_properties(descriptor)?;
    let key = format!("{}.0", properties.uuid);
    offline_compile::with_test_rows(&fixture.0, [(key, original)].into(), |sql| {
        let rows = prepare_form_body_row(
            sql,
            "offline",
            &metadata,
            descriptor,
            &properties,
            None,
            &mssql_compile_axes_from_metadata_xml(descriptor)?,
            None,
        )?;
        assert_eq!(rows[0].blob, expected.blob);
        fixture.write("CommonForms/Item/Ext/Form.xml", b"");
        let error = prepare_form_body_row(
            sql,
            "offline",
            &metadata,
            descriptor,
            &properties,
            None,
            &mssql_compile_axes_from_metadata_xml(descriptor)?,
            None,
        )
        .err()
        .context("empty layout treated as a module-only change")?;
        assert!(format!("{error:#}").contains("empty Form.xml"));
        Ok(())
    })
}

#[test]
fn unmeasured_values_that_the_stored_writer_skips_refuse_the_import() -> Result<()> {
    let original = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
        <AutoCommandBar name="Bar" id="-1"/><Commands><Command name="Run" id="1000001">
        <Action>Start</Action></Command></Commands></Form>"#;
    let stored = ibcmd_form_writer::pack_native_form_body_blob_through(
        original.as_bytes(),
        None,
        None,
        None,
    )?;
    for (request, reason) in [
        (
            original.replace("<Action>", "<Shortcut>UnknownKey</Shortcut><Action>"),
            "UnknownKey",
        ),
        (
            original.replace(
                "<AutoCommandBar",
                r#"<AutoCommandBar DisplayImportance="UnknownValue""#,
            ),
            "DisplayImportance",
        ),
    ] {
        // The former readiness check propagated parse errors only. Its
        // blocker list did not prevent an edit on a stored row.
        let _ = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
            request.as_bytes(),
            true,
            0,
            false,
        )?;
        let module = b"// edited";
        let patched = ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
            &stored.blob,
            request.as_bytes(),
            Some(module),
            None,
            None,
        )?;
        let body = crate::module_blob::parse_form_body_blob(&patched.blob)?;
        assert_eq!(body.module_text, "// edited");
        assert!(!body.layout.contains("UnknownValue"));
        assert!(!body.layout.contains("UnknownKey"));

        let fixture = Fixture::new();
        fixture.write("CommonForms/Item.xml", FIELD_DESCRIPTOR);
        fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
        fixture.write("CommonForms/Item/Ext/Form/Module.bsl", module);
        let error = stage_field(&fixture, &stored.blob, None).unwrap_err();
        assert!(format!("{error:#}").contains(reason), "{error:#}");
    }
    Ok(())
}

#[test]
fn sql_adopted_form_resolves_main_bindings_and_rebuilds_the_snapshot() -> Result<()> {
    // Bulk SQL staging publishes its prefetch once per process. An offline
    // session would select a different adapter for this very same BaseForm.
    const CHILD: &str = "IBCMD_TEST_SQL_ADOPTED_FORM_CHILD";
    let Some(case) = std::env::var_os(CHILD) else {
        const TEST: &str = concat!(
            module_path!(),
            "::sql_adopted_form_resolves_main_bindings_and_rebuilds_the_snapshot"
        );
        for case in ["snapshot", "no-snapshot"] {
            let output = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    TEST.trim_start_matches("ibcmd_rs::"),
                    "--nocapture",
                ])
                .env(CHILD, case)
                .output()?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::ensure!(
                output.status.success() && stdout.contains("test result: ok. 1 passed;"),
                "{case}: {stdout}\n{}",
                String::from_utf8_lossy(&output.stderr),
            );
        }
        return Ok(());
    };
    let snapshot = case == "snapshot";
    assert!(!offline_compile::active());
    let fixture = Fixture::new();
    let main = Fixture::new();
    let main_id = "aaaaaaaa-0000-4000-8000-000000000002";
    let descriptor = std::str::from_utf8(FIELD_DESCRIPTOR)?.replace(
        "</Properties>", &format!("<ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>{main_id}</ExtendedConfigurationObject></Properties>"),
    );
    let descriptor = descriptor.as_bytes();
    let metadata = fixture.write("CommonForms/Item.xml", descriptor);
    let properties = parse_simple_metadata_xml_properties(descriptor)?;
    let axes = mssql_compile_axes_from_metadata_xml(descriptor)?;
    let head = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.20">"#;
    let declarations = format!(
        r#"{head}<AutoCommandBar name="MainBar" id="-1"/>
        <Attributes><Attribute id="7" name="Flag"><Type><v8:Type>xs:boolean</v8:Type></Type></Attribute></Attributes></Form>"#
    );
    let inherited = main.write("CommonForms/Main/Ext/Form.xml", declarations.as_bytes());
    let sparse = format!(
        r#"{head}<AutoCommandBar name="Bar" id="-1"/>
        <ChildItems><CheckBoxField name="FlagField" id="1"><DataPath>Flag</DataPath>
        <ContextMenu name="Menu" id="2"/><ExtendedTooltip name="Tip" id="3"/></CheckBoxField></ChildItems>
        <Attributes/><BaseForm version="2.20"><AutoCommandBar name="InheritedBar" id="-1"/><Attributes/></BaseForm></Form>"#
    );
    let previous = if snapshot {
        sparse.clone()
    } else {
        let (local, _) = sparse.split_once("<BaseForm").unwrap();
        format!("{local}</Form>")
    };
    let stored = ibcmd_form_writer::pack_native_adopted_form_with_bindings(
        previous.as_bytes(),
        None,
        None,
        None,
        declarations.as_bytes(),
    )?;
    if snapshot {
        let xml = crate::mssql_dump::extract_import_form_xml(&stored.blob, false, true)?;
        let xml = std::str::from_utf8(&xml)?;
        assert!(xml.contains("<BaseForm") && xml.contains("InheritedBar"));
    }
    // A nested snapshot adds an envelope member. The slot reader
    // cannot prove default handler modes in that envelope.
    assert_eq!(
        delta_stage::handler_slot_defaults(&stored.blob),
        (!snapshot).then_some(true)
    );
    let database = "form-test";
    let key = format!("{}.0", properties.uuid);
    let rows = [(key.clone(), Arc::new(stored.blob.clone()))].into();
    assert!(
        PREFETCHED_BASE_ROWS
            .set((database.to_owned(), rows))
            .is_ok()
    );
    let sql = SqlExec::detached("SQL form test requires a prefetched row");
    let stage = |request: &str, with_main: bool| -> Result<Vec<u8>> {
        fixture.write("CommonForms/Item/Ext/Form.xml", request.as_bytes());
        let mut source = fixture.source();
        if with_main {
            source.set_external_form_sources([(main_id.to_owned(), inherited.clone())].into());
        }
        let forms = FormImports::new(&fixture.0);
        let mut staged = prepare_form_body_row(
            &sql,
            database,
            &metadata,
            descriptor,
            &properties,
            Some(&source),
            &axes,
            Some(FormWarnings::Patch(&forms)),
        )?;
        assert!(
            !forms
                .warnings_for(|_| true)
                .iter()
                .any(|message| message.contains("retained stored layout"))
        );
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].body_id, key);
        Ok(staged.remove(0).blob)
    };
    let original = crate::module_blob::parse_form_body_blob(&stage(&sparse, true)?)?;
    let slot = ibcmd_form_body::adopted_base_record_slot(&original).context("missing BaseForm")?;
    assert!(original.layout.contains("{1,{7}}"));
    assert!(original.trailing[slot].contains("InheritedBar"));

    let edited = sparse.replace("InheritedBar", "ChangedBar");
    for request in [&sparse, &edited] {
        let error = stage(request, false).unwrap_err();
        let reason = format!("{error:#}");
        assert!(reason.contains("Flag"), "{reason}");
        assert_eq!(
            reason.contains("implicit handler slots"),
            snapshot,
            "{reason}"
        );
        assert!(!ibcmd_form_writer::permits_stored_form_import_patch(&error));
    }

    if !snapshot {
        // Only the row without a snapshot reached the former fallback.
        // The range writer could accept the request yet omit BaseForm.
        let _ = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
            edited.as_bytes(),
            false,
            0,
            true,
        )?;
        let patched = ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
            &stored.blob,
            edited.as_bytes(),
            None,
            Some(&fixture.source()),
            None,
        )?;
        let retained = crate::module_blob::parse_form_body_blob(&patched.blob)?;
        assert!(ibcmd_form_body::adopted_base_record_slot(&retained).is_none());
        assert!(retained.layout.contains("{1,{7}}"));
    }

    let updated = crate::module_blob::parse_form_body_blob(&stage(&edited, true)?)?;
    assert_eq!(updated.layout, original.layout);
    assert_eq!(
        ibcmd_form_body::adopted_base_record_slot(&updated),
        Some(slot)
    );
    assert!(updated.trailing[slot].contains("ChangedBar"));
    assert!(!updated.trailing[slot].contains("InheritedBar"));
    Ok(())
}
