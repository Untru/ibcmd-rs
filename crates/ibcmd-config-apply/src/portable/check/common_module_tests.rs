//! Single-owner flags in selected SQL and selected or full File stages.
use super::{
    BootstrapProfile::{self, Platform83, Platform85},
    ConfigurationSnapshot, SourceAssetRegistry, SourceAssetRole, StoredRow, file_flag,
};
use crate::{
    mssql_config_apply::first_route_tests::{
        repair_stage, scheduled_job_stage_profile, stage_profile,
    },
    mssql_platform_profile::MssqlNativePlatformProfile as Native,
    portable::{
        ChangeContext, ExistingStructuralBuild, PublicationPlan, StructuralFacts, plan_change,
    },
    snapshot::StoredTimestamp,
};
use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_common_module_descriptor_blob;
use ibcmd_module_blob::{
    pack_module_blob_bytes_base_free, patch_versions_blob_bytes, unpack_module_blob_text,
};
use ibcmd_platform_spec::platform::parse;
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

fn publish_first(seed: ConfigurationSnapshot) -> ConfigurationSnapshot {
    publish(seed, Platform85, &StoredTimestamp::File([0; 7]))
}

fn publish(
    mut seed: ConfigurationSnapshot,
    profile: BootstrapProfile,
    now: &StoredTimestamp,
) -> ConfigurationSnapshot {
    for row in seed
        .staged
        .iter_mut()
        .chain(&mut seed.params)
        .chain(&mut seed.files)
    {
        row.creation = now.clone();
        row.modified = now.clone();
    }
    crate::portable::plan_first(
        &seed,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        now,
    )
    .unwrap()
    .output()
    .clone()
}

fn selected(xml: &str, edit_body: bool) -> ConfigurationSnapshot {
    select_module(publish_first(stage_profile(true)), xml, edit_body)
}

fn select_module(
    mut source: ConfigurationSnapshot,
    xml: &str,
    edit_body: bool,
) -> ConfigurationSnapshot {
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
        change_body(&mut body);
        changed.push(body.name.clone());
        source.staged.push(body);
    }
    source.staged.push(active("versions"));
    restamp(&mut source, &changed);
    source
}

fn change_body(body: &mut StoredRow) {
    let old = String::from_utf8(unpack_module_blob_text(&body.bytes).unwrap()).unwrap();
    let edited = old.replace("Возврат 42;", "Возврат 43;");
    assert_ne!(old, edited);
    let packed = pack_module_blob_bytes_base_free(edited.as_bytes(), None).unwrap();
    replace_bytes(body, packed.blob);
}

fn other_flag(xml: &str) -> String {
    let changed = xml.replace(
        "<ExternalConnection>true</ExternalConnection>",
        "<ExternalConnection>false</ExternalConnection>",
    );
    assert_ne!(xml, changed);
    changed
}

#[test]
fn only_the_ordinary_client_flag_is_admitted() {
    let edited = edited_module();
    let control = selected(&edited, false);
    assert_eq!(
        file_flag(&control, Platform85).unwrap(),
        Some(
            ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes())
                .unwrap()
                .uuid
        )
    );

    // Other CommonModule flags are also harmless to the schema checker.
    // Neither an isolated change nor a second edit belongs on this route.
    for xml in [MODULE, edited.as_str()] {
        let other = other_flag(xml);
        let source = selected(&other, false);
        assert!(
            !super::compare_held_descriptors(&source, Platform85)
                .unwrap()
                .needs_restructuring
        );
        assert!(!matches!(file_flag(&source, Platform85), Ok(Some(_))));
    }
    assert!(!matches!(
        file_flag(&selected(&edited, true), Platform85),
        Ok(Some(_))
    ));
}

#[test]
fn a_fresh_generation_does_not_replace_the_changed_owner_stamp() {
    let mut source = selected(&edited_module(), false);
    restamp(&mut source, &[]);
    assert!(!matches!(file_flag(&source, Platform85), Ok(Some(_))));
}

