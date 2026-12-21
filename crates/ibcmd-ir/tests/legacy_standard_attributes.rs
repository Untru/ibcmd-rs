//! Legacy StandardAttribute bags from older CF metadata revisions.
//!
//! The corpus layouts 8/19 .. 14/25 omit fields that were not yet serialized
//! or store the history/search enums as `{"U"}`.  Platform 8.3.27 exports the
//! corresponding XML defaults; these tests pin those defaults without using a
//! private configuration.

use anyhow::Result;
use ibcmd_format_schema::basic_db_object::STANDARD_ATTRIBUTE_CLASS_ID;
use ibcmd_format_schema::standard_attribute_bag as bag;
use ibcmd_ir::ir::{DbWriteCompat, MapResolver, StandardAttributeIr, TypedValueIr};
use ibcmd_ir::typed_value::{
    OwnerContext, decode_standard_attributes_brace, encode_standard_attributes_brace,
    write_standard_attributes_xml,
};
use ibcmd_restructure::brace::Brace;

fn modern_bag(name: &str) -> Brace {
    let attr = StandardAttributeIr {
        name: name.to_owned(),
        link_by_type: None,
        fill_checking: "DontCheck".to_owned(),
        multi_line: false,
        fill_from_filling_value: false,
        create_on_input: "Auto".to_owned(),
        type_reduction_mode: Some("TransformValues".to_owned()),
        max_value: TypedValueIr::Undefined,
        tool_tip: Vec::new(),
        extended_edit: false,
        format: Vec::new(),
        choice_form: String::new(),
        quick_choice: "Auto".to_owned(),
        choice_history_on_input: "Auto".to_owned(),
        edit_format: Vec::new(),
        password_mode: false,
        data_history: "Use".to_owned(),
        mark_negatives: false,
        min_value: TypedValueIr::Undefined,
        synonym: Vec::new(),
        comment: String::new(),
        full_text_search: "Use".to_owned(),
        choice_parameter_links: Vec::new(),
        fill_value: TypedValueIr::Undefined,
        mask: String::new(),
        choice_parameters: Vec::new(),
    };
    let resolver = MapResolver::default();
    let root = if name == "Owner" {
        encode_standard_attributes_brace(
            &[attr],
            &[("Owner", -5)],
            "Catalog",
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )
    } else {
        encode_standard_attributes_brace(
            &[attr],
            &[("Active", -5)],
            "InformationRegister",
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )
    }
    .expect("modern standard attribute");
    let body = root
        .as_list()
        .and_then(|r| r.get(1))
        .and_then(Brace::as_list)
        .expect("body");
    body.get(4).expect("bag").clone()
}

fn key_position(items: &[Brace], key: &str) -> Option<usize> {
    (2..items.len())
        .step_by(2)
        .find(|&i| items[i].as_atom() == Some(key))
}

fn remove_key(bag_node: &mut Brace, key: &str) {
    let items = bag_node.as_list_mut().expect("bag list");
    let pos = key_position(items, key).expect("key present");
    items.drain(pos..pos + 2);
    let count = (items.len() - 2) / 2;
    items[1] = Brace::num(count as i64);
}

fn set_key(bag_node: &mut Brace, key: &str, value: Brace) {
    let items = bag_node.as_list_mut().expect("bag list");
    let pos = key_position(items, key).expect("key present");
    items[pos + 1] = value;
}

fn set_undefined(bag_node: &mut Brace, key: &str) {
    set_key(bag_node, key, Brace::List(vec![Brace::Str("U".to_owned())]));
}

fn set_rev(bag_node: &mut Brace, rev: i64) {
    let items = bag_node.as_list_mut().expect("bag list");
    items[0] = Brace::num(rev);
}

fn standard_attributes_node(bag_node: Brace, marker: i64) -> Brace {
    let marker_node = Brace::List(vec![Brace::num(marker)]);
    let body = Brace::List(vec![
        Brace::num(1),
        Brace::num(1),
        marker_node,
        Brace::uuid(STANDARD_ATTRIBUTE_CLASS_ID),
        bag_node,
    ]);
    Brace::List(vec![Brace::num(1), body])
}

