use super::*;

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    all: bool,
    members: &MemberSource,
) {
    let owned_fields = members.exchange_owned_fields;
    let edge_fields = members.exchange_edge_fields;
    let invalid_section_index = members.exchange_invalid_section_index;
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/ExchangePlans"
    ));
    let mut paths = if all {
        std::fs::read_dir(&public)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>()
    } else {
        vec![public.join("CovTemplate.xml")]
    };
    paths.sort();
    if edge_fields {
        for (path, bytes) in files
            .iter_mut()
            .filter(|(path, _)| path.ends_with("CommonAttributes/CovAutoUse_Use.xml"))
        {
            let _ = path;
            *bytes = Arc::new(
                String::from_utf8(bytes.as_ref().clone())
                    .unwrap()
                    .replace(
                        "<Indexing>DontIndex</Indexing>",
                        "<Indexing>Index</Indexing>",
                    )
                    .into_bytes(),
            );
        }
    }
    let mut children = String::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        if owned_fields && name == "CovTemplate" {
            let mut children = String::new();
            for (i,(name,pattern)) in [
                ("NodeText",r#"<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"#),
                ("NodeFlag",r#"<v8:Type>xs:boolean</v8:Type>"#),
                ("NodeAmount",r#"<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>10</v8:Digits><v8:FractionDigits>2</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>"#),
                ("NodeMoment",r#"<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>"#),
                ("NodeRef",r#"<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>"#),
                ("NodeChoice",r#"<v8:Type>xs:string</v8:Type><v8:Type>xs:boolean</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"#),
            ].into_iter().enumerate() {
                let mut attribute=attribute_xml(&Uuid::from_u128(0x817000+i as u128).to_string(),name,false);
                let begin=attribute.find("<Type>").unwrap();let end=begin+attribute[begin..].find("</Type>").unwrap()+"</Type>".len();
                attribute.replace_range(begin..end,&format!("<Type>{pattern}</Type>"));
                if i!=0 {attribute=attribute.replace(r#"<FillValue xsi:type="xs:string"/>"#,r#"<FillValue xsi:nil="true"/>"#);}
                if edge_fields && i<2 {attribute=attribute.replace("<Indexing>DontIndex</Indexing>",if i==0{"<Indexing>IndexWithAdditionalOrder</Indexing>"}else{"<Indexing>Index</Indexing>"});}
                children.push_str(&attribute);
            }
            if edge_fields {
                for (i,(name,pattern)) in [
                    ("NodeFixed",r#"<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers>"#),
                    ("NodeLong",r#"<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"#),
                    ("NodeUuid",r#"<v8:Type>v8:UUID</v8:Type>"#),
                    ("NodeStorage",r#"<v8:Type>v8:ValueStorage</v8:Type>"#),
                    ("NodeMultiple",r#"<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type><v8:Type>cfg:DocumentRef.CovTemplate</v8:Type>"#),
                ].into_iter().enumerate(){
                    let mut attribute=attribute_xml(&Uuid::from_u128(0x817020+i as u128).to_string(),name,false);
                    let start=attribute.find("<Type>").unwrap();let end=start+attribute[start..].find("</Type>").unwrap()+"</Type>".len();attribute.replace_range(start..end,&format!("<Type>{pattern}</Type>"));
                    attribute=attribute.replace(r#"<FillValue xsi:type="xs:string"/>"#,r#"<FillValue xsi:nil="true"/>"#);
                    children.push_str(&attribute);
                }
            }
            let section = section_xml("ExchangePlans", "CovTemplate", 0x817100, 5, false)
                .replace("DocumentTabularSection", "ExchangePlanTabularSection");
            let section = if invalid_section_index {
                section
                    .replace("<v8:Length>12</v8:Length>", "<v8:Length>0</v8:Length>")
                    .replace(
                        "<Indexing>DontIndex</Indexing>",
                        "<Indexing>Index</Indexing>",
                    )
            } else {
                section
            };
            children.push_str(&section);
            let mut text = String::from_utf8(bytes).unwrap();
            if edge_fields {
                text = text.replace(
                    "<CodeAllowedLength>Variable</CodeAllowedLength>",
                    "<CodeAllowedLength>Fixed</CodeAllowedLength>",
                );
            }
            let replaced = text.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{children}</ChildObjects>"),
            );
            assert_ne!(
                text, replaced,
                "public ExchangePlan XML child envelope changed"
            );
            bytes = replaced.into_bytes();
        }
        files.push((
            source.join("ExchangePlans").join(path.file_name().unwrap()),
            Arc::new(bytes),
        ));
        children.push_str(&format!("<ExchangePlan>{name}</ExchangePlan>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn exchange_plan_refuses_aliased_generated_pairs_and_invalid_xdto_names() {
    use ibcmd_metadata_model::metadata_model::{brace::parse_row_strict, export::object_names};
    use ibcmd_restructure::{initial::InitialDateTime, service_cache::TYPE_SET_ORDER};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(false),
                exchange_owned_fields: true,
                ..Default::default()
            },
        );
        let id = descriptor_names(&input, "ExchangePlan").remove(0);
        let plain = String::from_utf8(inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        let names =
            object_names("ExchangePlan", &parse_row_strict(plain.as_bytes()).unwrap()).unwrap();
        assert_eq!(names.types.len(), 7);
        let root = &names.types[0];
        let section = names
            .types
            .iter()
            .find(|slot| slot.category == "TabularSection")
            .unwrap();
        let row = names
            .types
            .iter()
            .find(|slot| slot.category == "TabularSectionRow")
            .unwrap();
        let mutations = [
            plain.replace(&root.value_id, &root.type_id),
            plain.replace(&root.value_id, &Uuid::nil().to_string()),
            plain.replace(&section.value_id, &root.value_id),
            plain.replace(&row.value_id, &section.value_id),
            plain.replace(&row.value_id, TYPE_SET_ORDER[0]),
            plain.replace(&row.value_id, &id),
            plain.replace("\"CovTemplate\"", "\"Cov Template\""),
            plain.replace("\"Rows\"", "\"1Rows\""),
        ];
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let clock = Some(InitialDateTime::new([2026, 12, 2, 12, 0, 0]).unwrap());
        let mut admitted = Vec::new();
        for (case, mutated) in mutations.into_iter().enumerate() {
            assert_ne!(mutated, plain);
            let mut candidate = input.clone();
            candidate
                .staged_rows
                .insert(id.clone(), deflate(mutated.as_bytes()).unwrap());
            regenerate_versions(&mut candidate);
            if ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
                &candidate, &opts, clock,
            )
            .is_ok()
            {
                admitted.push(case);
            }
        }
        assert!(
            admitted.is_empty(),
            "{profile:?} admitted invalid generated identity or XDTO name cases {admitted:?}"
        );
    }
}

#[test]
fn exchange_plan_refuses_indexed_unlimited_section_field() {
    let profile = BootstrapProfile::Platform83;
    let input = member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            exchange_plans: Some(false),
            exchange_owned_fields: true,
            exchange_invalid_section_index: true,
            ..Default::default()
        },
    );
    let opts = BootstrapOptions {
        profile,
        ..options()
    };
    let clock =
        Some(ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 2, 12, 0, 0]).unwrap());
    let error =
        ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(&input, &opts, clock)
            .expect_err("indexed unlimited section must be refused");
    assert!(
        format!("{error:#}").contains("unindexable unlimited field"),
        "{error:#}"
    );
}

#[test]
fn exchange_plan_refuses_inconsistent_counted_collections_and_based_on() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_restructure::descriptor::{Coll, layout};
    use ibcmd_restructure_engine::restructure::caches::slots::RecordMap;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(false),
                exchange_owned_fields: true,
                common_attributes: Some(common_attributes::Mode::Automatic),
                ..Default::default()
            },
        );
        let id = descriptor_names(&input, "ExchangePlan").remove(0);
        let tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        let layout = layout("ExchangePlan").unwrap();
        let attr_class = layout
            .collections
            .iter()
            .find_map(|(class, c)| matches!(c, Coll::Children("Attribute", _)).then_some(*class))
            .unwrap();
        let section_class = layout
            .collections
            .iter()
            .find_map(|(class, c)| matches!(c, Coll::TabularSections { .. }).then_some(*class))
            .unwrap();
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let clock = Some(
            ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 2, 12, 0, 0]).unwrap(),
        );
        let mut admitted = Vec::new();
        for case in 0..6 {
            let mut changed = tree.clone();
            let Brace::List(fields) = &mut changed else {
                unreachable!()
            };
            if case == 0 {
                fields[2] = Brace::num(fields.len() as i64 - 2);
            } else if case == 1 || case == 2 {
                let attr = fields
                    .iter_mut()
                    .find(|node| {
                        node.as_list()
                            .and_then(|list| list.first())
                            .and_then(Brace::as_atom)
                            == Some(attr_class)
                    })
                    .unwrap();
                let Brace::List(values) = attr else {
                    unreachable!()
                };
                values[1] = Brace::num(if case == 1 { 0 } else { values.len() as i64 });
            } else if case == 3 || case == 4 {
                let section = fields
                    .iter_mut()
                    .find(|node| {
                        node.as_list()
                            .and_then(|list| list.first())
                            .and_then(Brace::as_atom)
                            == Some(section_class)
                    })
                    .unwrap();
                let Brace::List(section) = section else {
                    unreachable!()
                };
                let Brace::List(item) = &mut section[2] else {
                    unreachable!()
                };
                let Brace::List(attrs) = &mut item[2] else {
                    unreachable!()
                };
                attrs[1] = Brace::num(if case == 3 { 0 } else { attrs.len() as i64 });
            } else {
                let Brace::List(owner) = &mut fields[1] else {
                    unreachable!()
                };
                let tag = owner[0].as_atom().unwrap().parse().unwrap();
                let map = RecordMap::new("ExchangePlan", tag).unwrap();
                owner[map.names["BasedOn"]] =
                    Brace::List(vec![Brace::num(0), Brace::num(0), Brace::num(7)]);
            }
            let mut candidate = input.clone();
            candidate
                .staged_rows
                .insert(id.clone(), deflate(&serialize_row(&changed)).unwrap());
            regenerate_versions(&mut candidate);
            match ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
                &candidate, &opts, clock,
            ) {
                Ok(_) => admitted.push(case),
                Err(error) if case == 5 => assert!(
                    format!("{error:#}").contains("malformed exchange plan BasedOn"),
                    "{error:#}"
                ),
                Err(_) => {}
            }
        }
        assert!(
            admitted.is_empty(),
            "{profile:?} admitted malformed descriptor counts/references {admitted:?}"
        );
    }
}

