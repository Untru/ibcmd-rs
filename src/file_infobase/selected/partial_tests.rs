use super::*;
use crate::test_scratch::TestScratch;
use std::fs;

const FORM: &str = "Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml";
const MODULE: &str = "Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl";
const DESCRIPTOR: &str = "Catalogs/CorpusList/Forms/ListForm.xml";
const DOCTYPE: &str = "\u{feff}<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.0 Transitional//EN\">";

fn fixture() -> Result<TestScratch> {
    let root = TestScratch::new("selected-file");
    let evidence = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options");
    let seed = evidence.join("seed-plain");
    for entry in walkdir::WalkDir::new(&seed) {
        let file = entry?;
        if file.file_type().is_file() {
            let path = root.join(file.path().strip_prefix(&seed)?);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::copy(file.path(), path)?;
        }
    }
    // Native export replaces the group's empty ChildItems with an ExtendedTooltip
    // and emits ListSettings. Start edits from that captured layout.
    let encoded = fs::read_to_string(evidence.join("native-form-plain.xml.b64"))?;
    let layout =
        ibcmd_1c_text::decode_base64_mime(&encoded).context("invalid native form fixture")?;
    fs::write(root.join(FORM), layout)?;
    Ok(root)
}

type Rows = BTreeMap<String, Arc<Vec<u8>>>;

fn compile(root: &Path) -> Result<Rows> {
    compile_version(root, "2.20")
}

fn compile_version(root: &Path, version: &str) -> Result<Rows> {
    let stage = crate::mssql::empty_stage::prepare_empty_stage(root, Some(version))?;
    let failures = stage.failures().collect::<Vec<_>>();
    assert!(failures.is_empty(), "{failures:#?}");
    Ok(stage
        .rows()
        .map(|r| (r.file_name.clone(), Arc::new(r.blob.clone())))
        .collect())
}

fn partial(root: &Path, files: &[&str], published: &Rows) -> Result<BTreeMap<String, Vec<u8>>> {
    let stage = partial_stage(root, files, published)?;
    let mut rows = BTreeMap::new();
    for row in stage.rows {
        assert_eq!(row.part_no, 0);
        assert!(rows.insert(row.file_name, row.binary).is_none());
    }
    Ok(rows)
}

fn partial_stage(root: &Path, files: &[&str], published: &Rows) -> Result<Stage> {
    partial_on(
        root,
        files,
        published,
        crate::platform::parse("8.3.27.2214")?,
    )
}

fn partial_on(
    root: &Path,
    files: &[&str],
    published: &Rows,
    platform: crate::platform::PlatformSpec,
) -> Result<Stage> {
    let files = files.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let held = Arc::new(HeldSourceRoot::open_compiler_operation(root)?);
    let source = SelectedSource {
        selection: select_native_file(held.canonical_root(), &files, true)?,
        held,
        version: platform.xml_version(),
        partial: true,
    };
    plan_published(platform, true, &source, published.clone())
}

fn edit(root: &Path, path: &str, old: &str, new: &str) -> Result<()> {
    let file = root.join(path);
    let data = fs::read_to_string(&file)?;
    assert!(data.contains(old));
    fs::write(file, data.replacen(old, new, 1))?;
    Ok(())
}

// Exercise argument conversion and dialect detection independently of
// any platform bindings in the machine's environment or settings.
fn file_request(
    db: &Path,
    root: &Path,
    paths: &[&str],
    platform: Option<crate::platform::PlatformSpec>,
) -> (ConnectionConfig, InfobaseConfigImportArgs) {
    use crate::adapters::mssql_legacy::MssqlLegacyAdapter;
    use crate::dropin::parse::{Common, ImportFilesRequest};

    let args = crate::dropin::import_files_args(&ImportFilesRequest {
        common: Common {
            db_path: Some(db.to_path_buf()),
            platform,
            ..Common::default()
        },
        threads: None,
        base_dir: root.to_path_buf(),
        archive: None,
        files: paths.iter().map(|s| s.to_string()).collect(),
        partial: true,
        verify: true,
        no_check: false,
    });
    let config = ConnectionConfig {
        dbms: "File".into(),
        db_server: String::new(),
        db_name: String::new(),
        db_user: None,
        db_pwd: None,
        password_source: None,
        native_config: None,
        format: crate::cli::InfobaseConfigFormat::Xml,
        legacy_adapter: MssqlLegacyAdapter::from_legacy_selector(
            platform.map_or(InfobaseConfigSourceVersion::V2_20, |p| p.xml_version()),
        ),
        xml_version_given: platform.is_some(),
        file_infobase: Some(db.join("1Cv8.1CD")),
        file_platform: platform,
        staging_platform: platform,
        postgres_snapshot: None,
        trust_server_certificate: false,
    };
    (config, args)
}

fn plan_file_import(
    root: &Path,
    paths: &[&str],
    published: &Rows,
    platform: Option<crate::platform::PlatformSpec>,
) -> Result<Stage> {
    use ibcmd_config_apply::snapshot::StoredTimestamp;
    let (config, args) = file_request(root, root, paths, platform);
    let active = published
        .iter()
        .map(|(name, bytes)| StoredRow {
            name: name.clone(),
            part: 0,
            creation: StoredTimestamp::File([0; 7]),
            modified: StoredTimestamp::File([0; 7]),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes: bytes.as_ref().clone(),
        })
        .collect::<Vec<_>>();
    plan_stage(
        &config,
        &args,
        &SelectedSource::open(&config, &args)?,
        &active,
    )
}

#[test]
fn partial_form_without_a_platform_writes_the_same_descriptor_and_body() -> Result<()> {
    for path in [FORM, MODULE] {
        let root = fixture()?;
        let before = compile(&root)?;
        if path == FORM {
            edit(&root, FORM, "Corpus list probe FE3", "Edited")?;
        } else {
            fs::write(root.join(MODULE), "\u{feff}// Changed module\r\n")?;
        }
        let expected = partial(&root, &[path], &before)?;
        let inferred = plan_file_import(&root, &[path], &before, None)?;
        assert_eq!(inferred.rows.len(), 5);
        assert!(
            inferred.rows.iter().any(|row| {
                row.file_name.ends_with(".0") && row.binary != *before[&row.file_name]
            })
        );
        for row in inferred.rows {
            if row.file_name != "versions" {
                assert_eq!(row.binary, expected[&row.file_name]);
            }
        }
    }
    Ok(())
}

fn with_service_stamps(rows: &Rows, mask: u8) -> Result<Rows> {
    use crate::module_blob::{deflate_raw, inflate_raw};
    use ibcmd_restructure::configuration_service::parse_native_database_versions_plain;
    use std::fmt::Write as _;

    let mut versions = parse_native_database_versions_plain(&inflate_raw(&rows["versions"])?)?;
    for (bit, name) in ["root", "version", "versions"].into_iter().enumerate() {
        if mask & (1 << bit) == 0 {
            versions.entries.remove(name);
        } else {
            versions
                .entries
                .insert(name.into(), uuid::Uuid::new_v4().to_string());
        }
    }
    let mut plain = format!(
        "\u{feff}{{1,{},\"\",{}",
        versions.entries.len() + 1,
        versions.generation
    );
    for (name, stamp) in versions.entries {
        write!(plain, ",\"{name}\",{stamp}")?;
    }
    plain.push('}');
    let mut updated = rows.clone();
    updated.insert("versions".into(), Arc::new(deflate_raw(plain.as_bytes())?));
    Ok(updated)
}

#[test]
fn partial_form_renews_all_service_stamps_and_checks_the_version_format() -> Result<()> {
    use crate::module_blob::{deflate_raw, inflate_raw};
    use ibcmd_restructure::configuration_service::parse_native_database_versions_plain;

    let root = fixture()?;
    let initial = compile(&root)?;
    edit(&root, FORM, "Corpus list probe FE3", "Edited")?;
    for mask in 0..8 {
        let before = with_service_stamps(&initial, mask)?;
        let old = parse_native_database_versions_plain(&inflate_raw(&before["versions"])?)?;
        let stage = plan_file_import(&root, &[FORM], &before, None)?;
        let row = stage
            .rows
            .iter()
            .find(|row| row.file_name == "versions")
            .context("missing staged versions")?;
        let new = parse_native_database_versions_plain(&inflate_raw(&row.binary)?)?;
        for name in ["root", "version", "versions"] {
            assert!(!uuid::Uuid::parse_str(&new.entries[name])?.is_nil());
            assert_ne!(old.entries.get(name), new.entries.get(name));
        }
    }
    for name in ["root", "version", "versions"] {
        let mut incomplete = with_service_stamps(&initial, 0)?;
        incomplete.remove(name);
        let error = partial(&root, &[FORM], &incomplete).unwrap_err();
        assert!(error.to_string().contains(&format!("Config has no {name}")));
    }
    let mut before = initial;
    before.insert(
        "version".into(),
        Arc::new(deflate_raw(b"{{217,0,{80327,0}}}")?),
    );
    let error = partial(&root, &[FORM], &before).unwrap_err();
    assert!(error.to_string().contains("version format"), "{error:#}");
    Ok(())
}

#[test]
fn partial_form_accepts_the_measured_empty_group_and_list_defaults() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let expected = partial(&root, &[FORM], &before)?;
    let seed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain");
    fs::copy(seed.join(FORM), root.join(FORM))?;
    let actual = partial(&root, &[FORM], &before)?;
    let id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let key = format!("{id}.0");
    assert_eq!(actual[&key], expected[&key]);
    Ok(())
}