fn restamp(source: &mut ConfigurationSnapshot, names: &[String]) {
    let old = source.active.iter().find(|r| r.name == "versions").unwrap();
    let patched = patch_versions_blob_bytes(&old.bytes, names, true).unwrap();
    let versions = source
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    replace_bytes(versions, patched.blob);
}

#[test]
fn staged_descriptor_must_belong_to_the_selected_owner() {
    let mut source = selected(&edited_module(), false);
    substitute_owner(&mut source);
    let error = file_flag(&source, Platform85).unwrap_err();
    assert_eq!(error.to_string(), "CommonModule descriptor owner mismatch");
}

fn substitute_owner(source: &mut ConfigurationSnapshot) {
    use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_new_common_module_descriptor_blob;

    let edited = edited_module();
    let owner = ibcmd_metadata_blob::parse_common_module_properties(edited.as_bytes())
        .unwrap()
        .uuid;
    // Keep the selected row name and its fresh version, but store another module's descriptor.
    let foreign = edited.replace(&owner, &uuid::Uuid::new_v4().to_string());
    let compiled = compile_new_common_module_descriptor_blob(foreign.as_bytes()).unwrap();
    let descriptor = source.staged.iter_mut().find(|r| r.name == owner).unwrap();
    replace_bytes(descriptor, compiled.blob);
}

#[test]
fn file_plan_publishes_the_selected_flag_without_schema_work_on_1150() {
    let source = selected(&edited_module(), false);
    let owner = file_flag(&source, Platform85).unwrap().unwrap();
    assert_flag_publication(&source, &owner);
}

#[test]
fn file_publishes_module_flag_in_both_directions_for_each_stage() -> anyhow::Result<()> {
    for (version, profile, structural) in [
        (
            "8.3.27.2214",
            Platform83,
            Some(ExistingStructuralBuild::Platform83_2214),
        ),
        ("8.5.1.1150", Platform85, None),
        (
            "8.5.1.1529",
            Platform85,
            Some(ExistingStructuralBuild::Platform85_1529),
        ),
    ] {
        check_file_flag_cycle(version, profile, structural)?;
    }
    Ok(())
}

