use ibcmd_compiler_families::compiler::bodies::{
    command_interface::{
        CommandInterfaceModel, command_interface_plaintext, parse_command_interface_plaintext,
    },
    interface_assets::{
        ClientApplicationInterfaceModel, ClientApplicationNode, ClientApplicationPanelDef,
        client_application_interface_plaintext, home_page_work_area_plaintext,
        parse_client_application_interface_plaintext, parse_home_page_work_area_plaintext,
    },
};
use ibcmd_core::identity::ObjectUuid;
use std::path::PathBuf;

fn uuid(value: &str) -> ObjectUuid {
    ObjectUuid::parse(value).unwrap()
}

#[test]
fn public_native_home_page_shapes_roundtrip_through_the_shared_model() {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/external/home_page");
    for fixture in [
        "one_column",
        "one_column_top",
        "one_column_v85",
        "two_equal",
        "two_equal_bottom",
        "two_variable",
    ] {
        let plain = std::fs::read(root.join(fixture).join("stored.txt")).unwrap();
        let model = parse_home_page_work_area_plaintext(&plain).unwrap();
        assert_eq!(
            model,
            parse_home_page_work_area_plaintext(&home_page_work_area_plaintext(&model).unwrap())
                .unwrap()
        );
        assert!(!model.left_column.is_empty(), "{fixture}");
    }
}

#[test]
fn client_interface_retains_nested_nodes_and_declared_panel_definitions() {
    let id = uuid("11111111-1111-4111-8111-111111111111");
    let panel = uuid("22222222-2222-4222-8222-222222222222");
    // A standard-tag record with an unlisted UUID is a measured native
    // case: export omits it, but admission must retain its declared bytes.
    let definition = ClientApplicationPanelDef {
        id: panel,
        standard: true,
        representation: Some("4"),
    };
    let model = ClientApplicationInterfaceModel {
        top: vec![ClientApplicationNode::Group {
            id,
            children: vec![ClientApplicationNode::Panel {
                id,
                uuid: panel,
                height: 7,
            }],
        }],
        left: Vec::new(),
        bottom: Vec::new(),
        panel_defs: vec![definition.clone(), definition],
    };
    let plain = client_application_interface_plaintext(&model).unwrap();
    assert_eq!(
        parse_client_application_interface_plaintext(&plain).unwrap(),
        model
    );
}

#[test]
fn interface_assets_refuse_incomplete_counts_unknown_records_and_trailing_fields() {
    for plain in [
        "{1,0,999,0,2}",
        "{1,999,0,0,2}",
        "{1,0,0,0,2,9}",
        "{1,0,0,0,2}{0}",
        "{1,0,0,0}",
    ] {
        assert!(
            parse_home_page_work_area_plaintext(plain.as_bytes()).is_err(),
            "{plain}"
        );
    }
    let empty = ClientApplicationInterfaceModel {
        top: Vec::new(),
        left: Vec::new(),
        bottom: Vec::new(),
        panel_defs: Vec::new(),
    };
    let plain = client_application_interface_plaintext(&empty).unwrap();
    for plain in [
        b"{1}".to_vec(),
        [plain.as_slice(), b"{0}"].concat(),
        plain[..plain.len() - 1].to_vec(),
        b"{1,{0,1,{0,999}},{0,2,{0,0}},{0,3,{0,0}},{0,4,{0,0}},0}".to_vec(),
    ] {
        assert!(parse_client_application_interface_plaintext(&plain).is_err());
    }
    assert!(parse_command_interface_plaintext(b"{7,1,18446744073709551615}").is_err());
}

#[test]
fn command_interface_counts_are_bounded_by_the_input_not_a_fixed_item_ceiling() {
    let model = CommandInterfaceModel {
        subsystems_order: vec![uuid("11111111-1111-4111-8111-111111111111"); 100_001],
        ..Default::default()
    };
    let plain = command_interface_plaintext(&model).unwrap();
    assert_eq!(
        parse_command_interface_plaintext(&plain).unwrap().model(),
        &model
    );
}

#[test]
fn the_measured_legacy_visibility_only_interface_is_a_complete_shape() {
    for plain in [
        br#"{7,0,0,0,0}"#.as_slice(),
        br#"{7,1,1,{0},{0,{0,{"B",1},0}},0,0,0}"#.as_slice(),
    ] {
        let body = parse_command_interface_plaintext(plain).unwrap();
        assert!(body.model().commands_placement.is_empty());
        assert_eq!(
            parse_command_interface_plaintext(&command_interface_plaintext(body.model()).unwrap())
                .unwrap()
                .model(),
            body.model()
        );
    }
    for plain in [
        "{7,0,0,0}",
        "{7,0,0,0,0,0}",
        "{7,1,1,{0},{0,{0,{\"B\",1},0}},0,0,1}",
    ] {
        assert!(parse_command_interface_plaintext(plain.as_bytes()).is_err());
    }
}