#[test]
fn partial_owned_form_rebuilds_both_inputs_but_keeps_the_descriptor() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let owner = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let body = format!("{owner}.0");
    edit(&root, FORM, "Corpus list probe FE3", "Changed title")?;
    edit(
        &root,
        DESCRIPTOR,
        "<Comment/>",
        "<Comment>Not selected</Comment>",
    )?;
    let mut module = fs::read(root.join(MODULE))?;
    module.extend_from_slice(b"\r\n// Changed module\r\n");
    fs::write(root.join(MODULE), module)?;
    let rebuilt = compile(&root)?;
    assert_ne!(before[&body], rebuilt[&body]);
    for paths in [&[FORM][..], &[MODULE], &[FORM, MODULE]] {
        let rows = partial(&root, paths, &before)?;
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[&owner], *before[&owner]);
        assert_eq!(
            crate::module_blob::inflate_raw(&rows[&body])?,
            crate::module_blob::inflate_raw(&rebuilt[&body])?
        );
    }
    edit(
        &root,
        DESCRIPTOR,
        &owner,
        "94556925-2925-4fa1-8290-060187970001",
    )?;
    assert!(partial(&root, &[FORM], &before).is_err());
    Ok(())
}

#[test]
fn partial_descriptor_imports_its_tree_but_a_help_page_only_updates_help() -> Result<()> {
    let root = fixture()?;
    let page = "Catalogs/CorpusList/Forms/ListForm/Ext/Help/ru.html";
    let help = "Catalogs/CorpusList/Forms/ListForm/Ext/Help.xml";
    fs::create_dir_all(root.join(page).parent().unwrap())?;
    fs::write(
        root.join(help),
        r#"<Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"><Page>ru</Page></Help>"#,
    )?;
    fs::write(
        root.join(page),
        format!("{DOCTYPE}<html><body>Original</body></html>"),
    )?;
    let before = compile(&root)?;
    let owner = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    edit(&root, page, "Original", "Changed")?;
    edit(&root, DESCRIPTOR, "<Comment/>", "<Comment>Edited</Comment>")?;
    let key = format!("{owner}.1");
    let by_page = partial(&root, &[page], &before)?;
    assert_eq!(by_page.len(), 5);
    assert_eq!(by_page[&owner], *before[&owner]);
    assert_ne!(by_page[&key], *before[&key]);
    let whole = partial(&root, &[DESCRIPTOR], &before)?;
    assert_eq!(whole.len(), 6);
    assert_ne!(whole[&owner], *before[&owner]);
    assert_eq!(whole[&key], by_page[&key]);
    assert!(whole.contains_key(&format!("{owner}.0")));
    Ok(())
}

#[test]
fn only_a_form_rebuild_requires_the_constant_census() {
    let invalid = crate::metadata_model::brace::Brace::num(0);
    let published = Rows::new();
    let flags = |path: &str| snapshot::constant_flags(&[path.to_owned()], &invalid, &published);
    assert!(
        flags("CommonModules/Helper/Ext/Module.bsl")
            .unwrap()
            .is_empty()
    );
    assert!(
        flags("Catalogs/Items/Ext/ObjectModule.bsl")
            .unwrap()
            .is_empty()
    );
    assert!(flags(FORM).is_err());
    assert!(flags(MODULE).is_err());
}

#[test]
fn command_and_configuration_modules_use_their_own_storage_identities() -> Result<()> {
    let root = fixture()?;
    let parent = "Catalogs/CorpusList.xml";
    let command = "Catalogs/CorpusList/Commands/Action/Ext/CommandModule.bsl";
    let session = "Ext/SessionModule.bsl";
    let id = "d57a6d91-fe22-430a-a466-90ad22d79121";
    edit(
        &root,
        parent,
        "</ChildObjects>",
        &format!(
            r#"<Command uuid="{id}"><Properties><Name>Action</Name><Synonym/><Comment/>
        <Group>ActionsPanelTools</Group><CommandParameterType/><ParameterUseMode>Single</ParameterUseMode>
        <ModifiesData>false</ModifiesData><Representation>Auto</Representation><ToolTip/>
        <Picture/><Shortcut/><OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>
        </Properties></Command></ChildObjects>"#
        ),
    )?;
    for file in [command, session] {
        fs::create_dir_all(root.join(file).parent().unwrap())?;
        fs::write(root.join(file), "\u{feff}// Original\r\n")?;
    }
    let before = compile(&root)?;
    let config = fs::read_to_string(root.join("Configuration.xml"))?;
    let group = crate::mssql::configuration_asset_owner_uuid_in_xml(&config).unwrap();
    for file in [command, session] {
        edit(&root, file, "Original", "Updated")?;
    }
    let rows = partial(&root, &[command, session], &before)?;
    assert_eq!(rows.len(), 7);
    for key in [format!("{id}.2"), format!("{group}.7")] {
        assert_ne!(rows[&key], *before[&key]);
    }
    edit(&root, parent, id, &group)?;
    assert!(partial(&root, &[command], &before).is_err());
    Ok(())
}

#[test]
fn selected_template_is_typed_by_the_retained_child() -> Result<()> {
    let root = fixture()?;
    let id = "9a146aba-fd0a-4da6-a053-381d5fc16e33";
    let template = "Catalogs/CorpusList/Templates/Plain.xml";
    let body = "Catalogs/CorpusList/Templates/Plain/Ext/Template.txt";
    edit(
        &root,
        "Catalogs/CorpusList.xml",
        "</ChildObjects>",
        "<Template>Plain</Template></ChildObjects>",
    )?;
    fs::create_dir_all(root.join(body).parent().unwrap())?;
    let sample =
        fs::read_to_string(root.join("Reports/FilterProbeReport/Templates/MainSchema.xml"))?;
    let old = crate::module_blob::parse_simple_metadata_xml_properties(sample.as_bytes())?.uuid;
    fs::write(
        root.join(template),
        sample
            .replace(&old, id)
            .replace("MainSchema", "Plain")
            .replace("DataCompositionSchema", "TextDocument"),
    )?;
    fs::write(root.join(body), "\u{feff}before\r\n")?;
    let before = compile(&root)?;
    edit(&root, body, "before", "after")?;
    edit(&root, template, "<Comment/>", "<Comment>Edited</Comment>")?;
    let key = format!("{id}.0");
    let rows = partial(&root, &[body], &before)?;
    assert_eq!(rows.len(), 5);
    check_inferred_template(&root, body, &before, &rows)?;
    assert_eq!(rows[id], *before[id]);
    assert_eq!(
        crate::module_blob::inflate_raw(&rows[&key])?,
        fs::read(root.join(body))?
    );
    let descriptor = partial(&root, &[template], &before)?;
    assert_ne!(descriptor[id], *before[id]);
    assert_eq!(descriptor[&key], rows[&key]);
    edit(&root, template, "TextDocument", "BinaryData")?;
    fs::write(root.join(body).with_extension("bin"), b"payload")?;
    assert!(
        partial(
            &root,
            &["Catalogs/CorpusList/Templates/Plain/Ext/Template.bin"],
            &before
        )
        .is_err()
    );
    Ok(())
}

fn copy_except(root: &Path, missing: &str) -> Result<TestScratch> {
    let sparse = TestScratch::new("sparse-form");
    for file in walkdir::WalkDir::new(root) {
        let file = file?;
        let path = file.path().strip_prefix(root)?;
        if file.file_type().is_file() && path != Path::new(missing) {
            let target = sparse.join(path);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::copy(file.path(), target)?;
        }
    }
    Ok(sparse)
}

#[test]
fn sparse_layout_retains_the_active_module() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let body = format!("{id}.0");
    edit(&root, FORM, "Corpus list probe FE3", "New layout")?;
    let expected = compile(&root)?;
    let sparse = copy_except(&root, MODULE)?;
    let rows = partial(&sparse, &[FORM], &before)?;
    let old = crate::module_blob::parse_form_body_blob(&before[&body])?;
    let new = crate::module_blob::parse_form_body_blob(&rows[&body])?;
    assert!(!old.module_text.is_empty());
    assert_eq!(old.module_text, new.module_text);
    assert_eq!(
        new,
        crate::module_blob::parse_form_body_blob(&expected[&body])?
    );
    Ok(())
}

#[test]
fn partial_snapshot_resolves_predefined_data_and_absent_help_links() -> Result<()> {
    use ibcmd_metadata_source::{HelpReference, MetadataSource};
    let root = fixture()?;
    let before = compile(&root)?;
    let version = InfobaseConfigSourceVersion::V2_20;
    let mut files = partial::export_before(&before, version)?;
    let path = "Catalogs/CorpusList/Ext/Predefined.xml";
    let id = "7c008585-c84d-4335-8284-b4b39a9f7579";
    let xml =
        format!(r#"<PredefinedData><Item id="{id}"><Name>Sample</Name></Item></PredefinedData>"#);
    files.insert(path.into(), Arc::new(xml.as_bytes().to_vec()));
    let held = Arc::new(HeldSourceRoot::open_compiler_operation(&root)?);
    let source = SelectedSource {
        selection: select_native_file(held.canonical_root(), &[FORM.to_owned()], true)?,
        held,
        version,
        partial: true,
    };
    let context = snapshot::context(
        &source,
        &files,
        &BTreeSet::new(),
        crate::platform::FormLayout::V8_3,
    )?;
    assert_eq!(
        context.resolve_predefined_item_id("Catalog.CorpusList", "Sample")?,
        id
    );
    assert!(matches!(
        context.help_reference("Catalog.Missing")?,
        HelpReference::Absent
    ));
    assert!(matches!(
        context.help_reference("Catalog.CorpusList")?,
        HelpReference::Resolved(_)
    ));
    Ok(())
}

#[test]
fn selected_predefined_data_keeps_the_catalog_header() -> Result<()> {
    let root = fixture()?;
    let path = "Catalogs/CorpusList/Ext/Predefined.xml";
    fs::write(
        root.join(path),
        r#"<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="CatalogPredefinedItems" version="2.20">
    <Item id="7c008585-c84d-4335-8284-b4b39a9f7579"><Name>Sample</Name><Code>001</Code><Description>Before</Description><IsFolder>false</IsFolder></Item>
</PredefinedData>"#,
    )?;
    let before = compile(&root)?;
    let owner = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join("Catalogs/CorpusList.xml"),
    )?)?
    .uuid;
    edit(&root, path, "Before", "After")?;
    let expected = compile(&root)?;
    let rows = partial(&root, &[path], &before)?;
    let key = format!("{owner}.1c");
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[&owner], *before[&owner]);
    assert_ne!(rows[&key], *before[&key]);
    assert_eq!(rows[&key], *expected[&key]);
    Ok(())
}

