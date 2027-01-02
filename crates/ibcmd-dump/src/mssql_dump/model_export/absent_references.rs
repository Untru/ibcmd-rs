//! Stored references in configuration exports and views (#1646).
use super::tests::descriptor_row;
use super::*;
use crate::test_scratch::TestScratch;
use ibcmd_format_schema::{
    ObjectKind as Kind, ProfileId, ResolvedSchema, ValueKind, basic_db_object, basic_feature,
    common_attribute, md_object::F_NAME,
};
use ibcmd_ir::brace_codec::{encode_common_attribute_row, encode_subsystem_row};
use ibcmd_ir::db_object_codec::{db_wire_spec, encode_db_object_row};
use ibcmd_ir::ir::{
    CharacteristicIr, ChoiceParameterIr, CommonAttributeContentItemIr, DbWriteCompat, IrObject,
    IrValue, MapResolver, StandardAttributeIr, TypedValueIr,
};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, compile_descriptor,
    export::export_descriptor,
    index::ObjectEntry,
    xml::{Element, parse_element_tree},
};

const DIALECTS: [(InfobaseConfigSourceVersion, ProfileId); 3] = [
    (InfobaseConfigSourceVersion::V2_20, ProfileId::V8_3_27),
    (InfobaseConfigSourceVersion::V2_21, ProfileId::V8_5_1),
    (InfobaseConfigSourceVersion::V2_22, ProfileId::V8_5_4),
];
const ROOT: &str = "20000000-0000-4000-8000-000000000000";
const CATALOG: &str = "20000000-0000-4000-8000-000000000001";
const SUBSYSTEM: &str = "20000000-0000-4000-8000-000000000002";
const COMMON: &str = "20000000-0000-4000-8000-000000000003";
const ATTRIBUTE: &str = "20000000-0000-4000-8000-000000000004";
const OTHER: &str = "50000000-0000-4000-8000-000000000005";
const GONE: &str = "30000000-0000-4000-8000-000000000009";
const TYPE: &str = "40000000-0000-4000-8000-000000000001";
const CONSTANT: &str = "60000000-0000-4000-8000-000000000002";
const LIVE: &str = "70000000-0000-4000-8000-000000000003";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

pub(super) fn configuration(
    version: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
) -> Result<ConfigRow> {
    configuration_with_properties(version, members, "")
}

fn configuration_with_properties(
    version: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
    properties: &str,
) -> Result<ConfigRow> {
    configuration_in_mode(version, version, members, properties)
}

fn configuration_in_mode(
    version: InfobaseConfigSourceVersion,
    compatibility: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
    properties: &str,
) -> Result<ConfigRow> {
    let tree = configuration_tree(version, compatibility, members, properties, false)?;
    Ok(descriptor_row(ROOT.into(), &tree))
}

fn configuration_tree(
    version: InfobaseConfigSourceVersion,
    compatibility: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
    properties: &str,
    extension: bool,
) -> Result<Brace> {
    let dialect = version.as_str();
    let mut context = DescriptorContext::standalone(dialect);
    let mut children = String::new();
    for &(kind, name, uuid) in members {
        let full_name = format!("{kind}.{name}");
        context.index.objects.insert(
            full_name.clone(),
            ObjectEntry {
                kind: kind.into(),
                name: name.into(),
                uuid: uuid.into(),
                full_name,
                path: PathBuf::from(format!("{kind}s/{name}.xml")),
            },
        );
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
    }
    let mode =
        ibcmd_platform_spec::platform::of_xml_dialect(compatibility.as_str()).compatibility_mode();
    let properties = if extension {
        format!(
            r#"<ObjectBelonging>Adopted</ObjectBelonging>
            <ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>
            <NamePrefix>Own_</NamePrefix>
            <ConfigurationExtensionCompatibilityMode>{mode}</ConfigurationExtensionCompatibilityMode>"#
        )
    } else {
        format!("<CompatibilityMode>{mode}</CompatibilityMode>{properties}")
    };
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{dialect}">
        <Configuration uuid="{ROOT}"><Properties><Name>Example</Name>
        {properties}</Properties>
        <ChildObjects>{children}</ChildObjects></Configuration></MetaDataObject>"#
    );
    let bytes = compile_descriptor(
        "Configuration",
        Path::new("Configuration.xml"),
        xml.as_bytes(),
        &context,
    )?;
    parse_row(&bytes)
}

fn extension_configuration(
    version: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
) -> Result<(ConfigRow, extension::ExtensionGuard)> {
    use ibcmd_metadata_model::metadata_model::brace::serialize;

    let compatibility = if version == InfobaseConfigSourceVersion::V2_20 {
        version
    } else {
        InfobaseConfigSourceVersion::V2_21
    };
    let tree = configuration_tree(version, compatibility, members, "", true)?;
    let normalized = extension::normalize_descriptor(&serialize(&tree))?;
    let header = normalized
        .adopted
        .first()
        .context("missing root adoption")?;
    let module = header.uuid.clone();
    let context =
        extension::ExtensionContext::new(normalized.adopted).with_root_header(Some(module));
    let row = descriptor_row(ROOT.into(), &parse_row(normalized.text.as_bytes())?);
    Ok((row, extension::activate(context)?))
}

fn binary_row(id: &str, binary: Vec<u8>) -> ConfigRow {
    config_row_from_binary(BinaryConfigRow {
        file_name: id.to_owned(),
        part_no: 0,
        data_size: binary.len() as i64,
        binary,
    })
}

fn subsystem(profile: ProfileId, members: &[&str]) -> Result<ConfigRow> {
    subsystem_with_children(profile, members, Vec::new())
}

fn processor_with_form(id: &str, name: &str, form: &str) -> Result<ConfigRow> {
    use ibcmd_format_schema::data_processor::FORMS_COLLECTION_CLASS;
    let text = format!(
        r#"{{1,{{17,{{1,{{1,0,{id}}},"{name}",{{0}},"",0,0}}}},1,{{{FORMS_COLLECTION_CLASS},1,{form}}}}}"#
    );
    Ok(descriptor_row(id.into(), &parse_row(text.as_bytes())?))
}