fn check_file_flag_cycle(
    version: &str,
    profile: BootstrapProfile,
    structural: Option<ExistingStructuralBuild>,
) -> anyhow::Result<()> {
    use crate::{file_apply, snapshot::file, test_scratch::TestScratch};
    use ibcmd_filedb::{ConfigRow, Timestamp, backup_file, open_for_write};
    use std::fs;

    let path = std::env::temp_dir().join(format!("ibcmd-file-flag-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&path)?;
    let dir = TestScratch::adopt(path);
    let db = dir.join("1Cv8.1CD");
    let backup = backup_file(&db);
    let mut seed = flate2::read::GzDecoder::new(
        &include_bytes!("../../../../../tests/fixtures/file-infobase/ru-empty.1CD.gz")[..],
    );
    std::io::copy(&mut seed, &mut fs::File::create(&db)?)?;

    let target = parse(version)?;
    let apply =
        || file_apply::apply_with_target(&db, Some(profile), None, structural, Some(target));
    let read = || -> anyhow::Result<ConfigurationSnapshot> {
        Ok(file::read(&mut open_for_write(&db)?)?.configuration)
    };
    let stage = |rows: &[StoredRow], hour| {
        let clock = Timestamp::new(2026, 12, 1, hour, 0, 0).unwrap();
        let rows: Vec<_> = rows
            .iter()
            .map(|r| ConfigRow {
                file_name: r.name.clone(),
                part_no: r.part,
                creation: clock,
                modified: clock,
                attributes: r.attributes,
                data_size: r.data_size,
                binary: r.bytes.clone(),
            })
            .collect();
        open_for_write(&db)?.replace("CONFIGSAVE", &rows)
    };

    let seed = if profile == Platform83 {
        scheduled_job_stage_profile(false, false)
    } else {
        stage_profile(true)
    };
    stage(&seed.staged, 1)?;
    apply()?;
    let owner = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes())?.uuid;
    let body = format!("{owner}.0");
    assert!(read()?.active.iter().any(|row| row.name == body));
    let module_xml = |xml: &str| {
        let version = if profile == Platform83 {
            "2.20"
        } else {
            "2.21"
        };
        xml.replace("version=\"2.21\"", &format!("version=\"{version}\""))
    };
    let original = module_xml(MODULE);
    let edited = module_xml(&edited_module());
    for (hour, full, xml) in [
        (2, false, &edited),
        (3, false, &original),
        (4, true, &edited),
        (5, true, &original),
    ] {
        let mut source = select_module(read()?, xml, false);
        assert_eq!(source.staged.len(), 4);
        if full {
            // Full File stages also include every unchanged row and an empty deletion list.
            for row in &source.active {
                if !source.staged.iter().any(|r| r.name == row.name) {
                    source.staged.push(row.clone());
                }
            }
            let mut marker = source.staged[0].clone();
            marker.name = "deleted".into();
            replace_bytes(&mut marker, ibcmd_module_blob::deleted_row(&[])?);
            source.staged.push(marker);
        }
        stage(&source.staged, hour)?;
        let before = read()?;
        assert_eq!(
            file_flag(&before, profile)?.as_deref(),
            Some(owner.as_str())
        );
        let pending = before.validate_for_publication()?.staged.unwrap();
        let image = fs::read(&db)?;
        let applied = apply()?;
        assert!(!applied.nothing_to_apply);
        assert_eq!(applied.generation, Some(pending.to_string()));
        assert_eq!(applied.restructured_tables, 0);
        let after = read()?;
        assert!(after.staged.is_empty());
        assert_eq!(after.active.len(), before.active.len());
        assert_eq!(after.validate_for_publication()?.active, Some(pending));
        assert!(after.params == before.params);
        assert!(after.schema_storage == before.schema_storage);
        assert!(after.published_schema == before.published_schema);
        for row in &after.active {
            // Even a full stage with fresh clocks must retain the original body and services.
            let changed = row.name == owner || row.name == "versions";
            let expected = if changed {
                &before.staged
            } else {
                &before.active
            };
            assert!(
                expected.contains(row),
                "unexpected row or clock: {}",
                row.name
            );
        }
        let published = fs::read(&db)?;
        assert!(fs::read(&backup)? == image);
        let repeat = apply()?;
        assert!(repeat.nothing_to_apply);
        assert_eq!(repeat.generation, applied.generation);
        assert!(fs::read(&db)? == published);
        assert!(fs::read(&backup)? == image);
    }
    // A second module flag must stop publication without discarding the pending rows.
    let mixed = select_module(read()?, &other_flag(&edited), false);
    stage(&mixed.staged, 6)?;
    let pending = fs::read(&db)?;
    let previous_backup = fs::read(&backup)?;
    let held = read()?;
    let check = super::compare_held_descriptors(&held, profile)?;
    assert!(!check.incomplete && !check.needs_restructuring);
    assert_eq!(check.objects.len(), 1);
    assert_eq!(check.objects[0].id, owner);
    assert_eq!(check.objects[0].changes, 2);
    assert_eq!(file_flag(&held, profile)?, None);
    let error = apply().unwrap_err();
    assert!(
        format!("{error:#}").contains("requires a declared retained Catalog"),
        "{error:#}"
    );
    assert!(fs::read(&db)? == pending);
    assert!(fs::read(&backup)? == previous_backup);
    Ok(())
}

fn file_context(source: &ConfigurationSnapshot) -> ChangeContext {
    let binding = "held-file".to_owned();
    let facts = StructuralFacts::verified(source, binding.clone(), Default::default()).unwrap();
    ChangeContext::verified(source, binding, Platform85, false)
        .unwrap()
        .with_file_enum_order()
        .with_structural_facts(facts)
}

fn assert_flag_publication(source: &ConfigurationSnapshot, owner: &str) {
    let now = StoredTimestamp::File([0; 7]);
    let context = file_context(source);
    let plan = |target| plan_change(source, &context.clone().with_file_target(target), &now);
    // No structural build is provided in any of these three cases.
    assert!(plan(None).is_err());
    assert!(plan(Some(parse("8.5.1").unwrap())).is_err());
    let published = plan(Some(parse("8.5.1.1150").unwrap())).unwrap();
    assert_flag_result(source, owner, &published);
}

fn assert_flag_result(source: &ConfigurationSnapshot, owner: &str, published: &PublicationPlan) {
    let output = published.output();
    assert!(published.structural_plan().is_none());
    assert!(published.created_tables().is_empty());
    assert_eq!(source.published_schema, output.published_schema);
    assert_eq!(source.schema_storage, output.schema_storage);
    assert_eq!(source.params, output.params);
    assert!(output.staged.is_empty());
    assert_eq!(
        source.validate_for_publication().unwrap().staged,
        Some(published.generation())
    );
    assert_eq!(source.active.len(), output.active.len());
    for old in &source.active {
        // SQL Server copies all four ConfigSave rows, including both fresh service clocks.
        let copy_service = matches!(old.creation, StoredTimestamp::SqlServer(_))
            && matches!(old.name.as_str(), "root" | "version");
        let expected = if old.name == owner || old.name == "versions" || copy_service {
            source
                .staged
                .iter()
                .find(|r| r.name == old.name && r.part == old.part)
                .unwrap()
        } else {
            // Unchanged rows retain their active clocks, even when fully restaged.
            old
        };
        assert!(
            output.active.contains(expected),
            "unexpected row or clock: {}",
            old.name
        );
    }
}

fn selected_sql(
    profile: BootstrapProfile,
    now: &StoredTimestamp,
    before: bool,
    edit_body: bool,
) -> (ConfigurationSnapshot, String) {
    // The empty 8.3 fixture needs the variant that adds the module in XML 2.20.
    let (mut seed, version) = if profile == Platform83 {
        (scheduled_job_stage_profile(false, false), "2.20")
    } else {
        (stage_profile(true), "2.21")
    };
    let owner = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes())
        .unwrap()
        .uuid;
    let module = |xml: &str| xml.replace("version=\"2.21\"", &format!("version=\"{version}\""));
    let edited = module(&edited_module());
    if !before {
        let row = seed.staged.iter_mut().find(|r| r.name == owner).unwrap();
        let compiled =
            compile_common_module_descriptor_blob(&row.bytes, edited.as_bytes()).unwrap();
        replace_bytes(row, compiled.blob);
    }
    let initial = match now {
        StoredTimestamp::PostgreSql(_) => {
            StoredTimestamp::PostgreSql("2026-11-30T00:00:00.000000 AD".into())
        }
        StoredTimestamp::SqlServer(_) => StoredTimestamp::SqlServer("4026-11-30T00:00:00".into()),
        StoredTimestamp::File(_) => unreachable!(),
    };
    let original = publish(seed, profile, &initial);
    let xml = if before { edited } else { module(MODULE) };
    let mut source = select_module(original, &xml, edit_body);
    for row in &mut source.staged {
        row.creation = now.clone();
        row.modified = now.clone();
    }
    (source, owner)
}

