//! Clean-room register descriptors. Use non-default values and compare the
//! actual physical records after the Designer XML round trip.
use anyhow::Result;
use ibcmd_format_schema::{
    ObjectKind as Kind, ProfileId, ResolvedSchema, ValueKind, accounting_register as accounting,
    basic_register, information_register as info,
    md_object::{F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING},
};
use ibcmd_ir::db_object_codec::{
    db_wire_spec, decode_db_object_names, decode_db_object_row, encode_db_object_row,
};
use ibcmd_ir::ir::{DbWriteCompat, IrObject, IrValue, MapResolver, OwnedChildRefIr};
use ibcmd_ir::xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver};
use ibcmd_restructure::brace::Brace;

fn id(n: usize) -> String {
    format!("10000000-0000-4000-8000-{n:012}")
}

fn descriptor(kind: Kind, n: usize, profile: ProfileId) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let mut obj = IrObject::new(kind, id(n));
    obj.set(F_NAME, IrValue::Str(format!("Example{n}")));
    for (index, produced) in schema.produced_types.iter().enumerate() {
        obj.set_generated_type(
            produced.category,
            id(100 * n + 2 * index),
            id(100 * n + 2 * index + 1),
        );
    }
    for field in schema.xml_fields_iter() {
        if let Some(default) = field.xml.default_xml
            && matches!(
                field.value_kind,
                ValueKind::Bool | ValueKind::Int | ValueKind::UInt | ValueKind::Enum(_)
            )
        {
            obj.set(
                field.id,
                IrValue::parse_text(field.value_kind, Some(default))?,
            );
        }
    }
    Ok(obj)
}

fn round_trip(
    obj: &IrObject,
    profile: ProfileId,
    resolver: &MapResolver,
) -> Result<(Brace, String)> {
    let spec = db_wire_spec(obj.kind).unwrap();
    let compat = DbWriteCompat::Modern8_3_27;
    let row = encode_db_object_row(obj, spec, profile, compat, resolver)?;
    let names = decode_db_object_names(&row, spec)?;
    assert_eq!(names.name(), obj.name());
    assert_eq!(names.children.len(), obj.children.len());
    let decoded = decode_db_object_row(&row, spec, profile, resolver)?;
    let xml = encode_metadata_xml_with_resolver(&decoded, profile, resolver)?;
    let imported =
        decode_metadata_xml_with_resolver(xml.as_bytes(), obj.kind, profile, true, resolver)?;
    let rebuilt = encode_db_object_row(&imported, spec, profile, compat, resolver)?;
    assert_eq!(rebuilt, row, "{xml}");
    use ibcmd_ir::edt_codec::{encode_edt_inline_entity, encode_edt_mdo_with_resolver};
    let mdo = if obj.kind == Kind::Recalculation {
        encode_edt_inline_entity(&decoded, profile, "recalculations", "")?
    } else {
        encode_edt_mdo_with_resolver(&decoded, profile, resolver)?
    };
    if obj.kind == Kind::ExternalDataSource && !decoded.owned_refs.is_empty() {
        assert!(
            mdo.contains("<tables>ExternalDataSource.Example1.Table.Example2</tables>"),
            "{mdo}"
        );
    }
    if obj.kind == Kind::ExternalDataSourceTable {
        assert!(
            mdo.contains("<mdclass:Table ") && mdo.contains("<tableFields uuid="),
            "{mdo}"
        );
    }
    let restored = ibcmd_ir::edt_codec::decode_edt_mdo_with_resolver(
        mdo.as_bytes(),
        obj.kind,
        profile,
        resolver,
    )?;
    assert_eq!(restored.children.len(), decoded.children.len());
    assert_eq!(restored.owned_refs.len(), decoded.owned_refs.len());
    let from_edt = encode_db_object_row(&restored, spec, profile, compat, resolver)?;
    assert_eq!(from_edt, row, "EDT round trip of {:?}", obj.kind);
    Ok((row, xml))
}

#[test]
fn resource_binary_storage_field_is_a_wrapped_reference() -> Result<()> {
    for &profile in ProfileId::ALL {
        check_resource_storage_field(profile)?;
    }
    Ok(())
}