fn managed_form(id: &str, name: &str) -> Result<ConfigRow> {
    use ibcmd_format_schema::basic_form::USE_PURPOSE_CLASS;
    let header = format!(r#"{{1,{{0,0,{id}}},"{name}",{{0}},"",0,0}}"#);
    let purposes = format!(r##"{{1,{{"#",{USE_PURPOSE_CLASS},2}}}}"##);
    let text = format!("{{1,{{0,{{12,{header},0,1,{purposes}}}}},0}}");
    Ok(descriptor_row(id.into(), &parse_row(text.as_bytes())?))
}

#[test]
fn saved_form_uses_the_unchanged_current_owner() -> Result<()> {
    let version = InfobaseConfigSourceVersion::V2_20;
    let saved = vec![
        configuration(version, &[("DataProcessor", "Work", OTHER)])?,
        managed_form(LIVE, "Edit")?,
    ];
    let current = vec![
        configuration(
            version,
            &[("DataProcessor", "Work", OTHER), ("Role", "Old", GONE)],
        )?,
        processor_with_form(OTHER, "Work", LIVE)?,
        managed_form(LIVE, "Old")?,
    ];
    let rows = saved_index_rows(current, saved);
    let (audit, inputs) = audit_for_model(&rows, true);
    let plan = ModelPlan::from_inputs(&rows, &audit.rows, version, false, inputs);
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    assert!(!orphans.contains_row(LIVE));
    let body = format!("{LIVE}.0");
    assert!(!orphans.contains_row(&body));
    assert_eq!(plan.kind_of(LIVE), Some("Form"));
    assert_eq!(plan.kind_of(GONE), None);
    let forms = build_complete_form_source_reference_index(&audit.rows);
    assert_eq!(
        forms[LIVE].relative_path,
        Path::new("DataProcessors/Work/Forms/Edit.xml")
    );
    let files = BTreeSet::from([body.as_str()]);
    let assets = form_body_asset_paths(&forms, &files, &declared_form_types(&audit.rows));
    assert_eq!(
        assets[&body].primary_path,
        Path::new("DataProcessors/Work/Forms/Edit/Ext/Form.xml")
    );
    assert_eq!(
        form_module_body_paths(&forms, &files)[&body],
        Path::new("DataProcessors/Work/Forms/Edit/Ext/Form/Module.bsl")
    );
    Ok(())
}

#[test]
fn stored_catalog_removed_from_the_roster_exports_as_a_uuid() -> Result<()> {
    for (version, profile) in DIALECTS {
        let rows = vec![
            configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?,
            subsystem(profile, &[CATALOG])?,
            catalog_row(profile, &object(Kind::Catalog, profile, CATALOG, "Items")?)?,
        ];
        let out = TestScratch::new("removed-catalog");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Subsystems/Root.xml"))?;
        assert!(xml.contains(&raw_member(CATALOG)), "{xml}");
        assert!(!out.join("Catalogs/Items.xml").exists());
    }
    Ok(())
}

#[test]
fn uncertain_ownership_keeps_legacy_catalog_names_and_types() -> Result<()> {
    let (version, profile) = DIALECTS[0];
    let rows = [
        configuration(version, &[("DataProcessor", "Missing", OTHER)])?,
        catalog_row(profile, &object(Kind::Catalog, profile, CATALOG, "Items")?)?,
    ];
    let (audit, inputs) = audit_for_model(&rows, true);
    let plan = ModelPlan::from_inputs(&rows, &audit.rows, version, false, inputs);
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    assert!(orphans.uncertainty_for(CATALOG).is_some());
    let sources = eds_export::SourceRows::new(&audit.rows, None).with_orphans(&orphans);
    let objects = build_metadata_object_reference_indexes_with_children(
        &sources,
        &child_references_by_row(&audit.rows),
        &plan.inputs,
        None,
    );
    assert_eq!(objects.references[CATALOG], "Catalog.Items");
    let types = build_source_type_indexes(&sources, |_| {});
    assert_eq!(
        types.references,
        build_metadata_type_index_from_texts(&audit.rows)
    );
    Ok(())
}

#[test]
fn unreadable_owner_or_list_keeps_unresolved_descriptors_live() -> Result<()> {
    use ibcmd_format_schema::data_processor::FORMS_COLLECTION_CLASS;
    let version = InfobaseConfigSourceVersion::V2_20;
    let root = configuration(version, &[("DataProcessor", "Work", OTHER)])?;
    let form = managed_form(LIVE, "Edit")?;
    let malformed = format!(
        r#"{{1,{{17,{{1,{{1,0,{OTHER}}},"Work",{{0}},"",0,0}}}},1,{{{FORMS_COLLECTION_CLASS},2,{LIVE}}}}}"#
    );
    let oversized = malformed.replace(",2,", &format!(",{},", usize::MAX));
    let empty_member = malformed.replace(&format!(",2,{LIVE}"), ",0,");
    for owner in [
        None,
        Some(binary_row(OTHER, vec![0xff])),
        Some(binary_row(
            OTHER,
            ibcmd_module_blob::deflate_raw(empty_member.as_bytes())?,
        )),
        Some(descriptor_row(
            OTHER.into(),
            &parse_row(malformed.as_bytes())?,
        )),
        Some(descriptor_row(
            OTHER.into(),
            &parse_row(oversized.as_bytes())?,
        )),
    ] {
        let mut rows = vec![root.clone(), form.clone()];
        rows.extend(owner);
        let (audit, inputs) = audit_for_model(&rows, true);
        let plan = ModelPlan::from_inputs(&rows, &audit.rows, version, false, inputs);
        assert!(plan.has_root() && plan.kind_of(LIVE).is_none());
        let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
        assert!(!orphans.contains_row(LIVE));
        let body = format!("{LIVE}.0");
        assert!(!orphans.contains_row(&body));
        let cause = orphans.uncertainty_for(&body).expect("unreadable owner");
        assert!(cause.contains(OTHER), "{cause}");
        assert_eq!(orphans.uncertainty_for(OTHER), None);
    }
    Ok(())
}

#[test]
fn detached_owners_cannot_claim_live_nested_paths() -> Result<()> {
    let (version, profile) = DIALECTS[0];
    let nested = |id: &str, name: &str, children: Vec<String>| -> Result<ConfigRow> {
        let mut object = IrObject::new(Kind::Subsystem, id);
        object.set(F_NAME, IrValue::Str(name.into()));
        object.child_uuids = children;
        let tree = encode_subsystem_row(&object, profile, &MapResolver::default())?;
        Ok(descriptor_row(id.into(), &tree))
    };
    let rows = [
        configuration(
            version,
            &[
                ("Subsystem", "Root", SUBSYSTEM),
                ("DataProcessor", "Work", OTHER),
            ],
        )?,
        subsystem_with_children(profile, &[], vec![ATTRIBUTE.into()])?,
        nested(GONE, "Removed", vec![ATTRIBUTE.into()])?,
        nested(ATTRIBUTE, "Nested", vec![])?,
        processor_with_form(OTHER, "Work", LIVE)?,
        processor_with_form(COMMON, "Old", LIVE)?,
        managed_form(LIVE, "Edit")?,
    ];
    let (audit, inputs) = audit_for_model(&rows, true);
    let plan = ModelPlan::from_inputs(&rows, &audit.rows, version, false, inputs);
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    assert!(orphans.contains_row(GONE) && orphans.contains_row(COMMON));
    let sources = eds_export::SourceRows::new(&audit.rows, None).with_orphans(&orphans);
    let subsystems = build_subsystem_refs_for_rows(&sources);
    assert_eq!(
        subsystems[ATTRIBUTE].relative_path,
        Path::new("Subsystems/Root/Subsystems/Nested.xml")
    );
    let owners = build_body_owner_source_index_for_rows(&sources, &subsystems);
    assert_eq!(
        owners[ATTRIBUTE].object_path,
        Path::new("Subsystems/Root/Subsystems/Nested")
    );
    let forms = build_form_refs_for_rows(&sources);
    assert_eq!(
        forms[LIVE].relative_path,
        Path::new("DataProcessors/Work/Forms/Edit.xml")
    );
    assert!(form_owner_diagnostics(&sources, None).is_empty());
    Ok(())
}

fn subsystem_with_children(
    profile: ProfileId,
    members: &[&str],
    children: Vec<String>,
) -> Result<ConfigRow> {
    use ibcmd_format_schema::subsystem::F_CONTENT;
    let mut object = IrObject::new(Kind::Subsystem, SUBSYSTEM);
    object.set(F_NAME, IrValue::Str("Root".into()));
    object.child_uuids = children;
    object.set(
        F_CONTENT,
        IrValue::RefList(members.iter().map(|id| (*id).to_owned()).collect()),
    );
    let row = encode_subsystem_row(&object, profile, &MapResolver::default())?;
    Ok(descriptor_row(SUBSYSTEM.into(), &row))
}

fn common(profile: ProfileId, separation: &str) -> Result<Brace> {
    let mut object = IrObject::new(Kind::CommonAttribute, COMMON);
    object.set(F_NAME, IrValue::Str("Shared".into()));
    object.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse_row(br#"{"Pattern",{"N",10,0,0}}"#)?),
    );
    object.set(
        common_attribute::F_CONTENT,
        IrValue::CommonAttributeContent(vec![
            CommonAttributeContentItemIr {
                metadata: GONE.into(),
                use_mode: "DontUse".into(),
                conditional_separation: String::new(),
            },
            CommonAttributeContentItemIr {
                metadata: CATALOG.into(),
                use_mode: "Use".into(),
                conditional_separation: separation.into(),
            },
        ]),
    );
    encode_common_attribute_row(&object, profile, &MapResolver::default())
}

fn standard(fill_value: TypedValueIr) -> StandardAttributeIr {
    StandardAttributeIr {
        name: "Code".into(),
        link_by_type: None,
        fill_checking: "DontCheck".into(),
        multi_line: false,
        fill_from_filling_value: false,
        create_on_input: "Auto".into(),
        type_reduction_mode: Some("TransformValues".into()),
        max_value: TypedValueIr::Undefined,
        tool_tip: Vec::new(),
        extended_edit: false,
        format: Vec::new(),
        choice_form: String::new(),
        quick_choice: "Auto".into(),
        choice_history_on_input: "Auto".into(),
        edit_format: Vec::new(),
        password_mode: false,
        data_history: "Use".into(),
        mark_negatives: false,
        min_value: TypedValueIr::Undefined,
        synonym: Vec::new(),
        comment: String::new(),
        full_text_search: "Use".into(),
        choice_parameter_links: Vec::new(),
        fill_value,
        mask: String::new(),
        choice_parameters: Vec::new(),
    }
}

fn object(kind: Kind, profile: ProfileId, id: &str, name: &str) -> Result<IrObject> {
    let mut object = IrObject::new(kind, id);
    object.set(F_NAME, IrValue::Str(name.into()));
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    for (index, produced) in schema.produced_types.iter().enumerate() {
        let key = 10 + 2 * index;
        let uuid = |n: usize| format!("{}-{n:012}", id.rsplit_once('-').unwrap().0);
        object.set_generated_type(produced.category, uuid(key), uuid(key + 1));
    }
    for field in schema.xml_fields_iter() {
        if let Some(default) = field.xml.default_xml
            && matches!(
                field.value_kind,
                ValueKind::Bool | ValueKind::Int | ValueKind::UInt | ValueKind::Enum(_)
            )
        {
            object.set(
                field.id,
                IrValue::parse_text(field.value_kind, Some(default))?,
            );
        }
    }
    Ok(object)
}

fn catalog(profile: ProfileId, type_id: &str, value_id: &str) -> Result<ConfigRow> {
    let mut catalog = object(Kind::Catalog, profile, CATALOG, "Items")?;
    let pair = TypedValueIr::StoredDesignTimeRef {
        type_id: type_id.into(),
        value_id: value_id.into(),
    };
    catalog.set(
        basic_db_object::F_STANDARD_ATTRIBUTES,
        IrValue::StandardAttributes(vec![standard(pair.clone())]),
    );
    catalog.set(
        basic_db_object::F_CHARACTERISTICS,
        IrValue::Characteristics(vec![CharacteristicIr {
            types_from: String::new(),
            key_field: "-1".into(),
            types_filter_field: "-1".into(),
            types_filter_value: pair.clone(),
            data_path_field: "-1".into(),
            multiple_values_use_field: "-1".into(),
            values_from: String::new(),
            object_field: "-1".into(),
            type_field: "-1".into(),
            value_field: "-1".into(),
            multiple_values_key_field: "-1".into(),
            multiple_values_order_field: "-1".into(),
        }]),
    );
    let mut attr = object(Kind::CatalogAttribute, profile, ATTRIBUTE, "State")?;
    attr.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse_row(br#"{"Pattern",{"N",10,0,0}}"#)?),
    );
    attr.set(
        basic_feature::F_FILL_VALUE,
        IrValue::TypedValue(pair.clone()),
    );
    attr.set(
        basic_feature::F_CHOICE_PARAMETERS,
        IrValue::ChoiceParameters(vec![
            ChoiceParameterIr {
                name: "Filter.State".into(),
                value: pair.clone(),
            },
            ChoiceParameterIr {
                name: "Filter.States".into(),
                value: TypedValueIr::FixedArray(vec![pair]),
            },
        ]),
    );
    catalog.children.push(attr);
    catalog_row(profile, &catalog)
}

fn catalog_row(profile: ProfileId, catalog: &IrObject) -> Result<ConfigRow> {
    let row = encode_db_object_row(
        catalog,
        db_wire_spec(Kind::Catalog).unwrap(),
        profile,
        DbWriteCompat::Modern8_3_27,
        &MapResolver::default(),
    )?;
    Ok(descriptor_row(CATALOG.into(), &row))
}

fn assert_rebuilt(
    kind: &str,
    xml: &str,
    version: InfobaseConfigSourceVersion,
    check: impl Fn(&Element, &Element),
) -> Result<()> {
    let bytes = compile_descriptor(
        kind,
        Path::new("Example.xml"),
        xml.as_bytes(),
        &DescriptorContext::standalone(version.as_str()),
    )?;
    let mut names = NameIndex::default();
    names.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
    let context = ExportContext {
        names,
        version: version.as_str().into(),
        compat: Compat(8, 3, 27),
    };
    let rebuilt = export_descriptor(kind, &bytes, &context)?;
    for document in [xml, &rebuilt] {
        let root = parse_element_tree(document.as_bytes())?;
        let owner = root.child(kind).unwrap();
        check(owner, owner.child("Properties").unwrap());
    }
    Ok(())
}

fn assert_member(properties: &Element, list: &str, value: &str) {
    let item = properties.path(&[list, "Item"]).unwrap();
    assert_eq!(item.prefix, "xr");
    assert_eq!(item.attr("type"), Some("xr:MDObjectRef"));
    assert_eq!(item.text, value);
}

#[test]
fn default_report_form_rejects_a_live_inline_uuid() -> Result<()> {
    for (version, _) in DIALECTS {
        let mut source = DescriptorContext::standalone(version.as_str());
        let root = configuration_with_properties(
            version,
            &[],
            &format!("<DefaultReportForm>{ATTRIBUTE}</DefaultReportForm>"),
        )?;
        let model = full_model(version, std::slice::from_ref(&root))?;
        let xml = export_descriptor("Configuration", &raw_row_text(&root)?, &model.context)?;
        source
            .index
            .children
            .insert("Catalog.Items.Attribute.State".into(), ATTRIBUTE.into());
        let error = compile_descriptor(
            "Configuration",
            Path::new("Configuration.xml"),
            xml.as_bytes(),
            &source,
        )
        .unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("CommonForm") && message.contains(ATTRIBUTE),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn catalog_projects_absent_lists_forms_and_owned_groups() -> Result<()> {
    use ibcmd_format_schema::{catalog, common_command};
    for (version, profile) in DIALECTS {
        let mut items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        items.set(catalog::F_OWNERS, IrValue::RefList(vec![GONE.into()]));
        items.set(
            basic_db_object::F_DEFAULT_OBJECT_FORM,
            IrValue::Ref(OTHER.into()),
        );
        let mut command = object(Kind::CatalogCommand, profile, ATTRIBUTE, "Run")?;
        command.set(common_command::F_GROUP, IrValue::Ref(format!("0:{TYPE}")));
        items.children.push(command);
        let rows = vec![
            configuration(version, &[("Catalog", "Items", CATALOG)])?,
            catalog_row(profile, &items)?,
        ];
        let out = TestScratch::new("catalog-object-refs");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
        assert_rebuilt("Catalog", &xml, version, |owner, props| {
            assert_member(props, "Owners", GONE);
            assert_eq!(props.child_text("DefaultObjectForm"), Some(OTHER));
            let command = owner
                .path(&["ChildObjects", "Command", "Properties"])
                .unwrap();
            assert_eq!(command.child_text("Group"), Some(TYPE));
        })?;
        let rows = vec![
            configuration(
                version,
                &[("Catalog", "Items", CATALOG), ("Catalog", "Lost", GONE)],
            )?,
            catalog_row(profile, &items)?,
        ];
        let out = TestScratch::new("catalog-unreadable-owner");
        let report = dump_full_rows_mode(&out, rows, version, true)?;
        let expected = format!("no name for the Catalog {GONE}");
        let root = report.failed_rows.iter().find(|row| row.file_name == ROOT);
        assert!(root.is_some_and(|row| row.message.contains(&expected)));
        assert_catalog_diagnostic(&out, report);
    }
    Ok(())
}

#[test]
fn chart_reference_preserves_the_family_check() -> Result<()> {
    use ibcmd_format_schema::chart_of_accounts::F_EXT_DIMENSION_TYPES;
    for (version, profile) in DIALECTS {
        let mut chart = object(Kind::ChartOfAccounts, profile, OTHER, "Accounts")?;
        chart.set(F_EXT_DIMENSION_TYPES, IrValue::Ref(GONE.into()));
        let tree = encode_db_object_row(
            &chart,
            db_wire_spec(Kind::ChartOfAccounts).unwrap(),
            profile,
            DbWriteCompat::Modern8_3_27,
            &MapResolver::default(),
        )?;
        let rows = vec![
            configuration(version, &[("ChartOfAccounts", "Accounts", OTHER)])?,
            descriptor_row(OTHER.into(), &tree),
        ];
        let mut model = full_model(version, &rows)?;
        let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(&tree);
        let xml = export_descriptor("ChartOfAccounts", &bytes, &model.context)?;
        assert_rebuilt("ChartOfAccounts", &xml, version, |_, props| {
            assert_eq!(props.child_text("ExtDimensionTypes"), Some(GONE));
        })?;
        model.context.names.insert_name(GONE, "Catalog.Wrong");
        let error = export_descriptor("ChartOfAccounts", &bytes, &model.context).unwrap_err();
        assert!(format!("{error:#}").contains("does not belong to ChartOfCharacteristicTypes."));
    }
    Ok(())
}

#[test]
fn absent_field_paths_keep_their_wire_identity_under_a_live_owner() -> Result<()> {
    use ibcmd_ir::ir::{ChoiceParameterLinkIr, LinkByTypeIr};
    let owner = "Catalog.Items";
    let path = "Catalog.Items.Attribute.Old";
    let mut original = MapResolver::default();
    original.insert(owner, CATALOG);
    original.insert(path, GONE);
    for (version, profile) in DIALECTS {
        let mut items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        let mut attr = object(Kind::CatalogAttribute, profile, ATTRIBUTE, "State")?;
        attr.set(
            basic_feature::F_TYPE,
            IrValue::TypePattern(parse_row(br#"{"Pattern",{"B"}}"#)?),
        );
        attr.set(
            basic_feature::F_LINK_BY_TYPE,
            IrValue::LinkByType(Some(LinkByTypeIr {
                data_path: path.into(),
                link_item: "0".into(),
            })),
        );
        attr.set(
            basic_feature::F_CHOICE_PARAMETER_LINKS,
            IrValue::ChoiceParameterLinks(vec![ChoiceParameterLinkIr {
                name: "Filter.State".into(),
                data_path: path.into(),
                value_change: "Clear".into(),
            }]),
        );
        items.children.push(attr);
        let encode = |items: &IrObject| {
            encode_db_object_row(
                items,
                db_wire_spec(Kind::Catalog).unwrap(),
                profile,
                DbWriteCompat::Modern8_3_27,
                &original,
            )
        };
        let links_only = encode(&items)?;
        for id in [
            basic_db_object::F_INPUT_BY_STRING,
            basic_db_object::F_DATA_LOCK_FIELDS,
        ] {
            items.set(id, IrValue::FieldRefList(vec![path.into()]));
        }
        items.set(
            basic_db_object::F_CHARACTERISTICS,
            IrValue::Characteristics(vec![CharacteristicIr {
                types_from: owner.into(),
                key_field: "Catalog.Items.StandardAttribute.Ref".into(),
                types_filter_field: path.into(),
                types_filter_value: TypedValueIr::Undefined,
                data_path_field: path.into(),
                multiple_values_use_field: "-1".into(),
                values_from: owner.into(),
                object_field: path.into(),
                type_field: "-1".into(),
                value_field: path.into(),
                multiple_values_key_field: "-1".into(),
                multiple_values_order_field: "-1".into(),
            }]),
        );
        let row = encode(&items)?;
        let rows = vec![
            configuration(version, &[("Catalog", "Items", CATALOG)])?,
            descriptor_row(CATALOG.into(), &row),
        ];
        let model = full_model(version, &rows)?;
        let out = TestScratch::new("absent-fields");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
        let mut source = DescriptorContext::standalone(version.as_str());
        source.index.objects.insert(
            owner.into(),
            ObjectEntry {
                kind: "Catalog".into(),
                name: "Items".into(),
                uuid: CATALOG.into(),
                full_name: owner.into(),
                path: "Catalogs/Items.xml".into(),
            },
        );
        let compile = |input: &str| {
            compile_descriptor("Catalog", Path::new("Items.xml"), input.as_bytes(), &source)
        };
        let rebuilt = export_descriptor("Catalog", &compile(&xml)?, &model.context)?;
        let raw = format!("0:{GONE}");
        for document in [&xml, &rebuilt] {
            let root = parse_element_tree(document.as_bytes())?;
            let props = root.path(&["Catalog", "Properties"]).unwrap();
            for list in ["DataLockFields", "InputByString"] {
                let field = props.path(&[list, "Field"]).unwrap();
                assert_eq!(field.prefix, "xr");
                assert_eq!(field.text, raw);
            }
            let group = props.path(&["Characteristics", "Characteristic"]).unwrap();
            for (source, fields) in [
                ("CharacteristicTypes", ["TypesFilterField", "DataPathField"]),
                ("CharacteristicValues", ["ObjectField", "ValueField"]),
            ] {
                let part = group.child(source).unwrap();
                assert_eq!(part.attr("from"), Some(owner));
                for tag in fields {
                    let field = part.child(tag).unwrap();
                    assert_eq!(field.prefix, "xr");
                    assert_eq!(field.text, raw);
                }
            }
            let attr = root
                .path(&["Catalog", "ChildObjects", "Attribute", "Properties"])
                .unwrap();
            let choice = attr
                .path(&["ChoiceParameterLinks", "Link", "DataPath"])
                .unwrap();
            let link = attr.path(&["LinkByType", "DataPath"]).unwrap();
            assert_eq!(choice.attr("type"), Some("xs:string"));
            assert_eq!(link.attr("type"), None);
            for field in [choice, link] {
                assert_eq!(field.prefix, "xr");
                assert_eq!(field.text, raw);
            }
        }
        for tag in ["Field", "TypesFilterField", "DataPath"] {
            let bad = xml.replacen(
                &format!(">{raw}</xr:{tag}>"),
                &format!(">{GONE}</xr:{tag}>"),
                1,
            );
            assert_ne!(bad, xml);
            assert!(compile(&bad).is_err(), "{tag}");
        }

        let rows = vec![
            configuration(
                version,
                &[("Catalog", "Items", CATALOG), ("Catalog", "Lost", GONE)],
            )?,
            descriptor_row(CATALOG.into(), &row),
        ];
        let incomplete = full_model(version, &rows)?;
        for stored in [&links_only, &row] {
            let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(stored);
            let err = export_descriptor("Catalog", &bytes, &incomplete.context).unwrap_err();
            assert!(
                format!("{err:#}").contains(&format!("field {GONE} does not belong to {owner}"))
            );
        }
    }
    Ok(())
}

#[test]
fn missing_characteristic_sources_detach_even_named_fields() -> Result<()> {
    use ibcmd_ir::typed_value::standard_attribute_code;
    let document_ref = standard_attribute_code("Document", "Ref")
        .unwrap()
        .to_string();
    let code = standard_attribute_code("Catalog", "Code")
        .unwrap()
        .to_string();
    for (version, profile) in DIALECTS {
        let mut items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        let mut attr = object(Kind::CatalogAttribute, profile, ATTRIBUTE, "State")?;
        attr.set(
            basic_feature::F_TYPE,
            IrValue::TypePattern(parse_row(br#"{"Pattern",{"B"}}"#)?),
        );
        attr.set(basic_feature::F_CHOICE_FORM, IrValue::Ref(TYPE.into()));
        items.children.push(attr);
        items.set(
            basic_db_object::F_CHARACTERISTICS,
            IrValue::Characteristics(vec![CharacteristicIr {
                types_from: "Catalog.Types".into(),
                key_field: "Catalog.Types.StandardAttribute.Ref".into(),
                types_filter_field: "Catalog.Types.Attribute.State".into(),
                types_filter_value: TypedValueIr::Undefined,
                data_path_field: "Catalog.Types.StandardAttribute.Code".into(),
                multiple_values_use_field: "-1".into(),
                values_from: "Document.Event".into(),
                object_field: "Document.Event.Attribute.Link".into(),
                type_field: "Document.Event.StandardAttribute.Ref".into(),
                value_field: "-1".into(),
                multiple_values_key_field: "-1".into(),
                multiple_values_order_field: "-1".into(),
            }]),
        );
        // Store named fields of two different kinds, then export without
        // either source. One field UUID still has a name on the surviving owner.
        let mut original = MapResolver::default();
        original.insert("Catalog.Types", GONE);
        original.insert("Catalog.Types.Attribute.State", ATTRIBUTE);
        original.insert("Document.Event", OTHER);
        original.insert("Document.Event.Attribute.Link", COMMON);
        let row = encode_db_object_row(
            &items,
            db_wire_spec(Kind::Catalog).unwrap(),
            profile,
            DbWriteCompat::Modern8_3_27,
            &original,
        )?;
        let rows = vec![
            configuration(version, &[("Catalog", "Items", CATALOG)])?,
            descriptor_row(CATALOG.into(), &row),
        ];
        let out = TestScratch::new("characteristic-sources");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
        assert_rebuilt("Catalog", &xml, version, |owner, props| {
            let attr = owner
                .path(&["ChildObjects", "Attribute", "Properties"])
                .unwrap();
            assert_eq!(attr.child_text("ChoiceForm"), Some(TYPE));
            let item = props.path(&["Characteristics", "Characteristic"]).unwrap();
            let types = item.child("CharacteristicTypes").unwrap();
            assert_eq!(types.attr("from"), Some(GONE));
            assert_eq!(types.child_text("KeyField"), Some("-8"));
            assert_eq!(types.child_text("DataPathField"), Some(code.as_str()));
            let field = format!("0:{ATTRIBUTE}");
            assert_eq!(types.child_text("TypesFilterField"), Some(field.as_str()));
            let values = item.child("CharacteristicValues").unwrap();
            assert_eq!(values.attr("from"), Some(OTHER));
            assert_eq!(
                values.child_text("ObjectField").unwrap(),
                format!("0:{COMMON}")
            );
            assert_eq!(values.child_text("TypeField"), Some(document_ref.as_str()));
        })?;
        let mut source = DescriptorContext::standalone(version.as_str());
        source
            .index
            .children
            .insert("Catalog.Items.Attribute.State".into(), ATTRIBUTE.into());
        let compile = |input: &str| {
            compile_descriptor("Catalog", Path::new("Items.xml"), input.as_bytes(), &source)
        };
        // Exercise both the strict orphan-marker guard and the ordinary
        // descriptor path, which is used when no Code marker is present.
        let without_code = xml.replace(">-2</xr:DataPathField>", ">-1</xr:DataPathField>");
        assert_ne!(xml, without_code);
        for input in [&xml, &without_code] {
            compile(input)?;
            for invalid in ["-999999", "-02", "1"] {
                let bad = input.replace(">-8</xr:KeyField>", &format!(">{invalid}</xr:KeyField>"));
                assert!(compile(&bad).is_err(), "{invalid}");
            }
        }
        let live = xml.replace(GONE, ATTRIBUTE);
        assert!(compile(&live).is_err());
        let stored = ibcmd_metadata_model::metadata_model::brace::serialize(&row);
        let bad = stored.replace("{-8}", "{-999999}");
        assert_ne!(bad, stored);
        let mut names = NameIndex::default();
        names.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
        let context = ExportContext {
            names,
            version: version.as_str().into(),
            compat: Compat(8, 3, 27),
        };
        let error = export_descriptor("Catalog", bad.as_bytes(), &context).unwrap_err();
        assert!(format!("{error:#}").contains("invalid characteristic field"));
    }
    Ok(())
}

#[test]
fn configuration_stores_content_but_exports_an_empty_list_in_its_own_edition() -> Result<()> {
    for (version, _) in DIALECTS {
        let members = [("Constant", "A", CONSTANT)];
        let links = r#"<Content><xr:Item xsi:type="xr:MDObjectRef">Constant.A</xr:Item></Content>"#;
        let linked = configuration_with_properties(version, &members, links)?;
        let empty = configuration_with_properties(version, &members, "<Content/>")?;
        let mut context = ExportContext {
            names: NameIndex::default(),
            version: version.as_str().into(),
            compat: Compat(8, 3, 27),
        };
        context.names.insert_name(CONSTANT, "Constant.A");
        let linked = raw_row_text(&linked)?;
        let empty = raw_row_text(&empty)?;
        assert_ne!(linked, empty);
        let exported = export_descriptor("Configuration", &linked, &context)?;
        assert!(exported.contains("<Content/>"));
        assert!(exported.contains("<Constant>A</Constant>"));
        assert_eq!(
            exported,
            export_descriptor("Configuration", &empty, &context)?
        );
    }
    Ok(())
}

#[test]
fn configuration_projects_absent_roles_dictionaries_and_defaults() -> Result<()> {
    for (version, _) in DIALECTS {
        let roles = raw_member(GONE);
        let dictionary = raw_member(OTHER);
        let properties = format!(
            r#"<DefaultRoles>{roles}</DefaultRoles>
            <AdditionalFullTextSearchDictionaries>{dictionary}</AdditionalFullTextSearchDictionaries>
            <DefaultLanguage>{COMMON}</DefaultLanguage><DefaultInterface>{TYPE}</DefaultInterface>"#
        );
        let root = configuration_with_properties(version, &[], &properties)?;
        let bytes = raw_row_text(&root)?;
        let mut context = ExportContext {
            names: NameIndex::default(),
            version: version.as_str().into(),
            compat: Compat(8, 3, 27),
        };
        let strict = export_descriptor("Configuration", &bytes, &context).unwrap_err();
        assert!(format!("{strict:#}").contains("every known configuration holds"));
        context.names.set_absent_targets(
            [TYPE.to_owned()].into(),
            NamePass::Complete(Default::default()),
        );
        let unreadable = export_descriptor("Configuration", &bytes, &context).unwrap_err();
        assert_eq!(format!("{strict:#}"), format!("{unreadable:#}"));
        context.names.insert_name(TYPE, "Interface.Example");
        context
            .names
            .insert_name(OTHER, "CommonTemplate.Dictionary");
        let live = export_descriptor("Configuration", &bytes, &context)?;
        let document = parse_element_tree(live.as_bytes())?;
        let props = document.path(&["Configuration", "Properties"]).unwrap();
        assert_eq!(
            props.child_text("DefaultInterface"),
            Some("Interface.Example")
        );
        assert_member(
            props,
            "AdditionalFullTextSearchDictionaries",
            "CommonTemplate.Dictionary",
        );
        context.names.set_name(OTHER, "Constant.Dictionary");
        let constant = export_descriptor("Configuration", &bytes, &context)?;
        assert!(constant.contains(">Constant.Dictionary</xr:Item>"));
        let named = configuration_with_properties(
            version,
            &[("Constant", "Dictionary", OTHER)],
            "<AdditionalFullTextSearchDictionaries><xr:Item xsi:type=\"xr:MDObjectRef\">Constant.Dictionary</xr:Item></AdditionalFullTextSearchDictionaries>",
        )?;
        let xml = export_descriptor("Configuration", &raw_row_text(&named)?, &context)?;
        assert!(xml.contains(">Constant.Dictionary</xr:Item>"));
        context.names.set_name(OTHER, "Catalog.Unrelated");
        assert!(export_descriptor("Configuration", &bytes, &context).is_err());
        let out = TestScratch::new("configuration-defaults");
        dump_full_rows(&out, vec![root], version)?;
        let xml = std::fs::read_to_string(out.join("Configuration.xml"))?;
        assert_rebuilt("Configuration", &xml, version, |_, props| {
            assert_member(props, "DefaultRoles", GONE);
            assert_member(props, "AdditionalFullTextSearchDictionaries", OTHER);
            assert_eq!(props.child_text("DefaultLanguage"), Some(COMMON));
            assert_eq!(props.child_text("DefaultInterface"), Some(TYPE));
        })?;
        let root = configuration_with_properties(
            version,
            &[("Role", "Lost", GONE)],
            &format!("<DefaultRoles>{roles}</DefaultRoles>"),
        )?;
        let model = full_model(version, std::slice::from_ref(&root))?;
        let error =
            export_descriptor("Configuration", &raw_row_text(&root)?, &model.context).unwrap_err();
        assert!(format!("{error:#}").contains("DefaultRoles: unresolved object uuid"));
    }
    Ok(())
}

#[test]
fn command_pictures_require_proof_and_rebuild_with_the_prefix() -> Result<()> {
    use ibcmd_format_schema::common_command::F_PICTURE;
    use ibcmd_ir::brace_codec::encode_common_command_row;
    use ibcmd_ir::ir::PictureIr;
    for (version, profile) in DIALECTS {
        let picture = IrValue::Picture(PictureIr::Ref {
            reference: format!("0:{GONE}"),
            load_transparent: true,
            pixel: None,
        });
        let command = |kind| -> Result<IrObject> {
            let mut command = object(
                kind,
                profile,
                if kind == Kind::CommonCommand {
                    COMMON
                } else {
                    ATTRIBUTE
                },
                "Run",
            )?;
            command.set(
                ibcmd_format_schema::common_command::F_GROUP,
                IrValue::Ref(String::new()),
            );
            command.set(F_PICTURE, picture.clone());
            Ok(command)
        };
        let common = encode_common_command_row(
            &command(Kind::CommonCommand)?,
            profile,
            &MapResolver::default(),
        )?;
        let mut items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        items.children.push(command(Kind::CatalogCommand)?);
        let mut subsystem = object(Kind::Subsystem, profile, SUBSYSTEM, "Root")?;
        subsystem.set(
            ibcmd_format_schema::subsystem::F_CONTENT,
            IrValue::RefList(Vec::new()),
        );
        subsystem.set(ibcmd_format_schema::subsystem::F_PICTURE, picture);
        let subsystem = encode_subsystem_row(&subsystem, profile, &MapResolver::default())?;
        let mut members = vec![
            ("Catalog", "Items", CATALOG),
            ("CommonCommand", "Run", COMMON),
            ("Subsystem", "Root", SUBSYSTEM),
        ];
        let rows = vec![
            configuration(version, &members)?,
            catalog_row(profile, &items)?,
            descriptor_row(COMMON.into(), &common),
            descriptor_row(SUBSYSTEM.into(), &subsystem),
        ];
        let out = TestScratch::new("command-pictures");
        dump_full_rows(&out, rows, version)?;
        for (kind, path) in [
            ("CommonCommand", "CommonCommands/Run.xml"),
            ("Subsystem", "Subsystems/Root.xml"),
            ("Catalog", "Catalogs/Items.xml"),
        ] {
            let xml = std::fs::read_to_string(out.join(path))?;
            assert_rebuilt(kind, &xml, version, |owner, props| {
                let command = if kind == "Catalog" {
                    owner
                        .path(&["ChildObjects", "Command", "Properties"])
                        .unwrap()
                } else {
                    props
                };
                let reference = command.path(&["Picture", "Ref"]).unwrap();
                assert_eq!(reference.prefix, "xr");
                assert_eq!(reference.text, format!("0:{GONE}"));
            })?;
            let bare = xml.replace(&format!("0:{GONE}"), GONE);
            assert!(
                compile_descriptor(
                    kind,
                    Path::new(path),
                    bare.as_bytes(),
                    &DescriptorContext::standalone(version.as_str())
                )
                .is_err()
            );
        }
        members.push(("CommonPicture", "Lost", GONE));
        let rows = vec![
            configuration(version, &members)?,
            catalog_row(profile, &items)?,
            descriptor_row(COMMON.into(), &common),
            descriptor_row(SUBSYSTEM.into(), &subsystem),
        ];
        let model = full_model(version, &rows)?;
        let err = model
            .validate_reference_publication(&[COMMON.to_owned()].into())
            .unwrap_err();
        assert!(format!("{err:#}").contains(&format!("MissingTarget {GONE}")));
        assert!(export_descriptor("Catalog", &raw_row_text(&rows[1])?, &model.context).is_err());
        let err = model
            .validate_reference_publication(&[SUBSYSTEM.to_owned()].into())
            .unwrap_err();
        assert!(format!("{err:#}").contains(GONE));
    }
    Ok(())
}

#[test]
fn checked_command_and_handler_keep_only_proven_absent_targets() -> Result<()> {
    use ibcmd_format_schema::{common_command, scheduled_job};
    use ibcmd_ir::brace_codec::{encode_common_command_row, encode_scheduled_job_row};
    for (version, profile) in DIALECTS {
        let mut job = object(Kind::ScheduledJob, profile, OTHER, "Daily")?;
        job.set(
            scheduled_job::F_METHOD_NAME,
            IrValue::Handler {
                module: GONE.into(),
                method: "Run".into(),
            },
        );
        let mut command = object(Kind::CommonCommand, profile, COMMON, "Launch")?;
        command.set(common_command::F_GROUP, IrValue::Ref(format!("0:{TYPE}")));
        for declared in [false, true] {
            let mut members = vec![
                ("ScheduledJob", "Daily", OTHER),
                ("CommonCommand", "Launch", COMMON),
            ];
            if declared {
                members.extend([
                    ("CommonModule", "Lost", GONE),
                    ("CommandGroup", "Lost", TYPE),
                ]);
            }
            let resolver = MapResolver::default();
            let rows = vec![
                configuration(version, &members)?,
                descriptor_row(
                    OTHER.into(),
                    &encode_scheduled_job_row(&job, profile, &resolver)?,
                ),
                descriptor_row(
                    COMMON.into(),
                    &encode_common_command_row(&command, profile, &resolver)?,
                ),
            ];
            let out = TestScratch::new("command-handler-refs");
            let result = dump_full_rows(&out, rows, version);
            if declared {
                let error = result.err().expect("unreadable command targets");
                let message = format!("{error:#}");
                for id in [TYPE, GONE] {
                    assert!(
                        message.contains(&format!("MissingTarget {id}")),
                        "{message}"
                    );
                }
                continue;
            }
            result?;
            let xml = std::fs::read_to_string(out.join("ScheduledJobs/Daily.xml"))?;
            assert_rebuilt("ScheduledJob", &xml, version, |_, props| {
                assert_eq!(
                    props.child_text("MethodName").unwrap(),
                    format!("{GONE}.Run")
                );
            })?;
            let xml = std::fs::read_to_string(out.join("CommonCommands/Launch.xml"))?;
            assert_rebuilt("CommonCommand", &xml, version, |_, props| {
                assert_eq!(props.child_text("Group"), Some(TYPE));
            })?;
        }
    }
    Ok(())
}

#[test]
fn filter_criterion_requires_proof_for_type_id() -> Result<()> {
    use ibcmd_format_schema::filter_criterion;
    use ibcmd_ir::brace_codec::encode_filter_criterion_row;
    for (version, profile) in DIALECTS {
        let mut filter = object(Kind::FilterCriterion, profile, OTHER, "Search")?;
        let pattern = format!(r##"{{"Pattern",{{"#",{TYPE}}}}}"##);
        filter.set(
            filter_criterion::F_TYPE,
            IrValue::TypePattern(parse_row(pattern.as_bytes())?),
        );
        let tree = encode_filter_criterion_row(&filter, profile, &MapResolver::default())?;
        let rows = vec![
            configuration(version, &[("FilterCriterion", "Search", OTHER)])?,
            descriptor_row(OTHER.into(), &tree),
        ];
        let out = TestScratch::new("filter-type-id");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("FilterCriteria/Search.xml"))?;
        assert_rebuilt("FilterCriterion", &xml, version, |_, props| {
            let id = props.path(&["Type", "TypeId"]).unwrap();
            assert_eq!(id.prefix, "v8");
            assert_eq!(id.text, TYPE);
        })?;
        let rows = vec![
            configuration(
                version,
                &[
                    ("FilterCriterion", "Search", OTHER),
                    ("Catalog", "Lost", TYPE),
                ],
            )?,
            descriptor_row(OTHER.into(), &tree),
        ];
        let model = full_model(version, &rows)?;
        let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(&tree);
        let error = export_descriptor("FilterCriterion", &bytes, &model.context).unwrap_err();
        assert!(format!("{error:#}").contains("unresolved type id"));
    }
    Ok(())
}

#[test]
fn functional_references_distinguish_content_from_location_and_use() -> Result<()> {
    use ibcmd_format_schema::{functional_option, functional_options_parameter};
    use ibcmd_ir::brace_codec::{
        encode_functional_option_row, encode_functional_options_parameter_row,
    };
    for (version, profile) in DIALECTS {
        let mut option = object(Kind::FunctionalOption, profile, OTHER, "Enabled")?;
        option.set(functional_option::F_LOCATION, IrValue::Ref(GONE.into()));
        option.set(
            functional_option::F_CONTENT,
            IrValue::RefList(vec![TYPE.into()]),
        );
        let mut parameter = object(Kind::FunctionalOptionsParameter, profile, COMMON, "Scope")?;
        parameter.set(
            functional_options_parameter::F_USE,
            IrValue::RefList(vec![GONE.into()]),
        );
        let resolver = MapResolver::default();
        let with_location = encode_functional_option_row(&option, profile, &resolver)?;
        option.set(functional_option::F_LOCATION, IrValue::Ref(String::new()));
        let content_only = encode_functional_option_row(&option, profile, &resolver)?;
        let incomplete = full_model(
            version,
            &[configuration(version, &[("Catalog", "Lost", TYPE)])?],
        )?;
        let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(&content_only);
        assert_missing_member(
            export_descriptor("FunctionalOption", &bytes, &incomplete.context).unwrap_err(),
            TYPE,
        );
        let parameter = encode_functional_options_parameter_row(&parameter, profile, &resolver)?;
        for declared in [false, true] {
            let mut members = vec![
                ("FunctionalOption", "Enabled", OTHER),
                ("FunctionalOptionsParameter", "Scope", COMMON),
            ];
            if declared {
                members.push(("Constant", "Lost", GONE));
            }
            let rows = vec![
                configuration(version, &members)?,
                descriptor_row(OTHER.into(), &with_location),
                descriptor_row(COMMON.into(), &parameter),
            ];
            let out = TestScratch::new("functional-refs");
            let result = dump_full_rows(&out, rows, version);
            if declared {
                assert_missing_member(result.err().expect("unreadable location"), GONE);
                continue;
            }
            result?;
            let xml = std::fs::read_to_string(out.join("FunctionalOptions/Enabled.xml"))?;
            assert_rebuilt("FunctionalOption", &xml, version, |_, props| {
                assert_eq!(props.child_text("Location"), Some(GONE));
                let content = props.child("Content").unwrap();
                assert!(content.children.is_empty() && content.text.is_empty());
            })?;
            let xml = std::fs::read_to_string(out.join("FunctionalOptionsParameters/Scope.xml"))?;
            assert_rebuilt("FunctionalOptionsParameter", &xml, version, |_, props| {
                assert_member(props, "Use", GONE);
            })?;
        }
    }
    Ok(())
}

fn assert_common(xml: &str) {
    let (_, tail) = xml.split_once("<Content>").unwrap();
    let (content, _) = tail.split_once("</Content>").unwrap();
    assert_eq!(
        content.split_whitespace().collect::<String>(),
        concat!(
            "<xr:Item><xr:Metadata>Catalog.Items</xr:Metadata>",
            "<xr:Use>Use</xr:Use><xr:ConditionalSeparation/></xr:Item>"
        )
    );
}

#[test]
fn full_export_keeps_objects_and_projects_only_the_missing_references() -> Result<()> {
    for (version, profile) in DIALECTS {
        for value in [NIL, GONE] {
            let root = configuration(
                version,
                &[
                    ("Catalog", "Items", CATALOG),
                    ("Subsystem", "Root", SUBSYSTEM),
                    ("CommonAttribute", "Shared", COMMON),
                ],
            )?;
            let rows = vec![
                root,
                subsystem(profile, &[CATALOG, GONE])?,
                descriptor_row(COMMON.into(), &common(profile, "")?),
                catalog(profile, TYPE, value)?,
                binary_row(
                    "DynamicallyUpdated",
                    b"\xef\xbb\xbf{1,1,60000000-0000-4000-8000-000000000001}".to_vec(),
                ),
            ];
            let out = TestScratch::new("full-reference-export");
            let report = dump_full_rows(&out, rows, version)?;
            assert_eq!(report.metadata_xml_rows, 4);
            let xml = std::fs::read_to_string(out.join("Subsystems/Root.xml"))?;
            let live = r#"<xr:Item xsi:type="xr:MDObjectRef">Catalog.Items</xr:Item>"#;
            let raw = raw_member(GONE);
            assert!(xml.find(live).unwrap() < xml.find(&raw).unwrap(), "{xml}");
            assert_common(&std::fs::read_to_string(
                out.join("CommonAttributes/Shared.xml"),
            )?);

            let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
            assert!(xml.contains("<Name>State</Name>"), "{xml}");
            assert_catalog_pairs(
                &xml,
                profile,
                &DescriptorContext::standalone(version.as_str()),
                TYPE,
                value,
            )?;
            for tag in [
                "xr:FillValue",
                "FillValue",
                "app:value",
                "xr:TypesFilterValue",
            ] {
                let expected =
                    format!(r#"<{tag} xsi:type="xr:DesignTimeRef">{TYPE}.{value}</{tag}>"#);
                assert!(xml.contains(&expected), "{xml}");
            }
        }
    }
    Ok(())
}

fn value_owner(profile: ProfileId, kind: Kind) -> Result<(String, Brace)> {
    named_value_owner(profile, kind, OTHER, "Targets", "Open")
}

fn named_value_owner(
    profile: ProfileId,
    kind: Kind,
    uuid: &str,
    name: &str,
    value: &str,
) -> Result<(String, Brace)> {
    let mut owner = object(kind, profile, uuid, name)?;
    if kind == Kind::Enum {
        let mut child = IrObject::new(Kind::EnumValue, LIVE);
        child.set(F_NAME, IrValue::Str(value.into()));
        if profile != ProfileId::V8_3_27 {
            child.set(
                ibcmd_format_schema::enum_object::F_ENUM_VALUE_COLOR,
                IrValue::Str("auto".into()),
            );
        }
        owner.children.push(child);
    }
    let tree = encode_db_object_row(
        &owner,
        db_wire_spec(kind).unwrap(),
        profile,
        DbWriteCompat::Modern8_3_27,
        &MapResolver::default(),
    )?;
    Ok((owner.generated_type("Ref").unwrap().type_id.clone(), tree))
}

fn predefined_body(version: InfobaseConfigSourceVersion, id: &str) -> Result<ConfigRow> {
    use ibcmd_metadata_model::metadata_model::{bodies_predefined, xml::parse_element_tree};
    let fixture = TestScratch::new("nested-predefined");
    let path = fixture.join("Targets.xml");
    let body_path = bodies_predefined::predefined_path(&path);
    std::fs::create_dir_all(body_path.parent().unwrap())?;
    let xml = format!(
        r#"<PredefinedData><Item id="70000000-0000-4000-8000-000000000004">
        <Name>Group</Name><IsFolder>true</IsFolder><ChildItems>
        <Item id="{id}"><Name>Open</Name></Item></ChildItems></Item></PredefinedData>"#
    );
    std::fs::write(body_path, xml)?;
    let owner =
        parse_element_tree(b"<Catalog><Properties><Name>Targets</Name></Properties></Catalog>")?;
    let body = bodies_predefined::predefined_row(
        "Catalog",
        &owner,
        &path,
        &DescriptorContext::standalone(version.as_str()),
    )?
    .unwrap();
    Ok(descriptor_row(format!("{OTHER}.1c"), &body))
}

fn constant(profile: ProfileId, type_id: &str) -> Result<ConfigRow> {
    flag_row(profile, Some(type_id))
}

fn flag_row(profile: ProfileId, reference_type: Option<&str>) -> Result<ConfigRow> {
    let mut flag = object(Kind::Constant, profile, CONSTANT, "Flag")?;
    flag.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse_row(br#"{"Pattern",{"N",10,0,0}}"#)?),
    );
    if let Some(type_id) = reference_type {
        flag.set(
            basic_feature::F_CHOICE_PARAMETERS,
            IrValue::ChoiceParameters(vec![ChoiceParameterIr {
                name: "Filter.State".into(),
                value: TypedValueIr::StoredDesignTimeRef {
                    type_id: type_id.into(),
                    value_id: GONE.into(),
                },
            }]),
        );
    }
    let tree = ibcmd_ir::brace_codec::encode_constant_row(&flag, profile, &MapResolver::default())?;
    Ok(descriptor_row(CONSTANT.into(), &tree))
}

fn assert_catalog_import(
    xml: &str,
    profile: ProfileId,
    kind: Kind,
    type_id: &str,
    value_id: &str,
) -> Result<()> {
    use ibcmd_metadata_model::metadata_model::index::GeneratedType;
    let mut context = DescriptorContext::standalone(profile.xml_version());
    let owner = if value_id == LIVE { "Items" } else { "Targets" };
    let name = format!("{}Ref.{owner}", kind.xml_name());
    context.index.generated_types.insert(
        name.clone(),
        GeneratedType {
            name,
            category: "Ref".into(),
            type_id: type_id.into(),
            value_id: NIL.into(),
        },
    );
    if value_id == LIVE {
        context
            .index
            .children
            .insert("Enum.Targets.EnumValue.Open".into(), LIVE.into());
    }
    assert_catalog_pairs(xml, profile, &context, type_id, value_id)
}

fn assert_catalog_pairs(
    xml: &str,
    profile: ProfileId,
    context: &DescriptorContext,
    type_id: &str,
    value_id: &str,
) -> Result<()> {
    let root = parse_element_tree(xml.as_bytes())?;
    let props = root
        .path(&["Catalog", "ChildObjects", "Attribute", "Properties"])
        .unwrap();
    let item = props.path(&["ChoiceParameters", "item"]).unwrap();
    assert_eq!(item.prefix, "app");
    assert_eq!(item.attr("name"), Some("Filter.State"));
    let choice = item.child("value").unwrap();
    assert_eq!(choice.prefix, "app");
    for value in [props.child("FillValue").unwrap(), choice] {
        assert_eq!(value.attr("type"), Some("xr:DesignTimeRef"));
        assert_eq!(value.text, format!("{type_id}.{value_id}"));
    }
    let bytes = compile_descriptor(
        "Catalog",
        Path::new("Catalogs/Items.xml"),
        xml.as_bytes(),
        context,
    )?;
    let stored = ibcmd_ir::db_object_codec::decode_db_object_row(
        &parse_row(&bytes)?,
        db_wire_spec(Kind::Catalog).unwrap(),
        profile,
        &MapResolver::default(),
    )?;
    let expected = TypedValueIr::StoredDesignTimeRef {
        type_id: type_id.into(),
        value_id: value_id.into(),
    };
    let attr = stored
        .children
        .iter()
        .find(|child| child.uuid == ATTRIBUTE)
        .unwrap();
    assert_eq!(
        attr.get(basic_feature::F_FILL_VALUE),
        Some(&IrValue::TypedValue(expected.clone()))
    );
    let Some(IrValue::ChoiceParameters(params)) = attr.get(basic_feature::F_CHOICE_PARAMETERS)
    else {
        panic!("missing ChoiceParameters")
    };
    assert_eq!(params[0].value, expected);
    let Some(IrValue::Characteristics(items)) = stored.get(basic_db_object::F_CHARACTERISTICS)
    else {
        panic!("missing characteristics")
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].types_filter_value, expected);
    Ok(())
}

#[test]
fn deleted_enum_and_nested_predefined_values_keep_both_ids() -> Result<()> {
    for (version, profile) in DIALECTS {
        for kind in [Kind::Enum, Kind::Catalog] {
            let (ty, tree) = value_owner(profile, kind)?;
            let mut rows = vec![
                configuration(
                    version,
                    &[
                        ("Catalog", "Items", CATALOG),
                        (kind.xml_name(), "Targets", OTHER),
                        ("Constant", "Flag", CONSTANT),
                    ],
                )?,
                descriptor_row(OTHER.into(), &tree),
                catalog(profile, &ty, GONE)?,
                constant(profile, &ty)?,
            ];
            if kind == Kind::Catalog {
                rows.push(predefined_body(version, LIVE)?);
            }
            let model = full_model(version, &rows)?;
            let live = if kind == Kind::Enum {
                "Enum.Targets.EnumValue.Open"
            } else {
                "Catalog.Targets.Open"
            };
            let render = |value, context: &ExportContext| {
                let row = catalog(profile, &ty, value)?;
                export_descriptor("Catalog", &raw_row_text(&row)?, context)
            };
            assert!(render(LIVE, &model.context)?.contains(&format!(">{live}</FillValue>")));
            let direct = render(GONE, &model.context)?;
            let out = TestScratch::new("deleted-value");
            dump_full_rows(&out, rows, version)?;
            let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
            for tag in [
                "xr:FillValue",
                "FillValue",
                "app:value",
                "v8:Value",
                "xr:TypesFilterValue",
            ] {
                let expected = format!(r#"<{tag} xsi:type="xr:DesignTimeRef">{ty}.{GONE}</{tag}>"#);
                assert!(xml.contains(&expected), "{xml}");
                assert!(direct.contains(&expected), "{direct}");
            }
            let flag = std::fs::read_to_string(out.join("Constants/Flag.xml"))?;
            assert!(
                flag.contains(&format!(">{ty}.{GONE}</app:value>")),
                "{flag}"
            );
            assert_catalog_import(&xml, profile, kind, &ty, GONE)?;
        }
    }
    Ok(())
}

#[test]
fn enum_list_requires_each_indexed_name_to_match_its_owner_and_value() -> Result<()> {
    for (version, profile) in DIALECTS {
        let (_, tree) = value_owner(profile, Kind::Enum)?;
        for (name, complete) in [
            ("Enum.States.EnumValue.Open", false),
            ("Enum.Targets.EnumValue.Ready", false),
            ("Enum.Targets.EnumValue.Open", true),
        ] {
            let (mut names, mut descriptor) =
                IndexedDescriptor::prepare("Enum", &tree, version.as_str()).unwrap();
            names.children = vec![(name.into(), LIVE.into())];
            let mut index = NameIndex::default();
            index.add(&names);
            assert_eq!(descriptor.finish_enum_values(&index), complete, "{name}");
        }
    }
    Ok(())
}

#[test]
fn overlay_and_full_names_resolve_the_same_copied_values() -> Result<()> {
    const COPY: &str = "80000000-0000-4000-8000-000000000008";
    let ext = extension::ExtensionContext::default().with_base_provider(Some(std::sync::Arc::new(
        || {
            Some(extension::ResolvedIndexes {
                type_index: BTreeMap::from([(TYPE.into(), "cfg:EnumRef.Base".into())]),
                object_refs: BTreeMap::from([(COMMON.into(), "Enum.Base.EnumValue.Blue".into())]),
                ..Default::default()
            })
        },
    )));
    const DEFINED: &str = "90000000-0000-4000-8000-000000000009";
    const STRING: &str = "90000000-0000-4000-8000-000000000010";
    for (version, profile) in DIALECTS {
        let xml = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{}">
            <DefinedType uuid="{DEFINED}"><InternalInfo>
            <xr:GeneratedType name="DefinedType.Label" category="DefinedType"><xr:TypeId>{STRING}</xr:TypeId><xr:ValueId>90000000-0000-4000-8000-000000000011</xr:ValueId></xr:GeneratedType>
            </InternalInfo><Properties><Name>Label</Name><Synonym/><Comment/><Type><v8:Type>xs:string</v8:Type></Type></Properties></DefinedType></MetaDataObject>"#,
            version.as_str()
        );
        let defined = compile_descriptor(
            "DefinedType",
            Path::new("DefinedTypes/Label.xml"),
            xml.as_bytes(),
            &DescriptorContext::standalone(version.as_str()),
        )?;
        let (first, targets) = value_owner(profile, Kind::Enum)?;
        let (second, states) = named_value_owner(profile, Kind::Enum, COPY, "States", "Ready")?;
        for (ty, value, expected, extension) in [
            (first.as_str(), LIVE, "Enum.Targets.EnumValue.Open", None),
            (second.as_str(), LIVE, "Enum.States.EnumValue.Ready", None),
            (TYPE, COMMON, "Enum.Base.EnumValue.Blue", Some(&ext)),
        ] {
            let rows = [
                configuration(
                    version,
                    &[
                        ("DefinedType", "Label", DEFINED),
                        ("Enum", "Targets", OTHER),
                        ("Enum", "States", COPY),
                        ("Catalog", "Items", CATALOG),
                    ],
                )?,
                descriptor_row(DEFINED.into(), &parse_row(&defined)?),
                descriptor_row(OTHER.into(), &targets),
                descriptor_row(COPY.into(), &states),
                catalog(profile, ty, value)?,
            ];
            let mut body = predefined_body(version, GONE)?;
            body.file_name = format!("{CATALOG}.1c");
            let bodies = [body];
            let (audit, inputs) = audit_for_model(&rows, true);
            let texts = &audit.rows;
            assert_eq!(texts.len(), rows.len());
            let refs = build_metadata_object_reference_indexes_with_inputs(texts, &inputs);
            let types = build_metadata_type_index_from_texts(texts);
            let owners = build_body_owner_source_index_from_texts(texts, &BTreeMap::new());
            let mut references = refs.references;
            references.extend(build_form_predefined_item_reference_index(
                &bodies,
                &owners,
                &types,
                &references,
            ));
            let plan = ModelPlan::from_inputs(&rows, texts, version, true, inputs);
            let light = ModelExport::for_overlay(
                plan,
                texts,
                &references,
                &refs.ordered_aliases,
                &types,
                extension,
            );
            let (_, inputs) = audit_for_model(&rows, true);
            let plan = ModelPlan::from_inputs(&rows, texts, version, true, inputs);
            let full = ModelExport::build(plan, &rows, texts, &bodies, None, None, extension)?;
            let (a, b) = (light.names(), full.names());
            assert_eq!(b.name(LIVE), Some("Enum.Targets.EnumValue.Open"));
            assert!(b.type_has_string(STRING));
            assert!(a.type_has_string(STRING));
            assert_eq!(a.sizes(), b.sizes());
            assert_eq!(a.name_pass_diagnostic(), b.name_pass_diagnostic());
            assert_eq!(a.raw_unresolved_refs(), b.raw_unresolved_refs());
            for (id, name) in b.name_entries() {
                assert_eq!(a.name(id), Some(name));
                assert_eq!(a.known_object(id), b.known_object(id));
                assert_eq!(a.absent_object(id), b.absent_object(id));
                assert_eq!(a.command_name(id), b.command_name(id));
            }
            for (id, name) in b.type_entries() {
                assert_eq!(a.type_name(id), Some(name));
                assert_eq!(a.type_has_string(id), b.type_has_string(id));
                assert_eq!(a.absent_type(id), b.absent_type(id));
            }
            assert_eq!(b.predefined_in("Catalog.Items", GONE), Some("Open"));
            for id in [GONE, "70000000-0000-4000-8000-000000000004", LIVE] {
                assert_eq!(a.predefined(id), b.predefined(id));
                for owner in ["Catalog.Items", "Enum.Targets", "Enum.States"] {
                    assert_eq!(a.predefined_in(owner, id), b.predefined_in(owner, id));
                }
            }
            for text in texts {
                let row = rows.iter().find(|r| r.file_name == text.file_name).unwrap();
                let stored = row.binary_bytes()?;
                let actual = light.export_row(text, &stored).transpose()?;
                let reference = full.export_row(text, &stored).transpose()?;
                if text.file_name == CATALOG {
                    let xml = std::str::from_utf8(&reference.as_ref().unwrap().xml)?;
                    assert!(xml.contains(&format!(">{expected}</FillValue>")), "{xml}");
                }
                assert_eq!(actual.map(|r| r.xml), reference.map(|r| r.xml));
            }
        }
    }
    Ok(())
}

#[test]
fn shared_enum_value_id_resolves_under_each_owner() -> Result<()> {
    const COPY: &str = "80000000-0000-4000-8000-000000000008";
    for (version, profile) in DIALECTS {
        let (first, targets) = value_owner(profile, Kind::Enum)?;
        let (second, states) = named_value_owner(profile, Kind::Enum, COPY, "States", "Ready")?;
        for (ty, expected) in [
            (&first, "Enum.Targets.EnumValue.Open"),
            (&second, "Enum.States.EnumValue.Ready"),
        ] {
            let rows = vec![
                configuration(
                    version,
                    &[
                        ("Enum", "Targets", OTHER),
                        ("Enum", "States", COPY),
                        ("Catalog", "Items", CATALOG),
                    ],
                )?,
                descriptor_row(OTHER.into(), &targets),
                descriptor_row(COPY.into(), &states),
                catalog(profile, ty, LIVE)?,
            ];
            let out = TestScratch::new("shared-enum-value");
            dump_full_rows(&out, rows, version)?;
            let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
            assert!(xml.contains(&format!(">{expected}</FillValue>")), "{xml}");
            assert!(!xml.contains(&format!("{ty}.{LIVE}")), "{xml}");
        }
    }
    Ok(())
}

#[test]
fn selected_constant_refuses_deleted_values_even_with_the_owner_present() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        for kind in [Kind::Enum, Kind::Catalog] {
            let (ty, tree) = value_owner(profile, kind)?;
            let mut rows = vec![
                configuration(
                    version,
                    &[
                        (kind.xml_name(), "Targets", OTHER),
                        ("Constant", "Flag", CONSTANT),
                    ],
                )?,
                descriptor_row(OTHER.into(), &tree),
                constant(profile, &ty)?,
            ];
            if kind == Kind::Catalog {
                rows.push(predefined_body(version, LIVE)?);
            }
            let out = TestScratch::new("selected-constant");
            let mut args = stream_args(&out.join("selected"), version)?;
            args.file_names.push(CONSTANT.into());
            let error = dump_config_with(&args, stream_hooks(snapshot(&rows)?)).unwrap_err();
            assert_wrong_owner(error, kind);
            assert!(!args.output_dir.join("Constants/Flag.xml").exists());
        }
    }
    Ok(())
}

fn assert_wrong_owner(error: anyhow::Error, kind: Kind) {
    let message = format!("{error:#}");
    let expected = format!(
        "design-time value {GONE} does not belong to {}.Targets",
        kind.xml_name()
    );
    assert!(message.contains(&expected), "{message}");
}

#[test]
fn unreadable_lists_cannot_prove_a_value_absent() -> Result<()> {
    for (version, profile) in DIALECTS {
        let refuse = |kind: Kind, ty: &str, tree: &Brace, body: Option<ConfigRow>| -> Result<()> {
            let mut rows = vec![
                configuration(
                    version,
                    &[
                        (kind.xml_name(), "Targets", OTHER),
                        ("Constant", "Flag", CONSTANT),
                    ],
                )?,
                descriptor_row(OTHER.into(), tree),
                constant(profile, ty)?,
            ];
            rows.extend(body);
            // Constants are checked before the body writer can reject a bad asset.
            let out = TestScratch::new("unreadable-values");
            let error = dump_full_rows(&out, rows, version)
                .err()
                .expect("unverified value list");
            let message = format!("{error:#}");
            assert!(
                message.contains("owner's value list is missing or was not read in full"),
                "{message}"
            );
            assert_wrong_owner(error, kind);
            assert!(!out.join("Constants/Flag.xml").exists());
            Ok(())
        };
        let (ty, tree) = value_owner(profile, Kind::Enum)?;
        // Keep the generated types and the header, lose just the value collection.
        let raw = ibcmd_metadata_model::metadata_model::brace::serialize_row(&tree);
        let text = String::from_utf8(raw)?;
        let class = ibcmd_format_schema::enum_object::ENUM_VALUES_COLLECTION_CLASS;
        assert!(text.contains(class));
        let broken = parse_row(text.replace(class, TYPE).as_bytes())?;
        refuse(Kind::Enum, &ty, &broken, None)?;

        let (ty, tree) = value_owner(profile, Kind::Catalog)?;
        for body in [
            Some(predefined_body(version, NIL)?),
            Some(descriptor_row(format!("{OTHER}.1c"), &parse_row(b"{0}")?)),
        ] {
            refuse(Kind::Catalog, &ty, &tree, body)?;
        }
    }
    Ok(())
}

#[test]
fn predefined_ids_are_local_to_their_owner() -> Result<()> {
    for (version, profile) in DIALECTS {
        for (kind, with_body) in [
            (Kind::Catalog, true),
            (Kind::Catalog, false),
            (Kind::Enum, false),
        ] {
            let (ty, tree) = value_owner(profile, kind)?;
            let mut body = predefined_body(version, GONE)?;
            body.file_name = format!("{CATALOG}.1c");
            let mut rows = vec![
                configuration(
                    version,
                    &[
                        ("Catalog", "Items", CATALOG),
                        (kind.xml_name(), "Targets", OTHER),
                    ],
                )?,
                descriptor_row(OTHER.into(), &tree),
                body,
                catalog(profile, &ty, GONE)?,
            ];
            if with_body {
                rows.push(predefined_body(version, LIVE)?);
            }
            let model = full_model(version, &rows)?;
            assert_eq!(
                model.names().predefined_in("Catalog.Items", GONE),
                Some("Open")
            );
            let out = TestScratch::new("owner-local-item");
            dump_full_rows(&out, rows, version)?;
            let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
            assert!(xml.contains(&format!(">{ty}.{GONE}</FillValue>")), "{xml}");
        }
    }
    Ok(())
}

#[test]
fn empty_catalog_keeps_pairs_that_match_objects_types_enum_values_or_rows() -> Result<()> {
    for (version, profile) in DIALECTS {
        let (enum_type, tree) = value_owner(profile, Kind::Enum)?;
        let items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        let ty = &items.generated_type("Ref").unwrap().type_id;
        for value in [OTHER, enum_type.as_str(), LIVE, GONE] {
            let mut rows = vec![
                configuration(
                    version,
                    &[("Catalog", "Items", CATALOG), ("Enum", "Targets", OTHER)],
                )?,
                descriptor_row(OTHER.into(), &tree),
                catalog(profile, ty, value)?,
            ];
            if value == GONE {
                rows.push(binary_row(GONE, vec![0xff; 4]));
            }
            let out = TestScratch::new("owner-local-value");
            dump_full_rows(&out, rows, version)?;
            let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
            assert!(xml.contains(&format!(">{ty}.{value}</FillValue>")), "{xml}");
            if value == LIVE {
                assert_catalog_import(&xml, profile, Kind::Catalog, ty, value)?;
            }
        }
    }
    Ok(())
}

#[test]
fn only_an_absent_inventory_entry_proves_an_empty_catalog() -> Result<()> {
    for (version, profile) in DIALECTS {
        let (ty, rows) = empty_catalog_rows(version, profile)?;
        // Simulate a listed body skipped by the fetch. The same descriptors
        // must refuse the pair until the inventory rules out the body.
        let (audit, inputs) = audit_for_model(&rows, true);
        let mut stored: BTreeSet<_> = rows.iter().map(|row| row.file_name.clone()).collect();
        stored.insert(format!("{OTHER}.1c"));
        let plan = ModelPlan::from_rows(&rows, &audit.rows, version, true, inputs, Some(&stored));
        let model = ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None)?;
        let flag = constant(profile, &ty)?;
        let error =
            export_descriptor("Constant", &raw_row_text(&flag)?, &model.context).unwrap_err();
        assert_wrong_owner(error, Kind::Catalog);

        let out = TestScratch::new("empty-catalog");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Constants/Flag.xml"))?;
        assert!(xml.contains(&format!(">{ty}.{GONE}</app:value>")), "{xml}");
    }
    Ok(())
}

#[test]
fn complete_enum_cannot_override_an_incomplete_name_pass() -> Result<()> {
    for (version, profile) in DIALECTS {
        let (ty, tree) = value_owner(profile, Kind::Enum)?;
        let rows = vec![
            configuration(
                version,
                &[
                    ("Enum", "Targets", OTHER),
                    ("Catalog", "Items", CATALOG),
                    ("Constant", "Flag", CONSTANT),
                ],
            )?,
            descriptor_row(OTHER.into(), &tree),
            constant(profile, &ty)?,
        ];
        let out = TestScratch::new("missing-unrelated-owner");
        let error = dump_full_rows(&out, rows, version)
            .err()
            .expect("incomplete name pass");
        let message = format!("{error:#}");
        let detail = format!("failed to decode 1 declared row, first Catalog {CATALOG}");
        assert!(message.contains(&detail), "{message}");
        assert_wrong_owner(error, Kind::Enum);
        assert!(!out.join("Constants/Flag.xml").exists());
    }
    Ok(())
}

#[test]
fn refusal_identifies_the_first_undecoded_declaration_and_count() -> Result<()> {
    for (version, profile) in DIALECTS {
        let rows = vec![
            configuration(
                version,
                &[
                    ("Catalog", "First", OTHER),
                    ("Catalog", "Second", CATALOG),
                    ("Subsystem", "Root", SUBSYSTEM),
                ],
            )?,
            subsystem(profile, &[GONE])?,
        ];
        let out = TestScratch::new("incomplete-name-pass");
        let error = dump_full_rows(&out, rows, version)
            .err()
            .expect("incomplete name pass");
        let message = format!("{error:#}");
        let detail = format!("failed to decode 2 declared rows, first Catalog {OTHER}");
        assert!(message.contains(&detail), "{message}");
        assert_missing_member(error, GONE);
    }
    Ok(())
}

#[test]
fn wrapped_separation_preserves_only_absent_parameters() -> Result<()> {
    for (version, profile) in DIALECTS {
        let mut shared = IrObject::new(Kind::CommonAttribute, COMMON);
        shared.set(F_NAME, IrValue::Str("Shared".into()));
        shared.set(
            basic_feature::F_TYPE,
            IrValue::TypePattern(parse_row(br#"{"Pattern",{"B"}}"#)?),
        );
        shared.set(
            common_attribute::F_DATA_SEPARATION_VALUE,
            IrValue::Ref(GONE.into()),
        );
        shared.set(
            common_attribute::F_CONDITIONAL_SEPARATION,
            IrValue::Ref(OTHER.into()),
        );
        let tree = encode_common_attribute_row(&shared, profile, &MapResolver::default())?;
        for declared in [false, true] {
            let mut members = vec![("CommonAttribute", "Shared", COMMON)];
            if declared {
                members.push(("SessionParameter", "Lost", GONE));
            }
            let rows = vec![
                configuration(version, &members)?,
                descriptor_row(COMMON.into(), &tree),
            ];
            let out = TestScratch::new("wrapped-separation");
            let result = dump_full_rows(&out, rows, version);
            if declared {
                assert_missing_member(result.err().expect("unreadable session parameter"), GONE);
                continue;
            }
            result?;
            let xml = std::fs::read_to_string(out.join("CommonAttributes/Shared.xml"))?;
            assert_rebuilt("CommonAttribute", &xml, version, |_, props| {
                assert_eq!(props.child_text("DataSeparationValue"), Some(GONE));
                assert_eq!(props.child_text("ConditionalSeparation"), Some(OTHER));
            })?;
        }
    }
    Ok(())
}

#[test]
fn common_attribute_content_clears_only_unbound_separation_on_import() -> Result<()> {
    for (version, profile) in DIALECTS {
        let mut context = ExportContext {
            names: NameIndex::default(),
            version: version.as_str().into(),
            compat: Compat(8, 3, 27),
        };
        context.names.insert_name(CATALOG, "Catalog.Items");
        let render = |separation, context: &ExportContext| {
            let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(&common(
                profile, separation,
            )?);
            export_descriptor("CommonAttribute", &bytes, context)
        };
        assert!(render("", &context).unwrap_err().to_string().contains(GONE));
        context
            .names
            .set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
        assert_common(&render("", &context)?);
        let xml = render(GONE, &context)?;
        let document = parse_element_tree(xml.as_bytes())?;
        let item = document
            .path(&["CommonAttribute", "Properties", "Content", "Item"])
            .unwrap();
        assert_eq!(item.child_text("ConditionalSeparation"), Some(GONE));
        let mut source = DescriptorContext::standalone(version.as_str());
        source
            .index
            .external_objects
            .insert("Catalog.Items".into(), CATALOG.into());
        source
            .index
            .objects_by_uuid
            .insert(OTHER.into(), "Constant.Enabled".into());
        source
            .index
            .children
            .insert("Catalog.Items.Attribute.State".into(), ATTRIBUTE.into());
        context.names.insert_name(OTHER, "Constant.Enabled");
        context
            .names
            .insert_name(ATTRIBUTE, "Catalog.Items.Attribute.State");
        for (id, expected) in [
            (GONE, ""),
            (OTHER, "Constant.Enabled"),
            (ATTRIBUTE, "Catalog.Items.Attribute.State"),
        ] {
            let input = xml.replace(GONE, id);
            let bytes = compile_descriptor(
                "CommonAttribute",
                Path::new("Shared.xml"),
                input.as_bytes(),
                &source,
            )?;
            let rebuilt = export_descriptor("CommonAttribute", &bytes, &context)?;
            if expected.is_empty() {
                assert_common(&rebuilt);
            } else {
                let document = parse_element_tree(rebuilt.as_bytes())?;
                let item = document
                    .path(&["CommonAttribute", "Properties", "Content", "Item"])
                    .unwrap();
                assert_eq!(item.child_text("ConditionalSeparation"), Some(expected));
            }
        }
        context.names.set_absent_targets(
            [TYPE.to_owned()].into(),
            NamePass::Complete(Default::default()),
        );
        assert_missing_member(render(TYPE, &context).unwrap_err(), TYPE);
        context.names.set_absent_targets(
            [GONE.to_owned()].into(),
            NamePass::Complete(Default::default()),
        );
        assert!(render("", &context).unwrap_err().to_string().contains(GONE));
    }
    Ok(())
}

#[test]
fn subsystem_refuses_declared_or_stored_but_unreadable_targets() -> Result<()> {
    for (version, profile) in DIALECTS {
        // Exercise both sources of evidence independently and together.
        for (declared, stored) in [(true, false), (false, true), (true, true)] {
            let mut members = vec![("Subsystem", "Root", SUBSYSTEM)];
            if declared {
                members.push(("Catalog", "Other", OTHER));
            }
            let mut rows = vec![
                configuration(version, &members)?,
                subsystem(profile, &[OTHER])?,
            ];
            if stored {
                rows.push(binary_row(OTHER, vec![0xff; 4]));
            }
            let out = TestScratch::new("unreadable-member");
            let result = dump_full_rows(&out, rows, version);
            let error = result.err().expect("unresolved subsystem reference");
            assert_missing_member(error, OTHER);
            assert!(!out.join("Subsystems/Root.xml").exists());
            assert!(!out.join("Configuration.xml").exists());
        }
    }
    Ok(())
}

fn assert_catalog_omitted(
    version: InfobaseConfigSourceVersion,
    table: &str,
    rows: Vec<ConfigRow>,
) -> Result<()> {
    let out = TestScratch::new("unresolved-catalog");
    let report = if table == "Config" {
        dump_full_rows(&out, rows, version)?
    } else {
        dump_table_rows_with_options(&out, table, rows, false, false, false, true, version)?
    };
    assert_catalog_diagnostic(&out, report);
    Ok(())
}

fn assert_catalog_diagnostic(out: &Path, report: DumpedTable) {
    assert!(!out.join("Catalogs/Items.xml").exists());
    let inventory = report.metadata_root_inventory;
    assert!(inventory.missing > 0);
    let entry = inventory
        .entries
        .iter()
        .find(|e| e.uuid == CATALOG)
        .unwrap();
    assert!(entry.emitted_path.is_none());
    let diagnostic = entry.diagnostic.as_ref().unwrap();
    assert_eq!(
        diagnostic.structural_signature,
        "metadata_model_export_failed"
    );
    assert_eq!(diagnostic.class, MetadataSourceFailureClass::Unknown);
}

#[test]
fn unreadable_catalog_hides_its_reference_type() -> Result<()> {
    for (version, profile) in DIALECTS {
        let other = object(Kind::Catalog, profile, OTHER, "Other")?;
        let type_id = &other.generated_type("Ref").unwrap().type_id;
        let tree = encode_db_object_row(
            &other,
            db_wire_spec(Kind::Catalog).unwrap(),
            profile,
            DbWriteCompat::Modern8_3_27,
            &MapResolver::default(),
        )?;
        let members = [("Catalog", "Items", CATALOG), ("Catalog", "Other", OTHER)];
        let rows = vec![
            configuration(version, &members)?,
            catalog(profile, type_id, NIL)?,
            descriptor_row(OTHER.into(), &tree),
        ];
        let out = TestScratch::new("known-catalog");
        dump_table_rows_with_options(&out, "ConfigSave", rows, false, false, false, true, version)?;
        let xml = std::fs::read_to_string(out.join("Catalogs/Items.xml"))?;
        assert!(
            xml.contains(">Catalog.Other.EmptyRef</xr:FillValue>"),
            "{xml}"
        );

        // The header still decodes when a generated type identity is lost.
        let text = String::from_utf8(ibcmd_metadata_model::metadata_model::brace::serialize_row(
            &tree,
        ))?;
        assert!(text.contains(type_id));
        let incomplete = text.replace(type_id, NIL);
        let rows = vec![
            configuration(version, &members)?,
            catalog(profile, type_id, NIL)?,
            binary_row(
                OTHER,
                ibcmd_module_blob::deflate_raw(incomplete.as_bytes())?,
            ),
        ];
        assert_catalog_omitted(version, "Config", rows)?;

        // Without even a header, the root also fails. Collect both row
        // diagnostics as the CF exporter does.
        for broken in [
            None,
            Some(vec![0xff; 4]),
            Some(ibcmd_module_blob::deflate_raw(&[0xff])?),
            Some(ibcmd_module_blob::deflate_raw(b"{0}")?),
        ] {
            let mut rows = vec![
                configuration(version, &members)?,
                catalog(profile, type_id, NIL)?,
            ];
            if let Some(bytes) = broken {
                rows.push(binary_row(OTHER, bytes));
            }
            let expected = format!("no name for the Catalog {OTHER}");
            let strict = TestScratch::new("unnamed-catalog-strict");
            let error = dump_full_rows(&strict, rows.clone(), version)
                .err()
                .context("expected Configuration.xml refusal")?;
            let message = format!("{error:#}");
            assert!(message.contains(&expected), "{message}");
            assert!(!strict.join("Configuration.xml").exists());

            let out = TestScratch::new("unnamed-catalog");
            let report = dump_full_rows_mode(&out, rows, version, true)?;
            let failure = report
                .failed_rows
                .iter()
                .find(|row| row.file_name == ROOT)
                .context("missing root failure in the CF report")?;
            assert!(failure.message.contains(&expected), "{}", failure.message);
            assert!(!out.join("Configuration.xml").exists());
            assert_catalog_diagnostic(&out, report);
        }
        // ConfigSave can contain just the changed descriptor without a root.
        assert_catalog_omitted(version, "ConfigSave", vec![catalog(profile, type_id, NIL)?])?;
    }
    Ok(())
}

#[test]
fn known_manager_is_not_an_absent_reference_type() -> Result<()> {
    for (version, profile) in DIALECTS {
        let items = object(Kind::Catalog, profile, CATALOG, "Items")?;
        let manager = &items.generated_type("Manager").unwrap().type_id;
        let rows = vec![
            configuration(version, &[("Catalog", "Items", CATALOG)])?,
            catalog(profile, manager, NIL)?,
        ];
        let model = full_model(version, &rows)?;
        assert_eq!(
            model.names().type_name(manager),
            Some("CatalogManager.Items")
        );
        assert_unknown_type(&rows, &model)?;
        assert_catalog_omitted(version, "Config", rows)?;
    }
    Ok(())
}

fn asset_row(owner: &str, suffix: &str, text: &str) -> Result<ConfigRow> {
    Ok(binary_row(
        &format!("{owner}.{suffix}"),
        ibcmd_module_blob::deflate_raw(text.as_bytes())?,
    ))
}

const MODERN_FORM_BODY: &str = r#"{4,{59,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},1,0,1,1,1,0,1,0,{0,1,0},{0},1,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"Bar",{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,{1,0,1,0},0,1,0,0,0,3,3,0},0,"","",0,1,"",0,0,0,0,0,0,3,3,0,1,0,100,1,1,0,0,0,{59,0},1,{1,0},{4,0,{0},"",-1,-1,1,0,""},0,0,3,0,2,4,0,0,2,0},"",{4,0,0,0},{0,0},{0,0},{0,0},{0,0},0,0}"#;

fn dump_form_archive(
    out: &Path,
    rows: Vec<ConfigRow>,
    version: InfobaseConfigSourceVersion,
) -> Result<DumpedTable> {
    dump_table_rows_with_options_mode(
        out,
        false,
        "Config",
        rows,
        false,
        false,
        true,
        true,
        version,
        RootMetadataInventoryScope::Full,
        SourceAssetCompletenessScope::Full,
        false,
        false,
        true,
        SourceOrigin::FullCf,
    )
}

#[test]
fn only_unclaimed_modern_form_bodies_are_skipped_in_a_full_222_archive() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    let id = format!("{GONE}.0");
    let version = InfobaseConfigSourceVersion::V2_22;
    let out = TestScratch::new("detached-body");
    let mut rows = vec![
        configuration(version, &[])?,
        asset_row(GONE, "0", MODERN_FORM_BODY)?,
    ];
    rows.extend(service_rows(version, &[ROOT, &id])?);
    let stored = snapshot(&rows)?;
    let dumped = dump_form_archive(&out, rows, version)?;
    assert!(dumped.failed_rows.is_empty(), "{:?}", dumped.failed_rows);
    let row = dumped.rows.iter().find(|row| row.file_name == id).unwrap();
    assert_eq!(row.warning, Some(ORPHAN_DESCRIPTOR));
    assert_eq!(
        row.omission_identity.as_deref(),
        Some("kind=Form name=detached form body")
    );
    let index = std::fs::read_to_string(out.join("ConfigDumpInfo.xml"))?;
    assert!(index.contains(ROOT));
    assert!(!index.contains(GONE));

    let mut args = stream_args(&out.join("streamed"), version)?;
    args.extract_module_text = true;
    let report = dump_config_with(&args, stream_hooks(stored))?;
    let warning = format!(
        "{ORPHAN_DESCRIPTOR}: no source file written [id={id} kind=Form name=detached form body]"
    );
    assert!(report.warnings.contains(&warning), "{:?}", report.warnings);
    let index = std::fs::read_to_string(args.output_dir.join("ConfigDumpInfo.xml"))?;
    assert!(index.contains(ROOT));
    assert!(!index.contains(GONE));
    Ok(())
}

#[test]
fn unproven_form_bodies_keep_their_inventory_errors() -> Result<()> {
    let modern = InfobaseConfigSourceVersion::V2_22;
    let id = format!("{GONE}.0");
    let unknown = format!("ConfigDumpInfo entry {id} has unknown metadata owner {GONE}");
    for (version, payload, companion, listed) in [
        (modern, r#"{4,{59,0},"",{0}}"#, false, true),
        (
            InfobaseConfigSourceVersion::V2_21,
            MODERN_FORM_BODY,
            false,
            true,
        ),
        (modern, MODERN_FORM_BODY, true, true),
        (modern, MODERN_FORM_BODY, false, false),
    ] {
        let out = TestScratch::new("unproven-body");
        let mut rows = vec![configuration(version, &[])?, asset_row(GONE, "0", payload)?];
        let second = format!("{GONE}.1");
        let mut names = vec![ROOT];
        if listed {
            names.push(&id);
        }
        if companion {
            names.push(&second);
            rows.push(asset_row(GONE, "1", "{0}")?);
        }
        rows.extend(service_rows(version, &names)?);
        let dumped = dump_form_archive(&out, rows, version)?;
        let row = dumped.rows.iter().find(|row| row.file_name == id).unwrap();
        assert_ne!(row.warning, Some(ORPHAN_DESCRIPTOR));
        let [failure] = dumped.failed_rows.as_slice() else {
            panic!(
                "expected one inventory failure, got {:?}",
                dumped.failed_rows
            );
        };
        assert_eq!(failure.file_name, "versions");
        let expected = if listed {
            unknown.clone()
        } else {
            format!("inventory mismatch: missing versions [{id}]")
        };
        assert!(failure.message.contains(&expected), "{}", failure.message);
        assert!(!out.join("ConfigDumpInfo.xml").exists());
    }
    Ok(())
}

// Isolate the ownership decision from errors that rendering an incomplete
// descriptor tree could produce. The same inventory has one unclaimed body.
fn assert_declared_bodies(mut rows: Vec<ConfigRow>, declarations: &[(&str, &str)]) -> Result<()> {
    let version = InfobaseConfigSourceVersion::V2_22;
    for id in declarations.iter().map(|&(id, _)| id).chain([GONE]) {
        rows.push(asset_row(id, "0", MODERN_FORM_BODY)?);
    }
    let names = rows.iter().map(|row| row.file_name.clone()).collect();
    let (audit, inputs) = audit_for_model(&rows, true);
    let plan = ModelPlan::from_rows(&rows, &audit.rows, version, true, inputs, Some(&names));
    plan.verify_ownership(&audit.rows)?;
    for &(id, kind) in declarations {
        assert_eq!(plan.kind_of(id), Some(kind), "{id}");
    }
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    let candidates = orphans.detached_form_candidates(&plan, &audit.rows, &names, |_, _| false);
    let id = format!("{GONE}.0");
    assert_eq!(candidates, BTreeMap::from([(id.as_str(), GONE)]));
    Ok(())
}

fn declare_form(tree: &mut Brace, class: &str, id: &str) {
    let collection = tree
        .as_list_mut()
        .unwrap()
        .iter_mut()
        .find(|node| {
            node.as_list()
                .and_then(|list| list.first())
                .and_then(Brace::as_atom)
                == Some(class)
        })
        .expect("missing form collection");
    *collection = Brace::List(vec![Brace::uuid(class), Brace::num(1), Brace::uuid(id)]);
}

#[test]
fn root_and_nested_form_declarations_protect_bodies_without_descriptors() -> Result<()> {
    let (version, profile) = DIALECTS[2];
    let root = configuration(
        version,
        &[
            ("CommonForm", "Panel", COMMON),
            ("Catalog", "Items", CATALOG),
        ],
    )?;
    let catalog = object(Kind::Catalog, profile, CATALOG, "Items")?;
    let mut tree = parse_row(&raw_row_text(&catalog_row(profile, &catalog)?)?)?;
    declare_form(
        &mut tree,
        ibcmd_format_schema::basic_form::CATALOG_FORM_CLASS,
        LIVE,
    );
    assert_declared_bodies(
        vec![root, descriptor_row(CATALOG.into(), &tree)],
        &[(COMMON, "CommonForm"), (LIVE, "Form")],
    )
}

#[test]
fn external_table_cube_and_dimension_form_declarations_protect_their_bodies() -> Result<()> {
    use ibcmd_schema::external_data_source_children as eds;
    let version = InfobaseConfigSourceVersion::V2_22;
    let root = parse_row(include_bytes!(
        "../../../../../tests/fixtures/eds-matrix/root.txt"
    ))?;
    let source = object_names("ExternalDataSource", &root)?;
    let mut rows = vec![
        configuration(
            version,
            &[(
                "ExternalDataSource",
                source.full_name.split_once('.').unwrap().1,
                &source.uuid,
            )],
        )?,
        descriptor_row(source.uuid, &root),
    ];
    for (class, id, bytes) in [
        (
            eds::TABLE_FORMS_COLLECTION,
            ATTRIBUTE,
            include_bytes!("../../../../../tests/fixtures/eds-matrix/table.txt").as_slice(),
        ),
        (
            eds::CUBE_FORMS_COLLECTION,
            OTHER,
            include_bytes!("../../../../../tests/fixtures/eds-matrix/cube.txt").as_slice(),
        ),
        (
            eds::DIMENSION_TABLE_FORMS_COLLECTION,
            LIVE,
            include_bytes!("../../../../../tests/fixtures/eds-matrix/dimension.txt").as_slice(),
        ),
    ] {
        let mut tree = parse_row(bytes)?;
        declare_form(&mut tree, class, id);
        let (owner, _) =
            ibcmd_metadata_model::metadata_model::export::names::own_header(&tree).unwrap();
        rows.push(descriptor_row(owner, &tree));
    }
    assert_declared_bodies(
        rows,
        &[(ATTRIBUTE, "Form"), (OTHER, "Form"), (LIVE, "Form")],
    )
}

#[test]
fn unreadable_owner_blocks_detached_body_classification() -> Result<()> {
    let version = InfobaseConfigSourceVersion::V2_22;
    let rows = vec![
        configuration(version, &[("Catalog", "Items", CATALOG)])?,
        binary_row(CATALOG, vec![0xff]),
        asset_row(GONE, "0", MODERN_FORM_BODY)?,
    ];
    let names = rows.iter().map(|row| row.file_name.clone()).collect();
    let (audit, inputs) = audit_for_model(&rows, true);
    let plan = ModelPlan::from_rows(&rows, &audit.rows, version, true, inputs, Some(&names));
    let error = plan.verify_ownership(&audit.rows).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("missing or unreadable owner {CATALOG}")
    );
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    assert!(
        orphans
            .detached_form_candidates(&plan, &audit.rows, &names, |_, _| false)
            .is_empty()
    );
    Ok(())
}

// The stored row proves the target exists but supplies no name. Both
// exporters must reject the asset before publishing even Configuration.xml.
fn assert_asset_refusal(
    mut rows: Vec<ConfigRow>,
    version: InfobaseConfigSourceVersion,
    path: &str,
) -> Result<()> {
    rows.push(binary_row(GONE, vec![0xff; 4]));
    let out = TestScratch::new("asset-refusal");
    let error = dump_full_rows(&out, rows.clone(), version)
        .err()
        .expect("unnamed asset target");
    let message = format!("{error:#}");
    assert!(message.contains(path), "{message}");
    assert_eq!(count_output_files(&out)?, 0);

    let names = rows
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<Vec<_>>();
    let mut stored = snapshot(&rows)?;
    stored.extend(snapshot(&service_rows(version, &names)?)?);
    let previous = out.join("previous.xml");
    std::fs::write(&previous, b"<previous/>")?;
    let mut args = stream_args(&out, version)?;
    args.overwrite = true;
    let error = dump_config_with(&args, stream_hooks(stored)).unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains(path), "{message}");
    assert_eq!(std::fs::read(previous)?, b"<previous/>");
    assert_eq!(count_output_files(&out)?, 1);
    Ok(())
}

#[test]
fn interface_and_home_page_resolve_only_listed_descriptors() -> Result<()> {
    use ibcmd_ir::brace_codec::{encode_common_command_row, encode_role_row};
    use ibcmd_metadata_model::metadata_model::brace::serialize;

    let _engine = ibcmd_cancel::engine();
    let (version, profile) = DIALECTS[0];
    let resolver = MapResolver::default();
    let mut command = object(Kind::CommonCommand, profile, COMMON, "Launch")?;
    command.set(
        ibcmd_format_schema::common_command::F_GROUP,
        IrValue::Ref(String::new()),
    );
    let command = encode_common_command_row(&command, profile, &resolver)?;
    let role = encode_role_row(
        &object(Kind::Role, profile, OTHER, "User")?,
        profile,
        &resolver,
    )?;
    let visibility = format!(r#"{{0,{{0,{{"B",1}},1,{OTHER},{{"B",0}}}}}}"#);
    let interface = format!("{{7,1,1,{{0,{COMMON}}},{visibility},0,0,1,1,{ATTRIBUTE},0,0}}");
    let home = format!("{{1,2,1,{{0,{{0,{GONE}}},10,{visibility}}},0,2}}");
    for listed in [true, false] {
        let mut members = vec![("Subsystem", "Root", SUBSYSTEM)];
        if listed {
            members.extend([
                ("CommonCommand", "Launch", COMMON),
                ("Role", "User", OTHER),
                ("Subsystem", "Sales", ATTRIBUTE),
            ]);
        }
        let tree = configuration_tree(version, version, &members, "", false)?;
        let owner = parse_configuration_header_uuid(&serialize(&tree))
            .context("missing configuration interface owner")?;
        let rows = vec![
            descriptor_row(ROOT.into(), &tree),
            subsystem(profile, &[])?,
            other_subsystem(profile, "Sales")?,
            descriptor_row(COMMON.into(), &command),
            descriptor_row(OTHER.into(), &role),
            asset_row(&owner, "a", &interface)?,
            asset_row(&owner, "8", &home)?,
        ];
        let out = TestScratch::new("interface-roster");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Ext/CommandInterface.xml"))?;
        let page = std::fs::read_to_string(out.join("Ext/HomePageWorkArea.xml"))?;
        let command_name = if listed {
            "CommonCommand.Launch".to_owned()
        } else {
            format!("0:{COMMON}")
        };
        let subsystem_name = if listed { "Subsystem.Sales" } else { ATTRIBUTE };
        let role_name = if listed { "Role.User" } else { OTHER };
        assert!(
            xml.contains(&format!(r#"<Command name="{command_name}">"#)),
            "{xml}"
        );
        assert!(
            xml.contains(&format!("<Subsystem>{subsystem_name}</Subsystem>")),
            "{xml}"
        );
        for document in [xml, page] {
            assert!(
                document.contains(&format!(r#"<xr:Value name="{role_name}">false</xr:Value>"#)),
                "{document}"
            );
        }
    }
    Ok(())
}

#[test]
fn interface_visibility_and_placement_preserve_absent_command_ids() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    use ibcmd_metadata_blob::pack_command_interface_blob_from_xml_base_free as pack;
    use ibcmd_metadata_model::metadata_model::brace::serialize;
    let group = "1af6d528-0b86-4fba-ab95-bd7475db03ba";
    let body = format!(
        r#"{{7,1,1,{{0,{GONE}}},{{0,{{0,{{"B",1}},0}}}},1,1,{{0,{OTHER}}},{group},1,0,0,0,0}}"#
    );
    for (version, profile) in DIALECTS {
        let members = [("Subsystem", "Root", SUBSYSTEM)];
        let tree = configuration_tree(version, version, &members, "", false)?;
        let owner = parse_configuration_header_uuid(&serialize(&tree))
            .context("missing configuration interface owner")?;
        let mut rows = vec![
            descriptor_row(ROOT.into(), &tree),
            subsystem(profile, &[])?,
            asset_row(SUBSYSTEM, "1", &body)?,
        ];
        assert_asset_refusal(rows.clone(), version, "CommandInterface.xml")?;
        rows.push(asset_row(&owner, "9", &body)?);
        let out = TestScratch::new("interface-commands");
        dump_full_rows(&out, rows, version)?;
        let xml = std::fs::read_to_string(out.join("Subsystems/Root/Ext/CommandInterface.xml"))?;
        let main = std::fs::read_to_string(out.join("Ext/MainSectionCommandInterface.xml"))?;
        let blob = pack(xml.as_bytes())?.blob;
        let parsed =
            parse_command_interface_blob(&blob, &BTreeMap::new(), &BTreeMap::new()).unwrap();
        for document in [&xml, &main, &format_command_interface_xml(&parsed)] {
            let root = parse_element_tree(document.as_bytes())?;
            for (section, id) in [("CommandsVisibility", GONE), ("CommandsPlacement", OTHER)] {
                assert_eq!(
                    root.path(&[section, "Command"])
                        .unwrap()
                        .attr("name")
                        .unwrap(),
                    format!("0:{id}")
                );
            }
        }
        assert!(pack(xml.replace(&format!("0:{GONE}"), GONE).as_bytes()).is_err());
        let incomplete = full_model(
            version,
            &[configuration(version, &[("CommonCommand", "Lost", GONE)])?],
        )?;
        for id in [OTHER, NIL] {
            let field = format!("{{0,{id}}}");
            assert_eq!(
                parse_command_interface_command_name_field(
                    &field,
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                    Some(incomplete.names()),
                ),
                Some(format!("0:{id}"))
            );
        }
        assert!(
            parse_command_interface_blob_with_subsystem_refs(
                &blob,
                &BTreeMap::new(),
                &BTreeMap::new(),
                &BTreeMap::new(),
                Some(incomplete.names())
            )
            .is_none()
        );
    }
    Ok(())
}

#[test]
fn external_source_commands_keep_the_owner_chain_in_interfaces_and_rights() -> Result<()> {
    use ibcmd_ir::db_object_codec::encode_owned_command_item;
    use ibcmd_metadata_model::metadata_model::external_data_source_children as eds;

    let root = parse_row(include_bytes!(
        "../../../../../tests/fixtures/eds-matrix/root.txt"
    ))?;
    let source = object_names("ExternalDataSource", &root)?;
    for (version, profile) in DIALECTS {
        let mut rows = vec![
            configuration(
                version,
                &[(
                    "ExternalDataSource",
                    source.full_name.split_once('.').unwrap().1,
                    &source.uuid,
                )],
            )?,
            descriptor_row(source.uuid.clone(), &root),
        ];
        let mut commands = Vec::new();
        let mut hidden = Vec::new();
        for (kind, id, bytes) in [
            (
                Kind::ExternalDataSourceTable,
                ATTRIBUTE,
                include_bytes!("../../../../../tests/fixtures/eds-matrix/table.txt").as_slice(),
            ),
            (
                Kind::ExternalDataSourceCube,
                OTHER,
                include_bytes!("../../../../../tests/fixtures/eds-matrix/cube.txt").as_slice(),
            ),
            (
                Kind::ExternalDataSourceCubeDimensionTable,
                LIVE,
                include_bytes!("../../../../../tests/fixtures/eds-matrix/dimension.txt").as_slice(),
            ),
        ] {
            let mut tree = parse_row(bytes)?;
            if kind == Kind::ExternalDataSourceCubeDimensionTable {
                hidden.extend(eds::dimension_table_builtin_field_ids_from_row(&tree)?);
            }
            let spec = db_wire_spec(kind).unwrap();
            let (class, command_kind, wrapper) = spec
                .collections
                .iter()
                .find_map(|entry| match entry.kind {
                    basic_db_object::DbCollectionKind::Commands {
                        kind,
                        owner_wrapper,
                    } => Some((entry.class_uuid, kind, owner_wrapper)),
                    _ => None,
                })
                .unwrap();
            let mut command = object(command_kind, profile, id, "Run")?;
            command.set(
                ibcmd_format_schema::common_command::F_GROUP,
                IrValue::Ref(String::new()),
            );
            let item =
                encode_owned_command_item(&command, wrapper, profile, &MapResolver::default())?;
            let collection = tree
                .as_list_mut()
                .unwrap()
                .iter_mut()
                .find(|node| {
                    node.as_list()
                        .and_then(|list| list.first())
                        .and_then(Brace::as_atom)
                        == Some(class)
                })
                .unwrap();
            *collection = Brace::List(vec![Brace::uuid(class), Brace::num(1), item]);
            let (owner, _) =
                ibcmd_metadata_model::metadata_model::export::names::own_header(&tree).unwrap();
            commands.push((id, owner.clone()));
            rows.push(descriptor_row(owner, &tree));
        }
        let model = full_model(version, &rows)?;
        let names = model.names();
        assert_eq!(names.absent_object(GONE), Some(true));
        assert_eq!(names.command_name(&source.uuid), None);
        for id in hidden {
            assert_eq!(names.absent_object(&id), Some(false));
        }
        let empty = BTreeMap::new();
        for (id, owner) in commands {
            let expected = format!("{}.Command.Run", names.name(&owner).unwrap());
            assert_eq!(names.name(id), Some(expected.as_str()));
            assert_eq!(names.command_name(id), Some(expected.as_str()));
            assert_eq!(names.absent_object(id), Some(false));
            let body = format!(r#"{{7,1,1,{{0,{id}}},{{0,{{0,{{"B",1}},0}}}},0,0,0,0,0}}"#);
            let interface = parse_command_interface_blob_with_subsystem_refs(
                &ibcmd_module_blob::deflate_raw(body.as_bytes())?,
                &empty,
                &BTreeMap::new(),
                &BTreeMap::new(),
                Some(names),
            )
            .unwrap();
            let xml = format_command_interface_xml(&interface);
            let interface = parse_element_tree(xml.as_bytes())?;
            assert_eq!(
                interface
                    .path(&["CommandsVisibility", "Command"])
                    .unwrap()
                    .attr("name"),
                Some(expected.as_str())
            );
            let body = format!(
                "{{10,{{1,{{{{1,{id},0,0}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}}},{{0}},0,0,0,4294967295}}"
            );
            let rights = parse_role_rights_for_export(
                &ibcmd_module_blob::deflate_raw(body.as_bytes())?,
                &empty,
                &empty,
                &mut AssetReferences::new(Some(names)),
            )
            .unwrap();
            let xml = format_role_rights_xml(&rights);
            let rights = parse_element_tree(xml.as_bytes())?;
            assert_eq!(
                rights.child("object").unwrap().child_text("name"),
                Some(expected.as_str())
            );
        }
    }
    Ok(())
}

#[test]
fn style_omits_only_absent_keys_and_detaches_colors_when_the_default_is_gone() -> Result<()> {
    use ibcmd_format_schema::style_item;
    use ibcmd_ir::brace_codec::{encode_style_item_row, encode_style_row};
    use ibcmd_ir::ir::{ColorIr, StyleValueIr};
    use ibcmd_metadata_blob::{
        pack_style_body_blob_from_xml as pack, pack_style_body_blob_from_xml_with_base as patch,
    };
    let resolver = MapResolver::default();
    for (version, profile) in DIALECTS {
        let members = [("Style", "Main", OTHER), ("StyleItem", "Tint", LIVE)];
        let style = encode_style_row(
            &object(Kind::Style, profile, OTHER, "Main")?,
            profile,
            &resolver,
        )?;
        let mut item = object(Kind::StyleItem, profile, LIVE, "Tint")?;
        item.set(style_item::F_TYPE, IrValue::Enum(Some("Color".into())));
        item.set(
            style_item::F_VALUE,
            IrValue::StyleValue(StyleValueIr::Color(ColorIr::Rgb { r: 1, g: 2, b: 3 })),
        );
        let item = encode_style_item_row(&item, profile, &resolver)?;
        for (default, target) in [(false, GONE), (true, LIVE), (false, LIVE)] {
            let properties = if default {
                format!("<DefaultStyle>{TYPE}</DefaultStyle>")
            } else {
                String::new()
            };
            let body = format!(
                "{{1,2,{{{{0,{COMMON}}},0,{{3,0,{{16119285}}}}}},{{{{-1}},0,{{3,3,{{0,{target}}}}}}}}}"
            );
            let rows = vec![
                configuration_with_properties(version, &members, &properties)?,
                descriptor_row(OTHER.into(), &style),
                descriptor_row(LIVE.into(), &item),
                asset_row(OTHER, "0", &body)?,
            ];
            let mut model = full_model(version, &rows)?;
            let audit = build_metadata_text_rows_audited(&rows);
            let texts = audit
                .rows
                .iter()
                .map(|row| (row.file_name.as_str(), row))
                .collect();
            model.prepare_configuration(&BTreeSet::from([ROOT.to_owned()]), &rows, &texts)?;
            assert_eq!(model.absent_default_style(), default);
            let out = TestScratch::new("style-references");
            dump_full_rows(&out, rows, version)?;
            let xml = std::fs::read_to_string(out.join("Styles/Main/Ext/Style.xml"))?;
            let check = |xml: &str, color: &str| -> Result<()> {
                let root = parse_element_tree(xml.as_bytes())?;
                assert_eq!(root.children.len(), 1);
                let item = root.child("Item").unwrap();
                assert_eq!(item.attr("name"), Some("FormBackColor"));
                assert_eq!(item.child_text("Color"), Some(color));
                Ok(())
            };
            if !default && target == LIVE {
                check(&xml, "style:Tint")?;
                continue;
            }
            let raw = format!("0:{target}");
            check(&xml, &raw)?;
            if default {
                let root = std::fs::read_to_string(out.join("Configuration.xml"))?;
                assert!(root.contains(&format!("<DefaultStyle>{TYPE}</DefaultStyle>")));
            }
            let packed = pack(xml.as_bytes(), None)?;
            let refs = BTreeMap::from([(LIVE.to_owned(), "StyleItem.Tint".to_owned())]);
            let render = |blob: &[u8]| {
                extract_style_body_with_model(blob, &refs, &BTreeMap::new(), version, Some(&model))
            };
            check(&render(&packed.blob)?, &raw)?;
            if version != InfobaseConfigSourceVersion::V2_20 {
                let changed = xml.replace(&raw, &format!("0:{SUBSYSTEM}"));
                let patched = patch(&packed.blob, changed.as_bytes(), None)?;
                check(&render(&patched.blob)?, &format!("0:{SUBSYSTEM}"))?;
            }
            assert!(pack(xml.replace(&raw, target).as_bytes(), None).is_err());
        }
        let incomplete = full_model(
            version,
            &[configuration(version, &[("StyleItem", "Lost", GONE)])?],
        )?;
        for body in [
            format!("{{1,1,{{{{0,{GONE}}},0,{{3,0,{{1}}}}}}}}"),
            format!("{{1,1,{{{{-1}},0,{{3,3,{{0,{GONE}}}}}}}}}"),
        ] {
            let blob = ibcmd_module_blob::deflate_raw(body.as_bytes())?;
            assert!(
                extract_style_body_with_model(
                    &blob,
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                    version,
                    Some(&incomplete)
                )
                .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn partial_asset_inventory_keeps_declarations_rows_and_inline_children() -> Result<()> {
    let assets = BTreeSet::from([format!("{COMMON}.0")]);
    for (version, profile) in DIALECTS {
        let rows = [
            configuration(
                version,
                &[("Catalog", "Items", CATALOG), ("Role", "Missing", LIVE)],
            )?,
            catalog(profile, TYPE, GONE)?,
            binary_row(OTHER, vec![0xff]),
        ];
        let files = rows.iter().map(|row| row.file_name.clone()).collect();
        let (audit, _) = audit_for_model(&rows, false);
        let names = asset_names(None, &files, &audit.rows, None, &assets);
        let mut refs = AssetReferences::new(Some(&names));
        for id in [LIVE, OTHER, ATTRIBUTE] {
            assert!(!refs.omit(id), "{id}");
        }
        assert!(refs.omit(GONE));
        assert!(refs.warning(Path::new("Rights.xml")).is_none());
    }
    Ok(())
}

#[test]
fn rights_and_exchange_content_refuse_unreadable_targets() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    use ibcmd_ir::brace_codec::encode_role_row;
    let resolver = MapResolver::default();
    let grant = |id, marker| {
        format!("{{{{1,{id},0,{marker}}},{{0,aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}")
    };
    let rights = format!(
        "{{10,{{2,{},{}}},{{0}},0,1,0,4294967295}}",
        grant(GONE, 0),
        grant(ATTRIBUTE, 1)
    );
    let content = format!("{{2,1,{GONE},0,0}}");
    for (version, profile) in DIALECTS {
        let mut plan = object(Kind::ExchangePlan, profile, OTHER, "Sync")?;
        plan.this_node = Some(LIVE.into());
        let plan = encode_db_object_row(
            &plan,
            db_wire_spec(Kind::ExchangePlan).unwrap(),
            profile,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )?;
        let role = encode_role_row(
            &object(Kind::Role, profile, COMMON, "User")?,
            profile,
            &resolver,
        )?;
        let mut rows = vec![
            configuration(
                version,
                &[("Role", "User", COMMON), ("ExchangePlan", "Sync", OTHER)],
            )?,
            descriptor_row(OTHER.into(), &plan),
            descriptor_row(COMMON.into(), &role),
        ];
        let grants = asset_row(COMMON, "0", &rights)?;
        let entries = asset_row(OTHER, "1", &content)?;
        for (asset, path) in [(&grants, "Rights.xml"), (&entries, "Content.xml")] {
            let mut single = rows.clone();
            single.push(asset.clone());
            assert_asset_refusal(single, version, path)?;
        }
        rows.extend([grants, entries]);
        let selected_out = TestScratch::new("selected-role");
        let mut selected = stream_args(&selected_out.join("export"), version)?;
        selected
            .file_names
            .extend([COMMON.into(), format!("{COMMON}.0")]);
        dump_config_with(&selected, stream_hooks(snapshot(&rows)?))?;
        let xml = std::fs::read(selected.output_dir.join("Roles/User/Ext/Rights.xml"))?;
        assert!(parse_element_tree(&xml)?.child("object").is_none());
        let out = TestScratch::new("absent-content");
        dump_full_rows(&out, rows, version)?;
        for (path, root_name, child) in [
            ("Roles/User/Ext/Rights.xml", "Rights", "object"),
            (
                "ExchangePlans/Sync/Ext/Content.xml",
                "ExchangePlanContent",
                "Item",
            ),
        ] {
            let xml = std::fs::read(out.join(path))?;
            let root = parse_element_tree(&xml)?;
            assert_eq!(root.name, root_name);
            assert!(root.child(child).is_none());
        }
        let incomplete = full_model(
            version,
            &[configuration(
                version,
                &[("Catalog", "Lost", LIVE), ("Role", "Missing", GONE)],
            )?],
        )?;
        let unrelated = full_model(
            version,
            &[configuration(version, &[("Catalog", "Lost", LIVE)])?],
        )?;
        let stored = full_model(
            version,
            &[configuration(version, &[])?, binary_row(GONE, vec![0xff])],
        )?;
        let empty = BTreeMap::new();
        let rights = ibcmd_module_blob::deflate_raw(rights.as_bytes())?;
        let content = ibcmd_module_blob::deflate_raw(content.as_bytes())?;
        for names in [None, Some(unrelated.names())] {
            let mut grants = AssetReferences::new(names);
            let parsed =
                parse_role_rights_for_export(&rights, &empty, &empty, &mut grants).unwrap();
            assert!(parsed.objects.is_empty());
            let mut entries = AssetReferences::new(names);
            let parsed = parse_exchange_plan_content_blob(
                &content,
                &empty,
                &empty,
                &BTreeMap::new(),
                None,
                &mut entries,
            )?;
            assert!(parsed.is_empty());
            for (refs, file, count) in [(grants, "Rights.xml", 2), (entries, "Content.xml", 1)] {
                let warning = refs.warning(Path::new(file));
                if names.is_some() {
                    let warning = warning.unwrap();
                    assert!(warning.contains(file));
                    assert!(warning.contains(&format!("omitted {count}")));
                    assert!(warning.contains("incomplete name pass"));
                } else {
                    assert!(warning.is_none());
                }
            }
        }
        for names in [incomplete.names(), stored.names()] {
            let mut refs = AssetReferences::new(Some(names));
            assert!(parse_role_rights_for_export(&rights, &empty, &empty, &mut refs).is_none());
            assert!(
                parse_exchange_plan_content_blob(
                    &content,
                    &empty,
                    &empty,
                    &BTreeMap::new(),
                    None,
                    &mut refs,
                )
                .is_err()
            );
        }
    }
    Ok(())
}

fn full_model(version: InfobaseConfigSourceVersion, rows: &[ConfigRow]) -> Result<ModelExport> {
    let (audit, inputs) = audit_for_model(rows, true);
    let stored = rows.iter().map(|row| row.file_name.clone()).collect();
    let plan = ModelPlan::from_rows(rows, &audit.rows, version, true, inputs, Some(&stored));
    ModelExport::build(plan, rows, &audit.rows, rows, None, None, None)
}

fn assert_unknown_type(rows: &[ConfigRow], model: &ModelExport) -> Result<()> {
    let row = rows.iter().find(|row| row.file_name == CATALOG).unwrap();
    let error = export_descriptor("Catalog", &raw_row_text(row)?, &model.context).unwrap_err();
    let detail = format!("{error:#}");
    assert!(detail.contains("unknown design-time type"), "{detail}");
    Ok(())
}

#[test]
fn an_inline_name_cannot_cover_a_missing_or_mismatched_owned_row() -> Result<()> {
    for (version, profile) in DIALECTS {
        let members = [
            ("Catalog", "Items", CATALOG),
            ("Subsystem", "Root", SUBSYSTEM),
        ];
        let mut rows = vec![
            configuration(version, &members)?,
            catalog(profile, TYPE, NIL)?,
            subsystem_with_children(profile, &[], vec![ATTRIBUTE.into()])?,
        ];
        // The catalog already named this UUID as its inline attribute.
        // The declared nested subsystem still needs its own matching row.
        let model = full_model(version, &rows)?;
        assert_eq!(model.plan.kind_of(ATTRIBUTE), Some("Subsystem"));
        assert!(model.names().has_name(ATTRIBUTE));
        assert_unknown_type(&rows, &model)?;

        let mut child = IrObject::new(Kind::Subsystem, OTHER);
        child.set(F_NAME, IrValue::Str("Nested".into()));
        let tree = encode_subsystem_row(&child, profile, &MapResolver::default())?;
        rows.push(descriptor_row(ATTRIBUTE.into(), &tree));
        let model = full_model(version, &rows)?;
        assert!(model.names().has_name(ATTRIBUTE));
        assert!(model.names().has_name(OTHER));
        assert_unknown_type(&rows, &model)?;
    }
    Ok(())
}

struct DescriptorSink {
    path: &'static str,
    xml: std::sync::OnceLock<String>,
}

impl DescriptorSink {
    fn new(path: &'static str) -> Self {
        Self {
            path,
            xml: std::sync::OnceLock::new(),
        }
    }
}

impl FileSink for DescriptorSink {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        if path.ends_with(self.path) {
            self.xml
                .set(std::str::from_utf8(bytes)?.to_owned())
                .unwrap();
        }
        Ok(())
    }
}

#[test]
fn staged_export_names_a_whole_prepared_configuration_without_a_base() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let root = configuration(version, &[("Catalog", "Items", CATALOG)])?;
        let items = catalog(profile, TYPE, GONE)?;
        let mut staged = snapshot(&[root, items])?;
        staged.extend(snapshot(&service_rows(version, &[ROOT, CATALOG])?)?);
        let out = TestScratch::new("prepared-reference-export");
        let sink = Arc::new(DescriptorSink::new("Catalogs/Items.xml"));
        export_staged_state(
            StateBase::Nothing,
            &staged_rows(&staged),
            &[],
            version,
            &out,
            sink.clone(),
        )?;
        let xml = sink.xml.get().expect("staged catalog");
        assert!(
            xml.contains(&format!(">{TYPE}.{GONE}</xr:FillValue>")),
            "{xml}"
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn strict_collect_all_checks_the_parent_before_reading_rows() -> Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let _engine = ibcmd_cancel::engine();
    let scratch = TestScratch::new("diagnostic-parent");
    let out = scratch.join("tree");
    fs::create_dir(&out)?;
    fs::write(out.join("manifest.json"), b"old")?;
    let mut args = stream_args(&out, DIALECTS[0].0)?;
    args.overwrite = true;
    args.collect_all_source_asset_diagnostics = true;
    args.require_complete_root_metadata = true;
    args.rows_dir = Some(scratch.join("missing-rows"));
    let permissions = fs::metadata(&*scratch)?.permissions();
    fs::set_permissions(&*scratch, fs::Permissions::from_mode(0o555))?;
    // Privileged test runners may still create directories here.
    let result = fs::create_dir(scratch.join("probe"))
        .is_err()
        .then(|| dump_config_with(&args, DumpHooks::default()));
    fs::set_permissions(&*scratch, permissions)?;
    if let Some(result) = result {
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("cannot create"), "{message}");
        assert!(message.contains(".ibcmd-diagnostics-"), "{message}");
        assert_eq!(fs::read(out.join("manifest.json"))?, b"old");
        assert_eq!(fs::read_dir(&out)?.count(), 1);
    }
    Ok(())
}

#[test]
fn strict_overwrite_keeps_both_inventories_outside_the_previous_tree() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    let scratch = TestScratch::new("strict-overwrite");
    let out = scratch.join("tree");
    std::fs::create_dir(&out)?;
    std::fs::write(out.join("manifest.json"), b"old manifest")?;
    std::fs::write(out.join("Configuration.xml"), b"old tree")?;

    // The catalog has a name but cannot render its manager as a reference.
    // A separate unreadable row leaves source asset discovery incomplete.
    let (version, profile) = DIALECTS[0];
    let items = object(Kind::Catalog, profile, CATALOG, "Items")?;
    let manager = &items.generated_type("Manager").unwrap().type_id;
    let mut rows = snapshot(&[
        configuration(version, &[("Catalog", "Items", CATALOG)])?,
        catalog(profile, manager, NIL)?,
        binary_row(GONE, vec![0xff; 4]),
    ])?;
    rows.extend(snapshot(&service_rows(version, &[ROOT, CATALOG, GONE])?)?);
    for (root, assets, collect) in [
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        let mut args = stream_args(&out, version)?;
        args.overwrite = true;
        args.require_complete_root_metadata = root;
        args.require_complete_source_assets = assets;
        args.collect_all_source_asset_diagnostics = collect;
        let error = dump_config_with(&args, stream_hooks(rows.clone())).unwrap_err();
        let message = format!("{error:#}");
        assert!(message.contains("previous export was kept"), "{message}");
        assert!(message.contains("empty directory"), "{message}");
        if root {
            assert!(message.contains(CATALOG), "{message}");
        }
        if assets {
            assert!(message.contains("source asset check failed"), "{message}");
            assert!(message.contains("first affected Config row"), "{message}");
        }
        assert_eq!(std::fs::read(out.join("manifest.json"))?, b"old manifest");
        assert_eq!(std::fs::read(out.join("Configuration.xml"))?, b"old tree");
        assert_eq!(std::fs::read_dir(&out)?.count(), 2);
        if collect {
            let candidate = std::fs::read_dir(&*scratch)?
                .map(|entry| entry.unwrap().path())
                .find(|path| path != &out)
                .context("no diagnostic directory")?
                .join("manifest.json")
                .canonicalize()?;
            assert!(
                message.contains(&candidate.display().to_string()),
                "{message}"
            );
            let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(candidate)?)?;
            assert_eq!(
                manifest["tables"][0]["metadata_root_inventory"]["missing"],
                1
            );
            assert_eq!(
                manifest["source_assets"]["candidate_set_complete"].as_bool(),
                Some(false)
            );
            assert!(
                manifest["source_assets"]["affected_assets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|entry| entry["source_row_id"] == GONE
                        && entry["code"] == "source_asset.discovery.metadata_decode_miss.inflate")
            );
        }
    }
    Ok(())
}

#[test]
fn overwrite_names_the_saved_row_that_changed_after_preflight() -> Result<()> {
    use crate::sql::{SqlRow, SqlValue};

    let _engine = ibcmd_cancel::engine();
    let out = TestScratch::new("saved-row-overwrite");
    let previous = out.join("Configuration.xml");
    std::fs::write(&previous, b"previous")?;
    let version = InfobaseConfigSourceVersion::V2_20;
    let mut args = stream_args(&out, version)?;
    args.database = "Example".into();
    args.overwrite = true;
    args.include_config_save = true;

    // Each table reads headers, metadata for preflight, then the actual batch.
    let root = configuration(version, &[])?.binary_bytes()?.into_owned();
    let row = |bytes: &[u8], header: bool| {
        let mut values = vec![
            SqlValue::Text(ROOT.into()),
            SqlValue::Int(0),
            SqlValue::Int(bytes.len() as i64),
        ];
        if !header {
            values.push(SqlValue::Binary(bytes.to_vec()));
        }
        vec![SqlRow {
            result_set: 0,
            values,
        }]
    };
    let (sql, _) = fetch::activation_capture_tests::capture(vec![
        row(&root, true),
        row(&root, false),
        row(&root, false),
        row(&root, true),
        row(&root, false),
        row(&ibcmd_module_blob::deflate_raw(b"{")?, false),
    ]);
    let error = dump_config_with_sql(&args, Some(sql)).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains(&format!("ConfigSave row {ROOT}")),
        "{message}"
    );
    assert!(
        message.contains("Configuration.xml not written"),
        "{message}"
    );
    assert!(message.contains("previous export was kept"), "{message}");
    assert!(message.contains("empty directory"), "{message}");
    assert_eq!(std::fs::read(previous)?, b"previous");
    Ok(())
}

fn sql_descriptors(descriptors: &Snapshot) -> (Vec<crate::sql::SqlRow>, Vec<crate::sql::SqlRow>) {
    use crate::sql::{SqlRow, SqlValue};
    let mut headers = Vec::new();
    let mut metadata = Vec::new();
    for (id, bytes) in descriptors {
        let mut values = vec![
            SqlValue::Text(id.clone()),
            SqlValue::Int(0),
            SqlValue::Int(bytes.len() as i64),
        ];
        headers.push(SqlRow {
            result_set: 0,
            values: values.clone(),
        });
        values.push(SqlValue::Binary(bytes.as_ref().clone()));
        metadata.push(SqlRow {
            result_set: 0,
            values,
        });
    }
    (headers, metadata)
}

fn export_with_saved_descriptors(
    out: &Path,
    version: InfobaseConfigSourceVersion,
    current: &Snapshot,
    saved: &Snapshot,
) -> Result<MssqlDumpConfigReport> {
    let mut args = stream_args(out, version)?;
    args.database = "Example".into();
    args.include_config_save = true;
    let mut replies = Vec::new();
    for table in [current, saved] {
        let (headers, metadata) = sql_descriptors(table);
        replies.extend([headers, metadata.clone(), metadata]);
    }
    let (sql, _) = fetch::activation_capture_tests::capture(replies);
    dump_config_with_sql(&args, Some(sql))
}

fn other_subsystem(profile: ProfileId, name: &str) -> Result<ConfigRow> {
    let mut object = IrObject::new(Kind::Subsystem, ATTRIBUTE);
    object.set(F_NAME, IrValue::Str(name.into()));
    let tree = encode_subsystem_row(&object, profile, &MapResolver::default())?;
    Ok(descriptor_row(ATTRIBUTE.into(), &tree))
}

#[test]
fn saved_reference_to_a_removed_current_descriptor_uses_its_uuid() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    let out = TestScratch::new("saved-reference");
    let (version, profile) = DIALECTS[0];
    let current = snapshot(&[
        configuration(
            version,
            &[
                ("Subsystem", "Root", SUBSYSTEM),
                ("Subsystem", "Old", ATTRIBUTE),
            ],
        )?,
        subsystem(profile, &[])?,
        other_subsystem(profile, "Old")?,
    ])?;
    let saved = snapshot(&[
        configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?,
        subsystem(profile, &[ATTRIBUTE])?,
    ])?;
    export_with_saved_descriptors(&out, version, &current, &saved)?;
    let xml = std::fs::read_to_string(out.join("Subsystems/Root.xml"))?;
    assert!(xml.contains(&raw_member(ATTRIBUTE)), "{xml}");
    Ok(())
}

fn detached_catalog(profile: ProfileId) -> Result<ConfigRow> {
    let mut owner = object(Kind::Catalog, profile, OTHER, "Targets")?;
    owner.set_generated_type("Ref", TYPE, LIVE);
    let mut attribute = object(Kind::CatalogAttribute, profile, GONE, "OldField")?;
    attribute.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse_row(br#"{"Pattern",{"N",10,0,0}}"#)?),
    );
    owner.children.push(attribute);
    let tree = encode_db_object_row(
        &owner,
        db_wire_spec(Kind::Catalog).unwrap(),
        profile,
        DbWriteCompat::Modern8_3_27,
        &MapResolver::default(),
    )?;
    Ok(descriptor_row(OTHER.into(), &tree))
}

#[test]
fn saved_filter_and_subsystem_keep_detached_type_and_attribute_ids() -> Result<()> {
    use ibcmd_format_schema::filter_criterion;
    use ibcmd_ir::brace_codec::encode_filter_criterion_row;

    let _engine = ibcmd_cancel::engine();
    let (version, profile) = DIALECTS[0];
    let current = snapshot(&[
        configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?,
        subsystem(profile, &[])?,
        detached_catalog(profile)?,
    ])?;
    let mut filter = object(Kind::FilterCriterion, profile, COMMON, "Search")?;
    let pattern = format!(r##"{{"Pattern",{{"#",{TYPE}}}}}"##);
    filter.set(
        filter_criterion::F_TYPE,
        IrValue::TypePattern(parse_row(pattern.as_bytes())?),
    );
    let tree = encode_filter_criterion_row(&filter, profile, &MapResolver::default())?;
    let saved = snapshot(&[
        configuration(
            version,
            &[
                ("Subsystem", "Root", SUBSYSTEM),
                ("FilterCriterion", "Search", COMMON),
            ],
        )?,
        subsystem(profile, &[GONE])?,
        descriptor_row(COMMON.into(), &tree),
    ])?;
    let out = TestScratch::new("saved-member-ids");
    export_with_saved_descriptors(&out, version, &current, &saved)?;
    let xml = std::fs::read_to_string(out.join("FilterCriteria/Search.xml"))?;
    assert!(
        xml.contains(&format!("<v8:TypeId>{TYPE}</v8:TypeId>")),
        "{xml}"
    );
    let xml = std::fs::read_to_string(out.join("Subsystems/Root.xml"))?;
    assert!(xml.contains(&raw_member(GONE)), "{xml}");
    Ok(())
}

fn merged_catalog_model(
    version: InfobaseConfigSourceVersion,
    rows: &[ConfigRow],
) -> Result<ModelExport> {
    let (audit, inputs) = audit_for_model(rows, true);
    let plan = ModelPlan::from_inputs(rows, &audit.rows, version, false, inputs);
    let orphans = OrphanDescriptors::from_plan(Some(&plan), &audit.rows, None);
    assert!(orphans.contains_row(OTHER));
    let legacy = LegacyNames {
        include_config_save: true,
        orphans: &orphans,
        object_refs: &BTreeMap::new(),
        type_index: &BTreeMap::new(),
        form_refs: &BTreeMap::new(),
        template_refs: &BTreeMap::new(),
    };
    ModelExport::build(plan, rows, &audit.rows, &[], Some(&legacy), None, None)
}

#[test]
fn incomplete_live_name_pass_cannot_prove_detached_members_absent() -> Result<()> {
    let (version, profile) = DIALECTS[0];
    // A missing leaf does not invalidate ownership of the stored descriptors.
    let rows = [
        configuration(version, &[("Role", "Missing", COMMON)])?,
        detached_catalog(profile)?,
    ];
    let model = merged_catalog_model(version, &rows)?;
    let names = model.names();
    assert_eq!(names.absent_object(OTHER), Some(true));
    assert_eq!(names.absent_object(GONE), None);
    assert!(!names.absent_type(TYPE));
    Ok(())
}

#[test]
fn merged_roster_proves_only_decoded_detached_members() -> Result<()> {
    let (version, profile) = DIALECTS[0];
    let items = catalog(profile, TYPE, NIL)?;
    let current = vec![
        configuration(version, &[("Catalog", "Targets", OTHER)])?,
        detached_catalog(profile)?,
    ];
    let saved = vec![
        configuration(version, &[("Catalog", "Items", CATALOG)])?,
        items.clone(),
    ];
    let rows = saved_index_rows(current, saved);
    let model = merged_catalog_model(version, &rows)?;
    let names = model.names();
    assert!(names.absent_type(TYPE));
    assert_eq!(names.absent_object(GONE), Some(true));
    assert!(!names.absent_type(OTHER));
    assert!(!names.absent_type(GONE));
    assert!(!names.absent_type(LIVE));
    assert!(names.known_object(ATTRIBUTE));
    let mut shared = names.clone();
    shared.insert_name(GONE, "Catalog.Items.Attribute.Shared");
    shared.insert_type(TYPE, "CatalogRef.Items");
    assert_eq!(shared.absent_object(GONE), Some(false));
    assert!(!shared.absent_type(TYPE));

    let texts = build_metadata_text_rows(&rows);
    let row = texts.iter().find(|row| row.file_name == CATALOG).unwrap();
    let exported = model.export_row(row, &items.binary_bytes()?).unwrap()?;
    let xml = String::from_utf8(exported.xml)?;
    assert_catalog_pairs(
        &xml,
        profile,
        &DescriptorContext::standalone(version.as_str()),
        TYPE,
        NIL,
    )?;
    let out = TestScratch::new("full-member-ids");
    dump_full_rows(&out, rows, version)?;
    assert_eq!(
        xml,
        std::fs::read_to_string(out.join("Catalogs/Items.xml"))?
    );
    Ok(())
}

#[test]
fn include_config_save_warns_for_each_skipped_descriptor_without_a_checkpoint() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    let out = TestScratch::new("saved-orphans");
    let (version, profile) = DIALECTS[0];
    let root = configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?;
    let current = snapshot(&[
        root.clone(),
        subsystem(profile, &[])?,
        other_subsystem(profile, "Old")?,
    ])?;
    let saved = snapshot(&[root, other_subsystem(profile, "Removed")?])?;
    let report = export_with_saved_descriptors(&out, version, &current, &saved)?;
    assert_eq!(
        report.warnings,
        ["Old", "Removed"].map(|name| format!(
            "orphan_descriptor: no source file written [id={ATTRIBUTE} kind=Subsystem name=Subsystem.{name}]"
        ))
    );
    assert!(out.join("Subsystems/Root.xml").is_file());
    assert!(!out.join("Subsystems/Old.xml").exists());
    assert!(!out.join("Subsystems/Removed.xml").exists());
    assert!(!out.join("ConfigDumpInfo.xml").exists());
    Ok(())
}

#[test]
fn saved_stream_writes_a_renamed_child_below_its_current_parent() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    let out = TestScratch::new("saved-child");
    let (version, profile) = DIALECTS[0];
    let root = configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?;
    let current = snapshot(&[
        root.clone(),
        subsystem_with_children(profile, &[], vec![ATTRIBUTE.into()])?,
        other_subsystem(profile, "Old")?,
    ])?;
    let saved = snapshot(&[root, other_subsystem(profile, "New")?])?;
    let report = export_with_saved_descriptors(&out, version, &current, &saved)?;
    assert_eq!(report.tables[1].rows, saved.len());
    assert_eq!(report.tables[1].metadata_xml_rows, saved.len());
    assert!(out.join("Subsystems/Root/Subsystems/New.xml").is_file());
    Ok(())
}

fn assert_saved_stream_refuses(
    descriptors: &Snapshot,
    version: InfobaseConfigSourceVersion,
    out: &Path,
) {
    let (headers, metadata) = sql_descriptors(descriptors);
    // Every subsequent predefined-body query on ConfigSave returns no rows.
    let (sql, calls) =
        fetch::activation_capture_tests::capture(vec![headers, metadata, vec![], vec![], vec![]]);
    let plan = MssqlExportInventoryPlan::new(
        MssqlConfigurationTableRole::Saved,
        false,
        true,
        false,
        false,
        false,
    );
    let error = dump_table_rows_streamed(
        &sql,
        "Example",
        &BTreeSet::new(),
        plan,
        None,
        out,
        false,
        false,
        false,
        false,
        true,
        version,
        MoxelChartSeriesAutomaticName::Stored,
        false,
        None,
        false,
        false,
        None,
        false,
        DescriptorScope::Export,
    )
    .err()
    .expect("ConfigSave alone cannot prove an empty catalog");
    assert_wrong_owner(error, Kind::Catalog);
    let queries = calls.lock().unwrap();
    assert!(queries.iter().all(|q| q.contains("[ConfigSave]")));
    assert!(!out.join("Constants/Flag.xml").exists());
}

#[test]
fn staged_descriptors_and_cf_subsets_cannot_rule_out_an_unchanged_body() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (_, rows) = empty_catalog_rows(version, profile)?;
        let descriptors = snapshot(&rows)?;
        let out = TestScratch::new("partial-predefined");
        assert_saved_stream_refuses(&descriptors, version, &out);

        let subset = descriptors
            .iter()
            .map(|(id, bytes)| (id.clone(), bytes.as_ref().clone()))
            .collect();
        let error = export_packed_entries_to_source(
            "storage:cf-cli",
            subset,
            &out.join("update"),
            true,
            version,
            None,
        )
        .expect_err("detached descriptors omit unchanged bodies");
        assert_wrong_owner(error, Kind::Catalog);

        let base = snapshot(&[predefined_body(version, GONE)?])?;
        let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(b"// edited\r\n", None)?;
        let update = |lists: &Snapshot, suffix: &str, scratch: &Path| {
            let changed = BTreeSet::from([format!("{OTHER}.{suffix}")]);
            let entries = descriptors
                .iter()
                .chain(lists)
                .map(|(id, bytes)| (id.clone(), bytes.as_ref().clone()))
                .chain([(format!("{OTHER}.0"), module.blob.clone())])
                .collect();
            export_cf_update_to_source("storage:cf-cli", entries, &changed, scratch, version)
        };
        let flag = "Constants/Flag.xml";
        let partial = out.join("partial");
        let error = update(&Snapshot::new(), "0", &partial)
            .expect_err("a module edit cannot prove an omitted list empty");
        assert!(error.is::<FullCfExportRequired>(), "{error:#}");
        assert_wrong_owner(error, Kind::Catalog);
        assert!(!partial.join(flag).exists());

        // A retained list supplies positive names even in a partial render.
        let retained = out.join("retained");
        update(&base, "0", &retained)?;
        let xml = std::fs::read_to_string(retained.join(flag))?;
        assert!(xml.contains(">Catalog.Targets.Open</app:value>"), "{xml}");
        assert!(
            !retained
                .join("Catalogs/Targets/Ext/Predefined.xml")
                .exists()
        );

        let changed = out.join("changed");
        let error = update(&base, "1c", &changed)
            .expect_err("a changed list can affect unchanged descriptors");
        assert!(error.is::<FullCfExportRequired>(), "{error:#}");
        assert!(!changed.join(flag).exists());
        let sink = Arc::new(DescriptorSink::new("Constants/Flag.xml"));
        export_staged_state(
            StateBase::Memory(&base),
            &staged_rows(&descriptors),
            &[],
            version,
            &out.join("merged"),
            sink.clone(),
        )?;
        let xml = sink.xml.get().expect("merged constant");
        assert!(xml.contains(">Catalog.Targets.Open</app:value>"), "{xml}");
    }
    Ok(())
}

#[test]
fn partial_config_save_cannot_rule_out_children_of_a_missing_owner() -> Result<()> {
    for (version, profile) in DIALECTS {
        let root = configuration(
            version,
            &[
                ("CalculationRegister", "Owner", OTHER),
                ("CommonAttribute", "Shared", COMMON),
                ("Catalog", "Items", CATALOG),
            ],
        )?;
        // Only the missing register could declare GONE as a recalculation.
        let rows = vec![
            root,
            descriptor_row(COMMON.into(), &common(profile, "")?),
            catalog_row(profile, &object(Kind::Catalog, profile, CATALOG, "Items")?)?,
        ];
        assert_partial_refused(version, rows, "CommonAttributes/Shared.xml");

        let root = configuration(
            version,
            &[
                ("Subsystem", "Owner", OTHER),
                ("Subsystem", "Root", SUBSYSTEM),
            ],
        )?;
        let rows = vec![root, subsystem(profile, &[GONE])?];
        assert_partial_refused(version, rows, "Subsystems/Root.xml");
    }
    Ok(())
}

fn assert_partial_refused(version: InfobaseConfigSourceVersion, rows: Vec<ConfigRow>, path: &str) {
    let out = TestScratch::new("partial-reference-export");
    let result =
        dump_table_rows_with_options(&out, "ConfigSave", rows, false, false, false, true, version);
    let error = result.err().expect("cannot rule out an undeclared child");
    assert_missing_member(error, GONE);
    assert!(!out.join(path).exists());
}

fn assert_missing_member(error: anyhow::Error, id: &str) {
    let message = format!("{error:#}");
    assert!(
        message.contains(&format!("no name for uuid {id}")),
        "{message}"
    );
}

type Snapshot = BTreeMap<String, Arc<Vec<u8>>>;

fn staged_rows(rows: &Snapshot) -> Vec<StagedRow<'_>> {
    rows.iter()
        .map(|(file_name, bytes)| StagedRow { file_name, bytes })
        .collect()
}

fn snapshot(rows: &[ConfigRow]) -> Result<Snapshot> {
    rows.iter()
        .map(|row| {
            Ok((
                row.file_name.clone(),
                Arc::new(row.binary_bytes()?.into_owned()),
            ))
        })
        .collect()
}

fn stream_args(out: &Path, version: InfobaseConfigSourceVersion) -> Result<MssqlDumpConfigArgs> {
    use clap::Parser;

    #[derive(Parser)]
    struct Command {
        #[command(flatten)]
        args: MssqlDumpConfigArgs,
    }

    let mut args = Command::try_parse_from([
        "mssql-dump-config",
        "--output-dir",
        "unused",
        "--extract-metadata-xml",
        "--no-binary-rows",
    ])?
    .args;
    args.output_dir = out.to_owned();
    args.source_version = version;
    Ok(args)
}

fn stream_hooks(rows: Snapshot) -> DumpHooks {
    DumpHooks {
        rows_snapshot: Some(Arc::new(rows)),
        sql: Some(crate::sql::SqlExec::detached("offline reference export")),
        select_objects: Some(|_, names, _| {
            assert_eq!(names, ["Subsystem.Root"]);
            Ok(BTreeSet::from([SUBSYSTEM.to_owned()]))
        }),
        ..DumpHooks::default()
    }
}

fn version_row(compatibility: InfobaseConfigSourceVersion) -> Result<ConfigRow> {
    let service_version = match compatibility {
        InfobaseConfigSourceVersion::V2_20 => "{{216,0,{80327,0}}}",
        InfobaseConfigSourceVersion::V2_21 => "{{217,0,{80501,0}}}",
        InfobaseConfigSourceVersion::V2_22 => {
            "{{217,0,{80504,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}"
        }
    };
    Ok(binary_row(
        "version",
        ibcmd_module_blob::deflate_raw(service_version.as_bytes())?,
    ))
}

fn service_rows(version: InfobaseConfigSourceVersion, names: &[&str]) -> Result<[ConfigRow; 3]> {
    let mut versions = format!(r#"{{1,{},"",{TYPE}"#, names.len() + 1);
    for name in names {
        versions.push_str(&format!(r#","{name}",{ATTRIBUTE}"#));
    }
    versions.push('}');
    let packed = |name, text: &str| -> Result<ConfigRow> {
        let bytes = ibcmd_module_blob::deflate_raw(text.as_bytes())?;
        Ok(binary_row(name, bytes))
    };
    Ok([
        packed("root", &format!("{{2,{ROOT},}}"))?,
        version_row(version)?,
        packed("versions", &versions)?,
    ])
}

pub(super) fn dump_full_rows(
    out: &Path,
    rows: Vec<ConfigRow>,
    version: InfobaseConfigSourceVersion,
) -> Result<DumpedTable> {
    dump_full_rows_mode(out, rows, version, false)
}

fn dump_full_rows_mode(
    out: &Path,
    mut rows: Vec<ConfigRow>,
    version: InfobaseConfigSourceVersion,
    continue_on_row_error: bool,
) -> Result<DumpedTable> {
    let names = rows
        .iter()
        .map(|row| row.file_name.as_str())
        .filter(|name| *name != DYNAMIC_UPDATE_MARKER_ROW)
        .collect::<Vec<_>>();
    let services = service_rows(version, &names)?;
    rows.extend(services);
    dump_table_rows_with_options_mode(
        out,
        false,
        "Config",
        rows,
        false,
        false,
        false,
        true,
        version,
        RootMetadataInventoryScope::Full,
        SourceAssetCompletenessScope::Full,
        continue_on_row_error,
        false,
        false,
        SourceOrigin::FullCf,
    )
}

// Exercise the 2.22 CF writer with 8.5.1 compatibility while retaining the
// exact inventory. The settled graph test uses the native V79 service row.
fn graph_snapshot(
    mut rows: Snapshot,
    version: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
) -> Result<Snapshot> {
    if version == InfobaseConfigSourceVersion::V2_22 {
        let compatibility = InfobaseConfigSourceVersion::V2_21;
        rows.extend(snapshot(&[
            configuration_in_mode(version, compatibility, members, "")?,
            version_row(compatibility)?,
        ])?);
    }
    Ok(rows)
}

const EMPTY_CATALOG_MEMBERS: &[(&str, &str, &str)] = &[
    ("Catalog", "Targets", OTHER),
    ("Constant", "Flag", CONSTANT),
];

fn empty_catalog_rows(
    version: InfobaseConfigSourceVersion,
    profile: ProfileId,
) -> Result<(String, Vec<ConfigRow>)> {
    let (ty, tree) = value_owner(profile, Kind::Catalog)?;
    let rows = vec![
        configuration(version, EMPTY_CATALOG_MEMBERS)?,
        descriptor_row(OTHER.into(), &tree),
        constant(profile, &ty)?,
    ];
    Ok((ty, rows))
}

#[test]
fn rows_dir_checks_listed_bodies_before_metadata_or_overwrite() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (ty, mut rows) = empty_catalog_rows(version, profile)?;
        let missing = format!("{OTHER}.1c");
        rows.extend(service_rows(version, &[ROOT, OTHER, CONSTANT, &missing])?);
        let dir = TestScratch::new("listed-predefined");
        for row in &rows {
            std::fs::write(
                dir.join(format!("{}__part0.bin", row.file_name)),
                row.binary_bytes()?,
            )?;
        }
        for (metadata, overwrite, selected) in [
            (true, false, false),
            (true, true, false),
            (false, true, false),
            (false, true, true),
        ] {
            let out = TestScratch::new("incomplete-export");
            let previous = out.join("previous.xml");
            let mut args = stream_args(&out, version)?;
            args.rows_dir = Some(dir.to_path_buf());
            args.extract_metadata_xml = metadata;
            args.extract_module_text = metadata && overwrite;
            args.no_binary_rows = metadata;
            args.overwrite = overwrite;
            if selected {
                args.file_names.push(ROOT.into());
            }
            if overwrite {
                std::fs::write(&previous, b"<previous/>")?;
            }
            let error = dump_config(&args).expect_err("the listed body is missing");
            let message = format!("{error:#}");
            assert!(message.contains(&missing), "{message}");
            if overwrite {
                assert_eq!(std::fs::read(previous)?, b"<previous/>");
            }
            assert_eq!(count_output_files(&out)?, usize::from(overwrite));
        }

        // The complete body contains another value. Only now is GONE absent.
        std::fs::write(
            dir.join(format!("{missing}__part0.bin")),
            predefined_body(version, LIVE)?.binary_bytes()?,
        )?;
        let out = TestScratch::new("complete-export");
        let mut args = stream_args(&out, version)?;
        args.rows_dir = Some(dir.to_path_buf());
        dump_config(&args)?;
        let xml = std::fs::read_to_string(out.join("Constants/Flag.xml"))?;
        assert!(xml.contains(&format!(">{ty}.{GONE}</app:value>")), "{xml}");
    }
    Ok(())
}

#[test]
fn a_staged_body_cannot_be_dropped_by_an_older_inventory() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (_, mut rows) = empty_catalog_rows(version, profile)?;
        rows.extend(service_rows(version, &[ROOT, OTHER, CONSTANT])?);
        let base = snapshot(&rows)?;
        let body = predefined_body(version, GONE)?;
        let staged = snapshot(std::slice::from_ref(&body))?;
        let out = TestScratch::new("unlisted-stage");
        let sink = Arc::new(DescriptorSink::new("Constants/Flag.xml"));
        let error = export_staged_state(
            StateBase::Memory(&base),
            &staged_rows(&staged),
            &[],
            version,
            &out,
            sink.clone(),
        )
        .expect_err("the old inventory omits a staged body");
        assert!(format!("{error:#}").contains(&body.file_name), "{error:#}");
        assert!(sink.xml.get().is_none());
    }
    Ok(())
}

#[test]
fn staged_and_storage_exports_cannot_infer_an_empty_list_from_partial_rows() -> Result<()> {
    use ibcmd_core::{artifact::StorageProfileId, storage::StorageProvenance};

    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (_, mut rows) = empty_catalog_rows(version, profile)?;
        let missing = format!("{OTHER}.1c");
        for listed in [false, true] {
            if listed {
                rows.extend(service_rows(version, &[ROOT, OTHER, CONSTANT, &missing])?);
            }
            let state = snapshot(&rows)?;
            let out = TestScratch::new("partial-snapshot");
            let previous = out.join("previous.xml");
            std::fs::write(&previous, b"<previous/>")?;
            let sink = Arc::new(DescriptorSink::new("Constants/Flag.xml"));
            let staged = export_staged_state(
                StateBase::Nothing,
                &staged_rows(&state),
                &[],
                version,
                &out,
                sink.clone(),
            );
            let binary = state
                .into_iter()
                .map(|(file_name, bytes)| BinaryConfigRow {
                    file_name,
                    part_no: 0,
                    data_size: bytes.len() as i64,
                    binary: Arc::unwrap_or_clone(bytes),
                })
                .collect::<Vec<_>>();
            let image = config_rows::storage_image_from_binary_rows(
                &binary,
                StorageProfileId::parse("storage:mssql-test").unwrap(),
                StorageProvenance::new("legacy:mssql-config-row").unwrap(),
            )?;
            let direct = export_storage_image_to_source(&image, &out, true, version);
            assert_eq!(std::fs::read(previous)?, b"<previous/>");
            assert!(sink.xml.get().is_none());
            let detached = export_packed_entries_to_source(
                "storage:cf-cli",
                binary
                    .into_iter()
                    .map(|row| (row.file_name, row.binary))
                    .collect(),
                &out,
                true,
                version,
                None,
            );
            assert_eq!(std::fs::read(out.join("previous.xml"))?, b"<previous/>");
            for error in [
                staged.expect_err("unverified stage"),
                direct.expect_err("unverified image"),
                detached.expect_err("unverified overwrite"),
            ] {
                if listed {
                    assert!(format!("{error:#}").contains(&missing), "{error:#}");
                } else {
                    assert_wrong_owner(error, Kind::Catalog);
                }
            }
        }
    }
    Ok(())
}

// Native inventories can include pairs beyond the declared count.
fn with_nil_tail(rows: &Snapshot, name: &str) -> Result<Snapshot> {
    let mut text = String::from_utf8(inflate_raw_deflate(&rows["versions"])?)?;
    assert_eq!(text.pop(), Some('}'));
    let tail = format!(r#"{text},"{name}",{NIL}}}"#);
    let mut result = rows.clone();
    result.insert(
        "versions".into(),
        Arc::new(ibcmd_module_blob::deflate_raw(tail.as_bytes())?),
    );
    Ok(result)
}

#[test]
fn only_the_unstored_nil_service_entry_preserves_absence_proof() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (ty, mut rows) = empty_catalog_rows(version, profile)?;
        rows.extend(service_rows(version, &[ROOT, OTHER, CONSTANT])?);
        let base = snapshot(&rows)?;
        let missing = format!("{OTHER}.1c");
        for name in ["deleted", missing.as_str()] {
            let out = TestScratch::new("nil-inventory");
            let inventory = with_nil_tail(&base, name)?;
            let hooks = stream_hooks(inventory.clone());
            let result = dump_config_with(&stream_args(&out, version)?, hooks);
            if name == "deleted" {
                result?;
                let xml = std::fs::read_to_string(out.join("Constants/Flag.xml"))?;
                assert!(xml.contains(&format!(">{ty}.{GONE}</app:value>")), "{xml}");
            } else {
                let error = result.expect_err("a nil stamp does not rule out a stored body");
                assert_wrong_owner(error, Kind::Catalog);
                let verified = |rows: &Snapshot, out: &Path| {
                    export_verified_ordinary_cf_entries_to_source(
                        "storage:cf-cli",
                        rows.iter().map(|(id, bytes)| (id.clone(), bytes.to_vec())),
                        out,
                        version,
                    )
                };
                let refused = TestScratch::new("nil-verified-dead");
                let mut graph = graph_snapshot(inventory, version, EMPTY_CATALOG_MEMBERS)?;
                let error = verified(&graph, &refused).expect_err("unproven CF value");
                assert_wrong_owner(error, Kind::Catalog);
                assert!(!refused.join("Constants/Flag.xml").exists());

                // Keep the inventory and remove just the dead choice parameter.
                let clean_flag = snapshot(&[flag_row(profile, None)?])?;
                graph.extend(clean_flag.clone());
                let clean = TestScratch::new("nil-verified-clean");
                verified(&graph, &clean)?;
                let flag = parse_element_tree(&std::fs::read(clean.join("Constants/Flag.xml"))?)?;
                assert_eq!(flag.attr("version"), Some(version.as_str()));
                assert!(clean.join("ConfigDumpInfo.xml").is_file());
                let mut args = stream_args(&out, version)?;
                args.extract_module_text = true;
                args.overwrite = true;
                std::fs::write(out.join("previous.xml"), b"<previous/>")?;
                let mut clean_rows = with_nil_tail(&base, name)?;
                clean_rows.extend(clean_flag);
                dump_config_with(&args, stream_hooks(clean_rows))?;
                assert!(!out.join("previous.xml").exists());
                assert!(out.join("Constants/Flag.xml").is_file());
                assert!(out.join("ConfigDumpInfo.xml").is_file());
            }
        }
    }
    Ok(())
}