#[test]
fn picture_rights_and_command_interface_follow_their_registered_rows() -> Result<()> {
    use crate::stored_objects::StoredObject;
    let root = fixture()?;
    let png = "CommonPictures/Icon/Ext/Picture/Icon.png";
    fs::create_dir_all(root.join(png).parent().unwrap())?;
    fs::write(root.join(png), b"PNG")?;
    let cases = [
        (
            "CommonPicture",
            "CommonPictures/Icon",
            "Picture.xml",
            ".0",
            r#"<ExtPicture xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20"><Picture><xr:Abs>Icon.png</xr:Abs><xr:LoadTransparent>true</xr:LoadTransparent></Picture></ExtPicture>"#,
        ),
        (
            "Role",
            "Roles/Reader",
            "Rights.xml",
            ".0",
            r#"<Rights xmlns="http://v8.1c.ru/8.2/roles" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="Rights" version="2.20">
         <setForNewObjects>false</setForNewObjects><setForAttributesByDefault>true</setForAttributesByDefault>
         <independentRightsOfChildObjects>false</independentRightsOfChildObjects>
         <object><name>Configuration.DcsFilterEvidence</name>
         <right><name>ThinClient</name><value>false</value></right></object></Rights>"#,
        ),
        (
            "Subsystem",
            "Subsystems/Tools",
            "CommandInterface.xml",
            ".1",
            r#"<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
         <CommandsVisibility><Command name="Catalog.CorpusList.StandardCommand.OpenList"><Visibility><xr:Common>false</xr:Common></Visibility></Command></CommandsVisibility></CommandInterface>"#,
        ),
    ];
    for (kind, folder, file, suffix, xml) in cases {
        let name = folder.split_once('/').unwrap().1;
        let owner = StoredObject {
            kind: kind.into(),
            name: name.into(),
            full_name: format!("{kind}.{name}"),
            uuid: uuid::Uuid::new_v4().to_string(),
            path: format!("{folder}.xml"),
            folder: folder.into(),
        };
        let path = format!("{folder}/Ext/{file}");
        fs::create_dir_all(root.join(&path).parent().unwrap())?;
        fs::write(root.join(&path), xml)?;
        fs::write(
            root.join(&owner.path),
            format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{}"><Properties><Name>{name}</Name></Properties></{kind}></MetaDataObject>"#,
                owner.uuid
            ),
        )?;
        let held = Arc::new(HeldSourceRoot::open_compiler_operation(&root)?);
        let source = SelectedSource {
            selection: select_native_file(
                held.canonical_root(),
                std::slice::from_ref(&path),
                true,
            )?,
            held,
            version: InfobaseConfigSourceVersion::V2_20,
            partial: true,
        };
        let context =
            crate::module_blob::MetadataSourceContext::with_original_source(source.held.clone());
        let key = format!("{}{suffix}", owner.uuid);
        let mut delta = BTreeMap::new();
        let mut originals = BTreeMap::new();
        let selected = BTreeSet::from([path.clone()]);
        let mut published = BTreeMap::new();
        for retained in [false, true] {
            if retained {
                published.insert(
                    key.clone(),
                    Arc::new(crate::module_blob::deflate_raw(b"stored")?),
                );
            }
            let result = partial::Assets {
                source: &source,
                context: &context,
                selected: &selected,
                published: &published,
                originals: &mut originals,
                delta: &mut delta,
            }
            .external(&owner);
            if retained {
                result?;
            } else {
                assert!(result.is_err());
            }
        }
        assert!(originals.contains_key(&path));
        if kind == "Role" {
            // A default-valued right stays in storage but native export omits it.
            assert!(!std::str::from_utf8(&originals[&path])?.contains("<right>"));
            assert!(
                std::str::from_utf8(&crate::module_blob::inflate_raw(&delta[&key])?)?
                    .contains(",-1")
            );
        }
        assert_eq!(originals.contains_key(png), kind == "CommonPicture");
        assert_eq!(delta.len(), 1);
        assert!(!crate::module_blob::inflate_raw(&delta[&key])?.is_empty());
    }
    Ok(())
}

#[test]
fn sparse_form_layout_can_use_the_retained_descriptor() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    edit(&root, FORM, "Corpus list probe FE3", "Sparse title")?;
    let expected = partial(&root, &[FORM], &before)?;
    let sparse = copy_except(&root, DESCRIPTOR)?;
    assert_eq!(
        partial::owner_dialect(
            &HeldSourceRoot::open_compiler_operation(&sparse)?,
            DESCRIPTOR,
            true
        )?,
        "2.20"
    );
    let rows = partial(&sparse, &[FORM], &before)?;
    for (name, bytes) in expected {
        if name != "versions" {
            assert_eq!(rows[&name], bytes);
        }
    }
    assert!(partial(&sparse, &[DESCRIPTOR], &before).is_err());
    Ok(())
}

#[test]
fn selected_paths_keep_each_owner_and_collapse_overlapping_form_inputs() -> Result<()> {
    for (path, owner) in [
        ("Documents/Order/Forms/Edit.xml", "Document.Order.Form.Edit"),
        (
            "CalculationRegisters/Time/Recalculations/TimeOff.xml",
            "CalculationRegister.Time.Recalculation.TimeOff",
        ),
    ] {
        assert_eq!(partial::owner_name(path).as_deref(), Some(owner));
    }
    let root = fixture()?;
    let before = compile(&root)?;
    let object_module = "Catalogs/CorpusList/Ext/ObjectModule.bsl";
    edit(&root, FORM, "Corpus list probe FE3", "Combined")?;
    let mut text = fs::read(root.join(object_module))?;
    text.extend_from_slice(b"\r\n// Combined\r\n");
    fs::write(root.join(object_module), text)?;
    let combined = partial(&root, &[FORM, object_module, MODULE, FORM], &before)?;
    let form = partial(&root, &[FORM], &before)?;
    let object = partial(&root, &[object_module], &before)?;
    assert_eq!(combined.len(), 7);
    for (key, bytes) in form.iter().chain(&object) {
        if key == "versions" {
            continue;
        }
        if key.ends_with(".0") && object.contains_key(key) {
            // The module container has separate creation timestamps.
            assert_ne!(combined[key], *before[key]);
        } else {
            assert_eq!(combined[key], *bytes);
        }
    }
    Ok(())
}

#[test]
fn partial_predefined_rename_projects_only_references_with_the_same_id() -> Result<()> {
    let predefined = "Catalogs/Items/Ext/Predefined.xml";
    let id = "7c008585-c84d-4335-8284-b4b39a9f7579";
    let items = |id: &str, name: &str| {
        Arc::new(
            format!(
                r#"<PredefinedData><Item id="{id}"><Name>{name}</Name></Item></PredefinedData>"#
            )
            .into_bytes(),
        )
    };
    let form = |name: &str| {
        Arc::new(format!(r#"{bom}<Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Title>Catalog.Items.Old</Title><Value xsi:type="xr:DesignTimeRef">Catalog.Items.{name}</Value></Form>"#, bom = '\u{feff}').into_bytes())
    };
    let mut files = BTreeMap::from([
        (predefined.to_owned(), items(id, "Old")),
        (FORM.to_owned(), form("Old")),
    ]);
    let mut inputs = BTreeMap::from([(
        predefined.to_owned(),
        items("11111111-1111-4111-8111-111111111111", "New"),
    )]);
    partial::project_predefined_renames(&mut files, &inputs)?;
    assert_eq!(files[FORM], form("Old"));
    inputs.insert(predefined.to_owned(), items(id, "New"));
    partial::project_predefined_renames(&mut files, &inputs)?;
    assert_eq!(files[FORM], form("New"));
    Ok(())
}

#[test]
fn partial_guard_rejects_an_unrequested_loss_even_outside_the_selected_owner() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let files = partial::export_before(&before, InfobaseConfigSourceVersion::V2_20)?;
    let requested = BTreeMap::from([(FORM.to_owned(), files[FORM].clone())]);
    let path = "Catalogs/FilterProbe.xml";
    let mut wrong = files;
    assert!(
        wrong
            .insert(path.into(), Arc::new(b"changed".to_vec()))
            .is_some()
    );
    let error = crate::mssql::verify_staged_state(
        &crate::mssql::GuardRequest {
            original: None,
            kind: crate::mssql::StageKind::SparsePatch,
            source_root: &root,
            tree: crate::mssql::TreeFiles::Partial(&wrong, &requested),
            added_forms: &[],
            removed: &[],
            path_prefix: &[],
            source_version: Some(InfobaseConfigSourceVersion::V2_20),
        },
        crate::mssql_dump::StateBase::Memory(&before),
        &[],
    )
    .err()
    .context("unselected descriptor change was accepted")?;
    assert!(error.to_string().contains(path), "{error:#}");
    Ok(())
}

#[test]
fn partial_guard_preserves_requested_scalar_whitespace() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let mut files = partial::export_before(&before, InfobaseConfigSourceVersion::V2_20)?;
    let xml = std::str::from_utf8(&files[FORM])?;
    let changed = xml.replace("Corpus list probe FE3", " Corpus list probe FE3 ");
    assert_ne!(xml, changed);
    let requested = BTreeMap::from([(FORM.to_owned(), Arc::new(changed.into_bytes()))]);
    files.extend(requested.clone());
    let error = crate::mssql::verify_staged_state(
        &crate::mssql::GuardRequest {
            original: None,
            kind: crate::mssql::StageKind::SparsePatch,
            source_root: &root,
            tree: crate::mssql::TreeFiles::Partial(&files, &requested),
            added_forms: &[],
            removed: &[],
            path_prefix: &[],
            source_version: Some(InfobaseConfigSourceVersion::V2_20),
        },
        crate::mssql_dump::StateBase::Memory(&before),
        &[],
    )
    .err()
    .context("the guard accepted a different title")?;
    assert!(error.to_string().contains(FORM), "{error:#}");
    Ok(())
}

