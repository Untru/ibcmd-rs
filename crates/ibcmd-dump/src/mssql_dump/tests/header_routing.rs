use super::*;

const OWNER: &str = "10000000-0000-4000-8000-000000000001";
const COMMAND: &str = "10000000-0000-4000-8000-000000000002";

#[test]
fn nested_command_modules_follow_both_revision_one_identities() {
    use ibcmd_format_schema::configuration_root::owner_command_collection_marker;

    let body = format!("{COMMAND}.2");
    for (kind, folder) in [
        ("Catalog", "Catalogs"),
        ("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes"),
    ] {
        let collection = owner_command_collection_marker(kind).unwrap();
        let owner_dir = Path::new(folder).join("Item");
        for tag in ["1", "0"] {
            // Revision 7 has no code-9 wrapper. Only its owner's collection
            // identifies the child as a command.
            let header = format!(r#"{{1,{{{tag},0,{COMMAND}}},"Run",{{0}},"",0,0}}"#);
            let text = format!(
                r#"{collection}1,{{7,{{0}},0,{{0}},1,{{0,0,0}},0,{{0}},{{"Pattern"}},{header},0,0}}}}"#
            );
            let paths = nested_command_module_source_paths(
                kind,
                &owner_dir,
                OWNER,
                &text,
                &BTreeSet::from([body.as_str()]),
            );
            assert_eq!(
                paths.get(&body),
                Some(&owner_dir.join("Commands/Run/Ext/CommandModule.bsl")),
                "{kind}, identity {tag}"
            );
        }
    }
}

#[test]
fn nested_commands_reject_references_and_incompatible_header_revisions() {
    for field in [
        format!(r#"{{0,0,{COMMAND}}},"Run",{{0}},"""#),
        format!(r#"{{2,{{0,0,{COMMAND}}},"Run",{{0}},"",0,0,{OWNER}}}"#),
        format!(r#"{{1,{{2,0,{COMMAND}}},"Run",{{0}},"",0,0}}"#),
    ] {
        let text = format!("{{{CATALOG_COMMAND_COLLECTION_UUID},1,{{7,{field}}}}}");
        assert!(nested_command_headers_for_owner_from_text("Catalog", &text, OWNER).is_empty());
    }
}

const FORM: &str = "10000000-0000-4000-8000-000000000003";

fn assert_managed_form_paths(rows: &[MetadataTextRow], uuid: &str, directory: &str) {
    let forms = build_complete_form_source_reference_index(rows);
    let stream = format!("{uuid}.0");
    let files = BTreeSet::from([stream.as_str()]);
    let assets = form_body_asset_paths(&forms, &files, &declared_form_types(rows));
    let modules = form_module_body_paths(&forms, &files);
    let dir = Path::new(directory);
    assert_eq!(
        assets.get(&stream).map(|asset| &asset.primary_path),
        Some(&dir.join("Ext/Form.xml"))
    );
    assert!(matches!(assets[&stream].kind, SourceAssetKind::Form { .. }));
    assert_eq!(modules.get(&stream), Some(&dir.join("Ext/Form/Module.bsl")));
    assert_eq!(forms[uuid].relative_path, dir.with_extension("xml"));
}

#[test]
fn adopted_common_form_routes_its_stream_for_both_revision_one_identities() {
    for tag in ["1", "0"] {
        let header = format!(r#"{{1,{{{tag},0,{FORM}}},"Edit",{{0}},"",1,0}}"#);
        let text = format!("{{1,{{4,{{14,{header},0,1,{{0}},0}},{{0}},{{0}},0}},0}}");
        let row = metadata_text_row_from_text(FORM, text).unwrap();
        assert_managed_form_paths(&[row], FORM, "CommonForms/Edit");
    }
}

#[test]
fn form_identity_must_belong_to_the_form_header() {
    let reference = format!("{{1,{{1,{{13,{{0,0,{FORM}}},0,1,{{0}}}}}},0}}");
    let other_header = format!(r#"{{1,{{0,0,{OWNER}}},"Other",{{0}},"",0,0}}"#);
    let other = format!("{{1,{{1,{{13,{other_header},0,1,{{0}}}},{{0,0,{FORM}}}}},0}}");
    assert!(!is_form_metadata_text(&reference, FORM));
    assert!(!is_form_metadata_text(&other, FORM));
}

#[test]
fn same_named_forms_keep_help_pages_under_their_own_processors() {
    let cases = [
        (OWNER, "First", FORM, "b25l", "one"),
        (
            "10000000-0000-4000-8000-000000000004",
            "Second",
            "10000000-0000-4000-8000-000000000005",
            "dHdv",
            "two",
        ),
    ];
    let mut rows = Vec::new();
    let mut help = Vec::new();
    for (owner, name, uuid, encoded, _) in cases {
        let forms =
            owner_metadata_collection_for_test("d5b0e5ed-256d-401c-9c36-f630cafd8a62", &[uuid]);
        let processor =
            format!(r#"{{1,{{17,{{1,{{1,0,{owner}}},"{name}",{{0}},"",0,0}}}},1,{forms}}}"#);
        let header = format!(r#"{{1,{{0,0,{uuid}}},"Edit",{{0}},"",0,0}}"#);
        let text = format!("{{1,{{1,{{0,{{13,{header},0,1,{{0}}}}}},0}},0}}");
        rows.push(metadata_text_row_from_text(owner, processor).unwrap());
        rows.push(metadata_text_row_from_text(uuid, text).unwrap());
        help.push(config_row_from_raw_for_generated_type_test(
            &format!("{uuid}.1"),
            &format!(r#"{{5,1,"ru",{{#base64:{encoded}}}}}"#),
        ));
    }

    let forms = build_complete_form_source_reference_index(&rows);
    let objects = build_metadata_object_reference_index_from_texts(&rows);
    assert!(!objects.values().any(|name| name == "Bot.Edit"));
    let names = build_help_reference_index(&objects, &forms, &BTreeMap::new(), &BTreeMap::new());
    let by_id = help
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect();
    let paths = form_help_asset_paths(&help, &by_id, &forms);

    for (_, name, uuid, _, page) in cases {
        let dir = format!("DataProcessors/{name}/Forms/Edit");
        let id = format!("{uuid}.1");
        let asset = paths.get(&id).expect("form help");
        assert_eq!(asset.primary_path, Path::new(&dir).join("Ext/Help.xml"));
        let pages = parse_help_blob_pages(&by_id[id.as_str()].binary_bytes().unwrap()).unwrap();
        let [html] = pages.as_slice() else {
            panic!("one page per form")
        };
        assert_eq!(html.file_name, "ru.html");
        assert_eq!(html.content, page.as_bytes());
        assert_eq!(names[uuid], format!("DataProcessor.{name}.Form.Edit"));
        assert_managed_form_paths(&rows, uuid, &dir);
    }
    assert!(!names.values().any(|name| name == "Bot.Edit"));
}

#[test]
fn direct_table_form_keeps_the_external_source_directory() {
    use ibcmd_schema::external_data_source_children::TABLE_FORMS_COLLECTION;

    let root = include_str!("../../../../../tests/fixtures/eds-matrix/root.txt");
    let table = include_str!("../../../../../tests/fixtures/eds-matrix/table.txt").replace(
        &owner_metadata_collection_for_test(TABLE_FORMS_COLLECTION, &[]),
        &owner_metadata_collection_for_test(TABLE_FORMS_COLLECTION, &[FORM]),
    );
    let header = format!(r#"{{1,{{0,0,{FORM}}},"Edit",{{0}},"",0,0}}"#);
    let text = format!("{{1,{{14,{header},0,1,{{0}},0}},0}}");
    // The platform fixtures start with a BOM. Use the same blob reader as
    // the exporter so it is removed before object-code classification.
    let row = |uuid: &str, text: &str| {
        metadata_text_row_from_blob(uuid, &deflate_for_test(text.as_bytes())).unwrap()
    };
    let rows = [
        row("35f0f3eb-6bc6-455e-8200-2a8c1664122b", root),
        row("87f7ae12-3120-4257-92a1-11beacd7b790", &table),
        row(FORM, &text),
    ];
    assert_eq!(rows[1].kind.as_deref(), Some("Table"));
    assert!(is_direct_code14_form_metadata_text(&rows[2].text, FORM));
    assert_managed_form_paths(
        &rows,
        FORM,
        "ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1/Forms/Edit",
    );
    assert!(build_complete_form_source_reference_index(&rows[2..]).is_empty());
    let forms = build_complete_form_source_reference_index(&rows);
    assert_eq!(
        form_source_reference_name(&forms[FORM]).as_deref(),
        Some("ExternalDataSource.ВнешнийИсточникДанных1.Table.Таблица1.Form.Edit")
    );
}