#[test]
fn streamed_export_requires_a_full_main_configuration_for_absent_members() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let members = &[("Subsystem", "Root", SUBSYSTEM)];
        let root = configuration(version, members)?;
        let mut rows = snapshot(&[root, subsystem(profile, &[GONE])?])?;
        rows.extend(snapshot(&service_rows(version, &[ROOT, SUBSYSTEM])?)?);
        let out = TestScratch::new("streamed-reference-export");
        let args = stream_args(&out.join("full"), version)?;
        dump_config_with(&args, stream_hooks(rows.clone()))?;
        let xml = std::fs::read_to_string(args.output_dir.join("Subsystems/Root.xml"))?;
        let document = parse_element_tree(xml.as_bytes())?;
        assert_eq!(document.attr("version"), Some(version.as_str()));
        assert!(xml.contains(&raw_member(GONE)), "{xml}");

        let mut sync = stream_args(&out.join("sync"), version)?;
        sync.sync = true;
        sync.extract_module_text = true;
        // Library callers can supply a selection that the CLI rejects.
        sync.file_names.push(SUBSYSTEM.into());
        let error = dump_config_with(&sync, stream_hooks(rows.clone())).unwrap_err();
        assert!(
            error.to_string().contains("whole configuration"),
            "{error:#}"
        );
        assert!(!sync.output_dir.try_exists()?);

        sync.file_names.clear();
        dump_config_with(&sync, stream_hooks(rows.clone()))?;
        let path = "Subsystems/Root.xml";
        assert_eq!(std::fs::read_to_string(sync.output_dir.join(path))?, xml);

        // A listed body is missing even though all descriptor versions
        // still match the base. Refuse before sync can prune or publish.
        let index = sync.output_dir.join("ConfigDumpInfo.xml");
        let before = std::fs::read(&index)?;
        sync.base = Some(index.clone());
        let missing = format!("{OTHER}.1c");
        let partial = with_nil_tail(&rows, &missing)?;
        let error = dump_config_with(&sync, stream_hooks(partial)).expect_err("incomplete sync");
        let message = format!("{error:#}");
        assert!(message.contains(&missing), "{message}");
        assert!(
            message.contains("full export into an empty directory"),
            "{message}"
        );
        assert_eq!(std::fs::read(&index)?, before);
        assert_eq!(std::fs::read_to_string(sync.output_dir.join(path))?, xml);

        // A point read over the whole main view has the same evidence.
        let view = stream_args(&out.join("view"), version)?;
        let sink = Arc::new(DescriptorSink::new(path));
        let mut hooks = stream_hooks(rows.clone());
        hooks.sink = Some(sink.clone());
        dump_config_with_descriptor_validation(&view, hooks, path)?;
        assert_eq!(sink.xml.get(), Some(&xml));

        for route in ["object", "file-name", "point"] {
            let mut args = stream_args(&out.join(route), version)?;
            if route == "object" {
                args.objects.push("Subsystem.Root".into());
            } else {
                args.file_names.push(SUBSYSTEM.into());
            }
            let hooks = stream_hooks(rows.clone());
            let error = if route == "point" {
                dump_config_with_descriptor_validation(&args, hooks, path)
            } else {
                dump_config_with(&args, hooks)
            }
            .unwrap_err();
            assert!(format!("{error:#}").contains("full export"), "{error:#}");
            assert_missing_member(error, GONE);
            assert!(!args.output_dir.join(path).exists());
        }

        let active = rows
            .into_iter()
            .map(|(id, bytes)| (id, Arc::unwrap_or_clone(bytes)))
            .collect();
        let checked = config_check::checked_settled((active, BTreeMap::new()))?;
        checked.verify(stream_args(&out.join("check"), version)?)?;
    }
    Ok(())
}