fn check_resource_storage_field(profile: ProfileId) -> Result<()> {
    let mut resolver = MapResolver::default();
    let target = "InformationRegister.Other";
    resolver.insert(target, id(42));
    let mut register = descriptor(Kind::InformationRegister, 1, profile)?;
    register
        .children
        .push(descriptor(Kind::InformationRegisterResource, 2, profile)?);
    let spec = db_wire_spec(register.kind).unwrap();
    let mut row = encode_db_object_row(
        &register,
        spec,
        profile,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )?;
    let resources = row
        .as_list_mut()
        .unwrap()
        .iter_mut()
        .find(|c| {
            c.at(&[0]).and_then(Brace::as_atom) == Some(info::INFORMATION_REGISTER_RESOURCE_CLASS)
        })
        .unwrap();
    let wrapper = &mut resources.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0];
    wrapper.as_list_mut().unwrap()[6] = Brace::List(vec![Brace::num(1), Brace::uuid(&id(42))]);
    let mut conflicting = wrapper.clone();
    conflicting.as_list_mut().unwrap()[5] = Brace::num(1);
    let decoded = decode_db_object_row(&row, spec, profile, &resolver)?;
    let error = ibcmd_ir::db_object_codec::encode_attribute_item(
        &decoded.children[0],
        profile,
        DbWriteCompat::Legacy8_3_24,
        &resolver,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Example2: binary storage settings require a modern attribute wrapper")
    );
    let (rebuilt, xml) = round_trip(&decoded, profile, &resolver)?;
    assert!(xml.contains(&format!(
        "<BinaryDataStorageLocationUseField>{target}</BinaryDataStorageLocationUseField>"
    )));
    assert!(!xml.contains("<BinaryDataStorageLocationUse>"));
    assert_eq!(rebuilt, row);
    let mut resource = decoded.children[0].clone();
    resource.set(
        basic_register::F_BINARY_DATA_STORAGE_LOCATION_USE,
        IrValue::Enum(Some("DontUse".into())),
    );
    let error = ibcmd_ir::db_object_codec::encode_attribute_item(
        &resource,
        profile,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unmeasured binary storage"));
    let item = Brace::list(vec![conflicting, Brace::num(0)]);
    let owner = ibcmd_ir::typed_value::OwnerContext {
        kind: "InformationRegister",
        full_name: "InformationRegister.Example1",
    };
    let error = ibcmd_ir::db_object_codec::decode_attribute_item(
        &item,
        resource.kind,
        profile,
        owner,
        &resolver,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unmeasured binary storage"));
    Ok(())
}

#[test]
fn chart_and_register_attributes_keep_the_reserved_reference() -> Result<()> {
    use ibcmd_ir::db_object_codec::{decode_attribute_item, encode_attribute_item};
    use ibcmd_ir::typed_value::OwnerContext;

    let resolver = MapResolver::default();
    for &profile in ProfileId::ALL {
        for (kind, parent, tag, arity) in [
            (
                Kind::ChartOfCharacteristicTypesAttribute,
                "ChartOfCharacteristicTypes",
                3,
                8,
            ),
            (
                Kind::InformationRegisterAttribute,
                "InformationRegister",
                5,
                7,
            ),
        ] {
            let full_name = format!("{parent}.Sample");
            let owner = OwnerContext {
                kind: parent,
                full_name: &full_name,
            };
            let encode = |field: &IrObject| {
                encode_attribute_item(field, profile, DbWriteCompat::Modern8_3_27, &resolver)
            };
            let mut row = encode(&descriptor(kind, 2, profile)?)?;
            let wrapper = row.at(&[0]).unwrap().as_list().unwrap();
            assert_eq!(wrapper.len(), arity);
            assert_eq!(wrapper[0], Brace::num(tag));
            assert_eq!(wrapper[arity - 2], Brace::num(0));
            assert_eq!(
                wrapper[arity - 1],
                Brace::list(vec![Brace::num(1), Brace::nil_uuid()])
            );
            let decoded = decode_attribute_item(&row, kind, profile, owner, &resolver)?;
            assert_eq!(encode(&decoded)?, row);
            let wrapper = row.as_list_mut().unwrap()[0].as_list_mut().unwrap();
            wrapper[arity - 1] = Brace::list(vec![Brace::num(1), Brace::uuid(&id(42))]);
            let err = decode_attribute_item(&row, kind, profile, owner, &resolver).unwrap_err();
            assert!(err.to_string().contains("wrapper slot"));
            if kind == Kind::ChartOfCharacteristicTypesAttribute {
                let wrapper = row.as_list_mut().unwrap()[0].as_list_mut().unwrap();
                wrapper[arity - 1] = Brace::list(vec![Brace::num(1), Brace::nil_uuid()]);
                wrapper[arity - 2] = Brace::num(1);
                assert!(decode_attribute_item(&row, kind, profile, owner, &resolver).is_err());
            } else {
                let short = |field: &IrObject| {
                    encode_attribute_item(field, profile, DbWriteCompat::Legacy8_3_24, &resolver)
                };
                short(&decoded)?;
                let mut explicit = decoded;
                explicit.set(
                    basic_register::F_BINARY_DATA_STORAGE_LOCATION_USE,
                    IrValue::Enum(Some("DontUse".into())),
                );
                let error = short(&explicit).unwrap_err().to_string();
                assert!(error.contains("modern attribute wrapper"));
            }
        }
    }
    Ok(())
}

#[test]
fn information_register_adoption_storage_and_filter() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let resolver = MapResolver::default();
        let mut register = descriptor(Kind::InformationRegister, 1, profile)?;
        register.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
        register.set(F_EXTENDED_OBJECT, IrValue::Uuid(id(42)));
        register.set(info::F_PERIODICITY, IrValue::Enum(Some("Day".into())));
        register.set(
            info::F_WRITE_MODE,
            IrValue::Enum(Some("Independent".into())),
        );
        register.set(info::F_MAIN_FILTER_ON_PERIOD, IrValue::Bool(true));
        let mut resource = descriptor(Kind::InformationRegisterResource, 2, profile)?;
        resource.set(
            basic_register::F_BINARY_DATA_STORAGE_LOCATION_USE,
            IrValue::Enum(Some("DontUse".into())),
        );
        let mut dimension = descriptor(Kind::InformationRegisterDimension, 3, profile)?;
        dimension.set(
            info::F_TYPE_REDUCTION_MODE,
            IrValue::Enum(Some("Deny".into())),
        );
        register.children.extend([
            resource,
            dimension,
            descriptor(Kind::InformationRegisterAttribute, 4, profile)?,
        ]);
        let (mut row, xml) = round_trip(&register, profile, &resolver)?;
        assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(xml.contains(&id(42)));
        assert_eq!(xml.matches("<BinaryDataStorageLocationUse>").count(), 1);
        assert!(xml.contains("<TypeReductionMode>Deny</TypeReductionMode>"));
        assert_eq!(row.at(&[1, 18]), Some(&Brace::num(4)));
        let owner = row.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        owner[0] = Brace::num(30);
        owner.truncate(37);
        let spec = db_wire_spec(register.kind).unwrap();
        let legacy = decode_db_object_row(&row, spec, profile, &resolver)?;
        assert_eq!(
            legacy.get(info::F_MAIN_FILTER_ON_PERIOD),
            Some(&IrValue::Bool(true))
        );
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap().pop();
        assert!(decode_db_object_row(&row, spec, profile, &resolver).is_err());
    }
    Ok(())
}

