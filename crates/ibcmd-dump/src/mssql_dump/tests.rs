use super::*;
use crate::metadata_owner_graph::{
    CATALOG_ATTRIBUTE_GROUP_UUID, CATALOG_COMMAND_COLLECTION_UUID, CATALOG_FORM_COLLECTION_UUID,
    CATALOG_TABULAR_SECTION_COLLECTION_UUID, DOCUMENT_ATTRIBUTE_GROUP_UUID,
    DOCUMENT_COMMAND_COLLECTION_UUID, DOCUMENT_FORM_COLLECTION_UUID,
    DOCUMENT_TABULAR_SECTION_COLLECTION_UUID, METADATA_TEMPLATE_COLLECTION_UUID,
};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use sha2::{Digest, Sha256};
use std::io::Write;

use ibcmd_1c_vocab::{
    parse_common_command_picture_value, parse_common_command_shortcut_value,
    platform_reference_family_type_reference,
};
use ibcmd_compiler::compiler::bodies::mxl_native::pack_moxel_spreadsheet_blob_from_xml;
use ibcmd_metadata_blob::parse_simple_metadata_xml_properties;
use ibcmd_module_blob::pack_module_blob_bytes;

fn index_test_header(tag: &str, id: &str) -> String {
    use ibcmd_restructure::brace::NIL_UUID;

    let tail = match tag {
        "2" => "",
        "3" => ",0",
        _ => ",0,0,3",
    };
    format!(r#"{{{tag},{{1,0,{id}}},"Field",{{0}},"",0,0,{NIL_UUID}{tail}}}"#)
}

#[test]
fn innermost_walk_keeps_old_wrapper_rules_and_skips_only_direct_v4_headers() {
    let id = "10000000-1111-4111-8111-111111111111";
    let innermost = |text: &str| {
        let marker = text.find(id).unwrap();
        let (start, end, _) =
            innermost_metadata_object_fields_around_header(text, marker, id).unwrap();
        text[start..end].to_owned()
    };
    for tag in ["2", "3", "4"] {
        let header = index_test_header(tag, id);
        for wrapper in ["1", "3", "2"] {
            let extra = if wrapper == "2" { ",0,0,0,0,0,0" } else { "" };
            let text = format!("{{4,{{{wrapper},{header}{extra}}},0}}");
            assert_eq!(innermost(&text), text);
        }
    }
    for tag in ["0", "2", "4"] {
        let record = format!("{{{tag},{{1,0,{id}}},0}}");
        assert_eq!(innermost(&format!("{{27,{record}}}")), record);
    }
}

#[test]
fn unknown_header_tags_require_an_owned_slot() {
    let id = "10000000-1111-4111-8111-111111111111";
    let future = index_test_header("94", id);
    let other = index_test_header("94", "20000000-1111-4111-8111-111111111111");
    for tag in ["3", "4"] {
        let header = index_test_header(tag, id);
        let text = format!(r#"{{1,{{0,{header},"en"}},2,{{9,{future}}},{{27,{{2,{other},0}}}}}}"#);
        let row = metadata_text_row_from_text(id, text).unwrap();
        validate_index_header_revisions(&[row]).unwrap();
    }
    let text = format!(r#"{{1,{{0,{future},"en"}},0}}"#);
    let row = metadata_text_row_from_text(id, text).unwrap();
    assert!(validate_index_header_revisions(&[row]).is_err());
}

#[test]
fn task_attribute_without_counted_header_still_reaches_attribute_lookup() {
    let id = "10000000-1111-4111-8111-111111111111";
    for tag in ["3", "4"] {
        let header = index_test_header(tag, id);
        let child = parse_metadata_header_from_text(&header, id).unwrap();
        let lookup = |text: &str| {
            standalone_child_reference(
                "Task",
                "Source",
                text,
                text.find(&format!("{{1,0,{id}}}")).unwrap(),
                &child,
                &BTreeMap::new(),
                &BTreeMap::new(),
            )
        };
        let partial = format!("{{27,{{2,{header},0}}}}");
        // Space before the comma prevents a counted-prefix match.
        let bare = partial.replace(&format!("{{{tag},"), &format!("{{{tag} ,"));
        for text in [&partial, &bare] {
            assert_eq!(lookup(text).as_deref(), Some("Task.Source.Attribute.Field"));
            assert_eq!(
                lookup(&format!("{{4,{text}}}")).as_deref(),
                Some("Task.Source.AddressingAttribute.Field")
            );
        }
    }
}

#[test]
fn form_routing_retains_the_stored_header_revision() {
    use ibcmd_format_schema::basic_form::USE_PURPOSE_CLASS;
    use ibcmd_format_schema::md_object::MdHeaderRevision;

    let id = "10000000-1111-4111-8111-111111111111";
    let purposes = format!(r##"{{1,{{"#",{USE_PURPOSE_CLASS},1}}}}"##);
    for (rev, tail, expected) in [
        (14, ",1", MdHeaderRevision::V3),
        (15, ",2,1", MdHeaderRevision::V4),
    ] {
        let header = index_test_header(expected.tag(), id);
        let text = format!("{{1,{{{rev},{header},0,1,{purposes}{tail}}},0}}");
        let offline = offline_context::OfflineFormContextFactory::from_plain_rows(
            [(id.to_owned(), text.clone())],
            None,
        )
        .unwrap();
        assert_eq!(offline.form_header_revisions[id], expected);
        let row = metadata_text_row_from_text(id, text).unwrap();
        assert_eq!(
            declared_form_types(&[row])[id],
            (DeclaredFormType::Managed, Some(expected))
        );
    }
}

#[test]
fn indexes_read_each_header_revision_in_a_mixed_descriptor() {
    use ibcmd_restructure::brace::NIL_UUID;

    let owner = "10000000-1111-4111-8111-111111111111";
    let child = "20000000-1111-4111-8111-111111111111";
    let header = |tag: &str, id: &str, name: &str, tail: &str| {
        format!(r#"{{{tag},{{1,0,{id}}},"{name}",{{0}},"",0,0,{NIL_UUID}{tail}}}"#)
    };
    let old = header("3", owner, "Source", ",0");
    let new = header("4", child, "Related", ",0,0,3");
    let ty = "30000000-1111-4111-8111-111111111111";
    let types = BTreeMap::from([(ty.to_owned(), "cfg:CatalogRef.Target".to_owned())]);
    let row = |nested: &str| {
        let pattern = format!(r##"{{"Pattern",{{"#",{ty}}}}}"##);
        let body = format!("{{27,{{2,{nested},{pattern}}}}}");
        let text = format!("{{1,{{33,{old}}},1,{{3,{body}}}}}");
        metadata_text_row_from_text(owner, text).unwrap()
    };
    let rows = [row(&new)];
    validate_index_header_revisions(&rows).unwrap();
    let refs = build_metadata_object_reference_index_from_texts(&rows);
    assert_eq!(refs[child], "Task.Source.Attribute.Related");
    let fields =
        build_metadata_field_type_reference_index_from_texts(&rows, &types, &BTreeMap::new());
    assert_eq!(fields[child], "cfg:CatalogRef.Target");
    let parsed = parse_information_register_owner_header(&new).unwrap();
    assert_eq!(parsed.uuid, child);
    assert!(parse_information_register_owner_header(&new.replace(",0,3}", ",0,9}")).is_none());
    let future = header("94", child, "Related", ",0,0,3");
    for nested in [future.clone(), future.replace("{1,0,", "{0,0,")] {
        let error = validate_index_header_revisions(&[row(&nested)])
            .unwrap_err()
            .to_string();
        assert!(error.contains("94") && error.contains(child), "{error}");
    }
    // A reference with no name, synonym and comment is not a header.
    validate_index_header_revisions(&[row(&format!("{{94,{{1,0,{child}}},0}}"))]).unwrap();
}

#[test]
fn dimension_v1_and_v4_keep_the_master_flag() {
    let uuid = "11111111-2222-4222-8222-111111111111";
    let row = r#"{10,{27,{2,{1,{0,0,UUID},"Product",{0},"",0,0},{"Pattern",{"S",100,1}}},0,{0},{0},0,"",0,{"U"},{"U"},0,00000000-0000-0000-0000-000000000000,2,0,{5006,0},{3,0,0},{0,0},0,{0},{"S",""},0,0,0},1,0,0,1,1,1,0}"#.replace("UUID",uuid);
    let master = |text: &str| {
        let child = parse_metadata_header_from_text(text, uuid).unwrap();
        let marker = text
            .find(&format!("{{1,0,{uuid}}}"))
            .or_else(|| text.find("{0,0,"))?;
        parse_information_register_dimension_payload(
            text,
            marker,
            &child,
            "Costs",
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            false,
        )
    };
    let v4 = row.replace("{1,{0,0,", "{4,{1,0,").replace(
        r#""",0,0},{"Pattern""#,
        r#""",0,0,00000000-0000-0000-0000-000000000000,0,0,3},{"Pattern""#,
    );
    assert_eq!(master(&v4), Some(true));
    assert_eq!(master(&row), Some(true));
    assert_eq!(
        master(&row.replace("},1,0,0,1,1,1,0}", "},0,0,0,1,1,1,0}")),
        Some(false)
    );
    assert_eq!(master(&row.replace("0,0},{", "0,0,0},{")), None);
}

#[test]
fn dump_rejects_foreign_input_field_before_writing_catalog() -> Result<()> {
    use crate::test_scratch::TestScratch;
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor, index::ConfigIndex,
    };

    let version = InfobaseConfigSourceVersion::V2_21;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
    let mut context = DescriptorContext::standalone(version.as_str());
    context.index = ConfigIndex::build(&root)?;
    let owner = "CovOwnedProducts";
    let other = "CovOwnedProductsAlt";
    let field = |name| format!("Catalog.{name}.Attribute.UnitOfMeasure");
    let id = |name| context.index.uuid_of(&field(name)).unwrap();
    let relative = format!("Catalogs/{owner}.xml");
    for target in [owner, other] {
        let mut rows = Vec::new();
        for name in [owner, other] {
            let path = root.join(format!("Catalogs/{name}.xml"));
            let xml = std::fs::read_to_string(&path)?
                .replace("cfg:CatalogRef.CovOwnedUnits", "xs:string")
                .replace(
                    "Catalog.CovOwnedProducts.StandardAttribute.Description",
                    &field(owner),
                );
            let bytes = compile_descriptor("Catalog", &path, xml.as_bytes(), &context)?;
            let mut stored = String::from_utf8(bytes)?;
            if name == owner {
                // Replace only the input field reference. Both declarations and
                // the two identically named fields remain in the name index.
                let segment = format!("{{0,{}}}", id(owner));
                assert_eq!(stored.matches(&segment).count(), 1);
                stored = stored.replace(&segment, &format!("{{0,{}}}", id(target)));
            }
            let binary = ibcmd_module_blob::deflate_raw(stored.as_bytes())?;
            rows.push(config_row_from_binary(BinaryConfigRow {
                file_name: context
                    .index
                    .uuid_of(&format!("Catalog.{name}"))
                    .unwrap()
                    .into(),
                part_no: 0,
                data_size: binary.len() as i64,
                binary,
            }));
        }
        let out = TestScratch::new("input-field-owner");
        let previous = out.join("Configuration.xml");
        std::fs::write(&previous, b"<Previous/>")?;
        let result = dump_table_rows_with_options_mode(
            &out,
            true,
            "Config",
            rows,
            false,
            false,
            false,
            true,
            version,
            RootMetadataInventoryScope::Scoped,
            SourceAssetCompletenessScope::Scoped,
            false,
            false,
            false,
            SourceOrigin::Infobase,
        );
        let path = out.join(&relative);
        if target == owner {
            assert_eq!(result?.metadata_xml_rows, 2);
            assert!(!previous.exists());
            assert!(
                std::fs::read_to_string(path)?
                    .contains(&format!("<xr:Field>{}</xr:Field>", field(owner)))
            );
        } else {
            let error = result.err().expect("foreign input field must stop export");
            assert!(
                matches!(
                    error.downcast_ref::<ibcmd_ir::InvalidWireValue>(),
                    Some(ibcmd_ir::InvalidWireValue::FieldReference { .. })
                ),
                "{error:#}"
            );
            assert_eq!(std::fs::read(&previous)?, b"<Previous/>");
            assert_eq!(std::fs::read_dir(&out)?.count(), 1);
        }
    }
    Ok(())
}

#[test]
fn information_register_master_dimension_scan_keeps_only_a_proven_prefix() {
    let complete = vec![
        Some(("First".to_string(), true)),
        Some(("Ordinary".to_string(), false)),
        Some(("Second".to_string(), true)),
    ];
    assert_eq!(
        information_register_known_master_dimension_prefix(&complete, 3, 3),
        Some(vec!["First".to_string(), "Second".to_string()])
    );
    assert_eq!(
        information_register_known_master_dimension_prefix(&[], 0, 0),
        Some(Vec::new()),
        "a completely decoded empty declaration is evidence"
    );

    let late_refusal = vec![
        Some(("First".to_string(), true)),
        Some(("Ordinary".to_string(), false)),
        None,
        Some(("UnprovenLater".to_string(), true)),
    ];
    assert_eq!(
        information_register_known_master_dimension_prefix(&late_refusal, 4, 3),
        Some(vec!["First".to_string()]),
        "only master positions before the first refusal are stable"
    );

    let early_refusal = vec![
        Some(("Ordinary".to_string(), false)),
        None,
        Some(("UnprovenLater".to_string(), true)),
    ];
    assert_eq!(
        information_register_known_master_dimension_prefix(&early_refusal, 3, 2),
        None,
        "an empty partial prefix must not be mistaken for no master dimensions"
    );
    assert_eq!(
        information_register_known_master_dimension_prefix(&complete, 4, 3),
        None,
        "a declaration-count mismatch proves no positional prefix"
    );
}

/// Compatibility fragments are not evidence that a physical 8.5 profile is
/// safe to publish. The source entry point must reject that same short body.
#[test]
fn legacy_form_fragments_require_the_compatibility_reader() {
    let fragment =
        r#"{4,{59,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"Bar",{1,0}}},"",{0}}"#;
    let legacy = fragment.replacen("{59,", "{50,", 1);
    let compatible =
        extract_form_body_xml(&deflate_for_test(fragment.as_bytes()), &BTreeMap::new());
    assert!(compatible.is_some());
    assert_eq!(
        compatible,
        extract_form_body_xml_strict(&deflate_for_test(legacy.as_bytes()), &BTreeMap::new())
    );
    assert_eq!(
        extract_form_body_xml_strict(&deflate_for_test(fragment.as_bytes()), &BTreeMap::new()),
        None
    );
}

#[test]
fn form_navigation_panel_preserves_raw_item_order_and_rejects_bad_counts() {
    let register_uuid = "88888888-8888-4888-8888-888888888888";
    let command_uuid = "99999999-9999-4999-8999-999999999999";
    let item_tail = r#",{0},0,{0},0,0,{0,{0,{"B",0},0}}"#;
    let body = deflate_for_test(
        format!(
            r#"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1}},"",{{0}},{{0,0}},{{0,0}},{{0,3,{{3,0,{{1,{register_uuid}}}{item_tail}}},{{3,1,{{0,71e0226e-ebb2-4e33-8745-0a94a01bbf15}}{item_tail}}},{{3,2,{{0,{command_uuid}}}{item_tail}}}}},{{0,0}},0,0}}"#
        )
        .as_bytes(),
    );
    let object_refs = BTreeMap::from([
        (
            register_uuid.to_string(),
            "AccumulationRegister.Stock".to_string(),
        ),
        (
            command_uuid.to_string(),
            "CommonCommand.Attachments".to_string(),
        ),
    ]);
    let xml = extract_form_body_xml(&body, &object_refs).unwrap();
    let recorder = xml
        .find("AccumulationRegister.Stock.StandardCommand.OpenByRecorder")
        .unwrap();
    let restore = xml.find("Form.StandardCommand.RestoreValues").unwrap();
    let attachments = xml.find("CommonCommand.Attachments").unwrap();
    assert!(recorder < restore && restore < attachments);

    let malformed = vec![
        "{0}".to_string(),
        "{0,0}".to_string(),
        "{0,0}".to_string(),
        format!(
            r#"{{0,2,{{3,0,{{0,{command_uuid}}},{{0}},0,{{0}},0,0,{{0,{{0,{{"B",0}},0}}}}}}}}"#
        ),
    ];
    assert!(extract_form_command_interface(&malformed, &object_refs).is_none());
}

/// The owners of a named type set are derived from the leaves the set declares,
/// not stored beside them: one table answers both this route and the
/// `<FillValue>` writer.
#[test]
fn information_register_type_set_uses_defined_type_owner_index() {
    let value_types = [ConstantValueType::ReferenceTypeSet {
        reference: "cfg:DefinedType.ProductOwner".to_string(),
    }];
    let type_set_leaves = BTreeMap::from([(
        "cfg:DefinedType.ProductOwner".to_string(),
        vec![ConstantValueType::Reference {
            reference: "cfg:CatalogRef.Products".to_string(),
        }],
    )]);

    assert_eq!(
        information_register_value_owner_references(&value_types, &type_set_leaves),
        BTreeSet::from(["Catalog.Products".to_string()])
    );
    assert!(information_register_value_owner_references(&value_types, &BTreeMap::new()).is_empty());
}

#[test]
fn decodes_plain_hex_and_sql_hex() {
    assert_eq!(decode_hex("efbbbf").unwrap(), vec![0xef, 0xbb, 0xbf]);
    assert_eq!(decode_hex("0x0102ff").unwrap(), vec![1, 2, 255]);
}

#[test]
fn rejects_odd_hex_length() {
    assert!(decode_hex("abc").is_err());
}

#[test]
fn extracts_json_array_from_sqlcmd_noise() {
    let stdout = "Changed database context.\r\n[{\"a\":1}]\r\n(1 row affected)";
    assert_eq!(extract_json_array(stdout, "test").unwrap(), r#"[{"a":1}]"#);
}

#[test]
fn normalizes_wrapped_sqlcmd_json() {
    let stdout = "Changed database context.\r\n[{\"binary_hex\":\"AABB\r\nCCDD\"}]\r\n";
    let json = extract_json_array(stdout, "test").unwrap();
    let normalized = normalize_sqlcmd_json(&json);
    let rows: Vec<serde_json::Value> = serde_json::from_str(&normalized).unwrap();

    assert_eq!(rows[0]["binary_hex"], "AABBCCDD");
}

#[test]
fn fetch_rows_sql_chunks_large_binary_values() {
    let selected = BTreeSet::from(["aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string()]);
    let sql = build_fetch_rows_sql("TestDb", "Config", &selected);

    assert!(sql.contains("DECLARE @chunk_size int = 16384"));
    assert!(sql.contains("FROM [TestDb].dbo.[Config]"));
    assert!(sql.contains("SUBSTRING(rows.BinaryData"));
    assert!(sql.contains("chunks.chunk_index * @chunk_size + 1"));
    assert!(sql.contains("WHERE FileName IN (N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa')"));
    assert!(sql.contains("ORDER BY rows.FileName, rows.PartNo, chunks.chunk_index"));
    assert!(!sql.contains("FOR JSON"));
}

#[test]
fn fetch_rows_direct_hex_sql_skips_chunk_cross_apply() {
    let selected = BTreeSet::from(["aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string()]);
    let sql = build_fetch_rows_direct_hex_sql("TestDb", "Config", &selected);

    assert!(sql.contains("FROM [TestDb].dbo.[Config]"));
    assert!(sql.contains("CONVERT(varchar(max), BinaryData, 2) AS binary_hex"));
    assert!(sql.contains("WHERE FileName IN (N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa')"));
    assert!(!sql.contains("CROSS APPLY"));
    assert!(!sql.contains("sys.all_objects"));
}

#[test]
fn fetch_binary_rows_query_can_use_range_filter() {
    let selected = BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
    ]);

    let sql = build_fetch_binary_rows_query("TestDb", "Config", &selected, true);

    assert!(sql.contains("FROM [TestDb].dbo.[Config]"));
    assert!(sql.contains(
            "WHERE FileName >= N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa' AND FileName <= N'bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb'"
        ));
    assert!(!sql.contains(" IN "));
    assert!(sql.contains("ORDER BY FileName, PartNo"));
}

#[test]
fn fetch_binary_rows_query_selected_exact_filter_uses_in() {
    let selected = BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
    ]);

    let sql = build_fetch_binary_rows_query("TestDb", "Config", &selected, false);

    assert!(sql.contains("FROM [TestDb].dbo.[Config]"));
    assert!(sql.contains(
            "WHERE FileName IN (N'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa', N'bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb')"
        ));
    assert!(!sql.contains("FileName >="));
    assert!(sql.contains("ORDER BY FileName, PartNo"));
}

#[test]
fn fetch_metadata_rows_bcp_query_filters_body_rows() {
    let sql = build_fetch_metadata_rows_bcp_query("TestDb", "Config");

    assert!(sql.contains("FROM [TestDb].dbo.[Config]"));
    assert!(sql.contains("WHERE CHARINDEX(N'.', FileName) = 0"));
    assert!(sql.contains("ORDER BY FileName, PartNo"));
}

#[test]
fn converts_binary_rows_to_config_rows() {
    let row = config_row_from_binary(BinaryConfigRow {
        file_name: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        part_no: 0,
        data_size: 3,
        binary: vec![0xef, 0xbb, 0xbf],
    });

    assert_eq!(row.binary_hex, "efbbbf");
}

#[test]
fn converts_binary_rows_to_config_rows_with_lowercase_hex() {
    let rows = config_rows_from_binary(vec![
        BinaryConfigRow {
            file_name: "first".to_string(),
            part_no: 0,
            data_size: 2,
            binary: vec![0xaa, 0xbb],
        },
        BinaryConfigRow {
            file_name: "second".to_string(),
            part_no: 0,
            data_size: 1,
            binary: vec![0xcc],
        },
    ]);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].file_name, "first");
    assert_eq!(rows[0].binary_hex, "aabb");
    assert_eq!(rows[1].file_name, "second");
    assert_eq!(rows[1].binary_hex, "cc");
}

#[test]
fn timing_report_add_assign_keeps_sqlcmd_bcp_breakdown() {
    let mut total = MssqlDumpTimingReport {
        fetch_headers_ms: 10,
        fetch_headers_sqlcmd_ms: 10,
        prepare_metadata_fetch_ms: 20,
        prepare_metadata_fetch_sqlcmd_ms: 3,
        prepare_metadata_fetch_bcp_ms: 17,
        fetch_rows_ms: 30,
        fetch_rows_bcp_ms: 30,
        fetch_row_batches: 2,
        fetch_row_batch_max_rows: 5,
        fetch_row_batch_max_binary_bytes: 100,
        ..MssqlDumpTimingReport::default()
    };
    let next = MssqlDumpTimingReport {
        fetch_headers_ms: 1,
        fetch_headers_sqlcmd_ms: 1,
        prepare_metadata_fetch_ms: 2,
        prepare_metadata_fetch_sqlcmd_ms: 0,
        prepare_metadata_fetch_bcp_ms: 2,
        fetch_rows_ms: 3,
        fetch_rows_bcp_ms: 3,
        fetch_row_batches: 1,
        fetch_row_batch_max_rows: 9,
        fetch_row_batch_max_binary_bytes: 50,
        ..MssqlDumpTimingReport::default()
    };

    total.add_assign(&next);

    assert_eq!(total.fetch_headers_ms, 11);
    assert_eq!(total.fetch_headers_sqlcmd_ms, 11);
    assert_eq!(total.prepare_metadata_fetch_ms, 22);
    assert_eq!(total.prepare_metadata_fetch_sqlcmd_ms, 3);
    assert_eq!(total.prepare_metadata_fetch_bcp_ms, 19);
    assert_eq!(total.fetch_rows_ms, 33);
    assert_eq!(total.fetch_rows_bcp_ms, 33);
    assert_eq!(total.fetch_row_batches, 3);
    assert_eq!(total.fetch_row_batch_max_rows, 9);
    assert_eq!(total.fetch_row_batch_max_binary_bytes, 100);
}

#[test]
fn dump_timing_summary_extracts_batch_followup_fields() {
    let half_gib = 512 * 1024 * 1024usize;
    let report = MssqlDumpConfigReport {
        warnings: Vec::new(),
        database: "PerfDb".to_string(),
        output_dir: PathBuf::from(r"E:\ibcmd_lab\perf\full"),
        tables: vec![MssqlDumpedTableReport {
            table: "Config".to_string(),
            rows: 12,
            binary_bytes: half_gib,
            inflated_rows: 0,
            module_text_rows: 0,
            metadata_xml_rows: 0,
            source_asset_rows: 8,
            source_assets: SourceAssetCompletenessReport::default(),
            metadata_root_inventory: RootMetadataInventoryReport {
                scope: RootMetadataInventoryScope::Scoped,
                candidate_set_complete: true,
                expected: 0,
                emitted: 0,
                missing: 0,
                misses_by_reason: BTreeMap::new(),
                entries: Vec::new(),
            },
            timings: MssqlDumpTimingReport {
                prepare_indexes_ms: 40,
                prepare_metadata_fetch_ms: 11,
                prepare_metadata_texts_ms: 12,
                prepare_reference_indexes_ms: 13,
                prepare_command_refs_ms: 14,
                fetch_rows_ms: 1000,
                fetch_rows_bcp_ms: 900,
                fetch_row_batches: 2,
                fetch_row_batch_max_rows: 7,
                fetch_row_batch_max_binary_bytes: 300 * 1024 * 1024,
                process_rows_wall_ms: 2000,
                source_asset_cpu_ms: 123,
                source_asset_form_cpu_ms: 80,
                source_asset_inflated_cpu_ms: 30,
                source_asset_help_cpu_ms: 13,
                source_asset_form_xml_cpu_ms: 70,
                source_asset_form_child_items_cpu_ms: 50,
                source_asset_form_properties_cpu_ms: 10,
                ..MssqlDumpTimingReport::default()
            },
        }],
        total_rows: 12,
        total_binary_bytes: half_gib,
        total_inflated_rows: 0,
        total_module_text_rows: 0,
        total_metadata_xml_rows: 0,
        total_source_asset_rows: 8,
        source_assets: SourceAssetCompletenessReport::default(),
        timings: MssqlDumpTimingReport {
            prepare_indexes_ms: 40,
            prepare_metadata_fetch_ms: 11,
            prepare_metadata_fetch_bcp_ms: 11,
            prepare_metadata_texts_ms: 12,
            prepare_reference_indexes_ms: 13,
            prepare_command_refs_ms: 14,
            fetch_rows_ms: 1000,
            fetch_rows_bcp_ms: 900,
            fetch_row_batches: 2,
            fetch_row_batch_max_rows: 7,
            fetch_row_batch_max_binary_bytes: 300 * 1024 * 1024,
            process_rows_wall_ms: 2000,
            source_asset_cpu_ms: 123,
            source_asset_form_cpu_ms: 80,
            source_asset_inflated_cpu_ms: 30,
            source_asset_help_cpu_ms: 13,
            source_asset_form_xml_cpu_ms: 70,
            source_asset_form_child_items_cpu_ms: 50,
            source_asset_form_properties_cpu_ms: 10,
            ..MssqlDumpTimingReport::default()
        },
        incremental: None,
    };
    let json = serde_json::to_string(&report).unwrap();

    let summary = parse_dump_timing_summary(&json, Some(PathBuf::from("report.json"))).unwrap();

    assert_eq!(summary.report_path, Some(PathBuf::from("report.json")));
    assert_eq!(summary.database, "PerfDb");
    assert_eq!(summary.batch_cap_binary_bytes, 256 * 1024 * 1024);
    assert_eq!(summary.fetch_row_batches, 2);
    assert_eq!(summary.fetch_row_batch_max_rows, 7);
    assert_eq!(summary.fetch_row_batch_max_binary_mib, 300);
    assert_eq!(summary.fetch_rows_ms_per_gib, Some(2000));
    assert_eq!(summary.process_rows_wall_ms_per_gib, Some(4000));
    assert_eq!(summary.source_asset_cpu_ms, 123);
    assert_eq!(summary.source_asset_cpu_ms_per_row, Some(15));
    assert_eq!(summary.source_asset_cpu_breakdown[0].metric, "form");
    assert_eq!(summary.source_asset_cpu_breakdown[0].cpu_ms, 80);
    assert_eq!(summary.source_asset_cpu_breakdown[1].metric, "inflated");
    assert_eq!(summary.form_cpu_breakdown[0].metric, "form_xml");
    assert_eq!(summary.form_cpu_breakdown[1].metric, "child_items");
    assert_eq!(summary.tables[0].table, "Config");
    assert_eq!(summary.tables[0].fetch_row_batch_max_binary_mib, 300);
    assert_eq!(summary.tables[0].source_asset_cpu_ms_per_row, Some(15));
}

#[test]
fn source_asset_completeness_report_is_deterministic_and_strict() {
    let unknown = SourceAssetCompletenessReport::default();
    assert_eq!(unknown.status, SourceAssetCompletenessStatus::Unknown);
    assert!(!unknown.candidate_set_complete);

    let mut complete = SourceAssetCompletenessReport::default();
    complete.record_emitted();
    complete.finish_inventory(SourceAssetCompletenessScope::Full, true, 1);
    assert_eq!(complete.status, SourceAssetCompletenessStatus::Complete);
    assert_eq!(
        complete.expected,
        complete.emitted + complete.opaque + complete.missing
    );
    complete.ensure_complete(true).unwrap();

    let mut report = SourceAssetCompletenessReport::default();
    report.record_emitted();
    let mut opaque_entries = Vec::new();
    for (path, item_id, raw_sha256) in [
        ("Forms/Z/Ext/Form.xml", "20", "b"),
        ("Forms/A/Ext/Form.xml", "10", "a"),
    ] {
        opaque_entries.push(SourceAssetCompletenessEntry {
            family: "form".to_string(),
            code: "source_asset.form.choice_parameters.opaque_omitted".to_string(),
            classification: "opaque_property_omitted".to_string(),
            parse_error_class: None,
            table: "Config".to_string(),
            source_row_id: format!("row-{item_id}"),
            asset_path: path.to_string(),
            form_owner_reference: None,
            form_item_id: item_id.to_string(),
            form_item_tag: "InputField".to_string(),
            property: "ChoiceParameters".to_string(),
            property_profile: "input_field_extended_options".to_string(),
            property_slot: 58,
            raw_length: 17,
            raw_sha256: raw_sha256.repeat(64),
        });
    }
    report.record_opaque(opaque_entries);
    report.finish_inventory(SourceAssetCompletenessScope::Full, true, 2);

    assert_eq!(report.status, SourceAssetCompletenessStatus::Partial);
    assert_eq!(report.emitted, 1);
    assert_eq!(report.opaque, 1);
    assert_eq!(report.opaque_property_count, 2);
    assert_eq!(report.expected, 2);
    assert_eq!(report.missing, 0);
    assert_eq!(
        report
            .reasons
            .get("source_asset.form.choice_parameters.opaque_omitted"),
        Some(&2)
    );
    assert_eq!(report.affected_assets[0].asset_path, "Forms/A/Ext/Form.xml");
    assert!(report.ensure_complete(true).is_err());

    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("unsupported-choice-parameters"));
}

#[test]
fn source_asset_discovery_fails_closed_for_recognized_family_decoder_misses() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-source-completeness-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let role_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let subsystem_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let catalog_metadata = deflate_for_test(
        format!(
            "{{1,{{57,{{0,{{3,{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}}}}}}}"
        )
        .as_bytes(),
    );
    let role_metadata = deflate_for_test(
        format!("{{1,{{6,{{3,{{1,0,{role_uuid}}},\"Editor\",{{1,\"en\",\"Editor\"}},\"\"}},0}}}}")
            .as_bytes(),
    );
    let subsystem_metadata = deflate_for_test(
        subsystem_source_for_test(subsystem_uuid, "Admin", "Admin", true, false, false, &[])
            .as_bytes(),
    );
    let invalid = deflate_for_test(b"{invalid-source-asset}");
    let row = |file_name: String, bytes: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: bytes.len() as i64,
        binary_hex: encode_hex_for_test(bytes),
    };
    let rows = vec![
        row(catalog_uuid.to_string(), &catalog_metadata),
        row(format!("{catalog_uuid}.1"), &invalid),
        row(format!("{catalog_uuid}.1c"), &invalid),
        row(role_uuid.to_string(), &role_metadata),
        row(format!("{role_uuid}.0"), &invalid),
        row(subsystem_uuid.to_string(), &subsystem_metadata),
        row(format!("{subsystem_uuid}.1"), &invalid),
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(
        dumped.source_assets.status,
        SourceAssetCompletenessStatus::Unknown
    );
    assert!(!dumped.source_assets.candidate_set_complete);
    for reason in [
        "source_asset.discovery.help_decoder_failed",
        "source_asset.discovery.predefined_data_decoder_failed",
        "source_asset.discovery.role_rights_decoder_failed",
        "source_asset.discovery.command_interface_decoder_failed",
    ] {
        assert_eq!(
            dumped.source_assets.reasons.get(reason),
            Some(&1),
            "{reason}"
        );
    }
    assert_eq!(dumped.source_assets.missing, 4);
    assert_eq!(
        dumped.source_assets.expected,
        dumped.source_assets.emitted + dumped.source_assets.opaque + dumped.source_assets.missing
    );
    assert!(dumped.source_assets.ensure_complete(true).is_err());
}

#[test]
fn source_asset_discovery_fails_closed_for_aggregate_decoder_miss() {
    let register_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let body_id = format!("{register_uuid}.3");
    let invalid = deflate_for_test(b"{invalid-aggregates}");
    let body_row = ConfigRow {
        file_name: body_id.clone(),
        part_no: 0,
        data_size: invalid.len() as i64,
        binary_hex: encode_hex_for_test(&invalid),
    };
    let metadata = MetadataTextRow {
        file_name: register_uuid.to_string(),
        text: String::new(),
        object_code: Some(28),
        header: Some(MetadataHeader {
            uuid: register_uuid.to_string(),
            name: "Stock".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("AccumulationRegister".to_string()),
        folder: Some("AccumulationRegisters"),
    };
    let file_names = BTreeSet::from([body_id.as_str()]);
    let rows_by_file_name = BTreeMap::from([(body_id.as_str(), &body_row)]);

    let misses = source_asset_discovery_misses(
        &eds_export::SourceRows::new(&[metadata], None),
        &file_names,
        &rows_by_file_name,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );

    assert_eq!(
        misses.get(&body_id).map(String::as_str),
        Some("accumulation_register_aggregates_decoder_failed")
    );
}

#[test]
fn owner_bound_source_assets_share_canonical_indexed_and_dynamic_routes() {
    use ibcmd_compiler_families::compiler::families::assets::{
        ConfigRowId, SourceAssetRegistry, SourceAssetRole,
    };

    let cases = [
        (
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "Role",
            "Editor",
            "Roles/Editor",
            ".0",
            SourceAssetRole::Rights,
            deflate_for_test(b"{10,{0},{0},0,1,0,4294967295}"),
        ),
        (
            "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            "AccumulationRegister",
            "Stock",
            "AccumulationRegisters/Stock",
            ".3",
            SourceAssetRole::Aggregates,
            // One column-`#` (Id) plus two column-`N` (UseCode, Periodicity)
            // descriptors and a single data row: a genuinely non-empty
            // aggregate. A structurally-valid-but-zero-row blob (as this
            // fixture used to be) is exactly the shape the platform never
            // writes `Ext/Aggregates.xml` for -- see
            // `owner_bound_source_asset`'s `Aggregates` arm -- so it no
            // longer belongs in a fixture meant to prove an asset gets
            // created.
            deflate_for_test(
                b"{0,{9,{3,{0,\"Id\",{0,{\"#\"}}},{0,\"UseCode\",{0,{\"N\"}}},\
{0,\"Periodicity\",{0,{\"N\"}}}},{0,0,{0,1,{0,0,3,\
{0,{1,11111111-1111-4111-8111-111111111111}},{0,0},{0,1}}}}}}",
            ),
        ),
    ];

    for (uuid, family, name, object_path, suffix, role, bytes) in cases {
        let body_id = format!("{uuid}{suffix}");
        let reference = format!("{family}.{name}");
        let object_refs = BTreeMap::from([(uuid.to_owned(), reference.clone())]);
        let owner = BodyOwnerSourceReference {
            kind: family.to_owned(),
            canonical_name: name.to_owned(),
            object_path: PathBuf::from(object_path),
        };
        let row_id = ConfigRowId::parse(&body_id).unwrap();
        let dynamic = dynamic_owner_bound_source_asset(
            &row_id,
            &owner,
            Some(&reference),
            &bytes,
            &object_refs,
            &BTreeMap::new(),
        )
        .unwrap_or_else(|| panic!("valid unindexed {family} owner-bound relation"));

        let body_row = ConfigRow {
            file_name: body_id.clone(),
            part_no: 0,
            data_size: bytes.len() as i64,
            binary_hex: encode_hex_for_test(&bytes),
        };
        let metadata = MetadataTextRow {
            file_name: uuid.to_owned(),
            text: String::new(),
            object_code: Some(0),
            header: Some(MetadataHeader {
                uuid: uuid.to_owned(),
                name: name.to_owned(),
                synonyms: Vec::new(),
                comment: String::new(),
            }),
            kind: Some(family.to_owned()),
            folder: Some(match role {
                SourceAssetRole::Rights => "Roles",
                SourceAssetRole::Aggregates => "AccumulationRegisters",
                _ => unreachable!(),
            }),
        };
        let file_names = BTreeSet::from([body_id.as_str()]);
        let rows_by_file_name = BTreeMap::from([(body_id.as_str(), &body_row)]);
        let eds_dirs = BTreeMap::new();
        let indexed = source_assets_from_metadata_text_inner(
            &metadata,
            &file_names,
            &rows_by_file_name,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &object_refs,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &eds_dirs,
        )
        .unwrap();
        assert!(indexed.misses.is_empty());
        assert_eq!(indexed.assets.len(), 1);
        let (indexed_id, indexed) = &indexed.assets[0];
        assert_eq!(indexed_id, &body_id);
        assert_eq!(indexed.primary_path, dynamic.primary_path);
        assert_eq!(
            indexed.primary_path,
            PathBuf::from(object_path).join(
                SourceAssetRegistry
                    .route(family, role)
                    .unwrap()
                    .relative_path()
            )
        );
        match (&indexed.kind, &dynamic.kind, role) {
            (SourceAssetKind::RoleRights, SourceAssetKind::RoleRights, SourceAssetRole::Rights) => {
            }
            (
                SourceAssetKind::AccumulationRegisterAggregates {
                    register_name: indexed_name,
                },
                SourceAssetKind::AccumulationRegisterAggregates {
                    register_name: dynamic_name,
                },
                SourceAssetRole::Aggregates,
            ) => {
                assert_eq!(indexed_name, name);
                assert_eq!(dynamic_name, name);
            }
            _ => panic!("indexed and dynamic owner-bound assets differ"),
        }

        assert!(
            dynamic_owner_bound_source_asset(
                &row_id,
                &owner,
                Some(&format!("{family}.Other")),
                &bytes,
                &object_refs,
                &BTreeMap::new(),
            )
            .is_none(),
            "owner mismatch must fail closed"
        );
    }
}

#[test]
fn dump_timing_summary_defaults_missing_new_timing_fields() {
    let json = r#"{
            "database": "OldReport",
            "output_dir": "E:\\ibcmd_lab\\perf\\old",
            "tables": [{
                "table": "Config",
                "rows": 1,
                "binary_bytes": 0,
                "inflated_rows": 0,
                "module_text_rows": 0,
                "metadata_xml_rows": 0,
                "source_asset_rows": 0,
                "timings": {"fetch_rows_ms": 5}
            }],
            "total_rows": 1,
            "total_binary_bytes": 0,
            "total_inflated_rows": 0,
            "total_module_text_rows": 0,
            "total_metadata_xml_rows": 0,
            "total_source_asset_rows": 0,
            "timings": {"fetch_rows_ms": 5}
        }"#;

    let legacy_report: MssqlDumpConfigReport = serde_json::from_str(json).unwrap();
    assert_eq!(
        legacy_report.tables[0].metadata_root_inventory,
        RootMetadataInventoryReport::default()
    );
    let summary = parse_dump_timing_summary(json, None).unwrap();

    assert_eq!(summary.fetch_rows_ms, 5);
    assert_eq!(summary.fetch_row_batches, 0);
    assert_eq!(summary.fetch_row_batch_max_binary_bytes, 0);
    assert_eq!(summary.fetch_rows_ms_per_gib, None);
    assert_eq!(summary.source_asset_cpu_ms_per_row, None);
    assert!(summary.source_asset_cpu_breakdown.is_empty());
    assert!(summary.form_cpu_breakdown.is_empty());
}

#[test]
fn parses_native_bcp_rows_and_assembles_parts() {
    let mut bytes = Vec::new();
    push_native_bcp_row(&mut bytes, "first", 0, 5, b"abc");
    push_native_bcp_row(&mut bytes, "first", 1, 5, b"de");
    push_native_bcp_row(&mut bytes, "second", 0, 1, b"z");

    let parts = parse_bcp_native_config_rows(&bytes).unwrap();
    let rows = assemble_binary_config_rows(parts).unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].file_name, "first");
    assert_eq!(rows[0].part_no, 0);
    assert_eq!(rows[0].data_size, 5);
    assert_eq!(rows[0].binary, b"abcde");
    assert_eq!(rows[1].file_name, "second");
    assert_eq!(rows[1].binary, b"z");
}

#[test]
fn dump_file_name_batches_limit_large_blob_memory() {
    let big = SQLCMD_DUMP_BATCH_MAX_DATA_BYTES;
    assert_eq!(big, 256 * 1024 * 1024);
    let headers = vec![
        ConfigRowHeader {
            file_name: "small-1".to_string(),
            part_no: 0,
            data_size: 1024,
        },
        ConfigRowHeader {
            file_name: "large".to_string(),
            part_no: 0,
            data_size: big as i64,
        },
        ConfigRowHeader {
            file_name: "small-2".to_string(),
            part_no: 0,
            data_size: 1024,
        },
    ];
    let file_names = BTreeSet::from([
        "large".to_string(),
        "small-1".to_string(),
        "small-2".to_string(),
    ]);

    let batches = build_dump_file_name_batches(&headers, &file_names);

    assert_eq!(
        batches,
        vec![
            vec!["large".to_string()],
            vec!["small-1".to_string(), "small-2".to_string()]
        ]
    );
}

#[test]
fn parses_config_chunk_rows_from_sqlcmd_tsv() {
    let rows = parse_config_chunk_rows(
        "file_name\tpart_no\tdata_size\tchunk_index\tbinary_hex\r\n\
             ---------\t-------\t---------\t-----------\t----------\r\n\
             large   \t0\t4\t0\tAABB   \r\n\
             large\t0\t4\t1\tCCDD\r\n",
    )
    .unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].file_name, "large");
    assert_eq!(rows[0].part_no, 0);
    assert_eq!(rows[0].data_size, 4);
    assert_eq!(rows[0].chunk_index, 0);
    assert_eq!(rows[0].binary_hex, "AABB");
    assert_eq!(rows[1].chunk_index, 1);
    assert_eq!(rows[1].binary_hex, "CCDD");
}

#[test]
fn parses_config_direct_rows_from_sqlcmd_tsv() {
    let rows = parse_config_direct_rows(
        "file_name\tpart_no\tdata_size\tbinary_hex\r\n\
             ---------\t-------\t---------\t----------\r\n\
             first   \t0\t3\tAABBCC   \r\n\
             second\t0\t1\tDD\r\n",
    )
    .unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].file_name, "first");
    assert_eq!(rows[0].part_no, 0);
    assert_eq!(rows[0].data_size, 3);
    assert_eq!(rows[0].binary_hex, "aabbcc");
    assert_eq!(rows[1].file_name, "second");
    assert_eq!(rows[1].binary_hex, "dd");
}

#[test]
fn assembles_config_rows_from_ordered_chunks() {
    let rows = assemble_config_rows(vec![
        ConfigChunkRow {
            file_name: "large".to_string(),
            part_no: 0,
            data_size: 4,
            chunk_index: 0,
            binary_hex: "AABB".to_string(),
        },
        ConfigChunkRow {
            file_name: "large".to_string(),
            part_no: 0,
            data_size: 4,
            chunk_index: 1,
            binary_hex: "CCDD".to_string(),
        },
        ConfigChunkRow {
            file_name: "small".to_string(),
            part_no: 0,
            data_size: 1,
            chunk_index: 0,
            binary_hex: "EE".to_string(),
        },
    ])
    .unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].file_name, "large");
    assert_eq!(rows[0].binary_hex, "AABBCCDD");
    assert_eq!(rows[1].file_name, "small");
    assert_eq!(rows[1].binary_hex, "EE");
}

#[test]
fn assembles_config_rows_from_multiple_physical_parts() {
    let rows = assemble_config_rows(vec![
        ConfigChunkRow {
            file_name: "large".to_string(),
            part_no: 0,
            data_size: 4,
            chunk_index: 0,
            binary_hex: "AABB".to_string(),
        },
        ConfigChunkRow {
            file_name: "large".to_string(),
            part_no: 1,
            data_size: 4,
            chunk_index: 0,
            binary_hex: "CCDD".to_string(),
        },
    ])
    .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].file_name, "large");
    assert_eq!(rows[0].part_no, 0);
    assert_eq!(rows[0].data_size, 4);
    assert_eq!(rows[0].binary_hex, "AABBCCDD");
}

#[test]
fn rejects_config_row_chunk_order_gaps() {
    let err = assemble_config_rows(vec![ConfigChunkRow {
        file_name: "large".to_string(),
        part_no: 0,
        data_size: 4,
        chunk_index: 1,
        binary_hex: "AABB".to_string(),
    }])
    .unwrap_err();

    assert!(err.to_string().contains("chunk order gap"));
}

#[test]
fn sanitizes_storage_file_names() {
    assert_eq!(
        safe_storage_file_name("abc/def:ghi", 0),
        "abc_def_ghi__part0"
    );
    assert_eq!(safe_storage_file_name("", 2), "row__part2");
}

#[test]
fn expands_selected_file_names_with_module_pairs() {
    let selected = expand_selected_file_names(&[
        "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.2".to_string(),
        "".to_string(),
    ]);

    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.0"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.1"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.2"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.3"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.15"));
    assert!(selected.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.16"));
    assert!(selected.contains("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"));
    assert!(selected.contains("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb.2"));
    assert_eq!(selected.len(), 14);
}

#[test]
fn maps_additional_object_family_module_suffixes_to_source_layout() {
    let cases = [
        (
            "Report",
            "Reports",
            "Sales",
            "0",
            PathBuf::from("Reports/Sales/Ext/ObjectModule.bsl"),
        ),
        (
            "Report",
            "Reports",
            "Sales",
            "2",
            PathBuf::from("Reports/Sales/Ext/ManagerModule.bsl"),
        ),
        (
            "DataProcessor",
            "DataProcessors",
            "Import",
            "0",
            PathBuf::from("DataProcessors/Import/Ext/ObjectModule.bsl"),
        ),
        (
            "DataProcessor",
            "DataProcessors",
            "Import",
            "2",
            PathBuf::from("DataProcessors/Import/Ext/ManagerModule.bsl"),
        ),
        (
            "Document",
            "Documents",
            "Invoice",
            "0",
            PathBuf::from("Documents/Invoice/Ext/ObjectModule.bsl"),
        ),
        (
            "Document",
            "Documents",
            "Invoice",
            "2",
            PathBuf::from("Documents/Invoice/Ext/ManagerModule.bsl"),
        ),
        (
            "InformationRegister",
            "InformationRegisters",
            "Prices",
            "1",
            PathBuf::from("InformationRegisters/Prices/Ext/RecordSetModule.bsl"),
        ),
        (
            "AccumulationRegister",
            "AccumulationRegisters",
            "Sales",
            "1",
            PathBuf::from("AccumulationRegisters/Sales/Ext/RecordSetModule.bsl"),
        ),
        (
            "AccumulationRegister",
            "AccumulationRegisters",
            "Sales",
            "2",
            PathBuf::from("AccumulationRegisters/Sales/Ext/ManagerModule.bsl"),
        ),
        (
            "DocumentJournal",
            "DocumentJournals",
            "Interactions",
            "1",
            PathBuf::from("DocumentJournals/Interactions/Ext/ManagerModule.bsl"),
        ),
        (
            "SettingsStorage",
            "SettingsStorages",
            "ReportVariants",
            "8",
            PathBuf::from("SettingsStorages/ReportVariants/Ext/ManagerModule.bsl"),
        ),
        (
            "Enum",
            "Enums",
            "Status",
            "0",
            PathBuf::from("Enums/Status/Ext/ManagerModule.bsl"),
        ),
        (
            "Task",
            "Tasks",
            "PerformerTask",
            "6",
            PathBuf::from("Tasks/PerformerTask/Ext/ObjectModule.bsl"),
        ),
        (
            "Task",
            "Tasks",
            "PerformerTask",
            "7",
            PathBuf::from("Tasks/PerformerTask/Ext/ManagerModule.bsl"),
        ),
        (
            "BusinessProcess",
            "BusinessProcesses",
            "Task",
            "6",
            PathBuf::from("BusinessProcesses/Task/Ext/ObjectModule.bsl"),
        ),
        (
            "BusinessProcess",
            "BusinessProcesses",
            "Task",
            "8",
            PathBuf::from("BusinessProcesses/Task/Ext/ManagerModule.bsl"),
        ),
        (
            "ChartOfCharacteristicTypes",
            "ChartsOfCharacteristicTypes",
            "Kinds",
            "15",
            PathBuf::from("ChartsOfCharacteristicTypes/Kinds/Ext/ObjectModule.bsl"),
        ),
        (
            "ChartOfCharacteristicTypes",
            "ChartsOfCharacteristicTypes",
            "Kinds",
            "16",
            PathBuf::from("ChartsOfCharacteristicTypes/Kinds/Ext/ManagerModule.bsl"),
        ),
        (
            "CommonCommand",
            "CommonCommands",
            "OpenSettings",
            "2",
            PathBuf::from("CommonCommands/OpenSettings/Ext/CommandModule.bsl"),
        ),
        (
            "Constant",
            "Constants",
            "UseFeature",
            "0",
            PathBuf::from("Constants/UseFeature/Ext/ValueManagerModule.bsl"),
        ),
        (
            "Constant",
            "Constants",
            "UseFeature",
            "1",
            PathBuf::from("Constants/UseFeature/Ext/ManagerModule.bsl"),
        ),
        (
            "Bot",
            "Bots",
            "Notify",
            "1",
            PathBuf::from("Bots/Notify/Ext/Module.bsl"),
        ),
        (
            "IntegrationService",
            "IntegrationServices",
            "MessageExchange",
            "0",
            PathBuf::from("IntegrationServices/MessageExchange/Ext/Module.bsl"),
        ),
        (
            "Sequence",
            "Sequences",
            "Documents",
            "0",
            PathBuf::from("Sequences/Documents/Ext/RecordSetModule.bsl"),
        ),
    ];

    for (kind, folder, name, suffix, expected) in cases {
        assert_eq!(
            module_owner_source_path(
                &PathBuf::from(folder).join(sanitize_source_path_segment(name)),
                kind,
                suffix
            ),
            Some(expected)
        );
    }
}

#[test]
fn metadata_text_audit_classifies_decode_and_structure_misses() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let reason = |audit: MetadataTextRowAudit| match audit {
        MetadataTextRowAudit::Miss(miss) => miss.reason,
        MetadataTextRowAudit::ExtractedWithWarning(_, miss) => miss.reason,
        MetadataTextRowAudit::Extracted(_) => panic!("expected metadata extraction miss"),
    };

    assert_eq!(
        reason(metadata_text_row_audit_from_blob(uuid, b"not-deflate")),
        MetadataExtractionMissReason::Inflate
    );
    assert_eq!(
        reason(metadata_text_row_audit_from_blob(
            uuid,
            &deflate_for_test(&[0xff, 0xfe, 0xfd])
        )),
        MetadataExtractionMissReason::Utf8
    );
    assert_eq!(
        reason(metadata_text_row_audit_from_text(
            uuid,
            "not metadata".to_string()
        )),
        MetadataExtractionMissReason::ObjectCode
    );
    assert_eq!(
        reason(metadata_text_row_audit_from_text(
            uuid,
            "{1,{16".to_string()
        )),
        MetadataExtractionMissReason::Fields
    );
    assert_eq!(
        reason(metadata_text_row_audit_from_text(
            uuid,
            "{1,{16,{0}}}".to_string()
        )),
        MetadataExtractionMissReason::Header
    );

    let unknown_family = format!(
        "{{1,\r\n{{99,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{uuid}}},\"Unknown\",{{1,\"en\",\"Unknown\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}\r\n}}}},11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-3333-333333333333,44444444-4444-4444-8444-444444444444}}\r\n}},0}}"
    );
    match metadata_text_row_audit_from_text(uuid, unknown_family) {
        MetadataTextRowAudit::ExtractedWithWarning(_, miss) => {
            assert_eq!(miss.reason, MetadataExtractionMissReason::Family);
        }
        _ => panic!("expected an unknown-family warning"),
    }
}

#[test]
fn root_metadata_inventory_reports_typed_extraction_miss_and_strict_gate() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let row = MetadataTextRow {
        file_name: uuid.to_string(),
        text: String::new(),
        object_code: Some(56),
        header: Some(MetadataHeader {
            uuid: uuid.to_string(),
            name: "Products".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("Catalog".to_string()),
        folder: Some("Catalogs"),
    };
    let metadata = MetadataTextRowsAudit {
        rows: vec![row],
        misses: BTreeMap::new(),
    };
    let candidates = BTreeSet::from([uuid.to_string()]);
    let diagnostics = BTreeMap::from([(
        uuid.to_string(),
        MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Unknown,
            "Catalog",
            "legacy_option_none",
        ),
    )]);
    let full = audit_root_metadata_inventory(
        &candidates,
        &metadata,
        &[],
        &diagnostics,
        RootMetadataInventoryScope::Full,
        true,
    );
    assert_eq!(full.expected, 1);
    assert_eq!(full.emitted, 0);
    assert_eq!(full.missing, 1);
    assert_eq!(full.entries[0].reason, None);
    assert_eq!(
        full.entries[0]
            .diagnostic
            .as_ref()
            .map(|diagnostic| diagnostic.code.as_str()),
        Some("metadata_source.catalog.unknown.legacy_option_none")
    );
    assert!(full.ensure_complete(false).is_ok());
    assert!(
        full.ensure_complete(true)
            .unwrap_err()
            .to_string()
            .contains("metadata_source.catalog.unknown.legacy_option_none")
    );

    let scoped = RootMetadataInventoryReport {
        scope: RootMetadataInventoryScope::Scoped,
        ..full
    };
    assert!(scoped.ensure_complete(true).is_ok());
}

#[test]
fn source_extraction_diagnostic_has_stable_bounded_non_payload_contract() {
    for (class, token) in [
        (MetadataSourceFailureClass::Unknown, "unknown"),
        (MetadataSourceFailureClass::Unsupported, "unsupported"),
        (MetadataSourceFailureClass::Malformed, "malformed"),
        (MetadataSourceFailureClass::Unresolved, "unresolved"),
        (MetadataSourceFailureClass::Ambiguous, "ambiguous"),
        (MetadataSourceFailureClass::Invariant, "invariant"),
    ] {
        let diagnostic = MetadataSourceExtractionDiagnostic::legacy_option_none(
            class,
            "Catalog",
            "bounded_contract",
        );
        let json = serde_json::to_string(&diagnostic).unwrap();
        assert_eq!(
            diagnostic.code,
            format!("metadata_source.catalog.{token}.legacy_option_none")
        );
        assert_eq!(
            json,
            format!(
                r#"{{"code":"metadata_source.catalog.{token}.legacy_option_none","class":"{token}","family":"Catalog","parser_stage":"legacy_option_none","structural_signature":"bounded_contract"}}"#
            )
        );
    }

    let bounded = MetadataSourceExtractionDiagnostic::legacy_option_none(
        MetadataSourceFailureClass::Unknown,
        &"Catalog".repeat(32),
        &"legacy-option-none".repeat(32),
    );
    assert!(bounded.family.len() <= 96);
    assert!(bounded.structural_signature.len() <= 96);
}

#[test]
fn business_process_and_cct_graph_roles_follow_all_five_native_collections() {
    let expected = [
        (
            owner_graph::OwnerGraphFamily::BusinessProcess,
            [
                owner_graph::OwnerCollectionRole::Template,
                owner_graph::OwnerCollectionRole::Form,
                owner_graph::OwnerCollectionRole::Command,
                owner_graph::OwnerCollectionRole::DirectAttribute,
                owner_graph::OwnerCollectionRole::TabularSection,
            ],
        ),
        (
            owner_graph::OwnerGraphFamily::ChartOfCharacteristicTypes,
            [
                owner_graph::OwnerCollectionRole::DirectAttribute,
                owner_graph::OwnerCollectionRole::Template,
                owner_graph::OwnerCollectionRole::TabularSection,
                owner_graph::OwnerCollectionRole::Command,
                owner_graph::OwnerCollectionRole::Form,
            ],
        ),
    ];
    for (family, roles) in expected {
        let layout = family.layout();
        for (index, role) in roles.into_iter().enumerate() {
            let role_layout = layout.collection_layout(role).unwrap();
            assert_eq!(role_layout.index, index, "{family:?} {role:?}");
            assert_eq!(
                role_layout.marker, layout.collection_markers[index],
                "{family:?} {role:?}"
            );
        }
    }
}

#[test]
fn root_inventory_synthesizes_missing_provenance_and_drops_hostile_diagnostics_on_read() {
    let uuid = "22222222-2222-4222-8222-222222222223";
    let report = audit_root_metadata_inventory(
        &BTreeSet::from([uuid.to_string()]),
        &MetadataTextRowsAudit::default(),
        &[],
        &BTreeMap::new(),
        RootMetadataInventoryScope::Full,
        true,
    );
    let diagnostic = report.entries[0].diagnostic.as_ref().unwrap();
    assert_eq!(diagnostic.class, MetadataSourceFailureClass::Unknown);
    assert_eq!(diagnostic.parser_stage, "audit_missing_provenance");
    assert_eq!(
        report
            .misses_by_reason
            .get("metadata_source.unknown.unknown.audit_missing_provenance"),
        Some(&1)
    );
    assert!(
        report
            .ensure_complete(true)
            .unwrap_err()
            .to_string()
            .contains("audit_missing_provenance")
    );

    let hostile = serde_json::json!({
        "scope": "full",
        "candidate_set_complete": true,
        "expected": 1,
        "emitted": 0,
        "missing": 1,
        "misses_by_reason": {},
        "entries": [{
            "uuid": uuid,
            "family": "Catalog",
            "expected_path": "Catalogs/Products.xml",
            "emitted_path": null,
            "reason": null,
            "diagnostic": {
                "code": "x".repeat(4096),
                "family": "секрет".repeat(1024),
                "parser_stage": "payload-must-not-be-read",
                "structural_signature": "raw-secret-payload",
                "class": "unknown"
            }
        }]
    });
    let decoded: RootMetadataInventoryReport = serde_json::from_value(hostile).unwrap();
    assert!(decoded.entries[0].diagnostic.is_none());
}

#[test]
fn audited_runtime_builder_preserves_structural_miss_causes() {
    let uuids = [
        "10000000-0000-4000-8000-000000000001",
        "10000000-0000-4000-8000-000000000002",
        "10000000-0000-4000-8000-000000000003",
        "10000000-0000-4000-8000-000000000004",
        "10000000-0000-4000-8000-000000000005",
        "10000000-0000-4000-8000-000000000006",
    ];
    let unknown_family = format!(
        "{{1,\r\n{{99,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{}}},\"Unknown\",{{1,\"en\",\"Unknown\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}\r\n}}}},11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444}}\r\n}},0}}",
        uuids[5]
    );
    let blobs = [
        b"not-deflate".to_vec(),
        deflate_for_test(&[0xff, 0xfe, 0xfd]),
        deflate_for_test(b"not metadata"),
        deflate_for_test(b"{1,{16"),
        deflate_for_test(b"{1,{16,{0}}}"),
        deflate_for_test(unknown_family.as_bytes()),
    ];
    let rows = uuids
        .iter()
        .zip(blobs)
        .map(|(file_name, blob)| ConfigRow {
            file_name: (*file_name).to_string(),
            part_no: 0,
            data_size: blob.len() as i64,
            binary_hex: encode_hex_for_test(&blob),
        })
        .collect::<Vec<_>>();

    let audit = build_metadata_text_rows_audited(&rows);
    assert_eq!(
        audit.misses.values().copied().collect::<Vec<_>>(),
        vec![
            MetadataExtractionMissReason::Inflate,
            MetadataExtractionMissReason::Utf8,
            MetadataExtractionMissReason::ObjectCode,
            MetadataExtractionMissReason::Fields,
            MetadataExtractionMissReason::Header,
            MetadataExtractionMissReason::Family,
        ]
    );
    assert_eq!(audit.rows.len(), 4);
    assert!(metadata_text_row_from_text(uuids[2], "not metadata".to_string()).is_some());
}

#[test]
fn root_inventory_serializes_exact_extraction_causes() {
    let inflate_uuid = "20000000-0000-4000-8000-000000000001";
    let header_uuid = "20000000-0000-4000-8000-000000000002";
    let metadata = MetadataTextRowsAudit {
        rows: Vec::new(),
        misses: BTreeMap::from([
            (
                inflate_uuid.to_string(),
                MetadataExtractionMissReason::Inflate,
            ),
            (
                header_uuid.to_string(),
                MetadataExtractionMissReason::Header,
            ),
        ]),
    };
    let candidates = BTreeSet::from([inflate_uuid.to_string(), header_uuid.to_string()]);
    let report = audit_root_metadata_inventory(
        &candidates,
        &metadata,
        &[],
        &BTreeMap::new(),
        RootMetadataInventoryScope::Full,
        true,
    );

    assert_eq!(report.missing, 2);
    assert_eq!(report.misses_by_reason.get("inflate"), Some(&1));
    assert_eq!(report.misses_by_reason.get("header"), Some(&1));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["entries"][0]["reason"], "inflate");
    assert_eq!(json["entries"][1]["reason"], "header");
    assert!(report.ensure_complete(true).is_err());
}

#[test]
fn scoped_inventory_ignores_broad_dependency_rows() {
    let selected_uuid = "30000000-0000-4000-8000-000000000001";
    let dependency_uuid = "30000000-0000-4000-8000-000000000002";
    let make_row = |uuid: &str, name: &str| MetadataTextRow {
        file_name: uuid.to_string(),
        text: String::new(),
        object_code: Some(56),
        header: Some(MetadataHeader {
            uuid: uuid.to_string(),
            name: name.to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("Catalog".to_string()),
        folder: Some("Catalogs"),
    };
    let metadata = MetadataTextRowsAudit {
        rows: vec![
            make_row(selected_uuid, "Selected"),
            make_row(dependency_uuid, "Dependency"),
        ],
        misses: BTreeMap::from([(
            dependency_uuid.to_string(),
            MetadataExtractionMissReason::Family,
        )]),
    };
    let selected = BTreeSet::from([selected_uuid.to_string(), dependency_uuid.to_string()]);
    let indexed_roots = BTreeSet::from([selected_uuid.to_string()]);
    let (candidates, complete) = selected_root_metadata_candidates(
        &metadata,
        &selected,
        RootMetadataInventoryScope::Scoped,
        Some(&indexed_roots),
    );

    assert!(complete);
    assert_eq!(candidates, indexed_roots);
}

#[test]
fn scoped_inventory_does_not_guess_an_ambiguous_uuid_miss() {
    let selected_uuid = "31000000-0000-4000-8000-000000000001";
    let metadata = MetadataTextRowsAudit {
        rows: Vec::new(),
        misses: BTreeMap::from([(
            selected_uuid.to_string(),
            MetadataExtractionMissReason::Inflate,
        )]),
    };
    let selected = BTreeSet::from([selected_uuid.to_string()]);
    let (candidates, complete) = selected_root_metadata_candidates(
        &metadata,
        &selected,
        RootMetadataInventoryScope::Scoped,
        None,
    );

    assert!(candidates.is_empty());
    assert!(!complete);
}

#[test]
fn strict_gate_options_and_inventory_scope_fail_closed() {
    let empty = BTreeSet::new();
    let selected = BTreeSet::from(["selected".to_string()]);
    assert!(validate_root_metadata_gate_options(true, false, &empty).is_err());
    assert!(validate_root_metadata_gate_options(true, true, &selected).is_err());
    assert!(validate_root_metadata_gate_options(true, true, &empty).is_ok());

    let plan = |role, selected, metadata| {
        MssqlExportInventoryPlan::new(role, selected, metadata, false, false, false)
    };
    assert_eq!(
        root_metadata_inventory_scope(plan(MssqlConfigurationTableRole::Current, false, true)),
        RootMetadataInventoryScope::Full
    );
    assert_eq!(
        root_metadata_inventory_scope(plan(MssqlConfigurationTableRole::Current, true, true)),
        RootMetadataInventoryScope::Scoped
    );
    assert_eq!(
        root_metadata_inventory_scope(plan(MssqlConfigurationTableRole::Saved, false, true)),
        RootMetadataInventoryScope::Scoped
    );
    assert_eq!(
        root_metadata_inventory_scope(plan(MssqlConfigurationTableRole::Current, false, false)),
        RootMetadataInventoryScope::Scoped
    );

    let undiscovered = RootMetadataInventoryReport {
        scope: RootMetadataInventoryScope::Full,
        candidate_set_complete: false,
        ..RootMetadataInventoryReport::default()
    };
    assert!(undiscovered.ensure_complete(true).is_err());
}

#[test]
fn inventory_plan_has_one_shared_eager_and_streamed_scope_projection() {
    for (role, selected, metadata, module, binary, allow_dump_info) in [
        (
            MssqlConfigurationTableRole::Current,
            false,
            true,
            true,
            false,
            true,
        ),
        (
            MssqlConfigurationTableRole::Current,
            false,
            true,
            true,
            true,
            true,
        ),
        (
            MssqlConfigurationTableRole::Current,
            true,
            true,
            true,
            false,
            true,
        ),
        (
            MssqlConfigurationTableRole::Saved,
            false,
            true,
            true,
            false,
            true,
        ),
    ] {
        let plan = MssqlExportInventoryPlan::new(
            role,
            selected,
            metadata,
            module,
            binary,
            allow_dump_info,
        );
        // Both boundaries invoke `inventory_scopes` before touching SQL rows.
        // This test exercises that shared projection, rather than duplicating
        // the decision in a streamed-only expectation.
        let scopes = inventory_scopes(plan);
        if role == MssqlConfigurationTableRole::Saved {
            assert_eq!(scopes.0, RootMetadataInventoryScope::Scoped);
            assert_eq!(scopes.1, SourceAssetCompletenessScope::Scoped);
            assert!(!plan.config_dump_info_eligible());
            assert!(!plan.is_strict_current_identity());
        }
    }
}

#[test]
fn metadata_inventory_is_empty_when_xml_extraction_is_disabled() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-metadata-inventory-disabled-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    let payload = b"opaque";
    let dumped = dump_table_rows_with_options(
        &root,
        "Config",
        vec![ConfigRow {
            file_name: "root".to_string(),
            part_no: 0,
            data_size: payload.len() as i64,
            binary_hex: encode_hex_for_test(payload),
        }],
        true,
        false,
        false,
        false,
        InfobaseConfigSourceVersion::V2_20,
    )
    .unwrap();

    assert_eq!(
        dumped.metadata_root_inventory,
        RootMetadataInventoryReport::default()
    );
}

fn owner_metadata_collection_for_test(marker: &str, items: &[&str]) -> String {
    if items.is_empty() {
        format!("{{{marker},0}}")
    } else {
        format!("{{{marker},{},{}}}", items.len(), items.join(","))
    }
}

/// Minimal owner-schema-exact Document blob: a header-only "Order" document
/// with every root collection (tabular sections, templates, attributes,
/// commands, forms) empty and every scalar field set to its documented
/// default. Field indexes follow `parse_document_properties_from_text` /
/// `OwnerGraphFamily::Document.layout()`.
fn document_metadata_text_for_test(uuid: &str, name: &str) -> String {
    let zero = "00000000-0000-0000-0000-000000000000";
    let mut fields: Vec<String> = vec!["0".to_string(); 53];
    fields[0] = "40".to_string();
    fields[1] = "11111111-1111-4111-8111-111111111111".to_string();
    fields[2] = "11111111-1111-4111-8111-111111111112".to_string();
    fields[3] = "22222222-2222-4222-8222-222222222221".to_string();
    fields[4] = "22222222-2222-4222-8222-222222222222".to_string();
    fields[5] = "33333333-3333-4333-8333-333333333331".to_string();
    fields[6] = "33333333-3333-4333-8333-333333333332".to_string();
    fields[7] = "44444444-4444-4444-8444-444444444441".to_string();
    fields[8] = "44444444-4444-4444-8444-444444444442".to_string();
    fields[9] =
        format!("{{0,{{3,{{1,0,{uuid}}},\"{name}\",{{1,\"en\",\"{name}\"}},\"\",0,0,{zero},0}}}}");
    fields[10] = zero.to_string();
    fields[16] = zero.to_string();
    fields[17] = zero.to_string();
    fields[18] = zero.to_string();
    fields[22] = "{0,0}".to_string();
    fields[24] = "{0,0}".to_string();
    fields[26] = "55555555-5555-4555-8555-555555555551".to_string();
    fields[27] = "55555555-5555-4555-8555-555555555552".to_string();
    fields[29] = "{1,{0,0}}".to_string();
    fields[32] = "{0}".to_string();
    fields[35] = zero.to_string();
    fields[36] = zero.to_string();
    fields[37] = zero.to_string();
    fields[38] = "{0}".to_string();
    fields[39] = "{0}".to_string();
    fields[40] = "{0}".to_string();
    fields[41] = "{0}".to_string();
    fields[42] = "{0}".to_string();
    fields[45] = "{0,{0}}".to_string();
    fields[47] = "{1,{0,0}}".to_string();
    fields[48] = "{1,2,0}".to_string();
    format!(
        "{{1,{{{}}},5,{},{},{},{},{}}}",
        fields.join(","),
        owner_metadata_collection_for_test(DOCUMENT_TABULAR_SECTION_COLLECTION_UUID, &[]),
        owner_metadata_collection_for_test(METADATA_TEMPLATE_COLLECTION_UUID, &[]),
        owner_metadata_collection_for_test(DOCUMENT_ATTRIBUTE_GROUP_UUID, &[]),
        owner_metadata_collection_for_test(DOCUMENT_COMMAND_COLLECTION_UUID, &[]),
        owner_metadata_collection_for_test(DOCUMENT_FORM_COLLECTION_UUID, &[]),
    )
}

/// Minimal owner-schema-exact Catalog blob (owner_code "56" or "57") with
/// every root collection empty except the caller-supplied owned form/template
/// uuids. Field indexes follow `parse_strict_catalog_properties_from_text` /
/// `OwnerGraphFamily::Catalog.layout()`.
pub(super) fn catalog_metadata_text_for_test(
    owner_code: &str,
    uuid: &str,
    name: &str,
    form_uuids: &[&str],
    template_uuids: &[&str],
) -> String {
    let zero = "00000000-0000-0000-0000-000000000000";
    let mut fields: Vec<String> = vec!["0".to_string(); 61];
    fields[0] = owner_code.to_string();
    fields[1] = "11111111-1111-4111-8111-111111111111".to_string();
    fields[2] = "11111111-1111-4111-8111-111111111112".to_string();
    fields[3] = "22222222-2222-4222-8222-222222222221".to_string();
    fields[4] = "22222222-2222-4222-8222-222222222222".to_string();
    fields[5] = "33333333-3333-4333-8333-333333333331".to_string();
    fields[6] = "33333333-3333-4333-8333-333333333332".to_string();
    fields[7] = "44444444-4444-4444-8444-444444444441".to_string();
    fields[8] = "44444444-4444-4444-8444-444444444442".to_string();
    fields[9] =
        format!("{{0,{{3,{{1,0,{uuid}}},\"{name}\",{{1,\"en\",\"{name}\"}},\"\",0,0,{zero},0}}}}");
    fields[12] = "{0,0}".to_string();
    fields[21] = zero.to_string();
    fields[22] = zero.to_string();
    fields[23] = zero.to_string();
    fields[24] = zero.to_string();
    fields[25] = zero.to_string();
    fields[26] = zero.to_string();
    fields[27] = zero.to_string();
    fields[28] = zero.to_string();
    fields[29] = zero.to_string();
    fields[30] = zero.to_string();
    fields[32] = "{0,0}".to_string();
    fields[34] = "55555555-5555-4555-8555-555555555551".to_string();
    fields[35] = "55555555-5555-4555-8555-555555555552".to_string();
    fields[42] = "{1,{0,0}}".to_string();
    fields[45] = "{0}".to_string();
    fields[46] = "{0}".to_string();
    fields[47] = "{0}".to_string();
    fields[48] = "{0}".to_string();
    fields[49] = "{0}".to_string();
    fields[50] = "{0}".to_string();
    fields[52] = "{0,{0}}".to_string();
    fields[54] = "{1,{0,0}}".to_string();
    fields[56] = "{1,2,0}".to_string();
    format!(
        "{{1,{{{}}},5,{},{},{},{},{}}}",
        fields.join(","),
        owner_metadata_collection_for_test(METADATA_TEMPLATE_COLLECTION_UUID, template_uuids),
        owner_metadata_collection_for_test(CATALOG_COMMAND_COLLECTION_UUID, &[]),
        owner_metadata_collection_for_test(CATALOG_TABULAR_SECTION_COLLECTION_UUID, &[]),
        owner_metadata_collection_for_test(CATALOG_ATTRIBUTE_GROUP_UUID, &[]),
        owner_metadata_collection_for_test(CATALOG_FORM_COLLECTION_UUID, form_uuids),
    )
}

#[test]
fn writes_document_additional_indexes_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let document_metadata =
        deflate_for_test(document_metadata_text_for_test(uuid, "Order").as_bytes());
    // The stored body is a serialized 1C value, not the XML: every
    // `AdditionalIndexes` row in UT 11.5.27.75 spells out
    // `{1,{<count>,{"#",<index type>,{1,<id>,<fields>,<fields>,"<name>",
    // {0,<table>},1,<uuid>}}}}`. This fixture is that grammar with both field
    // lists empty and the table pointing at the owner document itself.
    let index_uuid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let additional_indexes_body = format!(
        "\u{feff}{{1,{{1,{{\"#\",4b3b32e1-14f6-4ce8-b4c4-1bc85a74237e,\
{{1,{index_uuid},{{0}},{{0}},\"ByDate\",{{0,{uuid}}},1,\
00000000-0000-0000-0000-000000000000}}}}}}}}"
    );
    let additional_indexes = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<AdditionalIndexes xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" \
xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" \
xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" \
xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<AdditionalIndex id=\"{index_uuid}\">\r\n\
\t\t<Name>ByDate</Name>\r\n\
\t\t<Table>Document.Order</Table>\r\n\
\t\t<IndexedFields/>\r\n\
\t\t<AdditionalFields/>\r\n\
\t</AdditionalIndex>\r\n\
</AdditionalIndexes>"
    )
    .into_bytes();
    let additional_indexes_blob = deflate_for_test(additional_indexes_body.as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: document_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&document_metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.3"),
            part_no: 0,
            data_size: additional_indexes_blob.len() as i64,
            binary_hex: encode_hex_for_test(&additional_indexes_blob),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(
        fs::read(root.join("Documents/Order/Ext/AdditionalIndexes.xml")).unwrap(),
        additional_indexes
    );
    let row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.3"))
        .unwrap();
    assert_eq!(
        row.source_asset_path.as_deref(),
        Some("Documents/Order/Ext/AdditionalIndexes.xml")
    );
}

#[test]
fn quotes_sql_string_literals() {
    assert_eq!(quote_string("a'b"), "a''b");
}

#[test]
fn extracts_module_text_from_dumped_rows() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let text = b"Procedure Run()\r\nEndProcedure\r\n";
    let packed = pack_module_blob_bytes(text, None, None).unwrap();
    let row = ConfigRow {
        file_name: "module-id.0".to_string(),
        part_no: 0,
        data_size: packed.blob.len() as i64,
        binary_hex: encode_hex_for_test(&packed.blob),
    };

    let dumped = dump_table_rows(&root, "Config", vec![row], false, true, false).unwrap();

    assert_eq!(dumped.module_text_rows, 1);
    let module_text_path = dumped.rows[0].module_text_path.as_ref().unwrap();
    let written = fs::read(root.join(module_text_path)).unwrap();
    assert_eq!(written, text);
}

#[test]
fn dumps_table_rows_preserve_input_order() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let rows = vec![
        ConfigRow {
            file_name: "third".to_string(),
            part_no: 0,
            data_size: 3,
            binary_hex: "010203".to_string(),
        },
        ConfigRow {
            file_name: "first".to_string(),
            part_no: 0,
            data_size: 1,
            binary_hex: "04".to_string(),
        },
        ConfigRow {
            file_name: "second".to_string(),
            part_no: 0,
            data_size: 2,
            binary_hex: "0506".to_string(),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, false).unwrap();

    assert_eq!(
        dumped
            .rows
            .iter()
            .map(|row| row.file_name.as_str())
            .collect::<Vec<_>>(),
        vec!["third", "first", "second"]
    );
    assert_eq!(dumped.binary_bytes, 6);
}

#[test]
fn rejects_duplicate_source_asset_primary_paths() {
    let source_assets = BTreeMap::from([
        (
            "first".to_string(),
            SourceAsset {
                primary_path: PathBuf::from("Shared/Ext/Template.xml"),
                kind: SourceAssetKind::InflatedBinary,
            },
        ),
        (
            "second".to_string(),
            SourceAsset {
                primary_path: PathBuf::from("Shared/Ext/Template.xml"),
                kind: SourceAssetKind::InflatedBinary,
            },
        ),
        (
            "alone".to_string(),
            SourceAsset {
                primary_path: PathBuf::from("Shared/Ext/Other.xml"),
                kind: SourceAssetKind::InflatedBinary,
            },
        ),
    ]);
    let diagnostics = BTreeMap::from([
        (
            "first".to_string(),
            "form \"ФормаСписка\" owner resolution expected exactly 1 owner, found 0; candidates: none".to_string(),
        ),
        (
            "second".to_string(),
            "form \"ФормаСписка\" owner resolution expected exactly 1 owner, found 2; candidates: Catalogs/Products, Catalogs/Services".to_string(),
        ),
    ]);

    let refused = colliding_source_asset_paths(&source_assets, &diagnostics);

    // Both claimants of the shared path are withheld and named; the entry that
    // claims its own path alone is untouched.
    assert_eq!(
        refused.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["first", "second"]
    );
    let message = refused.get("first").expect("first is refused");
    assert_eq!(message, refused.get("second").expect("second is refused"));
    assert!(message.contains("produced by both"));
    assert!(message.contains("first: form \"ФормаСписка\""));
    assert!(message.contains("found 0; candidates: none"));
    assert!(message.contains("second: form \"ФормаСписка\""));
    assert!(message.contains("found 2; candidates: Catalogs/Products, Catalogs/Services"));
}

#[test]
fn writes_common_module_text_to_source_layout_when_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "\u{feff}{{1,\r\n{{12,\r\n{{3,\r\n{{1,0,{uuid}}},\"TestModule\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let text = b"Procedure Run()\r\nEndProcedure\r\n";
    let body = pack_module_blob_bytes(text, None, None).unwrap().blob;
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, false).unwrap();

    assert_eq!(dumped.module_text_rows, 1);
    let expected = PathBuf::from("CommonModules")
        .join("TestModule")
        .join("Ext")
        .join("Module.bsl");
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.module_text_path.as_deref(),
        Some("CommonModules/TestModule/Ext/Module.bsl")
    );
    assert_eq!(fs::read(root.join(expected)).unwrap(), text);
}

#[test]
fn writes_binary_common_module_body_to_source_layout() {
    let protected_with_text = deflate_for_test(&v8_container_for_test(
        1,
        &[
            ("image", b"compiled-image".as_slice()),
            ("info", b"info"),
            ("text", &[0xd2, 0xc6, 0x98, 0xff]),
        ],
    ));
    for body in [binary_module_blob_for_test(1), protected_with_text] {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-mssql-dump-test-{}",
            uuid::Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(&root).unwrap();
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let metadata = deflate_for_test(
            format!(
                "\u{feff}{{1,\r\n{{12,\r\n{{3,\r\n{{1,0,{uuid}}},\"BinaryModule\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
        let rows = vec![
            ConfigRow {
                file_name: uuid.to_string(),
                part_no: 0,
                data_size: metadata.len() as i64,
                binary_hex: encode_hex_for_test(&metadata),
            },
            ConfigRow {
                file_name: format!("{uuid}.0"),
                part_no: 0,
                data_size: body.len() as i64,
                binary_hex: encode_hex_for_test(&body),
            },
        ];

        let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

        assert_eq!(dumped.module_text_rows, 0);
        assert_eq!(dumped.source_asset_rows, 1);
        assert_eq!(
            fs::read(root.join("CommonModules/BinaryModule/Ext/Module.bin")).unwrap(),
            inflate_raw_deflate(&body).unwrap()
        );
        let body_row = dumped
            .rows
            .iter()
            .find(|row| row.file_name == format!("{uuid}.0"))
            .unwrap();
        assert_eq!(
            body_row.source_asset_path.as_deref(),
            Some("CommonModules/BinaryModule/Ext/Module.bin")
        );
        assert!(body_row.module_text_path.is_none());
    }
}

#[test]
fn writes_binary_data_processor_object_module_body_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{17,835478cc-434a-480c-ad61-99801cd685ed,92b15a50-2234-40c9-af13-3d746d4b870f,\r\n{{0,\r\n{{3,\r\n{{1,0,{uuid}}},\"BinaryProcessor\",{{1,\"en\",\"Binary processor\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},00000000-0000-0000-0000-000000000000,1,0,86df3c66-2c45-49c1-9e7d-5d1892acb646,6ae2f4ed-a57a-49ed-a854-8795bf1e1519,00000000-0000-0000-0000-000000000000,{{0}},{{0}}}},{{0}},{{0}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let body = binary_module_blob_for_test(2);
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 0);
    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(
        fs::read(root.join("DataProcessors/BinaryProcessor/Ext/ObjectModule.bin")).unwrap(),
        inflate_raw_deflate(&body).unwrap()
    );
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("DataProcessors/BinaryProcessor/Ext/ObjectModule.bin")
    );
    assert!(body_row.module_text_path.is_none());
}

#[test]
fn parses_legacy_command_interface_visibility_wrapper_for_source_export() {
    let blob = deflate_for_test(
        b"{7,1,1,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},{{0,{{0,{{\"B\",1}},0}}}},0,0,0,0,0}",
    );

    assert!(parse_command_interface_blob(&blob, &BTreeMap::new(), &BTreeMap::new()).is_some());

    let oversized = deflate_for_test(b"{7,1,100001,0,0,0,0,0}");
    assert!(parse_command_interface_blob(&oversized, &BTreeMap::new(), &BTreeMap::new()).is_none());

    let oversized_command_reference = deflate_for_test(
        b"{7,1,1,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,unexpected},{{0,{{0,{{\"B\",1}},0}}}},0,0,0,0,0}",
    );
    assert!(
        parse_command_interface_blob(
            &oversized_command_reference,
            &BTreeMap::new(),
            &BTreeMap::new()
        )
        .is_none()
    );

    assert!(split_1c_braced_fields_bounded("{7,0,0}", 0, 2).is_none());

    let nil_group = deflate_for_test(
        b"{7,0,1,1,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},00000000-0000-0000-0000-000000000000,1,1,1,00000000-0000-0000-0000-000000000000,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},0,0,0}",
    );
    let parsed =
        parse_command_interface_blob(&nil_group, &BTreeMap::new(), &BTreeMap::new()).unwrap();
    let xml = format_command_interface_xml(&parsed);
    assert_eq!(
        xml.matches("<CommandGroup>00000000-0000-0000-0000-000000000000</CommandGroup>")
            .count(),
        2
    );
    assert!(xml.contains("<CommandsPlacement>"));
    assert!(xml.contains("<CommandsOrder>"));
}

#[test]
fn writes_configuration_module_text_to_source_layout_without_metadata_row() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let ordinary_text = b"Procedure OnStart()\r\nEndProcedure\r\n";
    let external_text = b"Procedure OnConnect()\r\nEndProcedure\r\n";
    let managed_text = b"Procedure BeforeStart()\r\nEndProcedure\r\n";
    let session_text = b"Procedure SetSessionParameters(Names)\r\nEndProcedure\r\n";
    let ordinary_body = pack_module_blob_bytes(ordinary_text, None, None)
        .unwrap()
        .blob;
    let external_body = pack_module_blob_bytes(external_text, None, None)
        .unwrap()
        .blob;
    let managed_body = pack_module_blob_bytes(managed_text, None, None)
        .unwrap()
        .blob;
    let session_body = pack_module_blob_bytes(session_text, None, None)
        .unwrap()
        .blob;
    let png = b"\x89PNG\r\n\x1a\n";
    let splash_blob = deflate_for_test(b"{1,{0,0,-1,-1},{{#base64:iVBORw0KGgo=}}}");
    let parent_configurations = b"\xEF\xBB\xBF{6,1,1,\"parent-cf\"}".to_vec();
    let parent_blob = deflate_for_test(&parent_configurations);
    let home_page_work_area = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<HomePageWorkArea xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<WorkingAreaTemplate>TwoColumnsVariableWidth</WorkingAreaTemplate>\r\n\
\t<LeftColumn>\r\n\
\t\t<Item>\r\n\
\t\t\t<Form>bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb</Form>\r\n\
\t\t\t<Height>10</Height>\r\n\
\t\t\t<Visibility>\r\n\
\t\t\t\t<xr:Common>true</xr:Common>\r\n\
\t\t\t</Visibility>\r\n\
\t\t</Item>\r\n\
\t</LeftColumn>\r\n\
\t<RightColumn/>\r\n\
</HomePageWorkArea>"
            .as_bytes()
            .to_vec();
    let home_page_work_area_blob = deflate_for_test(
        b"{1,2,1,{0,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},10,{0,{0,{\"B\",1},0}}},0}",
    );
    let mobile_signature = b"\xEF\xBB\xBF{2,\"\",\"\",{0},0}".to_vec();
    let mobile_signature_blob = deflate_for_test(&mobile_signature);
    let main_section_command_interface = deflate_for_test(
        b"{7,1,1,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},{{0,{{0,{{\"B\",1}},0}}}},0,0,0,0,0}",
    );
    let command_interface = deflate_for_test(
        b"{7,1,1,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},{{0,{{0,{{\"B\",1}},0}}}},0,0,0,0,0}",
    );
    let client_application_interface = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ClientApplicationInterface xmlns=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"InterfaceLayouter\">\r\n\
\t<top>\r\n\
\t\t<group id=\"bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb\">\r\n\
\t\t\t<group>\r\n\
\t\t\t\t<panel id=\"dddddddd-dddd-4ddd-bddd-dddddddddddd\">\r\n\
\t\t\t\t\t<uuid>eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee</uuid>\r\n\
\t\t\t\t</panel>\r\n\
\t\t\t</group>\r\n\
\t\t</group>\r\n\
\t</top>\r\n\
\t<panelDef id=\"eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee\"/>\r\n\
</ClientApplicationInterface>"
            .as_bytes()
            .to_vec();
    let client_application_interface_blob = deflate_for_test(
            b"{1,{0,1,{0,1,aaaaaaaa-aaaa-4aaa-baaa-aaaaaaaaaaaa,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,0,{0,1,cccccccc-cccc-4ccc-bccc-cccccccccccc,{0,dddddddd-dddd-4ddd-bddd-dddddddddddd,eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee,2,0}}}}},{0,2,{0,0}},{0,3,{0,0}},{0,4,{0,0}},1,{eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee,0},0}",
        );
    let main_picture_blob = deflate_for_test(b"{1,{0,0,-1,-1},{{#base64:iVBORw0KGgo=}}}");
    let standalone_configuration_content = b"\xEF\xBB\xBF<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<StandaloneContent xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n</StandaloneContent>\r\n".to_vec();
    let standalone_configuration_content_blob = deflate_for_test(b"\xEF\xBB\xBF{2,0}");
    let rows = vec![
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: ordinary_body.len() as i64,
            binary_hex: encode_hex_for_test(&ordinary_body),
        },
        ConfigRow {
            file_name: format!("{uuid}.2"),
            part_no: 0,
            data_size: splash_blob.len() as i64,
            binary_hex: encode_hex_for_test(&splash_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.4"),
            part_no: 0,
            data_size: parent_blob.len() as i64,
            binary_hex: encode_hex_for_test(&parent_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.8"),
            part_no: 0,
            data_size: home_page_work_area_blob.len() as i64,
            binary_hex: encode_hex_for_test(&home_page_work_area_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.5"),
            part_no: 0,
            data_size: external_body.len() as i64,
            binary_hex: encode_hex_for_test(&external_body),
        },
        ConfigRow {
            file_name: format!("{uuid}.6"),
            part_no: 0,
            data_size: managed_body.len() as i64,
            binary_hex: encode_hex_for_test(&managed_body),
        },
        ConfigRow {
            file_name: format!("{uuid}.7"),
            part_no: 0,
            data_size: session_body.len() as i64,
            binary_hex: encode_hex_for_test(&session_body),
        },
        ConfigRow {
            file_name: format!("{uuid}.10"),
            part_no: 0,
            data_size: mobile_signature_blob.len() as i64,
            binary_hex: encode_hex_for_test(&mobile_signature_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.9"),
            part_no: 0,
            data_size: main_section_command_interface.len() as i64,
            binary_hex: encode_hex_for_test(&main_section_command_interface),
        },
        ConfigRow {
            file_name: format!("{uuid}.a"),
            part_no: 0,
            data_size: command_interface.len() as i64,
            binary_hex: encode_hex_for_test(&command_interface),
        },
        ConfigRow {
            file_name: format!("{uuid}.b"),
            part_no: 0,
            data_size: client_application_interface_blob.len() as i64,
            binary_hex: encode_hex_for_test(&client_application_interface_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.c"),
            part_no: 0,
            data_size: main_picture_blob.len() as i64,
            binary_hex: encode_hex_for_test(&main_picture_blob),
        },
        ConfigRow {
            file_name: format!("{uuid}.f"),
            part_no: 0,
            data_size: standalone_configuration_content_blob.len() as i64,
            binary_hex: encode_hex_for_test(&standalone_configuration_content_blob),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, false).unwrap();

    assert_eq!(dumped.module_text_rows, 4);
    assert_eq!(dumped.source_asset_rows, 9);
    assert_eq!(
        fs::read(root.join("Ext/OrdinaryApplicationModule.bsl")).unwrap(),
        ordinary_text
    );
    assert_eq!(
        fs::read(root.join("Ext/ExternalConnectionModule.bsl")).unwrap(),
        external_text
    );
    assert_eq!(
        fs::read(root.join("Ext/ManagedApplicationModule.bsl")).unwrap(),
        managed_text
    );
    assert_eq!(
        fs::read(root.join("Ext/SessionModule.bsl")).unwrap(),
        session_text
    );
    assert_eq!(fs::read(root.join("Ext/Splash/Picture.png")).unwrap(), png);
    assert_eq!(
        fs::read(root.join("Ext/MainSectionPicture/Picture.png")).unwrap(),
        png
    );
    assert_eq!(
        fs::read(root.join("Ext/ParentConfigurations.bin")).unwrap(),
        parent_configurations
    );
    assert_eq!(
        fs::read(root.join("Ext/HomePageWorkArea.xml")).unwrap(),
        home_page_work_area
    );
    assert_eq!(
        fs::read(root.join("Ext/MobileClientSignature.bin")).unwrap(),
        mobile_signature
    );
    assert_eq!(
        fs::read(root.join("Ext/ClientApplicationInterface.xml")).unwrap(),
        client_application_interface
    );
    assert_eq!(
        fs::read(root.join("Ext/StandaloneConfigurationContent.bin")).unwrap(),
        standalone_configuration_content
    );
    let main_section_xml =
        fs::read_to_string(root.join("Ext/MainSectionCommandInterface.xml")).unwrap();
    assert!(main_section_xml.contains("<CommandInterface"));
    assert!(
        main_section_xml.contains(r#"<Command name="0:bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">"#)
    );
    let command_interface_xml = fs::read_to_string(root.join("Ext/CommandInterface.xml")).unwrap();
    assert!(command_interface_xml.contains("<CommandInterface"));
    assert!(
        command_interface_xml
            .contains(r#"<Command name="0:bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">"#)
    );
    assert!(
        fs::read_to_string(root.join("Ext/Splash.xml"))
            .unwrap()
            .contains("<xr:Abs>Picture.png</xr:Abs>")
    );

    let splash_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.2"))
        .unwrap();
    let parent_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.4"))
        .unwrap();
    let home_page_work_area_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.8"))
        .unwrap();
    let main_picture_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.c"))
        .unwrap();
    let mobile_signature_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.10"))
        .unwrap();
    let main_section_interface_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.9"))
        .unwrap();
    let command_interface_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.a"))
        .unwrap();
    let client_application_interface_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.b"))
        .unwrap();
    let standalone_configuration_content_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.f"))
        .unwrap();
    assert_eq!(
        splash_row.source_asset_path.as_deref(),
        Some("Ext/Splash.xml")
    );
    assert_eq!(
        parent_row.source_asset_path.as_deref(),
        Some("Ext/ParentConfigurations.bin")
    );
    assert_eq!(
        home_page_work_area_row.source_asset_path.as_deref(),
        Some("Ext/HomePageWorkArea.xml")
    );
    assert_eq!(
        main_picture_row.source_asset_path.as_deref(),
        Some("Ext/MainSectionPicture.xml")
    );
    assert_eq!(
        mobile_signature_row.source_asset_path.as_deref(),
        Some("Ext/MobileClientSignature.bin")
    );
    assert_eq!(
        main_section_interface_row.source_asset_path.as_deref(),
        Some("Ext/MainSectionCommandInterface.xml")
    );
    assert_eq!(
        command_interface_row.source_asset_path.as_deref(),
        Some("Ext/CommandInterface.xml")
    );
    assert_eq!(
        client_application_interface_row
            .source_asset_path
            .as_deref(),
        Some("Ext/ClientApplicationInterface.xml")
    );
    assert_eq!(
        standalone_configuration_content_row
            .source_asset_path
            .as_deref(),
        Some("Ext/StandaloneConfigurationContent.bin")
    );
}

#[test]
fn maps_selected_configuration_ext_headers_without_module_group() {
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rows = ["8", "9", "a", "b"]
        .into_iter()
        .map(|suffix| ConfigRow {
            file_name: format!("{uuid}.{suffix}"),
            part_no: 0,
            data_size: 1,
            binary_hex: String::new(),
        })
        .collect::<Vec<_>>();

    let paths = source_asset_paths_with_indexes(
        &rows,
        &eds_export::SourceRows::new(&[], None),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );

    assert_eq!(
        paths
            .get(&format!("{uuid}.8"))
            .map(|asset| asset.primary_path.to_string_lossy().replace('\\', "/"))
            .as_deref(),
        Some("Ext/HomePageWorkArea.xml")
    );
    assert_eq!(
        paths
            .get(&format!("{uuid}.9"))
            .map(|asset| asset.primary_path.to_string_lossy().replace('\\', "/"))
            .as_deref(),
        Some("Ext/MainSectionCommandInterface.xml")
    );
    assert_eq!(
        paths
            .get(&format!("{uuid}.a"))
            .map(|asset| asset.primary_path.to_string_lossy().replace('\\', "/"))
            .as_deref(),
        Some("Ext/CommandInterface.xml")
    );
    assert_eq!(
        paths
            .get(&format!("{uuid}.b"))
            .map(|asset| asset.primary_path.to_string_lossy().replace('\\', "/"))
            .as_deref(),
        Some("Ext/ClientApplicationInterface.xml")
    );
}

#[test]
fn does_not_treat_orphan_picture_suffix_as_configuration_splash() {
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rows = [ConfigRow {
        file_name: format!("{uuid}.2"),
        part_no: 0,
        data_size: 1,
        binary_hex: String::new(),
    }];

    let paths = source_asset_paths_with_indexes(
        &rows,
        &eds_export::SourceRows::new(&[], None),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );

    assert!(!paths.contains_key(&format!("{uuid}.2")));
}

/// ERP УХ: three storage rows claim `Ext/ParentConfigurations.bin` -- the
/// configuration root's plain `.4` row and one alias per superseded online
/// update generation, because an alias keeps the root's own uuid. Only the
/// plain row is the current configuration: verified 2026-09-21 by inflating
/// all three (plain -> 16 bytes `{6,0,0,0,1,0}`, each alias -> 4 013 769
/// bytes carrying an unrelated `2.0.9.x` support chain) and by re-running
/// native `ibcmd`, which writes the plain row's 16 bytes byte-for-byte.
///
/// Two things must hold together, which is why one test pins both: the
/// aliases are dropped, *and* dropping them leaves a single claimant so the
/// collision rule does not withhold the file. Publishing an alias, or
/// refusing the path, both regress a file this export currently gets right.
#[test]
fn publishes_the_plain_row_when_superseded_generations_claim_its_path() {
    const ROOT: &str = "74cb37ec-41ca-4785-9d1e-9e13f1f4d2db";
    const OLD: &str = "15bcc426-54ca-410a-9543-768987b832ac";
    const NEW: &str = "17894f1a-0404-4132-9792-15816a396671";

    let rows = [
        format!("{ROOT}.4"),
        format!("{ROOT}_dynupdate_{OLD}.4"),
        format!("{ROOT}_dynupdate_{NEW}.4"),
    ]
    .into_iter()
    .map(|file_name| ConfigRow {
        file_name,
        part_no: 0,
        data_size: 1,
        binary_hex: String::new(),
    })
    .collect::<Vec<_>>();

    let paths = source_asset_paths_with_indexes(
        &rows,
        &eds_export::SourceRows::new(&[], None),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );

    assert_eq!(
        paths
            .get(&format!("{ROOT}.4"))
            .map(|asset| asset.primary_path.to_string_lossy().replace('\\', "/"))
            .as_deref(),
        Some("Ext/ParentConfigurations.bin"),
        "the plain row is the active configuration and must be published"
    );
    assert!(
        !paths.contains_key(&format!("{ROOT}_dynupdate_{OLD}.4")),
        "a superseded generation's alias is a previous configuration, not a claimant"
    );
    assert!(
        !paths.contains_key(&format!("{ROOT}_dynupdate_{NEW}.4")),
        "a superseded generation's alias is a previous configuration, not a claimant"
    );

    assert!(
        colliding_source_asset_paths(&paths, &BTreeMap::new()).is_empty(),
        "one claimant remains, so the collision rule must not withhold the file"
    );
}

#[test]
fn extracts_home_page_work_area_with_form_references() {
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let body = deflate_for_test(
        format!("{{1,2,1,{{0,{{0,{form_uuid}}},10,{{0,{{0,{{\"B\",1}},0}}}}}},0}}").as_bytes(),
    );
    let form_refs = BTreeMap::from([(
        form_uuid.to_string(),
        FormSourceReference {
            relative_path: PathBuf::from("Catalogs/Products/Forms/ListForm.xml"),
            kind: "Form",
        },
    )]);

    let work_area = parse_home_page_work_area_blob(&body, &form_refs, &BTreeMap::new()).unwrap();
    let xml = format_home_page_work_area_xml(&work_area, InfobaseConfigSourceVersion::V2_20);

    assert!(xml.contains("<WorkingAreaTemplate>TwoColumnsVariableWidth</WorkingAreaTemplate>"));
    assert!(xml.contains("<Form>Catalog.Products.Form.ListForm</Form>"));
    assert!(xml.contains("<Height>10</Height>"));
    assert!(xml.contains("<xr:Common>true</xr:Common>"));
}

#[test]
fn extracts_client_application_interface_layout() {
    let body = deflate_for_test(
            b"{1,{0,1,{0,1,aaaaaaaa-aaaa-4aaa-baaa-aaaaaaaaaaaa,{0,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,0,{0,1,cccccccc-cccc-4ccc-bccc-cccccccccccc,{0,dddddddd-dddd-4ddd-bddd-dddddddddddd,eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee,2,1}}}}},{0,2,{0,0}},{0,3,{0,0}},{0,4,{0,0}},1,{eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee,0},0}",
        );

    let interface = parse_client_application_interface_blob(&body).unwrap();
    let xml = format_client_application_interface_xml(&interface);

    assert!(xml.contains("<top>"));
    assert!(xml.contains("<group id=\"bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb\">"));
    assert!(xml.contains("<panel id=\"dddddddd-dddd-4ddd-bddd-dddddddddddd\">"));
    assert!(xml.contains("<uuid>eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee</uuid>"));
    assert!(xml.contains("<panelDef id=\"eeeeeeee-eeee-4eee-beee-eeeeeeeeeeee\"/>"));
    assert!(xml.contains("<height>1</height>"));
    assert!(!xml.contains("<left>"));
}

#[test]
fn extracts_platform_8_3_27_direct_client_application_interface_panels() {
    let body = deflate_for_test(
        b"\xEF\xBB\xBF{1,{0,1,{0,1,8b252cb5-d895-4c40-8ccb-581ce795fb80,{0,00000000-0000-0000-0000-000000000009,cbab57f2-a0f3-4f0a-89ea-4cb19570ab75,2,0}}},{0,2,{0,0}},{0,3,{0,1,8b252cb5-d895-4c40-8ccb-581ce795fb80,{0,00000000-0000-0000-0000-00000000000a,b553047f-c9aa-4157-978d-448ecad24248,2,0}}},{0,4,{0,0}},2,{b553047f-c9aa-4157-978d-448ecad24248,0},2,{13322b22-3960-4d68-93a6-fe2dd7f28ca3,0},2,{c933ac92-92cd-459d-81cc-e0c8a83ced99,0},2,{cbab57f2-a0f3-4f0a-89ea-4cb19570ab75,0},2,{b2735bd3-d822-4430-ba59-c9e869693b24,0},0}",
    );

    let interface = parse_client_application_interface_blob(&body).unwrap();
    let xml = format_client_application_interface_xml(&interface);

    assert_eq!(
        xml,
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ClientApplicationInterface xmlns=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"InterfaceLayouter\">\r\n\
\t<top>\r\n\
\t\t<panel id=\"00000000-0000-0000-0000-000000000009\">\r\n\
\t\t\t<uuid>cbab57f2-a0f3-4f0a-89ea-4cb19570ab75</uuid>\r\n\
\t\t</panel>\r\n\
\t</top>\r\n\
\t<left>\r\n\
\t\t<panel id=\"00000000-0000-0000-0000-00000000000a\">\r\n\
\t\t\t<uuid>b553047f-c9aa-4157-978d-448ecad24248</uuid>\r\n\
\t\t</panel>\r\n\
\t</left>\r\n\
\t<panelDef id=\"b553047f-c9aa-4157-978d-448ecad24248\"/>\r\n\
\t<panelDef id=\"13322b22-3960-4d68-93a6-fe2dd7f28ca3\"/>\r\n\
\t<panelDef id=\"c933ac92-92cd-459d-81cc-e0c8a83ced99\"/>\r\n\
\t<panelDef id=\"cbab57f2-a0f3-4f0a-89ea-4cb19570ab75\"/>\r\n\
\t<panelDef id=\"b2735bd3-d822-4430-ba59-c9e869693b24\"/>\r\n\
</ClientApplicationInterface>"
    );
}

#[test]
fn extracts_command_interface_subsystems_order() {
    let first_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let body =
        deflate_for_test(format!("{{7,0,0,0,1,2,{first_uuid},{second_uuid},0,0}}").as_bytes());
    let metadata_refs = BTreeMap::from([
        (
            first_uuid.to_string(),
            MetadataCommandReference {
                kind: "Subsystem".to_string(),
                name: "Sales".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            second_uuid.to_string(),
            MetadataCommandReference {
                kind: "Subsystem".to_string(),
                name: "Purchases".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
    ]);

    let command_interface =
        parse_command_interface_blob(&body, &BTreeMap::new(), &metadata_refs).unwrap();
    let xml = format_command_interface_xml(&command_interface);

    assert!(xml.contains("<SubsystemsOrder>"));
    assert!(xml.contains("<Subsystem>Subsystem.Sales</Subsystem>"));
    assert!(xml.contains("<Subsystem>Subsystem.Purchases</Subsystem>"));
    assert!(!xml.contains("<CommandsVisibility>"));
}

#[test]
fn extracts_command_interface_visibility_placement_order_and_groups() {
    let command_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let group_uuid = "1af6d528-0b86-4fba-ab95-bd7475db03ba";
    let body = deflate_for_test(
            format!(
                "{{7,1,1,{{0,{command_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},1,1,{{0,{command_uuid}}},{group_uuid},1,1,1,{group_uuid},{{0,{command_uuid}}},0,1,1,{group_uuid},0}}"
            )
            .as_bytes(),
        );
    let command_refs = BTreeMap::from([(
        command_uuid.to_string(),
        "CommonCommand.OpenDashboard".to_string(),
    )]);

    let command_interface =
        parse_command_interface_blob(&body, &command_refs, &BTreeMap::new()).unwrap();
    let xml = format_command_interface_xml(&command_interface);

    assert!(xml.contains("<CommandsVisibility>"));
    assert!(xml.contains("<CommandsPlacement>"));
    assert!(xml.contains("<Placement>Manual</Placement>"));
    assert!(xml.contains("<CommandsOrder>"));
    assert!(xml.contains("<GroupsOrder>"));
    assert!(xml.contains("<Group>NavigationPanelImportant</Group>"));
    assert!(xml.find("<CommandsVisibility>").unwrap() < xml.find("<CommandsPlacement>").unwrap());
    assert!(xml.find("<CommandsPlacement>").unwrap() < xml.find("<CommandsOrder>").unwrap());
}

/// A command-visibility atom is adjustable: the common value is followed by a
/// counted list of per-role overrides, and the common value is a real `false`
/// even when an override next to it is `true`.
///
/// Provenance (`manifest.json` in the fixture directory): storage element
/// `86e05022-b8c0-4115-b7db-bc4853c53e50.1` of 1C:Trade Management
/// 11.5.27.75's `1cv8.cf`, packed body sha256
/// `54110a7878d50cca7c5decd9d2b11d6e6ef4e2628853e94763d190e7c0e271fd`; the
/// expectation is the platform's own
/// `Subsystems/CRMИМаркетинг/Ext/CommandInterface.xml` from an
/// `ibcmd config export` capture with 1C:Enterprise 8.3.27.2214, sha256
/// `acf24545f6aaf23e091aae4f563c19f979fd5f5f925e4ac6dca362494f8daadf`.
#[test]
fn platform_subsystem_command_interface_keeps_per_role_visibility() {
    let packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "command-interface-ut-role-visibility/raw-packed.bin.b64"
    )))
    .expect("platform-attested command interface payload");
    let native = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "command-interface-ut-role-visibility/native-command-interface.xml.b64"
    )))
    .expect("platform-attested command interface export");
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "54110a7878d50cca7c5decd9d2b11d6e6ef4e2628853e94763d190e7c0e271fd"
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(&native)),
        "acf24545f6aaf23e091aae4f563c19f979fd5f5f925e4ac6dca362494f8daadf"
    );

    let command_refs = BTreeMap::from([
        (
            "4da477fc-4589-4f1c-b406-b657511d1b71".to_string(),
            "CommonCommand.ПанельОтчетовCRMИМаркетинг".to_string(),
        ),
        (
            "20797666-f9bb-4ac7-913d-3cd76bfdc5da".to_string(),
            "CommonCommand.ДополнительныеОтчетыCRMИМаркетинг".to_string(),
        ),
    ]);
    let metadata_refs = BTreeMap::from([
        (
            "9f082b87-a215-4bc7-9b04-a554322be6cd".to_string(),
            MetadataCommandReference {
                kind: "DocumentJournal".to_string(),
                name: "РеестрТорговыхДокументов".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "d131c610-218f-4a96-a660-8fcb7d3c347a".to_string(),
            MetadataCommandReference {
                kind: "Report".to_string(),
                name: "КонтактнаяИнформация".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "775035d0-dd99-4d68-83bb-d506d93fb18d".to_string(),
            MetadataCommandReference {
                kind: "Role".to_string(),
                name: "ОтчетыМаркетолога".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "39849230-e25f-45c6-8f91-42499144c1ed".to_string(),
            MetadataCommandReference {
                kind: "Role".to_string(),
                name: "ОтчетыРуководителяОтделаПродаж".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "fdb012c9-583a-42af-95da-070e75a58078".to_string(),
            MetadataCommandReference {
                kind: "Role".to_string(),
                name: "ПолныеПрава".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
    ]);

    let command_interface = parse_command_interface_blob(&packed, &command_refs, &metadata_refs)
        .expect("platform-attested command interface body must decode");
    let xml = format_command_interface_xml(&command_interface);

    let native_xml = std::str::from_utf8(&native).expect("native command interface is UTF-8");
    const CLOSE: &str = "\t</CommandsVisibility>\r\n";
    let start = native_xml
        .find("\t<CommandsVisibility>\r\n")
        .expect("native CommandsVisibility section");
    let end = native_xml
        .find(CLOSE)
        .expect("native CommandsVisibility end")
        + CLOSE.len();
    assert!(xml.contains(&native_xml[start..end]), "{xml}");
}

/// `Catalog.ТабличныеЧастиБД` declares `UseStandardCommands=false`, so the
/// platform keeps its command-interface entries as the raw `0:<uuid>` sentinel
/// rather than resolving `Catalog.ТабличныеЧастиБД.StandardCommand.OpenList`
/// (a standard command that does not exist on this target), while a sibling
/// entry for `Catalog.ТипыБазДанных` (`UseStandardCommands=true`) resolves
/// normally. Before the `use_standard_commands` gate on `MetadataCommandReference`,
/// the reader resolved both alike -- wrong for the disabled one.
///
/// Provenance (`manifest.json` in the fixture directory): storage element
/// `27dc282e-77c4-462a-b827-a3616c7f11b4.1` of ERP UH 3.2.12.6's
/// `MDM_Management.cf`, packed body sha256
/// `a094aa5d41a51d21de0e729f7697de723c342fac493dfa9df2f1a80de2496c2f`; the
/// expectation is the platform's own
/// `Subsystems/ИнтеграцияСВнешнимиИсточникамиДанных/Subsystems/ВнешниеИнформационныеБазы/Ext/CommandInterface.xml`
/// from an `ibcmd config export` capture with 1C:Enterprise 8.3.27.2214, sha256
/// `7312e882df239654049d21ae922f9433bc5b9ab375105f905a877b0639613550`.
#[test]
fn platform_command_interface_declines_standard_command_when_use_standard_commands_false() {
    let packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "command-interface-mdm-use-standard-commands-false/raw-packed.bin.b64"
    )))
    .expect("platform-attested command interface payload");
    let native = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "command-interface-mdm-use-standard-commands-false/native-command-interface.xml.b64"
    )))
    .expect("platform-attested command interface export");
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "a094aa5d41a51d21de0e729f7697de723c342fac493dfa9df2f1a80de2496c2f"
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(&native)),
        "7312e882df239654049d21ae922f9433bc5b9ab375105f905a877b0639613550"
    );

    let metadata_refs = BTreeMap::from([
        (
            "04c1ab92-f4fc-40e9-b0d6-a1c57a5a8b47".to_string(),
            MetadataCommandReference {
                kind: "Catalog".to_string(),
                name: "ТабличныеЧастиБД".to_string(),
                use_standard_commands: false,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "858c9634-d409-4b3c-940a-1597db774e56".to_string(),
            MetadataCommandReference {
                kind: "Catalog".to_string(),
                name: "ТипыБазДанных".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
        (
            "c92b8991-fc53-416b-8505-f0493559e7fd".to_string(),
            MetadataCommandReference {
                kind: "Catalog".to_string(),
                name: "ВнешниеИнформационныеБазы".to_string(),
                use_standard_commands: true,
                based_on_declared: None,
                owners_declared: None,
                recorder_subordinate: None,
            },
        ),
    ]);

    let command_interface = parse_command_interface_blob(&packed, &BTreeMap::new(), &metadata_refs)
        .expect("platform-attested command interface body must decode");
    let xml = format_command_interface_xml(&command_interface);

    let native_xml = std::str::from_utf8(&native).expect("native command interface is UTF-8");
    for (open, close) in [
        ("\t<CommandsVisibility>\r\n", "\t</CommandsVisibility>\r\n"),
        ("\t<CommandsOrder>\r\n", "\t</CommandsOrder>\r\n"),
    ] {
        let start = native_xml
            .find(open)
            .unwrap_or_else(|| panic!("native {open} section"));
        let end = native_xml
            .find(close)
            .unwrap_or_else(|| panic!("native {open} end"))
            + close.len();
        assert!(xml.contains(&native_xml[start..end]), "{xml}");
    }
    // The disabled catalog's own standard-command name never appears: every
    // occurrence of its uuid stayed the raw sentinel, in both sections.
    assert!(!xml.contains("ТабличныеЧастиБД.StandardCommand"));
    assert_eq!(
        xml.matches("0:04c1ab92-f4fc-40e9-b0d6-a1c57a5a8b47")
            .count(),
        2
    );
}

/// The `use_standard_commands` field the previous test's fixed `metadata_refs`
/// stood in for is itself read off the Catalog's own metadata row, not
/// invented: offset 31 of the owner-graph-normalized fields, the same slot
/// `parse_strict_catalog_properties_from_text` reads for the object's own
/// `<UseStandardCommands>`. Two real ERP UH MDM_Management catalogs, one of
/// each value, prove the extractor and the index built from it agree with
/// what each catalog's own XML says.
///
/// Provenance (`manifest.json` in the fixture directory): metadata-text CF
/// elements `04c1ab92-f4fc-40e9-b0d6-a1c57a5a8b47` (Catalog.ТабличныеЧастиБД)
/// and `858c9634-d409-4b3c-940a-1597db774e56` (Catalog.ТипыБазДанных) of
/// `MDM_Management.cf`.
#[test]
fn metadata_command_reference_index_reads_catalog_use_standard_commands_from_real_rows() {
    let false_packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "catalog-mdm-use-standard-commands/catalog-false-packed.bin.b64"
    )))
    .expect("platform-attested catalog payload");
    let true_packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "catalog-mdm-use-standard-commands/catalog-true-packed.bin.b64"
    )))
    .expect("platform-attested catalog payload");
    assert_eq!(
        format!("{:x}", Sha256::digest(&false_packed)),
        "1e435f2b6941e44316a166b27c5f36a19905de18623951f348aedf2eaf732ebf"
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(&true_packed)),
        "774420280c788c0da678ba3918b64aca5d61619a1e248899dc688ef04d698f1f"
    );

    let false_uuid = "04c1ab92-f4fc-40e9-b0d6-a1c57a5a8b47";
    let true_uuid = "858c9634-d409-4b3c-940a-1597db774e56";
    let rows = vec![
        metadata_text_row_from_blob(false_uuid, &false_packed)
            .expect("Catalog.ТабличныеЧастиБД metadata row must decode"),
        metadata_text_row_from_blob(true_uuid, &true_packed)
            .expect("Catalog.ТипыБазДанных metadata row must decode"),
    ];
    assert_eq!(rows[0].kind.as_deref(), Some("Catalog"));
    assert_eq!(rows[1].kind.as_deref(), Some("Catalog"));

    let index = build_metadata_command_reference_index_from_texts(&rows);
    assert!(!index[false_uuid].use_standard_commands);
    assert!(index[true_uuid].use_standard_commands);
}

/// A business process's `<BasedOn>` is field 15 of its owner record, the slot
/// `parse_business_process_properties_from_text` writes its own
/// `BusinessProcesses/<name>.xml` from. The row is `BusinessProcess.Задание`
/// of the business-process-duty evidence, whose native XML lists three
/// `<BasedOn>` members.
#[test]
fn metadata_command_reference_index_reads_business_process_based_on() {
    let uuid = "dad11c2e-08fc-4a6b-8829-8be6c64c15fc";
    let packed = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/business-process-duty/raw/dad11c2e-08fc-4a6b-8829-8be6c64c15fc.deflate"
    );
    let row = metadata_text_row_from_blob(uuid, packed).expect("the business process row decodes");
    assert_eq!(row.kind.as_deref(), Some("BusinessProcess"));
    let index = build_metadata_command_reference_index_from_texts(&[row]);
    assert_eq!(index[uuid].based_on_declared, Some(3));
}

/// A constant's `<UseStandardCommands>` is slot 7 of its record, the slot its
/// own `Constants/<name>.xml` is written from; the platform keeps the raw
/// `100:<uuid>` sentinel in a command interface when it is `false`. The row is
/// the constant `ИспользоватьКонтрольТарификации` of the БСП demo, whose
/// staged copy on the lab database `ibcmd_rs_04_rcheck_bsp_a` says `false`.
#[test]
fn metadata_command_reference_index_reads_constant_use_standard_commands() {
    let uuid = "eaaa6d15-f212-4a47-ae92-c5398ed6296d";
    let text = |use_standard_commands: &str| {
        format!(
            "{{1,\n{{16,\n{{27,\n{{2,\n{{3,\n{{1,0,{uuid}}},\"ИспользоватьКонтрольТарификации\",\n\
             {{1,\"ru\",\"Использовать контроль тарификации\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\n\
             {{\"Pattern\",\n{{\"B\"}}\n}}\n}},0,\n{{0}},\n{{0}},0,\"\",0,\n{{\"U\"}},\n{{\"U\"}},0,\
             00000000-0000-0000-0000-000000000000,2,0,\n{{5006,0}},\n{{3,0,0}},\n{{0,0}},0,\n{{0}},\n\
             {{\"S\",\"\"}},0,0,0}},133fd53a-4064-41f3-af43-148ba8f74aa2,5e880ab4-4e7b-4f55-9597-80a12e35fa3b,\
             a46eb7e4-579a-46bb-9583-5b652c9746f3,ce80f907-bc5b-4bee-8c9c-d648cc329b8f,1,{use_standard_commands},\n\
             {{0}},\n{{0}},00000000-0000-0000-0000-000000000000,0,0,1459ee59-7ebb-51a0-ac9d-4ca22e26f193,\
             b028c710-d6c8-5f4f-b103-4c9dafeac716,0,0}},0}}"
        )
        .replace('\n', "\r\n")
    };
    for (value, uses_them) in [("1", true), ("0", false)] {
        let packed = deflate_for_test(text(value).as_bytes());
        let row = metadata_text_row_from_blob(uuid, &packed).expect("the constant row decodes");
        assert_eq!(row.kind.as_deref(), Some("Constant"));
        let index = build_metadata_command_reference_index_from_texts(&[row]);
        assert_eq!(index[uuid].use_standard_commands, uses_them);
        let name = command_interface_command_name("100", uuid, &BTreeMap::new(), &index);
        assert_eq!(
            name,
            if uses_them {
                "Constant.ИспользоватьКонтрольТарификации.StandardCommand.Open".to_string()
            } else {
                format!("100:{uuid}")
            }
        );
    }
}

#[test]
fn extracts_standalone_content_used_items() {
    let first_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let body = deflate_for_test(format!("{{2,2,{first_uuid},{second_uuid},0}}").as_bytes());
    let references = StandaloneContentReferences {
        object_refs: BTreeMap::from([
            (first_uuid.to_string(), "Role.ReadOnlyUsers".to_string()),
            (
                second_uuid.to_string(),
                "CommonCommand.OpenAllReports".to_string(),
            ),
        ]),
        storage_record_uuids: BTreeSet::from([first_uuid.to_string(), second_uuid.to_string()]),
    };

    let xml =
        String::from_utf8(extract_standalone_content_xml(&body, &references).unwrap()).unwrap();

    assert!(xml.starts_with("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<StandaloneContent"));
    assert!(xml.contains("<Metadata>Role.ReadOnlyUsers</Metadata>"));
    assert!(xml.contains("<Metadata>CommonCommand.OpenAllReports</Metadata>"));
    assert!(
        xml.find("Role.ReadOnlyUsers").unwrap() < xml.find("CommonCommand.OpenAllReports").unwrap()
    );
}

/// A used-item uuid that owns no storage record at all is dropped, not refused.
///
/// Evidence: ERP УХ 3.3.3.3 lists 5 270 used items, of which the platform
/// writes 5 269; the one it never mentions,
/// `b5cd6fb8-8130-459a-9a23-96f1f1f5e17e`, holds no `Config` row of its own,
/// so nothing in the configuration can name it. A uuid that *does* own a
/// record and still resolves to no reference stays a refusal, because there
/// the export is failing to name something the configuration carries.
#[test]
fn standalone_content_drops_used_items_without_a_storage_record() {
    let first_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let dangling_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let body = deflate_for_test(format!("{{2,2,{first_uuid},{dangling_uuid},0}}").as_bytes());
    let references = StandaloneContentReferences {
        object_refs: BTreeMap::from([(first_uuid.to_string(), "Role.ReadOnlyUsers".to_string())]),
        storage_record_uuids: BTreeSet::from([first_uuid.to_string()]),
    };

    let xml =
        String::from_utf8(extract_standalone_content_xml(&body, &references).unwrap()).unwrap();

    assert!(xml.contains("<Metadata>Role.ReadOnlyUsers</Metadata>"));
    assert!(!xml.contains(dangling_uuid));
}

#[test]
fn standalone_content_refuses_an_unnamed_item_that_owns_a_record() {
    let first_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let unnamed_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let body = deflate_for_test(format!("{{2,2,{first_uuid},{unnamed_uuid},0}}").as_bytes());
    let references = StandaloneContentReferences {
        object_refs: BTreeMap::from([(first_uuid.to_string(), "Role.ReadOnlyUsers".to_string())]),
        storage_record_uuids: BTreeSet::from([first_uuid.to_string(), unnamed_uuid.to_string()]),
    };

    let error = extract_standalone_content_xml(&body, &references)
        .expect_err("an item that owns a record must be named");
    assert!(
        format!("{error:#}").contains(unnamed_uuid),
        "refusal should name the unresolved item: {error:#}"
    );
}

#[test]
fn source_asset_only_dump_resolves_standalone_content_refs() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-standalone-content-source-only-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let configuration_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let role_uuid = "0014cc2a-b5ed-427d-8ac6-116e92aaa9a4";
    let module = pack_module_blob_bytes(b"", None, None).unwrap().blob;
    let parent_configurations = deflate_for_test(b"{6,0}");
    let standalone = deflate_for_test(format!("{{2,1,{role_uuid},0}}").as_bytes());
    let role_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{6,\r\n{{3,\r\n{{1,0,{role_uuid}}},\"TargetMetrics\",{{1,\"en\",\"Target metrics\"}},\"\"}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let row = |file_name: String, data: Vec<u8>| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(&data),
    };
    let rows = vec![
        row(format!("{configuration_uuid}.0"), module.clone()),
        row(format!("{configuration_uuid}.5"), module.clone()),
        row(format!("{configuration_uuid}.6"), module.clone()),
        row(format!("{configuration_uuid}.7"), module),
        row(format!("{configuration_uuid}.4"), parent_configurations),
        row(format!("{configuration_uuid}.f"), standalone),
        row(role_uuid.to_string(), role_metadata),
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, false).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 0);
    assert_eq!(dumped.source_asset_rows, 2);
    let xml = fs::read_to_string(root.join("Ext/StandaloneConfigurationContent.bin")).unwrap();
    assert!(xml.contains("<Metadata>Role.TargetMetrics</Metadata>"));
    assert!(!xml.contains(role_uuid));
    assert!(!root.join("ConfigDumpInfo.xml").exists());
}

#[test]
fn indexes_common_module_object_reference() {
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "\u{feff}{{1,{{12,{{3,{{1,0,{uuid}}},\"StringFunctions\",{{1,\"en\",\"String functions\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},1,1,1,0,0,1,0,0}},0}}"
            )
            .as_bytes(),
        );
    let rows = vec![ConfigRow {
        file_name: uuid.to_string(),
        part_no: 0,
        data_size: metadata.len() as i64,
        binary_hex: encode_hex_for_test(&metadata),
    }];

    let refs = build_metadata_object_reference_index(&rows);

    assert_eq!(
        refs.get(uuid).map(String::as_str),
        Some("CommonModule.StringFunctions")
    );
}

#[test]
fn writes_service_module_text_to_source_layout_when_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let http_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let http_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{2,\"api\",\r\n{{3,\r\n{{1,0,{http_uuid}}},\"Api\",{{1,\"en\",\"API\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},2,20}},0}}"
            )
            .as_bytes(),
        );
    let web_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let web_row = |children: &str| {
        deflate_for_test(
            format!(
                "{{1,\r\n{{4,\"http://example.com\",\r\n{{3,\r\n{{1,0,{web_uuid}}},\"Exchange\",{{1,\"en\",\"Exchange\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\r\n{{0,0}},\"exchange.1cws\",\r\n{{0}},0,20}},{children}}}"
            )
            .as_bytes(),
        )
    };
    let collection = ibcmd_format_schema::web_service::WEB_OPERATIONS_COLLECTION_ID;
    let web_metadata = web_row(&format!("1,{{{collection},0}}"));
    let text = b"Procedure Run()\r\nEndProcedure\r\n";
    let body = pack_module_blob_bytes(text, None, None).unwrap().blob;
    let rows = vec![
        ConfigRow {
            file_name: http_uuid.to_string(),
            part_no: 0,
            data_size: http_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&http_metadata),
        },
        ConfigRow {
            file_name: format!("{http_uuid}.0"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
        ConfigRow {
            file_name: web_uuid.to_string(),
            part_no: 0,
            data_size: web_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&web_metadata),
        },
        ConfigRow {
            file_name: format!("{web_uuid}.0"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let mut broken = rows.clone();
    let malformed = web_row("0");
    broken[2].data_size = malformed.len() as i64;
    broken[2].binary_hex = encode_hex_for_test(&malformed);
    let error = dump_table_rows(&root, "Config", broken, false, true, true)
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("WebService row"));
    assert!(!root.join("HTTPServices/Api/Ext/Module.bsl").exists());
    assert!(!root.join("WebServices/Exchange/Ext/Module.bsl").exists());

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 2);
    assert!(root.join("HTTPServices/Api/Ext/Module.bsl").exists());
    assert!(root.join("WebServices/Exchange/Ext/Module.bsl").exists());
    let http_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{http_uuid}.0"))
        .unwrap();
    let web_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{web_uuid}.0"))
        .unwrap();
    assert_eq!(
        http_row.module_text_path.as_deref(),
        Some("HTTPServices/Api/Ext/Module.bsl")
    );
    assert_eq!(
        web_row.module_text_path.as_deref(),
        Some("WebServices/Exchange/Ext/Module.bsl")
    );
}

#[test]
fn writes_common_command_module_text_to_source_layout_when_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{2,\r\n{{1,\r\n{{2,{uuid},078a6af8-d22c-4248-9c33-7e90075a3d2c}},\r\n{{9,\r\n{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,\r\n{{1,\"en\",\"Open settings\"}},1,\r\n{{0,0,0}},0,\r\n{{1,aabb34e1-98c1-4bd0-bf7f-243f95437b44}},\r\n{{\"Pattern\"}},\r\n{{3,\r\n{{1,0,{uuid}}},\"OpenSettings\",{{1,\"en\",\"Open settings\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let text = b"Procedure Run(CommandParameter)\r\nEndProcedure\r\n";
    let body = pack_module_blob_bytes(text, None, None).unwrap().blob;
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.2"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 1);
    let expected = root.join("CommonCommands/OpenSettings/Ext/CommandModule.bsl");
    assert_eq!(fs::read(expected).unwrap(), text);
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.2"))
        .unwrap();
    assert_eq!(
        body_row.module_text_path.as_deref(),
        Some("CommonCommands/OpenSettings/Ext/CommandModule.bsl")
    );
}

#[test]
fn writes_nested_command_module_text_to_source_layout_when_owner_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let owner_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let command_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{17,835478cc-434a-480c-ad61-99801cd685ed,92b15a50-2234-40c9-af13-3d746d4b870f,\r\n{{0,\r\n{{3,\r\n{{1,0,{owner_uuid}}},\"Scanning\",{{1,\"en\",\"Scanning\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},00000000-0000-0000-0000-000000000000,1,0,86df3c66-2c45-49c1-9e7d-5d1892acb646,6ae2f4ed-a57a-49ed-a854-8795bf1e1519,00000000-0000-0000-0000-000000000000,\r\n{{0}},\r\n{{0}}\r\n}},5,\r\n{{45556acb-826a-4f73-898a-6025fc9536e1,1,\r\n{{\r\n{{0,\r\n{{1,\r\n{{2,{command_uuid},078a6af8-d22c-4248-9c33-7e90075a3d2c}},\r\n{{9,\r\n{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,\r\n{{1,\"en\",\"Scan sheet\"}},1,\r\n{{0,0,0}},0,\r\n{{1,bc80566a-86a5-4e87-acd4-872239385a2e}},\r\n{{\"Pattern\"}},\r\n{{3,\r\n{{1,0,{command_uuid}}},\"ScanSheet\",{{1,\"en\",\"Scan sheet\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\r\n}}\r\n}},0}}\r\n}}\r\n}},\r\n{{d5b0e5ed-256d-401c-9c36-f630cafd8a62,3,0f193c89-b664-448e-bed3-2147430367f7,4c9b2506-75a8-47d3-a5d5-d946088ba14a,36eacaa1-2efd-49c0-82de-2f8972535bf2}},\r\n{{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,0}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let text = b"Procedure Run(CommandParameter)\r\nEndProcedure\r\n";
    let body = pack_module_blob_bytes(text, None, None).unwrap().blob;
    let rows = vec![
        ConfigRow {
            file_name: owner_uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{command_uuid}.2"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 1);
    let expected = root.join("DataProcessors/Scanning/Commands/ScanSheet/Ext/CommandModule.bsl");
    assert_eq!(fs::read(expected).unwrap(), text);
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{command_uuid}.2"))
        .unwrap();
    assert_eq!(
        body_row.module_text_path.as_deref(),
        Some("DataProcessors/Scanning/Commands/ScanSheet/Ext/CommandModule.bsl")
    );
}

#[test]
fn writes_constant_module_text_to_source_layout_when_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{16,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{uuid}}},\"UseFeature\",{{1,\"en\",\"Use feature\"}},\"Feature flag\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}\r\n}},0,\r\n{{0}},\r\n{{1,\"en\",\"Use feature tip\"}},0,\"\",0,\r\n{{\"U\"}},\r\n{{\"U\"}},0,00000000-0000-0000-0000-000000000000,2,0,\r\n{{5006,0}},\r\n{{3,0,0}},\r\n{{0,0}},0,\r\n{{0}},\r\n{{\"S\",\"\"}},0,0,0}},00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,1,1,\r\n{{0}},\r\n{{0}},00000000-0000-0000-0000-000000000000,0,0,00000000-0000-0000-0000-000000000000,00000000-0000-0000-0000-000000000000,0,0}},0\r\n}}"
            )
            .as_bytes(),
        );
    let value_text = b"Procedure BeforeWrite(Value, StandardProcessing)\r\nEndProcedure\r\n";
    let manager_text = b"Procedure SetDefault()\r\nEndProcedure\r\n";
    let value_body = pack_module_blob_bytes(value_text, None, None).unwrap().blob;
    let manager_body = pack_module_blob_bytes(manager_text, None, None)
        .unwrap()
        .blob;
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: value_body.len() as i64,
            binary_hex: encode_hex_for_test(&value_body),
        },
        ConfigRow {
            file_name: format!("{uuid}.1"),
            part_no: 0,
            data_size: manager_body.len() as i64,
            binary_hex: encode_hex_for_test(&manager_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 2);
    assert_eq!(
        fs::read(root.join("Constants/UseFeature/Ext/ValueManagerModule.bsl")).unwrap(),
        value_text
    );
    assert_eq!(
        fs::read(root.join("Constants/UseFeature/Ext/ManagerModule.bsl")).unwrap(),
        manager_text
    );
    let value_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    let manager_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.1"))
        .unwrap();
    assert_eq!(
        value_row.module_text_path.as_deref(),
        Some("Constants/UseFeature/Ext/ValueManagerModule.bsl")
    );
    assert_eq!(
        manager_row.module_text_path.as_deref(),
        Some("Constants/UseFeature/Ext/ManagerModule.bsl")
    );
}

#[test]
fn writes_object_family_module_text_to_source_layout_when_metadata_is_present() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let exchange_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let exchange_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{37,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,\r\n{{0,\r\n{{3,\r\n{{1,0,{exchange_uuid}}},\"Exchange\",{{1,\"en\",\"Exchange\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let register_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let register_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{33,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,55555555-5555-4555-8555-555555555555,66666666-6666-4666-8666-666666666666,77777777-7777-4777-8777-777777777777,88888888-8888-4888-8888-888888888888,99999999-9999-4999-8999-999999999999,aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee,bbbbbbbb-1111-4111-8111-111111111111,cccccccc-2222-4222-8222-222222222222,dddddddd-3333-4333-8333-333333333333,eeeeeeee-4444-4444-8444-444444444444,\r\n{{0,\r\n{{3,\r\n{{1,0,{register_uuid}}},\"Settings\",{{1,\"en\",\"Settings\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let report_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let report_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{19,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,\r\n{{0,\r\n{{3,\r\n{{1,0,{report_uuid}}},\"LateTasks\",{{1,\"en\",\"Late tasks\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let text = b"Procedure Run()\r\nEndProcedure\r\n";
    let body = pack_module_blob_bytes(text, None, None).unwrap().blob;
    let mut rows = Vec::new();
    for (file_name, data) in [
        (catalog_uuid.to_string(), catalog_metadata.clone()),
        (format!("{catalog_uuid}.0"), body.clone()),
        (format!("{catalog_uuid}.3"), body.clone()),
        (exchange_uuid.to_string(), exchange_metadata.clone()),
        (format!("{exchange_uuid}.2"), body.clone()),
        (format!("{exchange_uuid}.3"), body.clone()),
        (register_uuid.to_string(), register_metadata.clone()),
        (format!("{register_uuid}.2"), body.clone()),
        (report_uuid.to_string(), report_metadata.clone()),
        (format!("{report_uuid}.0"), body.clone()),
        (format!("{report_uuid}.2"), body.clone()),
    ] {
        rows.push(ConfigRow {
            file_name,
            part_no: 0,
            data_size: data.len() as i64,
            binary_hex: encode_hex_for_test(&data),
        });
    }

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 7);
    assert!(root.join("Catalogs/Products/Ext/ObjectModule.bsl").exists());
    assert!(
        root.join("Catalogs/Products/Ext/ManagerModule.bsl")
            .exists()
    );
    assert!(
        root.join("ExchangePlans/Exchange/Ext/ObjectModule.bsl")
            .exists()
    );
    assert!(
        root.join("ExchangePlans/Exchange/Ext/ManagerModule.bsl")
            .exists()
    );
    assert!(
        root.join("InformationRegisters/Settings/Ext/ManagerModule.bsl")
            .exists()
    );
    assert!(root.join("Reports/LateTasks/Ext/ObjectModule.bsl").exists());
    assert!(
        root.join("Reports/LateTasks/Ext/ManagerModule.bsl")
            .exists()
    );
}

#[test]
fn extracts_owned_form_refs_from_counted_uuid_blocks() {
    let allowed_refs = BTreeSet::from([
        "1183ecbe-255b-4a2e-a148-17c5249498c1".to_string(),
        "039772b1-a494-4618-b613-8ff21bad9890".to_string(),
        "0074aea8-6dd8-4e09-b6f0-017f96173e87".to_string(),
        "46f7d6c4-a3ac-430c-b540-373bf2239a50".to_string(),
        "60566ede-81fd-4469-b81e-4cc957b4540d".to_string(),
        "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".to_string(),
    ]);
    let refs = owned_form_uuid_values_matching(
        "{1,{0},1183ecbe-255b-4a2e-a148-17c5249498c1,\
             {99999999-9999-4999-8999-999999999999,2,\
             1183ecbe-255b-4a2e-a148-17c5249498c1,\
             039772b1-a494-4618-b613-8ff21bad9890},\
             {13134204-f60b-11d5-a3c7-0050bae0a776,1,\
             0074aea8-6dd8-4e09-b6f0-017f96173e87},\
             {88888888-8888-4888-8888-888888888888,1,\
             46f7d6c4-a3ac-430c-b540-373bf2239a50},\
             {77777777-7777-4777-8777-777777777777,1,\
             60566ede-81fd-4469-b81e-4cc957b4540d},\
             {aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,1,\
             bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}}",
        &allowed_refs,
    )
    .unwrap();

    assert_eq!(refs.len(), 6);
    assert!(refs.contains("1183ecbe-255b-4a2e-a148-17c5249498c1"));
    assert!(refs.contains("039772b1-a494-4618-b613-8ff21bad9890"));
    assert!(refs.contains("0074aea8-6dd8-4e09-b6f0-017f96173e87"));
    assert!(refs.contains("46f7d6c4-a3ac-430c-b540-373bf2239a50"));
    assert!(refs.contains("60566ede-81fd-4469-b81e-4cc957b4540d"));
    assert!(refs.contains("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"));
}

#[test]
fn form_routing_reads_stored_revision_12_in_each_owner_wrapper() {
    use ibcmd_format_schema::basic_form::USE_PURPOSE_CLASS;

    let id = "10000000-0000-4000-8000-000000000641";
    let parent = "10000000-0000-4000-8000-000000000642";
    let forms = owner_metadata_collection_for_test("d5b0e5ed-256d-401c-9c36-f630cafd8a62", &[id]);
    let processor = format!(r#"{{1,{{17,{{1,{{1,0,{parent}}},"Work",{{0}},"",0,0}}}},1,{forms}}}"#);
    let header = format!(r#"{{1,{{0,0,{id}}},"Edit",{{0}},"",0,0}}"#);
    let purposes = format!(r##"{{1,{{"#",{USE_PURPOSE_CLASS},2}}}}"##);
    let record = format!("{{12,{header},0,1,{purposes}}}");
    for body in [
        format!("{{0,{record}}}"),
        format!("{{1,{{0,{record},{{0}}}}}}"),
        format!("{{1,{{0,{record}}},{{0}}}}"),
        format!("{{4,{record},{{0}},{{0}},1}}"),
    ] {
        let text = format!("{{1,{body},0}}");
        let row = metadata_text_row_from_text(id, text.clone()).unwrap();
        assert_eq!(row.text, text);
        assert!(is_form_metadata_text(&row.text, id));
        assert_eq!(
            parse_declared_form_type(&row.text, id),
            Some(DeclaredFormType::Managed)
        );
        let mut rows = vec![row];
        let directory = if body.starts_with("{4,") {
            assert_eq!(rows[0].kind.as_deref(), Some("CommonForm"));
            "CommonForms/Edit"
        } else {
            rows.push(metadata_text_row_from_text(parent, processor.clone()).unwrap());
            "DataProcessors/Work/Forms/Edit"
        };
        let refs = build_complete_form_source_reference_index(&rows);
        assert_eq!(
            refs[id].relative_path,
            Path::new(directory).with_extension("xml")
        );
        let stream = format!("{id}.0");
        let files = BTreeSet::from([stream.as_str()]);
        let assets = form_body_asset_paths(&refs, &files, &declared_form_types(&rows));
        assert_eq!(
            assets[&stream].primary_path,
            Path::new(directory).join("Ext/Form.xml")
        );
    }
}

#[test]
fn form_routing_distinguishes_direct_records_from_other_kinds() {
    use ibcmd_format_schema::basic_form::USE_PURPOSE_CLASS;

    let id = "10000000-0000-4000-8000-000000000643";
    let header = format!(r#"{{1,{{1,0,{id}}},"Edit",{{0}},"",0,0}}"#);
    let purposes = format!(r##"{{1,{{"#",{USE_PURPOSE_CLASS},1}}}}"##);
    let form = |rev, tail: &str| format!("{{1,{{{rev},{header},0,0,{purposes}{tail}}},0}}");
    for (rev, tail) in [(12, ""), (14, ",1"), (15, ",2,1")] {
        let text = form(rev, tail);
        assert!(is_direct_code14_form_metadata_text(&text, id));
        assert_eq!(
            declared_form_type_for_dependency_scan(&text, id).unwrap(),
            Some(DeclaredFormType::Ordinary)
        );
    }
    let short = format!("{{1,{{0,{{14,{header},0,1,{{0}}}}}},0}}");
    assert!(is_form_metadata_text(&short, id));
    assert_eq!(
        parse_declared_form_type(&short, id),
        Some(DeclaredFormType::Managed)
    );
    for invalid in [
        form(14, ""),
        form(14, ",3"),
        form(15, ",0,4"),
        form(12, "").replace(USE_PURPOSE_CLASS, id),
        form(12, "").replace(&purposes, "{1}"),
        form(12, "").replace(&purposes, &purposes.replace(",1}", ",3}")),
        format!("{{1,{{12,{header},0,1,0,0,0,0,0,0}},0}}"),
        format!("{{1,{{7,{{12,{header},0,1,{purposes}}}}},0}}"),
    ] {
        assert!(
            !is_direct_code14_form_metadata_text(&invalid, id),
            "{invalid}"
        );
        assert!(!is_form_metadata_text(&invalid, id), "{invalid}");
    }
}

#[test]
fn recognizes_wrapped_code1_owned_form_metadata() {
    let form_uuid = "72abba2e-e78a-44a5-9879-4944113429eb";
    let text = format!(
        "{{1,\r\n{{1,\r\n{{0,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"Form\",{{1,\"ru\",\"Form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}}\r\n}}\r\n}},0}}\r\n}},0}}"
    );

    assert!(is_form_metadata_text(&text, form_uuid));
    assert_eq!(parse_metadata_object_code(&text), Some(1));
}

#[test]
fn recognizes_direct_code13_form_metadata() {
    let form_uuid = "f0620d5a-e1fe-419f-af37-e0f462f97e8d";
    let text = format!(
        "{{1,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"Form\",{{1,\"ru\",\"Form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}}\r\n}},0}}"
    );

    assert!(is_form_metadata_text(&text, form_uuid));
    assert_eq!(parse_metadata_object_code(&text), Some(13));
}

#[test]
fn does_not_treat_direct_code14_filter_criterion_as_form() {
    let criterion_uuid = "4c9dd3d1-067f-4e9e-8771-dbe1fb357a0b";
    let text = format!(
        "{{1,\r\n{{14,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,\r\n{{2,\r\n{{3,\r\n{{1,0,{criterion_uuid}}},\"RelatedDocuments\",{{1,\"en\",\"Related documents\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\r\n{{\"Pattern\"}}\r\n}}\r\n}},0}}"
    );

    assert!(!is_form_metadata_text(&text, criterion_uuid));
    assert_eq!(parse_metadata_object_code(&text), Some(14));
}

#[test]
fn filter_criterion_owned_forms_resolve_to_owner_paths_not_common_forms_collision() {
    // Regression for the ERP УХ CommonForms/ФормаСписка.xml collision
    // (docs/evidence/output-path-collisions-and-module-text-fallback-20260825.md
    // §2, real uuids 4db7c7f9-d81c-4a93-91b1-3f1eff5c57ae /
    // 475fb3fb-ae3f-4375-a79d-87be89d68830): two distinct FilterCriterion
    // (code 14) owners, each owning a same-named form, must resolve to their
    // own FilterCriteria/<owner>/Forms/<form>.xml -- not collide into one
    // CommonForms/<form>.xml fallback for want of "FilterCriterion" in
    // metadata_kind_can_own_forms (the whitelist keys off
    // metadata_source_for_text's code-14 *kind* token, "FilterCriterion",
    // not the "FilterCriteria" folder name).
    let owner_a_uuid = "11111111-1111-4111-8111-111111111111";
    let owner_b_uuid = "22222222-2222-4222-8222-222222222222";
    let form_a_uuid = "33333333-3333-4333-8333-333333333333";
    let form_b_uuid = "44444444-4444-4444-8444-444444444444";
    let marker = "99999999-9999-4999-8999-999999999999";

    let owner_text = |owner_uuid: &str, owner_name: &str, form_uuid: &str| {
        format!(
            "{{1,\r\n{{14,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,\r\n{{2,\r\n{{3,\r\n{{1,0,{owner_uuid}}},\"{owner_name}\",{{1,\"en\",\"{owner_name} EN\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\r\n{{\"Pattern\"}},\r\n{{{marker},1,{form_uuid}}}\r\n}}\r\n}},0}}"
        )
    };
    let form_text = |form_uuid: &str, form_name: &str| {
        format!(
            "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"{form_name}\",{{1,\"en\",\"{form_name} EN\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
        )
    };

    let rows = vec![
        metadata_text_row_from_text(
            owner_a_uuid,
            owner_text(owner_a_uuid, "TasksByBudgetInstance", form_a_uuid),
        )
        .unwrap(),
        metadata_text_row_from_text(
            owner_b_uuid,
            owner_text(
                owner_b_uuid,
                "AnalyticalSubscriptionDispatchLog",
                form_b_uuid,
            ),
        )
        .unwrap(),
        metadata_text_row_from_text(form_a_uuid, form_text(form_a_uuid, "ФормаСписка")).unwrap(),
        metadata_text_row_from_text(form_b_uuid, form_text(form_b_uuid, "ФормаСписка")).unwrap(),
    ];

    assert_eq!(rows[0].kind.as_deref(), Some("FilterCriterion"));
    assert_eq!(rows[0].folder, Some("FilterCriteria"));
    assert!(metadata_kind_can_own_forms(
        rows[0].kind.as_deref().unwrap()
    ));

    let index = build_complete_form_source_reference_index(&rows);

    // A verified root declaration establishes the zero-owner case only.
    // Unlisted ownerless forms and root-declared forms with subordinate
    // owners must still be reported, including the multiple-owner case.
    let root_forms = BTreeSet::from([form_a_uuid.to_owned()]);
    let ownerless = rows
        .iter()
        .filter(|row| row.file_name == form_a_uuid || row.file_name == form_b_uuid)
        .cloned()
        .collect::<Vec<_>>();
    let diagnostics =
        build_form_owner_resolution_diagnostics_from_texts(&ownerless, Some(&root_forms));
    assert!(!diagnostics.contains_key(&format!("{form_a_uuid}.0")));
    assert!(diagnostics.contains_key(&format!("{form_b_uuid}.0")));
    let contradictory =
        build_form_owner_resolution_diagnostics_from_texts(&rows, Some(&root_forms));
    assert!(contradictory.contains_key(&format!("{form_a_uuid}.0")));
    let mut multiple_owners = rows.clone();
    multiple_owners.push(
        metadata_text_row_from_text(
            owner_b_uuid,
            owner_text(owner_b_uuid, "OtherOwner", form_a_uuid),
        )
        .unwrap(),
    );
    let multiple =
        build_form_owner_resolution_diagnostics_from_texts(&multiple_owners, Some(&root_forms));
    assert!(multiple.contains_key(&format!("{form_a_uuid}.0")));

    let form_a_ref = index.get(form_a_uuid).expect("form A resolved");
    let form_b_ref = index.get(form_b_uuid).expect("form B resolved");

    assert_eq!(form_a_ref.kind, "Form");
    assert_eq!(form_b_ref.kind, "Form");
    assert_eq!(
        form_a_ref.relative_path,
        PathBuf::from("FilterCriteria")
            .join("TasksByBudgetInstance")
            .join("Forms")
            .join("ФормаСписка")
            .with_extension("xml")
    );
    assert_eq!(
        form_b_ref.relative_path,
        PathBuf::from("FilterCriteria")
            .join("AnalyticalSubscriptionDispatchLog")
            .join("Forms")
            .join("ФормаСписка")
            .with_extension("xml")
    );
    assert_ne!(form_a_ref.relative_path, form_b_ref.relative_path);
}

#[test]
fn writes_code4_common_form_to_common_forms_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"SharedCode4\",{{1,\"en\",\"Shared code4\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
            )
            .as_bytes(),
        );
    let form_body = deflate_for_test(b"{4,{0},\"Procedure Run()\r\nEndProcedure\r\n\",{0}}");
    let rows = vec![
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: form_body.len() as i64,
            binary_hex: encode_hex_for_test(&form_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    assert!(root.join("CommonForms/SharedCode4.xml").exists());
    assert!(root.join("CommonForms/SharedCode4/Ext/Form.xml").exists());
    assert!(!root.join("CommonPictures/SharedCode4.xml").exists());
    let common_xml = fs::read_to_string(root.join("CommonForms/SharedCode4.xml")).unwrap();
    assert!(common_xml.contains("<CommonForm uuid=\"aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa\">"));
    let form_xml = fs::read_to_string(root.join("CommonForms/SharedCode4/Ext/Form.xml")).unwrap();
    assert!(form_xml.contains("<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\""));

    let metadata_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == form_uuid)
        .unwrap();
    assert_eq!(
        metadata_row.metadata_xml_path.as_deref(),
        Some("CommonForms/SharedCode4.xml")
    );
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("CommonForms/SharedCode4/Ext/Form.xml")
    );
}

#[test]
fn malformed_form_source_asset_remains_fatal() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"BrokenForm\",{{1,\"en\",\"Broken form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
        )
        .as_bytes(),
    );
    let malformed_body = deflate_for_test(
        b"{4,{malformed-layout},\"Procedure StillParsed()\r\nEndProcedure\r\n\",{0}}",
    );
    let rows = vec![
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: malformed_body.len() as i64,
            binary_hex: encode_hex_for_test(&malformed_body),
        },
    ];

    let error = match dump_table_rows(&root, "Config", rows, false, true, true) {
        Ok(_) => panic!("malformed form source asset unexpectedly succeeded"),
        Err(error) => error,
    };

    assert!(
        format!("{error:#}").contains("failed to parse form body"),
        "{error:#}"
    );
    assert!(!root.join("CommonForms/BrokenForm/Ext/Form.xml").exists());
}

#[test]
fn writes_form_module_text_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}},0,{form_uuid},{{99999999-9999-4999-8999-999999999999,1,{form_uuid}}}}}\r\n}}"
            )
            .as_bytes(),
        );
    let form_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{0,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"ListForm\",{{1,\"en\",\"List form\"}},\"\"}},0,1,{{0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let form_body = deflate_for_test(
        b"{4,{0},\"Procedure Run()\r\n\tMessage(\"\"Hi\"\");\r\nEndProcedure\r\n\",{0}}",
    );
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: form_body.len() as i64,
            binary_hex: encode_hex_for_test(&form_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    assert_eq!(dumped.module_text_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    let module_text =
        fs::read_to_string(root.join("Catalogs/Products/Forms/ListForm/Ext/Form/Module.bsl"))
            .unwrap();
    assert_eq!(
        module_text,
        "\u{feff}Procedure Run()\r\n\tMessage(\"Hi\");\r\nEndProcedure\r\n"
    );
    let form_xml =
        fs::read_to_string(root.join("Catalogs/Products/Forms/ListForm/Ext/Form.xml")).unwrap();
    assert!(form_xml.contains("<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\""));
    assert!(form_xml.contains("version=\"2.20\""));
    assert!(!form_xml.contains("<Events>"));
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.module_text_path.as_deref(),
        Some("Catalogs/Products/Forms/ListForm/Ext/Form/Module.bsl")
    );
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Forms/ListForm/Ext/Form.xml")
    );
}

#[test]
fn keeps_form_module_but_suppresses_opaque_choice_list_asset() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}},0,{form_uuid},{{99999999-9999-4999-8999-999999999999,1,{form_uuid}}}}}\r\n}}"
        )
        .as_bytes(),
    );
    let form_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{0,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"ListForm\",{{1,\"en\",\"List form\"}},\"\"}},0,1,{{0}}\r\n}}\r\n}},0}}"
        )
        .as_bytes(),
    );
    let opaque_radio = r#"{37,{38,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"OpaqueRadio",1,0,{1,0},{1,0},{0},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{8,{9,2}}}"#;
    let opaque_raw = "{9,2}";
    let form_body_text = format!(
        "{{4,{{50,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{opaque_radio}}},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{0}}}}"
    );
    let form_body = deflate_for_test(form_body_text.as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: form_body.len() as i64,
            binary_hex: encode_hex_for_test(&form_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, true, true).unwrap();

    let form_dir = root.join("Catalogs/Products/Forms/ListForm/Ext");
    assert_eq!(dumped.module_text_rows, 1);
    assert_eq!(dumped.source_asset_rows, 0);
    assert_eq!(
        fs::read_to_string(form_dir.join("Form/Module.bsl")).unwrap(),
        "\u{feff}Procedure KeepMe()\r\nEndProcedure\r\n"
    );
    assert!(!form_dir.join("Form.xml").exists());
    assert!(!form_dir.join("Form/Items").exists());

    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.module_text_path.as_deref(),
        Some("Catalogs/Products/Forms/ListForm/Ext/Form/Module.bsl")
    );
    assert_eq!(body_row.source_asset_path, None);

    let report = &dumped.source_assets;
    assert_eq!(report.emitted, 0);
    assert_eq!(report.opaque, 1);
    assert_eq!(report.missing, 0);
    assert_eq!(report.opaque_property_count, 1);
    assert_eq!(
        report.expected,
        report.emitted + report.opaque + report.missing
    );
    assert!(report.ensure_complete(false).is_ok());
    assert!(report.ensure_complete(true).is_err());
    assert_eq!(
        report
            .reasons
            .get("source_asset.form.choice_list.opaque_asset_not_emitted"),
        Some(&1)
    );
    let affected = report.affected_assets.first().unwrap();
    assert_eq!(affected.classification, "opaque_asset_not_emitted");
    assert_eq!(affected.property, "ChoiceList");
    assert_eq!(affected.property_profile, "radio_button_options");
    assert_eq!(affected.property_slot, 1);
    assert_eq!(affected.form_item_id, "38");
    assert_eq!(affected.form_item_tag, "RadioButtonField");
    assert_eq!(affected.raw_length, opaque_raw.len());
    assert_eq!(
        affected.raw_sha256,
        format!("{:x}", Sha256::digest(opaque_raw.as_bytes()))
    );
    let report_json = serde_json::to_string(report).unwrap();
    assert!(!report_json.contains(opaque_raw));
}

#[test]
fn opaque_configuration_keeps_the_inventory_reason_of_its_own_row() {
    let reason = "Configuration.xml not written (header)";
    let entries = vec![
        StorageExportEntryReport::opaque_packed("other", "other", 1, 1, "unrelated"),
        StorageExportEntryReport::opaque_packed("descriptor", "descriptor", 1, 1, reason),
    ];
    let report = StorageImageSourceExportReport {
        output_dir: "output".into(),
        source_version: "2.20".to_owned(),
        files_written: 0,
        configuration_id: Some("descriptor".to_owned()),
        storage: StorageExportReport::from_parts(None, 2, 2, entries),
        source_receipt: None,
    };
    assert_eq!(report.missing_configuration_reason(), Some(reason));
}

#[test]
fn protected_source_receipt_uses_typed_completeness_not_informational_messages() {
    let mut root = StorageExportEntryReport::supported_packed(
        "root",
        "root",
        1,
        1,
        vec!["Configuration.xml".to_owned()],
    );
    root.message = Some("validated identity".to_owned());
    let mut omitted = StorageExportEntryReport::supported_packed(
        "native-omitted",
        "native-omitted",
        1,
        1,
        Vec::new(),
    );
    omitted.message = Some("native omits this source asset".to_owned());
    let mut assets = SourceAssetCompletenessReport {
        native_omitted: 1,
        ..Default::default()
    };
    assets.finish_inventory(SourceAssetCompletenessScope::Full, true, 1);
    let mut report = StorageImageSourceExportReport {
        output_dir: "output".into(),
        source_version: "2.20".to_owned(),
        files_written: 1,
        configuration_id: None,
        storage: StorageExportReport::from_parts(None, 2, 2, vec![root, omitted]),
        source_receipt: Some(StorageImageSourceReceipt {
            paths: BTreeSet::from([PathBuf::from("Configuration.xml")]),
            metadata: RootMetadataInventoryReport {
                scope: RootMetadataInventoryScope::Full,
                candidate_set_complete: true,
                ..Default::default()
            },
            assets,
        }),
    };
    assert_eq!(report.complete_source_paths().unwrap().len(), 1);
    // Keep the legacy JSON contract unchanged, including informative notes.
    assert!(
        serde_json::to_value(&report)
            .unwrap()
            .get("source_receipt")
            .is_none()
    );
    report
        .source_receipt
        .as_mut()
        .unwrap()
        .assets
        .finish_inventory(SourceAssetCompletenessScope::Full, false, 1);
    assert!(report.complete_source_paths().is_err());
}

#[test]
fn opaque_choice_list_does_not_recover_malformed_list_settings_source_asset() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"BrokenListSettings\",{{1,\"en\",\"Broken list settings\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
        )
        .as_bytes(),
    );
    let opaque_radio = r#"{37,{38,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"OpaqueRadio",1,0,{1,0},{1,0},{0},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{8,{9,2}}}"#;
    let dynamic_list_object_id = "11111111-1111-4111-8111-111111111111";
    let malformed_attribute = format!(
        r##"{{9,{{17}},0,"Список",{{1,0}},{{"Pattern",{{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}}}},{{0,{{0,{{"B",1}},0}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0}},{{0,0}},0,0,0,0,{{0,3,"MainTable",{{"#",fc01b5df-97fe-449b-83d4-218a090e681e,{dynamic_list_object_id}}},"AutoSaveUserSettings",{{"B",1}},"ItemsViewMode",{{"S","{}"}}}},{{0,0}}}}"##,
        '\u{1}'
    );
    let form_body = deflate_for_test(
        format!(
            "{{4,{{50,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{opaque_radio}}},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{4,1,{malformed_attribute}}}}}"
        )
        .as_bytes(),
    );
    let rows = vec![
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: form_body.len() as i64,
            binary_hex: encode_hex_for_test(&form_body),
        },
    ];

    let error = match dump_table_rows(&root, "Config", rows, false, true, true) {
        Ok(_) => panic!("malformed ListSettings unexpectedly became recoverable"),
        Err(error) => error,
    };

    assert!(
        format!("{error:#}").contains("was rejected: CanonicalDcs"),
        "{error:#}"
    );
    assert!(
        !root
            .join("CommonForms/BrokenListSettings/Ext/Form.xml")
            .exists()
    );
}

fn common_form_metadata_for_source_asset_diagnostic_test(form_uuid: &str, name: &str) -> Vec<u8> {
    deflate_for_test(
        format!(
            "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"{name}\",{{1,\"en\",\"{name}\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
        )
        .as_bytes(),
    )
}

fn malformed_list_settings_form_body_for_source_asset_diagnostic_test(
    include_opaque_radio: bool,
) -> Vec<u8> {
    let opaque_radio = r#"{37,{38,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"OpaqueRadio",1,0,{1,0},{1,0},{0},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{8,{9,2}}}"#;
    let child_items = if include_opaque_radio {
        format!("{{50,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{opaque_radio}}}")
    } else {
        "{0}".to_owned()
    };
    let dynamic_list_object_id = "11111111-1111-4111-8111-111111111111";
    let malformed_attribute = format!(
        r##"{{9,{{17}},0,"Список",{{1,0}},{{"Pattern",{{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}}}},{{0,{{0,{{"B",1}},0}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0}},{{0,0}},0,0,0,0,{{0,3,"MainTable",{{"#",fc01b5df-97fe-449b-83d4-218a090e681e,{dynamic_list_object_id}}},"AutoSaveUserSettings",{{"B",1}},"ItemsViewMode",{{"S","{}"}}}},{{0,0}}}}"##,
        '\u{1}'
    );
    deflate_for_test(
        format!(
            "{{4,{child_items},\"Procedure KeepMe()\r\nEndProcedure\r\n\",{{4,1,{malformed_attribute}}}}}"
        )
        .as_bytes(),
    )
}

#[test]
fn chart_refusal_names_the_attribute_and_collect_all_keeps_the_diagnostic() {
    let root =
        std::env::temp_dir().join(format!("ibcmd-rs-mssql-dump-test-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(root.join("strict")).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa5";
    let metadata = common_form_metadata_for_source_asset_diagnostic_test(uuid, "BrokenChart");
    let column = r#"{5,2,0,"Label",{1,0},{"Pattern",{"S"}},{0,0},{0,0},{0,0},0}"#;
    let bag = r#"{0,1,"GanttChart",{0}}"#;
    let attribute = format!(
        r##"{{9,{{17}},0,"Schedule",{{1,0}},{{"Pattern",{{"#",3a6e63bf-16aa-42eb-b48c-2fff9670ad2f}}}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},0,0,0,1,{column},{bag},{{0,0}}}}"##
    );
    let body = deflate_for_test(format!(r#"{{4,{{0}},"",{{4,1,{attribute}}}}}"#).as_bytes());
    let rows = || {
        [(uuid.to_owned(), &metadata), (format!("{uuid}.0"), &body)]
            .into_iter()
            .map(|(file_name, data)| ConfigRow {
                file_name,
                part_no: 0,
                data_size: data.len() as i64,
                binary_hex: encode_hex_for_test(data),
            })
            .collect()
    };
    let result = dump_table_rows_with_options(
        &root.join("strict"),
        "Config",
        rows(),
        false,
        false,
        true,
        true,
        InfobaseConfigSourceVersion::V2_20,
    );
    let Err(error) = result else {
        panic!("unreadable chart was published");
    };
    let message = format!("{error:#}");
    for part in [
        "BrokenChart",
        "Schedule",
        "cannot decode the non-empty chart settings",
    ] {
        assert!(message.contains(part), "{message}");
    }
    let dumped =
        dump_table_rows_with_collect_all_source_asset_diagnostics(&root, "Config", rows(), true)
            .unwrap();
    assert!(!root.join("CommonForms/BrokenChart/Ext/Form.xml").exists());
    // The report also carries an entry without a property for the inventory.
    let refused = dumped
        .source_assets
        .affected_assets
        .iter()
        .filter(|entry| entry.family == "form" && !entry.property.is_empty())
        .collect::<Vec<_>>();
    let [entry] = refused.as_slice() else {
        panic!(
            "expected one chart diagnostic, got {:?}",
            dumped.source_assets.affected_assets
        );
    };
    assert_eq!(entry.asset_path, "CommonForms/BrokenChart/Ext/Form.xml");
    assert_eq!(entry.form_item_id, "Schedule");
    assert_eq!(
        entry.property_slot,
        ibcmd_form_schema::InitialFormAttribute::settings_slot(1)
    );
    assert_eq!(entry.property, "Settings");
    assert_eq!(
        entry.parse_error_class.as_deref(),
        Some("unsupported_chart_settings")
    );
    assert_eq!(entry.raw_length, bag.len());
}

#[test]
fn collect_all_records_multiple_diagnosed_rejections_and_writes_later_form() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let first_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa1";
    let second_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa2";
    let valid_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa3";
    let first_metadata =
        common_form_metadata_for_source_asset_diagnostic_test(first_uuid, "BrokenOne");
    let second_metadata =
        common_form_metadata_for_source_asset_diagnostic_test(second_uuid, "BrokenTwo");
    let valid_metadata =
        common_form_metadata_for_source_asset_diagnostic_test(valid_uuid, "ValidAfter");
    let first_body = malformed_list_settings_form_body_for_source_asset_diagnostic_test(true);
    let second_body = malformed_list_settings_form_body_for_source_asset_diagnostic_test(true);
    let valid_body = deflate_for_test(b"{4,{0},\"Procedure Valid()\r\nEndProcedure\r\n\",{0}}");
    let row = |file_name: String, data: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };
    let rows = vec![
        row(first_uuid.to_owned(), &first_metadata),
        row(format!("{first_uuid}.0"), &first_body),
        row(second_uuid.to_owned(), &second_metadata),
        row(format!("{second_uuid}.0"), &second_body),
        row(valid_uuid.to_owned(), &valid_metadata),
        row(format!("{valid_uuid}.0"), &valid_body),
    ];

    let dumped =
        dump_table_rows_with_collect_all_source_asset_diagnostics(&root, "Config", rows, true)
            .unwrap();

    assert!(!root.join("CommonForms/BrokenOne/Ext/Form.xml").exists());
    assert!(!root.join("CommonForms/BrokenTwo/Ext/Form.xml").exists());
    assert!(root.join("CommonForms/ValidAfter/Ext/Form.xml").exists());
    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(dumped.source_assets.schema_version, 2);
    assert_eq!(dumped.source_assets.emitted, 1);
    assert_eq!(dumped.source_assets.opaque, 2);
    assert_eq!(dumped.source_assets.missing, 0);
    assert_eq!(
        dumped
            .source_assets
            .affected_assets
            .iter()
            .filter(|entry| entry.family == "form" && !entry.property.is_empty())
            .count(),
        2
    );
    assert_eq!(dumped.source_assets.diagnostic_clusters.total_clusters, 1);
    assert_eq!(
        dumped.source_assets.diagnostic_clusters.clusters[0].affected_entries,
        2
    );
    assert!(dumped.source_assets.ensure_complete(false).is_ok());
    assert!(dumped.source_assets.ensure_complete(true).is_err());
}

/// Three-document DCS envelope: header version, settings count, one length per
/// stored document, then the primary schema, the settings variants and the
/// terminal document. The primary schema below is well-formed XML that no
/// admitted parser recognizes, which is exactly the classified refusal a
/// diagnostic export must collect instead of aborting on.
fn unadmitted_dcs_schema_template_body_for_test() -> Vec<u8> {
    fn document(body: &str) -> Vec<u8> {
        let mut document = Vec::new();
        document.extend_from_slice("\u{feff}".as_bytes());
        document.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n");
        document.extend_from_slice(body.as_bytes());
        document
    }

    let primary = document(concat!(
        "<SchemaFile xmlns=\"\">\r\n",
        "\t<dataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\">\r\n",
        "\t\t<outsideEveryAdmittedCohort/>\r\n",
        "\t</dataCompositionSchema>\r\n",
        "</SchemaFile>"
    ));
    let settings =
        document("<settings xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\"/>");
    let terminal = document("<AreaTemplate xmlns=\"\"/>");

    let mut plain = Vec::new();
    plain.extend_from_slice(&0_u32.to_le_bytes());
    plain.extend_from_slice(&1_u32.to_le_bytes());
    plain.extend_from_slice(&(primary.len() as u64).to_le_bytes());
    plain.extend_from_slice(&(settings.len() as u64).to_le_bytes());
    plain.extend_from_slice(&primary);
    plain.extend_from_slice(&settings);
    plain.extend_from_slice(&terminal);
    deflate_for_test(&plain)
}

#[test]
fn only_source_side_refusal_classes_are_collected() {
    for class in [
        MetadataSourceFailureClass::Unsupported,
        MetadataSourceFailureClass::Malformed,
        MetadataSourceFailureClass::Unresolved,
        MetadataSourceFailureClass::Ambiguous,
    ] {
        assert!(is_collectible_source_refusal(class), "{class:?}");
    }
    for class in [
        MetadataSourceFailureClass::Invariant,
        MetadataSourceFailureClass::Unknown,
    ] {
        assert!(!is_collectible_source_refusal(class), "{class:?}");
    }
}

#[test]
fn collect_all_records_data_composition_refusal_and_writes_later_form() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaab1";
    let template_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaab2";
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaab3";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[], &[template_uuid])
            .as_bytes(),
    );
    // Template type code 6 is `DataCompositionSchema`, so the asset kind does
    // not depend on sniffing the refused body.
    let template_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{2,6,\r\n{{3,\r\n{{1,0,{template_uuid}}},\"Scheme\",{{1,\"en\",\"Scheme\"}},\"\"}}\r\n,0}}\r\n}}"
        )
        .as_bytes(),
    );
    let template_body = unadmitted_dcs_schema_template_body_for_test();
    let form_metadata =
        common_form_metadata_for_source_asset_diagnostic_test(form_uuid, "ValidAfterTemplate");
    let form_body = deflate_for_test(b"{4,{0},\"Procedure Valid()\r\nEndProcedure\r\n\",{0}}");
    let row = |file_name: String, data: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };
    let rows = vec![
        row(catalog_uuid.to_owned(), &catalog_metadata),
        row(template_uuid.to_owned(), &template_metadata),
        row(format!("{template_uuid}.0"), &template_body),
        row(form_uuid.to_owned(), &form_metadata),
        row(format!("{form_uuid}.0"), &form_body),
    ];

    let dumped =
        dump_table_rows_with_collect_all_source_asset_diagnostics(&root, "Config", rows, true)
            .unwrap();

    assert!(
        !root
            .join("Catalogs/Products/Templates/Scheme/Ext/Template.xml")
            .exists(),
        "a refused template must not be written"
    );
    assert!(
        root.join("CommonForms/ValidAfterTemplate/Ext/Form.xml")
            .exists(),
        "the traversal must continue after a collected refusal"
    );
    assert_eq!(dumped.source_assets.opaque, 1);
    assert_eq!(dumped.source_assets.emitted, 1);
    let entry = dumped
        .source_assets
        .affected_assets
        .iter()
        .find(|entry| entry.family == "dcs")
        .expect("the refusal is recorded under its own family");
    assert!(
        entry.code.starts_with("dcs.template-normalize."),
        "{}",
        entry.code
    );
    assert!(
        ["unsupported", "malformed", "unresolved", "ambiguous"]
            .contains(&entry.classification.as_str()),
        "{}",
        entry.classification
    );
    assert_eq!(
        entry.asset_path,
        "Catalogs/Products/Templates/Scheme/Ext/Template.xml"
    );
    assert_eq!(entry.source_row_id, format!("{template_uuid}.0"));
    assert_eq!(entry.raw_length, template_body.len());
    assert_eq!(entry.raw_sha256.len(), 64);
}

#[test]
fn default_mode_keeps_data_composition_refusal_fatal() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaab4";
    let template_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaab5";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[], &[template_uuid])
            .as_bytes(),
    );
    let template_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{2,6,\r\n{{3,\r\n{{1,0,{template_uuid}}},\"Scheme\",{{1,\"en\",\"Scheme\"}},\"\"}}\r\n,0}}\r\n}}"
        )
        .as_bytes(),
    );
    let template_body = unadmitted_dcs_schema_template_body_for_test();
    let row = |file_name: String, data: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };

    let error = match dump_table_rows(
        &root,
        "Config",
        vec![
            row(catalog_uuid.to_owned(), &catalog_metadata),
            row(template_uuid.to_owned(), &template_metadata),
            row(format!("{template_uuid}.0"), &template_body),
        ],
        false,
        false,
        true,
    ) {
        Ok(_) => panic!("the default mode must fail on a refused template"),
        Err(error) => error,
    };

    assert!(
        format!("{error:#}").contains("data-composition source asset"),
        "{error:#}"
    );
}

#[test]
fn collect_all_keeps_rejection_without_structured_diagnostics_fatal() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaa4";
    let metadata =
        common_form_metadata_for_source_asset_diagnostic_test(form_uuid, "UndiagnosedFailure");
    let body = malformed_list_settings_form_body_for_source_asset_diagnostic_test(false);
    let row = |file_name: String, data: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };

    let error = match dump_table_rows_with_collect_all_source_asset_diagnostics(
        &root,
        "Config",
        vec![
            row(form_uuid.to_owned(), &metadata),
            row(format!("{form_uuid}.0"), &body),
        ],
        true,
    ) {
        Ok(_) => panic!("an undiagnosed writer rejection unexpectedly became recoverable"),
        Err(error) => error,
    };

    assert!(
        format!("{error:#}").contains("was rejected: CanonicalDcs"),
        "{error:#}"
    );
    assert!(
        !root
            .join("CommonForms/UndiagnosedFailure/Ext/Form.xml")
            .exists()
    );
}

#[test]
fn writes_direct_code14_form_to_owned_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let form_uuid = "44444444-4444-4444-8444-444444444441";
    let form_list_marker = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let owner_metadata = deflate_for_test(
        format!(
            "{{1,{{33,{{3,{{1,0,{owner_uuid}}},\"ExecutorTask\",{{1,\"en\",\"Executor task\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0,0,0}},{{{form_list_marker},1,{form_uuid}}}}}"
        )
        .as_bytes(),
    );
    let form_metadata = deflate_for_test(
        format!(
            "{{1,{{14,{{3,{{1,0,{form_uuid}}},\"ChoiceForm\",{{1,\"en\",\"Choice form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},0}}"
        )
        .as_bytes(),
    );
    let form_body = deflate_for_test(
        b"{4,{0},\"Procedure Run()\r\n\tMessage(\"\"Hi\"\");\r\nEndProcedure\r\n\",{0}}",
    );
    let row = |file_name: String, data: &[u8]| ConfigRow {
        file_name,
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };
    let rows = vec![
        row(owner_uuid.to_string(), &owner_metadata),
        row(form_uuid.to_string(), &form_metadata),
        row(format!("{form_uuid}.0"), &form_body),
    ];

    let dumped = dump_table_rows_with_source_version(
        &root,
        "Config",
        rows,
        false,
        true,
        true,
        InfobaseConfigSourceVersion::V2_21,
    )
    .unwrap();

    let source_path = "Tasks/ExecutorTask/Forms/ChoiceForm/Ext/Form.xml";
    let module_path = "Tasks/ExecutorTask/Forms/ChoiceForm/Ext/Form/Module.bsl";
    assert!(root.join(source_path).exists());
    assert!(root.join(module_path).exists());
    assert!(!root.join("FilterCriteria/ChoiceForm.xml").exists());
    assert!(!root.join("FilterCriteria").exists());

    let source_xml = fs::read_to_string(root.join(source_path)).unwrap();
    assert!(source_xml.contains("version=\"2.21\""));

    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.0"))
        .unwrap();
    assert_eq!(body_row.source_asset_path.as_deref(), Some(source_path));
    assert_eq!(body_row.module_text_path.as_deref(), Some(module_path));
}

#[test]
fn skips_zero_length_form_module_text() {
    let form_body = deflate_for_test(b"{4,{0},\"\",{0}}");

    assert!(unpack_form_body_module_text(&form_body).is_none());
}

#[test]
fn writes_whitespace_only_form_module_text() {
    let form_body = deflate_for_test(b"{4,{0},\"\r\n\",{0}}");

    let module_text = unpack_form_body_module_text(&form_body).unwrap();

    assert_eq!(module_text, b"\xEF\xBB\xBF\r\n");
}

#[test]
fn extracts_form_events_to_body_xml() {
    let form_body = deflate_for_test(
            b"{4,{7,{0,\"OnOpen\",\"PriOtkrytii\"},{1,\"ChoiceProcessing\",\"ObrabotkaVybora\"},{2,\"AfterWrite\",\"PosleZapisi\"},{3,\"OnLoadDataFromSettingsAtServer\",\"LoadSettings\"},{4,\"FillCheckProcessingAtServer\",\"FillCheck\"},{5,\"NotAFormEvent\",\"Ignored\"},{6,\"OnClose\",\"\"}},\"\",{0}}",
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Events>"));
    assert!(form_xml.contains(r#"<Event name="OnOpen">PriOtkrytii</Event>"#));
    assert!(form_xml.contains(r#"<Event name="ChoiceProcessing">ObrabotkaVybora</Event>"#));
    assert!(form_xml.contains(r#"<Event name="AfterWrite">PosleZapisi</Event>"#));
    assert!(
        form_xml.contains(r#"<Event name="OnLoadDataFromSettingsAtServer">LoadSettings</Event>"#)
    );
    assert!(form_xml.contains(r#"<Event name="FillCheckProcessingAtServer">FillCheck</Event>"#));
    assert!(!form_xml.contains("NotAFormEvent"));
    assert!(!form_xml.contains(r#"<Event name="OnClose">"#));
}

#[test]
fn extracts_form_uuid_events_and_auto_command_bar_to_body_xml() {
    let unknown_event_uuid = "11111111-2222-4333-8444-555555555555";
    let form_body = deflate_for_test(
            format!(r#"{{4,{{59,{{3,1d632984-de3c-4b4b-ad9f-d69682a10182,"ОбработкаВыбора",3699f6a3-9a2a-4c82-a775-6ff4824a08ca,"ОбработкаОповещения",9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,"ПриСозданииНаСервере",{unknown_event_uuid},"ПослеЗаписиНаСервере",1,0,1d632984-de3c-4b4b-ad9f-d69682a10182,0,1,3699f6a3-9a2a-4c82-a775-6ff4824a08ca,0,1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1}},{{22,{{-1,02023637-7868-4a5f-8576-835a76e0c9ba}},0,0,0,9,"ФормаКоманднаяПанель",{{1,0}}}}}},"",{{0}}}}"#).as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<AutoCommandBar name="ФормаКоманднаяПанель" id="-1"/>"#));
    assert!(form_xml.contains(r#"<Event name="ChoiceProcessing">ОбработкаВыбора</Event>"#));
    assert!(
        form_xml.contains(r#"<Event name="NotificationProcessing">ОбработкаОповещения</Event>"#)
    );
    assert!(form_xml.contains(r#"<Event name="OnCreateAtServer">ПриСозданииНаСервере</Event>"#));
    assert!(form_xml.contains(&format!(
        r#"<Event name="{unknown_event_uuid}">ПослеЗаписиНаСервере</Event>"#
    )));
}

#[test]
fn extracts_form_auto_command_bar_autofill_false() {
    let form_body = deflate_for_test(
            r#"{4,{59,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,{1,2,0,0},0,1,0,0,0,3,3,0}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<AutoCommandBar name="ФормаКоманднаяПанель" id="-1">"#));
    assert!(form_xml.contains("<HorizontalAlign>Right</HorizontalAlign>"));
    assert!(form_xml.contains("<Autofill>false</Autofill>"));
}

#[test]
fn extracts_form_top_level_title_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,2,{"ru","Сохранение настройки"},{"en","Save settings"}},0,0,1,1,1,0,1,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Title>"));
    assert!(form_xml.contains("<v8:lang>ru</v8:lang>"));
    assert!(form_xml.contains("<v8:content>Сохранение настройки</v8:content>"));
    assert!(form_xml.contains("<v8:lang>en</v8:lang>"));
    assert!(form_xml.contains("<v8:content>Save settings</v8:content>"));
}

#[test]
fn extracts_form_top_level_properties_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,2,80,30,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},1,1,0,0,1,0,3,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Width>80</Width>"));
    assert!(form_xml.contains("<Height>30</Height>"));
    assert!(form_xml.contains("<WindowOpeningMode>LockWholeInterface</WindowOpeningMode>"));
    assert!(form_xml.contains("<AutoTitle>false</AutoTitle>"));
    assert!(form_xml.contains("<Group>Horizontal</Group>"));
    assert!(form_xml.contains("<CommandBarLocation>Bottom</CommandBarLocation>"));
    assert!(!form_xml.contains("<ShowCommandBar>"));
}

#[test]
fn extracts_form_lock_owner_window_opening_mode_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,80,30,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},1,1,0,0,1,0,3,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<WindowOpeningMode>LockOwnerWindow</WindowOpeningMode>"));
}

#[test]
fn omits_form_default_window_opening_mode_from_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,80,30,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Width>80</Width>"));
    assert!(form_xml.contains("<Height>30</Height>"));
    assert!(!form_xml.contains("<WindowOpeningMode>"));
}

#[test]
fn extracts_form_enter_key_behavior_default_button_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,0,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<EnterKeyBehavior>DefaultButton</EnterKeyBehavior>"));
}

#[test]
fn extracts_form_save_window_settings_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"MainGroup",{1,0}},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{59,0},0,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<SaveWindowSettings>false</SaveWindowSettings>"));
}

#[test]
fn extracts_form_show_close_button_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"MainGroup",{1,0}},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,0,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ShowCloseButton>false</ShowCloseButton>"));
}

#[test]
fn extracts_form_show_title_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"MainGroup",{1,0}},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,0,1,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ShowTitle>false</ShowTitle>"));
    assert!(!form_xml.contains("<ShowCloseButton>false</ShowCloseButton>"));
}

#[test]
fn extracts_form_auto_fill_check_false_to_body_xml() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,2,24,{"B",0},0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,0}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoFillCheck>false</AutoFillCheck>"));
}

#[test]
fn extracts_form_horizontal_align_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"MainGroup",{1,0}},"","",0,1,"",0,0,0,0,0,0,2,3,0,0,0,100,1,1,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<HorizontalAlign>Right</HorizontalAlign>"));
}

#[test]
fn extracts_form_scaling_mode_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"MainGroup",{1,0}},"","",0,1,"",0,2,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ScalingMode>Compact</ScalingMode>"));
}

#[test]
fn extracts_form_scaling_mode_when_root_child_item_is_pages() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,cd5394d0-7dda-4b56-8927-93ccbe967a01,{22,{31,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,3,"ГруппаСтраницы",{1,0}},"","",0,1,"",0,2,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,1,0,2,0,0,0,2,0},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ScalingMode>Compact</ScalingMode>"));
}

/// The `{59,...}` roots above are platform 8.5 roots: 8.5 keeps every member
/// of the 8.3.27 root where 8.3.27 puts it, relabels the root and its trailer
/// tuple `59` and appends twelve members to the trailer. The source export
/// reads such a body through its 8.3.27 down-conversion (`layout_8_5_1`), and so
/// does `extract_form_body_xml`; read straight, a `59` root has no trailer the
/// 8.3.27 codec accepts and every trailer property goes missing. These two
/// bodies are the platform's own (8.5.1.1150, BSP 3.2), and the native 8.5
/// export writes each asserted property at the form root.
#[test]
fn reads_platform_8_5_1_form_roots_through_their_down_conversion() {
    let save_window = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.5.1.1150/form-root-8.5.1-down-conversion/raw/1415ba25-2477-4d93-b248-95235d5086ed.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    let root_end = save_window.find("<AutoCommandBar").unwrap();
    assert!(
        save_window[..root_end].contains("<SaveWindowSettings>false</SaveWindowSettings>"),
        "{save_window}"
    );

    let long_operation = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.5.1.1150/form-root-8.5.1-down-conversion/raw/13797e94-aac4-40ef-a64b-a2fba16959b6.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    let root_end = long_operation.find("<AutoCommandBar").unwrap();
    assert!(
        long_operation[..root_end].contains("<ShowTitle>false</ShowTitle>"),
        "{long_operation}"
    );
    assert!(
        long_operation[..root_end].contains("<ShowCloseButton>false</ShowCloseButton>"),
        "{long_operation}"
    );
}

#[test]
fn does_not_extract_form_show_command_bar_from_root_slot() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,1,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<CommandBarLocation>None</CommandBarLocation>"));
    assert!(!form_xml.contains("<ShowCommandBar>"));
}

#[test]
fn extracts_form_auto_save_data_in_settings_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,0,1,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoSaveDataInSettings>Use</AutoSaveDataInSettings>"));
}

#[test]
fn extracts_form_customizable_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,0,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // `Group` is the form's default and is filtered from the writer
    // (`properties.group.filter(|group| *group != "Vertical")`), so the
    // canonical rendering omits it rather than writing it out explicitly.
    assert!(!form_xml.contains("<Group>"));
    assert!(form_xml.contains("<Customizable>false</Customizable>"));
}

#[test]
fn extracts_form_auto_url_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,0,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // `Group` is the form's default and is filtered from the writer
    // (`properties.group.filter(|group| *group != "Vertical")`), so the
    // canonical rendering omits it rather than writing it out explicitly.
    assert!(!form_xml.contains("<Group>"));
    assert!(form_xml.contains("<AutoURL>false</AutoURL>"));
    assert!(!form_xml.contains("<Customizable>false</Customizable>"));
}

#[test]
fn extracts_form_auto_url_and_customizable_false_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,0,0,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoURL>false</AutoURL>"));
    assert!(form_xml.contains("<Customizable>false</Customizable>"));
}

#[test]
fn extracts_form_auto_url_false_from_root_trailer_declaring_no_optional_blocks() {
    // Root `50` trailer with member 2 reading `0`: 24 members, `AutoURL`
    // immediately at index 3. This is the shape БСП, БСП демо, УТ and WMS use.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,0,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoURL>false</AutoURL>"));
}

#[test]
fn does_not_extract_form_auto_url_from_root_trailer_declaring_no_optional_blocks() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<AutoURL>"));
}

#[test]
fn extracts_form_auto_url_false_from_root_trailer_declaring_one_optional_block() {
    // Root `50` trailer with member 2 reading `1`: one `{22,...}` block sits
    // between the count and the flag, so the trailer runs to 25 members and
    // `AutoURL` moves to index 4. This is the shape ERP УХ and its
    // MDM_Management use, and reading index 3 here would find the block, not
    // the flag.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},0,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoURL>false</AutoURL>"));
}

#[test]
fn does_not_extract_form_auto_url_from_root_trailer_declaring_one_optional_block() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<AutoURL>"));
}

#[test]
fn extracts_form_save_window_settings_from_root_trailer_declaring_one_optional_block() {
    // Trailer member 2 declares one optional block, so every start-anchored
    // slot from member 3 on sits one further out: this property's base slot
    // 23 is read at 24. Reading 23 here would find the neighbouring
    // member and drop the property, which is what ERP УХ saw on every form.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},0},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<SaveWindowSettings>false</SaveWindowSettings>"));
}

#[test]
fn extracts_form_conversations_representation_from_root_trailer_declaring_one_optional_block() {
    // Trailer member 2 declares one optional block, so every start-anchored
    // slot from member 3 on sits one further out: this property's base slot
    // 19 is read at 20. Reading 19 here would find the neighbouring
    // member and drop the property, which is what ERP УХ saw on every form.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,2,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(
        form_xml.contains("<ConversationsRepresentation>DontShow</ConversationsRepresentation>")
    );
}

#[test]
fn extracts_form_show_close_button_from_root_trailer_declaring_one_optional_block() {
    // Trailer member 2 declares one optional block, so every start-anchored
    // slot from member 3 on sits one further out: this property's base slot
    // 18 is read at 19. Reading 18 here would find the neighbouring
    // member and drop the property, which is what ERP УХ saw on every form.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,0,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ShowCloseButton>false</ShowCloseButton>"));
}

#[test]
fn extracts_form_scaling_mode_from_root_trailer_declaring_one_optional_block() {
    // Trailer member 2 declares one optional block, so every start-anchored
    // slot from member 3 on sits one further out: this property's base slot
    // 6 is read at 7. Reading 6 here would find the neighbouring
    // member and drop the property, which is what ERP УХ saw on every form.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,1,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ScalingMode>Normal</ScalingMode>"));
}

#[test]
fn extracts_form_auto_url_false_from_root_49_trailer() {
    // Root `49`'s 24-member trailer declares a count of 1, so `AutoURL`'s base
    // slot 3 is read at 4 -- the same `base + count` root `50` follows.
    let form_body = deflate_for_test(
            r##"{4,{49,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},0,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{49,0}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoURL>false</AutoURL>"));
}

#[test]
fn extracts_form_show_title_false_from_root_49_trailer() {
    // Slot 17 holds the constant `100` on every root `49` form on the stand, so
    // the older length-keyed reading never emitted this property for any of
    // them; the declared count puts it at 18.
    let form_body = deflate_for_test(
            r##"{4,{49,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,0,1,0,0,0,{49,0}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ShowTitle>false</ShowTitle>"));
}

#[test]
fn extracts_form_mobile_device_command_bar_content_from_root_trailer_declaring_no_optional_blocks()
{
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,1,"",{"N",0}},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<MobileDeviceCommandBarContent>"));
    assert!(form_xml.contains(r#"<xr:Value xsi:type="xs:string"/>"#));
}

#[test]
fn extracts_form_mobile_device_command_bar_content_from_root_trailer_declaring_one_optional_block()
{
    // The content block's base slot 22 is read at 23 here, and the schema
    // validates the trailer against its own declared count rather than
    // requiring exactly 24 members -- the gate that dropped the block on every
    // ERP УХ form.
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",1,{22,{0},0,0,0,0,0},1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,1,"",{"N",0}},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<MobileDeviceCommandBarContent>"));
    assert!(form_xml.contains(r#"<xr:Value xsi:type="xs:string"/>"#));
}

#[test]
fn does_not_extract_form_auto_url_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,0,1,1,0,1,4,0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,0},24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // `Group` is the form's default and is filtered from the writer
    // (`properties.group.filter(|group| *group != "Vertical")`), so the
    // canonical rendering omits it rather than writing it out explicitly.
    assert!(!form_xml.contains("<Group>"));
    assert!(!form_xml.contains("<AutoURL>"));
}

#[test]
fn extracts_form_command_set_single_excluded_command() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,{0},{1,198ea630-fda2-4cda-8a23-f999f4c67ee6},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<CommandSet>"));
    assert!(form_xml.contains("<ExcludedCommand>CustomizeForm</ExcludedCommand>"));
}

#[test]
fn extracts_form_command_set_multiple_excluded_commands() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,1,{"N",0},{0,1,0},{3,342c531d-dc73-458a-8ac4-6a746916a33b,4f834c38-add1-45e4-a9f3-cefe3efac5c9,6886601d-276c-4d3f-af0a-05c586025608},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // The body declares no attribute, so no main attribute: the list row
    // commands it excludes are not written (ЛИМС КОРП
    // `Catalogs/лимсЛабораторноеОборудование/Forms/
    // ФормаВыбораОборудованияВСтатусеВработеНаДатуПоМетодикеИИзмерению`).
    assert!(!form_xml.contains("<ExcludedCommand>Change</ExcludedCommand>"));
    assert!(!form_xml.contains("<ExcludedCommand>Copy</ExcludedCommand>"));
    assert!(!form_xml.contains("<ExcludedCommand>Create</ExcludedCommand>"));
}

#[test]
fn extracts_form_command_set_restore_and_save_values() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,{0},{2,239f0103-8de9-4fdf-b485-eb5531da7e51,71e0226e-ebb2-4e33-8745-0a94a01bbf15},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ExcludedCommand>RestoreValues</ExcludedCommand>"));
    assert!(form_xml.contains("<ExcludedCommand>SaveValues</ExcludedCommand>"));
}

#[test]
fn extracts_form_command_set_dialog_commands() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,{0},{7,06ee6a21-061e-47f8-81c5-92ae8b8f3b5d,3f01ed62-97f8-465b-b4f7-6517ac2bc994,5174ad3f-0569-42fd-8adf-011d8206db6c,5d41082e-9619-42ec-b96f-98b082b3a2f0,679b62d9-ff72-4329-bf3a-c0c32b311dd2,d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7,f3613d5c-20c6-46e5-b4d5-7d712ece1296},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    for command in ["Abort", "Cancel", "Ignore", "No", "OK", "Retry", "Yes"] {
        assert!(form_xml.contains(&format!("<ExcludedCommand>{command}</ExcludedCommand>")));
    }
}

#[test]
fn extracts_form_command_set_open_from_server_commands() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,1,{"ru","Мобильные устройства 1С-ЭПД"}},0,0,1,1,1,0,2,0,{3,3699f6a3-9a2a-4c82-a775-6ff4824a08ca,"ОбработкаОповещения",3ccc650e-f631-4cae-8e33-3eaac610b5f9,"ПриОткрытии",9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,"ПриСозданииНаСервере",1,0,3699f6a3-9a2a-4c82-a775-6ff4824a08ca,0,1,3ccc650e-f631-4cae-8e33-3eaac610b5f9,0,1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1},{12,06ee6a21-061e-47f8-81c5-92ae8b8f3b5d,0ea1a92b-3477-44dd-b152-ea7d411f1c5d,239f0103-8de9-4fdf-b485-eb5531da7e51,39bb0fe9-771d-4dd5-8a6e-2d16984523af,3f01ed62-97f8-465b-b4f7-6517ac2bc994,5174ad3f-0569-42fd-8adf-011d8206db6c,573e81b7-57eb-45f0-ba4d-ada7c2537a2d,5d41082e-9619-42ec-b96f-98b082b3a2f0,679b62d9-ff72-4329-bf3a-c0c32b311dd2,71e0226e-ebb2-4e33-8745-0a94a01bbf15,d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7,f3613d5c-20c6-46e5-b4d5-7d712ece1296},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    for command in [
        "Abort",
        "Cancel",
        "Help",
        "Ignore",
        "No",
        "OK",
        "OpenFromMainServer",
        "OpenFromStandaloneServer",
        "RestoreValues",
        "Retry",
        "SaveValues",
        "Yes",
    ] {
        assert!(form_xml.contains(&format!("<ExcludedCommand>{command}</ExcludedCommand>")));
    }
}

#[test]
fn orders_form_command_set_close_before_help_and_restore() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,{0},{11,06ee6a21-061e-47f8-81c5-92ae8b8f3b5d,239f0103-8de9-4fdf-b485-eb5531da7e51,3772996b-41f4-4c47-a5a8-ea397db424ae,39bb0fe9-771d-4dd5-8a6e-2d16984523af,3f01ed62-97f8-465b-b4f7-6517ac2bc994,5174ad3f-0569-42fd-8adf-011d8206db6c,5d41082e-9619-42ec-b96f-98b082b3a2f0,679b62d9-ff72-4329-bf3a-c0c32b311dd2,71e0226e-ebb2-4e33-8745-0a94a01bbf15,d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7,f3613d5c-20c6-46e5-b4d5-7d712ece1296},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();
    let close = form_xml
        .find("<ExcludedCommand>Close</ExcludedCommand>")
        .unwrap();
    let help = form_xml
        .find("<ExcludedCommand>Help</ExcludedCommand>")
        .unwrap();
    let restore = form_xml
        .find("<ExcludedCommand>RestoreValues</ExcludedCommand>")
        .unwrap();

    assert!(close < help, "{form_xml}");
    assert!(help < restore, "{form_xml}");
}

#[test]
fn orders_form_command_bar_location_before_command_set_and_customize_before_help() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,2,80,30,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},1,1,0,0,1,0,3,0,{0},{4,06ee6a21-061e-47f8-81c5-92ae8b8f3b5d,679b62d9-ff72-4329-bf3a-c0c32b311dd2,198ea630-fda2-4cda-8a23-f999f4c67ee6,39bb0fe9-771d-4dd5-8a6e-2d16984523af},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();
    let command_bar_location = form_xml
        .find("<CommandBarLocation>Bottom</CommandBarLocation>")
        .unwrap();
    let command_set = form_xml.find("<CommandSet>").unwrap();
    let customize = form_xml
        .find("<ExcludedCommand>CustomizeForm</ExcludedCommand>")
        .unwrap();
    let help = form_xml
        .find("<ExcludedCommand>Help</ExcludedCommand>")
        .unwrap();

    assert!(command_bar_location < command_set, "{form_xml}");
    assert!(customize < help, "{form_xml}");
}

#[test]
fn extracts_form_command_set_dynamic_list_standard_commands() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,1,{"ru","Документы закупки"}},0,0,1,1,1,0,1,1,1,{"N",0},{4,3699f6a3-9a2a-4c82-a775-6ff4824a08ca,"ОбработкаОповещения",3ccc650e-f631-4cae-8e33-3eaac610b5f9,"ПриОткрытии",9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,"ПриСозданииНаСервере",ca21cd18-35b2-4281-b5c8-016ecc8da8ac,"ПриЗакрытии"},{21,06ee6a21-061e-47f8-81c5-92ae8b8f3b5d,1c00edb8-a826-4855-9bde-94dbc5f620e5,239f0103-8de9-4fdf-b485-eb5531da7e51,342c531d-dc73-458a-8ac4-6a746916a33b,3f01ed62-97f8-465b-b4f7-6517ac2bc994,4f834c38-add1-45e4-a9f3-cefe3efac5c9,5174ad3f-0569-42fd-8adf-011d8206db6c,5d41082e-9619-42ec-b96f-98b082b3a2f0,679b62d9-ff72-4329-bf3a-c0c32b311dd2,6886601d-276c-4d3f-af0a-05c586025608,71e0226e-ebb2-4e33-8745-0a94a01bbf15,952c2984-9955-415a-8235-5c710aabe732,96e0bc70-f8ff-4732-8119-060923203629,9758d344-4b1d-4dc9-80bd-81060bc18b2a,b520ca45-d8db-4982-b128-bb42a6afd911,bdefa701-6685-453e-a02a-3683d0cc16d3,d5c3842d-7252-4370-9174-756a6cc553e5,d603a249-6eb3-4e38-bb2d-a8a86a8ab156,d7e9e72c-8fa7-430c-a3e9-aeadfd57dfc7,f3613d5c-20c6-46e5-b4d5-7d712ece1296,fd8f031f-c168-4e1b-8b0c-15eb3057e688},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    for command in [
        "Abort",
        "Cancel",
        "CancelSearch",
        "DynamicListStandardSettings",
        "Find",
        "FindByCurrentValue",
        "Ignore",
        "ListSettings",
        "LoadDynamicListSettings",
        "No",
        "OK",
        "OutputList",
        "Refresh",
        "RestoreValues",
        "Retry",
        "SaveDynamicListSettings",
        "SaveValues",
        "Yes",
    ] {
        assert!(form_xml.contains(&format!("<ExcludedCommand>{command}</ExcludedCommand>")));
    }
}

#[test]
fn extracts_form_document_posting_options_auto_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,6,2,{"#",adeb08a0-415c-11d6-b9d1-0050bae0a95d,0},3,{"#",20d89b09-bd04-4304-a8c7-4d07fac6338a,3},4,{"B",1},24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoTime>DontUse</AutoTime>"));
    assert!(form_xml.contains("<UsePostingMode>Auto</UsePostingMode>"));
    assert!(form_xml.contains("<RepostOnWrite>true</RepostOnWrite>"));
}

#[test]
fn extracts_form_document_posting_options_regular_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,6,2,{"#",adeb08a0-415c-11d6-b9d1-0050bae0a95d,3},3,{"#",20d89b09-bd04-4304-a8c7-4d07fac6338a,0},4,{"B",0},24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<AutoTime>CurrentOrLast</AutoTime>"));
    assert!(form_xml.contains("<UsePostingMode>Regular</UsePostingMode>"));
    assert!(form_xml.contains("<RepostOnWrite>false</RepostOnWrite>"));
}

#[test]
fn extracts_report_form_options_auto_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,5,7,{"#",acbc2eeb-2efb-48e4-b78a-661fd09fcf80,0},21,{"#",f26c3706-a6ca-45cb-869a-e6ad38cd5f78,0},23,{"N",0},27,{"#",b9311bea-b26b-4ae0-8b5d-7b64048fd2df,0},29,{"#",874260df-7e23-4f02-9e10-5794914b5adf,0},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ReportFormType>Main</ReportFormType>"));
    assert!(form_xml.contains("<AutoShowState>Auto</AutoShowState>"));
    assert!(form_xml.contains("<ReportResultViewMode>Auto</ReportResultViewMode>"));
    assert!(form_xml.contains(
        "<ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>"
    ));
    assert!(!form_xml.contains("<ConversationsRepresentation>"));
}

#[test]
fn extracts_report_form_options_variant_values_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,5,7,{"#",acbc2eeb-2efb-48e4-b78a-661fd09fcf80,1},21,{"#",f26c3706-a6ca-45cb-869a-e6ad38cd5f78,3},23,{"N",1},27,{"#",b9311bea-b26b-4ae0-8b5d-7b64048fd2df,1},29,{"#",874260df-7e23-4f02-9e10-5794914b5adf,0},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ReportFormType>Settings</ReportFormType>"));
    assert!(form_xml.contains("<AutoShowState>ShowOnComposition</AutoShowState>"));
    assert!(form_xml.contains("<ReportResultViewMode>Default</ReportResultViewMode>"));
    assert!(form_xml.contains(
        "<ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>"
    ));
    assert!(!form_xml.contains("<ConversationsRepresentation>"));
}

#[test]
fn extracts_report_result_and_details_data_from_attribute_refs() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,2,5,{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{1,{3},""}},6,{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{1,{4},""}},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{4,2,{9,{3,02023637-7868-4a5f-8576-835a76e0c9ba},0,"Результат",0,0,0,0,0,0,0},{9,{4,02023637-7868-4a5f-8576-835a76e0c9ba},0,"ДанныеРасшифровки",0,0,0,0,0,0,0}}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ReportResult>Результат</ReportResult>"));
    assert!(form_xml.contains("<DetailsData>ДанныеРасшифровки</DetailsData>"));
}

#[test]
fn extracts_form_use_for_folders_and_items_items_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,4,0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,0},24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // `Group` is the form's default and is filtered from the writer
    // (`properties.group.filter(|group| *group != "Vertical")`), so the
    // canonical rendering omits it rather than writing it out explicitly.
    assert!(!form_xml.contains("<Group>"));
    assert!(form_xml.contains("<UseForFoldersAndItems>Items</UseForFoldersAndItems>"));
}

#[test]
fn extracts_form_use_for_folders_and_items_folders_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,4,0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,1},24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    // `Group` is the form's default and is filtered from the writer
    // (`properties.group.filter(|group| *group != "Vertical")`), so the
    // canonical rendering omits it rather than writing it out explicitly.
    assert!(!form_xml.contains("<Group>"));
    assert!(form_xml.contains("<UseForFoldersAndItems>Folders</UseForFoldersAndItems>"));
}

#[test]
fn does_not_extract_form_use_for_folders_and_items_without_property_key() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,3,24,{"B",0},25,{"U"},26,{"B",1},{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<UseForFoldersAndItems>"));
}

// `ConversationsRepresentation` is trailer slot 19 of the root `50` layout, not
// property-bag key 21. Across the 5 075 attributable UT 11.5.27.75 roots the
// slot reads `2` for all 16 natives that say `DontShow`, `1` for all 3 that say
// `Show` and `0` for the other 5 056 that omit it; bag key 21 carries the report
// form's `AutoShowState` instead. The two tests that used to stand here asserted
// the property out of a hand-written `59` bag layout the platform never writes -
// on the real tree the bag reader fired on zero of the 5 075 roots, so the whole
// property was dead and all 19 native occurrences were lost.
#[test]
fn extracts_form_conversations_representation_show_from_root_trailer() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,1,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<ConversationsRepresentation>Show</ConversationsRepresentation>"));
}

#[test]
fn extracts_form_conversations_representation_dont_show_from_root_trailer() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,2,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(
        form_xml.contains("<ConversationsRepresentation>DontShow</ConversationsRepresentation>")
    );
}

#[test]
fn does_not_extract_form_conversations_representation_from_default_root_trailer() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<ConversationsRepresentation>"));
}

#[test]
fn does_not_extract_form_conversations_representation_from_property_bag_key_21() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,21,{"#",f26c3706-a6ca-45cb-869a-e6ad38cd5f78,1},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<ConversationsRepresentation>"));
}

// The property bag is `count` pairs wide, and a count of exactly one is a bag
// like any other: 1 400 of the 5 075 attributable UT roots declare one entry,
// and the 13 that put `UseForFoldersAndItems` there lost the property entirely
// while the reader demanded a count above one.
#[test]
fn extracts_form_use_for_folders_and_items_from_single_entry_property_bag() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,0},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<UseForFoldersAndItems>Items</UseForFoldersAndItems>"));
}

#[test]
fn extracts_form_use_for_folders_and_items_folders_from_single_entry_property_bag() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,0,{"#",59ef2b80-c86b-11d5-a3c1-0050bae0a776,1},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<UseForFoldersAndItems>Folders</UseForFoldersAndItems>"));
}

#[test]
fn does_not_extract_form_use_for_folders_and_items_from_unrelated_single_entry_bag() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,1,{"N",0},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<UseForFoldersAndItems>"));
}

// Root field 14 carries `Customizable` on its own; field 11 is the root's
// `Group` marker. Pairing the two suppressed the 12 UT roots that have both a
// horizontal `Group` and `<Customizable>false</Customizable>`.
#[test]
fn extracts_form_customizable_false_from_root_slot_with_group_marker_set() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},1,0,1,0,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Customizable>false</Customizable>"));
}

#[test]
fn does_not_extract_form_customizable_from_default_root_slot() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},1,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<Customizable>"));
}

// `CustomSettingsFolder` is property-bag key 23, an `{"N", id}` reference into
// the form's own item table with `0` standing for "no folder".
#[test]
fn extracts_form_custom_settings_folder_from_property_bag_item_reference() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,23,{"N",1},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},1,77ffcc29-7f2d-4223-b22f-19666e7250ba,{48,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,"Поле"},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<CustomSettingsFolder>Поле</CustomSettingsFolder>"));
}

#[test]
fn does_not_extract_form_custom_settings_folder_for_zero_item_reference() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,23,{"N",0},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},1,77ffcc29-7f2d-4223-b22f-19666e7250ba,{48,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,"Поле"},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<CustomSettingsFolder>"));
}

// Root field 6 reads `SaveDataInSettings` whatever the property bag holds: it is
// `1` for every one of the 89 attributable UT roots whose native document says
// `UseList`, including the 2 that also carry a populated bag.
#[test]
fn extracts_form_save_data_in_settings_alongside_a_populated_property_bag() {
    let form_body = deflate_for_test(
            r##"{4,{50,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,23,{"N",0},{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormCommandBar",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},"",{0}}"##.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<SaveDataInSettings>UseList</SaveDataInSettings>"));
}

/// `VerticalScroll` is a root-trailer slot, so the fixture must carry a whole
/// trailer: the hand-made root this test used to read stopped at the trailer's
/// `100` and declared neither the 8.3.27 `{50,...}` nor the 8.5 `{59,...}`
/// trailer tuple, a root no platform writes. This is the platform's own body
/// (BSP 3.1 `DataProcessors/ИнформационныйЦентр/Forms/ОтображениеСообщений`),
/// whose native export writes `useIfNecessary`.
#[test]
fn extracts_form_vertical_scroll_use_if_necessary_from_tail() {
    let form_body = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-vertical-scroll/raw/fc98b0f2-7cfb-4a04-8dca-f4a6bd08104f.deflate"
    );

    let form_xml = extract_form_body_xml(form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<VerticalScroll>useIfNecessary</VerticalScroll>"));
}

#[test]
fn does_not_extract_form_vertical_scroll_from_default_tail() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}},1,77ffcc29-7f2d-4223-b22f-19666e7250ba,{48,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,"Поле"},"","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<VerticalScroll>"));
}

#[test]
fn extracts_form_save_data_in_settings_to_body_xml() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,0,{0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"ФормаКоманднаяПанель",{1,0}}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<SaveDataInSettings>UseList</SaveDataInSettings>"));
}

#[test]
fn does_not_extract_report_form_show_command_bar_from_property_bag_layout() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,21,5,{"B",0}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<CommandBarLocation>None</CommandBarLocation>"));
    assert!(!form_xml.contains("<ShowCommandBar>"));
}

#[test]
fn does_not_extract_save_data_in_settings_from_property_bag_show_command_bar_slot() {
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1,1,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,0,21,5,{"B",0}},"",{0}}"#.as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("<SaveDataInSettings>"));
    assert!(!form_xml.contains("<ShowCommandBar>"));
}

#[test]
fn extracts_form_attributes_and_commands_from_body_tail() {
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let option_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let parameter_type_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let with_evidenced_filter = |mut text: String| {
        let filter_start = text.find(",\"Filter\",").unwrap();
        let marker = "{#base64:";
        let payload_start =
            text[filter_start..].find(marker).unwrap() + filter_start + marker.len();
        let payload_end = text[payload_start..].find('}').unwrap() + payload_start;
        text.replace_range(
            payload_start..payload_end,
            include_str!(
                "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-filter/form-comparison-storage.xml.b64"
            )
            .trim(),
        );
        text = text.replace(
            "21743ff3-2db3-4cfc-9404-90ed8209437f",
            "f6841c6b-6c71-4c82-ae9e-d08b49db326c",
        );
        text
    };
    // The command is the 8.3.27 record `{9,...}` of nineteen members, the one
    // the codec reads. It used to be the 8.5 record `{11,...}` of twenty-one
    // (nineteen plus two appended), which only the 8.5 down-conversion turns
    // into the 8.3.27 record, and this root is not an 8.5 root: the command
    // was refused on its arity and `<Command>` never written.
    let form_body = deflate_for_test(
            with_evidenced_filter(format!(
                r##"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{{1,0}},0,0,1,1,1,0,1,1,1}},"",{{4,1,{{9,{{1}},0,"Список",{{1,0}},{{"Pattern",{{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}}}},{{0,{{0,{{"B",1}},0}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0}},{{0,0}},1,0,0,0,{{0,9,"QueryText",{{"S","ВЫБРАТЬ Ссылка, Наименование ИЗ Справочник.Товары"}},"MainTable",{{"#",fc01b5df-97fe-449b-83d4-218a090e681e,{catalog_uuid}}},"DynamicalDataSelection",{{"B",0}},"ManualQuery",{{"B",1}},"Filter",{{"#",21743ff3-2db3-4cfc-9404-90ed8209437f,{{#base64:77u/PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iVVRGLTgiPz4NCjxGaWx0ZXIgeG1sbnM9Imh0dHA6Ly92OC4xYy5ydS84LjEvZGF0YS1jb21wb3NpdGlvbi1zeXN0ZW0vc2V0dGluZ3MiIHhtbG5zOnhzPSJodHRwOi8vd3d3LnczLm9yZy8yMDAxL1hNTFNjaGVtYSIgeG1sbnM6eHNpPSJodHRwOi8vd3d3LnczLm9yZy8yMDAxL1hNTFNjaGVtYS1pbnN0YW5jZSI+DQoJPHZpZXdNb2RlPk5vcm1hbDwvdmlld01vZGU+DQoJPHVzZXJTZXR0aW5nSUQ+ZGZjZWNlOWQtNTA3Ny00NDBiLWI2YjMtNDVhNWNiNDUzOGViPC91c2VyU2V0dGluZ0lEPg0KPC9GaWx0ZXI+}}}},"Order",{{"#",11743ff3-2db3-4cfc-9404-90ed8209437f,{{#base64:77u/PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iVVRGLTgiPz4NCjxPcmRlciB4bWxucz0iaHR0cDovL3Y4LjFjLnJ1LzguMS9kYXRhLWNvbXBvc2l0aW9uLXN5c3RlbS9zZXR0aW5ncyIgeG1sbnM6eHM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDEvWE1MU2NoZW1hIiB4bWxuczp4c2k9Imh0dHA6Ly93d3cudzMub3JnLzIwMDEvWE1MU2NoZW1hLWluc3RhbmNlIj4NCgk8aXRlbSB4c2k6dHlwZT0iT3JkZXJJdGVtRmllbGQiPg0KCQk8ZmllbGQ+0J3QsNC40LzQtdC90L7QstCw0L3QuNC10J/QvtC70L3QvtC1PC9maWVsZD4NCgkJPG9yZGVyVHlwZT5Bc2M8L29yZGVyVHlwZT4NCgk8L2l0ZW0+DQoJPHZpZXdNb2RlPk5vcm1hbDwvdmlld01vZGU+DQoJPHVzZXJTZXR0aW5nSUQ+ODg2MTk3NjUtY2NiMy00NmM2LWFjNTItMzhlOWM5OTJlYmQ0PC91c2VyU2V0dGluZ0lEPg0KPC9PcmRlcj4=}}}},"ConditionalAppearance",{{"#",31743ff3-2db3-4cfc-9404-90ed8209437f,{{#base64:77u/PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iVVRGLTgiPz4NCjxDb25kaXRpb25hbEFwcGVhcmFuY2UgeG1sbnM9Imh0dHA6Ly92OC4xYy5ydS84LjEvZGF0YS1jb21wb3NpdGlvbi1zeXN0ZW0vc2V0dGluZ3MiIHhtbG5zOnhzPSJodHRwOi8vd3d3LnczLm9yZy8yMDAxL1hNTFNjaGVtYSIgeG1sbnM6eHNpPSJodHRwOi8vd3d3LnczLm9yZy8yMDAxL1hNTFNjaGVtYS1pbnN0YW5jZSI+DQoJPHZpZXdNb2RlPk5vcm1hbDwvdmlld01vZGU+DQoJPHVzZXJTZXR0aW5nSUQ+Yjc1ZmVjY2UtOTQyYi00YWVkLWFiYzktZTZhMDJlNDYwZmIzPC91c2VyU2V0dGluZ0lEPg0KPC9Db25kaXRpb25hbEFwcGVhcmFuY2U+}}}},"ItemsViewMode",{{"S","Normal"}},"ItemsUserSettingID",{{"S","911b6018-f537-43e8-a417-da56b22f9aec"}}}},{{0,0}}}}}},{{0,1,{{0,"Счет",{{"Pattern",{{"#",{parameter_type_uuid}}}}},1}}}},{{0,1,{{9,{{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a}},"Выполнить",{{1,1,{{"ru","Выполнить"}}}},{{1,1,{{"ru","Выполнить действие"}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0,0}},{{4,0,{{0}},"",-1,-1,1,0,""}},"Выполнить",3,0,0,{{0,1,{option_uuid}}},1,0,1,0,0,1}}}},{{0}},0,0}}"##
            ))
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([
        (catalog_uuid.to_string(), "Catalog.Товары".to_string()),
        (
            option_uuid.to_string(),
            "FunctionalOption.ИспользоватьФункцию".to_string(),
        ),
        (
            parameter_type_uuid.to_string(),
            "cfg:ChartOfAccountsRef.Хозрасчетный".to_string(),
        ),
    ]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();
    assert!(form_xml.contains(r#"<Attribute name="Список" id="1">"#));
    assert!(form_xml.contains("<v8:Type>cfg:DynamicList</v8:Type>"));
    assert!(form_xml.contains("<MainAttribute>true</MainAttribute>"));
    assert!(!form_xml.contains("<UseAlways>"));
    assert!(form_xml.contains("<ManualQuery>true</ManualQuery>"));
    assert!(form_xml.contains("<DynamicDataRead>true</DynamicDataRead>"));
    assert!(form_xml.contains("<MainTable>Catalog.Товары</MainTable>"));
    assert!(form_xml.contains("<ListSettings>"));
    assert!(form_xml.contains("<dcsset:filter>"));
    assert!(form_xml.contains(
        "<dcsset:userSettingID>dfcece9d-5077-440b-b6b3-45a5cb4538eb</dcsset:userSettingID>"
    ));
    assert!(form_xml.contains("<dcsset:order>"));
    assert!(form_xml.contains("<dcsset:field>НаименованиеПолное</dcsset:field>"));
    assert!(form_xml.contains("<dcsset:orderType>Asc</dcsset:orderType>"));
    assert!(form_xml.contains("<dcsset:viewMode>Normal</dcsset:viewMode>"));
    assert!(form_xml.contains(
        "<dcsset:userSettingID>88619765-ccb3-46c6-ac52-38e9c992ebd4</dcsset:userSettingID>"
    ));
    assert!(
        form_xml.contains("<dcsset:conditionalAppearance>"),
        "{form_xml}"
    );
    assert!(form_xml.contains(
        "<dcsset:userSettingID>b75fecce-942b-4aed-abc9-e6a02e460fb3</dcsset:userSettingID>"
    ));
    assert!(form_xml.contains("<dcsset:itemsViewMode>Normal</dcsset:itemsViewMode>"));
    assert!(form_xml.contains(
            "<dcsset:itemsUserSettingID>911b6018-f537-43e8-a417-da56b22f9aec</dcsset:itemsUserSettingID>"
        ));
    assert!(form_xml.contains(r#"<Parameter name="Счет">"#));
    assert!(form_xml.contains("<v8:Type>cfg:ChartOfAccountsRef.Хозрасчетный</v8:Type>"));
    assert!(form_xml.contains("<KeyParameter>true</KeyParameter>"));
    assert!(form_xml.contains(r#"<Command name="Выполнить" id="2">"#));
    assert!(form_xml.contains("<Action>Выполнить</Action>"));
    assert!(form_xml.contains("<Item>FunctionalOption.ИспользоватьФункцию</Item>"));
    // Slot 18 of the command record is its current-row use, and `1` is
    // `DontUse` on every command that carries it: BSP 3.1 2 005 of 2 005, ERP
    // УХ 51 147 of 51 147, and the 8.5 BSP 3.2 records 1 544 of 1 544.
    assert!(form_xml.contains("<CurrentRowUse>DontUse</CurrentRowUse>"));
}

#[test]
fn extracts_form_commands_from_wrapper9_body_tail() {
    let option_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    // `FormCommandSchema::from_raw_layout` (`crates/ibcmd-form-schema`) requires
    // the command's own field list to be *exactly* 19 elements; the fixture
    // had two stray trailing `0` scalars past `current_row_use` (slot 18,
    // the schema's last field), pushing it to 21 and making the whole
    // command (and thus the `<Command>` XML) disappear.
    let form_body = deflate_for_test(
            format!(
                r##"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{{1,0}},0,0,1,1,1,0,1,1,1}},"",{{0}},{{0}},{{0,1,{{9,{{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a}},"Выполнить",{{1,1,{{"ru","Выполнить"}}}},{{1,1,{{"ru","Выполнить действие"}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0,0}},{{4,0,{{0}},"",-1,-1,1,0,""}},"Выполнить",3,0,0,{{0,1,{option_uuid}}},1,0,1,0,0,1}}}},{{0}}}}"##
            )
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([(
        option_uuid.to_string(),
        "FunctionalOption.ИспользоватьФункцию".to_string(),
    )]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains(r#"<Command name="Выполнить" id="2">"#));
    assert!(form_xml.contains("<Action>Выполнить</Action>"));
    assert!(form_xml.contains("<Item>FunctionalOption.ИспользоватьФункцию</Item>"));
}

#[test]
fn extracts_form_command_shortcut_picture_representation_and_current_row_use() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,1,1,1},"",{0},{0},{0,1,{9,{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a},"Обновить",{1,1,{"ru","Обновить"}},{1,1,{"ru","Обновить"}},{0,{0,{"B",1},0}},{0,116,0},{4,1,{0,fc4f29e0-d168-4fe0-8e64-e982fabf2595},"",-1,-1,1,0,""},"Обновить",2,0,0,{0,0},1,0,1,0,0,1}}},{0}}"##
                .as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains("<Shortcut>F5</Shortcut>"));
    assert!(form_xml.contains("<xr:Ref>StdPicture.Refresh</xr:Ref>"));
    assert!(form_xml.contains("<Representation>TextPicture</Representation>"));
    assert!(form_xml.contains("<CurrentRowUse>DontUse</CurrentRowUse>"));
}

#[test]
fn keeps_form_command_without_action_when_picture_is_present() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,1,1,1},"",{0},{0},{0,1,{9,{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a},"Р’С‹Р±СЂР°С‚СЊР’СЃРµ",{1,1,{"ru","Р’С‹Р±СЂР°С‚СЊ РІСЃРµ"}},{1,1,{"ru","Р’С‹Р±СЂР°С‚СЊ РІСЃРµ"}},{0,{0,{"B",1},0}},{0,0,0},{4,1,{0,fc4f29e0-d168-4fe0-8e64-e982fabf2595},"",-1,-1,1,0,""},"",1,0,0,{0,0},1,0,1,0,0,1}}},{0}}"##
                .as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<Command name="Р’С‹Р±СЂР°С‚СЊР’СЃРµ" id="2">"#));
    assert!(form_xml.contains("<xr:Ref>StdPicture.Refresh</xr:Ref>"));
    assert!(form_xml.contains("<CurrentRowUse>DontUse</CurrentRowUse>"));
    assert!(!form_xml.contains("<Action>"));
}

#[test]
fn extracts_form_command_text_and_picture_representation() {
    let text_command = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,1,1,1},"",{0},{0},{0,1,{9,{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a},"Текст",{1,1,{"ru","Текст"}},{1,1,{"ru","Текст"}},{0,{0,{"B",1},0}},{0,0,0},{4,1,{0,fc4f29e0-d168-4fe0-8e64-e982fabf2595},"",-1,-1,1,0,""},"Текст",0,0,0,{0,0},1,0,1,0,0,1}}},{0}}"##
                .as_bytes(),
        );
    let picture_command = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,0,{1,0},0,0,1,1,1,0,1,1,1},"",{0},{0},{0,1,{9,{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a},"Картинка",{1,1,{"ru","Картинка"}},{1,1,{"ru","Картинка"}},{0,{0,{"B",1},0}},{0,0,0},{4,1,{0,fc4f29e0-d168-4fe0-8e64-e982fabf2595},"",-1,-1,1,0,""},"Картинка",1,0,0,{0,0},1,0,1,0,0,1}}},{0}}"##
                .as_bytes(),
        );

    let text_xml = extract_form_body_xml(&text_command, &BTreeMap::new()).unwrap();
    let picture_xml = extract_form_body_xml(&picture_command, &BTreeMap::new()).unwrap();

    assert!(text_xml.contains("<Representation>Text</Representation>"));
    assert!(picture_xml.contains("<Representation>Picture</Representation>"));
}

#[test]
fn extracts_dynamic_list_settings_fields_from_body_tail() {
    let form_body = deflate_for_test(
            r##"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,1},"",{4,1,{9,{1},0,"Список",{1,0},{"Pattern",{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},1,0,0,0,{0,1,"Field",{0,2,{"Список.Период","Период"},{"Список.Сумма","Сумма"}}},{0,0}}},{0,0},{0,0},{0}}"##
                .as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<Attribute name="Список" id="1">"#));
    assert!(form_xml.contains("<Settings xsi:type=\"DynamicList\">"));
    assert!(form_xml.contains("<dcssch:dataPath>Список.Период</dcssch:dataPath>"));
    assert!(form_xml.contains("<dcssch:field>Период</dcssch:field>"));
    assert!(form_xml.contains("<dcssch:dataPath>Список.Сумма</dcssch:dataPath>"));
    assert!(form_xml.contains("<dcssch:field>Сумма</dcssch:field>"));
    assert!(
        form_xml
            .find("<MainAttribute>true</MainAttribute>")
            .unwrap()
            < form_xml
                .find("<Settings xsi:type=\"DynamicList\">")
                .unwrap()
    );
}

// PRD WS5 DCS-FORM-SERVERSTATE-02: evidence-policy-bound round-trip coverage
// for the two retained `dcs-form-*-server-state` corpora
// (tests/fixtures/native-evidence/8.3.27.2214/), plus fail-closed coverage of
// `parse_form_server_state_envelope` for magic/chunk-structure corruption and
// for non-empty content.

#[test]
fn dcs_form_server_state_corpora_agree_the_envelope_is_byte_identical() {
    const F1_SERVER_STATE_DECODED_B64: &str = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-dynamic-list-server-state/server-state-decoded.xml.b64"
    );
    const F2_SERVER_STATE_DECODED_B64: &str = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/server-state-decoded.xml.b64"
    );
    let f1 = decode_base64_mime(F1_SERVER_STATE_DECODED_B64).unwrap();
    let f2 = decode_base64_mime(F2_SERVER_STATE_DECODED_B64).unwrap();
    assert_eq!(
        f1, f2,
        "explicit ListSettings must not populate the envelope"
    );
    assert_eq!(f1.len(), 181);
    assert_eq!(
        format!("{:x}", Sha256::digest(&f1)),
        "08e0e00120f703b681522b0c1ea315055f4de28e6af806983707ba9a0ec96487"
    );
}

#[test]
fn extracts_form_attributes_conditional_appearance_from_body_tail() {
    let encoded = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );
    let tail = format!(
        "{{4,0,0,1,\"Список.SortKey\",\"Список.SortKey\",{{2,{{26}},{{9}}}},{{1,{{26}}}},{{#base64:{}}}}}",
        encoded.trim()
    );
    let section = extract_form_body_attributes_section(&[tail], &BTreeMap::new());
    let Some(FormAttributesConditionalAppearance::Typed(value)) =
        section.conditional_appearance.as_ref()
    else {
        panic!("platform-authenticated Form Attributes value must be typed");
    };
    let storage = decode_base64_mime(encoded).unwrap();
    assert_eq!(
        ibcmd_xml::emit_form_attributes_conditional_appearance_storage_document(value).unwrap(),
        storage
    );
}

/// A payload the typed cohort refuses is re-spelled rather than dropped: the
/// cohort decides what can be represented, the bytes decide what can be
/// written, and only a document the writer cannot account for stays opaque.
#[test]
fn form_attributes_conditional_appearance_outside_the_cohort_is_transliterated() {
    let encoded = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );
    let storage = String::from_utf8(decode_base64_mime(encoded).unwrap())
        .unwrap()
        .replace("xs:string\">A", "xs:boolean\">true");
    let payload = ibcmd_1c_text::encode_base64(storage.as_bytes());
    let section = extract_form_body_attributes_section(
        &[format!(
            "{{4,0,0,1,\"Список.SortKey\",\"Список.SortKey\",{{2,{{26}},{{9}}}},{{1,{{26}}}},{{#base64:{payload}}}}}"
        )],
        &BTreeMap::new(),
    );
    let Some(FormAttributesConditionalAppearance::Transliterated(fragment)) =
        section.conditional_appearance.as_ref()
    else {
        panic!("a well-formed payload outside the cohort must be re-spelled");
    };
    assert!(
        fragment.starts_with("\t\t<ConditionalAppearance>\r\n"),
        "{fragment}"
    );
    assert!(
        fragment.ends_with("\t\t</ConditionalAppearance>\r\n"),
        "{fragment}"
    );
    assert!(fragment.contains("\t\t\t<dcsset:item>\r\n"), "{fragment}");
    assert!(
        fragment.contains("<dcsset:right xsi:type=\"xs:boolean\">true</dcsset:right>"),
        "{fragment}"
    );
    let xml = format_form_attributes_section_xml(&[], &section).unwrap();
    assert!(xml.contains(fragment.as_str()), "{xml}");
}

#[test]
fn form_attributes_malformed_conditional_appearance_fails_closed() {
    let encoded = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );
    let storage = String::from_utf8(decode_base64_mime(encoded).unwrap())
        .unwrap()
        .replace("</conditionalAppearance>", "");
    let payload = ibcmd_1c_text::encode_base64(storage.as_bytes());
    let section = extract_form_body_attributes_section(
        &[format!(
            "{{4,0,0,1,\"Список.SortKey\",\"Список.SortKey\",{{2,{{26}},{{9}}}},{{1,{{26}}}},{{#base64:{payload}}}}}"
        )],
        &BTreeMap::new(),
    );
    assert!(matches!(
        section.conditional_appearance,
        Some(FormAttributesConditionalAppearance::OpaqueStorage { .. })
    ));
    assert!(matches!(
        format_form_attributes_section_xml(&[], &section),
        Err(FormSchemaWriteError::OpaqueDcsFormAttributesConditionalAppearance { .. })
    ));
}

/// The tail's two leading extras are counts, not an enumerated marker pair:
/// sub-tables come first and bindings after them, and both scale. These are
/// synthetic layouts assembled from the shapes the UT bodies carry -- a body
/// with sub-tables and no binding, and one with two bindings whose paths have
/// different arities -- so that reading them as `0,0`/`0,1` markers cannot
/// pass.
#[test]
fn form_attributes_tail_counts_sub_tables_and_bindings_independently() {
    let empty = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-empty-storage-settings.xml.b64"
    );
    let filled = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );

    // Two sub-tables, no binding: the property is absent and the sub-tables
    // are not mistaken for a marker.
    let section = extract_form_body_attributes_section(
        &[format!(
            "{{4,0,2,{{7,{{\"a\"}}}},{{7,{{\"b\"}}}},0,{{#base64:{}}}}}",
            empty.trim()
        )],
        &BTreeMap::new(),
    );
    assert!(section.conditional_appearance.is_none());

    // One sub-table and two bindings of differing arity, the second with an
    // unresolved storage path and so an empty chain.
    let section = extract_form_body_attributes_section(
        &[format!(
            "{{4,0,1,{{7,{{\"a\"}}}},2,\
             \"Список.SortKey\",\"Список.SortKey\",{{2,{{26}},{{9}}}},{{1,{{26}}}},\
             \"Список.ПометкаУдаления\",\"\",{{0}},{{0}},\
             {{#base64:{}}}}}",
            filled.trim()
        )],
        &BTreeMap::new(),
    );
    assert!(matches!(
        section.conditional_appearance,
        Some(FormAttributesConditionalAppearance::Typed(_))
    ));
}

/// A tail split on the wrong field boundaries has to fail, not read past: the
/// chain must carry one segment per step of its own resolved path, and the
/// owner chain must be a prefix of it.
#[test]
fn form_attributes_tail_binding_relations_fail_closed() {
    let filled = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );
    for binding in [
        // A one-segment chain against a two-step path.
        "\"Список.SortKey\",\"Список.SortKey\",{1,{26}},{1,{26}}",
        // An owner chain that is not a prefix of the resolved chain.
        "\"Список.SortKey\",\"Список.SortKey\",{2,{26},{9}},{1,{9}}",
        // A count that does not match the segments it carries.
        "\"Список.SortKey\",\"Список.SortKey\",{3,{26},{9}},{1,{26}}",
    ] {
        let section = extract_form_body_attributes_section(
            &[format!(
                "{{4,0,0,1,{binding},{{#base64:{}}}}}",
                filled.trim()
            )],
            &BTreeMap::new(),
        );
        assert!(
            matches!(
                section.conditional_appearance,
                Some(FormAttributesConditionalAppearance::OpaqueStorage {
                    reason: "malformed Form Attributes conditional-appearance physical tail",
                    ..
                })
            ),
            "{binding}"
        );
    }
}

/// A tail carrying a field its own counts do not reach is refused rather than
/// read up to the last field and hoped to be the payload.
#[test]
fn form_attributes_tail_with_unaccounted_fields_fails_closed() {
    let empty = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-empty-storage-settings.xml.b64"
    );
    let section = extract_form_body_attributes_section(
        &[format!("{{4,0,0,0,{{0}},{{#base64:{}}}}}", empty.trim())],
        &BTreeMap::new(),
    );
    assert!(matches!(
        section.conditional_appearance,
        Some(FormAttributesConditionalAppearance::OpaqueStorage {
            reason: "malformed Form Attributes conditional-appearance physical tail",
            ..
        })
    ));
}

#[test]
fn formats_form_attributes_section_conditional_appearance_inside_attributes() {
    let encoded = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/form-attributes-storage-settings.xml.b64"
    );
    let tail = format!(
        "{{4,0,0,1,\"Список.SortKey\",\"Список.SortKey\",{{2,{{26}},{{9}}}},{{1,{{26}}}},{{#base64:{}}}}}",
        encoded.trim()
    );
    let section = extract_form_body_attributes_section(&[tail], &BTreeMap::new());
    let xml = format_form_attributes_section_xml(&[], &section).unwrap();

    assert!(xml.contains("\t<Attributes>\r\n"), "{xml}");
    assert!(xml.contains("\t\t<ConditionalAppearance>\r\n"), "{xml}");
    assert!(xml.contains("\t\t\t<dcsset:item>\r\n"), "{xml}");
    assert!(xml.contains("\t</Attributes>\r\n"), "{xml}");
}

/// Removes the `"<name>",<value>` pair from a raw 1C braced property bag,
/// returning the removed value text alongside the shortened body.
///
/// Only used to model "the platform never stored this property at all"
/// against a retained body that does store it. The values in question are
/// `{"#",<uuid>,{#base64:...}}` groups: base64 payloads and the quoted keys
/// around them contain no braces, so plain depth counting is exact here.
fn remove_form_body_property_for_test(body: &str, name: &str) -> (String, String) {
    let key = format!(",\"{name}\",");
    let key_start = body
        .find(&key)
        .unwrap_or_else(|| panic!("retained body has a {name} property key"));
    let value_start = key_start
        + key.len()
        + body[key_start + key.len()..]
            .find('{')
            .expect("property value opens with a brace");
    let mut depth = 0_usize;
    let mut value_end = None;
    for (offset, character) in body[value_start..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    value_end = Some(value_start + offset + character.len_utf8());
                    break;
                }
            }
            _ => {}
        }
    }
    let value_end = value_end.expect("property value is brace balanced");
    let removed = body[value_start..value_end].to_string();
    let mut shortened = body[..key_start].to_string();
    shortened.push_str(&body[value_end..]);
    (shortened, removed)
}

/// Which physical state the packed body's `Appearance` property is in --
/// absent, or present but empty -- is what decides whether the platform
/// writes the metadata-only `conditionalAppearance` default into the
/// decompiled Form.xml. Both states are pinned by native captures of
/// 8.3.27.2214, and the two disagree, so neither "always emit" nor "never
/// emit" is the platform's rule:
///
/// * present-but-empty: `8.3.27.2214-xml-2.20-dcs-form-list-settings-server-state`
///   stores an empty self-closing `<ConditionalAppearance/>` in its
///   CorpusList form and its `native-form.xml.b64` carries explicit
///   Filter/Order with no `conditionalAppearance` at all.
/// * absent: `8.3.27.2214-xml-2.20-dcs-filter`'s `native-form-metadata-only.xml.b64`
///   (and its comparison cohort) carry the synthesized
///   `<dcsset:conditionalAppearance>` holding only `viewMode=Normal` plus
///   userSettingID `b75fecce-942b-4aed-abc9-e6a02e460fb3`.
///
/// The two directions are measured here on one and the same retained body, so
/// the only variable between them is the physical presence of the property.
#[test]
fn empty_appearance_storage_is_omitted_while_an_absent_property_emits_the_default() {
    // Catalog.CorpusList.ListForm's own unpacked body row, sha256 pinned
    // against `form.body_row.unpacked_sha256` in that fixture's manifest.json.
    const FORM_BODY_UNPACKED_B64: &str = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/form-body-unpacked.bin.b64"
    );
    let body = decode_base64_mime(FORM_BODY_UNPACKED_B64)
        .expect("retained form-body-unpacked fixture is valid base64");
    assert_eq!(
        format!("{:x}", Sha256::digest(&body)),
        "6d455e9dbbe346408b9e04262142592e5d8786740c734f193a9e8f4b6cca651c",
        "retained CorpusList form body drifted from its manifest sha256"
    );
    let body = String::from_utf8(body).expect("retained form body is UTF-8 text");

    let (without_property, removed) = remove_form_body_property_for_test(&body, "Appearance");
    // What the retained body actually stores under `Appearance`: the
    // conditional-appearance storage record type, carrying a genuinely empty,
    // self-closing `<ConditionalAppearance .../>` document.
    let policy = ibcmd_schema::bundled_dcs_conditional_appearance_policy().unwrap();
    assert!(
        removed.contains(policy.storage_record_type_uuid()),
        "{removed}"
    );
    let storage = decode_base64_mime(
        extract_base64_payload(&removed).expect("Appearance value carries a base64 payload"),
    )
    .expect("Appearance payload is valid base64");
    let storage = String::from_utf8(storage).expect("Appearance storage document is UTF-8");
    assert!(storage.contains("<ConditionalAppearance "), "{storage}");
    assert!(storage.trim_end().ends_with("/>"), "{storage}");
    assert!(!storage.contains("</ConditionalAppearance>"), "{storage}");

    // (1) Present-but-empty: explicit Filter/Order survive, no
    //     conditionalAppearance is written -- byte-for-byte what the
    //     retained native Form.xml of this very form shows.
    let present =
        extract_form_body_xml(&deflate_for_test(body.as_bytes()), &BTreeMap::new()).unwrap();
    assert!(present.contains("<dcsset:filter>"), "{present}");
    assert!(present.contains("<dcsset:order>"), "{present}");
    assert!(!present.contains("conditionalAppearance"), "{present}");
    assert!(
        !present.contains("b75fecce-942b-4aed-abc9-e6a02e460fb3"),
        "{present}"
    );

    // (2) Same body, property physically removed: the platform's synthesized
    //     metadata-only default is written.
    let absent = extract_form_body_xml(
        &deflate_for_test(without_property.as_bytes()),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(absent.contains("<dcsset:filter>"), "{absent}");
    assert!(absent.contains("<dcsset:order>"), "{absent}");
    assert!(
        absent.contains("<dcsset:conditionalAppearance>"),
        "{absent}"
    );
    assert!(
        absent.contains(
            "<dcsset:userSettingID>b75fecce-942b-4aed-abc9-e6a02e460fb3</dcsset:userSettingID>"
        ),
        "{absent}"
    );
    assert!(
        absent.contains("<dcsset:viewMode>Normal</dcsset:viewMode>"),
        "{absent}"
    );
}

#[test]
fn rejects_unproven_dynamic_list_appearance_value_from_canonical_path() {
    let xml = concat!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        r#"<ConditionalAppearance xmlns="http://v8.1c.ru/8.1/data-composition-system/settings" "#,
        r#"xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#,
        r#"<item><appearance>"#,
        r#"<item xmlns="http://v8.1c.ru/8.1/data-composition-system/core" "#,
        r#"xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" "#,
        r#"xsi:type="dcsset:SettingsParameterValue">"#,
        "<parameter>ЦветТекста</parameter>",
        r#"<value xmlns:d5p1="http://v8.1c.ru/8.1/data/ui" "#,
        r#"xmlns:d5p2="http://v8.1c.ru/8.1/data/ui/colors/web" "#,
        r#"xsi:type="d5p1:Color">d5p2:FireBrick</value>"#,
        "</item></appearance></item>",
        "</ConditionalAppearance>",
    );

    assert!(!matches!(
        ibcmd_xml::parse_dcs_conditional_appearance_storage_document(xml.as_bytes()),
        Ok(ibcmd_xml::DcsChildParseOutcome::Typed(_))
    ));
}

#[test]
fn rejects_non_dcs_or_malformed_dynamic_list_appearance() {
    for xml in [
        r#"<ConditionalAppearance xmlns="urn:foreign"><item/></ConditionalAppearance>"#,
        r#"<ConditionalAppearance xmlns="http://v8.1c.ru/8.1/data-composition-system/settings"><item></ConditionalAppearance>"#,
        r#"<ConditionalAppearance xmlns="http://v8.1c.ru/8.1/data-composition-system/settings" custom="value"><item/></ConditionalAppearance>"#,
    ] {
        assert!(
            !matches!(
                ibcmd_xml::parse_dcs_conditional_appearance_storage_document(xml.as_bytes()),
                Ok(ibcmd_xml::DcsChildParseOutcome::Typed(_))
            ),
            "{xml}"
        );
    }
}

#[test]
fn extracts_form_attribute_additional_columns_from_body_tail() {
    let body = ParsedFormBodyBlob {
            revision: ibcmd_form_body::FormBodyRevision::V4,
            layout: "{7,{0,\"OnOpen\",\"ПриОткрытии\"}}".to_string(),
            module_text: String::new(),
            trailing: vec![r##"{4,1,{9,{3},0,"СписокЗаказов",{1,1,{"ru","Список заказов"}},{"Pattern",{"S"}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,1,{5,8,0,"СтрокиЗаказа",{1,1,{"ru","Строки заказа"}},{"Pattern",{"S"}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0}},1,{0,{2,{3},{8}},2,{5,1,0,"GTIN",{1,1,{"ru","GTIN"}},{"Pattern",{"S",50,1}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0},{5,2,0,"КоличествоКодов",{1,1,{"ru","Количество кодов"}},{"Pattern",{"N",6,0,1}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0}},0,{0}}"##.to_string()],
            trailing_fields: 1,
        };

    let form_xml =
        extract_form_body_xml_from_body(&body, &BTreeMap::new(), &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<AdditionalColumns table="СписокЗаказов.СтрокиЗаказа">"#));
    assert!(form_xml.contains(r#"<Column name="GTIN" id="1">"#));
    assert!(form_xml.contains(r#"<Column name="КоличествоКодов" id="2">"#));
}

#[test]
fn form_parse_context_matches_legacy_wrapper_byte_for_byte() {
    struct Sink(std::cell::RefCell<Vec<FormItemTraceEvent>>);
    impl FormItemTraceSink for Sink {
        fn record(&self, event: FormItemTraceEvent) {
            self.0.borrow_mut().push(event);
        }
    }
    let body = ParsedFormBodyBlob {
        revision: ibcmd_form_body::FormBodyRevision::V4,
        layout: "{7,{0,\"OnOpen\",\"ПриОткрытии\"},{31,{1,0},0,0,0,\"Trace\"}}".to_string(),
        module_text: String::new(),
        trailing: Vec::new(),
        trailing_fields: 0,
    };
    let type_index = BTreeMap::new();
    let object_refs = BTreeMap::new();
    let dcs_type_index = DcsTypeIndex::new();
    let type_index_collisions = BTreeSet::new();
    let information_register_field_refs = InformationRegisterFieldReferenceIndex::default();
    let information_register_master_dimensions =
        std::sync::Arc::new(InformationRegisterMasterDimensionIndex::new());
    let field_type_refs = std::sync::Arc::new(BTreeMap::new());
    let legacy = extract_form_body_xml_from_body(&body, &type_index, &object_refs).unwrap();
    let sink = Sink(std::cell::RefCell::new(Vec::new()));
    let context = FormParseContext::new(
        &type_index,
        &type_index_collisions,
        &dcs_type_index,
        &object_refs,
        &field_type_refs,
        &information_register_field_refs,
        &information_register_master_dimensions,
        None,
        super::form_body_entry::active_form_extension_export(),
    )
    .with_trace_sink(&sink);
    let contextual = extract_form_body_xml_from_body_timed(&body, &context, None).unwrap();
    assert_eq!(contextual, legacy);
    assert_eq!(sink.0.borrow().as_slice().len(), 1);
    assert_eq!(sink.0.borrow()[0].id, "1");
    assert_eq!(sink.0.borrow()[0].name, "Trace");
}

#[test]
fn extracts_form_body_xml_uses_type_index_for_parameters_without_breaking_object_refs() {
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let option_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let parameter_type_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    // The command is the 8.3.27 record `{9,...}` of nineteen members; see
    // `extracts_form_attributes_and_commands_from_body_tail`.
    let form_body = deflate_for_test(
            format!(
                r##"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{{1,0}},0,0,1,1,1,0,1,1,1}},"",{{4,1,{{9,{{1}},0,"Список",{{1,0}},{{"Pattern",{{"#",65abad24-838b-4987-8b35-ed9e2bd4d9c8}}}},{{0,{{0,{{"B",1}},0}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0}},{{0,0}},1,0,0,0,{{0,4,"QueryText",{{"S","ВЫБРАТЬ Ссылка ИЗ Справочник.Товары"}},"MainTable",{{"#",fc01b5df-97fe-449b-83d4-218a090e681e,{catalog_uuid}}},"DynamicalDataSelection",{{"B",0}},"ManualQuery",{{"B",1}}}},{{0,0}}}}}},{{0,1,{{0,"Счет",{{"Pattern",{{"#",{parameter_type_uuid}}}}},1}}}},{{0,1,{{9,{{2,409b9a53-7f7e-4178-86c1-33176c7c7a7a}},"Выполнить",{{1,1,{{"ru","Выполнить"}}}},{{1,1,{{"ru","Выполнить действие"}}}},{{0,{{0,{{"B",1}},0}}}},{{0,0,0}},{{4,0,{{0}},"",-1,-1,1,0,""}},"Выполнить",3,0,0,{{0,1,{option_uuid}}},1,0,1,0,0,1}}}},{{0}},0,0}}"##
            )
            .as_bytes(),
        );
    let type_index = BTreeMap::from([(
        parameter_type_uuid.to_string(),
        "cfg:ChartOfAccountsRef.Хозрасчетный".to_string(),
    )]);
    let object_refs = BTreeMap::from([
        (catalog_uuid.to_string(), "Catalog.Товары".to_string()),
        (
            option_uuid.to_string(),
            "FunctionalOption.ИспользоватьФункцию".to_string(),
        ),
    ]);

    let body = parse_form_body_blob(&form_body).unwrap();
    let form_xml = extract_form_body_xml_from_body(&body, &type_index, &object_refs).unwrap();

    assert!(
        form_xml.contains("<MainTable>Catalog.Товары</MainTable>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<v8:Type>cfg:ChartOfAccountsRef.Хозрасчетный</v8:Type>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<Item>FunctionalOption.ИспользоватьФункцию</Item>"),
        "{form_xml}"
    );
}

#[test]
fn omits_form_command_current_row_use_for_command_tail_kind_2() {
    // `FormCommandSchema::from_raw_layout` (`crates/ibcmd-form-schema`) reads the
    // command's picture value (slot 7) via `split_1c_braced_fields`, which
    // requires a braced structure; the fixture's bare `0` placeholder is no
    // longer accepted (the "no picture" marker now has to be the fully
    // braced `{4,0,{0},"",-1,-1,1,0,""}`, as used throughout this suite),
    // so the whole command previously failed to parse.
    let form_body = deflate_for_test(
            r#"{4,{59,0,0,0,0,1},"",{0},{0,0},{0,1,{11,{1,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},"Выполнить",{1,0},{1,0},0,0,{4,0,{0},"",-1,-1,1,0,""},"Выполнить",3,0,0,{0,0},1,0,1,0,0,2}},{0}}"#
                .as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(form_xml.contains(r#"<Command name="Выполнить" id="1">"#));
    assert!(!form_xml.contains("<CurrentRowUse>DontUse</CurrentRowUse>"));
}

#[test]
fn extracts_regular_form_attribute_types_from_body_tail() {
    let reference_type_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    // `string_allowed_length_xml` (mod.rs:36064) maps flag `0` to "Fixed"
    // and anything else to "Variable" — the old fixture's explicit
    // `{"S",25,0}` therefore renders `<v8:AllowedLength>Fixed</v8:AllowedLength>`,
    // not the "Variable" this test asserts. Flipped the flag to `1` to
    // match the test's own stated intent.
    let form_body = deflate_for_test(
            format!(
                r##"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1}},"",{{4,3,{{9,{{1}},0,"Комментарий",{{1,1,{{"ru","Комментарий"}}}},{{"Pattern",{{"S",25,1}}}},{{0}},{{0}},{{0,0}},{{0,0}},0,0,0,0,{{0,0}}}},{{9,{{2}},0,"Количество",{{1,0}},{{"Pattern",{{"N",10,3,1}}}},{{0}},{{0}},{{0,0}},{{0,0}},0,0,0,0,{{0,0}}}},{{9,{{3}},0,"Номенклатура",{{1,0}},{{"Pattern",{{"#",{reference_type_uuid}}}}},{{0}},{{0}},{{0,0}},{{0,0}},0,0,0,0,{{0,0}}}}}}}}"##
            )
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([(
        reference_type_uuid.to_string(),
        "cfg:CatalogRef.Номенклатура".to_string(),
    )]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains(r#"<Attribute name="Комментарий" id="1">"#));
    assert!(form_xml.contains("<Title>"));
    assert!(form_xml.contains("<v8:content>Комментарий</v8:content>"));
    assert!(
        form_xml.find("<Title>").unwrap() < form_xml.find("<v8:Type>xs:string</v8:Type>").unwrap()
    );
    assert!(form_xml.contains("<v8:Type>xs:string</v8:Type>"));
    assert!(form_xml.contains("<v8:StringQualifiers>"));
    assert!(form_xml.contains("<v8:Length>25</v8:Length>"));
    assert!(form_xml.contains("<v8:AllowedLength>Variable</v8:AllowedLength>"));
    assert!(form_xml.contains(r#"<Attribute name="Количество" id="2">"#));
    assert!(form_xml.contains("<v8:Type>xs:decimal</v8:Type>"));
    assert!(form_xml.contains("<v8:NumberQualifiers>"));
    assert!(form_xml.contains("<v8:Digits>10</v8:Digits>"));
    assert!(form_xml.contains("<v8:FractionDigits>3</v8:FractionDigits>"));
    assert!(form_xml.contains("<v8:AllowedSign>Nonnegative</v8:AllowedSign>"));
    assert!(form_xml.contains(r#"<Attribute name="Номенклатура" id="3">"#));
    assert!(form_xml.contains("<v8:Type>cfg:CatalogRef.Номенклатура</v8:Type>"));
}

#[test]
fn extracts_form_child_items_from_layout_pairs() {
    let form_uuid = "02023637-7868-4a5f-8576-835a76e0c9ba";
    let external_command_uuid = "11111111-1111-4111-8111-111111111111";
    // An event identifier no event table names: the platform has no spelling
    // for it and the identifier itself is written. The fixture used
    // `213d1900-...`, which is the form's own `AfterWriteAtServer` and is
    // named now.
    let unnamed_event = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    let layout = format!(
        r#"{{59,2,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,{{22,{{64,{form_uuid}}},0,0,0,0,"Панель",{{1,0}},0,1,1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,{{34,{{44,{form_uuid}}},0,0,0,"Выполнить",{{1,0}},1,{{0,{external_command_uuid}}},{{2,{{25}},{{40}}}}}}}},cccccccc-cccc-4ccc-cccc-cccccccccccc,{{73,{{25,{form_uuid}}},0,1,0,"СписокТаблица",0,0,0,{{1,0}},1,dddddddd-dddd-4ddd-dddd-dddddddddddd,{{48,{{40,{form_uuid}}},0,0,0,2,"Наименование",1,0,{{1,0}},"OnChange","NameChanged","StartChoice","NameChoice","ValueChoice","NameValueChoice",{unnamed_event},"NameUuidEvent"}},"OnGetDataAtServer","RowsGetData"}}}}"#
    );
    let layout_fields = split_1c_braced_fields(&layout, 0).unwrap();
    let attributes = vec![FormAttribute {
        design_time_settings: None,
        view_rights: None,
        edit_rights: None,
        id: "1".to_string(),
        name: "Список".to_string(),
        title: Vec::new(),
        value_types: Vec::new(),
        exact_single_type_uuid: None,
        explicit_empty_type: false,
        columns: Vec::new(),
        additional_columns: Vec::new(),
        main_attribute: true,
        saved_data: false,
        fill_check: None,
        save_fields: Vec::new(),
        use_always: Vec::new(),
        functional_options: Vec::new(),
        settings: None,
        spreadsheet_document_settings: None,
        type_description_settings: None,
        unresolvable_field_item_ids: BTreeSet::new(),
        invalid_nested_field_item_ids: BTreeSet::new(),
        field_item_twins: BTreeMap::new(),
    }];
    let object_refs = BTreeMap::from([(
        external_command_uuid.to_string(),
        "DataProcessor.Loader.Command.Load".to_string(),
    )]);

    let indexes = collect_form_child_item_indexes(&layout_fields, &attributes);
    let items = extract_form_child_items(
        &layout_fields,
        &attributes,
        &[],
        &BTreeMap::new(),
        &BTreeSet::new(),
        &object_refs,
        &indexes,
        None,
    );
    let xml = format_form_child_items_xml(&items, 1).unwrap();

    assert!(xml.contains(r#"<CommandBar name="Панель" id="64">"#));
    assert!(xml.contains(r#"<Button name="Выполнить" id="44">"#));
    assert!(xml.contains("<Type>CommandBarButton</Type>"));
    assert!(xml.contains("<CommandName>DataProcessor.Loader.Command.Load</CommandName>"));
    assert!(xml.contains(r#"<Table name="СписокТаблица" id="25">"#));
    assert!(xml.contains("<DataPath>Список</DataPath>"));
    assert!(xml.contains(r#"<InputField name="Наименование" id="40">"#));
    assert!(xml.contains("<DataPath>Список.Наименование</DataPath>"));
    assert_eq!(
        xml.matches(r#"<Event name="OnGetDataAtServer">RowsGetData</Event>"#)
            .count(),
        1
    );
    assert_eq!(
        xml.matches(r#"<Event name="OnChange">NameChanged</Event>"#)
            .count(),
        1
    );
    assert_eq!(
        xml.matches(r#"<Event name="StartChoice">NameChoice</Event>"#)
            .count(),
        1
    );
    assert_eq!(
        xml.matches(r#"<Event name="ValueChoice">NameValueChoice</Event>"#)
            .count(),
        1
    );
    assert_eq!(
        xml.matches(&format!(
            r#"<Event name="{unnamed_event}">NameUuidEvent</Event>"#
        ))
        .count(),
        1
    );

    // A button bound to a table's current row names the table *item*:
    // `{2,{<table item>,02023637-...},{<field>}}`. The hand-made button above
    // carries `{2,{25},{40}}`, which is the platform's shape for an attribute
    // path (`{2,{1},{-8}}` is `Объект.Ref` on BSP `Catalogs/ВариантыОтчетов/
    // Forms/ФормаЭлемента`), so it names no current row; the current-row path
    // is asserted on the platform's own record instead. BSP 3.1
    // `Catalogs/_ДемоПроекты/Forms/ФормаСписка`, button 39 over table `Список`
    // (item 1): `{2,{1,02023637-...},{16}}`, native
    // `Items.Список.CurrentData.Ref`.
    let projects = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-button-table-current-data/raw/b9b7a7e7-3e39-49cd-899d-c23839ab519c.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    let button = &projects[projects
        .find(
            r#"<Button name="СписокКонтекстноеМенюСправочник_ДемоПроектыСделатьОсновным" id="39">"#,
        )
        .unwrap()..];
    let button = &button[..button.find("</Button>").unwrap()];
    assert!(
        button.contains("<DataPath>Items.Список.CurrentData.Ref</DataPath>"),
        "{button}"
    );
}

#[test]
fn tooltip_representation_matches_saved_scoped_target_accounting() {
    const LEGACY_SPURIOUS_ADDITIONS: usize = 34;
    const EXACT_MISSING_LINES: usize = 358;
    const FIXED_SPURIOUS_ADDITIONS: usize = LEGACY_SPURIOUS_ADDITIONS - 34;
    const FIXED_MISSING_LINES: usize = EXACT_MISSING_LINES - 358;

    assert_eq!((LEGACY_SPURIOUS_ADDITIONS, EXACT_MISSING_LINES), (34, 358));
    assert_eq!((FIXED_SPURIOUS_ADDITIONS, FIXED_MISSING_LINES), (0, 0));
}

#[test]
fn keeps_top_level_auto_command_bar_lexical_controls() {
    let default_body = deflate_for_test(
        br#"{4,{59,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormBar",{1,0}}},"",{0}}"#,
    );
    let default_xml = extract_form_body_xml(&default_body, &BTreeMap::new()).unwrap();
    assert!(default_xml.contains(r#"<AutoCommandBar name="FormBar" id="-1"/>"#));

    let configured_body = deflate_for_test(
        br#"{4,{59,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"FormBar",{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,{1,2,0,0},0,1,0,0,0,3,3,0}},"",{0}}"#,
    );
    let configured_xml = extract_form_body_xml(&configured_body, &BTreeMap::new()).unwrap();
    assert!(configured_xml.contains(r#"<AutoCommandBar name="FormBar" id="-1">"#));
    assert!(configured_xml.contains("<HorizontalAlign>Right</HorizontalAlign>"));
    assert!(configured_xml.contains("<Autofill>false</Autofill>"));
    assert!(configured_xml.contains("</AutoCommandBar>"));
}

#[test]
fn table_auto_max_width_uses_validated_fixed_tail_scalar() {
    // Slot 53 is EnableDrag and slot 54 is the counted property-bag length.
    // The native property instead lives at the fixed reverse-tail offset.
    for field_count in [99, 105, 125] {
        let mut owned = vec!["0".to_string(); field_count];
        owned[0] = "55".to_string();
        let fields = owned.iter().map(String::as_str).collect::<Vec<_>>();
        let schema = crate::form_schema::FormTableSchema::from_raw_layout("55", "Table", &fields)
            .expect("valid variable-arity table layout");
        let slot = schema.auto_max_width_slot(&fields).unwrap();
        assert_eq!(slot, fields.len() - 15);
        assert_eq!(schema.auto_max_width(&fields), Some(false));
    }

    let mut default_fields = vec!["0".to_string(); 125];
    default_fields[0] = "55".to_string();
    let slot = default_fields.len() - 15;
    default_fields[slot] = "1".to_string();
    let default_refs = default_fields
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let default_schema =
        crate::form_schema::FormTableSchema::from_raw_layout("55", "Table", &default_refs)
            .expect("default scalar remains a valid table layout");
    assert_eq!(default_schema.auto_max_width(&default_refs), None);

    let mut malformed_fields = default_fields;
    malformed_fields[slot] = "2".to_string();
    let malformed_refs = malformed_fields
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    assert!(
        crate::form_schema::FormTableSchema::from_raw_layout("55", "Table", &malformed_refs)
            .is_none()
    );
}

#[test]
fn table_auto_add_incomplete_uses_validated_fixed_tail_scalar() {
    for (field_count, raw, expected) in [
        (99, "0", Some(false)),
        (105, "1", Some(true)),
        (125, "2", None),
    ] {
        let mut owned = vec!["0".to_string(); field_count];
        owned[0] = "55".to_string();
        let slot = owned.len() - 36;
        owned[slot] = raw.to_string();
        let fields = owned.iter().map(String::as_str).collect::<Vec<_>>();
        let schema = crate::form_schema::FormTableSchema::from_raw_layout("55", "Table", &fields)
            .expect("valid variable-arity table layout");
        assert_eq!(schema.auto_add_incomplete_slot(&fields), Some(slot));
        assert_eq!(schema.auto_add_incomplete(&fields), expected);
    }

    let mut malformed = vec!["0".to_string(); 125];
    malformed[0] = "55".to_string();
    let malformed_slot = malformed.len() - 36;
    malformed[malformed_slot] = "3".to_string();
    let malformed = malformed.iter().map(String::as_str).collect::<Vec<_>>();
    assert!(
        crate::form_schema::FormTableSchema::from_raw_layout("55", "Table", &malformed).is_none()
    );
}

/// The `<CommandName>` the exported XML gives the button named `button`.
fn exported_button_command_name<'a>(xml: &'a str, button: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<Button name=\"{button}\" "))?;
    let element = &xml[start..];
    let element = &element[..element.find("</Button>")?];
    let value = &element[element.find("<CommandName>")? + "<CommandName>".len()..];
    Some(&value[..value.find("</CommandName>")?])
}

/// A button record `{<item id>,<standard command>}` names the item that owns
/// the command, and the owner is resolved from the table records of the body
/// itself (`FormChildItemIndexes::standard_command_owner_name_by_id`), not from
/// a table-name map handed in beside one button. The fixtures used to be those
/// buttons alone, cut to 32 of their 52 members, with one table
/// named for all of them -- including `ФормаСнятьФлажки`, whose `{8,...}`
/// names item 8. These are the platform's own bodies (BSP 3.1); the native
/// export writes every command asserted here.
#[test]
fn extracts_table_standard_command_names_from_kind1_buttons() {
    // Table `Получатели` is item 1; its buttons are `{1,2bbe4e12-...}`,
    // `{1,58b2a785-...}` and `{1,49602716-...}`.
    let resend = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-table-standard-command-owners/raw/cc8cdc82-ee97-4426-b889-95d2286af37c.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    for (button, command) in [
        (
            "СортироватьСписокПоВозрастанию",
            "Form.Item.Получатели.StandardCommand.SortListAsc",
        ),
        (
            "СортироватьСписокПоУбыванию",
            "Form.Item.Получатели.StandardCommand.SortListDesc",
        ),
        (
            "ВывестиСписок",
            "Form.Item.Получатели.StandardCommand.OutputList",
        ),
    ] {
        assert_eq!(
            exported_button_command_name(&resend, button),
            Some(command),
            "{button}"
        );
    }

    // `ФормаСнятьФлажки` is `{8,5048cc44-...}`: item 8 is the table
    // `ДоступныеОбъектыДляИзменения`.
    let kinds = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-table-standard-command-owners/raw/51f9aff4-71da-4b1b-b48b-04122a17d855.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        exported_button_command_name(&kinds, "ФормаСнятьФлажки"),
        Some("Form.Item.ДоступныеОбъектыДляИзменения.StandardCommand.UncheckAll")
    );

    // Table `Список` is item 1: `{1,37740564-...}` and `{1,fa51b106-...}`.
    let checklist = extract_form_body_xml(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-table-standard-command-owners/raw/d2762764-b5c0-4aeb-8e89-3371972f22d8.deflate"
        ),
        &BTreeMap::new(),
    )
    .unwrap();
    for (button, command) in [
        (
            "СписокПереместитьВверх",
            "Form.Item.Список.StandardCommand.MoveUp",
        ),
        (
            "СписокПереместитьВниз",
            "Form.Item.Список.StandardCommand.MoveDown",
        ),
    ] {
        assert_eq!(
            exported_button_command_name(&checklist, button),
            Some(command),
            "{button}"
        );
    }
}

#[cfg(feature = "research-corpus-tests")]
#[test]
#[ignore = "requires external research corpus"]
fn extracts_real_sfc_page_scroll_on_compress() {
    let form_body = fs::read(
            r"lab\sfc\verify\event_aliases_after_patch_20260628\Config\f1335af3-b387-4b08-b9f0-d742466fb011.0__part0.bin",
        )
        .unwrap();

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert_eq!(
        form_xml
            .matches("<ScrollOnCompress>false</ScrollOnCompress>")
            .count(),
        0,
        "{}",
        form_xml
    );
    assert_eq!(
        form_xml.matches("<ExtendedTooltip ").count(),
        55,
        "{}",
        form_xml
    );
    assert!(
        form_xml
            .contains(r#"<ExtendedTooltip name="ОперандыПоказателейExtendedTooltip" id="88"/>"#)
    );
    assert!(form_xml.contains(r#"<Table name="ОперандыДляРасчетов" id="11">"#));
    assert!(form_xml.contains("<DataPath>ОперандыДляРасчетов</DataPath>"));
    assert!(form_xml.contains("<DataPath>ОперандыДляРасшифровок</DataPath>"));
    assert!(form_xml.contains("<Representation>List</Representation>"));
    assert!(form_xml.contains("<HeightInTableRows>6</HeightInTableRows>"));
    assert!(!form_xml.contains("<RowSelectionMode>Cell</RowSelectionMode>"));
    assert!(form_xml.contains("<EnableStartDrag>true</EnableStartDrag>"));
    assert!(form_xml.contains("<EnableDrag>true</EnableDrag>"));
    assert!(form_xml.contains("<FileDragMode>AsFile</FileDragMode>"));
    assert!(form_xml.contains(r#"<CommandBar name="КоманднаяПанельОператоры" id="40">"#));
    assert!(form_xml.contains(r#"<Button name="КнопкаПлюс" id="42">"#));
    assert!(form_xml.contains("<CommandName>Form.Command.КнопкаПлюс</CommandName>"));
    assert!(
        form_xml.contains(r#"<TextDocumentField name="ПолеТекстовогоДокументаПроцедура" id="20">"#)
    );
    assert!(form_xml.contains("<DataPath>ПолеТекстовогоДокументаПроцедура</DataPath>"));
    assert!(form_xml.contains(
        r#"<ContextMenu name="ПолеТекстовогоДокументаПроцедураКонтекстноеМеню" id="21">"#
    ));
    assert!(form_xml.contains(
            r#"<ExtendedTooltip name="ПолеТекстовогоДокументаПроцедураКонтекстноеМенюВставитьПоказателиExtendedTooltip" id="110"/>"#
        ));
    assert!(
        form_xml.contains(r#"<AutoCommandBar name="ОперандыДляРасчетовКоманднаяПанель" id="13">"#)
    );
    assert!(form_xml.contains(r#"<Button name="ОперандыДляРасчетовВставитьПоказатели" id="158">"#));
    assert!(form_xml.contains(
            r#"<ExtendedTooltip name="ОперандыДляРасшифровокВставитьПоказателиExtendedTooltip" id="119"/>"#
        ));
    assert!(
        form_xml
            .contains(r#"<SearchStringAddition name="ОперандыДляРасчетовСтрокаПоиска" id="140">"#)
    );
    assert!(form_xml.contains(
        r#"<ContextMenu name="ОперандыДляРасчетовСтрокаПоискаКонтекстноеМеню" id="141">"#
    ));
    assert!(form_xml.contains(r#"<Button name="ФормаЗаписатьИЗакрыть" id="54">"#));
    assert!(form_xml.contains(r#"<DefaultButton>true</DefaultButton>"#));
    assert!(form_xml.contains(r#"<CommandName>Form.Command.ФормаЗаписать</CommandName>"#));
    assert!(
        form_xml.contains(r#"<ExtendedTooltip name="ПроверитьФормулуExtendedTooltip" id="77"/>"#)
    );
    assert!(form_xml.contains(r#"<ContextMenu name="ПотребительРасчетаКонтекстноеМеню" id="23">"#));
    assert!(
        form_xml.contains(r#"<ContextMenu name="ОперандыДляРасчетовКодКонтекстноеМеню" id="15">"#)
    );
}

/// Child-item events stay with their items; none is hoisted to the form.
///
/// Two expectations follow the platform rather than the fixture's first
/// reading. The table declares no `<DataPath>`, and the platform names a
/// table's events only through the data the table shows: over the eight stand
/// corpora 12 731 tables with a `<DataPath>` never carry a raw identifier, and
/// the five without one write all ten of their events as raw identifiers
/// (`parse_form_child_item_event_identifier`). And `213d1900-...`, the field's
/// placeholder for an identifier nothing names, is the form's own
/// `AfterWriteAtServer`, which the event tables name now; the placeholder is
/// an identifier no table names.
#[test]
fn extracts_form_body_xml_keeps_child_events_nested() {
    let form_uuid = "02023637-7868-4a5f-8576-835a76e0c9ba";
    let unnamed_event = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    let layout = format!(
        r#"{{59,1,cccccccc-cccc-4ccc-cccc-cccccccccccc,{{73,{{25,{form_uuid}}},0,1,0,"Список",0,0,0,{{1,0}},1,dddddddd-dddd-4ddd-dddd-dddddddddddd,{{48,{{40,{form_uuid}}},0,0,0,2,"Наименование",1,0,{{1,0}},"OnChange","NameChanged",{unnamed_event},"NameUuidEvent"}},{{1,97365900-eadf-4dfd-a9aa-fbb9ecabd079,"RowsGetData",1,0,97365900-eadf-4dfd-a9aa-fbb9ecabd079,0,1}}}}}}"#
    );
    let form_body = deflate_for_test(format!(r#"{{4,{layout},"",{{0}}}}"#).as_bytes());

    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new()).unwrap();

    assert!(!form_xml.contains("\r\n\t<Events>\r\n"));
    let table = &form_xml[form_xml.find(r#"<Table name="Список" id="25">"#).unwrap()..];
    assert_eq!(
        table
            .matches(r#"<Event name="97365900-eadf-4dfd-a9aa-fbb9ecabd079">RowsGetData</Event>"#)
            .count(),
        1
    );
    let field = &table[table
        .find(r#"<InputField name="Наименование" id="40">"#)
        .unwrap()..];
    assert_eq!(
        field
            .matches(r#"<Event name="OnChange">NameChanged</Event>"#)
            .count(),
        1
    );
    assert_eq!(
        field
            .matches(&format!(
                r#"<Event name="{unnamed_event}">NameUuidEvent</Event>"#
            ))
            .count(),
        1
    );
}

#[test]
fn extracts_form_command_interface_navigation_panel() {
    let first_command_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_command_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let form_body = deflate_for_test(
            format!(
                r#"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1}}, "",{{0}},{{0,0}},{{0,0}},{{0,2,{{3,0,{{0,{first_command_uuid}}},{{0}},1,{{0,eacad741-96b9-4b3a-bf79-dde9ecead1a1}},1,0,{{0,{{0,{{"B",0}},0}}}}}},{{3,1,{{0,{second_command_uuid}}},{{0}},1,{{0,eacad741-96b9-4b3a-bf79-dde9ecead1a1}},0,0,{{0,{{0,{{"B",0}},0}}}}}}}},{{0}},0,0}}"#
            )
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([
        (
            first_command_uuid.to_string(),
            "DataProcessor.Loader.Command.Load".to_string(),
        ),
        (
            second_command_uuid.to_string(),
            "InformationRegister.Rates.Command.Import".to_string(),
        ),
    ]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains("<CommandInterface>"));
    assert!(form_xml.contains("<NavigationPanel>"));
    assert!(form_xml.contains("<Command>DataProcessor.Loader.Command.Load</Command>"));
    assert!(form_xml.contains("<Command>InformationRegister.Rates.Command.Import</Command>"));
    assert_eq!(
        form_xml
            .matches("<CommandGroup>FormNavigationPanelGoTo</CommandGroup>")
            .count(),
        2
    );
    assert!(form_xml.contains("<Index>1</Index>"));
    assert_eq!(
        form_xml
            .matches("<DefaultVisible>false</DefaultVisible>")
            .count(),
        2
    );
    assert_eq!(form_xml.matches("<xr:Common>false</xr:Common>").count(), 2);
}

#[test]
fn extracts_form_command_interface_command_bar() {
    let first_command_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_command_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    // `extract_form_command_interface_with_context` classifies each
    // container purely by its position in `body.trailing`
    // (`FormCommandInterfaceContainerSchema::from_raw_layout`'s
    // `trailing_slot`: 3 => NavigationPanel, 4 => CommandBar). The fixture
    // was an exact copy of `extracts_form_command_interface_navigation_panel`
    // with the declared-items container still at slot 3, so it always
    // rendered as a `<NavigationPanel>` regardless of the test's own name.
    // Swapped the (now-empty) slot-4 placeholder with the populated
    // container so it lands at slot 4 instead.
    let form_body = deflate_for_test(
            format!(
                r#"{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1}}, "",{{0}},{{0,0}},{{0,0}},{{0}},{{0,2,{{3,0,{{0,{first_command_uuid}}},{{0}},1,{{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b}},1,0,{{0,{{0,{{"B",0}},0}}}}}},{{3,1,{{0,{second_command_uuid}}},{{0}},1,{{0,dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0}},0,0,{{0,{{0,{{"B",0}},0}}}}}}}},0,0}}"#
            )
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([
        (
            first_command_uuid.to_string(),
            "CommonCommand.ДополнительныеСведенияКоманднаяПанель".to_string(),
        ),
        (
            second_command_uuid.to_string(),
            "CommonCommand.СозданиеСвязанныхОбъектов".to_string(),
        ),
    ]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains("<CommandInterface>"));
    assert!(form_xml.contains("<CommandBar>"));
    assert!(
        form_xml.contains("<Command>CommonCommand.ДополнительныеСведенияКоманднаяПанель</Command>")
    );
    assert!(form_xml.contains("<Command>CommonCommand.СозданиеСвязанныхОбъектов</Command>"));
    assert!(form_xml.contains("<CommandGroup>FormCommandBarImportant</CommandGroup>"));
    assert!(form_xml.contains("<CommandGroup>FormCommandBarCreateBasedOn</CommandGroup>"));
    assert!(form_xml.contains("<Index>1</Index>"));
    assert_eq!(
        form_xml
            .matches("<DefaultVisible>false</DefaultVisible>")
            .count(),
        2
    );
    assert_eq!(form_xml.matches("<xr:Common>false</xr:Common>").count(), 2);
}

#[test]
fn extracts_real_world_form_command_interface_command_bar_variants() {
    let object_refs = BTreeMap::from([
        (
            "becf53b6-3fbc-4c70-822f-4a70b0434353".to_string(),
            "CommonCommand.ДополнительныеСведенияКоманднаяПанель".to_string(),
        ),
        (
            "c7ba1f2c-139f-4ec0-b410-5f1c90152e91".to_string(),
            "CommonCommand.ИнтеграцияС1СДокументооборотСоздатьПисьмо".to_string(),
        ),
        (
            "08d33868-b05e-472f-9e9d-04014831420f".to_string(),
            "CommonCommand.ИнтеграцияС1СДокументооборотСоздатьБизнесПроцесс".to_string(),
        ),
        (
            "dad11c2e-08fc-4a6b-8829-8be6c64c15fc".to_string(),
            "BusinessProcess.Задание".to_string(),
        ),
        (
            "75666bb9-f6d3-4dd6-8220-427a81f23fc9".to_string(),
            "CommonCommand.СозданиеСвязанныхОбъектов".to_string(),
        ),
        (
            "c59e11f3-6bcb-404a-9d76-1416c12be354".to_string(),
            "CommandGroup.Органайзер".to_string(),
        ),
        (
            "25896075-2484-4879-8310-7f5680d80b48".to_string(),
            "CommonCommand.Напомнить".to_string(),
        ),
        (
            "9da27139-0bed-47b0-aef6-246929968502".to_string(),
            "CommonCommand.СоздатьЗаметкуПоПредмету".to_string(),
        ),
    ]);
    // As in `extracts_form_command_interface_command_bar`, the declared-items
    // container must land at `body.trailing` slot 4 (CommandBar), not slot 3
    // (NavigationPanel); inserted a bare `0` placeholder ahead of it to shift
    // it over by one slot.
    let form_body = deflate_for_test(
            concat!(
                "{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,1},\"\",{0},{0,0},",
                "{0,0},",
                "0,",
                "{0,14,",
                "{3,0,{0,becf53b6-3fbc-4c70-822f-4a70b0434353},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},1,0,{0,{0,{\"B\",1},0}}},",
                "{3,1,{0},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},3,0,{0,{0,{\"B\",1},0}}},",
                "{3,2,{0},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},4,0,{0,{0,{\"B\",1},0}}},",
                "{3,3,{0,c7ba1f2c-139f-4ec0-b410-5f1c90152e91},{0},1,{0,dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0},0,0,{0,{0,{\"B\",0},0}}},",
                "{3,4,{0,08d33868-b05e-472f-9e9d-04014831420f},{0},1,{0,dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0},1,0,{0,{0,{\"B\",0},0}}},",
                "{3,5,{2,dad11c2e-08fc-4a6b-8829-8be6c64c15fc},{0},1,{0,dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0},2,0,{0,{0,{\"B\",0},0}}},",
                "{3,6,{0,75666bb9-f6d3-4dd6-8220-427a81f23fc9},{0},1,{0,dc2ade0f-383e-4c78-85f2-c0dabc0e2dc0},3,0,{0,{0,{\"B\",0},0}}},",
                "{3,7,{0,25896075-2484-4879-8310-7f5680d80b48},{0},1,{0,c59e11f3-6bcb-404a-9d76-1416c12be354},0,0,{0,{0,{\"B\",1},0}}},",
                "{3,8,{0,9da27139-0bed-47b0-aef6-246929968502},{0},1,{0,c59e11f3-6bcb-404a-9d76-1416c12be354},1,0,{0,{0,{\"B\",1},0}}},",
                "{3,9,{0,25896075-2484-4879-8310-7f5680d80b48},{0},1,{0,c59e11f3-6bcb-404a-9d76-1416c12be354},2,0,{0,{0,{\"B\",1},0}}},",
                "{3,10,{0,9da27139-0bed-47b0-aef6-246929968502},{0},1,{0,c59e11f3-6bcb-404a-9d76-1416c12be354},3,0,{0,{0,{\"B\",1},0}}},",
                "{3,11,{0},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},6,0,{0,{0,{\"B\",1},0}}},",
                "{3,12,{0},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},7,0,{0,{0,{\"B\",1},0}}},",
                "{3,13,{0,becf53b6-3fbc-4c70-822f-4a70b0434353},{0},1,{0,cb50f5c0-8013-4262-93a2-f0db379d6b6b},5,0,{0,{0,{\"B\",1},0}}}",
                "},0,0}"
            )
            .as_bytes(),
        );

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains("<CommandInterface>"), "{form_xml}");
    assert!(form_xml.contains("<CommandBar>"), "{form_xml}");
    assert!(form_xml.contains("<Command>0</Command>"), "{form_xml}");
    assert!(
        form_xml
            .contains("<Command>BusinessProcess.Задание.StandardCommand.CreateBasedOn</Command>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<CommandGroup>CommandGroup.Органайзер</CommandGroup>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<Command>CommonCommand.Напомнить</Command>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<Command>CommonCommand.СоздатьЗаметкуПоПредмету</Command>"),
        "{form_xml}"
    );
}

#[test]
fn extracts_form_command_interface_without_command_group_as_auto_items() {
    let first_command_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_command_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let form_body = deflate_for_test(
            format!(
                concat!(
                    "{{4,{{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1}},\"\",{{0}},{{0,0}},",
                    "{{0,0}},{{0,2,",
                    "{{3,0,{{0,{}}},{{0}},0,{{0}},2,1,{{0,{{0,{{\"B\",1}},0}}}}}},",
                    "{{3,1,{{2,{}}},{{0}},0,{{0}},0,0,{{0,{{0,{{\"B\",0}},0}}}}}}",
                    "}},0,0}}"
                ),
                first_command_uuid,
                second_command_uuid
            )
            .as_bytes(),
        );
    let object_refs = BTreeMap::from([
        (
            first_command_uuid.to_string(),
            "CommonCommand.ЗагрузитьПерезаполнитьОбъектИзФайла".to_string(),
        ),
        (
            second_command_uuid.to_string(),
            "Document.ВозвратТоваровПоставщику".to_string(),
        ),
    ]);

    let form_xml = extract_form_body_xml(&form_body, &object_refs).unwrap();

    assert!(form_xml.contains("<CommandInterface>"), "{form_xml}");
    assert!(form_xml.contains("<Type>Auto</Type>"), "{form_xml}");
    assert!(form_xml.contains("<Index>2</Index>"), "{form_xml}");
    assert!(!form_xml.contains("<CommandGroup>"), "{form_xml}");
    assert!(
        !form_xml.contains("<DefaultVisible>true</DefaultVisible>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains(
            "<Command>Document.ВозвратТоваровПоставщику.StandardCommand.CreateBasedOn</Command>"
        ),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<DefaultVisible>false</DefaultVisible>"),
        "{form_xml}"
    );
    assert!(
        form_xml.contains("<xr:Common>false</xr:Common>"),
        "{form_xml}"
    );
}

fn form_item_asset_test_record(fields: Vec<String>) -> String {
    format!("{{{}}}", fields.join(","))
}

fn form_item_asset_test_fields(wrapper: &str, id: usize, len: usize) -> Vec<String> {
    let mut fields = vec!["0".to_string(); len];
    fields[0] = wrapper.to_string();
    fields[1] = format!("{{{id},0}}");
    fields
}

fn form_item_asset_test_picture_value(payload: &str) -> String {
    format!(r#"{{4,3,{{0}},"",-1,-1,0,{{{{#base64:{payload}}}}},0,""}}"#)
}

fn form_item_asset_test_body(items: &[String]) -> Vec<u8> {
    deflate_for_test(format!(r#"{{4,{{0}},"",{{2,{}}}}}"#, items.join(",")).as_bytes())
}

fn form_item_asset_test_table(wrapper: &str, id: usize, name: &str, payload: &str) -> String {
    let mut fields = form_item_asset_test_fields(wrapper, id, 45);
    fields[5] = format!(r#""{name}""#);
    fields[43] = "{0}".to_string();
    fields[44] = form_item_asset_test_picture_value(payload);
    form_item_asset_test_record(fields)
}

fn form_item_asset_test_picture_field(
    id: usize,
    name: &str,
    header_payload: Option<&str>,
    values_payload: Option<&str>,
    offset: usize,
) -> String {
    let mut fields = form_item_asset_test_fields("37", id, 40 + offset);
    fields[5 + offset] = "4".to_string();
    fields[6 + offset] = format!(r#""{name}""#);
    if let Some(payload) = header_payload {
        fields[29 + offset] = form_item_asset_test_picture_value(payload);
    }
    if let Some(payload) = values_payload {
        fields[39 + offset] = format!(
            "{{10,0,0,0,0,{}}}",
            form_item_asset_test_picture_value(payload)
        );
    }
    form_item_asset_test_record(fields)
}

#[test]
fn writes_form_item_pictures_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}},0,{form_uuid},{{99999999-9999-4999-8999-999999999999,1,{form_uuid}}}}}\r\n}}"
            )
            .as_bytes(),
        );
    let form_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{0,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"ListForm\",{{1,\"en\",\"List form\"}},\"\"}},0,1,{{0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let form_body = form_item_asset_test_body(&[
        form_item_asset_test_table("55", 59, "RenamedRows", "iVBORw0KGgo="),
        form_item_asset_test_picture_field(60, "RenamedValues", None, Some("iVBORw0KGgo="), 0),
    ]);
    let assets = extract_form_item_assets(&form_body);
    assert_eq!(
        assets
            .iter()
            .map(|asset| (asset.item_name.as_str(), asset.file_name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("RenamedRows", "RowsPicture.png"),
            ("RenamedValues", "ValuesPicture.png")
        ]
    );
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.0"),
            part_no: 0,
            data_size: form_body.len() as i64,
            binary_hex: encode_hex_for_test(&form_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    assert!(
        root.join("Catalogs/Products/Forms/ListForm/Ext/Form/Items/RenamedRows/RowsPicture.png")
            .exists()
    );
    assert!(
        root.join(
            "Catalogs/Products/Forms/ListForm/Ext/Form/Items/RenamedValues/ValuesPicture.png"
        )
        .exists()
    );
}

fn choice_parameter_field() -> &'static str {
    r#"{37,{56,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,"Организация",2,0,{1,1,{"ru","От организации"}},{1,1,{"ru","Организация, от имени которой будете приглашать."}},{1,{3}},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{36,{3,0},0,0,2,2,1,2,2,2,2,2,2,2,2,2,{"U"},{"U"},"",0,{4,0,{0},"",-1,-1,1,0,""},0,0,2,3,00000000-0000-0000-0000-000000000000,{5006,0},{0,0},2,{1,0},{1,0},1,1,0,{"Pattern"},1,{0,1,0},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},1,{3,0,0},0,{1,1,{"ru","Организация, от имени которой будете приглашать."}},2,0,2,0,1,0,0,1,0,0,0,0,0,0,0,0,0,{0},0,{5007,0},0},{1,fe115cc8-9e33-4684-a166-bd5136fe7a9f,"ОрганизацияПриИзменении",1,0,fe115cc8-9e33-4684-a166-bd5136fe7a9f,0,1},1,{22,{57,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,8,"ОрганизацияКонтекстноеМеню",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{1,1},0,1,0,0,0,3,3,0},1,{"Pattern"},{"Pattern"},"","",{0},0,3,1,{12,{58,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,0,"ОрганизацияРасширеннаяПодсказка",{1,0},{1,0},1,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{5,0,0,3,0,{0,1,0},{3,4,{0}},{3,4,{0}},{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e}},0,1,2,{1,{1,0},0},0,0,1,0,0,1,0,3,3,0,0},3,3,0,0,0,0}"#
}

fn choice_parameter_body(field: &str) -> ParsedFormBodyBlob {
    ParsedFormBodyBlob {
        revision: ibcmd_form_body::FormBodyRevision::V4,
        layout: format!("{{59,1,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{field}}}"),
        module_text: String::new(),
        trailing: Vec::new(),
        trailing_fields: 0,
    }
}

fn extract_choice_parameter_form(body: &ParsedFormBodyBlob) -> DetailedFormBodyExtraction {
    let type_index = BTreeMap::new();
    let type_index_collisions = BTreeSet::new();
    let dcs_type_index = DcsTypeIndex::new();
    let object_refs = BTreeMap::new();
    let information_register_field_refs = InformationRegisterFieldReferenceIndex::default();
    let information_register_master_dimensions =
        std::sync::Arc::new(InformationRegisterMasterDimensionIndex::new());
    let field_type_refs = std::sync::Arc::new(BTreeMap::new());
    let context = FormParseContext::new(
        &type_index,
        &type_index_collisions,
        &dcs_type_index,
        &object_refs,
        &field_type_refs,
        &information_register_field_refs,
        &information_register_master_dimensions,
        None,
        super::form_body_entry::active_form_extension_export(),
    );

    let extraction =
        extract_form_body_xml_from_body_detailed_timed(body, &context, None, None).unwrap();
    if matches!(extraction, DetailedFormBodyExtraction::Rejected { .. }) {
        assert!(
            extract_form_body_xml_from_body_timed(body, &context, None).is_none(),
            "ordinary extraction must not emit rejected form XML"
        );
    }
    extraction
}

#[test]
fn fixed_array_presentation_obeys_the_form_collection_budget() {
    let limit = ibcmd_schema::MAX_FORM_CHOICE_PARAMETERS_RAW_BYTES;
    let discriminator = "0e704aa2-07bd-48b9-8223-a0212c4d5fc2";
    let array = "4500381b-db30-4a10-9db4-990038032acf";
    let nil = "00000000-0000-0000-0000-000000000000";
    let collection = |text: &str| {
        let presentation = format!(r#"{{1,1,{{"en","{text}"}}}}"#);
        let entry =
            format!(r##"{{"#",{discriminator},{{0,1,{{"S","A"}},{nil},{nil},{presentation}}}}}"##);
        let fixed = format!(r##"{{"#",{array},{{1,{entry}}}}}"##);
        let value = format!(r##"{{"#",{discriminator},{{0,1,{fixed},{nil},{nil},{{1,0}}}}}}"##);
        format!(r#"{{0,1,"Filter.Kind",{value}}}"#)
    };
    let export = |text: &str| {
        let field = choice_parameter_field().replacen(
            "{5006,0},{0,0}",
            &format!("{{5006,0}},{}", collection(text)),
            1,
        );
        extract_choice_parameter_form(&choice_parameter_body(&field))
    };
    let content = "x".repeat(limit - collection("").len());
    assert_eq!(collection(&content).len(), limit);
    let DetailedFormBodyExtraction::Emitted { xml, .. } = export(&content) else {
        panic!("the complete form at the raw limit must export");
    };
    assert!(xml.contains(&format!("<v8:content>{content}</v8:content>")));
    for text in [format!("{content}x"), "&".repeat(content.len())] {
        let DetailedFormBodyExtraction::Rejected {
            error: FormSchemaWriteError::ChoiceParameterCollection { names, error },
            ..
        } = export(&text)
        else {
            panic!("oversized raw or escaped parameters must reject the form");
        };
        assert_eq!(names, ["Filter.Kind"]);
        assert!(error.to_string().contains("limit exceeded"));
    }
}

#[test]
fn detailed_form_extraction_preserves_malformed_link_rejection_diagnostics() {
    let base_field = choice_parameter_field();
    let primary = r#"{5006,1,"Filter.Owner",1,{3},0}"#;
    let duplicate = r#"{5007,1,"Filter.Other",1,{3},0,"",""}"#;
    let field = base_field
        .replacen("{36,{3,0},", "{36,{3,1,0},", 1)
        .replacen("{5006,0}", primary, 1)
        .replacen("{5007,0}", duplicate, 1);
    let body = choice_parameter_body(&field);
    let extraction = extract_choice_parameter_form(&body);
    let DetailedFormBodyExtraction::Rejected { diagnostics, error } = extraction else {
        panic!("malformed mirrored links must reject detailed extraction");
    };
    assert_eq!(
        error,
        FormSchemaWriteError::OpaqueChoiceParameterLinks {
            primary_slot:
                crate::form_schema::FormInputFieldExtendedOptionSlot::ChoiceParameterLinks.index(),
            duplicate_slot:
                crate::form_schema::FormInputFieldExtendedOptionSlot::ChoiceParameterLinksDuplicate
                    .index(),
        }
    );
    assert_eq!(diagnostics.len(), 2);
    let link_diagnostic = diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code == "source_asset.form.choice_parameter_links.opaque_rejected"
        })
        .unwrap();
    assert_eq!(link_diagnostic.classification, "opaque_property_rejected");
    assert_eq!(link_diagnostic.parse_error_class, Some("mirror_mismatch"));
    assert_eq!(link_diagnostic.property, "ChoiceParameterLinks");
    assert_eq!(link_diagnostic.raw_length, primary.len() + duplicate.len());
    assert_eq!(
        link_diagnostic.raw_sha256,
        format!(
            "{:x}",
            Sha256::digest(format!("{primary}{duplicate}").as_bytes())
        )
    );
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "source_asset.form.choice_list.opaque_asset_not_emitted"
    }));
}

#[test]
fn design_time_platform_values_are_spelled_as_the_platform_writes_them() {
    use crate::form_schema::{
        form_attribute_column_builtin_type_reference, form_choice_list_design_time_platform_value,
    };

    // Every (type, ordinal) pair the eight gate configurations spell out,
    // against the spelling the platform writes for it.
    for (type_id, ordinal, reference, member) in [
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "0",
            "dcsset:DataCompositionComparisonType",
            "Equal",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "1",
            "dcsset:DataCompositionComparisonType",
            "NotEqual",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "7",
            "dcsset:DataCompositionComparisonType",
            "InList",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "8",
            "dcsset:DataCompositionComparisonType",
            "InListByHierarchy",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "9",
            "dcsset:DataCompositionComparisonType",
            "InHierarchy",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "11",
            "dcsset:DataCompositionComparisonType",
            "NotInList",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "14",
            "dcsset:DataCompositionComparisonType",
            "Filled",
        ),
        (
            "dcbf2698-3c1f-4a22-997f-48070ae9bd64",
            "15",
            "dcsset:DataCompositionComparisonType",
            "NotFilled",
        ),
        (
            "872f7198-7083-4e3e-b57e-a2a9802c769e",
            "0",
            "ent:AccountType",
            "Active",
        ),
        (
            "872f7198-7083-4e3e-b57e-a2a9802c769e",
            "1",
            "ent:AccountType",
            "Passive",
        ),
        (
            "872f7198-7083-4e3e-b57e-a2a9802c769e",
            "2",
            "ent:AccountType",
            "ActivePassive",
        ),
    ] {
        assert_eq!(
            form_choice_list_design_time_platform_value(type_id, ordinal),
            Some((reference, member)),
            "{type_id}/{ordinal}"
        );
    }

    // An ordinal between two evidenced ones is still unevidenced: the table is
    // what the corpus spells out, not a range.
    for (type_id, ordinal) in [
        ("dcbf2698-3c1f-4a22-997f-48070ae9bd64", "2"),
        ("dcbf2698-3c1f-4a22-997f-48070ae9bd64", "10"),
        ("dcbf2698-3c1f-4a22-997f-48070ae9bd64", "16"),
        ("872f7198-7083-4e3e-b57e-a2a9802c769e", "3"),
        ("11111111-1111-4111-8111-111111111111", "0"),
    ] {
        assert_eq!(
            form_choice_list_design_time_platform_value(type_id, ordinal),
            None,
            "{type_id}/{ordinal}"
        );
    }

    // One platform type is named in both roles this decoder resolves, and the
    // platform spells it the same way in each.
    assert_eq!(
        form_attribute_column_builtin_type_reference("dcbf2698-3c1f-4a22-997f-48070ae9bd64"),
        Some("dcsset:DataCompositionComparisonType"),
    );
    assert_eq!(
        form_choice_list_design_time_platform_value("dcbf2698-3c1f-4a22-997f-48070ae9bd64", "0")
            .map(|(reference, _)| reference),
        form_attribute_column_builtin_type_reference("dcbf2698-3c1f-4a22-997f-48070ae9bd64"),
    );
}

/// Every pattern below is a byte layout the platform actually wrote into
/// 1C:Trade Management 11.5.27.75 - `{"L"}` sits beside `{"S"}`, `{"B"}`,
/// `{"N",…}` and `{"#",<ValueListType>}`, and it also occurs alone. It keeps its
/// pattern position in the emitted `<Type>` block, and it no longer takes its
/// siblings down with it.
#[test]
fn parses_the_null_type_pattern_element_without_discarding_its_siblings() {
    let value_list_uuid = "4772b3b4-f4a3-49c0-a1a5-8cb5961511a3";

    for (pattern, expected) in [
        (r#"{"Pattern",{"S"},{"L"}}"#, vec!["xs:string", "v8:Null"]),
        (r#"{"Pattern",{"B"},{"L"}}"#, vec!["xs:boolean", "v8:Null"]),
        (
            r#"{"Pattern",{"L"},{"N",10,0,1}}"#,
            vec!["v8:Null", "xs:decimal"],
        ),
        (r#"{"Pattern",{"L"}}"#, vec!["v8:Null"]),
        (
            &format!(r##"{{"Pattern",{{"#",{value_list_uuid}}},{{"L"}}}}"##),
            vec!["v8:ValueListType", "v8:Null"],
        ),
    ] {
        let value_types = parse_form_metadata_type_pattern(pattern, &BTreeMap::new())
            .unwrap_or_else(|| panic!("pattern {pattern} must parse"));
        assert_eq!(
            value_types
                .iter()
                .map(metadata_type_xml_name)
                .collect::<Vec<_>>(),
            expected,
            "{pattern}"
        );
        assert_eq!(
            parse_metadata_type_pattern(pattern, &BTreeMap::new())
                .unwrap_or_else(|| panic!("pattern {pattern} must parse"))
                .iter()
                .map(metadata_type_xml_name)
                .collect::<Vec<_>>(),
            expected,
            "{pattern}"
        );
    }

    // `v8:Null` is an ordinary `<v8:Type>` leaf, and the qualifiers of the
    // sibling it travels with are still written after it.
    let xml = format_form_metadata_types_xml(
        &parse_form_metadata_type_pattern(r#"{"Pattern",{"S"},{"L"}}"#, &BTreeMap::new()).unwrap(),
    );
    assert!(xml.contains("<v8:Type>xs:string</v8:Type>"), "{xml}");
    assert!(xml.contains("<v8:Type>v8:Null</v8:Type>"), "{xml}");
    assert!(
        xml.contains("<v8:AllowedLength>Variable</v8:AllowedLength>"),
        "{xml}"
    );
}

/// Every one of these identifiers is a platform type serialized by a Form
/// attribute pattern of 1C:Trade Management 11.5.27.75, with the namespace the
/// platform declares inline on the emitted element.
#[test]
fn resolves_the_platform_type_identifiers_serialized_by_form_patterns() {
    for (pattern, expected_xml) in [
        (
            r##"{"Pattern",{"#",48510817-200c-48c2-9973-06cf90840514}}"##,
            "<v8:Type xmlns:pdfdoc=\"http://v8.1c.ru/8.3/data/pdf\">pdfdoc:PDFDocument</v8:Type>",
        ),
        (
            r##"{"Pattern",{"#",95de81b0-81c3-4936-9dbb-6400e5c90378}}"##,
            "<v8:Type xmlns:d5p1=\"http://v8.1c.ru/8.2/data/geo\">d5p1:GeographicalSchema</v8:Type>",
        ),
        (
            r##"{"Pattern",{"#",0387f3a2-7df5-4804-948b-4580a51e4a15}}"##,
            "<v8:Type>v8:StandardBeginningDate</v8:Type>",
        ),
        (
            r##"{"Pattern",{"#",474c3bf6-08b5-4ddc-a2ad-989cedf11583}}"##,
            "<v8:TypeSet>cfg:EnumRef</v8:TypeSet>",
        ),
    ] {
        let value_types = normalize_form_type_pattern(
            parse_form_metadata_type_pattern(pattern, &BTreeMap::new())
                .unwrap_or_else(|| panic!("pattern {pattern} must parse")),
        );
        let xml = format_form_metadata_types_xml(&value_types);
        assert!(xml.contains(expected_xml), "{pattern}: {xml}");
    }

    // Both tables now name the enumeration family. They did not before: the
    // reference-family table was missing the row, so a data-composition
    // `valueType` naming it failed closed on an identifier the other table had
    // carried all along, which cost one template its whole export.
    assert_eq!(
        builtin_type_reference("474c3bf6-08b5-4ddc-a2ad-989cedf11583"),
        Some("cfg:EnumRef")
    );
    assert_eq!(
        information_register_builtin_reference("474c3bf6-08b5-4ddc-a2ad-989cedf11583"),
        Some("cfg:EnumRef")
    );
    assert_eq!(
        parse_information_register_type_pattern(
            r##"{"Pattern",{"#",474c3bf6-08b5-4ddc-a2ad-989cedf11583}}"##,
            &BTreeMap::new(),
        )
        .as_deref(),
        Some(
            [ConstantValueType::ReferenceTypeSet {
                reference: "cfg:EnumRef".to_string(),
            }]
            .as_slice()
        )
    );
}

/// `Documents/ПоручениеЭкспедитору` writes `{"Pattern",{"#",<DocumentRef>},
/// {"S",500,1}}` for its `Основание` attribute and
/// `Documents/ТранспортныйКонтейнерЭДО` writes
/// `{"Pattern",{"#",<DocumentRef>},{"#",<CatalogRef.…>}}` for `ОбъектВладелец`.
/// Both are the platform's own bytes, and in both the platform's XML puts the
/// ordinary type before the type set - the same layout every Catalog,
/// BusinessProcess and DataProcessor attribute already used.
#[test]
fn a_document_attribute_orders_its_type_sets_last_like_every_other_root_object() {
    let catalog_type_uuid = "c000410b-b593-4ef1-8c9c-d464abe8dd86";
    let type_index = BTreeMap::from([(
        catalog_type_uuid.to_string(),
        "cfg:CatalogRef.УдалитьСоглашенияОбИспользованииЭД".to_string(),
    )]);

    for (pattern, expected) in [
        (
            r##"{"Pattern",{"#",38bfd075-3e63-4aaa-a93e-94521380d579},{"S",500,1}}"##,
            vec!["xs:string", "cfg:DocumentRef"],
        ),
        (
            &format!(
                r##"{{"Pattern",{{"#",38bfd075-3e63-4aaa-a93e-94521380d579}},{{"#",{catalog_type_uuid}}}}}"##
            ),
            vec![
                "cfg:CatalogRef.УдалитьСоглашенияОбИспользованииЭД",
                "cfg:DocumentRef",
            ],
        ),
    ] {
        let value_types = stable_partition_metadata_types(classify_metadata_reference_type_sets(
            parse_metadata_type_pattern(pattern, &type_index)
                .unwrap_or_else(|| panic!("pattern {pattern} must parse")),
        ));
        assert_eq!(
            value_types
                .iter()
                .map(metadata_type_xml_name)
                .collect::<Vec<_>>(),
            expected,
            "{pattern}"
        );
        let xml = format_metadata_types_xml_with_indent(&value_types, "\t");
        let type_set_at = xml
            .find("<v8:TypeSet>cfg:DocumentRef</v8:TypeSet>")
            .unwrap();
        let last_type_at = xml.rfind("<v8:Type>").unwrap();
        assert!(last_type_at < type_set_at, "{pattern}: {xml}");
    }
}

#[test]
fn parses_common_command_input_field_pictures_and_shortcut() {
    let (select_reference, select_load_transparent) =
        parse_common_command_picture_value(r#"{4,1,{-1},"",-1,-1,1,0,""}"#, &BTreeMap::new())
            .unwrap();
    let (reference, load_transparent) =
        parse_common_command_picture_value(r#"{4,1,{-7},"",-1,-1,1,0,""}"#, &BTreeMap::new())
            .unwrap();

    assert_eq!(
        select_reference,
        Some("StdPicture.InputFieldSelect".to_string())
    );
    assert!(select_load_transparent);
    assert_eq!(reference, Some("StdPicture.InputFieldOpen".to_string()));
    assert!(load_transparent);
    assert_eq!(
        parse_common_command_shortcut_value("{0,120,0}"),
        Some("F9".to_string())
    );
    assert_eq!(parse_common_command_shortcut_value("{0,0,0}"), None);
}

#[test]
fn parses_common_command_shortcut_key_and_modifier_matrix_strictly() {
    // The bitmask is host-neutral; only the CTRL and ALT bits' spelling
    // depends on the host the export runs on. Both spellings are pinned here
    // so neither can drift with whichever machine runs the suite.
    for (raw, expected) in [
        ("{0,8,0}", "BackSpace"),
        ("{0,13,8}", "Ctrl+Enter"),
        ("{0,49,8}", "Ctrl+1"),
        ("{0,65,0}", "A"),
        ("{0,90,0}", "Z"),
        ("{0,96,0}", "Num 0"),
        ("{0,105,16}", "Alt+Num 9"),
        // Real bytes: seed `hg7-a` against 8.3.27.2214 stores `{0,106,0}` for
        // a form command written `<Shortcut>Num *</Shortcut>`, and the eight
        // stand trees spell that element twice -- the `КнопкаУмножить`
        // command of ERP УХ 3.2.12.6
        // `DataProcessors/НастройкаСтруктурыОтчета/Forms/ФормаКонструктора`
        // and of `Catalogs/БланкиОтчетов/Forms/ФормаМакета`.
        ("{0,106,0}", "Num *"),
        ("{0,107,0}", "Num +"),
        ("{0,109,0}", "Num -"),
        ("{0,110,0}", "Num ."),
        ("{0,111,0}", "Num /"),
        ("{0,112,0}", "F1"),
        ("{0,123,0}", "F12"),
        ("{0,83,4}", "Shift+S"),
        ("{0,83,8}", "Ctrl+S"),
        ("{0,83,16}", "Alt+S"),
        ("{0,83,12}", "Ctrl+Shift+S"),
        ("{0,70,24}", "Ctrl+Alt+F"),
        ("{0,70,28}", "Ctrl+Alt+Shift+F"),
        // Real bytes: ERP УХ 3.2.12.6
        // `Reports/ДеревоСебестоимостиПродукции/Forms/ФормаОтчета` and
        // `Reports/СтруктураЗаказаНаПроизводствоДинамическая/Forms/ФормаОтчета`
        // carry `{0,107,12}` and `{0,109,12}` on their expand-all and
        // collapse-all commands (`VK_ADD` and `VK_SUBTRACT`).
        ("{0,107,12}", "Ctrl+Shift+Num +"),
        ("{0,109,12}", "Ctrl+Shift+Num -"),
    ] {
        assert_eq!(
            parse_common_command_shortcut_value_with_style(raw, ShortcutModifierStyle::Windows)
                .as_deref(),
            Some(expected),
            "{raw}"
        );
    }

    for (raw, expected) in [
        ("{0,8,0}", "BackSpace"),
        ("{0,13,8}", "Cmd+Enter"),
        ("{0,49,8}", "Cmd+1"),
        ("{0,105,16}", "Option+Num 9"),
        // Real bytes: `ssl`-demo's `DataProcessors/КонсольЗапросов/Forms/
        // Форма` carries key_code 111 (`VK_DIVIDE`) twice, modifier 8 and 12,
        // native `Cmd+Num /` and `Cmd+Shift+Num /`.
        ("{0,111,8}", "Cmd+Num /"),
        ("{0,111,12}", "Cmd+Shift+Num /"),
        // Real bytes: ERP УХ 3.2.12.6's
        // `Reports/ДеревоСебестоимостиПродукции/Forms/ФормаОтчета` and
        // `Reports/СтруктураЗаказаНаПроизводствоДинамическая/Forms/
        // ФормаОтчета` carry `{0,107,12}` and `{0,109,12}` on their
        // expand-all and collapse-all commands; the platform writes
        // `Cmd+Shift+Num +` and `Cmd+Shift+Num -`.
        ("{0,107,12}", "Cmd+Shift+Num +"),
        ("{0,109,12}", "Cmd+Shift+Num -"),
        ("{0,112,0}", "F1"),
        ("{0,83,4}", "Shift+S"),
        ("{0,83,8}", "Cmd+S"),
        ("{0,83,16}", "Option+S"),
        ("{0,83,12}", "Cmd+Shift+S"),
        ("{0,70,24}", "Cmd+Option+F"),
        ("{0,70,28}", "Cmd+Option+Shift+F"),
        // The same two records, in the spelling the platform itself wrote
        // them: `Cmd+Shift+Num +` and `Cmd+Shift+Num -`.
        ("{0,107,12}", "Cmd+Shift+Num +"),
        ("{0,109,12}", "Cmd+Shift+Num -"),
    ] {
        assert_eq!(
            parse_common_command_shortcut_value_with_style(raw, ShortcutModifierStyle::Macos)
                .as_deref(),
            Some(expected),
            "{raw}"
        );
    }

    for raw in [
        "{0,0,0}",
        "{0,0,8}",
        "{0,64,0}",
        "{0,47,0}",
        "{0,58,0}",
        "{0,91,0}",
        "{0,95,0}",
        // VK_SEPARATOR=108 is the one member of the 106..=109 numpad run that
        // occurs in no stand tree and in no seed: it stays unread rather than
        // guessed from its neighbours, which is the fail-closed half of this
        // matrix. VK_ADD=107, VK_SUBTRACT=109 and VK_MULTIPLY=106 do occur and
        // are pinned above.
        "{0,108,0}",
        "{0,124,0}",
        "{0,70,1}",
        "{0,70,32}",
        "{1,70,24}",
        "{0,70}",
        "{0,70,24,0}",
    ] {
        assert_eq!(parse_common_command_shortcut_value(raw), None, "{raw}");
    }
}

#[test]
fn recognizes_common_command_builtin_groups() {
    assert_eq!(
        common_command_group_name("1af6d528-0b86-4fba-ab95-bd7475db03ba"),
        Some("NavigationPanelImportant")
    );
    assert_eq!(
        common_command_group_name("8ab1540c-0bfa-4fa6-a1e1-5d5069efc7d8"),
        Some("FormNavigationPanelSeeAlso")
    );
}

#[test]
fn writes_common_picture_xml_and_asset_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let text_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let transparent_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{3,\r\n{{1,0,{uuid}}},\"Address\",{{1,\"en\",\"Address\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0}},0}}"
            )
            .as_bytes(),
        );
    let text_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{3,\r\n{{1,0,{text_uuid}}},\"DocumentKinds\",{{1,\"en\",\"Document kinds\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},1,1}},0}}"
            )
            .as_bytes(),
        );
    let transparent_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{3,\r\n{{1,0,{transparent_uuid}}},\"Importance\",{{1,\"en\",\"Importance\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0}},0}}"
            )
            .as_bytes(),
        );
    let zip = b"PK\x03\x04";
    let picture = deflate_for_test(b"{1,{0,0,-1,-1},{{#base64:UEsDBA==}}}");
    let text_picture = deflate_for_test(b"1;Passport;Pass\r\n");
    let transparent_picture = deflate_for_test(b"{1,{1,0,10,7},{{#base64:iVBORw0KGgo=}}}");
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: picture.len() as i64,
            binary_hex: encode_hex_for_test(&picture),
        },
        ConfigRow {
            file_name: text_uuid.to_string(),
            part_no: 0,
            data_size: text_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&text_metadata),
        },
        ConfigRow {
            file_name: format!("{text_uuid}.0"),
            part_no: 0,
            data_size: text_picture.len() as i64,
            binary_hex: encode_hex_for_test(&text_picture),
        },
        ConfigRow {
            file_name: transparent_uuid.to_string(),
            part_no: 0,
            data_size: transparent_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&transparent_metadata),
        },
        ConfigRow {
            file_name: format!("{transparent_uuid}.0"),
            part_no: 0,
            data_size: transparent_picture.len() as i64,
            binary_hex: encode_hex_for_test(&transparent_picture),
        },
    ];
    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 3);
    assert_eq!(dumped.source_asset_rows, 3);
    assert!(root.join("CommonPictures/Address.xml").exists());
    let address_xml = fs::read_to_string(root.join("CommonPictures/Address.xml")).unwrap();
    assert!(address_xml.starts_with('\u{feff}'));
    assert!(address_xml.contains(r#"version="2.20""#));
    assert!(address_xml.contains("<Comment/>"));
    assert!(address_xml.contains("<AvailabilityForChoice>false</AvailabilityForChoice>"));
    assert!(address_xml.contains("<AvailabilityForAppearance>false</AvailabilityForAppearance>"));
    assert!(!address_xml.ends_with("\r\n"));
    assert_eq!(
        fs::read(root.join("CommonPictures/Address/Ext/Picture/Picture.zip")).unwrap(),
        zip
    );
    let address_picture_xml =
        fs::read_to_string(root.join("CommonPictures/Address/Ext/Picture.xml")).unwrap();
    assert!(address_picture_xml.starts_with('\u{feff}'));
    assert!(address_picture_xml.contains(r#"version="2.20""#));
    assert!(address_picture_xml.contains("<xr:Abs>Picture.zip</xr:Abs>"));
    assert!(address_picture_xml.contains("<xr:LoadTransparent>false</xr:LoadTransparent>"));
    assert!(!address_picture_xml.contains("<xr:TransparentPixel"));
    assert!(!address_picture_xml.ends_with("\r\n"));
    assert_eq!(
        fs::read(root.join("CommonPictures/DocumentKinds/Ext/Picture/Picture.txt")).unwrap(),
        b"1;Passport;Pass\r\n"
    );
    let document_kinds_xml =
        fs::read_to_string(root.join("CommonPictures/DocumentKinds.xml")).unwrap();
    assert!(document_kinds_xml.contains("<AvailabilityForChoice>true</AvailabilityForChoice>"));
    assert!(
        document_kinds_xml.contains("<AvailabilityForAppearance>true</AvailabilityForAppearance>")
    );
    assert!(
        fs::read_to_string(root.join("CommonPictures/DocumentKinds/Ext/Picture.xml"))
            .unwrap()
            .contains("<xr:Abs>Picture.txt</xr:Abs>")
    );
    assert_eq!(
        fs::read(root.join("CommonPictures/Importance/Ext/Picture/Picture.png")).unwrap(),
        b"\x89PNG\r\n\x1a\n"
    );
    let transparent_picture_xml =
        fs::read_to_string(root.join("CommonPictures/Importance/Ext/Picture.xml")).unwrap();
    assert!(transparent_picture_xml.contains("<xr:LoadTransparent>true</xr:LoadTransparent>"));
    assert!(transparent_picture_xml.contains(r#"<xr:TransparentPixel x="10" y="7"/>"#));
    let metadata_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == uuid)
        .unwrap();
    let picture_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    assert_eq!(
        metadata_row.metadata_xml_path.as_deref(),
        Some("CommonPictures/Address.xml")
    );
    assert_eq!(
        picture_row.source_asset_path.as_deref(),
        Some("CommonPictures/Address/Ext/Picture.xml")
    );
}

#[test]
fn writes_common_picture_xml_for_pre_layout_upgrade_code3_record() {
    // ERP УХ 3.2.12.6 ships `CommonPictures/AppStore.xml` (uuid
    // `4bca6ec8-858d-4fc3-9b44-7aac1a1d6c94`) as a code-3 record whose
    // header block declares seven members --
    // `{2,{1,0,<uuid>},Name,Synonym,Comment,0,0,<nil uuid>}` -- with no
    // trailing slot at all for `AvailabilityForChoice`/
    // `AvailabilityForAppearance`, unlike the eight-member block code 4
    // carries once the platform re-imports/re-saves the very same picture.
    // Bytes captured via `ibcmd-rs cf extract` from ERP_UH 3.2.12.6's
    // `1cv8.cf`. `metadata_source_for_object_fields` already routes this
    // exact shape to `CommonPicture`; this test guards the property parser
    // that turns it into the top-level `CommonPictures/AppStore.xml`.
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "4bca6ec8-858d-4fc3-9b44-7aac1a1d6c94";
    let metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{3,\r\n{{2,\r\n{{1,0,{uuid}}},\"AppStore\",\r\n{{1,\"ru\",\"App store\"}},\"\",0,0,00000000-0000-0000-0000-000000000000}}\r\n}},0}}"
        )
        .as_bytes(),
    );
    let zip = b"PK\x03\x04";
    let picture = deflate_for_test(b"{1,{0,0,-1,-1},{{#base64:UEsDBA==}}}");
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: picture.len() as i64,
            binary_hex: encode_hex_for_test(&picture),
        },
    ];
    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    assert!(root.join("CommonPictures/AppStore.xml").exists());
    let appstore_xml = fs::read_to_string(root.join("CommonPictures/AppStore.xml")).unwrap();
    assert!(appstore_xml.starts_with('\u{feff}'));
    assert!(
        appstore_xml.contains(r#"<CommonPicture uuid="4bca6ec8-858d-4fc3-9b44-7aac1a1d6c94">"#)
    );
    assert!(appstore_xml.contains("<Name>AppStore</Name>"));
    assert!(appstore_xml.contains("<Comment/>"));
    assert!(appstore_xml.contains("<AvailabilityForChoice>false</AvailabilityForChoice>"));
    assert!(appstore_xml.contains("<AvailabilityForAppearance>false</AvailabilityForAppearance>"));
    assert!(!appstore_xml.ends_with("\r\n"));
    // The seven-member block is a declared absence of the two flags, not an
    // unknown value -- confirmed against all 673 of ERP УХ's code-3 common
    // pictures, every one of which the platform round-trips as
    // `false`/`false` (see the parser's doc comment). It must never fall
    // back to the sibling `Style` family this same code/header-index pair
    // used to be misrouted to before commit 1645b1c.
    assert!(!root.join("Styles/AppStore.xml").exists());
    assert_eq!(
        fs::read(root.join("CommonPictures/AppStore/Ext/Picture/Picture.zip")).unwrap(),
        zip
    );
}

#[test]
fn extracts_ext_picture_transparent_pixel_from_multiline_wrapper() {
    let wrapper = "{1,\r\n{1,0,10,7},\r\n{\r\n{#base64:iVBORw0KGgo=\r\n}\r\n}\r\n}";
    let picture = extract_ext_picture(&deflate_for_test(wrapper.as_bytes())).unwrap();

    assert_eq!(picture.content, b"\x89PNG\r\n\x1a\n");
    assert_eq!(picture.transparent_pixel, Some((10, 7)));
}

#[test]
fn writes_scheduled_job_schedule_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{2,\r\n{{3,\r\n{{1,0,{uuid}}},\"LoadRates\",{{1,\"en\",\"Load rates\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"\",\"Load rates\",1,1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,\"LoadRates\",3,10}},0}}"
            )
            .as_bytes(),
        );
    let schedule = deflate_for_test(
            b"{00010101000000,00010101000000,00010101080000,00010101170000,00010101000000,0,60,0,2,6,7,0,1,12,1,2,3,4,5,6,7,8,9,10,11,12,1,0}",
        );
    // The common module the job's method names: without it the job is
    // refused rather than written without MethodName.
    let module_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let module = deflate_for_test(
            format!(
                "\u{feff}{{1,\r\n{{12,\r\n{{3,\r\n{{1,0,{module_uuid}}},\"Rates\",{{1,\"en\",\"Rates\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,0,1,1,1,2,0}},0}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: module_uuid.to_string(),
            part_no: 0,
            data_size: module.len() as i64,
            binary_hex: encode_hex_for_test(&module),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: schedule.len() as i64,
            binary_hex: encode_hex_for_test(&schedule),
        },
    ];

    let mut incomplete = rows.clone();
    incomplete.remove(1);
    let error = dump_table_rows(&root, "Config", incomplete, false, false, true)
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("MissingTarget"));
    assert!(
        !root
            .join("ScheduledJobs/LoadRates/Ext/Schedule.xml")
            .exists()
    );

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let bytes = fs::read(root.join("ScheduledJobs/LoadRates/Ext/Schedule.xml")).unwrap();
    assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
    assert!(!bytes.ends_with(b"\r\n"));
    let xml = String::from_utf8(bytes).unwrap();
    assert!(xml.contains(r#"version="2.20""#));
    assert!(xml.contains("BeginTime=\"08:00:00\""));
    assert!(xml.contains("EndTime=\"17:00:00\""));
    assert!(xml.contains("RepeatPeriodInDay=\"60\""));
    assert!(xml.contains("<ent:WeekDays>6 7</ent:WeekDays>"));
    assert!(xml.contains("<ent:Months>1 2 3 4 5 6 7 8 9 10 11 12</ent:Months>"));
    let schedule_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    assert_eq!(
        schedule_row.source_asset_path.as_deref(),
        Some("ScheduledJobs/LoadRates/Ext/Schedule.xml")
    );
}

#[test]
fn object_family_identifiers_are_the_ones_the_subscriptions_pin() {
    // Three identifiers were rotated among themselves. An event subscription
    // whose `Source` names a single family pins that family outright: twelve
    // subscriptions across the stand carry `fcd3404e` alone and every one is
    // written `cfg:BusinessProcessObject`.
    assert_eq!(
        builtin_type_reference("fcd3404e-1523-48ce-9bc0-ecdb822684a1"),
        Some("cfg:BusinessProcessObject")
    );
    // `do` `ОбменДаннымиДО20ДО21ПередЗаписью` carries exactly these three
    // identifiers against exactly these three names.
    assert_eq!(
        [
            "3e63355c-1378-4953-be9b-1deb5fb6bec5",
            "cf4abea6-37b2-11d4-940f-008048da11f9",
            "fcd3404e-1523-48ce-9bc0-ecdb822684a1",
        ]
        .map(|id| builtin_type_reference(id).expect("identifier is named")),
        [
            "cfg:TaskObject",
            "cfg:CatalogObject",
            "cfg:BusinessProcessObject",
        ]
    );
    // `do` `ОбработкаПредопределенныхЭлементовПередЗаписью` carries these four.
    assert_eq!(
        [
            "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed",
            "30b100d6-b29f-47ac-aec7-cb8ca8a54767",
            "82a1b659-b220-4d94-a9bd-14d757b95a48",
            "cf4abea6-37b2-11d4-940f-008048da11f9",
        ]
        .map(|id| builtin_type_reference(id).expect("identifier is named")),
        [
            "cfg:ChartOfAccountsObject",
            "cfg:ChartOfCalculationTypesObject",
            "cfg:ChartOfCharacteristicTypesObject",
            "cfg:CatalogObject",
        ]
    );
}

#[test]
fn formats_scheduled_job_detailed_daily_schedules() {
    let schedule = deflate_for_test(
            b"{20260101000000,20260131000000,00010101000500,00010101000000,00010101000000,0,0,0,7,1,2,3,4,5,6,7,0,0,1,1,1,1,1,{00010101000000,00010101000000,00010101000500,00010101000000,00010101000000,0,0,0,0,0,0,0,1,0,0}}",
        );
    let xml = extract_schedule_xml(&schedule).unwrap();

    assert!(xml.contains("<ent:Months>1</ent:Months>"));
    assert!(xml.contains(
            r#"<ent:DetailedDailySchedules BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="00:05:00" EndTime="00:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="0" RepeatPause="0" WeekDayInMonth="0" DayInMonth="0" WeeksPeriod="1" DaysRepeatPeriod="0">"#
        ));
    assert!(xml.contains("\t\t\t<ent:WeekDays/>\r\n\t\t\t<ent:Months/>"));
}

#[test]
fn writes_help_xml_and_html_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", uuid, "Products", &[], &[]).as_bytes(),
    );
    let help = deflate_for_test(
        b"{5,1,\"ru\",{#base64:PGh0bWw+PC9odG1sPg==},1,\"shot.png\",1,{#base64:iVBORw0KGgo=}}",
    );
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.5"),
            part_no: 0,
            data_size: help.len() as i64,
            binary_hex: encode_hex_for_test(&help),
        },
    ];

    let dumped = dump_table_rows_with_source_version(
        &root,
        "Config",
        rows,
        false,
        false,
        true,
        InfobaseConfigSourceVersion::V2_21,
    )
    .unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    let help_xml = fs::read(root.join("Catalogs/Products/Ext/Help.xml")).unwrap();
    assert!(help_xml.starts_with(b"\xEF\xBB\xBF<?xml"));
    assert!(help_xml.ends_with(b"</Help>"));
    assert!(!help_xml.ends_with(b"</Help>\r\n"));
    let help_xml_text = String::from_utf8(help_xml).unwrap();
    assert!(help_xml_text.contains(r#"version="2.21""#));
    assert!(help_xml_text.contains("<Page>ru</Page>"));
    assert_eq!(
        fs::read(root.join("Catalogs/Products/Ext/Help/ru.html")).unwrap(),
        b"<html></html>"
    );
    assert_eq!(
        fs::read(root.join("Catalogs/Products/Ext/Help/_files/shot.png")).unwrap(),
        b"\x89PNG\r\n\x1a\n"
    );
    let help_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.5"))
        .unwrap();
    assert_eq!(
        help_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Ext/Help.xml")
    );
}

#[test]
fn prefers_new_object_help_suffix_when_legacy_help_blob_remains() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let legacy_help = deflate_for_test(b"{5,1,\"ru\",{#base64:b2xk}}");
    let current_help = deflate_for_test(b"{5,1,\"ru\",{#base64:bmV3}}");
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.5"),
            part_no: 0,
            data_size: legacy_help.len() as i64,
            binary_hex: encode_hex_for_test(&legacy_help),
        },
        ConfigRow {
            file_name: format!("{uuid}.1"),
            part_no: 0,
            data_size: current_help.len() as i64,
            binary_hex: encode_hex_for_test(&current_help),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(
        fs::read(root.join("Catalogs/Products/Ext/Help/ru.html")).unwrap(),
        b"new"
    );
    assert_eq!(
        dumped
            .rows
            .iter()
            .find(|row| row.file_name == format!("{uuid}.5"))
            .unwrap()
            .source_asset_path,
        None
    );
    assert_eq!(
        dumped
            .rows
            .iter()
            .find(|row| row.file_name == format!("{uuid}.1"))
            .unwrap()
            .source_asset_path
            .as_deref(),
        Some("Catalogs/Products/Ext/Help.xml")
    );
}

#[test]
fn writes_predefined_data_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "ae135932-4f94-44df-92c1-c91f15a92848";
    let folder_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let item_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[], &[]).as_bytes(),
    );
    let predefined = deflate_for_test(
            format!(
                "{{0,{{1,{{7}},{{2,{{1,1,{{2,0,5,{{\"#\",{type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"B\",1}},{{\"#\",{type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"S\",\"Элементы\"}},{{\"S\",\"\"}},1,{{1,1,{{2,1,7,{{\"#\",{type_uuid},{{1,{folder_uuid}}}}},{{\"B\",1}},{{\"#\",{type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"S\",\"Folder\"}},{{\"S\",\"F\"}},{{\"S\",\"Folder description\"}},{{\"N\",0}},1,{{1,1,{{2,2,7,{{\"#\",{type_uuid},{{1,{item_uuid}}}}},{{\"B\",0}},{{\"#\",{type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"S\",\"Item\"}},{{\"S\",\"I\"}},{{\"S\",\"Item description\"}},{{\"N\",0}},0}}}}}}}}}}}}}},-1,3}}}}"
            )
            .as_bytes(),
        );
    assert!(parse_predefined_data_blob(&predefined, &BTreeMap::new()).is_some());
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: format!("{catalog_uuid}.1c"),
            part_no: 0,
            data_size: predefined.len() as i64,
            binary_hex: encode_hex_for_test(&predefined),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("Catalogs/Products/Ext/Predefined.xml")).unwrap();
    assert!(xml.contains(r#"xsi:type="CatalogPredefinedItems""#));
    assert!(xml.contains(&format!(r#"<Item id="{folder_uuid}">"#)));
    assert!(xml.contains("<Name>Folder</Name>"));
    assert!(xml.contains("<Code>F</Code>"));
    assert!(xml.contains("<Description>Folder description</Description>"));
    assert!(xml.contains("<IsFolder>true</IsFolder>"));
    assert!(xml.contains(&format!(r#"<Item id="{item_uuid}">"#)));
    assert!(xml.contains("<Name>Item</Name>"));
    assert!(xml.contains("<IsFolder>false</IsFolder>"));
    let predefined_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{catalog_uuid}.1c"))
        .unwrap();
    assert_eq!(
        predefined_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Ext/Predefined.xml")
    );
}

/// The chart's descriptor is the platform-proven `CorpusCharacteristics` row
/// (`chart-of-characteristic-types` evidence, 8.3.27.2214): the owner record of
/// 59 members with its generated types at slots 1-12 and its header at slot 13.
/// The descriptor this test used to build by hand was a seven-member owner
/// record no platform writes; since the CCT decoder accepts only the evidenced
/// shape (`accepts_only_evidenced_cct_attribute_and_tabular_wrappers`), no
/// `ChartsOfCharacteristicTypes/*.xml` was written for it. The reference kind's
/// type is the chart's own generated `Ref` type (slot 3).
#[test]
fn writes_chart_of_characteristic_types_predefined_data_with_types() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let chart_uuid = "d003f1f8-d632-4f80-adad-af1583998864";
    let ref_type_uuid = "9ede7dd8-7963-4f8c-a2fe-d486fa9931f0";
    let value_type_uuid = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
    let predefined_type_uuid = "ae135932-4f94-44df-92c1-c91f15a92848";
    let string_item_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let ref_item_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let metadata = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/chart-of-characteristic-types/raw/d003f1f8-d632-4f80-adad-af1583998864.deflate"
    )
    .to_vec();
    let predefined = deflate_for_test(
            format!(
                "{{1,{{1,{{7}},{{2,{{1,1,{{2,0,6,{{\"#\",{predefined_type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"B\",1}},{{\"S\",\"Характеристики\"}},{{\"S\",\"\"}},{{\"S\",\"\"}},{{\"#\",{value_type_uuid},{{\"Pattern\"}}}},1,{{1,2,{{2,1,7,{{\"#\",{predefined_type_uuid},{{1,{string_item_uuid}}}}},{{\"B\",0}},{{\"S\",\"StringKind\"}},{{\"S\",\"\"}},{{\"S\",\"String kind\"}},{{\"#\",{value_type_uuid},{{\"Pattern\",{{\"S\",10,1}}}}}},{{\"N\",0}},0}},{{2,2,7,{{\"#\",{predefined_type_uuid},{{1,{ref_item_uuid}}}}},{{\"B\",0}},{{\"S\",\"RefKind\"}},{{\"S\",\"\"}},{{\"S\",\"Ref kind\"}},{{\"#\",{value_type_uuid},{{\"Pattern\",{{\"#\",{ref_type_uuid}}}}}}},{{\"N\",0}},0}}}}}}}}}},-1,1}}}}"
            )
            .as_bytes(),
        );
    let mut type_index = BTreeMap::new();
    type_index.insert(
        ref_type_uuid.to_string(),
        "cfg:ChartOfCharacteristicTypesRef.CorpusCharacteristics".to_string(),
    );
    let parsed = parse_predefined_data_blob(&predefined, &type_index).unwrap();
    assert_eq!(parsed.len(), 2);
    let rows = vec![
        ConfigRow {
            file_name: chart_uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{chart_uuid}.7"),
            part_no: 0,
            data_size: predefined.len() as i64,
            binary_hex: encode_hex_for_test(&predefined),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert!(
        root.join("ChartsOfCharacteristicTypes/CorpusCharacteristics.xml")
            .is_file()
    );
    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(
        root.join("ChartsOfCharacteristicTypes/CorpusCharacteristics/Ext/Predefined.xml"),
    )
    .unwrap();
    assert!(xml.contains(r#"xsi:type="PlanOfCharacteristicKindPredefinedItems""#));
    assert!(xml.contains(&format!(r#"<Item id="{string_item_uuid}">"#)));
    assert!(xml.contains("<v8:Type>xs:string</v8:Type>"));
    assert!(xml.contains("<v8:StringQualifiers>"));
    assert!(xml.contains("<v8:Length>10</v8:Length>"));
    assert!(xml.contains("<v8:AllowedLength>Variable</v8:AllowedLength>"));
    assert!(xml.contains(&format!(r#"<Item id="{ref_item_uuid}">"#)));
    assert!(
            xml.contains(r#"<v8:Type xmlns:d4p1="http://v8.1c.ru/8.1/data/enterprise/current-config">d4p1:ChartOfCharacteristicTypesRef.CorpusCharacteristics</v8:Type>"#)
        );
    let predefined_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{chart_uuid}.7"))
        .unwrap();
    assert_eq!(
        predefined_row.source_asset_path.as_deref(),
        Some("ChartsOfCharacteristicTypes/CorpusCharacteristics/Ext/Predefined.xml")
    );
}

#[test]
fn writes_form_help_xml_and_html_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[form_uuid], &[])
            .as_bytes(),
    );
    let form_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{0,\r\n{{13,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"ItemForm\",{{1,\"en\",\"Item form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{0}}\r\n}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let help = deflate_for_test(b"{5,1,\"ru\",{#base64:PGgxPkZvcm08L2gxPg==},0}");
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
        ConfigRow {
            file_name: format!("{form_uuid}.1"),
            part_no: 0,
            data_size: help.len() as i64,
            binary_hex: encode_hex_for_test(&help),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 2);
    assert_eq!(dumped.source_asset_rows, 1);
    assert!(
        fs::read_to_string(root.join("Catalogs/Products/Forms/ItemForm/Ext/Help.xml"))
            .unwrap()
            .contains("<Page>ru</Page>")
    );
    assert_eq!(
        fs::read(root.join("Catalogs/Products/Forms/ItemForm/Ext/Help/ru.html")).unwrap(),
        b"<h1>Form</h1>"
    );
    let help_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{form_uuid}.1"))
        .unwrap();
    assert_eq!(
        help_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Forms/ItemForm/Ext/Help.xml")
    );
}

#[test]
fn writes_template_metadata_xml_to_owner_or_common_template_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let owned_template_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let common_template_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[], &[owned_template_uuid])
            .as_bytes(),
    );
    let owned_template_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{2,0,\r\n{{3,\r\n{{1,0,{owned_template_uuid}}},\"Print\",{{1,\"en\",\"Print\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let owned_template_body = pack_moxel_spreadsheet_blob_from_xml(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<c>
				<i>2</i>
				<c>
					<f>0</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Hello &quot;Name&quot; &amp; &lt;Tag&gt;</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<defaultFormatIndex>1</defaultFormatIndex>
	<format>
		<width>72</width>
	</format>
</document>
"#,
    )
    .unwrap()
    .blob;
    let common_template_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{3,\r\n{{1,0,{common_template_uuid}}},\"SharedText\",{{1,\"en\",\"Shared text\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},4}},0}}"
            )
            .as_bytes(),
        );
    let common_template_body = deflate_for_test(b"\xef\xbb\xbfPlain text");
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: owned_template_uuid.to_string(),
            part_no: 0,
            data_size: owned_template_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&owned_template_metadata),
        },
        ConfigRow {
            file_name: format!("{owned_template_uuid}.0"),
            part_no: 0,
            data_size: owned_template_body.len() as i64,
            binary_hex: encode_hex_for_test(&owned_template_body),
        },
        ConfigRow {
            file_name: common_template_uuid.to_string(),
            part_no: 0,
            data_size: common_template_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&common_template_metadata),
        },
        ConfigRow {
            file_name: format!("{common_template_uuid}.0"),
            part_no: 0,
            data_size: common_template_body.len() as i64,
            binary_hex: encode_hex_for_test(&common_template_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 3);
    assert_eq!(dumped.source_asset_rows, 2);
    let owned_xml = fs::read_to_string(root.join("Catalogs/Products/Templates/Print.xml")).unwrap();
    let common_xml = fs::read_to_string(root.join("CommonTemplates/SharedText.xml")).unwrap();
    let common_body = fs::read(root.join("CommonTemplates/SharedText/Ext/Template.txt")).unwrap();
    let template_body =
        fs::read_to_string(root.join("Catalogs/Products/Templates/Print/Ext/Template.xml"))
            .unwrap();
    assert!(owned_xml.contains("<Template uuid=\"bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb\">"));
    assert!(owned_xml.starts_with('\u{feff}'));
    assert!(owned_xml.contains(r#"xmlns:app="http://v8.1c.ru/8.2/managed-application/core""#));
    assert!(owned_xml.contains(r#"version="2.20""#));
    assert!(owned_xml.contains("<Comment/>"));
    assert!(!owned_xml.contains("<Comment></Comment>"));
    assert!(!owned_xml.ends_with("\r\n"));
    assert!(owned_xml.contains("<TemplateType>SpreadsheetDocument</TemplateType>"));
    assert!(template_body.contains("<document xmlns=\"http://v8.1c.ru/8.2/data/spreadsheet\""));
    assert!(template_body.contains("<v8:content>Hello \"Name\" &amp; &lt;Tag&gt;</v8:content>"));
    assert!(!template_body.contains("&quot;Name&quot;"));
    assert!(template_body.contains("<i>2</i>"));
    assert!(common_xml.contains("<CommonTemplate uuid=\"cccccccc-cccc-4ccc-cccc-cccccccccccc\">"));
    assert!(common_xml.starts_with('\u{feff}'));
    assert!(common_xml.contains(r#"xmlns:app="http://v8.1c.ru/8.2/managed-application/core""#));
    assert!(common_xml.contains("<Comment/>"));
    assert!(!common_xml.contains("<Comment></Comment>"));
    assert!(!common_xml.ends_with("\r\n"));
    assert!(common_xml.contains("<TemplateType>TextDocument</TemplateType>"));
    assert_eq!(common_body, b"\xef\xbb\xbfPlain text");
    let template_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == owned_template_uuid)
        .unwrap();
    assert_eq!(
        template_row.metadata_xml_path.as_deref(),
        Some("Catalogs/Products/Templates/Print.xml")
    );
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{common_template_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("CommonTemplates/SharedText/Ext/Template.txt")
    );
    let spreadsheet_body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{owned_template_uuid}.0"))
        .unwrap();
    assert_eq!(
        spreadsheet_body_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Templates/Print/Ext/Template.xml")
    );
}

#[test]
fn decorative_line_group_number_survives_graphical_template_round_trip() {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, bodies_flowchart::graphical_schema_row, brace::Brace,
    };
    let root = std::env::temp_dir().join(format!("ibcmd-group-{}", uuid::Uuid::new_v4()));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    let template = root.join("CommonTemplates/T.xml");
    let body = root.join("CommonTemplates/T/Ext/Template.xml");
    fs::create_dir_all(body.parent().unwrap()).unwrap();
    // Designer 8.3.27.2342, XML 2.20: only GroupNumber differs between variants.
    let scheme = r#"{1,{3,3,{-10}},0,20,20,3,6,6,{"N",10},7,{"N",10},8,{"N",10},9,{"N",10},13,{"N",0},16,{"N",0}}"#;
    let line = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
    let row = |group: &str, reserved: u8| {
        let style = format!(
            "{{7,{{3,4,{{0}}}},{{3,3,{{-22}}}},{{3,3,{{-3}}}},{{7,3,0,1,100}},{{1,0}},1,1,1,0,0,0,{group},{reserved}}}"
        );
        let geometry = format!("{{{style},6,3,30,30,60,30,60,60,{line},0,0,0,0,0,1}}");
        let head = r#"{4,1,{1,0},"Line",0}"#;
        let item = format!("{{{head},3,-1,0,-1,1,{{{geometry}}}}}");
        format!("{{5,{{{scheme}}},1,1,{item},1}}")
    };
    let read = |group: &str, reserved| {
        parse_business_process_flowchart_text(&row(group, reserved), &BTreeMap::new())
    };
    let write = |xml: &str| {
        fs::write(&body, xml).unwrap();
        let context = DescriptorContext::with_files(&root, "2.20", &[]).unwrap();
        graphical_schema_row(&template, &context)
    };
    for group in [0, 1, 7, 65536, -1, i32::MIN, i32::MAX] {
        let chart = read(&group.to_string(), 0).unwrap_or_else(|| panic!("GroupNumber={group}"));
        let xml = format_business_process_flowchart_xml(&chart);
        assert!(xml.contains("<DecorativeLine>true</DecorativeLine>"));
        assert!(xml.contains(&format!("<GroupNumber>{group}</GroupNumber>")));
        let built = write(&xml).unwrap().unwrap();
        assert_eq!(
            built.at(&[4, 6, 0, 0, 12]).unwrap(),
            &Brace::num(i64::from(group))
        );
    }
    assert!(read("1", 1).is_none());
    let xml = format_business_process_flowchart_xml(&read("0", 0).unwrap());
    let missing = xml.replace("<GroupNumber>0</GroupNumber>", "");
    assert_eq!(
        write(&missing)
            .unwrap()
            .unwrap()
            .at(&[4, 6, 0, 0, 12])
            .unwrap(),
        &Brace::num(0)
    );
    for bad in ["", "abc", "1.5", "2147483648", "-2147483649"] {
        assert!(read(bad, 0).is_none());
        let invalid = xml.replace("<GroupNumber>0", &format!("<GroupNumber>{bad}"));
        assert!(
            write(&invalid)
                .unwrap_err()
                .to_string()
                .contains("GroupNumber")
        );
    }
}

/// End-to-end regression for the `extra` Template.txt defect (`output-
/// path-collisions-and-module-text-fallback-20260825.md` section 4, real
/// ERP UH bytes): an owned Template whose body is the brace-tuple
/// `GraphicalSchema` grammar (not pre-serialized XML) must land at
/// `Templates/<name>/Ext/Template.xml` with real decoded content -- the
/// platform's own path and format -- not at `Templates/<name>/Ext/
/// Template.txt` as raw undecoded text, which is a path the platform never
/// produces and was every one of that corpus's 64 `extra` files.
#[test]
fn writes_graphical_scheme_template_body_to_ext_template_xml() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let template_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let start_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let catalog_metadata = deflate_for_test(
        catalog_metadata_text_for_test("57", catalog_uuid, "Products", &[], &[template_uuid])
            .as_bytes(),
    );
    // The brace-tuple body is written as `GraphicalSchema`, which is the
    // type the stored code states outright.
    let template_metadata = deflate_for_test(
        format!(
            "{{1,\r\n{{2,8,\r\n{{3,\r\n{{1,0,{template_uuid}}},\"Scheme\",{{1,\"en\",\"Scheme\"}},\"\"}}\r\n,0}}\r\n}}"
        )
        .as_bytes(),
    );
    let scheme_header = r#"{1,{3,3,{-10}},0,20,20,3,6,6,{"N",10},7,{"N",10},8,{"N",10},9,{"N",10},13,{"N",0},16,{"N",0}}"#;
    // The same evidenced Start-item shape `writes_business_process_
    // flowchart_to_source_layout` uses (real `BusinessProcess.Flowchart`
    // grammar, proven to parse): style/geometry/shape unchanged, just one
    // item instead of three.
    let style = "{7,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,1,0,{0},1,100},{1,0},1,1,1,0,0,0,0,0}";
    let border = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
    let picture = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";
    let start_head = format!(r#"{{{{4,1,{{1,0}},"Start",1}},4,{start_uuid},0}}"#);
    let start_geometry =
        format!("{{{style},5,10,20,50,60,4,10,20,49,20,49,59,10,59,4,{picture},{border}}}");
    let start_shape = format!("{{{{{start_geometry},1}}}}");
    let start_item = format!("{{{start_head},2,{start_shape},{{0}}}}");
    let plain_text = format!("{{5,{{{scheme_header}}},1,2,{start_item},4}}");
    let template_body = deflate_for_test(plain_text.as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: template_uuid.to_string(),
            part_no: 0,
            data_size: template_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&template_metadata),
        },
        ConfigRow {
            file_name: format!("{template_uuid}.0"),
            part_no: 0,
            data_size: template_body.len() as i64,
            binary_hex: encode_hex_for_test(&template_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert!(
        !root
            .join("Catalogs/Products/Templates/Scheme/Ext/Template.txt")
            .exists(),
        "must not fall back to the TextDocument path the platform never produces"
    );
    let template_xml =
        fs::read_to_string(root.join("Catalogs/Products/Templates/Scheme/Ext/Template.xml"))
            .unwrap();
    assert!(template_xml.contains(r#"<GraphicalSchema xmlns="http://v8.1c.ru/8.3/xcf/scheme""#));
    assert!(template_xml.contains(&format!(r#"<Start id="1" uuid="{start_uuid}">"#)));
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{template_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Catalogs/Products/Templates/Scheme/Ext/Template.xml")
    );
}

#[test]
fn detects_data_composition_appearance_template_body() {
    let body = deflate_for_test(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<AppearanceTemplate xmlns="http://v8.1c.ru/8.1/data-composition-system/appearance-template">
	<dcscor:item xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core"/>
</AppearanceTemplate>
"#,
    );

    assert_eq!(
        infer_template_type_from_body(&body),
        Some("DataCompositionAppearanceTemplate")
    );
    let (path, kind) = template_body_source_asset("DataCompositionAppearanceTemplate").unwrap();
    assert_eq!(path, "Template.xml");
    assert!(matches!(kind, SourceAssetKind::InflatedBinary));
}

#[test]
fn builds_type_index_from_source_xml_generated_types_for_dcs_templates() {
    let type_id = "190a7469-3325-4d33-b5ec-28a63ac83b06";
    let row = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        text: format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\">\r\n\
\t<Catalog>\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogRef.Номенклатура\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>{type_id}</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>ecddcc80-b6f1-41da-a03d-229e0b5e6a61</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t</Catalog>\r\n\
</MetaDataObject>"
        ),
        object_code: None,
        header: None,
        kind: Some("Catalog".to_string()),
        folder: Some("Catalogs"),
    };

    let index = build_metadata_type_index_from_texts(&[row]);

    assert_eq!(
        index.get(type_id).map(String::as_str),
        Some("cfg:CatalogRef.Номенклатура")
    );
}

#[test]
fn builds_data_processor_object_generated_type_index() {
    let type_id = "7e631758-9404-4398-868d-12437ff752db";
    let row = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
        text: format!(
            r#"{{17,{{0,{type_id}}},"Loader",0,0,0,{{0}},{{0,11111111-1111-4111-8111-111111111111}}}}"#
        ),
        object_code: Some(17),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string(),
            name: "Loader".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("DataProcessor".to_string()),
        folder: Some("DataProcessors"),
    };

    let index = build_metadata_type_index_from_texts(&[row]);

    assert_eq!(
        index.get(type_id).map(String::as_str),
        Some("cfg:DataProcessorObject.Loader")
    );
}

/// A chart of characteristic types carries its data-lock mode in owner slot 36,
/// not slot 51: the 8.3.27.2214 `CorpusCharacteristics` corpus has `0` there and
/// exports `Automatic`, while this chart has `1` and exports `Managed`. Slot 51
/// is `1` in both, so it cannot carry the mode.
///
/// Provenance (`manifest.json` in the fixture directory): storage element
/// `dabae379-6356-497a-aab5-cf102f16a72a` of 1C:Trade Management 11.5.27.75's
/// `1cv8.cf`, packed body sha256
/// `6988feda821613ac0866240949273f7fb115f4ec8237a781bac30088751be053`; the
/// platform's own `ChartsOfCharacteristicTypes/ВопросыДляАнкетирования.xml`
/// from an `ibcmd config export` capture with 1C:Enterprise 8.3.27.2214
/// (sha256 `a2105a5985e5452e8c4004f2f04dcf552ff584bb07c38ac1772bec98662329f3`)
/// carries `<DataLockControlMode>Managed</DataLockControlMode>`.
#[test]
fn platform_chart_of_characteristic_types_carries_the_data_lock_mode_in_slot_36() {
    let packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "chart-of-characteristic-types-ut-managed-lock/raw-packed.bin.b64"
    )))
    .expect("platform-attested chart payload");
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "6988feda821613ac0866240949273f7fb115f4ec8237a781bac30088751be053"
    );
    let inflated = inflate_raw_deflate(&packed).expect("platform-attested chart raw-deflate body");
    assert_eq!(
        format!("{:x}", Sha256::digest(&inflated)),
        "e215b50a4b159affe09b6392b4d675aa5b17c9f5bc43be2053b759ad9e874395"
    );

    let text = String::from_utf8(inflated).expect("chart body is UTF-8");
    let body = text.trim_start_matches('\u{feff}');
    let header = parse_metadata_header_from_text(body, "dabae379-6356-497a-aab5-cf102f16a72a")
        .expect("chart header");
    let mut diagnostic = None;
    let owner_graph = decode_owner_graph_for_family_parser(
        owner_graph::OwnerGraphFamily::ChartOfCharacteristicTypes,
        body,
        &header,
        &mut diagnostic,
    )
    .expect("chart owner graph");

    assert_eq!(
        owner_graph.owner_fields.get(36).map(|field| field.trim()),
        Some("1")
    );
    assert_eq!(
        owner_graph.owner_fields.get(51).map(|field| field.trim()),
        Some("1")
    );
}

fn generated_type_source_row(file_name: &str, type_id: &str, name: &str) -> MetadataTextRow {
    MetadataTextRow {
        file_name: file_name.to_string(),
        text: format!(
            r#"<MetaDataObject xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><Catalog><InternalInfo><xr:GeneratedType name="{name}" category="Ref"><xr:TypeId>{type_id}</xr:TypeId></xr:GeneratedType></InternalInfo></Catalog></MetaDataObject>"#
        ),
        object_code: None,
        header: None,
        kind: Some("Catalog".to_string()),
        folder: Some("Catalogs"),
    }
}

#[test]
fn generated_type_builder_records_collisions_without_changing_last_writer_indexes() {
    let duplicate_id = "190a7469-3325-4d33-b5ec-28a63ac83b06";
    let unique_id = "290a7469-3325-4d33-b5ec-28a63ac83b06";
    let rows = [
        generated_type_source_row("first", duplicate_id, "CatalogRef.First"),
        generated_type_source_row(
            "second",
            &duplicate_id.to_ascii_uppercase(),
            "CatalogRef.Second",
        ),
        generated_type_source_row("unique", unique_id, "CatalogRef.Unique"),
    ];
    let indexes = build_metadata_type_indexes_from_texts(&rows);

    assert_eq!(
        indexes.references.get(duplicate_id).map(String::as_str),
        Some("cfg:CatalogRef.Second")
    );
    assert!(indexes.reference_collisions.contains(duplicate_id));
    assert!(!indexes.reference_collisions.contains(unique_id));
    assert!(matches!(
        indexes.dcs.get(duplicate_id),
        Some(DcsTypeResolution::Type { qname }) if qname == "cfg:CatalogRef.Second"
    ));

    let same_qname = build_metadata_type_indexes_from_texts(&[
        generated_type_source_row("same-first", duplicate_id, "CatalogRef.Same"),
        generated_type_source_row(
            "same-second",
            &duplicate_id.to_ascii_uppercase(),
            "CatalogRef.Same",
        ),
    ]);
    assert!(same_qname.reference_collisions.contains(duplicate_id));
    assert_eq!(
        same_qname.references.get(duplicate_id).map(String::as_str),
        Some("cfg:CatalogRef.Same")
    );
}

#[test]
fn detects_data_composition_schema_template_body_with_container_prefix() {
    let body = deflate_for_test(
            concat!(
                "\0\0\0\0\0\0\0\0",
                "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
                "<SchemaFile xmlns=\"\">\r\n",
                "\t<dataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\"/>\r\n",
                "</SchemaFile>"
            )
            .as_bytes(),
        );

    assert_eq!(
        infer_template_type_from_body(&body),
        Some("DataCompositionSchema")
    );
}

#[test]
fn detects_graphical_schema_template_body() {
    let body = deflate_for_test(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<GraphicalSchema xmlns="http://v8.1c.ru/8.3/xcf/scheme" version="2.21">
	<Items/>
</GraphicalSchema>
"#,
    );

    assert_eq!(
        infer_template_type_from_body(&body),
        Some("GraphicalSchema")
    );
    let (path, kind) = template_body_source_asset("GraphicalSchema").unwrap();
    assert_eq!(path, "Template.xml");
    assert!(matches!(kind, SourceAssetKind::TemplateGraphicalScheme));
}

/// Real ERP UH bytes (`output-path-collisions-and-module-text-fallback-
/// 20260825.md` section 4) showed a `GraphicalSchema` Template body is not
/// always pre-serialized XML after raw-deflate: the platform also stores it
/// in the same brace-tuple grammar `BusinessProcess.Flowchart`'s `Ext/
/// Flowchart.xml` decodes from (`{5, <scheme>, <count>, <code>, <item>,
/// ..., <trailer>}`). Every one of that corpus's 64 `extra` files was this
/// shape defaulting to `TextDocument` because none of `infer_template_type_
/// from_body`'s three XML markers matched non-XML content. This is the
/// positive-marker regression test for that default: a body with no
/// `TemplateType` hint and no XML markers, but that does structurally
/// match the flowchart grammar (declared item count implies the record's
/// own length), must be recognized as `GraphicalSchema`, not fall through
/// to `TextDocument`.
#[test]
fn detects_graphical_scheme_template_body_in_brace_tuple_grammar() {
    let scheme_header = r#"{1,{3,3,{-10}},0,20,20,3,6,6,{"N",10},7,{"N",10},8,{"N",10},9,{"N",10},13,{"N",0},16,{"N",0}}"#;
    let start_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let start_head = format!(r#"{{{{4,1,{{1,0}},"Start",1}},4,{start_uuid},0}}"#);
    let start_item = format!("{{{start_head},2,{{0}},{{0}}}}");
    let body = deflate_for_test(format!("{{5,{scheme_header},1,2,{start_item},4}}").as_bytes());

    assert!(looks_like_graphical_scheme_blob_text(
        std::str::from_utf8(&inflate_raw_deflate(&body).unwrap()).unwrap()
    ));
    assert_eq!(
        infer_template_type_from_body(&body),
        Some("GraphicalSchema")
    );

    // A near-miss must not false-positive: same leading discriminator, but
    // the declared item count does not imply the record's actual length
    // (here: 0 items claimed, but one item pair still present). Free-form
    // `TextDocument` prose could never coincidentally satisfy the full
    // structural check above, but this confirms the check is the exact
    // declared-length match doctrine calls for, not a bare prefix sniff.
    let miscounted =
        deflate_for_test(format!("{{5,{scheme_header},0,2,{start_item},4}}").as_bytes());
    assert_eq!(
        infer_template_type_from_body(&miscounted),
        Some("TextDocument")
    );
}

#[test]
fn rewrites_internal_help_links_to_metadata_references() {
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let unknown_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let refs = BTreeMap::from([(uuid.to_string(), "Catalog.Products".to_string())]);
    let html = format!(
        r#"<a href="../id{uuid}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a">Products</a><a href="../id{unknown_uuid}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a">Unknown</a><a href="https://example.com">External</a><a href="about:../id{uuid}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a">Keep</a>"#
    );

    let rewritten = String::from_utf8(rewrite_help_links(html.as_bytes(), &refs)).unwrap();

    assert!(rewritten.contains(r#"href="Catalog.Products/Help""#));
    assert!(rewritten.contains(&format!(r#"href="../id{unknown_uuid}/"#)));
    assert!(rewritten.contains(r#"href="https://example.com""#));
    assert!(rewritten.contains(&format!(r#"href="about:../id{uuid}/"#)));
}

#[test]
fn rewrites_help_picture_sources_to_metadata_references() {
    let common_picture_uuid = "c5b8bf21-5c8f-4e5b-8b85-bfac387ce99a";
    let refs = BTreeMap::from([(
        common_picture_uuid.to_string(),
        "CommonPicture.Напоминание".to_string(),
    )]);
    let html = format!(
        concat!(
            r#"<img src="../../mdpicture/id{common}/00000000-0000-0000-0000-000000000000"></img>"#,
            r#"<img src="../../mdpicture/id509c4a7f-6406-4388-bb8c-bc81fb5131aa/00000000-0000-0000-0000-000000000000"></img>"#,
            r#"<img src="../../mdpicture/idn-1"></img>"#,
            r#"<img src="../../mdpicture/id00000000-0000-0000-0000-000000000000/00000000-0000-0000-0000-000000000000"></img>"#
        ),
        common = common_picture_uuid
    );

    let rewritten = String::from_utf8(rewrite_help_links(html.as_bytes(), &refs)).unwrap();

    assert!(rewritten.contains(r#"<img src="CommonPicture.Напоминание">"#));
    assert!(rewritten.contains(r#"<img src="StdPicture.BusinessProcess">"#));
    assert!(rewritten.contains(r#"<img src="StdPicture.InputFieldSelect">"#));
    assert!(rewritten.contains(
        r#"<img src="../../mdpicture/id00000000-0000-0000-0000-000000000000/00000000-0000-0000-0000-000000000000">"#
    ));
}

#[test]
fn keeps_the_anchor_of_an_internal_help_link() {
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let refs = BTreeMap::from([(uuid.to_string(), "Catalog.Products".to_string())]);
    let html =
        format!(r#"<a href="../id{uuid}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a#abc123">One</a>"#);

    let rewritten = String::from_utf8(rewrite_help_links(html.as_bytes(), &refs)).unwrap();

    assert_eq!(
        rewritten,
        r#"<a href="Catalog.Products/Help#abc123">One</a>"#
    );
}

#[test]
fn rewrites_help_attachment_folder_to_the_exported_files_directory() {
    let refs = BTreeMap::new();
    let html = concat!(
        r#"<img src="038b5c85-fb1c-4082-9c4c-e69f8928bf3a_files/error.png"></img>"#,
        r#"<img src="_files/plain.png"></img>"#,
        r#"<img src="notauuid_files/kept.png"></img>"#,
        r#"<img src="00000000-0000-0000-0000-000000000000_files/kept.png"></img>"#
    );

    let rewritten = String::from_utf8(rewrite_help_links(html.as_bytes(), &refs)).unwrap();

    assert!(
        rewritten.contains(r#"<img src="_files/error.png">"#),
        "{rewritten}"
    );
    assert!(rewritten.contains(r#"<img src="_files/plain.png">"#));
    assert!(rewritten.contains(r#"<img src="notauuid_files/kept.png">"#));
    assert!(
        rewritten.contains(r#"<img src="00000000-0000-0000-0000-000000000000_files/kept.png">"#),
        "{rewritten}"
    );
}

#[test]
fn normalizes_help_pages_to_lf_after_link_rewrite() {
    let refs = BTreeMap::new();
    let html = "<p>one</p>\r\n<p>two</p>\r\n";

    let rewritten = rewrite_help_links(html.as_bytes(), &refs);

    assert_eq!(rewritten, b"<p>one</p>\n<p>two</p>\n");
}

/// Fixture: `tests/fixtures/moxel_signature_stamp_raw.txt`, 2368 bytes, sha256
/// `dd1b56edffc4af754d08d24c2266603ba55b1c6b9f6de9cc2b96ea9ed6fd59e5`. It is the
/// complete native MOXCEL body of the `Штамп` template of catalog
/// `СертификатыКлючейЭлектроннойПодписиИШифрования` in 1С:Управление торговлей
/// 11.5.27.75 (`1cv8.cf`), as produced by this project's compatible-MXL
/// decoder.
///
/// The body this test used to carry was a cut-down rewrite of that one - its
/// columns record removed, its format table replaced with a shorter invented
/// one and its style reference re-pointed at a uuid the document does not
/// carry. Every number below is now the platform's own for the real body: the
/// eleven rows, the seventeen pool entries, and `<defaultFormatIndex>17`.
#[test]
fn formats_moxel_observed_columns_empty_rows_and_cell_formats() {
    let object_refs = BTreeMap::from([(
        "802c7f0d-1a6d-4aaa-a8a3-3f1ea59b4fee".to_string(),
        "StyleItem.ЦветШтампаЭП".to_string(),
    )]);
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_signature_stamp_raw.txt"),
        &object_refs,
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<size>3</size>"));
    assert!(
        xml.contains("<index>2</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>3</formatIndex>")
    );
    assert!(xml.contains("<empty>true</empty>"));
    assert!(!xml.contains("<formatIndex>1</formatIndex>\r\n\t\t\t<empty>true</empty>"));
    assert!(xml.contains("<f>4</f>"));
    assert!(xml.contains("<f>5</f>"));
    assert!(xml.contains("<f>6</f>"));
    assert!(xml.contains("<f>5</f>\r\n\t\t\t\t\t<tl/>"));
    assert!(xml.contains("ДОКУМЕНТ ПОДПИСАН\nЭЛЕКТРОННОЙ ПОДПИСЬЮ"));
    assert!(xml.contains("<parameter>ТекстОтметки</parameter>"));
    assert!(!xml.contains("<v8:content>ТекстОтметки</v8:content>"));
    assert!(xml.contains("<templateMode>true</templateMode>"));
    assert!(xml.contains("<defaultFormatIndex>17</defaultFormatIndex>"));
    assert!(xml.contains("<height>11</height>"));
    assert!(xml.contains("<vgRows>11</vgRows>"));
    assert_eq!(
        xml.matches("\t<format>\r\n").count() + xml.matches("\t<format/>\r\n").count(),
        17
    );
    assert_eq!(xml.matches("\t<format/>\r\n").count(), 0);
    assert!(xml.contains("\t<format>\r\n\t\t<width>25</width>\r\n\t</format>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>85</width>\r\n\t</format>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>226</width>\r\n\t</format>"));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<leftBorder>0</leftBorder>\r\n\t\t<topBorder>0</topBorder>\r\n\t\t<rightBorder>0</rightBorder>\r\n\t\t<height>45</height>\r\n\t\t<width>72</width>\r\n\t\t<verticalAlignment>Top</verticalAlignment>\r\n\t</format>"
    ));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<rightBorder>1</rightBorder>\r\n\t\t<borderColor>style:ЦветШтампаЭП</borderColor>\r\n\t\t<width>219</width>\r\n\t\t<horizontalAlignment>Center</horizontalAlignment>\r\n\t\t<textColor>style:ЦветШтампаЭП</textColor>\r\n\t\t<protection>true</protection>\r\n\t</format>"
    ));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<font>1</font>\r\n\t\t<topBorder>1</topBorder>\r\n\t\t<rightBorder>1</rightBorder>\r\n\t\t<borderColor>style:ЦветШтампаЭП</borderColor>\r\n\t\t<width>139</width>\r\n\t\t<horizontalAlignment>Center</horizontalAlignment>\r\n\t\t<textColor>style:ЦветШтампаЭП</textColor>\r\n\t\t<textPlacement>Block</textPlacement>\r\n\t\t<protection>true</protection>\r\n\t\t<indent>0</indent>\r\n\t\t<autoIndent>0</autoIndent>\r\n\t</format>"
    ));
    assert!(xml.contains("\t<format>\r\n\t\t<width>72</width>\r\n\t</format>"));
    assert!(xml.contains("\t<picture>\r\n\t\t<index>0</index>\r\n\t\t<picture/>\r\n\t</picture>"));
    let default_format_index_pos = xml
        .find("<defaultFormatIndex>17</defaultFormatIndex>")
        .unwrap();
    let height_pos = xml.find("<height>11</height>").unwrap();
    let merge_pos = xml.find("<merge>").unwrap();
    assert!(default_format_index_pos < merge_pos);
    assert!(height_pos < merge_pos);
    assert!(xml.contains("<merge>\r\n\t\t<r>1</r>\r\n\t\t<c>1</c>\r\n\t\t<h>1</h>\r\n\t</merge>"));
    assert!(xml.contains(
        "<merge>\r\n\t\t<r>3</r>\r\n\t\t<c>1</c>\r\n\t\t<h>2</h>\r\n\t\t<w>1</w>\r\n\t</merge>"
    ));
    assert!(xml.contains("<namedItem xsi:type=\"NamedItemCells\">"));
    assert!(xml.contains("<name>Штамп</name>"));
    assert!(xml.contains("<type>Rectangle</type>"));
    assert!(xml.contains(
        "<line width=\"1\" gap=\"false\">\r\n\t\t<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">None</v8ui:style>\r\n\t</line>"
    ));
    assert!(xml.contains(
        "<font faceName=\"Arial\" height=\"6\" bold=\"false\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>"
    ));
    assert!(xml.contains(
        "<font faceName=\"Arial\" height=\"8\" bold=\"true\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>"
    ));
    let line_pos = xml.find("<line width=\"1\"").unwrap();
    let font_pos = xml.find("<font faceName=\"Arial\"").unwrap();
    let format_pos = xml.find("<format>").unwrap();
    let picture_pos = xml.find("<picture>").unwrap();
    assert!(line_pos < font_pos);
    assert!(font_pos < format_pos);
    assert!(format_pos < picture_pos);
}

#[test]
fn formats_moxel_single_column_empty_row_without_prefix() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},0,{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,3,0,0,1,0,{16,1,{1,1,{\"\",\"Описание\"}},0},1,0,0,2,0,1,0,{16,2,{1,1,{\"\",\"Название\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,3},3,0,0,0,0,0,0,0,0,{0},{0},{0},{3,\"Заголовок\",{1,{1,-1,0,-1,0,00000000-0000-0000-0000-000000000000},0},\"ПустаяСтрока\",{1,{1,-1,1,-1,1,00000000-0000-0000-0000-000000000000},0},\"СодержаниеОтчета\",{1,{1,-1,2,-1,2,00000000-0000-0000-0000-000000000000},0}},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,0,1,0,1,3,{32769,0,1},{32768,1},{128,509},1,{7,0,575,80,0,0,0,700,0,0,0,0,0,0,0,0,\"Arial\",1,100},0,0,0,2,{3,3,{-1}},{3,3,{-3}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{0},0,0,0,1,0,0,0}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<size>1</size>"));
    assert_eq!(xml.matches("<columnsItem>").count(), 1);
    assert!(xml.contains("<index>1</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"));
    assert!(xml.contains("<f>2</f>\r\n\t\t\t\t\t<parameter>Описание</parameter>"));
    assert!(xml.contains("<f>3</f>\r\n\t\t\t\t\t<parameter>Название</parameter>"));
    assert!(!xml.contains("<i>3</i>"));
    assert!(xml.contains("<defaultFormatIndex>4</defaultFormatIndex>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>509</width>\r\n\t</format>"));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<fillType>Parameter</fillType>\r\n\t</format>"
    ));
    assert!(xml.contains("\t<format>\r\n\t\t<fillType>Parameter</fillType>\r\n\t</format>"));
}

#[test]
fn formats_moxel_simple_template_empty_row_range_and_style_formats() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{1,1,{4,0,{0},1,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0},0,{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,6,0,0,1,0,{24,1,\"Наименование\",{1,1,{\"\",\"Заголовок\"}},0},1,0,0,2,0,0,3,0,0,4,0,1,0,{16,2,{1,1,{\"\",\"Группа\"}},0},5,0,1,0,{16,3,{1,1,{\"\",\"Заголовок\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,4},6,0,0,0,0,0,0,0,0,{0},{0},{0},{2,\"Заголовок\",{1,{3,0,0,0,0,00000000-0000-0000-0000-000000000000},0},\"Шапка2Строки\",{1,{3,0,4,0,5,00000000-0000-0000-0000-000000000000},0}},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,0,1,0,1,4,{20402178753,0,66,319,24,2,1,0,1,0,0},{32799,1,0,0,0,0,1},{32798,0,0,0,0,1},{128,135},2,{7,2,60,{-31},700,0,0,0,1,100},{7,0,575,80,0,0,0,700,0,0,0,0,0,0,0,0,\"Arial\",1,100},0,0,0,3,{3,3,{-1}},{3,3,{-3}},{3,3,{-7}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{0},1,{1,0},0,0,1,0,0,0}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains(
        "<index>1</index>\r\n\t\t<indexTo>3</indexTo>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"
    ));
    assert!(!xml.contains("<index>2</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"));
    assert!(!xml.contains(
        "<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">None</v8ui:style>"
    ));
    assert!(xml.contains(
            "<font ref=\"style:NormalTextFont\" bold=\"true\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"StyleItem\"/>"
        ));
    assert!(xml.contains(
            "<font faceName=\"Arial\" height=\"8\" bold=\"true\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<height>66</height>\r\n\t\t<width>319</width>\r\n\t\t<verticalAlignment>Center</verticalAlignment>\r\n\t\t<backColor>style:ButtonBackColor</backColor>\r\n\t\t<fillType>Parameter</fillType>\r\n\t\t<bySelectedColumns>false</bySelectedColumns>\r\n\t\t<indent>1</indent>\r\n\t\t<autoIndent>0</autoIndent>\r\n\t\t<mask/>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>1</font>\r\n\t\t<border>0</border>\r\n\t\t<fillType>Parameter</fillType>\r\n\t</format>"
        ));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<border>0</border>\r\n\t\t<fillType>Parameter</fillType>\r\n\t</format>"
    ));
    assert!(xml.contains("\t<format>\r\n\t\t<width>135</width>\r\n\t</format>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>72</width>\r\n\t</format>"));
}

#[test]
fn formats_moxel_standard_print_picture_ref() {
    // The record layout is the one the platform writes: every picture record in
    // the native corpus carries the trailing `"",-1,-1,<transparency>,0,""`.
    let picture = parse_moxel_picture("{4,0,{-13},\"\",-1,-1,0,0,\"\"}", &BTreeMap::new()).unwrap();

    assert_eq!(picture.index, 0);
    assert_eq!(picture.ref_name.as_deref(), Some("v8ui:Print"));
    assert_eq!(picture.payload, None);
}

#[test]
fn formats_moxel_standard_picture_refs() {
    let cases = [
        ("{4,0,{-13},\"\",-1,-1,0,0,\"\"}", "v8ui:Print"),
        (
            "{4,1,{-6},\"\",-1,-1,0,0,\"\"}",
            "v8ui:InputFieldCalculator",
        ),
        (
            "{4,2,{0,4b54770b-d069-4c0e-9b17-5cc2a01134d9},\"\",-1,-1,0,0,\"\"}",
            "v8ui:Information",
        ),
        (
            "{4,3,{0,818ab7d0-4654-4542-bd5e-fd9d1352b5a1},\"\",-1,-1,0,0,\"\"}",
            "v8ui:SaveFile",
        ),
    ];

    for (text, expected_ref) in cases {
        let picture = parse_moxel_picture(text, &BTreeMap::new()).unwrap();
        assert_eq!(picture.ref_name.as_deref(), Some(expected_ref));
        assert_eq!(picture.payload, None);
    }
}

#[test]
fn formats_moxel_embedded_picture_payload_is_preserved() {
    let picture = parse_moxel_picture(
        "{4,3,{0},\"\",-1,-1,0,{{#base64:UEsDBA==}}}",
        &BTreeMap::new(),
    )
    .unwrap();
    let mut xml = String::new();

    assert_eq!(picture.index, 3);
    assert_eq!(picture.ref_name, None);
    assert_eq!(picture.payload.as_deref(), Some("UEsDBA=="));

    push_moxel_picture_xml(&mut xml, &picture);

    assert!(xml.contains("<picture t=\"false\">UEsDBA==</picture>"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_global_format_indexes() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>3</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
		<columnsItem>
			<index>1</index>
			<column>
				<formatIndex>2</formatIndex>
			</column>
		</columnsItem>
		<columnsItem>
			<index>2</index>
			<column>
				<formatIndex>3</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<formatIndex>5</formatIndex>
			<c>
				<c>
					<f>6</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Hello</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<format>
		<width>40</width>
	</format>
	<format>
		<width>50</width>
	</format>
	<format>
		<width>60</width>
	</format>
	<format>
		<fillType>Parameter</fillType>
	</format>
	<format>
		<horizontalAlignment>Center</horizontalAlignment>
	</format>
	<format>
		<verticalAlignment>Center</verticalAlignment>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<formatIndex>4</formatIndex>"));
    assert!(extracted.contains("<f>5</f>"));
}

#[test]
fn spreadsheet_pack_extract_preserves_non_one_based_column_format_indexes() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>2</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>3</formatIndex>
			</column>
		</columnsItem>
		<columnsItem>
			<index>1</index>
			<column>
				<formatIndex>4</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<formatIndex>5</formatIndex>
			<c>
				<c>
					<f>6</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Cell</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<format>
		<width>10</width>
	</format>
	<format>
		<width>20</width>
	</format>
	<format>
		<width>30</width>
	</format>
	<format>
		<width>40</width>
	</format>
	<format>
		<horizontalAlignment>Center</horizontalAlignment>
	</format>
	<format>
		<verticalAlignment>Center</verticalAlignment>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(
        extracted
            .contains("<index>0</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>1</formatIndex>")
    );
    assert!(
        extracted
            .contains("<index>1</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>2</formatIndex>")
    );
    assert!(extracted.contains("<formatIndex>3</formatIndex>"));
    assert!(extracted.contains("<f>4</f>"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_vertical_unmerge() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<empty>true</empty>
		</row>
	</rowsItem>
	<merge>
		<r>2</r>
		<c>1</c>
		<w>3</w>
	</merge>
	<verticalUnmerge>
		<r>3</r>
		<c>1</c>
		<w>3</w>
	</verticalUnmerge>
	<defaultFormatIndex>1</defaultFormatIndex>
	<format>
		<width>72</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert_eq!(extracted.matches("<merge>").count(), 1);
    assert_eq!(extracted.matches("<verticalUnmerge>").count(), 1);
    assert!(extracted.contains(
        "<verticalUnmerge>\r\n\t\t<r>3</r>\r\n\t\t<c>1</c>\r\n\t\t<w>3</w>\r\n\t</verticalUnmerge>"
    ));
}

#[test]
fn spreadsheet_extract_formats_horizontal_unmerge_and_merge_columns_id() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 0,
            columns: Vec::new(),
        }],
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: Some(72),
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: Vec::new(),
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: Vec::new(),
        }],
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: vec![MoxelMerge {
            row: -1,
            column: 5,
            height: 0,
            width: 1,
            columns_id: Some("e3f5122b-a98a-459d-a9ef-d9b6788c0769".to_string()),
        }],
        horizontal_unmerges: vec![MoxelMerge {
            row: 14,
            column: 2,
            height: 1,
            width: 0,
            columns_id: None,
        }],
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: Some(1),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 15,
    };

    let extracted = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(extracted.contains(
            "<merge>\r\n\t\t<r>-1</r>\r\n\t\t<c>5</c>\r\n\t\t<w>1</w>\r\n\t\t<columnsID>e3f5122b-a98a-459d-a9ef-d9b6788c0769</columnsID>\r\n\t</merge>"
        ));
    assert!(extracted.contains(
            "<horizontalUnmerge>\r\n\t\t<r>14</r>\r\n\t\t<c>2</c>\r\n\t\t<h>1</h>\r\n\t</horizontalUnmerge>"
        ));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_text_entity_spacing() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<c>
				<c>
					<f>0</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>CatalogRef &quot;ReportsKinds&quot; -&amp;nbsp;the report type</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<defaultFormatIndex>1</defaultFormatIndex>
	<format>
		<width>72</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("CatalogRef \"ReportsKinds\" -&amp;nbsp;the report type"));
    assert!(!extracted.contains("&quot;ReportsKinds&quot;"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_empty_sheet() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>0</size>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<empty>true</empty>
		</row>
	</rowsItem>
	<templateMode>true</templateMode>
	<defaultFormatIndex>1</defaultFormatIndex>
	<vgRows>0</vgRows>
	<format>
		<width>72</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<empty>true</empty>"));
}

#[test]
fn spreadsheet_extract_omits_default_print_settings() {
    let print_settings = parse_moxel_print_settings_field(
            r#"{{0,6,6,{"N",1000},7,{"N",1000},8,{"N",1000},9,{"N",1000},10,{"N",1000},11,{"N",1000}}}"#,
        )
        .unwrap();
    assert!(print_settings.is_default_margins_only());
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 0,
            columns: Vec::new(),
        }],
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: Some(72),
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: Vec::new(),
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: Vec::new(),
        }],
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: Some(print_settings),
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: Some(1),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };

    let extracted = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(!extracted.contains("<printSettings>"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_row_columns_id() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>2</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
		<columnsItem>
			<index>1</index>
			<column>
				<formatIndex>2</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<columns>
		<id>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</id>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>3</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<c>
				<c>
					<f>4</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>First</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<rowsItem>
		<index>1</index>
		<row>
			<formatIndex>4</formatIndex>
			<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>
			<c>
				<c>
					<f>5</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Hello</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<format>
		<width>10</width>
	</format>
	<format>
		<width>20</width>
	</format>
	<format>
		<width>30</width>
	</format>
	<format>
		<width>40</width>
	</format>
	<format>
		<width>50</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>"));
    assert!(!extracted.contains("<defaultFormatIndex>"));
    assert_eq!(extracted.matches("\n\t<format").count(), 5);
    assert!(!extracted.contains("\t<format/>\r\n"));
    assert!(extracted.contains("<formatIndex>4</formatIndex>"));
    assert!(extracted.contains("<f>5</f>"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_row_zero_columns_id() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<columns>
		<id>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</id>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>
			<c>
				<c>
					<f>2</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Hello</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<format>
		<width>10</width>
	</format>
	<format>
		<width>20</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>"));
    assert!(!extracted.contains("<defaultFormatIndex>"));
    assert_eq!(extracted.matches("\n\t<format").count(), 2);
    assert!(!extracted.contains("\t<format/>\r\n"));
    assert!(extracted.contains("<f>2</f>"));
}

#[test]
fn spreadsheet_pack_extract_roundtrip_preserves_multiple_row_columns_id_from_zero() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core">
	<columns>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<columns>
		<id>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</id>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<columns>
		<id>bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb</id>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>
			<c>
				<c>
					<f>2</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>First</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<rowsItem>
		<index>1</index>
		<row>
			<columnsID>bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb</columnsID>
			<c>
				<c>
					<f>2</f>
					<tl>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Second</v8:content>
						</v8:item>
					</tl>
				</c>
			</c>
		</row>
	</rowsItem>
	<format>
		<width>10</width>
	</format>
	<format>
		<width>20</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>"));
    assert!(extracted.contains("<columnsID>bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb</columnsID>"));
    assert!(!extracted.contains("<defaultFormatIndex>"));
    assert_eq!(extracted.matches("\n\t<format").count(), 2);
    assert!(!extracted.contains("\t<format/>\r\n"));
    assert_eq!(extracted.matches("<f>2</f>").count(), 2);
}

#[test]
fn spreadsheet_pack_extract_preserves_global_default_for_multiple_column_sets() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
	<columns>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<columns>
		<id>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</id>
		<size>1</size>
		<columnsItem>
			<index>0</index>
			<column>
				<formatIndex>1</formatIndex>
			</column>
		</columnsItem>
	</columns>
	<rowsItem>
		<index>0</index>
		<row>
			<c>
				<c>
					<f>2</f>
				</c>
			</c>
		</row>
	</rowsItem>
	<defaultFormatIndex>2</defaultFormatIndex>
	<format>
		<width>10</width>
	</format>
	<format>
		<width>20</width>
	</format>
</document>
"#;

    let first = pack_moxel_spreadsheet_blob_from_xml(xml).unwrap();
    let extracted =
        extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).expect("first extract");
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again =
        extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).expect("second extract");

    assert_eq!(extracted, extracted_again);
    assert!(extracted.contains("<defaultFormatIndex>2</defaultFormatIndex>"));
    assert_eq!(extracted.matches("\n\t<format").count(), 2);
    assert!(!extracted.contains("\t<format/>\r\n"));
}

#[test]
fn formats_moxel_receipt_columns_headers_style_font_and_default_format() {
    let object_refs = BTreeMap::from([(
        "757b547b-b79c-459a-a64a-eef19a09a38f".to_string(),
        "StyleItem.ГиперссылкаЦвет".to_string(),
    )]);
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{32,0},{0},0,{16,0,{1,0},1,{1,{1,0},1}},{16,0,{1,0},1,{1,{1,0},1}},{16,0,{1,0},1,{1,{1,0},1}},{16,0,{1,0},1,{1,{1,0},1}},{16,0,{1,0},1,{1,{1,0},1}},{16,0,{1,0},1,{1,{1,0},1}},1,2,4,0,0,2,0,{16,1,{1,1,{\"\",\"Наименование\"}},0},1,{16,2,{1,1,{\"\",\"Значение\"}},0},1,3,1,0,{16,4,{1,1,{\"\",\"Значение\"}},0},2,0,1,0,{24,5,\"Файл\",{1,1,{\"ru\",\"Открыть для просмотра\"}},0},3,6,1,0,{16,1,{1,1,{\"\",\"Значение\"}},0},{2,0,00000000-0000-0000-0000-000000000000,12,0,7,1,8,2,9,3,9,4,9,5,9,6,9,7,9,8,9,9,9,10,9,11,9},4,0,0,0,0,0,0,0,0,{2,{0,1,1,1,0},{0,3,1,3,0}},{0},{0},{4,\"Заголовок\",{1,{1,-1,1,-1,1,00000000-0000-0000-0000-000000000000},0},\"ОткрытьДляПросмотра\",{1,{1,-1,2,-1,2,00000000-0000-0000-0000-000000000000},0},\"Строка\",{1,{1,-1,0,-1,0,00000000-0000-0000-0000-000000000000},0},\"Текст\",{1,{1,-1,3,-1,3,00000000-0000-0000-0000-000000000000},0}},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,1,2,1,2,9,{49152,3,1},{49312,0,68,3,1},{1,0},{49569,0,0,68,6,3,1},{67109889,1,3,1},{16384,3},{128,403},{128,377},{128,68},2,{7,0,575,80,0,0,0,700,0,0,0,0,0,0,0,0,\"Arial\",1,100},{7,2,60,{-32},400,0,1,0,1,100},0,0,0,4,{3,0,{8765644}},{3,3,{-1}},{3,3,{-3}},{3,3,{0,757b547b-b79c-459a-a64a-eef19a09a38f}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{1,0,{3,3,{-28}}},0,0,0,1,0,0,0}",
            &object_refs,
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("\t<columns>\r\n\t\t<size>2</size>"));
    assert!(
        xml.contains("<index>11</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>3</formatIndex>")
    );
    assert_eq!(xml.matches("<columnsItem>").count(), 12);
    assert!(xml.contains("<leftHeader>\r\n\t\t<f>0</f>\r\n\t\t<tfl/>\r\n\t</leftHeader>"));
    assert!(xml.contains("<rightFooter>\r\n\t\t<f>0</f>\r\n\t\t<tfl/>\r\n\t</rightFooter>"));
    assert!(xml.contains("<defaultFormatIndex>10</defaultFormatIndex>"));
    assert!(xml.contains("<f>4</f>\r\n\t\t\t\t\t<parameter>Наименование</parameter>"));
    assert!(xml.contains("<index>3</index>\r\n\t\t<row>\r\n\t\t\t<formatIndex>9</formatIndex>"));
    assert!(xml.contains(
            "<font ref=\"style:LargeTextFont\" bold=\"false\" italic=\"false\" underline=\"true\" strikeout=\"false\" kind=\"StyleItem\"/>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>403</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>377</width>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<borderColor>style:ReportLineColor</borderColor>\r\n\t\t<width>68</width>\r\n\t\t<textPlacement>Wrap</textPlacement>\r\n\t\t<fillType>Parameter</fillType>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>1</font>\r\n\t\t<textColor>style:ГиперссылкаЦвет</textColor>\r\n\t\t<hyperLink>true</hyperLink>\r\n\t</format>"
        ));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<borderColor>style:ReportLineColor</borderColor>\r\n\t</format>"
    ));
}

#[test]
fn formats_moxel_renumbers_formats_by_usage_order() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 2,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 2,
            columns: vec![
                MoxelColumn {
                    index: 0,
                    format_index: 4,
                    source_format_index: None,
                },
                MoxelColumn {
                    index: 1,
                    format_index: 2,
                    source_format_index: None,
                },
            ],
        }],
        column_formats: vec![
            MoxelFormat {
                width: Some(10),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(20),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(30),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(40),
                ..MoxelFormat::default()
            },
        ],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat {
            width: Some(70),
            ..MoxelFormat::default()
        },
        formats: vec![
            MoxelFormat {
                width: Some(50),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(60),
                ..MoxelFormat::default()
            },
        ],
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 6,
            source_format_index: Some(6),
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 5,
                source_format_index: Some(5),
                text: vec![MoxelLocalizedValue {
                    lang: "ru".to_string(),
                    content: "Cell".to_string(),
                }],
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        }],
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: vec![MoxelDrawing {
            id: 0,
            format_index: 3,
            begin_row: 0,
            begin_row_offset: 0,
            end_row: 0,
            end_row_offset: 0,
            begin_column: 0,
            begin_column_offset: 0,
            end_column: 0,
            end_column_offset: 0,
            auto_size: true,
            z_order: 0,
            members: MoxelDrawingMembers::default(),
            kind: MoxelDrawingKind::Picture {
                picture_size: "Auto",
                picture_index: 0,
            },
        }],
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: Some(7),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(
        moxel_output_format_indices(&spreadsheet),
        vec![4, 2, 6, 5, 3, 7, 1]
    );
    assert!(
        xml.contains("<index>0</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>1</formatIndex>")
    );
    assert!(
        xml.contains("<index>1</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>2</formatIndex>")
    );
    assert!(xml.contains("<row>\r\n\t\t\t<formatIndex>3</formatIndex>"));
    assert!(xml.contains("<f>4</f>\r\n\t\t\t\t\t<tl>"));
    assert!(xml.contains("<drawing>\r\n\t\t<drawingType>Picture</drawingType>\r\n\t\t<id>0</id>\r\n\t\t<formatIndex>5</formatIndex>"));
    assert!(xml.contains("<defaultFormatIndex>6</defaultFormatIndex>"));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>40</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>20</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>60</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>50</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>30</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>70</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>10</width>\r\n\t</format>"
        ));
}

#[test]
fn formats_moxel_output_count_includes_sparse_referenced_indices() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 1,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![MoxelColumn {
                index: 0,
                format_index: 9,
                source_format_index: None,
            }],
        }],
        column_formats: vec![MoxelFormat::default(); 9],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: Vec::new(),
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };

    assert_eq!(moxel_output_format_count(&spreadsheet), 9);
    assert_eq!(moxel_output_format_indices(&spreadsheet)[0], 9);
}

#[test]
fn resolves_existing_moxel_default_format_index_from_exact_match() {
    let column_formats = vec![
        MoxelFormat {
            width: Some(45),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            width: Some(72),
            ..MoxelFormat::default()
        },
    ];

    assert_eq!(
        resolve_existing_moxel_default_format_index(
            &column_formats,
            &[],
            &MoxelFormat::default(),
            Some(72),
        ),
        Some((2, false))
    );
}

#[test]
fn resolves_existing_moxel_default_format_index_when_existing_format_only_adds_font_zero() {
    let formats = vec![
        MoxelFormat {
            font: Some(0),
            width: Some(72),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            width: Some(45),
            ..MoxelFormat::default()
        },
    ];

    assert_eq!(
        resolve_existing_moxel_default_format_index(
            &[],
            &formats,
            &MoxelFormat::default(),
            Some(72),
        ),
        Some((1, true))
    );
}

#[test]
fn resolves_existing_moxel_default_format_index_prefers_last_duplicate_match() {
    let formats = vec![
        MoxelFormat {
            width: Some(72),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            width: Some(45),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            font: Some(0),
            width: Some(72),
            ..MoxelFormat::default()
        },
    ];

    assert_eq!(
        resolve_existing_moxel_default_format_index(
            &[],
            &formats,
            &MoxelFormat::default(),
            Some(72),
        ),
        Some((3, true))
    );
}

#[test]
fn resolves_existing_moxel_default_format_index_prefers_exact_font_zero_default_width_match() {
    let formats = vec![
        MoxelFormat {
            width: Some(72),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            font: Some(0),
            width: Some(72),
            ..MoxelFormat::default()
        },
    ];

    assert_eq!(
        resolve_existing_moxel_default_format_index(
            &[],
            &formats,
            &MoxelFormat::default(),
            Some(72),
        ),
        Some((2, true))
    );
}

#[test]
fn resolves_existing_moxel_default_format_index_reports_width_only_match_without_font_zero() {
    let formats = vec![MoxelFormat {
        width: Some(72),
        ..MoxelFormat::default()
    }];

    assert_eq!(
        resolve_existing_moxel_default_format_index(
            &[],
            &formats,
            &MoxelFormat::default(),
            Some(72),
        ),
        Some((1, false))
    );
}

#[test]
fn normalize_moxel_drawing_format_promotes_back_color_from_border_color_slot() {
    let mut format = MoxelFormat {
        left_border: Some(2),
        border_color: Some("style:FieldBackColor".to_string()),
        ..MoxelFormat::default()
    };

    normalize_moxel_drawing_format(&mut format);

    assert_eq!(format.drawing_border, Some(2));
    assert_eq!(format.back_color.as_deref(), Some("style:FieldBackColor"));
    assert_eq!(format.border_color, None);
    assert_eq!(format.left_border, None);
}

#[cfg(feature = "research-corpus-tests")]
#[test]
#[ignore = "requires external research corpus"]
fn live_pack_extract_repro_preserves_avansovy_report_template_shape() -> anyhow::Result<()> {
    let template_path = std::path::PathBuf::from(
        r"E:\ibcmd_lab\roundtrip\ut_ibcmd_roundtrip_smoke\baseline\Documents\АвансовыйОтчет\Templates\ПФ_MXL_АвансовыйОтчет_ru\Ext\Template.xml",
    );
    if !template_path.is_file() {
        return Ok(());
    }

    let original = std::fs::read_to_string(&template_path)?;
    let packed = pack_moxel_spreadsheet_blob_from_xml(original.as_bytes())?;
    let inflated = String::from_utf8(inflate_raw_deflate(&packed.blob)?)?;
    let body_start = inflated.find("{8,").context("missing MOXCEL body start")?;
    let spreadsheet = parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new())
        .context("failed to parse packed MOXCEL")?;
    let extracted = extract_moxel_spreadsheet_xml(&packed.blob, &BTreeMap::new()).expect("extract");

    assert!(
        spreadsheet.column_formats.len() + spreadsheet.formats.len() >= 100,
        "column_formats={} formats={} lines={} pictures={}",
        spreadsheet.column_formats.len(),
        spreadsheet.formats.len(),
        spreadsheet.lines.len(),
        spreadsheet.pictures.len(),
    );
    assert!(spreadsheet.lines.len() >= 2);
    assert!(!spreadsheet.pictures.is_empty());
    assert_eq!(
        original.matches("\t<format>\r\n").count() + original.matches("\t<format/>\r\n").count(),
        extracted.matches("\t<format>\r\n").count() + extracted.matches("\t<format/>\r\n").count(),
    );
    assert_eq!(
        original.matches("<line width=\"1\"").count(),
        extracted.matches("<line width=\"1\"").count(),
    );
    assert_eq!(
        original.matches("<picture>").count(),
        extracted.matches("<picture>").count(),
    );
    assert!(extracted.contains("<beginColumn>-1</beginColumn>"));

    Ok(())
}

#[test]
fn formats_moxel_trims_trailing_empty_rows_outside_named_areas() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},0,{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,16,0,0,0,1,1,1,0,{16,2,{1,1,{\"ru\",\"Движения документа [СсылкаНаДокумент]\"}},0},2,3,0,3,0,0,4,4,0,5,0,0,6,0,0,7,0,0,8,0,0,9,0,0,10,0,0,11,0,0,12,0,0,13,0,0,14,0,0,15,0,0,{1,0,00000000-0000-0000-0000-000000000000,1,0,5},5,0,0,0,0,0,0,0,0,{0},{0},{0},{2,\"ОбластьЗаголовок\",{1,{1,-1,1,-1,1,00000000-0000-0000-0000-000000000000},0},\"ПустаяОбласть\",{1,{1,-1,4,-1,4,00000000-0000-0000-0000-000000000000},0}},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,0,1,0,1,5,{1025,0,2},{558081,0,2,2,1},{1089,0,30,2},{64,30},{128,567},1,{7,0,575,180,0,0,0,400,0,0,0,0,0,0,0,0,\"Arial\",1,100},0,0,0,3,{3,3,{-1}},{3,3,{-3}},{3,0,{4625920}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{0},0,0,0,1,0,0,0}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<height>5</height>"));
    assert!(xml.contains("<vgRows>5</vgRows>"));
    assert!(xml.contains(
        "<index>5</index>\r\n\t\t<indexTo>15</indexTo>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"
    ));
    assert!(!xml.contains("<index>6</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"));
    assert!(!xml.contains("<index>15</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<textColor>#009646</textColor>\r\n\t</format>"
    ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<textColor>#009646</textColor>\r\n\t\t<fillType>Template</fillType>\r\n\t\t<detailsUse>Row</detailsUse>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<height>30</height>\r\n\t\t<textColor>#009646</textColor>\r\n\t</format>"
        ));
}

#[test]
fn parses_and_formats_moxel_vertical_groups() {
    let (groups, columns) = parse_moxel_row_column_groups(&[
        "3",
        "{1,5,0,{1,0},0,0}",
        "-1",
        "{2,4,1,{1,0},0,0}",
        "-1",
        "{3,3,2,{1,0},0,0}",
        "-1",
        "0",
        "0",
        "0",
    ]);

    assert!(columns.is_empty());
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].begin_row, 1);
    assert_eq!(groups[0].end_row, 5);
    assert_eq!(groups[0].level, 0);
    assert_eq!(groups[2].begin_row, 3);
    assert_eq!(groups[2].end_row, 3);
    assert_eq!(groups[2].level, 2);

    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 1,
        column_sets: default_moxel_column_sets(1),
        column_formats: vec![MoxelFormat {
            width: Some(72),
            ..MoxelFormat::default()
        }],
        extra_formats: BTreeMap::new(),
        default_format_width: Some(72),
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: Vec::new(),
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 0,
                source_format_index: None,
                text: vec![MoxelLocalizedValue {
                    lang: "ru".to_string(),
                    content: "Cell".to_string(),
                }],
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        }],
        vertical_groups: groups,
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: vec![MoxelLine {
            gap: false,
            style: "Solid",
            line_type: "v8ui:SpreadsheetDocumentCellLineType",
            width: 1,
        }],
        unresolved_font_styles: Some(0),
        fonts: vec![MoxelFont {
            ref_name: None,
            face_name: Some("Arial".to_string()),
            height: Some("8".to_string()),
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strikeout: Some(false),
            kind: "Absolute",
            scale: Some(100),
        }],
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 6,
    };
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<vgLevels>3</vgLevels>"));
    assert!(xml.contains("<vgRows>6</vgRows>"));
    assert!(xml.contains("\t<vg>\r\n\t\t<b>1</b>\r\n\t\t<e>5</e>\r\n\t</vg>"));
    assert!(xml.contains("\t<vg>\r\n\t\t<b>3</b>\r\n\t</vg>"));
}

/// Evidence (native ERP УХ 3.2.12.6): a vertical group's member 3 is a
/// localized-value list, not the fixed marker `{1,0}` a previous reading
/// demanded -- `{1,0}` is just that list's empty (`count == 0`) form. Real
/// corpus shape, `Documents/ЭлектроннаяТранспортнаяНакладная/Templates/
/// СоответствиеИменРеквизитов`'s first group: begin row 0, end row 813,
/// label `{"#","ГО"}` (this corpus's own convention spells the pseudo-
/// language `#`, never `ru`/`en`). Requiring the empty marker literally
/// rejected the whole `<vg>`/`<vgLevels>` construction in any document
/// where even one group carried a label, not merely that group.
#[test]
fn moxel_vertical_group_label_publishes_as_t() {
    let (groups, columns) = parse_moxel_row_column_groups(&[
        "1",
        "{0,813,0,{1,1,\r\n{\"#\",\"ГО\"}\r\n},0,0}",
        "-1",
        "0",
        "0",
        "0",
    ]);

    assert!(columns.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].begin_row, 0);
    assert_eq!(groups[0].end_row, 813);
    assert_eq!(
        groups[0].text,
        vec![MoxelLocalizedValue {
            lang: "#".to_string(),
            content: "ГО".to_string(),
        }]
    );

    let mut xml = String::new();
    push_moxel_group_xml(&mut xml, "vg", &groups[0]);
    assert_eq!(
        xml,
        "\t<vg>\r\n\t\t<b>0</b>\r\n\t\t<e>813</e>\r\n\t\t<t>\r\n\t\t\t<v8:item>\r\n\
         \t\t\t\t<v8:lang>#</v8:lang>\r\n\t\t\t\t<v8:content>ГО</v8:content>\r\n\
         \t\t\t</v8:item>\r\n\t\t</t>\r\n\t</vg>\r\n"
    );
}

#[test]
fn parses_moxel_named_area_list_with_drawing_items() {
    let areas = parse_moxel_area_list(
            "{3,\"Заголовок\",{1,{1,-1,4,-1,6,00000000-0000-0000-0000-000000000000},0},\"КартинкаШтрихкода\",{2,10},\"Подвал\",{1,{1,-1,11,-1,42,00000000-0000-0000-0000-000000000000},0}}",
        )
        .unwrap();

    assert_eq!(areas.len(), 2);
    assert_eq!(areas[0].name, "Заголовок");
    assert_eq!(areas[0].area_type, "Rows");
    assert_eq!(areas[0].begin_row, 4);
    assert_eq!(areas[0].end_row, 6);
    assert_eq!(areas[0].begin_column, -1);
    assert_eq!(areas[0].end_column, -1);
    assert_eq!(areas[1].name, "Подвал");
    assert_eq!(areas[1].begin_row, 11);
    assert_eq!(areas[1].end_row, 42);
}

#[test]
fn formats_moxel_additional_column_sets_and_columns_id() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},0,{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,3,0,0,0,1,0,1,0,{16,1,{1,1,{\"\",\"Описание\"}},0},2,2,2,0,{16,3,{1,1,{\"\",\"Название\"}},0},1,{16,4,{1,1,{\"\",\"Ошибка\"}},0},{2,0,00000000-0000-0000-0000-000000000000,2,0,5,1,6},3,1,{1,0,9bb67b5f-5e3e-459e-98c5-618e04892d9b,1,0,7},1,1,0,0,0,0,0,0,0,{0},{0},{0},{2,\"Заголовок\",{1,{1,-1,1,-1,1,9bb67b5f-5e3e-459e-98c5-618e04892d9b},0},\"Строка\",{1,{1,-1,2,-1,2,00000000-0000-0000-0000-000000000000},0}},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,0,1,0,1,7,{32769,0,1},{64,96},{32768,1},{49152,3,1},{128,465},{128,491},{128,383},1,{7,0,575,80,0,0,0,700,0,0,0,0,0,0,0,0,\"Arial\",1,100},0,0,0,2,{3,3,{-1}},{3,3,{-3}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{0},0,0,0,1,0,0,0}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("\t<columns>\r\n\t\t<size>2</size>"));
    assert!(xml.contains(
        "\t<columns>\r\n\t\t<id>9bb67b5f-5e3e-459e-98c5-618e04892d9b</id>\r\n\t\t<size>1</size>"
    ));
    assert!(
        xml.contains("<index>0</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>3</formatIndex>")
    );
    assert!(xml.contains("<index>1</index>\r\n\t\t<row>\r\n\t\t\t<columnsID>9bb67b5f-5e3e-459e-98c5-618e04892d9b</columnsID>"));
    assert!(xml.contains("<name>Заголовок</name>"));
    assert!(xml.contains("<columnsID>9bb67b5f-5e3e-459e-98c5-618e04892d9b</columnsID>"));
    assert!(xml.contains("<defaultFormatIndex>8</defaultFormatIndex>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>465</width>\r\n\t</format>"));
    assert!(xml.contains("<f>4</f>\r\n\t\t\t\t\t<parameter>Описание</parameter>"));
    assert!(xml.contains("<formatIndex>5</formatIndex>"));
    assert!(xml.contains("<f>6</f>\r\n\t\t\t\t\t<parameter>Название</parameter>"));
    assert!(xml.contains("<f>7</f>\r\n\t\t\t\t\t<parameter>Ошибка</parameter>"));
}

#[test]
fn formats_moxel_print_area_preserves_columns_id() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,0,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{0},{0},1,2,1,0,0,0,{1,0,00000000-0000-0000-0000-000000000000,1,0,1},1,1,{1,0,aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,1,0,2},0,{2,0,0,0,0,aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    let print_area = xml
        .split("<printArea>")
        .nth(1)
        .and_then(|tail| tail.split("</printArea>").next())
        .unwrap();

    assert!(print_area.contains("<type>Columns</type>"));
    assert!(print_area.contains("<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>"));
}

#[test]
fn formats_moxel_row_column_ids_accept_pair_mapping() {
    let additional_sets = vec![
        MoxelColumnSet {
            id: Some("5c3926f2-4223-4ca7-a6a7-7160301c991d".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![],
        },
        MoxelColumnSet {
            id: Some("c00ea4cf-0123-4de2-9c91-0ec224c7b2e9".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![],
        },
    ];
    let fields = ["2", "11", "0", "12", "1", "0"];
    let row_column_ids = parse_moxel_row_column_set_ids(&fields, 0, &additional_sets).unwrap();

    assert_eq!(
        row_column_ids.get(&11).map(String::as_str),
        Some("5c3926f2-4223-4ca7-a6a7-7160301c991d")
    );
    assert_eq!(
        row_column_ids.get(&12).map(String::as_str),
        Some("c00ea4cf-0123-4de2-9c91-0ec224c7b2e9")
    );
}

#[test]
fn formats_moxel_row_column_ids_accept_row_zero_pair_mapping() {
    let additional_sets = vec![
        MoxelColumnSet {
            id: Some("5c3926f2-4223-4ca7-a6a7-7160301c991d".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![],
        },
        MoxelColumnSet {
            id: Some("c00ea4cf-0123-4de2-9c91-0ec224c7b2e9".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![],
        },
    ];
    let fields = ["2", "0", "0", "1", "1", "0"];
    let row_column_ids = parse_moxel_row_column_set_ids(&fields, 0, &additional_sets).unwrap();

    assert_eq!(
        row_column_ids.get(&0).map(String::as_str),
        Some("5c3926f2-4223-4ca7-a6a7-7160301c991d")
    );
    assert_eq!(
        row_column_ids.get(&1).map(String::as_str),
        Some("c00ea4cf-0123-4de2-9c91-0ec224c7b2e9")
    );
}

#[test]
fn formats_moxel_scanning_does_not_treat_column_mapping_as_empty_row() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{0},{0},0,1,1,5,{16,2,{1,1,{\"ru\",\"Hello\"}},0},{10,0,00000000-0000-0000-0000-000000000000,10,0,1,1,2,2,3,3,4,4,5,5,11,6,7,7,12,8,13,9,14},1,1,{10,0,cab491a9-17d5-47b2-96fc-7a31b2075a1c,10,0,1,1,2,2,3,3,4,4,5,5,11,6,7,7,12,8,13,9,14},1,0,0,{0}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(xml.matches("<rowsItem>").count(), 1);
    assert!(xml.contains("<index>0</index>"));
    assert!(!xml.contains("<index>1</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>"));
}

#[test]
fn formats_moxel_preserves_sparse_column_set_format_indexes() {
    let column_set = parse_moxel_column_set(
        "{11,0,00000000-0000-0000-0000-000000000000,8,0,7,2,8,3,9,4,10,5,10,7,11,9,12,10,7}",
    )
    .unwrap();
    let column_sets = vec![column_set];

    assert_eq!(column_sets[0].size, 11);
    assert_eq!(column_sets[0].columns.len(), 8);
    assert_eq!(column_sets[0].columns[1].index, 2);
    assert_eq!(column_sets[0].columns[1].format_index, 8);
    assert_eq!(column_sets[0].columns[5].index, 7);
    assert_eq!(column_sets[0].columns[5].format_index, 11);
    assert_eq!(column_sets[0].columns[7].index, 10);
    assert_eq!(column_sets[0].columns[7].format_index, 7);
    assert_eq!(moxel_column_format_slots(&column_sets, 11), 12);
}

#[test]
fn formats_moxel_preserves_zero_column_format_indexes() {
    let mut column_sets = vec![
        parse_moxel_column_set(
            "{12,0,00000000-0000-0000-0000-000000000000,9,0,1,2,2,3,3,4,4,5,5,6,0,7,0,10,6,11,7}",
        )
        .unwrap(),
    ];

    normalize_moxel_column_set_format_indices(&mut column_sets);

    assert_eq!(
        column_sets[0]
            .columns
            .iter()
            .map(|column| column.format_index)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 0, 0, 6, 7]
    );
    assert_eq!(
        moxel_source_column_format_refs(&column_sets),
        vec![1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(moxel_column_format_slots(&column_sets, 12), 7);
}

#[test]
fn formats_moxel_column_sets_accept_additional_sets_with_flag_one() {
    let (column_sets, row_column_ids, declared_sheet_height) = parse_moxel_column_sets(&[
        "{0,0,00000000-0000-0000-0000-000000000000,12,0,113,1,109,2,18,3,19,4,20,6,11,7,12,8,13,10,14,11,15,13,16,14,114}",
        "38",
        "3",
        "{18,1,0f48549f-9d74-4329-92c7-5ce9a8194102,16,0,113,1,115,2,116,3,117,4,118,5,119,6,120,7,11,8,12,9,13,11,14,12,15,14,16,15,121,16,122,17,123}",
        "{17,1,39a7acbe-e43b-412e-b84b-633884f6d03c,17,0,113,1,124,2,125,3,126,4,127,5,128,6,129,7,130,8,131,9,13,10,130,11,132,12,14,13,19,14,133,15,134,16,135}",
        "{16,1,9b83ff04-3ddf-4509-a253-695002203973,13,0,113,1,109,2,18,3,19,4,20,6,11,7,12,8,13,10,14,11,15,13,16,14,112,15,136}",
        "37",
        "0",
        "0",
        "1",
        "0",
        "2",
        "0",
        "3",
        "0",
        "4",
        "0",
        "5",
        "0",
        "6",
        "0",
        "7",
        "0",
        "8",
        "0",
        "9",
        "0",
        "10",
        "0",
        "11",
        "0",
        "12",
        "0",
        "13",
        "0",
        "14",
        "0",
        "15",
        "0",
        "16",
        "0",
        "17",
        "0",
        "18",
        "0",
        "19",
        "0",
        "20",
        "1",
        "21",
        "1",
        "22",
        "1",
        "23",
        "1",
        "24",
        "1",
        "25",
        "1",
        "26",
        "1",
        "27",
        "1",
        "28",
        "1",
        "29",
        "2",
        "30",
        "2",
        "31",
        "2",
        "32",
        "2",
        "33",
        "2",
        "34",
        "2",
        "35",
        "2",
        "37",
        "0",
    ]);

    assert_eq!(column_sets.len(), 4);
    assert_eq!(
        column_sets[1].id.as_deref(),
        Some("0f48549f-9d74-4329-92c7-5ce9a8194102")
    );
    assert_eq!(
        column_sets[2].id.as_deref(),
        Some("39a7acbe-e43b-412e-b84b-633884f6d03c")
    );
    assert_eq!(
        column_sets[3].id.as_deref(),
        Some("9b83ff04-3ddf-4509-a253-695002203973")
    );
    assert_eq!(
        row_column_ids.get(&20).map(String::as_str),
        Some("39a7acbe-e43b-412e-b84b-633884f6d03c")
    );
    assert_eq!(
        row_column_ids.get(&29).map(String::as_str),
        Some("9b83ff04-3ddf-4509-a253-695002203973")
    );
    assert_eq!(
        row_column_ids.get(&37).map(String::as_str),
        Some("0f48549f-9d74-4329-92c7-5ce9a8194102")
    );
    assert_eq!(declared_sheet_height, Some(38));
}

#[test]
fn formats_moxel_column_sets_capture_explicit_source_default_format_indices() {
    let (column_sets, row_column_ids, declared_sheet_height) = parse_moxel_column_sets(&[
        "{19,29,00000000-0000-0000-0000-000000000000,18,0,97,1,2,2,70,3,98,4,99,5,100,6,20,7,2,8,101,9,50,10,102,12,22,13,21,14,22,15,23,16,103,17,23,18,23}",
        "62",
        "5",
        "{20,29,ed9116b5-69b8-4d11-aeb0-ac86dc40670c,19,0,97,1,2,2,70,3,104,4,105,5,106,6,101,7,2,8,107,9,108,10,50,11,102,13,109,14,21,15,22,16,23,17,103,18,110,19,23}",
        "{20,29,b6842b32-a858-459f-81ec-04999004f5e4,19,0,97,1,2,2,70,3,103,4,111,5,106,6,101,7,2,8,107,9,108,10,50,11,102,13,109,14,21,15,22,16,23,17,103,18,110,19,23}",
        "{20,29,1485cd52-21df-4436-a0f3-09eec951c4f4,19,0,97,1,2,2,108,3,98,4,112,5,113,6,20,7,2,8,110,9,114,10,50,11,102,13,115,14,116,15,115,16,117,17,103,18,110,19,23}",
        "{20,29,fcccd5e5-76a3-490f-8d15-08388c3bbb09,19,0,97,1,2,2,108,3,98,4,112,5,113,6,20,7,2,8,110,9,114,10,50,11,102,13,115,14,116,15,115,16,117,17,103,18,110,19,23}",
        "{19,29,e898f453-80b9-47d8-a0f2-37067d7f03ca,19,0,97,1,2,2,70,3,98,4,99,5,100,6,20,7,2,8,101,9,118,10,119,11,119,12,115,13,116,14,115,15,117,16,103,17,110,18,23}",
        "0",
    ]);
    let source_refs = moxel_source_column_format_refs(&column_sets);

    assert_eq!(column_sets.len(), 6);
    assert!(row_column_ids.is_empty());
    assert_eq!(declared_sheet_height, Some(62));
    assert_eq!(column_sets[0].default_format_index, None);
    assert_eq!(column_sets[1].default_format_index, None);
    assert_eq!(column_sets[0].source_default_format_index(), Some(29));
    assert_eq!(column_sets[1].source_default_format_index(), Some(29));
    assert_eq!(column_sets[0].columns[0].format_index, 1);
    assert_eq!(column_sets[1].columns[0].format_index, 1);
    assert_eq!(source_refs.first().copied(), Some(29));
    assert_eq!(moxel_column_format_slots(&column_sets, 0), 30);
}

#[test]
fn formats_moxel_column_sets_accept_negative_column_indexes() {
    let (column_sets, row_column_ids, declared_sheet_height) = parse_moxel_column_sets(&[
        "{1,0,00000000-0000-0000-0000-000000000000,1,0,1}",
        "1",
        "2",
        "{1,0,aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,1,0,2}",
        "{1,0,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,2,-1,1,0,2}",
        "0",
    ]);

    assert_eq!(column_sets.len(), 3);
    assert_eq!(
        column_sets[1].id.as_deref(),
        Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa")
    );
    assert_eq!(
        column_sets[2].id.as_deref(),
        Some("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb")
    );
    assert_eq!(column_sets[2].columns.len(), 2);
    assert_eq!(column_sets[2].columns[0].index, -1);
    assert_eq!(column_sets[2].columns[0].format_index, 1);
    assert_eq!(column_sets[2].columns[1].index, 0);
    assert!(row_column_ids.is_empty());
    assert_eq!(declared_sheet_height, Some(1));
}

#[test]
fn formats_moxel_column_sets_accept_zero_sized_default_set() {
    let (column_sets, row_column_ids, declared_sheet_height) = parse_moxel_column_sets(&[
        "{0,0,00000000-0000-0000-0000-000000000000,2,0,1,2,2}",
        "1",
        "1",
        "{1,0,aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,1,0,3}",
        "0",
    ]);

    assert_eq!(column_sets.len(), 2);
    assert_eq!(column_sets[0].size, 0);
    assert_eq!(column_sets[0].columns.len(), 2);
    assert_eq!(column_sets[0].columns[0].index, 0);
    assert_eq!(column_sets[0].columns[1].index, 2);
    assert_eq!(
        column_sets[1].id.as_deref(),
        Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa")
    );
    assert!(row_column_ids.is_empty());
    assert_eq!(declared_sheet_height, Some(1));
}

#[test]
fn formats_moxel_column_sets_accept_explicit_empty_default_set() {
    let (column_sets, row_column_ids, declared_sheet_height) = parse_moxel_column_sets(&[
        "{11,0,00000000-0000-0000-0000-000000000000,0}",
        "25",
        "0",
        "0",
    ]);
    let column_format_slots = moxel_column_format_slots(&column_sets, 11);
    let (column_formats, formats) = parse_moxel_formats(
        &["3", "{64,165}", "{128,65}", "{64,0}"],
        column_format_slots,
        false,
        &[],
        &[],
        &MoxelFormatRefKinds::new(),
        &[],
    );

    assert_eq!(column_sets.len(), 1);
    assert_eq!(column_sets[0].size, 11);
    assert!(column_sets[0].columns.is_empty());
    assert!(row_column_ids.is_empty());
    assert_eq!(column_format_slots, 0);
    assert!(column_formats.is_empty());
    assert_eq!(formats.len(), 3);
    assert_eq!(formats[0].height, Some(165));
    assert_eq!(formats[1].width, Some(65));
    assert_eq!(declared_sheet_height, Some(25));
}

#[test]
fn formats_moxel_alignment_and_text_placement_mappings() {
    assert_eq!(moxel_horizontal_alignment(0), Some("Left"));
    assert_eq!(moxel_horizontal_alignment(2), Some("Right"));
    assert_eq!(moxel_horizontal_alignment(6), Some("Center"));
    assert_eq!(moxel_horizontal_alignment(7), Some("Right"));
    assert_eq!(moxel_vertical_alignment(0), Some("Top"));
    assert_eq!(moxel_vertical_alignment(24), Some("Center"));
    assert_eq!(moxel_vertical_alignment(48), Some("Bottom"));
    assert_eq!(moxel_text_placement(0), Some("Auto"));
    assert_eq!(moxel_text_placement(1), Some("Cut"));
    assert_eq!(moxel_text_placement(2), Some("Block"));
    assert_eq!(moxel_text_placement(3), Some("Wrap"));
    assert_eq!(moxel_text_position(0), Some("Left"));
    assert_eq!(moxel_text_position(1), Some("Right"));
    assert_eq!(moxel_text_position(5), Some("Auto"));
}

#[test]
fn formats_moxel_picture_mappings_match_native_enums() {
    assert_eq!(moxel_picture_horizontal_alignment(0), Some("Left"));
    assert_eq!(moxel_picture_horizontal_alignment(2), Some("Right"));
    assert_eq!(moxel_picture_horizontal_alignment(5), Some("Auto"));
    assert_eq!(moxel_picture_horizontal_alignment(6), Some("Center"));
    assert_eq!(moxel_picture_vertical_alignment(0), Some("Top"));
    assert_eq!(moxel_picture_vertical_alignment(8), Some("Bottom"));
    assert_eq!(moxel_picture_vertical_alignment(24), Some("Center"));
    assert_eq!(moxel_picture_size_mode(0), Some("RealSize"));
    assert_eq!(moxel_picture_size_mode(1), Some("Stretch"));
    assert_eq!(moxel_picture_size_mode(2), Some("Proportionally"));
    assert_eq!(moxel_picture_size_mode(4), Some("AutoSize"));
    assert_eq!(moxel_picture_size_mode(7), Some("ByFontSize"));
}

#[test]
fn formats_moxel_decodes_native_picture_format_slots() {
    let real_size = parse_moxel_format("{515396075648,65,1,2,24,0}", &[], &[]).unwrap();
    assert_eq!(real_size.width, Some(65));
    assert_eq!(real_size.pic_index, Some(1));
    assert_eq!(real_size.picture_size_mode, Some("RealSize"));
    assert_eq!(real_size.pic_horizontal_alignment, Some("Right"));
    assert_eq!(real_size.pic_vertical_alignment, Some("Center"));

    let by_font_size = parse_moxel_format("{446676598785,0,1,0,7}", &[], &[]).unwrap();
    assert_eq!(by_font_size.font, Some(0));
    assert_eq!(by_font_size.pic_index, Some(1));
    assert_eq!(by_font_size.picture_size_mode, Some("ByFontSize"));
    assert_eq!(by_font_size.pic_vertical_alignment, Some("Top"));
}

#[test]
fn formats_moxel_decodes_text_position_width_weight_and_negative_height() {
    let right = parse_moxel_format(
        "{1065151940583,0,0,0,4,96,20,0,24,4,3,1,2,2,24,4,1}",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(right.height, Some(96));
    assert_eq!(right.width, Some(20));
    assert_eq!(right.pic_index, Some(2));
    assert_eq!(right.picture_size_mode, Some("AutoSize"));
    assert_eq!(right.pic_horizontal_alignment, Some("Right"));
    assert_eq!(right.pic_vertical_alignment, Some("Center"));
    assert_eq!(right.text_position, Some("Right"));

    let auto =
        parse_moxel_format("{1065151907798,0,0,0,0,32,0,8,4,0,2,0,24,2,5}", &[], &[]).unwrap();
    assert_eq!(auto.text_position, Some("Auto"));

    let weighted = parse_moxel_format("{2199023255680,50,1}", &[], &[]).unwrap();
    assert_eq!(weighted.width, Some(50));
    assert_eq!(weighted.width_weight_factor, Some(1));

    let negative_height = parse_moxel_format("{64,-20}", &[], &[]).unwrap();
    assert_eq!(negative_height.height, Some(-20));
}

#[test]
fn formats_moxel_zero_column_slots_normalize_row_and_cell_refs() {
    let mut rows = vec![
        MoxelRow {
            index: 0,
            index_to: None,
            format_index: 2,
            source_format_index: Some(2),
            columns_id: None,
            cells: vec![
                MoxelCell {
                    column_index: 0,
                    format_index: 3,
                    source_format_index: Some(3),
                    text: Vec::new(),
                    parameter: None,
                    detail_parameter: None,
                    note: None,
                    formatted_text: false,
                    picture_parameter: None,
                    control: None,
                    value: None,
                    detail_value: None,
                    empty_text: false,
                },
                MoxelCell {
                    column_index: 1,
                    format_index: 0,
                    source_format_index: None,
                    text: Vec::new(),
                    parameter: None,
                    detail_parameter: None,
                    note: None,
                    formatted_text: false,
                    picture_parameter: None,
                    control: None,
                    value: None,
                    detail_value: None,
                    empty_text: false,
                },
            ],
        },
        MoxelRow {
            index: 1,
            index_to: None,
            format_index: 1,
            source_format_index: Some(1),
            columns_id: None,
            cells: Vec::new(),
        },
    ];

    normalize_moxel_zero_column_format_refs(&mut rows);

    assert_eq!(rows[0].format_index, 1);
    assert_eq!(rows[0].source_format_index, Some(1));
    assert_eq!(rows[0].cells[0].format_index, 2);
    assert_eq!(rows[0].cells[0].source_format_index, Some(2));
    assert_eq!(rows[0].cells[1].format_index, 0);
    assert_eq!(rows[0].cells[1].source_format_index, None);
    assert_eq!(rows[1].format_index, 0);
    assert_eq!(rows[1].source_format_index, Some(0));
}

#[test]
fn formats_moxel_without_format_table_restore_source_refs() {
    let mut rows = vec![MoxelRow {
        index: 0,
        index_to: None,
        format_index: 53,
        source_format_index: Some(2),
        columns_id: None,
        cells: vec![
            MoxelCell {
                column_index: 0,
                format_index: 54,
                source_format_index: Some(2),
                text: Vec::new(),
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            },
            MoxelCell {
                column_index: 1,
                format_index: 55,
                source_format_index: Some(5),
                text: Vec::new(),
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            },
        ],
    }];

    restore_moxel_source_format_refs_without_format_table(&mut rows);

    assert_eq!(rows[0].format_index, 2);
    assert_eq!(rows[0].cells[0].format_index, 2);
    assert_eq!(rows[0].cells[1].format_index, 5);
}

#[test]
fn formats_moxel_zero_column_slots_emit_first_row_format_index() {
    let xml = format_moxel_spreadsheet_xml(&MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 1,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: Vec::new(),
        }],
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![MoxelFormat {
            height: Some(165),
            ..MoxelFormat::default()
        }],
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 1,
            source_format_index: Some(1),
            columns_id: None,
            cells: Vec::new(),
        }],
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    })
    .unwrap();

    assert!(xml.contains(
        "<rowsItem>\r\n\t\t<index>0</index>\r\n\t\t<row>\r\n\t\t\t<formatIndex>1</formatIndex>\r\n"
    ));
    // A zero row count is published as `<vgRows>0</vgRows>` alone: no native
    // spreadsheet template writes `<height>0</height>` (683 of 683).
    assert!(!xml.contains("\r\n\t<height>"));
    assert!(xml.contains("<vgRows>0</vgRows>"));
}

#[test]
fn moxel_zero_column_width_only_palette_roundtrips_without_synthetic_slots() {
    // This is intentionally anonymous: a zero-column spreadsheet whose only
    // palette slot is the default width.  Native ibcmd keeps slot 1, does not
    // materialise a height, and reports zero vertical-group rows.
    let original = concat!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<document xmlns=\"http://v8.1c.ru/8.2/data/spreadsheet\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
        "\t<languageSettings>\r\n\t\t<currentLanguage>ru</currentLanguage>\r\n\t\t<defaultLanguage>ru</defaultLanguage>\r\n\t\t<languageInfo>\r\n\t\t\t<id>ru</id>\r\n\t\t\t<code>Русский</code>\r\n\t\t\t<description>Русский</description>\r\n\t\t</languageInfo>\r\n\t</languageSettings>\r\n",
        "\t<columns>\r\n\t\t<size>0</size>\r\n\t</columns>\r\n",
        "\t<rowsItem>\r\n\t\t<index>0</index>\r\n\t\t<row>\r\n\t\t\t<empty>true</empty>\r\n\t\t</row>\r\n\t</rowsItem>\r\n",
        "\t<templateMode>true</templateMode>\r\n\t<defaultFormatIndex>1</defaultFormatIndex>\r\n\t<vgRows>0</vgRows>\r\n",
        "\t<format>\r\n\t\t<width>72</width>\r\n\t</format>\r\n</document>"
    );

    let first = pack_moxel_spreadsheet_blob_from_xml(original.as_bytes()).unwrap();
    let extracted = extract_moxel_spreadsheet_xml(&first.blob, &BTreeMap::new()).unwrap();
    let second = pack_moxel_spreadsheet_blob_from_xml(extracted.as_bytes()).unwrap();
    let extracted_again = extract_moxel_spreadsheet_xml(&second.blob, &BTreeMap::new()).unwrap();

    assert_eq!(extracted, original);
    assert_eq!(extracted_again, original);
}

#[test]
fn moxel_palette_index_control_keeps_column_and_cell_references() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 2,
        column_sets: default_moxel_column_sets(2),
        column_formats: vec![
            MoxelFormat {
                width: Some(10),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(20),
                ..MoxelFormat::default()
            },
        ],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: Vec::new(),
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 2,
                source_format_index: None,
                text: vec![MoxelLocalizedValue {
                    lang: "ru".to_string(),
                    content: "x".to_string(),
                }],
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        }],
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: Some(2),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };
    let extracted = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(extracted.contains("<formatIndex>1</formatIndex>"));
    assert!(extracted.contains("<formatIndex>2</formatIndex>"));
    assert!(extracted.contains("<f>2</f>"));
}

#[test]
fn moxel_zero_column_semantic_height_and_vertical_group_are_not_suppressed() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: default_moxel_column_sets(0),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: Some(72),
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![MoxelFormat {
            width: Some(72),
            ..MoxelFormat::default()
        }],
        source_formats: Vec::new(),
        rows: vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: Vec::new(),
        }],
        vertical_groups: vec![MoxelVerticalGroup {
            begin_row: 0,
            end_row: 0,
            level: 0,
            open: true,
            text: Vec::new(),
            group_begin: false,
        }],
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: Some(1),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<height>1</height>"));
    assert!(xml.contains("<vgRows>1</vgRows>"));
    assert!(xml.contains("<vgLevels>1</vgLevels>"));
    assert!(xml.contains("<vg>\r\n\t\t<b>0</b>\r\n\t</vg>"));
}

#[test]
fn moxel_raw_zero_column_with_declared_height_is_not_width_only_empty() {
    let raw = concat!(
        "{8,1,0,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},",
        "{128,72},{0},0,0,0,{1,{128,72}},2,{0,1},",
        "{0,1,00000000-0000-0000-0000-000000000000,0},1,0,0}"
    );
    let spreadsheet = parse_moxel_spreadsheet_text(raw, &BTreeMap::new()).unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(spreadsheet.column_count, 1);
    assert_eq!(spreadsheet.height, 1);
    assert!(xml.contains("<height>1</height>"));
    assert!(xml.contains("<vgRows>1</vgRows>"));
}

#[test]
fn formats_moxel_non_zero_column_slots_suppress_row_output_index_one() {
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 2,
            index_to: None,
            format_index: 19,
            source_format_index: Some(1),
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 25,
                source_format_index: Some(25),
                text: Vec::new(),
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        },
        &BTreeMap::from([(19usize, 1usize), (25usize, 25usize)]),
        false,
    )
    .unwrap();

    assert!(!xml.contains("<formatIndex>1</formatIndex>"));
    assert!(xml.contains("<f>25</f>"));
}

#[test]
fn formats_moxel_leading_shared_default_suppresses_shifted_row_output_index_two() {
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 2,
            index_to: None,
            format_index: 1,
            source_format_index: Some(1),
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 20,
                source_format_index: Some(20),
                text: Vec::new(),
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        },
        &BTreeMap::from([(19usize, 1usize), (1usize, 2usize), (20usize, 20usize)]),
        false,
    )
    .unwrap();

    assert!(!xml.contains("<formatIndex>2</formatIndex>"));
    assert!(xml.contains("<f>20</f>"));
}

#[test]
fn formats_moxel_row_columns_id_precedes_format_index() {
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 1,
            index_to: None,
            format_index: 19,
            source_format_index: Some(19),
            columns_id: Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string()),
            cells: Vec::new(),
        },
        &BTreeMap::new(),
        false,
    )
    .unwrap();

    assert!(xml.contains(
            "\t\t<row>\r\n\t\t\t<columnsID>aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa</columnsID>\r\n\t\t\t<formatIndex>19</formatIndex>\r\n"
        ));
}

#[test]
fn formats_moxel_remapped_explicit_row_format_one_is_preserved() {
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 16,
            index_to: None,
            format_index: 19,
            source_format_index: Some(19),
            columns_id: None,
            cells: Vec::new(),
        },
        &BTreeMap::from([(19usize, 1usize)]),
        false,
    )
    .unwrap();

    assert!(xml.contains("<formatIndex>1</formatIndex>"));
}

#[test]
fn formats_moxel_cell_value_precedes_detail_parameter_and_control() {
    // Evidence (native ERP УХ 3.2.12.6, full-corpus scan of every `<c><c>...</c></c>`
    // cell body carrying two or more of `control`/`text`/`parameter`/
    // `detailParameter`/`pictureParameter`/`value`/`detail_value`/`note` -- 40,612
    // multi-member cells across the whole `uh` corpus, zero contradictions): the
    // platform always publishes `<v>` before `<detailParameter>` (1,700
    // co-occurrences) and `<detailParameter>` before `<control>` (9
    // co-occurrences, the only triple combo of these three members in the
    // corpus) -- `<v>` immediately follows `<f>`, `<control>` is emitted last,
    // the reverse of the previous (storage-slot) order.
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 1,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 0,
                source_format_index: None,
                text: Vec::new(),
                parameter: None,
                detail_parameter: Some("Сделка".to_string()),
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: Some("QUJD".to_string()),
                value: Some(MoxelCellValue::Text(String::new())),
                detail_value: None,
                empty_text: false,
            }],
        },
        &BTreeMap::new(),
        false,
    )
    .unwrap();

    assert!(xml.contains(concat!(
        "\t\t\t\t\t<f>0</f>\r\n",
        "\t\t\t\t\t<v xsi:type=\"xs:string\"/>\r\n",
        "\t\t\t\t\t<detailParameter>Сделка</detailParameter>\r\n",
        "\t\t\t\t\t<control xsi:type=\"xs:base64Binary\">QUJD</control>\r\n",
    )));
}

#[test]
fn formats_moxel_cell_referenced_value_follows_detail_parameter() {
    // Evidence (native ERP УХ 3.2.12.6): unlike a literal/typed `<v>`, a
    // *referenced* value (`MoxelCellValue::Reference`, published as bare `<r>`
    // regardless of which member carries it) always follows detailParameter
    // when both are present (3 co-occurrences, zero counter-examples) --
    // real corpus shape, e.g.
    // `Documents/ЗапросКоммерческихПредложенийПоставщиков/Templates/
    // ПФ_MXL_СравнениеУсловийПредложений/Ext/Template.xml`:
    // `<parameter>СрокПоставки</parameter><detailParameter>Расшифровка
    // </detailParameter><r>15</r>`. An earlier version of this fix moved
    // every `value` variant ahead of detailParameter alike and broke this
    // exact file (and one other, DataProcessors/
    // СверткаИнформационнойБазы/.../МакетОграниченияСвертки) by publishing
    // `<r>`/`<d xsi:nil="true"/>` before detailParameter instead of after.
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 1,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 0,
                source_format_index: None,
                text: Vec::new(),
                parameter: Some("СрокПоставки".to_string()),
                detail_parameter: Some("Расшифровка".to_string()),
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: Some(MoxelCellValue::Reference(15)),
                detail_value: None,
                empty_text: false,
            }],
        },
        &BTreeMap::new(),
        false,
    )
    .unwrap();

    assert!(xml.contains(concat!(
        "\t\t\t\t\t<f>0</f>\r\n",
        "\t\t\t\t\t<parameter>СрокПоставки</parameter>\r\n",
        "\t\t\t\t\t<detailParameter>Расшифровка</detailParameter>\r\n",
        "\t\t\t\t\t<r>15</r>\r\n",
    )));
}

#[test]
fn formats_moxel_cell_detail_value_follows_detail_parameter() {
    // Evidence (native ERP УХ 3.2.12.6): `detail_value` in every observed
    // form (typed and nil) always follows detailParameter when both are
    // present (38 nil co-occurrences, zero counter-examples) -- real corpus
    // shape, e.g. `DataProcessors/СверткаИнформационнойБазы/Templates/
    // МакетОграниченияСвертки/Ext/Template.xml`: `<parameter>Организация
    // </parameter><detailParameter>Организация</detailParameter>
    // <d xsi:nil="true"/>`.
    let mut xml = String::new();
    push_moxel_row_xml(
        &mut xml,
        &MoxelRow {
            index: 1,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 0,
                source_format_index: None,
                text: Vec::new(),
                parameter: Some("Организация".to_string()),
                detail_parameter: Some("Организация".to_string()),
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: Some(MoxelCellValue::Nil),
                empty_text: false,
            }],
        },
        &BTreeMap::new(),
        false,
    )
    .unwrap();

    assert!(xml.contains(concat!(
        "\t\t\t\t\t<f>0</f>\r\n",
        "\t\t\t\t\t<parameter>Организация</parameter>\r\n",
        "\t\t\t\t\t<detailParameter>Организация</detailParameter>\r\n",
        "\t\t\t\t\t<d xsi:nil=\"true\"/>\r\n",
    )));
}

#[test]
fn formats_moxel_decodes_bottom_vertical_alignment() {
    let format = parse_moxel_format("{512,48}", &[], &[]).unwrap();

    assert_eq!(format.vertical_alignment, Some("Bottom"));

    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},1,2,1,0,0,1,0,{16,1,{1,1,{\"\",\"Name\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{512,48},{1,0}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains(
        "\t<format>\r\n\t\t<verticalAlignment>Bottom</verticalAlignment>\r\n\t</format>"
    ));
}

#[test]
fn formats_moxel_decodes_cut_text_placement() {
    let format = parse_moxel_format("{16384,1}", &[], &[]).unwrap();

    assert_eq!(format.text_placement, Some("Cut"));

    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},1,2,1,0,0,1,0,{16,1,{1,1,{\"\",\"Name\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{16384,1},{1,0}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("\t<format>\r\n\t\t<textPlacement>Cut</textPlacement>\r\n\t</format>"));
}

/// `textOrientation` is format member 18, not member 13.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents): the
/// platform publishes 513 orientations and only two distinct values, 0 (503
/// formats) and 900 (10).  Reading member 18 reproduces that multiset exactly.
/// Member 13, which this test previously fed the 900 through, is `patternColor`:
/// reading it as a colour reference reproduces all 16 published `patternColor`
/// values (7 `#DCDCDC`, 5 `#FFFFFF`, 1 `style:FieldTextColor`, 3
/// `style:FormBackColor`) with none invented, whereas reading it as an
/// orientation published 15 orientations - 2, 4 and 5 - that the platform never
/// writes.  The record below therefore carries width (member 7), text placement
/// (member 14) and the orientation in member 18.
#[test]
fn formats_moxel_decodes_text_orientation_from_member_eighteen() {
    let format = parse_moxel_format("{278656,72,3,900}", &[], &[]).unwrap();

    assert_eq!(format.width, Some(72));
    assert_eq!(format.text_placement, Some("Wrap"));
    assert_eq!(format.text_orientation, Some(900));
    assert_eq!(format.pattern_color, None);
}

/// Member 13 is `patternColor` for every format, not only for the ones a drawing
/// references.  The style-reference table resolves slot 1 to a named style, so a
/// record whose member 13 holds 1 publishes that style as the pattern colour and
/// publishes no orientation at all.
#[test]
fn formats_moxel_decodes_pattern_color_from_member_thirteen() {
    let style_refs = [None, Some("style:FormBackColor".to_string())];
    let format = parse_moxel_format("{8320,72,1}", &style_refs, &[]).unwrap();

    assert_eq!(format.width, Some(72));
    assert_eq!(format.pattern_color.as_deref(), Some("style:FormBackColor"));
    assert_eq!(format.text_orientation, None);
}

#[test]
fn formats_moxel_width_table_tolerates_empty_format_slots() {
    let (column_formats, formats) = parse_moxel_formats(
        &["3", "{0}", "{128,111}", "{128,222}"],
        1,
        false,
        &[],
        &[],
        &MoxelFormatRefKinds::new(),
        &[],
    );

    assert_eq!(column_formats.len(), 1);
    assert_eq!(column_formats[0].width, Some(222));
    assert_eq!(formats.len(), 2);
    assert!(formats[0].is_empty());
    assert_eq!(formats[1].width, Some(111));
}

#[test]
fn formats_moxel_width_table_equal_to_column_count_uses_column_formats() {
    let fields = [
        "{128,72}",
        "5",
        "{0}",
        "{128,173}",
        "{128,553}",
        "{128,113}",
        "{128,552}",
    ];
    let (column_formats, formats) = parse_moxel_formats(
        &fields,
        5,
        false,
        &[],
        &[],
        &MoxelFormatRefKinds::new(),
        &[],
    );

    assert_eq!(column_formats.len(), 5);
    assert!(column_formats[0].is_empty());
    assert_eq!(column_formats[1].width, Some(173));
    assert_eq!(column_formats[2].width, Some(553));
    assert_eq!(column_formats[3].width, Some(113));
    assert_eq!(column_formats[4].width, Some(552));
    assert!(formats.is_empty());
}

#[test]
fn formats_moxel_width_table_equal_to_column_count_restores_leading_default_width() {
    let fields = [
        "{128,72}",
        "5",
        "{0}",
        "{128,173}",
        "{128,553}",
        "{128,113}",
        "{128,552}",
    ];

    assert_eq!(parse_moxel_default_format_width(&fields, 5), Some(72));
}

#[test]
fn formats_moxel_width_table_accepts_extended_129_default_width_entries() {
    let fields = [
        "{129,0,72}",
        "5",
        "{0}",
        "{129,0,173}",
        "{129,0,553}",
        "{129,0,113}",
        "{129,0,552}",
    ];

    assert_eq!(parse_moxel_default_format_width(&fields, 5), Some(72));
}

#[test]
fn formats_moxel_table_with_unknown_format_bits_preserves_known_format_indexes() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},1,2,1,0,0,1,0,{16,1,{1,1,{\"\",\"Name\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{278656,72,3,900},{1,0}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<f>2</f>"));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>72</width>\r\n\t\t<textPlacement>Wrap</textPlacement>\r\n\t\t<textOrientation>900</textOrientation>\r\n\t</format>"
        ));
}

#[test]
fn formats_moxel_number_format_string_table() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},1,2,1,0,0,1,0,{16,1,{1,1,{\"\",\"Name\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{16777216,0},{1,0},1,{1,1,{\"ru\",\"БЛ=; БИ=√\"}}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains(
            "\t<format>\r\n\t\t<format>\r\n\t\t\t<v8:item>\r\n\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t<v8:content>БЛ=; БИ=√</v8:content>\r\n\t\t\t</v8:item>\r\n\t\t</format>\r\n\t</format>"
        ));
}

#[test]
fn formats_moxel_edit_format_string_table() {
    let spreadsheet = parse_moxel_spreadsheet_text(
            "{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{128,72},{0},1,2,1,0,0,1,0,{16,1,{1,1,{\"\",\"Name\"}},0},{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{4311744512,0,0},{1,0},1,{1,1,{\"ru\",\"ЧДЦ=2\"}}}",
            &BTreeMap::new(),
        )
        .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains(
            "\t<format>\r\n\t\t<format>\r\n\t\t\t<v8:item>\r\n\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t<v8:content>ЧДЦ=2</v8:content>\r\n\t\t\t</v8:item>\r\n\t\t</format>\r\n\t\t<editFormat>\r\n\t\t\t<v8:item>\r\n\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t<v8:content>ЧДЦ=2</v8:content>\r\n\t\t\t</v8:item>\r\n\t\t</editFormat>\r\n\t</format>"
        ));
}

#[test]
fn formats_moxel_line_style_mappings() {
    assert_eq!(parse_moxel_line("{3,3,{-1}}").unwrap().style, "None");
    assert_eq!(parse_moxel_line("{3,3,{-3}}").unwrap().style, "Solid");
    assert_eq!(parse_moxel_line("{3,3,{-10}}").unwrap().style, "Dotted");
    assert_eq!(parse_moxel_line("{3,3,{-11}}").unwrap().style, "Dotted");
}

#[test]
fn formats_moxel_shifts_default_line_styles_for_two_used_indexes() {
    let formats = vec![
        MoxelFormat {
            border: Some(0),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(1),
            ..MoxelFormat::default()
        },
    ];
    let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}"], &formats, true);

    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].style, "Solid");
    assert_eq!(lines[1].style, "Dotted");
    assert_eq!(lines[0].width, 1);
    assert_eq!(lines[1].width, 1);
}

#[test]
fn formats_moxel_shifts_three_default_line_styles_to_two_solid_widths() {
    let formats = vec![
        MoxelFormat {
            border: Some(0),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(1),
            ..MoxelFormat::default()
        },
    ];
    let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}", "{3,3,{-10}}"], &formats, true);

    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].style, "Solid");
    assert_eq!(lines[0].width, 1);
    assert_eq!(lines[1].style, "Solid");
    assert_eq!(lines[1].width, 2);
}

#[test]
fn formats_moxel_two_raw_line_entries_expand_to_three_solid_widths() {
    let formats = vec![
        MoxelFormat {
            border: Some(0),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(1),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(2),
            ..MoxelFormat::default()
        },
    ];
    let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}"], &formats, true);

    assert_eq!(
        lines
            .iter()
            .map(|line| (line.style, line.line_type, line.width))
            .collect::<Vec<_>>(),
        vec![
            ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 1),
            ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 2),
            ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 3),
        ]
    );
}

#[test]
fn formats_moxel_preserve_drawing_line_slot_for_none_solid_dotted_triplet() {
    let formats = vec![
        MoxelFormat {
            border: Some(0),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(1),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            bottom_border: Some(2),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            drawing_border: Some(3),
            ..MoxelFormat::default()
        },
    ];
    let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}", "{3,3,{-10}}"], &formats, true);

    assert_eq!(
        lines
            .iter()
            .map(|line| (line.style, line.line_type, line.width))
            .collect::<Vec<_>>(),
        vec![
            ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 1),
            ("None", "v8ui:SpreadsheetDocumentCellLineType", 1),
            ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 2),
            ("None", "v8ui:SpreadsheetDocumentDrawingLineType", 1),
        ]
    );
}

#[test]
fn formats_moxel_web_colors_embedded_styles_and_details_use() {
    let style_refs = parse_moxel_style_refs(
        &[
            "6",
            "{3,1,{7}}",
            "{3,3,{-1}}",
            "{3,3,{-3}}",
            "{3,3,{-10}}",
            "{3,2,{121}}",
            "{3,2,{21}}",
        ],
        &BTreeMap::new(),
    );

    assert_eq!(style_refs[0].as_deref(), Some("windows:MenuItemText"));
    assert_eq!(style_refs[1].as_deref(), Some("style:FormBackColor"));
    assert_eq!(style_refs[2].as_deref(), Some("style:FormTextColor"));
    assert_eq!(style_refs[3].as_deref(), Some("style:FieldBackColor"));
    assert_eq!(style_refs[4].as_deref(), Some("d3p1:RoyalBlue"));
    assert_eq!(style_refs[5].as_deref(), Some("d3p1:Crimson"));
    assert_eq!(moxel_details_use(0), Some("Cell"));
    assert_eq!(moxel_details_use(1), Some("Row"));
    assert_eq!(moxel_details_use(2), Some("WithoutProcessing"));
}

#[test]
fn formats_moxel_compact_style_ref_indices_cover_field_form_and_tooltip_colors() {
    let mut values = [None; 64];
    values[11] = Some("2");
    values[10] = Some("1");
    values[5] = Some("0");

    assert_eq!(
        parse_moxel_format_style_ref(&values, 11, &[]).as_deref(),
        Some("style:FieldBackColor")
    );
    assert_eq!(
        parse_moxel_format_style_ref(&values, 10, &[]).as_deref(),
        Some("style:FormTextColor")
    );
    assert_eq!(
        parse_moxel_format_style_ref(&values, 5, &[]).as_deref(),
        Some("style:ToolTipBackColor")
    );
}

#[test]
fn formats_moxel_web_color_table_covers_native_template_palette() {
    let style_refs = parse_moxel_style_refs(
        &[
            "6",
            "{3,2,{27}}",
            "{3,2,{31}}",
            "{3,2,{55}}",
            "{3,2,{67}}",
            "{3,2,{119}}",
            "{3,2,{145}}",
        ],
        &BTreeMap::new(),
    );

    assert_eq!(style_refs[0].as_deref(), Some("d3p1:DarkGreen"));
    assert_eq!(style_refs[1].as_deref(), Some("d3p1:DarkOrange"));
    assert_eq!(style_refs[2].as_deref(), Some("d3p1:HoneyDew"));
    assert_eq!(style_refs[3].as_deref(), Some("d3p1:LightCyan"));
    assert_eq!(style_refs[4].as_deref(), Some("d3p1:Red"));
    assert_eq!(style_refs[5].as_deref(), Some("d3p1:Yellow"));
}

#[test]
fn formats_moxel_web_color_slots_keep_tail_indices_aligned() {
    let style_refs = parse_moxel_style_refs(
        &["3", "{3,2,{55}}", "{3,2,{119}}", "{3,2,{121}}"],
        &BTreeMap::new(),
    );
    let format = parse_moxel_format("{3072,0,1}", &style_refs, &[]).unwrap();

    assert_eq!(format.text_color.as_deref(), Some("d3p1:HoneyDew"));
    assert_eq!(format.back_color.as_deref(), Some("d3p1:Red"));
}

#[test]
fn formats_moxel_embedded_form_back_color_kind3_uses_field_selection_back_color() {
    let style_refs = parse_moxel_style_refs(
        &[
            "1",
            "{3,1,{4,0,{0},0,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0,1,{4,0,{0},1,3,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0,1,{4,0,{0},1,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        ],
        &BTreeMap::new(),
    );

    assert!(style_refs.is_empty());
}

#[test]
fn formats_moxel_leading_f527_palette_offsets_later_style_refs() {
    let style_refs = vec![
        Some("moxel:f527:1:1".to_string()),
        Some("moxel:f527:1:2".to_string()),
        Some("moxel:f527:1:3".to_string()),
        Some("style:FormBackColor".to_string()),
        Some("style:FormTextColor".to_string()),
        Some("style:ReportHeaderBackColor".to_string()),
        Some("#EBEBEB".to_string()),
        Some("style:SpecialTextColor".to_string()),
        Some("#000000".to_string()),
        Some("style:ReportHeaderBackColor".to_string()),
    ];

    let form_text = parse_moxel_format("{1024,1}", &style_refs, &[]).unwrap();
    let header_back = parse_moxel_format("{2048,2}", &style_refs, &[]).unwrap();
    let gray_back = parse_moxel_format("{2048,3}", &style_refs, &[]).unwrap();
    let black_text = parse_moxel_format("{1024,5}", &style_refs, &[]).unwrap();

    assert_eq!(form_text.text_color.as_deref(), Some("style:FormTextColor"));
    assert_eq!(
        header_back.back_color.as_deref(),
        Some("style:ReportHeaderBackColor")
    );
    assert_eq!(gray_back.back_color.as_deref(), Some("#EBEBEB"));
    assert_eq!(black_text.text_color.as_deref(), Some("#000000"));
}

#[test]
fn formats_moxel_leading_f527_palette_offsets_shorter_palette_refs() {
    let style_refs = vec![
        Some("moxel:f527:1:1".to_string()),
        Some("moxel:f527:1:2".to_string()),
        Some("moxel:f527:1:3".to_string()),
        Some("style:FormBackColor".to_string()),
        Some("style:FormTextColor".to_string()),
        Some("style:ReportHeaderBackColor".to_string()),
        Some("#EBEBEB".to_string()),
        Some("style:ReportHeaderBackColor".to_string()),
    ];

    let form_text = parse_moxel_format("{1024,1}", &style_refs, &[]).unwrap();
    let header_back = parse_moxel_format("{2048,2}", &style_refs, &[]).unwrap();
    let gray_back = parse_moxel_format("{2048,3}", &style_refs, &[]).unwrap();

    assert_eq!(form_text.text_color.as_deref(), Some("style:FormTextColor"));
    assert_eq!(
        header_back.back_color.as_deref(),
        Some("style:ReportHeaderBackColor")
    );
    assert_eq!(gray_back.back_color.as_deref(), Some("#EBEBEB"));
}

#[test]
fn formats_moxel_embedded_f527_colors_resolve_by_property() {
    let render = |style_ref: &str, flags: u64| {
        let style_refs = parse_moxel_embedded_style_refs(style_ref, &BTreeMap::new());
        let format = parse_moxel_format(&format!("{{{flags},0}}"), &style_refs, &[]).unwrap();
        let spreadsheet = MoxelSpreadsheet {
            language_settings: None,
            template_mode: true,
            step_direction: None,
            column_count: 0,
            column_sets: Vec::new(),
            column_formats: Vec::new(),
            extra_formats: BTreeMap::new(),
            default_format_width: None,
            default_format_font: None,
            default_format: MoxelFormat::default(),
            formats: vec![format],
            source_formats: Vec::new(),
            rows: Vec::new(),
            vertical_groups: Vec::new(),
            horizontal_groups: Vec::new(),
            merges: Vec::new(),
            horizontal_unmerges: Vec::new(),
            vertical_unmerges: Vec::new(),
            page_breaks: MoxelPageBreaks::default(),
            named_items: Vec::new(),
            areas: Vec::new(),
            internal_sources: Vec::new(),
            first_use_pool: None,
            print_area: None,
            repeat_rows: None,
            group_header_colors: [None, None, None, None],
            print_settings: None,
            lines: Vec::new(),
            unresolved_font_styles: None,
            fonts: Vec::new(),
            drawings: Vec::new(),
            pictures: Vec::new(),
            header_footer_format_index: None,
            header_footer_slots: None,
            default_format_index: None,
            leading_default_format: None,
            source_format_map: None,
            value_types: Vec::new(),
            control_types: Vec::new(),
            mask_refs: Vec::new(),
            base_sheet: None,
            extension_method: None,
            height: 0,
        };
        let mut xml = String::new();
        push_moxel_format_xml(&mut xml, &spreadsheet, 1);
        xml
    };

    let tooltip_back = render(
        "{3,1,{4,0,{0},0,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        2048,
    );
    let tooltip_text = render(
        "{3,1,{4,0,{0},0,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        1024,
    );
    let form_text = render(
        "{3,1,{4,0,{0},1,1,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        1024,
    );
    let field_text = render(
        "{3,1,{4,0,{0},1,2,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        1024,
    );
    let selection_text = render(
        "{3,1,{4,0,{0},1,3,0,f527dc88-1d39-40b3-bcbb-d98b690ead68,0},0}",
        1024,
    );

    assert!(tooltip_back.contains("<backColor>style:ToolTipBackColor</backColor>"));
    assert!(tooltip_text.contains("<textColor>style:ToolTipTextColor</textColor>"));
    assert!(form_text.contains("<textColor>style:FormTextColor</textColor>"));
    assert!(field_text.contains("<textColor>style:FieldTextColor</textColor>"));
    assert!(selection_text.contains("<textColor>style:FieldSelectionBackColor</textColor>"));
}

#[test]
fn formats_moxel_load_goods_style_slots_keep_border_color_at_zero() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_load_goods_source_slots.txt");
    let body_start = inflated.find("{8,").unwrap();
    let fields = split_1c_braced_fields(&inflated[body_start..], 0).unwrap();
    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());

    assert_eq!(style_refs[0].as_deref(), Some("style:BorderColor"));
    assert_eq!(style_refs[1].as_deref(), Some("style:FormBackColor"));
    assert_eq!(style_refs[2].as_deref(), Some("style:FormTextColor"));
    assert_eq!(style_refs[3].as_deref(), Some("style:ReportLineColor"));
    assert_eq!(style_refs[4].as_deref(), Some("#F5F2DD"));
    assert_eq!(style_refs[5].as_deref(), Some("#594304"));
}

#[test]
fn formats_moxel_windows_font_serializes_like_native() {
    // Mask 6 carries the height and the weight and nothing else, which is why
    // the platform writes `height` and `bold` and omits the other three flags.
    let font = parse_moxel_font("{7,1,6,{0},100,400,1,100}", &BTreeMap::new()).unwrap();
    let mut xml = String::new();
    push_moxel_font_xml(&mut xml, &font);

    assert_eq!(
        xml,
        "\t<font xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ref=\"sys:DefaultGUIFont\" height=\"10\" bold=\"false\" kind=\"WindowsFont\"/>\r\n"
    );
}

#[test]
fn formats_moxel_plain_style_item_font_omits_false_flags() {
    // Mask 0 carries no member at all, so only the style reference is written.
    let font = parse_moxel_font("{7,2,0,{-20},1,100}", &BTreeMap::new()).unwrap();
    let mut xml = String::new();
    push_moxel_font_xml(&mut xml, &font);

    assert_eq!(
        xml,
        "\t<font ref=\"style:TextFont\" kind=\"StyleItem\"/>\r\n"
    );
}

#[test]
fn formats_moxel_minus21_slot_uses_button_text_color() {
    let style_refs = parse_moxel_style_refs(&["1", "{3,3,{-21}}"], &BTreeMap::new());
    let format = parse_moxel_format("{2048,0}", &style_refs, &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<backColor>style:ButtonTextColor</backColor>"));
}

#[test]
fn formats_moxel_minus14_slot_uses_field_selection_back_color_in_spreadsheets() {
    let style_refs = parse_moxel_style_refs(&["1", "{3,3,{-14}}"], &BTreeMap::new());
    let format = parse_moxel_format("{2048,0}", &style_refs, &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<backColor>style:FieldSelectionBackColor</backColor>"));
}

#[test]
fn formats_moxel_minus13_slot_uses_field_alternative_back_color() {
    let style_refs = parse_moxel_style_refs(&["1", "{3,3,{-13}}"], &BTreeMap::new());
    let format = parse_moxel_format("{1024,0}", &style_refs, &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<textColor>style:FieldAlternativeBackColor</textColor>"));
}

#[test]
fn formats_moxel_field_selected_text_color_style() {
    let style_refs = parse_moxel_style_refs(&["1", "{3,3,{-15}}"], &BTreeMap::new());
    let format = parse_moxel_format("{1024,0}", &style_refs, &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<textColor>style:FieldSelectedTextColor</textColor>"));
}

#[test]
fn formats_moxel_report_back_color_styles() {
    let style_refs = parse_moxel_style_refs(
        &[
            "8",
            "{3,3,{-25}}",
            "{3,3,{-26}}",
            "{3,3,{-27}}",
            "{3,3,{-34}}",
            "{3,3,{-35}}",
            "{3,3,{-36}}",
            "{3,3,{-37}}",
            "{3,3,{-38}}",
        ],
        &BTreeMap::new(),
    );

    assert_eq!(
        style_refs[0].as_deref(),
        Some("style:ReportHeaderBackColor")
    );
    assert_eq!(
        style_refs[1].as_deref(),
        Some("style:ReportGroup1BackColor")
    );
    assert_eq!(
        style_refs[2].as_deref(),
        Some("style:ReportGroup2BackColor")
    );
    assert_eq!(style_refs[3].as_deref(), Some("style:ButtonBorderColor"));
    assert_eq!(style_refs[4].as_deref(), Some("style:TableHeaderBackColor"));
    assert_eq!(style_refs[5].as_deref(), Some("style:TableHeaderTextColor"));
    assert_eq!(style_refs[6].as_deref(), Some("style:TableFooterBackColor"));
    assert_eq!(style_refs[7].as_deref(), Some("style:TableFooterTextColor"));

    let format = parse_moxel_format("{2048,0}", &style_refs, &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<backColor>style:ReportHeaderBackColor</backColor>"));
}

#[test]
fn formats_moxel_wrapped_style_ref_slot_is_preserved() {
    let style_refs = parse_moxel_style_refs(
        &[
            "4",
            "{3,3,{-1}}",
            "{3,3,{-3}}",
            "{3,0,{12971252}}",
            "{3,0,{15461355}}",
            "{1,2,{3,3,{-25}}}",
        ],
        &BTreeMap::new(),
    );

    assert_eq!(style_refs.len(), 4);
    assert_eq!(
        style_refs[2].as_deref(),
        Some("style:ReportHeaderBackColor")
    );
}

#[test]
fn moxel_style_refs_require_one_canonical_count_prefixed_span() {
    let refs = parse_moxel_style_refs(
        &[
            "5",
            "{3,3,{-1}}",
            "{3,1,{7}}",
            "{3,3,{0,43d91051-d5a2-4d2a-8447-7fa917e5ea38}}",
            "{3,4,{0}}",
            "{3,0,{12971252}}",
            "{1,2,{3,3,{-25}}}",
        ],
        &BTreeMap::from([(
            "43d91051-d5a2-4d2a-8447-7fa917e5ea38".to_string(),
            "StyleItem.Custom".to_string(),
        )]),
    );
    assert_eq!(refs[0].as_deref(), Some("style:FormBackColor"));
    // `7` is the Win32 `MenuText` index, the numbering the measured codes
    // `2`, `3`, `4`, `11`, `15` and `16` already follow; only `0` is the
    // palette's empty marker.
    assert_eq!(refs[1].as_deref(), Some("windows:MenuItemText"));
    assert_eq!(refs[2].as_deref(), Some("style:ReportHeaderBackColor"));
    assert_eq!(refs[3].as_deref(), Some("auto"));
    assert_eq!(refs[4].as_deref(), Some("#F4ECC5"));

    let custom = parse_moxel_style_refs(
        &["1", "{3,3,{0,43d91051-d5a2-4d2a-8447-7fa917e5ea38}}"],
        &BTreeMap::from([(
            "43d91051-d5a2-4d2a-8447-7fa917e5ea38".to_string(),
            "StyleItem.Custom".to_string(),
        )]),
    );
    assert_eq!(custom[0].as_deref(), Some("style:Custom"));

    for fields in [
        vec!["2", "{3,3,{-1}}"],                    // overrun
        vec!["1", "{3,3,{-1}}", "{3,3,{-3}}"],      // underconsume
        vec!["1", "{3,4,{1}}"],                     // mode 4 accepts only {0}
        vec!["1", "{3,3,{-1,-3}}"],                 // wrong arity
        vec!["{3,3,{-1}}"],                         // legacy uncounted descriptor
        vec!["1", "{3,3,{-1}}", "1", "{3,3,{-3}}"], // ambiguity
        vec!["01", "{3,3,{-1}}"],
        vec!["+1", "{3,3,{-1}}"],
        vec![" 1", "{3,3,{-1}}"],
        vec!["1 ", "{3,3,{-1}}"],
        vec!["1", "{3,3,{-1}}", "{1,2048,{3,3,{-3}}}"],
    ] {
        assert!(parse_moxel_style_refs(&fields, &BTreeMap::new()).is_empty());
    }
}

#[test]
fn moxel_style_ref_palette_rejects_zero_and_overflow_counts() {
    for fields in [
        vec!["0", "{3,3,{-1}}"],
        vec!["184467440737095516160", "{3,3,{-1}}"],
    ] {
        assert!(parse_moxel_style_refs(&fields, &BTreeMap::new()).is_empty());
    }
}

#[test]
fn moxel_style_ref_palette_ignores_unrelated_root_descriptor_after_nested_formats() {
    let fields = ["1", "{3,3,{-1}}", "{2,{0},{0}}", "{3,3,{-3}}"];

    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());
    assert_eq!(style_refs.len(), 1);
    assert_eq!(style_refs[0].as_deref(), Some("style:FormBackColor"));
    let formats =
        parse_moxel_format_table(&fields, 0, &style_refs, &MoxelFormatRefKinds::new(), &[])
            .expect("nested format table");
    assert_eq!(formats.len(), 2);
    assert!(
        formats
            .iter()
            .all(|format| *format == MoxelFormat::default())
    );
}

#[test]
fn formats_moxel_preserve_hidden_false_and_legacy_bottom_alignment() {
    let format = parse_moxel_format("{148417,2,45,120,0,8,0,0}", &[], &[]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<verticalAlignment>Bottom</verticalAlignment>"));
    assert!(xml.contains("<hidden>false</hidden>"));
}

#[test]
fn formats_moxel_preserve_explicit_empty_number_and_edit_formats() {
    // Member 34 indexes the document's mask table; slot 0 here is the empty
    // localized value the 618 templates that declare no mask text resolve to.
    let format = parse_moxel_format("{21491613696,0,0,0}", &[], &[Vec::new()]).unwrap();
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 0,
        column_sets: Vec::new(),
        column_formats: Vec::new(),
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![format],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_format_index: None,
        header_footer_slots: None,
        default_format_index: None,
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: vec![Vec::new()],
        base_sheet: None,
        extension_method: None,
        height: 0,
    };
    let mut xml = String::new();

    push_moxel_format_xml(&mut xml, &spreadsheet, 1);

    assert!(xml.contains("<format/>"));
    assert!(xml.contains("<editFormat/>"));
    assert!(xml.contains("<mask/>"));
}

#[test]
fn formats_moxel_merge_region_allows_negative_origin() {
    let (merge, kind) = parse_moxel_merge_region("{4,-1,5,-1}").unwrap();

    assert_eq!(kind, 0);
    assert_eq!(merge.row, -1);
    assert_eq!(merge.column, 4);
    assert_eq!(merge.height, 0);
    assert_eq!(merge.width, 1);
}

#[test]
fn formats_moxel_cell_zero_format_stays_zero() {
    let cell = parse_moxel_cell("{16,0,{0},0}", 0).unwrap();

    assert_eq!(cell.format_index, 0);
}

#[test]
fn formats_moxel_merge_region_list_supports_horizontal_unmerge_and_columns_id() {
    let (merges, horizontal_unmerges, vertical_unmerges) = parse_moxel_merge_region_list(
        "{3,{5,-1,6,-1,0,e3f5122b-a98a-459d-a9ef-d9b6788c0769},{2,14,2,15,1},{5,13,6,13,2}}",
    )
    .unwrap();

    assert_eq!(merges.len(), 1);
    assert_eq!(merges[0].row, -1);
    assert_eq!(merges[0].column, 5);
    assert_eq!(merges[0].width, 1);
    assert_eq!(
        merges[0].columns_id.as_deref(),
        Some("e3f5122b-a98a-459d-a9ef-d9b6788c0769")
    );

    assert_eq!(horizontal_unmerges.len(), 1);
    assert_eq!(horizontal_unmerges[0].row, 14);
    assert_eq!(horizontal_unmerges[0].column, 2);
    assert_eq!(horizontal_unmerges[0].height, 1);
    assert_eq!(horizontal_unmerges[0].width, 0);

    assert_eq!(vertical_unmerges.len(), 1);
    assert_eq!(vertical_unmerges[0].row, 13);
    assert_eq!(vertical_unmerges[0].column, 5);
    assert_eq!(vertical_unmerges[0].width, 1);
}

#[test]
fn formats_moxel_merge_order_moves_negative_row_merges_before_negative_column_merges() {
    let mut merges = vec![
        MoxelMerge {
            row: 10,
            column: 3,
            height: 0,
            width: 1,
            columns_id: None,
        },
        MoxelMerge {
            row: 16,
            column: -1,
            height: 1,
            width: 0,
            columns_id: None,
        },
        MoxelMerge {
            row: -1,
            column: 8,
            height: 0,
            width: 1,
            columns_id: Some("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".to_string()),
        },
    ];

    normalize_moxel_merge_order(&mut merges);

    assert_eq!(
        merges
            .iter()
            .map(|merge| (merge.row, merge.column, merge.columns_id.is_some()))
            .collect::<Vec<_>>(),
        vec![(10, 3, false), (-1, 8, true), (16, -1, false)]
    );
}

#[test]
fn formats_moxel_inserts_implicit_text_font_before_last_explicit_font() {
    let mut fonts = vec![
        MoxelFont {
            ref_name: None,
            face_name: Some("Arial".to_string()),
            height: Some("9".to_string()),
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strikeout: Some(false),
            kind: "Absolute",
            scale: Some(100),
        },
        MoxelFont {
            ref_name: None,
            face_name: Some("Arial".to_string()),
            height: Some("10".to_string()),
            bold: Some(true),
            italic: Some(false),
            underline: Some(false),
            strikeout: Some(false),
            kind: "Absolute",
            scale: Some(100),
        },
    ];
    let formats = vec![MoxelFormat {
        font: Some(2),
        ..MoxelFormat::default()
    }];

    normalize_moxel_fonts(&mut fonts, &formats);

    assert_eq!(fonts.len(), 3);
    assert_eq!(fonts[1].ref_name.as_deref(), Some("style:TextFont"));
    assert_eq!(fonts[1].kind, "StyleItem");
    assert_eq!(fonts[2].height.as_deref(), Some("10"));
}

#[test]
fn parses_moxel_detail_parameter_cell_variants() {
    let detail_only = parse_moxel_cell(r#"{8,27,"Расшифровка"}"#, 4).unwrap();
    assert_eq!(detail_only.column_index, 4);
    assert_eq!(detail_only.format_index, 28);
    assert_eq!(detail_only.detail_parameter.as_deref(), Some("Расшифровка"));
    assert!(detail_only.text.is_empty());
    assert!(detail_only.parameter.is_none());

    let note_bearing = parse_moxel_cell(
        r#"{56,20,"Расшифровка",{1,1,{"ru","Длинная тонна"}},{1,1,{"ru","Комментарий"}},1,{0},0}"#,
        5,
    )
    .unwrap();
    assert_eq!(note_bearing.column_index, 5);
    assert_eq!(note_bearing.format_index, 21);
    assert_eq!(
        note_bearing.detail_parameter.as_deref(),
        Some("Расшифровка")
    );
    assert_eq!(
        note_bearing.text,
        vec![MoxelLocalizedValue {
            lang: "ru".to_string(),
            content: "Длинная тонна".to_string(),
        }]
    );
}

#[test]
fn formats_moxel_print_settings_from_raw_pairs() {
    let settings = parse_moxel_print_settings_field(
            r#"{{0,18,0,{"N",9},1,{"N",2},2,{"N",100},3,{"N",1},4,{"N",1},5,{"N",1},6,{"N",1000},7,{"N",1000},8,{"N",1000},9,{"N",1000},10,{"N",1000},11,{"N",1000},12,{"N",0},13,{"N",0},14,{"S","HP LaserJet 5100 PCL 6"},15,{"N",7},16,{"N",0},17,{"N",0}}}"#,
        )
        .unwrap();
    let mut xml = String::new();
    push_moxel_print_settings_xml(&mut xml, &settings);

    assert!(xml.contains("<pageOrientation>Landscape</pageOrientation>"));
    assert!(xml.contains("<fitToPage>false</fitToPage>"));
    assert!(xml.contains("<blackAndWhite>false</blackAndWhite>"));
    assert!(xml.contains("<printerName>HP LaserJet 5100 PCL 6</printerName>"));
    assert!(xml.contains("<paper>9</paper>"));
    assert!(xml.contains("<paperSource>7</paperSource>"));
}

#[test]
fn formats_moxel_sparse_print_settings_from_raw_pairs() {
    let settings = parse_moxel_print_settings_field(
        r#"{{0,4,1,{"N",1},2,{"N",85},12,{"N",1},14,{"S","Office PDF"}}}"#,
    )
    .unwrap();
    let mut xml = String::new();
    push_moxel_print_settings_xml(&mut xml, &settings);

    assert!(xml.contains("<pageOrientation>Portrait</pageOrientation>"));
    assert!(xml.contains("<scale>85</scale>"));
    assert!(xml.contains("<fitToPage>true</fitToPage>"));
    assert!(xml.contains("<printerName>Office PDF</printerName>"));
    assert!(!xml.contains("<paper>"));
    assert!(!xml.contains("<paperSource>"));
}

#[test]
fn formats_moxel_multiple_column_sets_do_not_synthesize_default_format_index() {
    let column_sets = vec![
        MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![MoxelColumn {
                index: 0,
                format_index: 1,
                source_format_index: None,
            }],
        },
        MoxelColumnSet {
            id: Some("5c3926f2-4223-4ca7-a6a7-7160301c991d".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 4,
            columns: vec![
                MoxelColumn {
                    index: 0,
                    format_index: 2,
                    source_format_index: None,
                },
                MoxelColumn {
                    index: 4,
                    format_index: 6,
                    source_format_index: None,
                },
            ],
        },
    ];
    let settings = MoxelPrintSettings::default();

    assert_eq!(
        moxel_default_format_index(&column_sets, Some(&settings), false, 21),
        None
    );
    assert_eq!(
        moxel_default_format_index(&column_sets, Some(&settings), true, 21),
        Some(21)
    );
    assert_eq!(
        moxel_default_format_index(&column_sets, None, false, 21),
        None
    );
}

#[test]
fn formats_moxel_picture_drawing_and_normalized_picture_index() {
    // `<zOrder>` is the drawing's position in the sequence, so the ordinal is
    // assigned by the sequence reader rather than by the record decoder.
    let drawings = parse_moxel_drawings(
        &["{{0,31},5,1,20,24,6,1,20,88,70,1,1,1,0}"],
        &BTreeMap::new(),
    );
    assert_eq!(drawings.len(), 1);
    let drawing = drawings.into_iter().next().unwrap();

    assert_eq!(drawing.id, 1);
    assert_eq!(drawing.format_index, 31);
    assert_eq!(drawing.begin_row, 20);
    assert_eq!(drawing.begin_row_offset, 6);
    assert_eq!(drawing.end_row, 20);
    assert_eq!(drawing.end_row_offset, 70);
    assert_eq!(drawing.begin_column, 1);
    assert_eq!(drawing.begin_column_offset, 24);
    assert_eq!(drawing.end_column, 1);
    assert_eq!(drawing.end_column_offset, 88);
    assert!(!drawing.auto_size);
    let MoxelDrawingKind::Picture {
        picture_size,
        picture_index,
    } = &drawing.kind
    else {
        panic!("expected picture drawing");
    };
    assert_eq!(*picture_size, "Stretch");
    assert_eq!(drawing.z_order, 1);
    assert_eq!(*picture_index, 1);

    let mut xml = String::new();
    push_moxel_drawing_xml(&mut xml, &drawing, &BTreeMap::new());
    assert!(xml.contains("<drawingType>Picture</drawingType>"));
    assert!(xml.contains("<id>1</id>"));
    assert!(xml.contains("<formatIndex>31</formatIndex>"));
    assert!(xml.contains("<beginRow>20</beginRow>"));
    assert!(xml.contains("<beginRowOffset>6</beginRowOffset>"));
    assert!(xml.contains("<endRowOffset>70</endRowOffset>"));
    assert!(xml.contains("<beginColumn>1</beginColumn>"));
    assert!(xml.contains("<beginColumnOffset>24</beginColumnOffset>"));
    assert!(xml.contains("<endColumnOffset>88</endColumnOffset>"));
    assert!(xml.contains("<autoSize>false</autoSize>"));
    assert!(xml.contains("<pictureSize>Stretch</pictureSize>"));
    assert!(xml.contains("<zOrder>1</zOrder>"));
    assert!(xml.contains("<pictureIndex>1</pictureIndex>"));

    let real_size = parse_moxel_drawings(
        &["{{0,137},5,7,1,6,3,11,3,66,54,2,1,0,0}"],
        &BTreeMap::new(),
    )
    .into_iter()
    .next()
    .unwrap();
    assert_eq!(real_size.id, 2);
    assert!(matches!(
        real_size.kind,
        MoxelDrawingKind::Picture {
            picture_size: "RealSize",
            picture_index: 1
        }
    ));
    assert_eq!(real_size.z_order, 1);
    assert!(!real_size.auto_size);

    let proportional = parse_moxel_drawings(
        &["{{0,77},5,1,9,21,9,6,14,12,66,10,1,2,0}"],
        &BTreeMap::new(),
    )
    .into_iter()
    .next()
    .unwrap();
    assert_eq!(proportional.id, 10);
    assert!(matches!(
        proportional.kind,
        MoxelDrawingKind::Picture {
            picture_size: "Proportionally",
            picture_index: 1
        }
    ));
    assert_eq!(proportional.z_order, 1);
    assert!(!proportional.auto_size);

    let auto_size = parse_moxel_drawings(
        &["{{0,44},5,5,26,27,30,37,26,15,720,1,1,4,0}"],
        &BTreeMap::new(),
    )
    .into_iter()
    .next()
    .unwrap();
    assert_eq!(auto_size.id, 1);
    assert!(matches!(
        auto_size.kind,
        MoxelDrawingKind::Picture {
            picture_size: "AutoSize",
            picture_index: 1
        }
    ));
    assert_eq!(auto_size.z_order, 1);
    assert!(!auto_size.auto_size);

    let pictures = parse_moxel_pictures(
        &[
            "1",
            "{4,1,{0,b5e73fbe-499c-4666-a482-0ef399c97c1e},\"\",-1,-1,0,0,\"\"}",
        ],
        &BTreeMap::from([(
            "b5e73fbe-499c-4666-a482-0ef399c97c1e".to_string(),
            "CommonPicture.Предупреждение32".to_string(),
        )]),
    );
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].index, 0);
    assert_eq!(
        pictures[0].ref_name.as_deref(),
        Some("v8ui:Предупреждение32")
    );
}

/// Evidence (БСП демо 3.1.12.297, `_ДемоСчетНаОплатуПокупателю/.../
/// ПФ_MXL_СчетЗаказ`): two `Text` drawings carry an explicitly empty
/// `parameter` value (`ФИОРуководителя`, `ФИОБухгалтера`) and the platform
/// self-closes it, `<value xsi:type="xs:string"/>`, the same spelling the
/// cell `<v>`/`<d>` writer already used for an empty string. The drawing
/// writer instead always wrote the open/close pair with empty content
/// between, `<value xsi:type="xs:string"></value>` -- a real byte
/// divergence, not a semantic no-op, since the platform never writes that
/// second spelling for this element.
#[test]
fn self_closes_empty_string_drawing_value() {
    let drawing = MoxelDrawing {
        id: 12,
        format_index: 58,
        begin_row: 48,
        begin_row_offset: 10,
        end_row: 49,
        end_row_offset: 0,
        begin_column: 6,
        begin_column_offset: 8,
        end_column: 16,
        end_column_offset: 26,
        auto_size: false,
        z_order: 4,
        members: MoxelDrawingMembers {
            text: Vec::new(),
            text_present: false,
            parameter: Some("ФИОРуководителя".to_string()),
            value: Some(String::new()),
            detail_parameter: None,
        },
        kind: MoxelDrawingKind::Shape("Text"),
    };
    let mut xml = String::new();
    push_moxel_drawing_xml(&mut xml, &drawing, &BTreeMap::new());
    assert!(
        xml.contains("<value xsi:type=\"xs:string\"/>\r\n"),
        "empty drawing value must self-close like the cell value writer does: {xml}"
    );
    assert!(!xml.contains("<value xsi:type=\"xs:string\"></value>"));
}

#[test]
fn rejects_malformed_or_unbounded_moxel_chart_drawings() {
    let chart_type = "a8b97779-1a4b-4059-b09c-807f86d2a461";
    assert!(
        parse_moxel_drawing(
            &format!("{{{{0,60}},10,1,4,9,15,1,12,759,33,1,{chart_type},{{{{11}},{{74}}}},0}}"),
            &BTreeMap::new()
        )
        .is_none()
    );
    let oversized = "0".repeat(1024 * 1024 + 1);
    assert!(
        parse_moxel_drawing(
            &format!("{{{{0,60}},10,1,4,9,15,1,12,759,33,1,{chart_type},{oversized},0}}"),
            &BTreeMap::new()
        )
        .is_none()
    );
}

#[test]
fn normalizes_moxel_chart_scientific_decimals_canonically() {
    assert_eq!(
        normalize_moxel_chart_decimal("2e3"),
        Some("2000".to_string())
    );
    assert_eq!(
        normalize_moxel_chart_decimal("1e-1"),
        Some("0.1".to_string())
    );
    assert_eq!(
        moxel_chart_fraction_to_percent("1e-1"),
        Some("10".to_string())
    );
    assert_eq!(normalize_moxel_chart_decimal("1e2147483647"), None);
    assert_eq!(normalize_moxel_chart_decimal("1e-2147483648"), None);
    assert_eq!(
        normalize_moxel_chart_decimal("1e999999999999999999999"),
        None
    );
    assert_eq!(normalize_moxel_chart_decimal("1e4096"), None);
    assert_eq!(normalize_moxel_chart_decimal("1e-4096"), None);
    assert_eq!(normalize_moxel_chart_decimal("-1e4095"), None);
    let largest_bounded = normalize_moxel_chart_decimal("1e4095")
        .expect("bounded output at the maximum length must remain supported");
    assert_eq!(largest_bounded.len(), 4096);
}

#[test]
fn formats_moxel_prefers_leading_width_only_source_column_formats() {
    let formats = vec![
        MoxelFormat {
            width: Some(8),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            width: Some(19),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            back_color: Some("style:ToolTipBackColor".to_string()),
            ..MoxelFormat::default()
        },
        MoxelFormat {
            width: Some(19),
            ..MoxelFormat::default()
        },
    ];

    assert!(prefers_moxel_leading_source_column_formats(
        &formats,
        &[1, 2]
    ));
    let (column_formats, other_formats) = split_moxel_formats_by_source_refs(formats, &[1, 2]);
    assert_eq!(column_formats.len(), 2);
    assert_eq!(column_formats[0].width, Some(8));
    assert_eq!(column_formats[1].width, Some(19));
    assert_eq!(other_formats.len(), 2);
    assert_eq!(
        other_formats[0].back_color.as_deref(),
        Some("style:ToolTipBackColor")
    );
}

/// Fixture: `tests/fixtures/moxel_file_transfer_report_raw.txt`, 1159 bytes,
/// sha256
/// `5cc5db95436638be41bd6ddf85a05e6299876c26f3a3904576d0e07872ba3b46`. It is the
/// complete native MOXCEL body of the `МакетОтчета` template of data processor
/// `ПереносФайлов` in 1С:Управление торговлей 11.5.27.75 (`1cv8.cf`), as
/// produced by this project's compatible-MXL decoder.
///
/// The body this test used to carry was that one with five spans cut out of it,
/// among them the whole `{3,0,<nil>,3,0,5,1,6,2,7}` columns record - a body the
/// platform never writes, and whose expected numbering could therefore only
/// ever have been this reader's own. Every assertion below now holds against
/// the platform's own bytes for the complete body: the `<formatIndex>5</...>`
/// on the third row and the `<f>6</f>` on the cell carrying the detail
/// parameter are the pool positions the platform itself publishes.
#[test]
fn formats_moxel_detail_parameters_and_row_format_offsets() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_file_transfer_report_raw.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<index>2</index>\r\n\t\t<row>\r\n\t\t\t<formatIndex>5</formatIndex>"));
    assert!(xml.contains(
        "<f>6</f>\r\n\t\t\t\t\t<parameter>Название</parameter>\r\n\t\t\t\t\t<detailParameter>Версия</detailParameter>"
    ));
    assert!(xml.contains("\t<format>\r\n\t\t<font>0</font>\r\n\t</format>"));
    assert!(xml.contains("\t<format>\r\n\t\t<height>54</height>\r\n\t</format>"));
    assert!(xml.contains(
        "\t<format>\r\n\t\t<verticalAlignment>Top</verticalAlignment>\r\n\t\t<textPlacement>Wrap</textPlacement>\r\n\t\t<fillType>Parameter</fillType>\r\n\t\t<hyperLink>true</hyperLink>\r\n\t</format>"
    ));
    assert!(xml.contains("\t<format>\r\n\t\t<width>318</width>\r\n\t</format>"));
    assert!(xml.contains("<defaultFormatIndex>8</defaultFormatIndex>"));
    assert!(!xml.contains("<line width=\"1\""));
}

#[test]
fn formats_moxel_source_slot_refs_with_default_width_do_not_create_empty_formats() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_gs1_source_slots.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(
        xml.matches("\t<format>\r\n").count() + xml.matches("\t<format/>\r\n").count(),
        13
    );
    assert_eq!(xml.matches("\t<format/>\r\n").count(), 0);
    assert!(xml.contains("<defaultFormatIndex>13</defaultFormatIndex>"));
    assert!(xml.contains("<f>12</f>"));
    assert!(xml.contains("<f>5</f>"));
    assert!(xml.contains("<f>6</f>"));
    assert!(xml.contains("<f>3</f>"));
    assert!(!xml.contains("<f>13</f>"));
    assert!(!xml.contains("<f>14</f>"));
    assert!(!xml.contains("<f>15</f>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>279</width>\r\n\t</format>"));
    assert!(xml.contains("<width>72</width>"));
}

#[test]
fn formats_moxel_source_slot_refs_preserve_high_tail_indices() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_request_offer_source_slots.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert!(xml.contains("<index>97</index>"));
    assert!(xml.contains("<f>81</f>"));
    assert!(xml.contains("<f>82</f>"));
    assert!(
        xml.contains("<index>0</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>1</formatIndex>")
    );
    assert!(
        xml.contains("<index>5</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>2</formatIndex>")
    );
    assert!(
        xml.contains("<index>8</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>4</formatIndex>")
    );
    assert!(
        xml.contains("<index>15</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>9</formatIndex>")
    );
    assert!(!xml.contains("<f>10</f>\r\n\t\t\t\t\t<parameter>Дата</parameter>"));
    assert!(!xml.contains("<f>11</f>\r\n\t\t\t\t\t<parameter>Дата</parameter>"));
    assert!(xml.contains("\t<format>\r\n\t\t<width>66</width>\r\n\t</format>"));
}

#[test]
fn formats_moxel_request_offer_preserves_native_default_and_report_header_styles() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_request_offer_source_slots.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(spreadsheet.default_format_index, Some(15));
    assert_eq!(spreadsheet.column_formats.len(), 9);
    assert_eq!(spreadsheet.column_formats[0].width, Some(160));
    assert_eq!(spreadsheet.column_formats[1].width, Some(200));
    assert_eq!(spreadsheet.column_formats[2].width, Some(91));
    assert_eq!(spreadsheet.column_formats[3].width, Some(457));
    assert_eq!(spreadsheet.column_formats[4].width, Some(120));
    assert_eq!(spreadsheet.column_formats[5].width, Some(234));
    assert_eq!(spreadsheet.column_formats[6].width, Some(202));
    assert_eq!(spreadsheet.column_formats[7].width, Some(195));
    assert_eq!(spreadsheet.column_formats[8].width, Some(682));
    assert_eq!(spreadsheet.lines.len(), 2);
    assert_eq!(spreadsheet.lines[0].style, "Solid");
    assert_eq!(spreadsheet.lines[0].width, 1);
    assert_eq!(spreadsheet.lines[1].style, "Solid");
    assert_eq!(spreadsheet.lines[1].width, 2);
    assert_eq!(spreadsheet.fonts.len(), 3);
    assert_eq!(spreadsheet.fonts[0].bold, Some(true));
    assert_eq!(spreadsheet.fonts[0].italic, Some(false));
    assert_eq!(spreadsheet.fonts[1].bold, Some(false));
    assert_eq!(spreadsheet.fonts[1].italic, Some(true));
    assert_eq!(spreadsheet.fonts[2].bold, Some(false));
    assert_eq!(spreadsheet.fonts[2].italic, Some(false));
    assert!(xml.contains("<defaultFormatIndex>15</defaultFormatIndex>"));
    assert!(xml.contains(
            "<line width=\"1\" gap=\"false\">\r\n\t\t<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">Solid</v8ui:style>\r\n\t</line>"
        ));
    assert!(xml.contains(
            "<line width=\"2\" gap=\"false\">\r\n\t\t<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">Solid</v8ui:style>\r\n\t</line>"
        ));
    assert!(xml.contains(
            "<font faceName=\"Arial\" height=\"8\" bold=\"false\" italic=\"true\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>"
        ));
    assert!(xml.contains("<verticalAlignment>Bottom</verticalAlignment>"));
    assert!(xml.contains("<hidden>false</hidden>"));
    assert!(xml.contains("<textColor>style:FieldTextColor</textColor>"));
    assert!(xml.contains("\t\t<format/>\r\n\t\t<editFormat/>\r\n\t\t<mask/>\r\n"));
    assert!(xml.contains("<backColor>style:ReportHeaderBackColor</backColor>"));
}

#[test]
fn formats_moxel_clientbank_db_tail_preserves_default_details_lines_and_font_tenths() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_clientbank_report_raw.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(spreadsheet.default_format_index, Some(48));
    assert_eq!(spreadsheet.default_format_width, Some(72));
    assert_eq!(spreadsheet.default_format.vertical_alignment, Some("Top"));
    assert_eq!(spreadsheet.lines.len(), 3);
    assert_eq!(spreadsheet.lines[0].style, "Solid");
    assert_eq!(spreadsheet.lines[0].width, 2);
    assert_eq!(spreadsheet.lines[1].style, "Solid");
    assert_eq!(spreadsheet.lines[1].width, 1);
    assert_eq!(spreadsheet.lines[2].style, "None");
    assert_eq!(spreadsheet.lines[2].width, 0);
    assert_eq!(spreadsheet.fonts[3].height.as_deref(), Some("8.3"));
    assert_eq!(spreadsheet.fonts[5].height.as_deref(), Some("8.3"));
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 13).details_use,
        Some("WithoutProcessing")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 21).details_use,
        Some("WithoutProcessing")
    );
    assert!(xml.contains("<defaultFormatIndex>48</defaultFormatIndex>"));
    assert!(xml.contains("<detailsUse>WithoutProcessing</detailsUse>"));
    assert!(xml.contains("<font faceName=\"Arial\" height=\"8.3\" bold=\"false\""));
    assert!(xml.contains("<font faceName=\"Arial\" height=\"8.3\" bold=\"true\""));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>72</width>\r\n\t\t<verticalAlignment>Top</verticalAlignment>\r\n\t</format>"
        ));
    assert!(
        xml.contains("\t<merge>\r\n\t\t<r>-1</r>\r\n\t\t<c>4</c>\r\n\t\t<w>1</w>\r\n\t</merge>")
    );
}

#[test]
fn formats_moxel_settlement_db_tail_preserves_form_text_auto_and_group_styles() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_settlement_registers_raw.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(
        moxel_format_for_index(&spreadsheet, 6)
            .text_color
            .as_deref(),
        Some("auto")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 7)
            .text_color
            .as_deref(),
        Some("auto")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 8)
            .text_color
            .as_deref(),
        Some("style:FormTextColor")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 11)
            .back_color
            .as_deref(),
        Some("style:ReportHeaderBackColor")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 15)
            .back_color
            .as_deref(),
        Some("style:ReportGroup1BackColor")
    );
    assert_eq!(
        moxel_format_for_index(&spreadsheet, 16)
            .text_color
            .as_deref(),
        Some("#808080")
    );
    assert!(xml.contains("<textColor>auto</textColor>"));
    assert!(xml.contains("<textColor>style:FormTextColor</textColor>"));
    assert!(xml.contains("<backColor>style:ReportHeaderBackColor</backColor>"));
    assert!(xml.contains("<backColor>style:ReportGroup1BackColor</backColor>"));
    assert!(xml.contains("<textColor>#808080</textColor>"));
}

#[test]
fn formats_moxel_source_slot_refs_preserve_native_load_goods_order_and_default() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_load_goods_source_slots.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    let top_level_format_count =
        xml.matches("\r\n\t<format>\r\n").count() + xml.matches("\r\n\t<format/>\r\n").count();

    assert!(xml.starts_with("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert_eq!(top_level_format_count, 21);
    assert!(xml.contains("<defaultFormatIndex>21</defaultFormatIndex>"));
    assert!(xml.contains(
            "<font xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ref=\"sys:DefaultGUIFont\" height=\"10\" bold=\"false\" kind=\"WindowsFont\"/>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<border>0</border>\r\n\t\t<borderColor>style:ReportLineColor</borderColor>\r\n\t\t<width>154</width>\r\n\t\t<textPlacement>Cut</textPlacement>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<borderColor>style:BorderColor</borderColor>\r\n\t</format>"
        ));
    assert!(
        xml.contains(
            "\t<format>\r\n\t\t<borderColor>style:BorderColor</borderColor>\r\n\t</format>"
        )
    );
    assert!(xml.contains("<borderColor>style:BorderColor</borderColor>"));
    assert!(xml.contains("<textColor>style:FormTextColor</textColor>"));
    assert!(xml.contains("<backColor>#F5F2DD</backColor>"));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<font>0</font>\r\n\t\t<borderColor>style:BorderColor</borderColor>\r\n\t\t<width>72</width>\r\n\t</format>"
        ));
    assert!(xml.contains("<index>1</index>\r\n\t\t<row>\r\n\t\t\t<formatIndex>14</formatIndex>"));
    assert!(xml.contains(
        "<index>2</index>\r\n\t\t<row>\r\n\t\t\t<c>\r\n\t\t\t\t<c>\r\n\t\t\t\t\t<f>1</f>"
    ));
    assert!(
        xml.contains("<index>5</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>5</formatIndex>")
    );
    assert!(
        xml.contains("<index>6</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>6</formatIndex>")
    );
    assert!(
        xml.contains("<index>12</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>7</formatIndex>")
    );
    assert!(
        xml.contains("<index>13</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>8</formatIndex>")
    );
}

#[test]
fn formats_moxel_zero_offset_sparse_source_refs_preserve_required_fields_order() {
    let spreadsheet = parse_moxel_spreadsheet_text(
        include_str!("../../../../tests/fixtures/moxel_required_fields_template_raw.txt"),
        &BTreeMap::new(),
    )
    .unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(spreadsheet.default_format_index, Some(7));
    assert_eq!(spreadsheet.column_formats.len(), 3);
    assert_eq!(spreadsheet.column_formats[0].width, Some(370));
    assert_eq!(spreadsheet.column_formats[1].width, Some(165));
    assert_eq!(spreadsheet.column_formats[2].width, Some(528));
    assert_eq!(spreadsheet.formats.len(), 3);
    assert_eq!(spreadsheet.formats[0].width, Some(298));
    assert_eq!(spreadsheet.formats[1].width, Some(317));
    assert_eq!(spreadsheet.formats[2].width, Some(113));
    assert_eq!(
        spreadsheet.column_sets[0]
            .columns
            .iter()
            .map(|column| column.format_index)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(spreadsheet.rows[1].cells[0].format_index, 1);
    assert_eq!(spreadsheet.rows[8].cells[0].format_index, 4);
    assert_eq!(spreadsheet.rows[8].cells[1].format_index, 2);
    assert_eq!(spreadsheet.rows[8].cells[2].format_index, 3);
    assert!(xml.contains("<defaultFormatIndex>7</defaultFormatIndex>"));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>370</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>165</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>528</width>\r\n\t</format>"
        ));
    assert!(xml.contains(
            "\t<format>\r\n\t\t<width>298</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>317</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>113</width>\r\n\t</format>\r\n\t<format>\r\n\t\t<width>72</width>\r\n\t</format>"
        ));
    assert!(!xml.contains("\t<format/>\r\n"));
}

#[test]
fn formats_moxel_invoice_1096_sparse_column_sets_promote_shared_default_without_remap_regression() {
    let raw = include_str!("../../../../tests/fixtures/moxel_invoice_1096_raw.txt");
    let fields = split_1c_braced_fields(raw, 0).unwrap();
    let (_, _, declared_sheet_height) = parse_moxel_column_sets(&fields);
    let spreadsheet = parse_moxel_spreadsheet_text(raw, &BTreeMap::new()).unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

    assert_eq!(spreadsheet.column_sets.len(), 4);
    // 36, not 35: the slot the column sets' own default reference names is part
    // of the split too. The published bytes of this document are unchanged -
    // every assertion below on the XML still holds.
    assert_eq!(spreadsheet.column_formats.len(), 36);
    assert!(spreadsheet.header_footer_format_index.is_some());
    assert_eq!(spreadsheet.default_format_index, None);
    assert_eq!(declared_sheet_height, Some(38));
    assert!(spreadsheet.column_sets.iter().skip(1).all(|column_set| {
        column_set.default_format_index == spreadsheet.header_footer_format_index
    }));
    assert!(xml.contains(
        "<id>0f48549f-9d74-4329-92c7-5ce9a8194102</id>\r\n\t\t<formatIndex>13</formatIndex>"
    ));
    assert!(xml.contains(
        "<id>39a7acbe-e43b-412e-b84b-633884f6d03c</id>\r\n\t\t<formatIndex>13</formatIndex>"
    ));
    assert!(xml.contains(
        "<id>9b83ff04-3ddf-4509-a253-695002203973</id>\r\n\t\t<formatIndex>13</formatIndex>"
    ));
    assert!(xml.contains("<leftHeader>\r\n\t\t<f>13</f>\r\n\t</leftHeader>"));
    assert!(xml.contains("<centerHeader>\r\n\t\t<f>13</f>\r\n\t</centerHeader>"));
    assert!(xml.contains("<rightHeader>\r\n\t\t<f>13</f>\r\n\t</rightHeader>"));
    assert!(xml.contains("<leftFooter>\r\n\t\t<f>13</f>\r\n\t</leftFooter>"));
    assert!(xml.contains("<centerFooter>\r\n\t\t<f>13</f>\r\n\t</centerFooter>"));
    assert!(xml.contains("<rightFooter>\r\n\t\t<f>13</f>\r\n\t</rightFooter>"));
    assert!(
        xml.contains("<index>0</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>1</formatIndex>")
    );
    assert!(
        xml.contains(
            "<index>14</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>12</formatIndex>"
        )
    );
    assert!(
        xml.contains("<index>1</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>14</formatIndex>")
    );
    assert!(
        xml.contains(
            "<index>16</index>\r\n\t\t\t<column>\r\n\t\t\t\t<formatIndex>21</formatIndex>"
        )
    );
}

#[test]
fn formats_moxel_sparse_column_set_default_prefers_external_header_footer_source_ref() {
    let mut column_sets = vec![
        MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![MoxelColumn {
                index: 0,
                format_index: 1,
                source_format_index: Some(90),
            }],
        },
        MoxelColumnSet {
            id: Some("alt".to_string()),
            default_format_index: None,
            raw_default_format_index: 0,
            size: 1,
            columns: vec![MoxelColumn {
                index: 0,
                format_index: 2,
                source_format_index: Some(91),
            }],
        },
    ];

    let header_footer_format_index = resolve_sparse_moxel_column_set_default_format_index(
        &mut column_sets,
        18,
        &[
            MoxelFormat::default(),
            MoxelFormat {
                width: Some(24),
                ..MoxelFormat::default()
            },
        ],
        Some(1),
        None,
        true,
    );

    assert_eq!(header_footer_format_index, Some(19));
    assert_eq!(column_sets[0].default_format_index, None);
    assert_eq!(column_sets[1].default_format_index, Some(19));

    for column_set in &mut column_sets {
        column_set.default_format_index = None;
    }
    let header_footer_format_index = resolve_sparse_moxel_column_set_default_format_index(
        &mut column_sets,
        18,
        &[
            MoxelFormat::default(),
            MoxelFormat {
                width: Some(24),
                ..MoxelFormat::default()
            },
        ],
        Some(1),
        None,
        false,
    );

    assert_eq!(header_footer_format_index, Some(19));
    assert!(
        column_sets
            .iter()
            .all(|column_set| column_set.default_format_index.is_none())
    );
}

#[test]
fn formats_moxel_single_column_set_prefers_explicit_header_footer_source_ref() {
    let mut column_sets = vec![MoxelColumnSet {
        id: None,
        default_format_index: None,
        raw_default_format_index: 0,
        size: 1,
        columns: vec![MoxelColumn {
            index: 0,
            format_index: 1,
            source_format_index: Some(5),
        }],
    }];

    let header_footer_format_index = resolve_sparse_moxel_column_set_default_format_index(
        &mut column_sets,
        2,
        &[
            MoxelFormat {
                width: Some(72),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                font: Some(0),
                width: Some(72),
                ..MoxelFormat::default()
            },
        ],
        Some(1),
        None,
        true,
    );

    assert_eq!(header_footer_format_index, Some(3));
    assert_eq!(column_sets[0].default_format_index, None);
}

#[test]
fn formats_moxel_sparse_header_footer_ref_uses_non_identity_source_map() {
    let source_map = MoxelSourceFormatMap::try_new(3, &[3, 1, 2], &[2, 3, 1]).unwrap();
    let mut column_sets = vec![MoxelColumnSet {
        id: None,
        default_format_index: None,
        raw_default_format_index: 0,
        size: 1,
        columns: Vec::new(),
    }];

    // Source slot 2 is internal slot 3 in this sparse palette.  It must be
    // converted before the final output-format map is applied by the writer.
    let index = resolve_sparse_moxel_column_set_default_format_index(
        &mut column_sets,
        1,
        &[MoxelFormat::default(), MoxelFormat::default()],
        Some(2),
        Some(&source_map),
        true,
    );
    assert_eq!(index, Some(3));
}

#[test]
fn formats_moxel_sparse_body_refs_skip_reserved_source_slots() {
    let mut rows = vec![MoxelRow {
        index: 0,
        index_to: None,
        format_index: 99,
        source_format_index: Some(4),
        columns_id: None,
        cells: vec![MoxelCell {
            column_index: 0,
            format_index: 99,
            source_format_index: Some(5),
            text: Vec::new(),
            parameter: None,
            detail_parameter: None,
            note: None,
            formatted_text: false,
            picture_parameter: None,
            control: None,
            value: None,
            detail_value: None,
            empty_text: true,
        }],
    }];
    let source_column_format_refs = [10, 11];
    let source_body_offset =
        moxel_sparse_body_source_format_offset(&rows, &source_column_format_refs);

    assert_eq!(source_body_offset, 2);
    remap_moxel_row_and_cell_sparse_internal_format_indices(
        &mut rows,
        &source_column_format_refs,
        2,
        5,
        source_body_offset,
    );

    assert_eq!(rows[0].format_index, 3);
    assert_eq!(rows[0].cells[0].format_index, 4);
}

#[test]
fn formats_moxel_sparse_font_order_skips_reserved_body_formats() {
    assert_eq!(
        moxel_sparse_source_font_format_indices(2, 7, 2),
        Some(vec![5, 6, 7, 3, 4, 1, 2])
    );
    assert_eq!(moxel_sparse_source_font_format_indices(2, 3, 2), None);
}

#[test]
fn formats_moxel_explicit_sparse_column_offset_preserves_internal_order() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 2,
        column_sets: vec![MoxelColumnSet {
            id: None,
            default_format_index: Some(3),
            raw_default_format_index: 0,
            size: 2,
            columns: vec![
                MoxelColumn {
                    index: 0,
                    format_index: 1,
                    source_format_index: Some(4),
                },
                MoxelColumn {
                    index: 1,
                    format_index: 2,
                    source_format_index: Some(3),
                },
            ],
        }],
        column_formats: vec![MoxelFormat::default(), MoxelFormat::default()],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![MoxelFormat::default(), MoxelFormat::default()],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_slots: None,
        header_footer_format_index: Some(3),
        default_format_index: Some(5),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };

    assert_eq!(
        moxel_sparse_source_output_order(&spreadsheet),
        Some(vec![3, 1, 2, 4, 5])
    );
    assert_eq!(
        moxel_output_format_indices(&spreadsheet),
        vec![1, 2, 3, 4, 5]
    );
}

#[test]
fn formats_moxel_sparse_source_output_order_skips_when_explicit_default_format_exists() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 2,
        column_sets: vec![
            MoxelColumnSet {
                id: None,
                default_format_index: None,
                raw_default_format_index: 0,
                size: 2,
                columns: vec![
                    MoxelColumn {
                        index: 0,
                        format_index: 1,
                        source_format_index: None,
                    },
                    MoxelColumn {
                        index: 1,
                        format_index: 2,
                        source_format_index: None,
                    },
                ],
            },
            MoxelColumnSet {
                id: Some("alt".to_string()),
                default_format_index: Some(5),
                raw_default_format_index: 5,
                size: 1,
                columns: vec![MoxelColumn {
                    index: 0,
                    format_index: 3,
                    source_format_index: None,
                }],
            },
        ],
        column_formats: vec![
            MoxelFormat {
                width: Some(10),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(20),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(30),
                ..MoxelFormat::default()
            },
        ],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![
            MoxelFormat {
                width: Some(40),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(50),
                ..MoxelFormat::default()
            },
        ],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_slots: None,
        header_footer_format_index: Some(5),
        default_format_index: Some(5),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };

    assert_eq!(moxel_sparse_source_output_order(&spreadsheet), None);
    assert_eq!(
        moxel_output_format_indices(&spreadsheet),
        vec![1, 2, 3, 4, 5]
    );
}

#[test]
fn formats_moxel_sparse_source_output_order_leads_with_external_shared_default() {
    let spreadsheet = MoxelSpreadsheet {
        language_settings: None,
        template_mode: true,
        step_direction: None,
        column_count: 2,
        column_sets: vec![
            MoxelColumnSet {
                id: None,
                default_format_index: Some(4),
                raw_default_format_index: 0,
                size: 2,
                columns: vec![
                    MoxelColumn {
                        index: 0,
                        format_index: 1,
                        source_format_index: None,
                    },
                    MoxelColumn {
                        index: 1,
                        format_index: 2,
                        source_format_index: None,
                    },
                ],
            },
            MoxelColumnSet {
                id: Some("alt".to_string()),
                default_format_index: Some(4),
                raw_default_format_index: 0,
                size: 1,
                columns: vec![MoxelColumn {
                    index: 0,
                    format_index: 3,
                    source_format_index: None,
                }],
            },
        ],
        column_formats: vec![
            MoxelFormat {
                width: Some(10),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(20),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                width: Some(30),
                ..MoxelFormat::default()
            },
        ],
        extra_formats: BTreeMap::new(),
        default_format_width: None,
        default_format_font: None,
        default_format: MoxelFormat::default(),
        formats: vec![MoxelFormat::default(), MoxelFormat::default()],
        source_formats: Vec::new(),
        rows: Vec::new(),
        vertical_groups: Vec::new(),
        horizontal_groups: Vec::new(),
        merges: Vec::new(),
        horizontal_unmerges: Vec::new(),
        vertical_unmerges: Vec::new(),
        page_breaks: MoxelPageBreaks::default(),
        named_items: Vec::new(),
        areas: Vec::new(),
        internal_sources: Vec::new(),
        first_use_pool: None,
        print_area: None,
        repeat_rows: None,
        group_header_colors: [None, None, None, None],
        print_settings: None,
        lines: Vec::new(),
        unresolved_font_styles: None,
        fonts: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        header_footer_slots: None,
        header_footer_format_index: Some(4),
        default_format_index: Some(5),
        leading_default_format: None,
        source_format_map: None,
        value_types: Vec::new(),
        control_types: Vec::new(),
        mask_refs: Vec::new(),
        base_sheet: None,
        extension_method: None,
        height: 1,
    };

    assert_eq!(
        moxel_sparse_source_output_order(&spreadsheet),
        Some(vec![4, 1, 2, 3, 5])
    );
    assert_eq!(
        moxel_output_format_indices(&spreadsheet),
        vec![4, 1, 2, 3, 5]
    );
}

#[cfg(feature = "research-corpus-tests")]
#[test]
#[ignore = "requires external research corpus"]
fn debug_moxel_card_output_order() {
    let out_dir = std::fs::read_to_string(".tmp_selected_dp_outdir.txt").unwrap();
    let out_dir = out_dir.trim();
    let raw_path = format!(
        "{out_dir}\\ibcmd_rs_dump\\Config_inflated\\018b2a34-2af6-49b1-85a2-d1e7fb95bfe0.0__part0.txt"
    );
    let raw = std::fs::read_to_string(raw_path).unwrap();
    let raw = if raw.trim_start().starts_with("{8,") {
        raw
    } else {
        let body_start = raw.find("{8,").unwrap();
        raw[body_start..].to_string()
    };
    let fields = split_1c_braced_fields(&raw, 0).unwrap();
    let (column_sets, _, _) = parse_moxel_column_sets(&fields);
    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());
    let drawings = parse_moxel_drawings(&fields, &BTreeMap::new());
    let drawing_format_indices = drawings
        .iter()
        .map(|drawing| (drawing.format_index, MoxelFormatRefKind::Drawing))
        .collect::<MoxelFormatRefKinds>();
    let number_format_refs = parse_moxel_number_format_refs(
        &fields,
        moxel_column_format_slots(&column_sets, 0),
        &style_refs,
        &drawing_format_indices,
    );
    let raw_formats = parse_moxel_format_table(
        &fields,
        0,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    )
    .unwrap();
    println!(
        "style_refs={:?} source_refs={:?} source_offset={} first_cols={:?}",
        style_refs,
        moxel_source_column_format_refs(&column_sets),
        moxel_source_column_format_offset(&column_sets),
        column_sets
            .iter()
            .flat_map(|set| set.columns.iter())
            .take(8)
            .map(|column| format!(
                "c{}:f{}:src{:?}",
                column.index, column.format_index, column.source_format_index
            ))
            .collect::<Vec<_>>()
    );
    for (index, format) in raw_formats.iter().take(12).enumerate() {
        println!(
            "rawfmt{} width={:?} height={:?} back={:?} border={:?} text={:?} fill={:?} indent={:?} font={:?} valign={:?}",
            index + 1,
            format.width,
            format.height,
            format.back_color,
            format.border_color,
            format.text_color,
            format.fill_type,
            format.indent,
            format.font,
            format.vertical_alignment
        );
    }
    let spreadsheet = parse_moxel_spreadsheet_text(&raw, &BTreeMap::new()).unwrap();
    println!(
        "column_formats={} formats={} drawings={} output_first60={:?}",
        spreadsheet.column_formats.len(),
        spreadsheet.formats.len(),
        spreadsheet.drawings.len(),
        &moxel_output_format_indices(&spreadsheet)
            [..60.min(moxel_output_format_indices(&spreadsheet).len())]
    );
    for drawing in &spreadsheet.drawings {
        let (picture_index, picture_size) = match &drawing.kind {
            MoxelDrawingKind::Picture {
                picture_index,
                picture_size,
            } => (picture_index.to_string(), *picture_size),
            MoxelDrawingKind::Shape(kind) => ("-".to_string(), *kind),
            MoxelDrawingKind::Chart(_) => ("-".to_string(), "Chart"),
            MoxelDrawingKind::GanttChart(_) => ("-".to_string(), "GanttChart"),
        };
        println!(
            "drawing id={} fmt={} pic={} size={} begin=({}, {}) end=({}, {})",
            drawing.id,
            drawing.format_index,
            picture_index,
            picture_size,
            drawing.begin_column,
            drawing.begin_column_offset,
            drawing.end_column,
            drawing.end_column_offset
        );
    }
    for row in spreadsheet.rows.iter().take(12) {
        println!(
            "row {} fmt={} cells={}",
            row.index,
            row.format_index,
            row.cells
                .iter()
                .take(4)
                .map(|cell| format!("c{}:f{}", cell.column_index, cell.format_index))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
}

#[cfg(feature = "research-corpus-tests")]
#[test]
#[ignore = "requires external research corpus"]
fn debug_moxel_bank_transfer_style_slots() {
    let out_dir = std::fs::read_to_string(".tmp_selected_dp_outdir.txt").unwrap();
    let out_dir = out_dir.trim();
    let raw_path = format!(
        "{out_dir}\\ibcmd_rs_dump\\Config_inflated\\ee72017c-cb7a-44ab-b20c-39214975ce60.0__part0.txt"
    );
    let raw = std::fs::read_to_string(raw_path).unwrap();
    let raw = if raw.trim_start().starts_with("{8,") {
        raw
    } else {
        let body_start = raw.find("{8,").unwrap();
        raw[body_start..].to_string()
    };
    let fields = split_1c_braced_fields(&raw, 0).unwrap();
    let (column_sets, _, _) = parse_moxel_column_sets(&fields);
    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());
    let drawings = parse_moxel_drawings(&fields, &BTreeMap::new());
    let drawing_format_indices = drawings
        .iter()
        .map(|drawing| (drawing.format_index, MoxelFormatRefKind::Drawing))
        .collect::<MoxelFormatRefKinds>();
    let number_format_refs = parse_moxel_number_format_refs(
        &fields,
        moxel_column_format_slots(&column_sets, 0),
        &style_refs,
        &drawing_format_indices,
    );
    let raw_formats = parse_moxel_format_table(
        &fields,
        0,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    )
    .unwrap();
    let mut raw_format_fields = Vec::new();
    for index in 0..fields.len() {
        let Some(count) = fields
            .get(index)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        if count == raw_formats.len() && index + count < fields.len() {
            raw_format_fields = fields[index + 1..=index + count].to_vec();
            break;
        }
    }
    println!(
        "style_refs={:?}",
        style_refs
            .iter()
            .enumerate()
            .map(|(index, value)| (index, value.as_deref()))
            .collect::<Vec<_>>()
    );
    let used_line_indexes = moxel_used_line_indexes(&raw_formats);
    let raw_lines = fields
        .iter()
        .filter_map(|field| parse_moxel_line(field))
        .map(|line| (line.style, line.line_type, line.width))
        .collect::<Vec<_>>();
    let lines = parse_moxel_lines(&fields, &raw_formats, true);
    println!("used_line_indexes={used_line_indexes:?}");
    println!("raw_lines={raw_lines:?}");
    println!(
        "lines={:?}",
        lines
            .iter()
            .map(|line| (line.style, line.line_type, line.width))
            .collect::<Vec<_>>()
    );
    for (index, format) in raw_formats.iter().enumerate().skip(20).take(45) {
        let format_field = raw_format_fields.get(index).copied().unwrap_or("{0}");
        let format_fields = split_1c_braced_fields(format_field, 0).unwrap();
        let flags = format_fields[0].trim().parse::<u64>().unwrap();
        let values = moxel_format_values(flags, &format_fields).unwrap();
        println!(
            "rawfmt{} i5={:?} i10={:?} i11={:?} back={:?} border={:?} text={:?}",
            index + 1,
            parse_moxel_format_usize(&values, 5),
            parse_moxel_format_usize(&values, 10),
            parse_moxel_format_usize(&values, 11),
            format.back_color,
            format.border_color,
            format.text_color,
        );
    }
    for (index, format) in raw_formats.iter().enumerate().skip(129).take(25) {
        let format_field = raw_format_fields.get(index).copied().unwrap_or("{0}");
        let format_fields = split_1c_braced_fields(format_field, 0).unwrap();
        let flags = format_fields[0].trim().parse::<u64>().unwrap();
        let values = moxel_format_values(flags, &format_fields).unwrap();
        println!(
            "rawfmt{} i5={:?} i10={:?} i11={:?} back={:?} border={:?} text={:?} fill={:?} font={:?} valign={:?}",
            index + 1,
            parse_moxel_format_usize(&values, 5),
            parse_moxel_format_usize(&values, 10),
            parse_moxel_format_usize(&values, 11),
            format.back_color,
            format.border_color,
            format.text_color,
            format.fill_type,
            format.font,
            format.vertical_alignment
        );
    }
}

#[cfg(feature = "research-corpus-tests")]
#[test]
#[ignore = "requires external research corpus"]
fn debug_moxel_bank_purchase_style_slots() {
    let out_dir = std::fs::read_to_string(".tmp_selected_dp_outdir.txt").unwrap();
    let out_dir = out_dir.trim();
    let raw_path = format!(
        "{out_dir}\\ibcmd_rs_dump\\Config_inflated\\52b9e8af-f063-45c8-9e62-e2443b30966b.0__part0.txt"
    );
    let raw = std::fs::read_to_string(raw_path).unwrap();
    let raw = if raw.trim_start().starts_with("{8,") {
        raw
    } else {
        let body_start = raw.find("{8,").unwrap();
        raw[body_start..].to_string()
    };
    let fields = split_1c_braced_fields(&raw, 0).unwrap();
    let (column_sets, _, _) = parse_moxel_column_sets(&fields);
    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());
    let drawings = parse_moxel_drawings(&fields, &BTreeMap::new());
    let drawing_format_indices = drawings
        .iter()
        .map(|drawing| (drawing.format_index, MoxelFormatRefKind::Drawing))
        .collect::<MoxelFormatRefKinds>();
    let number_format_refs = parse_moxel_number_format_refs(
        &fields,
        moxel_column_format_slots(&column_sets, 0),
        &style_refs,
        &drawing_format_indices,
    );
    let raw_formats = parse_moxel_format_table(
        &fields,
        0,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    )
    .unwrap();
    let mut raw_format_fields = Vec::new();
    for index in 0..fields.len() {
        let Some(count) = fields
            .get(index)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        if count == raw_formats.len() && index + count < fields.len() {
            raw_format_fields = fields[index + 1..=index + count].to_vec();
            break;
        }
    }
    println!(
        "style_refs={:?}",
        style_refs
            .iter()
            .enumerate()
            .map(|(index, value)| (index, value.as_deref()))
            .collect::<Vec<_>>()
    );
    let used_line_indexes = moxel_used_line_indexes(&raw_formats);
    let raw_lines = fields
        .iter()
        .filter_map(|field| parse_moxel_line(field))
        .map(|line| (line.style, line.line_type, line.width))
        .collect::<Vec<_>>();
    let lines = parse_moxel_lines(&fields, &raw_formats, true);
    println!("used_line_indexes={used_line_indexes:?}");
    println!("raw_lines={raw_lines:?}");
    println!(
        "lines={:?}",
        lines
            .iter()
            .map(|line| (line.style, line.line_type, line.width))
            .collect::<Vec<_>>()
    );
    for (index, format) in raw_formats.iter().enumerate().skip(20).take(45) {
        let format_field = raw_format_fields.get(index).copied().unwrap_or("{0}");
        let format_fields = split_1c_braced_fields(format_field, 0).unwrap();
        let flags = format_fields[0].trim().parse::<u64>().unwrap();
        let values = moxel_format_values(flags, &format_fields).unwrap();
        println!(
            "rawfmt{} i5={:?} i10={:?} i11={:?} back={:?} border={:?} text={:?}",
            index + 1,
            parse_moxel_format_usize(&values, 5),
            parse_moxel_format_usize(&values, 10),
            parse_moxel_format_usize(&values, 11),
            format.back_color,
            format.border_color,
            format.text_color,
        );
    }
    for (index, format) in raw_formats.iter().enumerate().skip(95).take(40) {
        let format_field = raw_format_fields.get(index).copied().unwrap_or("{0}");
        let format_fields = split_1c_braced_fields(format_field, 0).unwrap();
        let flags = format_fields[0].trim().parse::<u64>().unwrap();
        let values = moxel_format_values(flags, &format_fields).unwrap();
        println!(
            "rawfmt{} i5={:?} i10={:?} i11={:?} back={:?} border={:?} text={:?} fill={:?} font={:?} valign={:?}",
            index + 1,
            parse_moxel_format_usize(&values, 5),
            parse_moxel_format_usize(&values, 10),
            parse_moxel_format_usize(&values, 11),
            format.back_color,
            format.border_color,
            format.text_color,
            format.fill_type,
            format.font,
            format.vertical_alignment
        );
    }
}

#[test]
fn debug_moxel_invoice_1096_raw_format_slots() {
    let raw = include_str!("../../../../tests/fixtures/moxel_invoice_1096_raw.txt");
    let fields = split_1c_braced_fields(raw, 0).unwrap();
    let rows = parse_moxel_rows(&fields);
    let (column_sets, _, _) = parse_moxel_column_sets(&fields);
    let style_refs = parse_moxel_style_refs(&fields, &BTreeMap::new());
    let drawings = parse_moxel_drawings(&fields, &BTreeMap::new());
    let drawing_format_indices = drawings
        .iter()
        .map(|drawing| (drawing.format_index, MoxelFormatRefKind::Drawing))
        .collect::<MoxelFormatRefKinds>();
    let default_format = parse_moxel_default_format(&fields, &BTreeMap::new());
    let default_format_width =
        parse_moxel_default_format_width(&fields, moxel_column_format_slots(&column_sets, 0));
    let sparse_source_format_refs = moxel_uses_sparse_source_format_refs(
        &column_sets,
        0,
        &rows,
        &default_format,
        default_format_width,
    );
    let source_refs = moxel_source_column_format_refs(&column_sets);
    let number_format_refs = parse_moxel_number_format_refs(
        &fields,
        moxel_column_format_slots(&column_sets, 0),
        &style_refs,
        &drawing_format_indices,
    );
    let all_formats = parse_moxel_format_table(
        &fields,
        0,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    )
    .unwrap();
    let (column_formats, other_formats) = parse_moxel_formats(
        &fields,
        0,
        sparse_source_format_refs,
        &source_refs,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    );

    println!("source_refs={source_refs:?}");
    for source_ref in &source_refs {
        let format = &all_formats[*source_ref - 1];
        println!(
            "src[{source_ref}] width={:?} font={:?} h={:?} v={:?} tp={:?} fill={:?}",
            format.width,
            format.font,
            format.horizontal_alignment,
            format.vertical_alignment,
            format.text_placement,
            format.fill_type
        );
    }
    for (index, format) in all_formats.iter().enumerate().take(20) {
        println!(
            "all[{}] width={:?} font={:?} h={:?} v={:?} tp={:?} fill={:?}",
            index + 1,
            format.width,
            format.font,
            format.horizontal_alignment,
            format.vertical_alignment,
            format.text_placement,
            format.fill_type
        );
    }
    println!(
        "column_formats_len={} other_formats_len={}",
        column_formats.len(),
        other_formats.len()
    );
    let spreadsheet = parse_moxel_spreadsheet_text(raw, &BTreeMap::new()).unwrap();
    let output_indices = moxel_output_format_indices(&spreadsheet);
    println!(
        "header_footer_format_index={:?} drawing_format_index={:?} output_len={} output_first20={:?}",
        spreadsheet.header_footer_format_index,
        spreadsheet
            .drawings
            .first()
            .map(|drawing| drawing.format_index),
        output_indices.len(),
        &output_indices[..output_indices.len().min(20)]
    );
    println!(
        "output_95_140={:?}",
        output_indices
            .iter()
            .enumerate()
            .filter(|(index, _)| *index >= 94 && *index < 140)
            .map(|(index, format_index)| (index + 1, *format_index))
            .collect::<Vec<_>>()
    );
    for output_pos in 95..=140 {
        if let Some(format_index) = output_indices.get(output_pos - 1).copied() {
            let format = moxel_format_for_index(&spreadsheet, format_index);
            println!(
                "out[{output_pos}] -> internal[{format_index}] width={:?} font={:?} h={:?} v={:?} tp={:?} fill={:?} border={:?} lb={:?} tb={:?} rb={:?} bb={:?} bySel={:?} fmt={:?}",
                format.width,
                format.font,
                format.horizontal_alignment,
                format.vertical_alignment,
                format.text_placement,
                format.fill_type,
                format.border,
                format.left_border,
                format.top_border,
                format.right_border,
                format.bottom_border,
                format.by_selected_columns,
                format
                    .number_format
                    .iter()
                    .map(|value| format!("{}={}", value.lang, value.content))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn formats_moxel_stamp_offer_uses_field_selection_colors() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_stamp_offer_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();
    let matching_formats = spreadsheet
        .formats
        .iter()
        .enumerate()
        .filter(|(_, format)| {
            format.left_border == Some(1)
                && format.top_border == Some(1)
                && format.height == Some(45)
                && format.width == Some(72)
                && format.fill_type == Some("Text")
                && format.pic_index == Some(1)
        })
        .map(|(index, format)| {
            (
                index,
                format.border_color.clone(),
                format.text_color.clone(),
                format.back_color.clone(),
            )
        })
        .collect::<Vec<_>>();

    assert!(
        matching_formats.iter().any(|(_, border, text, _)| {
            border.as_deref() == Some("style:FieldSelectionBackColor")
                && text.as_deref() == Some("style:FieldSelectionBackColor")
        }),
        "{matching_formats:?}"
    );
}

#[test]
fn formats_moxel_stamp_crypto_preserves_native_line_widths() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_stamp_crypto_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let fields = split_1c_braced_fields(&inflated[body_start..], 0).unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let line_widths = spreadsheet
        .lines
        .iter()
        .map(|line| (line.width, line.style))
        .collect::<Vec<_>>();
    let raw_lines = fields
        .iter()
        .filter_map(|field| parse_moxel_line(field))
        .map(|line| (line.width, line.style, line.line_type))
        .collect::<Vec<_>>();
    let used_line_indexes = moxel_used_line_indexes(
        &spreadsheet
            .column_formats
            .iter()
            .chain(spreadsheet.formats.iter())
            .cloned()
            .collect::<Vec<_>>(),
    );

    assert_eq!(
        line_widths,
        vec![(1, "None"), (3, "Solid"), (2, "Solid"), (1, "Solid")],
        "raw_lines={raw_lines:?} used={used_line_indexes:?}"
    );
}

/// Fixture: `tests/fixtures/moxel_hotkeys_line_table_raw.txt`, 1622 bytes,
/// sha256 `0b26cfab7233d0feb9f5235c70f627f5a7f26fe72c6235452d79a47a80cb90b6`.
/// It is the native MOXCEL body of the `ПФ_MXL_ГорячиеКлавиши` template of
/// catalog `ГорячиеКлавиши` in 1С:Управление торговлей 11.5.27.75 (`1cv8.cf`),
/// as produced by this project's compatible-MXL decoder.
///
/// The platform's own export of the same template publishes two cell lines,
/// `width="2" Solid` and `width="1" Solid`, and the document's line table is
/// the only place those widths exist: the count-prefixed root palette holds
/// `{3,3,{-1}}` and `{3,3,{-3}}`, which are style-referencing colours and carry
/// no width at all.
#[test]
fn moxel_line_table_carries_the_widths_the_colour_palette_cannot() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_hotkeys_line_table_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    assert_eq!(
        spreadsheet
            .lines
            .iter()
            .map(|line| (line.width, line.style, line.line_type))
            .collect::<Vec<_>>(),
        vec![
            (2, "Solid", "v8ui:SpreadsheetDocumentCellLineType"),
            (1, "Solid", "v8ui:SpreadsheetDocumentCellLineType"),
        ]
    );

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(xml.contains(
        "\t<line width=\"2\" gap=\"false\">\r\n\t\t<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">Solid</v8ui:style>\r\n\t</line>\r\n\t<line width=\"1\" gap=\"false\">"
    ));
}

/// Fixture: `tests/fixtures/moxel_budget_revenue_admins_raw.txt`, 2131 bytes,
/// sha256 `b236f20ac010f4a908c455b0ede9d39390c833ee016a01296f7806248e5c3b11`.
/// It is the native MOXCEL body of the `МакетАдминистраторыДоходовБюджетов`
/// template of catalog `ГосударственныеКонтракты` in the same configuration.
///
/// MOXCEL stores its three fonts as system-reference, empty face, then Arial;
/// the platform publishes Arial first, because the first written `<format>`
/// references it. The published table is the referenced fonts in
/// first-reference order.
#[test]
fn moxel_font_table_is_published_in_first_reference_order() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_budget_revenue_admins_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    assert_eq!(
        spreadsheet
            .fonts
            .iter()
            .map(|font| (font.ref_name.clone(), font.face_name.clone()))
            .collect::<Vec<_>>(),
        vec![
            (Some("sys:DefaultGUIFont".to_string()), None),
            (None, Some(String::new())),
            (None, Some("Arial".to_string())),
        ]
    );

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    let arial = xml.find("<font faceName=\"Arial\"").unwrap();
    let system = xml.find("ref=\"sys:DefaultGUIFont\"").unwrap();
    let empty_face = xml.find("<font faceName=\"\"").unwrap();
    assert!(arial < system && system < empty_face, "{xml}");
    assert!(xml.contains("\t<format>\r\n\t\t<font>0</font>\r\n\t\t<width>73</width>"));
}

/// Fixture: `tests/fixtures/moxel_document_flow_print_form_raw.txt`, 1201
/// bytes, sha256
/// `f30d3f34e56c398df3e83d0cbfc341dbe263db73f96bfb9ce170b4e99fbfb099`. Native
/// MOXCEL body of the `ПФ_MXL_ПечатнаяФормаДО` template of data processor
/// `ИнтеграцияС1СДокументооборот3` in 1С:Управление торговлей 11.5.27.75
/// (`1cv8.cf`), as produced by this project's compatible-MXL decoder.
///
/// Its declared row count - the scalar directly behind the default column-set
/// record - is 5, while the rows and named areas it carries reach row 17.
/// The platform publishes the declared value.
#[test]
fn moxel_sheet_height_is_the_declared_row_count() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_document_flow_print_form_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(xml.contains("\t<height>5</height>\r\n"), "{xml}");
    assert!(xml.contains("\t<vgRows>5</vgRows>\r\n"), "{xml}");
}

/// Fixture: `tests/fixtures/moxel_counterparty_check_errors_raw.txt`, 2723
/// bytes, sha256
/// `e8f15a0788c7e35a87f67d080f06412a11b8f7d37275a8c19429251f85d5328b`. Native
/// MOXCEL body of the `ОшибкиПроверкиКонтрагента` template of data processor
/// `ПроверкаКонтрагента` in the same configuration.
///
/// Both of its drawings show picture 1, and their record ids are 1 and 3. The
/// published `<zOrder>` is 1 and 2 - the sequence position, not the picture
/// index and not the id.
#[test]
fn moxel_drawing_z_order_is_the_sequence_position() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_counterparty_check_errors_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains(
            "\t\t<zOrder>1</zOrder>\r\n\t\t<pictureIndex>1</pictureIndex>\r\n\t</drawing>\r\n"
        ),
        "{xml}"
    );
    assert!(
        xml.contains(
            "\t\t<zOrder>2</zOrder>\r\n\t\t<pictureIndex>1</pictureIndex>\r\n\t</drawing>\r\n"
        ),
        "{xml}"
    );
    assert!(xml.contains("\t\t<id>3</id>\r\n"), "{xml}");
}

/// Fixture: `tests/fixtures/moxel_dss_account_connection_raw.txt`, 3083 bytes,
/// sha256 `0dcb78cdc4979a40e5bd1a5caf54e430b9e71732c72f0c2832ddf63c41424abd`.
/// Native MOXCEL body of the `ПодключениеУчетнойЗаписиDSS` template of data
/// processor `УправлениеПодключениемDSS` in the same configuration.
///
/// Its line table declares style 1 against the cell-line kind and style 3
/// against the drawing-line kind. The two `v8ui` enumerations do not share an
/// ordering: 3 is `Double` for a cell line and `Dotted` for a drawing line.
#[test]
fn moxel_drawing_line_style_uses_its_own_enumeration() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_dss_account_connection_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains(
            "<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentDrawingLineType\">Dotted</v8ui:style>"
        ),
        "{xml}"
    );
    assert!(
        xml.contains(
            "<v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">Solid</v8ui:style>"
        ),
        "{xml}"
    );
    assert!(!xml.contains("Double"), "{xml}");
}

/// Evidence (native ERP УХ 3.2.12.6): real regulated-report templates name
/// cell ranges by the hundreds -- `Documents/
/// ЗаявлениеВФССОВозмещенииВыплатРодителямДетейИнвалидов/Templates/
/// ЗаявлениеВФССДополнительныеДниОтпуска_2017` declares 700 -- and a
/// formerly hardcoded `count > 512` cap dropped the *entire* `<namedItem>`
/// list, not merely the members past the 512th, on any document that
/// exceeded it: the fixed-arity-cap-instead-of-declared-count defect class
/// this project has hit before elsewhere. The arity check right beside it
/// (`fields.len() == count * 2 + 1`) is already a complete, self-validating
/// structural guard, so the cap added nothing but a ceiling.
#[test]
fn moxel_named_item_list_is_not_capped_at_512_entries() {
    let n = 513usize;
    let mut text = format!("{{{n}");
    for i in 0..n {
        text.push_str(&format!(",\"Item{i}\",{{1,{{3,{i},{i},{i},{i}}}}}"));
    }
    text.push('}');

    let items = parse_moxel_named_item_list(&text).expect("must parse past the old 512 cap");
    assert_eq!(items.len(), n);
    match items.last().unwrap() {
        MoxelNamedItem::Cells(area) => assert_eq!(area.name, format!("Item{}", n - 1)),
        MoxelNamedItem::Drawing { .. } => panic!("expected a cell area"),
    }
}

/// Fixture: `tests/fixtures/moxel_sales_plan_norm_file_load_raw.txt`, 1985
/// bytes, sha256
/// `00d7b6f37dd4d8a8410aa1f59f7a10f5ae91aa11b5622110cf52ba0bfd49d05f`. Native
/// MOXCEL body of the `ЗагрузкаИзФайла` template of document
/// `НормативРаспределенияПлановПродажПоКатегориям` in the same configuration.
///
/// Two independent shapes the previous readings mis-modelled meet here:
///
/// * the palette-override container is `{2,2,{3,3,{-28}},3,{3,3,{-25}}}` - a
///   count of two `(slot, style-ref)` pairs. The old reading demanded a
///   leading `1` or a leading `3,2`, so both overrides were dropped and the
///   raw colours behind slots 2 and 3 were published instead;
/// * `<mask>` is a localized value taken from the document's own mask table
///   (`1, {1,1,{"ru","13"}}`), not an enumeration.
#[test]
fn moxel_style_overrides_and_mask_come_from_their_own_tables() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_sales_plan_norm_file_load_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains("\t\t<borderColor>style:ReportLineColor</borderColor>\r\n"),
        "{xml}"
    );
    assert!(
        xml.contains("\t\t<backColor>style:ReportHeaderBackColor</backColor>\r\n"),
        "{xml}"
    );
    assert!(
        xml.contains(
            "\t\t<mask>\r\n\t\t\t<v8:item>\r\n\t\t\t\t<v8:lang>ru</v8:lang>\r\n\
             \t\t\t\t<v8:content>13</v8:content>\r\n\t\t\t</v8:item>\r\n\t\t</mask>\r\n"
        ),
        "{xml}"
    );
}

/// Fixture: `tests/fixtures/moxel_delivery_extra_services_raw.txt`, 5754
/// bytes, sha256
/// `4d2f9ebe64d481a1100749e2bca75ed8699f3e915090184d3a33e8fc8d5c48fd`. Native
/// MOXCEL body of the `ДополнительныеУслуги` template of data processor
/// `СервисДоставки` in the same configuration.
///
/// Format members 22, 23 and 25 were unsupported bits, so every
/// `<containsValue>`, `<valueType>` and `<controlType>` of this document was
/// dropped. Member 22 is the flag itself, 23 indexes the document's
/// `{"Pattern", …}` type table and 25 indexes its control-type UUID table; the
/// platform writes the first two between `<markNegatives>` and `<format>` and
/// the third between `<format>` and `<hyperLink>`.
#[test]
fn moxel_value_and_control_types_come_from_their_document_tables() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_delivery_extra_services_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains(
            "\t\t<containsValue>true</containsValue>\r\n\t\t<valueType>\r\n\
             \t\t\t<v8:Type>xs:boolean</v8:Type>\r\n\t\t</valueType>\r\n"
        ),
        "{xml}"
    );
    assert!(
        xml.contains(
            "\t\t<valueType>\r\n\t\t\t<v8:Type>xs:string</v8:Type>\r\n\
             \t\t\t<v8:StringQualifiers>\r\n\t\t\t\t<v8:Length>0</v8:Length>\r\n\
             \t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\r\n\
             \t\t\t</v8:StringQualifiers>\r\n\t\t</valueType>\r\n"
        ),
        "{xml}"
    );
    assert!(
        xml.contains("\t\t<controlType>35af3d93-d7c7-4a2e-a8eb-bac87a1a3f26</controlType>\r\n"),
        "{xml}"
    );
    assert!(
        xml.contains("\t\t<controlType>381ed624-9217-4e63-85db-c4c3cb87daae</controlType>\r\n"),
        "{xml}"
    );
}

/// The value-type table's compact descriptors decode to the qualifier sets the
/// platform publishes, and a shape outside the evidenced grammar is refused
/// rather than guessed.
#[test]
fn moxel_value_type_descriptors_decode_by_their_pattern() {
    // The generated-type index, keyed by the `GeneratedType/TypeId` a `{"#"}`
    // descriptor actually stores. The metadata-object index this test used to
    // pass is keyed by the document's own uuid (`d45c60f7-...`) and can never
    // answer such a descriptor, so the mapping it asserted never fired outside
    // the test.
    let object_refs = BTreeMap::from([(
        "fcd1e4a9-753c-4260-96ee-6b847c186dc5".to_string(),
        "DocumentRef.РаспределениеНДС".to_string(),
    )]);

    let cases = [
        ("{\"Pattern\",{\"B\"}}", "<v8:Type>xs:boolean</v8:Type>"),
        ("{\"Pattern\",{\"S\",3,0}}", "<v8:AllowedLength>Fixed<"),
        (
            "{\"Pattern\",{\"N\",19,6,1}}",
            "<v8:AllowedSign>Nonnegative<",
        ),
        ("{\"Pattern\",{\"D\",\"D\"}}", "<v8:DateFractions>Date<"),
        ("{\"Pattern\",{\"D\"}}", "<v8:DateFractions>DateTime<"),
        (
            "{\"Pattern\",{\"#\",e61ef7b8-f3e1-4f4b-8ac7-676e90524997}}",
            "d4p1:CatalogRef</v8:TypeSet>",
        ),
        (
            "{\"Pattern\",{\"#\",fcd1e4a9-753c-4260-96ee-6b847c186dc5}}",
            "d4p1:DocumentRef.РаспределениеНДС</v8:Type>",
        ),
        (
            "{\"Pattern\",{\"#\",48fa9d68-ae46-4d76-988a-88927f7a0ca6}}",
            "<v8:TypeId>48fa9d68-ae46-4d76-988a-88927f7a0ca6</v8:TypeId>",
        ),
        // `Documents/ЛистКассовойКниги/Templates/ПФ_MXL_ЛистКассовойКниги` is
        // the corpus's only descriptor with no payload, and it is the document
        // that publishes `<valueType/>` - ten times, once per format naming it.
        ("{\"Pattern\"}", "\t\t<valueType/>\r\n"),
    ];
    for (descriptor, expected) in cases {
        let value_type = parse_moxel_value_type(descriptor, &object_refs)
            .unwrap_or_else(|| panic!("{descriptor} should decode"));
        let mut xml = String::new();
        push_moxel_value_type_xml(&mut xml, &value_type);
        assert!(xml.contains(expected), "{descriptor} -> {xml}");
    }

    // An unknown sign, an unknown length flag, an unknown kind and a member
    // count the pattern does not account for are all refusals.
    for descriptor in [
        "{\"Pattern\",{\"N\",19,6,2}}",
        "{\"Pattern\",{\"S\",3,2}}",
        "{\"Pattern\",{\"X\"}}",
        "{\"Pattern\",{\"S\",3}}",
    ] {
        assert!(
            parse_moxel_value_type(descriptor, &object_refs).is_none(),
            "{descriptor}"
        );
    }
}

/// Fixture: `tests/fixtures/moxel_marketplace_accounts_font_mask_raw.txt`,
/// 1461 bytes, sha256
/// `e86f8cc9a503a765ca0cdbf32cc2b5ad4ed0edc2c36f2480c16126bc1832096e`. It is the
/// native MOXCEL body of the `ПростойШаблон` template of catalog
/// `УчетныеЗаписиМаркетплейсов` in 1С:Управление торговлей 11.5.27.75
/// (`1cv8.cf`), as produced by this project's compatible-MXL decoder.
///
/// The two style-item descriptors are `{7,2,0,{-31},1,100}` and
/// `{7,2,63,{-20},80,700,0,0,0,"Arial",1,100}`. Field 2 is a member mask: mask 0
/// carries nothing, mask 63 carries the face name, height, weight, italic,
/// underline and strikeout, and the members follow in slot order, which puts
/// the face name after the four flags. The platform publishes exactly the
/// members the mask names.
#[test]
fn moxel_font_members_follow_the_descriptor_mask() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_marketplace_accounts_font_mask_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();

    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains("\t<font ref=\"style:NormalTextFont\" kind=\"StyleItem\"/>\r\n"),
        "{xml}"
    );
    assert!(
        xml.contains(
            "\t<font ref=\"style:TextFont\" faceName=\"Arial\" height=\"8\" bold=\"true\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"StyleItem\"/>\r\n"
        ),
        "{xml}"
    );
}

/// A style item the configuration defines is named by uuid rather than by a
/// predefined index, and the mask still decides which members are written.
#[test]
fn moxel_font_resolves_a_configuration_style_item_by_uuid() {
    let object_refs = BTreeMap::from([(
        "fa2a9ef2-00a1-44f4-a82c-6c7288dd62dc".to_string(),
        "StyleItem.ВажнаяНадписьШрифт".to_string(),
    )]);

    let plain = parse_moxel_font(
        "{7,2,0,{0,fa2a9ef2-00a1-44f4-a82c-6c7288dd62dc},1,100}",
        &object_refs,
    )
    .unwrap();
    assert_eq!(plain.ref_name.as_deref(), Some("style:ВажнаяНадписьШрифт"));
    assert_eq!(plain.bold, None);

    let weighted = parse_moxel_font(
        "{7,2,4,{0,fa2a9ef2-00a1-44f4-a82c-6c7288dd62dc},400,1,100}",
        &object_refs,
    )
    .unwrap();
    assert_eq!(weighted.bold, Some(false));
    assert_eq!(weighted.italic, None);

    // An unresolvable uuid, an unknown mask bit and a member count the mask
    // does not account for are all refused rather than guessed.
    assert!(
        parse_moxel_font(
            "{7,2,0,{0,fa2a9ef2-00a1-44f4-a82c-6c7288dd62dc},1,100}",
            &BTreeMap::new()
        )
        .is_none()
    );
    assert!(parse_moxel_font("{7,2,64,{-20},0,1,100}", &object_refs).is_none());
    assert!(parse_moxel_font("{7,2,4,{-20},400,0,1,100}", &object_refs).is_none());
}

/// Fixture: `tests/fixtures/moxel_edo_notice_default_format_raw.txt`,
/// 3536 bytes, sha256
/// `47a3d3e5ac6b80ca6d3a6cc5da6ea182ee64347554c8160042c7763e18f474d7`. It is the
/// native MOXCEL body of the `ШаблонУведомленияОбИспользованииПЭП_УНЭП_ru`
/// template of data processor `НастройкиВнутреннегоЭДО` in the same
/// configuration.
///
/// Root field 4 is `{129,0,72}`: 129 is the format member mask for the font
/// slot and the width slot, so the record carries font 0 as well as width 72.
/// The platform writes both members when it materializes this default format as
/// the document's trailing `<format>`.
#[test]
fn moxel_default_format_publishes_the_font_beside_its_width() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_edo_notice_default_format_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let fields = split_1c_braced_fields(&inflated[body_start..], 0).unwrap();
    assert_eq!(
        parse_moxel_leading_default_format_record(fields[4]),
        Some((72, 0))
    );
    // The 161 shape names the border colour between the two members.
    assert_eq!(
        parse_moxel_leading_default_format_record("{161,0,0,72}"),
        Some((72, 0))
    );

    let spreadsheet =
        parse_moxel_spreadsheet_text(&inflated[body_start..], &BTreeMap::new()).unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    assert!(
        xml.contains("\t<format>\r\n\t\t<font>0</font>\r\n\t\t<width>72</width>\r\n\t</format>"),
        "{xml}"
    );
}

/// Fixture: `tests/fixtures/moxel_route_sheet_headers_raw.txt`, 11079 bytes,
/// sha256
/// `b7a5679694ee3153a8fa78f578596a8f56703ff3795388ec477e46bd0139a285`. It is the
/// native MOXCEL body of the `ПФ_MXL_МаршрутныйЛист` template of document
/// `Рейс` in 1С:Управление торговлей 11.5.27.75 (`1cv8.cf`), as produced by this
/// project's compatible-MXL decoder.
///
/// Top-level fields 7 through 12 are the header/footer block. This document
/// carries `{16,0,{1,0},0}` in all six, and the platform publishes all six
/// elements as `<f>0</f>` plus an empty `<tl/>`. The fourth field of the record
/// is the only thing that separates `<tl>` from `<tfl>`: `0` closes a four-field
/// record and publishes `tl`, `1` opens a fifth field and publishes `tfl`. Over
/// all 683 spreadsheet documents of this configuration the block decodes for
/// every document and the grammar reproduces all 522 published records.
#[test]
fn moxel_header_footer_block_publishes_the_plain_text_child() {
    let inflated = include_str!("../../../../tests/fixtures/moxel_route_sheet_headers_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let body = &inflated[body_start..];
    let fields = split_1c_braced_fields(body, 0).unwrap();
    assert_eq!(&fields[7..13], ["{16,0,\r\n{1,0},0}"; 6]);

    let slots = parse_moxel_header_footer_slots(&fields).unwrap();
    assert_eq!(slots.len(), 6);
    for slot in &slots {
        let record = slot.as_ref().expect("all six slots are published");
        assert_eq!(record.source_format_ref, 0);
        assert!(record.text_kind == MoxelHeaderFooterText::Plain);
        assert!(record.text.is_empty());
    }

    let spreadsheet = parse_moxel_spreadsheet_text(body, &BTreeMap::new()).unwrap();
    let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();
    for tag in [
        "leftHeader",
        "centerHeader",
        "rightHeader",
        "leftFooter",
        "centerFooter",
        "rightFooter",
    ] {
        assert!(
            xml.contains(&format!(
                "\t<{tag}>\r\n\t\t<f>0</f>\r\n\t\t<tl/>\r\n\t</{tag}>\r\n"
            )),
            "{tag} -> {xml}"
        );
    }
    // The six elements are published in this order and nowhere else.
    let published = xml.find("<leftHeader>").unwrap();
    assert!(published < xml.find("<centerHeader>").unwrap());
    assert!(xml.find("<rightHeader>").unwrap() < xml.find("<leftFooter>").unwrap());
    assert!(xml.find("<centerFooter>").unwrap() < xml.find("<rightFooter>").unwrap());
    assert!(xml.find("<rightFooter>").unwrap() < xml.find("<templateMode>").unwrap());
    assert!(!xml.contains("<tfl"));
}

/// Fixture: `tests/fixtures/moxel_torg29_left_only_headers_raw.txt`, 11578
/// bytes, sha256
/// `9cc144b892fd63476473920a07b3cb7d73ca4ae3104c5a823f38a4a819bb0a24`. It is the
/// native MOXCEL body of the `Макет` template of report `ТоварныйОтчетТОРГ29` in
/// the same configuration.
///
/// The block carries a live record in slots 0 and 1 and `{0,0}` in the other
/// four, and the platform publishes exactly `leftHeader` and `leftFooter`. That
/// is what pins the block layout: the six slots interleave the two families as
/// (left header, left footer, centre header, centre footer, right header, right
/// footer), and an element is published exactly when its record is not `{0,0}`.
/// Across all 683 spreadsheet documents that predicate agrees with the published
/// set in every one of the 4098 slots. The 24 documents of this shape all
/// publish the left pair and never a centre or right element.
#[test]
fn moxel_header_footer_block_omits_the_empty_records() {
    let inflated =
        include_str!("../../../../tests/fixtures/moxel_torg29_left_only_headers_raw.txt");
    let body_start = inflated.find("{8,").unwrap();
    let fields = split_1c_braced_fields(&inflated[body_start..], 0).unwrap();
    assert_eq!(
        &fields[7..13],
        ["{0,1}", "{0,1}", "{0,0}", "{0,0}", "{0,0}", "{0,0}"]
    );

    let slots = parse_moxel_header_footer_slots(&fields).unwrap();
    // Publication order is leftHeader, centerHeader, rightHeader, leftFooter,
    // centerFooter, rightFooter; block slots 0 and 1 land on the first and the
    // fourth of those.
    let live = slots
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| slot.as_ref().map(|record| (index, record)))
        .collect::<Vec<_>>();
    assert_eq!(live.len(), 2);
    assert_eq!(live[0].0, 0);
    assert_eq!(live[1].0, 3);
    for (_index, record) in &live {
        assert_eq!(record.source_format_ref, 1);
        assert!(record.text_kind == MoxelHeaderFooterText::Absent);
        assert!(record.text.is_empty());
    }
    // Six equal `{0,ref}` records, and only those, are the uniform shared shape.
    assert_eq!(parse_moxel_uniform_header_footer_format_ref(&fields), None);
    assert_eq!(
        parse_moxel_uniform_header_footer_format_ref(&[
            "8", "1", "12", "{0}", "{0}", "{0}", "0", "{0,4}", "{0,4}", "{0,4}", "{0,4}", "{0,4}",
            "{0,4}",
        ]),
        Some(4)
    );
}

/// A `{16,ref,text}` record without the trailing flag publishes `tl`, as the
/// flag-0 record does. ЗУП 3.1.18 stores the six records of
/// `DataProcessors/ДокументооборотСКонтролирующимиОрганами/Templates/БланкПечатиДИВ`
/// this way (`{16,1,{1,0}}` ... `{16,2,{1,1,{"ru","Сформировано [&Дата] [&Время]"}}}`),
/// and 8.3.27.2214 writes all six elements with a `<tl>` child; 32 templates of
/// that configuration carry the shape.
#[test]
fn moxel_header_footer_record_without_a_flag_reads_as_plain_text() {
    let mut fields = vec!["8", "1", "9", "{0}", "{0}", "{0}", "0"];
    let empty = "{16,1,\r\n{1,0}\r\n}";
    let text = "{16,2,\r\n{1,1,\r\n{\"ru\",\"Сформировано [&Дата] [&Время]\"}\r\n}\r\n}";
    fields.extend([empty, empty, empty, empty, empty, text]);
    let slots = parse_moxel_header_footer_slots(&fields).expect("the block decodes");
    let header = slots[0].as_ref().unwrap();
    assert_eq!(header.source_format_ref, 1);
    assert!(header.text_kind == MoxelHeaderFooterText::Plain);
    assert!(header.text.is_empty());
    let footer = slots[5].as_ref().unwrap();
    assert_eq!(footer.source_format_ref, 2);
    assert!(footer.text_kind == MoxelHeaderFooterText::Plain);
    assert_eq!(footer.text[0].content, "Сформировано [&Дата] [&Время]");
}

/// The header/footer record grammar, on the record shapes the platform writes.
///
/// Every one of the 522 records published by the 87 header/footer-carrying
/// documents of 1С:Управление торговлей 11.5.27.75 has one of these shapes, and
/// every shape below is taken verbatim from that configuration. `{16,...}` with
/// a flag or an arity the grammar does not account for is refused rather than
/// read as one of the two known spellings.
#[test]
fn moxel_header_footer_records_decode_by_their_own_grammar() {
    let block = |record: &str| {
        let mut fields = vec!["8", "1", "12", "{0}", "{0}", "{0}", "0"];
        for _ in 0..6 {
            fields.push(record);
        }
        parse_moxel_header_footer_slots(&fields)
    };

    // `{0,0}` publishes nothing at all, so the whole block is absent.
    assert!(block("{0,0}").is_none());

    // A bare reference has no text child.
    let refs = block("{0,2}").unwrap();
    let record = refs[0].as_ref().unwrap();
    assert_eq!(record.source_format_ref, 2);
    assert!(record.text_kind == MoxelHeaderFooterText::Absent);

    // Flag 0 with four fields publishes `tl`; flag 1 with five publishes `tfl`.
    let plain =
        block("{16,1,\n{1,1,\n{\"ru\",\"[ВерхнийКолонтитул]    Страница #P\"}\n},0}").unwrap();
    let plain = plain[0].as_ref().unwrap();
    assert_eq!(plain.source_format_ref, 1);
    assert!(plain.text_kind == MoxelHeaderFooterText::Plain);
    assert_eq!(plain.text.len(), 1);
    assert_eq!(plain.text[0].lang, "ru");
    assert_eq!(plain.text[0].content, "[ВерхнийКолонтитул]    Страница #P");

    let formatted = block(
        "{16,2,\n{1,1,\n{\"ru\",\"[НижнийКолонтитул]\"}\n},1,\n{1,\n{1,1,\n{\"ru\",\"[НижнийКолонтитул]\"}\n},1}\n}",
    )
    .unwrap();
    let formatted = formatted[0].as_ref().unwrap();
    assert!(formatted.text_kind == MoxelHeaderFooterText::Formatted);
    assert_eq!(formatted.text.len(), 1);
    assert_eq!(formatted.text[0].content, "[НижнийКолонтитул]");

    // An empty text table keeps the child but publishes it empty.
    let empty_formatted = block("{16,0,\n{1,0},1,\n{1,\n{1,0},1}\n}").unwrap();
    assert!(empty_formatted[0].as_ref().unwrap().text_kind == MoxelHeaderFooterText::Formatted);

    // Refusals: an unknown tag, a flag that contradicts the arity, a `{0,...}`
    // record of the wrong arity, and a text table that is not a localized list.
    for refused in [
        "{17,0,\n{1,0},0}",
        "{16,0,\n{1,0},1}",
        "{16,0,\n{1,0},0,\n{1,\n{1,0},1}\n}",
        "{0,1,0}",
        "{16,0,\n{2,0},0}",
    ] {
        assert!(block(refused).is_none(), "{refused}");
    }
}

#[test]
fn moxel_line_table_refuses_an_unknown_line_descriptor() {
    let cell = "f527dc88-1d39-40b3-bcbb-d98b690ead68";
    let known = format!("{{1,1,{{4,0,{{0}},1,2,0,{cell},0}},0}}");
    let fields = ["8", "1", "12", "{0}", "{0}", known.as_str()];
    assert_eq!(
        parse_moxel_line_table(&fields),
        Some(vec![MoxelLine {
            gap: false,
            style: "Solid",
            line_type: "v8ui:SpreadsheetDocumentCellLineType",
            width: 2,
        }])
    );

    for refused in [
        format!("{{1,1,{{4,0,{{0}},99,2,0,{cell},0}},0}}"),
        "{1,1,{4,0,{0},1,2,0,00000000-0000-0000-0000-000000000000,0},0}".to_string(),
        format!("{{2,1,{{4,0,{{0}},1,2,0,{cell},0}},0}}"),
    ] {
        let fields = ["8", "1", "12", "{0}", "{0}", refused.as_str()];
        assert_eq!(parse_moxel_line_table(&fields), None, "{refused}");
    }
}

#[test]
fn writes_xdto_package_body_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{1,\r\n{{3,\r\n{{1,0,{uuid}}},\"Exchange\",{{1,\"en\",\"Exchange\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"http://example.com/exchange\"}},0}}"
            )
            .as_bytes(),
        );
    let package = b"\xef\xbb\xbf<package xmlns=\"http://v8.1c.ru/8.1/xdto\"/>";
    let body = deflate_for_test(package);
    let rows = vec![
        ConfigRow {
            file_name: uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{uuid}.0"),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_for_test(&body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(
        fs::read(root.join("XDTOPackages/Exchange/Ext/Package.bin")).unwrap(),
        package
    );
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("XDTOPackages/Exchange/Ext/Package.bin")
    );
}

#[test]
fn writes_role_rights_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let role_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let register_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let field_uuid = "77777777-7777-4777-8777-777777777777";
    let configuration_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let web_service_uuid = "99999999-9999-4999-9999-999999999999";
    let operation_uuid = "88888888-8888-4888-8888-888888888888";
    let role_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{6,\r\n{{3,\r\n{{1,0,{role_uuid}}},\"Editor\",{{1,\"en\",\"Editor\"}},\"\"}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    // Rights refer to the configuration by its envelope UUID. Exercise the
    // full descriptor writer alongside the rights name lookup.
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
    let configuration_xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
        <Configuration uuid="{configuration_uuid}"><Properties><Name>DemoApp</Name>
        <CompatibilityMode>Version8_3_27</CompatibilityMode></Properties>
        <ChildObjects/></Configuration></MetaDataObject>"#
    );
    let configuration = compile_descriptor(
        "Configuration",
        Path::new("Configuration.xml"),
        configuration_xml.as_bytes(),
        &DescriptorContext::standalone("2.20"),
    )
    .unwrap();
    let configuration_metadata = deflate_for_test(&configuration);
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let register_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{33,dddddddd-dddd-4ddd-dddd-dddddddddddd,\r\n{{3,\r\n{{1,0,{register_uuid}}},\"Prices\",{{1,\"en\",\"Prices\"}},\"\"}},\r\n{{3,\r\n{{1,0,{field_uuid}}},\"ВерсияОбъекта\",{{1,\"ru\",\"Версия объекта\"}},\"\"}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let web_service_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\"http://example.com/svc\",\r\n{{3,\r\n{{1,0,{web_service_uuid}}},\"RemoteApi\",{{1,\"en\",\"Remote api\"}},\"\"}},{{0,0}},\"RemoteApi.1cws\",{{0}},0,20}},1,\r\n{{11111111-1111-4111-8111-111111111111,1,\r\n{{\r\n{{1,\r\n{{3,\r\n{{1,0,{operation_uuid}}},\"Ping\",{{1,\"en\",\"Ping\"}},\"\"}},{{0,\"http://www.w3.org/2001/XMLSchema\",\"boolean\"}},0,0,\"Ping\",1}},1,\r\n{{22222222-2222-4222-8222-222222222222,0}}\r\n}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let rights_text = r##"{10,{4,
{{1,@catalog_uuid@,0,0},{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1,33200740-82b0-4de7-8556-d3fb25ca4328,0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,0}},
{{1,@configuration_uuid@,0,0},{0,3c00c6ee-844e-4620-85e4-671e72f114d9,0,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,0}},
{{1,@operation_uuid@,0,0},{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,0}},
{{1,@register_uuid@,0,0},{1,4,1c87578f-9e09-4ec0-a991-5629c87b1588,1,287b74b8-3a66-4a76-ba27-4f1f6a93770e,1,24abfe06-289a-48c5-8bb4-032c733e45c5,1,c0028105-4cc1-41ca-aef1-bfbd8fc8f8c4,-1,3,
{{1c87578f-9e09-4ec0-a991-5629c87b1588,{1,{1,"#Если &Allowed #Тогда ""OK""",0}}},
{287b74b8-3a66-4a76-ba27-4f1f6a93770e,{1,{1,"ГДЕ Owner = &User",0}}},
{24abfe06-289a-48c5-8bb4-032c733e45c5,{2,{1,"",0},{1,"ГДЕ ЛОЖЬ",1,{{0},{0,@field_uuid@}}}}}}}}},
{1,{"OnlyAllowed","// Template & ""quoted"""}},1,1,0,4294967295}"##
            .replace("@catalog_uuid@", catalog_uuid)
            .replace("@configuration_uuid@", configuration_uuid)
            .replace("@operation_uuid@", operation_uuid)
            .replace("@register_uuid@", register_uuid)
            .replace("@field_uuid@", field_uuid);
    let rights = deflate_for_test(rights_text.as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: configuration_uuid.to_string(),
            part_no: 0,
            data_size: configuration_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&configuration_metadata),
        },
        ConfigRow {
            file_name: role_uuid.to_string(),
            part_no: 0,
            data_size: role_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&role_metadata),
        },
        ConfigRow {
            file_name: format!("{role_uuid}.0"),
            part_no: 0,
            data_size: rights.len() as i64,
            binary_hex: encode_hex_for_test(&rights),
        },
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: register_uuid.to_string(),
            part_no: 0,
            data_size: register_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&register_metadata),
        },
        ConfigRow {
            file_name: web_service_uuid.to_string(),
            part_no: 0,
            data_size: web_service_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&web_service_metadata),
        },
    ];
    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert!(root.join("Configuration.xml").is_file());
    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("Roles/Editor/Ext/Rights.xml")).unwrap();
    assert!(xml.starts_with('\u{feff}'));
    assert!(!xml.ends_with("\r\n"));
    assert!(xml.contains(r#"<Rights xmlns="http://v8.1c.ru/8.2/roles""#));
    // Objects follow object-uuid order (see
    // `role_rights_objects_follow_object_uuid_order`): operation 88… <
    // catalog bb… < register cc… < configuration dd….
    assert!(
        xml.find("<name>WebService.RemoteApi.Operation.Ping</name>")
            .unwrap()
            < xml.find("<name>Catalog.Products</name>").unwrap()
    );
    assert!(
        xml.find("<name>Catalog.Products</name>").unwrap()
            < xml.find("<name>InformationRegister.Prices</name>").unwrap()
    );
    assert!(
        xml.find("<name>InformationRegister.Prices</name>").unwrap()
            < xml.find("<name>Configuration.DemoApp</name>").unwrap()
    );
    assert!(xml.contains("<name>Configuration.DemoApp</name>"));
    assert!(xml.contains("<name>ThinClient</name>"));
    assert!(xml.contains("<name>SaveUserData</name>"));
    // `setForNewObjects` is true in this fixture, so the Configuration root's
    // six launch-mode rights default to `true` (see
    // `parse_configuration_root_object_rights`) and are omitted from the
    // blob entirely; the parser synthesizes them at their canonical position
    // and `role_rights_for_xml` then hides them because their value equals
    // the role default, the same as every other true right here.
    assert!(!xml.contains("<name>MainWindowModeNormal</name>"));
    assert!(xml.contains("<name>WebService.RemoteApi.Operation.Ping</name>"));
    assert_eq!(
        role_right_name("3b869658-ebc9-49ff-9bb3-e7c59686f538"),
        Some("InteractiveActivate")
    );
    assert_eq!(
        role_right_name("5e664189-f0ee-439c-bdc5-eb81cca41ddf"),
        Some("InteractiveExecute")
    );
    assert_eq!(
        role_right_name("84487e82-eb6c-4c51-ae16-3a6db17e886d"),
        Some("InteractiveStart")
    );
    // Register rights (Read/Update/TotalsControl) all carry a restriction
    // condition, so they render regardless of value or the role's
    // `setForNewObjects` default (see `role_rights_for_xml`).
    assert!(xml.contains("<name>Read</name>"));
    assert!(xml.contains("<setForNewObjects>true</setForNewObjects>"));
    assert!(xml.contains("<restrictionByCondition>"));
    assert!(xml.contains("#Если &amp;Allowed #Тогда \"OK\""));
    assert!(xml.contains("<name>Update</name>"));
    assert!(xml.contains("ГДЕ Owner = &amp;User"));
    assert!(xml.contains("<name>TotalsControl</name>"));
    assert!(xml.contains("<field>ВерсияОбъекта</field>"));
    assert!(xml.contains("ГДЕ ЛОЖЬ"));
    // Register's plain `Delete` right is unrestricted and `false`, which
    // *differs* from this role's `setForNewObjects: true` default, so it
    // renders (the corpus-proven top-level rule in `role_rights_for_xml`
    // applies uniformly, not just to the Configuration root). Catalog's
    // `Insert`/`View` are likewise unrestricted `false`, differing from the
    // same `true` default, so they render too; Catalog's `Read` is `true`
    // (matching the default) and stays hidden, unasserted here since
    // Register's restricted `Read` already satisfies the assertion above.
    assert!(xml.contains("<name>Delete</name>"));
    assert!(xml.contains("<name>Insert</name>"));
    assert!(xml.contains("<name>View</name>"));
    assert!(xml.contains("<restrictionTemplate>"));
    assert!(xml.contains("<name>OnlyAllowed</name>"));
    assert!(xml.contains("// Template &amp; \"quoted\""));
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{role_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Roles/Editor/Ext/Rights.xml")
    );
}

#[test]
fn format_role_rights_top_level_object_hides_plain_false_rights_matching_set_for_new_objects_default()
 {
    // Replaces the former `format_role_rights_preserves_false_rights_without_restrictions`,
    // which asserted a plain-false, unrestricted, unlisted right ("CustomRight")
    // still rendered — codifying the old per-kind/per-name suppression lists
    // (Document's ~20-name list, AccumulationRegister's Edit/Update/View list).
    // Proven wrong by a direct scan of the full ERP УХ 3.2.12.6 native corpus
    // (2026-08-25, see `role_rights_for_xml`): every top-level object follows
    // the same rule as the Configuration root — a right renders iff it is
    // restricted or its value differs from the role's own `setForNewObjects`
    // flag — regardless of the right's name or the object's kind.
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Document.Invoice".to_string(),
            rights: vec![
                RoleRight {
                    name: "Read".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Update".to_string(),
                    value: false,
                    restrictions: vec![RoleRightRestriction {
                        fields: Vec::new(),
                        condition: "ГДЕ\r\nЛОЖЬ".to_string(),
                    }],
                },
                RoleRight {
                    // Plain false, unrestricted, and not one of the old
                    // per-kind name lists: still hidden, because it matches
                    // this role's `setForNewObjects: false` default.
                    name: "CustomRight".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(xml.contains("<name>Read</name>"));
    assert!(xml.contains("<name>Update</name>"));
    assert!(xml.contains("<value>false</value>"));
    assert!(xml.contains("<condition>ГДЕ\nЛОЖЬ</condition>"));
    assert!(!xml.contains("<condition>ГДЕ\r\nЛОЖЬ</condition>"));
    assert!(!xml.contains("<name>CustomRight</name>"));
}

#[test]
fn format_role_rights_top_level_object_inverts_when_set_for_new_objects_true() {
    // Mirrors `format_role_rights_configuration_root_inverts_when_set_for_new_objects_true`
    // for an ordinary (non-Configuration) top-level object: proven by the
    // sole real-world instance of `setForNewObjects: true` in the whole ERP
    // УХ corpus (role `ПолныеПрава`), where every plain `false` right shown
    // anywhere in the native file (10,532/10,532 occurrences, 0 exceptions
    // outside that one role) is unrestricted and simply differs from the
    // role's own `true` default — the same rule already proven for the
    // Configuration root, not a Configuration-specific special case.
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: true,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Catalog.Products".to_string(),
            rights: vec![
                RoleRight {
                    name: "Read".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Delete".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    // `Read` matches the role default (`true`) and is unrestricted: hidden.
    assert!(!xml.contains("<name>Read</name>"));
    // `Delete` differs from the default: shown, explicit `false`.
    assert!(xml.contains("<name>Delete</name>"));
    assert!(xml.contains("<value>false</value>"));
}

#[test]
fn format_role_rights_omits_plain_false_rights_for_restriction_only_top_level_objects() {
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Catalog.Products".to_string(),
            rights: vec![
                RoleRight {
                    name: "Read".to_string(),
                    value: false,
                    restrictions: vec![RoleRightRestriction {
                        fields: Vec::new(),
                        condition: "ГДЕ ИСТИНА".to_string(),
                    }],
                },
                RoleRight {
                    name: "Edit".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "InteractiveDelete".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(xml.contains("<name>Read</name>"));
    assert!(!xml.contains("<name>Edit</name>"));
    assert!(!xml.contains("<name>InteractiveDelete</name>"));
}

#[test]
fn format_role_rights_omits_plain_false_rights_when_only_view_input_by_string_are_true() {
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Document.Invoice".to_string(),
            rights: vec![
                RoleRight {
                    name: "Read".to_string(),
                    value: false,
                    restrictions: vec![RoleRightRestriction {
                        fields: Vec::new(),
                        condition: "ГДЕ ИСТИНА".to_string(),
                    }],
                },
                RoleRight {
                    name: "View".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "InputByString".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "InteractiveDelete".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(xml.contains("<name>View</name>"));
    assert!(xml.contains("<name>InputByString</name>"));
    assert!(!xml.contains("<name>InteractiveDelete</name>"));
}

#[test]
fn format_role_rights_omits_non_native_top_level_accumulation_register_false_rights() {
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "AccumulationRegister.Stock".to_string(),
            rights: vec![
                RoleRight {
                    name: "Read".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Edit".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "View".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Update".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(xml.contains("<name>Read</name>"));
    assert!(!xml.contains("<name>Edit</name>"));
    assert!(!xml.contains("<name>View</name>"));
    assert!(!xml.contains("<name>Update</name>"));
}

// Replaces the former
// `format_role_rights_omits_default_configuration_mode_rights_when_only_admin_flags_remain`:
// that test assumed configuration-mode rights are hidden whenever *any*
// other admin right is false, independent of `setForNewObjects`. Measured
// over the ERP УХ role corpus (2026-08-24, 1,679 Configuration-scoped Rights
// blobs, 0 exceptions), the real rule is simpler and does not special-case
// configuration-mode rights at all: a Configuration-root right renders
// exactly when its value differs from the role's own `setForNewObjects`
// flag. These two tests cover both directions of that rule directly.
#[test]
fn format_role_rights_configuration_root_shows_rights_that_differ_from_set_for_new_objects_false() {
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Configuration.DemoApp".to_string(),
            rights: vec![
                RoleRight {
                    name: "MainWindowModeNormal".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "AnalyticsSystemClient".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Administration".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(xml.contains("<name>MainWindowModeNormal</name>"));
    assert!(xml.contains("<name>AnalyticsSystemClient</name>"));
    assert!(!xml.contains("<name>Administration</name>"));
}

#[test]
fn format_role_rights_configuration_root_inverts_when_set_for_new_objects_true() {
    // Mirrors the one role observed with `setForNewObjects: true` in the ERP
    // УХ corpus (built-in "ПолныеПрава" / full-access role): every right
    // defaults to `true` for that role, so the blob spells out the false
    // exceptions instead of the true grants.
    let xml = format_role_rights_xml(&RoleRights {
        set_for_new_objects: true,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects: vec![RoleObjectRights {
            adopted: false,
            has_conditionless_restrictions: false,
            name: "Configuration.DemoApp".to_string(),
            rights: vec![
                RoleRight {
                    name: "MainWindowModeNormal".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "AnalyticsSystemClient".to_string(),
                    value: true,
                    restrictions: Vec::new(),
                },
                RoleRight {
                    name: "Administration".to_string(),
                    value: false,
                    restrictions: Vec::new(),
                },
            ],
        }],
        restriction_templates: Vec::new(),
    });

    assert!(!xml.contains("<name>MainWindowModeNormal</name>"));
    assert!(!xml.contains("<name>AnalyticsSystemClient</name>"));
    assert!(xml.contains("<name>Administration</name>"));
}

#[test]
fn role_rights_blob_formats_disabled_attribute_rights() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rights_text = format!(
        "{{10,{{1,{{{{1,{object_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,-1,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices.Attribute.Comment".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<name>InformationRegister.Prices.Attribute.Comment</name>"));
    assert!(xml.contains("<name>View</name>\r\n\t\t\t<value>false</value>"));
    assert!(xml.contains("<name>Edit</name>\r\n\t\t\t<value>false</value>"));
}

#[test]
fn role_rights_blob_configuration_root_synthesizes_absent_mode_rights_as_true() {
    let cfg_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    // Shaped after ERP УХ role Roles/АдминистраторПроцесса/Ext/Rights.xml
    // (measured 2026-08-24): plain pairs on the Configuration root, the two
    // unnamed right UUIDs each matching this role's own `setForNewObjects:
    // false` default, and all six launch-mode rights (`d066966a…` etc.)
    // omitted from the blob entirely rather than written `false`.
    let rights_text = "{10,{1,{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0},{0,900e3c92-6e18-4874-846a-b28780b5b54c,-1,3c00c6ee-844e-4620-85e4-671e72f114d9,1,3762abec-3836-446a-83ce-3e05001bca8b,-1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1,4df6d046-3bf8-4dda-991c-53ba664296a5,-1,31c3d4f6-7d02-4654-a14e-06aacafcb4fa,1}}},{0},0,1,0,4294967295}";
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(cfg_uuid.to_string(), "Configuration.DemoApp".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    // Administration is false, matching the role's own default, and is
    // dropped; the two unnamed right UUIDs are also false (matching the
    // default) and are silently tolerated rather than named.
    assert!(!xml.contains("<name>Administration</name>"));
    assert!(!xml.contains("3762abec"));
    assert!(!xml.contains("4df6d046"));
    // ThinClient, SaveUserData and Output are explicit true grants.
    assert!(xml.contains("<name>ThinClient</name>"));
    assert!(xml.contains("<name>SaveUserData</name>"));
    assert!(xml.contains("<name>Output</name>"));
    // The six launch-mode rights default to `true` (unlike every other
    // Configuration-root right) and render even though absent from the blob,
    // inserted immediately before `SaveUserData` in the platform's own
    // canonical order.
    for name in [
        "MainWindowModeNormal",
        "MainWindowModeWorkplace",
        "MainWindowModeEmbeddedWorkplace",
        "MainWindowModeFullscreenWorkplace",
        "MainWindowModeKiosk",
        "AnalyticsSystemClient",
    ] {
        assert!(
            xml.contains(&format!("<name>{name}</name>")),
            "missing {name}"
        );
    }
    assert!(
        xml.find("<name>ThinClient</name>").unwrap()
            < xml.find("<name>MainWindowModeNormal</name>").unwrap()
    );
    assert!(
        xml.find("<name>AnalyticsSystemClient</name>").unwrap()
            < xml.find("<name>SaveUserData</name>").unwrap()
    );
}

#[test]
fn role_rights_blob_configuration_root_inverts_when_set_for_new_objects_true() {
    let cfg_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    // Same pairs as the synthesis case with every value flipped and
    // `setForNewObjects` set true, mirroring the one role observed with that
    // flag in the ERP УХ corpus (built-in "ПолныеПрава" / full-access role).
    let rights_text = "{10,{1,{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0},{0,900e3c92-6e18-4874-846a-b28780b5b54c,1,3c00c6ee-844e-4620-85e4-671e72f114d9,-1,3762abec-3836-446a-83ce-3e05001bca8b,1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,-1,4df6d046-3bf8-4dda-991c-53ba664296a5,1,31c3d4f6-7d02-4654-a14e-06aacafcb4fa,-1}}},{0},1,1,0,4294967295}";
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(cfg_uuid.to_string(), "Configuration.DemoApp".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    assert!(rights.set_for_new_objects);
    let xml = format_role_rights_xml(&rights);

    // Administration is true, matching `setForNewObjects: true`, and is
    // dropped; ThinClient, SaveUserData and Output are false exceptions and
    // render.
    assert!(!xml.contains("<name>Administration</name>"));
    assert!(xml.contains("<name>ThinClient</name>"));
    assert!(xml.contains("<name>SaveUserData</name>"));
    assert!(xml.contains("<name>Output</name>"));
    // The six launch-mode rights are absent from the blob, so the type
    // default (`true`) is synthesized for them — which equals this role's
    // own default, so none of the six render.
    assert!(!xml.contains("<name>MainWindowModeNormal</name>"));
    assert!(!xml.contains("<name>AnalyticsSystemClient</name>"));
}

#[test]
fn role_rights_blob_configuration_root_names_the_unnamed_right_diverging_from_default() {
    let cfg_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    // Identical to the always-tolerated shape except the unnamed right
    // (`4df6d046…`) is true while `setForNewObjects` is false. Every
    // occurrence in the ERP УХ corpus matched the role's own default
    // (2026-08-24, 1,679/1,679) and printed nothing; ИТК
    // `Roles/ИТК_СтруктураХранения` diverges and the platform prints
    // `ExclusiveModeTerminationAtSessionStart` -- the `3762abec…` story again.
    let rights_text = "{10,{1,{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0},{0,900e3c92-6e18-4874-846a-b28780b5b54c,-1,3c00c6ee-844e-4620-85e4-671e72f114d9,1,4df6d046-3bf8-4dda-991c-53ba664296a5,1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1,31c3d4f6-7d02-4654-a14e-06aacafcb4fa,1}}},{0},0,1,0,4294967295}";
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(cfg_uuid.to_string(), "Configuration.DemoApp".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);
    assert!(xml.contains("<name>ExclusiveModeTerminationAtSessionStart</name>"));
    assert!(!xml.contains("4df6d046"));
}

#[test]
fn role_rights_blob_configuration_root_names_collaboration_system_registration() {
    let cfg_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    // The same shape for `3762abec…`, which used to share that refusal: the
    // uuid is named now, because Документооборот КОРП 3.0.21.3's
    // `Roles/АдминистраторСистемы` writes it diverging from the flag and the
    // platform's own `Ext/Rights.xml` prints the name for it.
    let rights_text = "{10,{1,{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0},{0,900e3c92-6e18-4874-846a-b28780b5b54c,-1,3c00c6ee-844e-4620-85e4-671e72f114d9,1,3762abec-3836-446a-83ce-3e05001bca8b,1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1,31c3d4f6-7d02-4654-a14e-06aacafcb4fa,1}}},{0},0,1,0,4294967295}";
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(cfg_uuid.to_string(), "Configuration.DemoApp".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<name>CollaborationSystemInfoBaseRegistration</name>"));
    assert!(!xml.contains("3762abec"));
}

#[test]
fn role_rights_blob_configuration_root_refuses_partial_mode_rights_presence() {
    let cfg_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    // Only 2 of the 6 launch-mode rights are explicit. The ERP УХ corpus
    // never showed a role with some-but-not-all of them present (always 0 or
    // 6 of 6), so this shape is refused rather than guessed at.
    let rights_text = "{10,{1,{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0},{0,d066966a-ff6a-4a41-bd68-6191cab083bc,1,f6168734-8b8d-4a88-ab39-ef6b51758e83,1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1}}},{0},0,1,0,4294967295}";
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(cfg_uuid.to_string(), "Configuration.DemoApp".to_string())]);

    assert!(parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).is_none());
}

#[test]
fn role_rights_blob_formats_string_field_restrictions() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rights_text = format!(
        r#"{{10,{{1,{{{{1,{object_uuid},0,0}},{{1,1,24abfe06-289a-48c5-8bb4-032c733e45c5,1,1,{{24abfe06-289a-48c5-8bb4-032c733e45c5,{{2,{{1,"",0}},{{1,"WHERE FALSE",1,{{{{0}},{{1,"DataVersion"}}}}}}}}}}}}}}}},{{0}},0,1,0,4294967295}}"#
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<name>TotalsControl</name>"));
    assert!(xml.contains("<field>DataVersion</field>"));
    assert!(xml.contains("<condition>WHERE FALSE</condition>"));
}

#[test]
fn role_rights_blob_conditionless_restriction_renders_true_right_without_condition() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    // Shaped after ERP УХ role ДобавлениеЗаявкиНаРегистрациюПоставщика,
    // object InformationRegister.НапоминанияПользователя: a `{RIGHT,{0}}`
    // conditionless restriction entry on a true-valued Read with false-valued
    // siblings. The true right prints bare, the false ones are hidden.
    let rights_text = format!(
        "{{10,{{1,{{{{1,{object_uuid},0,0}},{{1,3,\
1c87578f-9e09-4ec0-a991-5629c87b1588,1,\
287b74b8-3a66-4a76-ba27-4f1f6a93770e,-1,\
aa6448f2-be0f-42ea-ba26-1af7f52b5b65,-1,1,\
{{1c87578f-9e09-4ec0-a991-5629c87b1588,{{0}}}}}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<name>InformationRegister.Prices</name>"));
    assert!(xml.contains("<name>Read</name>"));
    assert!(!xml.contains("restrictionByCondition"));
    assert!(!xml.contains("<name>Update</name>"));
    assert!(!xml.contains("<name>View</name>"));
}

#[test]
fn role_rights_blob_conditionless_restriction_omits_object_with_no_printable_rights() {
    let hidden_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let kept_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    // Shaped after ERP УХ role БазовыеПраваУХ, object Catalog.Организации:
    // every right false and the only restriction entry conditionless. The
    // platform omits the whole `<object>` block; ordinary objects keep
    // rendering.
    let rights_text = format!(
        "{{10,{{2,{{{{1,{hidden_uuid},0,0}},{{1,2,\
1c87578f-9e09-4ec0-a991-5629c87b1588,-1,\
287b74b8-3a66-4a76-ba27-4f1f6a93770e,-1,1,\
{{1c87578f-9e09-4ec0-a991-5629c87b1588,{{0}}}}}}}},\
{{{{1,{kept_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}}}},\
{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([
        (hidden_uuid.to_string(), "Catalog.Hidden".to_string()),
        (kept_uuid.to_string(), "Catalog.Kept".to_string()),
    ]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(!xml.contains("Catalog.Hidden"));
    assert!(xml.contains("<name>Catalog.Kept</name>"));
    assert!(xml.contains("<name>Read</name>"));
}

#[test]
fn role_rights_blob_conditionless_restriction_keeps_sibling_real_conditions() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    // Shaped after ERP УХ role ДобавлениеИзменениеТрансляции, object
    // AccountingRegister.МСФО: a real kind-1 condition on Read next to a
    // conditionless entry on a true-valued Update; the plain-false
    // TotalsControl is hidden even though AccountingRegister has no
    // plain-false suppression convention of its own.
    let rights_text = format!(
        "{{10,{{1,{{{{1,{object_uuid},0,0}},{{1,5,\
1c87578f-9e09-4ec0-a991-5629c87b1588,1,\
287b74b8-3a66-4a76-ba27-4f1f6a93770e,1,\
aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1,\
b7bab52d-c1b1-4bd8-8276-02db08d42352,1,\
24abfe06-289a-48c5-8bb4-032c733e45c5,-1,2,\
{{1c87578f-9e09-4ec0-a991-5629c87b1588,{{1,{{1,\"WHERE TRUE\",0}}}}}},\
{{287b74b8-3a66-4a76-ba27-4f1f6a93770e,{{0}}}}}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "AccountingRegister.Ledger".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<name>Read</name>"));
    assert!(xml.contains("<condition>WHERE TRUE</condition>"));
    assert_eq!(xml.matches("<restrictionByCondition>").count(), 1);
    assert!(xml.contains("<name>Update</name>"));
    assert!(xml.contains("<name>View</name>"));
    assert!(xml.contains("<name>Edit</name>"));
    assert!(!xml.contains("<name>TotalsControl</name>"));
}

#[test]
fn role_rights_blob_refuses_conditionless_restriction_wrapper_with_payload() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    // A kind-0 wrapper with any extra field (`{0,1}`) is unobserved in every
    // measured corpus and fails the whole blob closed.
    let rights_text = format!(
        "{{10,{{1,{{{{1,{object_uuid},0,0}},{{1,1,\
1c87578f-9e09-4ec0-a991-5629c87b1588,1,1,\
{{1c87578f-9e09-4ec0-a991-5629c87b1588,{{0,1}}}}}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    assert!(parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).is_none());
}

#[test]
fn role_rights_blob_resolves_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rights_text = format!(
        "{{10,{{5,\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,2}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,3}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}\
}},{{0}},0,0,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "InformationRegister.Prices",
            "InformationRegister.Prices.StandardAttribute.Active",
            "InformationRegister.Prices.StandardAttribute.Period",
            "InformationRegister.Prices.StandardAttribute.Recorder",
            "InformationRegister.Prices.StandardAttribute.LineNumber",
        ]
    );
    let xml = format_role_rights_xml(&rights);
    // `setForAttributesByDefault` is `false` in this fixture, so each nested
    // object's `true`-valued `View` right differs from the default and
    // renders (see `role_rights_for_xml`'s nested-object rule); this test's
    // own purpose is StandardAttribute ref-name resolution, exercised via
    // the `names` assertion above, not the suppression rule itself.
    assert!(xml.contains("<name>InformationRegister.Prices.StandardAttribute.Active</name>"));
    assert!(xml.contains("<name>InformationRegister.Prices.StandardAttribute.LineNumber</name>"));
}

#[test]
fn role_rights_blob_resolves_wrapped_register_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{4,\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "InformationRegister.Prices.StandardAttribute.Active",
            "InformationRegister.Prices.StandardAttribute.LineNumber",
            "InformationRegister.Prices.StandardAttribute.Recorder",
            "InformationRegister.Prices.StandardAttribute.Period",
        ]
    );
}

#[test]
fn role_rights_blob_resolves_wrapped_accumulation_register_record_type_standard_attribute_ref() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{1,\
{{{{1,{object_uuid},1,{{-9,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "AccumulationRegister.Stock".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec!["AccumulationRegister.Stock.StandardAttribute.RecordType"]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_catalog_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{10,\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-6,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-7,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,{{-13,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-10,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-8,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "Catalog.Products".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "Catalog.Products",
            "Catalog.Products.StandardAttribute.PredefinedDataName",
            "Catalog.Products.StandardAttribute.Predefined",
            "Catalog.Products.StandardAttribute.Ref",
            "Catalog.Products.StandardAttribute.DeletionMark",
            "Catalog.Products.StandardAttribute.IsFolder",
            "Catalog.Products.StandardAttribute.Owner",
            "Catalog.Products.StandardAttribute.Parent",
            "Catalog.Products.StandardAttribute.Description",
            "Catalog.Products.StandardAttribute.Code",
        ]
    );
}

#[test]
fn role_rights_blob_orders_sparse_wrapped_catalog_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{3,\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "Catalog.Products".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "Catalog.Products",
            "Catalog.Products.StandardAttribute.Owner",
            "Catalog.Products.StandardAttribute.Code",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_exchange_plan_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{7,\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,{{-10,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-9,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-6,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "ExchangePlan.Sync".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "ExchangePlan.Sync",
            "ExchangePlan.Sync.StandardAttribute.ReceivedNo",
            "ExchangePlan.Sync.StandardAttribute.SentNo",
            "ExchangePlan.Sync.StandardAttribute.Ref",
            "ExchangePlan.Sync.StandardAttribute.DeletionMark",
            "ExchangePlan.Sync.StandardAttribute.Description",
            "ExchangePlan.Sync.StandardAttribute.Code",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_exchange_plan_extended_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{9,\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,{{-14,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-13,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-10,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-9,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-6,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "ExchangePlan.Sync".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "ExchangePlan.Sync",
            "ExchangePlan.Sync.StandardAttribute.ExchangeDate",
            "ExchangePlan.Sync.StandardAttribute.ThisNode",
            "ExchangePlan.Sync.StandardAttribute.ReceivedNo",
            "ExchangePlan.Sync.StandardAttribute.SentNo",
            "ExchangePlan.Sync.StandardAttribute.Ref",
            "ExchangePlan.Sync.StandardAttribute.DeletionMark",
            "ExchangePlan.Sync.StandardAttribute.Description",
            "ExchangePlan.Sync.StandardAttribute.Code",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_chart_of_characteristic_types_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{10,\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}},\
{{{{1,{object_uuid},1,{{-14,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-11,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-9,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-8,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-7,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-6,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "ChartOfCharacteristicTypes.Kinds".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "ChartOfCharacteristicTypes.Kinds",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.PredefinedDataName",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.ValueType",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.Description",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.Code",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.IsFolder",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.Parent",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.Predefined",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.DeletionMark",
            "ChartOfCharacteristicTypes.Kinds.StandardAttribute.Ref",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_document_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{6,\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},1,{{-7,{type_uuid}}},1}},{{0,b7bab52d-c1b1-4bd8-8276-02db08d42352,-1}}}},\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "Document.Sale".to_string())]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "Document.Sale",
            "Document.Sale.StandardAttribute.Posted",
            "Document.Sale.StandardAttribute.Ref",
            "Document.Sale.StandardAttribute.DeletionMark",
            "Document.Sale.StandardAttribute.Date",
            "Document.Sale.StandardAttribute.Number",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_register_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{5,\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "InformationRegister.Prices".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "InformationRegister.Prices",
            "InformationRegister.Prices.StandardAttribute.Active",
            "InformationRegister.Prices.StandardAttribute.LineNumber",
            "InformationRegister.Prices.StandardAttribute.Recorder",
            "InformationRegister.Prices.StandardAttribute.Period",
        ]
    );
}

#[test]
fn role_rights_blob_orders_wrapped_accumulation_register_record_type_standard_attribute_refs() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let type_uuid = "03f171e8-326f-41c6-9fa5-932a0b12cddf";
    let rights_text = format!(
        "{{10,{{6,\
{{{{1,{object_uuid},1,{{-2,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-3,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-4,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-5,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},1,{{-9,{type_uuid}}},1}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(
        object_uuid.to_string(),
        "AccumulationRegister.Stock".to_string(),
    )]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "AccumulationRegister.Stock",
            "AccumulationRegister.Stock.StandardAttribute.RecordType",
            "AccumulationRegister.Stock.StandardAttribute.Active",
            "AccumulationRegister.Stock.StandardAttribute.LineNumber",
            "AccumulationRegister.Stock.StandardAttribute.Recorder",
            "AccumulationRegister.Stock.StandardAttribute.Period",
        ]
    );
}

#[test]
fn role_rights_blob_resolves_nested_subsystem_refs_from_index() {
    let parent_uuid = "11111111-1111-4111-8111-111111111111";
    let child_uuid = "22222222-2222-4222-8222-222222222222";
    let rows = vec![
        MetadataTextRow {
            file_name: parent_uuid.to_string(),
            text: format!(
                "{{1,{{22,{{3,{{1,0,{parent_uuid}}},\"Admin\",{{0}},\"\"}},{{1,{child_uuid}}}}}}}"
            ),
            object_code: Some(22),
            header: Some(MetadataHeader {
                uuid: parent_uuid.to_string(),
                name: "Admin".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            }),
            kind: Some("Subsystem".to_string()),
            folder: Some("Subsystems"),
        },
        MetadataTextRow {
            file_name: child_uuid.to_string(),
            text: format!("{{1,{{22,{{3,{{1,0,{child_uuid}}},\"SuppliedData\",{{0}},\"\"}},0}}}}"),
            object_code: Some(22),
            header: Some(MetadataHeader {
                uuid: child_uuid.to_string(),
                name: "SuppliedData".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            }),
            kind: Some("Subsystem".to_string()),
            folder: Some("Subsystems"),
        },
    ];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);
    let rights_text = format!(
        "{{10,{{1,{{{{1,{child_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();

    assert_eq!(
        rights.objects[0].name,
        "Subsystem.Admin.Subsystem.SuppliedData"
    );
}

#[test]
fn role_rights_blob_resolves_integration_service_channel_refs_from_index() {
    let service_uuid = "c512a1cd-1240-4e46-8bad-8b7b27c5c25a";
    let channel_uuid = "1ef0581c-b1d8-4115-87f1-7856f6c06bb6";
    let rows = vec![MetadataTextRow {
        file_name: service_uuid.to_string(),
        text: format!(
            "{{1,\r\n{{0,\r\n{{3,\r\n{{1,0,{service_uuid}}},\"MessageExchange\",{{1,\"en\",\"Message exchange\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},5362f1d1-1f56-4a61-a52e-6519a060293e,ad884943-3c3a-4073-ab34-ed12a0d67556,\"\"}},1,\r\n{{acb7e81f-0637-4ebd-88ff-954ba075ae51,1,\r\n{{\r\n{{1,\r\n{{3,\r\n{{1,0,{channel_uuid}}},\"input\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},71313d47-3c6e-464a-8776-f7eb0626fd6b,bb1ff475-725d-46cb-8cbc-9ff08970cccc,\"external.input\",\"HandleInput\",1,0}},0}}\r\n}}\r\n}}\r\n}}"
        ),
        object_code: Some(0),
        header: Some(MetadataHeader {
            uuid: service_uuid.to_string(),
            name: "MessageExchange".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("IntegrationService".to_string()),
        folder: Some("IntegrationServices"),
    }];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);
    let rights_text = format!(
        "{{10,{{1,{{{{1,{channel_uuid},0,0}},{{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();

    assert_eq!(
        rights.objects[0].name,
        "IntegrationService.MessageExchange.IntegrationServiceChannel.input"
    );
}

#[test]
fn role_rights_blob_resolves_http_service_method_refs_from_index() {
    let service_uuid = "33333333-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let url_template_uuid = "33333333-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let method_uuid = "33333333-cccc-4ccc-8ccc-cccccccccccc";
    let rows = vec![MetadataTextRow {
        file_name: service_uuid.to_string(),
        text: format!(
            "{{1,\r\n{{2,\"api\",\r\n{{3,\r\n{{1,0,{service_uuid}}},\"Api\",{{1,\"en\",\"API\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},2,20,\r\n{{0,1,\r\n{{7,\r\n{{3,\r\n{{1,0,{url_template_uuid}}},\"Any\",{{1,\"en\",\"Any\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"/*\",\r\n{{0,1,\r\n{{8,\r\n{{3,\r\n{{1,0,{method_uuid}}},\"POST\",{{1,\"en\",\"POST\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\"POST\",\"HandlePost\"}}\r\n}}\r\n}}\r\n}}\r\n}},0}}"
        ),
        object_code: Some(2),
        header: Some(MetadataHeader {
            uuid: service_uuid.to_string(),
            name: "Api".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("HTTPService".to_string()),
        folder: Some("HTTPServices"),
    }];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);
    let rights_text = format!(
        "{{10,{{1,{{{{1,{method_uuid},0,0}},{{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();

    assert_eq!(
        rights.objects[0].name,
        "HTTPService.Api.URLTemplate.Any.Method.POST"
    );
}

#[test]
fn role_rights_blob_resolves_http_service_method_refs_from_real_layout_index() {
    let service_uuid = "33333333-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let url_template_uuid = "33333333-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let method_uuid = "33333333-cccc-4ccc-8ccc-cccccccccccc";
    let rows = vec![MetadataTextRow {
        file_name: service_uuid.to_string(),
        text: format!(
            "{{1,\r\n{{2,\"edi\",\r\n{{3,\r\n{{1,0,{service_uuid}}},\"Api\",{{1,\"en\",\"API\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},2,20}},1,\r\n{{ec6896c2-9b28-42d8-9140-48491146b8ea,1,\r\n{{\r\n{{0,\"/events/newdocs\",\r\n{{3,\r\n{{1,0,{url_template_uuid}}},\"Any\",{{1,\"en\",\"Any\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},1,\r\n{{21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73,1,\r\n{{\r\n{{0,\"HandlePost\",11,\r\n{{3,\r\n{{1,0,{method_uuid}}},\"POST\",{{1,\"en\",\"POST\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}\r\n}}\r\n}}\r\n}}\r\n}}"
        ),
        object_code: Some(2),
        header: Some(MetadataHeader {
            uuid: service_uuid.to_string(),
            name: "Api".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("HTTPService".to_string()),
        folder: Some("HTTPServices"),
    }];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);
    let rights_text = format!(
        "{{10,{{1,{{{{1,{method_uuid},0,0}},{{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();

    assert_eq!(
        rights.objects[0].name,
        "HTTPService.Api.URLTemplate.Any.Method.POST"
    );
}

#[test]
fn role_rights_blob_resolves_common_form_refs_from_index() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let role_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let form_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let role_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{6,\r\n{{3,\r\n{{1,0,{role_uuid}}},\"FormReader\",{{1,\"en\",\"Form reader\"}},\"\"}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let form_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{4,\r\n{{14,\r\n{{3,\r\n{{1,0,{form_uuid}}},\"SharedRightsForm\",{{1,\"en\",\"Shared rights form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
            )
            .as_bytes(),
        );
    let rights_text = format!(
        "{{10,{{1,{{{{1,{form_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}}},{{0}},0,1,0,4294967295}}"
    );
    let rights = deflate_for_test(rights_text.as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: role_uuid.to_string(),
            part_no: 0,
            data_size: role_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&role_metadata),
        },
        ConfigRow {
            file_name: format!("{role_uuid}.0"),
            part_no: 0,
            data_size: rights.len() as i64,
            binary_hex: encode_hex_for_test(&rights),
        },
        ConfigRow {
            file_name: form_uuid.to_string(),
            part_no: 0,
            data_size: form_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&form_metadata),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("Roles/FormReader/Ext/Rights.xml")).unwrap();
    assert!(xml.contains("<name>CommonForm.SharedRightsForm</name>"));
    assert!(xml.contains("<name>View</name>"));
}

#[test]
fn role_rights_objects_follow_object_uuid_order() {
    let object_a = "11111111-1111-4111-8111-111111111111";
    let object_b = "22222222-2222-4222-8222-222222222222";
    let object_c = "33333333-3333-4333-8333-333333333333";
    let rights_text = format!(
        "{{10,{{3,\
{{{{1,{object_c},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_a},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{object_b},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([
        (object_a.to_string(), "Catalog.Alpha".to_string()),
        (object_b.to_string(), "Catalog.Beta".to_string()),
        (object_c.to_string(), "Catalog.Gamma".to_string()),
    ]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec!["Catalog.Alpha", "Catalog.Beta", "Catalog.Gamma"]
    );
}

#[test]
fn role_rights_child_refs_follow_their_own_uuid_order() {
    let owner_uuid = "ffffffff-ffff-4fff-8fff-ffffffffffff";
    let command_uuid = "11111111-1111-4111-8111-111111111111";
    let document_uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let rights_text = format!(
        "{{10,{{3,\
{{{{1,{command_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{document_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{owner_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([
        (owner_uuid.to_string(), "Catalog.Products".to_string()),
        (
            command_uuid.to_string(),
            "Catalog.Products.Command.Import".to_string(),
        ),
        (document_uuid.to_string(), "Document.Invoice".to_string()),
    ]);
    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "Catalog.Products.Command.Import",
            "Document.Invoice",
            "Catalog.Products"
        ]
    );
}

#[test]
fn role_rights_resolve_same_named_chart_attributes_from_metadata_structure() {
    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let top_attribute_uuid = "22222222-2222-4222-8222-222222222222";
    let tabular_uuid = "33333333-3333-4333-8333-333333333333";
    let nested_attribute_uuid = "44444444-4444-4444-8444-444444444444";
    let text = format!(
        "{{27,{{2,{{3,{{1,0,{top_attribute_uuid}}},\"Shared\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}}},\
         {{11,{{0,{{3,{{1,0,{tabular_uuid}}},\"Lines\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}},0}},\
         {{888744e1-b616-11d4-9436-004095e12fc7,1,{{8,{{27,{{2,{{3,{{1,0,{nested_attribute_uuid}}},\"Shared\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}}}}}}}}}"
    );
    let rows = vec![MetadataTextRow {
        file_name: owner_uuid.to_string(),
        text,
        object_code: Some(34),
        header: Some(MetadataHeader {
            uuid: owner_uuid.to_string(),
            name: "Properties".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("ChartOfCharacteristicTypes".to_string()),
        folder: Some("ChartsOfCharacteristicTypes"),
    }];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);

    assert_eq!(
        object_refs.get(top_attribute_uuid).map(String::as_str),
        Some("ChartOfCharacteristicTypes.Properties.Attribute.Shared")
    );
    assert_eq!(
        object_refs.get(nested_attribute_uuid).map(String::as_str),
        Some("ChartOfCharacteristicTypes.Properties.TabularSection.Lines.Attribute.Shared")
    );

    let rights_text = format!(
        "{{10,{{2,\
         {{{{1,{nested_attribute_uuid},0,1}},{{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1}}}},\
         {{{{1,{top_attribute_uuid},0,1}},{{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1}}}}\
         }},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        vec![
            "ChartOfCharacteristicTypes.Properties.Attribute.Shared",
            "ChartOfCharacteristicTypes.Properties.TabularSection.Lines.Attribute.Shared",
        ]
    );
}

#[test]
fn role_rights_follow_object_uuid_order_for_common_forms() {
    let first_form_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let second_form_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let rights_text = format!(
        "{{10,{{2,\
{{{{1,{second_form_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}},\
{{{{1,{first_form_uuid},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}\
}},{{0}},0,1,0,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([
        (
            first_form_uuid.to_string(),
            "CommonForm.SharedA".to_string(),
        ),
        (
            second_form_uuid.to_string(),
            "CommonForm.SharedB".to_string(),
        ),
    ]);

    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let names = rights
        .objects
        .iter()
        .map(|object| object.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(names, vec!["CommonForm.SharedA", "CommonForm.SharedB"]);
}

#[test]
fn role_rights_header_flags_follow_blob_values() {
    let object_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rights_text = format!(
        "{{10,{{1,{{{{1,{object_uuid},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,1}}}}}},{{0}},1,0,1,4294967295}}"
    );
    let rights_blob = deflate_for_test(rights_text.as_bytes());
    let object_refs = BTreeMap::from([(object_uuid.to_string(), "Catalog.Products".to_string())]);
    let rights = parse_role_rights_blob(&rights_blob, &object_refs, &BTreeMap::new()).unwrap();
    let xml = format_role_rights_xml(&rights);

    assert!(xml.contains("<setForNewObjects>true</setForNewObjects>"));
    assert!(xml.contains("<setForAttributesByDefault>false</setForAttributesByDefault>"));
    assert!(
        xml.contains("<independentRightsOfChildObjects>true</independentRightsOfChildObjects>")
    );
}

#[test]
fn writes_subsystem_command_interface_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let subsystem_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let process_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let processor_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let command_uuid = "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee";
    let unknown_uuid = "ffffffff-ffff-4fff-ffff-ffffffffffff";
    let subsystem_metadata = deflate_for_test(
        subsystem_source_for_test(subsystem_uuid, "Admin", "Admin", true, false, false, &[])
            .as_bytes(),
    );
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let process_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{30,\r\n{{3,\r\n{{1,0,{process_uuid}}},\"TaskFlow\",{{1,\"en\",\"Task flow\"}},\"\"}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let processor_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{17,835478cc-434a-480c-ad61-99801cd685ed,92b15a50-2234-40c9-af13-3d746d4b870f,\r\n{{0,\r\n{{3,\r\n{{1,0,{processor_uuid}}},\"Scanning\",{{1,\"en\",\"Scanning\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},00000000-0000-0000-0000-000000000000,1,0,86df3c66-2c45-49c1-9e7d-5d1892acb646,6ae2f4ed-a57a-49ed-a854-8795bf1e1519,00000000-0000-0000-0000-000000000000,\r\n{{0}},\r\n{{0}}\r\n}},5,\r\n{{45556acb-826a-4f73-898a-6025fc9536e1,1,\r\n{{\r\n{{0,\r\n{{1,\r\n{{2,{command_uuid},078a6af8-d22c-4248-9c33-7e90075a3d2c}},\r\n{{9,\r\n{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,\r\n{{1,\"en\",\"Scan sheet\"}},1,\r\n{{0,0,0}},0,\r\n{{1,bc80566a-86a5-4e87-acd4-872239385a2e}},\r\n{{\"Pattern\"}},\r\n{{3,\r\n{{1,0,{command_uuid}}},\"ScanSheet\",{{1,\"en\",\"Scan sheet\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\r\n}}\r\n}},0}}\r\n}}\r\n}},\r\n{{d5b0e5ed-256d-401c-9c36-f630cafd8a62,3,0f193c89-b664-448e-bed3-2147430367f7,4c9b2506-75a8-47d3-a5d5-d946088ba14a,36eacaa1-2efd-49c0-82de-2f8972535bf2}},\r\n{{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,0}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let command_interface = deflate_for_test(
            format!(
                "{{7,1,5,{{0,{catalog_uuid}}},{{0,{{0,{{\"B\",0}},0}}}},{{1,{process_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},{{0,{command_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},{{100,{unknown_uuid}}},{{0,{{0,{{\"B\",0}},0}}}},{{0}},{{0,{{0,{{\"B\",0}},0}}}},0,0,0,0,0}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: subsystem_uuid.to_string(),
            part_no: 0,
            data_size: subsystem_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&subsystem_metadata),
        },
        ConfigRow {
            file_name: format!("{subsystem_uuid}.1"),
            part_no: 0,
            data_size: command_interface.len() as i64,
            binary_hex: encode_hex_for_test(&command_interface),
        },
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: process_uuid.to_string(),
            part_no: 0,
            data_size: process_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&process_metadata),
        },
        ConfigRow {
            file_name: processor_uuid.to_string(),
            part_no: 0,
            data_size: processor_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&processor_metadata),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("Subsystems/Admin/Ext/CommandInterface.xml")).unwrap();
    assert!(xml.contains(r#"<Command name="Catalog.Products.StandardCommand.OpenList">"#));
    assert!(xml.contains(r#"<Command name="BusinessProcess.TaskFlow.StandardCommand.Create">"#));
    assert!(xml.contains(r#"<Command name="DataProcessor.Scanning.Command.ScanSheet">"#));
    assert!(xml.contains(&format!(r#"<Command name="100:{unknown_uuid}">"#)));
    assert!(xml.contains(r#"<Command name="0">"#));
    assert!(xml.contains("<xr:Common>true</xr:Common>"));
    assert!(xml.contains("<xr:Common>false</xr:Common>"));
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{subsystem_uuid}.1"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Subsystems/Admin/Ext/CommandInterface.xml")
    );
}

#[test]
fn an_empty_subsystem_command_interface_is_a_native_omission() {
    const SUBSYSTEM: &str = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let descriptor =
        subsystem_source_for_test(SUBSYSTEM, "Example", "Example", true, false, false, &[]);
    let record = |file_name: String, text: &str| {
        let packed = deflate_for_test(text.as_bytes());
        ConfigRow {
            file_name,
            part_no: 0,
            data_size: packed.len() as i64,
            binary_hex: encode_hex_for_test(&packed),
        }
    };
    for (payload, omitted) in [("{7,0,0,0,0,0,0}", true), ("{7,0,0,0,0,0,99}", false)] {
        let root =
            std::env::temp_dir().join(format!("ibcmd-empty-interface-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir(&root).unwrap();
        let body = format!("{SUBSYSTEM}.1");
        let rows = vec![
            record(SUBSYSTEM.to_owned(), &descriptor),
            record(body.clone(), payload),
        ];
        let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();
        assert!(
            !root
                .join("Subsystems/Example/Ext/CommandInterface.xml")
                .exists()
        );
        let row = dumped
            .rows
            .iter()
            .find(|row| row.file_name == body)
            .unwrap();
        assert_eq!(row.native_source_asset_omitted, omitted, "{payload}");
    }
}

#[test]
fn writes_subsystem_command_interface_order_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let subsystem_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let document_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let navigation_panel_ordinary_uuid = "77ea1b8f-dd79-4717-9dba-5628e7f348cf";
    let subsystem_metadata = deflate_for_test(
        subsystem_source_for_test(subsystem_uuid, "Sales", "Sales", true, false, false, &[])
            .as_bytes(),
    );
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Customers\",{{1,\"en\",\"Customers\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let document_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{40,\r\n{{3,\r\n{{1,0,{document_uuid}}},\"Invoice\",{{1,\"en\",\"Invoice\"}},\"\"}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let command_interface = deflate_for_test(
            format!(
                "{{7,0,0,1,2,{navigation_panel_ordinary_uuid},\r\n{{0,{catalog_uuid}}},{navigation_panel_ordinary_uuid},\r\n{{0,{document_uuid}}},0,1,1,{navigation_panel_ordinary_uuid},0}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: subsystem_uuid.to_string(),
            part_no: 0,
            data_size: subsystem_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&subsystem_metadata),
        },
        ConfigRow {
            file_name: format!("{subsystem_uuid}.1"),
            part_no: 0,
            data_size: command_interface.len() as i64,
            binary_hex: encode_hex_for_test(&command_interface),
        },
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_metadata),
        },
        ConfigRow {
            file_name: document_uuid.to_string(),
            part_no: 0,
            data_size: document_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&document_metadata),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let path = root.join("Subsystems/Sales/Ext/CommandInterface.xml");
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]));
    assert!(!bytes.ends_with(b"\r\n"));
    let xml = String::from_utf8(bytes).unwrap();
    assert!(xml.contains(r#"version="2.20""#));
    assert!(xml.contains("<CommandsOrder>"));
    assert!(xml.contains(r#"<Command name="Catalog.Customers.StandardCommand.OpenList">"#));
    assert!(xml.contains(r#"<Command name="Document.Invoice.StandardCommand.OpenList">"#));
    assert_eq!(
        xml.matches("<CommandGroup>NavigationPanelOrdinary</CommandGroup>")
            .count(),
        2
    );
    assert!(xml.contains("<GroupsOrder>"));
    assert!(xml.contains("<Group>NavigationPanelOrdinary</Group>"));
    assert!(!xml.contains("<CommandsVisibility>"));
    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{subsystem_uuid}.1"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Subsystems/Sales/Ext/CommandInterface.xml")
    );
}

#[test]
fn writes_exchange_plan_content_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let configuration_uuid = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    let configuration_header_uuid = "ffffffff-ffff-4fff-8fff-ffffffffffff";
    let plan_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let register_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let document_uuid = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    let configuration = deflate_for_test(
            format!(
                "{{2,\r\n{{{configuration_uuid}}},1,\r\n{{9cd510cd-abfc-11d4-9434-004095e12fc7,\r\n{{1,\r\n{{68,\r\n{{0,\r\n{{3,\r\n{{1,0,{configuration_header_uuid}}},\"DemoApp\",{{1,\"en\",\"Demo app\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},\r\n{{40,\r\n{{3,\r\n{{1,0,{document_uuid}}},\"Invoice\",{{1,\"en\",\"Invoice\"}},\"\"}}\r\n}},\r\n{{57,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Customers\",{{1,\"en\",\"Customers\"}},\"\"}}\r\n}},\r\n{{33,\r\n{{3,\r\n{{1,0,{register_uuid}}},\"Prices\",{{1,\"en\",\"Prices\"}},\"\"}}\r\n}},\r\n{{37,\r\n{{3,\r\n{{1,0,{plan_uuid}}},\"Sync\",{{1,\"en\",\"Sync\"}},\"\"}}\r\n}}\r\n}}\r\n}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let plan = deflate_for_test(
            format!(
                "{{1,\r\n{{37,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,\r\n{{3,\r\n{{1,0,{plan_uuid}}},\"Sync\",{{1,\"en\",\"Sync\"}},\"\"}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let catalog = deflate_for_test(
            format!(
                "{{1,\r\n{{57,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Customers\",{{1,\"en\",\"Customers\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let register = deflate_for_test(
            format!(
                "{{1,\r\n{{33,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,\r\n{{0,\r\n{{3,\r\n{{1,0,{register_uuid}}},\"Prices\",{{1,\"en\",\"Prices\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let document = deflate_for_test(
            format!(
                "{{1,\r\n{{40,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,\r\n{{0,\r\n{{3,\r\n{{1,0,{document_uuid}}},\"Invoice\",{{1,\"en\",\"Invoice\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let content = deflate_for_test(
        format!("{{2,3,{catalog_uuid},0,{register_uuid},1,{document_uuid},2}}").as_bytes(),
    );
    let rows = vec![
        ConfigRow {
            file_name: configuration_uuid.to_string(),
            part_no: 0,
            data_size: configuration.len() as i64,
            binary_hex: encode_hex_for_test(&configuration),
        },
        ConfigRow {
            file_name: plan_uuid.to_string(),
            part_no: 0,
            data_size: plan.len() as i64,
            binary_hex: encode_hex_for_test(&plan),
        },
        ConfigRow {
            file_name: format!("{plan_uuid}.1"),
            part_no: 0,
            data_size: content.len() as i64,
            binary_hex: encode_hex_for_test(&content),
        },
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog.len() as i64,
            binary_hex: encode_hex_for_test(&catalog),
        },
        ConfigRow {
            file_name: register_uuid.to_string(),
            part_no: 0,
            data_size: register.len() as i64,
            binary_hex: encode_hex_for_test(&register),
        },
        ConfigRow {
            file_name: document_uuid.to_string(),
            part_no: 0,
            data_size: document.len() as i64,
            binary_hex: encode_hex_for_test(&document),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let bytes = fs::read(root.join("ExchangePlans/Sync/Ext/Content.xml")).unwrap();
    assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]));
    assert!(!bytes.ends_with(b"\r\n"));
    let xml = String::from_utf8(bytes).unwrap();
    assert!(xml.contains("<Metadata>Catalog.Customers</Metadata>"));
    assert!(xml.contains("<AutoRecord>Deny</AutoRecord>"));
    assert!(xml.contains("<Metadata>InformationRegister.Prices</Metadata>"));
    assert!(xml.contains("<AutoRecord>Allow</AutoRecord>"));
    assert!(xml.contains("<Metadata>Document.Invoice</Metadata>"));
    assert!(xml.contains("<AutoRecord>Auto</AutoRecord>"));
    // `parse_exchange_plan_content_blob` (`src/mssql_dump/mod.rs`) sorts
    // items by `metadata_id` (the raw UUID), not by their position in the
    // content blob (the `_metadata_order` parameter is deliberately unused)
    // — so with catalog_uuid="bbbbbbbb-...", register_uuid="cccccccc-...",
    // document_uuid="dddddddd-...", the canonical output order is
    // Catalog, then InformationRegister, then Document. The old assertion
    // here expected Document before Catalog, contradicting both that sort
    // order and the content blob's own declared order (catalog, register,
    // document) — a stale assertion, not a production issue.
    assert!(
        xml.find("<Metadata>Catalog.Customers</Metadata>").unwrap()
            < xml.find("<Metadata>Document.Invoice</Metadata>").unwrap()
    );
    assert!(
        xml.find("<Metadata>Catalog.Customers</Metadata>").unwrap()
            < xml
                .find("<Metadata>InformationRegister.Prices</Metadata>")
                .unwrap()
    );
    let content_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{plan_uuid}.1"))
        .unwrap();
    assert_eq!(
        content_row.source_asset_path.as_deref(),
        Some("ExchangePlans/Sync/Ext/Content.xml")
    );
}

#[test]
fn writes_exchange_plan_content_without_metadata_xml_indexes() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let plan_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_object_type_id = "11111111-1111-4111-8111-111111111111";
    let plan = deflate_for_test(
            format!(
                "{{1,\r\n{{37,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,55555555-5555-4555-8555-555555555555,\r\n{{3,\r\n{{1,0,{plan_uuid}}},\"Sync\",{{1,\"en\",\"Sync\"}},\"\"}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let catalog = deflate_for_test(
            format!(
                "{{1,\r\n{{57,{catalog_object_type_id},22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Customers\",{{1,\"en\",\"Customers\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let content = deflate_for_test(
        format!("{{2,2,{catalog_uuid},0,{catalog_object_type_id},2,0}}").as_bytes(),
    );
    let rows = vec![
        ConfigRow {
            file_name: plan_uuid.to_string(),
            part_no: 0,
            data_size: plan.len() as i64,
            binary_hex: encode_hex_for_test(&plan),
        },
        ConfigRow {
            file_name: format!("{plan_uuid}.1"),
            part_no: 0,
            data_size: content.len() as i64,
            binary_hex: encode_hex_for_test(&content),
        },
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog.len() as i64,
            binary_hex: encode_hex_for_test(&catalog),
        },
    ];

    let dumped = dump_table_rows_with_options(
        &root,
        "Config",
        rows,
        false,
        false,
        false,
        false,
        InfobaseConfigSourceVersion::V2_20,
    )
    .unwrap();

    assert_eq!(dumped.metadata_xml_rows, 0);
    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("ExchangePlans/Sync/Ext/Content.xml")).unwrap();
    assert!(xml.contains("<Metadata>Catalog.Customers</Metadata>"));
    assert!(xml.contains("<Metadata>cfg:CatalogObject.Customers</Metadata>"));
    assert!(xml.contains("<AutoRecord>Auto</AutoRecord>"));
    assert!(!root.join("ConfigDumpInfo.xml").exists());
}

#[test]
fn extension_exchange_plan_resolves_base_metadata_content() {
    use super::extension::ResolvedIndexes;
    let id = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let indexes = ResolvedIndexes {
        object_refs: BTreeMap::from([(id.to_owned(), "Catalog.BaseItem".to_owned())]),
        ..Default::default()
    };
    let content = deflate_for_test(format!("{{2,1,{id},0}}").as_bytes());
    let items = parse_exchange_plan_content_blob(
        &content,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some(&indexes),
        &mut AssetReferences::new(None),
    )
    .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].metadata, "Catalog.BaseItem");
}

#[test]
fn exchange_plan_content_omits_unknown_ids_even_without_a_full_inventory() {
    use ibcmd_metadata_model::metadata_model::export::NamePass;
    let missing_id = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let content = deflate_for_test(format!("{{2,1,{missing_id},0}}").as_bytes());
    let parse = |names: &NameIndex| {
        parse_exchange_plan_content_blob(
            &content,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &mut AssetReferences::new(Some(names)),
        )
    };
    let mut names = NameIndex::default();
    assert!(parse(&names).unwrap().is_empty());
    names.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
    assert!(parse(&names).unwrap().is_empty());
}

/// Evidence: exchange plans stored by an older platform (1C:Документооборот
/// r6 and DO, 21 plans) keep their content as marker `1`, the same
/// `<count>,(<id>,<auto record>)*` run without the trailing member; re-saved
/// by 8.3.27 an empty one comes back `{1,0}` -> `{2,0,0}`.
#[test]
fn exchange_plan_content_reads_the_older_marker() {
    let constant_uuid = "ff76e85a-6d29-41d3-a83e-f4a34139c6b2";
    let object_refs = BTreeMap::from([(
        constant_uuid.to_string(),
        "Constant.UseInternalBarcodes".to_string(),
    )]);
    let content = deflate_for_test(format!("{{1,1,{constant_uuid},1}}").as_bytes());
    let items = parse_exchange_plan_content_blob(
        &content,
        &object_refs,
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
        &mut AssetReferences::new(None),
    )
    .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].metadata, "Constant.UseInternalBarcodes");
}

#[test]
fn exchange_plan_content_resolves_constant_metadata_refs() {
    let constant_uuid = "ff76e85a-6d29-41d3-a83e-f4a34139c6b2";
    let constant = metadata_text_row_from_text(
            constant_uuid,
            format!(
                "{{1,\r\n{{16,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{constant_uuid}}},\"UseInternalBarcodes\",{{1,\"en\",\"Use internal barcodes\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}\r\n}}}},11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444}}\r\n}},0}}"
            ),
        )
        .unwrap();
    let object_refs = build_metadata_object_reference_index_from_texts(&[constant]);
    let content = deflate_for_test(format!("{{2,1,{constant_uuid},0}}").as_bytes());

    let items = parse_exchange_plan_content_blob(
        &content,
        &object_refs,
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
        &mut AssetReferences::new(None),
    )
    .unwrap();

    assert_eq!(items[0].metadata, "Constant.UseInternalBarcodes");
}

#[test]
fn skips_config_dump_info_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let versions = deflate_for_test(
            b"{1,2,\"\",aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,\"bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb\",cccccccc-cccc-4ccc-cccc-cccccccccccc}",
        );
    let row = ConfigRow {
        file_name: "versions".to_string(),
        part_no: 0,
        data_size: versions.len() as i64,
        binary_hex: encode_hex_for_test(&versions),
    };

    let dumped = dump_table_rows(&root, "Config", vec![row], false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 0);
    assert!(!root.join("ConfigDumpInfo.xml").exists());
    let versions_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == "versions")
        .unwrap();
    assert_eq!(versions_row.source_asset_path.as_deref(), None);
}

#[test]
fn writes_business_process_flowchart_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let process_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let start_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let completion_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{30,\r\n{{3,\r\n{{1,0,{process_uuid}}},\"Approval\",{{1,\"en\",\"Approval\"}},\"\"}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let style = "{7,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,1,0,{0},1,100},{1,0},1,1,1,0,0,0,0,0}";
    let line_style = "{7,{3,0,{0}},{3,3,{-22}},{3,3,{-3}},{7,1,0,{0},1,100},{1,0},1,1,1,1,0,0,0,0}";
    let border = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
    let start_head = format!("{{{{4,1,{{1,0}},\"Start\",1}},4,{start_uuid},0}}");
    let completion_head = format!("{{{{4,3,{{1,0}},\"Done\",3}},4,{completion_uuid},0}}");
    let line_head = "{4,2,{1,0},\"Line\",2}";
    let picture = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";
    let start_geometry =
        format!("{{{style},5,10,20,50,60,4,10,20,49,20,49,59,10,59,4,{picture},{border}}}");
    let completion_geometry =
        format!("{{{style},5,70,80,110,120,4,70,80,109,80,109,119,70,119,4,{picture},{border}}}");
    let start_shape = format!("{{{{{start_geometry},1}}}}");
    let completion_shape = format!("{{{{{completion_geometry},1}}}}");
    let line_geometry = format!("{{{line_style},6,2,50,60,70,80,{border},0,4,2,0,0,1}}");
    let line_shape = format!("{{{line_geometry}}}");
    let start_item = format!("{{{start_head},2,{start_shape},{{0}}}}");
    let line_item = format!("{{{line_head},3,1,0,3,0,{line_shape}}}");
    let completion_item =
        format!("{{{completion_head},2,{completion_shape},{{1,{{0,\"OnDone\"}}}}}}");
    let flowchart = deflate_for_test(
        format!(
            "{{5,{{{{1,{{3,3,{{-10}}}},1,20,20,3,6,6,{{\"N\",10}},7,{{\"N\",10}},8,{{\"N\",10}},9,{{\"N\",10}},13,{{\"N\",0}},16,{{\"N\",0}}}}}},3,2,{start_item},1,{line_item},3,{completion_item},4}}"
        )
        .as_bytes(),
    );
    let rows = vec![
        ConfigRow {
            file_name: process_uuid.to_string(),
            part_no: 0,
            data_size: metadata.len() as i64,
            binary_hex: encode_hex_for_test(&metadata),
        },
        ConfigRow {
            file_name: format!("{process_uuid}.7"),
            part_no: 0,
            data_size: flowchart.len() as i64,
            binary_hex: encode_hex_for_test(&flowchart),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let xml =
        fs::read_to_string(root.join("BusinessProcesses/Approval/Ext/Flowchart.xml")).unwrap();
    assert!(xml.contains(r#"<Start id="1" uuid="bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb">"#));
    assert!(xml.contains(r#"<ConnectionLine id="2">"#));
    let line_xml = xml
        .split(r#"<ConnectionLine id="2">"#)
        .nth(1)
        .unwrap()
        .split("</ConnectionLine>")
        .next()
        .unwrap();
    assert!(line_xml.contains("<ZOrder>1</ZOrder>"));
    assert!(xml.contains("<Item>Start</Item>"));
    assert!(xml.contains("<Item>Done</Item>"));
    assert!(xml.contains(r#"<Completion id="3" uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">"#));
    assert!(xml.contains(r#"<Event name="OnComplete">OnDone</Event>"#));
    let flowchart_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{process_uuid}.7"))
        .unwrap();
    assert_eq!(
        flowchart_row.source_asset_path.as_deref(),
        Some("BusinessProcesses/Approval/Ext/Flowchart.xml")
    );
}

/// Platform-attested storage element `553dbd65-c1aa-406a-8ccc-ca1538267b13.7`
/// (BusinessProcesses/СогласованиеЦенНоменклатуры flowchart, packed sha256
/// `25d6dadb85e615447be742ab46871edbf22646bdbd8fe7564b3fdfb370c42d51`) of
/// 1C:Trade Management 11.5.27.75's `1cv8.cf`. Its native export (sha256
/// `960ffec593f87052800302cac35025ee00000e38915cf315e4dd561e4b872673`,
/// byte-identical to manifest-round2 of the same platform export) is
/// reproduced byte-for-byte: the byte-order mark, the print parameters, the
/// automatic font, the addressing-attribute design-time reference to the
/// predefined executor role, and the absence of a trailing newline.
fn platform_business_process_flowchart() -> BusinessProcessFlowchart {
    let packed = decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "business-process-flowchart-ut/raw/553dbd65-c1aa-406a-8ccc-ca1538267b13.7.deflate.b64"
    )))
    .expect("platform-attested flowchart payload");
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "25d6dadb85e615447be742ab46871edbf22646bdbd8fe7564b3fdfb370c42d51"
    );
    let inflated =
        inflate_raw_deflate(&packed).expect("platform-attested flowchart raw-deflate body");
    assert_eq!(
        format!("{:x}", Sha256::digest(&inflated)),
        "9dee730eca1cf684bf93a260b2eef514fb3bb62acc3d5cadeb57a397116439e5"
    );
    let text = String::from_utf8(inflated).expect("flowchart body is UTF-8");

    // The reference slice the export pipeline resolves this flowchart with:
    // the four task addressing attributes, the executor-role catalog behind
    // the design-time value, and its predefined item.
    let object_refs = BTreeMap::from(
        [
            (
                "0408002c-9255-43a2-8022-82f02ee0e8f4",
                "Task.ЗадачаИсполнителя.AddressingAttribute.ДополнительныйОбъектАдресации",
            ),
            (
                "1851afd4-5324-45c1-b754-54e65943f945",
                "Task.ЗадачаИсполнителя.AddressingAttribute.ОсновнойОбъектАдресации",
            ),
            (
                "88f44c9b-216d-4d7e-bc88-1e6b253ed01e",
                "Task.ЗадачаИсполнителя.AddressingAttribute.Исполнитель",
            ),
            (
                "bc5eca9b-32d8-44e0-a127-8ad1f47d7957",
                "Task.ЗадачаИсполнителя.AddressingAttribute.РольИсполнителя",
            ),
            (
                "44422b6d-5eb8-49c6-856b-dd9009611933",
                "Catalog.РолиИсполнителей",
            ),
            (
                "owner-value:Catalog.РолиИсполнителей:15f28b3a-2fbc-42f0-80b9-508b588438b1",
                "Catalog.РолиИсполнителей.СогласующийУстановкиЦенНоменклатуры",
            ),
        ]
        .map(|(key, value)| (key.to_string(), value.to_string())),
    );

    parse_business_process_flowchart_text(text.trim_start_matches('\u{feff}'), &object_refs)
        .expect("the platform flowchart parses whole")
}

#[test]
fn platform_business_process_flowchart_reencodes_byte_for_byte() {
    let flowchart = platform_business_process_flowchart();
    let xml = format_business_process_flowchart_xml(&flowchart);
    let native: &[u8] = include_bytes!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "business-process-flowchart-ut/native/BusinessProcesses/",
        "СогласованиеЦенНоменклатуры/Ext/Flowchart.xml"
    ));
    assert_eq!(
        format!("{:x}", Sha256::digest(native)),
        "960ffec593f87052800302cac35025ee00000e38915cf315e4dd561e4b872673",
        "bundled native evidence must stay byte-identical to the platform export"
    );
    assert_eq!(xml.as_bytes(), native);
}

/// A standalone `GraphicalSchema` template body decodes through the same
/// grammar and is reproduced byte-for-byte. Документооборот КОРП 3.0.21.3,
/// `Catalogs/СхемыПроцессов/Templates/ШаблонЭлементаДекорация`: one
/// `Decoration` whose stored figure is `11`, which the platform exports as
/// `<Shape>Block</Shape>` -- the value that refused the whole scheme while
/// the decoder admitted only figure `10`.
#[test]
fn platform_graphical_scheme_template_reencodes_byte_for_byte() {
    let text = include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/raw/ШаблонЭлементаДекорация.scheme.txt"
    ));
    assert_eq!(
        format!("{:x}", Sha256::digest(text.as_bytes())),
        "293327995a04b0c6718092a14fe4c4b51d90930d55fe05419c5db8aa08e8b47e"
    );
    assert!(looks_like_graphical_scheme_blob_text(
        text.trim_start_matches('\u{feff}').trim_start()
    ));
    let flowchart = parse_business_process_flowchart_text(
        text.trim_start_matches('\u{feff}').trim_start(),
        &BTreeMap::new(),
    )
    .expect("the platform graphical scheme parses whole");
    let native: &[u8] = include_bytes!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/native/Catalogs/СхемыПроцессов/Templates/",
        "ШаблонЭлементаДекорация/Ext/Template.xml"
    ));
    assert_eq!(
        format!("{:x}", Sha256::digest(native)),
        "44b0477f3ae332704f72415230dab4eb6751e01ecd5283d0864d64a201618013",
        "bundled native evidence must stay byte-identical to the platform export"
    );
    assert_eq!(
        format_business_process_flowchart_xml(&flowchart).as_bytes(),
        native
    );
}

#[test]
fn graphical_scheme_grid_and_alignment_follow_the_writer_domains() {
    let text = include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/raw/ШаблонЭлементаДекорация.scheme.txt"
    ))
    .trim_start_matches('\u{feff}')
    .replace(['\r', '\n'], "");
    for (before, after, expected) in [
        (
            "20,20,3,6,",
            "20,20,1,6,",
            "<DrawGridMode>Dots</DrawGridMode>",
        ),
        (
            "1,1,1,0,0,0,0,0}",
            "1,2,1,0,0,0,0,0}",
            "<VerticalAlign>Bottom</VerticalAlign>",
        ),
    ] {
        let changed = text.replacen(before, after, 1);
        assert_ne!(text, changed);
        let parsed = parse_business_process_flowchart_text(&changed, &BTreeMap::new())
            .expect("the writer supports this property");
        assert!(format_business_process_flowchart_xml(&parsed).contains(expected));
    }
}

/// The route map that carries the `Switch` item (code 6), which the decoder
/// did not know at all, and activities whose addressing-attribute collection
/// declares two members rather than the four ERP УХ writes.
/// Документооборот КОРП 3.0.21.3, `BusinessProcesses/Рассмотрение`.
#[test]
fn platform_graphical_scheme_switch_item_reencodes_byte_for_byte() {
    let text = include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/raw/Рассмотрение.flowchart.txt"
    ));
    assert_eq!(
        format!("{:x}", Sha256::digest(text.as_bytes())),
        "93a484597aa9931da53ee8dcf500d2b0255e708fb95f4fa790aa5a6ab8c4e4e6"
    );
    let object_refs = BTreeMap::from(
        [
            (
                "88f44c9b-216d-4d7e-bc88-1e6b253ed01e",
                "Task.ЗадачаИсполнителя.AddressingAttribute.Исполнитель",
            ),
            (
                "d4ddd77f-0a21-4e76-9e66-1bb76edd257d",
                "Task.ЗадачаИсполнителя.AddressingAttribute.РольИсполнителя",
            ),
        ]
        .map(|(key, value)| (key.to_string(), value.to_string())),
    );
    let flowchart = parse_business_process_flowchart_text(
        text.trim_start_matches('\u{feff}').trim_start(),
        &object_refs,
    )
    .expect("the platform route map parses whole");
    assert!(
        flowchart.items.iter().any(|item| item.tag == "Switch"),
        "the route map must publish the Switch item the decoder gained"
    );
    let native: &[u8] = include_bytes!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/native/BusinessProcesses/Рассмотрение/Ext/Flowchart.xml"
    ));
    assert_eq!(
        format!("{:x}", Sha256::digest(native)),
        "12e61b06ae0b52fa264e9e73f08aa1134442d2fea9772d0a5063fed74f762d83",
        "bundled native evidence must stay byte-identical to the platform export"
    );
    assert_eq!(
        format_business_process_flowchart_xml(&flowchart).as_bytes(),
        native
    );
}

/// A graphical-scheme font record names its optional members with a bitmask,
/// and the platform writes exactly the attributes that mask selects. Both
/// tuples below and both expected renderings are read off ERP УХ 3.2.12.6's
/// own export: mask 62 (`2+4+8+16+32`) publishes height and all four style
/// flags, and mask 46 (`2+4+8+32`) publishes the same list minus `underline`
/// -- the case that tells the mask layout apart from a fixed member order.
#[test]
fn writes_business_process_connection_line_font_from_serialized_style() {
    let case = |font: &str| {
        let style = format!(
            "{{7,{{3,0,{{0}}}},{{3,3,{{-22}}}},{{3,3,{{-3}}}},{font},{{1,0}},1,1,1,1,0,0,0,0}}"
        );
        let line = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
        let head = "{4,2,{1,0},\"Line\",2}";
        let geometry = format!("{{{style},6,2,50,60,70,80,{line},0,4,2,0,0,1}}");
        let item = format!("{{{head},3,-1,0,-1,0,{{{geometry}}}}}");
        let text = format!(
            "{{5,{{{{1,{{3,3,{{-10}}}},1,20,20,3,6,6,{{\"N\",10}},7,{{\"N\",10}},8,{{\"N\",10}},9,{{\"N\",10}},13,{{\"N\",0}},16,{{\"N\",0}}}}}},1,1,{item},2}}"
        );
        let flowchart = parse_business_process_flowchart_text(&text, &BTreeMap::new()).unwrap();
        let xml = format_business_process_flowchart_xml(&flowchart);
        xml.split(r#"<ConnectionLine id="2">"#)
            .nth(1)
            .unwrap()
            .split("</ConnectionLine>")
            .next()
            .unwrap()
            .split("<Font")
            .nth(1)
            .unwrap()
            .split("/>")
            .next()
            .unwrap()
            .to_string()
    };

    assert_eq!(
        case("{7,2,62,{-31},80,700,0,0,0,1,100}"),
        r#" ref="style:NormalTextFont" height="8" bold="true" italic="false" underline="false" strikeout="false" kind="StyleItem""#
    );
    assert_eq!(
        case("{7,1,46,{0},100,400,0,0,1,100}"),
        r#" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" ref="sys:DefaultGUIFont" height="10" bold="false" italic="false" strikeout="false" kind="WindowsFont""#
    );
}

#[test]
fn parses_business_process_flowchart_processing_split_and_join_items() {
    let style = "{7,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,1,0,{0},1,100},{1,0},1,1,1,0,0,0,0,0}";
    let processing_uuid = "11111111-1111-4111-8111-111111111111";
    let split_uuid = "22222222-2222-4222-8222-222222222222";
    let join_uuid = "33333333-3333-4333-8333-333333333333";
    let processing_head = format!("{{{{4,10,{{1,0}},\"Processing\",1}},4,{processing_uuid},0}}");
    let split_head = format!("{{{{4,20,{{1,0}},\"Split\",2}},4,{split_uuid},0}}");
    let join_head = format!("{{{{4,30,{{1,0}},\"Join\",3}},4,{join_uuid},0}}");
    let picture = "{4,0,{0},\"\",-1,-1,1,0,\"\"}";
    let border = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
    let shape = format!(
        "{{{{{{{style},5,10,20,50,60,4,10,20,49,20,49,59,10,59,4,{picture},{border}}},1}}}}"
    );
    let processing_item = format!("{{{processing_head},0,{shape},{{1,{{0,\"OnProcess\"}}}}}}");
    let split_item = format!("{{{split_head},1,{shape}}}");
    let join_item = format!("{{{join_head},1,{shape}}}");
    let text = format!(
        "{{5,{{{{1,{{3,3,{{-10}}}},1,20,20,3,6,6,{{\"N\",10}},7,{{\"N\",10}},8,{{\"N\",10}},9,{{\"N\",10}},13,{{\"N\",0}},16,{{\"N\",0}}}}}},3,9,{processing_item},7,{split_item},8,{join_item},31}}"
    );

    let flowchart = parse_business_process_flowchart_text(&text, &BTreeMap::new()).unwrap();

    assert_eq!(flowchart.items[0].tag, "Processing");
    assert_eq!(
        flowchart.items[0].events[0].handler.as_deref(),
        Some("OnProcess")
    );
    assert_eq!(flowchart.items[1].tag, "Split");
    assert_eq!(flowchart.items[2].tag, "Join");
}

fn subsystem_source_for_test(
    subsystem_uuid: &str,
    name: &str,
    synonym: &str,
    include_in_command_interface: bool,
    include_help_in_contents: bool,
    use_one_command: bool,
    child_uuids: &[&str],
) -> String {
    use ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;

    let header = format!(r#"{{0,{{0,0,{subsystem_uuid}}},"{name}",{{1,"en","{synonym}"}},""}}"#);
    let picture = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
    let include_in_command_interface = if include_in_command_interface { 1 } else { 0 };
    let include_help_in_contents = if include_help_in_contents { 1 } else { 0 };
    let use_one_command = if use_one_command { 1 } else { 0 };
    let children = child_uuids
        .iter()
        .map(|uuid| format!(",{uuid}"))
        .collect::<String>();
    format!(
        "{{1,{{22,{header},{include_help_in_contents},{{0,0}},{include_in_command_interface},{picture},{{0}},{{0,0}},{use_one_command}}},1,{{{SUBSYSTEM_CHILD_COLLECTION_ID},{}{children}}}}}",
        child_uuids.len(),
    )
}

#[test]
fn writes_nested_subsystem_metadata_and_help_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let parent_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let child_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let parent_metadata = deflate_for_test(
        subsystem_source_for_test(
            parent_uuid,
            "StandardSubsystems",
            "Standard subsystems",
            true,
            false,
            false,
            &[child_uuid],
        )
        .as_bytes(),
    );
    let child_metadata = deflate_for_test(
        subsystem_source_for_test(child_uuid, "Users", "Users", true, false, false, &[]).as_bytes(),
    );
    let help = deflate_for_test(b"{5,1,\"ru\",{#base64:PGgxPlVzZXJzPC9oMT4=},0}");
    let rows = vec![
        ConfigRow {
            file_name: parent_uuid.to_string(),
            part_no: 0,
            data_size: parent_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&parent_metadata),
        },
        ConfigRow {
            file_name: child_uuid.to_string(),
            part_no: 0,
            data_size: child_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&child_metadata),
        },
        ConfigRow {
            file_name: format!("{child_uuid}.0"),
            part_no: 0,
            data_size: help.len() as i64,
            binary_hex: encode_hex_for_test(&help),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    assert!(
        fs::read_to_string(
            root.join("Subsystems/StandardSubsystems/Subsystems/Users/Ext/Help.xml")
        )
        .unwrap()
        .contains("<Page>ru</Page>")
    );
    assert_eq!(
        fs::read(root.join("Subsystems/StandardSubsystems/Subsystems/Users/Ext/Help/ru.html"))
            .unwrap(),
        b"<h1>Users</h1>"
    );
    let help_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{child_uuid}.0"))
        .unwrap();
    assert_eq!(
        help_row.source_asset_path.as_deref(),
        Some("Subsystems/StandardSubsystems/Subsystems/Users/Ext/Help.xml")
    );
}

fn exchange_plan_default_owner_tail_for_test() -> Vec<String> {
    let zero = "00000000-0000-0000-0000-000000000000";
    vec![
        "0".to_string(),
        zero.to_string(),
        "36".to_string(),
        "0".to_string(),
        "150".to_string(),
        "0".to_string(),
        zero.to_string(),
        zero.to_string(),
        "1".to_string(),
        "2".to_string(),
        "0".to_string(),
        "{0,0}".to_string(),
        "1".to_string(),
        "0".to_string(),
        "{1,{0,2,{\"#\",60ea359f-3a6e-48bb-8e71-d2a457572918,{-3}},{\"#\",60ea359f-3a6e-48bb-8e71-d2a457572918,{-2}}}}".to_string(),
        "1".to_string(),
        "1".to_string(),
        "{0}".to_string(),
        zero.to_string(),
        zero.to_string(),
        zero.to_string(),
        "{1,\"en\",\"Node\"}".to_string(),
        "{0}".to_string(),
        "{1,\"en\",\"Nodes\"}".to_string(),
        "{0}".to_string(),
        "{1,\"en\",\"Exchange nodes\"}".to_string(),
        "1".to_string(),
        "{0,{0}}".to_string(),
        "1".to_string(),
        "{1,{0,0}}".to_string(),
        "{1,2,0}".to_string(),
        "0".to_string(),
        "0".to_string(),
        "0".to_string(),
        "0".to_string(),
        "0".to_string(),
        "0".to_string(),
    ]
}

fn exchange_plan_owner_object_for_test(
    exchange_plan_uuid: &str,
    code: &str,
    tail: &[String],
    sentinel: Option<&str>,
) -> String {
    assert_eq!(tail.len(), 37);
    let mut fields = vec![
        code.to_string(),
        "22222222-2222-4222-8222-222222222221".to_string(),
        "22222222-2222-4222-8222-222222222222".to_string(),
        "33333333-3333-4333-8333-333333333331".to_string(),
        "33333333-3333-4333-8333-333333333332".to_string(),
        "55555555-5555-4555-8555-555555555551".to_string(),
        "55555555-5555-4555-8555-555555555552".to_string(),
        "66666666-6666-4666-8666-666666666661".to_string(),
        "66666666-6666-4666-8666-666666666662".to_string(),
        "44444444-4444-4444-8444-444444444441".to_string(),
        "44444444-4444-4444-8444-444444444442".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        format!(
            "{{3,{{1,0,{exchange_plan_uuid}}},\"Sync\",{{1,\"en\",\"Sync\"}},\"exchange comment\",0,0,00000000-0000-0000-0000-000000000000,0}}"
        ),
    ];
    fields.extend_from_slice(tail);
    if let Some(sentinel) = sentinel {
        fields.push(sentinel.to_string());
    }
    format!("{{{}}}", fields.join(","))
}

fn exact_exchange_plan_root_with_collections_for_test(
    exchange_plan_uuid: &str,
    code: &str,
    tail: &[String],
    sentinel: Option<&str>,
    collections: [&str; 5],
) -> String {
    let owner = exchange_plan_owner_object_for_test(exchange_plan_uuid, code, tail, sentinel);
    format!(
        "{{1,{owner},5,{},{},{},{},{}}}",
        collections[0], collections[1], collections[2], collections[3], collections[4]
    )
}

fn exact_exchange_plan_root_for_test(
    exchange_plan_uuid: &str,
    code: &str,
    tail: &[String],
) -> String {
    exact_exchange_plan_root_with_collections_for_test(
        exchange_plan_uuid,
        code,
        tail,
        (code == "37").then_some("1"),
        [
            "{1a1b4fea-e093-470d-94ff-1d2f16cda2ab,0}",
            "{3daea016-69b7-4ed4-9453-127911372fe6,0}",
            "{52293f4b-f98c-43ea-a80f-41047ae7ab58,0}",
            "{87c509ab-3d38-4d67-b379-aca796298578,7,70000000-0000-4000-8000-000000000001,70000000-0000-4000-8000-000000000002,70000000-0000-4000-8000-000000000003,70000000-0000-4000-8000-000000000004,70000000-0000-4000-8000-000000000005,70000000-0000-4000-8000-000000000006,77777777-7777-4777-8777-777777777777}",
            "{d5207c64-11d5-4d46-bba2-55b7b07ff4eb,0}",
        ],
    )
}

fn information_register_owner_object_for_test(register_uuid: &str, tail: &str) -> String {
    format!(
        "{{33,22222222-2222-4222-8222-222222222221,22222222-2222-4222-8222-222222222222,\
33333333-3333-4333-8333-333333333331,33333333-3333-4333-8333-333333333332,\
44444444-4444-4444-8444-444444444441,44444444-4444-4444-8444-444444444442,\
55555555-5555-4555-8555-555555555551,55555555-5555-4555-8555-555555555552,\
66666666-6666-4666-8666-666666666661,66666666-6666-4666-8666-666666666662,\
77777777-7777-4777-8777-777777777771,77777777-7777-4777-8777-777777777772,\
88888888-8888-4888-8888-888888888881,88888888-8888-4888-8888-888888888882,\
{{0,{{3,{{1,0,{register_uuid}}},\"Prices\",{{1,\"en\",\"Prices\"}},\"owner comment\",0,0,00000000-0000-0000-0000-000000000000,0}}}},{tail}}}"
    )
}

pub(super) fn exact_information_register_root_for_test(register_uuid: &str, tail: &str) -> String {
    let owner = information_register_owner_object_for_test(register_uuid, tail);
    format!(
        "{{1,{owner},6,\
{{11111111-1111-4111-8111-111111111111,0}},\
{{11111111-1111-4111-8111-111111111112,0}},\
{{11111111-1111-4111-8111-111111111113,0}},\
{{11111111-1111-4111-8111-111111111114,0}},\
{{11111111-1111-4111-8111-111111111115,0}},\
{{11111111-1111-4111-8111-111111111116,0}}}}"
    )
}

pub(super) fn information_register_owner_tail_for_test(periodicity: &str) -> String {
    let code = ibcmd_format_schema::information_register::PERIODICITY_VALUES
        .from_xml(Some(periodicity))
        .unwrap()
        .brace;
    format!(
        "00000000-0000-0000-0000-000000000000,\
         00000000-0000-0000-0000-000000000000,{code},0,1,1,0,0,1,0,\
         {{0}},00000000-0000-0000-0000-000000000000,\
         00000000-0000-0000-0000-000000000000,\
         {{0}},{{0}},{{0}},{{0}},{{0}},0,0,0,0,0"
    )
}

/// Owner version 32 has the 37 fields of version 30. ЗУП 3.1.18 stores 73
/// information registers that way (`ЗагруженныеВерсииАдресныхСведений` among
/// them), and 8.3.27.2214 dumps their properties as it does for version 30.
#[test]
fn reads_information_register_owner_version_32_like_version_30() {
    let register_uuid = "11111111-1111-4111-8111-111111111111";
    let full_tail = information_register_owner_tail_for_test("Nonperiodical");
    let short_tail = full_tail.strip_suffix(",0,0").unwrap();
    for version in ["30", "32"] {
        let raw = exact_information_register_root_for_test(register_uuid, short_tail).replacen(
            "{33,",
            &format!("{{{version},"),
            1,
        );
        let header = parse_metadata_header_from_text(&raw, register_uuid).unwrap();
        let owner = parse_information_register_owner_fields(&raw, &header);
        assert!(owner.is_some(), "version {version}");
    }
}

#[test]
fn parses_only_exact_information_register_physical_owner_shape() {
    let register_uuid = "11111111-1111-4111-8111-111111111111";
    let raw = exact_information_register_root_for_test(
        register_uuid,
        &information_register_owner_tail_for_test("Nonperiodical"),
    );
    let header = parse_metadata_header_from_text(&raw, register_uuid).unwrap();
    let owner = parse_information_register_owner_fields(&raw, &header).unwrap();

    use ibcmd_format_schema::{basic_db_object as db, information_register as register};
    assert_eq!(owner.get(register::F_WRITE_MODE), Some("0"));
    assert_eq!(owner.get(register::F_PERIODICITY), Some("0"));
    assert_eq!(owner.get(db::F_USE_STANDARD_COMMANDS), Some("1"));
    assert_eq!(owner.get(db::F_DATA_LOCK_CONTROL_MODE), Some("1"));
    assert_eq!(
        owner.get(db::F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
        Some("0")
    );

    let mut uppercase_header = header.clone();
    uppercase_header.uuid = uppercase_header.uuid.to_ascii_uppercase();
    assert!(parse_information_register_owner_fields(&raw, &uppercase_header).is_some());

    let direct_uuid_collection = raw.replacen(
        "{11111111-1111-4111-8111-111111111111,0}",
        "{11111111-1111-4111-8111-111111111111,2,\
aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb}",
        1,
    );
    assert!(parse_information_register_owner_fields(&direct_uuid_collection, &header).is_some());
    let direct_object_collection = raw.replacen(
        "{11111111-1111-4111-8111-111111111112,0}",
        "{11111111-1111-4111-8111-111111111112,2,\
{{9,{0}},0},{{27,{1},extra},0}}",
        1,
    );
    assert!(parse_information_register_owner_fields(&direct_object_collection, &header).is_some());

    let short_root = format!(
        "{{1,{}}}",
        information_register_owner_object_for_test(
            register_uuid,
            &information_register_owner_tail_for_test("Nonperiodical"),
        )
    );
    assert!(parse_information_register_owner_fields(&short_root, &header).is_none());
    assert!(parse_information_register_owner_fields(&format!("{raw} trailing"), &header).is_none());

    let wrong_hyphens = raw.replacen(
        "22222222-2222-4222-8222-222222222221",
        "222222222222-4222-8222-222222222221",
        1,
    );
    assert!(parse_information_register_owner_fields(&wrong_hyphens, &header).is_none());
    let too_long_uuid = raw.replacen(
        "22222222-2222-4222-8222-222222222221",
        "22222222-2222-4222-8222-2222222222210",
        1,
    );
    assert!(parse_information_register_owner_fields(&too_long_uuid, &header).is_none());
    let duplicate_generated_uuid = raw.replacen(
        "22222222-2222-4222-8222-222222222222",
        "22222222-2222-4222-8222-222222222221",
        1,
    );
    assert!(parse_information_register_owner_fields(&duplicate_generated_uuid, &header).is_none());
    let duplicate_collection_uuid = raw.replacen(
        "11111111-1111-4111-8111-111111111112",
        "11111111-1111-4111-8111-111111111111",
        1,
    );
    assert!(parse_information_register_owner_fields(&duplicate_collection_uuid, &header).is_none());
    let wrong_collection_count = raw.replacen(
        "{11111111-1111-4111-8111-111111111111,0}",
        "{11111111-1111-4111-8111-111111111111,1}",
        1,
    );
    assert!(parse_information_register_owner_fields(&wrong_collection_count, &header).is_none());
    let duplicate_direct_uuid = direct_uuid_collection.replacen(
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        1,
    );
    assert!(parse_information_register_owner_fields(&duplicate_direct_uuid, &header).is_none());
    let scalar_nested_item = raw.replacen(
        "{11111111-1111-4111-8111-111111111112,0}",
        "{11111111-1111-4111-8111-111111111112,1,{junk}}",
        1,
    );
    assert!(parse_information_register_owner_fields(&scalar_nested_item, &header).is_none());
    let synthetic_aggregate_collection = raw.replacen(
        "{11111111-1111-4111-8111-111111111112,0}",
        "{11111111-1111-4111-8111-111111111112,2,{{9,0},{9,1}}}",
        1,
    );
    assert!(
        parse_information_register_owner_fields(&synthetic_aggregate_collection, &header).is_none()
    );
    let duplicate_direct_object = raw.replacen(
        "{11111111-1111-4111-8111-111111111112,0}",
        "{11111111-1111-4111-8111-111111111112,2,\
{{9,{0}},0},{{9,{0}},0}}",
        1,
    );
    assert!(parse_information_register_owner_fields(&duplicate_direct_object, &header).is_none());
    let mixed_collection = raw.replacen(
        "{11111111-1111-4111-8111-111111111112,0}",
        "{11111111-1111-4111-8111-111111111112,2,\
aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,{9,1}}",
        1,
    );
    assert!(parse_information_register_owner_fields(&mixed_collection, &header).is_none());
    let wrong_collection_section_count = raw.replacen(
        ",6,{11111111-1111-4111-8111-111111111111,0}",
        ",7,{11111111-1111-4111-8111-111111111111,0}",
        1,
    );
    assert!(
        parse_information_register_owner_fields(&wrong_collection_section_count, &header).is_none()
    );
    let synonym_trailing_junk =
        raw.replacen("{1,\"en\",\"Prices\"}", "{1,\"en\",\"Prices\",junk}", 1);
    assert!(parse_information_register_owner_fields(&synonym_trailing_junk, &header).is_none());
    let comment_trailing_junk =
        raw.replacen("\"owner comment\",0,0", "\"owner comment\"junk,0,0", 1);
    assert!(parse_information_register_owner_fields(&comment_trailing_junk, &header).is_none());

    let mut wrong_header = header.clone();
    wrong_header.name = "OtherPrices".to_string();
    assert!(parse_information_register_owner_fields(&raw, &wrong_header).is_none());
    wrong_header = header.clone();
    wrong_header.synonyms = vec![("en".to_string(), "Other prices".to_string())];
    assert!(parse_information_register_owner_fields(&raw, &wrong_header).is_none());
    wrong_header = header.clone();
    wrong_header.comment = "other comment".to_string();
    assert!(parse_information_register_owner_fields(&raw, &wrong_header).is_none());
}

#[test]
fn parses_information_register_owner_localized_values_exactly_and_in_order() {
    assert_eq!(
        parse_information_register_owner_localized_value(r#"{2,"en","English","ru","Russian"}"#),
        Some(vec![
            ("en".to_string(), "English".to_string()),
            ("ru".to_string(), "Russian".to_string()),
        ])
    );
    for invalid in [
        r#"{1,"en","English","ru","Russian"}"#,
        r#"{2,"en","English"}"#,
        r#"{1,"en"junk,"English"}"#,
        r#"{1,"en","English",junk}"#,
        r#"{2,"en","English","en","Duplicate"}"#,
        r##"{"#",87024738-fc2a-4436-ada1-df79d395c424,{0}}"##,
        "{18446744073709551615}",
    ] {
        assert!(
            parse_information_register_owner_localized_value(invalid).is_none(),
            "localized value was accepted: {invalid}"
        );
    }
}

#[test]
fn rejects_task_code33_as_information_register_owner_shape() {
    let task_uuid = "11111111-1111-4111-8111-111111111111";
    let task = format!(
        "{{1,{{33,{{3,{{1,0,{task_uuid}}},\"ExecutorTask\",{{1,\"en\",\"Executor task\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},\
0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0}},\
6,{{11111111-1111-4111-8111-111111111112,0}},{{11111111-1111-4111-8111-111111111113,0}},\
{{11111111-1111-4111-8111-111111111114,0}},{{11111111-1111-4111-8111-111111111115,0}},\
{{11111111-1111-4111-8111-111111111116,0}},{{11111111-1111-4111-8111-111111111117,0}}}}"
    );
    let header = parse_metadata_header_from_text(&task, task_uuid).unwrap();

    assert!(parse_information_register_owner_fields(&task, &header).is_none());
}

fn information_register_common_child_for_test(child_uuid: &str) -> String {
    format!(
        "{{27,{{2,{{3,{{1,0,{child_uuid}}},\"Value\",{{1,\"en\",\"Value\"}},\"comment\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}}},0,{{0}},{{1,\"en\",\"Tip\"}},0,\"\",0,{{\"U\"}},{{\"U\"}},0,00000000-0000-0000-0000-000000000000,2,1,{{5006,0}},{{3,0,0}},{{0,0}},1,{{1,\"en\",\"Edit\"}},{{\"B\",1}},1,2,1}}"
    )
}

fn information_register_child_header_for_test(child_uuid: &str) -> MetadataHeader {
    MetadataHeader {
        uuid: child_uuid.to_string(),
        name: "Value".to_string(),
        synonyms: vec![("en".to_string(), "Value".to_string())],
        comment: "comment".to_string(),
    }
}

#[test]
fn information_register_design_time_ref_uses_typed_generated_owner_kinds() {
    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let nil_uuid = "00000000-0000-0000-0000-000000000000";
    let raw = format!(r##"{{"#",{DESIGN_TIME_REF_TYPE_UUID},{{0,{owner_uuid},{nil_uuid}}}}}"##);
    let object_refs = BTreeMap::new();

    for kind in [
        "Catalog",
        "Document",
        "Enum",
        "ExchangePlan",
        "ChartOfAccounts",
        "ChartOfCharacteristicTypes",
        "ChartOfCalculationTypes",
        "BusinessProcess",
        "Task",
    ] {
        let type_index = BTreeMap::from([(owner_uuid.to_string(), format!("cfg:{kind}Ref.Owner"))]);
        assert_eq!(
            parse_information_register_design_time_ref(&raw, &type_index, &object_refs),
            Some(format!("{kind}.Owner.EmptyRef")),
            "{kind}"
        );
    }

    let hostile_type_index =
        BTreeMap::from([(owner_uuid.to_string(), "cfg:UnknownRef.Owner".to_string())]);
    assert!(
        parse_information_register_design_time_ref(&raw, &hostile_type_index, &object_refs)
            .is_none()
    );
}

#[test]
fn external_enum_design_time_value_requires_exact_owner_and_value_without_conflicts() {
    use super::extension::ResolvedIndexes;

    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let value_uuid = "22222222-2222-4222-8222-222222222222";
    let wrong_owner_uuid = "33333333-3333-4333-8333-333333333333";
    let owner = "Enum.Status";
    let value = "Enum.Status.EnumValue.Active";
    let qualified = metadata_owner_value_reference_key(owner, value_uuid);
    let wrong_qualified = metadata_owner_value_reference_key("Enum.Other", value_uuid);
    let base = ResolvedIndexes {
        type_index: BTreeMap::from([(owner_uuid.to_owned(), "cfg:EnumRef.Status".to_owned())]),
        object_refs: BTreeMap::from([(value_uuid.to_owned(), value.to_owned())]),
        ..ResolvedIndexes::default()
    };
    let empty = BTreeMap::new();
    let resolve = |base: &ResolvedIndexes, local: &BTreeMap<String, String>| {
        external_enum_design_time_value(owner, owner_uuid, value_uuid, &empty, local, base)
    };
    assert_eq!(resolve(&base, &empty).as_deref(), Some(value));
    assert!(external_enum_design_time_value(
        owner,
        wrong_owner_uuid,
        value_uuid,
        &empty,
        &empty,
        &base,
    )
    .is_none());
    let mut changed = base.clone();
    changed.object_refs = BTreeMap::from([(qualified.clone(), value.to_owned())]);
    assert_eq!(resolve(&changed, &empty).as_deref(), Some(value));
    changed.object_refs.insert(
        value_uuid.to_owned(),
        "Enum.Status.EnumValue.Closed".to_owned(),
    );
    assert!(resolve(&changed, &empty).is_none());
    let mut changed = base.clone();
    changed.object_refs.insert(
        wrong_qualified.clone(),
        "Enum.Other.EnumValue.Active".to_owned(),
    );
    assert!(resolve(&changed, &empty).is_none());
    let conflict = BTreeMap::from([(wrong_qualified, "Enum.Other.EnumValue.Active".to_owned())]);
    assert!(resolve(&base, &conflict).is_none());
    let mut changed = base.clone();
    changed.object_refs.insert(
        value_uuid.to_owned(),
        "Enum.Other.EnumValue.Active".to_owned(),
    );
    assert!(resolve(&changed, &empty).is_none());
    let mut changed = base.clone();
    changed.object_refs.clear();
    assert!(resolve(&changed, &empty).is_none());
}

#[test]
fn parses_information_register_choice_form_reference_variants_fail_closed() {
    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let form_uuid = "22222222-2222-4222-8222-222222222222";
    let wrong_kind_uuid = "33333333-3333-4333-8333-333333333333";
    let unknown_uuid = "44444444-4444-4444-8444-444444444444";
    let other_owner_form_uuid = "55555555-5555-4555-8555-555555555555";
    let mut type_index = BTreeMap::new();
    let object_refs = BTreeMap::new();
    let mut form_refs = BTreeMap::new();
    type_index.insert(
        owner_uuid.to_string(),
        "cfg:CatalogRef.Products".to_string(),
    );
    form_refs.insert(
        form_uuid.to_string(),
        FormSourceReference {
            relative_path: PathBuf::from("Catalogs/Products/Forms/Choice.xml"),
            kind: "Form",
        },
    );
    form_refs.insert(
        wrong_kind_uuid.to_string(),
        FormSourceReference {
            relative_path: PathBuf::from("Catalogs/Products/Templates/Choice.xml"),
            kind: "Template",
        },
    );
    form_refs.insert(
        other_owner_form_uuid.to_string(),
        FormSourceReference {
            relative_path: PathBuf::from("Catalogs/OtherProducts/Forms/Choice.xml"),
            kind: "Form",
        },
    );

    assert!(matches!(
        parse_information_register_choice_form(
            form_uuid,
            &type_index,
            &object_refs,
            &form_refs,
        ),
        Some(MetadataChoiceForm::Reference(ref value))
            if value == "Catalog.Products.Form.Choice"
    ));
    let typed = format!("{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{0,{owner_uuid},{form_uuid}}}}}");
    assert!(matches!(
        parse_information_register_choice_form(&typed, &type_index, &object_refs, &form_refs),
        Some(MetadataChoiceForm::Reference(ref value))
            if value == "Catalog.Products.Form.Choice"
    ));
    assert!(parse_information_register_choice_form(
        unknown_uuid,
        &type_index,
        &object_refs,
        &form_refs,
    )
    .is_none());
    assert!(
        parse_information_register_choice_form(
            wrong_kind_uuid,
            &type_index,
            &object_refs,
            &form_refs,
        )
        .is_none()
    );
    let other_owner =
        format!("{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{0,{owner_uuid},{other_owner_form_uuid}}}}}");
    assert!(parse_information_register_choice_form(
        &other_owner,
        &type_index,
        &object_refs,
        &form_refs,
    )
    .is_none());
    assert!(
        parse_information_register_choice_form(
            &typed.replace(DESIGN_TIME_REF_TYPE_UUID, FIXED_ARRAY_TYPE_UUID),
            &type_index,
            &object_refs,
            &form_refs,
        )
        .is_none()
    );
}

#[test]
fn information_register_typed_envelopes_require_exact_platform_type_ids() {
    let owner_uuid = "11111111-1111-4111-8111-111111111111";
    let value_uuid = "22222222-2222-4222-8222-222222222222";
    let foreign_type_uuid = "33333333-3333-4333-8333-333333333333";
    let mut type_index = BTreeMap::new();
    let mut object_refs = BTreeMap::new();
    type_index.insert(owner_uuid.to_string(), "cfg:EnumRef.Status".to_string());
    object_refs.insert(
        value_uuid.to_string(),
        "Enum.Status.EnumValue.Active".to_string(),
    );
    let payload = format!("{{0,{owner_uuid},{value_uuid}}}");
    let design_time_ref = format!("{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{payload}}}");

    assert!(matches!(
        parse_information_register_choice_parameter_value(
            &design_time_ref,
            &type_index,
            &object_refs,
        ),
        Some(MetadataChoiceParameterValue::DesignTimeRef(ref value))
            if value == "Enum.Status.EnumValue.Active"
    ));
    assert!(
        parse_information_register_choice_parameter_value(
            &format!("{{\"#\",{foreign_type_uuid},{payload}}}"),
            &type_index,
            &object_refs,
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameter_value(
            &format!("{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{1,{design_time_ref}}}}}"),
            &type_index,
            &object_refs,
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameter_value(
            &format!("{{\"#\",{FIXED_ARRAY_TYPE_UUID},{payload}}}"),
            &type_index,
            &object_refs,
        )
        .is_none()
    );
    let wrong_inner = format!("{{\"#\",{foreign_type_uuid},{payload}}}");
    assert!(
        parse_information_register_choice_parameter_value(
            &format!("{{\"#\",{FIXED_ARRAY_TYPE_UUID},{{1,{wrong_inner}}}}}"),
            &type_index,
            &object_refs,
        )
        .is_none()
    );
    assert!(
        parse_information_register_fill_value(
            &format!("{{\"#\",{foreign_type_uuid},{payload}}}"),
            &type_index,
            &object_refs,
        )
        .is_none()
    );
}

#[test]
fn information_register_collection_counts_fail_closed_on_overflow() {
    let max = usize::MAX;
    let uuid = "22222222-2222-4222-8222-222222222222";
    let body = information_register_common_child_for_test(uuid)
        .replace(r#"{1,"en","Tip"}"#, &format!("{{{max}}}"));
    assert!(dimension_for_test(&format!("{{6,{body},1,0,2,0,1}}"), uuid).is_none());
    assert!(
        parse_information_register_choice_parameter_links(
            &format!("{{5006,{max}}}"),
            "InformationRegister",
            "Rates",
            &BTreeMap::new(),
            false,
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameter_links(
            &format!("{{5006,1,\"Link\",{max},{{0}},0}}"),
            "InformationRegister",
            "Rates",
            &BTreeMap::new(),
            false,
        )
        .is_none()
    );
    assert!(
        parse_information_register_link_by_type(
            &format!("{{3,{max},0}}"),
            "InformationRegister",
            "Rates",
            &BTreeMap::new(),
            false,
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameters(
            &format!("{{0,{max}}}"),
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameter_value(
            &format!("{{\"#\",{FIXED_ARRAY_TYPE_UUID},{{{max}}}}}"),
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .is_none()
    );
}

#[test]
fn information_register_type_index_checks_the_stored_header_and_pattern() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let type_id = "33333333-3333-4333-8333-333333333333";
    let types = BTreeMap::from([(type_id.to_owned(), "cfg:DefinedType.Kind".to_owned())]);
    let header = information_register_child_header_for_test(uuid);
    let read = |body: &str| {
        let record = format!("{{9,{body},1,0,0,1,1,1}}");
        let marker = record.find(&format!("{{1,0,{uuid}}}")).unwrap();
        parse_information_register_child_value_types(&record, marker, &header, "Dimension", &types)
    };
    let v3 = information_register_common_child_for_test(uuid).replace(
        r#"{"B"}"#,
        &format!(r##"{{"#",{type_id}}},{{"S",12,2}},{{"D","T"}}"##),
    );
    let v2 = v3
        .replacen("{3,{1,0,", "{2,{1,0,", 1)
        .replacen("000000000000,0}", "000000000000}", 1);
    let expected = Some(vec![
        ConstantValueType::String {
            length: Some(12),
            allowed_length_flag: 2,
        },
        ConstantValueType::DateTime {
            date_fractions: "Time",
        },
        ConstantValueType::ReferenceTypeSet {
            reference: "cfg:DefinedType.Kind".to_owned(),
        },
    ]);
    assert_eq!(read(&v3), expected);
    assert_eq!(read(&v2), expected);
    for invalid in [
        v3.replacen("{2,{3,", "{1,{3,", 1),
        v3.replacen("{2,{3,", "{2,{2,", 1),
        v2.replacen("{2,{2,", "{2,{3,", 1),
        v3.replacen(r#""T"}}}"#, r#""T"}},0}"#, 1),
        v3.replace("comment", "other"),
        v3.replace("Pattern", "Unknown"),
    ] {
        assert!(read(&invalid).is_none(), "{invalid}");
    }
}

#[test]
fn information_register_type_index_rejects_unverified_members() {
    let types = BTreeMap::new();
    let parse = |pattern: &str| parse_information_register_type_pattern(pattern, &types);
    assert_eq!(parse(r#"{"Pattern"}"#), Some(vec![]));
    for invalid in [
        r#"{"B",1}"#,
        r#"{"S",8,3}"#,
        r#"{"N",8,0,2}"#,
        r#"{"R",4,2}"#,
        r#"{"D","?"}"#,
        r#"{"D","D",0}"#,
        r#"{"L"}"#,
        r##"{"#",474c3bf6-08b5-4ddc-a2ad-989cedf11583,0}"##,
    ] {
        let pattern = format!(r#"{{"Pattern",{{"B"}},{invalid}}}"#);
        assert!(parse(&pattern).is_none(), "{pattern}");
    }
}

#[test]
fn information_register_type_index_retains_its_attribute_boundary() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let common = information_register_common_child_for_test(uuid);
    let header = information_register_child_header_for_test(uuid);
    let read = |revision: &str| {
        let row = format!("{{{revision},{common},0,1,1}}");
        let fields = split_1c_braced_fields(&row, 0).unwrap();
        parse_information_register_child_value_types_from_fields(
            &fields,
            &header,
            "Attribute",
            &BTreeMap::new(),
        )
    };
    assert!(read("4").is_some());
    assert!(read("3").is_none());
}

fn dimension_for_test(record: &str, uuid: &str) -> Option<ibcmd_ir::IrObject> {
    decode_information_register_dimension(
        (record, &split_1c_braced_fields(record, 0)?),
        &information_register_child_header_for_test(uuid),
        "Rates",
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        false,
    )
}

#[test]
fn information_register_dimension_links_require_known_standard_attribute_markers() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let common = information_register_common_child_for_test(uuid);
    let accepts = |empty: &str, link: &str| {
        let body = common.replace(empty, link);
        dimension_for_test(&format!("{{9,{body},1,0,0,1,1,1}}"), uuid).is_some()
    };
    for (segment, name) in [
        ("{-2}", Some("Period")),
        ("{-3}", Some("Recorder")),
        ("{-4}", Some("LineNumber")),
        ("{-5}", Some("Active")),
        ("{-6}", None),
        ("{-02}", None),
    ] {
        let choice = format!(r#"{{5006,1,"Filter.Value",1,{segment},0}}"#);
        let by_type = format!("{{3,1,{segment},0}}");
        assert_eq!(accepts("{5006,0}", &choice), name.is_some(), "{choice}");
        assert_eq!(accepts("{3,0,0}", &by_type), name.is_some(), "{by_type}");
        assert_eq!(
            parse_information_register_data_path(
                &[segment],
                "InformationRegister",
                "Rates",
                &BTreeMap::new(),
                false,
            ),
            name.map(|name| format!("InformationRegister.Rates.StandardAttribute.{name}")),
            "{segment}"
        );
    }
}

#[test]
fn information_register_data_paths_keep_foreign_dimension_references_raw() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let path = "InformationRegister.Rates.Dimension.Value";
    let refs = BTreeMap::from([(uuid.to_owned(), path.to_owned())]);
    let segment = format!("{{0,{uuid}}}");
    let resolve = |owner: &str, field: &str| {
        parse_information_register_data_path(&[field], "InformationRegister", owner, &refs, false)
    };
    assert_eq!(resolve("Rates", &segment).as_deref(), Some(path));
    assert_eq!(resolve("Prices", &segment), Some(format!("0:{uuid}")));
    assert_eq!(resolve("Rates", "{0}").as_deref(), Some("0"));
}

#[test]
fn information_register_indexes_read_both_stored_attribute_bodies() {
    let uuid = "22222222-2222-4222-8222-222222222222";
    let header = information_register_child_header_for_test(uuid);
    let current = information_register_common_child_for_test(uuid);
    let old = current
        .replacen("{27,", "{25,", 1)
        .replace(",1,2,1}", ",1}");
    let incomplete = format!("{}}}", old.strip_suffix(",1}").unwrap());
    let read = |body: &str| {
        let record = format!("{{9,{body},1,0,0,1,1,1}}");
        let marker = record.find(&format!("{{1,0,{uuid}}}")).unwrap();
        let types = parse_information_register_child_value_types(
            &record,
            marker,
            &header,
            "Dimension",
            &BTreeMap::new(),
        );
        let master = parse_information_register_dimension_payload(
            &record,
            marker,
            &header,
            "Rates",
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            false,
        );
        (
            is_offset_inside_attribute_body(&record, marker),
            types,
            master,
        )
    };
    let expected = read(&current);
    assert!(expected.0);
    assert!(expected.1.is_some());
    assert_eq!(expected.2, Some(true));
    assert_eq!(read(&old), expected);
    assert_eq!(read(&incomplete), (false, None, None));
    assert_eq!(read(&old.replace("{3,0,0}", "{3,0,1}")).2, None);
}

#[test]
fn information_register_master_index_respects_wrapper_revisions() {
    use ibcmd_format_schema::{
        ObjectKind, ProfileId, ResolvedSchema, basic_db_object as db, basic_feature as feature,
        basic_register, information_register as register,
    };
    let uuid = "22222222-2222-4222-8222-222222222222";
    let common = information_register_common_child_for_test(uuid);
    let decode = |rev: &str, tail: &str| {
        let record = format!("{{{rev},{common},{tail}}}");
        let dimension = dimension_for_test(&record, uuid)?;
        let schema = ResolvedSchema::resolve_cached(
            ObjectKind::InformationRegisterDimension,
            ProfileId::V8_3_27,
        );
        let value = |id| {
            let field = schema.field(id)?;
            let text = match dimension.get(id) {
                Some(value) => value.as_str()?,
                None => field.xml.default_xml?,
            };
            let ibcmd_format_schema::ValueKind::Enum(values) = field.value_kind else {
                return None;
            };
            values.from_xml(Some(text))?.xml
        };
        Some((
            dimension.get(register::F_MASTER)?.as_bool()?,
            dimension
                .get(basic_register::F_DENY_INCOMPLETE_VALUES)?
                .as_bool()?,
            value(feature::F_INDEXING)?,
            dimension.get(register::F_MAIN_FILTER)?.as_bool()?,
            value(feature::F_FULL_TEXT_SEARCH)?,
            value(db::F_DATA_HISTORY)?,
            value(register::F_TYPE_REDUCTION_MODE)?,
        ))
    };
    assert_eq!(
        decode("6", "1,0,2,0,1"),
        Some((
            true,
            false,
            "IndexWithAdditionalOrder",
            false,
            "Use",
            "Use",
            "TransformValues"
        ))
    );
    assert_eq!(
        decode("9", "0,1,1,1,0,0"),
        Some((
            false,
            true,
            "Index",
            true,
            "DontUse",
            "DontUse",
            "TransformValues"
        ))
    );
    assert_eq!(
        decode("10", "1,1,0,0,0,1,1"),
        Some((
            true,
            true,
            "DontIndex",
            false,
            "DontUse",
            "Use",
            "DeleteData"
        ))
    );
    for malformed in [
        "2,0,2,0,1",
        "1,2,2,0,1",
        "1,0,3,0,1",
        "1,0,2,2,1",
        "1,0,2,0,2",
        "1,0,2,0,1,1",
    ] {
        assert!(decode("6", malformed).is_none(), "{malformed}");
    }
}

#[test]
fn information_register_first_master_accepts_deny_and_refuses_unknown_modes() {
    let child_uuid = "22222222-2222-4222-8222-222222222222";
    let common = information_register_common_child_for_test(child_uuid);
    use ibcmd_format_schema::information_register::{F_MASTER, F_TYPE_REDUCTION_MODE};
    let decode = |mode: &str| {
        let record = format!("{{10,{common},1,0,0,1,1,1,{mode}}}");
        dimension_for_test(&record, child_uuid)
    };
    let first = decode("2").unwrap();
    assert_eq!(
        first.get(F_TYPE_REDUCTION_MODE).unwrap().as_str(),
        Some("Deny")
    );
    let master = first.get(F_MASTER).unwrap().as_bool().unwrap();
    assert!(master);
    let scan = [
        Some(("First".to_string(), master)),
        Some(("Next".to_string(), true)),
    ];
    assert_eq!(
        information_register_known_master_dimension_prefix(&scan, 2, 2),
        Some(vec!["First".to_string(), "Next".to_string()])
    );
    assert!(decode("3").is_none());
    assert!(decode("02").is_none());
}

#[test]
fn information_register_child_payload_fails_closed_on_shape_errors() {
    let child_uuid = "22222222-2222-4222-8222-222222222222";
    let common = information_register_common_child_for_test(child_uuid);
    let unrelated_code9 = format!("{{9,{common},1,0,0,1,1,1,0,0}}");
    assert!(dimension_for_test(&unrelated_code9, child_uuid).is_none());

    assert!(
        parse_information_register_choice_parameter_links(
            "{5006,1,\"Broken\",2,{0},0}",
            "InformationRegister",
            "Rates",
            &BTreeMap::new(),
            false,
        )
        .is_none()
    );
    assert!(
        parse_information_register_choice_parameters(
            "{0,2,\"OnlyOne\",{\"B\",1}}",
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .is_none()
    );
    assert!(
        parse_information_register_fill_value(
            "{\"#\",66666666-6666-4666-8666-666666666666,{0,77777777-7777-4777-8777-777777777777,88888888-8888-4888-8888-888888888888}}",
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .is_none()
    );
}

#[test]
fn ignores_report_and_indexes_task_rows_in_generated_type_index() {
    let report_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let report_object_type_id = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    // `20` with its header at index 3 is the platform 8.5 report record
    // (8.5.1.1150 BSP), whose object type is indexed like the 8.3.27 `19`.
    let report_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{20,{report_object_type_id},cccccccc-cccc-4ccc-cccc-cccccccccccc,\r\n{{0,\r\n{{3,\r\n{{1,0,{report_uuid}}},\"SalesReport\",{{1,\"en\",\"Sales report\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let task_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let task_object_type_id = "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee";
    let task_ref_type_id = "ffffffff-ffff-4fff-ffff-ffffffffffff";
    let task_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{33,\r\n{{3,\r\n{{1,0,{task_uuid}}},\"Task\",{{1,\"en\",\"Task\"}},\"\"}},0,{task_object_type_id},11111111-1111-4111-8111-111111111111,{task_ref_type_id}}}\r\n}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: report_uuid.to_string(),
            part_no: 0,
            data_size: report_blob.len() as i64,
            binary_hex: encode_hex_for_test(&report_blob),
        },
        ConfigRow {
            file_name: task_uuid.to_string(),
            part_no: 0,
            data_size: task_blob.len() as i64,
            binary_hex: encode_hex_for_test(&task_blob),
        },
    ];

    let index = build_metadata_type_index(&rows);

    assert_eq!(
        index.get(report_object_type_id).map(String::as_str),
        Some("cfg:ReportObject.SalesReport")
    );
    assert_eq!(
        index.get(task_object_type_id).map(String::as_str),
        Some("cfg:TaskObject.Task")
    );
    assert_eq!(
        index.get(task_ref_type_id).map(String::as_str),
        Some("cfg:TaskRef.Task")
    );
}

#[test]
fn legacy_source_asset_bridge_normalizes_root_version_without_claiming_migration() {
    let v21 = MssqlLegacyAdapter::from_legacy_selector(InfobaseConfigSourceVersion::V2_21);
    assert_eq!(
        String::from_utf8(
            source_assets::normalize_legacy_source_asset_xml_version_bytes(
                br#"<Object version="2.20"/>"#,
                v21.xml_dialect(),
            )
        )
        .unwrap(),
        r#"<Object version="2.21"/>"#
    );
    let v20 = MssqlLegacyAdapter::from_legacy_selector(InfobaseConfigSourceVersion::V2_20);
    assert_eq!(
        String::from_utf8(
            source_assets::normalize_legacy_source_asset_xml_version_bytes(
                br#"<Object version="2.21"/>"#,
                v20.xml_dialect(),
            )
        )
        .unwrap(),
        r#"<Object version="2.20"/>"#
    );
}

fn flat_configuration_family(family_uuid: &str, child_uuids: &[&str]) -> String {
    let mut fields = vec![family_uuid.to_string(), child_uuids.len().to_string()];
    fields.extend(child_uuids.iter().map(|uuid| (*uuid).to_string()));
    format!("{{{}}}", fields.join(","))
}

fn flat_configuration_code67_text(
    uuid: &str,
    class_ids: &[&str],
    object_ids: &[&str],
    families: &[Vec<String>],
) -> String {
    assert_eq!(class_ids.len(), 7);
    assert_eq!(object_ids.len(), 7);
    assert_eq!(families.len(), 7);
    assert!(families.iter().all(|families| !families.is_empty()));

    let zero_uuid = "00000000-0000-0000-0000-000000000000";
    let contained = (0..7)
        .map(|index| {
            let marker = format!("{{1,0,{}}}", object_ids[index]);
            let prefix = if index == 0 {
                let header = format!(
                    "{{0,{{3,{marker},\"DemoApp\",{{1,\"en\",\"Demo app\"}},\"\",0,0,{zero_uuid},0}}}}"
                );
                format!("{{67,{header}}}")
            } else {
                format!("{{{marker}}}")
            };
            let mut payload_fields = vec![
                "1".to_string(),
                prefix,
                families[index].len().to_string(),
            ];
            payload_fields.extend(families[index].iter().cloned());
            format!(
                "{{{},{{{}}}}}",
                class_ids[index],
                payload_fields.join(",")
            )
        })
        .collect::<Vec<_>>();
    let mut root_fields = vec!["2".to_string(), format!("{{{uuid}}}"), "7".to_string()];
    root_fields.extend(contained);
    // Evidenced native root-control tail: `{1,"",""}` marker plus an opaque
    // signed body checksum (see `classify_configuration_root_footer`).
    root_fields.push(r#"{{1,"",""},{-1648891888}}"#.to_string());
    format!("{{{}}}", root_fields.join(","))
}

fn flat_configuration_fixture() -> (String, String, BTreeMap<String, String>) {
    let uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let class_ids = [
        "10000000-0000-4000-8000-000000000001",
        "10000000-0000-4000-8000-000000000002",
        "10000000-0000-4000-8000-000000000003",
        "10000000-0000-4000-8000-000000000004",
        "10000000-0000-4000-8000-000000000005",
        "10000000-0000-4000-8000-000000000006",
        "10000000-0000-4000-8000-000000000007",
    ];
    let object_ids = [
        "20000000-0000-4000-8000-000000000001",
        "20000000-0000-4000-8000-000000000002",
        "20000000-0000-4000-8000-000000000003",
        "20000000-0000-4000-8000-000000000004",
        "20000000-0000-4000-8000-000000000005",
        "20000000-0000-4000-8000-000000000006",
        "20000000-0000-4000-8000-000000000007",
    ];
    let document_second = "40000000-0000-4000-8000-000000000001";
    let document_first = "40000000-0000-4000-8000-000000000002";
    let language = "40000000-0000-4000-8000-000000000003";
    let families = vec![
        vec![
            flat_configuration_family(
                "30000000-0000-4000-8000-000000000001",
                &[document_second, document_first],
            ),
            flat_configuration_family("30000000-0000-4000-8000-000000000002", &[language]),
        ],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000003",
            &[],
        )],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000004",
            &[],
        )],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000005",
            &[],
        )],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000006",
            &[],
        )],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000007",
            &[],
        )],
        vec![flat_configuration_family(
            "30000000-0000-4000-8000-000000000008",
            &[],
        )],
    ];
    let text = flat_configuration_code67_text(uuid, &class_ids, &object_ids, &families);
    let object_refs = BTreeMap::from([
        (document_second.to_string(), "Document.Second".to_string()),
        (document_first.to_string(), "Document.First".to_string()),
        (language.to_string(), "Language.English".to_string()),
    ]);
    (uuid.to_string(), text, object_refs)
}

#[test]
fn root_audit_corrects_only_known_families_from_valid_sections() {
    use ibcmd_format_schema::configuration_root::DOCUMENT_CLASS_ID;
    let (uuid, text, refs) = flat_configuration_fixture();
    let text = text.replace(
        "30000000-0000-4000-8000-000000000001",
        &DOCUMENT_CLASS_ID.to_ascii_uppercase(),
    );
    let row = |file_name, text| MetadataTextRow {
        file_name,
        text,
        object_code: None,
        header: None,
        kind: None,
        folder: None,
    };
    let mut audit = MetadataTextRowsAudit::default();
    audit.rows.push(row(uuid, text.replacen("},7,", "},6,", 1)));
    for id in refs.keys() {
        audit.rows.push(row(id.clone(), String::new()));
        audit
            .misses
            .insert(id.clone(), MetadataExtractionMissReason::Family);
    }
    // An incomplete section list cannot repair a missing family classification.
    assert_ne!(audit.rows[0].text, text);
    correct_metadata_kinds_from_root(&mut audit);
    assert_eq!(audit.misses.len(), refs.len());

    audit.rows[0].text = text;
    correct_metadata_kinds_from_root(&mut audit);
    for row in &audit.rows[1..] {
        let known = refs[&row.file_name].starts_with("Document.");
        assert_eq!(row.kind.as_deref(), known.then_some("Document"));
        assert_eq!(row.folder, known.then_some("Documents"));
        assert_eq!(audit.misses.contains_key(&row.file_name), !known);
    }
}

#[test]
fn configuration_root_probe_checks_the_whole_tag_with_and_without_brace_jumps() {
    let (uuid, root, _) = flat_configuration_fixture();
    let root = root.replace("Demo app", &"x".repeat(ibcmd_1c_text::BRACE_JUMPS_MIN_TEXT));
    let spaced = root.replacen("{2,", "\r\n{ 2 \t,", 1);
    let other = root.replacen("{2,", "{20,", 1);
    let check = || {
        assert_eq!(
            configuration_root_envelope_identity(&spaced).as_deref(),
            Some(uuid.as_str())
        );
        assert!(parse_configuration_root_layout(&spaced, &uuid).is_some());
        assert!(configuration_root_envelope_identity(&other).is_none());
        assert!(parse_configuration_root_layout(&other, &uuid).is_none());
    };
    check();
    let _jumps = register_brace_jumps([spaced.as_str(), other.as_str()]);
    check();
}

#[test]
fn configuration_reference_requires_identity_and_exact_root_slots() {
    let identity = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let object_uuid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let zero_uuid = "00000000-0000-0000-0000-000000000000";
    let child = r#"{cccccccc-cccc-4ccc-8ccc-cccccccccccc,{0,{3,{1,0,$OBJECT},"DemoApp",{0},"",0,0,$ZERO,0}}}"#
        .replace("$OBJECT", object_uuid)
        .replace("$ZERO", zero_uuid);
    // Both evidenced root-control tails must be accepted: the bare
    // db-resident tail and the checksummed CF tail (see
    // `classify_configuration_root_footer`).
    let bare_footer = format!(r#"{{2,{{{identity}}},1,{child},{{{{0,"",""}}}}}}"#);
    let checksummed_footer =
        format!(r#"{{2,{{{identity}}},1,{child},{{{{1,"",""}},{{-1648891888}}}}}}"#);

    for configuration in [&bare_footer, &checksummed_footer] {
        assert_eq!(
            parse_configuration_reference_text(configuration),
            Some("DemoApp".to_string())
        );
        assert_eq!(
            parse_configuration_reference_text_for_row(configuration, identity),
            Some("DemoApp".to_string())
        );
        assert!(
            parse_configuration_reference_text_for_row(
                configuration,
                "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            )
            .is_none()
        );
    }

    let extended_catalog = r#"{2,{11,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,{0,{3,{1,0,$OBJECT},"Lines",{0},"",0,0,$ZERO,0}},0,0,0},5}"#
        .replace("$OBJECT", object_uuid)
        .replace("$ZERO", zero_uuid);
    assert!(parse_configuration_reference_text(&extended_catalog).is_none());
    assert!(parse_configuration_reference_text_for_row(&extended_catalog, identity).is_none());

    let missing_tail = format!("{{2,{{{identity}}},1,{child}}}");
    let wrong_count = format!(r#"{{2,{{{identity}}},2,{child},{{{{0,"",""}}}}}}"#);
    let mixed_identity = format!(
        r#"{{2,{{{identity},dddddddd-dddd-4ddd-8ddd-dddddddddddd}},1,{child},{{{{0,"",""}}}}}}"#
    );
    // The simplified root shape formerly used by synthetic fixtures: a
    // declared section count with neither the matching section slots nor any
    // root-control tail. Never evidenced; must stay rejected.
    let simplified_nested = format!("{{2,{{{identity}}},7,{child}}}");
    let zero_sections = format!(r#"{{2,{{{identity}}},0,{{{{0,"",""}}}}}}"#);
    // Footer shapes outside the two evidenced tails must fail closed.
    let zero_marker_with_checksum =
        format!(r#"{{2,{{{identity}}},1,{child},{{{{0,"",""}},{{-1648891888}}}}}}"#);
    let checksummed_marker_without_checksum =
        format!(r#"{{2,{{{identity}}},1,{child},{{{{1,"",""}}}}}}"#);
    let non_numeric_checksum = format!(r#"{{2,{{{identity}}},1,{child},{{{{1,"",""}},{{"x"}}}}}}"#);
    let garbage_footer = format!("{{2,{{{identity}}},1,{child},{{0}}}}");
    for malformed in [
        missing_tail,
        wrong_count,
        mixed_identity,
        simplified_nested,
        zero_sections,
        zero_marker_with_checksum,
        checksummed_marker_without_checksum,
        non_numeric_checksum,
        garbage_footer,
    ] {
        assert!(
            parse_configuration_reference_text(&malformed).is_none(),
            "accepted malformed root: {malformed}"
        );
        assert!(
            parse_configuration_reference_text_for_row(&malformed, identity).is_none(),
            "accepted malformed root for row: {malformed}"
        );
    }
}

#[expect(
    clippy::needless_range_loop,
    reason = "moved verbatim in #559; cleanup later"
)]
fn flat_configuration_properties_text(
    code: u32,
    field_count: usize,
    replacements: &[(usize, &str)],
) -> (String, String) {
    let (uuid, text, _) = flat_configuration_fixture();
    let object_id = "20000000-0000-4000-8000-000000000001";
    let zero_uuid = "00000000-0000-0000-0000-000000000000";
    let mut fields = vec!["0".to_string(); field_count];
    fields[0] = code.to_string();
    fields[1] = format!(
        "{{0,{{3,{{1,0,{object_id}}},\"DemoApp\",{{1,\"en\",\"Demo app\"}},\"\",0,0,{zero_uuid},0}}}}"
    );
    if code == 68 && field_count > 60 {
        fields[60] = "1".to_string();
    }
    // An 8.5 tuple carries its four interface enumerations in members 61-68;
    // the one tuple on record (BSP 3.2.1.356) stores `6` in member 62.
    if code == 76 && field_count == 77 {
        fields[62] = "6".to_string();
        for index in 69..77 {
            fields[index] = zero_uuid.to_string();
        }
    }
    for (index, value) in replacements {
        fields[*index] = (*value).to_string();
    }
    let properties = format!("{{{}}}", fields.join(","));
    let start = text.find("{67,").unwrap();
    let end = scan_1c_braced_value(&text, start).unwrap();
    (
        uuid,
        format!("{}{}{}", &text[..start], properties, &text[end..]),
    )
}

#[test]
fn defined_type_index_preserves_generated_identity_and_ordered_leaves() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let generated = "22222222-2222-4222-8222-222222222222";
    let member = "33333333-3333-4333-8333-333333333333";
    let unknown = "44444444-4444-4444-8444-444444444444";
    let owner = "cfg:CatalogRef.Products";
    let key = "cfg:DefinedType.ProductOwner";
    // The reference index also sees partial headers, before body validation.
    for tail in ["", ",0,0,00000000-0000-0000-0000-000000000000,0"] {
        let text = format!(
            r##"{{1,{{0,{generated},55555555-5555-4555-8555-555555555555,{{3,{{1,0,{uuid}}},"ProductOwner",{{0}},""{tail}}},{{"Pattern",{{"#",{member}}},{{"B"}},{{"#",{unknown}}}}}}},0}}"##
        );
        let rows = [metadata_text_row_from_text(uuid, text).unwrap()];
        let mut types = build_metadata_type_indexes_from_texts(&rows);
        assert_eq!(types.references[generated], key);
        assert!(matches!(types.dcs[generated], DcsTypeResolution::KeepId));
        types.references.insert(member.to_owned(), owner.to_owned());
        let leaves = build_metadata_type_set_leaf_index_from_texts(&rows, &types.references);
        assert_eq!(
            leaves[key],
            [
                ConstantValueType::Reference {
                    reference: owner.to_owned(),
                },
                ConstantValueType::Boolean,
                ConstantValueType::TypeId {
                    type_id: unknown.to_owned(),
                },
            ]
        );
    }
}

#[test]
fn defined_type_index_distinguishes_empty_and_invalid_patterns_from_members() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    for pattern in [
        r#"{"Pattern"}"#,
        r#"{"Pattern",{"R",16,5}}"#,
        r#"{"Other"}"#,
    ] {
        let text = format!(
            r#"{{1,{{0,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,{{3,{{1,0,{uuid}}},"D",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},{pattern}}},0}}"#
        );
        let rows = [metadata_text_row_from_text(uuid, text).unwrap()];
        assert!(build_metadata_type_set_leaf_index_from_texts(&rows, &BTreeMap::new()).is_empty());
    }
}

#[test]
fn defined_type_index_requires_a_generated_pair_only_for_base_lookup() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let generated = "22222222-2222-4222-8222-222222222222";
    let value = "33333333-3333-4333-8333-333333333333";
    for (type_id, value_id, expected) in [
        (generated, value, Some(generated)),
        ("0", value, None),
        (generated, "0", None),
    ] {
        let text = format!(
            r#"{{1,{{0,{type_id},{value_id},{{3,{{1,0,{uuid}}},"D",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},{{"Pattern",{{"B"}}}}}},0}}"#
        );
        let row = metadata_text_row_from_text(uuid, text).unwrap();
        let fields = DefinedTypeIndexFields::from_row(&row).unwrap();
        assert_eq!(fields.generated_type_id(), expected);
        assert_eq!(
            fields.value_types(uuid, &BTreeMap::new()).unwrap(),
            [ConstantValueType::Boolean]
        );
        assert!(fields.value_types(value, &BTreeMap::new()).is_none());
    }
}

#[test]
fn configuration_root_reference_index_scopes_defined_types() {
    let uuid = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    let text = format!(
        "{{1,{{0,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,{{3,{{1,0,{uuid}}},\"OwnerType\",{{1,\"en\",\"Owner type\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},{{\"Pattern\",{{\"B\"}}}}}},0}}"
    );
    let rows = vec![metadata_text_row_from_text(uuid, text).unwrap()];
    let object_refs = build_metadata_object_reference_index_from_texts(&rows);
    assert!(!object_refs.contains_key(uuid));

    let configuration_refs =
        build_configuration_root_object_reference_index_from_texts(&rows, &object_refs);
    assert_eq!(
        configuration_refs.get(uuid).map(String::as_str),
        Some("DefinedType.OwnerType")
    );
    assert!(!object_refs.contains_key(uuid));
}

#[test]
fn common_attribute_additional_order_production_has_no_corpus_literals() {
    let production = include_str!("mod.rs");
    for forbidden in [
        "03f9d2d0-eae4-4098-a70e-4eb569b11fd9",
        "30031e74-e58a-44a2-98dd-fc8c950831c4",
        "НаименованиеЯзык1",
        "НаименованиеЯзык2",
        "CommonAttributes/НаименованиеЯзык1.xml",
        "CommonAttributes/НаименованиеЯзык2.xml",
    ] {
        assert!(
            !production.contains(forbidden),
            "production literal: {forbidden}"
        );
    }
}

#[test]
fn resolves_code27_tabular_section_attribute_reference() {
    let tabular_uuid = "11111111-2222-4222-8222-111111111111";
    let attribute_uuid = "33333333-4444-4444-8444-333333333333";
    let text = format!(
        "{{11,\r\n{{0,\r\n{{3,\r\n{{1,0,{tabular_uuid}}},\"Items\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}},\r\n{{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,1,\r\n{{0,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Amount\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Amount".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "DataProcessor",
        "SalesAssistant",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "DataProcessor.SalesAssistant.TabularSection.Items.Attribute.Amount"
    );
}

#[test]
fn resolves_non_dataprocessor_tabular_section_attribute_reference_from_attribute_list_marker() {
    let tabular_uuid = "11111111-2222-4222-8222-111111111111";
    let attribute_uuid = "33333333-4444-4444-8444-333333333333";
    let text = format!(
        "{{11,\r\n{{0,\r\n{{3,\r\n{{1,0,{tabular_uuid}}},\"AdditionalAttributes\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}},\r\n{{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,1,\r\n{{0,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Value\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Value".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "ChartOfCharacteristicTypes",
        "Properties",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "ChartOfCharacteristicTypes.Properties.TabularSection.AdditionalAttributes.Attribute.Value"
    );
}

#[test]
fn field_names_reuse_nested_headers_and_keep_uncached_rows_in_order() {
    let child = "11111111-1111-4111-8111-111111111111";
    let value = "22222222-2222-4222-8222-222222222222";
    let other = "33333333-3333-4333-8333-333333333333";
    let row = |kind: Option<&str>, id: &str, name: &str| {
        let owner = uuid::Uuid::new_v4().to_string();
        MetadataTextRow {
            file_name: owner.clone(),
            text: format!(
                r#"{{3,{{1,0,{id}}},"{name}",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
            ),
            object_code: None,
            header: Some(MetadataHeader {
                uuid: owner,
                name: "Owner".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            }),
            kind: kind.map(str::to_owned),
            folder: None,
        }
    };
    let rows = [
        row(Some("Catalog"), child, "First"),
        row(Some("Enum"), value, "Active"),
        row(None, other, "Unknown"),
        row(Some("Document"), child, "Last"),
    ];
    let children = child_references_by_row(&rows);
    let names = build_metadata_field_reference_index_with_children(&rows, Some(&children));
    assert_eq!(
        names,
        build_metadata_field_reference_index_from_texts(&rows)
    );
    assert_eq!(names[child], "Last");
    assert_eq!(names[value], "Active");
    assert_eq!(names[other], "Unknown");
}

#[test]
fn metadata_reference_index_maps_extended_catalog_tabular_attribute() {
    let catalog_uuid = "11111111-1111-4111-8111-111111111111";
    let tabular_uuid = "22222222-2222-4222-8222-222222222222";
    let attribute_uuid = "33333333-3333-4333-8333-333333333333";
    let zero_uuid = "00000000-0000-0000-0000-000000000000";
    let tabular_payload = r#"{11,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,cccccccc-cccc-4ccc-8ccc-cccccccccccc,dddddddd-dddd-4ddd-8ddd-dddddddddddd,{0,{3,{1,0,$TABULAR},"AdditionalAttributes",{0},"",0,0,$ZERO,0}},0,0,0}"#
        .replace("$TABULAR", tabular_uuid)
        .replace("$ZERO", zero_uuid);
    let attribute_wrapper = document_attribute_wrapper_for_test(
        6,
        attribute_uuid,
        r#"{"Pattern",{"B"}}"#,
        r#"{"U"}"#,
        "0",
        "0",
    );
    let text = format!(
        "{{2,{tabular_payload},5}},{{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,1,{{{attribute_wrapper}}}}}"
    );
    let rows = vec![MetadataTextRow {
        file_name: catalog_uuid.to_string(),
        text,
        object_code: Some(1),
        header: Some(MetadataHeader {
            uuid: catalog_uuid.to_string(),
            name: "AdditionalProperties".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("Catalog".to_string()),
        folder: Some("Catalogs"),
    }];

    let marker_start = rows[0]
        .text
        .find(&format!("{{1,0,{attribute_uuid}}}"))
        .unwrap();
    assert!(is_offset_inside_metadata_object_code(
        &rows[0].text,
        marker_start,
        6
    ));
    assert!(is_offset_inside_tabular_section_attribute_list(
        &rows[0].text,
        marker_start
    ));
    assert_eq!(
        preceding_metadata_header_for_code(&rows[0].text, marker_start, 11)
            .map(|header| header.uuid),
        Some(tabular_uuid.to_string())
    );
    assert_eq!(
        nested_headers_with_offsets_from_text(&rows[0].text, catalog_uuid, |_| true)
            .into_iter()
            .map(|(header, _)| header.uuid)
            .collect::<Vec<_>>(),
        vec![tabular_uuid.to_string(), attribute_uuid.to_string()]
    );
    assert_eq!(
        standalone_child_reference(
            "Catalog",
            "AdditionalProperties",
            &rows[0].text,
            marker_start,
            &MetadataHeader {
                uuid: attribute_uuid.to_string(),
                name: "Value".to_string(),
                synonyms: Vec::new(),
                comment: String::new(),
            },
            &BTreeMap::new(),
            &BTreeMap::new(),
        ),
        Some(
            "Catalog.AdditionalProperties.TabularSection.AdditionalAttributes.Attribute.Value"
                .to_string()
        )
    );

    let refs = build_metadata_object_reference_index_from_texts(&rows);
    assert_eq!(
        refs.get(attribute_uuid).map(String::as_str),
        Some(
            "Catalog.AdditionalProperties.TabularSection.AdditionalAttributes.Attribute.TrackChanges"
        )
    );
}

#[test]
fn resolves_register_resource_reference_from_resource_list_marker() {
    let resource_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{b64d9a41-1642-11d6-a3c7-0050bae0a776,1,\r\n{{5,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{resource_uuid}}},\"Amount\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{resource_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: resource_uuid.to_string(),
        name: "Amount".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "AccumulationRegister",
        "Sales",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(reference, "AccumulationRegister.Sales.Resource.Amount");
}

#[test]
fn resolves_register_code8_reference_as_dimension() {
    let dimension_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{b64d9a43-1642-11d6-a3c7-0050bae0a776,1,\r\n{{8,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{dimension_uuid}}},\"Contract\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{dimension_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: dimension_uuid.to_string(),
        name: "Contract".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "AccumulationRegister",
        "Sales",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(reference, "AccumulationRegister.Sales.Dimension.Contract");
}

#[test]
fn catalog_attribute_v3_keeps_the_qualified_reference() {
    let uuid = "11111111-2222-4222-8222-111111111111";
    let row = r#"{GROUP,1,{{3,{27,{2,{3,{1,0,UUID},"Memo",{0},"",0,0,00000000-0000-0000-0000-000000000000,0},{"Pattern",{"S",100,1}}},0,{0},{0},0,"",0,{"U"},{"U"},0,00000000-0000-0000-0000-000000000000,2,0,{5006,0},{3,0,0},{0,0},0,{0},{"S",""},0,0,0},0,0,1},0}}"#.replace("UUID",uuid).replace("GROUP",CATALOG_ATTRIBUTE_GROUP_UUID);
    let resolve = |text: &str| {
        let marker = text.find("{1,0,").unwrap();
        let child = parse_metadata_header_from_text(text, uuid).unwrap();
        standalone_child_reference(
            "Catalog",
            "Entries",
            text,
            marker,
            &child,
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
    };
    assert_eq!(
        resolve(&row).as_deref(),
        Some("Catalog.Entries.Attribute.Memo")
    );
    assert_eq!(resolve(&row.replace(",0,0,1},0}}", ",0,0,1,0},0}}")), None);
    assert_eq!(
        resolve(&row.replace(
            CATALOG_ATTRIBUTE_GROUP_UUID,
            CATALOG_COMMAND_COLLECTION_UUID
        )),
        None
    );
}

#[test]
fn resolves_dataprocessor_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Warehouse\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Warehouse".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "DataProcessor",
        "TopologyGenerator",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "DataProcessor.TopologyGenerator.Attribute.Warehouse"
    );
}

#[test]
fn resolves_dataprocessor_code27_attribute_after_tabular_section_as_attribute() {
    let owner_inner_uuid = "77777777-8888-4888-8888-777777777777";
    let tabular_uuid = "11111111-2222-4222-8222-111111111111";
    let attribute_uuid = "33333333-4444-4444-8444-333333333333";
    let text = format!(
        "{{11,\r\n{{0,\r\n{{3,\r\n{{1,0,{tabular_uuid}}},\"Items\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n{{3,\r\n{{1,0,{owner_inner_uuid}}},\"TopologyGenerator\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Warehouse\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Warehouse".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "DataProcessor",
        "TopologyGenerator",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "DataProcessor.TopologyGenerator.Attribute.Warehouse"
    );
}

#[test]
fn resolves_task_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"StartDate\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "StartDate".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "Task",
        "ExecutorTask",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(reference, "Task.ExecutorTask.Attribute.StartDate");
}

#[test]
fn resolves_task_code4_code27_addressing_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{4,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Assignee\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Assignee".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "Task",
        "ExecutorTask",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(reference, "Task.ExecutorTask.AddressingAttribute.Assignee");
}

#[test]
fn resolves_exchange_plan_code4_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{4,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"ExchangeOrders\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "ExchangeOrders".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "ExchangePlan",
        "SiteExchange",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "ExchangePlan.SiteExchange.Attribute.ExchangeOrders"
    );
}

#[test]
fn resolves_register_code4_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{4,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"PaymentRequest\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "PaymentRequest".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "AccumulationRegister",
        "SupplierSettlements",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "AccumulationRegister.SupplierSettlements.Attribute.PaymentRequest"
    );
}

#[test]
fn resolves_report_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Organization\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Organization".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "Report",
        "PurchaseBook",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(reference, "Report.PurchaseBook.Attribute.Organization");
}

#[test]
fn resolves_business_process_code3_code27_attribute_reference() {
    let attribute_uuid = "11111111-2222-4222-8222-111111111111";
    let text = format!(
        "{{3,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Subject\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Subject".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "BusinessProcess",
        "PurchaseApproval",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "BusinessProcess.PurchaseApproval.Attribute.Subject"
    );
}

#[test]
fn resolves_business_process_code8_tabular_attribute_reference() {
    let tabular_uuid = "11111111-2222-4222-8222-111111111111";
    let attribute_uuid = "33333333-4444-4444-8444-333333333333";
    let text = format!(
        "{{11,\r\n{{0,\r\n{{3,\r\n{{1,0,{tabular_uuid}}},\"Approvals\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}},\r\n{{8,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{attribute_uuid}}},\"Reviewer\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}\r\n}}\r\n}}"
    );
    let marker_start = text.find(&format!("{{1,0,{attribute_uuid}}}")).unwrap();
    let child = MetadataHeader {
        uuid: attribute_uuid.to_string(),
        name: "Reviewer".to_string(),
        synonyms: Vec::new(),
        comment: String::new(),
    };

    let reference = standalone_child_reference(
        "BusinessProcess",
        "PurchaseApproval",
        &text,
        marker_start,
        &child,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();

    assert_eq!(
        reference,
        "BusinessProcess.PurchaseApproval.TabularSection.Approvals.Attribute.Reviewer"
    );
}

#[test]
fn parses_http_service_url_templates_from_real_layout_text() {
    let service_uuid = "33333333-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let url_template_uuid = "33333333-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let method_uuid = "33333333-cccc-4ccc-8ccc-cccccccccccc";
    let text = format!(
        "{{1,\r\n{{2,\"edi\",\r\n{{3,\r\n{{1,0,{service_uuid}}},\"Api\",{{1,\"en\",\"API\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},2,20}},1,\r\n{{ec6896c2-9b28-42d8-9140-48491146b8ea,1,\r\n{{\r\n{{0,\"/events/newdocs\",\r\n{{3,\r\n{{1,0,{url_template_uuid}}},\"Any\",{{1,\"en\",\"Any\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},1,\r\n{{21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73,1,\r\n{{\r\n{{0,\"HandlePost\",11,\r\n{{3,\r\n{{1,0,{method_uuid}}},\"POST\",{{1,\"en\",\"POST\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}\r\n}}\r\n}}\r\n}}\r\n}}"
    );

    let nested = nested_headers_with_offsets_from_text(&text, service_uuid, |_| true);
    assert_eq!(nested.len(), 2);

    let candidates = http_service_child_candidates_from_text(&text, service_uuid);
    assert_eq!(candidates.len(), 2);

    let templates = parse_http_service_url_templates_from_text(&text, service_uuid);

    assert_eq!(templates.len(), 1);
    assert_eq!(templates[0].header.uuid, url_template_uuid);
    assert_eq!(templates[0].template, "/events/newdocs");
    assert_eq!(templates[0].methods.len(), 1);
    assert_eq!(templates[0].methods[0].header.uuid, method_uuid);
    assert_eq!(templates[0].methods[0].http_method, "POST");
    assert_eq!(templates[0].methods[0].handler, "HandlePost");
}

#[test]
fn filter_criterion_object_reference_ledger_marks_every_reinsertion_ambiguous() {
    let uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let reference = "Document.Synthetic.Attribute.Field".to_string();

    let mut inserted = MetadataObjectReferenceIndexes::default();
    inserted.insert(uuid.clone(), reference.clone());
    inserted.insert(uuid.clone(), reference.clone());
    assert_eq!(
        inserted.resolutions.get(&uuid),
        Some(&MetadataObjectReferenceResolution::Ambiguous)
    );

    let mut retained = MetadataObjectReferenceIndexes::default();
    retained.or_insert(uuid.clone(), reference.clone());
    retained.or_insert(uuid.to_ascii_uppercase(), reference);
    assert_eq!(
        retained.resolutions.get(&uuid),
        Some(&MetadataObjectReferenceResolution::Ambiguous)
    );
}

#[test]
fn form_references_retain_all_owners_without_changing_uuid_lookup() {
    let uuid = "f7c0d611-b5bb-47e8-a611-1e62faf50ee3";
    let mut index = MetadataObjectReferenceIndexes::default();
    let first = "DataProcessor.First.Attribute.Begin";
    let second = "DataProcessor.Second.Attribute.End";
    index.insert(uuid.into(), first.into());
    index.or_insert(uuid.into(), second.into());
    index.or_insert(uuid.to_ascii_uppercase(), first.into());
    assert_eq!(index.references[uuid], first);
    assert_eq!(
        index.reused_references[uuid],
        BTreeSet::from([first.into(), second.into()])
    );
}

#[test]
fn selected_export_skips_broad_indexes_only_for_self_contained_metadata() {
    let self_contained = vec![MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(3),
        header: None,
        kind: Some("DocumentNumerator".to_string()),
        folder: Some("DocumentNumerators"),
    }];
    let common_module = vec![MetadataTextRow {
        kind: Some("CommonModule".to_string()),
        folder: Some("CommonModules"),
        ..self_contained[0].clone()
    }];
    let referencing = vec![MetadataTextRow {
        file_name: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".to_string(),
        text: String::new(),
        object_code: Some(2),
        header: None,
        kind: Some("FunctionalOption".to_string()),
        folder: Some("FunctionalOptions"),
    }];
    let ws_reference = vec![MetadataTextRow {
        file_name: "cccccccc-cccc-4ccc-8ccc-cccccccccccc".to_string(),
        text: String::new(),
        object_code: Some(2),
        header: None,
        kind: Some("WSReference".to_string()),
        folder: Some("WSReferences"),
    }];
    let integration_service = vec![MetadataTextRow {
        file_name: "dddddddd-dddd-4ddd-8ddd-dddddddddddd".to_string(),
        text: String::new(),
        object_code: Some(0),
        header: None,
        kind: Some("IntegrationService".to_string()),
        folder: Some("IntegrationServices"),
    }];

    assert!(!selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from(["aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string()]),
        &self_contained,
    ));
    assert!(selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from(["bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".to_string()]),
        &referencing,
    ));
    assert!(selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from(["aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0".to_string()]),
        &self_contained,
    ));
    assert!(!selected_export_needs_broad_metadata_indexes(
        true,
        &BTreeSet::from([
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0".to_string(),
        ]),
        &common_module,
    ));
    assert!(!selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from([
            "cccccccc-cccc-4ccc-8ccc-cccccccccccc".to_string(),
            "cccccccc-cccc-4ccc-8ccc-cccccccccccc.0".to_string(),
        ]),
        &ws_reference,
    ));
    assert!(selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from(["cccccccc-cccc-4ccc-8ccc-cccccccccccc.0".to_string()]),
        &[],
    ));
    assert!(!selected_export_needs_broad_metadata_indexes(
        true,
        &BTreeSet::from([
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd".to_string(),
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd.0".to_string(),
        ]),
        &integration_service,
    ));
    assert!(selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from(["dddddddd-dddd-4ddd-8ddd-dddddddddddd.0".to_string()]),
        &integration_service,
    ));
}

#[test]
fn selected_configuration_source_assets_request_only_required_indexes() {
    let client_only = selected_configuration_source_asset_index_needs(&BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.b".to_string(),
    ]))
    .expect("configuration client interface selection");
    assert!(!client_only.needs_broad_metadata());

    let versions_only =
        selected_configuration_source_asset_index_needs(&BTreeSet::from(["versions".to_string()]))
            .expect("versions selection");
    assert!(!versions_only.needs_broad_metadata());
    assert!(!versions_only.metadata_refs);

    let home_page = selected_configuration_source_asset_index_needs(&BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.8".to_string(),
    ]))
    .expect("configuration home page selection");
    assert!(home_page.form_refs);
    assert!(!home_page.command_refs);
    assert!(!home_page.object_refs);

    let command_interface = selected_configuration_source_asset_index_needs(&BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.9".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.a".to_string(),
    ]))
    .expect("configuration command interface selection");
    assert!(command_interface.command_refs);
    assert!(command_interface.metadata_refs);
    assert!(!command_interface.form_refs);
    assert!(!command_interface.type_index);

    let subsystems_order = selected_configuration_source_asset_index_needs(&BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.a".to_string(),
    ]))
    .expect("configuration subsystems order selection");
    assert!(subsystems_order.metadata_refs);
    assert!(!subsystems_order.command_refs);
    assert!(!subsystems_order.needs_broad_metadata());

    let metadata_and_modules = selected_configuration_source_asset_index_needs(&BTreeSet::from([
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.1".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.15".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.16".to_string(),
    ]))
    .expect("metadata id with self-contained module rows");
    assert!(!metadata_and_modules.command_refs);
    assert!(!metadata_and_modules.metadata_refs);
    assert!(!metadata_and_modules.needs_broad_metadata());

    assert!(
        selected_configuration_source_asset_index_needs(&BTreeSet::from([
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.f".to_string(),
        ]))
        .is_none()
    );
}

#[test]
fn template_index_matches_ir_for_owned_and_common_descriptors() {
    use ibcmd_format_schema::{ProfileId, basic_template};
    use ibcmd_ir::brace_codec::{decode_common_template_row, decode_template_descriptor_row};
    use ibcmd_ir::ir::{IrValue, MapResolver};

    let uuid = "11111111-2222-4333-8444-555555555555";
    let nil = "00000000-0000-0000-0000-000000000000";
    let legacy = format!("{{0,{{0,0,{uuid}}},\"Sheet\",{{0}},\"\"}}");
    let header = format!("{{3,{{1,0,{uuid}}},\"Sheet\",{{0}},\"\",0,0,{nil},0}}");
    let v4 = format!("{{4,{{1,0,{uuid}}},\"Sheet\",{{0}},\"\",0,0,{nil},0,0,3}}");
    for entry in basic_template::TEMPLATE_TYPE_VALUES.entries {
        let code = entry.brace;
        for (payload, profile, common) in [
            (format!("{{2,{code},{legacy}}}"), ProfileId::V8_3_27, false),
            (format!("{{4,{header},{code}}}"), ProfileId::V8_3_27, true),
            (format!("{{5,{v4},{code},1}}"), ProfileId::V8_5_4, true),
        ] {
            let text = format!("{{1,{payload},0}}");
            let tree = ibcmd_restructure::brace::parse_row_strict(text.as_bytes()).unwrap();
            let object = if common {
                decode_common_template_row(&tree, profile, &MapResolver::default()).unwrap()
            } else {
                decode_template_descriptor_row(&tree, profile).unwrap()
            };
            let row = metadata_text_row_from_text(uuid, text).unwrap();
            if common {
                assert_eq!(row.kind.as_deref(), Some("CommonTemplate"), "{payload}");
                assert_eq!(row.folder, Some("CommonTemplates"));
            }
            let refs = build_template_source_reference_index_from_texts(&[], &[row]);
            assert_eq!(refs.len(), 1);
            let reference = &refs[&object.uuid];
            assert_eq!(
                Some(reference.template_type),
                object
                    .get(basic_template::F_TEMPLATE_TYPE)
                    .and_then(IrValue::as_str)
            );
        }
    }
}

#[test]
fn template_index_rejects_wrong_identity_layout_and_common_template_flag() {
    let uuid = "11111111-2222-4333-8444-555555555555";
    let other = "11111111-2222-4333-8444-555555555556";
    let header = format!("{{0,{{0,0,{uuid}}},\"Sheet\",{{0}},\"\"}}");
    for (id, payload) in [
        (other, format!("{{2,4,{header}}}")),
        (uuid, format!("{{2,\"4\",{header}}}")),
        (uuid, format!("{{4,4,{header}}}")),
        (uuid, format!("{{4,{header},4,1}}")),
        (uuid, format!("{{5,{header},4,4}}")),
        (uuid, format!("{{5,{header},4}}")),
    ] {
        let row = metadata_text_row_from_text(id, format!("{{1,{payload},0}}")).unwrap();
        let refs = build_template_source_reference_index_from_texts(&[], &[row]);
        assert!(refs.is_empty(), "{payload}");
    }
}

#[test]
fn template_index_preserves_unknown_type_for_body_routing_and_ir_diagnostics() {
    use ibcmd_format_schema::ProfileId;
    use ibcmd_ir::brace_codec::decode_template_descriptor_row;

    let uuid = "11111111-2222-4333-8444-555555555555";
    let text = format!("{{1,{{2,99,{{0,{{0,0,{uuid}}},\"Sheet\",{{0}},\"\"}}}},0}}");
    let tree = ibcmd_restructure::brace::parse_row_strict(text.as_bytes()).unwrap();
    let error = decode_template_descriptor_row(&tree, ProfileId::V8_3_27).unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<ibcmd_ir::InvalidWireValue>(),
            Some(ibcmd_ir::InvalidWireValue::Enumeration(99))
        ),
        "{error:#}"
    );

    let row = metadata_text_row_from_text(uuid, text).unwrap();
    assert_eq!(row.template_declaration().unwrap().template_type, None);
    let files = BTreeSet::from([format!("{uuid}.0")]);
    let needs =
        selected_configuration_source_asset_index_needs_with_metadata(&files, &[row]).unwrap();
    assert!(needs.field_refs && needs.object_refs);
}

#[test]
fn selected_dcs_body_requests_metadata_object_references() {
    let template_uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let file_names = BTreeSet::from([format!("{template_uuid}.0")]);
    let body_only = selected_configuration_source_asset_index_needs_with_metadata(&file_names, &[])
        .expect("body-only template selection");
    assert!(body_only.object_refs);
    assert!(
        body_only.field_refs,
        "DCS body needs the configuration script variant"
    );

    let template_text = |template_type_code| {
        format!(
            "{{1,{{2,{template_type_code},{{3,{{1,0,{template_uuid}}},\"Template\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0}}}}"
        )
    };
    let dcs_metadata = metadata_text_row_from_text(template_uuid, template_text(6)).unwrap();
    let dcs =
        selected_configuration_source_asset_index_needs_with_metadata(&file_names, &[dcs_metadata])
            .expect("DCS template selection");
    assert!(dcs.object_refs);
    assert!(
        dcs.field_refs,
        "DCS body needs the configuration script variant"
    );

    let sheet_metadata = metadata_text_row_from_text(template_uuid, template_text(0)).unwrap();
    let sheet = selected_configuration_source_asset_index_needs_with_metadata(
        &file_names,
        &[sheet_metadata],
    )
    .expect("spreadsheet template selection");
    assert!(sheet.needs_broad_metadata_without_command_refs());

    let text_metadata = metadata_text_row_from_text(template_uuid, template_text(4)).unwrap();
    let text = selected_configuration_source_asset_index_needs_with_metadata(
        &file_names,
        &[text_metadata],
    )
    .expect("text template selection");
    assert!(!text.object_refs);
}

#[test]
fn command_interface_reference_index_preserves_row_order_overwrites() {
    let uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let old_row = MetadataTextRow {
        file_name: uuid.to_string(),
        text: String::new(),
        object_code: Some(9),
        header: Some(MetadataHeader {
            uuid: uuid.to_string(),
            name: "OpenOld".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("CommonCommand".to_string()),
        folder: Some("CommonCommands"),
    };
    let new_row = MetadataTextRow {
        file_name: uuid.to_string(),
        text: String::new(),
        object_code: Some(9),
        header: Some(MetadataHeader {
            uuid: uuid.to_string(),
            name: "OpenNew".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("CommonCommand".to_string()),
        folder: Some("CommonCommands"),
    };

    let index = build_command_interface_reference_index_from_texts(&[old_row, new_row]);

    assert_eq!(
        index.get(uuid).map(String::as_str),
        Some("CommonCommand.OpenNew")
    );
}

#[test]
fn selected_command_interface_refs_collect_command_fields_only() {
    let command_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let group_uuid = "1af6d528-0b86-4fba-ab95-bd7475db03ba";
    let body = deflate_for_test(
            format!(
                "{{7,1,1,{{0,{command_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},1,1,{{0,{command_uuid}}},{group_uuid},1,1,1,{group_uuid},{{0,{command_uuid}}},0,1,1,{group_uuid},0}}"
            )
            .as_bytes(),
        );

    let refs = command_interface_command_refs_from_blob(&body).unwrap();

    assert_eq!(refs.len(), 1);
    assert!(refs.contains(&CommandInterfaceCommandReference {
        code: "0".to_string(),
        uuid: command_uuid.to_string(),
    }));
    assert!(!refs.iter().any(|reference| reference.uuid == group_uuid));
}

#[test]
fn command_owner_lookup_returns_only_resolved_owner_rows() {
    let owner_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let command_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let unrelated_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let owner_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{17,835478cc-434a-480c-ad61-99801cd685ed,92b15a50-2234-40c9-af13-3d746d4b870f,\r\n{{0,\r\n{{3,\r\n{{1,0,{owner_uuid}}},\"Scanning\",{{1,\"en\",\"Scanning\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},00000000-0000-0000-0000-000000000000,1,0,86df3c66-2c45-49c1-9e7d-5d1892acb646,6ae2f4ed-a57a-49ed-a854-8795bf1e1519,00000000-0000-0000-0000-000000000000,\r\n{{0}},\r\n{{0}}\r\n}},5,\r\n{{45556acb-826a-4f73-898a-6025fc9536e1,1,\r\n{{\r\n{{0,\r\n{{1,\r\n{{2,{command_uuid},078a6af8-d22c-4248-9c33-7e90075a3d2c}},\r\n{{9,\r\n{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,\r\n{{1,\"en\",\"Scan sheet\"}},1,\r\n{{0,0,0}},0,\r\n{{1,bc80566a-86a5-4e87-acd4-872239385a2e}},\r\n{{\"Pattern\"}},\r\n{{3,\r\n{{1,0,{command_uuid}}},\"ScanSheet\",{{1,\"en\",\"Scan sheet\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\r\n}}\r\n}},0}}\r\n}}\r\n}},\r\n{{d5b0e5ed-256d-401c-9c36-f630cafd8a62,3,0f193c89-b664-448e-bed3-2147430367f7,4c9b2506-75a8-47d3-a5d5-d946088ba14a,36eacaa1-2efd-49c0-82de-2f8972535bf2}},\r\n{{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,0}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let unrelated_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{unrelated_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: unrelated_uuid.to_string(),
            part_no: 0,
            data_size: unrelated_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&unrelated_metadata),
        },
        ConfigRow {
            file_name: owner_uuid.to_string(),
            part_no: 0,
            data_size: owner_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&owner_metadata),
        },
    ];

    let owners =
        selected_command_owner_metadata_rows(&rows, &BTreeSet::from([command_uuid.to_string()]))
            .unwrap();
    let (generic_owners, resolved_uuids) =
        selected_owner_metadata_rows_for_uuids(&rows, &BTreeSet::from([command_uuid.to_string()]));

    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].file_name, owner_uuid);
    assert_eq!(generic_owners.len(), 1);
    assert_eq!(generic_owners[0].file_name, owner_uuid);
    assert!(resolved_uuids.contains(command_uuid));
    assert!(
        selected_command_owner_metadata_rows(
            &rows,
            &BTreeSet::from(["dddddddd-dddd-4ddd-dddd-dddddddddddd".to_string()])
        )
        .is_none()
    );
}

#[test]
fn targeted_command_owner_rows_match_broad_command_interface_output() {
    let catalog_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let process_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let processor_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let command_uuid = "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee";
    let catalog_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{57,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Products\",{{1,\"en\",\"Products\"}},\"\"}}\r\n}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let process_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{30,\r\n{{3,\r\n{{1,0,{process_uuid}}},\"TaskFlow\",{{1,\"en\",\"Task flow\"}},\"\"}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let processor_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{17,835478cc-434a-480c-ad61-99801cd685ed,92b15a50-2234-40c9-af13-3d746d4b870f,\r\n{{0,\r\n{{3,\r\n{{1,0,{processor_uuid}}},\"Scanning\",{{1,\"en\",\"Scanning\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},00000000-0000-0000-0000-000000000000,1,0,86df3c66-2c45-49c1-9e7d-5d1892acb646,6ae2f4ed-a57a-49ed-a854-8795bf1e1519,00000000-0000-0000-0000-000000000000,\r\n{{0}},\r\n{{0}}\r\n}},5,\r\n{{45556acb-826a-4f73-898a-6025fc9536e1,1,\r\n{{\r\n{{0,\r\n{{1,\r\n{{2,{command_uuid},078a6af8-d22c-4248-9c33-7e90075a3d2c}},\r\n{{9,\r\n{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,\r\n{{1,\"en\",\"Scan sheet\"}},1,\r\n{{0,0,0}},0,\r\n{{1,bc80566a-86a5-4e87-acd4-872239385a2e}},\r\n{{\"Pattern\"}},\r\n{{3,\r\n{{1,0,{command_uuid}}},\"ScanSheet\",{{1,\"en\",\"Scan sheet\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\r\n}}\r\n}},0}}\r\n}}\r\n}},\r\n{{d5b0e5ed-256d-401c-9c36-f630cafd8a62,3,0f193c89-b664-448e-bed3-2147430367f7,4c9b2506-75a8-47d3-a5d5-d946088ba14a,36eacaa1-2efd-49c0-82de-2f8972535bf2}},\r\n{{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,0}}\r\n}}\r\n}}"
            )
            .as_bytes(),
        );
    let command_interface = deflate_for_test(
            format!(
                "{{7,1,3,{{0,{catalog_uuid}}},{{0,{{0,{{\"B\",0}},0}}}},{{1,{process_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},{{0,{command_uuid}}},{{0,{{0,{{\"B\",1}},0}}}},0,0,0}}"
            )
            .as_bytes(),
        );
    let catalog_row = ConfigRow {
        file_name: catalog_uuid.to_string(),
        part_no: 0,
        data_size: catalog_metadata.len() as i64,
        binary_hex: encode_hex_for_test(&catalog_metadata),
    };
    let process_row = ConfigRow {
        file_name: process_uuid.to_string(),
        part_no: 0,
        data_size: process_metadata.len() as i64,
        binary_hex: encode_hex_for_test(&process_metadata),
    };
    let processor_row = ConfigRow {
        file_name: processor_uuid.to_string(),
        part_no: 0,
        data_size: processor_metadata.len() as i64,
        binary_hex: encode_hex_for_test(&processor_metadata),
    };
    let broad_rows = vec![
        catalog_row.clone(),
        process_row.clone(),
        processor_row.clone(),
    ];
    let direct_rows = vec![catalog_row, process_row];
    let direct_texts = build_metadata_text_rows(&direct_rows);
    let unresolved = unresolved_command_interface_reference_uuids(
        &command_interface_command_refs_from_blob(&command_interface).unwrap(),
        &build_command_interface_reference_index_from_texts(&direct_texts),
        &build_metadata_command_reference_index_from_texts(&direct_texts),
    );
    let owner_rows = selected_command_owner_metadata_rows(&broad_rows, &unresolved).unwrap();
    let targeted_rows = merge_config_rows_by_file_name(direct_rows, owner_rows);
    let broad_texts = build_metadata_text_rows(&broad_rows);
    let targeted_texts = build_metadata_text_rows(&targeted_rows);

    let broad = format_command_interface_xml(
        &parse_command_interface_blob(
            &command_interface,
            &build_command_interface_reference_index_from_texts(&broad_texts),
            &build_metadata_command_reference_index_from_texts(&broad_texts),
        )
        .unwrap(),
    );
    let targeted = format_command_interface_xml(
        &parse_command_interface_blob(
            &command_interface,
            &build_command_interface_reference_index_from_texts(&targeted_texts),
            &build_metadata_command_reference_index_from_texts(&targeted_texts),
        )
        .unwrap(),
    );

    assert_eq!(unresolved, BTreeSet::from([command_uuid.to_string()]));
    assert_eq!(targeted, broad);
    assert!(targeted.contains(r#"<Command name="Catalog.Products.StandardCommand.OpenList">"#));
    assert!(
        targeted.contains(r#"<Command name="BusinessProcess.TaskFlow.StandardCommand.Create">"#)
    );
    assert!(targeted.contains(r#"<Command name="DataProcessor.Scanning.Command.ScanSheet">"#));
}

#[test]
fn selected_enum_metadata_requests_child_and_type_indexes() {
    let enum_metadata = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(20),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "Status".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("Enum".to_string()),
        folder: Some("Enums"),
    };

    let needs = selected_metadata_source_reference_index_needs(&[enum_metadata])
        .expect("enum selected metadata needs");

    assert!(needs.needs_broad_metadata());
    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(!needs.object_refs);
    assert!(!needs.field_refs);
    assert!(!needs.functional_option_refs);
    assert!(!needs.command_refs);
    assert!(needs.type_index);
}

#[test]
fn selected_data_processor_metadata_requests_broad_type_index() {
    let data_processor = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(17),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "Loader".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("DataProcessor".to_string()),
        folder: Some("DataProcessors"),
    };

    let rows = [data_processor];
    assert!(selected_metadata_source_reference_index_needs(&rows).is_none());
    assert!(selected_export_needs_broad_metadata_indexes(
        false,
        &BTreeSet::from([rows[0].file_name.clone()]),
        &rows,
    ));
}

#[test]
fn selected_simple_template_owner_metadata_requests_type_index_for_dcs_template_bodies() {
    let register_metadata = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(28),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "Stock".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("AccumulationRegister".to_string()),
        folder: Some("AccumulationRegisters"),
    };

    let needs = selected_metadata_source_reference_index_needs(&[register_metadata])
        .expect("accumulation register selected metadata needs");

    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(needs.type_index);
}

#[test]
fn selected_task_metadata_requests_child_and_type_indexes() {
    let task_metadata = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(33),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "ExecutorTask".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("Task".to_string()),
        folder: Some("Tasks"),
    };

    let needs = selected_metadata_source_reference_index_needs(&[task_metadata])
        .expect("task selected metadata needs");

    assert!(needs.needs_broad_metadata());
    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(!needs.object_refs);
    assert!(!needs.field_refs);
    assert!(!needs.functional_option_refs);
    assert!(!needs.command_refs);
    assert!(needs.type_index);
}

#[test]
fn selected_exchange_plan_metadata_requests_child_and_type_indexes() {
    let exchange_plan_metadata = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(37),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "Sync".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("ExchangePlan".to_string()),
        folder: Some("ExchangePlans"),
    };

    let needs = selected_metadata_source_reference_index_needs(&[exchange_plan_metadata])
        .expect("exchange plan selected metadata needs");

    assert!(needs.needs_broad_metadata());
    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(needs.object_refs);
    assert!(!needs.field_refs);
    assert!(!needs.functional_option_refs);
    assert!(!needs.command_refs);
    assert!(needs.type_index);
}

#[test]
fn selected_document_journal_metadata_requests_child_and_type_indexes() {
    let journal_metadata = MetadataTextRow {
        file_name: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        text: String::new(),
        object_code: Some(26),
        header: Some(MetadataHeader {
            uuid: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
            name: "Interactions".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("DocumentJournal".to_string()),
        folder: Some("DocumentJournals"),
    };

    let needs = selected_metadata_source_reference_index_needs(&[journal_metadata])
        .expect("document journal selected metadata needs");

    assert!(needs.needs_broad_metadata());
    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(!needs.object_refs);
    assert!(!needs.field_refs);
    assert!(!needs.functional_option_refs);
    assert!(!needs.command_refs);
    assert!(needs.type_index);
}

#[test]
fn selected_form_owner_rows_are_resolved_from_metadata_inventory() {
    let task_uuid = "11111111-1111-4111-8111-111111111111";
    let form_uuid = "44444444-4444-4444-8444-444444444441";
    let unrelated_uuid = "55555555-5555-4555-8555-555555555551";
    let form_list_marker = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let task_blob = deflate_for_test(
        format!(
            "{{1,\r\n{{33,\r\n{{3,\r\n{{1,0,{task_uuid}}},\"ExecutorTask\",{{1,\"en\",\"Executor task\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0,0,0}},\r\n{{{form_list_marker},1,{form_uuid}}}\r\n}}"
        )
        .as_bytes(),
    );
    let unrelated_blob = deflate_for_test(
        format!(
            "{{1,\r\n{{33,\r\n{{3,\r\n{{1,0,{unrelated_uuid}}},\"OtherTask\",{{1,\"en\",\"Other task\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0,0,0}}\r\n}}"
        )
        .as_bytes(),
    );
    let row = |file_name: &str, data: &[u8]| ConfigRow {
        file_name: file_name.to_string(),
        part_no: 0,
        data_size: data.len() as i64,
        binary_hex: encode_hex_for_test(data),
    };

    let owners = selected_form_owner_metadata_rows(
        &[
            row(task_uuid, &task_blob),
            row(unrelated_uuid, &unrelated_blob),
        ],
        &BTreeSet::from([form_uuid.to_string()]),
    );

    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].file_name, task_uuid);
}

#[test]
fn eager_metadata_value_owner_selection_includes_documents() {
    let row = |file_name: &str, kind: Option<&str>| MetadataTextRow {
        file_name: file_name.to_string(),
        text: String::new(),
        object_code: None,
        header: None,
        kind: kind.map(str::to_string),
        folder: None,
    };
    let rows = vec![
        row("register", Some("InformationRegister")),
        row("catalog", Some("Catalog")),
        row("document", Some("Document")),
        row("report", Some("Report")),
        row("unknown", None),
    ];

    assert_eq!(
        eager_metadata_value_owner_file_names(&rows),
        BTreeSet::from([
            "catalog".to_string(),
            "document".to_string(),
            "register".to_string(),
        ])
    );
}

#[test]
fn streamed_metadata_value_owner_selection_filters_full_run_and_preserves_selection() {
    let row = |file_name: &str, kind: Option<&str>| MetadataTextRow {
        file_name: file_name.to_string(),
        text: String::new(),
        object_code: None,
        header: None,
        kind: kind.map(str::to_string),
        folder: None,
    };
    let rows = vec![
        row("register", Some("InformationRegister")),
        row("catalog", Some("Catalog")),
        row("document", Some("Document")),
        row("report", Some("Report")),
    ];

    assert_eq!(
        streamed_metadata_value_owner_file_names(&rows, &BTreeSet::new()),
        BTreeSet::from([
            "catalog".to_string(),
            "document".to_string(),
            "register".to_string(),
        ])
    );
    let selected = BTreeSet::from(["document".to_string(), "report".to_string()]);
    assert_eq!(
        streamed_metadata_value_owner_file_names(&rows, &selected),
        selected
    );
}

#[test]
fn selected_metadata_predefined_owner_resolves_generated_type_to_metadata_owner() {
    let register_uuid = "11111111-1111-4111-8111-111111111111";
    let generated_ref_type_uuid = "22222222-2222-4222-8222-222222222222";
    let metadata_owner_uuid = "33333333-3333-4333-8333-333333333333";
    let value_uuid = "44444444-4444-4444-8444-444444444444";
    let row_for_kind = |kind: &str| MetadataTextRow {
        file_name: register_uuid.to_string(),
        text: format!(
            "{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{0,{generated_ref_type_uuid},{value_uuid}}}}}"
        ),
        object_code: Some(33),
        header: None,
        kind: Some(kind.to_string()),
        folder: Some("InformationRegisters"),
    };
    let selected = BTreeSet::from([register_uuid.to_string()]);
    let type_index = BTreeMap::from([(
        generated_ref_type_uuid.to_string(),
        "cfg:CatalogRef.Types".to_string(),
    )]);
    let object_refs =
        BTreeMap::from([(metadata_owner_uuid.to_string(), "Catalog.Types".to_string())]);
    let body_owners = BTreeMap::from([(
        metadata_owner_uuid.to_string(),
        BodyOwnerSourceReference {
            kind: "Catalog".to_string(),
            canonical_name: "Types".to_string(),
            object_path: PathBuf::from("Catalogs/Types"),
        },
    )]);

    for kind in ["InformationRegister", "Catalog", "Document"] {
        let row = row_for_kind(kind);
        assert_eq!(
            selected_metadata_predefined_owner_ids(
                std::slice::from_ref(&row),
                &selected,
                &type_index,
                &object_refs,
                &body_owners,
            ),
            BTreeSet::from([metadata_owner_uuid.to_string()])
        );
    }
    let document = row_for_kind("Document");
    let mut foreign_value_refs = object_refs.clone();
    foreign_value_refs.insert(
        value_uuid.to_string(),
        "Catalog.OtherTypes.Foreign".to_string(),
    );
    assert_eq!(
        selected_metadata_predefined_owner_ids(
            std::slice::from_ref(&document),
            &selected,
            &type_index,
            &foreign_value_refs,
            &body_owners,
        ),
        BTreeSet::from([metadata_owner_uuid.to_string()])
    );
    let mut same_owner_child_refs = object_refs.clone();
    same_owner_child_refs.insert(
        value_uuid.to_string(),
        "Catalog.Types.Attribute.Existing".to_string(),
    );
    assert_eq!(
        selected_metadata_predefined_owner_ids(
            std::slice::from_ref(&document),
            &selected,
            &type_index,
            &same_owner_child_refs,
            &body_owners,
        ),
        BTreeSet::from([metadata_owner_uuid.to_string()])
    );
    assert!(
        parse_information_register_choice_parameter_value(
            &format!(
                "{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{0,{generated_ref_type_uuid},{value_uuid}}}}}"
            ),
            &type_index,
            &same_owner_child_refs,
        )
        .is_none()
    );
    let mut same_owner_value_refs = object_refs.clone();
    same_owner_value_refs.insert(value_uuid.to_string(), "Catalog.Types.Existing".to_string());
    assert!(
        selected_metadata_predefined_owner_ids(
            &[document],
            &selected,
            &type_index,
            &same_owner_value_refs,
            &body_owners,
        )
        .is_empty()
    );
    let unsupported = row_for_kind("Report");
    assert!(
        selected_metadata_predefined_owner_ids(
            &[unsupported],
            &selected,
            &type_index,
            &object_refs,
            &body_owners,
        )
        .is_empty()
    );
    let duplicate_owner_uuid = "55555555-5555-4555-8555-555555555555";
    let mut ambiguous_object_refs = object_refs.clone();
    ambiguous_object_refs.insert(
        duplicate_owner_uuid.to_string(),
        "Catalog.Types".to_string(),
    );
    let mut ambiguous_body_owners = body_owners;
    ambiguous_body_owners.insert(
        duplicate_owner_uuid.to_string(),
        BodyOwnerSourceReference {
            kind: "Catalog".to_string(),
            canonical_name: "Types".to_string(),
            object_path: PathBuf::from("Catalogs/OtherTypes"),
        },
    );
    let row = row_for_kind("Catalog");
    assert!(
        selected_metadata_predefined_owner_ids(
            &[row],
            &selected,
            &type_index,
            &ambiguous_object_refs,
            &ambiguous_body_owners,
        )
        .is_empty()
    );
}

#[test]
fn owner_qualified_predefined_values_resolve_generated_dtr_owners_without_bare_collisions() {
    let first_owner_type_uuid = "11111111-1111-4111-8111-111111111111";
    let second_owner_type_uuid = "22222222-2222-4222-8222-222222222222";
    let third_owner_type_uuid = "33333333-3333-4333-8333-333333333333";
    let shared_value_uuid = "44444444-4444-4444-8444-444444444444";
    let unique_value_uuid = "55555555-5555-4555-8555-555555555555";
    let first_owner = "ChartOfCharacteristicTypes.Domestic";
    let second_owner = "ChartOfCharacteristicTypes.International";
    let first_item = PredefinedItem {
        id: shared_value_uuid.to_string(),
        name: "BankAccounts".to_string(),
        code: PredefinedItemCode::Text(String::new()),
        description: String::new(),
        data: PredefinedItemData::Generic {
            value_types: Vec::new(),
            is_folder: false,
        },
        children: vec![PredefinedItem {
            id: unique_value_uuid.to_string(),
            name: "Unique".to_string(),
            code: PredefinedItemCode::Text(String::new()),
            description: String::new(),
            data: PredefinedItemData::Generic {
                value_types: Vec::new(),
                is_folder: false,
            },
            children: Vec::new(),
        }],
    };
    let second_item = PredefinedItem {
        id: shared_value_uuid.to_string(),
        name: "BankAccounts".to_string(),
        code: PredefinedItemCode::Text(String::new()),
        description: String::new(),
        data: PredefinedItemData::Generic {
            value_types: Vec::new(),
            is_folder: false,
        },
        children: Vec::new(),
    };
    let mut index = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    insert_predefined_item_references(
        &mut index,
        &mut ambiguous,
        first_owner,
        std::slice::from_ref(&first_item),
    )
    .unwrap();
    assert_eq!(
        index.get(shared_value_uuid).map(String::as_str),
        Some("ChartOfCharacteristicTypes.Domestic.BankAccounts")
    );
    insert_predefined_item_references(&mut index, &mut ambiguous, second_owner, &[second_item])
        .unwrap();
    assert!(!index.contains_key(shared_value_uuid));
    assert!(ambiguous.contains(shared_value_uuid));
    assert_eq!(
        index
            .get(&metadata_owner_value_reference_key(
                first_owner,
                shared_value_uuid,
            ))
            .map(String::as_str),
        Some("ChartOfCharacteristicTypes.Domestic.BankAccounts")
    );
    assert_eq!(
        index
            .get(&metadata_owner_value_reference_key(
                second_owner,
                shared_value_uuid,
            ))
            .map(String::as_str),
        Some("ChartOfCharacteristicTypes.International.BankAccounts")
    );
    assert_eq!(
        index.get(unique_value_uuid).map(String::as_str),
        Some("ChartOfCharacteristicTypes.Domestic.Unique")
    );

    let type_index = BTreeMap::from([
        (
            first_owner_type_uuid.to_string(),
            "cfg:ChartOfCharacteristicTypesRef.Domestic".to_string(),
        ),
        (
            second_owner_type_uuid.to_string(),
            "cfg:ChartOfCharacteristicTypesRef.International".to_string(),
        ),
        (
            third_owner_type_uuid.to_string(),
            "cfg:ChartOfCharacteristicTypesRef.Other".to_string(),
        ),
    ]);
    let dtr = |owner_uuid: &str, value_uuid: &str| {
        format!("{{\"#\",{DESIGN_TIME_REF_TYPE_UUID},{{0,{owner_uuid},{value_uuid}}}}}")
    };
    let first_metadata_owner_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second_metadata_owner_uuid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let document_uuid = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let selected_row = MetadataTextRow {
        file_name: document_uuid.to_string(),
        text: format!(
            "{{{}, {}}}",
            dtr(first_owner_type_uuid, shared_value_uuid),
            dtr(second_owner_type_uuid, shared_value_uuid),
        ),
        object_code: Some(40),
        header: None,
        kind: Some("Document".to_string()),
        folder: Some("Documents"),
    };
    let owner_object_refs = BTreeMap::from([
        (
            first_metadata_owner_uuid.to_string(),
            first_owner.to_string(),
        ),
        (
            second_metadata_owner_uuid.to_string(),
            second_owner.to_string(),
        ),
    ]);
    let body_owners = BTreeMap::from([
        (
            first_metadata_owner_uuid.to_string(),
            BodyOwnerSourceReference {
                kind: "ChartOfCharacteristicTypes".to_string(),
                canonical_name: "Domestic".to_string(),
                object_path: PathBuf::from("ChartsOfCharacteristicTypes/Domestic"),
            },
        ),
        (
            second_metadata_owner_uuid.to_string(),
            BodyOwnerSourceReference {
                kind: "ChartOfCharacteristicTypes".to_string(),
                canonical_name: "International".to_string(),
                object_path: PathBuf::from("ChartsOfCharacteristicTypes/International"),
            },
        ),
    ]);
    assert_eq!(
        selected_metadata_predefined_owner_ids(
            &[selected_row],
            &BTreeSet::from([document_uuid.to_string()]),
            &type_index,
            &owner_object_refs,
            &body_owners,
        ),
        BTreeSet::from([
            first_metadata_owner_uuid.to_string(),
            second_metadata_owner_uuid.to_string(),
        ])
    );
    assert!(matches!(
        parse_information_register_choice_parameter_value(
            &dtr(first_owner_type_uuid, shared_value_uuid),
            &type_index,
            &index,
        ),
        Some(MetadataChoiceParameterValue::DesignTimeRef(ref value))
            if value == "ChartOfCharacteristicTypes.Domestic.BankAccounts"
    ));
    assert!(matches!(
        parse_information_register_choice_parameter_value(
            &dtr(second_owner_type_uuid, shared_value_uuid),
            &type_index,
            &index,
        ),
        Some(MetadataChoiceParameterValue::DesignTimeRef(ref value))
            if value == "ChartOfCharacteristicTypes.International.BankAccounts"
    ));
    assert!(
        parse_information_register_choice_parameter_value(
            &dtr(third_owner_type_uuid, shared_value_uuid),
            &type_index,
            &index,
        )
        .is_none()
    );
    for same_owner_child in [
        "ChartOfCharacteristicTypes.Domestic.Attribute.BankAccounts",
        "ChartOfCharacteristicTypes.Domestic.Form.BankAccounts",
    ] {
        assert!(
            parse_information_register_choice_parameter_value(
                &dtr(first_owner_type_uuid, shared_value_uuid),
                &type_index,
                &BTreeMap::from([(shared_value_uuid.to_string(), same_owner_child.to_string(),)]),
            )
            .is_none()
        );
    }
    assert!(matches!(
        parse_information_register_choice_parameter_value(
            &dtr(first_owner_type_uuid, unique_value_uuid),
            &type_index,
            &BTreeMap::from([(
                unique_value_uuid.to_string(),
                "ChartOfCharacteristicTypes.Domestic.Unique".to_string(),
            )]),
        ),
        Some(MetadataChoiceParameterValue::DesignTimeRef(ref value))
            if value == "ChartOfCharacteristicTypes.Domestic.Unique"
    ));

    let mut metadata_refs = BTreeMap::from([(
        shared_value_uuid.to_string(),
        "Catalog.Foreign.Existing".to_string(),
    )]);
    extend_metadata_owner_value_references(&mut metadata_refs, &index).unwrap();
    assert_eq!(
        metadata_refs.get(shared_value_uuid).map(String::as_str),
        Some("Catalog.Foreign.Existing")
    );
    assert!(!metadata_refs.contains_key(unique_value_uuid));
    assert!(
        metadata_refs.contains_key(&metadata_owner_value_reference_key(
            first_owner,
            unique_value_uuid,
        ))
    );

    let conflict_key = metadata_owner_value_reference_key(first_owner, shared_value_uuid);
    let conflict = BTreeMap::from([(
        conflict_key,
        "ChartOfCharacteristicTypes.Domestic.OtherItem".to_string(),
    )]);
    assert!(extend_metadata_owner_value_references(&mut metadata_refs, &conflict).is_err());

    let mut same_owner_index = BTreeMap::new();
    let mut same_owner_ambiguous = BTreeSet::new();
    insert_predefined_item_references(
        &mut same_owner_index,
        &mut same_owner_ambiguous,
        first_owner,
        &[first_item],
    )
    .unwrap();
    let divergent = PredefinedItem {
        id: shared_value_uuid.to_string(),
        name: "OtherItem".to_string(),
        code: PredefinedItemCode::Text(String::new()),
        description: String::new(),
        data: PredefinedItemData::Generic {
            value_types: Vec::new(),
            is_folder: false,
        },
        children: Vec::new(),
    };
    assert!(
        insert_predefined_item_references(
            &mut same_owner_index,
            &mut same_owner_ambiguous,
            first_owner,
            &[divergent],
        )
        .is_err()
    );
}

#[test]
fn extracts_direct_metadata_references_from_selected_configuration_body_rows() {
    let first = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let second = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let body = deflate_for_test(format!("{{7,0,0,0,1,2,{first},{second},0}}").as_bytes());
    let rows = vec![
        ConfigRow {
            file_name: "cccccccc-cccc-4ccc-8ccc-cccccccccccc.a".to_string(),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_lower(&body),
        },
        ConfigRow {
            file_name: "cccccccc-cccc-4ccc-8ccc-cccccccccccc.9".to_string(),
            part_no: 0,
            data_size: body.len() as i64,
            binary_hex: encode_hex_lower(&body),
        },
    ];

    let refs = selected_configuration_direct_metadata_reference_file_names(&rows);

    assert_eq!(
        refs,
        BTreeSet::from([first.to_string(), second.to_string()])
    );
}

#[test]
fn writes_ws_reference_body_asset_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let ws_uuid = "88888888-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let ws_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{2,\r\n{{\"https://example.invalid/ws?wsdl\",0}},\r\n{{3,\r\n{{1,0,{ws_uuid}}},\"UpdateFiles\",{{1,\"en\",\"Update files\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222}},0}}"
            )
            .as_bytes(),
        );
    let ws_container = crate::v8_container::build_v8_container(&[
        crate::v8_container::V8Element {
            name: "0.wsdl".to_string(),
            header: crate::v8_container::make_v8_element_header("0.wsdl"),
            data: b"<definitions/>".to_vec(),
        },
        crate::v8_container::V8Element {
            name: "1.xsd".to_string(),
            header: crate::v8_container::make_v8_element_header("1.xsd"),
            data: b"<xs:schema/>".to_vec(),
        },
    ])
    .unwrap();
    let ws_body = deflate_for_test(&ws_container);
    let rows = vec![
        ConfigRow {
            file_name: ws_uuid.to_string(),
            part_no: 0,
            data_size: ws_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&ws_metadata),
        },
        ConfigRow {
            file_name: format!("{ws_uuid}.0"),
            part_no: 0,
            data_size: ws_body.len() as i64,
            binary_hex: encode_hex_for_test(&ws_body),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(dumped.source_asset_rows, 1);
    assert_eq!(
        fs::read(root.join("WSReferences/UpdateFiles/Ext/WSDefinition.xml")).unwrap(),
        b"\xEF\xBB\xBF<definitions/>".to_vec()
    );
    // Imported schemas travel in the same container and are written verbatim
    // under their own member names.
    assert_eq!(
        fs::read(root.join("WSReferences/UpdateFiles/Ext/1.xsd")).unwrap(),
        b"<xs:schema/>".to_vec()
    );
}

#[test]
fn writes_style_body_xml_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let style_uuid = "99999999-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let color_uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let font_uuid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let style_metadata = deflate_for_test(
            format!(
                "{{1,\r\n{{3,\r\n{{3,\r\n{{1,0,{style_uuid}}},\"Main\",{{1,\"en\",\"Main\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let color_metadata = deflate_for_test(
            format!(
                "{{1,{{3,0,{{\"#\",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{{3,2,{{37}}}}}},{{3,{{1,0,{color_uuid}}},\"ErrorBackColor\",{{1,\"en\",\"Error back color\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}},0}}"
            )
            .as_bytes(),
        );
    let font_metadata = deflate_for_test(
            format!(
                "{{1,{{3,1,{{\"#\",9cd510c8-abfc-11d4-9434-004095e12fc7,1,{{7,2,60,{{-31}},700,0,0,0,1,100}},0}},{{3,{{1,0,{font_uuid}}},\"StrikeFont\",{{1,\"en\",\"Strike font\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}},0}}"
            )
            .as_bytes(),
        );
    let style_body = deflate_for_test(
            format!(
                // Tags and member layout as the platform writes them: the
                // body opens `{1,<count>,…}`, colour and border values open
                // `{3,…}` and font values `{7,kind,mask,…}`. Taken from the
                // extracted `Styles/Основной/Ext/Style.xml` bodies of
                // Документооборот КОРП 3.0.21.3 and ERP УХ 3.2.12.6.
                "{{1,9,{{{{-1}},0,{{3,2,{{20}}}}}},{{{{-18}},2,{{3,1,{{-18}},0,0,0}}}},{{{{-20}},1,{{7,2,0,{{-20}},1,100}}}},{{{{-42}},0,{{3,0,{{14474460}}}}}},{{{{-43}},0,{{3,0,{{15658734}}}}}},{{{{-44}},0,{{3,3,{{-44}}}}}},{{{{-46}},0,{{3,2,{{14}}}}}},{{{{0,{color_uuid}}},0,{{3,0,{{13158655}}}}}},{{{{0,{font_uuid}}},1,{{7,2,60,{{-20}},400,0,0,1,1,100}}}}}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: style_uuid.to_string(),
            part_no: 0,
            data_size: style_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&style_metadata),
        },
        ConfigRow {
            file_name: format!("{style_uuid}.0"),
            part_no: 0,
            data_size: style_body.len() as i64,
            binary_hex: encode_hex_for_test(&style_body),
        },
        ConfigRow {
            file_name: color_uuid.to_string(),
            part_no: 0,
            data_size: color_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&color_metadata),
        },
        ConfigRow {
            file_name: font_uuid.to_string(),
            part_no: 0,
            data_size: font_metadata.len() as i64,
            binary_hex: encode_hex_for_test(&font_metadata),
        },
    ];

    let dumped = dump_table_rows(&root, "Config", rows, false, false, true).unwrap();

    assert_eq!(dumped.source_asset_rows, 1);
    let xml = fs::read_to_string(root.join("Styles/Main/Ext/Style.xml")).unwrap();
    assert!(xml.contains("<Style "));
    assert!(xml.contains("<Item name=\"FormBackColor\">"));
    assert!(xml.contains("<Color>web:Cream</Color>"));
    assert!(xml.contains("<Item name=\"ControlBorder\">"));
    assert!(xml.contains("<Border ref=\"style:ControlBorder\"/>"));
    assert!(xml.contains("<Item name=\"TextFont\">"));
    assert!(xml.contains("<Font ref=\"style:TextFont\" kind=\"StyleItem\"/>"));
    assert!(xml.contains("<Item name=\"NavigationColor\">"));
    assert!(xml.contains("<Color>#DCDCDC</Color>"));
    assert!(xml.contains("<Item name=\"AuxiliaryNavigationColor\">"));
    assert!(xml.contains("<Color>#EEEEEE</Color>"));
    assert!(xml.contains("<Item name=\"ActivityColor\">"));
    assert!(xml.contains("<Color>style:ActivityColor</Color>"));
    assert!(xml.contains("<Item name=\"AccentColor\">"));
    assert!(xml.contains("<Color>web:CadetBlue</Color>"));
    assert!(xml.contains("<Item name=\"StyleItem.ErrorBackColor\">"));
    assert!(xml.contains("<Color>#FFC8C8</Color>"));
    assert!(xml.contains("<Item name=\"StyleItem.StrikeFont\">"));
    assert!(xml.contains(
            "<Font ref=\"style:TextFont\" bold=\"false\" italic=\"false\" underline=\"false\" strikeout=\"true\" kind=\"StyleItem\"/>"
        ));

    let body_row = dumped
        .rows
        .iter()
        .find(|row| row.file_name == format!("{style_uuid}.0"))
        .unwrap();
    assert_eq!(
        body_row.source_asset_path.as_deref(),
        Some("Styles/Main/Ext/Style.xml")
    );
}

#[test]
fn builds_catalog_and_enum_reference_type_index_entries() {
    let catalog_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let catalog_object_type_id = "11111111-1111-4111-8111-111111111111";
    let catalog_ref_type_id = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let catalog_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{57,{catalog_object_type_id},22222222-2222-4222-8222-222222222222,{catalog_ref_type_id},33333333-3333-4333-8333-333333333333,\r\n{{0,\r\n{{3,\r\n{{1,0,{catalog_uuid}}},\"Customers\",{{1,\"en\",\"Customers\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let enum_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let enum_ref_type_id = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let enum_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{20,{enum_ref_type_id},eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee,ffffffff-ffff-4fff-ffff-ffffffffffff,11111111-2222-4333-8444-555555555555,\r\n{{0,\r\n{{3,\r\n{{1,0,{enum_uuid}}},\"Statuses\",{{1,\"en\",\"Statuses\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: catalog_uuid.to_string(),
            part_no: 0,
            data_size: catalog_blob.len() as i64,
            binary_hex: encode_hex_for_test(&catalog_blob),
        },
        ConfigRow {
            file_name: enum_uuid.to_string(),
            part_no: 0,
            data_size: enum_blob.len() as i64,
            binary_hex: encode_hex_for_test(&enum_blob),
        },
    ];

    let index = build_metadata_type_index(&rows);

    assert_eq!(
        index.get(catalog_object_type_id).map(String::as_str),
        Some("cfg:CatalogObject.Customers")
    );
    assert_eq!(
        index.get(catalog_ref_type_id).map(String::as_str),
        Some("cfg:CatalogRef.Customers")
    );
    assert_eq!(
        index.get(enum_ref_type_id).map(String::as_str),
        Some("cfg:EnumRef.Statuses")
    );
}

#[test]
fn builds_object_family_generated_type_index_entries() {
    let defined_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let defined_type_id = "11111111-1111-4111-8111-111111111111";
    let defined_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{0,{defined_type_id},22222222-2222-4222-8222-222222222222,\r\n{{3,\r\n{{1,0,{defined_uuid}}},\"OwnerType\",{{1,\"en\",\"Owner type\"}},\"\"}},{{\"Pattern\",{{\"B\"}}}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let constant_uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let constant_value_manager_type_id = "33333333-3333-4333-8333-333333333333";
    let constant_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{16,\r\n{{27,\r\n{{2,\r\n{{3,\r\n{{1,0,{constant_uuid}}},\"UseFeature\",{{1,\"en\",\"Use feature\"}},\"\"}},{{\"Pattern\",{{\"B\"}}}}\r\n}}}},44444444-4444-4444-8444-444444444444,55555555-5555-4555-8555-555555555555,{constant_value_manager_type_id},66666666-6666-4666-8666-666666666666}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let business_uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let business_object_type_id = "77777777-7777-4777-8777-777777777777";
    let business_ref_type_id = "88888888-8888-4888-8888-888888888888";
    let business_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{30,\r\n{{3,\r\n{{1,0,{business_uuid}}},\"Approval\",{{1,\"en\",\"Approval\"}},\"\"}},1,{business_object_type_id},99999999-9999-4999-8999-999999999999,{business_ref_type_id},aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let document_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let document_object_type_id = "99999999-9999-4999-8999-999999999991";
    let document_ref_type_id = "99999999-9999-4999-8999-999999999992";
    let document_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{40,{document_object_type_id},99999999-9999-4999-8999-999999999993,{document_ref_type_id},99999999-9999-4999-8999-999999999994,\r\n{{0,\r\n{{3,\r\n{{1,0,{document_uuid}}},\"Invoice\",{{1,\"en\",\"Invoice\"}},\"\"}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let exchange_uuid = "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee";
    let exchange_ref_type_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let exchange_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{37,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,cccccccc-cccc-4ccc-8ccc-cccccccccccc,{exchange_ref_type_id},dddddddd-dddd-4ddd-8ddd-dddddddddddd,\r\n{{3,\r\n{{1,0,{exchange_uuid}}},\"Sync\",{{1,\"en\",\"Sync\"}},\"\"}}\r\n}},0}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: defined_uuid.to_string(),
            part_no: 0,
            data_size: defined_blob.len() as i64,
            binary_hex: encode_hex_for_test(&defined_blob),
        },
        ConfigRow {
            file_name: constant_uuid.to_string(),
            part_no: 0,
            data_size: constant_blob.len() as i64,
            binary_hex: encode_hex_for_test(&constant_blob),
        },
        ConfigRow {
            file_name: business_uuid.to_string(),
            part_no: 0,
            data_size: business_blob.len() as i64,
            binary_hex: encode_hex_for_test(&business_blob),
        },
        ConfigRow {
            file_name: document_uuid.to_string(),
            part_no: 0,
            data_size: document_blob.len() as i64,
            binary_hex: encode_hex_for_test(&document_blob),
        },
        ConfigRow {
            file_name: exchange_uuid.to_string(),
            part_no: 0,
            data_size: exchange_blob.len() as i64,
            binary_hex: encode_hex_for_test(&exchange_blob),
        },
    ];

    let index = build_metadata_type_index(&rows);

    assert_eq!(
        index.get(defined_type_id).map(String::as_str),
        Some("cfg:DefinedType.OwnerType")
    );
    assert_eq!(
        index
            .get(constant_value_manager_type_id)
            .map(String::as_str),
        Some("cfg:ConstantValueManager.UseFeature")
    );
    assert_eq!(
        index.get(business_object_type_id).map(String::as_str),
        Some("cfg:BusinessProcessObject.Approval")
    );
    assert_eq!(
        index.get(business_ref_type_id).map(String::as_str),
        Some("cfg:BusinessProcessRef.Approval")
    );
    assert_eq!(
        index.get(document_object_type_id).map(String::as_str),
        Some("cfg:DocumentObject.Invoice")
    );
    assert_eq!(
        index.get(document_ref_type_id).map(String::as_str),
        Some("cfg:DocumentRef.Invoice")
    );
    assert_eq!(
        index.get(exchange_ref_type_id).map(String::as_str),
        Some("cfg:ExchangePlanRef.Sync")
    );
}

fn sequence_raw_for_generated_type_index_test(
    sequence_uuid: &str,
    name: &str,
    generated_type_fields: &[String],
    header_index: usize,
) -> String {
    assert_eq!(generated_type_fields.len(), 6);
    assert!(header_index >= 7);
    let header = format!(
        "{{0,\r\n{{3,\r\n{{1,0,{sequence_uuid}}},\"{name}\",{{1,\"en\",\"Sequence under test\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}}"
    );
    let mut fields = vec!["6".to_string()];
    fields.extend(generated_type_fields.iter().cloned());
    fields.resize(header_index, "0".to_string());
    fields.push(header);
    fields.push("{0}".to_string());
    format!("{{1,\r\n{{{}\r\n}},0}}", fields.join(",\r\n"))
}

fn config_row_from_raw_for_generated_type_test(file_name: &str, raw: &str) -> ConfigRow {
    let blob = deflate_for_test(raw.as_bytes());
    ConfigRow {
        file_name: file_name.to_string(),
        part_no: 0,
        data_size: blob.len() as i64,
        binary_hex: encode_hex_for_test(&blob),
    }
}

#[test]
fn builds_sequence_generated_type_index_from_guarded_code6_raw_metadata() {
    let sequence_uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let generated_type_fields = (0..6)
        .map(|_| uuid::Uuid::new_v4().hyphenated().to_string())
        .collect::<Vec<_>>();
    let raw = sequence_raw_for_generated_type_index_test(
        &sequence_uuid,
        "SequenceProbe_42",
        &generated_type_fields,
        7,
    );
    let index = build_metadata_type_index(&[config_row_from_raw_for_generated_type_test(
        &sequence_uuid,
        &raw,
    )]);

    assert_eq!(index.len(), 3);
    for (field_index, generated_type) in [
        (0usize, "SequenceRecord"),
        (2, "SequenceManager"),
        (4, "SequenceRecordSet"),
    ] {
        let expected = format!("cfg:{generated_type}.SequenceProbe_42");
        assert_eq!(
            index
                .get(&generated_type_fields[field_index])
                .map(String::as_str),
            Some(expected.as_str())
        );
    }
    for value_id_index in [1usize, 3, 5] {
        assert!(!index.contains_key(&generated_type_fields[value_id_index]));
    }
}

#[test]
fn keeps_code6_role_with_header_index_one_out_of_sequence_type_index() {
    let role_uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let field_three_uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let field_five_uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let raw = format!(
        "{{1,\r\n{{6,\r\n{{3,\r\n{{1,0,{role_uuid}}},\"RoleUnderTest\",{{1,\"en\",\"Role under test\"}},\"\"}},0,{field_three_uuid},0,{field_five_uuid},0\r\n}},0}}"
    );
    let fields = metadata_object_fields(&raw).unwrap();

    assert_eq!(metadata_header_field_index(&fields, &role_uuid), Some(1));
    assert!(
        build_metadata_type_index(&[config_row_from_raw_for_generated_type_test(
            &role_uuid, &raw,
        )])
        .is_empty()
    );
}

#[test]
fn rejects_malformed_sequence_generated_type_guards() {
    let sequence_uuid = uuid::Uuid::new_v4().hyphenated().to_string();
    let generated_type_fields = (0..6)
        .map(|_| uuid::Uuid::new_v4().hyphenated().to_string())
        .collect::<Vec<_>>();
    let mut malformed_uuid_fields = generated_type_fields.clone();
    malformed_uuid_fields[1] = "not-a-uuid".to_string();
    let cases = [
        (
            "malformed UUID range",
            sequence_raw_for_generated_type_index_test(
                &sequence_uuid,
                "MalformedSequence",
                &malformed_uuid_fields,
                7,
            ),
        ),
        (
            "wrong header index",
            sequence_raw_for_generated_type_index_test(
                &sequence_uuid,
                "ShiftedSequence",
                &generated_type_fields,
                8,
            ),
        ),
    ];

    for (case, raw) in cases {
        let index = build_metadata_type_index(&[config_row_from_raw_for_generated_type_test(
            &sequence_uuid,
            &raw,
        )]);
        assert!(index.is_empty(), "{case}");
    }
}

#[test]
fn builds_exchange_plan_code_36_generated_type_index_entries() {
    let exchange_uuid = "99999999-9999-4999-8999-999999999999";
    let object_type_id = "22222222-2222-4222-8222-222222222221";
    let ref_type_id = "33333333-3333-4333-8333-333333333331";
    let selection_type_id = "55555555-5555-4555-8555-555555555551";
    let list_type_id = "66666666-6666-4666-8666-666666666661";
    let manager_type_id = "44444444-4444-4444-8444-444444444441";
    let tail = exchange_plan_default_owner_tail_for_test();
    let raw = exact_exchange_plan_root_for_test(exchange_uuid, "36", &tail);
    let blob = deflate_for_test(raw.as_bytes());
    let rows = vec![ConfigRow {
        file_name: exchange_uuid.to_string(),
        part_no: 0,
        data_size: blob.len() as i64,
        binary_hex: encode_hex_for_test(&blob),
    }];

    let index = build_metadata_type_index(&rows);

    for (type_id, generated_type) in [
        (object_type_id, "ExchangePlanObject"),
        (ref_type_id, "ExchangePlanRef"),
        (selection_type_id, "ExchangePlanSelection"),
        (list_type_id, "ExchangePlanList"),
        (manager_type_id, "ExchangePlanManager"),
    ] {
        let expected = format!("cfg:{generated_type}.Sync");
        assert_eq!(
            index.get(type_id).map(String::as_str),
            Some(expected.as_str())
        );
    }
}

#[test]
fn empty_ref_recovery_production_has_no_fixture_literals() {
    let production = include_str!("mod.rs");
    for forbidden in [
        "aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa",
        "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb",
        "dddddddd-4444-4444-8444-dddddddddddd",
        "CurrenciesRenamed",
        "PaymentStateRenamed",
        "DataProcessors/Loader.xml",
    ] {
        assert!(
            !production.contains(forbidden),
            "production literal: {forbidden}"
        );
    }
}

#[test]
fn formats_metadata_types_with_typeset_for_defined_type_references() {
    let xml = format_metadata_types_xml_with_indent(
        &[
            ConstantValueType::Reference {
                reference: "cfg:CatalogRef.Products".to_string(),
            },
            ConstantValueType::Reference {
                reference: "cfg:DefinedType.TradeOffer".to_string(),
            },
            ConstantValueType::String {
                length: Some(25),
                allowed_length_flag: 0,
            },
        ],
        "\t\t\t",
    );

    assert!(
        xml.contains("<v8:Type>cfg:CatalogRef.Products</v8:Type>"),
        "{xml}"
    );
    assert!(
        xml.contains("<v8:TypeSet>cfg:DefinedType.TradeOffer</v8:TypeSet>"),
        "{xml}"
    );
    assert!(xml.contains("<v8:Type>xs:string</v8:Type>"), "{xml}");
    assert!(xml.contains("<v8:StringQualifiers>"), "{xml}");
}

#[test]
fn catalog_default_presentation_production_has_no_fixture_literals() {
    let production = include_str!("mod.rs");
    for forbidden in [
        "ВерсииРасширений",
        "ВерсииФайлов",
        "ОчередьЗаданий",
        "ПоставляемыеДанные",
        "УдалитьОчередьЗаданий",
        "ХранилищеДвоичныхДанных",
        "ЯзыкиПечатныхФорм",
        "UnresolvedNativeException",
        "ExtensionRevisionsRenamed",
    ] {
        assert!(
            !production.contains(forbidden),
            "production literal: {forbidden}"
        );
    }
}

fn document_attribute_wrapper_for_test(
    wrapper_code: u32,
    attribute_uuid: &str,
    pattern: &str,
    fill_value: &str,
    fill_from_filling_value: &str,
    data_history: &str,
) -> String {
    let zero_uuid = "00000000-0000-0000-0000-000000000000";
    let payload = r##"{27,
{2,
{3,{1,0,$ATTRIBUTE},"TrackChanges",{1,"en","Track changes"},"" ,0,0,$ZERO,0},
$PATTERN
},
0,{0},{0},0,"",0,
{"U"},{"U"},0,$ZERO,2,0,
{5006,0},
{3,0,0},
{0,0},
0,{0},$FILL,$FILL_FROM,0,0
}"##
    .replace("$ATTRIBUTE", attribute_uuid)
    .replace("$ZERO", zero_uuid)
    .replace("$PATTERN", pattern)
    .replace("$FILL_FROM", fill_from_filling_value)
    .replace("$FILL", fill_value);
    match wrapper_code {
        5 => format!("{{5,{payload},2,1,{data_history}}}"),
        6 => format!("{{6,{payload},2,1,{data_history},0,{{1,{zero_uuid}}}}}"),
        8 => format!("{{8,{payload},2,1,{data_history}}}"),
        _ => panic!("unsupported test wrapper code"),
    }
}

#[test]
fn builds_register_and_characteristic_chart_reference_type_index_entries() {
    let info_register_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let record_type_id = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let record_set_type_id = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
    let info_register_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{33,{record_type_id},11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,55555555-5555-4555-8555-555555555555,66666666-6666-4666-8666-666666666666,77777777-7777-4777-8777-777777777777,{record_set_type_id},88888888-8888-4888-8888-888888888888,99999999-9999-4999-8999-999999999999,aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee,ffffffff-ffff-4fff-8fff-ffffffffffff,eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee,\r\n{{0,\r\n{{3,\r\n{{1,0,{info_register_uuid}}},\"Prices\",{{1,\"en\",\"Prices\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let chart_uuid = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let chart_object_type_id = "eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee";
    let chart_ref_type_id = "ffffffff-ffff-4fff-ffff-ffffffffffff";
    let chart_blob = deflate_for_test(
            format!(
                "{{1,\r\n{{34,{chart_object_type_id},11111111-1111-4111-8111-111111111111,{chart_ref_type_id},22222222-2222-4222-8222-222222222222,33333333-3333-4333-8333-333333333333,44444444-4444-4444-8444-444444444444,55555555-5555-4555-8555-555555555555,66666666-6666-4666-8666-666666666666,77777777-7777-4777-8777-777777777777,88888888-8888-4888-8888-888888888888,99999999-9999-4999-8999-999999999999,aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee,\r\n{{0,\r\n{{3,\r\n{{1,0,{chart_uuid}}},\"ExpenseItems\",{{1,\"en\",\"Expense items\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\r\n}},0}}\r\n}}"
            )
            .as_bytes(),
        );
    let rows = vec![
        ConfigRow {
            file_name: info_register_uuid.to_string(),
            part_no: 0,
            data_size: info_register_blob.len() as i64,
            binary_hex: encode_hex_for_test(&info_register_blob),
        },
        ConfigRow {
            file_name: chart_uuid.to_string(),
            part_no: 0,
            data_size: chart_blob.len() as i64,
            binary_hex: encode_hex_for_test(&chart_blob),
        },
    ];

    let index = build_metadata_type_index(&rows);

    assert_eq!(
        index.get(record_type_id).map(String::as_str),
        Some("cfg:InformationRegisterRecord.Prices")
    );
    assert_eq!(
        index.get(record_set_type_id).map(String::as_str),
        Some("cfg:InformationRegisterRecordSet.Prices")
    );
    assert_eq!(
        index.get(chart_object_type_id).map(String::as_str),
        Some("cfg:ChartOfCharacteristicTypesObject.ExpenseItems")
    );
    assert_eq!(
        index.get(chart_ref_type_id).map(String::as_str),
        Some("cfg:ChartOfCharacteristicTypesRef.ExpenseItems")
    );
}

#[test]
fn detects_ext_picture_binary_file_names() {
    assert_eq!(
        ext_picture_file_name(b"\x89PNG\r\n\x1a\npayload"),
        "Picture.png"
    );
    assert_eq!(ext_picture_file_name(b"GIF87apayload"), "Picture.gif");
    assert_eq!(ext_picture_file_name(b"GIF89apayload"), "Picture.gif");
    assert_eq!(
        ext_picture_file_name(b"\xff\xd8\xff\xe0payload"),
        "Picture.jpg"
    );
    assert_eq!(ext_picture_file_name(b"BMpayload"), "Picture.bmp");
    assert_eq!(
        ext_picture_file_name(b"\x00\x00\x01\x00payload"),
        "Picture.ico"
    );
    assert_eq!(ext_picture_file_name(b"PK\x03\x04payload"), "Picture.zip");
}

#[test]
fn writes_extracted_metadata_xml_to_source_layout() {
    let root = std::env::temp_dir().join(format!(
        "ibcmd-rs-mssql-dump-test-{}",
        uuid::Uuid::new_v4().hyphenated()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let uuid = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let blob = deflate_for_test(document_metadata_text_for_test(uuid, "Invoice").as_bytes());
    let row = ConfigRow {
        file_name: uuid.to_string(),
        part_no: 0,
        data_size: blob.len() as i64,
        binary_hex: encode_hex_for_test(&blob),
    };

    let dumped = dump_table_rows(&root, "Config", vec![row], false, false, true).unwrap();

    assert_eq!(dumped.metadata_xml_rows, 1);
    assert_eq!(
        dumped.rows[0].metadata_xml_path.as_deref(),
        Some("Documents/Invoice.xml")
    );
    let written = fs::read(root.join("Documents").join("Invoice.xml")).unwrap();
    let properties = parse_simple_metadata_xml_properties(&written).unwrap();
    assert_eq!(properties.kind, "Document");
    assert_eq!(properties.uuid, uuid);
}

fn encode_hex_for_test(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn deflate_for_test(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn binary_module_blob_for_test(storage_version: u32) -> Vec<u8> {
    deflate_for_test(&v8_container_for_test(
        storage_version,
        &[("image", b"compiled-image".as_slice()), ("info", b"info")],
    ))
}

fn v8_container_for_test(storage_version: u32, elements: &[(&str, &[u8])]) -> Vec<u8> {
    const V8_MAGIC_NUMBER: u32 = 0x7fff_ffff;
    const V8_PAGE_SIZE: usize = 512;
    const FILE_HEADER_SIZE: usize = 16;
    const BLOCK_HEADER_SIZE: usize = 31;
    const ELEM_ADDR_SIZE: usize = 12;

    let toc_len = elements.len() * ELEM_ADDR_SIZE;
    let mut offset = FILE_HEADER_SIZE + BLOCK_HEADER_SIZE + toc_len;
    let mut addresses = Vec::new();
    let mut prepared = Vec::new();
    for (name, data) in elements {
        let header = v8_element_header_for_test(name);
        let header_addr = offset;
        offset += BLOCK_HEADER_SIZE + V8_PAGE_SIZE;
        let data_addr = offset;
        offset += BLOCK_HEADER_SIZE + data.len().max(V8_PAGE_SIZE);
        addresses.push((header_addr, data_addr));
        prepared.push((header, *data));
    }

    let mut bytes = Vec::with_capacity(offset);
    bytes.extend_from_slice(&V8_MAGIC_NUMBER.to_le_bytes());
    bytes.extend_from_slice(&(V8_PAGE_SIZE as u32).to_le_bytes());
    bytes.extend_from_slice(&storage_version.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());

    let mut toc = Vec::new();
    for (header_addr, data_addr) in addresses {
        toc.extend_from_slice(&(header_addr as u32).to_le_bytes());
        toc.extend_from_slice(&(data_addr as u32).to_le_bytes());
        toc.extend_from_slice(&V8_MAGIC_NUMBER.to_le_bytes());
    }
    write_v8_block_for_test(&mut bytes, &toc, toc.len());

    for (header, data) in prepared {
        write_v8_block_for_test(&mut bytes, &header, V8_PAGE_SIZE);
        write_v8_block_for_test(&mut bytes, data, data.len().max(V8_PAGE_SIZE));
    }
    bytes
}

fn v8_element_header_for_test(name: &str) -> Vec<u8> {
    let mut header = vec![0; 20];
    for unit in name.encode_utf16() {
        header.extend_from_slice(&unit.to_le_bytes());
    }
    header.extend_from_slice(&[0, 0, 0, 0]);
    header
}

fn write_v8_block_for_test(target: &mut Vec<u8>, data: &[u8], page_size: usize) {
    let header = format!(
        "\r\n{:08x} {:08x} {:08x} \r\n",
        data.len(),
        page_size,
        0x7fff_ffffu32
    );
    target.extend_from_slice(header.as_bytes());
    target.extend_from_slice(data);
    target.resize(target.len() + page_size - data.len(), 0);
}

fn push_native_bcp_row(
    target: &mut Vec<u8>,
    file_name: &str,
    part_no: i32,
    data_size: i64,
    binary: &[u8],
) {
    let mut name_bytes = Vec::new();
    for unit in file_name.encode_utf16() {
        name_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    target.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    target.extend_from_slice(&name_bytes);
    target.extend_from_slice(&part_no.to_le_bytes());
    target.extend_from_slice(&data_size.to_le_bytes());
    target.extend_from_slice(&(binary.len() as i64).to_le_bytes());
    target.extend_from_slice(binary);
}

const CALCULATION_PRESENTATIONS_TEST_UUID: &str = "44444444-4444-4444-8444-444444444444";

#[test]
fn accumulation_totals_has_no_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "44947459-75aa-48e8-b40f-907177c2afb3",
        "6707f7f5-4a6c-4d8b-84cf-483768cb71b9",
        "_ДемоОстаткиТоваровВМестахХранения",
        "_ДемоОборотыПоСчетамНаОплату",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn accumulation_presentations_have_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "44947459-75aa-48e8-b40f-907177c2afb3",
        "6707f7f5-4a6c-4d8b-84cf-483768cb71b9",
        "_ДемоОстаткиТоваровВМестахХранения",
        "_ДемоОборотыПоСчетамНаОплату",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn calculation_presentations_have_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "a6756af4-964f-400d-97d4-0bd3f5916693",
        "_ДемоОсновныеНачисления",
        "ca9501a5-a0d3-422e-afd3-8c8cfbbcbb01",
        "03ccda6c-33a9-4c9e-9f21-27fc6dd07aaf",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn calculation_period_has_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "a6756af4-964f-400d-97d4-0bd3f5916693",
        "_ДемоОсновныеНачисления",
        "ca9501a5-a0d3-422e-afd3-8c8cfbbcbb01",
        "03ccda6c-33a9-4c9e-9f21-27fc6dd07aaf",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn calculation_include_help_has_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "a6756af4-964f-400d-97d4-0bd3f5916693",
        "_ДемоОсновныеНачисления",
        "ca9501a5-a0d3-422e-afd3-8c8cfbbcbb01",
        "03ccda6c-33a9-4c9e-9f21-27fc6dd07aaf",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn calculation_form_pair_has_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "a6756af4-964f-400d-97d4-0bd3f5916693",
        "dafd4131-f955-4461-b7c2-726df6d62fbb",
        "_ДемоОсновныеНачисления",
        "ФормаСписка",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn selected_calculation_metadata_requests_object_reference_index() {
    let calculation = MetadataTextRow {
        file_name: CALCULATION_PRESENTATIONS_TEST_UUID.to_string(),
        text: String::new(),
        object_code: Some(21),
        header: Some(MetadataHeader {
            uuid: CALCULATION_PRESENTATIONS_TEST_UUID.to_string(),
            name: "Payroll".to_string(),
            synonyms: Vec::new(),
            comment: String::new(),
        }),
        kind: Some("CalculationRegister".to_string()),
        folder: Some("CalculationRegisters"),
    };
    let needs = selected_metadata_source_reference_index_needs(&[calculation])
        .expect("calculation register selected metadata needs");

    assert!(needs.object_refs);
    assert!(needs.form_refs);
    assert!(needs.template_refs);
    assert!(needs.type_index);
}

#[test]
fn calculation_schedule_has_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "6669f240-717a-464b-b0c0-5ce915ef0e1f",
        "7750e305-f705-4e69-abb3-9a0c285896bc",
        "b8c6245a-6715-4804-bc90-1d467ec9cd5b",
        "a1c76fb2-6237-41a1-8b2f-66d8c1ed2fd9",
        "_ДемоГрафикиРаботы",
        "_ДемоОсновныеНачисления",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn calculation_full_text_search_has_no_production_corpus_literals() {
    let source = include_str!("mod.rs");
    for forbidden in [
        "a6756af4-964f-400d-97d4-0bd3f5916693",
        "_ДемоОсновныеНачисления",
        "Начисления.xml",
        "Удержания.xml",
    ] {
        assert!(!source.contains(forbidden));
    }
}

#[test]
fn form_table_visible_precedes_user_visible_and_title_location() {
    // Native `Table` runs `Representation Visible UserVisible TitleLocation`.
    use crate::form_schema::{FORM_TABLE_XML_ORDER, FormTableXmlProperty};

    let order = FORM_TABLE_XML_ORDER;
    let position = |property| {
        order
            .iter()
            .position(|candidate| *candidate == property)
            .unwrap()
    };
    assert!(
        position(FormTableXmlProperty::Representation) < position(FormTableXmlProperty::Visible)
    );
    assert!(position(FormTableXmlProperty::Visible) < position(FormTableXmlProperty::UserVisible));
    assert!(
        position(FormTableXmlProperty::UserVisible) < position(FormTableXmlProperty::TitleLocation)
    );
}

/// Slot 30 of the `SpreadSheetDocumentField` option tuple is one selection-show
/// code, and `2` is the `DontShow` the reading previously left as a hole.
///
/// Evidence: UT 11.5.27.75 spells out 222 such tuples -- 190 hold `1` and write
/// nothing, 15 hold `0` and write `WhenActive`, 1 holds `3` and writes
/// `WhenMultipleCellsSelected`, and the 16 that hold `2` are exactly the 16
/// items the platform writes `DontShow` on, among them `КарточкаКатегории` of
/// `DataProcessors/РаботаСНоменклатурой/Forms/КарточкаКатегории`.
#[test]
fn spreadsheet_document_field_selection_show_mode_reads_every_observed_code() {
    for (code, expected) in [
        ("0", Some("WhenActive")),
        ("1", None),
        ("2", Some("DontShow")),
        ("3", Some("WhenMultipleCellsSelected")),
        // Isolated 8.3.27.2214 contrast: options 11 and 30 hold 1 and 4.
        ("4", Some("WhenMultipleCellsSelectedWhenActive")),
        ("5", None),
    ] {
        let mut fields = vec!["0"; 59];
        fields[5] = "6";
        let mut options = vec!["0"; 32];
        options[0] = "13";
        options[11] = if code == "0" { "0" } else { "1" };
        options[30] = code;
        let schema = crate::form_schema::FormFieldSchema::from_raw_layout(
            "37",
            59,
            "SpreadSheetDocumentField",
            0,
            Some("6"),
            &options,
        )
        .expect("spreadsheet field schema");
        let properties = schema
            .spreadsheet_document_properties(&fields, &options)
            .expect("spreadsheet properties");
        assert_eq!(properties.selection_show_mode, expected, "code {code}");
    }
}

/// `Enabled` is slot `13 + top_level_offset` on every field kind the schema
/// admits, not only on the four it used to be restricted to.
///
/// Evidence: UT 11.5.27.75. `0` marks exactly the items the platform writes
/// `<Enabled>false</Enabled>` on - `RadioButtonField` 6 of 1 386,
/// `SpreadSheetDocumentField` 1 of 222, `HTMLDocumentField` 1 of 178 - and no
/// `0` occurs on the 68 `TextDocumentField`, 41 `FormattedDocumentField`, 7
/// `CalendarField` or 2 `GraphicalSchemaField` items, none of which carries the
/// element.
#[test]
fn field_schema_enabled_reads_slot_thirteen_on_every_admitted_kind() {
    for (tag, discriminator, options_len, options_kind) in [
        ("InputField", "2", 66usize, "36"),
        ("LabelField", "1", 20, "11"),
        ("CheckBoxField", "3", 13, "11"),
        ("PictureField", "4", 24, "10"),
        ("RadioButtonField", "5", 12, "8"),
        ("SpreadSheetDocumentField", "6", 32, "13"),
        ("TextDocumentField", "7", 16, "5"),
        ("CalendarField", "8", 24, "6"),
        ("GraphicalSchemaField", "14", 14, "3"),
        ("HTMLDocumentField", "15", 13, "3"),
        ("FormattedDocumentField", "17", 16, "1"),
    ] {
        let mut options = vec!["0"; options_len];
        options[0] = options_kind;
        let schema = crate::form_schema::FormFieldSchema::from_raw_layout(
            "37",
            59,
            tag,
            0,
            Some(discriminator),
            &options,
        )
        .unwrap_or_else(|| panic!("{tag} schema"));
        let mut fields = vec!["1"; 59];
        assert_eq!(schema.enabled(&fields), None, "{tag} default");
        fields[13] = "0";
        assert_eq!(schema.enabled(&fields), Some(false), "{tag} disabled");
    }
}

/// Slot `25 + top_level_offset` is the footer alignment of every field kind the
/// field schema admits, and it spells three written codes, not one.
///
/// Codes below are the ones the native UT 11.5.27.75 tree writes: `0` on the
/// 241 items that say `Left`, `1` on the 5 that say `Center`, `2` on the 14
/// that say `Right` and `3` on the 58 861 that carry no element -- the same
/// table on `InputField` (143/0/9 written), `LabelField` (71/2/0),
/// `PictureField` (9/3/5) and every other admitted kind.
#[test]
fn field_footer_horizontal_align_decodes_every_written_code() {
    for (item_tag, discriminator, options_len, options_kind) in [
        ("InputField", "2", 66usize, "36"),
        ("LabelField", "1", 20, "11"),
        ("PictureField", "4", 24, "10"),
        ("CheckBoxField", "3", 13, "11"),
    ] {
        let mut options = vec!["0"; options_len];
        options[0] = options_kind;
        let schema = crate::form_schema::FormFieldSchema::from_raw_layout(
            "37",
            59,
            item_tag,
            0,
            Some(discriminator),
            &options,
        )
        .unwrap();
        for (code, expected) in [
            ("0", Some("Left")),
            ("1", Some("Center")),
            ("2", Some("Right")),
            ("3", None),
        ] {
            let mut fields = vec!["0"; 59];
            fields[25] = code;
            assert_eq!(
                schema.footer_horizontal_align(&fields),
                expected,
                "{item_tag} footer alignment code {code}"
            );
        }
    }
}

/// A `Pages` event container is identified by its own shape, not by its two
/// representation members agreeing.
///
/// The container below is the native one of the `Pages` `Страницы` of
/// `Documents/АктКонтроляКачестваТоваров/Forms/ФормаДокумента`, whose members 1
/// and 5 read `1` and `6`; 51 of the 2 687 native `Pages` are shaped like this
/// and ten of them carry an `OnCurrentPageChange` handler.
#[test]
fn pages_event_container_admits_disagreeing_representation_members() {
    let disagreeing = ["4", "1", "{0,1,0}", "2", "0", "6"];
    let schema = crate::form_schema::FormChildItemEventCollectionSchema::from_pages_layout(
        "22",
        34,
        "Pages",
        Some("3"),
        &disagreeing,
    )
    .expect("the container shape is what identifies the collection");
    assert_eq!(schema.collection_slot(), 2);
    assert_eq!(
        schema.event_name("526c501f-ed3f-4db4-8731-fd0324707501"),
        Some("OnCurrentPageChange")
    );
    // The shape members themselves still gate the slot.
    for broken in [
        ["5", "1", "{0,1,0}", "2", "0", "6"],
        ["4", "1", "{0,1,0}", "3", "0", "6"],
        ["4", "1", "{0,1,0}", "2", "1", "6"],
    ] {
        assert_eq!(
            crate::form_schema::FormChildItemEventCollectionSchema::from_pages_layout(
                "22",
                34,
                "Pages",
                Some("3"),
                &broken,
            ),
            None
        );
    }
}

#[test]
fn accepts_the_declared_shifted_chart_field_layout() {
    let options = [
        "1", "50", "10", "1", "1", "{0,1,0}", "1", "0", "0", "1", "0",
    ];
    let schema = crate::form_schema::FormSpecialFieldSchema::from_raw_layout(
        "37",
        60,
        Some("11"),
        1,
        &options,
        Some("0"),
    )
    .expect("conditional-appearance prefix shifts the whole declared record");
    assert_eq!(schema.xml_tag(), "ChartField");

    let mut fields = vec!["3"; 60];
    fields[54] = "1";
    assert_eq!(
        schema.group_horizontal_align(&fields),
        Some(crate::form_schema::FormFieldGroupHorizontalAlign::Center)
    );

    let progress_options = [
        "4",
        "32",
        "1",
        "1",
        "0",
        "0",
        "100",
        "0",
        "0",
        "1",
        "{3,4,{0}}",
        "1",
        "0",
        "0",
        "1",
        "0",
    ];
    assert_eq!(
        crate::form_schema::FormSpecialFieldSchema::from_raw_layout(
            "37",
            60,
            Some("9"),
            1,
            &progress_options,
            Some("0"),
        )
        .expect("conditional-UserVisible prefix shifts the progress bar")
        .xml_tag(),
        "ProgressBarField"
    );
}

#[test]
fn reads_checkbox_item_height_from_the_revision_that_declares_it() {
    let options = [
        "11",
        "0",
        "{3,4,{0}}",
        "{3,4,{0}}",
        "2",
        "{1,0}",
        "{3,4,{0}}",
        "{7,3,0,1,100}",
        "0",
        "0",
        "1",
        "0",
        "2",
    ];
    let schema =
        crate::form_schema::FormCheckBoxFieldSchema::from_raw_layout("37", 59, Some("3"), &options)
            .expect("revision-11 checkbox layout");
    assert_eq!(schema.item_height(&options).as_deref(), Some("1"));
}

/// Real Subsystem text captured from ERP UH 3.2.12.6's `Web_Service.cf`
/// (`WebСервисУХ`, uuid `4070bb4b-b2e4-408e-9157-42cc46291d02`): a Subsystem
/// stored under discriminator 21, the same code the register families use.
/// Confirms both the header-index-1 classification rule in
/// `metadata_source_for_object_fields` and that
/// `parse_subsystem_properties_from_text` accepts code 21 as well as the
/// more common 22.
#[test]
fn code21_subsystem_classifies_and_extracts_like_code22() {
    let uuid = "4070bb4b-b2e4-408e-9157-42cc46291d02";
    let text = "{1,\r\n\
{21,\r\n\
{2,\r\n\
{1,0,4070bb4b-b2e4-408e-9157-42cc46291d02},\"WebСервисУХ\",\r\n\
{1,\"ru\",\"Web сервис УХ\"},\"\",0,1,7f676314-716a-4d54-8335-a71a3857b21c,3,00000000-0000-0000-0000-000000000000},1,\r\n\
{0,0},0,\r\n\
{4,0,\r\n\
{0},\"\",-1,-1,1,0,\"\"},\r\n\
{0},\r\n\
{0,4,\r\n\
{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,\r\n\
{1,776b91d8-2253-47db-8dd6-11b6c2b4df55}\r\n\
},\r\n\
{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,\r\n\
{1,d75fc78d-6801-4a64-9cd6-d79047ca2b24}\r\n\
},\r\n\
{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,\r\n\
{1,36e515e5-9db0-4a1c-9a68-1df7625bdfaa}\r\n\
},\r\n\
{\"#\",157fa490-4ce9-11d4-9415-008048da11f9,\r\n\
{1,300c8045-655d-41da-bf92-d3de432334e1}\r\n\
}\r\n\
}\r\n\
},1,\r\n\
{37f2fa9a-b276-11d4-9435-004095e12fc7,0}\r\n\
}";
    let code = parse_metadata_object_code(text);
    assert_eq!(code, Some(21));
    let source = metadata_source_for_text(21, text, uuid);
    assert_eq!(source, Some(("Subsystem", "Subsystems")));

    let audit = metadata_text_row_audit_from_text(uuid, text.to_string());
    match audit {
        MetadataTextRowAudit::Extracted(row) => {
            assert_eq!(row.kind.as_deref(), Some("Subsystem"));
            assert_eq!(row.folder, Some("Subsystems"));
        }
        MetadataTextRowAudit::ExtractedWithWarning(row, miss) => {
            panic!(
                "expected clean extraction, got warning {miss:?} for row kind={:?} folder={:?}",
                row.kind, row.folder
            );
        }
        MetadataTextRowAudit::Miss(miss) => panic!("expected extraction, got miss {miss:?}"),
    }
}

/// Real MOXCEL body captured from ERP UH 3.2.12.6 (`Web_Service.cf` and
/// `MDM_Management.cf` carry the identical body), data processor
/// `УниверсальнаяОтчетностьПоРегистрамУХ`, template `ОтчетПоПроводкам`.
///
/// Its line table has five entries and cites all five (full coverage), so
/// `compact_moxel_line_table`'s coverage check alone would keep it in stored
/// order: `[None/1, Solid/1, Solid/2, Dotted/1, ThinDashed/1]`. But the
/// platform publishes `[None/1, Solid/2, Solid/1, ThinDashed/1, Dotted/1]` -
/// confirmed against native ERP UH `Web_Service`/`MDM_Management` output
/// (both went from the single differing file on `ws` to 29/29). The
/// discriminator: this table's first *stored* entry is also the first entry
/// any format *cites* (citation order starts `[0, ...]`), unlike the SSL
/// demo and 1С:УТ full-coverage tables documented on
/// `compact_moxel_line_table` (their citation order starts with a raw index
/// other than 0, and reordering them breaks a byte-exact match) - see
/// `docs/evidence/mxl-line-table-order-lead.md`.
#[test]
fn full_coverage_line_table_reorders_when_first_entry_is_first_cited() {
    let text =
        include_str!("../../../../tests/fixtures/moxel_transaction_report_line_order_raw.txt");
    let spreadsheet =
        parse_moxel_spreadsheet_text(text, &BTreeMap::new()).expect("parse spreadsheet body");
    let observed: Vec<(&str, usize)> = spreadsheet
        .lines
        .iter()
        .map(|line| (line.style, line.width))
        .collect();
    assert_eq!(
        observed,
        vec![
            ("None", 1),
            ("Solid", 2),
            ("Solid", 1),
            ("ThinDashed", 1),
            ("Dotted", 1),
        ],
        "a fully-covered line table must still reorder by citation when its \
         own first stored entry is the first entry any format cites"
    );
}

/// The extension-export state a form is read under, as
/// `form_body_entry::active_form_extension_export` takes it: the extended
/// configuration's compatibility mode, or `None` when it cannot be read.
fn extension_export_for_test(mode: Option<&str>) -> FormExtensionExport {
    FormExtensionExport {
        extended_compatibility_mode: mode.map(str::to_owned),
    }
}

/// One form for every reader of the extension-export state:
/// - a group with an explicit `Usual` behavior (the record of
///   `parses_live_usual_group_width_false_stretch_and_usual_behavior`);
/// - the planner of `planner_field_writes_its_own_geometry_drag_flag_and_events`
///   with its `EnableDrag` slot (6) set, as the ServiceDesk extension's planner
///   stores it;
/// - the input field of
///   `detailed_form_extraction_preserves_malformed_link_rejection_diagnostics`
///   with its `AvailableTypes` slot (34) holding a type;
/// - an attribute, a table column, two value lists' `ElementType` (one as a
///   type description, one as a bare pattern), an additional column and a
///   parameter, each typed by `dcsset:Filter` (`f6841c6b-…`) or
///   `ConditionalAppearance` (`7dd764b6-…`), platform types only the
///   form-schema column table names.
fn extension_export_probe_body() -> ParsedFormBodyBlob {
    const GROUP: &str = r#"{22,{1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,5,"ГруппаОсновная",{1,1,{"ru","Группа основная"}},{1,0},0,1,0,66,0,0,1,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{29,0,0,0,0,{0},{1,0},{"Pattern"},"",{3,4,{0}},0,0,0,1,{1,0},0,0,3,3,2,0,1,0,{3,4,{0}},0,2,0,0,0},0,1,0,1,0,0,0,0,0}"#;
    const PLANNER: &str = r#"{37,
{544,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,19,"Планировщик",0,0,
{1,1,
{"ru","Планировщик"}
},
{1,0},
{1,
{7}
},
{0},1,0,2,0,2,
{1,0},
{1,0},1,1,0,3,0,3,1,3,0,
{4,0,
{0},"",-1,-1,1,0,""},
{4,0,
{0},"",-1,-1,1,0,""},
{3,4,
{0}
},
{7,3,0,1,100},
{3,4,
{0}
},
{3,4,
{0}
},
{3,4,
{0}
},
{7,3,0,1,100},
{0,0,0},1,
{1,50,15,1,1,1,1,
{6,5e6c8466-44d0-4fd0-8d87-ac749c16ff60,"ПланировщикПриСменеТекущегоПериодаОтображения",68fc3ed6-a517-4843-a7a4-473cf4e27209,"ПланировщикПриОкончанииРедактирования",6f758c30-b414-4949-a236-584bccb0102a,"ПланировщикПередУдалением",82f5f464-5aa5-4efc-9813-51432c74ff8e,"ПланировщикПередНачаломРедактирования",b56fa930-855b-4e67-a87c-8ea917d1dfab,"ПланировщикПередНачаломБыстрогоРедактирования",b6aaed5c-8a5a-4a03-bd5b-1f14d0f099ec,"ПланировщикВыбор",1,0,5e6c8466-44d0-4fd0-8d87-ac749c16ff60,0,1,68fc3ed6-a517-4843-a7a4-473cf4e27209,0,1,6f758c30-b414-4949-a236-584bccb0102a,0,1,82f5f464-5aa5-4efc-9813-51432c74ff8e,0,1,b56fa930-855b-4e67-a87c-8ea917d1dfab,0,1,b6aaed5c-8a5a-4a03-bd5b-1f14d0f099ec,0,1},0,0,0},
{0,1,0},1,
{22,
{545,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,8,"ПланировщикКонтекстноеМеню",
{1,0},
{1,0},0,1,0,0,0,2,2,
{3,4,
{0}
},
{7,3,0,1,100},
{0,0,0},1,
{1,1},0,1,0,0,0,3,3,0},1,
{"Pattern"},
{"Pattern"},"","",
{0},0,0,1,
{12,
{546,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,0,"ПланировщикРасширеннаяПодсказка",
{1,0},
{1,0},1,0,0,2,2,
{3,4,
{0}
},
{7,3,0,1,100},
{0,0,0},1,
{5,0,0,3,0,
{0,1,0},
{3,4,
{0}
},
{3,4,
{0}
},
{3,0,
{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e}
},0,1,2,
{1,
{1,0},0},0,0,1,0,0,1,0,3,3,0,0},3,3,0,0,0,0}"#;
    const INPUT: &str = r##"{37,{56,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,"Организация",2,0,{1,1,{"ru","От организации"}},{1,1,{"ru","Организация, от имени которой будете приглашать."}},{1,{3}},{0},1,0,2,0,2,{1,0},{1,0},1,1,0,3,0,3,1,3,0,{4,0,{0},"",-1,-1,1,0,""},{4,0,{0},"",-1,-1,1,0,""},{3,4,{0}},{7,3,0,1,100},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{36,{3,0},0,0,2,2,1,2,2,2,2,2,2,2,2,2,{"U"},{"U"},"",0,{4,0,{0},"",-1,-1,1,0,""},0,0,2,3,00000000-0000-0000-0000-000000000000,{5006,0},{0,0},2,{1,0},{1,0},1,1,0,{"Pattern",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c}},1,{0,1,0},{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},1,{3,0,0},0,{1,1,{"ru","Организация, от имени которой будете приглашать."}},2,0,2,0,1,0,0,1,0,0,0,0,0,0,0,0,0,{0},0,{5007,0},0},{1,fe115cc8-9e33-4684-a166-bd5136fe7a9f,"ОрганизацияПриИзменении",1,0,fe115cc8-9e33-4684-a166-bd5136fe7a9f,0,1},1,{22,{57,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,8,"ОрганизацияКонтекстноеМеню",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{1,1},0,1,0,0,0,3,3,0},1,{"Pattern"},{"Pattern"},"","",{0},0,3,1,{12,{58,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,0,"ОрганизацияРасширеннаяПодсказка",{1,0},{1,0},1,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{5,0,0,3,0,{0,1,0},{3,4,{0}},{3,4,{0}},{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e}},0,1,2,{1,{1,0},0},0,0,1,0,0,1,0,3,3,0,0},3,3,0,0,0,0}"##;
    ParsedFormBodyBlob {
        revision: ibcmd_form_body::FormBodyRevision::V4,
        // The form's child items are `<count>,<uuid>,<item>` pairs.
        layout: format!(
            "{{59,3,aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa,{GROUP},\
             bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,{PLANNER},\
             cccccccc-cccc-4ccc-8ccc-cccccccccccc,{INPUT}}}"
        ),
        module_text: String::new(),
        trailing: vec![
            concat!(
                r##"{4,4,"##,
                r##"{9,{3},0,"Отбор",{1,0},{"Pattern",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,0},"##,
                r##"{9,{4},0,"Таблица",{1,0},{"Pattern",{"S"}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,1,{5,8,0,"Строки",{1,0},{"Pattern",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0}},"##,
                r##"{9,{7},0,"СписокОтборов",{1,0},{"Pattern",{"#",4772b3b4-f4a3-49c0-a1a5-8cb5961511a3}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,0,{0,1,"ElementType",{"#",f5c65050-3bbb-11d5-b988-0050bae0a95d,{"Pattern",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c}}},{0,0}},{0,0}},"##,
                r##"{9,{9},0,"СписокОформлений",{1,0},{"Pattern",{"#",4772b3b4-f4a3-49c0-a1a5-8cb5961511a3}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},{0,0},0,0,0,0,{0,1,"ElementType",{"Pattern",{"#",7dd764b6-b22f-4712-8edc-c0d634340e60}},{0,0}},{0,0}},"##,
                r##"1,{0,{2,{4},{8}},1,{5,1,0,"Оформление",{1,0},{"Pattern",{"#",7dd764b6-b22f-4712-8edc-c0d634340e60}},{0,{0,{"B",1},0}},{0,{0,{"B",1},0}},{0,0},0}},0,{0}}"##,
            )
            .to_string(),
            r##"{0,1,{0,"Оформление",{"Pattern",{"#",7dd764b6-b22f-4712-8edc-c0d634340e60}},0}}"##.to_string(),
        ],
        trailing_fields: 2,
    }
}

/// [`extension_export_probe_body`] read under the own compatibility mode
/// `own_mode` and the extension export `extension_export`.
fn extension_export_probe_xml(
    own_mode: Option<&str>,
    extension_export: Option<FormExtensionExport>,
) -> String {
    let body = extension_export_probe_body();
    let type_index = BTreeMap::new();
    let type_index_collisions = BTreeSet::new();
    let dcs_type_index = DcsTypeIndex::new();
    let object_refs = BTreeMap::new();
    let field_type_refs = std::sync::Arc::new(BTreeMap::new());
    let information_register_field_refs = InformationRegisterFieldReferenceIndex::default();
    let information_register_master_dimensions =
        std::sync::Arc::new(InformationRegisterMasterDimensionIndex::new());
    let context = FormParseContext::new(
        &type_index,
        &type_index_collisions,
        &dcs_type_index,
        &object_refs,
        &field_type_refs,
        &information_register_field_refs,
        &information_register_master_dimensions,
        None,
        extension_export,
    )
    .with_form_compatibility(FormCompatibility::of(own_mode));
    extract_form_body_xml_from_body_timed(&body, &context, None).expect("the probe form is written")
}

#[test]
fn the_extension_export_snapshot_drives_every_reader_that_asks_for_it() {
    const USUAL: &str = "\t\t\t<Behavior>Usual</Behavior>\r\n";
    const START_DRAG: &str = "\t\t\t<EnableStartDrag>true</EnableStartDrag>\r\n";
    const DRAG: &str = "\t\t\t<EnableDrag>true</EnableDrag>\r\n";
    const FILTER: &str = "<v8:Type>dcsset:Filter</v8:Type>";
    const FILTER_ID: &str = "<v8:TypeId>f6841c6b-6c71-4c82-ae9e-d08b49db326c</v8:TypeId>";
    const APPEARANCE: &str = "<v8:Type xmlns:d7p1=\"http://v8.1c.ru/8.3/data/entext\">d7p1:ConditionalAppearance</v8:Type>";
    const APPEARANCE_ID: &str = "<v8:TypeId>7dd764b6-b22f-4712-8edc-c0d634340e60</v8:TypeId>";

    // No extension export, under the platform's own edition: the group writes
    // its `Usual`, the planner writes both drag flags, and the column table
    // names both platform types at all seven places (the input field's
    // available types, the attribute, the table column and the first value
    // list's element type are `dcsset:Filter`; the second value list's
    // element type, the additional column and the parameter
    // `ConditionalAppearance`).
    let plain = extension_export_probe_xml(None, None);
    assert_eq!(plain.matches(USUAL).count(), 1, "{plain}");
    assert_eq!(plain.matches(START_DRAG).count(), 1, "{plain}");
    assert_eq!(plain.matches(DRAG).count(), 1, "{plain}");
    assert_eq!(plain.matches(FILTER).count(), 4, "{plain}");
    assert_eq!(plain.matches(APPEARANCE).count(), 3, "{plain}");
    assert_eq!(plain.matches("<v8:TypeId>").count(), 0, "{plain}");
    let without_usual = plain.replacen(USUAL, "", 1);
    // Both drag flags survive an extension export too. All seven references
    // keep the type id the configuration does not resolve.
    let extension_xml = |usual: bool| {
        let xml = if usual { &plain } else { &without_usual };
        xml.replace(FILTER, FILTER_ID)
            .replace(APPEARANCE, APPEARANCE_ID)
    };

    // No extension export: the configuration's own mode decides the group.
    assert_eq!(
        extension_export_probe_xml(Some("Version8_3_14"), None),
        without_usual
    );
    // An extension export: the configuration it extends decides the group,
    // whatever the own mode says; one that cannot be read writes it.
    for (extended_mode, usual) in [
        (None, true),
        (Some("Version8_3_27"), true),
        (Some("Version8_3_14"), false),
    ] {
        for own_mode in [None, Some("Version8_3_14")] {
            assert_eq!(
                extension_export_probe_xml(
                    own_mode,
                    Some(extension_export_for_test(extended_mode)),
                ),
                extension_xml(usual),
                "own {own_mode:?}, extended {extended_mode:?}"
            );
        }
    }
}

#[test]
fn a_form_parse_context_takes_the_extension_export_running_when_it_is_built() {
    // The extension context is process-wide: activate it in a child process
    // so the forms read beside this test see none.
    const CHILD: &str = "IBCMD_RS_FORM_EXTENSION_EXPORT_SNAPSHOT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "mssql_dump::tests::a_form_parse_context_takes_the_extension_export_running_when_it_is_built",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "isolated extension-export snapshot test failed: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let _engine = ibcmd_cancel::engine();
    use super::extension::{BaseIndexProvider, ExtensionContext, ResolvedIndexes, activate};
    use super::form_body_entry::active_form_extension_export;

    // The root's entry point builds the context it reads the form with from
    // the extension export running now (`form_body_entry`); its default
    // context writes the platform's own edition, the probe's own mode `None`.
    let read_now = || {
        extract_form_body_xml_from_body(
            &extension_export_probe_body(),
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .expect("the probe form is written")
    };
    assert_eq!(active_form_extension_export(), None);
    assert_eq!(read_now(), extension_export_probe_xml(None, None));
    for extended_mode in [None, Some("Version8_3_27"), Some("Version8_3_14")] {
        let provider: BaseIndexProvider = std::sync::Arc::new(move || {
            Some(ResolvedIndexes {
                compatibility_mode: extended_mode.map(str::to_owned),
                ..ResolvedIndexes::default()
            })
        });
        let guard = activate(ExtensionContext::new([]).with_base_provider(Some(provider))).unwrap();
        let snapshot = extension_export_for_test(extended_mode);
        assert_eq!(active_form_extension_export(), Some(snapshot.clone()));
        let built_now = read_now();
        drop(guard);
        assert_eq!(
            built_now,
            extension_export_probe_xml(None, Some(snapshot)),
            "extended {extended_mode:?}"
        );
    }
    // A provider-less context (the `IBCMD_RS_EXTENSION_MODE` probe) reads no
    // extended mode.
    let guard = activate(ExtensionContext::default()).unwrap();
    assert_eq!(
        active_form_extension_export(),
        Some(extension_export_for_test(None))
    );
    let built_now = read_now();
    drop(guard);
    assert_eq!(
        built_now,
        extension_export_probe_xml(None, Some(extension_export_for_test(None)))
    );
    assert_eq!(active_form_extension_export(), None);
    assert_eq!(read_now(), extension_export_probe_xml(None, None));
}

/// Evidence: fixture `graphical-schema-field-leftwidest-page`, a minimal
/// synthetic Form seeded on the Web_Service skeleton and round-tripped
/// through platform 8.3.27.2214: one `Page` (`Group=Horizontal`,
/// `ChildItemsWidth=LeftWidest`) wraps one `GraphicalSchemaField`
/// (`ReadOnly=true`), whose option tuple reads
/// `{3,50,10,0,1,{3,4,{0}},{0,1,0},1,0,0,1,0,1,1}`. Native publishes neither
/// `Width`, `Height` nor `Edit` for the field (see
/// `native/DataProcessors/GSFTest/Forms/Форма/Ext/Form.xml` in the fixture).
///
/// The nesting is not what suppresses the geometry: the extent pair holds the
/// kind's own unwritten `50`/`10` defaults (seed `gsx-wh5010` stores the same
/// bytes for an explicit `<Width>50</Width><Height>10</Height>` and the
/// platform writes neither back), and option slot 4 holds the unwritten `1`
/// that means "no `<Edit>`". The reader used to suppress `Width`/`Height`
/// on the parent page's `ChildItemsWidth` instead and to derive `<Edit>` from
/// `<ReadOnly>`, which made this very fixture assert an `<Edit>` its own
/// native XML does not contain. Asserts on the `ChildItems` snippet only, not
/// the whole document: the fixture's `Attributes` block needs a real
/// `type_index` (built from the whole configuration's rows during a real
/// `cf export`) to resolve correctly, which is orthogonal and not worth
/// reproducing here.
#[test]
fn graphical_schema_field_under_leftwidest_page_publishes_no_default_geometry() {
    let raw = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/graphical-schema-field-leftwidest-page/raw/gsftest-form-body.txt"
    );
    let form_body = deflate_for_test(raw.as_bytes());
    let form_xml = extract_form_body_xml(&form_body, &BTreeMap::new())
        .expect("platform-proven minimal Form must decode");

    assert!(form_xml.contains("<ChildItemsWidth>LeftWidest</ChildItemsWidth>"));
    let field_start = form_xml
        .find(r#"<GraphicalSchemaField name="Схема" id="1">"#)
        .expect("GraphicalSchemaField must be present");
    let field_end = form_xml[field_start..]
        .find("</GraphicalSchemaField>")
        .expect("GraphicalSchemaField must close");
    let field_xml = &form_xml[field_start..field_start + field_end];
    assert!(field_xml.contains("<ReadOnly>true</ReadOnly>"));
    assert!(!field_xml.contains("<Width>"));
    assert!(!field_xml.contains("<Height>"));
    assert!(!field_xml.contains("<Edit>"));
    assert!(!field_xml.contains("<AutoMaxWidth>"));
}

/// `06249bd` taught `parse_metadata_code27_payload_fields` to accept the
/// short (8-member, `"2"`-discriminator) attribute header, which unblocked
/// the 12 objects this test's real payload belongs to from `missing` to
/// `differing` -- but a second, independent bug in
/// `innermost_metadata_object_fields_around_header` (the walk that resolves
/// an attribute's value-type pattern via its *own* production path, not
/// `parse_metadata_code27_payload_fields`) kept rendering `<Type/>` empty
/// for exactly these attributes: its skip test only recognized the full
/// header (`"3"`, 9 members) as "keep walking outward past this", so a
/// short header (`"2"`, 8 members) -- indistinguishable from the unrelated
/// `detail` wrapper's own `"2"`, 3-member tag by leading digit alone -- got
/// treated as the final answer instead of `detail`, whose `"Pattern"` field
/// the caller actually needs. Real ERP УХ 3.2.12.6 bytes (same capture as
/// `parses_code27_attribute_payload_with_short_and_long_header_wrapper`):
/// `Catalogs/ВариантыЗаполненияШаблонов`'s `Комментарий` attribute, uuid
/// `5c1b73cc-2842-4ca0-bc76-436456449e45`. Confirmed pervasive on the real
/// `uh` corpus: over 3,000 short-header attributes hit this exact
/// stop-too-early case in one full `cf export` pass (docs/evidence/
/// uh-missing-root-cause-map-20260825.md).
#[test]
fn innermost_metadata_object_fields_around_header_skips_short_attribute_header_to_reach_detail() {
    let uuid = "5c1b73cc-2842-4ca0-bc76-436456449e45";
    let text = concat!(
        "{27,\n",
        "{2,\n",
        "{2,\n",
        "{1,0,5c1b73cc-2842-4ca0-bc76-436456449e45},\"Комментарий\",\n",
        "{1,\"ru\",\"Комментарий\"},\"\",0,0,00000000-0000-0000-0000-000000000000},\n",
        "{\"Pattern\",\n",
        "{\"S\",300,1}\n",
        "}\n",
        "},0,\n",
        "{0},\n",
        "{0},0,\"\",0,\n",
        "{\"U\"},\n",
        "{\"U\"},0,00000000-0000-0000-0000-000000000000,2,0,\n",
        "{5006,0},\n",
        "{3,0,0},\n",
        "{0,0},0,\n",
        "{0},\n",
        "{\"S\",\"\"},0,0,0}",
    );
    let marker_start = text.find(uuid).unwrap();

    let (_, _, fields) =
        super::innermost_metadata_object_fields_around_header(text, marker_start, uuid)
            .expect("must resolve the enclosing `detail` wrapper, not fail outright");
    assert_eq!(
        fields.len(),
        3,
        "must land on `detail` (`{{2, header, {{\"Pattern\",...}}}}`, 3 members), \
         not stop one level too early at the 8-member short header itself: {fields:?}"
    );
    assert_eq!(fields[0].trim(), "2");
    assert!(
        fields[2].contains(r#""Pattern""#),
        "detail's third member must be the Pattern block: {:?}",
        fields[2]
    );

    let value_types = super::parse_metadata_child_value_types_with_builtin(
        text,
        marker_start,
        uuid,
        &BTreeMap::new(),
        platform_reference_family_type_reference,
    );
    assert_eq!(
        value_types,
        vec![super::ConstantValueType::String {
            length: Some(300),
            allowed_length_flag: 1,
        }],
        "the short header must not silently render an empty <Type/>"
    );
}

/// Evidence: fixture `moxel-chart-series-count-zero`, six seed variations of
/// native UT 11.5.27.75's
/// `Reports/СравнительныйАнализПоказателейРаботыМенеджеров/Templates/СравнительныйАнализМенеджеров`
/// chart (`chartType == StackedBar`, `realSeriesCount == 0`), each changing
/// exactly one XML element from the control. See the fixture's
/// `manifest.json` for what each variant isolates. Asserts the whole
/// `<object xsi:type="d3p1:Chart">...</object>` fragment comes back byte
/// for byte -- not select fields -- since the point of this reader is exact
/// reproduction, not merely successful parsing.
fn assert_platform_proven_moxel_chart(raw_payload: &str, native_object_xml: &str) {
    let rendered = parse_and_render_moxel_chart_for_test(raw_payload)
        .expect("platform-proven chart payload must decode");
    assert_eq!(
        rendered, native_object_xml,
        "rendered <object xsi:type=\"d3p1:Chart\"> must remain byte-identical to the native export"
    );
}

#[test]
fn renders_empty_stacked_bar_chart_with_extended_scales_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/empty-extended-scales.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/empty-extended-scales-object.xml"
        ),
    );
}

#[test]
fn renders_stacked_bar_chart_with_one_real_series_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/one-real-series-extended-scales.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/one-real-series-extended-scales-object.xml"
        ),
    );
}

#[test]
fn renders_stacked_bar_chart_with_one_real_point_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/one-real-point-extended-scales.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/one-real-point-extended-scales-object.xml"
        ),
    );
}

#[test]
fn renders_empty_stacked_bar_chart_with_legend_none_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/empty-legend-none.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/empty-legend-none-object.xml"
        ),
    );
}

#[test]
fn renders_empty_stacked_bar_chart_with_design_init_flags_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/empty-design-init.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/empty-design-init-object.xml"
        ),
    );
}

#[test]
fn renders_empty_stacked_bar_chart_without_extended_scales_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/empty-no-extended-scales.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/native/empty-no-extended-scales-object.xml"
        ),
    );
}

/// Forms carrying a built-in Navigator/quick-search child item write one
/// extra field between the root child-items count-list and the classic
/// 24-member form-root trailer -- a 25-member trailer, not 24. Before this
/// fix, `extract_form_mobile_device_command_bar_content` located the
/// trailer via `form_root_child_items_tail_start` (root `50` + `[24]`
/// only), which found no valid count-list at all for such forms and
/// silently returned an empty `Vec` -- dropping the whole
/// `<MobileDeviceCommandBarContent>` block with no error (doctrine point
/// 2/6: a silent default, not a typed refusal). See this fixture's
/// `manifest.json` for the full evidence trail across four independent
/// native ERP УХ 3.2.12.6 forms (two are fixtures here, two more confirmed
/// but not embedded).
fn assert_platform_proven_mobile_device_command_bar_content(
    raw_deflate: &[u8],
    expected_block: &str,
) {
    let xml = extract_form_body_xml(raw_deflate, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected_block),
        "expected the MobileDeviceCommandBarContent block to render byte-identical to the \
native export; block missing or different in:\n{xml}"
    );
}

#[test]
fn renders_mobile_device_command_bar_content_for_business_process_list_form_with_navigator_gap() {
    assert_platform_proven_mobile_device_command_bar_content(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-mobile-device-command-bar-content-navigator-gap/raw/1a7c7427-bead-4655-9dd6-df6e722663c5.deflate"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-mobile-device-command-bar-content-navigator-gap/native/mobile-device-command-bar-content-block.xml"
        ),
    );
}

#[test]
fn renders_mobile_device_command_bar_content_for_catalog_list_form_with_navigator_gap() {
    assert_platform_proven_mobile_device_command_bar_content(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-mobile-device-command-bar-content-navigator-gap/raw/5f91b00f-d8fc-4d63-8486-66339357ab22.deflate"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-mobile-device-command-bar-content-navigator-gap/native/mobile-device-command-bar-content-block.xml"
        ),
    );
}

/// `SaveWindowSettings` sits in the trailer's own last slot. Before this
/// fix, `extract_form_save_window_settings` located it via a fixed absolute
/// offset (`tail_start + 23`) off the strict `[24]`-only
/// `form_root_child_items_tail_start`, which found no valid count-list at
/// all for forms with a built-in Navigator/quick-search item (a 25-member
/// trailer, not 24) and silently dropped the whole property. See this
/// fixture's `manifest.json` for the full evidence trail.
fn assert_platform_proven_save_window_settings_false(raw_deflate: &[u8]) {
    let xml = extract_form_body_xml(raw_deflate, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains("<SaveWindowSettings>false</SaveWindowSettings>"),
        "expected <SaveWindowSettings>false</SaveWindowSettings> to render; got:\n{xml}"
    );
}

#[test]
fn renders_save_window_settings_for_catalog_list_form_with_navigator_gap() {
    assert_platform_proven_save_window_settings_false(include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-save-window-settings-navigator-gap/raw/085702c9-6d28-441d-b4ee-3319c23b2fef.deflate"
    ));
}

#[test]
fn renders_save_window_settings_for_document_list_form_with_navigator_gap() {
    assert_platform_proven_save_window_settings_false(include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-save-window-settings-navigator-gap/raw/ffbe920e-f47c-495e-8d96-bedbc0a631e2.deflate"
    ));
}

/// `Group` and `VerticalSpacing` both sit in the form-root trailer at fixed
/// slots counted from the trailer's own start. Before this fix, forms with a
/// built-in Navigator/quick-search child item (a 25-member trailer, not 24 --
/// see `form_root_child_items_tail_start_50_with_navigator_gap`'s doc
/// comment) found no valid count-list at all under the strict `[24]`-only
/// search and silently dropped both properties. See this fixture's
/// `manifest.json` for the full evidence trail.
fn assert_platform_proven_form_root_tag(raw_deflate: &[u8], expected_tag: &str) {
    let xml = extract_form_body_xml(raw_deflate, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected_tag),
        "expected {expected_tag:?} to render; got:\n{xml}"
    );
}

#[test]
fn renders_group_always_horizontal_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-grouping-navigator-gap/raw/cd41f832-773f-42e8-a4ed-8f521eace1fc.deflate"
        ),
        "<Group>AlwaysHorizontal</Group>",
    );
}

#[test]
fn renders_group_horizontal_if_possible_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-grouping-navigator-gap/raw/e2ce87bf-3feb-4c15-870e-d876fd5f3ab7.deflate"
        ),
        "<Group>HorizontalIfPossible</Group>",
    );
}

#[test]
fn renders_vertical_spacing_half_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-grouping-navigator-gap/raw/1e9ea8b1-7ff1-463b-b249-60c15fc5fb33.deflate"
        ),
        "<VerticalSpacing>Half</VerticalSpacing>",
    );
}

#[test]
fn renders_vertical_spacing_one_and_half_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-grouping-navigator-gap/raw/2bf025be-45bd-4ff8-bc86-02feabc4bfda.deflate"
        ),
        "<VerticalSpacing>OneAndHalf</VerticalSpacing>",
    );
}

/// The remaining form-root trailer readers that shared the same strict
/// `[24]`-only tail-start search as `Group`/`VerticalSpacing`: before this
/// fix, forms with a built-in Navigator/quick-search child item (a
/// 25-member trailer, not 24 -- see
/// `form_root_child_items_tail_start_50_with_navigator_gap`'s doc comment)
/// found no valid count-list at all and silently dropped each property. See
/// this fixture's `manifest.json` for the full evidence trail.
fn assert_platform_proven_form_root_alignment_tag(raw_deflate: &[u8], expected_tag: &str) {
    let xml = extract_form_body_xml(raw_deflate, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected_tag),
        "expected {expected_tag:?} to render; got:\n{xml}"
    );
}

#[test]
fn renders_conversations_representation_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/595e5752-36a7-4bba-8a40-26920acae01d.deflate"
        ),
        "<ConversationsRepresentation>Show</ConversationsRepresentation>",
    );
}

#[test]
fn renders_vertical_align_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/826c2821-147d-4aaf-910c-acfbdb58a29f.deflate"
        ),
        "<VerticalAlign>Bottom</VerticalAlign>",
    );
}

#[test]
fn renders_children_align_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/36454dc5-ab04-4773-85cf-f634b17dfc4f.deflate"
        ),
        "<ChildrenAlign>None</ChildrenAlign>",
    );
}

#[test]
fn renders_scaling_mode_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/79a77da6-ce40-4cd8-ab79-f70d5b5aa7b0.deflate"
        ),
        "<ScalingMode>Normal</ScalingMode>",
    );
}

#[test]
fn renders_horizontal_align_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/beed4e3c-4d47-4881-82f0-2f57f9d2bc7b.deflate"
        ),
        "<HorizontalAlign>Center</HorizontalAlign>",
    );
}

#[test]
fn renders_show_close_button_for_form_with_navigator_gap() {
    assert_platform_proven_form_root_alignment_tag(
        include_bytes!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-root-alignment-navigator-gap/raw/f30b88e9-919b-45bc-ba99-a2c32ca399e7.deflate"
        ),
        "<ShowCloseButton>false</ShowCloseButton>",
    );
}

/// `FormConditionalGroupSchema::from_raw_layout` (`crates/ibcmd-form-schema`)
/// admitted the wrapper-`22` conditional `UserVisible`-common prefix tuple
/// only for shifted discriminators `2`|`3`|`4`|`5` (grouping controls) and
/// `8`|`9` (a `Table`'s own service items) -- never `0` (`CommandBar`), `1`
/// (`Popup`) or `6` (`ButtonGroup`), even though `FormChildItemVisibleSchema`
/// right below it already lists all seven kinds together for the identical
/// tuple. Without the shift, the discriminator/name read lands on the
/// prefix tuple's own opening brace instead of a bare digit or a quoted
/// name, both refuse, and the whole item -- with everything nested inside it
/// -- is dropped silently by `parse_form_child_item_pairs`'s
/// exact-count-or-partial fallback. See this fixture's `manifest.json` for
/// the full evidence trail across three independent native ERP УХ 3.2.12.6
/// forms.
#[test]
fn extracts_command_bar_with_conditional_group_prefix() {
    let raw: &[u8] = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/raw/89738071-8272-45ca-b19c-17b0f4423c1e.deflate"
    );
    let expected = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/native/command-bar-open.xml"
    );
    let xml = extract_form_body_xml(raw, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected),
        "CommandBar id=73 (shifted discriminator 0) must survive the \
conditional-prefix fix, own subtree intact; missing or different in:\n{xml}"
    );
}

#[test]
fn extracts_popup_with_conditional_group_prefix() {
    let raw: &[u8] = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/raw/f46eb0f0-c10e-4bff-b40d-200dc10ce7b9.deflate"
    );
    let expected = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/native/popup-block.xml"
    );
    let xml = extract_form_body_xml(raw, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected),
        "Popup id=107 (shifted discriminator 1) must render byte-identical \
to the native export; block missing or different in:\n{xml}"
    );
}

#[test]
fn extracts_button_group_with_conditional_group_prefix() {
    let raw: &[u8] = include_bytes!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/raw/9582d589-957a-404a-aae8-a705e82882c1.deflate"
    );
    let expected = include_str!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/form-conditional-group-command-bar-popup-buttongroup/native/button-group-block.xml"
    );
    let xml = extract_form_body_xml(raw, &BTreeMap::new())
        .expect("platform-proven form body payload must decode");
    assert!(
        xml.contains(expected),
        "ButtonGroup id=28 (shifted discriminator 6) must render \
byte-identical to the native export -- it is the sole child of the form \
root's own AutoCommandBar, so losing it emptied that AutoCommandBar's \
<ChildItems> entirely; block missing or different in:\n{xml}"
    );
}

/// Evidence: fixture `moxel-ganttchart-remainder`, `field[1]` of each of
/// native UT 11.5.27.75's two `GanttChart` templates'
/// `{19,field[1],...,field[32]}` wrapper (`АнализЖурналаРегистрации/
/// ПродолжительностьРаботыРегламентныхЗаданий` and
/// `ДлительностьОтложенногоОбновления/ДиаграммаГанта`) -- the `{0,{11},
/// {74,...}}` triple whose last two members are the exact
/// `parse_moxel_chart`-compatible payload the plain `Chart` drawing kind
/// already decodes, re-wrapped here as `<object xsi:type="d3p1:Chart">` (the
/// two-tab indent `push_moxel_chart_xml` writes) rather than the
/// three-tab-indented `<d3p1:chart>` the native GanttChart export nests it
/// under. Both records needed the same five new real fields this wave adds
/// (`isShowTitle`, `ttlBorder`/`lgBorder`/`chBorder`,
/// `transparent`, `ttlFont`/`legFont`/`chFont`, `legendScrollEnable`/
/// `animation`, `elementsIsInit`) plus one new `chartType` code
/// (`6` = `Column3D`) and a new `elementsIsInit`-gated cache-cluster
/// treatment in `validate_moxel_chart_v74_front` and
/// `validate_moxel_chart_v74_post_prefix`/`_rectangle_check` -- see those
/// functions' doc comments for exactly what each of the two records proved.
fn assert_platform_proven_moxel_chart_from_gantt_wrapper(
    raw_payload: &str,
    native_object_xml: &str,
) {
    let rendered = parse_and_render_moxel_chart_for_test(raw_payload)
        .expect("platform-proven GanttChart-embedded chart payload must decode");
    assert_eq!(
        rendered, native_object_xml,
        "rendered <object xsi:type=\"d3p1:Chart\"> must remain byte-identical to the GanttChart's own native <d3p1:chart> content"
    );
}

#[test]
fn renders_gantt_chart_embedded_chart_with_elements_not_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart_from_gantt_wrapper(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/dlitelnost-otlozhennogo-obnovleniya-chart-only-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/dlitelnost-otlozhennogo-obnovleniya-chart-only-object.xml"
        ),
    );
}

#[test]
fn renders_gantt_chart_embedded_chart_with_elements_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_chart_from_gantt_wrapper(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/analiz-zhurnala-registratsii-chart-only-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/analiz-zhurnala-registratsii-chart-only-object.xml"
        ),
    );
}

/// Evidence: fixture `moxel-ganttchart-remainder` -- the whole
/// `{19,field[1..33)}` wrapper, both of native UT 11.5.27.75's two
/// `GanttChart` templates (`АнализЖурналаРегистрации/
/// ПродолжительностьРаботыРегламентныхЗаданий`, the corpus's only
/// `elementsIsInit == true` GanttChart, and
/// `ДлительностьОтложенногоОбновления/ДиаграммаГанта`, `elementsIsInit ==
/// false`). Closes both of УТ 11.5.27.75's last two real remaining diagram
/// files -- see `docs/evidence/ut-diagram-remainder-20260825.md`.
fn assert_platform_proven_moxel_gantt_chart(raw_payload: &str, native_object_xml: &str) {
    let rendered = parse_and_render_moxel_gantt_chart_for_test(raw_payload)
        .expect("platform-proven GanttChart wrapper payload must decode");
    assert_eq!(
        rendered, native_object_xml,
        "rendered <object xsi:type=\"d3p1:GanttChart\"> must remain byte-identical to the native export"
    );
}

#[test]
fn renders_gantt_chart_with_elements_not_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_gantt_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/dlitelnost-otlozhennogo-obnovleniya-object-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/dlitelnost-otlozhennogo-obnovleniya-object.xml"
        ),
    );
}

#[test]
fn renders_gantt_chart_with_four_time_scale_levels_to_native_xml() {
    assert_platform_proven_moxel_gantt_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object.xml"
        ),
    );
}

#[test]
fn renders_gantt_chart_with_elements_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_gantt_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/analiz-zhurnala-registratsii-object-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/analiz-zhurnala-registratsii-object.xml"
        ),
    );
}

/// Evidence: fixture `moxel-ganttchart-v18` -- the same two templates as
/// stored by the Библиотека стандартных подсистем release: version 18, member
/// 30 stored `0` (`1` in every version-19 record), published `Auto` all the
/// same. The reader demanded `1` and dropped both drawings without a note.
#[test]
fn renders_version_18_gantt_chart_with_elements_not_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_gantt_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-v18/raw/dlitelnost-otlozhennogo-obnovleniya-object-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-v18/native/dlitelnost-otlozhennogo-obnovleniya-object.xml"
        ),
    );
}

#[test]
fn renders_version_18_gantt_chart_with_elements_init_to_platform_proven_xml() {
    assert_platform_proven_moxel_gantt_chart(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-v18/raw/analiz-zhurnala-registratsii-object-payload.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-v18/native/analiz-zhurnala-registratsii-object.xml"
        ),
    );
}

/// Evidence: this is the ONE test in this whole wave that goes through
/// `parse_moxel_drawings`/`push_moxel_drawing_xml` -- the real
/// `<drawing>...</drawing>` entry point `parse_moxel_spreadsheet_text` calls
/// -- rather than the isolated `{19,...}` object payload the other GanttChart
/// tests above exercise directly. It exists because that gap is exactly what
/// let a real bug through undetected: `parse_moxel_drawing`'s own
/// `fields[12]` (the raw object slot, as split from the real `<drawing>`
/// record) carries ONE EXTRA WRAPPING BRACE around the `{19,...}` object for
/// `GanttChart` (`{ {19,...} }`, a single member with no top-level comma)
/// that the isolated raw fixtures above -- sliced by hand around the
/// `{19,...}` marker, not through `parse_moxel_drawing` itself -- never
/// carried. The isolated tests passed while native UT 11.5.27.75's real
/// `1cv8.cf` still produced zero `<drawing>` elements for both GanttChart
/// templates (`ut` gate stayed at `exact=50456`, the pre-wave count,
/// unchanged, on the first attempt this wave) until this was found by
/// decoding the real `1cv8.cf` through the full pipeline and observing
/// `parse_moxel_drawing` return `None` where the isolated test returned
/// `Some`. Fixtures here are `field[25]`/`field[24]` of the two GanttChart
/// templates' own whole spreadsheet-document root field lists (extracted via
/// `ibcmd-rs cf extract 1cv8.cf <template-uuid>.0`, then split on the
/// document's root fields and picked out by containing the GanttChart type
/// uuid `e5fdc112-...` -- NOT re-sliced by hand the way the object-only
/// fixtures above were), and the native `<drawing>...</drawing>` block
/// (not just its `<object>` child) `ut`'s own `cf export` confirms is
/// byte-identical against these two files
/// (`docs/evidence/ut-diagram-remainder-20260825.md`).
fn assert_platform_proven_moxel_gantt_drawing(raw_drawing_field: &str, native_drawing_xml: &str) {
    let drawings = parse_moxel_drawings(&[raw_drawing_field], &BTreeMap::new());
    assert_eq!(
        drawings.len(),
        1,
        "the real, wrapped GanttChart drawing field must decode through parse_moxel_drawings"
    );
    let mut xml = String::new();
    push_moxel_drawing_xml(&mut xml, &drawings[0], &BTreeMap::new());
    assert_eq!(
        xml, native_drawing_xml,
        "rendered <drawing>...</drawing> must remain byte-identical to the native export"
    );
}

#[test]
fn renders_gantt_chart_drawing_with_elements_not_init_from_real_wrapped_field() {
    assert_platform_proven_moxel_gantt_drawing(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/dlitelnost-otlozhennogo-obnovleniya-full-drawing-field.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/dlitelnost-otlozhennogo-obnovleniya-drawing.xml"
        ),
    );
}

#[test]
fn renders_gantt_chart_drawing_with_elements_init_from_real_wrapped_field() {
    assert_platform_proven_moxel_gantt_drawing(
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/analiz-zhurnala-registratsii-full-drawing-field.txt"
        ),
        include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/native/analiz-zhurnala-registratsii-drawing.xml"
        ),
    );
}

/// A `ListSettings` child whose colour names a style item the configuration no
/// longer carries keeps the stored `0:<uuid>` reference; a colour that does
/// name one still resolves, and a genuine QName the fragment cannot render
/// still refuses the whole document.
///
/// Evidence: ERP УХ 3.2.12.6
/// `DataProcessors/СопоставлениеПланФактОперацийМСФО/Forms/Форма` stores
/// `<value ... xsi:type="d5p1:Color">0:615512b6-4378-4fce-86f1-a56725f945da</value>`
/// in its conditional appearance and the platform writes
/// `<dcscor:value xsi:type="v8ui:Color">0:615512b6-4378-4fce-86f1-a56725f945da</dcscor:value>`.
/// That uuid occurs nowhere else in the whole configuration, and it is the only
/// `0:<uuid>` colour on the whole stand.
#[test]
fn transliterated_list_settings_colour_keeps_an_unnamed_style_item_reference() {
    let document = |value: &str| {
        format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ConditionalAppearance xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\" \
xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n\
\t<item>\r\n\
\t\t<appearance>\r\n\
\t\t\t<item xmlns=\"http://v8.1c.ru/8.1/data-composition-system/core\" \
xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" \
xsi:type=\"dcsset:SettingsParameterValue\">\r\n\
\t\t\t\t<parameter>ЦветФона</parameter>\r\n\
\t\t\t\t<value xmlns:d5p1=\"http://v8.1c.ru/8.1/data/ui\" xsi:type=\"d5p1:Color\">{value}</value>\r\n\
\t\t\t</item>\r\n\
\t\t</appearance>\r\n\
\t</item>\r\n\
</ConditionalAppearance>"
        )
    };
    let transliterate = |value: &str, object_refs: &BTreeMap<String, String>| {
        crate::mssql_dump::dcs::transliterate_form_list_settings_child_document(
            document(value).as_bytes(),
            crate::mssql_dump::dcs::FormListSettingsChildKind::ConditionalAppearance,
            object_refs,
            "",
        )
    };
    let uuid = "615512b6-4378-4fce-86f1-a56725f945da";
    let Some(crate::mssql_dump::dcs::FormListSettingsChildTransliteration::Fragment(unnamed)) =
        transliterate(&format!("0:{uuid}"), &BTreeMap::new())
    else {
        panic!("an unnamed style item must keep its physical reference");
    };
    assert!(
        unnamed.contains(&format!(
            "<dcscor:value xsi:type=\"v8ui:Color\">0:{uuid}</dcscor:value>"
        )),
        "{unnamed}"
    );

    let object_refs = BTreeMap::from([(uuid.to_string(), "StyleItem.ЦветПоля".to_string())]);
    let Some(crate::mssql_dump::dcs::FormListSettingsChildTransliteration::Fragment(named)) =
        transliterate(&format!("0:{uuid}"), &object_refs)
    else {
        panic!("a named style item must resolve");
    };
    assert!(
        named.contains("<dcscor:value xsi:type=\"v8ui:Color\">style:ЦветПоля</dcscor:value>"),
        "{named}"
    );

    // A colour value that really is a QName and names a namespace the fragment
    // cannot render still refuses the document rather than emitting a prefix
    // nothing declares.
    assert_eq!(transliterate("xs:string", &BTreeMap::new()), None);
}

/// A QName inside `<types>` that names the definition's own target namespace is
/// published with the namespace's later-declared prefix; the same namespace
/// outside `<types>` keeps `tns`, and a document that already agrees is left
/// byte for byte alone.
///
/// The stand's own evidence is in
/// `normalize_ws_definition_own_namespace_prefixes`; this fixture is the same
/// shape in miniature.
#[test]
fn ws_definition_publishes_schema_local_qnames_with_the_later_prefix() {
    const WSDL: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<definitions xmlns="http://schemas.xmlsoap.org/wsdl/"
		xmlns:tns="http://example.test/"
		xmlns:xsd1="http://example.test/"
		targetNamespace="http://example.test/">
	<types>
		<s:schema xmlns:s="http://www.w3.org/2001/XMLSchema"
				targetNamespace="http://example.test/">
			<s:element name="Answer"
					type="tns:AnswerType"/>
			<s:complexType name="AnswerType">
				<s:sequence>
					<s:element name="Value"
							type="s:string"/>
				</s:sequence>
			</s:complexType>
		</s:schema>
	</types>
	<message name="AnswerIn">
		<part name="parameters"
				element="tns:Answer"/>
	</message>
</definitions>"#;

    let normalized = normalize_ws_definition_own_namespace_prefixes(WSDL)
        .expect("the schema-local QName is rewritten");
    let text = String::from_utf8(normalized).expect("UTF-8");
    assert!(text.contains("type=\"xsd1:AnswerType\""), "{text}");
    // The builtin QName and the WSDL-level reference are untouched.
    assert!(text.contains("type=\"s:string\""), "{text}");
    assert!(text.contains("element=\"tns:Answer\""), "{text}");
    assert_eq!(text.matches("tns:").count(), 1);

    // A document that already spells it that way is left exactly as stored.
    assert!(normalize_ws_definition_own_namespace_prefixes(text.as_bytes()).is_none());
}

#[test]
fn style_brand_and_palette_follow_the_xml_dialect() {
    let body = deflate_for_test(b"{2,0,{1,{0,{4,0,{197121},0}}}}");
    for (version, modern) in [
        (InfobaseConfigSourceVersion::V2_20, false),
        (InfobaseConfigSourceVersion::V2_21, true),
        (InfobaseConfigSourceVersion::V2_22, true),
    ] {
        let xml =
            extract_style_body_xml(&body, &BTreeMap::new(), &BTreeMap::new(), version).unwrap();
        assert_eq!(xml.contains("FirstBrand"), modern);
        assert_eq!(xml.contains("xmlns:pal="), modern);
        let published = super::source_assets::source_xml_file_bytes(xml, version);
        let text = std::str::from_utf8(&published).unwrap();
        assert!(text.contains(&format!(r#"version="{}""#, version.as_str())));
    }
}

#[test]
fn only_220_omits_value_storage_from_use_always() {
    for (version, modern) in [
        (InfobaseConfigSourceVersion::V2_20, false),
        (InfobaseConfigSourceVersion::V2_21, true),
        (InfobaseConfigSourceVersion::V2_22, true),
    ] {
        let index = MetadataFieldDeclarationIndex::default().written_as(version);
        assert_eq!(index.writes_value_storage_constants(), modern);
    }
}

/// Platform 8.5 writes a style body one revision up (`{2,...}`, colours `{4,...}`,
/// fonts `{8,...}`) and closes it with the brand colour, which the export
/// prints as the last item `FirstBrand`. The body is the one the БСП 8.5
/// extension `_ДемоРасширение` stores (`Styles/_ДемоСтильРасширения`).
#[test]
fn reads_the_8_5_style_body_with_its_brand_colour() {
    let item_uuid = "7d3c7d6b-5286-4ece-b7d4-aebcef3465c7";
    let body = "{2,5,{{0,7d3c7d6b-5286-4ece-b7d4-aebcef3465c7},1,{8,2,0,{-31},1,100}},{{-47},0,{4,0,{16755278},0}},{{-43},0,{4,0,{16772321},0}},{{-42},0,{4,0,{16768433},0}},{{-44},0,{4,0,{16759160},0}},{1,{0,{4,0,{16755278},0}}}}";
    let refs = BTreeMap::from([(
        item_uuid.to_owned(),
        "StyleItem._ДемоРабочийСегментПартнеровШрифтРасширение".to_owned(),
    )]);
    let xml = extract_style_body_xml(
        &deflate_for_test(body.as_bytes()),
        &refs,
        &BTreeMap::new(),
        InfobaseConfigSourceVersion::V2_21,
    )
    .expect("an 8.5 style body reads");
    // The items of the native `Style.xml`, in its order: the four standard
    // colours by their platform order, the configuration's font, the brand.
    let expected = [
        ("ActivityColor", "<Color>#78B9FF</Color>"),
        ("NavigationColor", "<Color>#B1DDFF</Color>"),
        ("AuxiliaryNavigationColor", "<Color>#E1ECFF</Color>"),
        ("ImportantColor", "<Color>#4EAAFF</Color>"),
        (
            "StyleItem._ДемоРабочийСегментПартнеровШрифтРасширение",
            "<Font ref=\"style:NormalTextFont\" kind=\"StyleItem\"/>",
        ),
        ("FirstBrand", "<Color>#4EAAFF</Color>"),
    ]
    .iter()
    .map(|(name, value)| format!("\t<Item name=\"{name}\">\r\n\t\t{value}\r\n\t</Item>\r\n"))
    .collect::<String>();
    assert!(xml.ends_with(&format!("{expected}</Style>")), "{xml}");

    // The 8.3.27 body keeps its revision `1`, colour `3` and font `7` tags and
    // has no brand colour; a body of an unknown revision is refused.
    let old = "{1,1,{{-47},0,{3,0,{16755278}}}}";
    let old_xml = extract_style_body_xml(
        &deflate_for_test(old.as_bytes()),
        &BTreeMap::new(),
        &BTreeMap::new(),
        InfobaseConfigSourceVersion::V2_20,
    )
    .expect("an 8.3.27 style body reads");
    assert!(
        old_xml.contains("<Item name=\"ImportantColor\">"),
        "{old_xml}"
    );
    assert!(!old_xml.contains("FirstBrand"));
    let unknown = "{3,1,{{-47},0,{3,0,{16755278}}}}";
    assert!(
        extract_style_body_xml(
            &deflate_for_test(unknown.as_bytes()),
            &BTreeMap::new(),
            &BTreeMap::new(),
            InfobaseConfigSourceVersion::V2_21,
        )
        .is_err()
    );
}

/// `{"R"}` is the 8.5 binary data type (`xs:base64Binary`, length 0,
/// variable); `{"R",<length>,<flag>}` carries its qualifiers.
#[test]
fn reads_and_writes_the_8_5_binary_data_type() {
    let indent = "\t\t\t\t\t";
    let types = parse_metadata_type_pattern(r#"{"Pattern",{"R"}}"#, &BTreeMap::new())
        .expect("a binary data pattern");
    assert_eq!(
        format_metadata_types_xml_with_indent(&types, indent),
        "\t\t\t\t\t<Type>\r\n\
\t\t\t\t\t\t<v8:Type>xs:base64Binary</v8:Type>\r\n\
\t\t\t\t\t\t<v8:BinaryDataQualifiers>\r\n\
\t\t\t\t\t\t\t<v8:Length>0</v8:Length>\r\n\
\t\t\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\r\n\
\t\t\t\t\t\t</v8:BinaryDataQualifiers>\r\n\
\t\t\t\t\t</Type>\r\n"
    );
    let fixed = parse_metadata_type_pattern(r#"{"Pattern",{"R",16,0}}"#, &BTreeMap::new())
        .expect("a fixed-length binary data pattern");
    let xml = format_metadata_types_xml_with_indent(&fixed, indent);
    assert!(xml.contains("<v8:Length>16</v8:Length>"), "{xml}");
    assert!(
        xml.contains("<v8:AllowedLength>Fixed</v8:AllowedLength>"),
        "{xml}"
    );
    // A flag no measured platform writes is refused, not guessed.
    assert!(parse_metadata_type_pattern(r#"{"Pattern",{"R",16,5}}"#, &BTreeMap::new()).is_none());
}

/// `HTTPMethod` `PATCH` is stored as `10` (measured on the БСП 8.5 extension
/// ServiceDesk); a method the reader could not name used to vanish from the
/// service without a word.
#[test]
fn names_the_http_patch_method() {
    assert_eq!(http_service_method_from_code("10"), Some("PATCH"));
    assert_eq!(http_service_method_from_code("2"), Some("DELETE"));
    assert_eq!(http_service_method_from_code("99"), None);
}

// Tests of the onecdec fork, kept apart from the upstream file.
mod configuration_rights_436;
#[cfg(any(unix, windows))]
mod export_lock;
mod flowchart_references;
mod header_routing;
mod onecdec;

#[test]
fn a_label_field_places_its_title_back_colour_after_the_title() {
    // ERP 2.6.1 exported by 8.5.1.1529: `Title`, `TitleBackColor`,
    // `EditMode` (`РаботаСРезультатамиОбмена/ОбъектыКПоискуИУстановкеСоответствий`).
    let order = super::form::xml_2_21_order::child_order("LabelField").unwrap();
    let at = |name: &str| order.iter().position(|item| *item == name).unwrap();
    assert!(at("Title") < at("TitleBackColor"));
    assert!(at("TitleBackColor") < at("EditMode"));
}

fn revision_16_data_processor_text_for_test() -> &'static str {
    "{1,\r\n{16,fada799c-d476-400d-a17b-7f06cb05c404,c860ba98-e76d-4281-bdc4-8d9126aedbc8,\r\n{0,\r\n{1,\r\n{0,0,84871d25-90e1-43a9-8431-aaa4e9749b2d},\"РасчетЗарплаты\",\r\n{1,\"ru\",\"Расчеты и выплаты\"},\"\",0,0}\r\n},a6f35643-81e5-447b-9a32-dc8d1e3edbf3,0,0,d3985c5b-0dce-44be-8828-860eb5a6f62e,de359b87-41da-4795-9e0c-535e0733d84d,00000000-0000-0000-0000-000000000000,\r\n{0},\r\n{0}\r\n},5,\r\n{2bcef0d1-0981-11d6-b9b8-0050bae0a95d,0},\r\n{3daea016-69b7-4ed4-9453-127911372fe6,0},\r\n{45556acb-826a-4f73-898a-6025fc9536e1,0},\r\n{d5b0e5ed-256d-401c-9c36-f630cafd8a62,1,a6f35643-81e5-447b-9a32-dc8d1e3edbf3},\r\n{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,0}\r\n}"
}

#[test]
fn a_data_processor_of_revision_16_indexes_its_object_and_manager_types() {
    // ЗУП 3.1.18 `DataProcessors/РасчетЗарплаты`: 8.3.27.2214 dumps
    // DataProcessorObject fada799c-… and DataProcessorManager d3985c5b-….
    let text = revision_16_data_processor_text_for_test();
    let entries = parse_generated_type_entries_from_blob(
        &deflate_for_test(text.as_bytes()),
        "84871d25-90e1-43a9-8431-aaa4e9749b2d",
    )
    .unwrap();
    for (type_id, reference) in [
        (
            "fada799c-d476-400d-a17b-7f06cb05c404",
            "cfg:DataProcessorObject.РасчетЗарплаты",
        ),
        (
            "d3985c5b-0dce-44be-8828-860eb5a6f62e",
            "cfg:DataProcessorManager.РасчетЗарплаты",
        ),
    ] {
        assert!(
            entries
                .iter()
                .any(|(id, name)| id == type_id && name == reference),
            "{entries:?}"
        );
    }
}

#[test]
fn shared_owner_revisions_index_the_generated_types_of_the_actual_owner() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let header = format!(
        r#"{{0,{{3,{{1,0,{uuid}}},"Sample",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}}}"#
    );
    for (tag, arity, header_index, first_type, count) in [
        ("19", 20, 5, "EnumRef", 1),
        ("20", 21, 5, "EnumRef", 1),
        ("19", 18, 3, "ReportObject", 2),
        ("20", 19, 3, "ReportObject", 2),
        ("20", 29, 15, "AccountingRegisterRecord", 7),
    ] {
        let mut owner = vec![tag.to_owned()];
        owner.extend((1..header_index).map(|i| format!("22222222-2222-4222-8222-{i:012}")));
        owner.push(header.clone());
        owner.resize(arity, "0".into());
        if header_index == 3 {
            owner[12] = "33333333-3333-4333-8333-333333333333".into();
        }
        let row =
            metadata_text_row_from_text(uuid, format!("{{1,{{{}}},0}}", owner.join(","))).unwrap();
        let entries = parse_indexed_generated_types_from_text(&row).unwrap();
        assert_eq!(entries.len(), count, "{tag} {first_type}");
        assert_eq!(entries[0].reference, format!("cfg:{first_type}.Sample"));
        assert_eq!(entries[0].type_id, owner[1]);
    }
}

#[test]
fn historical_characteristic_charts_keep_the_generated_type_set_and_ref() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let mut owner = vec!["34".to_string()];
    owner.extend((1..=12).map(|i| format!("22222222-2222-4222-8222-{i:012}")));
    owner.push(format!(
        r#"{{0,{{3,{{1,0,{uuid}}},"Kinds",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}}}"#
    ));
    let mut control = None;
    for (tag, length) in [("34", 59), ("33", 57), ("32", 56)] {
        owner[0] = tag.into();
        owner.resize(length, "0".into());
        let row =
            metadata_text_row_from_text(uuid, format!("{{1,{{{}}},0}}", owner.join(","))).unwrap();
        let entries = parse_indexed_generated_types_from_text(&row).unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.reference == "cfg:Characteristic.Kinds"
                    && entry.dcs_policy == GeneratedTypeDcsPolicy::TypeSet)
        );
        assert!(entries.iter().any(|entry| entry.reference
            == "cfg:ChartOfCharacteristicTypesRef.Kinds"
            && entry.dcs_policy == GeneratedTypeDcsPolicy::Type));
        assert_eq!(
            &entries,
            control.get_or_insert_with(|| entries.clone()),
            "revision {tag}"
        );
    }
}

#[test]
fn revision_16_data_processor_generated_types_require_the_complete_record() {
    let uuid = "84871d25-90e1-43a9-8431-aaa4e9749b2d";
    let root = split_1c_braced_fields(revision_16_data_processor_text_for_test(), 0).unwrap();
    let fields = split_1c_braced_fields(root[1], 0).unwrap();
    assert_eq!(fields.len(), 12);
    assert_eq!(
        super::metadata::metadata_source_for_object_fields(
            16,
            revision_16_data_processor_text_for_test(),
            uuid,
            &fields,
        ),
        Some(("DataProcessor", "DataProcessors")),
    );
    for count in [11, 13] {
        let mut changed = fields.clone();
        changed.resize(count, "0");
        let changed_object = format!("{{{}}}", changed.join(","));
        let mut changed_root = root.clone();
        changed_root[1] = &changed_object;
        let text = format!("{{{}}}", changed_root.join(","));
        assert_eq!(
            super::metadata::metadata_source_for_object_fields(16, &text, uuid, &changed),
            Some(("Constant", "Constants")),
            "an unrecognized revision-16 shape must retain the constant fallback",
        );
        let entries =
            parse_generated_type_entries_from_blob(&deflate_for_test(text.as_bytes()), uuid)
                .unwrap();
        assert!(
            entries
                .iter()
                .all(|(_, reference)| !reference.starts_with("cfg:DataProcessor")),
            "{count}-field record incorrectly indexed as a data processor: {entries:?}",
        );
    }
}

#[test]
fn an_older_root_without_the_analytics_client_right_grants_it() {
    // ЗУП 3.1.18: 282 roles store the five window modes and not
    // `AnalyticsSystemClient`, all with `setForNewObjects` false, and
    // 8.3.27.2214 writes the analytics client `true` on all 282. (Монитор's
    // two such roles have the flag true, so the `true` it takes there equals
    // the default and is not written.)
    let value = "{0,d066966a-ff6a-4a41-bd68-6191cab083bc,1,f6168734-8b8d-4a88-ab39-ef6b51758e83,1,\
                 b9b44b51-3ac9-47cd-8b5a-df51afdcceb0,1,818fc6c3-4691-44e3-a80c-e8d424730ead,1,\
                 155a0b35-4343-4047-989b-d385373b063e,1,d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1}";
    let rights = super::role_rights::parse_configuration_root_object_rights(value, false).unwrap();
    let analytics = rights
        .iter()
        .find(|right| right.name == "AnalyticsSystemClient")
        .expect("the analytics client right is printed");
    assert!(analytics.value);
}

#[test]
fn role_rights_configuration_root_rejects_duplicate_mode_names() {
    let modes = [
        "d066966a-ff6a-4a41-bd68-6191cab083bc",
        "f6168734-8b8d-4a88-ab39-ef6b51758e83",
        "b9b44b51-3ac9-47cd-8b5a-df51afdcceb0",
        "818fc6c3-4691-44e3-a80c-e8d424730ead",
        "155a0b35-4343-4047-989b-d385373b063e",
    ];
    for indices in [&[0, 1, 2, 3, 0][..], &[0, 1, 2, 3, 4, 0][..]] {
        let pairs = indices
            .iter()
            .map(|&i| format!("{},1", modes[i]))
            .collect::<Vec<_>>()
            .join(",");
        let value = format!("{{0,{pairs},d8682bbb-7800-4aa0-8590-d3cb11fe2a29,1}}");
        for set_for_new_objects in [false, true] {
            assert!(
                super::role_rights::parse_configuration_root_object_rights(
                    &value,
                    set_for_new_objects
                )
                .is_none(),
                "duplicate mode accepted with flag {set_for_new_objects}"
            );
        }
    }
}

#[test]
fn adopted_form_validation_does_not_leave_a_module() {
    // Extension state is process-wide; preserve the regression in a child
    // process so the ordinary converters tested beside it see no context.
    const CHILD: &str = "IBCMD_RS_ADOPTED_FORM_CLEANUP_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "mssql_dump::tests::adopted_form_validation_does_not_leave_a_module",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "isolated adopted-form cleanup failed: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let _engine = ibcmd_cancel::engine();
    let root = std::env::temp_dir().join(format!(
        "ibcmd-adopted-row-cleanup-{}",
        uuid::Uuid::new_v4()
    ));
    let _scratch = crate::test_scratch::TestScratch::adopt(&root);
    fs::create_dir_all(&root).unwrap();
    let form_uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let event_id = "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b";
    let metadata = deflate_for_test(format!(
        "{{1,{{4,{{14,{{3,{{1,0,{form_uuid}}},\"AdoptedBroken\",{{1,\"en\",\"Adopted broken\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"
    ).as_bytes());
    let body = deflate_for_test(format!(
        "{{4,{{1,{event_id},\"Handler\",1,0,{event_id},99,1}},\"Procedure StillParsed()\r\nEndProcedure\r\n\",{{0}}}}"
    ).as_bytes());
    let _extension = extension::activate(extension::ExtensionContext::new([
        extension::AdoptedHeader {
            uuid: form_uuid.to_owned(),
            properties: Vec::new(),
            extended_object: None,
            added_values: Vec::new(),
            ..Default::default()
        },
    ]))
    .unwrap();
    let row = |name: String, bytes: Vec<u8>| ConfigRow {
        file_name: name,
        part_no: 0,
        data_size: bytes.len() as i64,
        binary_hex: encode_hex_for_test(&bytes),
    };
    let dumped = dump_table_rows_with_options_mode(
        &root,
        false,
        "Config",
        vec![
            row(form_uuid.to_owned(), metadata),
            row(format!("{form_uuid}.0"), body),
        ],
        false,
        false,
        true,
        true,
        InfobaseConfigSourceVersion::V2_20,
        RootMetadataInventoryScope::Scoped,
        SourceAssetCompletenessScope::Scoped,
        true,
        false,
        false,
        SourceOrigin::Infobase,
    )
    .unwrap();
    assert!(
        dumped
            .failed_rows
            .iter()
            .any(|row| row.file_name == format!("{form_uuid}.0")
                && row.message.contains("malformed adopted form event")),
        "{:?}",
        dumped
            .failed_rows
            .iter()
            .map(|row| &row.message)
            .collect::<Vec<_>>()
    );
    assert!(
        !root
            .join("CommonForms/AdoptedBroken/Ext/Form/Module.bsl")
            .exists(),
        "failed row left its module in output"
    );
}

#[test]
fn type_spelling_uses_form_declaration_depth() {
    let types = [ConstantValueType::Reference {
        reference: "d7p1:Dendrogram".to_owned(),
    }];
    for (indent, depth) in [(3, 5), (5, 7), (6, 8)] {
        let xml = format_form_metadata_types_xml_with_indent(&types, &"\t".repeat(indent));
        let expected = format!(
            "<v8:Type xmlns:d{depth}p1=\"http://v8.1c.ru/8.2/data/chart\">d{depth}p1:Dendrogram</v8:Type>"
        );
        assert!(xml.contains(&expected), "{xml}");
    }
    for (indent, depth) in [(4, 5), (6, 7)] {
        let xml = format_type_description_value_types_xml(&types, &"\t".repeat(indent));
        let expected = format!(
            "<v8:Type xmlns:d{depth}p1=\"http://v8.1c.ru/8.2/data/chart\">d{depth}p1:Dendrogram</v8:Type>"
        );
        assert!(xml.contains(&expected), "{xml}");
    }
}

#[test]
fn type_spelling_rebases_form_filter_without_named_aliases() {
    let types = [ConstantValueType::Reference {
        reference: "d7p1:Filter".to_owned(),
    }];
    let xml = format_form_metadata_types_xml(&types);
    assert!(
        xml.contains("<v8:Type xmlns:d5p1=\"http://v8.1c.ru/8.2/misc\">d5p1:Filter</v8:Type>"),
        "{xml}"
    );
    for name in ["dcsset:Filter", "cfg:Filter"] {
        let xml = format_form_metadata_types_xml(&[ConstantValueType::Reference {
            reference: name.to_owned(),
        }]);
        assert!(xml.contains(&format!(">{name}</v8:Type>")), "{xml}");
    }
}

#[test]
fn root_index_reads_compatibility_from_each_configuration_revision() {
    use InfobaseConfigSourceVersion::{V2_20, V2_21, V2_22};
    for (tag, arity, dialect, stored, expected) in [
        (67, 60, V2_20, "80321", "Version8_3_21"),
        (68, 61, V2_21, "80327", "Version8_3_27"),
        (76, 77, V2_21, "80501", "Version8_5_1"),
        (79, 81, V2_22, "80504", "Version8_5_4"),
    ] {
        let (uuid, text) =
            flat_configuration_properties_text(tag, arity, &[(26, stored), (43, "80324")]);
        let row = metadata::metadata_text_row_from_text(&uuid, text).unwrap();
        assert_eq!(
            configuration_compatibility_mode_from_texts(&[row], dialect).as_deref(),
            Some(expected),
            "revision {tag}"
        );
    }
}

pub(super) fn configuration_properties_row(
    tag: u32,
    arity: usize,
    replacements: &[(usize, &str)],
) -> MetadataTextRow {
    let (uuid, text) = flat_configuration_properties_text(tag, arity, replacements);
    let text = text.replace(
        "10000000-0000-4000-8000-000000000001",
        ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::PROPERTIES_CLASS_ID,
    );
    metadata::metadata_text_row_from_text(&uuid, text).unwrap()
}

#[test]
fn root_index_uses_the_extension_mode_of_an_adopted_configuration() {
    let header = r#"{0,{3,{1,0,20000000-0000-4000-8000-000000000001},"DemoApp",{0},"",1,0,00000000-0000-0000-0000-000000000000,0}}"#;
    for (tag, arity) in [(67, 60), (68, 61), (76, 77), (79, 81)] {
        let row = configuration_properties_row(tag, arity, &[(1, header), (43, "80314")]);
        assert_eq!(
            configuration_compatibility_mode_from_texts(&[row], InfobaseConfigSourceVersion::V2_22)
                .as_deref(),
            Some("Version8_3_14"),
            "adopted revision {tag}"
        );
    }
}

#[test]
fn eds_guard_compatibility_alias_does_not_pollute_foreign_types() {
    let (uuid, text) = flat_configuration_properties_text(68, 61, &[(26, "80320")]);
    let row = metadata::metadata_text_row_from_text(&uuid, text).unwrap();
    assert_eq!(
        configuration_compatibility_mode_from_texts(
            std::slice::from_ref(&row),
            InfobaseConfigSourceVersion::V2_20
        )
        .as_deref(),
        Some("Version8_3_20")
    );
    let mut indexes = MetadataTypeIndexes::default();
    indexes.foreign.insert("existing-foreign".to_owned());
    respell_any_ib_ref_by_compatibility(&mut indexes, &[row], InfobaseConfigSourceVersion::V2_20);
    assert_eq!(
        indexes.foreign,
        BTreeSet::from(["existing-foreign".to_owned()])
    );
    assert_eq!(
        indexes.dcs[ANY_IB_REF_TYPE_ID],
        DcsTypeResolution::TypeSet {
            qname: "cfg:AnyRef".to_owned()
        }
    );
}