fn postgres_plan(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    build: Option<ExistingStructuralBuild>,
    target: &str,
    now: &StoredTimestamp,
) -> anyhow::Result<PublicationPlan> {
    let binding = "held-postgres".to_owned();
    let mut context = ChangeContext::verified(source, binding.clone(), profile, false)?
        .with_postgres_target(Some(parse(target)?));
    if build.is_some() && super::has_descriptor_changes(source)? {
        context = context
            .with_structural_facts(StructuralFacts::verified(
                source,
                binding,
                Default::default(),
            )?)
            .with_structural_build(build)
            .with_postgres_enum_order(uuid::Uuid::new_v4());
    }
    plan_change(source, &context, now)
}

fn assert_postgres_flag(
    profile: BootstrapProfile,
    build: Option<ExistingStructuralBuild>,
    target: &str,
) {
    let now = StoredTimestamp::PostgreSql("2026-12-01T23:00:00.000000 AD".into());
    for before in [true, false] {
        let (source, owner) = selected_sql(profile, &now, before, false);
        assert_eq!(source.staged.len(), 4);
        let published = postgres_plan(&source, profile, build, target, &now).unwrap();
        assert_flag_result(&source, &owner, &published);
    }

    let (mixed, _) = selected_sql(profile, &now, true, true);
    let error = postgres_plan(&mixed, profile, build, target, &now).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("PostgreSQL") && !message.contains("File"),
        "{message}"
    );
}