#[test]
fn partial_help_warns_for_a_missing_attachment_directory_only_on_the_rebuilt_row() -> Result<()> {
    let root = fixture()?;
    let folder = "Catalogs/CorpusList/Forms/ListForm/Ext/Help";
    let page = format!("{folder}/ru.html");
    let image = format!("{folder}/_files/Probe.png");
    fs::create_dir_all(root.join(&image).parent().unwrap())?;
    fs::write(
        root.join(format!("{folder}.xml")),
        r#"<Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"><Page>ru</Page></Help>"#,
    )?;
    fs::write(
        root.join(&page),
        format!(r#"{DOCTYPE}<html><body><img src="_files/Probe.png"></img></body></html>"#),
    )?;
    fs::write(root.join(&image), b"probe")?;
    let before = compile(&root)?;
    let sparse = copy_except(&root, &image)?;
    let stage = partial_stage(&sparse, &[&page], &before)?;
    assert!(
        stage
            .verification
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains(&image))
    );
    let untouched = partial_stage(&sparse, &[FORM], &before)?;
    assert!(
        !untouched
            .verification
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains(&image))
    );
    fs::create_dir_all(sparse.join(&image).parent().unwrap())?;
    let error = partial(&sparse, &[&page], &before).unwrap_err();
    assert!(error.to_string().contains(&image), "{error:#}");
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let files = partial::export_before(&before, target.xml_version())?;
        assert!(files.contains_key(&image));
        let sparse = TestScratch::new("partial-help");
        fs::create_dir_all(sparse.join(folder))?;
        let index = format!("{folder}.xml");
        for path in [DESCRIPTOR, &index, &page] {
            fs::write(sparse.join(path), files[path].as_slice())?;
        }
        let stage = partial_on(&sparse, &[&index], &before, target)?;
        let check = stage.verification.unwrap();
        assert_eq!(check.checked_files + 1, files.len());
        assert!(check.warnings.iter().any(|w| w.contains(&image)), "{build}");
    }
    Ok(())
}

#[test]
fn partial_catalog_rejects_omitted_empty_and_edited_scalars_by_name() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let path = "Catalogs/CorpusList.xml";
    let xml = fs::read_to_string(root.join(path))?;
    for replacement in ["", "<CodeLength/>", "<CodeLength>11</CodeLength>"] {
        fs::write(
            root.join(path),
            xml.replace("<CodeLength>9</CodeLength>", replacement),
        )?;
        let error = partial(&root, &[path], &before).unwrap_err();
        assert!(error.to_string().contains("Catalog"), "{error:#}");
        assert!(format!("{error:#}").contains("CodeLength"), "{error:#}");
    }
    Ok(())
}

#[test]
fn selecting_a_catalog_includes_its_own_help_row() -> Result<()> {
    let root = fixture()?;
    let page = "Catalogs/CorpusList/Ext/Help/ru.html";
    let owner = "Catalogs/CorpusList.xml";
    let id =
        crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(root.join(owner))?)?
            .uuid;
    fs::create_dir_all(root.join(page).parent().unwrap())?;
    fs::write(
        root.join("Catalogs/CorpusList/Ext/Help.xml"),
        r#"<Help xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" version="2.20"><Page>ru</Page></Help>"#,
    )?;
    fs::write(
        root.join(page),
        format!("{DOCTYPE}<html><body>Original</body></html>"),
    )?;
    let before = compile(&root)?;
    edit(&root, page, "Original", "Changed")?;
    let key = format!("{id}.1");
    let single = partial(&root, &[page], &before)?;
    assert_ne!(single[&key], *before[&key]);
    let tree = partial(&root, &[owner], &before)?;
    assert_eq!(tree[&key], single[&key]);
    edit(&root, page, DOCTYPE, "")?;
    let bare = partial(&root, &[page], &before)?;
    assert_ne!(bare[&key], *before[&key]);
    Ok(())
}

#[test]
fn sparse_list_uses_published_fields_and_configuration() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    edit(&root, FORM, "Corpus list probe FE3", "Sparse list")?;
    let expected = partial(&root, &[FORM], &before)?;
    let sparse = TestScratch::new("only-layout");
    for path in [FORM, MODULE] {
        fs::create_dir_all(sparse.join(path).parent().unwrap())?;
        fs::copy(root.join(path), sparse.join(path))?;
    }
    let owner = "Catalogs/CorpusList.xml";
    let id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let key = format!("{id}.0");
    assert_eq!(partial(&sparse, &[FORM], &before)?[&key], expected[&key]);
    fs::copy(root.join(DESCRIPTOR), sparse.join(DESCRIPTOR))?;
    assert_eq!(partial(&sparse, &[FORM], &before)?[&key], expected[&key]);
    edit(
        &root,
        owner,
        "<Name>SortKey</Name>",
        "<Name>UnselectedField</Name>",
    )?;
    assert_eq!(partial(&root, &[FORM], &before)?[&key], expected[&key]);
    let disabled = copy_except(&root, "Configuration.xml")?;
    edit(
        &disabled,
        FORM,
        "<ManualQuery>",
        "<AutoFillAvailableFields>false</AutoFillAvailableFields><ManualQuery>",
    )?;
    let error = partial(&disabled, &[FORM], &before).unwrap_err();
    assert!(
        format!("{error:#}").contains("AutoFillAvailableFields=false"),
        "{error:#}"
    );
    edit(&root, FORM, "Catalog.CorpusList", "Catalog.NoSuchList")?;
    let error = partial(&root, &[FORM], &before).unwrap_err();
    assert!(format!("{error:#}").contains("NoSuchList"), "{error:#}");
    Ok(())
}

