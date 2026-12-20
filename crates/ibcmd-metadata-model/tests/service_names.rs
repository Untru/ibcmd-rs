//! The first name-index pass precedes the scan of separately stored forms and templates.
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::MapResolver;
use ibcmd_ir::brace_codec::{
    decode_filter_criterion_row, decode_settings_storage_row, encode_filter_criterion_row,
    encode_settings_storage_row,
};
use ibcmd_ir::edt_codec::decode_edt_mdo;
use ibcmd_metadata_model::metadata_model::export::object_names;

const PROFILE: ProfileId = ProfileId::V8_3_27;
const OWNER: &str = "10000000-0000-4000-8000-000000000001";
const FORM: &str = "10000000-0000-4000-8000-000000000002";
const COMMAND: &str = "10000000-0000-4000-8000-000000000003";
const TEMPLATE: &str = "10000000-0000-4000-8000-000000000004";
const MANAGER: &str = "10000000-0000-4000-8000-000000000005";
const LIST: &str = "10000000-0000-4000-8000-000000000006";

#[test]
fn filter_criterion_names_include_inline_commands_before_forms_are_indexed() {
    let source = format!(
        r#"<FilterCriterion uuid="{OWNER}"><name>ByOwner</name>
        <forms>List</forms>
        <commands uuid="{COMMAND}"><name>Run</name><group>NavigationPanelOrdinary</group></commands>
    </FilterCriterion>"#
    );
    let mut owner =
        decode_edt_mdo(source.as_bytes(), ObjectKind::FilterCriterion, PROFILE).unwrap();
    owner.set_generated_type("Manager", MANAGER, "10000000-0000-4000-8000-000000000007");
    owner.set_generated_type("List", LIST, "10000000-0000-4000-8000-000000000008");
    let mut resolver = MapResolver::default();
    resolver.insert("FilterCriterion.ByOwner.Form.List", FORM);
    let row = encode_filter_criterion_row(&owner, PROFILE, &resolver).unwrap();
    let names = object_names("FilterCriterion", &row).unwrap();
    assert_eq!(names.uuid, OWNER);
    assert_eq!(names.full_name, "FilterCriterion.ByOwner");
    assert_eq!(
        names.children,
        [("FilterCriterion.ByOwner.Command.Run".into(), COMMAND.into())]
    );
    assert_eq!(names.types[0].type_id, MANAGER);
    assert_eq!(names.types[1].type_id, LIST);
    assert!(decode_filter_criterion_row(&row, PROFILE, &MapResolver::default()).is_err());
    let decoded = decode_filter_criterion_row(&row, PROFILE, &resolver).unwrap();
    assert_eq!(decoded.owned_refs[0].short_name, "List");
}

#[test]
fn settings_storage_names_do_not_need_its_forms_or_templates() {
    let source = format!(
        r#"<SettingsStorage uuid="{OWNER}"><name>Storage</name>
        <defaultSaveForm>SettingsStorage.Storage.Form.Save</defaultSaveForm>
        <forms>Save</forms><templates>Layout</templates>
    </SettingsStorage>"#
    );
    let mut owner =
        decode_edt_mdo(source.as_bytes(), ObjectKind::SettingsStorage, PROFILE).unwrap();
    owner.set_generated_type("Manager", MANAGER, "10000000-0000-4000-8000-000000000007");
    let mut resolver = MapResolver::default();
    resolver.insert("SettingsStorage.Storage.Form.Save", FORM);
    resolver.insert("SettingsStorage.Storage.Template.Layout", TEMPLATE);
    let row = encode_settings_storage_row(&owner, PROFILE, &resolver).unwrap();
    let names = object_names("SettingsStorage", &row).unwrap();
    assert_eq!(names.uuid, OWNER);
    assert_eq!(names.full_name, "SettingsStorage.Storage");
    assert!(names.children.is_empty());
    assert_eq!(names.types[0].type_id, MANAGER);
    let mut forms_only = MapResolver::default();
    forms_only.insert("SettingsStorage.Storage.Form.Save", FORM);
    assert!(decode_settings_storage_row(&row, PROFILE, &forms_only).is_err());
    let decoded = decode_settings_storage_row(&row, PROFILE, &resolver).unwrap();
    assert_eq!(decoded.owned_refs.len(), 2);
}

#[test]
fn only_ordinary_session_parameter_identities_can_declare_separation() {
    use ibcmd_metadata_model::metadata_model::{
        brace::parse_row, simple::export::declared_session_parameter,
    };
    for tag in [1, 0] {
        let stored =
            r#"{1,{1,{2,{1,{TAG,0,OWNER},"TenantKey",{0},"",0,0},{"Pattern",{"N",10,0,0}}}},0}"#
                .replace("TAG", &tag.to_string())
                .replace("OWNER", OWNER);
        let row = parse_row(stored.as_bytes()).unwrap();
        assert!(
            ibcmd_ir::brace_codec::decode_session_parameter_row(
                &row,
                PROFILE,
                &MapResolver::default()
            )
            .is_ok()
        );
        assert_eq!(declared_session_parameter(&row).is_ok(), tag == 1);
    }
}
