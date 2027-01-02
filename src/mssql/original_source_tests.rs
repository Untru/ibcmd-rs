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

#[test]
fn held_form_resolves_external_roles_and_rejects_unverified_visibility_changes() -> Result<()> {
    let fixture = Fixture::new();
    let role = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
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
    assert_ne!(resolved, original.blob);
    assert_eq!(resolved, pack(&changed, Some(&source))?.blob);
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