#[test]
fn legacy_bag_layouts_decode_to_platform_defaults() -> Result<()> {
    let resolver = MapResolver::default();
    let layouts: &[(&str, i64, &[&str], &[&str])] = &[
        (
            "8/19",
            8,
            &[
                bag::KEY_FILL_FROM_FILLING_VALUE,
                bag::KEY_CREATE_ON_INPUT,
                bag::KEY_TYPE_REDUCTION_MODE,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
                bag::KEY_FILL_VALUE,
            ],
            &[],
        ),
        (
            "8/20",
            8,
            &[
                bag::KEY_FILL_FROM_FILLING_VALUE,
                bag::KEY_CREATE_ON_INPUT,
                bag::KEY_TYPE_REDUCTION_MODE,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
            ],
            &[],
        ),
        (
            "8/21",
            8,
            &[
                bag::KEY_CREATE_ON_INPUT,
                bag::KEY_TYPE_REDUCTION_MODE,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
            ],
            &[],
        ),
        (
            "8/22",
            8,
            &[
                bag::KEY_TYPE_REDUCTION_MODE,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
            ],
            &[bag::KEY_CREATE_ON_INPUT],
        ),
        (
            "8/23",
            8,
            &[bag::KEY_TYPE_REDUCTION_MODE, bag::KEY_DATA_HISTORY],
            &[bag::KEY_CREATE_ON_INPUT, bag::KEY_CHOICE_HISTORY_ON_INPUT],
        ),
        (
            "8/24",
            8,
            &[bag::KEY_TYPE_REDUCTION_MODE],
            &[
                bag::KEY_CREATE_ON_INPUT,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
            ],
        ),
        (
            "9/22",
            9,
            &[
                bag::KEY_TYPE_REDUCTION_MODE,
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                bag::KEY_DATA_HISTORY,
            ],
            &[],
        ),
        (
            "9/23",
            9,
            &[bag::KEY_TYPE_REDUCTION_MODE, bag::KEY_DATA_HISTORY],
            &[],
        ),
        (
            "11/23",
            11,
            &[bag::KEY_TYPE_REDUCTION_MODE, bag::KEY_DATA_HISTORY],
            &[],
        ),
        (
            "12/23",
            12,
            &[bag::KEY_TYPE_REDUCTION_MODE, bag::KEY_DATA_HISTORY],
            &[],
        ),
        (
            "12/24",
            12,
            &[bag::KEY_TYPE_REDUCTION_MODE],
            &[bag::KEY_DATA_HISTORY],
        ),
        ("13/24", 13, &[bag::KEY_TYPE_REDUCTION_MODE], &[]),
        ("13/25", 13, &[], &[bag::KEY_TYPE_REDUCTION_MODE]),
        ("14/25", 14, &[], &[]),
    ];
    for (label, rev, removed, sentinels) in layouts {
        let mut bag_node = modern_bag("Active");
        for key in *removed {
            remove_key(&mut bag_node, key);
        }
        for key in *sentinels {
            set_undefined(&mut bag_node, key);
        }
        set_rev(&mut bag_node, *rev);
        let node = standard_attributes_node(bag_node, -5);
        let attrs = decode_standard_attributes_brace(
            &node,
            &[("Active", -5)],
            OwnerContext {
                kind: "InformationRegister",
                full_name: "InformationRegister.Legacy",
            },
            &resolver,
        )?;
        assert_eq!(attrs.len(), 1, "{label}");
        let attr = &attrs[0];
        assert!(!attr.fill_from_filling_value, "{label}");
        assert_eq!(attr.create_on_input, "Auto", "{label}");
        assert_eq!(
            attr.type_reduction_mode.as_deref(),
            Some("TransformValues"),
            "{label}"
        );
        assert_eq!(attr.choice_history_on_input, "Auto", "{label}");
        assert_eq!(attr.data_history, "Use", "{label}");
        assert_eq!(attr.fill_value, TypedValueIr::Undefined, "{label}");
        let mut xml = String::new();
        write_standard_attributes_xml(&mut xml, "", "StandardAttributes", &attrs, &resolver)?;
        assert!(
            xml.contains("<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>"),
            "{label}"
        );
        assert!(
            xml.contains("<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>"),
            "{label}"
        );
        assert!(
            xml.contains("<xr:DataHistory>Use</xr:DataHistory>"),
            "{label}"
        );
        assert!(
            xml.contains("<xr:CreateOnInput>Auto</xr:CreateOnInput>"),
            "{label}"
        );
        assert!(
            xml.contains("<xr:FillFromFillingValue>false</xr:FillFromFillingValue>"),
            "{label}"
        );
    }
    Ok(())
}