#[test]
fn exchange_node_fixed_and_lob_defaults_and_shared_indexes_are_typed() {
    use ibcmd_restructure::initial::{InitialDateTime, InitialValue};
    use ibcmd_restructure::schema::SqlType;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(false),
                exchange_owned_fields: true,
                exchange_edge_fields: true,
                common_attributes: Some(common_attributes::Mode::Automatic),
                own_attributes: true,
                line_length: Some(5),
                ..Default::default()
            },
        );
        let output = ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
            Some(InitialDateTime::new([2026, 12, 2, 12, 30, 0]).unwrap()),
        )
        .unwrap();
        let node = output
            .initial_rows
            .iter()
            .find(|group| group.table().starts_with("_Node"))
            .unwrap();
        let value = |name: &str| {
            let at = node
                .columns()
                .iter()
                .position(|column| column.name == name)
                .unwrap();
            &node.rows()[0][at]
        };
        assert_eq!(value("_Code"), &InitialValue::EmptyFixedString);
        assert!(
            node.columns()
                .iter()
                .any(|column| column.sql_type == SqlType::NVarCharMax)
        );
        assert!(node.rows()[0].contains(&InitialValue::UndefinedValueStorage));
        assert!(node.rows()[0].contains(&InitialValue::ZeroReferenceType));
        let common_id = Uuid::from_u128(0x820002).to_string();
        let common_field = output.names.number_of(&common_id, "Fld").unwrap();
        let common_index = output.names.number_of(&common_id, "ByField").unwrap();
        let schema = output
            .schema
            .named(node.table().trim_start_matches('_'))
            .unwrap();
        assert!(
            schema
                .indexes()
                .unwrap()
                .iter()
                .any(|index| index.name == format!("ByField{common_index}")
                    && index.fields == [format!("Fld{common_field}"), "ID".to_owned()])
        );
        let indexed = output
            .names
            .number_of(&Uuid::from_u128(0x817000).to_string(), "Fld")
            .unwrap();
        assert!(schema.indexes().unwrap().iter().any(|index| index.name
            == format!("ByFieldFld{indexed}")
            && index.fields
                == [
                    format!("Fld{indexed}"),
                    "Description".to_owned(),
                    "ID".to_owned(),
                    "Marked".to_owned()
                ]));
    }
}