#[test]
fn partial_title_edit_preserves_physical_styles_in_form_and_list_readback() -> Result<()> {
    let root = fixture()?;
    let path = "Catalogs/FilterProbe/Forms/ListForm/Ext/Form.xml";
    let version = InfobaseConfigSourceVersion::V2_20;
    let before = compile(&root)?;
    let files = partial::export_before(&before, version)?;
    let layout = std::str::from_utf8(&files[path])?;
    let physical = "0:12345678-9abc-4def-8012-3456789abcde";
    let colors = layout.replace("web:Red", physical);
    let fonts = layout.replace("ЦветТекста", "Шрифт").replace(
        r#"xsi:type="v8ui:Color">web:Red</dcscor:value>"#,
        &format!(r#"xsi:type="v8ui:Font" ref="{physical}" kind="StyleItem"/>"#),
    );
    for xml in [colors, fonts] {
        assert_eq!(xml.matches(physical).count(), 2);
        let mut effective = before.clone();
        let edited = xml.replace("Filter probe", "Edited title");
        for input in [xml, edited] {
            fs::write(root.join(path), input)?;
            let delta = partial(&root, &[path], &effective)?;
            assert_eq!(delta.len(), 5);
            for (name, bytes) in delta {
                effective.insert(name, Arc::new(bytes));
            }
        }
        let after = partial::export_before(&effective, version)?;
        let edited = std::str::from_utf8(&after[path])?;
        assert!(edited.contains("Edited title"));
        let (list, form) = edited
            .split_once("<ConditionalAppearance>")
            .context("missing form appearance")?;
        let (_, list) = list
            .split_once("<dcsset:conditionalAppearance>")
            .context("missing list appearance")?;
        for section in [list, form] {
            assert_eq!(section.matches(physical).count(), 1);
        }
        fs::write(root.join(path), edited.replace(physical, "0:Missing"))?;
        assert!(partial(&root, &[path], &effective).is_err());
    }
    Ok(())
}

#[test]
fn partial_appearance_requires_known_styles_in_form_and_list() -> Result<()> {
    let root = fixture()?;
    let published = compile(&root)?;
    let version = InfobaseConfigSourceVersion::V2_20;
    let mut files = partial::export_before(&published, version)?;
    let style = include_bytes!(
        "../../../tests/fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/seed/StyleItems-CorpusAccent.xml"
    );
    files.insert(
        "StyleItems/CorpusAccent.xml".into(),
        Arc::new(style.to_vec()),
    );
    let held = Arc::new(HeldSourceRoot::open_compiler_operation(&root)?);
    let source = SelectedSource {
        selection: select_native_file(held.canonical_root(), &[FORM.to_owned()], true)?,
        held,
        version,
        partial: true,
    };
    let context = snapshot::context(
        &source,
        &files,
        &BTreeSet::new(),
        crate::platform::FormLayout::V8_3,
    )?;
    let layout = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/",
        "seed/Catalogs/FilterProbe/Forms/ListForm/Ext/Form.xml"
    ))
    .replace("Catalog.FilterProbe", "Catalog.CorpusList");
    let pack = |xml: &str, context: &crate::module_blob::MetadataSourceContext| {
        crate::module_blob::pack_native_form_body_blob(xml.as_bytes(), None, Some(context), None)
    };
    let physical = "0:12345678-9abc-4def-8012-3456789abcde";
    let colors = layout.replace("web:Red", physical);
    let fonts = layout.replace(
        r#"xsi:type="v8ui:Color">web:Red</dcscor:value>"#,
        &format!(r#"xsi:type="v8ui:Font" ref="{physical}"/>"#),
    );
    for xml in [&colors, &fonts] {
        assert_eq!(xml.matches(physical).count(), 2);
        assert!(partial::previous_form_styles(xml.as_bytes())?.is_empty());
        let body = String::from_utf8(crate::module_blob::inflate_raw(&pack(xml, &context)?.blob)?)?;
        let settings = body
            .split("{#base64:")
            .filter_map(|part| ibcmd_1c_text::decode_base64_mime(part.split_once('}')?.0))
            .filter_map(|bytes| String::from_utf8(bytes).ok())
            .find(|text| text.contains("<conditionalAppearance>"))
            .context("missing form settings")?;
        let value = xml.lines().rfind(|line| line.contains(physical)).unwrap();
        assert!(settings.contains(value.trim()), "{settings}");
    }
    let standard = layout.replace("web:Red", "style:NegativeTextColor");
    pack(&standard, &context)?;
    let (list, form) = standard.split_once("<ConditionalAppearance>").unwrap();
    let alias = |xml: &str| {
        xml.replace("xmlns:style=", "xmlns:d5p1=")
            .replace("style:", "d5p1:")
    };
    assert_eq!(
        pack(&alias(&standard), &context)?.blob,
        pack(&standard, &context)?.blob
    );
    let collision = alias(&standard).replacen(
        r#"<dcscor:value xsi:type="v8ui:Color">d5p1:NegativeTextColor"#,
        r#"<dcscor:value xmlns:style="http://v8.1c.ru/8.1/data/ui/colors/web" xsi:type="v8ui:Color">d5p1:Missing"#,
        1,
    );
    let error = pack(&collision, &context).unwrap_err();
    assert!(format!("{error:#}").contains("d5p1:Missing"), "{error:#}");
    let literal = standard.replace(">A</dcsset:right>", ">style:JustText</dcsset:right>");
    assert!(literal.contains("style:JustText"));
    assert!(!partial::previous_form_styles(literal.as_bytes())?.contains("JustText"));
    assert_ne!(
        pack(&literal, &context)?.blob,
        pack(&standard, &context)?.blob
    );
    let operand = |value: &str| {
        let right = r#"<dcsset:right xsi:type="xs:string">A</dcsset:right>"#;
        assert!(form.contains(right));
        format!(
            "{list}<ConditionalAppearance>{}",
            form.replace(right, value)
        )
    };
    let named = operand(r#"<dcsset:right xsi:type="v8ui:Color">style:CorpusAccent</dcsset:right>"#);
    let stored = named.replace(
        "style:CorpusAccent",
        "0:4a9d8536-ff59-4a90-a1cf-646d241dc53c",
    );
    assert_eq!(
        pack(&alias(&named), &context)?.blob,
        pack(&stored, &context)?.blob
    );
    let shadowed = form.replace(
        r#"<dcscor:value xsi:type="v8ui:Color">style:NegativeTextColor"#,
        r#"<dcscor:value xmlns:style="http://v8.1c.ru/8.1/data/ui/colors/web" xsi:type="v8ui:Color">style:Red"#,
    );
    let shadowed = format!("{list}<ConditionalAppearance>{shadowed}");
    assert!(shadowed.contains("style:Red"));
    assert!(!partial::previous_form_styles(shadowed.as_bytes())?.contains("Red"));
    pack(&shadowed, &context)?;
    for (missing, xml) in [
        ("FilterColor", named.replace("CorpusAccent", "FilterColor")),
        (
            "FilterFont",
            alias(&operand(
                r#"<dcsset:right xsi:type="v8ui:Font" ref="style:FilterFont"/>"#,
            )),
        ),
        (
            "ListColor",
            operand(
                r#"<dcsset:right xsi:type="v8:ValueListType"><v8:value xsi:type="v8ui:Color">style:ListColor</v8:value></dcsset:right>"#,
            ),
        ),
        (
            "AliasedList",
            alias(&standard.replacen("NegativeTextColor", "AliasedList", 1)),
        ),
        (
            "AliasedForm",
            alias(&format!(
                "{list}<ConditionalAppearance>{}",
                form.replace("NegativeTextColor", "AliasedForm")
            )),
        ),
        (
            "AliasedFont",
            alias(&format!(
                "{list}<ConditionalAppearance>{}",
                form.replace(
                    r#"xsi:type="v8ui:Color">style:NegativeTextColor</dcscor:value>"#,
                    r#"xsi:type="v8ui:Font" ref="style:AliasedFont"/>"#,
                )
            )),
        ),
        (
            "MissingList",
            standard.replacen("NegativeTextColor", "MissingList", 1),
        ),
        (
            "MissingForm",
            format!(
                "{list}<ConditionalAppearance>{}",
                form.replace("NegativeTextColor", "MissingForm")
            ),
        ),
        (
            "MissingFont",
            standard.replacen(
                r#"xsi:type="v8ui:Color">style:NegativeTextColor</dcscor:value>"#,
                r#"xsi:type="v8ui:Font" ref="style:MissingFont"/>"#,
                1,
            ),
        ),
    ] {
        let error = pack(&xml, &context).unwrap_err();
        assert!(format!("{error:#}").contains(missing), "{error:#}");
        let prior = partial::previous_form_styles(xml.as_bytes())?;
        pack(&xml, &context.with_previous_form_styles(prior))?;
        let unrelated = standard.replace("Filter probe", &format!("style:{missing}"));
        let other =
            context.with_previous_form_styles(partial::previous_form_styles(unrelated.as_bytes())?);
        assert!(pack(&xml, &other).is_err());
    }
    Ok(())
}

#[test]
fn partial_list_reads_common_fields_from_the_same_snapshot_as_the_catalog() -> Result<()> {
    let root = fixture()?;
    let published = compile(&root)?;
    let version = InfobaseConfigSourceVersion::V2_20;
    let mut files = partial::export_before(&published, version)?;
    let attr = "CommonAttributes/Region.xml";
    let config = std::str::from_utf8(&files["Configuration.xml"])?.replace(
        "</ChildObjects>",
        "<CommonAttribute>Region</CommonAttribute></ChildObjects>",
    );
    files.insert("Configuration.xml".into(), Arc::new(config.into_bytes()));
    let xml = r#"<MetaDataObject xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><CommonAttribute>
<Properties><Name>Region</Name><AutoUse>DontUse</AutoUse><DataSeparation>DontUse</DataSeparation>
<SeparatedDataUse>Independently</SeparatedDataUse><Content><xr:Item><xr:Metadata>Catalog.CorpusList</xr:Metadata>
<xr:Use>Use</xr:Use></xr:Item></Content></Properties></CommonAttribute></MetaDataObject>"#;
    files.insert(attr.into(), Arc::new(xml.as_bytes().to_vec()));
    let sparse = TestScratch::new("partial-common-field");
    fs::create_dir_all(sparse.join(FORM).parent().unwrap())?;
    fs::write(sparse.join(FORM), files[FORM].as_slice())?;
    let held = Arc::new(HeldSourceRoot::open_compiler_operation(&sparse)?);
    let source = SelectedSource {
        selection: select_native_file(held.canonical_root(), &[FORM.to_owned()], true)?,
        held,
        version,
        partial: true,
    };
    let build = |files: &Rows| -> Result<Vec<u8>> {
        let context = snapshot::context(
            &source,
            files,
            &BTreeSet::new(),
            crate::platform::FormLayout::V8_3,
        )?;
        Ok(crate::module_blob::pack_native_form_body_blob(
            &files[FORM],
            None,
            Some(&context),
            None,
        )?
        .blob)
    };
    let layout = std::str::from_utf8(&files[FORM])?.replace("Список.SortKey", "Список.Region");
    assert!(layout.contains("Список.Region"));
    files.insert(FORM.into(), Arc::new(layout.into_bytes()));
    let with_field = String::from_utf8(crate::module_blob::inflate_raw(&build(&files)?)?)?;
    assert!(
        with_field
            .replace("\r\n", "")
            .split("\"FieldsMapItemName")
            .skip(1)
            .any(|pair| {
                pair.split_once('"')
                    .is_some_and(|(_, value)| value.starts_with(",{\"S\",\"Region\"}"))
            })
    );
    files.remove(attr);
    let error = build(&files).unwrap_err();
    assert!(
        format!("{error:#}").contains("Catalog.CorpusList"),
        "{error:#}"
    );
    Ok(())
}

#[test]
fn partial_form_rejects_unmeasured_build_shape_and_dialect_before_staging() -> Result<()> {
    use crate::metadata_model::root::ConfigurationShape::{V68, V76};
    use InfobaseConfigSourceVersion::{V2_20, V2_21, V2_22};
    let root = fixture()?;
    let before = compile(&root)?;
    let id = ibcmd_restructure::configuration_service::parse_root_plain(
        &crate::module_blob::inflate_raw(&before["root"])?,
    )?
    .configuration_uuid;
    let descriptor =
        crate::metadata_model::brace::parse_row(&crate::module_blob::inflate_raw(&before[&id])?)?;
    for (build, shape, version) in [
        ("8.3.27", (V68, false), V2_20),
        ("8.5.1", (V76, false), V2_21),
        ("8.5.4", (V76, true), V2_22),
    ] {
        let platform = crate::platform::for_xml_version(version)?;
        assert_eq!(platform.display(), build);
        partial::check_form_layout("Form", platform, shape, version)?;
    }
    for (build, shape, version) in [
        ("8.3.27", (V76, false), V2_20),
        ("8.5.1", (V68, false), V2_21),
        ("8.5.4", (V68, false), V2_22),
        ("8.5.1.1529", (V68, false), V2_21),
        ("8.5.1.1150", (V68, false), V2_21),
        ("8.3.27.2214", (V76, false), V2_20),
        ("8.5.1.1621", (V76, false), V2_20),
        ("8.5.1.1621", (V76, true), V2_21),
    ] {
        let files = partial::export_before(&before, version)?;
        let sparse = TestScratch::new("partial-layout-rejection");
        fs::create_dir_all(sparse.join(FORM).parent().unwrap())?;
        fs::write(sparse.join(FORM), files[FORM].as_slice())?;
        let held = Arc::new(HeldSourceRoot::open_compiler_operation(&sparse)?);
        let source = SelectedSource {
            selection: select_native_file(held.canonical_root(), &[FORM.to_owned()], true)?,
            held,
            version,
            partial: true,
        };
        let error = plan_members(
            crate::platform::parse(build)?,
            true,
            &source,
            before.clone(),
            before.keys().cloned().collect(),
            Some((shape, &descriptor)),
        )
        .err()
        .context("accepted an unmeasured form layout")?;
        let message = format!("{error:#}");
        assert_eq!(
            message.contains("--platform"),
            matches!(build, "8.5.1" | "8.5.4")
        );
        for detail in ["Form", build, &format!("{shape:?}"), version.as_str()] {
            assert!(message.contains(detail), "{message}");
        }
    }
    Ok(())
}

const COMMON: &str = "CommonForms/Probe.xml";
const LAYOUT: &str = "CommonForms/Probe/Ext/Form.xml";
const SCRIPT: &str = "CommonForms/Probe/Ext/Form/Module.bsl";

fn with_common_form() -> Result<TestScratch> {
    let root = fixture()?;
    edit(
        &root,
        "Configuration.xml",
        "<Catalog>CorpusList</Catalog>",
        "<CommonForm>Probe</CommonForm><Catalog>CorpusList</Catalog>",
    )?;
    let form = fs::read_to_string(root.join(DESCRIPTOR))?;
    let id = crate::module_blob::parse_simple_metadata_xml_properties(form.as_bytes())?.uuid;
    let common = form
        .replace(&id, "96db8546-b22c-41b6-b882-11334acd4771")
        .replace("<Form uuid=", "<CommonForm uuid=")
        .replace("</Form>", "</CommonForm>")
        .replace("ListForm", "Probe")
        .replace("</Properties>", "<UseStandardCommands>true</UseStandardCommands><ExtendedPresentation/><Explanation/></Properties>");
    fs::create_dir_all(root.join(SCRIPT).parent().unwrap())?;
    fs::write(root.join(COMMON), common)?;
    let list = fs::read_to_string(root.join(FORM))?;
    let (header, _) = list
        .split_once("<ChildItems>")
        .context("missing list controls")?;
    fs::write(root.join(LAYOUT), format!("{header}</Form>"))?;
    fs::write(
        root.join(SCRIPT),
        "\u{feff}// Retain this common form module\r\n",
    )?;
    Ok(root)
}

#[test]
fn fresh_85_profiles_write_identical_form_rows_without_a_build() -> Result<()> {
    let seed = with_common_form()?;
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let version = target.xml_version();
        let fresh = TestScratch::new("fresh-common-form");
        // A fresh tree with only a language and a form. Omitted opening
        // mode and group select the modern layout even at 80327.
        for path in [
            "Configuration.xml",
            "Languages/Русский.xml",
            COMMON,
            LAYOUT,
            SCRIPT,
        ] {
            let xml = fs::read_to_string(seed.join(path))?
                .replace(
                    "version=\"2.20\"",
                    &format!("version=\"{}\"", version.as_str()),
                )
                .replace("<Catalog>CorpusList</Catalog>", "")
                .replace("<Catalog>FilterProbe</Catalog>", "")
                .replace("<Report>FilterProbeReport</Report>", "")
                .replace("TaxiEnableVersion8_2", "Taxi");
            fs::create_dir_all(fresh.join(path).parent().unwrap())?;
            fs::write(fresh.join(path), xml)?;
        }
        let before = compile_version(&fresh, version.as_str())?;
        let files = partial::export_before(&before, version)?;
        let sparse = TestScratch::new("fresh-common-edit");
        for path in [COMMON, LAYOUT] {
            fs::create_dir_all(sparse.join(path).parent().unwrap())?;
            fs::write(sparse.join(path), files[path].as_slice())?;
        }
        edit(&sparse, LAYOUT, "Corpus list probe FE3", "Edited on 8.5")?;
        let payload = |rows: &Rows, platform| -> Result<_> {
            let stage = plan_file_import(&sparse, &[LAYOUT], rows, platform)?;
            assert_eq!(stage.rows.len(), 5);
            Ok(stage
                .rows
                .into_iter()
                .filter(|row| row.file_name != "versions")
                .map(|row| (row.file_name, row.binary))
                .collect::<BTreeMap<_, _>>())
        };
        let exact = payload(&before, Some(target))?;
        let id = crate::module_blob::parse_simple_metadata_xml_properties(&files[COMMON])?.uuid;
        assert_eq!(exact[&id], *before[&id]);
        let body = format!("{id}.0");
        assert_ne!(exact[&body], *before[&body]);
        assert_eq!(payload(&before, None)?, exact);
        // A second full import and apply omits even V79's initial stamps.
        let reapplied = with_service_stamps(&before, 0)?;
        assert_eq!(payload(&reapplied, Some(target))?, exact);
        assert_eq!(payload(&reapplied, None)?, exact);
    }
    Ok(())
}

