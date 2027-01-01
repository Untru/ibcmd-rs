//! Stored references in full configuration exports (#1646).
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
    DescriptorContext, compile_descriptor, export::export_descriptor, index::ObjectEntry,
};

const DIALECTS: [(InfobaseConfigSourceVersion, ProfileId); 2] = [
    (InfobaseConfigSourceVersion::V2_20, ProfileId::V8_3_27),
    (InfobaseConfigSourceVersion::V2_21, ProfileId::V8_5_1),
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
    let tree = configuration_tree(version, members, false)?;
    Ok(descriptor_row(ROOT.into(), &tree))
}

fn configuration_tree(
    version: InfobaseConfigSourceVersion,
    members: &[(&str, &str, &str)],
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
    let mode = if version == InfobaseConfigSourceVersion::V2_20 {
        "Version8_3_27"
    } else {
        "Version8_5_1"
    };
    let properties = if extension {
        format!(
            r#"<ObjectBelonging>Adopted</ObjectBelonging>
            <ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>
            <NamePrefix>Own_</NamePrefix>
            <ConfigurationExtensionCompatibilityMode>{mode}</ConfigurationExtensionCompatibilityMode>"#
        )
    } else {
        format!("<CompatibilityMode>{mode}</CompatibilityMode>")
    };
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{dialect}">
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

    let tree = configuration_tree(version, members, true)?;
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
        if profile == ProfileId::V8_5_1 {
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
    let bytes = compile_descriptor(
        "Catalog",
        Path::new("Catalogs/Items.xml"),
        xml.as_bytes(),
        &context,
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
fn direct_common_attribute_checks_only_the_content_target() -> Result<()> {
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
        assert!(
            render(GONE, &context)
                .unwrap_err()
                .to_string()
                .contains(GONE)
        );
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

fn assert_saved_stream_refuses(
    descriptors: &Snapshot,
    version: InfobaseConfigSourceVersion,
    out: &Path,
) {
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
        .expect_err("a CF update omits unchanged bodies");
        assert_wrong_owner(error, Kind::Catalog);

        let base = snapshot(&[predefined_body(version, GONE)?])?;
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

fn service_rows(version: InfobaseConfigSourceVersion, names: &[&str]) -> Result<[ConfigRow; 3]> {
    let service_version = if version == InfobaseConfigSourceVersion::V2_20 {
        "{{216,0,{80327,0}}}"
    } else {
        "{{217,0,{80501,0}}}"
    };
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
        packed("version", service_version)?,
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

fn empty_catalog_rows(
    version: InfobaseConfigSourceVersion,
    profile: ProfileId,
) -> Result<(String, Vec<ConfigRow>)> {
    let (ty, tree) = value_owner(profile, Kind::Catalog)?;
    let rows = vec![
        configuration(
            version,
            &[
                ("Catalog", "Targets", OTHER),
                ("Constant", "Flag", CONSTANT),
            ],
        )?,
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

#[test]
fn only_the_unstored_nil_service_entry_preserves_absence_proof() -> Result<()> {
    let _engine = ibcmd_cancel::engine();
    for (version, profile) in DIALECTS {
        let (ty, mut rows) = empty_catalog_rows(version, profile)?;
        rows.extend(service_rows(version, &[ROOT, OTHER, CONSTANT])?);
        let mut base = snapshot(&rows)?;
        // Native inventories can include pairs beyond the declared count.
        let mut text = String::from_utf8(inflate_raw_deflate(&base["versions"])?)?;
        assert_eq!(text.pop(), Some('}'));
        let missing = format!("{OTHER}.1c");
        for name in ["deleted", missing.as_str()] {
            let tail = format!(r#"{text},"{name}",{NIL}}}"#);
            base.insert(
                "versions".into(),
                Arc::new(ibcmd_module_blob::deflate_raw(tail.as_bytes())?),
            );
            let out = TestScratch::new("nil-inventory");
            let result = dump_config_with(&stream_args(&out, version)?, stream_hooks(base.clone()));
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
                let error = verified(&base, &refused).expect_err("unproven CF value");
                assert_wrong_owner(error, Kind::Catalog);
                assert!(!refused.join("Constants/Flag.xml").exists());

                // Keep the inventory and remove just the dead choice parameter.
                let mut clean_rows = base.clone();
                clean_rows.extend(snapshot(&[flag_row(profile, None)?])?);
                let clean = TestScratch::new("nil-verified-clean");
                verified(&clean_rows, &clean)?;
                assert!(clean.join("Constants/Flag.xml").is_file());
                assert!(clean.join("ConfigDumpInfo.xml").is_file());
                let mut args = stream_args(&out, version)?;
                args.extract_module_text = true;
                args.overwrite = true;
                std::fs::write(out.join("previous.xml"), b"<previous/>")?;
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
        let root = configuration(version, &[("Subsystem", "Root", SUBSYSTEM)])?;
        let mut rows = snapshot(&[root, subsystem(profile, &[GONE])?])?;
        rows.extend(snapshot(&service_rows(version, &[ROOT, SUBSYSTEM])?)?);
        let out = TestScratch::new("streamed-reference-export");
        let args = stream_args(&out.join("full"), version)?;
        dump_config_with(&args, stream_hooks(rows.clone()))?;
        let xml = std::fs::read_to_string(args.output_dir.join("Subsystems/Root.xml"))?;
        assert!(xml.contains(&raw_member(GONE)), "{xml}");

        for route in ["object", "file-name", "sync"] {
            let mut args = stream_args(&out.join(route), version)?;
            match route {
                "object" => args.objects.push("Subsystem.Root".into()),
                "file-name" => args.file_names.push(SUBSYSTEM.into()),
                _ => {
                    args.sync = true;
                    args.extract_module_text = true;
                }
            }
            let error = dump_config_with(&args, stream_hooks(rows.clone())).unwrap_err();
            assert_missing_member(error, GONE);
            assert!(!args.output_dir.join("Subsystems/Root.xml").exists());
        }

        let active = rows
            .into_iter()
            .map(|(id, bytes)| (id, Arc::unwrap_or_clone(bytes)))
            .collect();
        let checked = config_check::checked_settled((active, BTreeMap::new()))?;
        let error = checked
            .verify(stream_args(&out.join("check"), version)?)
            .unwrap_err();
        assert_missing_member(error, GONE);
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