#[test]
fn accounting_length_controls_the_second_tag() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        for (length, tag) in [(0, 21), (1, 22)] {
            let mut register = descriptor(Kind::AccountingRegister, 1, profile)?;
            register.set(accounting::F_PERIOD_ADJUSTMENT_LENGTH, IrValue::Int(length));
            register
                .children
                .push(descriptor(Kind::AccountingRegisterDimension, 2, profile)?);
            let (row, _) = round_trip(&register, profile, &MapResolver::default())?;
            assert_eq!(row.at(&[1, 0]), Some(&Brace::num(tag)));
            assert_eq!(row.at(&[1, 1]) == Some(&Brace::num(tag)), length > 0);
        }
    }
    Ok(())
}

#[test]
fn accounting_attribute_requires_the_reserved_tail_only_in_modern_rows() -> Result<()> {
    use ibcmd_ir::db_object_codec::{decode_attribute_item, encode_attribute_item};
    use ibcmd_ir::typed_value::OwnerContext;

    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let kind = Kind::AccountingRegisterAttribute;
    let field = descriptor(kind, 2, profile)?;
    let owner = OwnerContext {
        kind: "AccountingRegister",
        full_name: "AccountingRegister.Sample",
    };
    for compat in [DbWriteCompat::Legacy8_3_24, DbWriteCompat::Modern8_3_27] {
        let mut row = encode_attribute_item(&field, profile, compat, &resolver)?;
        decode_attribute_item(&row, kind, profile, owner, &resolver)?;
        if compat.is_modern() {
            let wrapper = row.as_list_mut().unwrap()[0].as_list_mut().unwrap();
            *wrapper.last_mut().unwrap() = Brace::num(0);
            let err = decode_attribute_item(&row, kind, profile, owner, &resolver).unwrap_err();
            assert!(err.to_string().contains("wrapper slot"));
        }
    }
    Ok(())
}