#[test]
fn carried_v68_stages_both_form_kinds_in_the_target_layout() -> Result<()> {
    use crate::metadata_model::{DescriptorContext, compile_descriptor};
    use crate::module_blob::{
        inflate_raw, parse_form_body_blob, parse_simple_metadata_xml_properties,
    };
    use ibcmd_form_body::layout_8_5_1::{has_valid_form_body_8_5_1_trailer, is_form_body_8_5_1};
    use ibcmd_restructure::configuration_service::parse_native_database_versions_plain;

    let root = with_common_form()?;
    let before = compile(&root)?;
    let entries = before
        .iter()
        .map(|(name, blob)| (name.clone(), blob.as_ref().clone()))
        .collect();
    let mut active = crate::file_infobase::stage_rows(&entries, &[])?;
    active.retain(|row| row.file_name != "deleted");

    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let version = target.xml_version();
        let files = partial::export_before(&before, version)?;
        let sparse = TestScratch::new("carried-form-input");
        for path in [DESCRIPTOR, COMMON, FORM, LAYOUT] {
            fs::create_dir_all(sparse.join(path).parent().unwrap())?;
            fs::write(sparse.join(path), files[path].as_slice())?;
        }
        for layout in [FORM, LAYOUT] {
            edit(&sparse, layout, "Corpus list probe FE3", "Edited on 8.5")?;
        }

        // Keep a classic physical schema. Only the synthetic active Config
        // and its sparse ConfigSave are used, never apply this generation.
        let db = TestScratch::new("carried-form-db");
        let seed =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.1CD.gz");
        std::io::copy(
            &mut flate2::read::GzDecoder::new(fs::File::open(seed)?),
            &mut fs::File::create(db.join("1Cv8.1CD"))?,
        )?;
        ibcmd_filedb::open_for_write(&db)?.replace("CONFIG", &active)?;
        let run = |platform| {
            let (config, args) = file_request(&db, &sparse, &[FORM, LAYOUT], platform);
            super::import(&config, &args)
        };
        let error = run(None).err().context("ambiguous V68 upgrade succeeded")?;
        assert!(
            format!("{error:#}").contains(&format!("--platform={build}")),
            "{error:#}"
        );
        assert!(
            ibcmd_filedb::FileDb::open(&db)?
                .config_rows("CONFIGSAVE")?
                .is_empty()
        );
        run(Some(target))?;
        let mut physical = ibcmd_filedb::FileDb::open(&db)?;
        let mut delta = Rows::new();
        for row in physical.config_rows("CONFIGSAVE")? {
            assert_eq!(row.part_no, 0);
            assert!(delta.insert(row.file_name, Arc::new(row.binary)).is_none());
        }
        assert_eq!(delta.len(), 7);
        for name in ["root", "version"] {
            assert_eq!(delta[name], before[name]);
        }
        let original = parse_native_database_versions_plain(&inflate_raw(&before["versions"])?)?;
        let changed = parse_native_database_versions_plain(&inflate_raw(&delta["versions"])?)?;
        assert_ne!(changed.generation, original.generation);
        for name in delta.keys() {
            assert_ne!(changed.entries[name], original.entries[name], "{name}");
        }

        // Compile the complete target descriptors independently of the
        // partial writer's in-place BasicForm upgrade, including each wrapper.
        let context = DescriptorContext::new(&sparse, version.as_str())?;
        let mut effective = before.clone();
        effective.extend(delta.clone());
        let after = partial::export_before(&effective, version)?;
        for (path, layout, module) in [(DESCRIPTOR, FORM, MODULE), (COMMON, LAYOUT, SCRIPT)] {
            let props = parse_simple_metadata_xml_properties(&files[path])?;
            let expected =
                compile_descriptor(&props.kind, &sparse.join(path), &files[path], &context)?;
            assert_ne!(inflate_raw(&before[&props.uuid])?, expected);
            assert_eq!(inflate_raw(&delta[&props.uuid])?, expected);
            let key = format!("{}.0", props.uuid);
            let old = parse_form_body_blob(&before[&key])?;
            let new = parse_form_body_blob(&delta[&key])?;
            assert!(!is_form_body_8_5_1(&old));
            assert!(is_form_body_8_5_1(&new) && has_valid_form_body_8_5_1_trailer(&new));
            assert!(!old.module_text.is_empty());
            assert_eq!(new.module_text, old.module_text);
            assert_eq!(after[module], files[module]);
            assert!(ibcmd_xml::equal_ignoring_source_formatting(
                &after[layout],
                &fs::read(sparse.join(layout))?
            ));
        }
    }
    Ok(())
}