#[test]
fn postgres_publishes_selected_module_flag_on_2214() {
    assert_postgres_flag(
        Platform83,
        Some(ExistingStructuralBuild::Platform83_2214),
        "8.3.27.2214",
    );
}

#[test]
fn postgres_publishes_selected_module_flag_on_1150() {
    assert_postgres_flag(Platform85, None, "8.5.1.1150");
}

#[test]
fn postgres_publishes_selected_module_flag_on_1529() {
    assert_postgres_flag(
        Platform85,
        Some(ExistingStructuralBuild::Platform85_1529),
        "8.5.1.1529",
    );
}

#[test]
fn postgres_rejects_a_module_flag_mixed_with_another_modules_body() {
    use ibcmd_metadata_model::metadata_model::{
        descriptor_patch::compile_new_common_module_descriptor_blob,
        root::export::patch_root_collections,
    };
    use ibcmd_module_blob::{
        deflate_raw, inflate_raw, patch_versions_blob_bytes_allowing_additions,
    };

    // Give the tiny configuration a second declared module before first publication.
    let mut seed = stage_profile(true);
    let first = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes()).unwrap();
    let second = "334ed6aa-97fb-43c2-b285-322fe74a3df9";
    let xml = MODULE
        .replace(&first.uuid, second)
        .replace(&first.name, "SecondModule");
    let compiled = compile_new_common_module_descriptor_blob(xml.as_bytes()).unwrap();
    let row = |name: &str| seed.staged.iter().find(|r| r.name == name).unwrap().clone();
    let mut descriptor = row(&first.uuid);
    descriptor.name = second.into();
    replace_bytes(&mut descriptor, compiled.blob);
    let mut body = row(&format!("{}.0", first.uuid));
    body.name = format!("{second}.0");
    let additions = [descriptor.name.clone(), body.name.clone()];
    let root = super::parse_root_plain(&inflate_raw(&row("root").bytes).unwrap()).unwrap();
    let configuration = seed
        .staged
        .iter_mut()
        .find(|r| r.name == root.configuration_uuid)
        .unwrap();
    let modules = vec![first.uuid.clone(), second.to_owned()];
    let updates = [(super::COMMON_MODULE_KIND.to_owned(), modules)].into();
    let patched =
        patch_root_collections(&inflate_raw(&configuration.bytes).unwrap(), &updates).unwrap();
    replace_bytes(configuration, deflate_raw(&patched).unwrap());
    let versions = seed
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    let patched =
        patch_versions_blob_bytes_allowing_additions(&versions.bytes, &additions, true).unwrap();
    replace_bytes(versions, patched.blob);
    seed.staged.extend([descriptor.clone(), body.clone()]);

    let now = StoredTimestamp::PostgreSql("2026-12-01T23:00:00.000000 AD".into());
    let mut source = select_module(publish(seed, Platform85, &now), &edited_module(), false);
    let plan = |source: &ConfigurationSnapshot| {
        postgres_plan(
            source,
            Platform85,
            Some(ExistingStructuralBuild::Platform85_1529),
            "8.5.1.1529",
            &now,
        )
    };
    plan(&source).unwrap();

    // Selecting SecondModule/Ext/Module.bsl also restages its unchanged descriptor.
    change_body(&mut body);
    for mut row in [descriptor, body] {
        row.creation = now.clone();
        row.modified = now.clone();
        source.staged.push(row);
    }
    let [other, body] = additions;
    restamp(&mut source, &[first.uuid, other, body]);
    let error = plan(&source).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("PostgreSQL") && !message.contains("File"),
        "{message}"
    );
}

