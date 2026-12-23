//! Missing names must not silently erase an entire Configuration inventory.
use super::*;

#[test]
fn unresolved_configuration_child_refuses_root_instead_of_omitting_inventory() {
    use ibcmd_metadata_model::metadata_model::{
        brace::serialize_row,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::compatibility,
    };

    let (row, context) = super::configuration_interface_pair_tests::fixture("2.21", "Taxi", true);
    let raw = serialize_row(&row);
    let full_ctx = ExportContext {
        names: NameIndex::from_config_index(&context.index),
        version: "2.21".to_owned(),
        compat: compatibility(&context),
    };
    let complete = export_descriptor("Configuration", &raw, &full_ctx).unwrap();
    assert!(complete.contains("<CommonForm>LayoutWitness</CommonForm>"));

    let mut incomplete_names = NameIndex::default();
    for (name, entry) in &context.index.objects {
        if entry.kind != "CommonForm" {
            incomplete_names.insert_name(&entry.uuid, name);
        }
    }
    let incomplete_ctx = ExportContext {
        names: incomplete_names,
        version: "2.21".to_owned(),
        compat: compatibility(&context),
    };
    assert!(export_descriptor("Configuration", &raw, &incomplete_ctx).is_err());
}

#[test]
fn interface_preflight_uses_production_root_classification() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, serialize};
    use ibcmd_schema::interface::InterfaceLayout as Layout;
    const ID: &str = "10000000-0000-4000-8000-000000000559";
    fn declare(tree: &mut Brace) -> bool {
        let Some(items) = tree.as_list_mut() else {
            return false;
        };
        if items.len() == 2
            && items[0].as_atom() == Some(Layout::FAMILY_UUID)
            && items[1].as_atom() == Some("0")
        {
            items[1] = Brace::num(1);
            items.push(Brace::uuid(ID));
            return true;
        }
        items.iter_mut().any(declare)
    }
    let (mut tree, context) =
        super::configuration_interface_pair_tests::fixture("2.21", "Taxi", true);
    assert!(declare(&mut tree));
    let id = &context.index.configuration_uuid.unwrap();
    let root = metadata_text_row_from_text(id, serialize(&tree)).unwrap();
    let missing = validate_interface_descriptors(std::slice::from_ref(&root)).unwrap_err();
    assert!(missing.to_string().contains("missing Interface descriptor"));
    let text = format!(
        r#"{{1,{{8,0,{{3,{{1,0,{ID}}},"OwnInterface",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},1}},0}}"#
    );
    let interface = metadata_text_row_from_text(ID, text).unwrap();
    let invalid = validate_interface_descriptors(&[root, interface]).unwrap_err();
    assert!(
        invalid
            .to_string()
            .contains("unsupported Interface descriptor")
    );

    let mut six = tree;
    let members = six.as_list_mut().unwrap();
    let count = members[2].as_atom().unwrap().parse::<usize>().unwrap();
    assert!(count > 1);
    members.remove(3 + count - 1);
    members[2] = Brace::num((count - 1) as i64);
    let six_root = metadata_text_row_from_text(id, serialize(&six)).unwrap();
    let missing_six = validate_interface_descriptors(std::slice::from_ref(&six_root)).unwrap_err();
    assert!(
        missing_six
            .to_string()
            .contains("missing Interface descriptor"),
        "{missing_six:#}"
    );
}

#[test]
fn interface_preflight_matches_uuid_descriptors_without_case_sensitivity() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, serialize};
    use ibcmd_schema::interface::InterfaceLayout as Layout;
    const ID: &str = "10000000-0000-4000-8000-0000000005ab";
    fn declare(tree: &mut Brace) -> bool {
        let Some(items) = tree.as_list_mut() else {
            return false;
        };
        if items.len() == 2
            && items[0].as_atom() == Some(Layout::FAMILY_UUID)
            && items[1].as_atom() == Some("0")
        {
            items[1] = Brace::num(1);
            items.push(Brace::uuid(ID));
            return true;
        }
        items.iter_mut().any(declare)
    }
    let (mut tree, context) =
        super::configuration_interface_pair_tests::fixture("2.21", "Taxi", true);
    assert!(declare(&mut tree));
    let id = &context.index.configuration_uuid.unwrap();
    let root = metadata_text_row_from_text(id, serialize(&tree)).unwrap();
    let text = format!(
        r#"{{1,{{7,{},{{3,{{1,0,{ID}}},"OwnInterface",{{1,"en","Own title"}},"Own comment",0,0,00000000-0000-0000-0000-000000000000,0}},1}},0}}"#,
        0
    );
    let interface = metadata_text_row_from_text(&ID.to_ascii_uppercase(), text).unwrap();
    validate_interface_descriptors(&[root, interface]).unwrap();
}

#[test]
fn legacy_form_root_sharing_the_interface_class_is_not_an_interface() {
    // Legacy configurations store a form's root record under the same numeric
    // class as the Interface descriptor. The preflight must leave such a row to
    // the form decoder instead of failing the whole export.
    let text = concat!(
        "{1,{7,{3,{1,0,10000000-0000-4000-8000-000000000001},\"ФормаСписка\",",
        "{1,\"ru\",\"Форма списка\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0},0},0}"
    );
    let row = metadata_text_row_from_text("10000000-0000-4000-8000-000000000001", text.to_owned())
        .unwrap();
    validate_interface_descriptors(&[row]).unwrap();
}