#[test]
fn catalog_owner_legacy_missing_type_reduction_mode_uses_deny() -> Result<()> {
    let resolver = MapResolver::default();
    let mut bag_node = modern_bag("Owner");
    remove_key(&mut bag_node, bag::KEY_TYPE_REDUCTION_MODE);
    set_rev(&mut bag_node, 13);
    let node = standard_attributes_node(bag_node, -5);
    let attrs = decode_standard_attributes_brace(
        &node,
        &[("Owner", -5)],
        OwnerContext {
            kind: "Catalog",
            full_name: "Catalog.Legacy",
        },
        &resolver,
    )?;
    assert_eq!(attrs.len(), 1);
    assert_eq!(attrs[0].type_reduction_mode.as_deref(), Some("Deny"));
    let mut xml = String::new();
    write_standard_attributes_xml(&mut xml, "", "StandardAttributes", &attrs, &resolver)?;
    assert!(xml.contains("<xr:TypeReductionMode>Deny</xr:TypeReductionMode>"));
    assert!(!xml.contains("<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>"));
    Ok(())
}

#[test]
fn empty_string_fill_value_normalizes_to_nil() -> Result<()> {
    let resolver = MapResolver::default();
    let mut bag_node = modern_bag("Active");
    set_key(
        &mut bag_node,
        bag::KEY_FILL_VALUE,
        Brace::List(vec![Brace::str("S"), Brace::str("")]),
    );
    set_rev(&mut bag_node, 8);
    let node = standard_attributes_node(bag_node, -5);
    let attrs = decode_standard_attributes_brace(
        &node,
        &[("Active", -5)],
        OwnerContext {
            kind: "InformationRegister",
            full_name: "InformationRegister.Legacy",
        },
        &resolver,
    )?;
    assert_eq!(attrs.len(), 1);
    assert_eq!(attrs[0].fill_value, TypedValueIr::Undefined);
    let mut xml = String::new();
    write_standard_attributes_xml(&mut xml, "", "StandardAttributes", &attrs, &resolver)?;
    assert!(xml.contains("<xr:FillValue xsi:nil=\"true\"/>"), "{xml}");
    assert!(
        !xml.contains("<xr:FillValue xsi:type=\"xs:string\"/>"),
        "{xml}"
    );
    Ok(())
}

#[test]
fn empty_fill_value_respects_the_owner_of_an_order_and_numeric_exchange_counters() -> Result<()> {
    let resolver = MapResolver::default();
    for (kind, name, marker, expected) in [
        (
            "ChartOfAccounts",
            "Order",
            -17,
            TypedValueIr::String(String::new()),
        ),
        ("Enum", "Order", -3, TypedValueIr::Undefined),
        ("ExchangePlan", "ReceivedNo", -10, TypedValueIr::Undefined),
        ("ExchangePlan", "SentNo", -9, TypedValueIr::Undefined),
    ] {
        let mut bag_node = modern_bag("Active");
        set_key(
            &mut bag_node,
            bag::KEY_FILL_VALUE,
            Brace::List(vec![Brace::str("S"), Brace::str("")]),
        );
        let attrs = decode_standard_attributes_brace(
            &standard_attributes_node(bag_node, marker),
            &[(name, marker)],
            OwnerContext {
                kind,
                full_name: &format!("{kind}.Sample"),
            },
            &resolver,
        )?;
        assert_eq!(attrs[0].fill_value, expected, "{kind}.{name}");
    }
    Ok(())
}