#[test]
fn partial_85_form_preserves_module_and_resolves_its_owner_without_descriptors() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let key = format!("{id}.0");
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let files = partial::export_before(&before, target.xml_version())?;
        let sparse = TestScratch::new("partial-layout");
        fs::create_dir_all(sparse.join(FORM).parent().unwrap())?;
        fs::write(sparse.join(FORM), files[FORM].as_slice())?;
        edit(
            &sparse,
            FORM,
            "Corpus list probe FE3",
            "Title without owner",
        )?;
        let stage = partial_on(&sparse, &[FORM], &before, target)?;
        let body = stage
            .rows
            .iter()
            .find(|r| r.file_name == key)
            .context("missing form row")?;
        let owner = stage
            .rows
            .iter()
            .find(|r| r.file_name == id)
            .context("missing form owner")?;
        let header = String::from_utf8(crate::module_blob::inflate_raw(&owner.binary)?)?;
        let revision = if build == "8.5.1.1621" {
            "{14,"
        } else {
            "{15,"
        };
        assert!(header.contains(revision), "{build}");
        let old = crate::module_blob::parse_form_body_blob(&before[&key])?;
        let new = crate::module_blob::parse_form_body_blob(&body.binary)?;
        assert!(!old.module_text.is_empty());
        assert_eq!(new.module_text, old.module_text);
        assert_eq!(stage.verification.unwrap().checked_files, files.len());
    }
    Ok(())
}

#[test]
fn partial_form_attribute_binds_to_the_active_type_id() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    edit(
        &root,
        FORM,
        "</Attributes>",
        r#"<Attribute name="Target" id="500"><Type><v8:Type>cfg:CatalogRef.FilterProbe</v8:Type></Type></Attribute></Attributes>"#,
    )?;
    let owner = "Catalogs/FilterProbe.xml";
    let descriptor = fs::read_to_string(root.join(owner))?;
    let id = descriptor
        .split("name=\"CatalogRef.FilterProbe\"")
        .nth(1)
        .unwrap()
        .split("<xr:TypeId>")
        .nth(1)
        .unwrap()
        .split('<')
        .next()
        .unwrap();
    let form_id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join(DESCRIPTOR),
    )?)?
    .uuid;
    let key = format!("{form_id}.0");
    let expected = partial(&root, &[FORM], &before)?;
    assert!(String::from_utf8(crate::module_blob::inflate_raw(&expected[&key])?)?.contains(id));
    edit(&root, owner, id, "c72eb2ed-080f-4338-b618-fd1736e50f3f")?;
    assert_eq!(partial(&root, &[FORM], &before)?[&key], expected[&key]);
    let sparse = copy_except(&root, owner)?;
    assert_eq!(partial(&sparse, &[FORM], &before)?[&key], expected[&key]);
    edit(
        &root,
        FORM,
        "CatalogRef.FilterProbe",
        "CatalogRef.NotStored",
    )?;
    let error = partial(&root, &[FORM], &before).unwrap_err();
    assert!(format!("{error:#}").contains("NotStored"), "{error:#}");
    Ok(())
}

#[test]
fn sparse_report_form_initializes_the_same_hidden_state_as_a_complete_tree() -> Result<()> {
    let root = fixture()?;
    let report = "Reports/FilterProbeReport";
    let form = "Reports/FilterProbeReport/Forms/Main/Ext/Form.xml";
    let id = "8176dc98-9e57-45fb-9f1e-99a530d49019";
    edit(
        &root,
        &format!("{report}.xml"),
        "</ChildObjects>",
        "<Form>Main</Form></ChildObjects>",
    )?;
    fs::create_dir_all(root.join(form).parent().unwrap())?;
    let descriptor = fs::read_to_string(root.join(DESCRIPTOR))?;
    let old = crate::module_blob::parse_simple_metadata_xml_properties(descriptor.as_bytes())?.uuid;
    fs::write(
        root.join(format!("{report}/Forms/Main.xml")),
        descriptor.replace(&old, id).replace("ListForm", "Main"),
    )?;
    let list = fs::read_to_string(root.join(FORM))?;
    let header = list
        .split_once("<Form ")
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0;
    fs::write(
        root.join(form),
        format!(
            r#"<Form {header}><ReportFormType>Main</ReportFormType>
<AutoShowState>Auto</AutoShowState><ReportResultViewMode>Auto</ReportResultViewMode>
<ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>
<AutoCommandBar name="" id="-1"/><Attributes><Attribute name="Report" id="1">
<Type><v8:Type>cfg:ReportObject.FilterProbeReport</v8:Type></Type>
<MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#
        ),
    )?;
    let before = compile(&root)?;
    let expected = partial(&root, &[form], &before)?;
    let sparse = copy_except(&root, "Configuration.xml")?;
    let key = format!("{id}.0");
    assert_eq!(partial(&sparse, &[form], &before)?[&key], expected[&key]);
    Ok(())
}

const SCHEMA: &str = "Reports/FilterProbeReport/Templates/MainSchema/Ext/Template.xml";

fn check_inferred_template(
    root: &Path,
    body: &str,
    before: &Rows,
    expected: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let inferred = plan_file_import(root, &[body], before, None)?;
    assert_eq!(inferred.rows.len(), 5);
    for row in inferred.rows {
        if row.file_name != "versions" {
            assert_eq!(row.binary, expected[&row.file_name]);
        }
    }
    Ok(())
}

#[test]
fn inferred_template_layout_checks_the_stored_service_records() -> Result<()> {
    let root = fixture()?;
    let mut before = compile(&root)?;
    edit(&root, SCHEMA, "web:Red", "web:Blue")?;
    let expected = partial(&root, &[SCHEMA], &before)?;
    check_inferred_template(&root, SCHEMA, &before, &expected)?;
    before.insert(
        "version".into(),
        Arc::new(crate::module_blob::deflate_raw(b"{{217,0,{80327,0}}}")?),
    );
    let error = plan_file_import(&root, &[SCHEMA], &before, None)
        .err()
        .context("accepted a mismatched template storage format")?;
    assert!(error.to_string().contains("version format"), "{error:#}");
    Ok(())
}

const SHARED_TEMPLATE: &str = "CommonTemplates/Shared.xml";
const SHARED_ID: &str = "80366ff3-9f21-40c0-baca-ae1fb560bef0";

fn add_common_template(root: &Path, kind: &str) -> Result<()> {
    let sample =
        fs::read_to_string(root.join("Reports/FilterProbeReport/Templates/MainSchema.xml"))?;
    let old = crate::module_blob::parse_simple_metadata_xml_properties(sample.as_bytes())?.uuid;
    edit(
        root,
        "Configuration.xml",
        "</ChildObjects>",
        "<CommonTemplate>Shared</CommonTemplate></ChildObjects>",
    )?;
    fs::create_dir_all(root.join("CommonTemplates/Shared/Ext"))?;
    fs::write(
        root.join(SHARED_TEMPLATE),
        sample
            .replace(&old, SHARED_ID)
            .replace("MainSchema", "Shared")
            .replace("DataCompositionSchema", kind)
            .replace("<Template ", "<CommonTemplate ")
            .replace("</Template>", "</CommonTemplate>"),
    )?;
    Ok(())
}

#[test]
fn inferred_common_text_template_keeps_the_scalar_reimport_contract() -> Result<()> {
    let root = fixture()?;
    add_common_template(&root, "TextDocument")?;
    let body = "CommonTemplates/Shared/Ext/Template.txt";
    fs::write(root.join(body), "\u{feff}before\r\n")?;
    let before = compile(&root)?;
    let unchanged = plan_file_import(&root, &[body], &before, None)?;
    assert!(unchanged.rows.is_empty());
    edit(&root, body, "before", "after")?;
    let expected = partial(&root, &[body], &before)?;
    check_inferred_template(&root, body, &before, &expected)
}