#[test]
fn accumulation_wrapper_1443_preserves_attribute_and_resource() -> Result<()> {
    use ibcmd_format_schema::{accumulation_register as accum, basic_feature::F_TYPE};

    fn wrapper(row: &mut Brace) -> &mut Vec<Brace> {
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|item| {
                item.at(&[0]).and_then(Brace::as_atom)
                    == Some(accum::ACCUMULATION_REGISTER_ATTRIBUTE_CLASS)
            })
            .unwrap();
        collection.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap()
    }

    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let mut register = descriptor(Kind::AccumulationRegister, 1, profile)?;
    let mut resource = descriptor(Kind::AccumulationRegisterResource, 2, profile)?;
    resource.set(F_NAME, IrValue::Str("Amount".into()));
    resource.set(
        F_TYPE,
        IrValue::TypePattern(ibcmd_restructure::brace::parse_row(
            br#"{"Pattern",{"N",15,2,0}}"#,
        )?),
    );
    register.children.push(resource);
    let mut child = descriptor(Kind::AccumulationRegisterAttribute, 3, profile)?;
    child.set(F_NAME, IrValue::Str("Quantity".into()));
    child.set(
        F_TYPE,
        IrValue::TypePattern(ibcmd_restructure::brace::parse_row(
            br#"{"Pattern",{"N",10,0,0}}"#,
        )?),
    );
    register.children.push(child);
    let spec = db_wire_spec(register.kind).unwrap();
    let mut row = encode_db_object_row(
        &register,
        spec,
        profile,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )?;
    row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[0] = Brace::num(26);
    let render = |row: &Brace| {
        let object = decode_db_object_row(row, spec, profile, &resolver)?;
        encode_metadata_xml_with_resolver(&object, profile, &resolver)
    };
    for (index, indexing) in [
        (0, "DontIndex"),
        (1, "Index"),
        (2, "IndexWithAdditionalOrder"),
    ] {
        for (search, full_text) in [(0, "DontUse"), (1, "Use")] {
            let fields = wrapper(&mut row);
            fields.truncate(2);
            fields[0] = Brace::num(3);
            fields.extend([index, search].map(Brace::num));
            let expected = render(&row)?;
            wrapper(&mut row)[0] = Brace::num(2);
            let actual = render(&row)?;
            assert_eq!(actual, expected);
            let resource = actual
                .split_once("<Resource uuid=")
                .unwrap()
                .1
                .split_once("</Resource>")
                .unwrap()
                .0;
            assert!(resource.contains("<Name>Amount</Name>"));
            let attribute = actual
                .split_once("<Attribute uuid=")
                .unwrap()
                .1
                .split_once("</Attribute>")
                .unwrap()
                .0;
            assert!(attribute.contains("<Name>Quantity</Name>"));
            let ty = attribute
                .split_once("<Type>")
                .unwrap()
                .1
                .split_once("</Type>")
                .unwrap()
                .0;
            assert_eq!(
                ty.split_whitespace().collect::<String>(),
                concat!(
                    "<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers>",
                    "<v8:Digits>10</v8:Digits><v8:FractionDigits>0</v8:FractionDigits>",
                    "<v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>"
                )
            );
            assert!(attribute.contains(&format!("<Indexing>{indexing}</Indexing>")));
            assert!(attribute.contains(&format!("<FullTextSearch>{full_text}</FullTextSearch>")));
        }
    }
    wrapper(&mut row).push(Brace::num(0));
    let error = render(&row).unwrap_err();
    assert!(format!("{error:#}").contains("unsupported attribute wrapper revision 2 with 5 slots"));
    Ok(())
}

#[test]
fn accumulation_resource_revision_four_preserves_the_full_xml() -> Result<()> {
    use ibcmd_format_schema::{accumulation_register as accum, basic_feature::F_TYPE};

    fn wrapper(row: &mut Brace) -> &mut Vec<Brace> {
        let resources = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|item| {
                item.at(&[0]).and_then(Brace::as_atom)
                    == Some(accum::ACCUMULATION_REGISTER_RESOURCE_CLASS)
            })
            .unwrap();
        resources.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap()
    }

    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    for adopted in [false, true] {
        let mut register = descriptor(Kind::AccumulationRegister, 1, profile)?;
        if adopted {
            register.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
            register.set(F_EXTENDED_OBJECT, IrValue::Uuid(id(42)));
        }
        let mut resource = descriptor(Kind::AccumulationRegisterResource, 2, profile)?;
        resource.set(F_NAME, IrValue::Str("Amount".into()));
        resource.set(
            F_TYPE,
            IrValue::TypePattern(ibcmd_restructure::brace::parse_row(
                br#"{"Pattern",{"N",15,2,0}}"#,
            )?),
        );
        register.children.push(resource);
        let spec = db_wire_spec(register.kind).unwrap();
        let mut row = encode_db_object_row(
            &register,
            spec,
            profile,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )?;
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[0] = Brace::num(26);
        assert_eq!(wrapper(&mut row)[0], Brace::num(5));
        let render = |row: &Brace| {
            let object = decode_db_object_row(row, spec, profile, &resolver)?;
            encode_metadata_xml_with_resolver(&object, profile, &resolver)
        };
        let expected = render(&row)?;
        assert!(expected.contains("<Name>Amount</Name>"));
        wrapper(&mut row)[0] = Brace::num(4);
        assert_eq!(render(&row)?, expected);
        wrapper(&mut row).push(Brace::num(0));
        let error = render(&row).unwrap_err();
        assert!(
            format!("{error:#}").contains("unsupported attribute wrapper revision 4 with 4 slots")
        );
    }
    Ok(())
}