#[test]
fn empty_string_fill_value_preserves_string_valued_attribute() -> Result<()> {
    let resolver = MapResolver::default();
    let mut bag_node = modern_bag("Active");
    set_key(
        &mut bag_node,
        bag::KEY_FILL_VALUE,
        Brace::List(vec![Brace::str("S"), Brace::str("")]),
    );
    set_rev(&mut bag_node, 14);
    let node = standard_attributes_node(bag_node, -3);
    let attrs = decode_standard_attributes_brace(
        &node,
        &[("Description", -3)],
        OwnerContext {
            kind: "Catalog",
            full_name: "Catalog.Legacy",
        },
        &resolver,
    )?;
    assert_eq!(attrs.len(), 1);
    assert_eq!(attrs[0].fill_value, TypedValueIr::String(String::new()));
    let mut xml = String::new();
    write_standard_attributes_xml(&mut xml, "", "StandardAttributes", &attrs, &resolver)?;
    assert!(
        xml.contains("<xr:FillValue xsi:type=\"xs:string\"/>"),
        "{xml}"
    );
    assert!(!xml.contains("<xr:FillValue xsi:nil=\"true\"/>"), "{xml}");
    Ok(())
}

#[test]
fn fill_from_filling_value_accepts_undefined_sentinel() -> Result<()> {
    let resolver = MapResolver::default();
    let mut bag_node = modern_bag("Active");
    set_undefined(&mut bag_node, bag::KEY_FILL_FROM_FILLING_VALUE);
    set_rev(&mut bag_node, 8);
    let node = standard_attributes_node(bag_node, -5);
    let attrs = decode_standard_attributes_brace(
        &node,
        &[("Active", -5)],
        OwnerContext {
            kind: "InformationRegister",
            full_name: "InformationRegister.Legacy",
        },
        &resolver,
    )?;
    assert_eq!(attrs.len(), 1);
    assert!(!attrs[0].fill_from_filling_value);
    let mut xml = String::new();
    write_standard_attributes_xml(&mut xml, "", "StandardAttributes", &attrs, &resolver)?;
    assert!(
        xml.contains("<xr:FillFromFillingValue>false</xr:FillFromFillingValue>"),
        "{xml}"
    );
    Ok(())
}

#[test]
fn pre_revision_13_data_history_projects_as_use_and_validates_enum() -> Result<()> {
    let resolver = MapResolver::default();
    let data_history = |code: i64| {
        Brace::List(vec![
            Brace::str("#"),
            Brace::uuid(bag::WRAPPER_DATA_HISTORY),
            Brace::List(vec![
                Brace::uuid(bag::WRAPPER_DATA_HISTORY),
                Brace::num(code),
            ]),
        ])
    };
    for (revision, code, expected) in [
        (8, 0, Some("Use")),
        (8, 1, Some("Use")),
        (12, 0, Some("Use")),
        (12, 1, Some("Use")),
        (13, 0, Some("DontUse")),
        (13, 1, Some("Use")),
        (14, 0, Some("DontUse")),
    ] {
        let mut bag_node = modern_bag("Active");
        set_key(&mut bag_node, bag::KEY_DATA_HISTORY, data_history(code));
        set_rev(&mut bag_node, revision);
        let node = standard_attributes_node(bag_node, -5);
        let attrs = decode_standard_attributes_brace(
            &node,
            &[("Active", -5)],
            OwnerContext {
                kind: "InformationRegister",
                full_name: "InformationRegister.Legacy",
            },
            &resolver,
        )?;
        assert_eq!(
            attrs[0].data_history,
            expected.unwrap(),
            "rev={revision} code={code}"
        );
    }
    // A malformed present enum code must still fail closed.
    for revision in [8, 12, 13] {
        let mut bag_node = modern_bag("Active");
        set_key(&mut bag_node, bag::KEY_DATA_HISTORY, data_history(2));
        set_rev(&mut bag_node, revision);
        let node = standard_attributes_node(bag_node, -5);
        assert!(
            decode_standard_attributes_brace(
                &node,
                &[("Active", -5)],
                OwnerContext {
                    kind: "InformationRegister",
                    full_name: "InformationRegister.Legacy",
                },
                &resolver,
            )
            .is_err(),
            "rev={revision} code=2 must be rejected"
        );
    }
    Ok(())
}