fn raw_member(id: &str) -> String {
    format!(r#"<xr:Item xsi:type="xr:MDObjectRef">{id}</xr:Item>"#)
}

#[test]
fn staged_removal_keeps_the_reference_in_an_unstaged_subsystem() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let base = snapshot(&[
            configuration(
                version,
                &[
                    ("Subsystem", "Root", SUBSYSTEM),
                    ("Catalog", "Items", CATALOG),
                ],
            )?,
            subsystem(profile, &[CATALOG])?,
            catalog_row(profile, &object(Kind::Catalog, profile, CATALOG, "Items")?)?,
        ])?;
        let root = configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?;
        let mut staged = snapshot(&[root])?;
        staged.extend(snapshot(&service_rows(version, &[ROOT, SUBSYSTEM])?)?);
        let out = TestScratch::new("staged-removal");
        let sink = Arc::new(DescriptorSink::new("Subsystems/Root.xml"));
        let report = export_staged_state(
            StateBase::Memory(&base),
            &staged_rows(&staged),
            &[CATALOG.into()],
            version,
            &out,
            sink.clone(),
        )?;
        assert_eq!(report.state_rows, 5);
        let xml = sink.xml.get().expect("unstaged subsystem");
        assert!(xml.contains(&raw_member(CATALOG)), "{xml}");
    }
    Ok(())
}