#[test]
fn accumulation_calculation_and_recalculation() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut resolver = MapResolver::default();
        let mut accumulation = descriptor(Kind::AccumulationRegister, 1, profile)?;
        accumulation
            .children
            .push(descriptor(Kind::AccumulationRegisterDimension, 2, profile)?);
        round_trip(&accumulation, profile, &resolver)?;
        let mut register = descriptor(Kind::CalculationRegister, 3, profile)?;
        let mut recalc = descriptor(Kind::Recalculation, 4, profile)?;
        let mut dimension = descriptor(Kind::RecalculationDimension, 5, profile)?;
        let owner_dimension = descriptor(Kind::CalculationRegisterDimension, 6, profile)?;
        let reference = "CalculationRegister.Example3.Dimension.Example6";
        resolver.insert(reference, &owner_dimension.uuid);
        dimension.set(
            ibcmd_format_schema::calculation_register::F_REGISTER_DIMENSION,
            IrValue::Ref(reference.into()),
        );
        dimension.set(
            ibcmd_format_schema::calculation_register::F_LEADING_REGISTER_DATA,
            IrValue::RefList(vec![reference.into()]),
        );
        register.children.push(owner_dimension);
        recalc.children.push(dimension);
        resolver.insert(
            "CalculationRegister.Example3.Recalculation.Example4",
            &recalc.uuid,
        );
        register.owned_refs.push(OwnedChildRefIr {
            kind: recalc.kind,
            xml_tag: "Recalculation".into(),
            short_name: recalc.name().into(),
            uuid: recalc.uuid.clone(),
        });
        let (_, xml) = round_trip(&register, profile, &resolver)?;
        assert!(xml.contains("<Recalculation>Example4</Recalculation>"));
        register.children.push(recalc.clone());
        let mdo = ibcmd_ir::edt_codec::encode_edt_mdo_with_resolver(&register, profile, &resolver)?;
        assert_eq!(mdo.matches("<recalculations").count(), 1);
        let edt = ibcmd_ir::edt_codec::decode_edt_mdo_with_resolver(
            mdo.as_bytes(),
            register.kind,
            profile,
            &resolver,
        )?;
        let child = edt
            .children
            .iter()
            .find(|c| c.kind == Kind::Recalculation)
            .unwrap();
        assert_eq!(child.name(), recalc.name());
        assert_eq!(
            child.children[0].get(ibcmd_format_schema::calculation_register::F_REGISTER_DIMENSION),
            recalc.children[0].get(ibcmd_format_schema::calculation_register::F_REGISTER_DIMENSION)
        );
        assert_eq!(edt.owned_refs[0].uuid, recalc.uuid);
        let owner_xml = encode_metadata_xml_with_resolver(&edt, profile, &resolver)?;
        assert_eq!(owner_xml.matches("<Recalculation").count(), 1);
        assert!(owner_xml.contains("<Recalculation>Example4</Recalculation>"));
        let (_, xml) = round_trip(&recalc, profile, &resolver)?;
        assert!(xml.contains("RecalculationRecord.Example3.Example4"));
    }
    Ok(())
}

