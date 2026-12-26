//! Selected File import stages one owner, its fresh stamp and copied service rows.
use super::{
    BootstrapProfile::Platform85, ConfigurationSnapshot, SourceAssetRegistry, SourceAssetRole,
    StoredRow, file_common_module,
};
use crate::{mssql_config_apply::first_route_tests::stage_profile, snapshot::StoredTimestamp};
use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_common_module_descriptor_blob;
use ibcmd_module_blob::{
    pack_module_blob_bytes_base_free, patch_versions_blob_bytes, unpack_module_blob_text,
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;

const MODULE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/file-infobase/tiny-source/CommonModules/ФайловаяБазаПроверка.xml"
));

fn edited_module() -> String {
    MODULE.replace(
        "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>",
        "<ClientOrdinaryApplication>false</ClientOrdinaryApplication>",
    )
}

fn replace_bytes(row: &mut StoredRow, bytes: Vec<u8>) {
    row.data_size = bytes.len() as u64;
    row.bytes = bytes;
}

fn selected(xml: &str, edit_body: bool) -> ConfigurationSnapshot {
    let mut seed = stage_profile(true);
    let now = StoredTimestamp::File([0; 7]);
    for row in seed
        .staged
        .iter_mut()
        .chain(&mut seed.params)
        .chain(&mut seed.files)
    {
        row.creation = now.clone();
        row.modified = now.clone();
    }
    let mut source = crate::portable::plan_first(
        &seed,
        &BootstrapOptions {
            profile: Platform85,
            ..Default::default()
        },
        &now,
    )
    .unwrap()
    .output()
    .clone();
    let active = |name: &str| {
        source
            .active
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .clone()
    };
    let owner = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes())
        .unwrap()
        .uuid;
    let mut descriptor = active(&owner);
    let compiled =
        compile_common_module_descriptor_blob(&descriptor.bytes, xml.as_bytes()).unwrap();
    replace_bytes(&mut descriptor, compiled.blob);
    let mut changed = vec![owner.clone()];
    source.staged = vec![active("root"), active("version"), descriptor];
    if edit_body {
        let route = SourceAssetRegistry
            .route(
                ibcmd_schema::metadata_kind::COMMON_MODULE_KIND,
                SourceAssetRole::Module,
            )
            .unwrap();
        let mut body = active(&format!("{owner}{}", route.suffix()));
        let old = String::from_utf8(unpack_module_blob_text(&body.bytes).unwrap()).unwrap();
        let edited = old.replace("Возврат 42;", "Возврат 43;");
        assert_ne!(old, edited);
        let packed = pack_module_blob_bytes_base_free(edited.as_bytes(), None).unwrap();
        replace_bytes(&mut body, packed.blob);
        changed.push(body.name.clone());
        source.staged.push(body);
    }
    let mut versions = active("versions");
    let patched = patch_versions_blob_bytes(&versions.bytes, &changed, true).unwrap();
    replace_bytes(&mut versions, patched.blob);
    source.staged.push(versions);
    source
}

#[test]
fn only_the_ordinary_client_flag_is_admitted() {
    let edited = edited_module();
    let control = selected(&edited, false);
    assert!(file_common_module(&control, Platform85).unwrap());

    // Other CommonModule flags are also harmless to the schema checker.
    // Neither an isolated change nor a second edit belongs on this route.
    for xml in [MODULE, edited.as_str()] {
        let other = xml.replace(
            "<ExternalConnection>true</ExternalConnection>",
            "<ExternalConnection>false</ExternalConnection>",
        );
        assert_ne!(xml, other);
        let source = selected(&other, false);
        assert!(
            !super::compare_held_descriptors(&source, Platform85)
                .unwrap()
                .needs_restructuring
        );
        assert!(!matches!(file_common_module(&source, Platform85), Ok(true)));
    }
    assert!(!matches!(
        file_common_module(&selected(&edited, true), Platform85),
        Ok(true)
    ));
}

#[test]
fn a_fresh_generation_does_not_replace_the_changed_owner_stamp() {
    let mut source = selected(&edited_module(), false);
    let old = source.active.iter().find(|r| r.name == "versions").unwrap();
    let service_only = patch_versions_blob_bytes(&old.bytes, &[], true).unwrap();
    let versions = source
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    replace_bytes(versions, service_only.blob);
    assert!(!matches!(file_common_module(&source, Platform85), Ok(true)));
}

#[test]
fn staged_descriptor_must_belong_to_the_selected_owner() {
    use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_new_common_module_descriptor_blob;

    let edited = edited_module();
    let mut source = selected(&edited, false);
    let owner = ibcmd_metadata_blob::parse_common_module_properties(edited.as_bytes())
        .unwrap()
        .uuid;
    // Keep the selected row name and its fresh version, but store another module's descriptor.
    let foreign = edited.replace(&owner, &uuid::Uuid::new_v4().to_string());
    let compiled = compile_new_common_module_descriptor_blob(foreign.as_bytes()).unwrap();
    let descriptor = source.staged.iter_mut().find(|r| r.name == owner).unwrap();
    replace_bytes(descriptor, compiled.blob);

    let error = file_common_module(&source, Platform85).unwrap_err();
    assert_eq!(error.to_string(), "CommonModule descriptor owner mismatch");
}

#[test]
fn file_plan_publishes_the_selected_flag_without_schema_work_on_1150() {
    use crate::portable::{ChangeContext, StructuralFacts, plan_change};
    use ibcmd_platform_spec::platform::parse;

    let source = selected(&edited_module(), false);
    let now = StoredTimestamp::File([0; 7]);
    let binding = "held-file".to_owned();
    let facts = StructuralFacts::verified(&source, binding.clone(), Default::default()).unwrap();
    let context = ChangeContext::verified(&source, binding, Platform85, false)
        .unwrap()
        .with_file_enum_order()
        .with_structural_facts(facts);
    let plan = |target| plan_change(&source, &context.clone().with_file_target(target), &now);
    // No structural build is provided in any of these three cases.
    assert!(plan(None).is_err());
    assert!(plan(Some(parse("8.5.1").unwrap())).is_err());
    let published = plan(Some(parse("8.5.1.1150").unwrap())).unwrap();
    let output = published.output();
    assert!(published.structural_plan().is_none());
    assert!(published.created_tables().is_empty());
    assert_eq!(source.published_schema, output.published_schema);
    assert!(output.staged.is_empty());
    assert_eq!(
        source.validate_for_publication().unwrap().staged,
        Some(published.generation())
    );
    let pending = super::Rows::new(&source.staged).unwrap();
    let active = super::Rows::new(&output.active).unwrap();
    for name in pending.names() {
        assert!(active.same_row_parts(&pending, name));
    }
}