#[test]
fn streamed_extension_preserves_inherited_members_and_refuses_a_missing_style() -> Result<()> {
    // Extension mode affects all exports in the process.
    if std::env::var_os("IBCMD_TEST_STREAMED_EXTENSION").is_none() {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "mssql_dump::model_export::absent_references::streamed_extension_preserves_inherited_members_and_refuses_a_missing_style",
                "--nocapture",
            ])
            .env_remove("IBCMD_RS_EXTENSION_MODE")
            .env("IBCMD_TEST_STREAMED_EXTENSION", "1")
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(());
    }
    let _engine = ibcmd_cancel::engine();
    let out = TestScratch::new("streamed-extension");
    for (version, profile) in DIALECTS {
        let (root, _extension) = extension_configuration(
            version,
            &[
                ("CommonAttribute", "Shared", COMMON),
                ("Subsystem", "Root", SUBSYSTEM),
            ],
        )?;
        let rows = snapshot(&[
            root,
            subsystem(profile, &[GONE])?,
            descriptor_row(COMMON.into(), &common(profile, "")?),
        ])?;
        let args = stream_args(&out.join(version.as_str()), version)?;
        dump_config_with(&args, stream_hooks(rows))?;
        let xml = std::fs::read_to_string(args.output_dir.join("Configuration.xml"))?;
        assert!(
            xml.contains("<ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>")
        );
        assert!(
            xml.contains("<CommonAttribute>Shared</CommonAttribute>"),
            "{xml}"
        );
        assert!(xml.contains("<Subsystem>Root</Subsystem>"), "{xml}");
        let xml = std::fs::read_to_string(args.output_dir.join("Subsystems/Root.xml"))?;
        assert!(xml.contains(&raw_member(GONE)), "{xml}");
        let xml = std::fs::read_to_string(args.output_dir.join("CommonAttributes/Shared.xml"))?;
        assert!(
            xml.contains(&format!("<xr:Metadata>{GONE}</xr:Metadata>")),
            "{xml}"
        );
    }

    // Palette XML requires a resolved style name even for extensions.
    let version = InfobaseConfigSourceVersion::V2_21;
    let (root, _extension) =
        extension_configuration(version, &[("PaletteColor", "Example", OTHER)])?;
    let rows = snapshot(&[
        root,
        descriptor_row(OTHER.into(), &super::tests::palette_tree(OTHER, GONE)),
    ])?;
    let args = stream_args(&out.join("palette"), version)?;
    let error = dump_config_with(&args, stream_hooks(rows)).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("MissingTarget") && message.contains(GONE),
        "{message}"
    );
    Ok(())
}