#[test]
fn postgres_requires_a_matching_build_and_a_selected_module() {
    let now = StoredTimestamp::PostgreSql("2026-12-01T23:00:00.000000 AD".into());
    let (source, owner) = selected_sql(Platform85, &now, true, false);
    for target in ["8.5.1", "8.3.27.2214"] {
        assert!(postgres_plan(&source, Platform85, None, target, &now).is_err());
    }
    assert_sql_rejections(source, &owner, |candidate| {
        postgres_plan(candidate, Platform85, None, "8.5.1.1150", &now)
    });
}

fn mssql_plan(
    source: &ConfigurationSnapshot,
    target: Native,
    now: &StoredTimestamp,
) -> anyhow::Result<PublicationPlan> {
    let context = ChangeContext::verified(source, "held-mssql".into(), Platform85, false)?
        .with_mssql_service_refresh()
        .with_mssql_module_flag(target);
    plan_change(source, &context, now)
}

#[test]
fn mssql_publishes_selected_module_flag_on_1529() {
    let now = StoredTimestamp::SqlServer("4026-12-01T23:00:00".into());
    for before in [true, false] {
        let (source, owner) = selected_sql(Platform85, &now, before, false);
        assert_eq!(source.staged.len(), 4);
        let published = mssql_plan(&source, Native::Platform8_5_1_1529, &now).unwrap();
        assert_flag_result(&source, &owner, &published);
    }
}

#[test]
fn mssql_requires_a_selected_module_and_the_1529_build() {
    let now = StoredTimestamp::SqlServer("4026-12-01T23:00:00".into());
    let (source, owner) = selected_sql(Platform85, &now, true, false);
    for target in [Native::Platform8_5_1_1150, Native::Platform8_3_27_2214] {
        assert!(mssql_plan(&source, target, &now).is_err());
    }
    let plan =
        |candidate: &ConfigurationSnapshot| mssql_plan(candidate, Native::Platform8_5_1_1529, &now);
    let (mixed, _) = selected_sql(Platform85, &now, true, true);
    assert!(plan(&mixed).is_err());
    assert_sql_rejections(source, &owner, plan);
}

fn assert_sql_rejections(
    source: ConfigurationSnapshot,
    owner: &str,
    plan: impl Fn(&ConfigurationSnapshot) -> anyhow::Result<PublicationPlan>,
) {
    let two_flags = select_module(source.clone(), &other_flag(&edited_module()), false);
    assert!(plan(&two_flags).is_err());

    let mut foreign = source.clone();
    substitute_owner(&mut foreign);
    assert!(plan(&foreign).is_err());

    // Renew only the services, or also an unrelated (unchanged) body stamp.
    for names in [vec![], vec![owner.to_owned(), format!("{owner}.0")]] {
        let mut candidate = source.clone();
        restamp(&mut candidate, &names);
        assert!(plan(&candidate).is_err());
    }
    for name in [owner, "root", "version", "versions"] {
        let mut candidate = source.clone();
        let row = candidate
            .staged
            .iter_mut()
            .find(|r| r.name == name)
            .unwrap();
        row.attributes += 1;
        assert!(plan(&candidate).is_err(), "{name}");
    }

    let mut full = source;
    for row in &full.active {
        if !full.staged.iter().any(|staged| staged.name == row.name) {
            full.staged.push(row.clone());
        }
    }
    let mut deleted = full.staged[0].clone();
    deleted.name = "deleted".into();
    replace_bytes(&mut deleted, ibcmd_module_blob::deleted_row(&[]).unwrap());
    full.staged.push(deleted);
    assert_eq!(
        file_flag(&full, Platform85).unwrap().as_deref(),
        Some(owner)
    );
    assert!(plan(&full).is_err());
}