#[test]
fn external_data_source_with_table_cube_and_inline_function() -> Result<()> {
    use ibcmd_format_schema::external_data_source as eds;
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut resolver = MapResolver::default();
        let mut root = descriptor(Kind::ExternalDataSource, 1, profile)?;
        let mut table = descriptor(Kind::ExternalDataSourceTable, 2, profile)?;
        let mut cube = descriptor(Kind::ExternalDataSourceCube, 3, profile)?;
        for child in [&table, &cube] {
            resolver.insert(
                format!(
                    "ExternalDataSource.Example1.{}.{}",
                    child.kind.xml_name(),
                    child.name()
                ),
                &child.uuid,
            );
            root.owned_refs.push(OwnedChildRefIr {
                kind: child.kind,
                xml_tag: child.kind.xml_name().into(),
                short_name: child.name().into(),
                uuid: child.uuid.clone(),
            });
        }
        let mut function = descriptor(Kind::ExternalDataSourceFunction, 4, profile)?;
        function.set(
            eds::F_FUNCTION_EXPRESSION,
            IrValue::Str("CURRENT_TIMESTAMP".into()),
        );
        root.children.push(function);
        let (_, xml) = round_trip(&root, profile, &resolver)?;
        assert!(xml.contains("<ExpressionInDataSource>CURRENT_TIMESTAMP</ExpressionInDataSource>"));
        assert!(xml.contains("<Table>Example2</Table>"));
        assert!(xml.contains("<Cube>Example3</Cube>"));
        let mut field = descriptor(Kind::ExternalDataSourceField, 5, profile)?;
        field.set(
            eds::F_FIELD_NAME_IN_DATA_SOURCE,
            IrValue::Str("order_id".into()),
        );
        let field_name = "ExternalDataSource.Example1.Table.Example2.Field.Example5";
        resolver.insert(field_name, &field.uuid);
        table.children.push(field);
        table.set(
            eds::F_KEY_FIELDS,
            IrValue::FieldRefList(vec![field_name.into()]),
        );
        table.set(
            eds::F_UNFILLED_PARENT_VALUE,
            IrValue::TypedValue(ibcmd_ir::ir::TypedValueIr::String("root".into())),
        );
        let (row, xml) = round_trip(&table, profile, &resolver)?;
        let other = "ExternalDataSource.Example1.Table.Other.Field.Example5";
        resolver.insert(other, id(50));
        let spec = db_wire_spec(table.kind).unwrap();
        // A successful name lookup alone does not prove ownership. Both
        // wrapped lists must use this table's fields, just like KeyFields.
        for property in [
            ibcmd_format_schema::basic_db_object::F_INPUT_BY_STRING,
            ibcmd_format_schema::basic_db_object::F_DATA_LOCK_FIELDS,
        ] {
            let mut with_list = table.clone();
            with_list.set(property, IrValue::FieldRefList(vec![field_name.into()]));
            let encode = |input: &IrObject| {
                encode_db_object_row(input, spec, profile, DbWriteCompat::Modern8_3_27, &resolver)
            };
            let local = encode(&with_list)?;
            let decoded = decode_db_object_row(&local, spec, profile, &resolver)?;
            assert_eq!(decoded.get(property), with_list.get(property));
            with_list.set(property, IrValue::FieldRefList(vec![other.into()]));
            assert!(
                encode(&with_list)
                    .unwrap_err()
                    .to_string()
                    .contains(property.0)
            );
        }
        // The key UUID precedes the field declaration. Change just the key.
        let foreign = ibcmd_restructure::brace::serialize(&row).replacen(&id(5), &id(50), 1);
        let foreign = ibcmd_restructure::brace::parse_row(foreign.as_bytes())?;
        let err = decode_db_object_row(&foreign, spec, profile, &resolver).unwrap_err();
        assert!(err.to_string().contains("KeyFields"));
        table.set(eds::F_KEY_FIELDS, IrValue::FieldRefList(vec![other.into()]));
        let err = encode_db_object_row(
            &table,
            spec,
            profile,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )
        .unwrap_err();
        assert!(err.to_string().contains("KeyFields"));
        assert!(xml.contains("ExternalDataSourceTableRef.Example1.Example2"));
        assert!(xml.contains("<NameInDataSource>order_id</NameInDataSource>"));
        cube.children.push(descriptor(
            Kind::ExternalDataSourceCubeDimension,
            6,
            profile,
        )?);
        cube.children.push(descriptor(
            Kind::ExternalDataSourceCubeResource,
            7,
            profile,
        )?);
        let (_, xml) = round_trip(&cube, profile, &resolver)?;
        assert!(xml.contains("ExternalDataSourceCubeManager.Example1.Example3"));
        let unsupported = xml.replace(
            "<Name>Example7</Name>",
            "<Name>Example7</Name><LinkByType><xr:DataPath>Example6</xr:DataPath></LinkByType>",
        );
        let error = decode_metadata_xml_with_resolver(
            unsupported.as_bytes(),
            cube.kind,
            profile,
            true,
            &resolver,
        )
        .unwrap_err();
        assert!(error.to_string().contains("LinkByType"));
        let edt = ibcmd_ir::edt_codec::encode_edt_mdo_with_resolver(&cube, profile, &resolver)?;
        let linked = edt.replace(
            "<name>Example7</name>",
            "<name>Example7</name><linkByType><field>Example6</field></linkByType>",
        );
        assert_ne!(edt, linked);
        let error = ibcmd_ir::edt_codec::decode_edt_mdo_with_resolver(
            linked.as_bytes(),
            cube.kind,
            profile,
            &resolver,
        )
        .unwrap_err();
        assert!(error.to_string().contains("LinkByType"));
    }
    Ok(())
}

#[test]
fn edt_owners_retain_generated_types_and_non_default_properties() -> Result<()> {
    use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        for kind in [
            Kind::InformationRegister,
            Kind::AccumulationRegister,
            Kind::AccountingRegister,
            Kind::CalculationRegister,
            Kind::ExternalDataSource,
        ] {
            let mut object = descriptor(kind, 1, profile)?;
            if kind == Kind::InformationRegister {
                object.set(info::F_PERIODICITY, IrValue::Enum(Some("Month".into())));
            }
            let (row, xml) = round_trip(&object, profile, &MapResolver::default())?;
            let ir = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                kind,
                profile,
                true,
                &MapResolver::default(),
            )?;
            let mdo = encode_edt_mdo(&ir, profile)?;
            let restored = decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
            assert_eq!(restored.name(), object.name());
            assert_eq!(restored.generated_types, object.generated_types);
            let rebuilt = encode_db_object_row(
                &restored,
                db_wire_spec(kind).unwrap(),
                profile,
                DbWriteCompat::Modern8_3_27,
                &MapResolver::default(),
            )?;
            assert_eq!(rebuilt, row, "{mdo}");
        }
    }
    Ok(())
}