#[test]
fn initial_exchange_node_owns_native_defaults_and_shared_common_field() {
    use ibcmd_restructure::initial::{InitialDateTime, InitialValue};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(false),
                exchange_owned_fields: true,
                common_attributes: Some(common_attributes::Mode::Automatic),
                own_attributes: true,
                line_length: Some(5),
                ..Default::default()
            },
        );
        let output = ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
            Some(InitialDateTime::new([2026, 12, 2, 12, 30, 0]).unwrap()),
        )
        .unwrap();
        let id = descriptor_names(&input, "ExchangePlan").remove(0);
        let number = output.names.number_of(&id, "Node").unwrap();
        let node = output
            .initial_rows
            .iter()
            .find(|group| group.table() == format!("_Node{number}"))
            .unwrap();
        assert_eq!(
            &node.rows()[0][9..],
            [
                InitialValue::EmptyString,
                InitialValue::Boolean(false),
                InitialValue::ZeroDecimal,
                InitialValue::EmptyDateTime,
                InitialValue::Reference([0; 16]),
                InitialValue::UndefinedType,
                InitialValue::Boolean(false),
                InitialValue::EmptyString,
                InitialValue::EmptyString
            ]
        );
        let common = output
            .names
            .number_of(&Uuid::from_u128(0x820002).to_string(), "Fld")
            .unwrap();
        assert!(
            node.columns()
                .iter()
                .any(|column| column.name == format!("_Fld{common}"))
        );
        let section = output
            .names
            .number_of(&Uuid::from_u128(0x817100).to_string(), "VT")
            .unwrap();
        let section_name = format!("_Node{number}_VT{section}");
        assert!(
            output
                .created_tables
                .iter()
                .any(|table| table.name == section_name)
        );
        assert!(
            !output
                .initial_rows
                .iter()
                .any(|group| group.table() == section_name)
        );
    }
}