#[test]
fn partial_templates_require_measured_kind_target_and_stored_shape() -> Result<()> {
    use crate::compiler::bodies::template::TemplateKind::*;
    use crate::metadata_model::root::ConfigurationShape::{V68, V76};
    for (build, shape) in [
        ("8.3.27", (V68, false)),
        ("8.3.27.2214", (V68, false)),
        ("8.5.1.1621", (V68, false)),
        ("8.5.1.1621", (V76, false)),
        ("8.5.4.2145", (V68, false)),
        ("8.5.4.2145", (V76, true)),
    ] {
        let target = crate::platform::parse(build)?;
        for kind in [
            TextDocument,
            BinaryData,
            GraphicalSchema,
            SpreadsheetDocument,
            DataCompositionSchema,
            HtmlDocument,
            GeographicalSchema,
            DataCompositionAppearanceTemplate,
        ] {
            assert_eq!(
                partial::template_layout(kind, target, shape, target.xml_version())?,
                target.form_layout()
            );
        }
        let error =
            partial::template_layout(AddIn, target, shape, target.xml_version()).unwrap_err();
        assert!(error.to_string().contains("AddIn"));
    }
    let release = crate::platform::for_xml_version(InfobaseConfigSourceVersion::V2_20)?;
    for (shape, dialect) in [
        ((V76, false), InfobaseConfigSourceVersion::V2_20),
        ((V76, true), InfobaseConfigSourceVersion::V2_20),
        ((V68, false), InfobaseConfigSourceVersion::V2_21),
    ] {
        assert!(partial::template_layout(TextDocument, release, shape, dialect).is_err());
    }
    let target = crate::platform::parse("8.5.1.1621")?;
    let error = partial::template_layout(
        SpreadsheetDocument,
        target,
        (V76, true),
        target.xml_version(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("SpreadsheetDocument"));
    Ok(())
}

#[test]
fn graphical_template_uses_the_target_layout_despite_a_stale_configuration() -> Result<()> {
    let root = fixture()?;
    let descriptor = "Catalogs/CorpusList/Templates/Drawing.xml";
    let body = "Catalogs/CorpusList/Templates/Drawing/Ext/Template.xml";
    let id = "aac15091-3d45-489f-848b-806feb434c4e";
    let sample =
        fs::read_to_string(root.join("Reports/FilterProbeReport/Templates/MainSchema.xml"))?;
    let old = crate::module_blob::parse_simple_metadata_xml_properties(sample.as_bytes())?.uuid;
    edit(
        &root,
        "Catalogs/CorpusList.xml",
        "</ChildObjects>",
        "<Template>Drawing</Template></ChildObjects>",
    )?;
    fs::create_dir_all(root.join(body).parent().unwrap())?;
    fs::write(
        root.join(descriptor),
        sample
            .replace(&old, id)
            .replace("MainSchema", "Drawing")
            .replace("DataCompositionSchema", "GraphicalSchema"),
    )?;
    let drawing = include_str!(
        "../../../tests/fixtures/native-evidence/8.3.27.2214/graphical-scheme-do/native/Catalogs/СхемыПроцессов/Templates/ШаблонЭлементаДекорация/Ext/Template.xml"
    );
    fs::write(
        root.join(body),
        drawing.replace("style:FieldBackColor", "auto"),
    )?;
    let before = compile(&root)?;
    let key = format!("{id}.0");
    for (build, colour) in [
        ("8.3.27.2214", "{3,4,{0}}"),
        ("8.5.1.1621", "{4,4,{0},4}"),
        ("8.5.4.2145", "{4,4,{0},4}"),
    ] {
        let target = crate::platform::parse(build)?;
        let files = partial::export_before(&before, target.xml_version())?;
        for path in [descriptor, body] {
            fs::write(root.join(path), files[path].as_slice())?;
        }
        edit(&root, body, "<GridEnabled>true", "<GridEnabled>false")?;
        let stage = partial_on(&root, &[body], &before, target)?;
        let row = stage
            .rows
            .iter()
            .find(|r| r.file_name == key)
            .context("missing graphical template")?;
        let text = String::from_utf8(crate::module_blob::inflate_raw(&row.binary)?)?;
        assert!(
            text.split_whitespace().collect::<String>().contains(colour),
            "{build}"
        );
    }
    Ok(())
}

#[test]
fn partial_common_schema_rebuilds_the_stored_role_on_both_85_targets() -> Result<()> {
    let root = fixture()?;
    add_common_template(&root, "DataCompositionSchema")?;
    let body = "CommonTemplates/Shared/Ext/Template.xml";
    fs::copy(root.join(SCHEMA), root.join(body))?;
    let before = compile(&root)?;
    edit(&root, body, "web:Red", "web:Blue")?;
    let expected = partial(&root, &[body], &before)?;
    check_inferred_template(&root, body, &before, &expected)?;
    let key = format!("{SHARED_ID}.0");
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let files = partial::export_before(&before, target.xml_version())?;
        for path in [SHARED_TEMPLATE, body] {
            fs::write(root.join(path), files[path].as_slice())?;
        }
        edit(&root, body, "web:Red", "web:Blue")?;
        let stage = partial_on(&root, &[body], &before, target)?;
        let row = stage
            .rows
            .iter()
            .find(|r| r.file_name == key)
            .context("missing shared template")?;
        let plain = crate::module_blob::inflate_raw(&row.binary)?;
        assert!(String::from_utf8_lossy(&plain).contains(ibcmd_1c_text::PALETTE_COLORS_NS));
    }
    Ok(())
}

#[test]
fn partial_85_schema_rewrites_a_carried_template_without_a_source_palette() -> Result<()> {
    let root = fixture()?;
    let before = compile(&root)?;
    let descriptor = "Reports/FilterProbeReport/Templates/MainSchema.xml";
    for build in ["8.5.1.1621", "8.5.4.2145"] {
        let target = crate::platform::parse(build)?;
        let files = partial::export_before(&before, target.xml_version())?;
        let sparse = TestScratch::new("partial-schema");
        fs::create_dir_all(sparse.join(SCHEMA).parent().unwrap())?;
        fs::write(sparse.join(descriptor), files[descriptor].as_slice())?;
        let xml =
            ibcmd_xml::palette::strip_unused_palette_namespace(files[SCHEMA].as_ref().clone());
        assert!(!std::str::from_utf8(&xml)?.contains("xmlns:pal="));
        fs::write(sparse.join(SCHEMA), xml)?;
        edit(&sparse, SCHEMA, "web:Red", "web:Blue")?;
        let key = format!(
            "{}.0",
            crate::module_blob::parse_simple_metadata_xml_properties(&files[descriptor])?.uuid
        );
        let stage = ibcmd_form_writer::with_container_settings(Vec::new, true, || {
            partial_on(&sparse, &[SCHEMA], &before, target)
        })?;
        let row = stage
            .rows
            .iter()
            .find(|r| r.file_name == key)
            .context("missing schema body")?;
        let owner = stage
            .rows
            .iter()
            .find(|r| r.file_name == key.trim_end_matches(".0"))
            .context("missing schema owner")?;
        let header = String::from_utf8(crate::module_blob::inflate_raw(&owner.binary)?)?;
        let revision = if build == "8.5.1.1621" { "{2," } else { "{3," };
        assert!(
            header
                .trim_start_matches('\u{feff}')
                .trim_start_matches("{1,")
                .trim_start()
                .starts_with(revision),
            "{build}"
        );
        let bytes = crate::module_blob::inflate_raw(&row.binary)?;
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains(ibcmd_1c_text::PALETTE_COLORS_NS), "{build}");
        assert_ne!(bytes, crate::module_blob::inflate_raw(&before[&key])?);
        let mixed = BTreeMap::from([
            (SCHEMA.to_owned(), files[SCHEMA].clone()),
            (FORM.to_owned(), files[FORM].clone()),
        ]);
        let error = partial::check_mixed_layouts(target.xml_version(), &files, &mixed).unwrap_err();
        assert!(error.to_string().contains(SCHEMA) && error.to_string().contains(FORM));
    }
    Ok(())
}

#[test]
fn partial_schema_requires_stored_type_and_style_ids() -> Result<()> {
    let root = fixture()?;
    let style = "StyleItems/CorpusAccent.xml";
    fs::create_dir_all(root.join("StyleItems"))?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/seed/StyleItems-CorpusAccent.xml",
        ),
        root.join(style),
    )?;
    edit(
        &root,
        "Configuration.xml",
        "</ChildObjects>",
        "<StyleItem>CorpusAccent</StyleItem></ChildObjects>",
    )?;
    let before = compile(&root)?;
    let schema = fs::read_to_string(root.join(SCHEMA))?;
    let start = schema.find("<valueType>").unwrap();
    let end = schema.find("</valueType>").unwrap();
    edit(
        &root,
        SCHEMA,
        &schema[start..end],
        "<valueType>\r\n\t\t\t\t<v8:Type xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d4p1:CatalogRef.CorpusList</v8:Type>\r\n\t\t\t",
    )?;
    edit(&root, SCHEMA, "web:Red", "style:CorpusAccent")?;
    let id = crate::module_blob::parse_simple_metadata_xml_properties(&fs::read(
        root.join("Reports/FilterProbeReport/Templates/MainSchema.xml"),
    )?)?
    .uuid;
    let key = format!("{id}.0");
    let complete = partial(&root, &[SCHEMA], &before)?;
    let plain = crate::module_blob::inflate_raw(&complete[&key])?;
    let body = String::from_utf8_lossy(&plain);
    assert!(body.contains("7d8f923c-dc24-4959-840a-6251eafb4fd4"));
    assert!(body.contains("0:4a9d8536-ff59-4a90-a1cf-646d241dc53c"));
    edit(
        &root,
        style,
        "4a9d8536-ff59-4a90-a1cf-646d241dc53c",
        "ea3fe42c-b341-4295-a51a-ef152adab596",
    )?;
    edit(
        &root,
        "Catalogs/CorpusList.xml",
        "7d8f923c-dc24-4959-840a-6251eafb4fd4",
        "1f830156-053f-4cd4-bf08-7f754513dc98",
    )?;
    assert_eq!(partial(&root, &[SCHEMA], &before)?[&key], complete[&key]);
    let no_style = copy_except(&root, style)?;
    let sparse = copy_except(&no_style, "Catalogs/CorpusList.xml")?;
    assert_eq!(partial(&sparse, &[SCHEMA], &before)?[&key], complete[&key]);
    let defined = copy_except(&sparse, "Configuration.xml")?;
    edit(
        &defined,
        SCHEMA,
        "CatalogRef.CorpusList",
        "DefinedType.Sample",
    )?;
    let error = partial(&defined, &[SCHEMA], &before).unwrap_err();
    assert!(
        format!("{error:#}").contains("DefinedType.Sample"),
        "{error:#}"
    );
    edit(&sparse, SCHEMA, "CorpusAccent", "UnknownAccent")?;
    let error = partial(&sparse, &[SCHEMA], &before).unwrap_err();
    assert!(format!("{error:#}").contains("UnknownAccent"), "{error:#}");
    edit(
        &root,
        SCHEMA,
        "CatalogRef.CorpusList",
        "CatalogRef.UnknownCatalog",
    )?;
    let error = partial(&root, &[FORM, SCHEMA], &before).unwrap_err();
    assert!(
        format!("{error:#}").contains("CatalogRef.UnknownCatalog"),
        "{error:#}"
    );
    Ok(())
}