#[test]
fn historical_accounting_register_rev21_short_tuple_projects_period_default() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let register = descriptor(Kind::AccountingRegister, 1, profile)?;
    let (row, _) = round_trip(&register, profile, &resolver)?;
    let spec = db_wire_spec(Kind::AccountingRegister).unwrap();
    let mut short = row.clone();
    let owner = short.as_list_mut().unwrap()[1].as_list_mut().unwrap();
    assert_eq!(owner.len(), 30);
    owner.truncate(29);
    owner[0] = Brace::num(21);
    let decoded = decode_db_object_row(&short, spec, profile, &resolver)?;
    assert_eq!(
        decoded
            .get(accounting::F_PERIOD_ADJUSTMENT_LENGTH)
            .and_then(IrValue::as_int),
        Some(0)
    );
    Ok(())
}

#[test]
fn historical_accounting_register_rev21_short_tuple_accepts_empty_standard_attributes() -> Result<()>
{
    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let register = descriptor(Kind::AccountingRegister, 1, profile)?;
    let (row, _) = round_trip(&register, profile, &resolver)?;
    let spec = db_wire_spec(Kind::AccountingRegister).unwrap();
    let mut short = row.clone();
    let owner = short.as_list_mut().unwrap()[1].as_list_mut().unwrap();
    assert_eq!(owner.len(), 30);
    owner.truncate(29);
    owner[0] = Brace::num(21);
    owner[24] = ibcmd_restructure::brace::parse_row(b"{1,{1,0}}")?;
    let decoded = decode_db_object_row(&short, spec, profile, &resolver)?;
    assert_eq!(
        decoded
            .get(accounting::F_PERIOD_ADJUSTMENT_LENGTH)
            .and_then(IrValue::as_int),
        Some(0)
    );
    let rendered = encode_metadata_xml_with_resolver(&decoded, profile, &resolver)?;
    assert_eq!(rendered.matches("<xr:StandardAttribute ").count(), 11);
    Ok(())
}

#[test]
fn accounting_standard_attributes_distinguish_absent_empty_and_unmeasured() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let register = descriptor(Kind::AccountingRegister, 1, profile)?;
    let (mut row, xml) = round_trip(&register, profile, &resolver)?;
    assert!(!xml.contains("<StandardAttributes>"));
    let spec = db_wire_spec(register.kind).unwrap();
    row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[24] =
        ibcmd_restructure::brace::parse_row(b"{1,{1,0}}")?;
    let restored = decode_db_object_row(&row, spec, profile, &resolver)?;
    let rendered = encode_metadata_xml_with_resolver(&restored, profile, &resolver)?;
    assert_eq!(rendered.matches("<xr:StandardAttribute ").count(), 11);
    assert!(rendered.contains("ExtDimensionType3"));
    row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[20] = Brace::num(1);
    assert!(decode_db_object_row(&row, spec, profile, &resolver).is_err());
    Ok(())
}

/// The oldest measured register and field revisions omit history, totals and
/// type reduction. They must be read directly, without a rewritten row.
#[test]
fn historical_information_register_defaults_follow_the_stored_layout() -> Result<()> {
    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let mut register = descriptor(Kind::InformationRegister, 1, profile)?;
    for (index, kind) in [
        Kind::InformationRegisterDimension,
        Kind::InformationRegisterResource,
        Kind::InformationRegisterAttribute,
    ]
    .into_iter()
    .enumerate()
    {
        register
            .children
            .push(descriptor(kind, 2 + index, profile)?);
    }
    let (mut row, _) = round_trip(&register, profile, &resolver)?;
    let spec = db_wire_spec(register.kind).unwrap();
    let owner = row.as_list_mut().unwrap()[1].as_list_mut().unwrap();
    owner[0] = Brace::num(27);
    owner.truncate(34);
    for (class, revision, arity) in [
        (info::INFORMATION_REGISTER_ATTRIBUTE_CLASS, 2, 4),
        (info::INFORMATION_REGISTER_RESOURCE_CLASS, 5, 4),
        (info::INFORMATION_REGISTER_DIMENSION_CLASS, 6, 7),
    ] {
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| entry.at(&[0]).and_then(Brace::as_atom) == Some(class))
            .unwrap();
        let wrapper = collection.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap();
        wrapper[0] = Brace::num(revision);
        wrapper.truncate(arity);
    }
    let legacy = decode_db_object_row(&row, spec, profile, &resolver)?;
    let xml = encode_metadata_xml_with_resolver(&legacy, profile, &resolver)?;
    assert!(xml.contains("<DataHistory>DontUse</DataHistory>"));
    assert_eq!(xml.matches("<DataHistory>Use</DataHistory>").count(), 3);
    assert!(xml.contains("<TypeReductionMode>TransformValues</TypeReductionMode>"));
    assert!(!xml.contains("BinaryDataStorageLocationUse"));
    Ok(())
}