#[test]
fn initial_exchange_plans_create_owned_node_relations_and_current_node_records() {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for all in [false, true] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    exchange_plans: Some(all),
                    own_attributes: true,
                    line_length: Some(5),
                    ..Default::default()
                },
            );
            let plan = match ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
                Some(
                    ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 2, 12, 0, 0])
                        .unwrap(),
                ),
            ) {
                Ok(plan) => plan,
                Err(error) => {
                    refusals.push(format!("{profile:?}/all={all}: {error:#}"));
                    continue;
                }
            };
            let ids = descriptor_names(&input, "ExchangePlan");
            assert!(!ids.is_empty());
            assert_eq!(plan.initial_rows.len(), ids.len());
            if all {
                assert!(
                    plan.created_tables
                        .iter()
                        .any(|table| table.name == "_ConfigChngR")
                );
                assert!(
                    plan.created_tables
                        .iter()
                        .any(|table| table.name == "_ConfigChngR_ExtProps")
                );
            }
            for id in ids {
                let number = plan
                    .names
                    .number_of(&id, "Node")
                    .expect("exchange plan has a native Node number");
                let name = format!("_Node{number}");
                let table = plan
                    .created_tables
                    .iter()
                    .find(|table| table.name == name)
                    .expect("node relation");
                let group = plan
                    .initial_rows
                    .iter()
                    .find(|group| group.table() == name)
                    .expect("current node seed");
                group.validate(table).unwrap();
                assert_eq!(group.rows().len(), 1);
            }
        }
    }
    assert!(
        refusals.is_empty(),
        "exchange plan must be fully planned: {}",
        refusals.join("; ")
    );
}