// Full staging rebuilds all File rows, including the empty deletion marker.
fn full_flags(fields: &[&str], before: bool) -> (ConfigurationSnapshot, String) {
    use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_or_patch_descriptor_blob;

    let module = fields == ["ClientOrdinaryApplication"];
    let xml = if module {
        MODULE.to_owned()
    } else {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/Catalogs/CovTemplate.xml")).unwrap()
    };
    let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(xml.as_bytes())
        .unwrap()
        .uuid;
    let set = |rows: &mut [StoredRow], value: bool| {
        let row = rows.iter_mut().find(|r| r.name == owner).unwrap();
        let mut edited = xml.clone();
        for field in fields {
            let key = format!("<{field}>true</{field}>");
            assert!(xml.contains(&key));
            edited = edited.replace(&key, &format!("<{field}>{value}</{field}>"));
        }
        let bytes = if module {
            compile_common_module_descriptor_blob(&row.bytes, edited.as_bytes())
                .unwrap()
                .blob
        } else {
            compile_or_patch_descriptor_blob(&row.bytes, edited.as_bytes(), None)
                .unwrap()
                .blob
        };
        replace_bytes(row, bytes);
    };
    let mut seed = repair_stage(true);
    if !before {
        set(&mut seed.staged, false);
    }
    let mut source = publish_first(seed);
    source.staged = source.active.clone();
    set(&mut source.staged, !before);

    let versions = source
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    let patched =
        patch_versions_blob_bytes(&versions.bytes, std::slice::from_ref(&owner), true).unwrap();
    replace_bytes(versions, patched.blob);
    let mut deleted = versions.clone();
    deleted.name = "deleted".into();
    replace_bytes(&mut deleted, ibcmd_module_blob::deleted_row(&[]).unwrap());
    source.staged.push(deleted);
    for row in &mut source.staged {
        row.modified = StoredTimestamp::File([0x20, 0x26, 0x12, 0x26, 0x12, 0, 0]);
    }
    (source, owner)
}

#[test]
fn full_file_flags_require_one_owner_in_either_direction() {
    for field in ["CheckUnique", "Autonumbering", "ClientOrdinaryApplication"] {
        for before in [true, false] {
            let (source, owner) = full_flags(&[field], before);
            assert_eq!(
                file_flag(&source, Platform85).unwrap(),
                Some(owner.clone()),
                "{field} from {before}"
            );
            assert_flag_publication(&source, &owner);
        }
    }
}

#[test]
fn full_file_refuses_two_individually_supported_catalog_flags() {
    let (source, owner) = full_flags(&["CheckUnique", "Autonumbering"], true);
    let verdict = super::compare_held_descriptors(&source, Platform85).unwrap();
    assert!(!verdict.incomplete && !verdict.needs_restructuring);
    assert_eq!(verdict.objects.len(), 1);
    assert_eq!(verdict.objects[0].id, owner);
    assert_eq!(verdict.objects[0].changes, 2);
    assert_eq!(file_flag(&source, Platform85).unwrap(), None);

    // Give the fallback a supported structural build so an unknown target
    // cannot mask accidental admission of the combined change.
    let context = file_context(&source)
        .with_file_target(Some(parse("8.5.1.1529").unwrap()))
        .with_structural_build(Some(ExistingStructuralBuild::Platform85_1529));
    let error = plan_change(&source, &context, &StoredTimestamp::File([0; 7])).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("did not prove a structural Catalog transition"),
        "{error:#}"
    );
}

#[test]
fn full_flag_cannot_also_delete_a_module_body() {
    let (mut source, _) = full_flags(&["CheckUnique"], true);
    let module = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes()).unwrap();
    let body = format!("{}.0", module.uuid);
    assert!(source.staged.iter().any(|r| r.name == body));
    source.staged.retain(|r| r.name != body);
    let deleted = source
        .staged
        .iter_mut()
        .find(|r| r.name == "deleted")
        .unwrap();
    replace_bytes(deleted, ibcmd_module_blob::deleted_row(&[body]).unwrap());
    assert!(!matches!(file_flag(&source, Platform85), Ok(Some(_))));
}