#[test]
fn edt_child_values_round_trip_with_their_register_bindings() -> Result<()> {
    use ibcmd_format_schema::external_data_source as eds;
    use ibcmd_ir::edt_codec::{decode_edt_inline_entity, encode_edt_inline_entity};
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        for (kind, tag, field, value) in [
            (
                Kind::InformationRegisterDimension,
                "dimensions",
                info::F_TYPE_REDUCTION_MODE,
                IrValue::Enum(Some("Deny".to_owned())),
            ),
            (
                Kind::InformationRegisterResource,
                "resources",
                basic_register::F_BINARY_DATA_STORAGE_LOCATION_USE,
                IrValue::Enum(Some("DontUse".to_owned())),
            ),
            (
                Kind::ExternalDataSourceField,
                "fields",
                eds::F_FIELD_NAME_IN_DATA_SOURCE,
                IrValue::Str("order_id".to_owned()),
            ),
            (
                Kind::ExternalDataSourceFunction,
                "functions",
                eds::F_FUNCTION_EXPRESSION,
                IrValue::Str("CURRENT_TIMESTAMP".to_owned()),
            ),
        ] {
            let mut child = descriptor(kind, 1, profile)?;
            child.set(field, value.clone());
            let xml = encode_edt_inline_entity(&child, profile, tag, "")?;
            let imported = decode_edt_inline_entity(xml.as_bytes(), kind, profile)?;
            assert_eq!(imported.get(field), Some(&value), "{xml}");
        }
    }
    Ok(())
}

#[test]
fn information_register_dimension_follows_compatibility() -> Result<()> {
    use ibcmd_ir::db_object_codec::encode_attribute_item;
    let profile = ProfileId::V8_3_27;
    let dimension = descriptor(Kind::InformationRegisterDimension, 3, profile)?;
    for (compat, tag, arity) in [
        (DbWriteCompat::Legacy8_3_24, "9", 8),
        (DbWriteCompat::Modern8_3_27, "10", 9),
    ] {
        let item = encode_attribute_item(&dimension, profile, compat, &MapResolver::default())?;
        let wrapper = item.at(&[0]).unwrap().as_list().unwrap();
        assert_eq!(wrapper[0].as_atom(), Some(tag));
        assert_eq!(wrapper.len(), arity);
    }
    Ok(())
}

#[test]
fn accumulation_wrapper_1438_preserves_dimension_and_resource() -> Result<()> {
    use ibcmd_format_schema::{accumulation_register as accum, basic_feature::F_TYPE};

    fn wrapper(row: &mut Brace) -> &mut Vec<Brace> {
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|item| {
                item.at(&[0]).and_then(Brace::as_atom)
                    == Some(accum::ACCUMULATION_REGISTER_DIMENSION_CLASS)
            })
            .unwrap();
        collection.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap()
    }

    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    for adopted in [false, true] {
        let mut register = descriptor(Kind::AccumulationRegister, 1, profile)?;
        if adopted {
            register.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
            register.set(F_EXTENDED_OBJECT, IrValue::Uuid(id(42)));
        }
        let mut resource = descriptor(Kind::AccumulationRegisterResource, 2, profile)?;
        resource.set(F_NAME, IrValue::Str("Amount".into()));
        resource.set(
            F_TYPE,
            IrValue::TypePattern(ibcmd_restructure::brace::parse_row(
                br#"{"Pattern",{"N",15,2,0}}"#,
            )?),
        );
        register.children.push(resource);
        let mut child = descriptor(Kind::AccumulationRegisterDimension, 3, profile)?;
        child.set(F_NAME, IrValue::Str("Position".into()));
        child.set(
            F_TYPE,
            IrValue::TypePattern(ibcmd_restructure::brace::parse_row(
                br#"{"Pattern",{"N",10,0,0}}"#,
            )?),
        );
        register.children.push(child);
        let spec = db_wire_spec(register.kind).unwrap();
        let mut row = encode_db_object_row(
            &register,
            spec,
            profile,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )?;
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[0] = Brace::num(26);
        let fields = wrapper(&mut row);
        assert_eq!(fields[0].as_atom(), Some("8"));
        fields.truncate(2);
        fields.extend([0, 0, 1, 1].map(Brace::num));
        let render = |row: &Brace| {
            let object = decode_db_object_row(row, spec, profile, &resolver)?;
            encode_metadata_xml_with_resolver(&object, profile, &resolver)
        };
        let expected = render(&row)?;
        assert!(expected.contains("<Name>Amount</Name>"));
        assert!(expected.contains("<Dimension uuid="));
        assert!(expected.contains("<Name>Position</Name>"));
        assert!(expected.contains("<Resource uuid="));
        wrapper(&mut row)[0] = Brace::num(6);
        assert_eq!(render(&row)?, expected);
        for index in 2..6 {
            let previous = wrapper(&mut row)[index].clone();
            wrapper(&mut row)[index] = Brace::num(if index < 4 { 1 } else { 0 });
            let error = render(&row).unwrap_err();
            assert!(format!("{error:#}").contains("unmeasured revision 6 dimension"));
            wrapper(&mut row)[index] = previous;
        }
        wrapper(&mut row).push(Brace::num(0));
        let error = render(&row).unwrap_err();
        assert!(
            format!("{error:#}").contains("unsupported attribute wrapper revision 6 with 7 slots")
        );
    }
    Ok(())
}