#[test]
fn exchange_plan_content_binds_exact_change_registration_tables_and_refuses_drift() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                exchange_plans: Some(false),
                own_attributes: true,
                line_length: Some(5),
                ..Default::default()
            },
        );
        let exchange = descriptor_names(&input, "ExchangePlan").remove(0);
        let catalog = descriptor_names(&input, "Catalog").remove(0);
        let document = descriptor_names(&input, "Document").remove(0);
        let key = format!("{exchange}.1");
        let plain = format!("\u{feff}{{2,2,{catalog},1,{document},0,0}}");
        input
            .staged_rows
            .insert(key.clone(), deflate(plain.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let date = Some(
            ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 2, 10, 30, 0]).unwrap(),
        );
        let planned =
            ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(&input, &opts, date)
                .unwrap();
        for (id, kind) in [(&catalog, "Reference"), (&document, "Document")] {
            let number = planned
                .names
                .number_of(id, &format!("{kind}ChngR"))
                .unwrap();
            let table = planned
                .created_tables
                .iter()
                .find(|table| table.name == format!("_{kind}ChngR{number}"))
                .unwrap();
            assert_eq!(
                table
                    .columns
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>(),
                ["_NodeTRef", "_NodeRRef", "_MessageNo", "_IDRRef"]
            );
            assert!(
                !planned
                    .initial_rows
                    .iter()
                    .any(|group| group.table() == table.name)
            );
        }
        let body = planned
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::CACHE_C77BC206)
            .unwrap();
        assert_eq!(
            inflate(&body.bytes).unwrap(),
            format!("\u{feff}{{0,\r\n{{1,{exchange},2,{catalog},1,{document},0}}\r\n}}")
                .into_bytes()
        );
        let repeated =
            ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(&input, &opts, date)
                .unwrap();
        assert_eq!(planned.initial_rows, repeated.initial_rows);
        let fresh = BootstrapOptions {
            profile,
            mobile_generation: Uuid::new_v4(),
            ..options()
        };
        let fresh =
            ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(&input, &fresh, date)
                .unwrap();
        assert_ne!(fresh.initial_rows, planned.initial_rows);
        assert!(
            plan(&input, &opts).is_err(),
            "must not assign an invented Node clock"
        );
        for bad in [
            format!("{{2,1,{catalog},9,0}}"),
            format!("{{2,2,{catalog},1,{catalog},0,0}}"),
            format!("{{2,1,{exchange},1,0}}"),
            format!("{{2,1,{catalog},1,1,{document},2}}"),
            format!("{{2,4,{catalog},1,0}}"),
        ] {
            let mut malformed = input.clone();
            malformed
                .staged_rows
                .insert(key.clone(), deflate(bad.as_bytes()).unwrap());
            assert!(
                ibcmd_restructure_engine::restructure::bootstrap::plan_with_clock(
                    &malformed, &opts, date
                )
                .is_err()
            );
        }
    }
}
